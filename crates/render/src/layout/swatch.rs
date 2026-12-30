//! The symbol a legend row shows.

use super::*;

/// A legend's patch: its width and height in pixels (the height set by hand, or the row's own
/// proportion), and the shapes it draws lines and areas in.
pub(super) struct Patch<'a> {
    /// What it is drawn as: its layer's geometry, or the form the legend gives the row (#3735).
    pub(super) gt: GeometryType,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) set: bool,
    pub(super) look: &'a LegendLook,
}

/// A legend entry's symbol `s` of the layer `l` in the box (`x`, `y`, `w`, `h`), with its stacked
/// `strokes` and `fills` (#2490): a point as [`point_swatch`] draws it (at the layer's `opacity`,
/// with its reference scale at 1:`scale`), or a line or an area in its `patch`, `across` pixels
/// wide in the middle of the box, by the paths the map draws its features with, its widths at
/// `ppp`. A line or polygon swatch's ink ([`swatch_ink`]) is held to its row's top and bottom and,
/// at its sides, to the `room` (left, right, in pixels) its row leaves empty: left, its indent and
/// what lies left of its column, none at the legend's edge; right, the gap before its text.
/// Stacked, see-through (`opacity`), grown with the layer's reference scale at 1:`scale` or
/// reaching past that, it is composited as one and cut there. A layer's drop shadow and outer glow ([`beneath`]) are cast under any
/// swatch, a point's too, and it is then cut to its row and that room alike.
pub(super) fn swatch(
    pm: &mut Canvas,
    (x, y, w, h): (f32, f32, f32, f32),
    l: &rustgis_map::Layer,
    (s, strokes, fills): (&rustgis_map::Symbol, &[rustgis_map::LineStroke], &[rustgis_map::fills::FillLayer]),
    (opacity, scale): (f32, f64),
    patch: &Patch,
    (ppp, across, (lead, gap)): (f32, f32, (f32, f32)),
) {
    // A layer of no opacity shows nothing, so it needs no picture and says nothing.
    if opacity <= 0.0 || opacity.is_nan() {
        return;
    }
    let gt = patch.gt;
    let k = l.size_factor(scale);
    let plain = if gt == GeometryType::Polyline { strokes.is_empty() } else { fills.is_empty() };
    if let Some(b) = beneath(l, opacity) {
        // Cast as the map casts them, at the swatch's own scale, and cut with it.
        let (lo, hi) = (x - lead, x + w + gap);
        let ink = if gt == GeometryType::Point {
            let (r, (cx, cy)) = (point_marks::reach(s, strokes) * ppp * k, (x + w / 2.0, y + h / 2.0));
            Rect::from_ltrb(cx - r, cy - r, cx + r, cy + r)
        } else {
            swatch_ink((x, y, w, h), gt, (s, strokes, fills), (across, ppp * k), patch)
        };
        // Whether the swatch shows ink anywhere, not only in its row: a shadow can be cast into
        // the row from ink outside it. A swatch that shows no ink casts no shadow: none of it is
        // cut off, and none is lost.
        let anywhere = (-1e30, -1e30, 2e30, 2e30);
        let shows = ink.is_some() && shows_ink((x, y, w, h), anywhere, gt, (s, strokes, fills), (across, ppp * k), patch);
        let mut capped = false;
        let cast = composited(pm, (lo, y, hi - lo, h), opacity, |c, (cl, ct)| {
            // Said only of a row that shows, as its marks are.
            say_past_row(l, b, ink.filter(|_| shows), (lo, y, hi - lo, h), ppp * k);
            let cell = (x - cl, y - ct, w, h);
            if gt == GeometryType::Point {
                draw_point(c, (x + w / 2.0 - cl, y + h / 2.0 - ct), s, &in_levels(l, strokes), ppp * k);
            } else if plain {
                flat_swatch(c, cell, gt, s, (across, ppp * k), patch);
            } else {
                capped = stacked_swatch(c, cell, l, (s, strokes, fills), (ppp, across), k, patch);
            }
            cast_beneath(c, l, b, ppp * k);
        });
        if cast {
            // A line's marks left out, said as below (its opacity is above 0 here).
            if capped {
                crate::approximations::marks_capped();
            }
            return;
        }
        // No picture to cast them in: the swatch alone, as without them, and said when they would
        // show.
        if shows {
            crate::approximations::legend_shadow_left_out(&l.name, b.what());
        }
    }
    if gt == GeometryType::Point {
        if !point_swatch(pm, (x, y, w, h), (s, &in_levels(l, strokes)), opacity, ppp * k)
            && shows_ink((x, y, w, h), (x, y, w, h), gt, (s, strokes, fills), (across, ppp * k), patch)
        {
            crate::approximations::legend_swatch_left_out(&l.name);
        }
        return;
    }
    // Every line or polygon swatch is cut to its row's top and bottom, so a line wider than its row,
    // or shifted off it, doesn't paint over the rows beside it (#2518), and at its sides to the room
    // its row leaves empty, so it doesn't paint over its label, the column before or past the
    // legend's edge; within those it keeps its ink, as wide as the map draws it (#2581).
    let ink = swatch_ink((x, y, w, h), gt, (s, strokes, fills), (across, ppp * k), patch);
    let (lo, hi) = (x - lead, x + w + gap);
    let within = ink.is_none_or(|b| b.top() >= y - 0.01 && b.bottom() <= y + h + 0.01 && b.left() >= lo - 0.01 && b.right() <= hi + 0.01);
    if plain && opacity >= 0.999 && k == 1.0 && within {
        // A layer with no stack, within its row: the swatch it always had.
        flat_swatch(pm, (x, y, w, h), gt, s, (across, ppp), patch);
        return;
    }
    let (left, right) = ink.map_or((x, x + w), |b| (x.min(b.left()).max(lo), (x + w).max(b.right()).min(hi)));
    let mut capped = false;
    let drawn = composited(pm, (left, y, right - left, h), opacity, |c, (cl, ct)| {
        let cell = (x - cl, y - ct, w, h);
        if plain {
            flat_swatch(c, cell, gt, s, (across, ppp * k), patch);
        } else {
            capped = stacked_swatch(c, cell, l, (s, strokes, fills), (ppp, across), k, patch);
        }
    });
    if !drawn
        && on_canvas(pm, (left, y, right - left, h))
            .is_some_and(|clip| shows_ink((x, y, w, h), clip, gt, (s, strokes, fills), (across, ppp * k), patch))
    {
        crate::approximations::legend_swatch_left_out(&l.name);
    }
    // A line's marks left out, said as a line outside any layer.
    if capped {
        crate::approximations::marks_capped();
    }
}

/// What a legend row draws with the legend's own `patch` (#3735): its symbol `s` with the patch's
/// colours and width, drawn plain (none of its stacked `strokes` or `fills`), as a feature of the
/// shape the patch gives a line or polygon row, else `gt`. A point stays a point. A line drawn as a
/// box is clear inside unless the patch gives a fill. Without a patch, all as given.
pub(super) fn patched<'a>(
    (s, strokes, fills): (rustgis_map::Symbol, &'a [rustgis_map::LineStroke], &'a [rustgis_map::fills::FillLayer]),
    patch: Option<rustgis_map::layout::LegendPatch>,
    gt: GeometryType,
) -> ((rustgis_map::Symbol, &'a [rustgis_map::LineStroke], &'a [rustgis_map::fills::FillLayer]), GeometryType) {
    let Some(patch) = patch else { return ((s, strokes, fills), gt) };
    let mut out = patch.apply(&s);
    let shown = match (gt, patch.shape) {
        (GeometryType::Point, _) | (_, None) => gt,
        (_, Some(rustgis_map::layout::PatchForm::Box)) => GeometryType::Polygon,
        (_, Some(rustgis_map::layout::PatchForm::Line)) => GeometryType::Polyline,
    };
    if gt == GeometryType::Polyline && shown == GeometryType::Polygon && patch.fill.is_none() {
        out.fill = rustgis_map::Rgba::new(0, 0, 0, 0);
    }
    ((out, &[], &[]), shown)
}

/// The drop shadow and outer glow (#3734) layer `l`'s legend swatches cast at the layer's
/// `opacity`, as the map casts them under the layer: those that show, none for a raster or a layer
/// of no opacity (which the map draws without them).
pub(super) fn beneath(l: &rustgis_map::Layer, opacity: f32) -> Option<crate::shadow::Beneath> {
    if l.raster.is_some() || opacity <= 0.0 {
        return None;
    }
    crate::shadow::Beneath::of(l.shadow, l.glow)
}

/// Casts `b` under what a swatch's picture `c` holds, `ppp` pixels a point (the swatch's own, its
/// layer's reference scale included), from its own drawing as the map casts it
/// ([`crate::shadow::under`]); said when the pictures it needs can't be allocated.
pub(super) fn cast_beneath(c: &mut Canvas, l: &rustgis_map::Layer, b: crate::shadow::Beneath, ppp: f32) {
    if !crate::shadow::under(c, b, ppp) {
        crate::approximations::legend_shadow_left_out(&l.name, b.what());
    }
}

/// Says when `b`'s drop shadow falls mostly outside the box (`x`, `y`, `w`, `h`) its swatch is cut
/// to: its offset, `ppp` pixels a point, moves less than half of the swatch's `ink` within it. What
/// falls within is still drawn. A glow, cast round the ink, isn't moved off it, though its row may
/// cut it.
pub(super) fn say_past_row(
    l: &rustgis_map::Layer,
    b: crate::shadow::Beneath,
    ink: Option<Rect>,
    (x, y, w, h): (f32, f32, f32, f32),
    ppp: f32,
) {
    let (Some(s), Some(ink)) = (b.shadow, ink) else { return };
    let s = s.drawn();
    let (dx, dy) = (s.dx as f32 * ppp, s.dy as f32 * ppp);
    // Half a pixel round it, so that a line's ink, as thin as a pixel, still has an area.
    let (l0, t0, r0, b0) = (ink.left() + dx - 0.5, ink.top() + dy - 0.5, ink.right() + dx + 0.5, ink.bottom() + dy + 0.5);
    let within = (r0.min(x + w) - l0.max(x)).max(0.0) * (b0.min(y + h) - t0.max(y)).max(0.0);
    if within < (r0 - l0) * (b0 - t0) / 2.0 {
        crate::approximations::legend_shadow_past_row(&l.name);
    }
}

/// Whether `b` overlaps the box `(x, y, w, h)` with positive area.
fn overlaps(b: Rect, (x, y, w, h): (f32, f32, f32, f32)) -> bool {
    w > 0.0 && h > 0.0 && b.right() > x && b.left() < x + w && b.bottom() > y && b.top() < y + h
}

/// The part of the box `(x, y, w, h)` that lies on `pm` (`0..width`, `0..height`), or `None` when
/// it is empty or not finite.
fn on_canvas(pm: &Canvas, (x, y, w, h): (f32, f32, f32, f32)) -> Option<(f32, f32, f32, f32)> {
    if !(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite()) {
        return None;
    }
    let (x0, y0) = (x.max(0.0), y.max(0.0));
    let (x1, y1) = ((x + w).min(pm.width() as f32), (y + h).min(pm.height() as f32));
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

/// Whether a swatch of `s`, with its stacked `strokes` and `fills`, shows any ink within `clip`,
/// as it is drawn in `cell` at `across` and `wppp`: a point's marks that have ink
/// ([`point_marks::ink_reach`]); a plain line's or a plain area's outline with some alpha,
/// whatever its width (a line is stroked at least a hairline, an area's outline at least half a
/// point); a stacked line's strokes whose shifted ink meets `clip`; a plain area's fill; a stacked
/// area's fills that draw ([`rustgis_map::fills::FillLayer::draws`]), or its outline with some
/// alpha and some width. An area's stacked strokes aren't drawn, so they don't count. One that
/// shows none casts no shadow, so [`say_past_row`] has nothing to say of it, and leaves no ink out
/// when its picture can't be allocated.
pub(super) fn shows_ink(
    cell: (f32, f32, f32, f32),
    clip: (f32, f32, f32, f32),
    gt: GeometryType,
    (s, strokes, fills): (&rustgis_map::Symbol, &[rustgis_map::LineStroke], &[rustgis_map::fills::FillLayer]),
    (across, wppp): (f32, f32),
    patch: &Patch,
) -> bool {
    let outline = s.stroke.a() > 0;
    match gt {
        GeometryType::Point => point_marks::ink_reach(s, strokes).is_some(),
        GeometryType::Polyline if strokes.is_empty() => {
            outline
                && flat_swatch_outline(cell, gt, s, (across, wppp), patch)
                    .and_then(|(p, stroke)| p.stroke(&stroke, 1.0))
                    .is_some_and(|p| overlaps(p.bounds(), clip))
        }
        GeometryType::Polyline => swatch_ink(cell, gt, (s, strokes, fills), (across, wppp), patch).is_some_and(|b| overlaps(b, clip)),
        // An area's stacked strokes aren't drawn ([`flat_swatch`], [`stacked_swatch`], as on the map).
        _ => {
            let filled = if fills.is_empty() { s.fill.a() > 0 } else { fills.iter().any(|f| f.draws(s.fill)) };
            let outlined = outline && (fills.is_empty() || s.stroke_width > 0.0);
            if !(filled || outlined) {
                return false;
            }
            let Some(b) = swatch_box(cell, across, patch) else { return false };
            let o = if outlined {
                let w = if s.stroke_width.is_finite() { s.stroke_width } else { 0.0 };
                let o = (if fills.is_empty() { w.max(0.5) } else { w.max(0.0) }) * wppp / 2.0;
                if o.is_finite() { o } else { 0.0 }
            } else {
                0.0
            };
            Rect::from_ltrb(b.left() - o, b.top() - o, b.right() + o, b.bottom() + o).is_some_and(|r| overlaps(r, clip))
        }
    }
}

/// Where a line or polygon swatch drawn in `cell`, `across` pixels wide, its widths at `wppp`,
/// puts ink: a plain one's line or patch stroked as [`flat_swatch`] strokes it (its joins too); a
/// stacked line's `strokes` the map draws, as it strokes them ([`crate::line_stroke`]), an offset
/// one as wide as its width and twice its offset, mitred, as its shifted line's corners are
/// (`offset_polyline`), a marked one as far as [`crate::line_markers::reach`]; a stacked polygon's
/// box and its outline. `None` for no shape. [`swatch`] keeps it within its row and the room its
/// row leaves empty.
pub(super) fn swatch_ink(
    cell: (f32, f32, f32, f32),
    gt: GeometryType,
    (s, strokes, fills): (&rustgis_map::Symbol, &[rustgis_map::LineStroke], &[rustgis_map::fills::FillLayer]),
    (across, wppp): (f32, f32),
    patch: &Patch,
) -> Option<Rect> {
    let line = gt == GeometryType::Polyline;
    if (line && strokes.is_empty()) || (!line && fills.is_empty()) {
        let (p, stroke) = flat_swatch_outline(cell, gt, s, (across, wppp), patch)?;
        return p.stroke(&stroke, 1.0).map(|p| p.bounds());
    }
    if !line {
        let b = swatch_box(cell, across, patch)?;
        let o = if s.stroke.a() > 0 { s.stroke_width.max(0.0) * wppp / 2.0 } else { 0.0 };
        return Rect::from_ltrb(b.left() - o, b.top() - o, b.right() + o, b.bottom() + o);
    }
    let path = swatch_line_path(cell, across, patch)?;
    let b = path.bounds();
    strokes
        .iter()
        .filter_map(|st| {
            let (c, w) = st.resolve(s);
            let w = if w.is_finite() { w.max(0.0) } else { 0.0 };
            if let Some(m) = &st.markers {
                // Marks the map skips (no colour, no outline) put no ink.
                if !crate::line_markers::shows(m, c, w) {
                    return None;
                }
                let r = crate::line_markers::reach(std::slice::from_ref(st), w) * wppp;
                return Rect::from_ltrb(b.left() - r, b.top() - r, b.right() + r, b.bottom() + r);
            }
            // One the map skips (no width or no colour) puts no ink.
            if w <= 0.0 || c.a() == 0 {
                return None;
            }
            let mut stroke = crate::line_stroke(st, (w * wppp).max(0.5) + 2.0 * st.offset.abs() * wppp);
            if st.offset != 0.0 {
                stroke.line_join = tiny_skia::LineJoin::Miter;
            }
            path.stroke(&stroke, 1.0).map(|p| p.bounds())
        })
        .reduce(|a, c| {
            Rect::from_ltrb(a.left().min(c.left()), a.top().min(c.top()), a.right().max(c.right()), a.bottom().max(c.bottom())).unwrap_or(a)
        })
}

/// A line swatch's line in its patch's shape ([`swatch_line`]) as a path: a curve as its cubic.
pub(super) fn swatch_line_path(cell: (f32, f32, f32, f32), across: f32, patch: &Patch) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    if patch.look.line_patch == LinePatch::Curve {
        let [a, b, c, d] = swatch_curve(cell, across, patch);
        pb.move_to(a.0, a.1);
        pb.cubic_to(b.0, b.1, c.0, c.1, d.0, d.1);
    } else {
        let points = swatch_line(cell, across, patch);
        let (first, rest) = points.split_first()?;
        pb.move_to(first.0, first.1);
        for p in rest {
            pb.line_to(p.0, p.1);
        }
    }
    pb.finish()
}

/// A plain line or polygon swatch's outline in its patch, `across` pixels wide in the box: a
/// line's line or a polygon's shape, and the stroke it is drawn with, its width at `wppp` (a
/// zigzag's ends square, as it always was, a straight line's and a curve's round).
pub(super) fn flat_swatch_outline(
    cell: (f32, f32, f32, f32),
    gt: GeometryType,
    s: &rustgis_map::Symbol,
    (across, wppp): (f32, f32),
    patch: &Patch,
) -> Option<(tiny_skia::Path, Stroke)> {
    if gt == GeometryType::Polyline {
        let cap = if patch.look.line_patch == LinePatch::Zigzag { tiny_skia::LineCap::Butt } else { tiny_skia::LineCap::Round };
        Some((swatch_line_path(cell, across, patch)?, Stroke { width: s.stroke_width.max(1.0) * wppp, line_cap: cap, ..Stroke::default() }))
    } else {
        let b = swatch_box(cell, across, patch)?;
        Some((area_path(b, patch)?, Stroke { width: s.stroke_width.max(0.5) * wppp, ..Stroke::default() }))
    }
}

/// The part of the box (`x`, `w`) a line or polygon swatch `across` pixels wide takes, in its
/// middle.
pub(super) fn swatch_across(x: f32, w: f32, across: f32) -> (f32, f32) {
    (x + (w - across) / 2.0, across)
}

/// How far a line swatch goes up and down from the row's middle: half the patch's height set by
/// hand, else a fifth of the row, as it always did.
pub(super) fn swatch_half(h: f32, patch: &Patch) -> f32 {
    if patch.set { patch.h / 2.0 } else { h * 0.2 }
}

/// The points of a line swatch `across` pixels wide in the box, in pixels, in its patch's shape:
/// a zigzag's three, a straight line's two, a curve's ([`swatch_curve`]) as 17 along it.
pub(super) fn swatch_line((x, y, w, h): (f32, f32, f32, f32), across: f32, patch: &Patch) -> Vec<(f32, f32)> {
    let half = swatch_half(h, patch);
    let (x0, w0) = swatch_across(x, w, across);
    let cy = y + h / 2.0;
    match patch.look.line_patch {
        LinePatch::Zigzag => vec![(x0, cy + half), (x0 + w0 * 0.4, cy - half), (x0 + w0, cy + half * 0.5)],
        LinePatch::Straight => vec![(x0, cy), (x0 + w0, cy)],
        LinePatch::Curve => {
            let [a, b, c, d] = swatch_curve((x, y, w, h), across, patch);
            (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    let u = 1.0 - t;
                    let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                    (f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1))
                })
                .collect()
        }
    }
}

/// A curved line swatch's cubic: its start, control points and end.
pub(super) fn swatch_curve((x, y, w, h): (f32, f32, f32, f32), across: f32, patch: &Patch) -> [(f32, f32); 4] {
    let half = swatch_half(h, patch);
    let (x, w) = swatch_across(x, w, across);
    let cy = y + h / 2.0;
    [(x, cy + half * 0.6), (x + w * 0.35, cy - half * 1.6), (x + w * 0.65, cy + half * 1.6), (x + w, cy - half * 0.6)]
}

/// A polygon swatch's box, `across` pixels wide, in the middle of the box, in pixels: the patch's
/// height set by hand, else three fifths of the row.
pub(super) fn swatch_box((x, y, w, h): (f32, f32, f32, f32), across: f32, patch: &Patch) -> Option<Rect> {
    let (x, w) = swatch_across(x, w, across);
    let bh = if patch.set { patch.h } else { h * 0.6 };
    Rect::from_xywh(x, y + (h - bh) / 2.0, w, bh)
}

/// A polygon swatch's shape in its box `b`, as its patch draws it.
pub(super) fn area_path(b: Rect, patch: &Patch) -> Option<tiny_skia::Path> {
    match patch.look.area_patch {
        AreaPatch::Rectangle => Some(PathBuilder::from_rect(b)),
        AreaPatch::Rounded => rounded_rect(b, b.width().min(b.height()) * 0.3).or_else(|| Some(PathBuilder::from_rect(b))),
        AreaPatch::Circle => {
            let d = b.width().min(b.height());
            Rect::from_xywh(b.x() + (b.width() - d) / 2.0, b.y() + (b.height() - d) / 2.0, d, d).and_then(PathBuilder::from_oval)
        }
        AreaPatch::Natural => natural_area(b),
    }
}

/// A rounded, irregular shape filling `b`, as a lake: a smooth curve through points about an
/// ellipse, nearer and farther from its centre in turn.
pub(super) fn natural_area(b: Rect) -> Option<tiny_skia::Path> {
    let (cx, cy) = (b.left() + b.width() / 2.0, b.top() + b.height() / 2.0);
    let reach = [1.0, 0.78, 0.95, 0.7, 1.0, 0.85, 0.92, 0.74];
    let pts: Vec<(f32, f32)> = reach
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let a = i as f32 / reach.len() as f32 * std::f32::consts::TAU;
            (cx + a.cos() * b.width() / 2.0 * k, cy + a.sin() * b.height() / 2.0 * k)
        })
        .collect();
    let mid = |a: (f32, f32), c: (f32, f32)| ((a.0 + c.0) / 2.0, (a.1 + c.1) / 2.0);
    let n = pts.len();
    let mut pb = PathBuilder::new();
    let start = mid(*pts.last()?, *pts.first()?);
    pb.move_to(start.0, start.1);
    for (i, p) in pts.iter().enumerate() {
        let m = mid(*p, *pts.get((i + 1) % n)?);
        pb.quad_to(p.0, p.1, m.0, m.1);
    }
    pb.close();
    pb.finish()
}

/// The ring of points along `path`, its curves cut into eight pieces each: a patch's shape as a
/// polygon, for the stacked fills the map draws on polygons.
pub(super) fn path_ring(path: &tiny_skia::Path) -> Vec<(f32, f32)> {
    use tiny_skia::PathSegment;
    let mut out: Vec<(f32, f32)> = Vec::new();
    let mut at = (0.0f32, 0.0f32);
    for seg in path.segments() {
        match seg {
            PathSegment::MoveTo(p) | PathSegment::LineTo(p) => {
                at = (p.x, p.y);
                out.push(at);
            }
            PathSegment::QuadTo(c, p) => {
                for i in 1..=8 {
                    let t = i as f32 / 8.0;
                    let u = 1.0 - t;
                    out.push((u * u * at.0 + 2.0 * u * t * c.x + t * t * p.x, u * u * at.1 + 2.0 * u * t * c.y + t * t * p.y));
                }
                at = (p.x, p.y);
            }
            PathSegment::CubicTo(c1, c2, p) => {
                for i in 1..=8 {
                    let t = i as f32 / 8.0;
                    let u = 1.0 - t;
                    let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                    out.push((f(at.0, c1.x, c2.x, p.x), f(at.1, c1.y, c2.y, p.y)));
                }
                at = (p.x, p.y);
            }
            PathSegment::Close => {}
        }
    }
    if let (Some(&first), Some(&last)) = (out.first(), out.last())
        && first != last
    {
        out.push(first);
    }
    out
}

/// A line or polygon swatch of the symbol `s` alone in its patch, `across` pixels wide, its widths
/// at `wppp`.
pub(super) fn flat_swatch(
    pm: &mut Canvas,
    cell: (f32, f32, f32, f32),
    gt: GeometryType,
    s: &rustgis_map::Symbol,
    at: (f32, f32),
    patch: &Patch,
) {
    let Some((p, stroke)) = flat_swatch_outline(cell, gt, s, at, patch) else { return };
    if gt != GeometryType::Polyline {
        if patch.look.area_patch == AreaPatch::Rectangle {
            pm.fill_rect(p.bounds(), &paint(s.fill, 1.0), Transform::identity(), None);
        } else {
            pm.fill_path(&p, &paint(s.fill, 1.0), FillRule::Winding, Transform::identity(), None);
        }
    }
    pm.stroke_path(&p, &paint(s.stroke, 1.0), &stroke, Transform::identity(), None);
}

/// A line or polygon swatch with its stacked `strokes` or `fills`, drawn by the map's own paths
/// for a feature of that shape: [`crate::stroke_paths::Paths`] and [`crate::Ctx::filled`], `across`
/// pixels wide, at `ppp` and the layer's reference scale `k`. The canvas stands for a view whose
/// map units are its points, y up, so the shape's pixels are its coordinates. Gives whether a
/// line's stroke left marks out, past what it draws (#4079), for [`swatch`] to say.
pub(super) fn stacked_swatch(
    pm: &mut Canvas,
    cell: (f32, f32, f32, f32),
    l: &rustgis_map::Layer,
    (s, strokes, fills): (&rustgis_map::Symbol, &[rustgis_map::LineStroke], &[rustgis_map::fills::FillLayer]),
    (ppp, across): (f32, f32),
    k: f32,
    patch: &Patch,
) -> bool {
    let (w, h) = (f64::from(pm.width()) / f64::from(ppp), f64::from(pm.height()) / f64::from(ppp));
    let camera = rustgis_map::Camera::new(Coord::new(w / 2.0, -h / 2.0), 1.0);
    let view = View { width: w, height: h, pixels_per_point: f64::from(ppp), camera, sky: false };
    let ctx = crate::Ctx {
        view: &view,
        ppp: ppp * k,
        wireframe: false,
        // (The swatch's own view: the stroke and fill paths don't cull today, and one that does
        // still keeps the swatch, where an empty extent would drop it.)
        cull: crate::cull_extent(&view, crate::CULL_MARGIN),
        past: 0.0,
        globe: None,
        sprites: Default::default(),
        bursts: Default::default(),
    };
    let at = |(x, y): (f32, f32)| Coord::new(f64::from(x / ppp), -f64::from(y / ppp));
    if l.geometry_type() == GeometryType::Polyline {
        // Drawn level by level, as the map draws a feature's strokes with symbol levels on.
        let ordered = in_levels(l, strokes);
        let part: Vec<Coord> = swatch_line(cell, across, patch).into_iter().map(at).collect();
        crate::stroke_paths::Paths::default().draw(&ctx, pm, &[part], s, &ordered)
    } else {
        if let Some(shape) = swatch_box(cell, across, patch).and_then(|b| area_path(b, patch)) {
            // The patch's shape as a ring, its curves cut into short lines.
            let ring: Vec<Coord> = path_ring(&shape).into_iter().map(at).collect();
            if l.draws_fill_levels() {
                // Level by level, as the map draws a feature's fills in levels: those at or below
                // its outline's level, the outline, then those above.
                let ordered: Vec<(u8, rustgis_map::fills::FillLayer)> = {
                    let mut v: Vec<_> = fills.iter().enumerate().map(|(i, f)| (f.level_at(i), *f)).collect();
                    v.sort_by_key(|(lv, _)| *lv);
                    v
                };
                let top = ordered.last().map_or(0, |(lv, _)| *lv);
                let outline = l.fill_outline_level.unwrap_or(top);
                let none = rustgis_map::Rgba::new(0, 0, 0, 0);
                let (under, over): (Vec<_>, Vec<_>) = ordered.into_iter().partition(|(lv, _)| *lv <= outline);
                let under: Vec<_> = under.into_iter().map(|(_, f)| f).collect();
                let over: Vec<_> = over.into_iter().map(|(_, f)| f).collect();
                let polys = [vec![ring]];
                ctx.filled(pm, &polys, s, &under);
                if !over.is_empty() {
                    ctx.filled(pm, &polys, &rustgis_map::Symbol { stroke: none, ..*s }, &over);
                }
            } else {
                ctx.filled(pm, &[vec![ring]], s, fills);
            }
        }
        false
    }
}

/// A layer's stacked strokes (a point layer's marks) in the order the map draws them: level by level with symbol levels on
/// (as each level's pass draws its marks over the one before), as stored otherwise.
pub(super) fn in_levels<'a>(
    l: &rustgis_map::Layer,
    strokes: &'a [rustgis_map::LineStroke],
) -> std::borrow::Cow<'a, [rustgis_map::LineStroke]> {
    if !l.stroke_levels || strokes.windows(2).enumerate().all(|(i, w)| w[0].level_at(i) <= w[1].level_at(i + 1)) {
        return std::borrow::Cow::Borrowed(strokes);
    }
    let mut ordered: Vec<(usize, rustgis_map::LineStroke)> = strokes.iter().copied().enumerate().collect();
    ordered.sort_by_key(|(i, st)| st.level_at(*i));
    std::borrow::Cow::Owned(ordered.into_iter().map(|(_, st)| st).collect())
}

/// A point's symbol at (`x`, `y`), unturned, by the path the map takes for it: its marker, or
/// `strokes`' stacked marks.
pub(super) fn draw_point(pm: &mut Canvas, (x, y): (f32, f32), s: &rustgis_map::Symbol, strokes: &[rustgis_map::LineStroke], ppp: f32) {
    if point_marks::plain(strokes, 0.0) {
        crate::draw_marker(pm, x, y, s, 1.0, None, ppp);
    } else {
        point_marks::draw(pm, x, y, s, strokes, 0.0, None, ppp);
    }
}

/// A point layer's symbol in the middle of the box, as the map draws its points: `strokes`' stacked
/// marks or its marker, at `ppp` (with the layer's reference scale), unturned. See-through, the
/// marks are composited as one, as the map composites the layer, in a picture no larger than the
/// page. So are those too large for the box (past [`LegendRow::symbol_side`]'s limit), which the
/// picture cuts to it. Gives whether it was drawn (or needed no picture); false when its picture
/// couldn't be allocated ([`composited`]).
#[must_use]
pub(super) fn point_swatch(
    pm: &mut Canvas,
    (x, y, w, h): (f32, f32, f32, f32),
    (s, strokes): (&rustgis_map::Symbol, &[rustgis_map::LineStroke]),
    opacity: f32,
    ppp: f32,
) -> bool {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    // A thousandth of slack: the box's size went through a rounding of its own.
    let fits = 2.0 * point_marks::reach(s, strokes) * ppp <= w.min(h) * 1.001;
    if opacity >= 0.999 && fits {
        draw_point(pm, (cx, cy), s, strokes, ppp);
        return true;
    }
    composited(pm, (x, y, w, h), opacity, |c, (left, top)| draw_point(c, (cx - left, cy - top), s, strokes, ppp))
}

/// Draws by `draw` into a picture of the box (`x`, `y`, `w`, `h`), no larger than the room the
/// canvas leaves past its corner, and composites it as one at `opacity`, cut to the box. `draw`
/// gets the picture and where its corner sits on the canvas, in pixels. A box wholly off the canvas,
/// covering no pixel or not finite is not drawn and needs no picture: it returns true. False when
/// the picture couldn't be allocated, and nothing is drawn.
#[must_use]
pub(super) fn composited(
    pm: &mut Canvas,
    (x, y, w, h): (f32, f32, f32, f32),
    opacity: f32,
    draw: impl FnOnce(&mut Canvas, (f32, f32)),
) -> bool {
    composited_cut(pm, (x, y, w, h), None, opacity, draw)
}

/// [`composited`], cut to `cut` (in the canvas's pixels, within the box) rather than to the box
/// when given: a picture cut to a circle, an ellipse or a rounded rectangle (#5200).
#[must_use]
pub(super) fn composited_cut(
    pm: &mut Canvas,
    (x, y, w, h): (f32, f32, f32, f32),
    cut: Option<tiny_skia::Path>,
    opacity: f32,
    draw: impl FnOnce(&mut Canvas, (f32, f32)),
) -> bool {
    // A box wholly off the canvas shows nothing: not drawn, so its marks left out aren't said as if
    // they showed (#4079).
    if x >= pm.width() as f32 || y >= pm.height() as f32 || x + w <= 0.0 || y + h <= 0.0 {
        return true;
    }
    // Kept on the canvas: a picture no larger than the room the canvas leaves past its corner then
    // covers all of it that shows, and no more, for marks past the canvas's edge not to count as
    // shown (#4079).
    let (left, top) = (x.floor().max(0.0), y.floor().max(0.0));
    let (cw, ch) = (((x + w).ceil() - left) as u32, ((y + h).ceil() - top) as u32);
    let (cw, ch) = (cw.min(pm.width() - left as u32), ch.min(pm.height() - top as u32));
    // A box of no size shows nothing: none is needed.
    if cw == 0 || ch == 0 {
        return true;
    }
    let Some(r) = Rect::from_xywh(x, y, w, h) else { return true };
    let Some(mut picture) = pm.sub(cw, ch) else { return false };
    draw(&mut picture, (left, top));
    let path = cut.unwrap_or_else(|| PathBuilder::from_rect(r));
    let clip = if picture.is_recording() {
        // A recording keeps what lies past its picture's edge, so it is cut here, at the box.
        Some(crate::vector::Clip { path, rule: FillRule::Winding, transform: Transform::identity() })
    } else {
        // Pixels are cut in the picture, by a mask its size rather than the page's.
        if let Some(mut m) = Mask::new(cw, ch) {
            m.fill_path(&path, FillRule::Winding, true, Transform::from_translate(-left, -top));
            picture.pixels().apply_mask(&m);
        }
        None
    };
    pm.place(picture, Transform::from_translate(left, top), opacity, rustgis_map::effects::Blend::Normal, clip);
    true
}
