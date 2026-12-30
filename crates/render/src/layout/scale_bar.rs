//! The scale bar: its plan, fit and drawing.

use super::*;

/// A scale bar label for `v`, a multiple of `step`: with the decimals the step needs (up to 6), so
/// 0.0125 km stays 0.0125 rather than rounding to 0.01. A step with no exact decimal (a third)
/// keeps two significant digits of it.
pub(super) fn scale_number(v: f64, step: f64) -> String {
    let places = (0..6usize)
        .find(|&n| {
            let k = step * 10f64.powi(n as i32);
            (k - k.round()).abs() < 1e-9 * k.abs().max(1.0)
        })
        .unwrap_or_else(|| {
            let mag = if step.is_finite() && step > 0.0 { step.log10().floor() } else { 0.0 };
            (1.0 - mag).clamp(0.0, 6.0) as usize
        });
    let s = format!("{v:.prec$}", prec = places);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// A scale bar's label for `v`, a multiple of `step`, with a decimal comma when `comma`: without
/// `decimals`, as [`scale_number`] prints it and no thousands separators, as bars always printed;
/// with them, that many places and the thousands apart.
pub(super) fn bar_number(v: f64, step: f64, decimals: Option<u8>, comma: bool) -> String {
    match decimals {
        None => signed(v, decimal(scale_number(v.abs(), step), comma)),
        // Held to 1e15, so its digits stay few.
        Some(d) => fixed_number(v.clamp(-1e15, 1e15), usize::from(d).min(rustgis_map::layout::MAX_SCALE_DECIMALS), comma),
    }
}

/// The share of its element's width a scale bar's length may take.
pub(super) const BAR_SHARE: f64 = 0.85;
/// How far a scale bar starts in from the element's left edge, in pixels. [`scale_bar_width_pt`]
/// counts that inset as as many points: when a point is a pixel or more, a pixel is no larger
/// than a point, so the box is never too narrow.
pub(super) const BAR_INSET: f32 = 2.0;

/// What a scale bar counts: its whole length in its unit, that unit in metres and its abbreviation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BarPlan {
    total: f64,
    unit_m: f64,
    abbr: &'static str,
}

/// The bar a scale bar draws in an element `width_pt` points wide at `ground_per_pt` ground metres
/// a point: the roundest length within [`BAR_SHARE`] of the width. `None` when it draws none.
pub(super) fn bar_plan(ground_per_pt: f64, width_pt: f64, units: ScaleUnits) -> Option<BarPlan> {
    if !(ground_per_pt.is_finite() && ground_per_pt > 0.0 && width_pt.is_finite()) {
        return None;
    }
    // (The bar keeps [`BAR_INSET`] clear of each end of its element, as [`scale_bar`] lays it out.)
    let room_m = ground_per_pt * (width_pt - 2.0 * f64::from(BAR_INSET)).max(0.0) * BAR_SHARE;
    let (unit_m, abbr) = units.resolve(rustgis_geom::nice_distance(room_m));
    let total = rustgis_geom::nice_distance(room_m / unit_m);
    (total > 0.0).then_some(BarPlan { total, unit_m, abbr })
}

/// A scale bar's label at division `i` of `divisions`, the last with the unit.
pub(super) fn bar_label(total: f64, divisions: usize, i: usize, abbr: &str, comma: bool) -> String {
    let v = decimal(scale_number(total * i as f64 / divisions as f64, total / divisions as f64), comma);
    if i == divisions { format!("{v} {abbr}") } else { v }
}

/// The narrowest element, in points, in which a scale bar draws the same bar as in one `width_pt`
/// wide (its length, unit and divisions), its last label at its `text_size` and `pad_pt` after it
/// included, so a box can be the size of its bar (#1379). `width_pt` when no narrower one draws
/// that bar; `None` when it draws none.
pub fn scale_bar_width_pt(ground_per_pt: f64, width_pt: f64, bar: (ScaleUnits, usize, f64), comma: bool, pad_pt: f64) -> Option<f64> {
    let (units, divisions, text_size) = bar;
    let k = layout_text_scale(text_size, SCALE_BAR_TEXT_PT);
    let plan = bar_plan(ground_per_pt, width_pt, units)?;
    let divisions = divisions.clamp(1, rustgis_map::layout::MAX_SCALE_DIVISIONS);
    let len = plan.total * plan.unit_m / ground_per_pt;
    let last = bar_label(plan.total, divisions, divisions, plan.abbr, comma);
    let half = f64::from(text::measure(&last, (SCALE_BAR_TEXT_PT * k) as f32, false)) / 2.0;
    // A little over the share the bar takes, so the f32 rectangle an export rebuilds the width
    // from (its error growing with the element's place on the page) doesn't pick the next shorter
    // length: a ten-thousandth, 0.003 mm on a 30 mm box.
    let w = (len / BAR_SHARE * (1.0 + 1e-4) + 2.0 * f64::from(BAR_INSET)).max(f64::from(BAR_INSET) + len + half + pad_pt);
    Some(if w < width_pt && bar_plan(ground_per_pt, w, units) == Some(plan) { w } else { width_pt })
}

/// A scale bar's look, as its element has it.
pub struct ScaleLook<'a> {
    pub units: ScaleUnits,
    pub divisions: usize,
    pub style: ScaleBarStyle,
    pub subdivisions: usize,
    /// Whole divisions left of zero.
    pub before_zero: usize,
    /// The decimals its numbers show, fixed; none, as many as each needs.
    pub decimals: Option<u8>,
    pub division: f64,
    /// What gives way when no `division` is set.
    pub fit: ScaleBarFit,
    pub unit_label: UnitLabel,
    pub unit_text: &'a str,
    pub unit_place: UnitPlace,
    pub numbers: NumberPlace,
    pub color: Rgba,
    /// The light parts.
    pub fill: Rgba,
    pub bar_height: f64,
    pub text: &'a LabelText,
    /// Its numbers' size when their type leaves it (0), in points (RustGIS's text size, #2581).
    pub text_size: f64,
    /// The halo behind its numbers and unit.
    pub halo: TextHalo,
}

impl<'a> ScaleLook<'a> {
    /// A scale bar element's look; `None` for other elements.
    pub fn of(kind: &'a ElementKind) -> Option<ScaleLook<'a>> {
        match kind {
            ElementKind::ScaleBar {
                units,
                divisions,
                style,
                subdivisions,
                divisions_before_zero,
                decimals,
                division,
                fit,
                unit_label,
                unit_text,
                unit_place,
                numbers,
                color,
                fill,
                bar_height,
                text,
                text_size,
                halo,
                ..
            } => Some(ScaleLook {
                units: *units,
                divisions: *divisions,
                style: *style,
                subdivisions: *subdivisions,
                before_zero: *divisions_before_zero,
                decimals: *decimals,
                division: *division,
                fit: *fit,
                unit_label: *unit_label,
                unit_text,
                unit_place: *unit_place,
                numbers: *numbers,
                color: *color,
                fill: *fill,
                bar_height: *bar_height,
                text,
                text_size: *text_size,
                halo: *halo,
            }),
            _ => None,
        }
    }
}

/// The length a scale bar counts to, in its unit, with the unit's metres and abbreviation:
/// `division` × `divisions` when the division is set (in the units, or in metres when they are
/// automatic), else a round length that fits `room_m` ground metres.
pub fn scale_length(units: ScaleUnits, divisions: usize, division: f64, room_m: f64) -> (f64, f64, &'static str) {
    if division.is_finite() && division > 0.0 {
        let fixed = units.resolve(1.0).0;
        let total_m = division * divisions.max(1) as f64 * if units == ScaleUnits::Auto { 1.0 } else { fixed };
        let (unit_m, abbr) = units.resolve(total_m);
        return (total_m / unit_m, unit_m, abbr);
    }
    let (unit_m, abbr) = units.resolve(rustgis_geom::nice_distance(room_m));
    (rustgis_geom::nice_distance(room_m / unit_m), unit_m, abbr)
}

/// How a scale bar divides: its length right of zero in its unit, that unit in metres and its
/// abbreviation, and its divisions right of zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BarFit {
    pub(super) total: f64,
    pub(super) unit_m: f64,
    pub(super) abbr: &'static str,
    pub(super) divisions: usize,
}

/// A scale bar of `before` divisions left of zero and `divisions` right of it, in the `room_m`
/// ground metres it has in all, fitted by `fit` (after RustGIS's `bar_fit`): the roundest length
/// divided as asked, as many round divisions as fit (ten in all at most), or the asked divisions
/// each a round length. A `division` set is taken as it is.
pub(super) fn bar_fit(units: ScaleUnits, (before, divisions): (usize, usize), division: f64, fit: ScaleBarFit, room_m: f64) -> BarFit {
    let count = (before + divisions) as f64;
    if (division.is_finite() && division > 0.0) || fit.is_division_value() {
        let (total, unit_m, abbr) = scale_length(units, divisions, division, room_m * (divisions as f64 / count));
        return BarFit { total, unit_m, abbr, divisions };
    }
    let (unit_m, abbr) = units.resolve(rustgis_geom::nice_distance(room_m));
    let room = room_m / unit_m;
    let mut value = rustgis_geom::nice_distance(room / count);
    let mut divisions = divisions;
    if fit == ScaleBarFit::AdjustDivision {
        let most = rustgis_map::layout::MAX_SCALE_DIVISIONS.saturating_sub(before).max(1) as f64;
        let fits = |value: f64| (room / value + 1e-9).floor() - before as f64;
        // More than ten would fit: the next round length (1, 2, 5, 10 and so on) until ten do.
        for _ in 0..64 {
            if !(fits(value) > most && value.is_finite() && value > 0.0) {
                break;
            }
            value = rustgis_geom::nice_distance(value * 2.5);
        }
        divisions = fits(value).clamp(1.0, most) as usize;
    }
    BarFit { total: value * divisions as f64, unit_m, abbr, divisions }
}

/// A scale bar across most of the element's width, in its units, with its divisions labelled.
/// `ground_per_pt` is ground metres per logical point of paper.
pub fn scale_bar(pm: &mut Canvas, r: Rect, ground_per_pt: f64, look: &ScaleLook, ppp: f64, comma: bool) {
    if !(ground_per_pt.is_finite() && ground_per_pt > 0.0) {
        return;
    }
    let asked = look.divisions.clamp(1, rustgis_map::layout::MAX_SCALE_DIVISIONS);
    let pt = if look.text.size > 0.0 { look.text.size } else { layout_text_scale(look.text_size, SCALE_BAR_TEXT_PT) * SCALE_BAR_TEXT_PT };
    let px = (pt * 1.33 * ppp) as f32;
    let face = label_face(look.text);
    let (dark, light) = (look.color, look.fill);
    let ink = look.text.color.unwrap_or(dark);
    let gap = 3.0 * ppp as f32;
    // The divisions left of zero.
    let before = look.before_zero.min(rustgis_map::layout::MAX_SCALE_BEFORE_ZERO).min(rustgis_map::layout::MAX_SCALE_DIVISIONS - asked);
    let number = |bar: &BarFit, i: isize| {
        let n = bar.divisions as f64;
        bar_number(bar.total * i as f64 / n, bar.total / n, look.decimals, comma)
    };
    // The bar that fits `share` of the room.
    let fitted =
        |room: f32, share: f64| bar_fit(look.units, (before, asked), look.division, look.fit, ground_per_pt * room as f64 / ppp * share);
    let name_of = |abbr: &str| look.unit_label.name(abbr, look.unit_text.trim());
    // Room along the element; a unit after the bar takes its share.
    let mut room = r.width() - 4.0;
    let mut bar = fitted(room, 0.85);
    // Left of zero the first label is a negative one centred on the bar's end: the bar starts far
    // enough in for it, by half its room at most.
    let mut inset = 0.0f32;
    if before > 0 && look.numbers != NumberPlace::None {
        inset = (label_width(&number(&bar, -(before as isize)), px, face) / 2.0 - 2.0).clamp(0.0, (room / 2.0).max(0.0));
        room -= inset;
        bar = fitted(room, 0.85);
    }
    if look.unit_place == UnitPlace::AfterBar && look.division <= 0.0 {
        let w = label_width(&name_of(bar.abbr), px, face);
        if w > 0.0 {
            room = (room - w - gap).max(room * 0.3);
            bar = fitted(room, 0.95);
        }
    }
    let BarFit { total, unit_m, abbr, divisions } = bar;
    if !(total.is_finite() && total > 0.0) {
        return;
    }
    let name = name_of(abbr);
    // The whole bar, its divisions left of zero with those right of it.
    let len = (total * (divisions + before) as f64 / divisions as f64 * unit_m / ground_per_pt * ppp) as f32;
    if !(len.is_finite() && len > 0.5) || len > 1.0e6 {
        return;
    }
    let bar_h = if look.bar_height > 0.0 { (look.bar_height * ppp) as f32 } else { (r.height() * 0.28).min(6.0 * ppp as f32) };
    // Rows from the top: the unit above, the numbers above, the bar, the numbers below, the unit
    // below; centred down the element.
    let row = px * 1.3;
    let unit_row = |p: UnitPlace| look.unit_place == p && !name.is_empty();
    let above = matches!(look.numbers, NumberPlace::Above | NumberPlace::Ends);
    let below = look.numbers == NumberPlace::Below;
    let rows_h = [unit_row(UnitPlace::Above), above, below, unit_row(UnitPlace::Below)].iter().filter(|v| **v).count() as f32 * row;
    let mut y = r.y() + ((r.height() - rows_h - bar_h) / 2.0).max(0.0);
    let x0 = r.x() + 2.0 + inset;
    let mut unit_above_y = None;
    if unit_row(UnitPlace::Above) {
        unit_above_y = Some(y + row / 2.0);
        y += row;
    }
    let numbers_above_y = above.then_some(y + row * 0.45);
    if above {
        y += row;
    }
    let y0 = y;
    let numbers_below_y = below.then_some(y0 + bar_h + row * 0.6);
    let unit_below_y = unit_row(UnitPlace::Below).then_some(y0 + bar_h + if below { row } else { 0.0 } + row / 2.0);

    // The parts the bar is drawn in: the first division right of zero split into its subdivisions.
    let seg = len / (divisions + before) as f32;
    let zero = x0 + seg * before as f32;
    let sub = if look.subdivisions >= 2 { look.subdivisions } else { 1 };
    let mut cuts: Vec<(f32, u8)> = vec![(x0, 2)];
    for i in 1..=before {
        cuts.push((x0 + seg * i as f32, 1));
    }
    for k in 1..sub {
        cuts.push((zero + seg * k as f32 / sub as f32, 0));
    }
    for i in 1..=divisions {
        cuts.push((zero + seg * i as f32, if i == divisions { 2 } else { 1 }));
    }
    let parts: Vec<(f32, f32)> = cuts.windows(2).map(|w| (w[0].0, w[1].0)).collect();
    // Its texts: each one's left (or middle, when centred) and middle down.
    let mut texts: Vec<(String, f32, f32, bool)> = Vec::new();
    // The numbers at the divisions, the last with the unit when it goes there; one that would touch
    // its neighbour is left out (never the ends).
    if let Some(ty) = numbers_above_y.or(numbers_below_y) {
        let ends = look.numbers == NumberPlace::Ends;
        let with_unit = look.unit_place == UnitPlace::AfterLabel && !name.is_empty();
        let (first, end) = (-(before as isize), divisions as isize);
        let labels: Vec<(f32, String)> = (first..=end)
            .filter(|i| !ends || *i == first || *i == 0 || *i == end)
            .map(|i| {
                let v = number(&bar, i);
                (zero + seg * i as f32, if i == end && with_unit { format!("{v} {name}") } else { v })
            })
            .collect();
        let half = |s: &str| label_width(s, px, face) / 2.0;
        let n = labels.len();
        let last = labels.last().map(|(x, s)| x - half(s)).unwrap_or(f32::MAX);
        let mut right = f32::MIN;
        for (i, (x, s)) in labels.iter().enumerate() {
            let end = i + 1 == n;
            if !end && i != 0 && (x - half(s) < right + gap || x + half(s) + gap > last) {
                continue;
            }
            // The last number with its unit is centred on its number, as a plain one is.
            let shift = if end && with_unit { half(s) - half(s.rsplit_once(' ').map_or(s.as_str(), |(v, _)| v)) } else { 0.0 };
            texts.push((s.clone(), x + shift, ty, true));
            right = x + shift + half(s);
        }
    }
    if look.unit_place == UnitPlace::AfterBar && !name.is_empty() {
        texts.push((name.clone(), x0 + len + gap, y0 + bar_h / 2.0, false));
    }
    for uy in [unit_above_y, unit_below_y].into_iter().flatten() {
        texts.push((name.clone(), x0 + len / 2.0, uy, true));
    }
    // Their halos first, under the bar and every letter, so a wide one covers none of it.
    if let Some(halo) = look.halo.drawn(ink) {
        for (s, x, y, centred) in &texts {
            label_halo_at(pm, s, (*x, *y), px, face, *centred, halo, ppp);
        }
    }
    let thin = Stroke { width: 0.6 * ppp as f32, ..Stroke::default() };
    let line_w = 1.0 * ppp as f32;
    let fill = |pm: &mut Canvas, x: f32, y: f32, w: f32, h: f32, c: Rgba| {
        if let Some(b) = Rect::from_xywh(x, y, w, h) {
            pm.fill_rect(b, &paint(c, 1.0), Transform::identity(), None);
        }
    };
    let frame = |pm: &mut Canvas, x: f32, y: f32, w: f32, h: f32| {
        if let Some(b) = Rect::from_xywh(x, y, w, h) {
            pm.stroke_path(&PathBuilder::from_rect(b), &paint(dark, 1.0), &thin, Transform::identity(), None);
        }
    };
    // A tick's length for a cut: the ends, the divisions, the subdivisions.
    let tick = |rank: u8| match rank {
        2 => bar_h,
        1 => bar_h * 0.6,
        _ => bar_h * 0.35,
    };
    match look.style {
        ScaleBarStyle::Alternating => {
            for (i, (a, b)) in parts.iter().enumerate() {
                fill(pm, *a, y0, b - a, bar_h, if (i + before).is_multiple_of(2) { dark } else { light });
            }
            frame(pm, x0, y0, len, bar_h);
        }
        ScaleBarStyle::DoubleAlternating => {
            let half = bar_h / 2.0;
            for (i, (a, b)) in parts.iter().enumerate() {
                fill(pm, *a, y0, b - a, half, if (i + before).is_multiple_of(2) { dark } else { light });
                fill(pm, *a, y0 + half, b - a, half, if (i + before).is_multiple_of(2) { light } else { dark });
            }
            frame(pm, x0, y0, len, bar_h);
            polyline(pm, &[(x0, y0 + half), (x0 + len, y0 + half)], dark, thin.width, false);
        }
        ScaleBarStyle::Hollow => {
            fill(pm, x0, y0, len, bar_h, light);
            for (a, b) in &parts {
                frame(pm, *a, y0, b - a, bar_h);
            }
        }
        ScaleBarStyle::Stepped => {
            let mut pts = vec![(x0, y0 + bar_h)];
            for (i, (a, b)) in parts.iter().enumerate() {
                let y = if (i + before).is_multiple_of(2) { y0 } else { y0 + bar_h };
                pts.extend([(*a, y), (*b, y)]);
            }
            pts.push((x0 + len, y0 + bar_h));
            polyline(pm, &pts, dark, line_w, false);
        }
        ScaleBarStyle::Line | ScaleBarStyle::LineDown | ScaleBarStyle::LineCross => {
            let base = match look.style {
                ScaleBarStyle::Line => y0 + bar_h,
                ScaleBarStyle::LineDown => y0,
                _ => y0 + bar_h / 2.0,
            };
            polyline(pm, &[(x0, base), (x0 + len, base)], dark, line_w, false);
            for (x, rank) in &cuts {
                let t = tick(*rank);
                let (a, b) = match look.style {
                    ScaleBarStyle::Line => (base, base - t),
                    ScaleBarStyle::LineDown => (base, base + t),
                    _ => (base - t / 2.0, base + t / 2.0),
                };
                polyline(pm, &[(*x, a), (*x, b)], dark, thin.width, false);
            }
        }
        ScaleBarStyle::Ruler => {
            let strip = (bar_h * 0.3).max(1.0);
            fill(pm, x0, y0 + bar_h - strip, len, strip, dark);
            for (x, rank) in &cuts {
                polyline(pm, &[(*x, y0 + bar_h), (*x, y0 + bar_h - tick(*rank))], dark, thin.width, false);
            }
        }
    }
    for (s, x, y, centred) in &texts {
        label_at(pm, s, *x, *y, px, ink, face, *centred);
    }
}

/// A picture of a scale bar style for a gallery: `w` × `h` pixels, four divisions, no numbers.
pub fn scale_bar_swatch(style: ScaleBarStyle, w: u32, h: u32) -> Option<Pixmap> {
    let mut pm = Canvas::new(w, h)?;
    let r = Rect::from_xywh(2.0, 0.0, w as f32 - 4.0, h as f32)?;
    let text = LabelText::scale_bar();
    let look = ScaleLook {
        units: ScaleUnits::Meters,
        divisions: 4,
        style,
        subdivisions: 0,
        before_zero: 0,
        decimals: None,
        division: (w as f64 - 10.0) / 4.0,
        fit: ScaleBarFit::default(),
        unit_label: UnitLabel::None,
        unit_text: "",
        unit_place: UnitPlace::AfterLabel,
        numbers: NumberPlace::None,
        color: Rgba::rgb(0x22, 0x22, 0x22),
        fill: Rgba::rgb(0xFF, 0xFF, 0xFF),
        bar_height: h as f64 * 0.45,
        text: &text,
        text_size: SCALE_BAR_TEXT_PT,
        halo: TextHalo::default(),
    };
    scale_bar(&mut pm, r, 1.0, &look, 1.0, false);
    Some(pm.into_pixmap())
}

/// `v` with `places` decimals and its thousands apart, with a decimal comma when `comma`: a scale
/// bar's and a colorbar's labels with their decimals chosen. NaN and infinity print 0. It holds
/// `v` to no limit: a colorbar prints it as it is.
pub(super) fn fixed_number(v: f64, places: usize, comma: bool) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let s = format!("{:.*}", places, v.abs());
    let (whole, part) = s.split_once('.').unwrap_or((s.as_str(), ""));
    let whole = rustgis_map::graphics::commas(whole);
    let body = if part.is_empty() { whole } else { format!("{whole}.{part}") };
    signed(v, decimal(body, comma))
}

/// `body`, the digits of `v`, with a minus only in front of a digit other than zero.
fn signed(v: f64, body: String) -> String {
    if v < 0.0 && body.chars().any(|c| matches!(c, '1'..='9')) { format!("-{body}") } else { body }
}

/// `t` as it fits `room` pixels measured by `measure`: whole, or cut a character at a time and
/// ended with an ellipsis, keeping at least one character. `None` when not even that fits. A
/// longer prefix measures no less, so the longest that fits is found by halving.
pub(super) fn shortened(t: &str, room: f32, measure: impl Fn(&str) -> f32) -> Option<String> {
    if measure(t) <= room {
        return Some(t.to_string());
    }
    let chars: Vec<char> = t.chars().collect();
    let cut = |n: usize| format!("{}…", chars.iter().take(n).collect::<String>().trim_end());
    // The fewest characters, from 1, that don't fit: `chars.len()` when all shorter ones do.
    let (mut lo, mut hi) = (1, chars.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if measure(&cut(mid)) <= room { lo = mid + 1 } else { hi = mid }
    }
    (lo > 1).then(|| cut(lo - 1))
}

/// How wide the box of the scale bar `e` must be for divisions of a length asked for (#3741), in
/// millimetres, when they reach past the one it has. ARutGIS doesn't measure it: its bar is laid
/// out within its box, so this says none.
pub fn scale_bar_needed_width_mm(_layout: &Layout, _maps: &[Map], _e: &rustgis_map::layout::Element) -> Option<f64> {
    None
}
