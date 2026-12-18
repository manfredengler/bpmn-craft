//! The look: soft neutrals, rounded flat controls and light rules instead of heavy borders,
//! in light and dark, and the font everything is drawn with.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, Shadow, Stroke, Theme, vec2};
use std::sync::Arc;

/// The neutrals of one theme, shared by the interface and the canvas.
pub struct Tones {
    /// Behind the diagram.
    pub canvas: Color32,
    /// Side panels and toolbar.
    pub panel: Color32,
    /// Menus, windows and the fill of shapes.
    pub raised: Color32,
    /// Buttons and fields at rest, then under the pointer, then pressed.
    pub control: Color32,
    pub hover: Color32,
    pub press: Color32,
    /// Separators, pool and lane borders.
    pub rule: Color32,
    /// The header strip of pools and lanes.
    pub header: Color32,
    /// Outlines of shapes: softer than text, never pure black.
    pub line: Color32,
}

pub fn tones(dark: bool) -> Tones {
    let g = Color32::from_rgb;
    if dark {
        Tones {
            canvas: g(24, 24, 27),
            panel: g(32, 32, 35),
            raised: g(40, 40, 44),
            control: g(50, 50, 55),
            hover: g(62, 62, 68),
            press: g(76, 76, 83),
            rule: g(58, 58, 63),
            header: g(36, 36, 40),
            line: g(212, 212, 216),
        }
    } else {
        Tones {
            canvas: g(246, 246, 244),
            panel: g(251, 251, 250),
            raised: Color32::WHITE,
            control: g(239, 239, 237),
            hover: g(229, 229, 226),
            press: g(214, 213, 210),
            rule: g(226, 226, 223),
            header: g(241, 241, 239),
            line: g(63, 63, 70),
        }
    }
}

/// Sets the look of both themes; `accent` marks selection.
pub fn apply(ctx: &egui::Context, accent: Color32) {
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, |s| restyle(s, theme == Theme::Dark, accent));
    }
}

fn restyle(s: &mut egui::Style, dark: bool, accent: Color32) {
    let t = tones(dark);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let round = CornerRadius::same(7);
    let flat = |w: &mut egui::style::WidgetVisuals, fill: Color32| {
        (w.bg_fill, w.weak_bg_fill, w.bg_stroke, w.corner_radius, w.expansion) = (fill, fill, Stroke::NONE, round, 0.0);
    };
    flat(&mut v.widgets.inactive, t.control);
    // A hairline at rest, so checkboxes and fields stay visible on the panel.
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, t.hover);
    flat(&mut v.widgets.hovered, t.hover);
    flat(&mut v.widgets.active, t.press);
    flat(&mut v.widgets.open, t.hover);
    v.widgets.noninteractive.bg_fill = t.panel;
    v.widgets.noninteractive.weak_bg_fill = t.panel;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, t.rule);
    v.widgets.noninteractive.corner_radius = round;
    v.selection.bg_fill = if dark { t.panel.lerp_to_gamma(accent, 0.45) } else { t.panel.lerp_to_gamma(accent, 0.16) };
    v.selection.stroke = Stroke::new(1.0, if dark { Color32::WHITE } else { accent.lerp_to_gamma(Color32::BLACK, 0.3) });
    v.panel_fill = t.panel;
    v.window_fill = t.raised;
    v.extreme_bg_color = t.canvas;
    v.text_edit_bg_color = Some(t.control);
    v.faint_bg_color = t.header;
    v.window_stroke = Stroke::new(1.0, t.rule);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    let shade = Color32::from_black_alpha(if dark { 110 } else { 30 });
    v.window_shadow = Shadow { offset: [0, 8], blur: 28, spread: 0, color: shade };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: shade };
    s.visuals = v;
    s.spacing.item_spacing = vec2(8.0, 6.0);
    s.spacing.button_padding = vec2(10.0, 4.0);
    s.spacing.interact_size.y = 24.0;
    // Taller rows need a taller list, or the element types scroll out of sight.
    s.spacing.combo_height = 360.0;
    s.spacing.menu_margin = Margin::same(8);
    s.spacing.window_margin = Margin::same(12);
}

/// A font as kept in the settings: the bundled one (empty), an installed family or a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Font {
    #[default]
    Bundled,
    System(String),
    File(std::path::PathBuf),
}

impl Font {
    pub fn encode(&self) -> String {
        match self {
            Font::Bundled => String::new(),
            Font::System(name) => format!("sys:{name}"),
            Font::File(p) => format!("file:{}", p.display()),
        }
    }

    pub fn decode(s: &str) -> Font {
        if let Some(name) = s.strip_prefix("sys:") {
            Font::System(name.into())
        } else if let Some(p) = s.strip_prefix("file:") {
            Font::File(p.into())
        } else {
            Font::Bundled
        }
    }

    /// The family name for an SVG (`font-family`), or `None` for the bundled one.
    pub fn family(&self) -> Option<String> {
        match self {
            Font::Bundled => None,
            Font::System(name) => Some(name.clone()),
            Font::File(p) => p.file_stem().map(|s| s.to_string_lossy().into_owned()),
        }
    }
}

/// The installed font families, read once when first asked for (it takes a moment).
pub struct SystemFonts {
    collection: fontique::Collection,
    cache: fontique::SourceCache,
    pub names: Vec<String>,
}

impl SystemFonts {
    pub fn load() -> Self {
        let mut collection = fontique::Collection::new(fontique::CollectionOptions { shared: false, system_fonts: true });
        // Names starting with a dot are the system's private UI fonts.
        let mut names: Vec<String> = collection.family_names().filter(|n| !n.starts_with('.')).map(String::from).collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        SystemFonts { collection, cache: fontique::SourceCache::new(fontique::SourceCacheOptions::default()), names }
    }

    fn data(&mut self, family: &str) -> Option<FontData> {
        let info = self.collection.family_by_name(family)?.default_font()?.clone();
        let (blob, _) = info.load(Some(&mut self.cache))?.into_raw_parts();
        Some(FontData::from_blob(blob, info.index()))
    }
}

/// Puts `font` first for all proportional text, before the bundled font and the emoji, which
/// stay as fallbacks. The bundled font alone when `font` cannot be loaded.
pub fn install(ctx: &egui::Context, font: &Font, system: &mut Option<SystemFonts>) -> anyhow::Result<()> {
    let mut defs = FontDefinitions::default();
    let data = match font {
        Font::Bundled => None,
        Font::System(name) => {
            let lib = system.get_or_insert_with(SystemFonts::load);
            Some(lib.data(name).ok_or_else(|| anyhow::anyhow!("{name}"))?)
        }
        Font::File(p) => Some(FontData::from_owned(std::fs::read(p)?)),
    };
    if let Some(data) = data {
        defs.font_data.insert("chosen".into(), Arc::new(data));
        defs.families.entry(FontFamily::Proportional).or_default().insert(0, "chosen".into());
    }
    // Phosphor icons: outlined as a fallback of every text, filled as their own family.
    egui_phosphor::add_to_fonts(&mut defs, egui_phosphor::Variant::Regular);
    egui_phosphor::add_font_bytes_as_family(&mut defs, "phosphor-fill", egui_phosphor::Variant::Fill.font_bytes());
    ctx.set_fonts(defs);
    Ok(())
}

/// The glyph of a core icon name (`bpmn_craft_core::icons`), from the same Phosphor set.
pub fn icon(name: &str) -> &'static str {
    use egui_phosphor::regular as ph;
    match name {
        "user" => ph::USER,
        "gear-six" => ph::GEAR_SIX,
        "scroll" => ph::SCROLL,
        "hand" => ph::HAND,
        "envelope-simple" => ph::ENVELOPE_SIMPLE,
        "table" => ph::TABLE,
        "clock" => ph::CLOCK,
        "triangle" => ph::TRIANGLE,
        "lightning" => ph::LIGHTNING,
        "file-text" => ph::FILE_TEXT,
        "arrow-clockwise" => ph::ARROW_CLOCKWISE,
        "rewind" => ph::REWIND,
        _ => "",
    }
}

/// The font for icons of `size`: outlined, or `filled` (throwing events, send tasks).
pub fn icon_font(size: f32, filled: bool) -> egui::FontId {
    egui::FontId::new(size, FontFamily::Name(if filled { "phosphor-fill" } else { "phosphor" }.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_choice_survives_the_settings_text() {
        for f in [Font::Bundled, Font::System("Avenir Next".into()), Font::File("/tmp/Mi fuente.ttf".into())] {
            assert_eq!(Font::decode(&f.encode()), f);
        }
        assert_eq!(Font::File("/x/Inter Display.otf".into()).family().as_deref(), Some("Inter Display"));
    }
}
