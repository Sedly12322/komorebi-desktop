use egui::{Color32, CornerRadius, RichText, Stroke, Ui, Vec2};

use crate::config::AppConfig;
use crate::i18n::{tr, Lang};
use crate::models::format_bytes;
use crate::theme::{get_available_themes, with_alpha, ThemePalette};
use crate::ui::{
    accent_button_sized, danger_button, icon_button, secondary_button, secondary_button_sized,
    toggle_switch,
};
use crate::updater::UpdateInfo;
use crate::wallpaper::{MonitorInfo, SetterOption};

pub struct SettingsModalState {
    pub draft: AppConfig,
    pub original_theme: String,
    pub original_lang: String,
    pub show_api_key: bool,
    pub cache_bytes: u64,
    pub monitors: Vec<MonitorInfo>,
    pub setters: Vec<SetterOption>,
    pub update_status: Option<Result<UpdateInfo, String>>,
    pub checking_updates: bool,
    pub update_installing: bool,
    pub update_progress: Option<(String, Option<f32>)>,
    pub update_ready_restart: bool,
    pub update_install_error: Option<String>,
}

impl SettingsModalState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cfg: &AppConfig,
        cache_bytes: u64,
        monitors: Vec<MonitorInfo>,
        setters: Vec<SetterOption>,
        update_info: Option<&UpdateInfo>,
        update_installing: bool,
        update_progress: Option<(String, Option<f32>)>,
        update_ready_restart: bool,
        update_install_error: Option<String>,
    ) -> Self {
        Self {
            draft: cfg.clone(),
            original_theme: cfg.theme.clone(),
            original_lang: cfg.language.clone(),
            show_api_key: false,
            cache_bytes,
            monitors,
            setters,
            update_status: update_info.cloned().map(Ok),
            checking_updates: false,
            update_installing,
            update_progress,
            update_ready_restart,
            update_install_error,
        }
    }
}

pub enum SettingsAction {
    None,
    Save,
    Cancel,
    PreviewTheme(String),
    PreviewLanguage(String),
    BrowseDownloadDir,
    ClearCache,
    TestSetter,
    CheckUpdates,
    InstallUpdate,
    RestartApp,
    OpenUrl(String),
}

pub fn render_settings_modal(
    ctx: &egui::Context,
    pal: &ThemePalette,
    lang: Lang,
    state: &mut SettingsModalState,
) -> SettingsAction {
    let mut action = SettingsAction::None;
    let screen = ctx.screen_rect();

    let win_w = (screen.width() * 0.62).clamp(560.0, 740.0);
    let win_h = (screen.height() * 0.84).clamp(500.0, 760.0);

    let modal_resp = egui::Modal::new(egui::Id::new("komorebi_settings_modal"))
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
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(lang, "settings_title"))
                        .color(pal.text_primary)
                        .strong()
                        .size(18.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, pal, "✕", 30.0).clicked() {
                        action = SettingsAction::Cancel;
                    }
                });
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(8.0);

            let scroll_h = (win_h - 122.0).max(240.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(scroll_h)
                .show(ui, |ui| {
                    let content_w = (ui.available_width() - 8.0).max(320.0);
                    ui.set_max_width(content_w);

                    // Appearance & Theme
                    section_box(ui, pal, tr(lang, "theme_section"), |ui| {
                        let themes = get_available_themes(lang);
                        let cur_t = themes
                            .iter()
                            .find(|(id, _)| id == &state.draft.theme)
                            .map(|(_, n)| n.as_str())
                            .unwrap_or(&state.draft.theme)
                            .to_string();
                        setting_row(ui, pal, tr(lang, "theme_setting_label"), |ui| {
                            egui::ComboBox::from_id_salt("settings_theme_combo")
                                .selected_text(cur_t)
                                .width(220.0)
                                .truncate()
                                .show_ui(ui, |ui| {
                                    for (id, name) in &themes {
                                        if ui
                                            .selectable_value(&mut state.draft.theme, id.clone(), name)
                                            .changed()
                                        {
                                            action = SettingsAction::PreviewTheme(id.clone());
                                        }
                                    }
                                });
                        });

                        ui.add_space(6.0);
                        let langs = [("en", "English"), ("cs", "Čeština")];
                        let cur_l = langs
                            .iter()
                            .find(|(id, _)| *id == state.draft.language)
                            .map(|(_, n)| *n)
                            .unwrap_or("English");
                        setting_row(ui, pal, tr(lang, "lang_label"), |ui| {
                            egui::ComboBox::from_id_salt("settings_lang_combo")
                                .selected_text(cur_l)
                                .width(220.0)
                                .truncate()
                                .show_ui(ui, |ui| {
                                    for (id, name) in langs {
                                        if ui
                                            .selectable_value(
                                                &mut state.draft.language,
                                                id.to_string(),
                                                name,
                                            )
                                            .changed()
                                        {
                                            action = SettingsAction::PreviewLanguage(id.to_string());
                                        }
                                    }
                                });
                        });

                        ui.add_space(6.0);
                        setting_row(ui, pal, tr(lang, "bg_effects_label"), |ui| {
                            toggle_switch(ui, pal, &mut state.draft.background_effects);
                        });
                    });

                    ui.add_space(10.0);

                    // Wallhaven API Key
                    section_box(ui, pal, tr(lang, "api_group"), |ui| {
                        let row_w = ui.available_width();
                        ui.allocate_ui_with_layout(
                            Vec2::new(row_w, 30.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                            if secondary_button(
                                ui,
                                pal,
                                if state.show_api_key {
                                    tr(lang, "hide_btn")
                                } else {
                                    tr(lang, "show_btn")
                                },
                            )
                            .clicked()
                            {
                                state.show_api_key = !state.show_api_key;
                            }
                            let edit = egui::TextEdit::singleline(&mut state.draft.api_key)
                                .password(!state.show_api_key)
                                .desired_width(ui.available_width())
                                .hint_text(tr(lang, "api_placeholder"));
                            ui.add(edit);
                        });
                    });

                    ui.add_space(10.0);

                    // Download Folder
                    section_box(ui, pal, tr(lang, "dir_group"), |ui| {
                        let row_w = ui.available_width();
                        ui.allocate_ui_with_layout(
                            Vec2::new(row_w, 30.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                            if secondary_button(ui, pal, tr(lang, "browse_button")).clicked() {
                                action = SettingsAction::BrowseDownloadDir;
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut state.draft.default_download_dir)
                                    .desired_width(ui.available_width()),
                            );
                        });
                    });

                    ui.add_space(10.0);

                    // Desktop Wallpaper Settings
                    section_box(ui, pal, tr(lang, "wall_group"), |ui| {
                        setting_row(ui, pal, tr(lang, "auto_wall_checkbox"), |ui| {
                            toggle_switch(ui, pal, &mut state.draft.auto_set_wallpaper);
                        });

                        ui.add_space(6.0);
                        let cur_s = state
                            .setters
                            .iter()
                            .find(|s| s.id == state.draft.wallpaper_setter)
                            .map(|s| s.label.as_str())
                            .unwrap_or(&state.draft.wallpaper_setter)
                            .to_string();
                        setting_row(ui, pal, tr(lang, "wallpaper_setter_label"), |ui| {
                            if secondary_button(ui, pal, tr(lang, "test_setter_btn")).clicked() {
                                action = SettingsAction::TestSetter;
                            }
                            egui::ComboBox::from_id_salt("settings_setter_combo")
                                .selected_text(cur_s)
                                .width(185.0)
                                .truncate()
                                .show_ui(ui, |ui| {
                                    for s in &state.setters {
                                        let label = if s.available {
                                            format!("{}  ✓", s.label)
                                        } else {
                                            format!("{}  (not found)", s.label)
                                        };
                                        ui.selectable_value(
                                            &mut state.draft.wallpaper_setter,
                                            s.id.clone(),
                                            label,
                                        );
                                    }
                                });
                        });

                        ui.add_space(6.0);
                        let cur_m = state
                            .monitors
                            .iter()
                            .find(|m| m.id == state.draft.wallpaper_monitor)
                            .map(|m| m.label.as_str())
                            .unwrap_or(tr(lang, "monitor_all"))
                            .to_string();
                        setting_row(ui, pal, tr(lang, "detail_monitor_label"), |ui| {
                            egui::ComboBox::from_id_salt("settings_monitor_combo")
                                .selected_text(cur_m)
                                .width(220.0)
                                .truncate()
                                .show_ui(ui, |ui| {
                                    for m in &state.monitors {
                                        ui.selectable_value(
                                            &mut state.draft.wallpaper_monitor,
                                            m.id.clone(),
                                            &m.label,
                                        );
                                    }
                                });
                        });

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(tr(lang, "custom_cmd_label"))
                                .color(pal.text_muted)
                                .size(11.5),
                        );
                        ui.add_space(3.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut state.draft.custom_wallpaper_cmd)
                                .desired_width(f32::INFINITY)
                                .hint_text("e.g. swww img \"{file}\" -o {monitor}"),
                        );

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(tr(lang, "custom_video_cmd_label"))
                                .color(pal.text_muted)
                                .size(11.5),
                        );
                        ui.add_space(3.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut state.draft.custom_video_wallpaper_cmd)
                                .desired_width(f32::INFINITY)
                                .hint_text("e.g. mpvpaper -vs -o \"no-audio --loop\" '*' \"{file}\""),
                        );
                    });

                    ui.add_space(10.0);

                    // Disk Cache
                    section_box(ui, pal, tr(lang, "cache_group"), |ui| {
                        setting_row(
                            ui,
                            pal,
                            &format!("{}: {}", tr(lang, "cache_size_label"), format_bytes(state.cache_bytes)),
                            |ui| {
                                if danger_button(ui, pal, tr(lang, "cache_clear_button")).clicked() {
                                    action = SettingsAction::ClearCache;
                                }
                            },
                        );
                    });

                    ui.add_space(10.0);

                    // Updates
                    section_box(ui, pal, tr(lang, "update_section"), |ui| {
                        setting_row(ui, pal, tr(lang, "update_auto_check"), |ui| {
                            toggle_switch(ui, pal, &mut state.draft.check_updates_on_launch);
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if !state.update_installing
                                && secondary_button(ui, pal, tr(lang, "update_check_btn")).clicked()
                            {
                                action = SettingsAction::CheckUpdates;
                            }
                            if state.checking_updates {
                                ui.spinner();
                            } else if state.update_ready_restart {
                                ui.label(
                                    RichText::new(tr(lang, "update_ready_msg"))
                                        .color(pal.accent)
                                        .strong(),
                                );
                                if accent_button_sized(
                                    ui,
                                    pal,
                                    tr(lang, "update_restart_btn"),
                                    Vec2::new(150.0, 30.0),
                                )
                                .clicked()
                                {
                                    action = SettingsAction::RestartApp;
                                }
                            } else if state.update_installing {
                                ui.spinner();
                                let msg = state
                                    .update_progress
                                    .as_ref()
                                    .map(|(m, _)| m.as_str())
                                    .unwrap_or_else(|| tr(lang, "update_downloading"));
                                ui.label(RichText::new(msg).color(pal.text_primary));
                            } else if let Some(res) = &state.update_status {
                                match res {
                                    Ok(upd) if upd.has_update => {
                                        ui.label(
                                            RichText::new(format!(
                                                "{}: v{}",
                                                tr(lang, "new_release"),
                                                upd.latest
                                            ))
                                            .color(pal.accent),
                                        );
                                        if accent_button_sized(
                                            ui,
                                            pal,
                                            tr(lang, "update_now_btn"),
                                            Vec2::new(140.0, 28.0),
                                        )
                                        .clicked()
                                        {
                                            action = SettingsAction::InstallUpdate;
                                        }
                                        let mut open_resp =
                                            secondary_button(ui, pal, tr(lang, "open_release"));
                                        if !upd.notes.trim().is_empty() {
                                            open_resp = open_resp.on_hover_text(&upd.notes);
                                        }
                                        if open_resp.clicked() {
                                            action = SettingsAction::OpenUrl(upd.url.clone());
                                        }
                                    }
                                    Ok(upd) => {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} (v{})",
                                                tr(lang, "up_to_date"),
                                                upd.current
                                            ))
                                            .color(pal.text_muted),
                                        );
                                    }
                                    Err(err) => {
                                        ui.label(
                                            RichText::new(err)
                                                .color(Color32::from_rgb(248, 113, 113)),
                                        );
                                    }
                                }
                            }
                        });

                        if state.update_installing {
                            if let Some((_, Some(frac))) = &state.update_progress {
                                ui.add_space(6.0);
                                ui.add(
                                    egui::ProgressBar::new(frac.clamp(0.0, 1.0))
                                        .fill(pal.accent)
                                        .animate(true),
                                );
                            }
                        }

                        if let Some(err) = &state.update_install_error {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(err)
                                    .color(Color32::from_rgb(248, 113, 113))
                                    .size(11.5),
                            );
                        }
                    });
                });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if accent_button_sized(ui, pal, tr(lang, "btn_save"), Vec2::new(108.0, 34.0))
                        .clicked()
                    {
                        action = SettingsAction::Save;
                    }
                    if secondary_button_sized(
                        ui,
                        pal,
                        tr(lang, "btn_cancel"),
                        Vec2::new(96.0, 34.0),
                    )
                    .clicked()
                    {
                        action = SettingsAction::Cancel;
                    }
                });
            });
        });

    if matches!(action, SettingsAction::None) && modal_resp.should_close() {
        action = SettingsAction::Cancel;
    }

    action
}

fn setting_row(
    ui: &mut Ui,
    pal: &ThemePalette,
    label: &str,
    add_control: impl FnOnce(&mut Ui),
) {
    let row_w = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(row_w, 30.0),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            add_control(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(
                    egui::Label::new(RichText::new(label).color(pal.text_secondary).size(12.5))
                        .wrap(),
                );
            });
        },
    );
}

fn section_box(
    ui: &mut Ui,
    pal: &ThemePalette,
    title: &str,
    add_contents: impl FnOnce(&mut Ui),
) {
    egui::Frame::new()
        .fill(pal.bg_subsurface)
        .stroke(Stroke::new(1.0_f32, pal.border_subtle))
        .corner_radius(CornerRadius::same(pal.radius_card()))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            let inner_w = ui.available_width();
            ui.set_max_width(inner_w);
            ui.label(
                RichText::new(title)
                    .color(pal.accent)
                    .strong()
                    .size(13.0),
            );
            ui.add_space(8.0);
            add_contents(ui);
        });
}
