//! A gallery of the editor's pieces, each on its own, drawn by the same functions the editor
//! uses: `bpmn-craft-desktop --gallery`. The tests below keep a snapshot of every page.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Page {
    Shapes,
    Triggers,
    Palette,
    Properties,
    Problems,
}

impl Page {
    const ALL: [Page; 5] = [Page::Shapes, Page::Triggers, Page::Palette, Page::Properties, Page::Problems];

    fn label(self) -> &'static str {
        match self {
            Page::Shapes => t("Formas", "Shapes"),
            Page::Triggers => t("Disparadores", "Triggers"),
            Page::Palette => t("Paleta", "Palette"),
            Page::Properties => t("Propiedades", "Properties"),
            Page::Problems => t("Problemas", "Problems"),
        }
    }
}

pub(crate) struct Gallery {
    page: Page,
    zoom: f32,
    /// Holds the look (theme, accent, font) and the diagram the properties page edits.
    editor: Editor,
    /// A diagram with an error and a warning, for the problems page.
    broken: Editor,
}

fn catalog() -> Diagram {
    core::parse_tolerant(Path::new("catalogo.bpmn"), include_str!("../../../examples/catalogo.bpmn")).expect("example opens").0
}

impl Gallery {
    pub(crate) fn new(page: Page, dark: bool) -> Self {
        let doc = catalog();
        let sel = doc.nodes.iter().find(|n| n.kind == Kind::UserTask).map_or(Sel::None, |n| Sel::Node(n.id.clone()));
        let editor = Editor { doc, sel, prefs: Prefs { theme: if dark { 2 } else { 1 }, ..Prefs::default() }, ..Editor::default() };
        let mut doc = catalog();
        if let Some(n) = doc.nodes.iter_mut().find(|n| n.kind == Kind::UserTask) {
            n.name.clear();
        }
        let (_, load_issues) =
            core::parse_tolerant(Path::new("x.bpmn"), "<bpmn:definitions><bpmn:process id=\"p\"><bpmn:task id=\"a\" <<").expect("tolerant");
        Gallery { page, zoom: 1.0, editor, broken: Editor { doc, load_issues, ..Editor::default() } }
    }

    pub(crate) fn ui(&mut self, ui: &mut egui::Ui) {
        self.editor.apply_theme(ui.ctx());
        egui::Panel::top("gallery-bar").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for p in Page::ALL {
                    ui.selectable_value(&mut self.page, p, p.label());
                }
                ui.separator();
                let mut dark = self.editor.prefs.theme == 2;
                if ui.checkbox(&mut dark, t("Oscuro", "Dark")).changed() {
                    self.editor.prefs.theme = if dark { 2 } else { 1 };
                }
                ui.checkbox(&mut self.editor.prefs.kind_colors, t("Color por tipo", "Colour by kind"));
                ui.add(egui::Slider::new(&mut self.zoom, 0.5..=2.0).text("zoom"));
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                Page::Shapes => self.shapes(ui),
                Page::Triggers => self.triggers(ui),
                Page::Palette => palette(ui, &self.editor.prefs),
                // As wide as the editor's own side panel.
                Page::Properties => {
                    ui.set_max_width(320.0);
                    self.editor.properties(ui);
                }
                Page::Problems => {
                    ui.set_max_width(320.0);
                    self.broken.issues_panel(ui);
                }
            });
        });
    }

    fn shapes(&self, ui: &mut egui::Ui) {
        section(ui, t("Cada tipo", "Every kind"));
        let kinds: Vec<(String, core::Node, bool)> =
            Kind::ALL.iter().map(|&k| (kind_label(k).to_string(), core::Node::new("", k, ""), k.is_subprocess())).collect();
        grid(ui, &self.editor.prefs, self.zoom, &kinds);
        section(ui, t("Variantes", "Variants"));
        let mut variants =
            vec![(t("Subproceso colapsado", "Collapsed subprocess").to_string(), core::Node::new("", Kind::SubProcess, ""), false)];
        for r in core::Repeat::ALL {
            let mut n = core::Node::new("", Kind::Task, "");
            n.repeat = Some(r);
            variants.push((repeat_label(Some(r)).to_string(), n, false));
        }
        let mut n = core::Node::new("", Kind::Task, "");
        n.compensation = true;
        variants.push((t("Compensa", "Compensates").to_string(), n, false));
        let mut n = core::Node::new("", Kind::DataObject, "");
        n.collection = true;
        variants.push((t("Colección", "Collection").to_string(), n, false));
        for (io, label) in
            [(core::Io::Input, t("Entrada del proceso", "Process input")), (core::Io::Output, t("Salida del proceso", "Process output"))]
        {
            let mut n = core::Node::new("", Kind::DataObject, "");
            n.io = Some(io);
            variants.push((label.to_string(), n, false));
        }
        grid(ui, &self.editor.prefs, self.zoom, &variants);
    }

    /// Every trigger on every kind of event that takes it.
    fn triggers(&self, ui: &mut egui::Ui) {
        for k in [Kind::StartEvent, Kind::IntermediateCatchEvent, Kind::BoundaryEvent, Kind::IntermediateThrowEvent, Kind::EndEvent] {
            section(ui, kind_label(k));
            let cells: Vec<(String, core::Node, bool)> = core::Trigger::ALL
                .iter()
                .filter(|tr| tr.fits(k))
                .map(|&tr| {
                    let mut n = core::Node::new("", k, "");
                    n.event = Some(tr);
                    if tr.is_multiple() {
                        n.parts = vec![core::Trigger::Message, core::Trigger::Signal];
                    }
                    (trigger_label(Some(tr)).to_string(), n, false)
                })
                .collect();
            grid(ui, &self.editor.prefs, self.zoom, &cells);
        }
    }
}

/// The palette's rows, as in the editor's side panel.
fn palette(ui: &mut egui::Ui, prefs: &Prefs) {
    ui.set_max_width(220.0);
    for (es, en_, kinds) in PALETTE {
        section(ui, t(es, en_));
        for &k in *kinds {
            palette_row(ui, k, prefs);
        }
        ui.add_space(8.0);
    }
}

/// Nodes in rows, each with its caption under it.
fn grid(ui: &mut egui::Ui, prefs: &Prefs, zoom: f32, cells: &[(String, core::Node, bool)]) {
    ui.horizontal_wrapped(|ui| {
        for (caption, n, expanded) in cells {
            let (w, h) = n.kind.size();
            let (w, h) = if n.kind == Kind::Group { (100.0, 70.0) } else { (w, h) };
            let shape = vec2(w as f32, h as f32) * zoom;
            let (cell, r) = ui.allocate_exact_size(vec2(shape.x.max(150.0) + 12.0, shape.y + 44.0), Sense::hover());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, caption));
            let rect = Rect::from_center_size(pos2(cell.center().x, cell.top() + 8.0 + shape.y / 2.0), shape);
            paint_node(ui.painter(), ui.visuals(), prefs, rect, n, "", zoom, *expanded, false);
            ui.painter().text(
                pos2(cell.center().x, rect.bottom() + 8.0),
                Align2::CENTER_TOP,
                caption,
                FontId::proportional(11.0),
                ui.visuals().weak_text_color(),
            );
        }
    });
    ui.add_space(8.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    fn harness(page: Page, dark: bool) -> Harness<'static, Gallery> {
        Harness::builder().with_size(vec2(1000.0, 900.0)).wgpu().build_ui_state(|ui, g: &mut Gallery| g.ui(ui), Gallery::new(page, dark))
    }

    /// Every kind and every trigger it takes has its cell: the gallery shows the whole notation.
    #[test]
    fn every_kind_and_trigger_is_shown() {
        let mut h = Harness::builder()
            .with_size(vec2(1000.0, 4000.0))
            .build_ui_state(|ui, g: &mut Gallery| g.ui(ui), Gallery::new(Page::Shapes, false));
        h.run_steps(2);
        for k in Kind::ALL {
            h.get_all_by_label(kind_label(k)).next().unwrap_or_else(|| panic!("{k:?} falta"));
        }
        h.state_mut().page = Page::Triggers;
        h.run_steps(2);
        for tr in core::Trigger::ALL {
            h.get_all_by_label(trigger_label(Some(tr))).next().unwrap_or_else(|| panic!("{tr:?} falta"));
        }
    }

    /// A picture of each page, light and dark: a visual change shows as a failed test.
    /// `UPDATE_SNAPSHOTS=1` rewrites them. Fonts and GPUs draw a little differently on each
    /// system, so the pictures are made and compared on macOS only.
    #[test]
    #[cfg_attr(not(target_os = "macos"), ignore = "snapshots are made on macOS")]
    fn pages_look_as_before() {
        let mut failed = Vec::new();
        for page in Page::ALL {
            for dark in [false, true] {
                let mut h = harness(page, dark);
                h.run_steps(4);
                let name = format!("gallery/{page:?}-{}", if dark { "dark" } else { "light" }).to_lowercase();
                if let Err(e) = h.try_snapshot(&name) {
                    failed.push(format!("{name}: {e}"));
                }
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }
}
