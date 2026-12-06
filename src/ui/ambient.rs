use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};
use rand::Rng;

use crate::theme::{with_alpha, ThemePalette};

#[derive(Debug, Clone)]
struct LightMote {
    x_norm: f32,
    y_norm: f32,
    speed_y: f32,
    sway_freq: f32,
    sway_amp: f32,
    radius: f32,
    base_alpha: f32,
    phase: f32,
    color_kind: u8,
}

pub struct AmbientCanvas {
    motes: Vec<LightMote>,
    last_time: f64,
    cursor_pos: Option<Pos2>,
}

impl Default for AmbientCanvas {
    fn default() -> Self {
        Self::new()
    }
}

impl AmbientCanvas {
    pub fn new() -> Self {
        let mut rng = rand::thread_rng();
        let motes = (0..40)
            .map(|i| LightMote {
                x_norm: rng.gen_range(0.02..0.98),
                y_norm: rng.gen_range(0.02..0.98),
                speed_y: rng.gen_range(0.022..0.065),
                sway_freq: rng.gen_range(0.7..2.1),
                sway_amp: rng.gen_range(0.008..0.024),
                radius: rng.gen_range(1.3..3.6),
                base_alpha: rng.gen_range(32.0..88.0),
                phase: rng.gen_range(0.0..std::f32::consts::TAU),
                color_kind: (i % 3) as u8,
            })
            .collect();
        Self {
            motes,
            last_time: 0.0,
            cursor_pos: None,
        }
    }

    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        painter: &Painter,
        rect: Rect,
        pal: &ThemePalette,
        enabled: bool,
    ) {
        painter.rect_filled(rect, 0.0, pal.bg_base);

        if !enabled || rect.width() < 40.0 || rect.height() < 40.0 {
            return;
        }

        let time = ctx.input(|i| i.time);
        let dt = if self.last_time > 0.0 {
            ((time - self.last_time) as f32).clamp(0.001, 0.1)
        } else {
            0.016
        };
        self.last_time = time;
        let t = time as f32;

        // Layer 1: Overhead atmospheric gradient + 3 smooth orbiting aurora orbs
        let top_band = Rect::from_min_max(
            rect.min,
            Pos2::new(rect.right(), rect.top() + (rect.height() * 0.38).min(260.0)),
        );
        let top_alpha = if pal.is_light {
            14
        } else if pal.is_oled {
            18
        } else {
            32
        };
        let mut mesh = egui::Mesh::default();
        let top_col = with_alpha(pal.accent_grad_start, top_alpha);
        let bot_col = with_alpha(pal.accent_grad_start, 0);
        mesh.colored_vertex(top_band.left_top(), top_col);
        mesh.colored_vertex(top_band.right_top(), top_col);
        mesh.colored_vertex(top_band.right_bottom(), bot_col);
        mesh.colored_vertex(top_band.left_bottom(), bot_col);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(mesh);

        let max_dim = rect.width().max(rect.height()).max(540.0);
        let orb_scale = if pal.is_light || pal.is_oled { 0.56 } else { 1.0 };

        let orb1_pos = Pos2::new(
            rect.left() + rect.width() * (0.26 + 0.18 * (t * 0.23).sin()),
            rect.top() + rect.height() * (0.28 + 0.14 * (t * 0.17).cos()),
        );
        let orb1_a = ((23.0 + 5.0 * (t * 0.65).sin()) * orb_scale) as u8;
        paint_radial_glow(
            painter,
            orb1_pos,
            max_dim * 0.42,
            max_dim * 0.42,
            pal.accent,
            orb1_a,
        );

        let orb2_pos = Pos2::new(
            rect.left() + rect.width() * (0.76 + 0.16 * (t * 0.19).cos()),
            rect.top() + rect.height() * (0.54 + 0.18 * (t * 0.26).sin()),
        );
        let orb2_a = ((19.0 + 5.0 * (t * 0.55 + 1.2).cos()) * orb_scale) as u8;
        paint_radial_glow(
            painter,
            orb2_pos,
            max_dim * 0.38,
            max_dim * 0.38,
            pal.accent_grad_end,
            orb2_a,
        );

        let orb3_pos = Pos2::new(
            rect.left() + rect.width() * (0.48 + 0.22 * (t * 0.15 + 1.8).sin()),
            rect.top() + rect.height() * (0.82 + 0.11 * (t * 0.21).cos()),
        );
        let orb3_a = ((16.0 + 4.0 * (t * 0.5 + 2.4).sin()) * orb_scale) as u8;
        paint_radial_glow(
            painter,
            orb3_pos,
            max_dim * 0.36,
            max_dim * 0.36,
            pal.accent_hover,
            orb3_a,
        );

        // Layer 2: Theme-adaptive signature effect
        if pal.is_terminal {
            // Subtle animated cyber grid + traveling intersection pulse
            let step = 64.0_f32;
            let grid_stroke = Stroke::new(1.0_f32, with_alpha(pal.accent, 7));
            let mut gx = rect.left() + step * 0.5;
            while gx < rect.right() {
                painter.line_segment(
                    [Pos2::new(gx, rect.top()), Pos2::new(gx, rect.bottom())],
                    grid_stroke,
                );
                gx += step;
            }
            let mut gy = rect.top() + step * 0.5;
            while gy < rect.bottom() {
                painter.line_segment(
                    [Pos2::new(rect.left(), gy), Pos2::new(rect.right(), gy)],
                    grid_stroke,
                );
                let mut ix = rect.left() + step * 0.5;
                while ix < rect.right() {
                    let wave = 0.5 + 0.5 * ((ix + gy) * 0.008 - t * 1.4).sin();
                    let dot_a = (4.0 + wave.powf(3.0) * 22.0) as u8;
                    painter.circle_filled(Pos2::new(ix, gy), 1.6, with_alpha(pal.accent, dot_a));
                    ix += step;
                }
                gy += step;
            }

            // Rolling CRT phosphor scan band
            let band_h = 100.0_f32;
            let band_y = rect.top() - band_h + ((t * 58.0) % (rect.height() + band_h * 2.0));
            let band_mid = band_y + band_h * 0.82;
            let band_bot = band_y + band_h;
            let mut band_mesh = egui::Mesh::default();
            let c0 = with_alpha(pal.accent, 0);
            let c_mid = with_alpha(pal.accent, 18);
            band_mesh.colored_vertex(Pos2::new(rect.left(), band_y), c0);
            band_mesh.colored_vertex(Pos2::new(rect.right(), band_y), c0);
            band_mesh.colored_vertex(Pos2::new(rect.right(), band_mid), c_mid);
            band_mesh.colored_vertex(Pos2::new(rect.left(), band_mid), c_mid);
            band_mesh.colored_vertex(Pos2::new(rect.right(), band_bot), c0);
            band_mesh.colored_vertex(Pos2::new(rect.left(), band_bot), c0);
            band_mesh.add_triangle(0, 1, 2);
            band_mesh.add_triangle(0, 2, 3);
            band_mesh.add_triangle(3, 2, 4);
            band_mesh.add_triangle(3, 4, 5);
            painter.add(band_mesh);

            painter.line_segment(
                [Pos2::new(rect.left(), band_mid), Pos2::new(rect.right(), band_mid)],
                Stroke::new(1.0_f32, with_alpha(pal.accent, 34)),
            );
        } else {
            // Swaying diagonal Komorebi sunlight shafts
            let beam_defs = [
                (0.16_f32, 0.14_f32, 0.0_f32, pal.accent, 18.0_f32),
                (0.46_f32, 0.18_f32, 1.7_f32, pal.accent_grad_end, 16.0_f32),
                (0.74_f32, 0.13_f32, 3.1_f32, pal.accent_hover, 14.0_f32),
            ];
            for (x_frac, width_frac, phase, col, base_a) in beam_defs {
                let sway = (t * 0.28 + phase).sin() * 0.035;
                let top_cx = rect.left() + rect.width() * (x_frac + sway);
                let half_w = (rect.width() * width_frac).max(90.0) * 0.5;
                let alpha = (base_a * if pal.is_light { 0.55 } else { 1.0 }) as u8;
                paint_sunbeam(painter, rect, top_cx, half_w, col, alpha);
            }
        }

        // Layer 3: Interactive smoothed cursor spotlight
        if let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) {
            if rect.contains(ptr) {
                let smoothed = match self.cursor_pos {
                    Some(prev) => prev.lerp(ptr, (dt * 10.0).clamp(0.05, 1.0)),
                    None => ptr,
                };
                self.cursor_pos = Some(smoothed);
            }
        }
        if let Some(pos) = self.cursor_pos {
            paint_radial_glow(
                painter,
                pos,
                240.0,
                240.0,
                pal.accent,
                if pal.is_light { 10 } else { 18 },
            );
        }

        // Layer 4: 40 living multi-depth particles + constellation threads
        let mut screen_pts: Vec<(Pos2, f32, u8)> = Vec::with_capacity(self.motes.len());
        let alpha_scale = if pal.is_light { 0.55 } else { 1.0 };

        for (idx, m) in self.motes.iter_mut().enumerate() {
            m.y_norm -= m.speed_y * dt;
            m.x_norm += (t * m.sway_freq + m.phase).sin() * m.sway_amp * dt;

            if m.y_norm < -0.02 {
                m.y_norm = 1.02;
            }
            if m.x_norm < -0.02 {
                m.x_norm = 1.02;
            } else if m.x_norm > 1.02 {
                m.x_norm = -0.02;
            }

            let twinkle = 0.62 + 0.38 * (t * 1.45 + m.phase).sin();
            let alpha = (m.base_alpha * twinkle * alpha_scale).clamp(10.0, 96.0) as u8;
            let base_col = match m.color_kind {
                1 => pal.accent_grad_end,
                2 => pal.accent_hover,
                _ => pal.accent,
            };
            let pos = Pos2::new(
                rect.left() + m.x_norm * rect.width(),
                rect.top() + m.y_norm * rect.height(),
            );
            screen_pts.push((pos, m.radius, alpha));

            if pal.is_terminal && idx % 2 == 0 {
                let sz = m.radius * 2.0;
                painter.rect_filled(
                    Rect::from_center_size(pos, Vec2::splat(sz * 2.0)),
                    CornerRadius::same(1),
                    with_alpha(base_col, alpha / 5),
                );
                painter.rect_filled(
                    Rect::from_center_size(pos, Vec2::splat(sz)),
                    CornerRadius::same(1),
                    with_alpha(base_col, alpha),
                );
            } else {
                painter.circle_filled(pos, m.radius * 2.6, with_alpha(base_col, alpha / 5));
                painter.circle_filled(pos, m.radius * 1.5, with_alpha(base_col, alpha / 2));
                painter.circle_filled(pos, m.radius, with_alpha(base_col, alpha));
            }
        }

        // Subtle constellation threads between nearby larger foreground motes
        let max_dist = 110.0_f32;
        let max_dist_sq = max_dist * max_dist;
        for i in 0..screen_pts.len().min(18) {
            let (p1, r1, _) = screen_pts[i];
            if r1 < 2.2 {
                continue;
            }
            for &(p2, r2, _) in screen_pts.iter().take(18).skip(i + 1) {
                if r2 < 2.2 {
                    continue;
                }
                let d_sq = p1.distance_sq(p2);
                if d_sq < max_dist_sq {
                    let dist = d_sq.sqrt();
                    let line_a = ((1.0 - dist / max_dist) * 24.0 * alpha_scale) as u8;
                    if line_a > 1 {
                        painter.line_segment(
                            [p1, p2],
                            Stroke::new(1.0_f32, with_alpha(pal.accent, line_a)),
                        );
                    }
                }
            }
        }

        if ctx.input(|i| i.focused) {
            ctx.request_repaint_after(std::time::Duration::from_millis(25));
        }
    }
}

pub(crate) fn paint_radial_glow(
    painter: &Painter,
    center: Pos2,
    rx: f32,
    ry: f32,
    color: Color32,
    center_alpha: u8,
) {
    if center_alpha == 0 || rx <= 0.0 || ry <= 0.0 {
        return;
    }
    const SEGMENTS: usize = 28;
    let mut mesh = egui::Mesh::default();
    let c_center = with_alpha(color, center_alpha);
    let c_mid = with_alpha(color, (center_alpha as f32 * 0.42) as u8);
    let c_outer = with_alpha(color, 0);

    mesh.colored_vertex(center, c_center); // idx 0
    for i in 0..SEGMENTS {
        let ang = (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU;
        let (sin_a, cos_a) = ang.sin_cos();
        mesh.colored_vertex(
            Pos2::new(center.x + cos_a * rx * 0.45, center.y + sin_a * ry * 0.45),
            c_mid,
        );
        mesh.colored_vertex(
            Pos2::new(center.x + cos_a * rx, center.y + sin_a * ry),
            c_outer,
        );
    }

    for i in 0..SEGMENTS {
        let next = (i + 1) % SEGMENTS;
        let m1 = 1 + (i as u32) * 2;
        let o1 = m1 + 1;
        let m2 = 1 + (next as u32) * 2;
        let o2 = m2 + 1;

        mesh.add_triangle(0, m1, m2);
        mesh.add_triangle(m1, o1, o2);
        mesh.add_triangle(m1, o2, m2);
    }
    painter.add(mesh);
}

fn paint_sunbeam(
    painter: &Painter,
    rect: Rect,
    top_cx: f32,
    half_w: f32,
    color: Color32,
    top_alpha: u8,
) {
    if top_alpha == 0 {
        return;
    }
    let y0 = rect.top();
    let y1 = rect.top() + rect.height() * 0.78;
    let skew = rect.height() * 0.36;
    let bot_cx = top_cx + skew;
    let bot_half = half_w * 1.35;

    let c_top_mid = with_alpha(color, top_alpha);
    let c_zero = with_alpha(color, 0);

    let mut mesh = egui::Mesh::default();
    // Top row: left edge (0), center spine (1), right edge (2)
    mesh.colored_vertex(Pos2::new(top_cx - half_w, y0), c_zero);
    mesh.colored_vertex(Pos2::new(top_cx, y0), c_top_mid);
    mesh.colored_vertex(Pos2::new(top_cx + half_w, y0), c_zero);
    // Bottom row: left edge (3), center spine (4), right edge (5)
    mesh.colored_vertex(Pos2::new(bot_cx - bot_half, y1), c_zero);
    mesh.colored_vertex(Pos2::new(bot_cx, y1), c_zero);
    mesh.colored_vertex(Pos2::new(bot_cx + bot_half, y1), c_zero);

    // Left half quad
    mesh.add_triangle(0, 1, 4);
    mesh.add_triangle(0, 4, 3);
    // Right half quad
    mesh.add_triangle(1, 2, 5);
    mesh.add_triangle(1, 5, 4);
    painter.add(mesh);
}
