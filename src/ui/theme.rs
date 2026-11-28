use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Visuals};
use std::sync::Arc;

// Original Deep Slate & Electric Cyan Palette
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(11, 17, 32);       // #0B1120
pub const BG_MAIN: Color32 = Color32::from_rgb(15, 23, 42);          // #0F172A
pub const BG_CARD: Color32 = Color32::from_rgb(24, 34, 54);          // #182236
pub const BG_CARD_HOVER: Color32 = Color32::from_rgb(34, 48, 74);    // #22304A
pub const BG_PILL: Color32 = Color32::from_rgb(30, 41, 59);          // #1E293B
pub const ACCENT_PRIMARY: Color32 = Color32::from_rgb(14, 165, 233); // #0EA5E9 (Electric Cyan)
pub const ACCENT_PRIMARY_DARK: Color32 = Color32::from_rgb(2, 132, 199);
pub const ACCENT_EMERALD: Color32 = Color32::from_rgb(16, 185, 129); // #10B981
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(245, 158, 11);   // #F59E0B
pub const ACCENT_DANGER: Color32 = Color32::from_rgb(239, 68, 68);   // #EF4444
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);  // #F1F5F9
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184);// #94A3B8
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(43, 56, 82);    // #2B3852

pub fn apply_theme_and_fonts(ctx: &egui::Context) {
    setup_cjk_fonts(ctx);

    let mut visuals = Visuals::dark();
    visuals.window_fill = BG_MAIN;
    visuals.panel_fill = BG_MAIN;
    visuals.faint_bg_color = BG_CARD;
    visuals.extreme_bg_color = BG_SIDEBAR;
    visuals.override_text_color = Some(TEXT_PRIMARY);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = BG_CARD;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = BG_CARD_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = ACCENT_PRIMARY_DARK;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.selection.bg_fill = ACCENT_PRIMARY.linear_multiply(0.32);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_PRIMARY);

    ctx.set_visuals(visuals);
}

fn setup_cjk_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let font_slots: &[(&str, &[&str])] = &[
        (
            "cjk_jp",
            &[
                r"C:\Windows\Fonts\YuGothM.ttc",
                r"C:\Windows\Fonts\YuGothR.ttc",
                r"C:\Windows\Fonts\meiryo.ttc",
            ],
        ),
        (
            "cjk_sc",
            &[r"C:\Windows\Fonts\msyh.ttc", r"C:\Windows\Fonts\simhei.ttf"],
        ),
        ("cjk_tc", &[r"C:\Windows\Fonts\msjh.ttc"]),
    ];

    let mut insert_idx = 0usize;
    for (name, paths) in font_slots {
        for path in *paths {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert((*name).to_owned(), Arc::new(FontData::from_owned(bytes)));
                fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(insert_idx, (*name).to_owned());
                fonts
                    .families
                    .entry(FontFamily::Monospace)
                    .or_default()
                    .push((*name).to_owned());
                insert_idx += 1;
                break;
            }
        }
    }

    ctx.set_fonts(fonts);
}
