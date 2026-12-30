//! What a legend writes for a class (#5196): a code in its patch, a title in place of its label.

use super::*;
use rustgis_map::layout::{AreaPatch, ClassDetail};
use std::borrow::Cow;

/// What a legend gives a class's row of its own: the type its look sets for it (or its title's,
/// bold), and its code and title, with the text a file may have given it.
#[derive(Clone, Default)]
pub(in crate::layout) struct Own<'a> {
    pub(in crate::layout) typ: Option<Cow<'a, LabelText>>,
    /// Its own patch (#3735).
    pub(in crate::layout) patch: Option<rustgis_map::layout::LegendPatch>,
    pub(in crate::layout) detail: Option<&'a ClassDetail>,
    /// Whether this class also has a `classLabels` text left out because its title took its place.
    pub(in crate::layout) eclipsed: bool,
}

impl Own<'_> {
    /// What its patch's piece carries: its code in the type of the legend's labels, `pt` points,
    /// never bold for its title's sake; and what of its details isn't drawn whatever its patch.
    pub(super) fn given(&self, label: &LabelText, pt: f32) -> Given {
        let code = self.detail.map(|d| d.code.trim()).filter(|c| !c.is_empty());
        let texts = self.detail.filter(|d| d.has_text()).map(|_| Unwritten::Text);
        Given {
            code: code.map(|c| (c.to_string(), LabelText { size: f64::from(pt), color: None, ..label.clone() })),
            unwritten: texts.into_iter().chain(self.eclipsed.then_some(Unwritten::Label)).collect(),
        }
    }
}

/// What a class's patch carries of its details ([`Own::given`]).
#[derive(Clone, Default)]
pub(in crate::layout) struct Given {
    /// Its code, in a type whose size is in points.
    pub(super) code: Option<(String, LabelText)>,
    pub(super) unwritten: Vec<Unwritten>,
}

/// What of a class's details wasn't drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Unwritten {
    /// Its text, which a file gave it.
    Text,
    /// Its code: a line or point row, which has no box to write it in.
    NoBox,
    /// Its code: no room for it in its patch at a size that reads.
    Cramped,
    /// All of it: a size drawn nested with others.
    Nested,
    /// Its `classLabels` text, left out because it also has a title.
    Label,
}

/// How many classes of a legend had each [`Unwritten`], said once for the legend.
#[derive(Default)]
pub(in crate::layout) struct Undrawn([usize; 5]);

impl Undrawn {
    pub(super) fn count(&mut self, how: impl IntoIterator<Item = Unwritten>) {
        for how in how {
            if let Some(n) = self.0.get_mut(how as usize) {
                *n += 1;
            }
        }
    }

    pub(super) fn say(self) {
        if self.0.iter().any(|n| *n > 0) {
            crate::approximations::legend_details_left_out(self.0);
        }
    }
}

/// The middle of the patch `area`, and the width and height its code may take there: within the
/// corners of a circle, or of another shape short of its edge, and inside an outline `edge` pixels
/// wide.
fn code_room(area: Rect, shape: AreaPatch, edge: f32) -> ((f32, f32), (f32, f32)) {
    let middle = ((area.left() + area.right()) / 2.0, (area.top() + area.bottom()) / 2.0);
    let round = |across: f32| ((across - edge) * std::f32::consts::FRAC_1_SQRT_2).max(0.0);
    let part = |across: f32, of: f32| (across * of).min(across - edge).max(0.0);
    let room = match shape {
        // As wide as it is high, in the middle of its box ([`area_path`]).
        AreaPatch::Circle => {
            let d = round(area.width().min(area.height()));
            (d, d)
        }
        AreaPatch::Natural => (part(area.width(), 0.7), part(area.height(), 0.7)),
        AreaPatch::Rectangle | AreaPatch::Rounded => (part(area.width(), 0.9), part(area.height(), 0.9)),
    };
    (middle, room)
}

/// The smallest a code is written, against the legend's labels: past it, it is left out and said.
const LEAST_CODE: f32 = 0.5;

/// The pixels a code is measured at, whatever it is drawn at: a measure is in whole pixels, and a
/// code drawn at one resolution is drawn at another.
const CODE_MEASURED_PX: f32 = 200.0;

/// The width in pixels of the outline a patch of the symbol `s` has, `wppp` pixels a point.
fn edge(s: &rustgis_map::Symbol, wppp: f32) -> f32 {
    if s.stroke.a() > 0 { s.stroke_width.max(0.0) * wppp } else { 0.0 }
}

/// Where a class's `code` is written in type `t` in its patch in the box `cell`, the symbol `s` of
/// the layer `l`: its left and middle, and its pixels, its labels' at most. Its ink is in the
/// patch's middle. The codes of a legend are as tall, whatever their letters, except one narrowed
/// to its patch. What kept it from being written, when it isn't: a row with no box, or one that
/// would make it smaller than [`LEAST_CODE`]. `ppp` pixels a point, `k` the layer's reference scale.
pub(super) fn code_in(
    code: &str,
    t: &LabelText,
    (l, s): (&rustgis_map::Layer, &rustgis_map::Symbol),
    cell: (f32, f32, f32, f32),
    patch: &Patch,
    (ppp, k): (f32, f32),
) -> Result<((f32, f32), f32), Unwritten> {
    if matches!(patch.gt, GeometryType::Point | GeometryType::Polyline) && !l.is_raster() {
        return Err(Unwritten::NoBox);
    }
    let area = swatch_box(cell, patch.w, patch).ok_or(Unwritten::Cramped)?;
    let ((mx, my), (wide, high)) = code_room(area, patch.look.area_patch, edge(s, ppp * k));
    let face = label_face(t);
    let extent = |s: &str| text::styled_bounds(s, CODE_MEASURED_PX, face, 0.0);
    let ink = extent(code).ok_or(Unwritten::Cramped)?;
    // A capital and a descender, or a taller letter of its own.
    let tall = extent("Hg").map_or(0.0, |b| b.height()).max(ink.height());
    let px = t.size as f32 * 1.33 * ppp;
    // Pixels drawn for each measured one.
    let k = (px / CODE_MEASURED_PX).min(wide / ink.width()).min(high / tall);
    let drawn = k * CODE_MEASURED_PX;
    let at = (mx - k * (ink.left() + ink.right()) / 2.0, my - k * (ink.top() + ink.bottom()) / 2.0);
    if drawn >= px * LEAST_CODE { Ok((at, drawn)) } else { Err(Unwritten::Cramped) }
}

/// Writes a class's `code` where [`code_in`] puts it.
pub(super) fn write_code(pm: &mut Canvas, code: &str, (x, cy): (f32, f32), px: f32, t: &LabelText, ink: Rgba) {
    #[cfg(test)]
    tests::LINES_DRAWN.with_borrow_mut(|d| d.as_mut().map(|d| d.push((code.to_string(), px))));
    text::styled_at(pm, code, x, cy, px, ink, label_face(t), 0.0);
}

/// The colour a class's code is written over: its patch's fill at the layer's `opacity`, over the
/// `paper`; of stacked fills (hatches, gradients, pictures), the mean of what they draw.
pub(super) fn under_code(
    l: &rustgis_map::Layer,
    (s, fills): (&rustgis_map::Symbol, &[rustgis_map::fills::FillLayer]),
    (cell_w, cell_h): (f32, f32),
    patch: &Patch,
    (ppp, k): (f32, f32),
    (opacity, paper): (f32, Rgba),
) -> Rgba {
    let over = |c: Rgba| paper.lerp(c.with_alpha(255), f64::from(c.a()) / 255.0 * f64::from(opacity.clamp(0.0, 1.0)));
    if fills.is_empty() {
        return over(s.fill);
    }
    let cell = (0.0, 0.0, cell_w, cell_h);
    let (Some(area), Some(mut c)) =
        (swatch_box(cell, patch.w, patch), Canvas::try_new(cell_w.ceil().max(1.0) as u32, cell_h.ceil().max(1.0) as u32))
    else {
        return over(s.fill);
    };
    stacked_swatch(&mut c, cell, l, (s, &[], fills), (ppp, patch.w), k, patch);
    let ((mx, my), (wide, high)) = code_room(area, patch.look.area_patch, edge(s, ppp * k));
    let within = |v: usize, mid: f32, half: f32| (v as f32 + 0.5 - mid).abs() <= half.max(0.5);
    let columns = (c.width() as usize).max(1);
    let (mut sum, mut n) = ([0.0f64; 4], 0.0f64);
    for (i, p) in c.pixmap().pixels().iter().enumerate() {
        if within(i % columns, mx, wide / 2.0) && within(i / columns, my, high / 2.0) {
            for (sum, v) in sum.iter_mut().zip([p.red(), p.green(), p.blue(), p.alpha()]) {
                *sum += f64::from(v);
            }
            n += 1.0;
        }
    }
    let [r, g, b, a] = sum;
    if n == 0.0 || a == 0.0 {
        return paper;
    }
    // Premultiplied, so each channel's mean is over the alpha's.
    let of = |v: f64| (v / a * 255.0).round().clamp(0.0, 255.0) as u8;
    over(Rgba::new(of(r), of(g), of(b), (a / n).round() as u8))
}
