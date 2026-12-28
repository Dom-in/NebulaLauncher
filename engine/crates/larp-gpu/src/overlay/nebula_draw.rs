//! Nebula's own drawing pieces, shared by the F9 counter and the F10 panel:
//! the planet emblem, the orbit gauge, the word mark and the glass shell.

use super::canvas::{Canvas, FontStyle, Rect, TextAlign};
use super::theme::{GlassTheme, blend, rgba};

/// Nebula Engine's own version (the crates keep the one of their base).
pub(super) const VERSION: &str = "Beta 1.8";

/// The orbit gauge opens at the bottom: 270 degrees from lower left.
const SWEEP_FROM: f32 = 0.75 * std::f32::consts::PI;
const SWEEP: f32 = 1.5 * std::f32::consts::PI;

pub(super) fn faded([r, g, b, a]: [u8; 4], factor: f32) -> [u8; 4] {
    [r, g, b, (f32::from(a) * factor).round().clamp(0.0, 255.0) as u8]
}

/// The three colours of the orbit at `t` from 0 to 1.
pub(super) fn orbit_rgb(theme: &GlassTheme, t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        blend(theme.accent_primary, theme.accent_warm, t * 2.0)
    } else {
        blend(theme.accent_warm, theme.accent_cool, t * 2.0 - 1.0)
    }
}

/// A planet with its ring, drawn from its equations: no picture file.
pub(super) fn emblem(c: &mut Canvas, rect: Rect, theme: &GlassTheme) {
    const SAMPLES: i32 = 4;
    let (cx, cy, half) = (rect.x + rect.w * 0.5, rect.center_y(), rect.h * 0.5);
    if half < 1.0 {
        return;
    }
    let (sin, cos) = (-0.42f32).sin_cos();
    let light = blend(theme.accent_primary, [255, 255, 255], 0.45);
    let dark = blend(theme.accent_primary, theme.palette.bg, 0.55);
    let (x0, x1) = ((cx - half * 1.1).floor() as i32, (cx + half * 1.1).ceil() as i32);
    let (y0, y1) = ((cy - half).floor() as i32, (cy + half).ceil() as i32);
    for py in y0..=y1 {
        for px in x0..=x1 {
            if px < 0 || py < 0 || px >= c.width as i32 || py >= c.height as i32 {
                continue;
            }
            let (mut sum, mut hits) = ([0.0f32; 3], 0);
            for i in 0..SAMPLES * SAMPLES {
                let at = |k: i32| (k as f32 + 0.5) / SAMPLES as f32;
                let u = (px as f32 + at(i % SAMPLES) - cx) / half;
                let v = (py as f32 + at(i / SAMPLES) - cy) / half;
                let (rx, ry) = (u * cos - v * sin, u * sin + v * cos);
                let ring = ((rx / 1.0).powi(2) + (ry / 0.30).powi(2)).sqrt();
                let ball = (u * u + v * v).sqrt() / 0.60;
                let on_ring = (0.80..=1.0).contains(&ring) && (ry > 0.0 || ball > 1.0);
                let rgb = if on_ring {
                    orbit_rgb(theme, (rx + 1.0) * 0.5)
                } else if ball <= 1.0 && !((0.70..0.80).contains(&ring) && ry > 0.0) {
                    blend(light, dark, ((u + v) * 0.85 + 0.45).clamp(0.0, 1.0))
                } else {
                    continue;
                };
                for k in 0..3 {
                    sum[k] += f32::from(rgb[k]);
                }
                hits += 1;
            }
            if hits > 0 {
                let rgb = sum.map(|v| (v / hits as f32).round() as u8);
                c.blend_pixel(px as u32, py as u32, rgb, hits as f32 / (SAMPLES * SAMPLES) as f32);
            }
        }
    }
}

/// The emblem and the word NEBULA, centred on `cy`; returns the right edge.
pub(super) fn wordmark(c: &mut Canvas, x: f32, cy: f32, h: f32, theme: &GlassTheme) -> f32 {
    emblem(c, Rect::new(x, cy - h * 0.5, h, h), theme);
    let font = h * 0.56;
    let (_, th) = Canvas::measure_text(FontStyle::UiBold, font, "NEBULA");
    let tx = x + h * 1.28;
    tx + c.draw_text(tx, cy - th * 0.5, FontStyle::UiBold, font, rgba(theme.palette.fg, 255), TextAlign::Left, "NEBULA")
}

/// The orbit gauge: a quiet track, the lit part up to `fraction` and a small
/// moon where it ends.
pub(super) fn orbit(c: &mut Canvas, cx: f32, cy: f32, radius: f32, thick: f32, fraction: f32, theme: &GlassTheme) {
    let fraction = fraction.clamp(0.0, 1.0);
    let track = theme.meter_track;
    let reach = radius + thick;
    let (x0, x1) = ((cx - reach).floor().max(0.0) as u32, (cx + reach).ceil().max(0.0) as u32);
    let (y0, y1) = ((cy - reach).floor().max(0.0) as u32, (cy + reach).ceil().max(0.0) as u32);
    for py in y0..=y1.min(c.height.saturating_sub(1)) {
        for px in x0..=x1.min(c.width.saturating_sub(1)) {
            let (dx, dy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            let dist = dx.hypot(dy);
            let cover = (thick * 0.5 + 0.5 - (dist - radius).abs()).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let turn = (dy.atan2(dx) - SWEEP_FROM).rem_euclid(std::f32::consts::TAU) / SWEEP;
            if turn > 1.0 {
                continue;
            }
            if turn <= fraction && fraction > 0.0 {
                c.blend_pixel(px, py, orbit_rgb(theme, turn), cover);
            } else {
                c.blend_pixel(px, py, [track[0], track[1], track[2]], cover * f32::from(track[3]) / 255.0);
            }
        }
    }
    if fraction > 0.0 {
        let (sin, cos) = (SWEEP_FROM + SWEEP * fraction).sin_cos();
        let (mx, my) = (cx + cos * radius, cy + sin * radius);
        c.fill_circle(mx, my, thick * 1.05, rgba(theme.palette.bg, 255));
        c.fill_circle(mx, my, thick * 0.72, rgba([255, 255, 255], 255));
    }
}

/// Where a frame rate stands on the gauge: 120 at the end, or 240 for a
/// faster picture.
pub(super) fn rate_fraction(fps: f32) -> f32 {
    if fps <= 120.0 { fps / 120.0 } else { fps / 240.0 }
}

/// The frame rate inside its orbit, the largest size that fits.
#[allow(clippy::too_many_arguments)]
pub(super) fn rate_gauge(c: &mut Canvas, cx: f32, cy: f32, radius: f32, thick: f32, fps: Option<f32>, theme: &GlassTheme) {
    let p = &theme.palette;
    orbit(c, cx, cy, radius, thick, fps.map_or(0.0, rate_fraction), theme);
    let text = fps.map_or_else(|| "--".to_owned(), |v| format!("{v:.0}"));
    let room = (radius - thick) * 1.52;
    let mut font = radius * 0.74;
    while font > 7.0 && Canvas::measure_text(FontStyle::Numeric, font, &text).0 > room {
        font -= 0.5;
    }
    let (_, h) = Canvas::measure_text(FontStyle::Numeric, font, &text);
    let rgb = if fps.is_some() { p.fg } else { p.fg_muted };
    c.draw_text(cx, cy - h * 0.56, FontStyle::Numeric, font, rgba(rgb, 255), TextAlign::Center, &text);
    let unit = radius * 0.23;
    let (_, uh) = Canvas::measure_text(FontStyle::UiBold, unit, "FPS");
    c.draw_text(cx, cy + radius * 0.80 - uh * 0.5, FontStyle::UiBold, unit, rgba(theme.accent_primary, 255), TextAlign::Center, "FPS");
}

/// The glass every Nebula panel stands on: a soft shadow, night violet, a
/// glow in the top right corner and a thin lit rim.
pub(super) fn paint_shell(canvas: &mut Canvas, shell: Rect, s: f32, theme: &GlassTheme, opacity: f32) {
    let radius = 14.0 * s;
    canvas.drop_shadow_rounded_rect(shell, radius, 8.0 * s, 2.0 * s, theme.shadow_rgb, 0.36 * (opacity / 0.8).min(1.0));
    canvas.fill_rounded_rect_grad_v(shell, radius, faded(theme.shell_top, opacity), faded(theme.shell_bottom, opacity));
    canvas.fill_radial_glow(
        shell.right() - 30.0 * s,
        shell.y,
        (shell.w * 0.6).min(420.0 * s),
        (shell.h * 0.5).min(260.0 * s),
        faded(theme.glow_tl, 1.0),
        shell,
        radius,
    );
    canvas.stroke_rounded_rect(shell, radius, 1.0, faded(theme.border_outer, 0.7));
}
