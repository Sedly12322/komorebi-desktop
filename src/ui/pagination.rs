use egui::{CornerRadius, CursorIcon, Stroke, Ui, Vec2};

use crate::i18n::{tr, Lang};
use crate::theme::{with_alpha, ThemePalette};
use crate::ui::{accent_button_sized, icon_button};

pub struct PaginationState {
    pub jump_open: bool,
    pub jump_input: String,
    pub capsule_width: f32,
}

impl Default for PaginationState {
    fn default() -> Self {
        Self {
            jump_open: false,
            jump_input: String::new(),
            capsule_width: 300.0,
        }
    }
}

pub enum PageAction {
    None,
    GoToPage(usize),
}

#[allow(clippy::too_many_arguments)]
pub fn render_pagination(
    ui: &mut Ui,
    pal: &ThemePalette,
    lang: Lang,
    state: &mut PaginationState,
    content_w: f32,
    current_page: usize,
    last_page: usize,
    total_items: usize,
    has_next_hint: Option<bool>,
) -> PageAction {
    let mut action = PageAction::None;
    let can_prev = current_page > 1;
    let can_next = has_next_hint.unwrap_or(current_page < last_page);

    if current_page <= 1 && last_page <= 1 && has_next_hint == Some(false) {
        return PageAction::None;
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let pad_left = ((content_w - state.capsule_width) * 0.5).max(0.0);
        ui.add_space(pad_left);

        let frame_resp = egui::Frame::new()
            .fill(pal.bg_surface)
            .stroke(Stroke::new(1.0_f32, with_alpha(pal.accent, 110)))
            .corner_radius(CornerRadius::same(pal.radius_pill()))
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    if ui
                        .add_enabled_ui(can_prev, |ui| icon_button(ui, pal, "«", 28.0).clicked())
                        .inner
                    {
                        state.jump_open = false;
                        action = PageAction::GoToPage(1);
                    }
                    if ui
                        .add_enabled_ui(can_prev, |ui| icon_button(ui, pal, "‹", 28.0).clicked())
                        .inner
                    {
                        state.jump_open = false;
                        action = PageAction::GoToPage(current_page.saturating_sub(1).max(1));
                    }

                    let page_word = tr(lang, "page_word");
                    let page_text = if has_next_hint.is_some() {
                        format!("{page_word} {current_page}")
                    } else if total_items > 0 {
                        format!(
                            "{page_word} {current_page} / {}  •  {total_items}",
                            last_page.max(1)
                        )
                    } else {
                        format!("{page_word} {current_page} / {}", last_page.max(1))
                    };

                    let pill_resp = accent_button_sized(ui, pal, &page_text, Vec2::new(96.0, 28.0));
                    if pill_resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if pill_resp.clicked() {
                        state.jump_open = !state.jump_open;
                        state.jump_input = current_page.to_string();
                    }

                    if state.jump_open {
                        let resp = ui.add_sized(
                            [54.0, 28.0],
                            egui::TextEdit::singleline(&mut state.jump_input)
                                .vertical_align(egui::Align::Center)
                                .hint_text("#"),
                        );
                        let enter =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let go_clicked =
                            accent_button_sized(ui, pal, tr(lang, "go_btn"), Vec2::new(48.0, 28.0))
                                .clicked();
                        if enter || go_clicked {
                            if let Ok(p) = state.jump_input.trim().parse::<usize>() {
                                let clamped = if has_next_hint.is_some() {
                                    p.max(1)
                                } else {
                                    p.clamp(1, last_page.max(1))
                                };
                                action = PageAction::GoToPage(clamped);
                            }
                            state.jump_open = false;
                        }
                    }

                    if ui
                        .add_enabled_ui(can_next, |ui| icon_button(ui, pal, "›", 28.0).clicked())
                        .inner
                    {
                        state.jump_open = false;
                        action = PageAction::GoToPage(current_page + 1);
                    }
                    if has_next_hint.is_none()
                        && ui
                            .add_enabled_ui(can_next, |ui| {
                                icon_button(ui, pal, "»", 28.0).clicked()
                            })
                            .inner
                    {
                        state.jump_open = false;
                        action = PageAction::GoToPage(last_page.max(1));
                    }
                });
            });

        state.capsule_width = frame_resp.response.rect.width().max(180.0);
    });

    action
}
