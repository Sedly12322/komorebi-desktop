use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};

use crate::cache::ImageLoader;
use crate::i18n::{tr, Lang};
use crate::models::{format_bytes, WallpaperItem};
use crate::theme::{parse_hex, with_alpha, ThemePalette};
use crate::ui::{
    accent_button_sized, compute_contain_size, danger_button_sized, draw_badge, icon_button,
    secondary_button, secondary_button_sized,
};
use crate::video_preview::VideoPreviewPlayer;
use crate::wallpaper::MonitorInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CropOverlayMode {
    Off,
    MonitorAuto,
    Ratio16x9,
    Ratio16x10,
    Ratio21x9,
    Ratio32x9,
    Ratio9x16,
}

impl CropOverlayMode {
    fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Off => tr(lang, "crop_off"),
            Self::MonitorAuto => tr(lang, "crop_monitor"),
            Self::Ratio16x9 => "16:9",
            Self::Ratio16x10 => "16:10",
            Self::Ratio21x9 => "21:9",
            Self::Ratio32x9 => "32:9",
            Self::Ratio9x16 => "9:16",
        }
    }
}

pub struct DetailModalState {
    pub item: WallpaperItem,
    pub index_in_grid: usize,
    pub total_in_grid: usize,
    pub is_installed: bool,
    pub local_path: String,
    pub detail_loading: bool,
    pub zoom: f32,
    pub pan: Vec2,
    pub selected_monitor: String,
    pub crop_overlay: CropOverlayMode,
    pub video_player: Option<VideoPreviewPlayer>,
    pub video_tex: Option<TextureHandle>,
    pub video_source_started: String,
    pub download_progress: Option<(u64, u64)>,
}

impl DetailModalState {
    pub fn new(
        item: WallpaperItem,
        index_in_grid: usize,
        total_in_grid: usize,
        is_installed: bool,
        local_path: String,
        default_monitor: String,
    ) -> Self {
        Self {
            item,
            index_in_grid,
            total_in_grid,
            is_installed,
            local_path,
            detail_loading: false,
            zoom: 1.0,
            pan: Vec2::ZERO,
            selected_monitor: default_monitor,
            crop_overlay: CropOverlayMode::Off,
            video_player: None,
            video_tex: None,
            video_source_started: String::new(),
            download_progress: None,
        }
    }

    pub fn stop_video(&mut self) {
        if let Some(mut vp) = self.video_player.take() {
            vp.stop();
        }
        self.video_tex = None;
        self.video_source_started.clear();
    }
}

pub enum DetailAction {
    None,
    Close,
    Prev,
    Next,
    Download,
    SaveAs,
    SetWallpaper(String),
    CopyImage,
    OpenFolder,
    OpenWeb(String),
    OpenMpv(String),
    Uninstall,
    CancelDownload,
    FilterByTag(String),
    FilterByColor(String),
    StartVideoPreview(String),
}

pub fn render_detail_modal(
    ctx: &egui::Context,
    pal: &ThemePalette,
    lang: Lang,
    state: &mut DetailModalState,
    monitors: &[MonitorInfo],
    loader: &mut ImageLoader,
) -> DetailAction {
    let mut action = DetailAction::None;
    let screen = ctx.screen_rect();

    let win_w = (screen.width() * 0.90).clamp(740.0, 1240.0);
    let win_h = (screen.height() * 0.88).clamp(540.0, 880.0);

    let modal_resp = egui::Modal::new(egui::Id::new("komorebi_detail_modal"))
        .backdrop_color(Color32::from_black_alpha(128))
        .frame(
            egui::Frame::new()
                .fill(pal.bg_surface)
                .stroke(Stroke::new(1.0_f32, with_alpha(pal.accent, 140)))
                .corner_radius(CornerRadius::same(pal.radius_card()))
                .inner_margin(egui::Margin::same(18)),
        )
        .show(ctx, |ui| {
            ui.set_min_size(Vec2::new(win_w, win_h));
            ui.set_max_size(Vec2::new(win_w, win_h));

            // Header bar (right-to-left first so action buttons never clip)
            let header_w = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(header_w, 32.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                if icon_button(ui, pal, "✕", 30.0).clicked() {
                    action = DetailAction::Close;
                }
                if !state.item.url.is_empty()
                    && secondary_button(ui, pal, &format!("↗ {}", tr(lang, "detail_open_web")))
                        .clicked()
                {
                    action = DetailAction::OpenWeb(state.item.url.clone());
                }
                if ui
                    .add_enabled_ui(state.index_in_grid + 1 < state.total_in_grid, |ui| {
                        secondary_button(ui, pal, tr(lang, "next_btn")).clicked()
                    })
                    .inner
                {
                    action = DetailAction::Next;
                }
                if ui
                    .add_enabled_ui(state.index_in_grid > 0, |ui| {
                        secondary_button(ui, pal, tr(lang, "prev_btn")).clicked()
                    })
                    .inner
                {
                    action = DetailAction::Prev;
                }

                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if state.detail_loading {
                        ui.spinner();
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(state.item.display_title())
                                .color(pal.text_primary)
                                .strong()
                                .size(16.5),
                        )
                        .truncate(),
                    );
                });
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(10.0);

            let body_h = (win_h - 86.0).max(320.0);
            let left_w = ((win_w - 36.0) * 0.63).max(360.0);
            let right_w = ((win_w - 36.0) - left_w - 16.0).max(260.0);

            ui.horizontal_top(|ui| {
                // LEFT: Visual / Live Video Preview Pane
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    ui.set_min_height(body_h);

                    let preview_h = if state.item.is_animated {
                        body_h - 42.0
                    } else {
                        body_h - 30.0
                    };
                    let (canvas_rect, resp) =
                        ui.allocate_exact_size(Vec2::new(left_w, preview_h), Sense::click_and_drag());
                    let r = CornerRadius::same(pal.radius_card());
                    ui.painter().rect_filled(canvas_rect, r, pal.bg_base);
                    ui.painter().rect_stroke(
                        canvas_rect,
                        r,
                        Stroke::new(1.0_f32, pal.border_subtle),
                        StrokeKind::Inside,
                    );

                    // Video frame polling if active
                    if state.item.is_animated {
                        let vid_src = if !state.local_path.is_empty() {
                            state.local_path.clone()
                        } else if !state.item.preview_video_url.is_empty() {
                            state.item.preview_video_url.clone()
                        } else {
                            state.item.path.clone()
                        };

                        if !vid_src.is_empty()
                            && state.video_source_started != vid_src
                            && matches!(action, DetailAction::None)
                        {
                            action = DetailAction::StartVideoPreview(vid_src);
                        }

                        if let Some(vp) = &state.video_player {
                            if let Some(img) = vp.try_next_frame() {
                                if let Some(tex) = &mut state.video_tex {
                                    tex.set(img, TextureOptions::LINEAR);
                                } else {
                                    state.video_tex = Some(ctx.load_texture(
                                        format!("vid_live_{}", state.item.id),
                                        img,
                                        TextureOptions::LINEAR,
                                    ));
                                }
                            }
                        }
                    }

                    // Pick texture to draw: active video frame -> full preview image -> thumbnail
                    let active_video_tex = state.video_tex.as_ref();
                    let full_src = if !state.local_path.is_empty() && !state.item.is_animated {
                        state.local_path.clone()
                    } else {
                        state.item.preview_image_url().to_string()
                    };
                    let full_key = format!("full:{}:{}", state.item.id, full_src);
                    let thumb_key = format!("thumb:{}:{}", state.item.id, state.item.thumb_url());

                    let static_tex_opt: Option<&TextureHandle> = if active_video_tex.is_none() {
                        if !state.item.is_animated && !full_src.is_empty() && !loader.is_failed(&full_key) {
                            if loader.get_texture(&full_key).is_none() {
                                loader.request_image(&full_key, &full_src, false, false, 1920, ctx);
                            }
                        }
                        if let Some(t) = loader.get_texture(&full_key) {
                            Some(t)
                        } else {
                            loader.get_texture(&thumb_key)
                        }
                    } else {
                        None
                    };

                    if let Some(tex) = active_video_tex.or(static_tex_opt) {
                        if active_video_tex.is_none() {
                            if resp.hovered() {
                                let scroll = ui.input(|i| i.raw_scroll_delta.y);
                                if scroll.abs() > 0.1 {
                                    let factor = if scroll > 0.0 { 1.12 } else { 0.89 };
                                    state.zoom = (state.zoom * factor).clamp(1.0, 5.0);
                                    if (state.zoom - 1.0).abs() < 0.03 {
                                        state.zoom = 1.0;
                                        state.pan = Vec2::ZERO;
                                    }
                                }
                            }
                            if resp.dragged() && state.zoom > 1.01 {
                                state.pan += resp.drag_delta();
                            }
                            if resp.double_clicked() {
                                state.zoom = 1.0;
                                state.pan = Vec2::ZERO;
                            }
                        }

                        let fitted = compute_contain_size(
                            tex.size_vec2(),
                            canvas_rect.size() - Vec2::splat(16.0),
                            state.zoom,
                        );
                        let img_rect = Rect::from_center_size(canvas_rect.center() + state.pan, fitted);
                        let clipped = ui.painter().with_clip_rect(canvas_rect);
                        let mut mesh = egui::Mesh::with_texture(tex.id());
                        mesh.add_rect_with_uv(
                            img_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        clipped.add(mesh);

                        if let Some((target_aspect, badge_txt)) = resolve_crop_aspect(
                            state.crop_overlay,
                            monitors,
                            &state.selected_monitor,
                        ) {
                            let crop_rect = compute_fill_crop_rect(img_rect, target_aspect);
                            let mask_col = Color32::from_black_alpha(145);
                            if crop_rect.left() > img_rect.left() + 0.5 {
                                clipped.rect_filled(
                                    Rect::from_min_max(
                                        img_rect.min,
                                        Pos2::new(crop_rect.left(), img_rect.bottom()),
                                    ),
                                    0.0,
                                    mask_col,
                                );
                            }
                            if crop_rect.right() < img_rect.right() - 0.5 {
                                clipped.rect_filled(
                                    Rect::from_min_max(
                                        Pos2::new(crop_rect.right(), img_rect.top()),
                                        img_rect.max,
                                    ),
                                    0.0,
                                    mask_col,
                                );
                            }
                            if crop_rect.top() > img_rect.top() + 0.5 {
                                clipped.rect_filled(
                                    Rect::from_min_max(
                                        Pos2::new(crop_rect.left(), img_rect.top()),
                                        Pos2::new(crop_rect.right(), crop_rect.top()),
                                    ),
                                    0.0,
                                    mask_col,
                                );
                            }
                            if crop_rect.bottom() < img_rect.bottom() - 0.5 {
                                clipped.rect_filled(
                                    Rect::from_min_max(
                                        Pos2::new(crop_rect.left(), crop_rect.bottom()),
                                        Pos2::new(crop_rect.right(), img_rect.bottom()),
                                    ),
                                    0.0,
                                    mask_col,
                                );
                            }

                            // Subtle rule-of-thirds guides inside crop area
                            let guide_stroke = Stroke::new(1.0_f32, Color32::from_white_alpha(26));
                            for k in [1.0_f32 / 3.0, 2.0_f32 / 3.0] {
                                let gx = crop_rect.left() + crop_rect.width() * k;
                                let gy = crop_rect.top() + crop_rect.height() * k;
                                clipped.line_segment(
                                    [Pos2::new(gx, crop_rect.top()), Pos2::new(gx, crop_rect.bottom())],
                                    guide_stroke,
                                );
                                clipped.line_segment(
                                    [Pos2::new(crop_rect.left(), gy), Pos2::new(crop_rect.right(), gy)],
                                    guide_stroke,
                                );
                            }

                            clipped.rect_stroke(
                                crop_rect,
                                0.0,
                                Stroke::new(1.5_f32, with_alpha(pal.accent, 225)),
                                StrokeKind::Inside,
                            );

                            // Crisp L-shaped corner brackets
                            let blen = 14.0_f32
                                .min(crop_rect.width() * 0.2)
                                .min(crop_rect.height() * 0.2);
                            let bstroke = Stroke::new(2.5_f32, pal.accent_hover);
                            let tl = crop_rect.left_top();
                            let tr_c = crop_rect.right_top();
                            let bl = crop_rect.left_bottom();
                            let br = crop_rect.right_bottom();
                            for (a, b) in [
                                (tl, Pos2::new(tl.x + blen, tl.y)),
                                (tl, Pos2::new(tl.x, tl.y + blen)),
                                (tr_c, Pos2::new(tr_c.x - blen, tr_c.y)),
                                (tr_c, Pos2::new(tr_c.x, tr_c.y + blen)),
                                (bl, Pos2::new(bl.x + blen, bl.y)),
                                (bl, Pos2::new(bl.x, bl.y - blen)),
                                (br, Pos2::new(br.x - blen, br.y)),
                                (br, Pos2::new(br.x, br.y - blen)),
                            ] {
                                clipped.line_segment([a, b], bstroke);
                            }

                            draw_badge(
                                &clipped,
                                Pos2::new(crop_rect.left() + 8.0, crop_rect.top() + 8.0),
                                &format!("▣ {badge_txt}"),
                                Color32::from_rgba_unmultiplied(10, 12, 18, 218),
                                Color32::WHITE,
                                Some(with_alpha(pal.accent, 175)),
                                if pal.is_terminal { 3 } else { 6 },
                            );
                        }
                    } else {
                        ui.painter().text(
                            canvas_rect.center(),
                            Align2::CENTER_CENTER,
                            if state.item.is_animated {
                                tr(lang, "buffering_video")
                            } else {
                                tr(lang, "loading_full")
                            },
                            FontId::proportional(13.0),
                            pal.text_muted,
                        );
                    }

                    // Bottom bar under preview (video controls / zoom hint + crop overlay selector)
                    ui.add_space(6.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 30.0),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let crop_modes = [
                                CropOverlayMode::Off,
                                CropOverlayMode::MonitorAuto,
                                CropOverlayMode::Ratio16x9,
                                CropOverlayMode::Ratio16x10,
                                CropOverlayMode::Ratio21x9,
                                CropOverlayMode::Ratio32x9,
                                CropOverlayMode::Ratio9x16,
                            ];
                            egui::ComboBox::from_id_salt("detail_crop_combo")
                                .selected_text(state.crop_overlay.label(lang))
                                .width(138.0)
                                .truncate()
                                .show_ui(ui, |ui| {
                                    for m in crop_modes {
                                        ui.selectable_value(&mut state.crop_overlay, m, m.label(lang));
                                    }
                                });
                            ui.label(
                                RichText::new(tr(lang, "crop_label"))
                                    .color(pal.text_muted)
                                    .size(11.5),
                            )
                            .on_hover_text(tr(lang, "crop_tip"));

                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if state.item.is_animated {
                                    let is_paused = state
                                        .video_player
                                        .as_ref()
                                        .map(|v| v.is_paused())
                                        .unwrap_or(false);
                                    let play_lbl = if is_paused {
                                        format!("▶ {}", tr(lang, "media_play"))
                                    } else {
                                        format!("⏸ {}", tr(lang, "media_pause"))
                                    };
                                    if secondary_button(ui, pal, &play_lbl).clicked() {
                                        if let Some(vp) = &state.video_player {
                                            vp.toggle_paused();
                                        }
                                    }
                                    let mpv_src = if !state.local_path.is_empty() {
                                        state.local_path.clone()
                                    } else if !state.item.preview_video_url.is_empty() {
                                        state.item.preview_video_url.clone()
                                    } else {
                                        state.item.path.clone()
                                    };
                                    if !mpv_src.is_empty()
                                        && secondary_button(ui, pal, tr(lang, "open_mpv")).clicked()
                                    {
                                        action = DetailAction::OpenMpv(mpv_src);
                                    }
                                    if let Some(vp) = &state.video_player {
                                        let st = vp.status();
                                        let col = if st.starts_with("Preview error")
                                            || st.starts_with("ffmpeg")
                                        {
                                            Color32::from_rgb(248, 113, 113)
                                        } else {
                                            pal.accent
                                        };
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(st).color(col).size(11.5),
                                            )
                                            .truncate(),
                                        );
                                    }
                                } else {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!(
                                                "{:.0}%  •  {}",
                                                state.zoom * 100.0,
                                                tr(lang, "zoom_hint")
                                            ))
                                            .color(pal.text_muted)
                                            .size(11.5),
                                        )
                                        .truncate(),
                                    );
                                }
                            });
                        },
                    );
                });

                ui.add_space(16.0);

                // RIGHT: Metadata, Palette, Tags, Monitor, Structured Actions
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    ui.set_max_height(body_h);

                    egui::ScrollArea::vertical()
                        .id_salt("detail_meta_scroll")
                        .show(ui, |ui| {
                            let panel_inner_w = (right_w - 8.0).max(220.0);
                            ui.set_max_width(panel_inner_w);

                            // Key/Value Metadata Grid
                            egui::Frame::new()
                                .fill(pal.bg_subsurface)
                                .stroke(Stroke::new(1.0_f32, pal.border_subtle))
                                .corner_radius(CornerRadius::same(pal.radius_card()))
                                .inner_margin(egui::Margin::same(12))
                                .show(ui, |ui| {
                                    ui.set_width((panel_inner_w - 24.0).max(180.0));
                                    egui::Grid::new("detail_meta_grid")
                                        .num_columns(2)
                                        .spacing([14.0, 6.0])
                                        .show(ui, |ui| {
                                            meta_row(ui, pal, tr(lang, "meta_source"), &state.item.source.to_uppercase());
                                            if !state.item.origin_url.is_empty() {
                                                let orig_short = truncate_chars(&state.item.origin_url, 28);
                                                ui.label(RichText::new(tr(lang, "meta_origin")).color(pal.text_muted).size(12.0));
                                                let orig_lbl = ui
                                                    .add(
                                                        egui::Label::new(
                                                            RichText::new(orig_short).color(pal.accent).size(12.0),
                                                        )
                                                        .sense(Sense::click()),
                                                    )
                                                    .on_hover_text(&state.item.origin_url);
                                                if orig_lbl.hovered() {
                                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                                }
                                                if orig_lbl.clicked()
                                                    && (state.item.origin_url.starts_with("http://")
                                                        || state.item.origin_url.starts_with("https://"))
                                                {
                                                    action = DetailAction::OpenWeb(state.item.origin_url.clone());
                                                }
                                                ui.end_row();
                                            }
                                            if !state.item.resolution.is_empty() {
                                                meta_row(ui, pal, tr(lang, "meta_resolution"), &state.item.resolution.replace('x', "×"));
                                            }
                                            if !state.item.ratio.is_empty() {
                                                meta_row(ui, pal, tr(lang, "meta_ratio"), &state.item.ratio);
                                            }
                                            if state.item.file_size > 0 {
                                                meta_row(ui, pal, tr(lang, "meta_file_size"), &state.item.human_file_size());
                                            }
                                            if !state.item.file_type.is_empty() {
                                                meta_row(ui, pal, tr(lang, "meta_format"), &state.item.file_type);
                                            }
                                            if !state.item.category.is_empty() {
                                                meta_row(ui, pal, tr(lang, "meta_category"), &state.item.category);
                                            }
                                            if !state.item.uploader.is_empty() {
                                                meta_row(ui, pal, tr(lang, "meta_author"), &state.item.uploader);
                                            }
                                            if state.item.views > 0 {
                                                meta_row(ui, pal, tr(lang, "meta_views"), &state.item.views.to_string());
                                            }
                                            if state.item.favorites > 0 {
                                                meta_row(ui, pal, tr(lang, "meta_favorites"), &state.item.favorites.to_string());
                                            }
                                        });
                                });

                            // Color Palette swatches
                            if !state.item.colors.is_empty() {
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(tr(lang, "meta_palette"))
                                        .color(pal.text_secondary)
                                        .strong()
                                        .size(12.0),
                                );
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::splat(6.0);
                                    for hex in &state.item.colors {
                                        let c = parse_hex(hex);
                                        let (sw_rect, sw_resp) =
                                            ui.allocate_exact_size(Vec2::new(28.0, 22.0), Sense::click());
                                        if sw_resp.hovered() {
                                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                        }
                                        let r = CornerRadius::same(if pal.is_terminal { 3 } else { 6 });
                                        ui.painter().rect_filled(sw_rect, r, c);
                                        ui.painter().rect_stroke(
                                            sw_rect,
                                            r,
                                            Stroke::new(
                                                if sw_resp.hovered() { 1.5_f32 } else { 1.0_f32 },
                                                if sw_resp.hovered() { pal.accent } else { with_alpha(Color32::WHITE, 45) },
                                            ),
                                            StrokeKind::Inside,
                                        );
                                        if sw_resp.on_hover_text(hex).clicked() {
                                            action = DetailAction::FilterByColor(
                                                hex.trim_start_matches('#').to_string(),
                                            );
                                        }
                                    }
                                });
                            }

                            // Interactive Tag Chips
                            if !state.item.tags.is_empty() {
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(tr(lang, "tags_title"))
                                        .color(pal.text_secondary)
                                        .strong()
                                        .size(12.0),
                                );
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::splat(5.0);
                                    for (ti, tag) in state.item.tags.iter().enumerate() {
                                        if tag_chip(ui, pal, tag, ti).clicked() {
                                            action = DetailAction::FilterByTag(tag.clone());
                                        }
                                    }
                                });
                            }

                            ui.add_space(14.0);
                            ui.separator();
                            ui.add_space(10.0);

                            // Monitor Selector
                            ui.allocate_ui_with_layout(
                                Vec2::new(panel_inner_w, 30.0),
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let cur_mon_label = monitors
                                    .iter()
                                    .find(|m| m.id == state.selected_monitor)
                                    .map(|m| m.label.as_str())
                                    .unwrap_or(tr(lang, "monitor_all"));
                                egui::ComboBox::from_id_salt("detail_mon_combo")
                                    .selected_text(cur_mon_label)
                                    .width((panel_inner_w - 86.0).max(130.0))
                                    .truncate()
                                    .show_ui(ui, |ui| {
                                        for m in monitors {
                                            ui.selectable_value(
                                                &mut state.selected_monitor,
                                                m.id.clone(),
                                                &m.label,
                                            );
                                        }
                                    });
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(tr(lang, "detail_monitor_label"))
                                                .color(pal.text_muted)
                                                .size(12.0),
                                        );
                                    },
                                );
                            });

                            ui.add_space(10.0);

                            // Download progress or Structured Action Grid
                            if let Some((done, total)) = state.download_progress {
                                let frac = if total > 0 {
                                    (done as f32 / total as f32).clamp(0.0, 1.0)
                                } else {
                                    0.0
                                };
                                let label = if total > 0 {
                                    format!("{} / {}", format_bytes(done), format_bytes(total))
                                } else {
                                    format!("Downloading... {}", format_bytes(done))
                                };
                                ui.add(egui::ProgressBar::new(frac).text(label).animate(true));
                                ui.add_space(8.0);
                                if secondary_button_sized(
                                    ui,
                                    pal,
                                    tr(lang, "cancel"),
                                    Vec2::new(panel_inner_w, 32.0),
                                )
                                .clicked()
                                {
                                    action = DetailAction::CancelDownload;
                                }
                            } else {
                                if accent_button_sized(
                                    ui,
                                    pal,
                                    tr(lang, "set_wall_now_button"),
                                    Vec2::new(panel_inner_w, 38.0),
                                )
                                .clicked()
                                {
                                    action =
                                        DetailAction::SetWallpaper(state.selected_monitor.clone());
                                }

                                ui.add_space(8.0);
                                let col_w = ((panel_inner_w - 8.0) * 0.5).max(100.0);

                                if !state.is_installed {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        if secondary_button_sized(
                                            ui,
                                            pal,
                                            tr(lang, "download_button"),
                                            Vec2::new(col_w, 32.0),
                                        )
                                        .clicked()
                                        {
                                            action = DetailAction::Download;
                                        }
                                        if secondary_button_sized(
                                            ui,
                                            pal,
                                            tr(lang, "save_as_button"),
                                            Vec2::new(col_w, 32.0),
                                        )
                                        .clicked()
                                        {
                                            action = DetailAction::SaveAs;
                                        }
                                    });
                                    if !state.item.is_animated {
                                        ui.add_space(6.0);
                                        if secondary_button_sized(
                                            ui,
                                            pal,
                                            tr(lang, "detail_copy_btn"),
                                            Vec2::new(panel_inner_w, 32.0),
                                        )
                                        .clicked()
                                        {
                                            action = DetailAction::CopyImage;
                                        }
                                    }
                                } else {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        if secondary_button_sized(
                                            ui,
                                            pal,
                                            tr(lang, "save_as_button"),
                                            Vec2::new(col_w, 32.0),
                                        )
                                        .clicked()
                                        {
                                            action = DetailAction::SaveAs;
                                        }
                                        if secondary_button_sized(
                                            ui,
                                            pal,
                                            tr(lang, "open_folder_button"),
                                            Vec2::new(col_w, 32.0),
                                        )
                                        .clicked()
                                        {
                                            action = DetailAction::OpenFolder;
                                        }
                                    });
                                    ui.add_space(6.0);
                                    if !state.item.is_animated {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 8.0;
                                            if secondary_button_sized(
                                                ui,
                                                pal,
                                                tr(lang, "detail_copy_btn"),
                                                Vec2::new(col_w, 32.0),
                                            )
                                            .clicked()
                                            {
                                                action = DetailAction::CopyImage;
                                            }
                                            if danger_button_sized(
                                                ui,
                                                pal,
                                                tr(lang, "uninstall_button_full"),
                                                Vec2::new(col_w, 32.0),
                                            )
                                            .clicked()
                                            {
                                                action = DetailAction::Uninstall;
                                            }
                                        });
                                    } else if danger_button_sized(
                                        ui,
                                        pal,
                                        tr(lang, "uninstall_button_full"),
                                        Vec2::new(panel_inner_w, 32.0),
                                    )
                                    .clicked()
                                    {
                                        action = DetailAction::Uninstall;
                                    }
                                }
                            }
                        });
                });
            });
        });

    if matches!(action, DetailAction::None) && modal_resp.should_close() {
        action = DetailAction::Close;
    }

    action
}

fn tag_chip(ui: &mut Ui, pal: &ThemePalette, text: &str, idx: usize) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(11.0), pal.text_primary);
    let desired = Vec2::new(galley.size().x + 18.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let t = ui
            .ctx()
            .animate_bool_responsive(ui.id().with(("tag_chip", idx, text)), hovered);
        let fill = pal.bg_input.lerp_to_gamma(with_alpha(pal.accent, 38), t);
        let stroke = pal.border_subtle.lerp_to_gamma(pal.accent, t);
        let fg = pal.text_secondary.lerp_to_gamma(pal.text_primary, t);
        let cr = CornerRadius::same(pal.radius_pill());
        ui.painter().rect_filled(rect, cr, fill);
        ui.painter()
            .rect_stroke(rect, cr, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
        let galley = ui
            .painter()
            .layout_no_wrap(text.to_string(), FontId::proportional(11.0), fg);
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, fg);
    }
    resp
}

fn meta_row(ui: &mut Ui, pal: &ThemePalette, label: &str, value: &str) {
    ui.label(RichText::new(label).color(pal.text_muted).size(12.0));
    ui.label(
        RichText::new(value)
            .color(pal.text_primary)
            .size(12.0),
    );
    ui.end_row();
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{collected}...")
    } else {
        collected
    }
}

fn parse_dims_from_label(label: &str) -> Option<(u32, u32)> {
    for part in label.split('(') {
        if let Some(inner) = part.split(')').next() {
            if let Some((ws, hs)) = inner.split_once('x') {
                if let (Ok(w), Ok(h)) = (ws.trim().parse::<u32>(), hs.trim().parse::<u32>()) {
                    if w > 0 && h > 0 {
                        return Some((w, h));
                    }
                }
            }
        }
    }
    None
}

fn resolve_crop_aspect(
    mode: CropOverlayMode,
    monitors: &[MonitorInfo],
    selected_monitor: &str,
) -> Option<(f32, String)> {
    match mode {
        CropOverlayMode::Off => None,
        CropOverlayMode::MonitorAuto => {
            let picked = if !selected_monitor.is_empty() && selected_monitor != "all" {
                monitors.iter().find(|m| m.id == selected_monitor)
            } else {
                monitors
                    .iter()
                    .find(|m| m.label.contains("(focused)"))
                    .or_else(|| monitors.iter().find(|m| m.id != "all"))
            };
            if let Some(m) = picked {
                if let Some((w, h)) = parse_dims_from_label(&m.label) {
                    return Some((w as f32 / h as f32, format!("{} ({w}×{h})", m.id)));
                }
            }
            Some((16.0 / 9.0, "16:9".to_string()))
        }
        CropOverlayMode::Ratio16x9 => Some((16.0 / 9.0, "16:9".to_string())),
        CropOverlayMode::Ratio16x10 => Some((16.0 / 10.0, "16:10".to_string())),
        CropOverlayMode::Ratio21x9 => Some((21.0 / 9.0, "21:9".to_string())),
        CropOverlayMode::Ratio32x9 => Some((32.0 / 9.0, "32:9".to_string())),
        CropOverlayMode::Ratio9x16 => Some((9.0 / 16.0, "9:16".to_string())),
    }
}

pub fn compute_fill_crop_rect(img_rect: Rect, target_aspect: f32) -> Rect {
    let img_aspect = img_rect.width() / img_rect.height().max(1.0);
    let (w, h) = if img_aspect > target_aspect {
        (img_rect.height() * target_aspect, img_rect.height())
    } else {
        (img_rect.width(), img_rect.width() / target_aspect.max(0.05))
    };
    Rect::from_center_size(img_rect.center(), Vec2::new(w.min(img_rect.width()), h.min(img_rect.height())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_monitor_crop_rect_and_parses_label() {
        assert_eq!(
            parse_dims_from_label("DP-1 (2560x1440) (focused)"),
            Some((2560, 1440))
        );
        assert_eq!(parse_dims_from_label("All Monitors"), None);

        // Wide 21:9 image cropped to 16:9 -> height preserved, width narrowed
        let wide = Rect::from_min_size(Pos2::ZERO, Vec2::new(420.0, 180.0));
        let crop_w = compute_fill_crop_rect(wide, 16.0 / 9.0);
        assert!((crop_w.height() - 180.0).abs() < 0.1);
        assert!((crop_w.width() - 320.0).abs() < 0.1);

        // Portrait image cropped to 16:9 -> width preserved, height shortened
        let tall = Rect::from_min_size(Pos2::ZERO, Vec2::new(160.0, 300.0));
        let crop_h = compute_fill_crop_rect(tall, 16.0 / 9.0);
        assert!((crop_h.width() - 160.0).abs() < 0.1);
        assert!((crop_h.height() - 90.0).abs() < 0.1);
    }
}
