pub mod ambient;
pub mod detail_modal;
pub mod filters;
pub mod grid;
pub mod pagination;
pub mod pfp_modal;
pub mod settings_modal;
pub mod sidebar;
pub mod toast;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, TextureHandle, Ui, Vec2,
};

use crate::theme::{with_alpha, ThemePalette};

/// Compute UV coordinates for cover-crop rendering without distortion.
pub fn compute_cover_uv(tex_size: Vec2, target_size: Vec2) -> Rect {
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 || target_size.x <= 0.0 || target_size.y <= 0.0 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    let tex_aspect = tex_size.x / tex_size.y;
    let dst_aspect = target_size.x / target_size.y;

    if tex_aspect > dst_aspect {
        // Source is wider than destination -> crop left/right
        let visible_w = dst_aspect / tex_aspect;
        let pad = (1.0 - visible_w) * 0.5;
        Rect::from_min_max(Pos2::new(pad, 0.0), Pos2::new(1.0 - pad, 1.0))
    } else {
        // Source is taller than destination -> crop top/bottom
        let visible_h = tex_aspect / dst_aspect;
        let pad = (1.0 - visible_h) * 0.5;
        Rect::from_min_max(Pos2::new(0.0, pad), Pos2::new(1.0, 1.0 - pad))
    }
}

/// Compute aspect-preserving fit size inside available bounds.
pub fn compute_contain_size(tex_size: Vec2, avail: Vec2, zoom: f32) -> Vec2 {
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 || avail.x <= 0.0 || avail.y <= 0.0 {
        return avail * zoom;
    }
    let scale = (avail.x / tex_size.x).min(avail.y / tex_size.y).max(0.05);
    Vec2::new(tex_size.x * scale * zoom, tex_size.y * scale * zoom)
}

/// Select the current GIF frame and schedule a repaint matching its frame delay.
pub fn select_gif_frame<'a>(
    ctx: &egui::Context,
    frames: &'a [(TextureHandle, f32)],
) -> Option<&'a TextureHandle> {
    if frames.is_empty() {
        return None;
    }
    if frames.len() == 1 {
        return Some(&frames[0].0);
    }
    let total_dur: f32 = frames.iter().map(|(_, d)| (*d).max(0.02)).sum();
    if total_dur <= 0.0 {
        return Some(&frames[0].0);
    }
    let now = (ctx.input(|i| i.time) as f32) % total_dur;
    let mut acc = 0.0;
    for (tex, delay) in frames {
        let d = (*delay).max(0.02);
        acc += d;
        if now <= acc {
            if ctx.input(|i| i.focused) {
                ctx.request_repaint_after(std::time::Duration::from_secs_f32((acc - now).max(0.02)));
            }
            return Some(tex);
        }
    }
    Some(&frames[0].0)
}

fn draw_custom_button(
    ui: &mut Ui,
    text: &str,
    font_size: f32,
    min_size: Vec2,
    h_pad: f32,
    radius: u8,
    fill_idle: Color32,
    fill_hover: Color32,
    stroke_idle: Color32,
    stroke_hover: Color32,
    fg_idle: Color32,
    fg_hover: Color32,
    top_highlight: Option<Color32>,
) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(font_size), fg_idle);
    let desired = Vec2::new(
        (galley.size().x + h_pad * 2.0).max(min_size.x),
        min_size.y.max(24.0),
    );
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if ui.is_rect_visible(rect) {
        let enabled = ui.is_enabled();
        let hovered = enabled && resp.hovered();
        let down = enabled && resp.is_pointer_button_down_on();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let t = ui.ctx().animate_bool_responsive(resp.id, hovered);
        let mut fill = fill_idle.lerp_to_gamma(fill_hover, t);
        let stroke_col = stroke_idle.lerp_to_gamma(stroke_hover, t);
        let fg = fg_idle.lerp_to_gamma(fg_hover, t);
        if down {
            fill = fill.lerp_to_gamma(Color32::BLACK, 0.14);
        }
        if !enabled {
            fill = with_alpha(fill, (fill.a() as f32 * 0.45) as u8);
        }

        let cr = CornerRadius::same(radius);
        let p = ui.painter();
        p.rect_filled(rect, cr, fill);
        p.rect_stroke(
            rect,
            cr,
            Stroke::new(
                1.0_f32,
                if enabled {
                    stroke_col
                } else {
                    with_alpha(stroke_col, (stroke_col.a() as f32 * 0.45) as u8)
                },
            ),
            StrokeKind::Inside,
        );
        if let Some(hl) = top_highlight {
            if enabled {
                p.line_segment(
                    [
                        Pos2::new(rect.left() + radius as f32 * 0.5 + 2.0, rect.top() + 1.0),
                        Pos2::new(rect.right() - radius as f32 * 0.5 - 2.0, rect.top() + 1.0),
                    ],
                    Stroke::new(1.0_f32, hl),
                );
            }
        }

        let text_col = if enabled {
            fg
        } else {
            with_alpha(fg, 120)
        };
        let galley = p.layout_no_wrap(text.to_string(), FontId::proportional(font_size), text_col);
        p.galley(rect.center() - galley.size() * 0.5, galley, text_col);
    }
    resp
}

pub fn accent_button_sized(ui: &mut Ui, pal: &ThemePalette, text: &str, min_size: Vec2) -> Response {
    draw_custom_button(
        ui,
        text,
        12.5,
        min_size,
        14.0,
        pal.radius_btn(),
        pal.accent,
        pal.accent_hover,
        pal.accent,
        pal.accent_hover,
        pal.accent_text,
        pal.accent_text,
        Some(with_alpha(Color32::WHITE, 45)),
    )
}

pub fn secondary_button(ui: &mut Ui, pal: &ThemePalette, text: &str) -> Response {
    secondary_button_sized(ui, pal, text, Vec2::new(0.0, 30.0))
}

pub fn secondary_button_sized(
    ui: &mut Ui,
    pal: &ThemePalette,
    text: &str,
    min_size: Vec2,
) -> Response {
    draw_custom_button(
        ui,
        text,
        12.0,
        min_size,
        12.0,
        pal.radius_btn(),
        pal.bg_input,
        pal.bg_input_hover,
        pal.border_subtle,
        pal.border_hover,
        pal.text_primary,
        pal.text_primary,
        None,
    )
}

pub fn danger_button(ui: &mut Ui, pal: &ThemePalette, text: &str) -> Response {
    danger_button_sized(ui, pal, text, Vec2::new(0.0, 30.0))
}

pub fn danger_button_sized(
    ui: &mut Ui,
    pal: &ThemePalette,
    text: &str,
    min_size: Vec2,
) -> Response {
    let tint_fill = Color32::from_rgba_unmultiplied(239, 68, 68, 30);
    let solid_hover = Color32::from_rgb(220, 38, 38);
    let tint_border = Color32::from_rgba_unmultiplied(239, 68, 68, 130);
    let tint_fg = Color32::from_rgb(252, 129, 129);
    draw_custom_button(
        ui,
        text,
        12.0,
        min_size,
        12.0,
        pal.radius_btn(),
        tint_fill,
        solid_hover,
        tint_border,
        solid_hover,
        tint_fg,
        Color32::WHITE,
        None,
    )
}

pub fn icon_button(ui: &mut Ui, pal: &ThemePalette, glyph: &str, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if ui.is_rect_visible(rect) {
        let enabled = ui.is_enabled();
        let hovered = enabled && resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let t = ui.ctx().animate_bool_responsive(resp.id, hovered);
        let mut fill = with_alpha(pal.bg_input, 190).lerp_to_gamma(pal.bg_input_hover, t);
        let stroke = pal.border_subtle.lerp_to_gamma(pal.border_hover, t);
        let mut fg = pal.text_secondary.lerp_to_gamma(pal.text_primary, t);
        if enabled && resp.is_pointer_button_down_on() {
            fill = fill.lerp_to_gamma(Color32::BLACK, 0.14);
        }
        if !enabled {
            fill = with_alpha(fill, 80);
            fg = with_alpha(fg, 90);
        }
        let cr = CornerRadius::same(pal.radius_btn());
        let p = ui.painter();
        p.rect_filled(rect, cr, fill);
        p.rect_stroke(rect, cr, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional((size * 0.44).clamp(11.0, 15.0)),
            fg,
        );
    }
    resp
}

pub fn toggle_pill(ui: &mut Ui, pal: &ThemePalette, text: &str, active: bool) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(12.0), Color32::WHITE);
    let desired = Vec2::new(galley.size().x + 24.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let hov_t = ui.ctx().animate_bool_responsive(resp.id.with("hov"), hovered);
        let act_t = ui.ctx().animate_bool_responsive(resp.id.with("act"), active);

        let inactive_fill = with_alpha(pal.bg_input, 175).lerp_to_gamma(pal.bg_input_hover, hov_t);
        let active_fill = with_alpha(pal.accent, 42).lerp_to_gamma(with_alpha(pal.accent, 64), hov_t);
        let fill = inactive_fill.lerp_to_gamma(active_fill, act_t);

        let inactive_stroke = pal.border_subtle.lerp_to_gamma(pal.border_hover, hov_t);
        let stroke_col = inactive_stroke.lerp_to_gamma(pal.accent, act_t);
        let stroke_w = 1.0 + 0.2 * act_t;

        let inactive_fg = pal.text_secondary.lerp_to_gamma(pal.text_primary, hov_t);
        let fg = inactive_fg.lerp_to_gamma(pal.text_primary, act_t);

        let cr = CornerRadius::same(pal.radius_pill());
        let p = ui.painter();
        p.rect_filled(rect, cr, fill);
        p.rect_stroke(rect, cr, Stroke::new(stroke_w, stroke_col), StrokeKind::Inside);

        let galley = p.layout_no_wrap(text.to_string(), FontId::proportional(12.0), fg);
        p.galley(rect.center() - galley.size() * 0.5, galley, fg);
    }
    resp
}

pub fn toggle_switch(ui: &mut Ui, pal: &ThemePalette, on: &mut bool) -> Response {
    let desired = Vec2::new(38.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let on_t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let hov_t = ui.ctx().animate_bool_responsive(resp.id.with("hov"), resp.hovered());

        let track_off = pal.bg_input.lerp_to_gamma(pal.bg_input_hover, hov_t);
        let track_on = pal.accent.lerp_to_gamma(pal.accent_hover, hov_t * 0.5);
        let track_col = track_off.lerp_to_gamma(track_on, on_t);
        let border_col = pal.border.lerp_to_gamma(pal.accent, on_t);

        let cr = CornerRadius::same(if pal.is_terminal { 4 } else { 10 });
        let p = ui.painter();
        p.rect_filled(rect, cr, track_col);
        p.rect_stroke(rect, cr, Stroke::new(1.0_f32, border_col), StrokeKind::Inside);

        let thumb_r = 7.0;
        let x_off = rect.left() + 10.0;
        let x_on = rect.right() - 10.0;
        let thumb_x = x_off + (x_on - x_off) * on_t;
        let thumb_col = pal.text_secondary.lerp_to_gamma(pal.accent_text, on_t);
        p.circle_filled(Pos2::new(thumb_x, rect.center().y), thumb_r, thumb_col);
    }
    resp
}

pub fn draw_badge(
    painter: &egui::Painter,
    anchor_tl: Pos2,
    text: &str,
    bg: Color32,
    fg: Color32,
    border: Option<Color32>,
    radius: u8,
) -> Rect {
    let font = FontId::proportional(10.5);
    let galley = painter.layout_no_wrap(text.to_string(), font, fg);
    let size = galley.size() + Vec2::new(10.0, 4.0);
    let rect = Rect::from_min_size(anchor_tl, size);
    painter.rect_filled(rect, CornerRadius::same(radius), bg);
    if let Some(bcol) = border {
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius),
            Stroke::new(1.0_f32, bcol),
            StrokeKind::Inside,
        );
    }
    painter.galley(
        Pos2::new(rect.left() + 5.0, rect.top() + 2.0),
        galley,
        fg,
    );
    rect
}
