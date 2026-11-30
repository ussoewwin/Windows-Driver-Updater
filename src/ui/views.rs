use crate::backup;
use crate::i18n::{t, tf, Arg, Lang, LANG_LABELS, LANG_NAMES};
use crate::installer;
use crate::models::{
    DriverInfo, DriverStatus, GhostDevice, HistoryAction, RuntimeStatus, UpdateHistoryEntry,
};
use crate::tools;
use crate::ui::theme::*;
use crate::ui::{DriverUpdaterApp, ScanSubView, SidebarTab, ToolSubView, WorkerEvent};
use crate::utils;
use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2,
};
use std::thread;

/// Original Wide Navigation Sidebar (Deep Slate + Electric Cyan).
pub fn render_sidebar(app: &mut DriverUpdaterApp, ctx: &egui::Context) {
    let lang = app.lang();
    egui::SidePanel::left("du_sidebar")
        .exact_width(184.0)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(BG_SIDEBAR)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(egui::Margin::symmetric(14, 16)),
        )
        .show(ctx, |ui| {
            // App Brand Header (Circular brand logo + title)
            ui.horizontal(|ui| {
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                ui.painter().image(
                    app.logo_texture.id(),
                    logo_rect.shrink(1.5),
                    uv,
                    Color32::WHITE,
                );
                ui.painter().circle_stroke(
                    logo_rect.center(),
                    16.5,
                    Stroke::new(1.5_f32, ACCENT_PRIMARY),
                );
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("DriverUpdater").size(14.5).strong().color(TEXT_PRIMARY));
                    ui.label(RichText::new("v1.0  Open Source").size(10.0).color(TEXT_SECONDARY));
                });
            });

            ui.add_space(22.0);
            ui.separator();
            ui.add_space(14.0);

            // Nav Item 1: Scan / Updates
            let scan_label = if app.scan_view == ScanSubView::Results {
                t(lang, "NavUpdate")
            } else {
                t(lang, "NavScan")
            };
            let outdated = app.outdated_count();
            if sidebar_pill_item(
                ui,
                app.tab == SidebarTab::Scan,
                "▲",
                scan_label,
                if outdated > 0 { Some(outdated) } else { None },
            ) {
                app.tab = SidebarTab::Scan;
            }

            ui.add_space(6.0);

            // Nav Item 2: Diagnostics & Repair Tools
            let tool_badge = if !app.hvci_issues.is_empty() {
                Some(app.hvci_issues.len())
            } else {
                None
            };
            if sidebar_pill_item(
                ui,
                app.tab == SidebarTab::Tools,
                "⚙",
                t(lang, "NavTools"),
                tool_badge,
            ) {
                app.tab = SidebarTab::Tools;
            }

            ui.add_space(6.0);

            // Nav Item 3: Settings
            if sidebar_pill_item(
                ui,
                app.tab == SidebarTab::Settings,
                "☰",
                t(lang, "Settings"),
                None,
            ) {
                app.tab = SidebarTab::Settings;
            }

            // Bottom System Snapshot & Elevation Status
            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                ui.add_space(4.0);
                if app.is_admin {
                    egui::Frame::new()
                        .fill(ACCENT_EMERALD.linear_multiply(0.14))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(format!("● {}", t(lang, "AdminActive")))
                                    .size(11.0)
                                    .color(ACCENT_EMERALD),
                            );
                        });
                } else {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(t(lang, "RelaunchAdmin"))
                                    .size(11.5)
                                    .color(TEXT_PRIMARY),
                            )
                            .fill(BG_CARD)
                            .min_size(Vec2::new(ui.available_width(), 28.0)),
                        )
                        .clicked()
                    {
                        if let Err(e) = utils::relaunch_as_admin() {
                            app.toast_message = Some((e, true));
                        }
                    }
                }

                ui.add_space(10.0);
                // Compact local hardware card inside sidebar (top-down order: CPU -> GPU -> RAM)
                egui::Frame::new()
                    .fill(BG_CARD)
                    .corner_radius(CornerRadius::same(8))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&app.sys_summary.cpu_name)
                                        .size(10.5)
                                        .color(TEXT_PRIMARY),
                                )
                                .truncate(),
                            );
                            if let Some(gpu) = app.sys_summary.gpus.first() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(gpu).size(10.0).color(TEXT_SECONDARY),
                                    )
                                    .truncate(),
                                );
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "RAM {:.1} / {:.1} GB",
                                        app.sys_summary.used_ram_gb, app.sys_summary.total_ram_gb
                                    ))
                                    .size(10.0)
                                    .color(TEXT_SECONDARY),
                                )
                                .truncate(),
                            );
                        });
                    });
            });
        });
}

fn sidebar_pill_item(
    ui: &mut Ui,
    selected: bool,
    icon: &str,
    label: &str,
    badge: Option<usize>,
) -> bool {
    let size = Vec2::new(ui.available_width(), 40.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if selected {
            ACCENT_PRIMARY.linear_multiply(0.16)
        } else if resp.hovered() {
            BG_CARD
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, CornerRadius::same(8), bg);
        if selected {
            let bar = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + 8.0),
                Vec2::new(3.0, rect.height() - 16.0),
            );
            painter.rect_filled(bar, CornerRadius::same(2), ACCENT_PRIMARY);
        }

        let fg = if selected {
            ACCENT_PRIMARY
        } else if resp.hovered() {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };

        painter.text(
            Pos2::new(rect.left() + 18.0, rect.center().y),
            Align2::CENTER_CENTER,
            icon,
            FontId::proportional(15.0),
            fg,
        );
        painter.text(
            Pos2::new(rect.left() + 36.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            if selected { TEXT_PRIMARY } else { fg },
        );

        if let Some(count) = badge {
            let b_rect = Rect::from_center_size(
                Pos2::new(rect.right() - 18.0, rect.center().y),
                Vec2::new(24.0, 18.0),
            );
            painter.rect_filled(b_rect, CornerRadius::same(9), ACCENT_AMBER);
            painter.text(
                b_rect.center(),
                Align2::CENTER_CENTER,
                count.to_string(),
                FontId::proportional(10.5),
                Color32::from_rgb(20, 16, 8),
            );
        }
    }
    resp.clicked()
}

/// Clean frameless top titlebar with breadcrumb navigation and crisp vector window buttons.
pub fn render_top_titlebar(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    let total_w = ui.available_width();
    let (rect, title_resp) =
        ui.allocate_exact_size(Vec2::new(total_w, 42.0), Sense::click_and_drag());
    let painter = ui.painter();

    // Subtle bottom divider
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.bottom()),
            Pos2::new(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0_f32, BORDER_SUBTLE),
    );

    if title_resp.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if title_resp.double_clicked() {
        let is_max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
    }

    let can_go_back = (app.tab == SidebarTab::Scan && app.scan_view == ScanSubView::Results)
        || (app.tab == SidebarTab::Tools && app.tool_view != ToolSubView::Dashboard);

    let mut left_x = rect.left() + 18.0;
    if can_go_back {
        let back_rect =
            Rect::from_min_size(Pos2::new(left_x, rect.top() + 7.0), Vec2::new(28.0, 28.0));
        let resp = ui.interact(back_rect, ui.id().with("back_btn"), Sense::click());
        if resp.hovered() {
            painter.rect_filled(back_rect, CornerRadius::same(6), BG_CARD_HOVER);
        }
        painter.text(
            back_rect.center(),
            Align2::CENTER_CENTER,
            "←",
            FontId::proportional(16.0),
            if resp.hovered() {
                Color32::WHITE
            } else {
                TEXT_SECONDARY
            },
        );
        if resp.clicked() {
            if app.tab == SidebarTab::Scan {
                app.scan_view = ScanSubView::Home;
            } else {
                app.tool_view = ToolSubView::Dashboard;
            }
        }
        left_x += 36.0;
    }

    let breadcrumb = match app.tab {
        SidebarTab::Scan => match app.scan_view {
            ScanSubView::Home => t(lang, "NavScan"),
            ScanSubView::Results => t(lang, "NavUpdate"),
        },
        SidebarTab::Tools => t(lang, "NavTools"),
        SidebarTab::Settings => t(lang, "Settings"),
    };
    painter.text(
        Pos2::new(left_x, rect.center().y),
        Align2::LEFT_CENTER,
        breadcrumb,
        FontId::proportional(13.5),
        TEXT_SECONDARY,
    );

    // Right window controls
    let btn_w = 36.0;
    let btn_h = 30.0;
    let y0 = rect.top() + 6.0;

    let close_rect =
        Rect::from_min_size(Pos2::new(rect.right() - btn_w - 6.0, y0), Vec2::new(btn_w, btn_h));
    let max_rect =
        Rect::from_min_size(Pos2::new(close_rect.left() - btn_w, y0), Vec2::new(btn_w, btn_h));
    let min_rect =
        Rect::from_min_size(Pos2::new(max_rect.left() - btn_w, y0), Vec2::new(btn_w, btn_h));
    let hist_rect =
        Rect::from_min_size(Pos2::new(min_rect.left() - 104.0, y0), Vec2::new(98.0, btn_h));

    let hist_resp = ui
        .interact(hist_rect, ui.id().with("win_history"), Sense::click())
        .on_hover_text(t(lang, "HistoryTitle"));
    if hist_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        painter.rect_filled(hist_rect, CornerRadius::same(6), BG_CARD_HOVER);
    }
    let hist_col = if app.show_history_modal || hist_resp.hovered() {
        ACCENT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    painter.text(
        hist_rect.center(),
        Align2::CENTER_CENTER,
        format!("🕒 {}", t(lang, "LinkViewHistory")),
        FontId::proportional(11.5),
        hist_col,
    );
    if hist_resp.clicked() {
        app.show_history_modal = !app.show_history_modal;
    }

    let min_resp = ui.interact(min_rect, ui.id().with("win_min"), Sense::click());
    if min_resp.hovered() {
        painter.rect_filled(min_rect, CornerRadius::same(4), BG_CARD_HOVER);
    }
    let min_col = if min_resp.hovered() { Color32::WHITE } else { TEXT_SECONDARY };
    let mc = min_rect.center();
    painter.line_segment(
        [Pos2::new(mc.x - 5.5, mc.y), Pos2::new(mc.x + 5.5, mc.y)],
        Stroke::new(1.1_f32, min_col),
    );
    if min_resp.clicked() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }

    let max_resp = ui.interact(max_rect, ui.id().with("win_max"), Sense::click());
    if max_resp.hovered() {
        painter.rect_filled(max_rect, CornerRadius::same(4), BG_CARD_HOVER);
    }
    let max_col = if max_resp.hovered() { Color32::WHITE } else { TEXT_SECONDARY };
    painter.rect_stroke(
        Rect::from_center_size(max_rect.center(), Vec2::new(10.0, 9.0)),
        CornerRadius::ZERO,
        Stroke::new(1.1_f32, max_col),
        StrokeKind::Middle,
    );
    if max_resp.clicked() {
        let is_max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
    }

    let close_resp = ui.interact(close_rect, ui.id().with("win_close"), Sense::click());
    if close_resp.hovered() {
        painter.rect_filled(close_rect, CornerRadius::same(4), ACCENT_DANGER);
    }
    let close_col = if close_resp.hovered() { Color32::WHITE } else { TEXT_SECONDARY };
    let cc = close_rect.center();
    painter.line_segment(
        [Pos2::new(cc.x - 5.0, cc.y - 5.0), Pos2::new(cc.x + 5.0, cc.y + 5.0)],
        Stroke::new(1.1_f32, close_col),
    );
    painter.line_segment(
        [Pos2::new(cc.x + 5.0, cc.y - 5.0), Pos2::new(cc.x - 5.0, cc.y + 5.0)],
        Stroke::new(1.1_f32, close_col),
    );
    if close_resp.clicked() {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

pub fn render_toast_banner(app: &mut DriverUpdaterApp, ui: &mut Ui, msg: &str, is_err: bool) {
    let bg = if is_err {
        Color32::from_rgb(127, 29, 29)
    } else {
        Color32::from_rgb(6, 78, 59)
    };
    egui::Frame::new()
        .fill(bg)
        .inner_margin(egui::Margin::symmetric(18, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(msg).color(Color32::WHITE).size(12.5));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::Button::new("✕").frame(false)).clicked() {
                        app.toast_message = None;
                    }
                });
            });
        });
}

/// Original Dashboard Home Screen:
/// 4 KPI stat cards at top + central cyan hexagon hero panel + primary scan button.
pub fn render_scan_home(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(28, 22))
            .show(ui, |ui| {
                let avail_w = ui.available_width();
                let gap = 12.0;
                let card_w = ((avail_w - gap * 3.0) / 4.0).max(140.0);

                // Row 1: 4 KPI Summary Cards
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    kpi_card(
                        ui,
                        card_w,
                        t(lang, "NavScan"),
                        if app.has_scanned_once {
                            app.drivers.len().to_string()
                        } else {
                            "—".to_string()
                        },
                        ACCENT_PRIMARY,
                    );
                    kpi_card(
                        ui,
                        card_w,
                        t(lang, "NavUpdate"),
                        if app.has_scanned_once {
                            app.outdated_count().to_string()
                        } else {
                            "—".to_string()
                        },
                        if app.outdated_count() > 0 {
                            ACCENT_AMBER
                        } else {
                            ACCENT_EMERALD
                        },
                    );
                    kpi_card(
                        ui,
                        card_w,
                        "DLL / Runtime",
                        format!(
                            "{}/{}",
                            app.missing_dlls.iter().filter(|d| d.present).count(),
                            app.missing_dlls.len()
                        ),
                        ACCENT_EMERALD,
                    );
                    kpi_card(
                        ui,
                        card_w,
                        t(lang, "TileCleanGhost"),
                        app.ghost_devices.len().to_string(),
                        if app.ghost_devices.is_empty() {
                            TEXT_SECONDARY
                        } else {
                            ACCENT_AMBER
                        },
                    );
                });

                ui.add_space(24.0);

                // Row 2: Central Original Hero Card (Hexagon Scanner Emblem + Status + Primary CTA)
                egui::Frame::new()
                    .fill(BG_CARD)
                    .corner_radius(CornerRadius::same(14))
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(32, 36))
                    .show(ui, |ui| {
                        ui.set_width(avail_w - 64.0);
                        ui.vertical_centered(|ui| {
                            // Clickable Circular Brand Logo Scan Emblem
                            let (orb_rect, orb_resp) =
                                ui.allocate_exact_size(Vec2::splat(168.0), Sense::click());
                            if orb_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let c = orb_rect.center();
                            let p = ui.painter();
                            let time = ui.input(|i| i.time) as f32;

                            // Outer soft glow ring
                            let ring_accent = if app.is_busy {
                                ACCENT_EMERALD
                            } else if app.outdated_count() > 0 {
                                ACCENT_AMBER
                            } else if orb_resp.hovered() {
                                Color32::from_rgb(56, 189, 248)
                            } else {
                                ACCENT_PRIMARY
                            };
                            p.circle_filled(c, 80.0, ring_accent.linear_multiply(0.10));
                            p.circle_stroke(c, 78.0, Stroke::new(1.5_f32, ring_accent.linear_multiply(0.35)));

                            // Crisp circular logo.png inside the scan orb
                            let img_rect = Rect::from_center_size(c, Vec2::splat(134.0));
                            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                            p.image(app.logo_texture.id(), img_rect, uv, Color32::WHITE);

                            // Primary border ring around logo
                            p.circle_stroke(c, 69.0, Stroke::new(3.0_f32, ring_accent));

                            if app.is_busy {
                                // Smooth rotating progress arc around the circular logo
                                let start = time * 3.0;
                                draw_arc(
                                    p,
                                    c,
                                    74.0,
                                    start,
                                    start + 2.4,
                                    Stroke::new(3.5_f32, ACCENT_EMERALD),
                                );
                                // Progress pill badge overlaid neatly at bottom of orb
                                let pct_rect = Rect::from_center_size(
                                    Pos2::new(c.x, c.y + 62.0),
                                    Vec2::new(62.0, 24.0),
                                );
                                p.rect_filled(pct_rect, CornerRadius::same(12), BG_SIDEBAR);
                                p.rect_stroke(
                                    pct_rect,
                                    CornerRadius::same(12),
                                    Stroke::new(1.2_f32, ACCENT_EMERALD),
                                    StrokeKind::Inside,
                                );
                                p.text(
                                    pct_rect.center(),
                                    Align2::CENTER_CENTER,
                                    format!("{:.0}%", app.progress * 100.0),
                                    FontId::proportional(12.5),
                                    Color32::WHITE,
                                );
                            }

                            if orb_resp.clicked() {
                                if app.is_busy {
                                    app.stop_current_task();
                                } else {
                                    app.start_full_scan();
                                }
                            }

                            ui.add_space(16.0);

                            let headline = if app.is_busy {
                                app.busy_title.clone()
                            } else if !app.has_scanned_once {
                                t(lang, "HomePrompt").to_string()
                            } else if app.outdated_count() == 0 {
                                t(lang, "HomeAllUpToDate").to_string()
                            } else {
                                tf(lang, "HomeOutdatedFmt", &[Arg::from(app.outdated_count())])
                            };
                            ui.label(RichText::new(headline).size(19.0).strong().color(TEXT_PRIMARY));

                            ui.add_space(6.0);
                            if app.is_busy {
                                ui.label(
                                    RichText::new(&app.busy_detail)
                                        .size(12.5)
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add_space(10.0);
                                let bar_w = (avail_w * 0.55).clamp(240.0, 480.0);
                                let (bar_rect, _) =
                                    ui.allocate_exact_size(Vec2::new(bar_w, 6.0), Sense::hover());
                                ui.painter().rect_filled(bar_rect, CornerRadius::same(3), BG_PILL);
                                let fill = Rect::from_min_size(
                                    bar_rect.min,
                                    Vec2::new(bar_rect.width() * app.progress.clamp(0.02, 1.0), 6.0),
                                );
                                ui.painter()
                                    .rect_filled(fill, CornerRadius::same(3), ACCENT_PRIMARY);
                            } else {
                                ui.label(
                                    RichText::new("Windows Update COM  •  Vendor Official API  •  Microsoft Update Catalog")
                                        .size(11.5)
                                        .color(TEXT_SECONDARY),
                                );
                            }

                            ui.add_space(22.0);

                            // Primary Action Buttons
                            ui.horizontal(|ui| {
                                let total_btn_w = if app.has_scanned_once && !app.is_busy {
                                    390.0
                                } else {
                                    190.0
                                };
                                let pad = ((ui.available_width() - total_btn_w) / 2.0).max(0.0);
                                ui.add_space(pad);

                                if app.is_busy {
                                    if danger_action_button(
                                        ui,
                                        t(lang, "BtnStop"),
                                        Vec2::new(190.0, 40.0),
                                    ) {
                                        app.stop_current_task();
                                    }
                                } else {
                                    if primary_action_button(
                                        ui,
                                        t(lang, "BtnScan"),
                                        Vec2::new(190.0, 40.0),
                                    ) {
                                        app.start_full_scan();
                                    }
                                    if app.has_scanned_once {
                                        ui.add_space(10.0);
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(tf(
                                                        lang,
                                                        "LinkShowResults",
                                                        &[Arg::from(app.drivers.len())],
                                                    ))
                                                    .size(13.0)
                                                    .color(TEXT_PRIMARY),
                                                )
                                                .fill(BG_PILL)
                                                .corner_radius(CornerRadius::same(8))
                                                .min_size(Vec2::new(190.0, 40.0)),
                                            )
                                            .clicked()
                                        {
                                            app.scan_view = ScanSubView::Results;
                                        }
                                    }
                                }
                            });
                        });
                    });
            });
    });
}

fn kpi_card(ui: &mut Ui, width: f32, title: &str, value: String, accent: Color32) {
    egui::Frame::new()
        .fill(BG_CARD)
        .corner_radius(CornerRadius::same(10))
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width((width - 28.0).max(100.0));
            ui.add(
                egui::Label::new(RichText::new(title).size(11.5).color(TEXT_SECONDARY)).truncate(),
            );
            ui.add_space(4.0);
            ui.label(RichText::new(value).size(22.0).strong().color(accent));
        });
}

#[derive(Clone)]
enum DriverRowAction {
    Install(String),
    ToggleIgnore(String),
    ToggleIgnoreGhost(String),
    ShowDetail(DriverInfo),
    OpenNetworkFix,
    OpenAudioFix,
    OpenDisplayFix,
    RestartDevice(String),
    Rollback(DriverInfo),
    Uninstall(DriverInfo),
    BackupSingle(DriverInfo),
    ExportList,
}

/// Scan Results / Update Screen
pub fn render_scan_results(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    let panel_w = ui.available_width();
    let all_up_to_date = !app.is_busy && app.outdated_count() == 0;

    egui::Frame::new()
        .fill(BG_MAIN)
        .inner_margin(egui::Margin::symmetric(24, 14))
        .show(ui, |ui| {
            let inner_w = (panel_w - 48.0).max(400.0);
            ui.set_width(inner_w);

            if all_up_to_date {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(t(lang, "HomeAllUpToDate"))
                                .size(19.0)
                                .strong()
                                .color(ACCENT_EMERALD),
                        );
                        ui.horizontal(|ui| {
                            let summary_txt = if !app.update_history.is_empty() {
                                tf(
                                    lang,
                                    "HistoryCountFmt",
                                    &[Arg::from(app.update_history.len())],
                                )
                            } else {
                                tf(
                                    lang,
                                    "ResSummaryFmt",
                                    &[Arg::from(app.drivers.len()), Arg::from(app.runtimes.len())],
                                )
                            };
                            ui.label(
                                RichText::new(summary_txt)
                                    .size(12.5)
                                    .color(TEXT_SECONDARY),
                            );
                            ui.add_space(6.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(t(lang, "LinkViewHistory"))
                                            .size(12.5)
                                            .underline()
                                            .color(ACCENT_PRIMARY),
                                    )
                                    .frame(false),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                app.show_history_modal = true;
                            }
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_action_button(ui, t(lang, "BtnRescan"), Vec2::new(116.0, 34.0)) {
                            app.start_full_scan();
                        }
                    });
                });
            } else {
                ui.horizontal(|ui| {
                    let btn_w = 126.0;
                    let mid_width = (inner_w - btn_w - 20.0).max(240.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(mid_width, 58.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_width(mid_width);
                            let heading = if app.is_busy {
                                app.busy_title.clone()
                            } else {
                                tf(lang, "ResOutdatedTitle", &[Arg::from(app.outdated_count())])
                            };
                            ui.label(RichText::new(heading).size(17.0).strong().color(TEXT_PRIMARY));
                            ui.add_space(4.0);

                            let (bar_rect, _) =
                                ui.allocate_exact_size(Vec2::new(mid_width, 5.0), Sense::hover());
                            ui.painter()
                                .rect_filled(bar_rect, CornerRadius::same(3), BG_PILL);
                            let frac = if app.is_busy {
                                app.progress.clamp(0.02, 1.0)
                            } else {
                                1.0
                            };
                            let fill_rect = Rect::from_min_size(
                                bar_rect.min,
                                Vec2::new(bar_rect.width() * frac, bar_rect.height()),
                            );
                            let bar_col = if app.is_busy {
                                ACCENT_PRIMARY
                            } else {
                                ACCENT_AMBER
                            };
                            ui.painter()
                                .rect_filled(fill_rect, CornerRadius::same(3), bar_col);

                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.set_width(mid_width);
                                let sub = if app.is_busy {
                                    app.busy_detail.clone()
                                } else {
                                    tf(
                                        lang,
                                        "ResSummaryFmt",
                                        &[Arg::from(app.drivers.len()), Arg::from(app.runtimes.len())],
                                    )
                                };
                                ui.label(RichText::new(sub).size(12.0).color(TEXT_SECONDARY));
                                if !app.is_busy {
                                    ui.add_space(8.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(t(lang, "LinkViewHistory"))
                                                    .size(12.0)
                                                    .underline()
                                                    .color(ACCENT_PRIMARY),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        app.show_history_modal = true;
                                    }
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .checkbox(
                                            &mut app.config.auto_reboot_after_update,
                                            RichText::new(t(lang, "ChkAutoReboot"))
                                                .size(12.0)
                                                .color(TEXT_SECONDARY),
                                        )
                                        .changed()
                                    {
                                        let _ = utils::save_config(&app.config);
                                    }
                                });
                            });
                        },
                    );

                    ui.add_space(12.0);

                    if app.is_busy {
                        if danger_action_button(ui, t(lang, "BtnStop"), Vec2::new(btn_w, 36.0)) {
                            app.stop_current_task();
                        }
                    } else if primary_action_button(
                        ui,
                        t(lang, "BtnUpdateNow"),
                        Vec2::new(btn_w, 36.0),
                    ) {
                        app.start_install_all_outdated();
                    }
                });
            }
        });

    if app.show_search_box {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(24, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t(lang, "LblSearch"))
                            .color(TEXT_SECONDARY)
                            .size(12.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.search_query)
                            .hint_text(t(lang, "SearchHint"))
                            .desired_width(280.0),
                    );
                    if ui.button(t(lang, "BtnClear")).clicked() {
                        app.search_query.clear();
                    }
                });
            });
    }

    let query = app.search_query.to_lowercase();
    let mut row_action: Option<DriverRowAction> = None;
    let mut install_runtime_req: Option<(String, String, String)> = None;

    let list_card_w = (panel_w - 66.0).max(400.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(24, 6))
                .show(ui, |ui| {
                    ui.set_width(list_card_w);
                    let outdated: Vec<DriverInfo> = app
                        .drivers
                        .iter()
                        .filter(|d| {
                            matches!(
                                d.status,
                                DriverStatus::Outdated
                                    | DriverStatus::Installing
                                    | DriverStatus::Failed(_)
                            ) && matches_query(d, &query)
                        })
                        .cloned()
                        .collect();

                    if !outdated.is_empty() {
                        section_header(
                            ui,
                            &tf(lang, "SecOutdated", &[Arg::from(outdated.len())]),
                            &mut app.expand_outdated,
                            Some(&mut app.show_search_box),
                        );
                        if app.expand_outdated {
                            for drv in &outdated {
                                render_driver_row(
                                    ui,
                                    lang,
                                    list_card_w,
                                    drv,
                                    app.is_busy,
                                    &mut row_action,
                                );
                                ui.add_space(6.0);
                            }
                        }
                        ui.add_space(12.0);
                    }

                    let filtered_rts: Vec<_> = app
                        .runtimes
                        .iter()
                        .filter(|r| query.is_empty() || r.name.to_lowercase().contains(&query))
                        .cloned()
                        .collect();

                    if !filtered_rts.is_empty() {
                        section_header(
                            ui,
                            &tf(lang, "SecGameDrivers", &[Arg::from(filtered_rts.len())]),
                            &mut app.expand_runtimes,
                            if outdated.is_empty() {
                                Some(&mut app.show_search_box)
                            } else {
                                None
                            },
                        );
                        if app.expand_runtimes {
                            for rt in &filtered_rts {
                                render_runtime_row(
                                    ui,
                                    lang,
                                    list_card_w,
                                    rt,
                                    app.is_busy,
                                    &mut install_runtime_req,
                                );
                                ui.add_space(6.0);
                            }
                        }
                        ui.add_space(12.0);
                    }

                    let uptodate: Vec<DriverInfo> = app
                        .drivers
                        .iter()
                        .filter(|d| {
                            matches!(
                                d.status,
                                DriverStatus::UpToDate
                                    | DriverStatus::Updated
                                    | DriverStatus::Ignored
                            ) && matches_query(d, &query)
                        })
                        .cloned()
                        .collect();

                    section_header(
                        ui,
                        &tf(lang, "SecUpToDate", &[Arg::from(uptodate.len())]),
                        &mut app.expand_uptodate,
                        None,
                    );
                    if app.expand_uptodate {
                        for drv in &uptodate {
                            render_driver_row(
                                ui,
                                lang,
                                list_card_w,
                                drv,
                                app.is_busy,
                                &mut row_action,
                            );
                            ui.add_space(6.0);
                        }
                    }
                    ui.add_space(16.0);
                });
        });

    if let Some(act) = row_action {
        execute_driver_row_action(app, act);
    }
    if let Some((rid, wid, name)) = install_runtime_req {
        app.start_install_runtime(rid, wid, name);
    }
}

fn execute_driver_row_action(app: &mut DriverUpdaterApp, act: DriverRowAction) {
    match act {
        DriverRowAction::Install(id) => app.start_install_single_driver(id),
        DriverRowAction::ToggleIgnore(id) => app.toggle_ignore_driver(&id),
        DriverRowAction::ToggleIgnoreGhost(id) => app.toggle_ignore_ghost_device(&id),
        DriverRowAction::ShowDetail(drv) => app.selected_driver_detail = Some(drv),
        DriverRowAction::OpenNetworkFix => {
            app.tab = SidebarTab::Tools;
            app.tool_view = ToolSubView::FixNetwork;
        }
        DriverRowAction::OpenAudioFix => {
            app.tab = SidebarTab::Tools;
            app.tool_view = ToolSubView::FixAudio;
        }
        DriverRowAction::OpenDisplayFix => {
            app.tab = SidebarTab::Tools;
            app.tool_view = ToolSubView::FixResolution;
            app.is_busy = true;
            app.refresh_display_modes();
        }
        DriverRowAction::RestartDevice(dev_id) => {
            let tx = app.tx.clone();
            app.is_busy = true;
            thread::spawn(move || {
                let res = tools::repair_single_error_device(&dev_id);
                let _ = tx.send(WorkerEvent::Toast {
                    message: res.clone().unwrap_or_else(|e| e),
                    is_error: res.is_err(),
                });
            });
        }
        DriverRowAction::Rollback(drv) => {
            let tx = app.tx.clone();
            let dir = app.config.backup_dir.clone();
            app.is_busy = true;
            thread::spawn(move || {
                let res = backup::rollback_device_driver(&drv.device_id, &drv.device_name, &dir);
                if let Ok(msg) = &res {
                    let now = chrono::Local::now();
                    let _ = tx.send(WorkerEvent::HistoryRecorded(UpdateHistoryEntry {
                        timestamp: now.format("%Y-%m-%d %H:%M:%S").to_string(),
                        date_group: now.format("%Y-%m-%d").to_string(),
                        item_name: drv.device_name.clone(),
                        category_icon: drv.category_icon().to_string(),
                        action: HistoryAction::Rollback,
                        old_version: drv.driver_version.clone(),
                        new_version: "Previous".to_string(),
                        source: "Local".to_string(),
                        success: true,
                        detail: msg.clone(),
                    }));
                }
                let _ = tx.send(WorkerEvent::Toast {
                    message: res.clone().unwrap_or_else(|e| e),
                    is_error: res.is_err(),
                });
            });
        }
        DriverRowAction::Uninstall(drv) => {
            let tx = app.tx.clone();
            let dir = app.config.backup_dir.clone();
            app.is_busy = true;
            let dev_id_for_ghost = drv.device_id.clone();
            app.ghost_devices
                .retain(|x| !x.instance_id.eq_ignore_ascii_case(&dev_id_for_ghost));
            thread::spawn(move || {
                let res = backup::uninstall_device_driver(
                    &drv.device_id,
                    &drv.inf_name,
                    &drv.device_name,
                    &dir,
                );
                if let Ok(msg) = &res {
                    let now = chrono::Local::now();
                    let _ = tx.send(WorkerEvent::HistoryRecorded(UpdateHistoryEntry {
                        timestamp: now.format("%Y-%m-%d %H:%M:%S").to_string(),
                        date_group: now.format("%Y-%m-%d").to_string(),
                        item_name: drv.device_name.clone(),
                        category_icon: drv.category_icon().to_string(),
                        action: HistoryAction::Uninstall,
                        old_version: drv.driver_version.clone(),
                        new_version: "Removed".to_string(),
                        source: "Local".to_string(),
                        success: true,
                        detail: msg.clone(),
                    }));
                }
                let _ = tx.send(WorkerEvent::Toast {
                    message: res.clone().unwrap_or_else(|e| e),
                    is_error: res.is_err(),
                });
            });
        }
        DriverRowAction::BackupSingle(drv) => {
            let tx = app.tx.clone();
            let dir = app.config.backup_dir.clone();
            app.is_busy = true;
            thread::spawn(move || {
                let res = backup::backup_single_driver(&drv.inf_name, &drv.device_name, &dir);
                let _ = tx.send(WorkerEvent::Toast {
                    message: res.clone().unwrap_or_else(|e| e),
                    is_error: res.is_err(),
                });
                let backups = backup::list_driver_backups(&dir);
                let restore_points = backup::list_system_restore_points();
                let _ = tx.send(WorkerEvent::BackupsLoaded {
                    backups,
                    restore_points,
                });
            });
        }
        DriverRowAction::ExportList => {
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name("driver_list.txt")
                .add_filter("Text / CSV / JSON", &["txt", "csv", "json"])
                .save_file()
            {
                match backup::export_driver_list(&app.drivers, &path) {
                    Ok(msg) => app.toast_message = Some((msg, false)),
                    Err(e) => app.toast_message = Some((e, true)),
                }
            }
        }
    }
}

/// Tools Router
pub fn render_tools_router(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    match app.tool_view {
        ToolSubView::Dashboard => render_tools_dashboard(app, ui),
        ToolSubView::BackupRestore => render_tool_backup_restore(app, ui),
        ToolSubView::FixAudio => render_tool_fix_audio(app, ui),
        ToolSubView::FixDeviceError => render_tool_fix_device_error(app, ui),
        ToolSubView::CleanGhostDevices => render_tool_clean_ghost_devices(app, ui),
        ToolSubView::FixNetwork => render_tool_fix_network(app, ui),
        ToolSubView::FixResolution => render_tool_fix_resolution(app, ui),
        ToolSubView::FixMissingGameDlls => render_tool_missing_game_dlls(app, ui),
        ToolSubView::FixIncompatibleDrivers => render_tool_hvci_drivers(app, ui),
        ToolSubView::OfflineUpdater => render_tool_offline_updater(app, ui),
        ToolSubView::SystemInfo => render_tool_system_info(app, ui),
    }
}

/// Original Uniform 2-Column Card Grid for Diagnostics & Maintenance Tools (100% original layout).
fn render_tools_dashboard(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(28, 18))
            .show(ui, |ui| {
                // Category 1: System Diagnostics & Repair (6 tools in uniform 2-col grid)
                cyan_section_heading(ui, t(lang, "ToolsHotHeader"));
                ui.add_space(10.0);

                let active_ghosts_n = app.active_ghost_count();
                let ghost_badge = if active_ghosts_n == 0 {
                    None
                } else {
                    Some(tf(lang, "GhostCountFmt", &[Arg::from(active_ghosts_n)]))
                };

                ui.columns(2, |cols| {
                    if modern_tool_card(
                        &mut cols[0],
                        "🔊",
                        t(lang, "TileFixAudio"),
                        "Audiosrv / AudioEndpointBuilder",
                        None,
                    ) {
                        app.tool_view = ToolSubView::FixAudio;
                    }
                    cols[0].add_space(10.0);
                    if modern_tool_card(
                        &mut cols[0],
                        "🔌",
                        t(lang, "TileCleanGhost"),
                        "PnP non-present device cleanup",
                        ghost_badge.as_deref(),
                    ) {
                        app.tool_view = ToolSubView::CleanGhostDevices;
                        app.is_busy = true;
                        app.refresh_ghost_devices_silent();
                    }
                    cols[0].add_space(10.0);
                    if modern_tool_card(
                        &mut cols[0],
                        "🖥",
                        t(lang, "TileFixResolution"),
                        "Display adapter & refresh rate",
                        None,
                    ) {
                        app.tool_view = ToolSubView::FixResolution;
                        app.is_busy = true;
                        app.refresh_display_modes();
                    }

                    if modern_tool_card(
                        &mut cols[1],
                        "🔧",
                        t(lang, "TileFixDevErr"),
                        "ConfigManagerErrorCode diagnostics",
                        None,
                    ) {
                        app.tool_view = ToolSubView::FixDeviceError;
                        app.is_busy = true;
                        app.refresh_error_devices();
                    }
                    cols[1].add_space(10.0);
                    if modern_tool_card(
                        &mut cols[1],
                        "🌐",
                        t(lang, "TileFixNetwork"),
                        "DNS / Winsock / TCP-IP / NIC",
                        None,
                    ) {
                        app.tool_view = ToolSubView::FixNetwork;
                    }
                    cols[1].add_space(10.0);
                    if modern_tool_card(
                        &mut cols[1],
                        "🎮",
                        t(lang, "TileMissingDll"),
                        "DirectX / VC++ / Vulkan / OpenAL",
                        None,
                    ) {
                        app.tool_view = ToolSubView::FixMissingGameDlls;
                        app.refresh_missing_dlls();
                    }
                });

                ui.add_space(22.0);

                // Category 2: Maintenance & Advanced Utilities (4 tools in uniform 2-col grid)
                cyan_section_heading(ui, t(lang, "ToolsOtherHeader"));
                ui.add_space(10.0);

                ui.columns(2, |cols| {
                    if modern_tool_card(
                        &mut cols[0],
                        "💾",
                        t(lang, "TileBackup"),
                        "pnputil export & System Restore",
                        None,
                    ) {
                        app.tool_view = ToolSubView::BackupRestore;
                        app.refresh_backups();
                    }
                    cols[0].add_space(10.0);
                    if modern_tool_card(
                        &mut cols[0],
                        "📦",
                        t(lang, "TileOffline"),
                        "Export profile & offline package",
                        None,
                    ) {
                        app.tool_view = ToolSubView::OfflineUpdater;
                    }

                    if modern_tool_card(
                        &mut cols[1],
                        "🛡",
                        t(lang, "TileHvci"),
                        "Core Isolation / Memory Integrity",
                        None,
                    ) {
                        app.tool_view = ToolSubView::FixIncompatibleDrivers;
                    }
                    cols[1].add_space(10.0);
                    if modern_tool_card(
                        &mut cols[1],
                        "ⓘ",
                        t(lang, "TileSysInfo"),
                        "CPU / GPU / RAM / BIOS / Storage",
                        None,
                    ) {
                        app.tool_view = ToolSubView::SystemInfo;
                        app.refresh_system_summary();
                    }
                });
            });
    });
}

fn cyan_section_heading(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(4.0, 16.0), Sense::hover());
        ui.painter()
            .rect_filled(bar_rect, CornerRadius::same(2), ACCENT_PRIMARY);
        ui.add_space(6.0);
        ui.label(RichText::new(text).size(14.5).strong().color(TEXT_PRIMARY));
    });
}

fn modern_tool_card(
    ui: &mut Ui,
    icon: &str,
    title: &str,
    subtitle: &str,
    badge: Option<&str>,
) -> bool {
    let size = Vec2::new(ui.available_width(), 74.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if resp.hovered() { BG_CARD_HOVER } else { BG_CARD };
        let border = if resp.hovered() {
            ACCENT_PRIMARY
        } else {
            BORDER_SUBTLE
        };
        p.rect_filled(rect, CornerRadius::same(10), bg);
        p.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );

        let icon_box = Rect::from_center_size(
            Pos2::new(rect.left() + 34.0, rect.center().y),
            Vec2::splat(40.0),
        );
        p.rect_filled(
            icon_box,
            CornerRadius::same(8),
            ACCENT_PRIMARY.linear_multiply(0.14),
        );
        p.text(
            icon_box.center(),
            Align2::CENTER_CENTER,
            icon,
            FontId::proportional(19.0),
            ACCENT_PRIMARY,
        );

        let tx = rect.left() + 66.0;
        p.text(
            Pos2::new(tx, rect.center().y - 9.0),
            Align2::LEFT_CENTER,
            title.replace('\n', " "),
            FontId::proportional(13.5),
            TEXT_PRIMARY,
        );
        p.text(
            Pos2::new(tx, rect.center().y + 11.0),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(11.0),
            TEXT_SECONDARY,
        );

        if let Some(b) = badge {
            let b_rect = Rect::from_center_size(
                Pos2::new(rect.right() - 44.0, rect.center().y),
                Vec2::new(66.0, 22.0),
            );
            p.rect_filled(b_rect, CornerRadius::same(11), ACCENT_AMBER.linear_multiply(0.22));
            p.text(
                b_rect.center(),
                Align2::CENTER_CENTER,
                b,
                FontId::proportional(10.5),
                ACCENT_AMBER,
            );
        }
    }
    resp.clicked()
}

// ---------------- Tool Sub-Views ----------------

fn render_tool_backup_restore(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(24, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t(lang, "BackupTitle"))
                            .size(18.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_action_button(
                            ui,
                            t(lang, "BtnBackupAll"),
                            Vec2::new(190.0, 32.0),
                        ) {
                            let dir = app.config.backup_dir.clone();
                            let tx = app.tx.clone();
                            app.is_busy = true;
                            thread::spawn(move || {
                                let res = backup::create_driver_backup(&dir, "Manual Backup");
                                let _ = tx.send(WorkerEvent::Toast {
                                    message: match &res {
                                        Ok(e) => format!(
                                            "Backup OK: {} drivers ({:.1} MB)",
                                            e.driver_count, e.size_mb
                                        ),
                                        Err(e) => e.clone(),
                                    },
                                    is_error: res.is_err(),
                                });
                                let backups = backup::list_driver_backups(&dir);
                                let restore_points = backup::list_system_restore_points();
                                let _ = tx.send(WorkerEvent::BackupsLoaded {
                                    backups,
                                    restore_points,
                                });
                            });
                        }
                        if ui.button(t(lang, "BtnCreateRp")).clicked() {
                            let tx = app.tx.clone();
                            let dir = app.config.backup_dir.clone();
                            thread::spawn(move || {
                                let res = backup::create_system_restore_point(
                                    "DriverUpdater Restore Point",
                                );
                                let _ = tx.send(WorkerEvent::Toast {
                                    message: res.clone().unwrap_or_else(|e| e),
                                    is_error: res.is_err(),
                                });
                                let backups = backup::list_driver_backups(&dir);
                                let restore_points = backup::list_system_restore_points();
                                let _ = tx.send(WorkerEvent::BackupsLoaded {
                                    backups,
                                    restore_points,
                                });
                            });
                        }
                    });
                });

                ui.add_space(12.0);
                ui.label(
                    RichText::new(t(lang, "BackupListHeader"))
                        .size(13.5)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(6.0);

                if app.backups.is_empty() {
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(16.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(t(lang, "BackupEmpty")).color(TEXT_SECONDARY));
                        });
                } else {
                    let mut restore_path = None;
                    let mut delete_path = None;
                    for b in &app.backups {
                        egui::Frame::new()
                            .fill(BG_CARD)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(12.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(format!("{}  ({})", b.created_at, b.note))
                                                .size(13.5)
                                                .color(TEXT_PRIMARY),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} drivers | {:.1} MB | {}",
                                                b.driver_count,
                                                b.size_mb,
                                                b.path.display()
                                            ))
                                            .size(11.0)
                                            .color(TEXT_SECONDARY),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.button(t(lang, "BtnDelete")).clicked() {
                                            delete_path = Some(b.path.clone());
                                        }
                                        if ui.button(t(lang, "BtnRestorePoint")).clicked() {
                                            restore_path = Some(b.path.clone());
                                        }
                                    });
                                });
                            });
                        ui.add_space(6.0);
                    }
                    if let Some(p) = restore_path {
                        let tx = app.tx.clone();
                        app.is_busy = true;
                        thread::spawn(move || {
                            let res = backup::restore_driver_backup(&p);
                            let _ = tx.send(WorkerEvent::Toast {
                                message: res.clone().unwrap_or_else(|e| e),
                                is_error: res.is_err(),
                            });
                        });
                    }
                    if let Some(p) = delete_path {
                        let _ = backup::delete_driver_backup(&p);
                        app.refresh_backups();
                    }
                }

                ui.add_space(16.0);
                ui.label(
                    RichText::new(t(lang, "RpListHeader"))
                        .size(13.5)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(6.0);
                for rp in app.restore_points.iter().rev().take(10) {
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("#{}", rp.sequence_number))
                                        .color(ACCENT_PRIMARY),
                                );
                                ui.label(RichText::new(&rp.description).color(TEXT_PRIMARY));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(&rp.creation_time)
                                            .color(TEXT_SECONDARY)
                                            .size(11.5),
                                    );
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
            });
    });
}

fn render_tool_fix_audio(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(24, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t(lang, "AudioTitle"))
                        .size(18.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_action_button(ui, t(lang, "BtnAudioFix"), Vec2::new(170.0, 32.0)) {
                        let tx = app.tx.clone();
                        app.is_busy = true;
                        thread::spawn(move || {
                            let steps = tools::diagnose_and_fix_audio();
                            let _ = tx.send(WorkerEvent::AudioDiagFinished(steps));
                        });
                    }
                });
            });
            ui.label(
                RichText::new(t(lang, "AudioDesc"))
                    .size(12.0)
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(14.0);

            for step in &app.audio_steps {
                render_diag_step_card(ui, step);
                ui.add_space(6.0);
            }
        });
}

fn render_tool_fix_device_error(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(24, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tf(
                            lang,
                            "DevErrTitle",
                            &[Arg::from(app.error_devices.len())],
                        ))
                        .size(18.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_action_button(
                            ui,
                            t(lang, "BtnPnpRescan"),
                            Vec2::new(190.0, 32.0),
                        ) {
                            let tx = app.tx.clone();
                            app.is_busy = true;
                            thread::spawn(move || {
                                let res = tools::rescan_all_pnp_devices();
                                let list = tools::scan_error_devices().unwrap_or_default();
                                let _ = tx.send(WorkerEvent::ErrorDevicesLoaded(list));
                                let _ = tx.send(WorkerEvent::Toast {
                                    message: res.clone().unwrap_or_else(|e| e),
                                    is_error: res.is_err(),
                                });
                            });
                        }
                        if ui.button(t(lang, "BtnRecheck")).clicked() {
                            app.is_busy = true;
                            app.refresh_error_devices();
                        }
                    });
                });
                ui.add_space(12.0);

                if app.error_devices.is_empty() {
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(18.0)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(t(lang, "DevErrNone"))
                                    .size(14.0)
                                    .color(ACCENT_EMERALD),
                            );
                        });
                } else {
                    let mut repair_id = None;
                    for d in &app.error_devices {
                        egui::Frame::new()
                            .fill(BG_CARD)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(12.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{}  [{}]",
                                                d.friendly_name, d.class
                                            ))
                                            .size(13.5)
                                            .color(TEXT_PRIMARY),
                                        );
                                        ui.label(
                                            RichText::new(&d.code_meaning)
                                                .size(11.5)
                                                .color(ACCENT_AMBER),
                                        );
                                        ui.label(
                                            RichText::new(&d.instance_id)
                                                .size(10.5)
                                                .color(TEXT_SECONDARY),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.button(t(lang, "BtnRepairDev")).clicked() {
                                            repair_id = Some(d.instance_id.clone());
                                        }
                                    });
                                });
                            });
                        ui.add_space(6.0);
                    }
                    if let Some(id) = repair_id {
                        let tx = app.tx.clone();
                        app.is_busy = true;
                        thread::spawn(move || {
                            let res = tools::repair_single_error_device(&id);
                            let list = tools::scan_error_devices().unwrap_or_default();
                            let _ = tx.send(WorkerEvent::ErrorDevicesLoaded(list));
                            let _ = tx.send(WorkerEvent::Toast {
                                message: res.clone().unwrap_or_else(|e| e),
                                is_error: res.is_err(),
                            });
                        });
                    }
                }
            });
    });
}

fn render_tool_clean_ghost_devices(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    let active_ghosts: Vec<GhostDevice> = app
        .ghost_devices
        .iter()
        .filter(|g| !app.config.ignored_ghost_device_ids.contains(&g.instance_id))
        .cloned()
        .collect();
    let ignored_ghosts: Vec<GhostDevice> = app
        .ghost_devices
        .iter()
        .filter(|g| app.config.ignored_ghost_device_ids.contains(&g.instance_id))
        .cloned()
        .collect();

    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(24, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tf(
                            lang,
                            "GhostTitle",
                            &[Arg::from(active_ghosts.len())],
                        ))
                        .size(18.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !active_ghosts.is_empty()
                            && primary_action_button(
                                ui,
                                t(lang, "BtnCleanAllGhost"),
                                Vec2::new(150.0, 32.0),
                            )
                        {
                            let list = active_ghosts.clone();
                            let tx = app.tx.clone();
                            app.is_busy = true;
                            thread::spawn(move || {
                                let (ok_c, fail_c) = tools::remove_all_ghost_devices(&list);
                                let remain = tools::scan_ghost_devices().unwrap_or_default();
                                let _ = tx.send(WorkerEvent::GhostDevicesLoaded {
                                    devices: remain,
                                    clear_busy: true,
                                });
                                let _ = tx.send(WorkerEvent::Toast {
                                    message: format!(
                                        "Removed: {ok_c} / Failed: {fail_c}"
                                    ),
                                    is_error: fail_c > 0 && ok_c == 0,
                                });
                            });
                        }
                        if ui.button(t(lang, "BtnRescan")).clicked() {
                            app.is_busy = true;
                            app.refresh_ghost_devices(true);
                        }
                    });
                });
                ui.label(
                    RichText::new(t(lang, "GhostDesc"))
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(12.0);

                let mut del_id = None;
                let mut ghost_action: Option<DriverRowAction> = None;
                for g in &active_ghosts {
                    let drv_info = ghost_to_driver_info(app, g);
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let text_w = (ui.available_width() - 128.0).max(160.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(text_w, 34.0),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!(
                                                    "{}  [{}]",
                                                    g.friendly_name, g.class
                                                ))
                                                .size(13.0)
                                                .color(TEXT_PRIMARY),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&g.instance_id)
                                                    .size(10.5)
                                                    .color(TEXT_SECONDARY),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    render_driver_context_menu(
                                        ui,
                                        lang,
                                        &drv_info,
                                        Some(false),
                                        &mut ghost_action,
                                    );
                                    ui.add_space(6.0);
                                    if ui.small_button(t(lang, "BtnDelete")).clicked() {
                                        del_id = Some(g.instance_id.clone());
                                    }
                                });
                            });
                        });
                    ui.add_space(4.0);
                }

                if !ignored_ghosts.is_empty() {
                    ui.add_space(12.0);
                    egui::CollapsingHeader::new(
                        RichText::new(tf(
                            lang,
                            "GhostIgnoredHeader",
                            &[Arg::from(ignored_ghosts.len())],
                        ))
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                    )
                    .id_salt("ghost_ignored_section")
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        for g in &ignored_ghosts {
                            let drv_info = ghost_to_driver_info(app, g);
                            egui::Frame::new()
                                .fill(BG_CARD)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(10.0)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let text_w = (ui.available_width() - 180.0).max(140.0);
                                        ui.allocate_ui_with_layout(
                                            Vec2::new(text_w, 34.0),
                                            Layout::top_down(Align::Min),
                                            |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(format!(
                                                            "{}  [{}]",
                                                            g.friendly_name, g.class
                                                        ))
                                                        .size(12.5)
                                                        .color(TEXT_SECONDARY),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&g.instance_id)
                                                            .size(10.5)
                                                            .color(TEXT_SECONDARY),
                                                    )
                                                    .truncate(),
                                                );
                                            },
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            render_driver_context_menu(
                                                ui,
                                                lang,
                                                &drv_info,
                                                Some(true),
                                                &mut ghost_action,
                                            );
                                            ui.add_space(6.0);
                                            if ui.small_button(t(lang, "MenuUnignoreGhost")).clicked() {
                                                ghost_action = Some(
                                                    DriverRowAction::ToggleIgnoreGhost(
                                                        g.instance_id.clone(),
                                                    ),
                                                );
                                            }
                                        });
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });
                }

                if let Some(id) = del_id {
                    match tools::remove_ghost_device(&id) {
                        Ok(m) => {
                            app.ghost_devices.retain(|x| x.instance_id != id);
                            app.toast_message = Some((m, false));
                        }
                        Err(e) => app.toast_message = Some((e, true)),
                    }
                }
                if let Some(act) = ghost_action {
                    execute_driver_row_action(app, act);
                }
            });
    });
}

fn render_tool_fix_network(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(24, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t(lang, "NetTitle"))
                        .size(18.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_action_button(ui, t(lang, "BtnNetFix"), Vec2::new(190.0, 32.0)) {
                        let tx = app.tx.clone();
                        app.is_busy = true;
                        thread::spawn(move || {
                            let steps = tools::diagnose_and_fix_network();
                            let _ = tx.send(WorkerEvent::NetworkDiagFinished(steps));
                        });
                    }
                });
            });
            ui.label(
                RichText::new(t(lang, "NetDesc"))
                    .size(12.0)
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(14.0);

            for step in &app.network_steps {
                render_diag_step_card(ui, step);
                ui.add_space(6.0);
            }
        });
}

fn render_tool_fix_resolution(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(24, 14))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t(lang, "ResoTitle"))
                        .size(18.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_action_button(ui, t(lang, "BtnResoFix"), Vec2::new(210.0, 32.0)) {
                        let tx = app.tx.clone();
                        app.is_busy = true;
                        thread::spawn(move || {
                            let res = tools::fix_resolution_issues();
                            let modes = tools::scan_display_modes();
                            let _ = tx.send(WorkerEvent::DisplayModesLoaded(modes));
                            let _ = tx.send(WorkerEvent::Toast {
                                message: res.clone().unwrap_or_else(|e| e),
                                is_error: res.is_err(),
                            });
                        });
                    }
                });
            });
            ui.add_space(12.0);

            for m in &app.display_modes {
                egui::Frame::new()
                    .fill(BG_CARD)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new(&m.adapter_name).size(14.0).color(TEXT_PRIMARY));
                        ui.label(
                            RichText::new(format!(
                                "{}  |  {} Hz  |  Driver: {}  |  Status: {}",
                                m.current_resolution, m.refresh_rate_hz, m.driver_version, m.status
                            ))
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                        );
                    });
                ui.add_space(6.0);
            }
        });
}

fn render_tool_missing_game_dlls(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(24, 14))
            .show(ui, |ui| {
                let missing_cnt = app.missing_dlls.iter().filter(|d| !d.present).count();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tf(lang, "DllTitle", &[Arg::from(missing_cnt)]))
                            .size(18.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t(lang, "BtnRescan")).clicked() {
                            app.refresh_missing_dlls();
                        }
                    });
                });
                ui.label(
                    RichText::new(t(lang, "DllDesc"))
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(12.0);

                let mut fix_req: Option<(String, String)> = None;
                for dll in &app.missing_dlls {
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(&dll.dll_name)
                                            .size(13.5)
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  |  {}",
                                            dll.expected_path, dll.package_name
                                        ))
                                        .size(11.0)
                                        .color(TEXT_SECONDARY),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if dll.present {
                                        ui.label(
                                            RichText::new(t(lang, "StatusOk"))
                                                .size(12.5)
                                                .color(ACCENT_EMERALD),
                                        );
                                    } else if ui
                                        .add_enabled(
                                            !app.is_busy,
                                            egui::Button::new(
                                                RichText::new(t(lang, "BtnFix"))
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(ACCENT_PRIMARY),
                                        )
                                        .clicked()
                                    {
                                        fix_req = Some((
                                            dll.winget_id.clone(),
                                            dll.package_name.clone(),
                                        ));
                                    }
                                });
                            });
                        });
                    ui.add_space(5.0);
                }

                if let Some((wid, pkg)) = fix_req {
                    app.start_install_runtime(wid.clone(), wid, pkg);
                }
            });
    });
}

fn render_tool_hvci_drivers(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(24, 14))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tf(lang, "HvciTitle", &[Arg::from(app.hvci_issues.len())]))
                        .size(18.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new(t(lang, "HvciDesc"))
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(12.0);

                if !app.has_scanned_once {
                    ui.label(
                        RichText::new(t(lang, "HvciNeedScan")).color(ACCENT_AMBER),
                    );
                } else if app.hvci_issues.is_empty() {
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(16.0)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(t(lang, "HvciNone")).color(ACCENT_EMERALD),
                            );
                        });
                } else {
                    let mut remove_inf = None;
                    for iss in &app.hvci_issues {
                        egui::Frame::new()
                            .fill(BG_CARD)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(12.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} ({})",
                                                iss.original_name, iss.inf_name
                                            ))
                                            .size(13.5)
                                            .color(TEXT_PRIMARY),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} | Ver: {} | {} — {}",
                                                iss.provider, iss.version, iss.date, iss.reason
                                            ))
                                            .size(11.5)
                                            .color(ACCENT_AMBER),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if iss.inf_name.to_lowercase().starts_with("oem")
                                            && ui.button(t(lang, "BtnBackupDelete")).clicked()
                                        {
                                            remove_inf = Some(iss.inf_name.clone());
                                        }
                                    });
                                });
                            });
                        ui.add_space(6.0);
                    }
                    if let Some(inf) = remove_inf {
                        let bdir = app.config.backup_dir.clone();
                        let tx = app.tx.clone();
                        app.is_busy = true;
                        thread::spawn(move || {
                            let res = tools::uninstall_incompatible_driver(&inf, &bdir);
                            let _ = tx.send(WorkerEvent::HvciDriverRemoved {
                                inf_name: inf,
                                result: res,
                            });
                        });
                    }
                }
            });
    });
}

fn render_tool_offline_updater(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(24, 14))
        .show(ui, |ui| {
            ui.label(
                RichText::new(t(lang, "OfflineTitle"))
                    .size(18.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(t(lang, "OfflineDesc"))
                    .size(12.0)
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(16.0);

            egui::Frame::new()
                .fill(BG_CARD)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(16.0)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(t(lang, "OfflineStep1"))
                            .size(14.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    if ui.button(t(lang, "OfflineBtn1")).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_file_name("hardware_profile.json")
                            .save_file()
                        {
                            if app.drivers.is_empty() {
                                // No scan yet: enumerate in the background so the UI never freezes
                                let tx = app.tx.clone();
                                let cfg = app.config.clone();
                                app.is_busy = true;
                                thread::spawn(move || {
                                    let list =
                                        crate::driver_scanner::scan_local_drivers(&cfg)
                                            .unwrap_or_default();
                                    let res = if list.is_empty() {
                                        Err("ドライバー情報を取得できなかったためエクスポートを中止しました"
                                            .to_string())
                                    } else {
                                        tools::export_offline_profile(&list, &path)
                                    };
                                    let _ = tx.send(WorkerEvent::Toast {
                                        message: res.clone().unwrap_or_else(|e| e),
                                        is_error: res.is_err(),
                                    });
                                });
                            } else {
                                match tools::export_offline_profile(&app.drivers, &path) {
                                    Ok(m) => app.toast_message = Some((m, false)),
                                    Err(e) => app.toast_message = Some((e, true)),
                                }
                            }
                        }
                    }

                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(t(lang, "OfflineStep2"))
                            .size(14.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    if ui.button(t(lang, "OfflineBtn2")).clicked() {
                        if let Some(src) = rfd::FileDialog::new()
                            .add_filter("JSON", &["json"])
                            .pick_file()
                        {
                            if let Some(dest) = rfd::FileDialog::new().pick_folder() {
                                let tx = app.tx.clone();
                                let cfg = app.config.clone();
                                let cancel = app.cancel_flag.clone();
                                app.is_busy = true;
                                thread::spawn(move || match tools::import_offline_profile(&src) {
                                    Ok(mut prof) => {
                                        // Use Catalog & Vendor Official APIs for the imported offline hardware profile
                                        // (local Windows Update COM only checks the online host's own hardware)
                                        let mut offline_cfg = cfg.clone();
                                        offline_cfg.use_windows_update = false;
                                        crate::catalog::check_updates_for_drivers(
                                            &mut prof.drivers,
                                            &offline_cfg,
                                            &cancel,
                                            |_, _| {},
                                        );
                                        let mut ok_cnt = 0;
                                        let mut fail_cnt = 0;
                                        for d in &prof.drivers {
                                            if d.update.is_some() {
                                                match installer::download_driver_package_only(
                                                    d, &dest, &cancel,
                                                ) {
                                                    Ok(_) => ok_cnt += 1,
                                                    Err(_) => fail_cnt += 1,
                                                }
                                            }
                                        }
                                        let _ = tx.send(WorkerEvent::Toast {
                                            message: format!(
                                                "Downloaded {ok_cnt} package(s) (Failed: {fail_cnt}) to {}",
                                                dest.display()
                                            ),
                                            is_error: ok_cnt == 0 && fail_cnt > 0,
                                        });
                                    }
                                    Err(e) => {
                                        let _ = tx.send(WorkerEvent::Toast {
                                            message: e,
                                            is_error: true,
                                        });
                                    }
                                });
                            }
                        }
                    }

                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(t(lang, "OfflineStep3"))
                            .size(14.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    if primary_action_button(ui, t(lang, "OfflineBtn3"), Vec2::new(230.0, 34.0)) {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            let tx = app.tx.clone();
                            app.is_busy = true;
                            thread::spawn(move || {
                                let res = installer::install_offline_packages(&folder);
                                let _ = tx.send(WorkerEvent::Toast {
                                    message: res.clone().unwrap_or_else(|e| e),
                                    is_error: res.is_err(),
                                });
                            });
                        }
                    }
                });
        });
}

fn render_tool_system_info(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(24, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t(lang, "SysInfoTitle"))
                            .size(18.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(t(lang, "BtnRefreshInfo")).clicked() {
                            app.refresh_system_summary();
                        }
                    });
                });
                ui.add_space(12.0);

                let s = &app.sys_summary;
                egui::Frame::new()
                    .fill(BG_CARD)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(16.0)
                    .show(ui, |ui| {
                        egui::Grid::new("sys_full_grid")
                            .striped(true)
                            .spacing([20.0, 10.0])
                            .num_columns(2)
                            .show(ui, |ui| {
                                ui.label(RichText::new("OS").color(TEXT_SECONDARY));
                                ui.label(&s.os_name);
                                ui.end_row();

                                ui.label(RichText::new("CPU").color(TEXT_SECONDARY));
                                ui.label(format!("{} ({} threads)", s.cpu_name, s.cpu_cores));
                                ui.end_row();

                                ui.label(RichText::new("RAM").color(TEXT_SECONDARY));
                                ui.label(format!(
                                    "{:.2} GB / {:.2} GB",
                                    s.used_ram_gb, s.total_ram_gb
                                ));
                                ui.end_row();

                                ui.label(RichText::new("GPU").color(TEXT_SECONDARY));
                                ui.label(if s.gpus.is_empty() {
                                    "—".to_string()
                                } else {
                                    s.gpus.join("\n")
                                });
                                ui.end_row();

                                ui.label(RichText::new("Motherboard").color(TEXT_SECONDARY));
                                ui.label(&s.motherboard);
                                ui.end_row();

                                ui.label(RichText::new("BIOS").color(TEXT_SECONDARY));
                                ui.label(&s.bios_version);
                                ui.end_row();

                                ui.label(RichText::new("Storage").color(TEXT_SECONDARY));
                                ui.label(if s.disks.is_empty() {
                                    "—".to_string()
                                } else {
                                    s.disks.join("\n")
                                });
                                ui.end_row();

                                ui.label(RichText::new("Network").color(TEXT_SECONDARY));
                                ui.label(if s.network_adapters.is_empty() {
                                    "—".to_string()
                                } else {
                                    s.network_adapters.join("\n")
                                });
                                ui.end_row();
                            });
                    });
            });
    });
}

fn render_diag_step_card(ui: &mut Ui, step: &crate::models::DiagnosticStep) {
    egui::Frame::new()
        .fill(BG_CARD)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (icon, col) = if step.ok {
                    ("✓", ACCENT_EMERALD)
                } else {
                    ("✕", ACCENT_DANGER)
                };
                ui.label(RichText::new(icon).size(16.0).color(col));
                ui.vertical(|ui| {
                    ui.label(RichText::new(&step.name).size(13.5).color(TEXT_PRIMARY));
                    ui.label(RichText::new(&step.detail).size(11.5).color(TEXT_SECONDARY));
                });
            });
        });
}

/// Settings Tab (6-language switcher + source & safety options)
pub fn render_settings_tab(app: &mut DriverUpdaterApp, ui: &mut Ui) {
    let lang = app.lang();
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(24, 14))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(t(lang, "Settings"))
                        .size(18.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(12.0);

                let mut changed = false;
                egui::Frame::new()
                    .fill(BG_CARD)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(18.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t(lang, "SetLanguage"))
                                    .size(14.0)
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(8.0);
                            egui::ComboBox::from_id_salt("lang_selector")
                                .selected_text(LANG_LABELS[lang])
                                .show_ui(ui, |ui| {
                                    for (i, label) in LANG_LABELS.iter().enumerate() {
                                        if ui.selectable_label(i == lang, *label).clicked() {
                                            app.config.language = LANG_NAMES[i].to_string();
                                            changed = true;
                                        }
                                    }
                                });
                        });

                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(t(lang, "SetScanSources"))
                                .size(14.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.add_space(6.0);
                        changed |= ui
                            .checkbox(
                                &mut app.config.use_windows_update,
                                RichText::new(t(lang, "SetUseWua"))
                                    .size(13.0)
                                    .color(TEXT_PRIMARY),
                            )
                            .changed();
                        changed |= ui
                            .checkbox(
                                &mut app.config.use_ms_catalog,
                                RichText::new(t(lang, "SetUseCatalog"))
                                    .size(13.0)
                                    .color(TEXT_PRIMARY),
                            )
                            .changed();
                        changed |= ui
                            .checkbox(
                                &mut app.config.use_vendor_official,
                                RichText::new(t(lang, "SetUseVendor"))
                                    .size(13.0)
                                    .color(TEXT_PRIMARY),
                            )
                            .changed();
                        changed |= ui
                            .checkbox(
                                &mut app.config.whql_only,
                                RichText::new(t(lang, "SetWhqlOnly"))
                                    .size(13.0)
                                    .color(TEXT_PRIMARY),
                            )
                            .changed();

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(t(lang, "SetSafety"))
                                .size(14.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.add_space(6.0);
                        changed |= ui
                            .checkbox(
                                &mut app.config.auto_restore_point,
                                RichText::new(t(lang, "SetAutoRp"))
                                    .size(13.0)
                                    .color(TEXT_PRIMARY),
                            )
                            .changed();
                        changed |= ui
                            .checkbox(
                                &mut app.config.auto_backup_before_update,
                                RichText::new(t(lang, "SetAutoBackup"))
                                    .size(13.0)
                                    .color(TEXT_PRIMARY),
                            )
                            .changed();
                        changed |= ui
                            .checkbox(
                                &mut app.config.auto_reboot_after_update,
                                RichText::new(t(lang, "SetAutoReboot"))
                                    .size(13.0)
                                    .color(TEXT_PRIMARY),
                            )
                            .changed();

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(format!("Backup: {}", app.config.backup_dir.display()))
                                .size(12.0)
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Downloads: {}",
                                app.config.download_dir.display()
                            ))
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                        );
                    });

                if changed {
                    let _ = utils::save_config(&app.config);
                }

                ui.add_space(14.0);
                ui.label(
                    RichText::new(tf(
                        lang,
                        "SetIgnoredFmt",
                        &[Arg::from(app.config.ignored_device_ids.len())],
                    ))
                    .size(13.0)
                    .color(TEXT_SECONDARY),
                );
                if !app.config.ignored_device_ids.is_empty()
                    && ui.button(t(lang, "BtnClearIgnored")).clicked()
                {
                    app.config.ignored_device_ids.clear();
                    for d in &mut app.drivers {
                        if d.status == DriverStatus::Ignored {
                            d.status = if d.update.is_some() {
                                DriverStatus::Outdated
                            } else {
                                DriverStatus::UpToDate
                            };
                        }
                    }
                    let _ = utils::save_config(&app.config);
                }
            });
    });
}

fn section_header(
    ui: &mut Ui,
    title: &str,
    expanded: &mut bool,
    search_toggle: Option<&mut bool>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(13.0).strong().color(TEXT_SECONDARY));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let arrow = if *expanded { "▼" } else { "▶" };
            if ui
                .add(egui::Button::new(RichText::new(arrow).color(TEXT_SECONDARY)).frame(false))
                .clicked()
            {
                *expanded = !*expanded;
            }
            if let Some(toggle) = search_toggle {
                if ui
                    .add(egui::Button::new(RichText::new("🔍").color(TEXT_SECONDARY)).frame(false))
                    .clicked()
                {
                    *toggle = !*toggle;
                }
            }
        });
    });
    ui.add_space(4.0);
}

fn ghost_to_driver_info(app: &DriverUpdaterApp, g: &GhostDevice) -> DriverInfo {
    let is_ignored = app.config.ignored_device_ids.contains(&g.instance_id);
    if let Some(existing) = app
        .drivers
        .iter()
        .find(|d| d.device_id.eq_ignore_ascii_case(&g.instance_id))
    {
        let mut info = existing.clone();
        if is_ignored {
            info.status = DriverStatus::Ignored;
        }
        return info;
    }
    DriverInfo {
        device_name: g.friendly_name.clone(),
        device_class: g.class.clone(),
        manufacturer: g.manufacturer.clone(),
        provider: g.provider.clone(),
        driver_version: g.driver_version.clone(),
        driver_date: String::new(),
        inf_name: g.inf_name.clone(),
        device_id: g.instance_id.clone(),
        hardware_ids: Vec::new(),
        is_signed: false,
        problem_code: 0,
        status: if is_ignored {
            DriverStatus::Ignored
        } else {
            DriverStatus::UpToDate
        },
        update: None,
    }
}

fn render_driver_context_menu(
    ui: &mut Ui,
    lang: Lang,
    drv: &DriverInfo,
    ghost_ignored: Option<bool>,
    row_action: &mut Option<DriverRowAction>,
) {
    ui.menu_button(RichText::new("•••").color(TEXT_SECONDARY), |ui| {
        ui.set_min_width(196.0);
        if ui.button(t(lang, "MenuDetails")).clicked() {
            *row_action = Some(DriverRowAction::ShowDetail(drv.clone()));
            ui.close_menu();
        }

        // Context-aware quick repair action by device class
        let cls = drv.device_class.to_ascii_lowercase();
        if cls.contains("net") || cls.contains("wifi") || cls.contains("bluetooth") {
            if ui.button(t(lang, "MenuFixNetwork")).clicked() {
                *row_action = Some(DriverRowAction::OpenNetworkFix);
                ui.close_menu();
            }
        } else if cls.contains("media") || cls.contains("audio") || cls.contains("sound") {
            if ui.button(t(lang, "MenuFixAudio")).clicked() {
                *row_action = Some(DriverRowAction::OpenAudioFix);
                ui.close_menu();
            }
        } else if cls.contains("display") || cls.contains("monitor") {
            if ui.button(t(lang, "MenuFixDisplay")).clicked() {
                *row_action = Some(DriverRowAction::OpenDisplayFix);
                ui.close_menu();
            }
        } else if ui.button(t(lang, "MenuRestartDev")).clicked() {
            *row_action = Some(DriverRowAction::RestartDevice(drv.device_id.clone()));
            ui.close_menu();
        }

        if ui.button(t(lang, "MenuRollback")).clicked() {
            *row_action = Some(DriverRowAction::Rollback(drv.clone()));
            ui.close_menu();
        }
        if ui.button(t(lang, "MenuUninstall")).clicked() {
            *row_action = Some(DriverRowAction::Uninstall(drv.clone()));
            ui.close_menu();
        }
        if ui.button(t(lang, "MenuBackupOne")).clicked() {
            *row_action = Some(DriverRowAction::BackupSingle(drv.clone()));
            ui.close_menu();
        }

        ui.separator();

        if let Some(is_ghost_ignored) = ghost_ignored {
            let ign_lbl = if is_ghost_ignored {
                t(lang, "MenuUnignoreGhost")
            } else {
                t(lang, "MenuIgnoreGhost")
            };
            if ui.button(ign_lbl).clicked() {
                *row_action = Some(DriverRowAction::ToggleIgnoreGhost(drv.device_id.clone()));
                ui.close_menu();
            }
        } else {
            let ign_lbl = if drv.status == DriverStatus::Ignored {
                t(lang, "MenuUnignore")
            } else {
                t(lang, "MenuIgnore")
            };
            if ui.button(ign_lbl).clicked() {
                *row_action = Some(DriverRowAction::ToggleIgnore(drv.device_id.clone()));
                ui.close_menu();
            }
        }
        if ui.button(t(lang, "MenuExportList")).clicked() {
            *row_action = Some(DriverRowAction::ExportList);
            ui.close_menu();
        }
    });
}

fn render_driver_row(
    ui: &mut Ui,
    lang: crate::i18n::Lang,
    card_w: f32,
    drv: &DriverInfo,
    is_busy: bool,
    row_action: &mut Option<DriverRowAction>,
) {
    let inner_w = (card_w - 28.0).max(320.0);
    egui::Frame::new()
        .fill(BG_CARD)
        .corner_radius(CornerRadius::same(8))
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.horizontal(|ui| {
                ui.set_width(inner_w);
                ui.label(RichText::new(drv.category_icon()).size(20.0));
                ui.add_space(6.0);

                let right_reserve = 310.0_f32;
                let left_w = (inner_w - 36.0 - right_reserve).max(160.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 38.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_max_width(left_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&drv.device_name).size(13.5).color(TEXT_PRIMARY),
                            )
                            .truncate(),
                        );
                        if let Some(upd) = &drv.update {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} ({})  →  {} ({}) [{}]",
                                        drv.driver_version,
                                        drv.driver_date,
                                        upd.version,
                                        upd.date,
                                        upd.source.label()
                                    ))
                                    .size(11.0)
                                    .color(ACCENT_AMBER),
                                )
                                .truncate(),
                            );
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{}  |  Ver: {}",
                                        drv.provider, drv.driver_version
                                    ))
                                    .size(11.0)
                                    .color(TEXT_SECONDARY),
                                )
                                .truncate(),
                            );
                        }
                    },
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    render_driver_context_menu(ui, lang, drv, None, row_action);

                    ui.add_space(6.0);

                    match &drv.status {
                        DriverStatus::Outdated => {
                            if ui
                                .add_enabled(
                                    !is_busy,
                                    egui::Button::new(
                                        RichText::new(t(lang, "BtnUpdate"))
                                            .color(Color32::WHITE)
                                            .size(12.5),
                                    )
                                    .fill(ACCENT_PRIMARY)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(72.0, 28.0)),
                                )
                                .clicked()
                            {
                                *row_action = Some(DriverRowAction::Install(drv.device_id.clone()));
                            }
                            if drv.update.as_ref().map(|u| u.whql_signed).unwrap_or(false) {
                                ui.label(RichText::new("🛡").size(14.0).color(ACCENT_EMERALD))
                                    .on_hover_text("WHQL");
                            }
                        }
                        DriverStatus::Installing => {
                            ui.label(
                                RichText::new(t(lang, "StatusUpdating"))
                                    .size(12.0)
                                    .color(ACCENT_AMBER),
                            );
                        }
                        DriverStatus::Failed(err) => {
                            if ui.small_button(t(lang, "BtnRetry")).clicked() {
                                *row_action = Some(DriverRowAction::Install(drv.device_id.clone()));
                            }
                            ui.label(
                                RichText::new(t(lang, "StatusFailed"))
                                    .size(12.0)
                                    .color(ACCENT_DANGER),
                            )
                            .on_hover_text(err);
                        }
                        DriverStatus::Ignored => {
                            ui.label(
                                RichText::new(t(lang, "StatusIgnored"))
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                            );
                        }
                        DriverStatus::UpToDate | DriverStatus::Updated => {
                            ui.label(
                                RichText::new(t(lang, "StatusUpToDate"))
                                    .size(12.5)
                                    .color(ACCENT_EMERALD),
                            );
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(tf(
                                    lang,
                                    "LastUpdatedFmt",
                                    &[Arg::from(drv.driver_date.as_str())],
                                ))
                                .size(11.5)
                                .color(TEXT_SECONDARY),
                            );
                        }
                    }
                });
            });
        });
}

fn render_runtime_row(
    ui: &mut Ui,
    lang: crate::i18n::Lang,
    card_w: f32,
    rt: &crate::models::GameRuntime,
    is_busy: bool,
    install_req: &mut Option<(String, String, String)>,
) {
    let inner_w = (card_w - 28.0).max(320.0);
    egui::Frame::new()
        .fill(BG_CARD)
        .corner_radius(CornerRadius::same(8))
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.horizontal(|ui| {
                ui.set_width(inner_w);
                ui.label(RichText::new("🎮").size(20.0));
                ui.add_space(6.0);

                let right_reserve = 300.0_f32;
                let left_w = (inner_w - 36.0 - right_reserve).max(160.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 38.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_max_width(left_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&rt.name).size(13.5).color(TEXT_PRIMARY),
                            )
                            .truncate(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(&rt.description)
                                    .size(11.0)
                                    .color(TEXT_SECONDARY),
                            )
                            .truncate(),
                        );
                    },
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    match &rt.status {
                        RuntimeStatus::Installing => {
                            ui.label(
                                RichText::new(t(lang, "StatusUpdating"))
                                    .size(12.0)
                                    .color(ACCENT_AMBER),
                            );
                        }
                        RuntimeStatus::UpdateAvailable => {
                            if ui
                                .add_enabled(
                                    !is_busy,
                                    egui::Button::new(
                                        RichText::new(t(lang, "BtnUpdate"))
                                            .color(Color32::WHITE)
                                            .size(12.5),
                                    )
                                    .fill(ACCENT_PRIMARY)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(72.0, 28.0)),
                                )
                                .clicked()
                            {
                                *install_req =
                                    Some((rt.id.clone(), rt.winget_id.clone(), rt.name.clone()));
                            }
                        }
                        RuntimeStatus::NotInstalled => {
                            if ui
                                .add_enabled(
                                    !is_busy,
                                    egui::Button::new(
                                        RichText::new(t(lang, "BtnInstall"))
                                            .color(Color32::WHITE)
                                            .size(12.5),
                                    )
                                    .fill(ACCENT_PRIMARY)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(72.0, 28.0)),
                                )
                                .clicked()
                            {
                                *install_req =
                                    Some((rt.id.clone(), rt.winget_id.clone(), rt.name.clone()));
                            }
                        }
                        RuntimeStatus::Installed => {
                            ui.label(
                                RichText::new(t(lang, "StatusInstalled"))
                                    .size(12.5)
                                    .color(ACCENT_EMERALD),
                            );
                        }
                        RuntimeStatus::Failed(e) => {
                            ui.label(
                                RichText::new(t(lang, "StatusFailed"))
                                    .size(12.0)
                                    .color(ACCENT_DANGER),
                            )
                            .on_hover_text(e);
                        }
                    }

                    ui.add_space(10.0);
                    let ver_txt = match &rt.installed_version {
                        Some(v) => tf(lang, "VersionFmt", &[Arg::from(v.as_str())]),
                        None => t(lang, "StatusNotInstalled").to_string(),
                    };
                    ui.label(RichText::new(ver_txt).size(11.5).color(TEXT_SECONDARY));
                });
            });
        });
}

pub fn render_driver_detail_modal(app: &mut DriverUpdaterApp, ctx: &egui::Context) {
    let lang = app.lang();
    let Some(drv) = app.selected_driver_detail.clone() else {
        return;
    };
    let mut open = true;
    egui::Window::new(tf(
        lang,
        "ModalDrvDetail",
        &[Arg::from(drv.device_name.as_str())],
    ))
    .open(&mut open)
    .collapsible(false)
    .default_width(520.0)
    .show(ctx, |ui| {
        egui::Grid::new("drv_detail_grid")
            .striped(true)
            .num_columns(2)
            .show(ui, |ui| {
                ui.label("Class");
                ui.label(&drv.device_class);
                ui.end_row();
                ui.label("Provider");
                ui.label(&drv.provider);
                ui.end_row();
                ui.label("Version");
                ui.label(&drv.driver_version);
                ui.end_row();
                ui.label("Date");
                ui.label(&drv.driver_date);
                ui.end_row();
                ui.label("INF");
                ui.label(&drv.inf_name);
                ui.end_row();
                ui.label("Signed");
                ui.label(if drv.is_signed { "Yes" } else { "No" });
                ui.end_row();
                ui.label("Device ID");
                ui.label(&drv.device_id);
                ui.end_row();
                ui.label("Hardware IDs");
                ui.label(drv.hardware_ids.join("\n"));
                ui.end_row();
            });
    });
    if !open {
        app.selected_driver_detail = None;
    }
}

pub fn render_update_history_modal(app: &mut DriverUpdaterApp, ctx: &egui::Context) {
    let lang = app.lang();
    let mut open = app.show_history_modal;
    let mut clear_requested = false;

    egui::Window::new(t(lang, "HistoryTitle"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(640.0)
        .default_height(460.0)
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(BG_SIDEBAR)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .corner_radius(CornerRadius::same(10)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tf(
                        lang,
                        "HistoryCountFmt",
                        &[Arg::from(app.update_history.len())],
                    ))
                    .size(12.5)
                    .color(TEXT_SECONDARY),
                );
                if !app.update_history.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(t(lang, "HistoryClear"))
                                        .size(11.5)
                                        .color(TEXT_SECONDARY),
                                )
                                .fill(BG_CARD)
                                .corner_radius(CornerRadius::same(6)),
                            )
                            .clicked()
                        {
                            clear_requested = true;
                        }
                    });
                }
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            if app.update_history.is_empty() {
                ui.add_space(60.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("🕒").size(32.0).color(TEXT_SECONDARY));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(t(lang, "HistoryEmpty"))
                            .size(13.0)
                            .color(TEXT_SECONDARY),
                    );
                });
                ui.add_space(60.0);
            } else {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(380.0)
                    .show(ui, |ui| {
                        let line_x = ui.min_rect().left() + 14.0;
                        let start_y = ui.cursor().top() + 12.0;

                        let mut current_date = String::new();
                        for entry in &app.update_history {
                            if entry.date_group != current_date {
                                if !current_date.is_empty() {
                                    ui.add_space(10.0);
                                }
                                current_date = entry.date_group.clone();

                                // Date header row with cyan timeline dot
                                let row_resp = ui.horizontal(|ui| {
                                    let (dot_rect, _) =
                                        ui.allocate_exact_size(Vec2::new(28.0, 22.0), Sense::hover());
                                    ui.painter().circle_filled(
                                        Pos2::new(line_x, dot_rect.center().y),
                                        4.5,
                                        ACCENT_PRIMARY,
                                    );
                                    ui.label(
                                        RichText::new(&current_date)
                                            .size(13.5)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                });
                                let _ = row_resp;
                                ui.add_space(4.0);
                            }

                            // Entry row indented to the right of timeline
                            ui.horizontal(|ui| {
                                ui.add_space(28.0);
                                let row_w = (ui.available_width() - 8.0).max(260.0);
                                egui::Frame::new()
                                    .fill(BG_CARD)
                                    .corner_radius(CornerRadius::same(7))
                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                    .inner_margin(egui::Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        ui.set_width((row_w - 24.0).max(240.0));
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&entry.category_icon).size(15.0),
                                            );
                                            ui.add_space(4.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&entry.item_name)
                                                        .size(13.0)
                                                        .color(TEXT_PRIMARY),
                                                )
                                                .truncate(),
                                            );
                                            ui.add_space(4.0);

                                            let tooltip = format!(
                                                "{}\n{} → {}\nSource: {}\n{}",
                                                entry.timestamp,
                                                entry.old_version,
                                                entry.new_version,
                                                entry.source,
                                                entry.detail
                                            );
                                            ui.label(
                                                RichText::new("ⓘ")
                                                    .size(13.0)
                                                    .color(TEXT_SECONDARY),
                                            )
                                            .on_hover_text(tooltip);

                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    let (act_lbl, act_col) = match entry.action {
                                                        HistoryAction::Install => (
                                                            t(lang, "HistoryActInstall"),
                                                            ACCENT_EMERALD,
                                                        ),
                                                        HistoryAction::Update => (
                                                            t(lang, "HistoryActUpdate"),
                                                            ACCENT_PRIMARY,
                                                        ),
                                                        HistoryAction::Rollback => (
                                                            t(lang, "HistoryActRollback"),
                                                            ACCENT_AMBER,
                                                        ),
                                                        HistoryAction::Uninstall => (
                                                            t(lang, "HistoryActUninstall"),
                                                            ACCENT_DANGER,
                                                        ),
                                                    };
                                                    ui.label(
                                                        RichText::new(act_lbl)
                                                            .size(12.0)
                                                            .color(act_col),
                                                    );
                                                },
                                            );
                                        });
                                    });
                            });
                            ui.add_space(4.0);
                        }

                        // Subtle vertical timeline connector line behind dots
                        let end_y = ui.cursor().top() - 6.0;
                        if end_y > start_y {
                            ui.painter().line_segment(
                                [Pos2::new(line_x, start_y), Pos2::new(line_x, end_y)],
                                Stroke::new(1.0_f32, BORDER_SUBTLE),
                            );
                        }
                    });
            }
        });

    if clear_requested {
        app.clear_history();
    }
    app.show_history_modal = open;
}

fn primary_action_button(ui: &mut Ui, label: &str, size: Vec2) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).color(Color32::WHITE).size(13.5).strong())
            .fill(ACCENT_PRIMARY)
            .corner_radius(CornerRadius::same(8))
            .min_size(size),
    )
    .clicked()
}

fn danger_action_button(ui: &mut Ui, label: &str, size: Vec2) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).color(Color32::WHITE).size(13.5).strong())
            .fill(ACCENT_DANGER)
            .corner_radius(CornerRadius::same(8))
            .min_size(size),
    )
    .clicked()
}

fn matches_query(d: &DriverInfo, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    d.device_name.to_lowercase().contains(q)
        || d.provider.to_lowercase().contains(q)
        || d.device_class.to_lowercase().contains(q)
        || d.inf_name.to_lowercase().contains(q)
}

fn draw_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    stroke: Stroke,
) {
    let steps = 40;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = start_angle + (end_angle - start_angle) * t;
            center + Vec2::angled(a) * radius
        })
        .collect();
    painter.add(Shape::line(pts, stroke));
}
