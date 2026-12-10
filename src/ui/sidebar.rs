use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};

use crate::i18n::{tr, Lang};
use crate::models::NavMode;
use crate::theme::{get_available_themes, with_alpha, ThemePalette};
use crate::ui::ambient::paint_radial_glow;
use crate::ui::{secondary_button_sized, toggle_switch};
use crate::updater::{UpdateInfo, APP_VERSION};

pub enum SidebarAction {
    None,
    SelectMode(NavMode),
    ChangeTheme(String),
    ToggleAutoWallpaper(bool),
    OpenSettings,
}

struct NavEntry {
    mode: NavMode,
    glyph: &'static str,
    title_key: &'static str,
    sub_key: &'static str,
    static_badge: Option<&'static str>,
}

const EXPLORE_ITEMS: &[NavEntry] = &[
    NavEntry {
        mode: NavMode::Wallhaven,
        glyph: "◈",
        title_key: "tab_wallhaven",
        sub_key: "sidebar_wallhaven_sub",
        static_badge: None,
    },
    NavEntry {
        mode: NavMode::MoeWalls,
        glyph: "▶",
        title_key: "tab_moewalls",
        sub_key: "sidebar_moewalls_sub",
        static_badge: Some("LIVE"),
    },
    NavEntry {
        mode: NavMode::Osu,
        glyph: "★",
        title_key: "tab_osu",
        sub_key: "sidebar_osu_sub",
        static_badge: None,
    },
    NavEntry {
        mode: NavMode::Pfps,
        glyph: "◉",
        title_key: "tab_pfps",
        sub_key: "sidebar_pfps_sub",
        static_badge: None,
    },
];

const LIBRARY_ITEMS: &[NavEntry] = &[NavEntry {
    mode: NavMode::Installed,
    glyph: "▣",
    title_key: "tab_installed",
    sub_key: "sidebar_installed_sub",
    static_badge: None,
}];

#[allow(clippy::too_many_arguments)]
pub fn render_sidebar(
    ui: &mut Ui,
    pal: &ThemePalette,
    lang: Lang,
    active_mode: NavMode,
    current_theme: &str,
    auto_set_wallpaper: bool,
    background_effects: bool,
    installed_count: usize,
    emblem_tex: Option<&TextureHandle>,
    update_info: Option<&UpdateInfo>,
) -> SidebarAction {
    let mut action = SidebarAction::None;

    let panel_rect = ui.available_rect_before_wrap();
    {
        let p = ui.painter();
        let top_col = pal.bg_surface.lerp_to_gamma(pal.accent, 0.03);
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(panel_rect.left_top(), top_col);
        mesh.colored_vertex(panel_rect.right_top(), top_col);
        mesh.colored_vertex(panel_rect.right_bottom(), pal.bg_capsule);
        mesh.colored_vertex(panel_rect.left_bottom(), pal.bg_capsule);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(mesh);

        if background_effects {
            let t = ui.ctx().input(|i| i.time) as f32;
            let breath = 0.5 + 0.5 * (t * 0.85).sin();
            let glow_alpha = if pal.is_light {
                (7.0 + breath * 5.0) as u8
            } else {
                (14.0 + breath * 12.0) as u8
            };
            let glow_cx = panel_rect.left() + 48.0 + (t * 0.32).sin() * 24.0;
            let glow_cy = panel_rect.top() + 56.0 + (t * 0.25).cos() * 14.0;
            paint_radial_glow(
                &p.with_clip_rect(panel_rect),
                Pos2::new(glow_cx, glow_cy),
                170.0,
                130.0,
                pal.accent,
                glow_alpha,
            );

            if pal.is_terminal {
                let scan_y =
                    panel_rect.top() + ((t * 42.0) % (panel_rect.height().max(120.0) + 40.0));
                if scan_y <= panel_rect.bottom() {
                    p.line_segment(
                        [
                            Pos2::new(panel_rect.left(), scan_y),
                            Pos2::new(panel_rect.right(), scan_y),
                        ],
                        Stroke::new(1.0_f32, with_alpha(pal.accent, 14)),
                    );
                }
            }
        }

        p.line_segment(
            [panel_rect.right_top(), panel_rect.right_bottom()],
            Stroke::new(1.0_f32, pal.border_subtle),
        );
    }

    // Pinned bottom utility dock
    egui::TopBottomPanel::bottom("komorebi_sidebar_footer")
        .frame(
            egui::Frame::new()
                .fill(Color32::TRANSPARENT)
                .inner_margin(egui::Margin::symmetric(12, 12)),
        )
        .show_separator_line(false)
        .show_inside(ui, |ui| {
            let line_rect = ui.available_rect_before_wrap();
            ui.painter().line_segment(
                [
                    Pos2::new(line_rect.left(), line_rect.top() - 8.0),
                    Pos2::new(line_rect.right(), line_rect.top() - 8.0),
                ],
                Stroke::new(1.0_f32, pal.border_subtle),
            );
            let avail_w = ui.available_width();
            ui.set_max_width(avail_w);

            let themes = get_available_themes(lang);
            let current_label = themes
                .iter()
                .find(|(id, _)| id == current_theme)
                .map(|(_, name)| name.as_str())
                .unwrap_or(current_theme)
                .to_string();

            egui::ComboBox::from_id_salt("sidebar_theme_combo")
                .width(avail_w)
                .truncate()
                .selected_text(
                    RichText::new(format!("{}: {}", tr(lang, "sidebar_theme"), current_label))
                        .size(12.0)
                        .color(pal.text_primary),
                )
                .show_ui(ui, |ui| {
                    for (id, name) in &themes {
                        if ui.selectable_label(id == current_theme, name).clicked() {
                            action = SidebarAction::ChangeTheme(id.clone());
                        }
                    }
                });

            ui.add_space(10.0);

            // Auto-Wallpaper toggle row with deterministic bounding
            let mut auto_on = auto_set_wallpaper;
            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 24.0), Sense::hover());
            let label_rect = Rect::from_min_max(
                row_rect.min,
                Pos2::new((row_rect.right() - 46.0).max(row_rect.left() + 40.0), row_rect.bottom()),
            );
            let mut label_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(label_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            label_ui
                .add(
                    egui::Label::new(
                        RichText::new(tr(lang, "auto_wall_label"))
                            .color(pal.text_secondary)
                            .size(11.5),
                    )
                    .truncate(),
                )
                .on_hover_text(tr(lang, "auto_wallpaper_tip"));

            let switch_rect = Rect::from_min_size(
                Pos2::new(row_rect.right() - 38.0, row_rect.center().y - 10.0),
                Vec2::new(38.0, 20.0),
            );
            let mut switch_ui = ui.new_child(egui::UiBuilder::new().max_rect(switch_rect));
            if toggle_switch(&mut switch_ui, pal, &mut auto_on)
                .on_hover_text(tr(lang, "auto_wallpaper_tip"))
                .changed()
            {
                action = SidebarAction::ToggleAutoWallpaper(auto_on);
            }

            ui.add_space(10.0);

            if secondary_button_sized(
                ui,
                pal,
                &format!("⚙  {}", tr(lang, "sidebar_settings")),
                Vec2::new(avail_w, 32.0),
            )
            .clicked()
            {
                action = SidebarAction::OpenSettings;
            }
        });

    // Main upper sidebar content (Brand header + Navigation)
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 14))
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width());
            // 1. Clean Brand Header
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (emblem_rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                let r = CornerRadius::same(pal.radius_btn());
                ui.painter().rect_filled(emblem_rect, r, pal.bg_base);
                if let Some(tex) = emblem_tex {
                    egui::Image::new(tex)
                        .corner_radius(r)
                        .paint_at(ui, emblem_rect.shrink(2.0));
                } else {
                    ui.painter()
                        .circle_filled(emblem_rect.center(), 8.0, pal.accent);
                }
                ui.painter().rect_stroke(
                    emblem_rect,
                    r,
                    Stroke::new(1.0_f32, with_alpha(pal.accent, 140)),
                    StrokeKind::Inside,
                );

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let title = if pal.is_terminal {
                        "> komorebi"
                    } else {
                        "Komorebi"
                    };
                    ui.label(
                        RichText::new(title)
                            .color(pal.text_primary)
                            .strong()
                            .size(15.5),
                    );

                    let has_update = update_info.map(|u| u.has_update).unwrap_or(false);
                    if has_update {
                        if let Some(upd) = update_info {
                            let pill = egui::Button::new(
                                RichText::new(format!("v{} ↑", upd.latest))
                                    .color(pal.accent_text)
                                    .strong()
                                    .size(10.0),
                            )
                            .fill(pal.accent)
                            .corner_radius(CornerRadius::same(pal.radius_pill()))
                            .min_size(Vec2::new(48.0, 18.0));
                            let tip = if upd.notes.trim().is_empty() {
                                tr(lang, "update_badge_tip").to_string()
                            } else {
                                format!("{}\n\n{}", tr(lang, "update_badge_tip"), upd.notes)
                            };
                            let resp = ui.add(pill).on_hover_text(tip);
                            if resp.clicked() {
                                action = SidebarAction::OpenSettings;
                            }
                        }
                    } else {
                        let sub = if pal.is_terminal {
                            format!("~/wallpapers • v{APP_VERSION}")
                        } else {
                            format!("Wallpaper Studio • v{APP_VERSION}")
                        };
                        ui.label(RichText::new(sub).color(pal.text_muted).size(10.5));
                    }
                });
            });

            ui.add_space(18.0);
            section_heading(ui, pal, tr(lang, "nav_explore"));
            ui.add_space(6.0);

            let mut active_tile_rect: Option<Rect> = None;
            for entry in EXPLORE_ITEMS {
                let (clicked, rect) = nav_tile(
                    ui,
                    pal,
                    entry.glyph,
                    tr(lang, entry.title_key),
                    tr(lang, entry.sub_key),
                    entry.mode == active_mode,
                    entry.static_badge.map(str::to_string),
                    entry.mode == NavMode::MoeWalls,
                );
                if entry.mode == active_mode {
                    active_tile_rect = Some(rect);
                }
                if clicked {
                    action = SidebarAction::SelectMode(entry.mode);
                }
                ui.add_space(3.0);
            }

            ui.add_space(14.0);
            section_heading(ui, pal, tr(lang, "nav_library"));
            ui.add_space(6.0);

            for entry in LIBRARY_ITEMS {
                let (clicked, rect) = nav_tile(
                    ui,
                    pal,
                    entry.glyph,
                    tr(lang, entry.title_key),
                    tr(lang, entry.sub_key),
                    entry.mode == active_mode,
                    Some(installed_count.to_string()),
                    false,
                );
                if entry.mode == active_mode {
                    active_tile_rect = Some(rect);
                }
                if clicked {
                    action = SidebarAction::SelectMode(entry.mode);
                }
            }

            // Smooth animated accent indicator on the active nav tile
            if let Some(tr_rect) = active_tile_rect {
                let anim_y = ui.ctx().animate_value_with_time(
                    egui::Id::new("komorebi_nav_indicator_y"),
                    tr_rect.center().y,
                    0.16,
                );
                let bar_rect = Rect::from_center_size(
                    Pos2::new(tr_rect.left() + 4.0, anim_y),
                    Vec2::new(3.5, 20.0),
                );
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(2), pal.accent);
            }
        });

    action
}

fn section_heading(ui: &mut Ui, pal: &ThemePalette, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        ui.label(
            RichText::new(text)
                .color(pal.text_muted)
                .strong()
                .size(10.0),
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn nav_tile(
    ui: &mut Ui,
    pal: &ThemePalette,
    glyph: &str,
    title: &str,
    subtitle: &str,
    active: bool,
    badge: Option<String>,
    is_live_badge: bool,
) -> (bool, Rect) {
    let w = ui.available_width();
    let desired = Vec2::new(w, 44.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let hov_t = ui.ctx().animate_bool_responsive(resp.id.with("hov"), hovered);
    let act_t = ui.ctx().animate_bool_responsive(resp.id.with("act"), active);

    let idle_fill = Color32::TRANSPARENT.lerp_to_gamma(pal.bg_input, hov_t);
    let active_fill = with_alpha(pal.accent, 34).lerp_to_gamma(with_alpha(pal.accent, 48), hov_t);
    let fill = idle_fill.lerp_to_gamma(active_fill, act_t);

    let p = ui.painter();
    let r = CornerRadius::same(pal.radius_btn());
    p.rect_filled(rect, r, fill);
    if active {
        p.rect_stroke(
            rect,
            r,
            Stroke::new(1.0_f32, with_alpha(pal.accent, 95)),
            StrokeKind::Inside,
        );
    }

    // Clean glyph without nested box clutter
    let icon_col = pal
        .text_secondary
        .lerp_to_gamma(pal.text_primary, hov_t)
        .lerp_to_gamma(pal.accent, act_t);
    p.text(
        Pos2::new(rect.left() + 24.0, rect.center().y),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(15.0),
        icon_col,
    );

    let right_reserve = if let Some(btxt) = badge {
        let font = FontId::monospace(9.5);
        let galley = p.layout_no_wrap(btxt, font, pal.text_primary);
        let bsize = Vec2::new((galley.size().x + 12.0).max(24.0), 18.0);
        let brect = Rect::from_center_size(
            Pos2::new(rect.right() - bsize.x * 0.5 - 10.0, rect.center().y),
            bsize,
        );
        let br = CornerRadius::same(pal.radius_pill());
        let (bfill, bfg) = if is_live_badge && !active {
            (
                Color32::from_rgba_unmultiplied(16, 185, 129, 32),
                Color32::from_rgb(74, 222, 128),
            )
        } else if active {
            (pal.accent, pal.accent_text)
        } else {
            (pal.bg_input, pal.text_secondary)
        };
        p.rect_filled(brect, br, bfill);
        p.galley(brect.center() - galley.size() * 0.5, galley, bfg);
        bsize.x + 18.0
    } else {
        10.0
    };

    let text_max_w = (rect.width() - 42.0 - right_reserve).max(40.0);
    let title_col = if active || hovered {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    let clipped_p = p.with_clip_rect(Rect::from_min_max(
        rect.min,
        Pos2::new(rect.left() + 42.0 + text_max_w, rect.bottom()),
    ));
    clipped_p.text(
        Pos2::new(rect.left() + 42.0, rect.top() + 8.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(13.0),
        title_col,
    );
    clipped_p.text(
        Pos2::new(rect.left() + 42.0, rect.top() + 25.0),
        Align2::LEFT_TOP,
        subtitle,
        FontId::proportional(10.0),
        pal.text_muted,
    );

    (resp.clicked(), rect)
}
