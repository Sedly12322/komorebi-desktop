use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, RichText, Sense, Stroke, StrokeKind, Vec2,
};

use crate::cache::ImageLoader;
use crate::i18n::{tr, Lang};
use crate::models::PfpItem;
use crate::theme::{with_alpha, ThemePalette};
use crate::ui::{
    accent_button_sized, compute_cover_uv, draw_badge, icon_button, secondary_button,
    secondary_button_sized, select_gif_frame,
};

pub struct PfpModalState {
    pub item: PfpItem,
    pub busy: bool,
}

pub enum PfpAction {
    None,
    Close,
    SetSystemAvatar,
    CopyImage,
    Download,
    OpenWeb(String),
}

pub fn render_pfp_modal(
    ctx: &egui::Context,
    pal: &ThemePalette,
    lang: Lang,
    state: &PfpModalState,
    loader: &mut ImageLoader,
) -> PfpAction {
    let mut action = PfpAction::None;
    let modal_resp = egui::Modal::new(egui::Id::new("komorebi_pfp_modal"))
        .backdrop_color(Color32::from_black_alpha(128))
        .frame(
            egui::Frame::new()
                .fill(pal.bg_surface)
                .stroke(Stroke::new(1.0_f32, with_alpha(pal.accent, 140)))
                .corner_radius(CornerRadius::same(pal.radius_card()))
                .inner_margin(egui::Margin::same(18)),
        )
        .show(ctx, |ui| {
            ui.set_min_size(Vec2::new(430.0, 560.0));
            ui.set_max_size(Vec2::new(430.0, 560.0));
            let header_w = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(header_w, 32.0),
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                if icon_button(ui, pal, "✕", 30.0).clicked() {
                    action = PfpAction::Close;
                }
                if secondary_button(ui, pal, "↗ pfps.gg").clicked() {
                    action = PfpAction::OpenWeb(state.item.page_url.clone());
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if state.busy {
                        ui.spinner();
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(&state.item.title)
                                .color(pal.text_primary)
                                .strong()
                                .size(16.0),
                        )
                        .truncate(),
                    );
                });
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(12.0);

            ui.vertical_centered(|ui| {
                let (img_rect, _) = ui.allocate_exact_size(Vec2::splat(320.0), Sense::hover());
                let r = CornerRadius::same(pal.radius_card());
                let badge_r: u8 = if pal.is_terminal { 3 } else { 6 };
                ui.painter().rect_filled(img_rect, r, pal.bg_base);

                let key = format!("pfp_modal:{}", state.item.id);
                if state.item.is_animated() {
                    if let Some(frames) = loader.get_gif(&key) {
                        if let Some(tex) = select_gif_frame(ctx, frames) {
                            let uv = compute_cover_uv(tex.size_vec2(), img_rect.size());
                            egui::Image::new(tex).uv(uv).corner_radius(r).paint_at(ui, img_rect);
                        }
                    } else if !loader.is_failed(&key) {
                        loader.request_image(&key, &state.item.image_url, false, true, 512, ctx);
                        ui.painter().text(
                            img_rect.center(),
                            Align2::CENTER_CENTER,
                            "Loading GIF...",
                            FontId::proportional(13.0),
                            pal.text_muted,
                        );
                    }
                } else if let Some(tex) = loader.get_texture(&key) {
                    let uv = compute_cover_uv(tex.size_vec2(), img_rect.size());
                    egui::Image::new(tex).uv(uv).corner_radius(r).paint_at(ui, img_rect);
                } else if !loader.is_failed(&key) {
                    loader.request_image(&key, &state.item.image_url, false, false, 512, ctx);
                    ui.painter().text(
                        img_rect.center(),
                        Align2::CENTER_CENTER,
                        "Loading...",
                        FontId::proportional(13.0),
                        pal.text_muted,
                    );
                }

                draw_badge(
                    ui.painter(),
                    Pos2::new(img_rect.left() + 10.0, img_rect.top() + 10.0),
                    &state.item.format.to_uppercase(),
                    if state.item.is_animated() {
                        pal.accent
                    } else {
                        Color32::from_black_alpha(180)
                    },
                    if state.item.is_animated() {
                        pal.accent_text
                    } else {
                        Color32::WHITE
                    },
                    None,
                    badge_r,
                );

                ui.painter().rect_stroke(
                    img_rect,
                    r,
                    Stroke::new(1.0_f32, pal.border_subtle),
                    StrokeKind::Inside,
                );

                ui.add_space(10.0);
                ui.label(
                    RichText::new(format!(
                        "{} {}  •  {}",
                        PfpItem::format_download_count(&state.item.downloads),
                        tr(lang, "pfp_downloads_suffix"),
                        state.item.category
                    ))
                    .color(pal.text_muted)
                    .size(12.0),
                );
                ui.add_space(14.0);

                ui.add_enabled_ui(!state.busy, |ui| {
                    if accent_button_sized(
                        ui,
                        pal,
                        tr(lang, "pfp_btn_set_avatar"),
                        Vec2::new(340.0, 38.0),
                    )
                    .clicked()
                    {
                        action = PfpAction::SetSystemAvatar;
                    }

                    ui.add_space(8.0);
                    ui.allocate_ui(Vec2::new(340.0, 34.0), |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if secondary_button_sized(
                                ui,
                                pal,
                                tr(lang, "pfp_btn_copy"),
                                Vec2::new(166.0, 32.0),
                            )
                            .clicked()
                            {
                                action = PfpAction::CopyImage;
                            }
                            if secondary_button_sized(
                                ui,
                                pal,
                                tr(lang, "pfp_btn_download"),
                                Vec2::new(166.0, 32.0),
                            )
                            .clicked()
                            {
                                action = PfpAction::Download;
                            }
                        });
                    });
                });
            });
        });

    if matches!(action, PfpAction::None) && modal_resp.should_close() {
        action = PfpAction::Close;
    }

    action
}
