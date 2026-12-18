//! bpmn-craft desktop editor: native egui, editing the same `Diagram` the MCP tools edit.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gallery;
mod style;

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

/// Look and feel, kept between runs (eframe storage).
#[derive(Clone, PartialEq, Debug)]
struct Prefs {
    /// 0 follows the system, 1 light, 2 dark.
    theme: u8,
    /// Dots on the canvas, and dropped elements snap to them.
    grid: bool,
    /// A subtle fill per kind of element. Off: shape and icon only, every element in the accent.
    kind_colors: bool,
    /// Index in `ACCENTS`: selection, handles, and the fill when `kind_colors` is off.
    accent: usize,
    /// Keep the file being replaced as a dated version on every save. Off: saving replaces it.
    history: bool,
    /// For the interface, the diagrams and exported SVG. By default the bundled one.
    font: style::Font,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { theme: 0, grid: true, kind_colors: true, accent: 0, history: false, font: style::Font::Bundled }
    }
}

impl Prefs {
    fn encode(&self) -> String {
        format!(
            "theme={} grid={} colors={} accent={} history={} font={}",
            self.theme,
            u8::from(self.grid),
            u8::from(self.kind_colors),
            self.accent,
            u8::from(self.history),
            self.font.encode().replace('%', "%25").replace(' ', "%20")
        )
    }

    fn decode(s: &str) -> Prefs {
        let mut p = Prefs::default();
        for (k, v) in s.split_whitespace().filter_map(|w| w.split_once('=')) {
            if k == "font" {
                p.font = style::Font::decode(&v.replace("%20", " ").replace("%25", "%"));
            }
            match (k, v.parse::<usize>()) {
                ("theme", Ok(n)) if n < 3 => p.theme = n as u8,
                ("grid", Ok(n)) => p.grid = n == 1,
                ("colors", Ok(n)) => p.kind_colors = n == 1,
                ("accent", Ok(n)) if n < ACCENTS.len() => p.accent = n,
                ("history", Ok(n)) => p.history = n == 1,
                _ => {}
            }
        }
        p
    }

    fn accent(&self) -> Color32 {
        ACCENTS[self.accent].2
    }

    /// The outline of an element: the theme's line, tinted with its kind's colour when colours are on.
    fn border(&self, k: Kind, dark: bool) -> Color32 {
        let line = style::tones(dark).line;
        if self.kind_colors && !matches!(k, Kind::TextAnnotation | Kind::Group) {
            line.lerp_to_gamma(kind_color(k), if dark { 0.3 } else { 0.5 })
        } else {
            line
        }
    }

    /// The fill of an element of kind `k` over the canvas fill `base`.
    fn fill(&self, k: Kind, base: Color32, dark: bool) -> Color32 {
        let c = if self.kind_colors { kind_color(k) } else { self.accent() };
        base.lerp_to_gamma(c, if dark { 0.24 } else { 0.1 })
    }
}

const ACCENTS: [(&str, &str, Color32); 5] = [
    ("Azul", "Blue", Color32::from_rgb(37, 99, 235)),
    ("Naranja", "Orange", Color32::from_rgb(234, 88, 12)),
    ("Verde", "Green", Color32::from_rgb(22, 163, 74)),
    ("Violeta", "Violet", Color32::from_rgb(124, 58, 237)),
    ("Rosa", "Pink", Color32::from_rgb(219, 39, 119)),
];

/// Colour family of each kind, shared with the SVG export.
fn kind_color(k: Kind) -> Color32 {
    let [r, g, b] = core::svg::kind_color(k);
    Color32::from_rgb(r, g, b)
}

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_icon(icon),
        ..Default::default()
    };
    let path = std::env::args().nth(1).map(PathBuf::from);
    // Every piece of the editor on its own (see `gallery.rs`).
    if path.as_deref() == Some(Path::new("--gallery")) {
        return eframe::run_native(
            "bpmn-craft: galería",
            options,
            Box::new(|_| Ok(Box::new(gallery::Gallery::new(gallery::Page::Shapes, false)))),
        );
    }
    eframe::run_native(
        "bpmn-craft",
        options,
        Box::new(move |cc| {
            let saved = cc.storage.and_then(|s| s.get_string("lang")).and_then(|t| PREF_TAGS.iter().position(|p| *p == t));
            set_lang_pref(saved.unwrap_or(0) as u8);
            let prefs = cc.storage.and_then(|s| s.get_string("prefs")).map(|s| Prefs::decode(&s)).unwrap_or_default();
            let mut app = Editor { prefs, ..Editor::default() };
            match path {
                Some(p) => app.open(p),
                None => app.new_doc(),
            }
            Ok(Box::new(app))
        }),
    )
}

/// Fonts: the one applied, the installed families once listed, and the picker's search.
#[derive(Default)]
struct Fonts {
    applied: Option<style::Font>,
    system: Option<style::SystemFonts>,
    search: String,
    listing: bool,
}

#[derive(Clone, PartialEq, Debug)]
enum Sel {
    None,
    Node(String),
    /// Two or more nodes.
    Nodes(Vec<String>),
    Flow(String),
    /// A pool or a lane.
    Container(String),
}

const PALETTE: &[(&str, &str, &[Kind])] = &[
    (
        "Eventos",
        "Events",
        &[Kind::StartEvent, Kind::IntermediateThrowEvent, Kind::IntermediateCatchEvent, Kind::BoundaryEvent, Kind::EndEvent],
    ),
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
            Kind::EventSubProcess,
            Kind::Transaction,
            Kind::AdHocSubProcess,
        ],
    ),
    (
        "Compuertas",
        "Gateways",
        &[Kind::ExclusiveGateway, Kind::ParallelGateway, Kind::InclusiveGateway, Kind::ComplexGateway, Kind::EventBasedGateway],
    ),
    ("Datos y notas", "Data and notes", &[Kind::DataObject, Kind::DataStore, Kind::TextAnnotation, Kind::Group]),
];

fn kind_label(k: Kind) -> &'static str {
    match k {
        Kind::StartEvent => t("Inicio", "Start"),
        Kind::EndEvent => t("Fin", "End"),
        Kind::IntermediateThrowEvent => t("Evento intermedio (lanza)", "Intermediate event (throw)"),
        Kind::IntermediateCatchEvent => t("Evento intermedio (espera)", "Intermediate event (catch)"),
        Kind::BoundaryEvent => t("Evento de borde", "Boundary event"),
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
        Kind::EventSubProcess => t("Subproceso de evento", "Event subprocess"),
        Kind::Transaction => t("Transacción", "Transaction"),
        Kind::AdHocSubProcess => t("Subproceso ad hoc", "Ad hoc subprocess"),
        Kind::ComplexGateway => t("Compleja", "Complex"),
        Kind::Group => t("Grupo", "Group"),
        Kind::ExclusiveGateway => t("Exclusiva (XOR)", "Exclusive (XOR)"),
        Kind::ParallelGateway => t("Paralela (AND)", "Parallel (AND)"),
        Kind::InclusiveGateway => t("Inclusiva (OR)", "Inclusive (OR)"),
        Kind::EventBasedGateway => t("Basada en eventos", "Event-based"),
        Kind::DataObject => t("Objeto de datos", "Data object"),
        Kind::DataStore => t("Almacén de datos", "Data store"),
        Kind::TextAnnotation => t("Anotación", "Annotation"),
    }
}

fn repeat_label(r: Option<core::Repeat>) -> &'static str {
    match r {
        None => t("Una vez", "Once"),
        Some(core::Repeat::Loop) => t("Bucle (mientras se cumpla)", "Loop (while it holds)"),
        Some(core::Repeat::Parallel) => t("Varias instancias en paralelo", "Multi-instance, parallel"),
        Some(core::Repeat::Sequential) => t("Varias instancias en secuencia", "Multi-instance, sequential"),
    }
}

fn time_label(k: core::TimeKind) -> &'static str {
    match k {
        core::TimeKind::Duration => t("Duración (espera)", "Duration (wait)"),
        core::TimeKind::Date => t("Fecha y hora", "Date and time"),
        core::TimeKind::Cycle => t("Ciclo (se repite)", "Cycle (repeats)"),
    }
}

fn trigger_label(trigger: Option<core::Trigger>) -> &'static str {
    use core::Trigger::*;
    match trigger {
        None => t("Ninguno", "None"),
        Some(Message) => t("Mensaje", "Message"),
        Some(Timer) => t("Temporizador", "Timer"),
        Some(Signal) => t("Señal", "Signal"),
        Some(Error) => t("Error", "Error"),
        Some(Conditional) => t("Condicional", "Conditional"),
        Some(Terminate) => t("Terminación", "Terminate"),
        Some(Escalation) => t("Escalamiento", "Escalation"),
        Some(Compensation) => t("Compensación", "Compensation"),
        Some(Link) => t("Enlace", "Link"),
        Some(Cancel) => t("Cancelación", "Cancel"),
        Some(Multiple) => t("Múltiple (cualquiera)", "Multiple (any)"),
        Some(ParallelMultiple) => t("Múltiple en paralelo (todos)", "Parallel multiple (all)"),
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
    prefs: Prefs,
    /// The theme and accent the style was last set for.
    applied_theme: Option<(u8, usize)>,
    fonts: Fonts,
    /// Where a Shift+drag area selection started (screen).
    band: Option<Pos2>,
    /// The name being typed on the canvas: element id and the text so far.
    editing: Option<(String, String)>,
    /// The last copy, and how many times it was pasted (each paste lands a step further).
    clip: Option<(Diagram, u32)>,
    /// Where the open file is wrongly written: what was read up to there is what is shown.
    load_issues: Vec<core::Issue>,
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
            prefs: Prefs::default(),
            applied_theme: None,
            fonts: Fonts::default(),
            band: None,
            editing: None,
            clip: None,
            load_issues: Vec::new(),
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

    /// An error from the core, in the editor's language.
    fn oops(&mut self, e: anyhow::Error) {
        self.status = (core::Says::in_lang(&e, lang()), true);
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
        *self = Editor { doc: d, prefs: self.prefs.clone(), fonts: std::mem::take(&mut self.fonts), ..Editor::default() };
        self.say(t(
            "Nuevo diagrama: elige un elemento de la paleta para agregarlo después del seleccionado",
            "New diagram: pick an element from the palette to add it after the selected one",
        ));
    }

    fn open(&mut self, p: PathBuf) {
        match core::load_tolerant(&p) {
            Ok((d, load_issues)) => {
                let warn = if let Some(i) = load_issues.first() {
                    Some(tf!(
                        "{}. Usa «Guardar como…» para guardar lo que se ve en un archivo nuevo.",
                        "{}. Use “Save as…” to save what is shown to a new file.",
                        i.text(lang())
                    ))
                } else {
                    (!d.unsupported.is_empty()).then(|| {
                        tf!("Abierto en solo lectura para este archivo: contiene {} que el editor aún no modela. Usa «Guardar como…» para un archivo nuevo.", "Opened read-only for this file: it contains {} that the editor does not model yet. Use “Save as…” to write a new file.", d.unsupported.join(", "))
                    })
                };
                *self = Editor {
                    doc: d,
                    mtime: mtime(&p),
                    path: Some(p),
                    prefs: self.prefs.clone(),
                    fonts: std::mem::take(&mut self.fonts),
                    load_issues,
                    ..Editor::default()
                };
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
        // An agent may be halfway through writing: show what it wrote well so far.
        if let Ok((d, load_issues)) = core::load_tolerant(&p) {
            self.undo.push(std::mem::replace(&mut self.doc, d));
            self.load_issues = load_issues;
            self.mtime = now;
            if let Sel::Node(id) | Sel::Flow(id) | Sel::Container(id) = &self.sel
                && self.doc.node(id).is_none()
                && !self.doc.flows.iter().any(|f| &f.id == id)
                && self.doc.pool(id).is_none()
                && self.doc.lane(id).is_none()
            {
                self.sel = Sel::None;
            }
            if let Sel::Nodes(v) = &self.sel {
                let still: Vec<String> = v.iter().filter(|id| self.doc.node(id).is_some()).cloned().collect();
                self.set_picked(still);
            }
            self.say(t("Actualizado desde disco (Deshacer vuelve atrás)", "Reloaded from disk (Undo goes back)"));
        }
    }

    fn save_to(&mut self, p: PathBuf) -> bool {
        let same = self.path.as_deref() == Some(p.as_path());
        if same && let Err(e) = core::ensure_editable(&self.doc) {
            self.oops(e);
            return false;
        }
        // A plain `.json` chosen under the n8n filter means n8n, not the internal model.
        let p = match p.to_str() {
            Some(s) if s.to_ascii_lowercase().ends_with(".json") && !s.to_ascii_lowercase().ends_with(".n8n.json") => {
                PathBuf::from(format!("{}.n8n.json", &s[..s.len() - 5]))
            }
            _ => p,
        };
        // The file about to be replaced becomes a version, when asked for.
        if same
            && self.prefs.history
            && let Err(e) = core::history::keep(&p)
        {
            self.fail(tf!("No se pudo guardar la versión anterior: {e}", "Could not keep the previous version: {e}"));
            return false;
        }
        // An SVG names the chosen font, so it looks the same where that font is installed.
        let saved = if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
            std::fs::write(&p, core::svg::write_with(&self.doc, self.prefs.font.family().as_deref())).map_err(anyhow::Error::from)
        } else {
            core::save(&p, &self.doc)
        };
        match saved {
            Ok(()) => {
                let svg = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
                if !svg {
                    self.doc.unsupported.clear(); // the new file holds exactly what we wrote
                    self.load_issues.clear();
                    self.mtime = mtime(&p);
                    self.path = Some(p.clone());
                    self.dirty = false;
                    self.warned_disk_change = false;
                }
                self.say(tf!("Guardado en {}", "Saved to {}", p.display()));
                true
            }
            Err(e) => {
                let e = core::Says::in_lang(&e, lang());
                self.fail(tf!("No se pudo guardar: {e}", "Could not save: {e}"));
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
        if kind == Kind::BoundaryEvent {
            return self.add_boundary();
        }
        self.snapshot();
        // New elements chain after the selected flow element; data and notes link to one too.
        let after = match &self.sel {
            Sel::Node(id) if self.doc.node(id).is_some_and(|n| !n.kind.is_artifact()) => Some(id.clone()),
            _ => None,
        };
        match self.doc.add_node(kind, "", None, after.as_deref().map(|a| (a, ""))) {
            Ok(id) => {
                if after.is_none() {
                    // Middle of the view, moved down past anything already there.
                    let c = self.to_world(view, view.center());
                    let (w, h) = kind.size();
                    let (x, mut y) = (c.0 - w / 2.0, c.1 - h / 2.0);
                    let taken = |y: f64| {
                        self.doc.nodes.iter().filter(|n| n.id != id && !self.doc.is_expanded(&n.id) && n.kind != Kind::Group).any(|n| {
                            let r = self.doc.rect(n);
                            x < r.right() + 10.0 && r.x < x + w + 10.0 && y < r.bottom() + 10.0 && r.y < y + h + 10.0
                        })
                    };
                    for _ in 0..50 {
                        if !taken(y) {
                            break;
                        }
                        y += 30.0;
                    }
                    let n = self.doc.nodes.iter_mut().find(|n| n.id == id).expect("just added");
                    (n.x, n.y) = (Some(x), Some(y));
                }
                self.sel = Sel::Node(id);
            }
            Err(e) => self.oops(e),
        }
    }

    /// A boundary event on the selected activity, interrupting on a timer until changed.
    fn add_boundary(&mut self) {
        let host = match &self.sel {
            Sel::Node(id) if self.doc.node(id).is_some_and(|n| n.kind.is_activity()) => id.clone(),
            _ => {
                self.status = (
                    t(
                        "Selecciona primero la actividad que lleva el evento de borde",
                        "Select the activity the boundary event goes on first",
                    )
                    .into(),
                    true,
                );
                return;
            }
        };
        self.snapshot();
        let r = self.doc.add_node(Kind::BoundaryEvent, "", None, None).and_then(|id| {
            self.doc.attach(&id, &host)?;
            self.doc.set_event(&id, Some(core::Trigger::Timer))?;
            Ok(id)
        });
        match r {
            Ok(id) => self.sel = Sel::Node(id),
            Err(e) => {
                self.undo.pop();
                self.oops(e);
            }
        }
    }

    fn delete_selection(&mut self) {
        let sel = std::mem::replace(&mut self.sel, Sel::None);
        let r = match &sel {
            Sel::Nodes(ids) => {
                self.snapshot();
                // A node inside an earlier removed subprocess is already gone.
                for id in ids {
                    if self.doc.node(id).is_some() {
                        let _ = self.doc.remove_node(id);
                    }
                }
                Ok(())
            }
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
            self.oops(e);
        }
    }

    /// The selected nodes, in the order they were picked.
    fn picked(&self) -> Vec<String> {
        match &self.sel {
            Sel::Node(id) => vec![id.clone()],
            Sel::Nodes(v) => v.clone(),
            _ => vec![],
        }
    }

    fn is_picked(&self, id: &str) -> bool {
        match &self.sel {
            Sel::Node(x) => x == id,
            Sel::Nodes(v) => v.iter().any(|x| x == id),
            _ => false,
        }
    }

    fn set_picked(&mut self, mut v: Vec<String>) {
        self.sel = match v.len() {
            0 => Sel::None,
            1 => Sel::Node(v.remove(0)),
            _ => Sel::Nodes(v),
        };
    }

    /// Selects `id`; with `add` (Shift or ⌘/Ctrl held) toggles it in the current selection.
    /// Every problem: where the file is wrongly written, then the model's own.
    fn issues(&self) -> Vec<core::Issue> {
        let mut v = self.load_issues.clone();
        v.extend(self.doc.check());
        v
    }

    /// Errors (wrongly written) first and in red, apart from warnings (unfinished, advised) in
    /// amber. Clicking one selects what it is about.
    fn issues_panel(&mut self, ui: &mut egui::Ui) {
        let issues = self.issues();
        if issues.is_empty() {
            ui.label(egui::RichText::new(t("Sin problemas", "No problems")).strong());
            return;
        }
        let mut go = None;
        for (sev, title, color) in [
            (core::Severity::Error, t("Errores ({})", "Errors ({})"), ui.visuals().error_fg_color),
            (core::Severity::Warning, t("Advertencias ({})", "Warnings ({})"), ui.visuals().warn_fg_color),
        ] {
            let these: Vec<&core::Issue> = issues.iter().filter(|i| i.severity == sev).collect();
            if these.is_empty() {
                continue;
            }
            ui.label(egui::RichText::new(title.replace("{}", &these.len().to_string())).strong().color(color));
            for i in these {
                let mark = if sev == core::Severity::Error { egui_phosphor::regular::X_CIRCLE } else { egui_phosphor::regular::WARNING };
                let text = egui::RichText::new(format!("{mark} {}", i.text(lang())));
                let text = if sev == core::Severity::Error { text.color(color).strong() } else { text.color(color) };
                if ui.add(egui::Label::new(text).wrap().sense(Sense::click())).clicked() {
                    go = i.subject().map(String::from);
                }
            }
        }
        if let Some(id) = go {
            self.select_subject(&id);
        }
    }

    fn select_subject(&mut self, id: &str) {
        if self.doc.node(id).is_some() {
            self.sel = Sel::Node(id.into());
        } else if self.doc.flows.iter().any(|f| f.id == id) {
            self.sel = Sel::Flow(id.into());
        } else if self.doc.pool(id).is_some() || self.doc.lane(id).is_some() {
            self.sel = Sel::Container(id.into());
        }
    }

    fn pick(&mut self, id: &str, add: bool) {
        if !add {
            self.sel = Sel::Node(id.into());
            return;
        }
        let mut v = self.picked();
        match v.iter().position(|x| x == id) {
            Some(i) => {
                v.remove(i);
            }
            None => v.push(id.into()),
        }
        self.set_picked(v);
    }

    /// Selected nodes not inside another selected one: moving these moves everything once.
    fn movers(&self) -> Vec<String> {
        let picked = self.picked();
        let inside_picked = |n: &core::Node| {
            let mut at = n.parent.as_deref();
            for _ in 0..64 {
                match at {
                    Some(p) if picked.iter().any(|x| x == p) => return true,
                    Some(p) => at = self.doc.node(p).and_then(|q| q.parent.as_deref()),
                    None => return false,
                }
            }
            false
        };
        picked.iter().filter(|id| self.doc.node(id).is_some_and(|n| !inside_picked(n))).cloned().collect()
    }

    /// Copies the selection, also to the system clipboard as diagram JSON. False if nothing is selected.
    fn copy(&mut self, ctx: &egui::Context) -> bool {
        let ids = self.picked();
        if ids.is_empty() {
            return false;
        }
        let clip = self.doc.copy_of(&ids);
        if let Ok(text) = serde_json::to_string(&clip) {
            ctx.copy_text(text);
        }
        self.clip = Some((clip, 0));
        true
    }

    /// Pastes a copy a step down and right of the last one, and selects it.
    fn paste(&mut self, clip: Diagram) {
        if clip.nodes.is_empty() {
            return;
        }
        let n = match &self.clip {
            Some((c, n)) if *c == clip => *n + 1,
            _ => 1,
        };
        self.snapshot();
        let step = 40.0 * f64::from(n);
        let ids = self.doc.paste(&clip, step, step);
        self.clip = Some((clip, n));
        self.set_picked(ids);
    }

    fn align(&mut self, how: core::Align) {
        self.snapshot();
        let ids = self.movers();
        self.doc.align(&ids, how);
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
            Err(e) => self.oops(e),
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
        // Only lanes without sublanes hold nodes.
        let leaf = |id: &String| self.doc.lane(id).is_none() || self.doc.sublanes(id).next().is_none();
        let hit = |list: &[(String, core::Rect)]| list.iter().find(|(i, r)| leaf(i) && r.contains(at.0, at.1)).map(|(i, _)| i.clone());
        hit(&boxes.lanes).or_else(|| hit(&boxes.pools).filter(|p| !self.doc.lanes.iter().any(|l| &l.pool == p)))
    }

    /// After a drag: re-home the node if it was dropped in another lane, pool or subprocess.
    fn drop_node(&mut self, id: &str, boxes: &core::geom::Containers) {
        let Some(n) = self.doc.node(id) else { return };
        if n.kind == Kind::Group {
            return; // drawn around nodes, in no lane
        }
        if let Some(host) = n.attached.as_deref().and_then(|h| self.doc.node(h)) {
            // Back onto the nearest edge of its activity.
            let (r, me) = (self.doc.rect(host), self.doc.rect(n));
            let (cx, cy) = me.center();
            let (x, y) = (cx.clamp(r.x, r.right()), cy.clamp(r.y, r.bottom()));
            let edges = [(x - r.x, r.x, y), (r.right() - x, r.right(), y), (y - r.y, x, r.y), (r.bottom() - y, x, r.bottom())];
            let (_, ex, ey) = edges.into_iter().fold((f64::MAX, x, y), |best, e| if e.0 < best.0 { e } else { best });
            self.doc.translate(id, ex - cx, ey - cy);
            return;
        }
        let current = n.parent.clone().or_else(|| n.lane.clone()).or_else(|| n.pool.clone());
        let target = self.container_at(id, self.doc.center(n), boxes);
        if target == current || (target.is_none() && self.doc.pools.is_empty() && n.parent.is_none()) {
            return;
        }
        if let Err(e) = self.doc.place_in(id, target.as_deref()) {
            self.oops(e);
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
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("bpmn-craft").strong().size(15.0));
            ui.add_space(6.0);
            use egui_phosphor::regular as ph;
            if tool(ui, true, ph::FILE_PLUS, t("Nuevo", "New")).clicked() && self.may_discard() {
                self.new_doc();
            }
            if tool(ui, true, ph::FOLDER_OPEN, t("Abrir…", "Open…")).on_hover_text("⌘/Ctrl+O").clicked() {
                self.open_dialog();
            }
            // The one primary action: filled with the accent.
            let label = t("Guardar", "Save");
            let save = egui::Button::new(egui::RichText::new(format!("{} {label}", ph::FLOPPY_DISK)).color(Color32::WHITE))
                .fill(self.prefs.accent());
            let save = ui.add(save);
            save.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            if save.on_hover_text("⌘/Ctrl+S").clicked() {
                self.save();
            }
            if tool(ui, true, ph::FLOPPY_DISK_BACK, t("Guardar como…", "Save as…"))
                .on_hover_text(t("BPMN, Mermaid, Excalidraw, n8n o SVG", "BPMN, Mermaid, Excalidraw, n8n or SVG"))
                .clicked()
            {
                self.save_as();
            }
            ui.separator();
            if tool(ui, !self.undo.is_empty(), ph::ARROW_COUNTER_CLOCKWISE, t("Deshacer", "Undo")).on_hover_text("⌘/Ctrl+Z").clicked() {
                self.undo();
            }
            if tool(ui, !self.redo.is_empty(), ph::ARROW_CLOCKWISE, t("Rehacer", "Redo")).on_hover_text("⌘/Ctrl+Shift+Z").clicked() {
                self.redo();
            }
            if tool(ui, true, ph::PLUS, "Pool")
                .on_hover_text(t(
                    "Participante. El primero contiene todo lo que ya hay",
                    "Participant. The first one takes in everything already there",
                ))
                .clicked()
            {
                self.snapshot();
                self.sel = Sel::Container(self.doc.add_pool(""));
            }
            if tool(ui, true, ph::PLUS, t("Carril", "Lane"))
                .on_hover_text(t(
                    "En el pool seleccionado, o en el primero (lo crea si no hay)",
                    "In the selected pool, or the first one (created if there is none)",
                ))
                .clicked()
            {
                self.add_lane();
            }
            ui.separator();
            if tool(ui, true, ph::TREE_STRUCTURE, t("Ordenar", "Arrange"))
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
            if tool(ui, true, ph::CORNERS_OUT, t("Ajustar vista", "Fit view")).clicked() {
                self.fit(view);
            }
            ui.separator();
            self.settings_menu(ui);
            self.versions_menu(ui);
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
                section(ui, t(es, en_));
                for &k in *kinds {
                    if palette_row(ui, k, &self.prefs).on_hover_text(hint).clicked() {
                        self.add(k, view);
                    }
                }
                ui.add_space(8.0);
            }
        });
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            section(ui, t("Proceso", "Process"));
            let r = ui.add(egui::TextEdit::singleline(&mut self.doc.name).hint_text(t("Nombre del proceso", "Process name")));
            if r.gained_focus() {
                self.snapshot();
            }
            ui.add_space(8.0);
            match self.sel.clone() {
                Sel::Node(id) => self.node_props(ui, &id),
                Sel::Nodes(ids) => self.multi_props(ui, ids.len()),
                Sel::Flow(id) => self.flow_props(ui, &id),
                Sel::Container(id) => self.container_props(ui, &id),
                Sel::None => {
                    ui.label(egui::RichText::new(t("Selecciona un elemento para editarlo. Arrastra el punto azul de un elemento hasta otro para conectarlos, o hasta un espacio vacío para crear una tarea conectada. Shift+clic o Shift+arrastre en el fondo seleccionan varios.", "Select an element to edit it. Drag the blue dot of an element onto another to connect them, or onto empty space to create a connected task. Shift+click or Shift+drag on the background select several.")).weak());
                }
            }
            ui.add_space(8.0);
            ui.separator();
            self.issues_panel(ui);
            ui.add_space(8.0);
            ui.separator();
            section(ui, t("Elementos", "Elements"));
            let add = ui.input(|i| i.modifiers.shift || i.modifiers.command);
            let mut clicked = None;
            for n in &self.doc.nodes {
                let label = if n.name.is_empty() { n.id.clone() } else { n.name.clone() };
                if ui.selectable_label(self.is_picked(&n.id), format!("{} · {}", label, kind_label(n.kind))).clicked() {
                    clicked = Some(n.id.clone());
                }
            }
            if let Some(id) = clicked {
                self.pick(&id, add);
            }
        });
    }

    fn node_props(&mut self, ui: &mut egui::Ui, id: &str) {
        section(ui, t("Elemento", "Element"));
        ui.label(egui::RichText::new(id).weak());
        let Some(i) = self.doc.nodes.iter().position(|n| n.id == id) else { return };
        let r = ui.add(egui::TextEdit::multiline(&mut self.doc.nodes[i].name).desired_rows(2).hint_text(t("Nombre", "Name")));
        if r.gained_focus() {
            self.snapshot();
        }
        let current = self.doc.nodes[i].kind;
        let mut pick = current;
        egui::ComboBox::from_label(t("Tipo", "Type")).selected_text(kind_label(current)).show_ui(ui, |ui| {
            // Flow elements change among themselves, data and notes among themselves.
            for k in Kind::ALL.into_iter().filter(|k| k.is_artifact() == current.is_artifact()) {
                ui.selectable_value(&mut pick, k, kind_label(k));
            }
        });
        if pick != current {
            self.snapshot();
            if let Err(e) = self.doc.update_node(id, None, Some(pick)) {
                self.undo.pop();
                self.oops(e);
            }
        }
        self.event_combo(ui, id);
        self.expr_editor(ui, id);
        self.detail_props(ui, id);
        self.container_combo(ui, id);
        self.stack_row(ui);
        if ui.button(t("Eliminar elemento", "Delete element")).on_hover_text(t("Supr / Retroceso", "Delete / Backspace")).clicked() {
            self.delete_selection();
        }
    }

    /// Several nodes: line them up, copy or delete them together.
    fn multi_props(&mut self, ui: &mut egui::Ui, count: usize) {
        section(ui, tf!("{} elementos seleccionados", "{} elements selected", count));
        use core::Align::*;
        let rows: [[(&str, core::Align, bool); 2]; 3] = [
            [(t("Alinear en fila", "Align in a row"), Row, true), (t("Alinear en columna", "Align in a column"), Column, true)],
            [(t("Alinear a la izquierda", "Align left"), Left, true), (t("Alinear arriba", "Align top"), Top, true)],
            [(t("Repartir a lo ancho", "Spread across"), SpreadX, count > 2), (t("Repartir a lo alto", "Spread down"), SpreadY, count > 2)],
        ];
        for row in rows {
            ui.horizontal(|ui| {
                for (label, how, on) in row {
                    if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                        self.align(how);
                    }
                }
            });
        }
        ui.label(
            egui::RichText::new(t("Fila y columna siguen al primero que elegiste.", "Row and column follow the first one you picked."))
                .weak(),
        );
        self.stack_row(ui);
        ui.horizontal(|ui| {
            if ui.button(t("Duplicar", "Duplicate")).on_hover_text("⌘/Ctrl+D").clicked() {
                self.duplicate();
            }
            if ui.button(t("Eliminar", "Delete")).on_hover_text(t("Supr / Retroceso", "Delete / Backspace")).clicked() {
                self.delete_selection();
            }
        });
    }

    /// Front, forward, backward, back: which overlapping element is drawn on top.
    fn stack_row(&mut self, ui: &mut egui::Ui) {
        use core::Stack::*;
        ui.horizontal_wrapped(|ui| {
            for (label, keys, to) in [
                (t("Al frente", "To front"), "⌘/Ctrl+Mayús+]", Front),
                (t("Adelante", "Forward"), "⌘/Ctrl+]", Up),
                (t("Atrás", "Backward"), "⌘/Ctrl+[", Down),
                (t("Al fondo", "To back"), "⌘/Ctrl+Mayús+[", Back),
            ] {
                let keys = if lang() == core::Lang::En { keys.replace("Mayús", "Shift") } else { keys.to_string() };
                if ui.button(label).on_hover_text(keys).clicked() {
                    self.restack(to);
                }
            }
        });
    }

    fn restack(&mut self, to: core::Stack) {
        let ids = self.picked();
        if ids.is_empty() {
            return;
        }
        self.snapshot();
        self.doc.restack(&ids, to);
        if self.undo.last() == Some(&self.doc) {
            self.undo.pop(); // nothing moved
        }
    }

    fn duplicate(&mut self) {
        let clip = self.doc.copy_of(&self.picked());
        self.clip = None; // a fresh duplicate lands one step away, not after earlier pastes
        self.paste(clip);
    }

    fn flow_props(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(i) = self.doc.flows.iter().position(|f| f.id == id) else { return };
        let association = self.doc.flows[i].association;
        section(ui, if association { t("Asociación", "Association") } else { t("Flujo", "Flow") });
        let f = &self.doc.flows[i];
        ui.label(egui::RichText::new(tf!("de {} a {}", "from {} to {}", f.source, f.target)).weak());
        let r = ui.add(egui::TextEdit::singleline(&mut self.doc.flows[i].name).hint_text(t("Etiqueta", "Label")));
        if r.gained_focus() {
            self.snapshot();
        }
        if self.doc.flows[i].is_sequence() {
            let r = ui
                .add(
                    egui::TextEdit::singleline(&mut self.doc.flows[i].condition)
                        .hint_text(t("Condición, p. ej. ${monto > 1000}", "Condition, e.g. ${amount > 1000}")),
                )
                .on_hover_text(t("Se guarda como conditionExpression en BPMN", "Saved as conditionExpression in BPMN"));
            if r.gained_focus() {
                self.snapshot();
            }
        }
        let src = self.doc.node(&self.doc.flows[i].source).map(|n| n.kind);
        let can_default =
            src.is_some_and(|k| k.is_activity() || matches!(k, Kind::ExclusiveGateway | Kind::InclusiveGateway | Kind::ComplexGateway));
        if self.doc.flows[i].is_sequence() && can_default {
            let mut on = self.doc.flows[i].default;
            if ui
                .checkbox(&mut on, t("Flujo por defecto", "Default flow"))
                .on_hover_text(t("Se toma cuando ninguna otra condición se cumple", "Taken when no other condition holds"))
                .changed()
            {
                self.snapshot();
                if let Err(e) = self.doc.set_default(id, on) {
                    self.undo.pop();
                    self.oops(e);
                }
            }
        }
        if association {
            let mut dir = self.doc.flows[i].direction;
            let label = |d: Option<core::Direction>| match d {
                None => t("Sin flecha", "No arrow"),
                Some(core::Direction::One) => t("Hacia el destino", "Toward the target"),
                Some(core::Direction::Both) => t("En ambos sentidos", "Both ways"),
            };
            egui::ComboBox::from_label(t("Dirección", "Direction")).selected_text(label(dir)).show_ui(ui, |ui| {
                for d in [None, Some(core::Direction::One), Some(core::Direction::Both)] {
                    ui.selectable_value(&mut dir, d, label(d));
                }
            });
            if dir != self.doc.flows[i].direction {
                self.snapshot();
                self.doc.flows[i].direction = dir;
            }
        }
        if !association {
            let mut message = self.doc.flows[i].message;
            if ui
                .checkbox(&mut message, t("Flujo de mensaje", "Message flow"))
                .on_hover_text(t("Entre pools distintos", "Between different pools"))
                .changed()
            {
                self.snapshot();
                self.doc.flows[i].message = message;
                if message {
                    self.doc.flows[i].condition.clear();
                }
            }
        }
        if ui
            .button(if association { t("Eliminar asociación", "Delete association") } else { t("Eliminar flujo", "Delete flow") })
            .clicked()
        {
            self.delete_selection();
        }
    }

    fn container_props(&mut self, ui: &mut egui::Ui, id: &str) {
        let lane = self.doc.lane(id).is_some();
        section(ui, if lane { t("Carril", "Lane") } else { "Pool" });
        ui.label(egui::RichText::new(id).weak());
        let name = match (self.doc.lanes.iter_mut().find(|l| l.id == id), self.doc.pools.iter_mut().find(|p| p.id == id)) {
            (Some(l), _) => &mut l.name,
            (_, Some(p)) => &mut p.name,
            _ => return,
        };
        let r = ui.add(egui::TextEdit::singleline(name).hint_text(if lane {
            t("Rol o área", "Role or team")
        } else {
            t("Participante", "Participant")
        }));
        if r.gained_focus() {
            self.snapshot();
        }
        ui.horizontal(|ui| {
            if lane
                && tool(ui, true, egui_phosphor::regular::PLUS, t("Subcarril", "Sublane"))
                    .on_hover_text(t(
                        "Divide este carril; el primer subcarril se queda con sus elementos",
                        "Splits this lane; the first sublane keeps its elements",
                    ))
                    .clicked()
            {
                self.snapshot();
                match self.doc.add_sublane("", id) {
                    Ok(sub) => self.sel = Sel::Container(sub),
                    Err(e) => self.oops(e),
                }
            }
            if ui
                .button(if lane { t("Eliminar carril", "Delete lane") } else { t("Eliminar pool", "Delete pool") })
                .on_hover_text(t("Los elementos se quedan", "Its elements stay"))
                .clicked()
            {
                self.delete_selection();
            }
        });
    }

    /// What an event reacts to; only the triggers BPMN allows on this kind of event.
    fn event_combo(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(n) = self.doc.node(id) else { return };
        if !n.kind.is_event() {
            return;
        }
        let current = n.event;
        let mut pick = current;
        egui::ComboBox::from_label(t("Disparador", "Trigger")).selected_text(trigger_label(current)).show_ui(ui, |ui| {
            ui.selectable_value(&mut pick, None, trigger_label(None));
            let n = self.doc.node(id).expect("checked above");
            for t in core::Trigger::ALL.into_iter().filter(|t| self.doc.trigger_allowed(n, *t)) {
                ui.selectable_value(&mut pick, Some(t), trigger_label(Some(t)));
            }
        });
        if pick != current {
            self.snapshot();
            if let Err(e) = self.doc.set_event(id, pick) {
                self.undo.pop();
                self.oops(e);
            }
        }
    }

    /// Boundary host, interrupting, multiple parts, loop and compensation markers, collections.
    fn detail_props(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(n) = self.doc.node(id).cloned() else { return };
        let in_event_sub = n.parent.as_deref().and_then(|p| self.doc.node(p)).is_some_and(|p| p.kind == Kind::EventSubProcess);
        let before = self.doc.clone();
        if n.kind == Kind::BoundaryEvent {
            let hosts: Vec<(String, String)> = self
                .doc
                .nodes
                .iter()
                .filter(|h| h.kind.is_activity())
                .map(|h| (h.id.clone(), if h.name.is_empty() { h.id.clone() } else { h.name.clone() }))
                .collect();
            let mut pick = n.attached.clone().unwrap_or_default();
            let text = hosts.iter().find(|h| h.0 == pick).map(|h| h.1.clone()).unwrap_or_default();
            let label = ui.label(t("Sobre la actividad", "On the activity")).id;
            egui::ComboBox::from_id_salt("host")
                .width(ui.available_width())
                .truncate()
                .selected_text(text)
                .show_ui(ui, |ui| {
                    for (hid, name) in hosts {
                        ui.selectable_value(&mut pick, hid, name);
                    }
                })
                .response
                .labelled_by(label);
            if Some(&pick) != n.attached.as_ref()
                && let Err(e) = self.doc.attach(id, &pick)
            {
                self.oops(e);
            }
        }
        let i = self.doc.nodes.iter().position(|m| m.id == id).expect("checked above");
        if n.kind == Kind::BoundaryEvent || (n.kind == Kind::StartEvent && in_event_sub) {
            ui.checkbox(&mut self.doc.nodes[i].interrupting, t("Interrumpe la actividad", "Interrupts the activity")).on_hover_text(t(
                "Apagado: la actividad sigue y se abre un camino en paralelo (borde punteado)",
                "Off: the activity goes on and a parallel path opens (dashed border)",
            ));
        }
        if n.event.is_some_and(core::Trigger::is_multiple) {
            ui.label(t("Hecho de", "Made of"));
            for part in core::Trigger::ALL.into_iter().filter(|p| p.fits_part(n.kind)) {
                let mut on = n.parts.contains(&part);
                if ui.checkbox(&mut on, trigger_label(Some(part))).changed() {
                    let parts: Vec<core::Trigger> =
                        core::Trigger::ALL.into_iter().filter(|p| if *p == part { on } else { n.parts.contains(p) }).collect();
                    if let Err(e) = self.doc.set_parts(id, &parts) {
                        self.oops(e);
                    }
                }
            }
        }
        if n.kind.is_activity() {
            let mut pick = n.repeat;
            egui::ComboBox::from_label(t("Repetición", "Repeats")).selected_text(repeat_label(pick)).show_ui(ui, |ui| {
                for r in [None, Some(core::Repeat::Loop), Some(core::Repeat::Parallel), Some(core::Repeat::Sequential)] {
                    ui.selectable_value(&mut pick, r, repeat_label(r));
                }
            });
            self.doc.nodes[i].repeat = pick;
            ui.checkbox(&mut self.doc.nodes[i].compensation, t("Compensa a otra actividad", "Compensates another activity")).on_hover_text(
                t(
                    "Deshace lo que hizo otra; se une con una asociación desde un evento de compensación en su borde",
                    "Undoes another one; linked by an association from a compensation event on its border",
                ),
            );
        }
        if n.kind == Kind::DataObject {
            ui.checkbox(&mut self.doc.nodes[i].collection, t("Colección (lista)", "Collection (list)"));
            let io_label = |io: Option<bpmn_craft_core::Io>| match io {
                None => t("Dato del proceso", "Process data"),
                Some(bpmn_craft_core::Io::Input) => t("Entrada del proceso", "Process input"),
                Some(bpmn_craft_core::Io::Output) => t("Salida del proceso", "Process output"),
            };
            let mut io = self.doc.nodes[i].io;
            egui::ComboBox::from_label(t("Rol", "Role")).selected_text(io_label(io)).show_ui(ui, |ui| {
                for v in [None, Some(bpmn_craft_core::Io::Input), Some(bpmn_craft_core::Io::Output)] {
                    ui.selectable_value(&mut io, v, io_label(v));
                }
            });
            self.doc.nodes[i].io = io;
        }
        if matches!(n.kind, Kind::ReceiveTask | Kind::EventBasedGateway) {
            let node = &mut self.doc.nodes[i];
            if ui
                .checkbox(&mut node.instantiate, t("Inicia el proceso", "Starts the process"))
                .on_hover_text(t(
                    "En lugar de un evento de inicio; no lleva flujos de entrada",
                    "Instead of a start event; it has no incoming flows",
                ))
                .changed()
            {
                node.parallel &= node.instantiate;
            }
            if n.kind == Kind::EventBasedGateway && node.instantiate {
                ui.checkbox(&mut node.parallel, t("Espera todos los eventos", "Waits for all events"))
                    .on_hover_text(t("Apagado: sigue el primero que ocurra", "Off: the first one to happen wins"));
            }
        }
        if self.doc != before {
            let after = std::mem::replace(&mut self.doc, before);
            self.snapshot();
            self.doc = after;
        }
        self.detail_texts(ui, i);
    }

    /// Free-text details: a data state and a loop's expressions. Undo snapshots once per edit.
    fn detail_texts(&mut self, ui: &mut egui::Ui, i: usize) {
        let n = &self.doc.nodes[i];
        let mut fields: Vec<TextField> = Vec::new();
        if matches!(n.kind, Kind::DataObject | Kind::DataStore) {
            fields.push((t("Estado", "State"), t("p. ej. aprobado", "e.g. approved"), |n| &mut n.state));
        }
        match n.repeat {
            Some(core::Repeat::Loop) => {
                fields.push((t("Repetir mientras", "Repeat while"), t("p. ej. ${!listo}", "e.g. ${!done}"), |n| &mut n.loop_expr));
            }
            Some(_) => {
                fields.push((t("Cuántas instancias", "How many instances"), t("p. ej. ${items.size()}", "e.g. ${items.size()}"), |n| {
                    &mut n.loop_expr
                }));
                fields.push((t("Termina antes si", "Ends early if"), t("p. ej. ${aprobados >= 2}", "e.g. ${approved >= 2}"), |n| {
                    &mut n.completion
                }));
            }
            None => {}
        }
        for (label, hint, field) in fields {
            let l = ui.label(label).id;
            let r = ui.add(egui::TextEdit::singleline(field(&mut self.doc.nodes[i])).hint_text(hint)).labelled_by(l);
            if r.gained_focus() {
                self.snapshot();
            }
        }
    }

    /// A timer's time or a conditional event's condition.
    fn expr_editor(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(i) = self.doc.nodes.iter().position(|n| n.id == id) else { return };
        let hint = match self.doc.nodes[i].event {
            Some(core::Trigger::Timer) => {
                let current = self.doc.nodes[i].time_kind();
                let mut pick = current;
                egui::ComboBox::from_label(t("Cuándo", "When")).selected_text(time_label(current)).show_ui(ui, |ui| {
                    for k in core::TimeKind::ALL {
                        ui.selectable_value(&mut pick, k, time_label(k));
                    }
                });
                if pick != current {
                    self.snapshot();
                    self.doc.nodes[i].time = Some(pick);
                }
                match pick {
                    core::TimeKind::Duration => t("p. ej. PT15M, P2D", "e.g. PT15M, P2D"),
                    core::TimeKind::Date => t("p. ej. 2026-12-31T09:00:00Z", "e.g. 2026-12-31T09:00:00Z"),
                    core::TimeKind::Cycle => t("p. ej. R/P1D o 0 0 9 * * ?", "e.g. R/P1D or 0 0 9 * * ?"),
                }
            }
            Some(core::Trigger::Conditional) => t("Condición, p. ej. ${saldo > 0}", "Condition, e.g. ${balance > 0}"),
            _ => return,
        };
        let r = ui.add(egui::TextEdit::singleline(&mut self.doc.nodes[i].expr).hint_text(hint));
        if r.gained_focus() {
            self.snapshot();
        }
    }

    /// Lane, pool or subprocess the node sits in. Only lanes without sublanes hold nodes.
    fn container_combo(&mut self, ui: &mut egui::Ui, id: &str) {
        let Some(n) = self.doc.node(id) else { return };
        let current = n.parent.clone().or_else(|| n.lane.clone()).or_else(|| n.pool.clone());
        let mut options: Vec<(Option<String>, String)> = vec![(None, t("(ninguno)", "(none)").into())];
        let shown = |name: &str, id: &str| if name.is_empty() { id.to_string() } else { name.to_string() };
        for p in &self.doc.pools {
            let lanes = self.doc.leaf_lanes(&p.id);
            if lanes.is_empty() {
                options.push((Some(p.id.clone()), format!("Pool: {}", shown(&p.name, &p.id))));
            }
            for l in lanes {
                let mut path = vec![shown(&l.name, &l.id)];
                let mut up = l.parent.as_deref().and_then(|x| self.doc.lane(x));
                while let Some(u) = up.filter(|_| path.len() < 16) {
                    path.insert(0, shown(&u.name, &u.id));
                    up = u.parent.as_deref().and_then(|x| self.doc.lane(x));
                }
                options.push((Some(l.id.clone()), tf!("Carril: {} / {}", "Lane: {} / {}", shown(&p.name, &p.id), path.join(" / "))));
            }
        }
        for s in self.doc.nodes.iter().filter(|s| s.kind.is_subprocess() && s.id != id) {
            options.push((Some(s.id.clone()), tf!("Subproceso: {}", "Subprocess: {}", shown(&s.name, &s.id))));
        }
        let text = options.iter().find(|(o, _)| *o == current).map(|(_, t)| t.clone()).unwrap_or_default();
        let mut pick = current.clone();
        // Lane paths get long: label above, combo across the panel.
        let label = ui.label(t("Dentro de", "Inside")).id;
        egui::ComboBox::from_id_salt("inside")
            .width(ui.available_width())
            .truncate()
            .selected_text(text)
            .show_ui(ui, |ui| {
                for (o, t) in options {
                    ui.selectable_value(&mut pick, o, t);
                }
            })
            .response
            .labelled_by(label);
        if pick != current {
            self.snapshot();
            if let Err(e) = self.doc.place_in(id, pick.as_deref()) {
                self.undo.pop();
                self.oops(e);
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
        if self.prefs.grid {
            self.draw_grid(&painter, view, ui.visuals().text_color());
        }
        if bg.drag_started() && ui.input(|i| i.modifiers.shift) {
            // From where the button went down, not where the drag was first noticed.
            self.band = ui.input(|i| i.pointer.press_origin()).or(bg.interact_pointer_pos());
        }
        self.pan_and_zoom(ui, &bg, view);
        // Pools and lanes behind everything, then flows, then shapes over the flows' ends.
        let boxes = self.doc.containers();
        self.draw_containers(ui, &painter, view, &boxes);
        let flow_hit = self.draw_flows(ui, &painter, view, &boxes);
        if bg.clicked() {
            self.sel = flow_hit.clone().map(Sel::Flow).unwrap_or(Sel::None);
        }
        if bg.double_clicked()
            && let Some(f) = flow_hit
        {
            self.start_editing(&f);
        }
        let (connect, dropped) = self.draw_nodes(ui, &painter, view, &boxes);
        if !dropped.is_empty()
            && let Some(b) = self.drag_boxes.take()
        {
            for id in &dropped {
                self.drop_node(id, &b);
            }
        }
        if let Some((src, p)) = connect {
            self.connect_from(&src, p, view);
        }
        self.area_selection(ui, &painter, &bg, view);
        self.inline_editor(ui, view, &boxes);
    }

    /// Starts typing the name of a node, flow, pool or lane right on the canvas.
    fn start_editing(&mut self, id: &str) {
        let d = &self.doc;
        let name = d
            .node(id)
            .map(|n| n.name.clone())
            .or_else(|| d.flows.iter().find(|f| f.id == id).map(|f| f.name.clone()))
            .or_else(|| d.lane(id).map(|l| l.name.clone()))
            .or_else(|| d.pool(id).map(|p| p.name.clone()));
        if let Some(name) = name {
            self.editing = Some((id.to_string(), name));
        }
    }

    /// Where the name of `id` is typed: over a task, under an event, gateway or data, at a flow's
    /// middle, across a pool or lane's header.
    fn edit_box(&self, view: Rect, boxes: &core::geom::Containers, id: &str) -> Option<Rect> {
        let z = self.zoom;
        if let Some(n) = self.doc.node(id) {
            let r = self.node_rect(view, n);
            let corner = n.kind == Kind::Group || self.doc.is_expanded(id);
            let inside = n.kind.is_activity() || n.kind == Kind::TextAnnotation;
            return Some(if corner {
                Rect::from_min_size(r.min + vec2(4.0, 4.0) * z, vec2(180.0, 24.0))
            } else if inside {
                Rect::from_center_size(r.center(), vec2(r.width().max(140.0), 24.0))
            } else {
                Rect::from_center_size(pos2(r.center().x, r.bottom() + 16.0), vec2(160.0, 24.0))
            });
        }
        if let Some(f) = self.doc.flows.iter().find(|f| f.id == id) {
            let pts = self.doc.route_with(f, boxes)?;
            let m = pts.len() / 2;
            let (a, b) = (self.to_screen(view, pts[m - 1].0, pts[m - 1].1), self.to_screen(view, pts[m].0, pts[m].1));
            return Some(Rect::from_center_size(a + (b - a) / 2.0 - vec2(0.0, 14.0), vec2(160.0, 24.0)));
        }
        let r = self.screen_rect(view, boxes.get(id)?);
        let header = core::geom::HEADER as f32 * z;
        Some(Rect::from_min_size(pos2(r.left() + header + 4.0, r.center().y - 12.0), vec2(200.0, 24.0)))
    }

    /// The text field of an inline rename: Enter or clicking away keeps it, Esc drops it.
    fn inline_editor(&mut self, ui: &mut egui::Ui, view: Rect, boxes: &core::geom::Containers) {
        let Some((id, mut text)) = self.editing.take() else { return };
        let Some(at) = self.edit_box(view, boxes, &id) else { return };
        let field =
            egui::TextEdit::multiline(&mut text).desired_rows(1).desired_width(at.width()).hint_text(t("Nombre", "Name")).return_key(None);
        let r = ui.put(at, field);
        if !r.has_focus() && !r.lost_focus() {
            r.request_focus();
        }
        let (enter, esc) = ui.input(|i| (i.key_pressed(Key::Enter) && !i.modifiers.shift, i.key_pressed(Key::Escape)));
        if esc {
            return;
        }
        // Clicking away takes the keyboard from the field: that keeps the name too.
        if enter || r.lost_focus() {
            let before = self.doc.clone();
            match self.doc.rename(&id, text.trim()) {
                Ok(()) if self.doc != before => {
                    let after = std::mem::replace(&mut self.doc, before);
                    self.snapshot();
                    self.doc = after;
                }
                Ok(()) => {}
                Err(e) => self.oops(e),
            }
            return;
        }
        self.editing = Some((id, text));
    }

    /// Shift+drag on the background: select every node inside the box.
    fn area_selection(&mut self, ui: &egui::Ui, painter: &egui::Painter, bg: &egui::Response, view: Rect) {
        let Some(a) = self.band else { return };
        let b = ui.input(|i| i.pointer.hover_pos()).unwrap_or(a);
        let area = Rect::from_two_pos(a, b);
        let accent = self.prefs.accent();
        painter.rect(area, 0.0, accent.gamma_multiply(0.12), Stroke::new(1.0, accent), StrokeKind::Inside);
        if bg.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
            let ids = self.doc.nodes.iter().filter(|n| area.contains_rect(self.node_rect(view, n))).map(|n| n.id.clone()).collect();
            self.set_picked(ids);
            self.band = None;
        }
    }

    /// Dots every 20 units, the step dropped elements snap to (every other one).
    fn draw_grid(&self, painter: &egui::Painter, view: Rect, ink: Color32) {
        let step = 20.0 * self.zoom;
        if step < 8.0 {
            return;
        }
        let dot = ink.gamma_multiply(0.13);
        let origin = view.min + self.pan;
        let first = |o: f32, lo: f32| lo + (o - lo).rem_euclid(step);
        let mut y = first(origin.y, view.top());
        while y < view.bottom() {
            let mut x = first(origin.x, view.left());
            while x < view.right() {
                painter.circle_filled(pos2(x, y), 1.0, dot);
                x += step;
            }
            y += step;
        }
    }

    /// Pan with drag on empty canvas or scroll; zoom with Ctrl/⌘+scroll or pinch.
    fn pan_and_zoom(&mut self, ui: &egui::Ui, bg: &egui::Response, view: Rect) {
        if bg.dragged() && self.band.is_none() {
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
        let (ink, accent) = (vis.strong_text_color(), self.prefs.accent());
        let tones = style::tones(vis.dark_mode);
        // Lighter than shapes: pools and lanes frame the work, they are not the work.
        let rule = tones.rule.lerp_to_gamma(tones.line, 0.25);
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
            if hr.double_clicked() {
                self.start_editing(id);
            }
            let selected = self.sel == Sel::Container(id.clone());
            let stroke = Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { accent } else { rule });
            painter.rect_filled(strip, 0.0, tones.header);
            // On the edge, so the borders of neighbouring lanes fall on one line.
            painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Middle);
            painter.line_segment([strip.right_top(), strip.right_bottom()], stroke);
            let g = painter.layout_no_wrap(name.clone(), FontId::proportional(12.0 * self.zoom), ink);
            let at = pos2(strip.center().x - g.size().y / 2.0, strip.center().y + g.size().x / 2.0);
            painter.add(egui::epaint::TextShape::new(at, g, ink).with_angle(-std::f32::consts::FRAC_PI_2));
            self.resize_handles(ui, view, id, *r, rect, &name, selected);
        }
    }

    /// Edges to drag: a pool's right edge sets the width of every pool, the bottom edge of a lane
    /// without sublanes (or of a pool without lanes) its height.
    #[allow(clippy::too_many_arguments)]
    fn resize_handles(&mut self, ui: &egui::Ui, view: Rect, id: &str, world: core::Rect, rect: Rect, name: &str, selected: bool) {
        let shown = if name.is_empty() { id } else { name };
        let pool = self.doc.pool(id).is_some();
        let tall = if pool { !self.doc.lanes.iter().any(|l| l.pool == id) } else { self.doc.sublanes(id).next().is_none() };
        let mut edges = Vec::new();
        if pool {
            let e = Rect::from_min_max(pos2(rect.right() - 4.0, rect.top()), pos2(rect.right() + 4.0, rect.bottom()));
            edges.push((e, true, tf!("Ancho de {}", "Width of {}", shown)));
        }
        if tall {
            let e = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 4.0), pos2(rect.right(), rect.bottom() + 4.0));
            edges.push((e, false, tf!("Alto de {}", "Height of {}", shown)));
        }
        for (edge, wide, label) in edges {
            let r = ui.interact(edge, Id::unique(("resize", id, wide)), Sense::drag());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, &label));
            let r = r.on_hover_cursor(if wide { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
            if r.hovered() || r.dragged() || selected {
                let line = if wide { [edge.center_top(), edge.center_bottom()] } else { [edge.left_center(), edge.right_center()] };
                ui.painter().line_segment(line, Stroke::new(3.0, self.prefs.accent().gamma_multiply(0.6)));
            }
            if r.drag_started() {
                self.snapshot();
            }
            if r.dragged()
                && let Some(p) = r.interact_pointer_pos()
            {
                let (x, y) = self.to_world(view, p);
                let done = if wide { self.doc.resize(id, Some(x - world.x), None) } else { self.doc.resize(id, None, Some(y - world.y)) };
                if let Err(e) = done {
                    self.oops(e);
                }
                self.dirty = true;
            }
        }
    }

    /// Draws every flow; returns the one under the pointer, if any.
    fn draw_flows(&self, ui: &egui::Ui, painter: &egui::Painter, view: Rect, boxes: &core::geom::Containers) -> Option<String> {
        let vis = ui.visuals();
        let (ink, accent, fill) = (vis.text_color(), self.prefs.accent(), vis.window_fill);
        // Flows in their own colour (teal), apart from the ink of boxes, pools and lanes.
        let line = if vis.dark_mode { Color32::from_rgb(34, 211, 238) } else { Color32::from_rgb(14, 116, 144) };
        let mut flow_hit: Option<(f32, String)> = None;
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let routed: Vec<(&core::Flow, Vec<(f64, f64)>)> =
            self.doc.flows.iter().filter_map(|f| Some((f, self.doc.route_with(f, boxes)?))).collect();
        let hopped = core::geom::hops(&routed.iter().map(|(_, r)| r.clone()).collect::<Vec<_>>(), 5.0);
        for ((f, _), pts) in routed.iter().zip(hopped) {
            let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.to_screen(view, x, y)).collect();
            let selected = self.sel == Sel::Flow(f.id.clone());
            let stroke = Stroke::new(if selected { 2.0 } else { 1.3 }, if selected { accent } else { line });
            if f.association {
                painter.extend(Shape::dotted_line(&pts, stroke.color, 5.0 * self.zoom, stroke.width * 0.7));
            } else if f.message {
                painter.extend(Shape::dashed_line(&pts, stroke, 6.0 * self.zoom, 4.0 * self.zoom));
                painter.circle(pts[0], 3.5 * self.zoom, fill, stroke);
            } else {
                painter.add(Shape::line(pts.clone(), stroke));
            }
            if !f.association || f.direction.is_some() {
                arrow_head(painter, pts[pts.len() - 2], pts[pts.len() - 1], stroke.color, self.zoom);
            }
            if f.direction == Some(core::Direction::Both) {
                arrow_head(painter, pts[1], pts[0], stroke.color, self.zoom);
            }
            // A conditional flow out of an activity starts with a small diamond, as BPMN draws it.
            if !f.condition.is_empty() && self.doc.node(&f.source).is_some_and(|n| !n.kind.is_gateway()) {
                let dir = (pts[1] - pts[0]).normalized() * 7.0 * self.zoom;
                let side = vec2(-dir.y, dir.x) * 0.6;
                let d = vec![pts[0], pts[0] + dir + side, pts[0] + dir * 2.0, pts[0] + dir - side];
                painter.add(Shape::convex_polygon(d, fill, stroke));
            }
            if f.default {
                // A slash across the start: taken when nothing else holds.
                let dir = (pts[1] - pts[0]).normalized() * self.zoom;
                let (m, side) = (pts[0] + dir * 10.0, vec2(-dir.y, dir.x));
                painter.line_segment([m + side * 6.0 - dir * 4.0, m - side * 6.0 + dir * 4.0], stroke);
            }
            let text = if f.name.is_empty() { &f.condition } else { &f.name };
            if !text.is_empty() {
                let m = pts.len() / 2;
                let at = pts[m - 1] + (pts[m] - pts[m - 1]) / 2.0 + vec2(4.0, -4.0);
                // On a small plate of the canvas colour, so the line never runs through the words.
                let g = painter.layout_no_wrap(text.clone(), FontId::proportional(11.0 * self.zoom), ink);
                let plate = Rect::from_min_size(at - vec2(0.0, g.size().y), g.size()).expand(2.0 * self.zoom);
                painter.rect_filled(plate, 4.0 * self.zoom, vis.extreme_bg_color.gamma_multiply(0.92));
                painter.galley(plate.min + vec2(2.0, 2.0) * self.zoom, g, ink);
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
    ) -> (Option<(String, Pos2)>, Vec<String>) {
        let vis = ui.visuals();
        let accent = self.prefs.accent();
        let mut connect: Option<(String, Pos2)> = None;
        let mut dropped: Vec<String> = Vec::new();
        let issues = self.issues();
        // Groups behind everything, outer subprocesses before their children, boundary events
        // over their activity: later ones draw, and take clicks, on top.
        for i in self.doc.draw_order() {
            let n = self.doc.nodes[i].clone();
            let expanded = self.doc.is_expanded(&n.id);
            let rect = self.node_rect(view, &n);
            let selected = self.is_picked(&n.id);
            let label = if n.name.is_empty() { kind_label(n.kind).to_string() } else { n.name.clone() };
            let r = ui.interact(rect, Id::unique(("node", &n.id)), Sense::click_and_drag());
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, format!("{label}, {}", kind_label(n.kind))));
            if !n.expr.is_empty() {
                r.clone().on_hover_text(&n.expr);
            }
            if r.double_clicked() {
                self.start_editing(&n.id);
            }
            if let Some(moved) = self.node_input(ui, &r, &n.id, boxes) {
                dropped = moved;
            }
            paint_node(painter, vis, &self.prefs, rect, &n, &label, self.zoom, expanded, selected);
            mark_issues(ui, painter, &r, rect, issues.iter().filter(|i| i.subject() == Some(n.id.as_str())), self.zoom);

            // Connection handle on the one selected node: drag it to another node.
            if self.sel == Sel::Node(n.id.clone()) {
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

    /// Click, Shift/⌘-click and drag on a node. Returns the nodes a drag just dropped.
    fn node_input(&mut self, ui: &egui::Ui, r: &egui::Response, id: &str, boxes: &core::geom::Containers) -> Option<Vec<String>> {
        let add = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        if r.clicked() || (r.drag_started() && !self.is_picked(id)) {
            self.pick(id, add);
        }
        if r.drag_started() {
            self.snapshot();
            self.drag_boxes = Some(boxes.clone());
        }
        if r.dragged() {
            let d = r.drag_delta() / self.zoom;
            for m in self.movers() {
                self.doc.translate(&m, d.x as f64, d.y as f64);
            }
        }
        if !r.drag_stopped() {
            return None;
        }
        let movers = self.movers();
        if self.prefs.grid {
            for m in &movers {
                let r = self.doc.rect(self.doc.node(m).expect("being dragged"));
                self.doc.translate(m, (r.x / 10.0).round() * 10.0 - r.x, (r.y / 10.0).round() * 10.0 - r.y);
            }
        }
        Some(movers)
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
            Err(e) => self.oops(e),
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

/// A soft shadow under boxes and events, and a halo in the accent around what is selected.
fn lift(painter: &egui::Painter, rect: Rect, n: &core::Node, solid: bool, halo: Option<Color32>, zoom: f32, dark: bool) {
    let k = n.kind;
    // Gateways and data are not boxes or circles: no shadow that would not follow their shape.
    let round = if k.is_event() {
        rect.width() / 2.0
    } else if k.is_activity() {
        10.0 * zoom
    } else {
        return;
    };
    if solid {
        let shadow = egui::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(if dark { 90 } else { 22 }) };
        painter.add(shadow.as_shape(rect, round));
    }
    if let Some(a) = halo {
        painter.rect_filled(rect.expand(4.0 * zoom.max(0.6)), round + 4.0 * zoom, a.gamma_multiply(0.18));
    }
}

/// A red dot for an error, a smaller amber one for a warning, at the top right; hovering lists them.
fn mark_issues<'a>(
    ui: &egui::Ui,
    painter: &egui::Painter,
    r: &egui::Response,
    rect: Rect,
    mine: impl Iterator<Item = &'a core::Issue>,
    zoom: f32,
) {
    let mine: Vec<&core::Issue> = mine.collect();
    let Some(worst) = mine.iter().map(|i| i.severity).min() else { return };
    let (color, size) = match worst {
        core::Severity::Error => (ui.visuals().error_fg_color, 6.0),
        core::Severity::Warning => (ui.visuals().warn_fg_color, 4.5),
    };
    painter.circle(rect.right_top() + vec2(-2.0, 2.0) * zoom, size * zoom.max(0.6), color, Stroke::new(1.0, ui.visuals().window_fill));
    let text = mine.iter().map(|i| i.text(lang())).collect::<Vec<_>>().join("\n");
    r.clone().on_hover_text(text);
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
    if k == Kind::Group {
        painter.extend(dashed(&outline(rect), stroke, 8.0 * zoom, 4.0 * zoom));
        painter.text(rect.min + vec2(8.0, 6.0) * zoom, Align2::LEFT_TOP, &n.name, font, ink);
        return;
    }
    if k == Kind::TextAnnotation {
        let arm = 12.0 * zoom;
        painter.add(Shape::line(
            vec![rect.left_top() + vec2(arm, 0.0), rect.left_top(), rect.left_bottom(), rect.left_bottom() + vec2(arm, 0.0)],
            stroke,
        ));
        let g = painter.layout(label.to_string(), font, ink, rect.width() - 8.0 * zoom);
        painter.galley(pos2(rect.left() + 6.0 * zoom, c.y - g.size().y / 2.0), g, ink);
        return;
    } else if k == Kind::DataObject {
        let fold = 10.0 * zoom;
        let corner = pos2(rect.right() - fold, rect.top());
        let page = vec![rect.left_top(), corner, pos2(rect.right(), rect.top() + fold), rect.right_bottom(), rect.left_bottom()];
        painter.add(Shape::convex_polygon(page, fill, stroke));
        painter.add(Shape::line(
            vec![corner, pos2(corner.x, corner.y + fold), pos2(rect.right(), rect.top() + fold)],
            Stroke::new(1.0, stroke.color),
        ));
        if let Some(io) = n.io {
            // A process input: a hollow arrow; an output: a filled one.
            let o = rect.left_top() + vec2(5.0, 5.0) * zoom;
            let p = |x: f32, y: f32| o + vec2(x, y) * zoom;
            let arrow = vec![p(0.0, 3.0), p(6.0, 3.0), p(6.0, 0.0), p(12.0, 6.0), p(6.0, 12.0), p(6.0, 9.0), p(0.0, 9.0)];
            let inside = if io == bpmn_craft_core::Io::Input { fill } else { ink };
            // Not convex: filled as two convex pieces, shaft and head.
            painter.add(Shape::convex_polygon(vec![p(0.0, 3.0), p(6.0, 3.0), p(6.0, 9.0), p(0.0, 9.0)], inside, Stroke::NONE));
            painter.add(Shape::convex_polygon(vec![p(6.0, 0.0), p(12.0, 6.0), p(6.0, 12.0)], inside, Stroke::NONE));
            painter.add(Shape::closed_line(arrow, Stroke::new(1.2 * zoom, ink)));
        }
        if n.collection {
            let b = pos2(c.x, rect.bottom() - 4.0 * zoom);
            for dx in [-4.0, 0.0, 4.0] {
                painter.line_segment([b + vec2(dx * zoom, -9.0 * zoom), b + vec2(dx * zoom, 0.0)], Stroke::new(1.5 * zoom, ink));
            }
        }
    } else if k == Kind::DataStore {
        let ry = 7.0 * zoom;
        let rad = vec2(rect.width() / 2.0, ry);
        let (top, bottom) = (pos2(c.x, rect.top() + ry), pos2(c.x, rect.bottom() - ry));
        painter.add(Shape::ellipse_filled(bottom, rad, fill));
        painter.add(Shape::ellipse_stroke(bottom, rad, stroke));
        painter.rect_filled(Rect::from_min_max(pos2(rect.left(), top.y), pos2(rect.right(), bottom.y)), 0.0, fill);
        painter.line_segment([pos2(rect.left(), top.y), pos2(rect.left(), bottom.y)], stroke);
        painter.line_segment([pos2(rect.right(), top.y), pos2(rect.right(), bottom.y)], stroke);
        painter.add(Shape::ellipse_filled(top, rad, fill));
        painter.add(Shape::ellipse_stroke(top, rad, stroke));
    } else if k.is_event() {
        let r = rect.width() / 2.0;
        let w = if k == Kind::EndEvent { stroke.width * 2.2 } else { stroke.width };
        let ring = |rad: f32, s: Stroke| {
            if n.interrupting {
                painter.circle_stroke(c, rad, s);
            } else {
                painter.extend(dashed(&circle_points(c, rad), s, 4.0 * zoom, 3.0 * zoom));
            }
        };
        painter.circle_filled(c, r, fill);
        ring(r, Stroke::new(w, stroke.color));
        if matches!(k, Kind::IntermediateThrowEvent | Kind::IntermediateCatchEvent | Kind::BoundaryEvent) {
            ring(r - 3.0 * zoom, Stroke::new(1.0, stroke.color));
        }
        if let Some(t) = n.event {
            let throws = matches!(k, Kind::IntermediateThrowEvent | Kind::EndEvent);
            draw_trigger(painter, c, r, t, ink, throws, zoom);
        }
    } else if k.is_gateway() {
        let pts = vec![rect.center_top(), rect.right_center(), rect.center_bottom(), rect.left_center()];
        painter.add(Shape::convex_polygon(pts, fill, stroke));
        gateway_mark(painter, c, n, ink, zoom);
    } else {
        let s = if k == Kind::CallActivity { Stroke::new(stroke.width * 2.0, stroke.color) } else { stroke };
        if k == Kind::EventSubProcess {
            painter.rect_filled(rect, 10.0 * zoom, fill);
            painter.extend(dashed(&outline(rect), s, 2.0 * zoom, 3.0 * zoom));
        } else {
            painter.rect(rect, 10.0 * zoom, fill, s, StrokeKind::Inside);
        }
        if k == Kind::Transaction {
            painter.rect_stroke(rect.shrink(4.0 * zoom), 8.0 * zoom, Stroke::new(1.0, stroke.color), StrokeKind::Inside);
        }
        if !k.marker().is_empty() {
            let at = rect.min + vec2(12.5, 12.5) * zoom;
            painter.text(at, Align2::CENTER_CENTER, style::icon(k.marker()), style::icon_font(14.0 * zoom, k == Kind::SendTask), ink);
        }
        if n.instantiate {
            // Starts the process: its marker inside a start event's ring.
            painter.circle_stroke(rect.min + vec2(12.5, 12.5) * zoom, 9.0 * zoom, Stroke::new(1.0, ink));
        }
        activity_markers(painter, rect, n, ink, zoom, expanded);
        if expanded {
            // An open subprocess: name in the top-left corner, children inside.
            painter.text(rect.min + vec2(8.0, 6.0) * zoom, Align2::LEFT_TOP, label, font, ink);
            return;
        }
        let g = painter.layout(label.to_string(), font, ink, rect.width() - 12.0 * zoom);
        painter.galley(c - g.size() / 2.0, g, ink);
        return;
    }
    // Events, gateways and data carry their label underneath, and data its [state].
    let mut below = rect.bottom() + 4.0 * zoom;
    if !n.name.is_empty() {
        let g = painter.layout(label.to_string(), font.clone(), ink, 140.0 * zoom);
        below += g.size().y;
        painter.galley(pos2(c.x - g.size().x / 2.0, rect.bottom() + 4.0 * zoom), g, ink);
    }
    if !n.state.is_empty() {
        let g = painter.layout(format!("[{}]", n.state), FontId::proportional(11.0 * zoom), ink, 140.0 * zoom);
        painter.galley(pos2(c.x - g.size().x / 2.0, below), g, ink);
    }
}

/// A button with a Phosphor icon before its text; assistive technology reads only the text.
fn tool(ui: &mut egui::Ui, enabled: bool, icon: &str, label: &str) -> egui::Response {
    let r = ui.add_enabled(enabled, egui::Button::new(format!("{icon} {label}")));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    r
}

/// A section title: small, semibold and quieter than the content under it.
fn section(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.add_space(2.0);
    ui.label(egui::RichText::new(text.into()).size(11.5).strong().color(ui.visuals().weak_text_color()));
}

/// A labelled text field of a node: label, hint, and the text it edits.
type TextField = (&'static str, &'static str, fn(&mut core::Node) -> &mut String);

/// The symbol inside a gateway's diamond.
fn gateway_mark(painter: &egui::Painter, c: Pos2, n: &core::Node, ink: Color32, zoom: f32) {
    let s = 8.0 * zoom;
    let mark = Stroke::new(3.0 * zoom, ink);
    let cross = |painter: &egui::Painter| {
        painter.line_segment([c - vec2(s, s), c + vec2(s, s)], mark);
        painter.line_segment([c + vec2(s, -s), c + vec2(-s, s)], mark);
    };
    let plus = |painter: &egui::Painter| {
        painter.line_segment([c - vec2(0.0, s * 1.3), c + vec2(0.0, s * 1.3)], mark);
        painter.line_segment([c - vec2(s * 1.3, 0.0), c + vec2(s * 1.3, 0.0)], mark);
    };
    match n.kind {
        Kind::ExclusiveGateway => cross(painter),
        Kind::ParallelGateway => plus(painter),
        Kind::InclusiveGateway => {
            painter.circle_stroke(c, s * 1.2, Stroke::new(2.5 * zoom, ink));
        }
        Kind::ComplexGateway => {
            cross(painter);
            plus(painter);
        }
        _ => {
            // Event-based: a double ring around a pentagon. Starting the process, a single
            // ring; waiting for all its events, a plus in place of the pentagon.
            painter.circle_stroke(c, s * 1.3, Stroke::new(1.0, ink));
            if !n.instantiate {
                painter.circle_stroke(c, s * 1.05, Stroke::new(1.0, ink));
            }
            let inner = if n.parallel { core::Trigger::ParallelMultiple } else { core::Trigger::Multiple };
            draw_trigger(painter, c, s * 1.1, inner, ink, false, zoom * 0.7);
        }
    }
}

/// One row of the palette: the element's own shape, as on the canvas, and its name; the whole
/// row is the button, lit under the pointer.
fn palette_row(ui: &mut egui::Ui, k: Kind, prefs: &Prefs) -> egui::Response {
    let label = kind_label(k);
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::TextStyle::Button.resolve(ui.style()), ui.visuals().text_color());
    let width = ui.available_width().max(galley.size().x + 52.0);
    let (row, r) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let vis = ui.style().interact(&r);
    if r.hovered() || r.is_pointer_button_down_on() {
        ui.painter().rect_filled(row, 7.0, vis.weak_bg_fill);
    }
    palette_icon(ui, Rect::from_min_size(row.min + vec2(6.0, 4.0), vec2(30.0, 20.0)), k, prefs);
    ui.painter().galley(pos2(row.left() + 44.0, row.center().y - galley.size().y / 2.0), galley, ui.visuals().text_color());
    r
}

/// A node as the canvas shows it: its kind's fill and border, the selection, and the lift.
/// The gallery (`gallery.rs`) draws with this too.
#[allow(clippy::too_many_arguments)]
fn paint_node(
    painter: &egui::Painter,
    vis: &egui::Visuals,
    prefs: &Prefs,
    rect: Rect,
    n: &core::Node,
    label: &str,
    zoom: f32,
    expanded: bool,
    selected: bool,
) {
    // Strong text on the tinted fills keeps labels readable (see the contrast test).
    let (ink, accent, dark) = (vis.strong_text_color(), prefs.accent(), vis.dark_mode);
    let line = if selected { accent } else { prefs.border(n.kind, dark) };
    let stroke = Stroke::new(if selected { 2.0 } else { 1.25 } * zoom.max(0.6), line);
    let solid = !expanded && !matches!(n.kind, Kind::TextAnnotation | Kind::Group);
    let body = if solid { prefs.fill(n.kind, vis.window_fill, dark) } else { Color32::TRANSPARENT };
    lift(painter, rect, n, solid, selected.then_some(accent), zoom, dark);
    draw_node(painter, rect, n, label, body, ink, stroke, zoom, expanded);
}

/// A small copy of how `k` looks on the canvas, for the palette.
fn palette_icon(ui: &egui::Ui, area: Rect, k: Kind, prefs: &Prefs) {
    let vis = ui.visuals();
    let (w, h) = k.size();
    let (w, h) = if k == Kind::Group { (100.0, 70.0) } else { (w, h) };
    let zoom = (area.width() / w as f32).min(area.height() / h as f32);
    let rect = Rect::from_center_size(area.center(), vec2(w as f32, h as f32) * zoom);
    let n = core::Node::new("", k, "");
    let fill =
        if matches!(k, Kind::TextAnnotation | Kind::Group) { Color32::TRANSPARENT } else { prefs.fill(k, vis.window_fill, vis.dark_mode) };
    let ink = vis.strong_text_color();
    draw_node(ui.painter(), rect, &n, "", fill, ink, Stroke::new(1.0, prefs.border(k, vis.dark_mode)), zoom.max(0.5), false);
}

/// A rectangle's outline as a closed path, for dashed borders.
fn outline(r: Rect) -> Vec<Pos2> {
    vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()]
}

fn circle_points(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..=48).map(|i| c + Vec2::angled(i as f32 / 48.0 * std::f32::consts::TAU) * r).collect()
}

fn dashed(path: &[Pos2], stroke: Stroke, dash: f32, gap: f32) -> Vec<Shape> {
    Shape::dashed_line(path, stroke, dash, gap)
}

/// An event's trigger symbol. The newer ones are drawn, not typed: no font has them all.
/// Throwing events (intermediate throw, end) fill theirs.
fn draw_trigger(painter: &egui::Painter, c: Pos2, r: f32, t: core::Trigger, ink: Color32, throws: bool, zoom: f32) {
    use core::Trigger::*;
    let line = Stroke::new(1.5 * zoom, ink);
    let fill = if throws { ink } else { Color32::TRANSPARENT };
    let at = |pts: &[(f32, f32)]| -> Vec<Pos2> { pts.iter().map(|&(x, y)| c + vec2(x, y) * r).collect() };
    let poly = |pts: &[(f32, f32)]| painter.add(Shape::convex_polygon(at(pts), fill, line));
    match t {
        Terminate => {
            painter.circle_filled(c, r * 0.6, ink);
        }
        Escalation => {
            poly(&[(0.0, -0.55), (0.0, 0.15), (-0.35, 0.45)]);
            poly(&[(0.0, -0.55), (0.35, 0.45), (0.0, 0.15)]);
        }
        Compensation => {
            poly(&[(-0.5, 0.0), (0.0, -0.3), (0.0, 0.3)]);
            poly(&[(0.0, 0.0), (0.45, -0.3), (0.45, 0.3)]);
        }
        Link => {
            poly(&[(-0.45, -0.14), (0.05, -0.14), (0.05, 0.14), (-0.45, 0.14)]);
            poly(&[(0.05, -0.36), (0.45, 0.0), (0.05, 0.36)]);
        }
        Cancel => {
            let w = Stroke::new(3.0 * zoom, ink);
            painter.line_segment([c + vec2(-0.35, -0.35) * r, c + vec2(0.35, 0.35) * r], w);
            painter.line_segment([c + vec2(0.35, -0.35) * r, c + vec2(-0.35, 0.35) * r], w);
        }
        Multiple => {
            let pts: Vec<(f32, f32)> = (0..5)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
                    (0.5 * a.cos(), 0.5 * a.sin() + 0.04)
                })
                .collect();
            poly(&pts);
        }
        ParallelMultiple => {
            poly(&[(-0.13, -0.48), (0.13, -0.48), (0.13, 0.48), (-0.13, 0.48)]);
            poly(&[(-0.48, -0.13), (0.48, -0.13), (0.48, 0.13), (-0.48, 0.13)]);
        }
        _ => {
            painter.text(c, Align2::CENTER_CENTER, style::icon(t.marker()), style::icon_font(r, throws), ink);
        }
    }
}

/// Markers along an activity's bottom edge: loop or multi-instance, collapsed `+`, ad hoc `~`,
/// compensation.
fn activity_markers(painter: &egui::Painter, rect: Rect, n: &core::Node, ink: Color32, zoom: f32, expanded: bool) {
    let k = n.kind;
    let mut marks: Vec<u8> = Vec::new(); // l loop, p parallel, s sequential, + collapsed, ~ ad hoc, c compensation
    marks.extend(n.repeat.map(|r| match r {
        core::Repeat::Loop => b'l',
        core::Repeat::Parallel => b'p',
        core::Repeat::Sequential => b's',
    }));
    if k.is_subprocess() && !expanded {
        marks.push(b'+');
    }
    if k == Kind::AdHocSubProcess {
        marks.push(b'~');
    }
    if n.compensation {
        marks.push(b'c');
    }
    let (size, line) = (14.0 * zoom, Stroke::new(1.5 * zoom, ink));
    let x0 = rect.center().x - (marks.len() as f32 * size) / 2.0 + size / 2.0;
    for (i, m) in marks.into_iter().enumerate() {
        let c = pos2(x0 + i as f32 * size, rect.bottom() - 10.0 * zoom);
        let h = 5.0 * zoom;
        match m {
            b'l' => {
                let pts: Vec<Pos2> =
                    (0..=20).map(|j| c + Vec2::angled((-0.3 + j as f32 / 20.0 * 1.6) * std::f32::consts::PI) * h).collect();
                let end = pts[0];
                painter.add(Shape::line(pts, line));
                painter.line_segment([end, end + vec2(-3.0, -1.0) * zoom], line);
                painter.line_segment([end, end + vec2(1.0, -3.5) * zoom], line);
            }
            b'p' => (-1..=1).for_each(|d| {
                painter.line_segment([c + vec2(d as f32 * 3.5 * zoom, -h), c + vec2(d as f32 * 3.5 * zoom, h)], line);
            }),
            b's' => (-1..=1).for_each(|d| {
                painter.line_segment([c + vec2(-h, d as f32 * 3.5 * zoom), c + vec2(h, d as f32 * 3.5 * zoom)], line);
            }),
            b'+' => {
                painter.rect_stroke(Rect::from_center_size(c, vec2(2.0 * h, 2.0 * h)), 0.0, Stroke::new(1.0, ink), StrokeKind::Inside);
                painter.line_segment([c - vec2(h * 0.6, 0.0), c + vec2(h * 0.6, 0.0)], line);
                painter.line_segment([c - vec2(0.0, h * 0.6), c + vec2(0.0, h * 0.6)], line);
            }
            b'~' => {
                painter.text(c, Align2::CENTER_CENTER, "~", FontId::proportional(16.0 * zoom), ink);
            }
            _ => draw_trigger(painter, c, h * 2.0, core::Trigger::Compensation, ink, false, zoom),
        }
    }
}

impl eframe::App for gallery::Gallery {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        gallery::Gallery::ui(self, ui);
    }
}

impl eframe::App for Editor {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("lang", PREF_TAGS[LANG_PREF.load(Ordering::Relaxed) as usize].into());
        storage.set_string("prefs", self.prefs.encode());
    }
}

impl Editor {
    /// Settings: language, theme, grid, and how elements are coloured.
    fn settings_menu(&mut self, ui: &mut egui::Ui) {
        // Open until a click outside: picking a font or a colour shows the result with the menu still there.
        let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let label = t("Configuración", "Settings");
        let (r, _) = egui::containers::menu::MenuButton::new(format!("{} {label}", egui_phosphor::regular::GEAR_SIX)).config(config).ui(ui, |ui| {
            section(ui, t("Idioma", "Language"));
            let mut pref = LANG_PREF.load(Ordering::Relaxed);
            for (i, label) in [t("Según el sistema", "Same as the system"), "Español", "English"].into_iter().enumerate() {
                ui.radio_value(&mut pref, i as u8, label);
            }
            if pref != LANG_PREF.load(Ordering::Relaxed) {
                set_lang_pref(pref);
                ui.ctx().request_repaint();
            }
            ui.separator();
            section(ui, t("Tema", "Theme"));
            for (i, label) in [t("Como el sistema", "Like the system"), t("Claro", "Light"), t("Oscuro", "Dark")].into_iter().enumerate() {
                ui.radio_value(&mut self.prefs.theme, i as u8, label);
            }
            ui.separator();
            section(ui, t("Archivo", "File"));
            ui.checkbox(&mut self.prefs.history, t("Guardar versiones anteriores", "Keep earlier versions")).on_hover_text(t(
                "Cada vez que guardas, la versión que se reemplaza queda en .bpmn-craft-history junto al archivo. Apagado: guardar reemplaza el archivo.",
                "Each save keeps the version it replaces in .bpmn-craft-history next to the file. Off: saving replaces the file.",
            ));
            ui.separator();
            self.font_picker(ui);
            ui.separator();
            section(ui, t("Lienzo", "Canvas"));
            ui.checkbox(&mut self.prefs.grid, t("Grilla y ajuste a ella", "Grid, and snap to it"));
            ui.checkbox(&mut self.prefs.kind_colors, t("Un color suave por tipo de elemento", "A soft colour per kind of element")).on_hover_text(t(
                "Inicio verde, fin rojo, intermedios ámbar, tareas azul, subprocesos violeta, compuertas amarillo, datos verde azulado. Apagado: solo forma e ícono, todo en el color principal.",
                "Start green, end red, intermediate amber, tasks blue, subprocesses violet, gateways yellow, data teal. Off: shape and icon only, everything in the main colour.",
            ));
            section(ui, t("Color principal", "Main colour"));
            for (i, (es, en_, c)) in ACCENTS.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 6.0, *c);
                    ui.radio_value(&mut self.prefs.accent, i, t(es, en_));
                });
            }
        });
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    }

    /// The bundled font (default), an installed family or a font file.
    fn font_picker(&mut self, ui: &mut egui::Ui) {
        section(ui, t("Tipografía", "Font"));
        let current = match &self.prefs.font {
            style::Font::Bundled => t("Predeterminada", "Default").to_string(),
            style::Font::System(name) => name.clone(),
            style::Font::File(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        };
        ui.label(current);
        ui.horizontal(|ui| {
            if ui.add_enabled(self.prefs.font != style::Font::Bundled, egui::Button::new(t("Predeterminada", "Default"))).clicked() {
                self.prefs.font = style::Font::Bundled;
            }
            if ui.selectable_label(self.fonts.listing, t("Del sistema…", "Installed…")).clicked() {
                self.fonts.listing = !self.fonts.listing;
            }
            if ui.button(t("Desde archivo…", "From a file…")).clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter(t("Tipografías", "Fonts"), &["ttf", "otf", "ttc"]).pick_file()
            {
                self.prefs.font = style::Font::File(p);
            }
        });
        if !self.fonts.listing {
            return;
        }
        let lib = self.fonts.system.get_or_insert_with(style::SystemFonts::load);
        let search = self.fonts.search.to_lowercase();
        let names: Vec<String> = lib.names.iter().filter(|n| n.to_lowercase().contains(&search)).cloned().collect();
        ui.add(egui::TextEdit::singleline(&mut self.fonts.search).hint_text(t("Buscar tipografía", "Search fonts")));
        egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
            for name in names {
                let on = self.prefs.font == style::Font::System(name.clone());
                if ui.selectable_label(on, &name).clicked() {
                    self.prefs.font = style::Font::System(name);
                }
            }
        });
    }

    /// Earlier versions of the open file, newest first: picking one brings it back as unsaved
    /// changes, so it can be undone or saved over the current one.
    fn versions_menu(&mut self, ui: &mut egui::Ui) {
        let Some(path) = self.path.clone() else { return };
        let versions = core::history::list(&path);
        if versions.is_empty() {
            return;
        }
        ui.menu_button(tf!("Versiones ({})", "Versions ({})", versions.len()), |ui| {
            ui.label(egui::RichText::new(t("Restaurar una versión anterior", "Restore an earlier version")).strong());
            for v in versions.iter().take(30) {
                let name = v.file_name().unwrap_or_default().to_string_lossy();
                let when = name.split(' ').take(2).collect::<Vec<_>>().join(" ");
                if ui.button(format!("{when} (UTC)")).clicked() {
                    match core::load(v) {
                        Ok(d) => {
                            self.snapshot();
                            self.doc = d;
                            self.sel = Sel::None;
                            self.say(t("Versión restaurada: guarda para quedarte con ella", "Version restored: save to keep it"));
                        }
                        Err(e) => self.oops(e),
                    }
                    ui.close();
                }
            }
        });
    }

    /// Applies the theme, accent and font settings when they change.
    fn apply_theme(&mut self, ctx: &egui::Context) {
        let look = (self.prefs.theme, self.prefs.accent);
        if self.applied_theme != Some(look) {
            ctx.set_theme(match self.prefs.theme {
                1 => egui::ThemePreference::Light,
                2 => egui::ThemePreference::Dark,
                _ => egui::ThemePreference::System,
            });
            style::apply(ctx, self.prefs.accent());
            self.applied_theme = Some(look);
        }
        if self.fonts.applied.as_ref() != Some(&self.prefs.font) {
            if let Err(e) = style::install(ctx, &self.prefs.font, &mut self.fonts.system) {
                self.fail(tf!(
                    "No se pudo cargar la tipografía {e}; se usa la predeterminada",
                    "Could not load the font {e}; using the default one"
                ));
                self.prefs.font = style::Font::Bundled;
            }
            self.fonts.applied = Some(self.prefs.font.clone());
        }
    }

    /// Copy, cut, paste, duplicate, select all and Escape, unless a text field has the keyboard.
    fn selection_keys(&mut self, ctx: &egui::Context) {
        let (events, all, dup, esc) = ctx.input_mut(|i| {
            (
                i.events.clone(),
                i.consume_key(Modifiers::COMMAND, Key::A),
                i.consume_key(Modifiers::COMMAND, Key::D),
                i.key_pressed(Key::Escape),
            )
        });
        let stack = ctx.input_mut(|i| {
            let shift = Modifiers::COMMAND | Modifiers::SHIFT;
            [
                (i.consume_key(shift, Key::CloseBracket), core::Stack::Front),
                (i.consume_key(shift, Key::OpenBracket), core::Stack::Back),
                (i.consume_key(Modifiers::COMMAND, Key::CloseBracket), core::Stack::Up),
                (i.consume_key(Modifiers::COMMAND, Key::OpenBracket), core::Stack::Down),
            ]
            .into_iter()
            .find_map(|(hit, to)| hit.then_some(to))
        });
        if let Some(to) = stack {
            self.restack(to);
        }
        // Consumed, so the field this opens does not take the same Enter as "done".
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2) | i.consume_key(Modifiers::NONE, Key::Enter)) {
            match self.sel.clone() {
                Sel::Node(id) | Sel::Flow(id) | Sel::Container(id) => self.start_editing(&id),
                _ => {}
            }
        }
        for e in events {
            match e {
                egui::Event::Copy => {
                    self.copy(ctx);
                }
                egui::Event::Cut => {
                    if self.copy(ctx) {
                        self.delete_selection();
                    }
                }
                // Only diagram JSON (what Copy puts there); other text is not ours to paste.
                egui::Event::Paste(text) => {
                    if let Ok(clip) = serde_json::from_str::<Diagram>(&text) {
                        self.paste(clip);
                    }
                }
                _ => {}
            }
        }
        if all {
            self.set_picked(self.doc.nodes.iter().map(|n| n.id.clone()).collect());
        }
        if dup && !self.picked().is_empty() {
            self.duplicate();
        }
        if esc {
            self.sel = Sel::None;
        }
    }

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
        if !typing {
            self.selection_keys(&ctx);
        }
        self.apply_theme(&ctx);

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
        // More air around the panels than egui's default.
        let base = egui::Frame::side_top_panel(ui.style());
        let frame = |x: i8, y: i8| base.inner_margin(egui::Margin::symmetric(x, y));
        egui::Panel::top("toolbar").frame(frame(12, 8)).show(ui, |ui| self.toolbar(ui, view));
        egui::Panel::left("palette").resizable(false).frame(frame(8, 10)).show(ui, |ui| self.palette(ui, view));
        egui::Panel::right("properties").default_size(260.0).frame(frame(14, 10)).show(ui, |ui| self.properties(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            ctx.memory_mut(|m| m.data.insert_temp(Id::unique("view"), ui.max_rect()));
            self.canvas(ui);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is wrongly written; warnings (unfinished, advised) are expected mid-edit.
    fn errors(d: &Diagram) -> Vec<String> {
        d.check().into_iter().filter(|i| i.severity == core::Severity::Error).map(|i| i.es).collect()
    }
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    fn editor() -> Editor {
        let d = core::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/compra.bpmn"))).unwrap();
        Editor { doc: d, ..Editor::default() }
    }

    /// Widgets outside the canvas that stick out of the window sideways, or a properties panel pushed wider
    /// than it should be: text that does not fit.
    fn overflows(h: &Harness<'_, Editor>, size: Vec2, what: &str) -> Vec<String> {
        let view: Rect = h.ctx.memory(|m| m.data.get_temp(Id::unique("view"))).expect("canvas drawn");
        // Panels scroll up and down, so only sideways is an overflow.
        let window = Rect::from_x_y_ranges(-0.5..=size.x + 0.5, f32::MIN..=f32::MAX);
        let mut bad: Vec<String> = h
            .query_all_by(|_| true)
            .filter(|n| n.accesskit_node().bounding_box().is_some())
            .map(|n| (n.rect(), n.accesskit_node().label().unwrap_or_default()))
            .filter(|(r, _)| !view.contains(r.center()) && r.width() > 0.0 && !window.contains_rect(*r))
            .map(|(r, l)| format!("{what}: «{l}» sale por el costado en {r:?}"))
            .collect();
        if view.right() < size.x - 420.0 {
            bad.push(format!("{what}: el panel de propiedades se ensanchó a {} px", size.x - view.right()));
        }
        bad
    }

    /// Every panel, in both languages, for every kind of element and flow: nothing overflows.
    /// Ignored because it switches the language for the whole process; CI runs it on its own.
    #[test]
    #[ignore = "switches the UI language; run alone: cargo test -p bpmn-craft-desktop -- --ignored no_text_overflows"]
    fn no_text_overflows() {
        let size = vec2(800.0, 600.0);
        let mut doc = core::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/catalogo.bpmn"))).unwrap();
        // An error and a warning, so the problem list is checked too.
        let (_, load_issues) =
            core::parse_tolerant(Path::new("x.bpmn"), "<bpmn:definitions><bpmn:process id=\"p\"><bpmn:task id=\"a\" <<").unwrap();
        doc.nodes.iter_mut().find(|n| n.kind == Kind::UserTask).unwrap().name.clear();
        let mut sels: Vec<Sel> = vec![Sel::None, Sel::Nodes(doc.nodes.iter().take(3).map(|n| n.id.clone()).collect())];
        sels.extend(doc.nodes.iter().map(|n| Sel::Node(n.id.clone())));
        sels.extend(doc.flows.iter().map(|f| Sel::Flow(f.id.clone())));
        sels.extend(doc.pools.iter().map(|p| Sel::Container(p.id.clone())).chain(doc.lanes.iter().map(|l| Sel::Container(l.id.clone()))));
        let mut bad = Vec::new();
        for english in [false, true] {
            ENGLISH.store(english, Ordering::Relaxed);
            let mut h = Harness::builder().with_size(size).build_ui_state(
                |ui, e: &mut Editor| e.draw(ui),
                Editor { doc: doc.clone(), load_issues: load_issues.clone(), ..Editor::default() },
            );
            for sel in &sels {
                h.state_mut().sel = sel.clone();
                h.run_steps(3);
                bad.extend(overflows(&h, size, &format!("{} {sel:?}", if english { "en" } else { "es" })));
            }
            h.get_by_label(t("Configuración", "Settings")).click();
            h.run_steps(3);
            bad.extend(overflows(&h, size, "configuración"));
        }
        ENGLISH.store(false, Ordering::Relaxed);
        bad.dedup();
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Settings → Font: installed families are listed and searchable, one is applied to the
    /// whole editor, and "Default" brings back the bundled font.
    #[test]
    fn a_system_font_is_picked_and_the_default_comes_back() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, e: &mut Editor| e.draw(ui), editor());
        h.run();
        // Searched down to one Latin name: the test harness has no fallback for other scripts.
        let lib = style::SystemFonts::load();
        // A plain text family: a math or symbol font changes the menu's layout under the clicks.
        let common = ["Helvetica", "Arial", "DejaVu Sans", "Liberation Sans", "Segoe UI"];
        let Some(first) = common
            .iter()
            .map(|c| c.to_string())
            .find(|c| lib.names.contains(c))
            .or_else(|| lib.names.iter().find(|n| n.is_ascii()).cloned())
        else {
            return; // a machine without fonts has nothing to list
        };
        h.state_mut().fonts.system = Some(lib);
        h.state_mut().fonts.search = first.clone();
        h.get_by_label("Configuración").click();
        h.run();
        h.get_by_label("Del sistema…").click();
        h.run_steps(2);
        h.get_by_label(&first).click();
        h.run_steps(2);
        assert_eq!(h.state().prefs.font, style::Font::System(first.clone()));
        assert_eq!(h.state().fonts.applied, Some(style::Font::System(first)));
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Predeterminada").click();
        h.run_steps(2);
        assert_eq!(h.state().fonts.applied, Some(style::Font::Bundled));
    }

    #[test]
    fn settings_menu_offers_the_three_language_choices() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, e: &mut Editor| e.draw(ui), editor());
        h.run();
        h.get_by_label("Configuración").click();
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

        h.get_by_label("Tarea de script").click();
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

    type H = Harness<'static, Editor>;

    fn h_new(e: Editor) -> H {
        // Frames a sixtieth of a second apart, as on screen: double clicks need it.
        let mut h =
            Harness::builder().with_size(vec2(1280.0, 800.0)).with_step_dt(1.0 / 60.0).build_ui_state(|ui, e: &mut Editor| e.draw(ui), e);
        h.run_steps(3);
        h
    }

    fn pointer(h: &H, p: Pos2, pressed: bool) {
        pointer_with(h, p, pressed, Modifiers::NONE);
    }

    fn pointer_with(h: &H, p: Pos2, pressed: bool, m: Modifiers) {
        h.event_modifiers(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: m }, m);
    }

    /// Press at `from`, move there in steps, release at `to`, as a hand would.
    fn drag(h: &mut H, from: Pos2, to: Pos2) {
        drag_with(h, from, to, Modifiers::NONE);
    }

    fn drag_with(h: &mut H, from: Pos2, to: Pos2, m: Modifiers) {
        h.event_modifiers(egui::Event::PointerMoved(from), m);
        h.run();
        pointer_with(h, from, true, m);
        h.run();
        for i in 1..=6 {
            h.event_modifiers(egui::Event::PointerMoved(from + (to - from) * i as f32 / 6.0), m);
            h.run();
        }
        pointer_with(h, to, false, m);
        h.run_steps(3);
    }

    fn double_click(h: &mut H, p: Pos2) {
        // Half a second after any earlier click, or egui counts a triple click.
        h.run_steps(30);
        h.event(egui::Event::PointerMoved(p));
        h.step();
        for _ in 0..2 {
            pointer(h, p, true);
            h.step();
            pointer(h, p, false);
            h.step();
        }
        h.run_steps(2);
    }

    /// Types into the field that has the keyboard, then Enter.
    fn type_and_enter(h: &mut H, text: &str) {
        h.event(egui::Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
        h.event(egui::Event::Text(text.into()));
        h.run();
        h.key_press(Key::Enter);
        h.run_steps(3);
    }

    fn node_at(h: &H, label: &str) -> Rect {
        h.get_by_label(label).rect()
    }

    /// What a user can do by hand, start to finish, through the real widgets: new diagram,
    /// palette, rename on the canvas, drag, connect by the handle, delete, undo and redo,
    /// pools and lanes, renaming a lane and a flow in place.
    #[test]
    fn a_whole_session_by_hand() {
        let mut h = h_new(Editor::default());
        h.get_by_label("Nuevo").click();
        h.run_steps(3);
        assert_eq!(h.state().doc.nodes.len(), 1);

        // Palette after a selected element: connected.
        h.get_by_label("Inicio, Inicio").click();
        h.run_steps(3);
        h.get_by_label("Tarea").click();
        h.run_steps(3);
        let task = h.state().doc.nodes.last().unwrap().id.clone();
        h.get_by_label("Fin").click();
        h.run_steps(3);
        assert_eq!(h.state().doc.flows.len(), 2);
        assert!(errors(&h.state().doc).is_empty(), "{:?}", errors(&h.state().doc));

        // Rename the task right on the canvas.
        let r = node_at(&h, "Tarea, Tarea");
        double_click(&mut h, r.center());
        assert!(h.state().editing.is_some(), "double click opens the name field");
        type_and_enter(&mut h, "Revisar pedido");
        assert_eq!(h.state().doc.node(&task).unwrap().name, "Revisar pedido");
        assert!(h.state().editing.is_none());

        // Esc drops what was typed.
        h.state_mut().sel = Sel::Node(task.clone());
        h.key_press(Key::F2);
        h.run_steps(2);
        h.event(egui::Event::Text("xyz".into()));
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert_eq!(h.state().doc.node(&task).unwrap().name, "Revisar pedido");

        // Drag it down.
        let (x0, y0) = (h.state().doc.node(&task).unwrap().x.unwrap(), h.state().doc.node(&task).unwrap().y.unwrap());
        let r = node_at(&h, "Revisar pedido, Tarea");
        drag(&mut h, r.center(), r.center() + vec2(0.0, 90.0));
        let n = h.state().doc.node(&task).unwrap();
        let want = 90.0 / f64::from(h.state().zoom);
        // Follows the pointer the whole way (to within the grid snap).
        assert!(
            (n.y.unwrap() - y0 - want).abs() <= 10.0 && (n.x.unwrap() - x0).abs() <= 10.0,
            "moved {want} down: {:?} -> {:?}",
            (x0, y0),
            (n.x, n.y)
        );

        // An unconnected element, then connect the start to it with the handle.
        h.state_mut().sel = Sel::None;
        h.run_steps(2);
        h.get_by_label("Tarea de usuario").click();
        h.run_steps(3);
        let user = h.state().doc.nodes.last().unwrap().id.clone();
        h.get_by_label("Inicio, Inicio").click();
        h.run_steps(3);
        let handle = h.get_by_label("Conectar").rect().center();
        let target = node_at(&h, "Tarea de usuario, Tarea de usuario").center();
        drag(&mut h, handle, target);
        assert!(h.state().doc.flows.iter().any(|f| f.source != task && f.target == user), "connected by the handle");

        // Delete it with the keyboard, undo, redo.
        h.get_by_label("Tarea de usuario, Tarea de usuario").click();
        h.run_steps(2);
        h.key_press(Key::Delete);
        h.run_steps(3);
        assert!(h.state().doc.node(&user).is_none());
        h.get_by_label("Deshacer").click();
        h.run_steps(3);
        assert!(h.state().doc.node(&user).is_some());
        h.get_by_label("Rehacer").click();
        h.run_steps(3);
        assert!(h.state().doc.node(&user).is_none());

        // A pool with a lane, renamed in place.
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Pool").click();
        h.run_steps(3);
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Carril").click();
        h.run_steps(3);
        let lane = h.state().doc.lanes[0].id.clone();
        let strip = h.get_by_label(&format!("Carril {lane}")).rect();
        double_click(&mut h, strip.center());
        type_and_enter(&mut h, "Ventas");
        assert_eq!(h.state().doc.lane(&lane).unwrap().name, "Ventas");

        // A flow, renamed with Enter after selecting it.
        let f = h.state().doc.flows[0].id.clone();
        h.state_mut().sel = Sel::Flow(f.clone());
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(2);
        type_and_enter(&mut h, "pedido válido");
        assert_eq!(h.state().doc.flows.iter().find(|x| x.id == f).unwrap().name, "pedido válido");
        assert!(errors(&h.state().doc).is_empty(), "{:?}", errors(&h.state().doc));
    }

    /// The rest of what hands do on the canvas and the panel: zoom and pan, area selection,
    /// a new task by dropping the handle on empty space, change type and trigger from the panel,
    /// Ordenar and Ajustar vista, delete a flow.
    #[test]
    fn canvas_and_panel_by_hand() {
        let mut h = h_new(editor());
        let canvas = h.ctx.memory(|m| m.data.get_temp::<Rect>(Id::unique("view"))).unwrap();

        // Zoom with a pinch (or Ctrl/⌘+wheel), pan with the wheel.
        let z0 = h.state().zoom;
        h.event(egui::Event::PointerMoved(canvas.center()));
        h.event(egui::Event::Zoom(1.5));
        h.run_steps(3);
        assert!(h.state().zoom > z0 * 1.3, "zoomed in");
        let pan0 = h.state().pan;
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -120.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        h.run_steps(10);
        assert!(h.state().pan.y < pan0.y - 50.0, "panned");
        h.get_by_label("Ajustar vista").click();
        h.run_steps(3);
        let all = h.state().doc.nodes.iter().all(|n| canvas.contains_rect(h.state().node_rect(canvas, n)));
        assert!(all, "Ajustar vista shows every element");

        // Shift+drag on empty canvas picks what is inside the box.
        let band = canvas.shrink(4.0);
        let inside: Vec<String> =
            h.state().doc.nodes.iter().filter(|n| band.contains_rect(h.state().node_rect(canvas, n))).map(|n| n.id.clone()).collect();
        drag_with(&mut h, band.left_top(), band.right_bottom(), Modifiers::SHIFT);
        h.run_steps(2);
        match &h.state().sel {
            Sel::Nodes(ids) => assert_eq!((ids.len(), ids.iter().all(|i| inside.contains(i))), (inside.len(), true)),
            s => panic!("area selection gave {s:?}"),
        }
        assert!(inside.len() >= 4, "{inside:?}");

        // The handle dropped on empty space makes a connected task there.
        h.state_mut().sel = Sel::Node("a".into());
        h.run_steps(2);
        let before = h.state().doc.nodes.len();
        let handle = h.get_by_label("Conectar").rect().center();
        drag(&mut h, handle, pos2(canvas.right() - 60.0, canvas.top() + 60.0));
        let d = &h.state().doc;
        assert_eq!(d.nodes.len(), before + 1);
        let new = d.nodes.last().unwrap().id.clone();
        assert!(d.flows.iter().any(|f| f.source == "a" && f.target == new));

        // Type and trigger from the panel's combo boxes.
        h.state_mut().sel = Sel::Node(new.clone());
        h.run_steps(2);
        h.get_by_label("Tipo").click();
        h.run_steps(2);
        // The option in the open list, on the right: the palette on the left has the same name.
        h.get_all_by_label("Tarea de servicio").max_by_key(|n| n.rect().left() as i32).unwrap().click();
        h.run_steps(3);
        assert_eq!(h.state().doc.node(&new).unwrap().kind, Kind::ServiceTask);
        let end = h.state().doc.nodes.iter().find(|n| n.kind == Kind::EndEvent).unwrap().id.clone();
        h.state_mut().sel = Sel::Node(end.clone());
        h.run_steps(2);
        h.get_by_label("Disparador").click();
        h.run_steps(2);
        h.get_all_by_label("Señal").last().unwrap().click();
        h.run_steps(3);
        assert_eq!(h.state().doc.node(&end).unwrap().event, Some(core::Trigger::Signal));

        // Ordenar lays the new task out with the rest, then delete a flow from the panel.
        h.get_by_label("Ordenar").click();
        h.run_steps(3);
        let f = h.state().doc.flows.iter().find(|f| f.target == new).unwrap().id.clone();
        h.state_mut().sel = Sel::Flow(f.clone());
        h.run_steps(2);
        h.get_by_label("Eliminar flujo").click();
        h.run_steps(3);
        assert!(h.state().doc.flows.iter().all(|x| x.id != f));
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bpmn-craft-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Saving from the editor and opening again gives back the same diagram, in every format,
    /// and through a chain of all of them.
    #[test]
    fn save_and_open_every_format_without_changes() {
        let doc = core::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/catalogo.bpmn"))).unwrap();
        let meaning = |d: &Diagram| {
            let mut v: Vec<String> = d
                .nodes
                .iter()
                .map(|n| format!("{} {} {:?} {:?} {} {}", n.id, n.kind.tag(), n.event, n.parent, n.expr, n.extras().join(" ")))
                .collect();
            v.extend(d.flows.iter().map(|f| format!("{} {} {} {} {}", f.source, f.target, f.message, f.condition, f.default)));
            v.sort();
            v
        };
        let dir = scratch("formats");
        let mut e = Editor { doc: doc.clone(), ..Editor::default() };
        for ext in ["bpmn", "mmd", "excalidraw", "json"] {
            let before = e.doc.clone();
            let p = dir.join(format!("p.{ext}"));
            assert!(e.save_to(p.clone()), "{ext}: {}", e.status.0);
            let saved = e.path.clone().unwrap();
            e.open(saved.clone());
            assert!(!e.status.1, "{ext}: {}", e.status.0);
            let back = &e.doc;
            if ext == "json" {
                // n8n holds the flow, not the data, notes and groups.
                let flow = |d: &Diagram| {
                    meaning(&Diagram {
                        nodes: d.nodes.iter().filter(|n| !n.kind.is_artifact()).cloned().collect(),
                        flows: vec![],
                        ..Default::default()
                    })
                };
                assert_eq!(flow(back), flow(&doc), "{ext}");
            } else {
                assert_eq!(meaning(back), meaning(&doc), "{ext} (through every format before it)");
                let group = |d: &Diagram| d.node("grupo").map(|g| (g.x, g.y, g.w, g.h));
                assert_eq!(group(back), group(&doc), "{ext}: the group stays around what it groups");
                assert_eq!(back.validate(), Vec::<String>::new(), "{ext}");
            }
            if ext == "bpmn" || ext == "excalidraw" {
                for n in &before.nodes {
                    let (was, now) = (before.rect(n), back.rect(back.node(&n.id).unwrap()));
                    assert_eq!((now.x, now.y, now.w, now.h), (was.x, was.y, was.w, was.h), "{ext} keeps where {} is drawn", n.id);
                }
            }
            // Keep chaining from the full model, not from n8n's reduced one.
            if ext == "json" {
                e.doc = doc.clone();
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Every example, in every format, opens in the editor without warnings and as a valid
    /// diagram, and shows the same elements whichever format it came from.
    #[test]
    fn every_example_opens_cleanly_in_every_format() {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"));
        let mut names: Vec<PathBuf> =
            std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| !p.to_string_lossy().ends_with(".svg")).collect();
        names.sort();
        assert!(names.len() >= 20, "{names:?}");
        let mut by_stem: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
        for p in names {
            let mut e = Editor::default();
            e.open(p.clone());
            assert!(!e.status.1, "{}: {}", p.display(), e.status.0);
            assert_eq!(e.doc.validate(), Vec::<String>::new(), "{}", p.display());
            let stem = p.file_name().unwrap().to_string_lossy().split('.').next().unwrap().to_string();
            by_stem.entry(stem).or_default().push(e.doc.nodes.iter().filter(|n| !n.kind.is_artifact()).count());
        }
        for (stem, counts) in by_stem {
            assert!(counts.windows(2).all(|w| w[0] == w[1]), "{stem}: {counts:?}");
        }
    }

    /// A file broken halfway opens with what was read up to the break: the error says where,
    /// apart from and above the warnings, and clicking a problem selects its element.
    #[test]
    fn a_broken_file_shows_what_is_well_written_and_lists_errors_apart() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/compra.bpmn")).unwrap();
        let cut = text.find("<bpmn:endEvent").unwrap();
        let p = std::env::temp_dir().join(format!("bpmn-craft-broken-{}.bpmn", std::process::id()));
        std::fs::write(&p, format!("{}<bpmn:task id=\"x\" <<", &text[..cut])).unwrap();
        let mut e = editor();
        e.open(p.clone());
        std::fs::remove_file(&p).ok();
        assert!(e.status.1, "the break is told: {}", e.status.0);
        assert!(e.doc.nodes.len() >= 3, "what came before the break is shown");
        assert!(core::ensure_editable(&e.doc).is_err(), "saving in place would drop the rest");
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, e: &mut Editor| e.draw(ui), e);
        h.run_steps(3);
        let errs = h.state().issues().iter().filter(|i| i.severity == core::Severity::Error).count();
        assert!(h.query_by_label(&format!("Errores ({errs})")).is_some());
        assert!(h.query_by_label_contains("Advertencias (").is_some(), "no end event: a warning");
        h.get_by_label_contains("falta un evento de fin");
        let warn = h.state().issues().into_iter().find(|i| i.subject().is_some_and(|s| h.state().doc.node(s).is_some())).unwrap();
        h.get_by_label_contains(warn.text(core::Lang::Es)).click();
        h.run_steps(2);
        assert_eq!(h.state().sel, Sel::Node(warn.subject().unwrap().into()));
    }

    /// With "Keep earlier versions" on, each save keeps the replaced file; the Versions menu
    /// brings one back as an undoable change. Off (the default), saving just replaces.
    #[test]
    fn earlier_versions_are_kept_and_restored() {
        let dir = scratch("versions");
        let p = dir.join("v.bpmn");
        let mut h = h_new(editor());
        assert!(h.state_mut().save_to(p.clone()));
        h.state_mut().doc.name = "dos".into();
        assert!(h.state_mut().save_to(p.clone()));
        assert!(core::history::list(&p).is_empty(), "off by default: saving replaces");

        h.get_by_label("Configuración").click();
        h.run_steps(2);
        h.get_by_label("Guardar versiones anteriores").click();
        h.run_steps(2);
        h.key_press(Key::Escape);
        h.run_steps(2);
        assert!(h.state().prefs.history);
        h.state_mut().doc.name = "tres".into();
        assert!(h.state_mut().save_to(p.clone()));
        h.state_mut().doc.name = "cuatro".into();
        assert!(h.state_mut().save_to(p.clone()));
        assert_eq!(core::history::list(&p).len(), 2);
        assert_eq!(core::load(&core::history::list(&p)[1]).unwrap().name, "dos", "the oldest kept is what the first kept save replaced");

        h.run_steps(2);
        h.get_by_label("Versiones (2)").click();
        h.run_steps(2);
        h.get_all_by_label_contains("(UTC)").next().unwrap().click();
        h.run_steps(3);
        assert_eq!(h.state().doc.name, "tres", "newest kept version");
        assert!(h.state().dirty);
        h.get_by_label("Deshacer").click();
        h.run_steps(2);
        assert_eq!(h.state().doc.name, "cuatro");
        std::fs::remove_dir_all(&dir).unwrap();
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
    fn multi_select_aligns_duplicates_and_deletes_together() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, e: &mut Editor| e.draw(ui), editor());
        h.run_steps(3);
        let ids: Vec<String> = h.state().doc.nodes.iter().take(3).map(|n| n.id.clone()).collect();
        let n = h.state().doc.nodes.len();
        for id in &ids {
            h.state_mut().pick(id, true);
        }
        h.run_steps(3);
        assert!(h.state().sel == Sel::Nodes(ids.clone()));
        h.get_by_label("Alinear en fila").click();
        h.run_steps(3);
        let d = &h.state().doc;
        let cy: Vec<f64> = ids.iter().map(|i| d.center(d.node(i).unwrap()).1).collect();
        assert!(cy.iter().all(|y| (y - cy[0]).abs() < 1e-6), "{cy:?}");

        h.get_by_label("Duplicar").click();
        h.run_steps(3);
        assert_eq!(h.state().doc.nodes.len(), n + 3);
        assert!(matches!(&h.state().sel, Sel::Nodes(v) if v.len() == 3 && v.iter().all(|i| !ids.contains(i))));
        h.get_by_label("Eliminar").click();
        h.run_steps(3);
        assert_eq!(h.state().doc.nodes.len(), n);
        h.get_by_label("Deshacer").click();
        h.run_steps(3);
        assert_eq!(h.state().doc.nodes.len(), n + 3);
    }

    #[test]
    fn paste_takes_only_diagram_json_and_lands_a_step_away() {
        let mut e = editor();
        let ctx = egui::Context::default();
        e.sel = Sel::Node("a".into());
        assert!(e.copy(&ctx));
        let clip = e.clip.clone().unwrap().0;
        let text = serde_json::to_string(&clip).unwrap();
        let back: Diagram = serde_json::from_str(&text).unwrap();
        let n = e.doc.nodes.len();
        e.paste(back.clone());
        e.paste(back);
        assert_eq!(e.doc.nodes.len(), n + 2);
        let x = |i: usize| e.doc.nodes[i].x.unwrap();
        assert_eq!((x(n) - e.doc.node("a").unwrap().x.unwrap(), x(n + 1) - x(n)), (40.0, 40.0));
        assert!(serde_json::from_str::<Diagram>("hola").is_err(), "plain text is not pasted as a diagram");
    }

    #[test]
    fn prefs_survive_a_round_trip_and_bad_values_fall_back() {
        let p =
            Prefs { theme: 2, grid: false, kind_colors: false, accent: 1, history: true, font: style::Font::System("Avenir Next".into()) };
        assert_eq!(Prefs::decode(&p.encode()), p);
        assert_eq!(Prefs::decode("theme=9 accent=99 junk"), Prefs::default());
    }

    #[test]
    fn kind_fills_keep_text_readable_in_both_themes() {
        // WCAG contrast of the text colour over each fill: at least 4.5:1 (AA, normal text).
        fn lum(c: Color32) -> f64 {
            let ch = |v: u8| {
                let v = f64::from(v) / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        }
        let ratio = |a: Color32, b: Color32| {
            let (x, y) = (lum(a), lum(b));
            (x.max(y) + 0.05) / (x.min(y) + 0.05)
        };
        for (vis, dark) in [(egui::Visuals::light(), false), (egui::Visuals::dark(), true)] {
            for accent in 0..ACCENTS.len() {
                for colors in [true, false] {
                    let p = Prefs { kind_colors: colors, accent, ..Prefs::default() };
                    for k in Kind::ALL {
                        let fill = p.fill(k, vis.window_fill, dark);
                        let r = ratio(vis.strong_text_color(), fill);
                        assert!(r >= 4.5, "{k:?} dark={dark} accent={accent} colors={colors}: {r:.2}");
                    }
                }
            }
        }
    }

    #[test]
    fn timer_expression_condition_and_sublane_from_the_panel() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, e: &mut Editor| e.draw(ui), editor());
        h.run_steps(3);
        let e = h.state_mut();
        let t = e.doc.add_node(Kind::IntermediateCatchEvent, "Espera", None, Some(("a", ""))).unwrap();
        e.doc.set_event(&t, Some(core::Trigger::Timer)).unwrap();
        e.sel = Sel::Node(t.clone());
        h.run_steps(3);
        h.get_by_label("Cuándo");
        let f = h.state().doc.flows.iter().find(|f| f.is_sequence()).unwrap().id.clone();
        h.state_mut().sel = Sel::Flow(f);
        h.run_steps(3);
        assert!(h.query_by_label("Flujo de mensaje").is_some());

        h.get_by_role_and_label(egui::accesskit::Role::Button, "Pool").click();
        h.run_steps(3);
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Carril").click();
        h.run_steps(3);
        let lane = h.state().doc.lanes[0].id.clone();
        h.state_mut().sel = Sel::Container(lane.clone());
        h.run_steps(3);
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Subcarril").click();
        h.run_steps(3);
        let d = &h.state().doc;
        assert_eq!(d.sublanes(&lane).count(), 1);
        // The added timer has no outgoing flow and no time yet: two warnings, nothing about lanes.
        assert_eq!(d.validate().len(), 2, "{:?}", d.validate());
        assert!(errors(d).is_empty());
    }

    #[test]
    fn boundary_event_markers_and_default_flow_from_the_panels() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, e: &mut Editor| e.draw(ui), editor());
        h.run_steps(3);
        h.get_by_label("Evento de borde").click();
        h.run_steps(3);
        assert!(h.state().status.1, "needs an activity selected first");
        let task = h.state().doc.nodes.iter().find(|n| n.kind.is_activity()).unwrap().id.clone();
        h.state_mut().sel = Sel::Node(task.clone());
        h.run_steps(3);
        h.get_by_label("Evento de borde").click();
        h.run_steps(3);
        let b = match &h.state().sel {
            Sel::Node(id) => id.clone(),
            s => panic!("{s:?}"),
        };
        assert_eq!(h.state().doc.node(&b).unwrap().attached.as_deref(), Some(task.as_str()));
        h.get_by_label("Interrumpe la actividad").click();
        h.run_steps(3);
        assert!(!h.state().doc.node(&b).unwrap().interrupting);

        h.state_mut().sel = Sel::Node(task.clone());
        h.run_steps(3);
        h.get_by_label("Compensa a otra actividad").click();
        h.run_steps(3);
        assert!(h.state().doc.node(&task).unwrap().compensation);
        h.get_by_label("Compensa a otra actividad").click();
        h.run_steps(3);

        let f = h.state().doc.flows.iter().find(|f| f.source == task && f.is_sequence()).unwrap().id.clone();
        h.state_mut().sel = Sel::Flow(f.clone());
        h.run_steps(3);
        h.get_by_label("Flujo por defecto").click();
        h.run_steps(3);
        assert!(h.state().doc.flows.iter().find(|x| x.id == f).unwrap().default);
        h.state_mut().undo();
        assert!(!h.state().doc.flows.iter().find(|x| x.id == f).unwrap().default, "undoable");
    }

    fn catalog() -> Editor {
        let d = core::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/catalogo.bpmn"))).unwrap();
        Editor { doc: d, ..Editor::default() }
    }

    /// Lane and pool edges dragged by hand: the lane grows, what is below moves with it, and
    /// the width goes to every pool.
    #[test]
    fn pools_and_lanes_resize_by_dragging_their_edges() {
        let mut h = h_new(catalog());
        h.get_by_label("Ajustar vista").click();
        h.run_steps(3);
        let zoom = f64::from(h.state().zoom);
        let before = h.state().doc.containers();
        let below = h.state().doc.node("t6").unwrap().y.unwrap();

        // Near the left end, clear of the elements drawn over the edge.
        let edge = h.get_by_label("Alto de Atención").rect().left_center() + vec2(40.0, 0.0);
        drag(&mut h, edge, edge + vec2(0.0, 60.0));
        let after = h.state().doc.containers();
        let grew = after.get("atencion").unwrap().h - before.get("atencion").unwrap().h;
        assert!((grew - 60.0 / zoom).abs() < 2.0, "grew {grew}, wanted {}", 60.0 / zoom);
        assert!((h.state().doc.node("t6").unwrap().y.unwrap() - below - grew).abs() < 1e-6, "the lane below kept its elements");
        assert!(errors(&h.state().doc).is_empty(), "{:?}", errors(&h.state().doc));

        let edge = h.get_by_label("Ancho de Empresa").rect().center();
        drag(&mut h, edge, edge + vec2(80.0, 0.0));
        let wide = h.state().doc.containers();
        assert!(wide.get("empresa").unwrap().w > after.get("empresa").unwrap().w + 60.0 / zoom);
        assert_eq!(wide.get("empresa").unwrap().w, wide.get("cliente").unwrap().w, "pools share the width");

        h.get_by_label("Deshacer").click();
        h.run_steps(2);
        h.get_by_label("Deshacer").click();
        h.run_steps(2);
        assert_eq!(h.state().doc.containers(), before);
    }

    /// The details 0.6 adds to the panels: a data state, a loop's expressions, a gateway or
    /// receive task that starts the process, an association's arrowheads, and the drawing order.
    #[test]
    fn data_state_loops_start_direction_and_order_from_the_panels() {
        let mut h = h_new(catalog());
        h.state_mut().sel = Sel::Node("do1".into());
        h.run_steps(2);
        assert_eq!(h.get_by_label("Estado").value().as_deref(), Some("pendiente"));
        h.get_by_label("Estado").click();
        h.run();
        h.event(egui::Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND });
        h.event(egui::Event::Text("aprobado".into()));
        h.run_steps(2);
        assert_eq!(h.state().doc.node("do1").unwrap().state, "aprobado");
        h.state_mut().sel = Sel::None;
        h.run_steps(2);
        h.get_by_label("Deshacer").click();
        h.run_steps(2);
        assert_eq!(h.state().doc.node("do1").unwrap().state, "pendiente", "one undo step for the edit");

        h.state_mut().sel = Sel::Node("r1".into());
        h.run_steps(2);
        assert_eq!(h.get_by_label("Cuántas instancias").value().as_deref(), Some("${items.size()}"));
        assert_eq!(h.get_by_label("Termina antes si").value().as_deref(), Some("${sinStock}"));

        h.state_mut().sel = Sel::Node("gi".into());
        h.run_steps(2);
        h.get_by_label("Espera todos los eventos").click();
        h.run_steps(2);
        let n = h.state().doc.node("gi").unwrap();
        assert!(n.instantiate && !n.parallel);
        h.get_by_label("Inicia el proceso").click();
        h.run_steps(2);
        assert!(!h.state().doc.node("gi").unwrap().instantiate);
        assert!(!h.state().doc.validate().is_empty(), "a gateway that does not start the process needs incoming flows");

        h.state_mut().sel = Sel::Flow("f_nota_t1".into());
        h.run_steps(2);
        h.get_by_label("Dirección").click();
        h.run_steps(2);
        h.get_all_by_label("En ambos sentidos").last().unwrap().click();
        h.run_steps(2);
        assert_eq!(h.state().doc.flows.iter().find(|f| f.id == "f_nota_t1").unwrap().direction, Some(core::Direction::Both));

        let front = |h: &H| {
            let d = &h.state().doc;
            d.draw_order()
                .into_iter()
                .map(|i| d.nodes[i].id.clone())
                .filter(|id| ["t1", "t2", "t3"].contains(&id.as_str()))
                .collect::<Vec<_>>()
        };
        h.state_mut().sel = Sel::Node("t1".into());
        h.run_steps(2);
        h.get_by_label("Al frente").click();
        h.run_steps(2);
        assert_eq!(front(&h).last().map(String::as_str), Some("t1"));
        h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::OpenBracket);
        h.run_steps(2);
        assert_eq!(front(&h).first().map(String::as_str), Some("t1"), "⌘⇧[ sends it to the back");
    }

    #[test]
    fn pool_and_lane_buttons_then_drop_into_the_other_lane() {
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).build_ui_state(|ui, e: &mut Editor| e.draw(ui), editor());
        h.run_steps(3);
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Pool").click();
        h.run_steps(3);
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Carril").click();
        h.run_steps(3);
        h.get_by_role_and_label(egui::accesskit::Role::Button, "Carril").click();
        h.run_steps(3);
        let d = &h.state().doc;
        assert_eq!((d.pools.len(), d.lanes.len()), (1, 2));
        let (l1, l2) = (d.lanes[0].id.clone(), d.lanes[1].id.clone());
        assert!(d.nodes.iter().all(|n| n.lane.as_deref() == Some(l1.as_str())));
        assert!(errors(d).is_empty(), "{:?}", errors(d));
        assert!(h.query_by_label(&format!("Carril {l2}")).is_some());

        // Drag "a" down into the empty second lane: it changes lane and sits inside it.
        let e = h.state_mut();
        let boxes = e.doc.containers();
        let band = boxes.get(&l2).unwrap();
        let a = e.doc.rect(e.doc.node("a").unwrap());
        e.doc.translate("a", 0.0, band.center().1 - a.center().1);
        e.drop_node("a", &boxes);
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

    /// Theme, colour and selection variants of one diagram, to check them by eye:
    /// `cargo test -p bpmn-craft-desktop -- --ignored look_and_feel` (images in target/demo/looks).
    #[test]
    #[ignore = "renders with wgpu"]
    fn look_and_feel() {
        let doc = core::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/reclamo.bpmn"))).unwrap();
        let picked: Vec<String> = ["revisar", "analizar", "reembolso"].map(String::from).to_vec();
        let looks = [
            ("light", Prefs { theme: 1, ..Prefs::default() }, Sel::None),
            ("dark", Prefs { theme: 2, ..Prefs::default() }, Sel::Node("espera".into())),
            ("plain-orange", Prefs { theme: 1, kind_colors: false, accent: 1, ..Prefs::default() }, Sel::Nodes(picked.clone())),
            (
                "font-avenir",
                Prefs { theme: 1, font: style::Font::System("Avenir Next".into()), ..Prefs::default() },
                Sel::Node("analizar".into()),
            ),
            (
                "plain-violet-dark",
                Prefs { theme: 2, kind_colors: false, accent: 3, grid: false, history: false, font: style::Font::Bundled },
                Sel::Flow("f3".into()),
            ),
        ];
        for (name, prefs, sel) in looks {
            let mut h = Harness::builder()
                .with_size(vec2(1280.0, 800.0))
                .with_pixels_per_point(2.0)
                .wgpu()
                .build_ui_state(|ui, e: &mut Editor| e.draw(ui), Editor { doc: doc.clone(), prefs, sel, ..Editor::default() });
            h.run_steps(4);
            h.render().unwrap().save(out("looks").join(format!("{name}.png"))).unwrap();
        }
        // Problems: an error stands out over warnings, on the canvas and in the list.
        let mut unfinished = doc.clone();
        unfinished.nodes.iter_mut().find(|n| n.id == "analizar").unwrap().name.clear();
        unfinished.flows.retain(|f| f.source != "reembolso");
        unfinished.nodes.iter_mut().find(|n| n.id == "reembolso").unwrap().parent = Some("revisar".into());
        let mut h = Harness::builder().with_size(vec2(1280.0, 800.0)).with_pixels_per_point(2.0).wgpu().build_ui_state(
            |ui, e: &mut Editor| e.draw(ui),
            Editor { doc: unfinished, prefs: Prefs { theme: 1, ..Prefs::default() }, ..Editor::default() },
        );
        h.run_steps(4);
        h.render().unwrap().save(out("looks").join("problems.png")).unwrap();
        // Every BPMN element the editor draws, in one process.
        let all = core::load(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/catalogo.bpmn"))).unwrap();
        for (name, prefs) in
            [("catalogo", Prefs { theme: 1, ..Prefs::default() }), ("catalogo-dark", Prefs { theme: 2, ..Prefs::default() })]
        {
            let mut h = Harness::builder()
                .with_size(vec2(1800.0, 1000.0))
                .with_pixels_per_point(2.0)
                .wgpu()
                .build_ui_state(|ui, e: &mut Editor| e.draw(ui), Editor { doc: all.clone(), prefs, ..Editor::default() });
            h.run_steps(4);
            h.render().unwrap().save(out("looks").join(format!("{name}.png"))).unwrap();
        }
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
