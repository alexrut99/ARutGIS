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
    // The letter, its halo first, under the arrow, so a wide one covers none of it.
    let (nx, ny) = turn((cx, top + label_h / 2.0));
    let ink = a.text.color.unwrap_or(outline);
    if let Some(halo) = a.halo.drawn(ink).filter(|_| !label.is_empty()) {
        label_halo_at(pm, label, (nx, ny), px, label_face(a.text), true, halo, ppp);
    }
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
        label_at(pm, label, nx, ny, px, ink, label_face(a.text), true);
    }
}

/// A picture of a north arrow style for a gallery: `w` × `h` pixels, dark on clear.
pub fn north_arrow_swatch(style: ArrowStyle, w: u32, h: u32) -> Option<Pixmap> {
    let mut pm = Canvas::new(w, h)?;
    let r = Rect::from_xywh(2.0, 2.0, w as f32 - 4.0, h as f32 - 4.0)?;
    let ink = Rgba::rgb(0x22, 0x22, 0x22);
    let text = LabelText::arrow();
    north_arrow(
        &mut pm,
        r,
        &Arrow { style, fill: ink, outline: ink, label: "N", text: &text, halo: TextHalo::default() },
        (h as f64 / 40.0).max(0.5),
        0.0,
    );
    Some(pm.into_pixmap())
}

/// Whether a north arrow in the box `(x, y, w, h)` can leave ink on a page of `(width, height)`
/// (all in millimetres), however it is turned about the middle of its box: by its own rotation or
/// its frame's bearing. The circle round its box is the reach of every turn, so an arrow near the
/// page's edge that its frame turns onto it is not left out.
pub(super) fn may_show((x, y, w, h): (f64, f64, f64, f64), (width, height): (f64, f64)) -> bool {
    let (cx, cy, reach) = (x + w / 2.0, y + h / 2.0, w.hypot(h) / 2.0);
    cx + reach > 0.0 && cx - reach < width && cy + reach > 0.0 && cy - reach < height
}

/// How many times `img` is scaled to fit in `r`: past 1 it is enlarged, softer than the arrow
/// the SVG describes.
pub(super) fn north_svg_scale(r: Rect, img: &tiny_skia::Pixmap) -> f32 {
    (r.width() / img.width() as f32).min(r.height() / img.height() as f32)
}

/// A north arrow drawn from the user's own SVG `img` (#4308): fitted in `r`, turned about the
/// middle of `r` so north lies `bearing` degrees anticlockwise of up, as [`north_arrow`] turns its arrow.
pub(super) fn draw_north_svg(pm: &mut Canvas, r: Rect, img: &tiny_skia::Pixmap, bearing: f64) {
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let s = north_svg_scale(r, img);
    let (mx, my) = (r.x() + r.width() / 2.0, r.y() + r.height() / 2.0);
    // North lies `bearing` anticlockwise of the page's up, as in `north_arrow`.
    let degrees = if bearing.is_finite() { -bearing as f32 } else { 0.0 };
    let t = Transform::from_scale(s, s)
        .post_translate(mx - iw * s / 2.0, my - ih * s / 2.0)
        .post_concat(Transform::from_rotate_at(degrees, mx, my));
    let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..PixmapPaint::default() };
    pm.draw_pixmap(0, 0, img.as_ref(), &paint, t, None);
}

#[cfg(test)]
mod svg_tests {
    use super::*;

    const SQUARE: &str =
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="param(fill) #00f"/></svg>"#;
    /// A triangle pointing up, filling the top half of its square.
    const ARROW: &str =
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M5 0 L10 5 L0 5 Z" fill="param(fill) #00f"/></svg>"#;

    fn text(t: &str) -> std::sync::Arc<str> {
        t.into()
    }

    /// A frame drawn again finds the picture it drew, and another colour makes another.
    #[test]
    fn the_svg_is_read_once_for_a_colour() {
        let (red, green) = (Rgba::rgb(255, 0, 0), Rgba::rgb(0, 255, 0));
        let svg = text(SQUARE);
        let a = crate::picture::north_svg(&svg, red, red).unwrap();
        assert!(std::sync::Arc::ptr_eq(&a, &crate::picture::north_svg(&svg, red, red).unwrap()));
        assert!(!std::sync::Arc::ptr_eq(&a, &crate::picture::north_svg(&svg, green, red).unwrap()));
    }

    /// A colour picker dragged over an arrow's SVG spends none of what picture markers share: after
    /// more colours than the run's bytes allow images, a marker still decodes.
    #[test]
    fn colours_do_not_spend_the_picture_markers_budget() {
        use base64::Engine;
        let svg = text(SQUARE);
        for i in 0..700_u32 {
            let c = Rgba::rgb((i % 256) as u8, (i / 256) as u8, 7);
            crate::picture::north_svg(&svg, c, c).unwrap();
        }
        let marker = base64::engine::general_purpose::STANDARD
            .encode(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg>"#);
        assert!(crate::picture::check(&marker).is_ok());
    }

    /// One colour past the count lets one drawn SVG go, not all it keeps: a layout with more arrows
    /// than the cache holds must not read every one of them again each frame.
    #[test]
    fn a_colour_past_the_count_lets_one_kept_svg_go() {
        let svg = text(SQUARE);
        let kept = crate::picture::NORTH_SVG_KEPT;
        for i in 0..=kept as u8 {
            let c = Rgba::rgb(i, 0, 7);
            crate::picture::north_svg(&svg, c, c).unwrap();
        }
        assert_eq!(crate::picture::north_svg_kept(), kept);
    }

    /// What goes first is the arrow drawn longest ago, not any: one drawn again each frame stays when others arrive.
    #[test]
    fn the_least_recently_drawn_svg_goes_first() {
        let svg = text(SQUARE);
        let colour = |i: u8| Rgba::rgb(i, 0, 7);
        let first = crate::picture::north_svg(&svg, colour(0), colour(0)).unwrap();
        let second = crate::picture::north_svg(&svg, colour(1), colour(1)).unwrap();
        let kept = crate::picture::NORTH_SVG_KEPT as u8;
        for i in 2..kept {
            crate::picture::north_svg(&svg, colour(i), colour(i)).unwrap();
        }
        // Drawn again, so colour 1 is now the oldest; one colour past the count lets that one go.
        assert!(std::sync::Arc::ptr_eq(&first, &crate::picture::north_svg(&svg, colour(0), colour(0)).unwrap()));
        crate::picture::north_svg(&svg, colour(kept), colour(kept)).unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &crate::picture::north_svg(&svg, colour(0), colour(0)).unwrap()));
        assert!(!std::sync::Arc::ptr_eq(&second, &crate::picture::north_svg(&svg, colour(1), colour(1)).unwrap()));
    }

    /// A layout with nine arrows, each its own colour, draws every one from what is kept on the next
    /// frame: a cache that drew them in turn and held fewer would read each of them again each time.
    #[test]
    fn nine_arrows_are_each_kept_between_frames() {
        let svg = text(SQUARE);
        let colour = |i: u8| Rgba::rgb(i, 3, 7);
        let drawn: Vec<_> = (0..9_u8).map(|i| crate::picture::north_svg(&svg, colour(i), colour(i)).unwrap()).collect();
        for (i, first) in (0..9_u8).zip(&drawn) {
            assert!(std::sync::Arc::ptr_eq(first, &crate::picture::north_svg(&svg, colour(i), colour(i)).unwrap()), "arrow {i}");
        }
    }

    /// Whether the colours reach an SVG: only through the `param(fill)` and `param(outline)` that
    /// are attribute values or `style` entries, not through `param(fill-opacity)`, a title, a
    /// comment or a style sheet, which are never set.
    #[test]
    fn an_svgs_colours_are_taken_only_by_its_own_parameters() {
        use crate::NorthSvgParams as P;
        let svg = |inner: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">{inner}</svg>"#);
        let takes = |inner: &str| crate::picture::north_svg_takes_colours(&svg(inner));
        let none = P::default();
        assert_eq!(
            takes(r#"<rect width="9" height="9" fill="param(fill) #00f" stroke="param(outline) #000"/>"#),
            P { fill: true, outline: true, ..none }
        );
        assert_eq!(takes(r#"<rect width="9" height="9" style="fill:param(outline) #00f"/>"#), P { outline: true, ..none });
        // The opacities are their own parameters, and the outline's width is none of the four.
        assert_eq!(
            takes(
                r#"<rect width="9" height="9" fill-opacity="param(fill-opacity) 1" stroke-opacity="param(outline-opacity) 1" stroke-width="param(outline-width) 1"/>"#
            ),
            P { fill_opacity: true, outline_opacity: true, ..none }
        );
        assert_eq!(takes(r#"<title>param(fill)</title><!-- param(outline) --><rect width="9" height="9"/>"#), none);
        assert_eq!(takes(r#"<style>rect { fill: param(fill) }</style><rect width="9" height="9"/>"#), none);
        // A byte order mark and spaces before the text, as the drawing reads past them.
        let marked = format!("\u{feff} \n<?xml version=\"1.0\"?>{}", svg(r#"<rect width="9" height="9" fill="param(fill) #00f"/>"#));
        assert_eq!(crate::picture::north_svg_takes_colours(&marked), P { fill: true, ..none });
        // Text that isn't an SVG draws no differently: it is taken to have them all.
        assert_eq!(crate::picture::north_svg_takes_colours("not an image"), P::ALL);
    }

    /// The sizes the loss text and the guide give for an arrow's SVG picture are the ones it is drawn at.
    #[test]
    fn the_loss_text_names_the_sizes_the_picture_is_drawn_at() {
        let range = format!("{} to {} pixels", crate::picture::SVG_SIDE as u32, crate::picture::MARKER_SIDE);
        let meaning = rustgis_data::loss::LossCode::ApproximatedNorthSvg.spec().meaning;
        assert!(meaning.contains(&range), "{meaning}");
    }

    /// An arrow's box that no turn of it can bring onto the page is left out, and one near the page's edge is not.
    #[test]
    fn an_arrow_may_show_when_some_turn_of_it_reaches_the_page() {
        let page = (100.0, 80.0);
        assert!(may_show((10.0, 10.0, 20.0, 20.0), page));
        assert!(!may_show((500.0, 500.0, 100.0, 100.0), page));
        // Its box ends 2 mm past the page; turned a quarter, the 40 mm side reaches back onto it.
        assert!(may_show((102.0, 25.0, 10.0, 40.0), page));
        assert!(!may_show((-300.0, 10.0, 10.0, 40.0), page));
    }

    /// A text past the byte cap is refused before it is parsed or kept: a frame drawn again costs it nothing.
    #[test]
    fn an_oversized_svg_is_refused_before_it_is_parsed_or_kept() {
        let big = text(&"x".repeat(crate::picture::NORTH_SVG_BYTES + 1));
        let c = Rgba::rgb(1, 2, 3);
        assert!(matches!(crate::picture::north_svg(&big, c, c), Err(crate::picture::MarkerRefusal::TooManyBytes)));
        assert_eq!(crate::picture::north_svg_kept(), 0);
    }

    /// Large drawings kept for several colours stay within the bytes a thread keeps, one going at a time.
    #[test]
    fn kept_pixels_stay_within_the_bytes_a_thread_keeps() {
        let wide = text(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="1000" viewBox="0 0 1000 1000"><rect width="1000" height="1000" fill="param(fill) #00f"/></svg>"#,
        );
        for i in 0..12_u8 {
            let c = Rgba::rgb(i, 9, 9);
            crate::picture::north_svg(&wide, c, c).unwrap();
        }
        assert!(crate::picture::north_svg_kept() <= crate::picture::NORTH_SVG_KEPT);
        assert!(crate::picture::north_svg_kept_bytes() <= 8 << 20);
    }

    /// What a project replaced lets go ([`crate::picture::forget_decoded`]) leaves no kept SVG.
    #[test]
    fn the_kept_svgs_are_let_go_with_the_decoded_pictures() {
        let blue = Rgba::rgb(0, 0, 255);
        crate::picture::north_svg(&text(SQUARE), blue, blue).unwrap();
        assert!(crate::picture::north_svg_kept() > 0);
        crate::picture::forget_decoded();
        assert_eq!(crate::picture::north_svg_kept(), 0);
    }

    /// The SVG is drawn in the element's fill, upright at bearing 0 and turned with the map: its
    /// tip is at the top of the box, then, on a map turned a quarter clockwise (north to the left), at its left.
    #[test]
    fn the_svg_is_drawn_in_the_fill_and_turned_with_the_map() {
        let red = Rgba::rgb(255, 0, 0);
        let img = crate::picture::north_svg(&text(ARROW), red, red).unwrap();
        let r = Rect::from_xywh(10.0, 10.0, 40.0, 40.0).unwrap();
        let is_red = |bearing: f64, at: (u32, u32)| {
            let mut c = Canvas::from_pixmap(Pixmap::new(60, 60).unwrap());
            draw_north_svg(&mut c, r, &img, bearing);
            let px = c.into_pixmap().pixel(at.0, at.1).unwrap();
            (px.red(), px.green(), px.blue(), px.alpha()) == (255, 0, 0, 255)
        };
        // The triangle covers the top half of the box: the middle of its top and its base's middle.
        assert!(is_red(0.0, (30, 22)));
        assert!(!is_red(0.0, (47, 30)));
        // North lies to the left on a map turned a quarter clockwise: it covers the left half.
        assert!(is_red(90.0, (22, 30)));
        assert!(!is_red(90.0, (38, 30)));
        assert!(!is_red(90.0, (30, 22)));
    }
}
