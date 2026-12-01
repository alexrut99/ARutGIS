//! The north arrow.

use super::*;

/// A north arrow in its style, with its letter (`N`) above it, pointing north on a map turned to
/// `bearing` (degrees clockwise from north): turned about the middle of `r`, the letter kept
/// upright.
pub(super) fn north_arrow(pm: &mut Canvas, r: Rect, a: &Arrow, ppp: f64, bearing: f64) {
    let (style, fill, outline) = (a.style, a.fill, a.outline);
    let white = Rgba::rgb(0xFF, 0xFF, 0xFF);
    let sw = 0.8 * ppp as f32;
    let (cx, top) = (r.x() + r.width() / 2.0, r.y());
    let label = a.label.trim();
    // The letter's height: its size when set, else a quarter of the element (14 points at most).
    let px = if a.text.size > 0.0 { (a.text.size * 1.33 * ppp) as f32 } else { (r.height() * 0.25).min(14.0 * ppp as f32) * 1.1 };
    let label_h = if label.is_empty() { 0.0 } else { (px / 1.1).min(r.height() * 0.6) };
    let (tip, base) = (top + label_h + if label.is_empty() { 1.0 } else { 2.0 }, r.y() + r.height() - 1.0);
    // North lies `bearing` anticlockwise of the page's up.
    let (sin, cos) = if bearing.is_finite() { (-bearing.to_radians()).sin_cos() } else { (0.0, 1.0) };
    let (sin, cos) = (sin as f32, cos as f32);
    let (mx, my) = (cx, r.y() + r.height() / 2.0);
    let turn = |(x, y): (f32, f32)| {
        let (dx, dy) = (x - mx, y - my);
        (mx + dx * cos - dy * sin, my + dx * sin + dy * cos)
    };
    let shape = |pm: &mut Canvas, pts: &[(f32, f32)], fill: Rgba, outline: Rgba, sw: f32| {
        let pts: Vec<(f32, f32)> = pts.iter().map(|p| turn(*p)).collect();
        shape(pm, &pts, fill, outline, sw)
    };
    let lines = |pm: &mut Canvas, pts: &[(f32, f32)], w: f32| {
        let pts: Vec<(f32, f32)> = pts.iter().map(|p| turn(*p)).collect();
        polyline(pm, &pts, fill, w, false)
    };
    let (h, cy) = (base - tip, (tip + base) / 2.0);
    let rad = (r.width() / 2.0 - sw).min(h / 2.0).max(1.0);
    // A split arrowhead from `tip` to `base`, `s` either side.
    let split = |pm: &mut Canvas, tip: f32, base: f32, s: f32| {
        let mid = tip + (base - tip) * 0.68;
        shape(pm, &[(cx, tip), (cx - s, base), (cx, mid)], fill, fill, sw);
        shape(pm, &[(cx, tip), (cx + s, base), (cx, mid)], white, outline, sw);
    };
    // An arm from the centre, split down its length: one half filled, one light.
    let arm = |pm: &mut Canvas, angle: f32, len: f32, half: f32| {
        let (dx, dy) = (angle.sin(), -angle.cos());
        let end = (cx + dx * len, cy + dy * len);
        let (lx, ly) = (cx + dy * half, cy - dx * half);
        let (rx, ry) = (cx - dy * half, cy + dx * half);
        shape(pm, &[(cx, cy), end, (lx, ly)], fill, outline, sw);
        shape(pm, &[(cx, cy), end, (rx, ry)], white, outline, sw);
    };
    let quarter = std::f32::consts::FRAC_PI_2;
    match style {
        ArrowStyle::Classic => split(pm, tip, base, (r.width() * 0.5).min(r.height() * 0.32)),
        ArrowStyle::Triangle => {
            let s = (r.width() * 0.4).min(r.height() * 0.25);
            shape(pm, &[(cx, tip), (cx + s, base), (cx - s, base)], fill, outline, sw);
        }
        ArrowStyle::Compass | ArrowStyle::Star | ArrowStyle::Rose => {
            if style == ArrowStyle::Rose {
                ring(pm, turn((cx, cy)), rad * 0.72, outline, sw * 1.4);
            }
            if style != ArrowStyle::Compass {
                for k in 0..4 {
                    arm(pm, std::f32::consts::FRAC_PI_4 + k as f32 * quarter, rad * 0.6, rad * 0.14);
                }
            }
            for k in 0..4 {
                arm(pm, k as f32 * quarter, rad, rad * 0.2);
            }
        }
        ArrowStyle::Needle => {
            let s = (r.width() * 0.22).min(h * 0.14);
            shape(pm, &[(cx, tip), (cx + s, cy), (cx - s, cy)], fill, outline, sw);
            shape(pm, &[(cx, base), (cx - s, cy), (cx + s, cy)], white, outline, sw);
        }
        ArrowStyle::Circle => {
            ring(pm, turn((cx, cy)), rad, outline, sw * 1.5);
            split(pm, cy - rad * 0.82, cy + rad * 0.62, rad * 0.45);
        }
        ArrowStyle::Simple => {
            let s = (r.width() * 0.35).min(h * 0.22);
            let w = (r.width() * 0.06).max(1.5 * ppp as f32);
            lines(pm, &[(cx, base), (cx, tip)], w);
            lines(pm, &[(cx - s, tip + s * 1.2), (cx, tip), (cx + s, tip + s * 1.2)], w);
        }
        ArrowStyle::Chevron => {
            let s = (r.width() * 0.45).min(h * 0.4);
            shape(pm, &[(cx, tip), (cx + s, base), (cx, base - h * 0.3), (cx - s, base)], fill, outline, sw);
        }
        ArrowStyle::Block => {
            let (s, hh) = ((r.width() * 0.45).min(h * 0.35), h * 0.45);
            let sh = s * 0.42;
            let pts = [
                (cx, tip),
                (cx + s, tip + hh),
                (cx + sh, tip + hh),
                (cx + sh, base),
                (cx - sh, base),
                (cx - sh, tip + hh),
                (cx - s, tip + hh),
            ];
            shape(pm, &pts, fill, outline, sw);
        }
    }
    if !label.is_empty() {
        let (nx, ny) = turn((cx, top + label_h / 2.0));
        label_at(pm, label, nx, ny, px, a.text.color.unwrap_or(outline), label_face(a.text), true);
    }
}

/// A picture of a north arrow style for a gallery: `w` × `h` pixels, dark on clear.
pub fn north_arrow_swatch(style: ArrowStyle, w: u32, h: u32) -> Option<Pixmap> {
    let mut pm = Canvas::new(w, h)?;
    let r = Rect::from_xywh(2.0, 2.0, w as f32 - 4.0, h as f32 - 4.0)?;
    let ink = Rgba::rgb(0x22, 0x22, 0x22);
    let text = LabelText::arrow();
    north_arrow(&mut pm, r, &Arrow { style, fill: ink, outline: ink, label: "N", text: &text }, (h as f64 / 40.0).max(0.5), 0.0);
    Some(pm.into_pixmap())
}
