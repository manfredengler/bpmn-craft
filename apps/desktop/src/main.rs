//! bpmn-craft desktop editor: native egui, editing the same `Diagram` the MCP tools edit.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bpmn_craft_core::{self as core, Diagram, Kind};
use eframe::egui::{self, Align2, Color32, FontId, Id, Key, Modifiers, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::SystemTime;

/// Interface language: Spanish unless the system (or `BPMN_CRAFT_LANG`) says otherwise.
static ENGLISH: AtomicBool = AtomicBool::new(false);

fn en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

fn lang() -> core::Lang {
    if en() { core::Lang::En } else { core::Lang::Es }
}

/// UI text in the current language.
fn t(es: &'static str, en_: &'static str) -> &'static str {
    if en() { en_ } else { es }
}

/// `format!` in the current language.
macro_rules! tf {
    ($es:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if en() { format!($en $(, $a)*) } else { format!($es $(, $a)*) }
    };
}

/// Language chosen in Settings: 0 follows the system, 1 Spanish, 2 English. Kept by eframe's storage.
static LANG_PREF: AtomicU8 = AtomicU8::new(0);
const PREF_TAGS: [&str; 3] = ["system", "es", "en"];

fn set_lang_pref(pref: u8) {
    LANG_PREF.store(pref, Ordering::Relaxed);
    ENGLISH.store(if pref == 0 { english_by_default() } else { pref == 2 }, Ordering::Relaxed);
}

fn english_by_default() -> bool {
    let tag = std::env::var("BPMN_CRAFT_LANG").ok().or_else(sys_locale::get_locale).unwrap_or_default();
    !tag.to_ascii_lowercase().starts_with("es")
}

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_icon(icon),
        ..Default::default()
    };
    let path = std::env::args().nth(1).map(PathBuf::from);
    eframe::run_native(
        "bpmn-craft",
        options,
        Box::new(move |cc| {
            let saved = cc.storage.and_then(|s| s.get_string("lang")).and_then(|t| PREF_TAGS.iter().position(|p| *p == t));
            set_lang_pref(saved.unwrap_or(0) as u8);
            let mut app = Editor::default();
            match path {
                Some(p) => app.open(p),
                None => app.new_doc(),
            }
            Ok(Box::new(app))
        }),
    )
}

#[derive(Clone, PartialEq)]
enum Sel {
    None,
    Node(String),
    Flow(String),
    /// A pool or a lane.
    Container(String),
}

const PALETTE: &[(&str, &str, &[Kind])] = &[
    ("Eventos", "Events", &[Kind::StartEvent, Kind::IntermediateThrowEvent, Kind::IntermediateCatchEvent, Kind::EndEvent]),
    (
        "Actividades",
        "Activities",
        &[
            Kind::Task,
            Kind::UserTask,
            Kind::ServiceTask,
            Kind::ScriptTask,
            Kind::ManualTask,
            Kind::SendTask,
            Kind::ReceiveTask,
            Kind::BusinessRuleTask,
            Kind::CallActivity,
            Kind::SubProcess,
        ],
    ),
    ("Compuertas", "Gateways", &[Kind::ExclusiveGateway, Kind::ParallelGateway, Kind::InclusiveGateway, Kind::EventBasedGateway]),
];

fn kind_label(k: Kind) -> &'static str {
    match k {
        Kind::StartEvent => t("Inicio", "Start"),
        Kind::EndEvent => t("Fin", "End"),
        Kind::IntermediateThrowEvent => t("Evento intermedio (lanza)", "Intermediate event (throw)"),
        Kind::IntermediateCatchEvent => t("Evento intermedio (espera)", "Intermediate event (catch)"),
        Kind::Task => t("Tarea", "Task"),
        Kind::UserTask => t("Tarea de usuario", "User task"),
        Kind::ServiceTask => t("Tarea de servicio", "Service task"),
        Kind::ScriptTask => t("Tarea de script", "Script task"),
        Kind::ManualTask => t("Tarea manual", "Manual task"),
        Kind::SendTask => t("Enviar mensaje", "Send task"),
        Kind::ReceiveTask => t("Recibir mensaje", "Receive task"),
        Kind::BusinessRuleTask => t("Regla de negocio", "Business rule"),
        Kind::CallActivity => t("Llamar proceso", "Call activity"),
        Kind::SubProcess => t("Subproceso", "Subprocess"),
        Kind::ExclusiveGateway => t("Exclusiva (XOR)", "Exclusive (XOR)"),
        Kind::ParallelGateway => t("Paralela (AND)", "Parallel (AND)"),
        Kind::InclusiveGateway => t("Inclusiva (OR)", "Inclusive (OR)"),
        Kind::EventBasedGateway => t("Basada en eventos", "Event-based"),
    }
}

fn trigger_label(trigger: Option<core::Trigger>) -> &'static str {
    use core::Trigger::*;
    match trigger {
        None => t("Ninguno", "None"),
        Some(Message) => t("✉ Mensaje", "✉ Message"),
        Some(Timer) => t("🕓 Temporizador", "🕓 Timer"),
        Some(Signal) => t("🔺 Señal", "🔺 Signal"),
        Some(Error) => t("⚡ Error", "⚡ Error"),
        Some(Conditional) => t("📄 Condicional", "📄 Conditional"),
        Some(Terminate) => t("⚫ Terminación", "⚫ Terminate"),
    }
}

struct Editor {
    doc: Diagram,
    path: Option<PathBuf>,
    mtime: Option<SystemTime>,
    dirty: bool,
    undo: Vec<Diagram>,
    redo: Vec<Diagram>,
    sel: Sel,
    pan: Vec2,
    zoom: f32,
    fit_pending: bool,
    status: (String, bool),
    warned_disk_change: bool,
    allow_close: bool,
    title: String,
    /// Pool and lane bounds when the current drag started: where a drop lands is judged
    /// against these, since the live ones grow to follow the dragged node.
    drag_boxes: Option<core::geom::Containers>,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            doc: Diagram::default(),
            path: None,
            mtime: None,
            dirty: false,
            undo: vec![],
            redo: vec![],
            sel: Sel::None,
            pan: Vec2::ZERO,
            zoom: 1.0,
            fit_pending: true,
            status: (String::new(), false),
            warned_disk_change: false,
            allow_close: false,
            title: String::new(),
            drag_boxes: None,
        }
    }
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

const FILTERS: &[(&str, &[&str])] = &[
    ("BPMN 2.0 (Bizagi, Camunda…)", &["bpmn", "xml"]),
    ("Mermaid", &["mmd", "mermaid"]),
    ("Excalidraw", &["excalidraw"]),
    ("n8n", &["json"]),
];

impl Editor {
    fn say(&mut self, msg: impl Into<String>) {
        self.status = (msg.into(), false);
    }

    fn fail(&mut self, msg: impl std::fmt::Display) {
        self.status = (msg.to_string(), true);
    }

    /// Call before every change, so it can be undone.
    fn snapshot(&mut self) {
        self.undo.push(self.doc.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    fn undo(&mut self) {
        if let Some(d) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.doc, d));
            self.dirty = true;
        }
    }

    fn redo(&mut self) {
        if let Some(d) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.doc, d));
            self.dirty = true;
        }
    }

    /// Asks what to do with unsaved changes. True means go ahead.
    fn may_discard(&mut self) -> bool {
        if !self.dirty {
            return true;
        }
        match rfd::MessageDialog::new()
            .set_title(t("Cambios sin guardar", "Unsaved changes"))
            .set_description(t("¿Guardar los cambios antes de continuar?", "Save your changes before continuing?"))
            .set_buttons(rfd::MessageButtons::YesNoCancel)
            .show()
        {
            rfd::MessageDialogResult::Yes => self.save(),
            rfd::MessageDialogResult::No => true,
            _ => false,
        }
    }

    fn new_doc(&mut self) {
        let mut d = Diagram { name: t("Proceso", "Process").into(), ..Default::default() };
        let _ = d.add_node(Kind::StartEvent, t("Inicio", "Start"), None, None);
        d.layout();
        *self = Editor { doc: d, ..Editor::default() };
        self.say(t(
            "Nuevo diagrama: elige un elemento de la paleta para agregarlo después del seleccionado",
            "New diagram: pick an element from the palette to add it after the selected one",
        ));
    }

    fn open(&mut self, p: PathBuf) {
        match core::load(&p) {
            Ok(d) => {
                let warn = (!d.unsupported.is_empty()).then(|| {
                    tf!("Abierto en solo lectura para este archivo: contiene {} que el editor aún no modela. Usa «Guardar como…» para un archivo nuevo.", "Opened read-only for this file: it contains {} that the editor does not model yet. Use “Save as…” to write a new file.", d.unsupported.join(", "))
                });
                *self = Editor { doc: d, mtime: mtime(&p), path: Some(p), ..Editor::default() };
                match warn {
                    Some(w) => self.fail(w),
                    None => self.say(t("Abierto", "Opened")),
                }
            }
            Err(e) => self.fail(tf!("No se pudo abrir: {e:#}", "Could not open: {e:#}")),
        }
    }

    /// Reloads when an agent (or anyone) changed the file on disk.
    fn reload_if_changed(&mut self) {
        let Some(p) = self.path.clone() else { return };
        let now = mtime(&p);
        if now.is_none() || now == self.mtime {
            return;
        }
        if self.dirty {
            if !self.warned_disk_change {
                self.fail(t("El archivo cambió en disco y tienes cambios sin guardar: guarda para conservar los tuyos o ábrelo de nuevo para ver los otros", "The file changed on disk and you have unsaved changes: save to keep yours, or open it again to see the others"));
                self.warned_disk_change = true;
            }
            return;
        }
        if let Ok(d) = core::load(&p) {
            self.undo.push(std::mem::replace(&mut self.doc, d));
            self.mtime = now;
            if let Sel::Node(id) | Sel::Flow(id) | Sel::Container(id) = &self.sel
                && self.doc.node(id).is_none()
                && !self.doc.flows.iter().any(|f| &f.id == id)
                && self.doc.pool(id).is_none()
                && self.doc.lane(id).is_none()
            {
                self.sel = Sel::None;
            }
            self.say(t("Actualizado desde disco (Deshacer vuelve atrás)", "Reloaded from disk (Undo goes back)"));
        }
    }

    fn save_to(&mut self, p: PathBuf) -> bool {
        let same = self.path.as_deref() == Some(p.as_path());
        if same && let Err(e) = core::ensure_editable(&self.doc) {
            self.fail(e);
            return false;
        }
        // A plain `.json` chosen under the n8n filter means n8n, not the internal model.
        let p = match p.to_str() {
            Some(s) if s.to_ascii_lowercase().ends_with(".json") && !s.to_ascii_lowercase().ends_with(".n8n.json") => {
                PathBuf::from(format!("{}.n8n.json", &s[..s.len() - 5]))
            }
            _ => p,
        };
        match core::save(&p, &self.doc) {
            Ok(()) => {
                let svg = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
                if !svg {
                    self.doc.unsupported.clear(); // the new file holds exactly what we wrote
                    self.mtime = mtime(&p);
                    self.path = Some(p.clone());
                    self.dirty = false;
                    self.warned_disk_change = false;
                }
                self.say(tf!("Guardado en {}", "Saved to {}", p.display()));
                true
            }
            Err(e) => {
                self.fail(tf!("No se pudo guardar: {e:#}", "Could not save: {e:#}"));
                false
            }
        }
    }

    fn save(&mut self) -> bool {
        match self.path.clone() {
            Some(p) => self.save_to(p),
            None => self.save_as(),
        }
    }

    fn save_as(&mut self) -> bool {
        let mut dlg = rfd::FileDialog::new().set_file_name(t("proceso.bpmn", "process.bpmn"));
        for (name, exts) in FILTERS.iter().chain([&(t("SVG (imagen)", "SVG (image)"), &["svg"][..])]) {
            dlg = dlg.add_filter(*name, exts);
        }
        match dlg.save_file() {
            Some(p) => self.save_to(p),
            None => false,
        }
    }

    fn open_dialog(&mut self) {
        if !self.may_discard() {
            return;
        }
        let mut dlg =
            rfd::FileDialog::new().add_filter(t("Diagramas", "Diagrams"), &["bpmn", "xml", "mmd", "mermaid", "excalidraw", "json"]);
        for (name, exts) in FILTERS {
            dlg = dlg.add_filter(*name, exts);
        }
        if let Some(p) = dlg.pick_file() {
            self.open(p);
        }
    }

    /// Adds a node after the selected one (connected), or in the middle of the view.
    fn add(&mut self, kind: Kind, view: Rect) {
        self.snapshot();
        let after = match &self.sel {
            Sel::Node(id) => Some(id.clone()),
            _ => None,
        };
        match self.doc.add_node(kind, "", None, after.as_deref().map(|a| (a, ""))) {
            Ok(id) => {
                if after.is_none() {
                    let c = self.to_world(view, view.center());
                    let (w, h) = kind.size();
                    let n = self.doc.nodes.iter_mut().find(|n| n.id == id).expect("just added");
                    (n.x, n.y) = (Some(c.0 - w / 2.0), Some(c.1 - h / 2.0));
                }
                self.sel = Sel::Node(id);
            }
            Err(e) => self.fail(e),
        }
    }

    fn delete_selection(&mut self) {
        let sel = std::mem::replace(&mut self.sel, Sel::None);
        let r = match &sel {
            Sel::Node(id) => {
                self.snapshot();
                self.doc.remove_node(id)
            }
            Sel::Flow(id) => {
                self.snapshot();
                self.doc.remove_flow(id)
            }
            Sel::Container(id) => {
                self.snapshot();
                self.doc.remove_container(id)
            }
            Sel::None => Ok(()),
        };
        if let Err(e) = r {
            self.fail(e);
        }
    }

    fn to_screen(&self, view: Rect, x: f64, y: f64) -> Pos2 {
        view.min + self.pan + vec2(x as f32, y as f32) * self.zoom
    }

    fn to_world(&self, view: Rect, p: Pos2) -> (f64, f64) {
        let w = (p - view.min - self.pan) / self.zoom;
        (w.x as f64, w.y as f64)
    }

    fn screen_rect(&self, view: Rect, r: core::Rect) -> Rect {
        Rect::from_min_size(self.to_screen(view, r.x, r.y), vec2(r.w as f32, r.h as f32) * self.zoom)
    }

    fn node_rect(&self, view: Rect, n: &core::Node) -> Rect {
        self.screen_rect(view, self.doc.rect(n))
    }

    /// Adds a lane to the selected element's pool, else to the first pool.
    fn add_lane(&mut self) {
        let pool = match &self.sel {
            Sel::Node(id) => self.doc.node(id).and_then(|n| self.doc.pool_of(n)).map(String::from),
            Sel::Container(id) => self.doc.lane(id).map(|l| l.pool.clone()).or_else(|| self.doc.pool(id).map(|p| p.id.clone())),
            _ => None,
        };
        self.snapshot();
        match self.doc.add_lane("", pool.as_deref()) {
            Ok(id) => self.sel = Sel::Container(id),
            Err(e) => self.fail(e),
        }
    }

    /// Where a node dropped with its centre at `at` (world) belongs: the innermost open
    /// subprocess there, else the lane, else the pool. `None` outside all of them.
    fn container_at(&self, id: &str, at: (f64, f64), boxes: &core::geom::Containers) -> Option<String> {
        let inside_self = |n: &core::Node| {
            let mut cur = Some(n);
            for _ in 0..64 {
                match cur {
                    Some(c) if c.id == id => return true,
                    Some(c) => cur = c.parent.as_deref().and_then(|p| self.doc.node(p)),
                    None => break,
                }
            }
            false
        };
        let sub = self
            .doc
            .nodes
            .iter()
            .filter(|n| self.doc.is_expanded(&n.id) && !inside_self(n) && self.doc.rect(n).contains(at.0, at.1))
            .max_by_key(|n| self.doc.depth(n));
        if let Some(s) = sub {
            return Some(s.id.clone());
        }
        let hit = |list: &[(String, core::Rect)]| list.iter().find(|(_, r)| r.contains(at.0, at.1)).map(|(i, _)| i.clone());
        hit(&boxes.lanes).or_else(|| hit(&boxes.pools).filter(|p| !self.doc.lanes.iter().any(|l| &l.pool == p)))
    }

    /// After a drag: re-home the node if it was dropped in another lane, pool or subprocess.
    fn drop_node(&mut self, id: &str) {
        let Some(boxes) = self.drag_boxes.take() else { return };
        let Some(n) = self.doc.node(id) else { return };
        let current = n.parent.clone().or_else(|| n.lane.clone()).or_else(|| n.pool.clone());
        let target = self.container_at(id, self.doc.center(n), &boxes);
        if target == current || (target.is_none() && self.doc.pools.is_empty() && n.parent.is_none()) {
            return;
        }
        if let Err(e) = self.doc.place_in(id, target.as_deref()) {
            self.fail(e);
            return;
        }
        // Keep it fully inside the lane band it was dropped in, so it does not straddle two.
        if let Some(r) = target.as_deref().and_then(|t| self.doc.lane(t).and(boxes.get(t))) {
            let me = self.doc.rect(self.doc.node(id).expect("still there"));
            let lo = r.y + 10.0;
            let hi = (r.bottom() - me.h - 10.0).max(lo);
            let dy = me.y.clamp(lo, hi) - me.y;
            self.doc.translate(id, 0.0, dy);
        }
    }

    fn fit(&mut self, view: Rect) {
        if self.doc.nodes.is_empty() && self.doc.pools.is_empty() {
            return;
        }
        let (mut lo, mut hi) = (pos2(f32::MAX, f32::MAX), pos2(f32::MIN, f32::MIN));
        let boxes = self.doc.containers();
        for r in self.doc.nodes.iter().map(|n| self.doc.rect(n)).chain(boxes.pools.iter().map(|(_, r)| *r)) {
            lo = lo.min(pos2(r.x as f32, r.y as f32));
            hi = hi.max(pos2(r.right() as f32, r.bottom() as f32 + 20.0));
        }
        let size = (hi - lo) + vec2(120.0, 120.0);
        self.zoom = (view.width() / size.x).min(view.height() / size.y).clamp(0.2, 1.5);
        let world_center = lo + (hi - lo) / 2.0;
        self.pan = view.size() / 2.0 - world_center.to_vec2() * self.zoom;
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, view: Rect) {
        ui.horizontal(|ui| {
            ui.strong("bpmn-craft");
            if ui.button(t("Nuevo", "New")).clicked() && self.may_discard() {
                self.new_doc();
            }
            if ui.button(t("Abrir…", "Open…")).on_hover_text("⌘/Ctrl+O").clicked() {
                self.open_dialog();
            }
            if ui.button(t("Guardar", "Save")).on_hover_text("⌘/Ctrl+S").clicked() {
                self.save();
            }
            if ui
                .button(t("Guardar como…", "Save as…"))
                .on_hover_text(t("BPMN, Mermaid, Excalidraw, n8n o SVG", "BPMN, Mermaid, Excalidraw, n8n or SVG"))
                .clicked()
            {
                self.save_as();
            }
            ui.separator();
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(t("Deshacer", "Undo"))).on_hover_text("⌘/Ctrl+Z").clicked() {
                self.undo();
            }
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(t("Rehacer", "Redo"))).on_hover_text("⌘/Ctrl+Shift+Z").clicked() {
                self.redo();
            }
            if ui
                .button("➕ Pool")
                .on_hover_text(t(
                    "Participante. El primero contiene todo lo que ya hay",
                    "Participant. The first one takes in everything already there",
                ))
                .clicked()
            {
                self.snapshot();
                self.sel = Sel::Container(self.doc.add_pool(""));
            }
            if ui
                .button(t("➕ Carril", "➕ Lane"))
                .on_hover_text(t(
                    "En el pool seleccionado, o en el primero (lo crea si no hay)",
                    "In the selected pool, or the first one (created if there is none)",
                ))
                .clicked()
            {
                self.add_lane();
            }
            ui.separator();
            if ui
                .button(t("Ordenar", "Arrange"))
                .on_hover_text(t(
                    "Acomoda todo de izquierda a derecha, carril por carril",
                    "Lays everything out left to right, lane by lane",
                ))
                .clicked()
            {
                self.snapshot();
                self.doc.relayout();
                self.fit_pending = true;
            }
            if ui.button(t("Ajustar vista", "Fit view")).clicked() {
                self.fit(view);
            }
            ui.separator();
            settings_menu(ui);
            let (msg, err) = &self.status;
            let color = if *err { ui.visuals().error_fg_color } else { ui.visuals().weak_text_color() };
            ui.label(egui::RichText::new(msg).color(color));
        });
    }

    fn palette(&mut self, ui: &mut egui::Ui, view: Rect) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let hint = if matches!(self.sel, Sel::Node(_)) {
                t("Se agrega conectado al elemento seleccionado", "Added connected to the selected element")
            } else {
                t("Se agrega en el centro de la vista", "Added in the middle of the view")
            };
            for (es, en_, kinds) in PALETTE {
                ui.label(egui::RichText::new(t(es, en_)).strong());
                for &k in *kinds {
                    let text = format!("{} {}", k.marker(), kind_label(k));
                    if ui.button(text.trim()).on_hover_text(hint).clicked() {
                        self.add(k, view);
                    }
                }
                ui.add_space(6.0);
            }
        });
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(egui::RichText::new(t("Proceso", "Process")).strong());
            let r = ui.add(egui::TextEdit::singleline(&mut self.doc.name).hint_text(t("Nombre del proceso", "Process name")));
            if r.gained_focus() {
                self.snapshot();
            }
            ui.add_space(8.0);
            match self.sel.clone() {
                Sel::Node(id) => {
                    ui.label(egui::RichText::new(t("Elemento", "Element")).strong());
                    ui.label(egui::RichText::new(&id).weak());
                    let Some(i) = self.doc.nodes.iter().position(|n| n.id == id) else { return };
                    let r = ui.add(egui::TextEdit::multiline(&mut self.doc.nodes[i].name).desired_rows(2).hint_text(t("Nombre", "Name")));
                    if r.gained_focus() {
                        self.snapshot();
                    }
                    let current = self.doc.nodes[i].kind;
                    let mut pick = current;
                    egui::ComboBox::from_label(t("Tipo", "Type")).selected_text(kind_label(current)).show_ui(ui, |ui| {
                        for k in Kind::ALL {
                            ui.selectable_value(&mut pick, k, kind_label(k));
                        }
                    });
                    if pick != current {
                        self.snapshot();
                        if let Err(e) = self.doc.update_node(&id, None, Some(pick)) {
                            self.undo.pop();
                            self.fail(e);
                        }
                    }
                    self.event_combo(ui, &id);
                    self.container_combo(ui, &id);
                    if ui.button(t("Eliminar elemento", "Delete element")).on_hover_text(t("Supr / Retroceso", "Delete / Backspace")).clicked() {
                        self.delete_selection();
                    }
                }
                Sel::Flow(id) => {
                    ui.label(egui::RichText::new(t("Flujo", "Flow")).strong());
                    let Some(i) = self.doc.flows.iter().position(|f| f.id == id) else { return };
                    let f = &self.doc.flows[i];
                    ui.label(egui::RichText::new(format!("{} → {}", f.source, f.target)).weak());
                    let r = ui.add(egui::TextEdit::singleline(&mut self.doc.flows[i].name).hint_text(t("Condición o etiqueta", "Condition or label")));
                    if r.gained_focus() {
                        self.snapshot();
                    }
                    let mut message = self.doc.flows[i].message;
                    if ui.checkbox(&mut message, t("Flujo de mensaje", "Message flow")).on_hover_text(t("Entre pools distintos", "Between different pools")).changed() {
                        self.snapshot();
                        self.doc.flows[i].message = message;
                    }
                    if ui.button(t("Eliminar flujo", "Delete flow")).clicked() {
                        self.delete_selection();
                    }
                }
                Sel::Container(id) => {
                    let lane = self.doc.lane(&id).is_some();
                    ui.label(egui::RichText::new(if lane { t("Carril", "Lane") } else { "Pool" }).strong());
                    ui.label(egui::RichText::new(&id).weak());
                    let name = match (self.doc.lanes.iter_mut().find(|l| l.id == id), self.doc.pools.iter_mut().find(|p| p.id == id)) {
                        (Some(l), _) => &mut l.name,
                        (_, Some(p)) => &mut p.name,
                        _ => return,
                    };
                    let r = ui.add(egui::TextEdit::singleline(name).hint_text(if lane { t("Rol o área", "Role or team") } else { t("Participante", "Participant") }));
                    if r.gained_focus() {
                        self.snapshot();
                    }
                    if ui.button(if lane { t("Eliminar carril", "Delete lane") } else { t("Eliminar pool", "Delete pool") }).on_hover_text(t("Los elementos se quedan", "Its elements stay")).clicked() {
                        self.delete_selection();
                    }
                }
                Sel::None => {
                    ui.label(egui::RichText::new(t("Selecciona un elemento para editarlo. Arrastra el punto azul de un elemento hasta otro para conectarlos, o hasta un espacio vacío para crear una tarea conectada.", "Select an element to edit it. Drag the blue dot of an element onto another to connect them, or onto empty space to create a connected task.")).weak());
                }
            }
            ui.add_space(8.0);
            ui.separator();
            let issues = self.doc.validate_in(lang());
            ui.label(egui::RichText::new(if issues.is_empty() { t("Sin problemas", "No problems").to_string() } else { tf!("Problemas ({})", "Problems ({})", issues.len()) }).strong());
            for i in issues {
                ui.label(egui::RichText::new(i).color(ui.visuals().warn_fg_color));
            }
            ui.add_space(8.0);
            ui.separator();
            ui.label(egui::RichText::new(t("Elementos", "Elements")).strong());
            for n in &self.doc.nodes {
                let label = if n.name.is_empty() { n.id.clone() } else { n.name.clone() };
                let selected = self.sel == Sel::Node(n.id.clone());
                if ui.selectable_label(selected, format!("{} · {}", label, kind_label(n.kind))).clicked() {
                    self.sel = Sel::Node(n.id.clone());
                }
            }
        });
    }

    /// Lane, pool or subprocess the node sits in.
    /// What an event reacts to; only the triggers BPMN allows on this kind of event.
    fn event_combo(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(n) = self.doc.node(id) else { return };
        if !n.kind.is_event() {
            return;
        }
        let (kind, current) = (n.kind, n.event);
        let mut pick = current;
        egui::ComboBox::from_label(t("Disparador", "Trigger")).selected_text(trigger_label(current)).show_ui(ui, |ui| {
            ui.selectable_value(&mut pick, None, trigger_label(None));
            for t in core::Trigger::ALL.into_iter().filter(|t| t.fits(kind)) {
                ui.selectable_value(&mut pick, Some(t), trigger_label(Some(t)));
            }
        });
        if pick != current {
            self.snapshot();
            if let Err(e) = self.doc.set_event(id, pick) {
                self.undo.pop();
                self.fail(e);
            }
        }
    }

    fn container_combo(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(n) = self.doc.node(id) else { return };
        let current = n.parent.clone().or_else(|| n.lane.clone()).or_else(|| n.pool.clone());
        let mut options: Vec<(Option<String>, String)> = vec![(None, t("(ninguno)", "(none)").into())];
        let shown = |name: &str, id: &str| if name.is_empty() { id.to_string() } else { name.to_string() };
        for p in &self.doc.pools {
            let lanes: Vec<_> = self.doc.lanes.iter().filter(|l| l.pool == p.id).collect();
            if lanes.is_empty() {
                options.push((Some(p.id.clone()), format!("Pool: {}", shown(&p.name, &p.id))));
            }
            for l in lanes {
                options.push((Some(l.id.clone()), tf!("Carril: {} / {}", "Lane: {} / {}", shown(&p.name, &p.id), shown(&l.name, &l.id))));
            }
        }
        for s in self.doc.nodes.iter().filter(|s| s.kind == Kind::SubProcess && s.id != id) {
            options.push((Some(s.id.clone()), tf!("Subproceso: {}", "Subprocess: {}", shown(&s.name, &s.id))));
        }
        let text = options.iter().find(|(o, _)| *o == current).map(|(_, t)| t.clone()).unwrap_or_default();
        let mut pick = current.clone();
        egui::ComboBox::from_label(t("Dentro de", "Inside")).selected_text(text).show_ui(ui, |ui| {
            for (o, t) in options {
                ui.selectable_value(&mut pick, o, t);
            }
        });
        if pick != current {
            self.snapshot();
            if let Err(e) = self.doc.place_in(id, pick.as_deref()) {
                self.undo.pop();
                self.fail(e);
            }
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let (bg, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let view = bg.rect;
        if self.fit_pending {
            self.fit(view);
            self.fit_pending = false;
        }
        painter.rect_filled(view, 0.0, ui.visuals().extreme_bg_color);
        self.pan_and_zoom(ui, &bg, view);
        // Pools and lanes behind everything, then flows, then shapes over the flows' ends.
        let boxes = self.doc.containers();
        self.draw_containers(ui, &painter, view, &boxes);
        let flow_hit = self.draw_flows(ui, &painter, view, &boxes);
        if bg.clicked() {
            self.sel = flow_hit.map(Sel::Flow).unwrap_or(Sel::None);
        }
        let (connect, dropped) = self.draw_nodes(ui, &painter, view, &boxes);
        if let Some(id) = dropped {
            self.drop_node(&id);
        }
        if let Some((src, p)) = connect {
            self.connect_from(&src, p, view);
        }
    }

    /// Pan with drag on empty canvas or scroll; zoom with Ctrl/⌘+scroll or pinch.
    fn pan_and_zoom(&mut self, ui: &egui::Ui, bg: &egui::Response, view: Rect) {
        if bg.dragged() {
            self.pan += bg.drag_delta();
        }
        if bg.hovered() {
            let (scroll, zoom, ptr) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
            self.pan += scroll;
            if zoom != 1.0
                && let Some(p) = ptr
            {
                let before = self.to_world(view, p);
                self.zoom = (self.zoom * zoom).clamp(0.2, 3.0);
                self.pan = p - view.min - vec2(before.0 as f32, before.1 as f32) * self.zoom;
            }
        }
    }

    /// Pools and lanes; their header strip selects them.
    fn draw_containers(&mut self, ui: &egui::Ui, painter: &egui::Painter, view: Rect, boxes: &core::geom::Containers) {
        let vis = ui.visuals();
        let (ink, accent, _) = (vis.text_color(), vis.selection.stroke.color, vis.window_fill);
        let header = (core::geom::HEADER as f32) * self.zoom;
        for (id, r) in boxes.pools.iter().chain(&boxes.lanes) {
            let rect = self.screen_rect(view, *r);
            let strip = Rect::from_min_size(rect.min, vec2(header, rect.height()));
            let name = self.doc.lane(id).map(|l| l.name.clone()).or_else(|| self.doc.pool(id).map(|p| p.name.clone())).unwrap_or_default();
            let lane = self.doc.lane(id).is_some();
            let what = if lane { t("Carril", "Lane") } else { "Pool" };
            let hr = ui.interact(strip, Id::unique(("container", id)), Sense::click());
            hr.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{what} {}", if name.is_empty() { id } else { &name }))
            });
            if hr.clicked() {
                self.sel = Sel::Container(id.clone());
            }
            let selected = self.sel == Sel::Container(id.clone());
            let stroke = Stroke::new(if selected { 2.5 } else { 1.0 }, if selected { accent } else { ink });
            painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
            painter.line_segment([strip.right_top(), strip.right_bottom()], stroke);
            let g = painter.layout_no_wrap(name, FontId::proportional(12.0 * self.zoom), ink);
            let at = pos2(strip.center().x - g.size().y / 2.0, strip.center().y + g.size().x / 2.0);
            painter.add(egui::epaint::TextShape::new(at, g, ink).with_angle(-std::f32::consts::FRAC_PI_2));
        }
    }

    /// Draws every flow; returns the one under the pointer, if any.
    fn draw_flows(&self, ui: &egui::Ui, painter: &egui::Painter, view: Rect, boxes: &core::geom::Containers) -> Option<String> {
        let vis = ui.visuals();
        let (ink, accent, fill) = (vis.text_color(), vis.selection.stroke.color, vis.window_fill);
        let mut flow_hit: Option<(f32, String)> = None;
        let pointer = ui.input(|i| i.pointer.hover_pos());
        for f in &self.doc.flows {
            let Some(pts) = self.doc.route_with(f, boxes) else { continue };
            let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.to_screen(view, x, y)).collect();
            let selected = self.sel == Sel::Flow(f.id.clone());
            let stroke = Stroke::new(if selected { 2.5 } else { 1.5 }, if selected { accent } else { ink });
            if f.message {
                painter.extend(Shape::dashed_line(&pts, stroke, 6.0 * self.zoom, 4.0 * self.zoom));
                painter.circle(pts[0], 3.5 * self.zoom, fill, stroke);
            } else {
                painter.add(Shape::line(pts.clone(), stroke));
            }
            arrow_head(painter, pts[pts.len() - 2], pts[pts.len() - 1], stroke.color, self.zoom);
            if !f.name.is_empty() {
                let m = pts.len() / 2;
                let at = pts[m - 1] + (pts[m] - pts[m - 1]) / 2.0 + vec2(4.0, -4.0);
                painter.text(at, Align2::LEFT_BOTTOM, &f.name, FontId::proportional(11.0 * self.zoom), ink);
            }
            if let Some(p) = pointer {
                let d = pts.windows(2).map(|w| seg_dist(p, w[0], w[1])).fold(f32::MAX, f32::min);
                if d < 6.0 && flow_hit.as_ref().is_none_or(|(best, _)| d < *best) {
                    flow_hit = Some((d, f.id.clone()));
                }
            }
        }
        flow_hit.map(|(_, id)| id)
    }

    /// Draws and handles every node. Returns a connection dragged from the selected node's
    /// handle (source, drop point) and the node whose drag just ended.
    fn draw_nodes(
        &mut self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        view: Rect,
        boxes: &core::geom::Containers,
    ) -> (Option<(String, Pos2)>, Option<String>) {
        let vis = ui.visuals();
        let (ink, accent, fill) = (vis.text_color(), vis.selection.stroke.color, vis.window_fill);
        let mut connect: Option<(String, Pos2)> = None;
        let mut dropped: Option<String> = None;
        // Outer subprocesses first: their children draw, and take clicks, on top.
        let mut order: Vec<usize> = (0..self.doc.nodes.len()).collect();
        order.sort_by_key(|&i| self.doc.depth(&self.doc.nodes[i]));
        for i in order {
            let n = self.doc.nodes[i].clone();
            let expanded = self.doc.is_expanded(&n.id);
            let rect = self.node_rect(view, &n);
            let selected = self.sel == Sel::Node(n.id.clone());
            let label = if n.name.is_empty() { kind_label(n.kind).to_string() } else { n.name.clone() };
            let r = ui.interact(rect, Id::unique(("node", &n.id)), Sense::click_and_drag());
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, format!("{label}, {}", kind_label(n.kind))));
            if r.clicked() || r.drag_started() {
                self.sel = Sel::Node(n.id.clone());
            }
            if r.drag_started() {
                self.snapshot();
                self.drag_boxes = Some(boxes.clone());
            }
            if r.dragged() {
                let d = r.drag_delta() / self.zoom;
                self.doc.translate(&n.id, d.x as f64, d.y as f64);
            }
            if r.drag_stopped() {
                let m = &self.doc.nodes[i];
                let (x, y) = (m.x.unwrap_or(0.0), m.y.unwrap_or(0.0));
                self.doc.translate(&n.id, (x / 10.0).round() * 10.0 - x, (y / 10.0).round() * 10.0 - y);
                dropped = Some(n.id.clone());
            }
            let stroke = Stroke::new(if selected { 2.5 } else { 1.5 } * self.zoom.max(0.6), if selected { accent } else { ink });
            draw_node(painter, rect, &n, &label, if expanded { Color32::TRANSPARENT } else { fill }, ink, stroke, self.zoom, expanded);

            // Connection handle on the selected node: drag it to another node.
            if selected {
                let h = pos2(rect.right() + 12.0, rect.center().y);
                let hr = ui.interact(Rect::from_center_size(h, vec2(14.0, 14.0)), Id::unique(("handle", &n.id)), Sense::drag());
                hr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t("Conectar", "Connect")));
                painter.circle_filled(h, 6.0, accent);
                if hr.dragged()
                    && let Some(p) = hr.interact_pointer_pos()
                {
                    painter.line_segment([h, p], Stroke::new(1.5, accent));
                }
                if hr.drag_stopped()
                    && let Some(p) = hr.interact_pointer_pos()
                {
                    connect = Some((n.id.clone(), p));
                }
            }
        }
        (connect, dropped)
    }

    /// The connection handle was dropped at `p`: connect to the node there, or create a task.
    fn connect_from(&mut self, src: &str, p: Pos2, view: Rect) {
        // Innermost node under the pointer: a child before the subprocess around it.
        let target = self
            .doc
            .nodes
            .iter()
            .filter(|n| n.id != src && self.node_rect(view, n).contains(p))
            .max_by_key(|n| self.doc.depth(n))
            .map(|n| n.id.clone());
        self.snapshot();
        let r = match target {
            Some(t) => {
                // Between pools only message flows are allowed.
                let pool = |id: &str| self.doc.node(id).and_then(|n| self.doc.pool_of(n)).map(String::from);
                let message = pool(src) != pool(&t);
                self.doc.connect(src, &t, "", message).map(Sel::Flow)
            }
            None => {
                // Dropped on empty canvas: create a task there, connected.
                let (x, y) = self.to_world(view, p);
                self.doc.add_node(Kind::Task, "", None, Some((src, ""))).map(|id| {
                    let n = self.doc.nodes.iter_mut().find(|n| n.id == id).expect("just added");
                    (n.x, n.y) = (Some(x - 50.0), Some(y - 40.0));
                    Sel::Node(id)
                })
            }
        };
        match r {
            Ok(s) => self.sel = s,
            Err(e) => self.fail(e),
        }
    }
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (a + ab * t).distance(p)
}

fn arrow_head(painter: &egui::Painter, from: Pos2, to: Pos2, color: Color32, zoom: f32) {
    let dir = (to - from).normalized();
    let side = vec2(-dir.y, dir.x);
    let len = 9.0 * zoom.max(0.6);
    painter.add(Shape::convex_polygon(
        vec![to, to - dir * len + side * len * 0.45, to - dir * len - side * len * 0.45],
        color,
        Stroke::NONE,
    ));
}

#[allow(clippy::too_many_arguments)]
fn draw_node(
    painter: &egui::Painter,
    rect: Rect,
    n: &core::Node,
    label: &str,
    fill: Color32,
    ink: Color32,
    stroke: Stroke,
    zoom: f32,
    expanded: bool,
) {
    let c = rect.center();
    let k = n.kind;
    let font = FontId::proportional(12.0 * zoom);
    if k.is_event() {
        let r = rect.width() / 2.0;
        let w = if k == Kind::EndEvent { stroke.width * 2.2 } else { stroke.width };
        painter.circle(c, r, fill, Stroke::new(w, stroke.color));
        if matches!(k, Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent) {
            painter.circle_stroke(c, r - 3.0 * zoom, Stroke::new(1.0, stroke.color));
        }
        if let Some(t) = n.event {
            if t == core::Trigger::Terminate {
                painter.circle_filled(c, r * 0.6, ink);
            } else {
                painter.text(c, Align2::CENTER_CENTER, t.marker(), FontId::proportional(15.0 * zoom), ink);
            }
        }
    } else if k.is_gateway() {
        let pts = vec![rect.center_top(), rect.right_center(), rect.center_bottom(), rect.left_center()];
        painter.add(Shape::convex_polygon(pts, fill, stroke));
        let s = 8.0 * zoom;
        let mark = Stroke::new(3.0 * zoom, ink);
        match k {
            Kind::ExclusiveGateway => {
                painter.line_segment([c - vec2(s, s), c + vec2(s, s)], mark);
                painter.line_segment([c + vec2(s, -s), c + vec2(-s, s)], mark);
            }
            Kind::ParallelGateway => {
                painter.line_segment([c - vec2(0.0, s * 1.3), c + vec2(0.0, s * 1.3)], mark);
                painter.line_segment([c - vec2(s * 1.3, 0.0), c + vec2(s * 1.3, 0.0)], mark);
            }
            Kind::InclusiveGateway => {
                painter.circle_stroke(c, s * 1.2, Stroke::new(2.5 * zoom, ink));
            }
            _ => {
                painter.circle_stroke(c, s * 1.3, Stroke::new(1.0, ink));
            }
        }
    } else {
        let s = if k == Kind::CallActivity { Stroke::new(stroke.width * 2.0, stroke.color) } else { stroke };
        painter.rect(rect, 10.0 * zoom, fill, s, StrokeKind::Inside);
        if !k.marker().is_empty() {
            painter.text(rect.min + vec2(6.0, 4.0) * zoom, Align2::LEFT_TOP, k.marker(), FontId::proportional(13.0 * zoom), ink);
        }
        if expanded {
            // An open subprocess: name in the top-left corner, children inside.
            painter.text(rect.min + vec2(8.0, 6.0) * zoom, Align2::LEFT_TOP, label, font, ink);
            return;
        }
        if k == Kind::SubProcess {
            painter.text(rect.center_bottom() - vec2(0.0, 4.0 * zoom), Align2::CENTER_BOTTOM, "➕", FontId::proportional(13.0 * zoom), ink);
        }
        let g = painter.layout(label.to_string(), font, ink, rect.width() - 12.0 * zoom);
        painter.galley(c - g.size() / 2.0, g, ink);
        return;
    }
    // Events and gateways carry their label underneath.
    if !n.name.is_empty() {
        let g = painter.layout(label.to_string(), font, ink, 140.0 * zoom);
        painter.galley(pos2(c.x - g.size().x / 2.0, rect.bottom() + 4.0 * zoom), g, ink);
    }
}

impl eframe::App for Editor {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("lang", PREF_TAGS[LANG_PREF.load(Ordering::Relaxed) as usize].into());
    }
}

/// Settings menu: for now, the interface language.
fn settings_menu(ui: &mut egui::Ui) {
    ui.menu_button(t("⚙ Configuración", "⚙ Settings"), |ui| {
        ui.label(egui::RichText::new(t("Idioma", "Language")).strong());
        let mut pref = LANG_PREF.load(Ordering::Relaxed);
        for (i, label) in [t("Según el sistema", "Same as the system"), "Español", "English"].into_iter().enumerate() {
            ui.radio_value(&mut pref, i as u8, label);
        }
        if pref != LANG_PREF.load(Ordering::Relaxed) {
            set_lang_pref(pref);
            ui.ctx().request_repaint();
        }
    });
}

impl Editor {
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();

        // Poll the file once a second for edits made by agents over MCP.
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        self.reload_if_changed();

        // Keyboard shortcuts, unless a text field is being typed in.
        let typing = ctx.egui_wants_keyboard_input();
        let (save, open, undo, redo, del) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::S),
                i.consume_key(Modifiers::COMMAND, Key::O),
                !typing && i.consume_key(Modifiers::COMMAND, Key::Z),
                !typing && i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z),
                !typing && (i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)),
            )
        });
        if save {
            self.save();
        }
        if open {
            self.open_dialog();
        }
        if redo {
            self.redo();
        } else if undo {
            self.undo();
        }
        if del {
            self.delete_selection();
        }

        // Ask before closing with unsaved changes.
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.may_discard() {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| t("Sin guardar", "Unsaved").into());
        let title = format!("{}{name} — bpmn-craft", if self.dirty { "• " } else { "" });
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        // The canvas rect is known only after the side panels; last frame's is close enough
        // for toolbar and palette placement.
        let view =
            ctx.memory(|m| m.data.get_temp::<Rect>(Id::unique("view"))).unwrap_or(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)));
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui, view));
        egui::Panel::left("palette").resizable(false).show(ui, |ui| self.palette(ui, view));
        egui::Panel::right("properties").default_size(260.0).show(ui, |ui| self.properties(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            ctx.memory_mut(|m| m.data.insert_temp(Id::unique("view"), ui.max_rect()));
            self.canvas(ui);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    fn editor() -> Editor {
        let d = core::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/compra.bpmn"))).unwrap();
        Editor { doc: d, ..Editor::default() }
    }

    #[test]
    fn settings_menu_offers_the_three_language_choices() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, e: &mut Editor| e.draw(ui), editor());
        h.run();
        h.get_by_label("⚙ Configuración").click();
        h.run();
        for choice in ["Según el sistema", "Español", "English"] {
            h.get_by_label(choice);
        }
    }

    #[test]
    fn select_on_canvas_then_add_connected_task_then_undo() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, e: &mut Editor| e.draw(ui), editor());
        h.run_steps(3);
        let before = h.state().doc.nodes.len();

        h.get_by_label("Aprobar, Tarea de usuario").click();
        h.run_steps(3);
        assert!(h.state().sel == Sel::Node("a".into()));

        h.get_by_label("📜 Tarea de script").click();
        h.run_steps(3);
        let d = &h.state().doc;
        assert_eq!(d.nodes.len(), before + 1);
        let added = d.nodes.last().unwrap();
        assert_eq!(added.kind, Kind::ScriptTask);
        assert!(d.flows.iter().any(|f| f.source == "a" && f.target == added.id));
        assert!(h.state().dirty);

        h.get_by_label("Deshacer").click();
        h.run_steps(3);
        assert_eq!(h.state().doc.nodes.len(), before);
    }

    #[test]
    fn reloads_agent_edits_but_never_over_unsaved_work() {
        let p = std::env::temp_dir().join(format!("bpmn-craft-reload-{}.bpmn", std::process::id()));
        core::save(&p, &editor().doc).unwrap();
        let mut e = Editor::default();
        e.open(p.clone());
        let n = e.doc.nodes.len();

        // An agent adds a node through the same core API the MCP tools use.
        let agent_edit = |name: &str| {
            std::thread::sleep(std::time::Duration::from_millis(20)); // let the mtime move
            let mut d = core::load(&p).unwrap();
            d.add_node(Kind::Task, name, None, Some(("a", ""))).unwrap();
            core::save(&p, &d).unwrap();
        };
        agent_edit("Del agente");
        e.reload_if_changed();
        assert_eq!(e.doc.nodes.len(), n + 1);

        // With unsaved local changes the disk version waits, and the person is told.
        e.snapshot();
        e.doc.name = "Mío".into();
        agent_edit("Otro");
        e.reload_if_changed();
        assert_eq!(e.doc.name, "Mío");
        assert!(e.status.1);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn pool_and_lane_buttons_then_drop_into_the_other_lane() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, e: &mut Editor| e.draw(ui), editor());
        h.run_steps(3);
        h.get_by_label("➕ Pool").click();
        h.run_steps(3);
        h.get_by_label("➕ Carril").click();
        h.run_steps(3);
        h.get_by_label("➕ Carril").click();
        h.run_steps(3);
        let d = &h.state().doc;
        assert_eq!((d.pools.len(), d.lanes.len()), (1, 2));
        let (l1, l2) = (d.lanes[0].id.clone(), d.lanes[1].id.clone());
        assert!(d.nodes.iter().all(|n| n.lane.as_deref() == Some(l1.as_str())));
        assert!(d.validate().is_empty(), "{:?}", d.validate());
        assert!(h.query_by_label(&format!("Carril {l2}")).is_some());

        // Drag "a" down into the empty second lane: it changes lane and sits inside it.
        let e = h.state_mut();
        let boxes = e.doc.containers();
        let band = boxes.get(&l2).unwrap();
        let a = e.doc.rect(e.doc.node("a").unwrap());
        e.drag_boxes = Some(boxes);
        e.doc.translate("a", 0.0, band.center().1 - a.center().1);
        e.drop_node("a");
        assert_eq!(e.doc.node("a").unwrap().lane.as_deref(), Some(l2.as_str()));
        let lane = e.doc.containers().get(&l2).unwrap();
        let a = e.doc.rect(e.doc.node("a").unwrap());
        assert!(lane.contains(a.x, a.y) && lane.contains(a.right(), a.bottom()), "{a:?} {lane:?}");
    }
}

/// Renders the stills the README demo is assembled from (`scripts/demo.sh`):
/// `cargo test -p bpmn-craft-desktop --release -- --ignored demo_frames`.
#[cfg(test)]
mod demo {
    use super::*;
    use egui_kittest::Harness;
    use std::path::PathBuf;

    const INK: Color32 = Color32::from_rgb(245, 245, 247);
    const MUTED: Color32 = Color32::from_rgb(134, 134, 139);

    fn out(sub: &str) -> PathBuf {
        let dir =
            PathBuf::from(std::env::var("DEMO_OUT").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/demo").into()));
        let dir = dir.join(sub);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn shot(e: Editor, name: &str) {
        let mut h = Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .with_pixels_per_point(2.0)
            .wgpu()
            .build_ui_state(|ui, e: &mut Editor| e.draw(ui), e);
        h.run_steps(4);
        h.render().unwrap().save(out("shots").join(format!("{name}.png"))).unwrap();
    }

    /// Black card with centred lines: (text, size, colour).
    fn card(size: Vec2, lines: &[(&str, f32, Color32)], name: &str) {
        let lines: Vec<(String, f32, Color32)> = lines.iter().map(|(t, s, c)| (t.to_string(), *s, *c)).collect();
        let mut h = Harness::builder().with_size(size).wgpu().build_ui(move |ui| {
            let r = ui.max_rect();
            ui.painter().rect_filled(r, 0.0, Color32::BLACK);
            // Explicit `\n` breaks only, each line centred on its own.
            let galleys: Vec<_> = lines
                .iter()
                .flat_map(|(t, s, c)| {
                    t.split('\n').map(|l| ui.painter().layout_no_wrap(l.to_string(), FontId::proportional(*s), *c)).collect::<Vec<_>>()
                })
                .collect();
            let gap = 14.0;
            let total: f32 = galleys.iter().map(|g| g.size().y).sum::<f32>() + gap * (galleys.len() as f32 - 1.0);
            let mut y = r.center().y - total / 2.0;
            for g in galleys {
                let x = r.center().x - g.size().x / 2.0;
                let h = g.size().y;
                ui.painter().galley(pos2(x, y), g, INK);
                y += h + gap;
            }
        });
        h.run_steps(2);
        h.render().unwrap().save(out("cards").join(format!("{name}.png"))).unwrap();
    }

    #[test]
    #[ignore = "renders demo images with wgpu; run by scripts/demo.sh"]
    fn demo_frames() {
        let version = env!("CARGO_PKG_VERSION");
        let full = core::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/alta-cliente.bpmn"))).unwrap();

        // Frame the finished diagram once, then keep that view while it is built up.
        let mut h = Harness::builder()
            .with_size(vec2(1280.0, 800.0))
            .build_ui_state(|ui, e: &mut Editor| e.draw(ui), Editor { doc: full.clone(), ..Editor::default() });
        h.run_steps(4);
        let (pan, zoom) = (h.state().pan, h.state().zoom);
        let at = |doc: Diagram| Editor { doc, pan, zoom, fit_pending: false, ..Editor::default() };

        // An agent adds the process step by step, as it would through the MCP tools.
        let order = ["s", "rev", "ok", "rech", "e1", "reg", "bien", "e2"];
        let mut steps: Vec<Vec<&str>> = (0..=order.len()).map(|k| order[..k].to_vec()).collect();
        steps.push(order.to_vec()); // the last step adds the message flows
        for (k, keep) in steps.iter().enumerate() {
            let mut d = full.clone();
            let top: Vec<String> = keep.iter().map(|s| s.to_string()).collect();
            let ids: Vec<String> = full.nodes.iter().filter(|n| top.contains(&full.root_of(n).id)).map(|n| n.id.clone()).collect();
            d.nodes.retain(|n| ids.contains(&n.id));
            let last = k + 1 == steps.len();
            d.flows.retain(|f| {
                let ok = |e: &str| ids.iter().any(|i| i == e) || full.pool(e).is_some();
                ok(&f.source) && ok(&f.target) && (!f.message || last)
            });
            shot(at(d), &format!("build_{k:02}"));
        }

        let mut sel = at(full.clone());
        sel.sel = Sel::Node("rev".into());
        shot(sel, "select");
        let mut sub = at(full.clone());
        sub.sel = Sel::Node("reg".into());
        shot(sub, "subprocess");
        let events = core::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/eventos.bpmn"))).unwrap();
        shot(Editor { doc: events, ..Editor::default() }, "events");
        ENGLISH.store(true, Ordering::Relaxed); // only this ignored test runs then: no other test sees it
        let mut sel = at(full.clone());
        sel.sel = Sel::Node("rev".into());
        shot(sel, "english");
        ENGLISH.store(false, Ordering::Relaxed);

        let desk = vec2(1920.0, 1080.0);
        let strip = vec2(1920.0, 170.0);
        let mob = vec2(1080.0, 1920.0);
        let mob_strip = vec2(1080.0, 420.0);
        let v = format!("v{version}");
        card(desk, &[("bpmn-craft", 132.0, INK), ("Procesos BPMN para personas y agentes.", 44.0, MUTED)], "desk_title");
        card(mob, &[("bpmn-craft", 120.0, INK), ("Procesos BPMN\npara personas y agentes.", 52.0, MUTED)], "mob_title");
        let captions = [
            ("agent", "Un agente lo dibuja por MCP.", "Un agente lo dibuja\npor MCP."),
            ("live", "Tú lo editas. Al instante.", "Tú lo editas.\nAl instante."),
            ("lanes", "Pools, carriles y subprocesos.", "Pools, carriles\ny subprocesos."),
        ];
        for (name, desk_text, mob_text) in captions {
            card(strip, &[(desk_text, 60.0, INK)], &format!("desk_{name}"));
            card(mob_strip, &[(mob_text, 76.0, INK)], &format!("mob_{name}"));
        }
        let formats = [("Importa y exporta", 64.0, INK), ("BPMN · Bizagi · Mermaid · Excalidraw · n8n · SVG", 40.0, MUTED)];
        card(desk, &formats, "desk_formats");
        card(mob, &[("Importa y exporta", 84.0, INK), ("BPMN · Bizagi\nMermaid · Excalidraw\nn8n · SVG", 56.0, MUTED)], "mob_formats");
        let end = [
            ("bpmn-craft", 120.0, INK),
            (v.as_str(), 48.0, INK),
            ("Rust · Open source · macOS, Windows y Linux", 36.0, MUTED),
            ("github.com/manfredengler/bpmn-craft", 36.0, MUTED),
        ];
        card(desk, &end, "desk_end");
        card(
            mob,
            &[
                ("bpmn-craft", 120.0, INK),
                (v.as_str(), 60.0, INK),
                ("Rust · Open source\nmacOS, Windows y Linux", 46.0, MUTED),
                ("github.com/manfredengler/\nbpmn-craft", 44.0, MUTED),
            ],
            "mob_end",
        );
    }
}
