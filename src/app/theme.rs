//! Colours, type and spacing.
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub side: Color32,
    pub card: Color32,
    pub line: Color32,
    pub rail: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub soft: Color32,
    pub warm: Color32,
    pub bad: Color32,
}

const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(244, 246, 245),
    side: Color32::from_rgb(230, 236, 234),
    card: Color32::from_rgb(255, 255, 255),
    line: Color32::from_rgb(208, 216, 214),
    rail: Color32::from_rgb(166, 182, 179),
    text: Color32::from_rgb(27, 38, 42),
    muted: Color32::from_rgb(88, 102, 107),
    accent: Color32::from_rgb(13, 98, 95),
    on_accent: Color32::WHITE,
    soft: Color32::from_rgb(207, 228, 225),
    warm: Color32::from_rgb(168, 84, 10),
    bad: Color32::from_rgb(176, 36, 40),
};
const DARK: Palette = Palette {
    bg: Color32::from_rgb(20, 25, 28),
    side: Color32::from_rgb(26, 33, 36),
    card: Color32::from_rgb(33, 41, 45),
    line: Color32::from_rgb(58, 70, 75),
    rail: Color32::from_rgb(92, 110, 116),
    text: Color32::from_rgb(232, 238, 238),
    muted: Color32::from_rgb(160, 175, 179),
    accent: Color32::from_rgb(110, 205, 194),
    on_accent: Color32::from_rgb(10, 32, 32),
    soft: Color32::from_rgb(38, 72, 72),
    warm: Color32::from_rgb(240, 170, 90),
    bad: Color32::from_rgb(255, 138, 130),
};

pub fn pal(ui: &egui::Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

pub fn heading_family() -> FontFamily {
    FontFamily::Name("heading".into())
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut heading = vec![];
    // Windows ships these; elsewhere the built-in fonts are used.
    let dir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_default().join("Fonts");
    let mut add = |key: &str, file: &str| -> bool {
        let Ok(bytes) = std::fs::read(dir.join(file)) else { return false };
        fonts.font_data.insert(key.into(), FontData::from_owned(bytes).into());
        true
    };
    let body = add("body", "segoeui.ttf");
    let bold = add("bold", "seguisb.ttf");
    let symbols = add("symbols", "seguisym.ttf");
    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    if body {
        prop.insert(0, "body".into());
    }
    if symbols {
        prop.push("symbols".into());
    }
    if bold {
        heading.push("bold".to_string());
    }
    heading.extend(prop.iter().cloned());
    fonts.families.insert(heading_family(), heading);
    ctx.set_fonts(fonts);

    for (theme, p) in [(egui::Theme::Light, LIGHT), (egui::Theme::Dark, DARK)] {
        ctx.style_mut_of(theme, |s| {
            s.text_styles = [
                (TextStyle::Small, FontId::proportional(12.5)),
                (TextStyle::Body, FontId::proportional(15.0)),
                (TextStyle::Button, FontId::proportional(15.0)),
                (TextStyle::Monospace, FontId::monospace(14.0)),
                (TextStyle::Heading, FontId::new(25.0, heading_family())),
            ]
            .into();
            s.spacing.item_spacing = egui::vec2(8.0, 8.0);
            s.spacing.button_padding = egui::vec2(12.0, 6.0);
            s.spacing.interact_size.y = 30.0;
            s.spacing.slider_width = 170.0;
            s.spacing.scroll = egui::style::ScrollStyle::solid();
            let v = &mut s.visuals;
            v.override_text_color = Some(p.text);
            v.weak_text_color = Some(p.muted);
            v.panel_fill = p.bg;
            v.window_fill = p.card;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.extreme_bg_color = p.card;
            v.faint_bg_color = p.side;
            v.hyperlink_color = p.accent;
            v.warn_fg_color = p.warm;
            v.error_fg_color = p.bad;
            v.selection.bg_fill = p.soft;
            v.selection.stroke = Stroke::new(1.5, p.accent);
            let r = CornerRadius::same(6);
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = r;
            let w = &mut v.widgets;
            for (state, fill, line) in [
                (&mut w.noninteractive, p.bg, p.line),
                (&mut w.inactive, p.card, p.line),
                (&mut w.hovered, p.soft, p.accent),
                (&mut w.active, p.soft, p.accent),
                (&mut w.open, p.soft, p.accent),
            ] {
                state.corner_radius = r;
                state.bg_fill = fill;
                state.weak_bg_fill = fill;
                state.bg_stroke = Stroke::new(1.0, line);
                state.fg_stroke = Stroke::new(1.2, p.text);
            }
            // Slider rails and checkboxes need contrast against cards.
            w.inactive.bg_fill = p.rail;
        });
    }
}
