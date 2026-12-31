//! Page layouts: a page (in millimetres) holding map frames and the surrounds that explain them
//! (north arrows, scale bars, legends, text, pictures, tables, charts), exported as images or PDF.
//!
//! Element positions are in millimetres from the page's top-left corner. A map frame shows a map
//! of the project at its own centre and scale, independent of the map view.

use std::collections::BTreeMap;

use rustgis_data::GeometryType;
use rustgis_geom::Coord;

use serde::{Deserialize, Serialize};

use crate::raster::{Colorizer, Normalizer, RasterLayer, RasterMask, RasterRenderer, RasterStyle};
use crate::report::StatKind;
use crate::symbology::Dash;
use crate::{Camera, Layer, Map, Rgba};

mod bivariate;
mod chart;
mod colorbar;
mod elements;
mod frame;
mod grid;
mod legend;
mod lines;
mod markup;
mod north;
mod picture;
mod profile;
mod rustgis;
mod scale_bar;
mod section;
mod stats;
mod text;

pub use bivariate::*;
pub use chart::*;
pub use colorbar::*;
pub use elements::*;
pub use frame::*;
pub use grid::*;
pub use legend::*;
pub use lines::*;
pub use markup::*;
pub use north::*;
pub use picture::*;
pub use profile::*;
pub use rustgis::{Converted, RUSTGIS_LAYOUT_CAPABILITIES, reading as reading_rustgis_layouts};
pub use scale_bar::*;
pub use section::*;
pub use stats::*;
pub use text::*;

/// Logical points per millimetre (96 points per inch).
pub const PT_PER_MM: f64 = 96.0 / 25.4;
/// Metres of paper per logical point.
pub const PAPER_M_PER_PT: f64 = 0.0254 / 96.0;

/// The tokens a layout's text expands besides the map's ([`crate::graphics::TOKENS`], from its
/// first map frame), with what each shows.
pub const PAGE_TOKENS: &[(&str, &str)] =
    &[("{page}", "Page number"), ("{pages}", "Number of pages"), ("{pageName}", "Page name"), ("{layout}", "Layout name")];

/// The smallest element side, in mm: thin enough for a hairline rule (a 0.05 mm rectangle).
pub const MIN_ELEMENT_MM: f64 = 0.05;

/// The largest element id a layout keeps (imported ones above it are renumbered).
const MAX_ID: u32 = 1_000_000;

/// Page sizes: (id, label, width mm, height mm). Paper is portrait; slides are landscape.
pub const PAGES: &[(&str, &str, f64, f64)] = &[
    ("letter", "Letter", 215.9, 279.4),
    ("legal", "Legal", 215.9, 355.6),
    ("tabloid", "Tabloid", 279.4, 431.8),
    ("a5", "A5", 148.0, 210.0),
    ("a4", "A4", 210.0, 297.0),
    ("a3", "A3", 297.0, 420.0),
    ("a2", "A2", 420.0, 594.0),
    ("a1", "A1", 594.0, 841.0),
    ("a0", "A0", 841.0, 1189.0),
    ("slide-16x9", "Slide 16:9", 190.5 * 16.0 / 9.0, 190.5),
    ("slide-4x3", "Slide 4:3", 254.0, 190.5),
];

/// Slide presets keep their landscape aspect; other page presets can turn either way.
/// Layouts still save only their dimensions, not a preset identity.
pub fn is_slide_page(id: &str) -> bool {
    matches!(id, "slide-16x9" | "slide-4x3")
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Where [`Layout::arrange`] moves an element in the drawing order, in which later elements are
/// drawn over earlier ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    /// Over every other element.
    Front,
    /// Over the element above it.
    Forward,
    /// Under the element below it.
    Backward,
    /// Under every other element.
    Back,
}

impl Arrange {
    pub const ALL: [Arrange; 4] = [Arrange::Front, Arrange::Forward, Arrange::Backward, Arrange::Back];

    pub fn code(self) -> &'static str {
        match self {
            Arrange::Front => "front",
            Arrange::Forward => "forward",
            Arrange::Backward => "backward",
            Arrange::Back => "back",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Arrange::Front => "Bring to Front",
            Arrange::Forward => "Bring Forward",
            Arrange::Backward => "Send Backward",
            Arrange::Back => "Send to Back",
        }
    }

    pub fn from_name(s: &str) -> Option<Arrange> {
        Arrange::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }
}

/// The dark grey a scale bar draws in by default, and a legend, colorbar, table or chart without
/// an ink of its own ([`ElementKind::ink`]).
pub const INK: Rgba = Rgba::rgb(0x22, 0x22, 0x22);

fn ink() -> Rgba {
    INK
}

fn yes() -> bool {
    true
}

/// Which way a colorbar runs, or a chart's bars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Orientation {
    #[default]
    Horizontal,
    Vertical,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// A longitude and latitude on a map frame's map, which an element is anchored to (#3925).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    /// The id of the map frame.
    pub frame: u32,
    pub lon: f64,
    pub lat: f64,
}

impl Anchor {
    /// The anchor with its point in range (longitude within a turn and a half either way, as a
    /// frame's centre is, latitude within the poles), or none for a point that isn't a number.
    pub fn clamped(self) -> Option<Anchor> {
        (self.lon.is_finite() && self.lat.is_finite()).then(|| Anchor {
            lon: self.lon.clamp(-540.0, 540.0),
            lat: self.lat.clamp(-90.0, 90.0),
            ..self
        })
    }
}

/// An element on the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
// The derive writes inherent functions, which the impls below wrap to mark what a read leaves out.
// Read an element through the trait: a call by name (`Element::deserialize`) would skip them.
#[serde(remote = "Self")]
pub struct Element {
    pub id: u32,
    pub name: String,
    /// Top-left corner and size, in millimetres.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default = "yes")]
    pub visible: bool,
    /// Locked, it can be selected but not moved, resized, deleted or edited until unlocked.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// Turned about its centre, in degrees anticlockwise (-180 to 180). A line keeps 0: it turns
    /// by its own angle.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    /// The group it is in: the elements of a group are selected, moved and copied together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u32>,
    /// The box drawn behind its content (#2257); none on a map frame, and none by default, so a
    /// layout saved before it draws as it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
    /// A place on a map frame's map that the centre of this element's box follows (#3925). The
    /// box's `x` and `y` stay as they were set (the page doesn't draw it there); where the frame
    /// doesn't show the place, the element isn't drawn. Left out when none, so a layout saved
    /// before keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
    /// The soft shadow it casts on what is under it (#3458); none by default, so a layout saved
    /// before keeps its look and its bytes. A rectangle, an ellipse, a map frame, a picture and a
    /// text with a background draw one ([`Element::casts_shadow`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    pub kind: ElementKind,
    /// What the read of this element left out.
    #[serde(skip)]
    font_unread: FontUnread,
}

impl Serialize for Element {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Element::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for Element {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Cleared first: a read that failed may have left it set.
        FONT_UNREAD.set(false);
        let mut element = if rustgis::active() {
            let own = rustgis::element(serde_json::Value::deserialize(deserializer)?);
            let mut unread = |path: serde_ignored::Path| rustgis::unread(&path.to_string());
            Element::deserialize(serde_ignored::Deserializer::new(own, &mut unread)).map_err(<D::Error as serde::de::Error>::custom)?
        } else {
            Element::deserialize(deserializer)?
        };
        element.font_unread = FontUnread(FONT_UNREAD.take());
        Ok(element)
    }
}

thread_local! {
    /// Whether the element being read had its font name left unset ([`de_element_font`]). A field's
    /// reader can't mark the element it belongs to, and `font_name` stays a plain name.
    static FONT_UNREAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// An element's `font_name` as a file has it: none when missing or blank, the trimmed name when
/// [`font_name`](crate::symbology::font_name) keeps it whole, and otherwise (not text, too long,
/// control characters) none, marked for [`LayoutRepairs::fonts_unread`].
fn de_element_font<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Font {
        Name(String),
        Other(serde::de::IgnoredAny),
    }
    match Option::<Font>::deserialize(d)? {
        None => return Ok(None),
        Some(Font::Name(name)) => {
            let given = name.trim();
            let kept = crate::symbology::font_name(given);
            if given.is_empty() || kept.as_deref() == Some(given) {
                return Ok(kept);
            }
        }
        Some(Font::Other(_)) => {}
    }
    FONT_UNREAD.set(true);
    Ok(None)
}

/// Whether a read left the element's font name unset, until [`Layout::clamp`] takes it. Not part
/// of the element's value: the element read is the one without it.
#[derive(Clone, Copy, Debug, Default)]
struct FontUnread(bool);

impl PartialEq for FontUnread {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The box drawn behind an element's content (#2257): its fill, an outline when it has a width,
/// rounded corners, and how far it reaches past the element's box on every side. The content is
/// drawn as without it, in the element's box.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Background {
    /// White unless given, as `layout.update`'s `{"background": {}}` makes it.
    #[serde(default = "white")]
    pub fill: Rgba,
    #[serde(default = "ink")]
    pub outline: Rgba,
    /// The outline's width in points; 0 (the default) draws none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub width: f64,
    /// The corners' radius, in millimetres.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub radius: f64,
    /// How far it reaches past the element's box on every side, in millimetres.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub padding: f64,
}

/// The widest a background's outline may be (points), as a rectangle's.
pub const MAX_BACKGROUND_WIDTH: f64 = 50.0;
/// The largest corner radius a background takes (mm), as a rectangle's.
pub const MAX_BACKGROUND_RADIUS: f64 = 50.0;
/// The farthest a background reaches past its element's box on each side (mm).
pub const MAX_BACKGROUND_PADDING: f64 = 50.0;

/// The farthest a layout element's shadow is moved either way, in millimetres: within a layer's
/// drop shadow's [`SHADOW_OFFSET_POINTS`](crate::effects::SHADOW_OFFSET_POINTS), which draws it.
pub const SHADOW_OFFSET_MM: f64 = 25.0;
/// The widest a layout element's shadow's blur is, in millimetres: within a layer's drop shadow's
/// [`SHADOW_BLUR_POINTS`](crate::effects::SHADOW_BLUR_POINTS).
pub const SHADOW_BLUR_MM: f64 = 12.0;

/// A soft shadow a layout element casts on what is under it (#3458): the element's shape moved
/// by (`dx`, `dy`) and blurred by `blur`, in millimetres on the page, painted in `color` at
/// `opacity`, drawn just under the element. A file's keys left out take the defaults.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    /// Across (right) and down, -[`SHADOW_OFFSET_MM`] to [`SHADOW_OFFSET_MM`].
    #[serde(default = "shadow_dx")]
    pub dx: f64,
    #[serde(default = "shadow_dy")]
    pub dy: f64,
    /// How far the edge spreads, 0 (a hard edge) to [`SHADOW_BLUR_MM`].
    #[serde(default = "shadow_blur")]
    pub blur: f64,
    /// Black unless given; a translucent one is drawn with its alpha times `opacity`.
    #[serde(default = "shadow_color")]
    pub color: Rgba,
    /// 0 to 1.
    #[serde(default = "shadow_opacity")]
    pub opacity: f64,
}

fn shadow_dx() -> f64 {
    1.5
}

fn shadow_dy() -> f64 {
    2.0
}

fn shadow_blur() -> f64 {
    3.0
}

fn shadow_color() -> Rgba {
    Rgba::rgb(0, 0, 0)
}

fn shadow_opacity() -> f64 {
    0.35
}

impl Default for Shadow {
    fn default() -> Self {
        Shadow { dx: shadow_dx(), dy: shadow_dy(), blur: shadow_blur(), color: shadow_color(), opacity: shadow_opacity() }
    }
}

impl Shadow {
    /// Why the settings can't be drawn as they are: an offset, a blur or an opacity outside its
    /// range, or not a number.
    pub fn check(&self) -> Result<(), String> {
        let lim = SHADOW_OFFSET_MM;
        if ![self.dx, self.dy].iter().all(|v| v.is_finite() && v.abs() <= lim) {
            return Err(format!("a shadow's dx and dy are -{lim} to {lim} millimetres"));
        }
        if !(self.blur.is_finite() && (0.0..=SHADOW_BLUR_MM).contains(&self.blur)) {
            return Err(format!("a shadow's blur is 0 to {SHADOW_BLUR_MM} millimetres"));
        }
        if !(self.opacity.is_finite() && (0.0..=1.0).contains(&self.opacity)) {
            return Err("a shadow's opacity is 0 to 1".into());
        }
        Ok(())
    }

    /// As it is drawn: each number held to its range, one that isn't a number at its default
    /// (a file edited by hand).
    pub fn drawn(&self) -> Shadow {
        let d = Shadow::default();
        let held = |v: f64, dv: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { dv };
        Shadow {
            dx: held(self.dx, d.dx, -SHADOW_OFFSET_MM, SHADOW_OFFSET_MM),
            dy: held(self.dy, d.dy, -SHADOW_OFFSET_MM, SHADOW_OFFSET_MM),
            blur: held(self.blur, d.blur, 0.0, SHADOW_BLUR_MM),
            color: self.color,
            opacity: held(self.opacity, d.opacity, 0.0, 1.0),
        }
    }

    /// The layer drop shadow that draws it, its millimetres in points (`PT_PER_MM` to one).
    pub fn in_points(&self) -> crate::effects::DropShadow {
        let s = self.drawn();
        crate::effects::DropShadow {
            dx: s.dx * PT_PER_MM,
            dy: s.dy * PT_PER_MM,
            blur: s.blur * PT_PER_MM,
            color: s.color,
            opacity: s.opacity,
        }
    }
}

impl Background {
    /// Filled with `fill`: no outline, square corners, no padding.
    pub fn filled(fill: Rgba) -> Background {
        Background { fill, outline: ink(), width: 0.0, radius: 0.0, padding: 0.0 }
    }

    /// Its numbers brought into range: finite, 0 or more, at most their limits.
    pub fn clamped(self) -> Background {
        let keep = |v: f64, max: f64| finite_or(v, 0.0).clamp(0.0, max);
        Background {
            width: keep(self.width, MAX_BACKGROUND_WIDTH),
            radius: keep(self.radius, MAX_BACKGROUND_RADIUS),
            padding: keep(self.padding, MAX_BACKGROUND_PADDING),
            ..self
        }
    }
}

impl Element {
    /// Whether a page point (mm) is on the element, turned as it is; with a background, on the
    /// background, padding included.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let (x, y) = self.unturn(x, y);
        let (bx, by, bw, bh) = self.background_box();
        x >= bx && x <= bx + bw && y >= by && y <= by + bh
    }

    /// The box its background fills (x, y, w, h in mm, unturned): its own box grown by the
    /// background's padding, or its own box when it has none.
    pub fn background_box(&self) -> (f64, f64, f64, f64) {
        let pad = self.background.map_or(0.0, |b| b.padding);
        (self.x - pad, self.y - pad, self.w + 2.0 * pad, self.h + 2.0 * pad)
    }

    /// Whether it draws the soft shadow it is given (#3458): a kind that casts one of its own shape
    /// ([`ElementKind::casts_shadow`]), or a text with a background, which casts the background's.
    pub fn casts_shadow(&self) -> bool {
        self.kind.casts_shadow() || (matches!(self.kind, ElementKind::Text { .. }) && self.background.is_some())
    }

    /// How far it is turned about its centre in all, in degrees clockwise (as RustGIS counts a
    /// turn): a text's own `rotation` with the element's [`rotation`](Element::rotation), which
    /// ARutGIS keeps anticlockwise and which turns every kind of element but a line; 0 for a line.
    /// [`turned`](Element::turned) is the same turn anticlockwise.
    pub fn rotation(&self) -> f64 {
        if self.kind.turns() { normalize_rotation(-self.turned()) + 0.0 } else { 0.0 }
    }

    /// A text's own `rotation`, in degrees clockwise (#1763); 0 for any other element.
    fn text_rotation(&self) -> f64 {
        match self.kind {
            ElementKind::Text { rotation, .. } => rotation,
            _ => 0.0,
        }
    }

    /// Turns it to `degrees` clockwise in all ([`Element::rotation`]): a text keeps the turn on
    /// itself, any other element but a line in its own (anticlockwise) `rotation`; a line doesn't
    /// turn.
    pub fn set_rotation(&mut self, degrees: f64) {
        let turns = self.kind.turns();
        match &mut self.kind {
            ElementKind::Text { rotation: own, .. } => {
                *own = rotation(degrees);
                self.rotation = 0.0;
            }
            _ if turns => self.rotation = rotation(-degrees) + 0.0,
            _ => {}
        }
    }

    /// How far the element is turned in all, in degrees anticlockwise: by its own `rotation`
    /// and, a text, by the turn kept on the text (clockwise).
    pub fn turned(&self) -> f64 {
        let text = self.text_rotation();
        if text == 0.0 { self.rotation } else { normalize_rotation(self.rotation - text) }
    }

    /// Gives its box a new size (mm), within what an element's side can be, its top left corner
    /// staying where it is drawn, turned or not.
    pub fn resize_from_corner(&mut self, w: f64, h: f64) {
        let (w, h) = (element_side(w), element_side(h));
        let (sin, cos) = self.rotation().to_radians().sin_cos();
        let (dw, dh) = ((w - self.w) / 2.0, (h - self.h) / 2.0);
        self.x += dw * cos - dh * sin - dw;
        self.y += dw * sin + dh * cos - dh;
        (self.w, self.h) = (w, h);
    }

    /// How wide its box can be (mm) on a page of `page` (width, height), its top left corner kept
    /// where it is drawn and both its top and bottom edges ending on the page.
    pub fn width_within(&self, page: (f64, f64)) -> f64 {
        let (sin, cos) = self.rotation().to_radians().sin_cos();
        let (cx, cy) = (self.x + self.w / 2.0, self.y + self.h / 2.0);
        // Where its left corners are drawn, and how far each runs along its top edge to the page's.
        let to_edge = |at: f64, along: f64, side: f64| match along {
            a if a > 1e-9 => (side - at) / a,
            a if a < -1e-9 => -at / a,
            _ => f64::INFINITY,
        };
        [-self.h / 2.0, self.h / 2.0]
            .into_iter()
            .map(|v| {
                let (px, py) = (cx - self.w / 2.0 * cos - v * sin, cy - self.w / 2.0 * sin + v * cos);
                to_edge(px, cos, page.0).min(to_edge(py, sin, page.1))
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// [`unturn`](Element::unturn), by the name RustGIS's own code calls it.
    pub fn unturned(&self, x: f64, y: f64) -> (f64, f64) {
        self.unturn(x, y)
    }

    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// A page point (mm) turned back by the element's rotation about its centre: where it is
    /// on the element's own, unturned box.
    pub fn unturn(&self, x: f64, y: f64) -> (f64, f64) {
        turn((x, y), self.center(), -self.turned())
    }

    /// The corners of the element on the page, turned as it is: top-left, top-right,
    /// bottom-right, bottom-left of its own box.
    pub fn corners(&self) -> [(f64, f64); 4] {
        let c = self.center();
        [(self.x, self.y), (self.x + self.w, self.y), (self.x + self.w, self.y + self.h), (self.x, self.y + self.h)]
            .map(|p| turn(p, c, self.turned()))
    }

    /// The box (x, y, w, h, in mm) the element covers on the page, turned as it is.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        if self.turned() == 0.0 {
            return (self.x, self.y, self.w, self.h);
        }
        let k = self.corners();
        let (x0, x1) = k.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (y0, y1) = k.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        (x0, y0, x1 - x0, y1 - y0)
    }

    /// The axis-aligned box (x, y, w, h in mm) covering what [`Element::contains`] hits:
    /// its background box turned about its centre as it is drawn.
    fn hit_bounds(&self) -> (f64, f64, f64, f64) {
        let (bx, by, bw, bh) = self.background_box();
        if self.rotation() == 0.0 {
            return (bx, by, bw, bh);
        }
        let (sin, cos) = self.rotation().to_radians().sin_cos();
        let (w, h) = (bw * cos.abs() + bh * sin.abs(), bw * sin.abs() + bh * cos.abs());
        (bx + (bw - w) / 2.0, by + (bh - h) / 2.0, w, h)
    }
}

/// Whether `e` is an unrotated rectangle with no fill of its own or on its background:
/// a border such as a page neatline or frame.
fn is_hollow_border(e: &Element) -> bool {
    matches!(e.kind, ElementKind::Rectangle { fill, .. } if fill.a() == 0)
        && e.background.is_none_or(|b| b.fill.a() == 0)
        && e.rotation() == 0.0
}

/// Whether `outer` (an unrotated hollow border) encloses `inner`'s hit box with strictly more
/// room on at least one side, so clicks inside `inner` pick `inner` while `outer` stays
/// selectable along its own border.
fn encloses(outer: &Element, inner: &Element) -> bool {
    let (ox, oy, ow, oh) = outer.background_box();
    let (ix, iy, iw, ih) = inner.hit_bounds();
    let (ox1, oy1) = (ox + ow, oy + oh);
    let (ix1, iy1) = (ix + iw, iy + ih);
    ox <= ix && oy <= iy && ix1 <= ox1 && iy1 <= oy1 && (ox < ix || oy < iy || ix1 < ox1 || iy1 < oy1)
}

/// `base`, or `base 2`, `base 3`… while `taken`, kept to `max` characters.
pub fn numbered_within(base: &str, max: usize, taken: impl Fn(&str) -> bool) -> String {
    let base: String = base.chars().take(max).collect();
    let mut name = base.clone();
    let mut k = 1u64;
    while taken(&name) {
        k += 1;
        let suffix = format!(" {k}");
        name = base.chars().take(max.saturating_sub(suffix.len())).chain(suffix.chars()).collect();
    }
    name
}

/// A side of an element's box (mm) held within what one can be.
fn element_side(mm: f64) -> f64 {
    finite_or(mm, 1.0).clamp(MIN_ELEMENT_MM, 5000.0)
}

/// `p` turned `degrees` anticlockwise (as it looks on the page, whose y runs down) about `c`.
pub fn turn(p: (f64, f64), c: (f64, f64), degrees: f64) -> (f64, f64) {
    if degrees == 0.0 {
        return p;
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    (c.0 + dx * cos + dy * sin, c.1 - dx * sin + dy * cos)
}

/// A rotation in degrees within -180 to 180 (a whole turn is none), or 0 when not a number.
pub fn normalize_rotation(degrees: f64) -> f64 {
    if !degrees.is_finite() {
        return 0.0;
    }
    let a = (degrees + 180.0).rem_euclid(360.0) - 180.0;
    // -180 and 180 are the same turn: kept as 180.
    if a <= -180.0 + 1e-9 { 180.0 } else { a }
}

/// An angle in degrees as a text's own `rotation` keeps it: within -180..=180 (450 is 90, 270 is
/// -90), 0 when it isn't a number.
pub fn rotation(degrees: f64) -> f64 {
    if !degrees.is_finite() {
        return 0.0;
    }
    let a = degrees.rem_euclid(360.0);
    // `rem_euclid` of a tiny negative angle can round to 360 itself.
    if a > 180.0 { a - 360.0 } else { a }
}

/// How [`Layout::align`] lines elements up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    /// The same space between each, left to right.
    DistributeH,
    /// The same space between each, top to bottom.
    DistributeV,
    /// As wide, as high, or as large as the first.
    SameWidth,
    SameHeight,
    SameSize,
}

impl Align {
    pub const ALL: [Align; 11] = [
        Align::Left,
        Align::Center,
        Align::Right,
        Align::Top,
        Align::Middle,
        Align::Bottom,
        Align::DistributeH,
        Align::DistributeV,
        Align::SameWidth,
        Align::SameHeight,
        Align::SameSize,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Top => "top",
            Align::Middle => "middle",
            Align::Bottom => "bottom",
            Align::DistributeH => "distributeHorizontally",
            Align::DistributeV => "distributeVertically",
            Align::SameWidth => "sameWidth",
            Align::SameHeight => "sameHeight",
            Align::SameSize => "sameSize",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Align::Left => "Align Left",
            Align::Center => "Align Center",
            Align::Right => "Align Right",
            Align::Top => "Align Top",
            Align::Middle => "Align Middle",
            Align::Bottom => "Align Bottom",
            Align::DistributeH => "Distribute Horizontally",
            Align::DistributeV => "Distribute Vertically",
            Align::SameWidth => "Same Width",
            Align::SameHeight => "Same Height",
            Align::SameSize => "Same Size",
        }
    }

    pub fn from_name(s: &str) -> Option<Align> {
        Align::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }

    /// Whether it needs more than one element (lining one up takes the page instead) or, to
    /// distribute, more than two.
    pub fn least(self) -> usize {
        match self {
            Align::DistributeH | Align::DistributeV => 3,
            Align::SameWidth | Align::SameHeight | Align::SameSize => 2,
            _ => 1,
        }
    }
}

/// A map series: one page per feature of an index layer, the main frame zoomed to each.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MapSeries {
    /// The frame that follows the pages.
    pub frame: u32,
    /// The index layer, in the frame's map.
    pub layer: String,
    /// The field naming each page (`{pageName}`); the row number when empty.
    #[serde(default)]
    pub name_field: String,
    /// Space around each page's feature, as a fraction of its extent.
    #[serde(default = "margin")]
    pub margin: f64,
    /// The page shown (0-based row of the index layer).
    #[serde(default)]
    pub page: usize,
}

/// What a map series' frame shows of a page's feature extent `e` (longitude/latitude): it with
/// `margin` of its width and height on each side. A lone point, which has no size to take a
/// margin of, gets 0.01° around it; a feature of any size gets its margin alone, however small it
/// is.
pub fn series_extent(e: &rustgis_geom::Extent, margin: f64) -> rustgis_geom::Extent {
    let point = e.width() <= 0.0 && e.height() <= 0.0;
    e.padded(margin, if point { 0.01 } else { 0.0 })
}

/// What a map series' frame shows of page `row` of its index `layer`, in the map coordinates of
/// `flat`, for [`fit_scale_plane_exact`] (#4496): the box round the feature as the map draws it
/// ([`crate::projection::Flat::held`]), with `margin` of its width and height on each side, so a
/// margin of 0 fits the feature edge to edge. Of a feature partly past what the map's projection
/// shows (beyond an orthographic map's horizon), the part it shows; of one with places that
/// can't be given in longitude/latitude, the box round the places that can, drawn on the map. A
/// lone point, which has no size to take a margin of, gets 0.01° round it ([`series_extent`]).
/// Empty for a feature without geometry, or one none of whose places the map shows, so the frame
/// stays.
///
/// A page step runs on the UI thread (`layout.seriesPage`), so what converts places here is
/// bounded. It reads the feature's places in the layer's own system without converting them, to
/// take their box and count them, as drawing the page reads them. On a map in another system it
/// converts them only up to [`SERIES_DRAWN_MAX_VERTICES`]. A larger feature is fitted by the box
/// round it in its own system, converted as a box to longitude/latitude and drawn on the map: more
/// room round it than its places need, the more so for a diagonal or curved feature, said by
/// [`SeriesPlane::boxed`] so the caller can report it.
pub fn series_plane(layer: &Layer, flat: &crate::projection::Flat, row: usize, margin: f64) -> SeriesPlane {
    let exact = |extent| SeriesPlane { extent, boxed: false };
    let Some(g) = layer.dataset.features.geometry(row) else { return exact(rustgis_geom::Extent::EMPTY) };
    // The box round it in the layer's own system: no place converted.
    let own = g.extent();
    if own.is_empty() {
        return exact(rustgis_geom::Extent::EMPTY);
    }
    let finite = |e: &rustgis_geom::Extent| !e.is_empty() && [e.min_x, e.min_y, e.max_x, e.max_y].iter().all(|v| v.is_finite());
    let held = flat.held(layer.dataset.coord_crs()).ok();
    // On a map in the layer's own system the feature is drawn as it is: its box.
    if held.as_ref().is_some_and(|h| h.is_identity()) && finite(&own) {
        return exact(if own.width() <= 0.0 && own.height() <= 0.0 {
            flat.extent(&series_extent(&layer.dataset.extent_to_lonlat(&own), margin))
        } else {
            own.padded(margin, 0.0)
        });
    }
    let few = g.coord_count() <= SERIES_DRAWN_MAX_VERTICES;
    // Its places in longitude/latitude, converted one by one while there are few; past that, the
    // box round them in its own system converted as a box.
    let lonlat = || {
        if few { layer.dataset.lonlat_extent_of(std::iter::once(g)) } else { layer.dataset.extent_to_lonlat(&own) }
    };
    // A lone place (all of a feature's places at one point) converts exactly as a box, where the
    // map shows the place itself: its pad alone, past the map's edge, isn't it.
    if own.width() <= 0.0 && own.height() <= 0.0 {
        let at = lonlat();
        let shown = !at.is_empty() && flat.forward_checked(Coord::new(at.min_x, at.min_y)).is_some();
        return exact(if shown { flat.extent(&series_extent(&at, margin)) } else { rustgis_geom::Extent::EMPTY });
    }
    // As the map draws it, every place converted: the places it shows. None shown is nothing to
    // fit (the frame stays, said by the caller), not the box round places it doesn't show.
    if let Some(held) = held.filter(|_| few) {
        let (drawn, lost) = held.geometry(g);
        if !lost {
            let e = drawn.extent();
            return exact(if finite(&e) { e.padded(margin, 0.0) } else { rustgis_geom::Extent::EMPTY });
        }
    }
    // Past the bound, a place that couldn't be converted, or a system the map can't hold: the box
    // round its places, converted as a box.
    let extent = flat.extent(&lonlat()).padded(margin, 0.0);
    // Fitted by a box, not by the places drawn: said by the caller (`approximated.series-fit`).
    SeriesPlane { boxed: !extent.is_empty(), extent }
}

/// What [`series_plane`] gives: the extent a series frame fits, and whether the feature was fitted
/// by the box round it, converted as a box (`approximated.series-fit`): past
/// [`SERIES_DRAWN_MAX_VERTICES`], or with a place the map couldn't convert.
#[derive(Clone, Copy, Debug)]
pub struct SeriesPlane {
    /// In the map's coordinates, with the margin; empty when the map can't place the feature.
    pub extent: rustgis_geom::Extent,
    /// Fitted by the converted box round the feature, not by its places as the map draws them.
    pub boxed: bool,
}

/// The most places of a page's feature [`series_plane`] converts onto a map in another system to
/// fit it as drawn, on the UI thread. Past it, the box round the feature, converted as a box.
pub const SERIES_DRAWN_MAX_VERTICES: usize = 20_000;

/// The index layer currently cannot resolve map series rows.
#[derive(Clone, Debug)]
pub struct IncompleteSeriesIndex<'a> {
    pub layer: &'a str,
    pub source_error: Option<String>,
}

pub const INCOMPLETE_SERIES_INDEX: &str = "Map series index layer '{layer}' is read in place. Use Load All Features (layer.loadAll).";

impl From<IncompleteSeriesIndex<'_>> for String {
    /// Keeps the source failure and its repair advice when the index could not be read.
    fn from(error: IncompleteSeriesIndex<'_>) -> Self {
        match error.source_error {
            Some(cause) => format!("Map series index layer '{}': {cause}", error.layer),
            None => INCOMPLETE_SERIES_INDEX.replace("{layer}", error.layer),
        }
    }
}

/// A map series needs the whole index, even when its current page is in the window.
pub fn require_series_index(layer: &Layer) -> Result<(), IncompleteSeriesIndex<'_>> {
    if let Some(source_error) = layer.source.as_ref().and_then(|source| source.read_error()) {
        return Err(IncompleteSeriesIndex { layer: &layer.name, source_error: Some(source_error) });
    }
    let whole = layer
        .source
        .as_ref()
        .map_or(!layer.dataset.windowed, |source| source.window().is_some_and(|w| w.whole && w.kept == layer.dataset.features.len()));
    whole.then_some(()).ok_or(IncompleteSeriesIndex { layer: &layer.name, source_error: None })
}

/// A series row's name, or its one-based row number when the field is missing, null or blank.
pub fn series_page_name(layer: &Layer, fi: Option<usize>, row: usize) -> String {
    fi.map(|i| layer.dataset.value(row, i))
        .filter(|v| !v.is_null())
        .map(|v| v.to_string())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| (row + 1).to_string())
}

fn margin() -> f64 {
    0.1
}

/// Most guides a layout keeps in each direction.
pub const MAX_GUIDES: usize = 64;

/// Ruler guides for lining elements up: never printed or exported.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Guides {
    /// Vertical guides, at these distances from the page's left edge (mm).
    #[serde(default)]
    pub x: Vec<f64>,
    /// Horizontal guides, at these distances from the page's top edge (mm).
    #[serde(default)]
    pub y: Vec<f64>,
}

impl Guides {
    pub fn is_empty(&self) -> bool {
        self.x.is_empty() && self.y.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub elements: Vec<Element>,
    #[serde(default)]
    pub series: Option<MapSeries>,
    #[serde(default, skip_serializing_if = "Guides::is_empty")]
    pub guides: Guides,
    /// Numbers its surrounds print (graticule, scale bar and colorbar labels, `{scale}`) take a
    /// decimal comma and a point between thousands (`0,05`, `1:6.300.000`), as maps in Portuguese,
    /// Spanish, French or German do; off, the other way round. A legend's Graduated Colors,
    /// Proportional Symbols and size-by numbers, written without thousands separators, take the
    /// decimal comma only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub decimal_comma: bool,
    /// Its texts' `{date}` reads day first, `04/12/2026`, as Portuguese and Spanish sheets write it
    /// (#3740); off, `2026-12-04`. Left out when off, so layouts saved before keep their bytes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub day_first_date: bool,
    /// The page's colour, painted under every element (#2855); none, white. Always opaque: a
    /// page has nothing under it to show through, so a translucent one in a hand-edited file is
    /// read as it looks on white paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper: Option<Rgba>,
    #[serde(default)]
    next_id: u32,
    /// Process-local identity, kept by undo snapshots but never stored in a project.
    #[serde(skip)]
    instance: Instance,
}

/// Identifies a live layout, whatever its name or place among the project's layouts (#2802), or
/// one of a frame's grids or section lines (#4353). Not part of the value: values that differ only
/// by it are equal and print alike.
#[derive(Clone, Copy)]
pub struct Instance(u64);

impl std::fmt::Debug for Instance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Instance")
    }
}

impl Instance {
    /// The number that tells a layout, a grid or a section line apart. A copy of a frame keeps its
    /// grids' and lines' numbers, so theirs are compared only within one frame.
    pub fn id(self) -> u64 {
        self.0
    }
}

impl Default for Instance {
    fn default() -> Self {
        Instance(crate::next_layer_instance())
    }
}

impl PartialEq for Instance {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Layout {
    /// Identifies this live layout, whatever its name or place among the project's layouts.
    pub fn instance_id(&self) -> u64 {
        self.instance.0
    }

    /// Starts a distinct live layout after copying one. Undo snapshots keep the original identity.
    pub fn renew_instance_id(&mut self) {
        self.instance = Instance::default();
    }

    /// Resolves the index layer and optional page-name column, refusing a partial index.
    pub fn series_index<'a>(&self, maps: &'a [Map]) -> Result<Option<(&'a Layer, Option<usize>)>, IncompleteSeriesIndex<'a>> {
        let find = || {
            let series = self.series.as_ref()?;
            let ElementKind::MapFrame { map, .. } = &self.element(series.frame)?.kind else { return None };
            let layer = maps.iter().find(|m| m.name.eq_ignore_ascii_case(map))?.layer_by_name(&series.layer)?;
            Some((layer, layer.dataset.field_index(&series.name_field)))
        };
        let Some((layer, field)) = find() else { return Ok(None) };
        require_series_index(layer)?;
        Ok(Some((layer, field)))
    }

    pub fn new(name: impl Into<String>, width: f64, height: f64) -> Self {
        Layout {
            name: name.into(),
            width,
            height,
            elements: Vec::new(),
            series: None,
            guides: Guides::default(),
            decimal_comma: false,
            day_first_date: false,
            paper: None,
            next_id: 1,
            instance: Instance::default(),
        }
    }

    /// The ids of the elements named `name`, ignoring ASCII case: one, but for a project saved
    /// before names were each element's own.
    pub fn named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = u32> + 'a {
        self.elements.iter().filter(move |e| e.name.eq_ignore_ascii_case(name)).map(|e| e.id)
    }

    /// Adds an element and returns its id. A name another element has is numbered.
    pub fn add(&mut self, name: impl Into<String>, (x, y, w, h): (f64, f64, f64, f64), kind: ElementKind) -> u32 {
        let id = self.next_id.max(self.elements.iter().map(|e| e.id).max().unwrap_or(0).saturating_add(1));
        self.next_id = id.saturating_add(1);
        // Templates on tiny pages can compute sizes near zero.
        let (w, h) = (element_side(w), element_side(h));
        // Read once, as a run of same-named adds tries as many numbers as there are elements.
        let taken: std::collections::HashSet<String> = self.elements.iter().map(|e| e.name.to_ascii_lowercase()).collect();
        // Kept within the length a load keeps.
        let name = numbered_within(&name.into(), 200, |n| taken.contains(&n.to_ascii_lowercase()));
        self.elements.push(Element {
            id,
            name,
            x,
            y,
            w,
            h,
            visible: true,
            locked: false,
            rotation: 0.0,
            group: None,
            background: None,
            anchor: None,
            shadow: None,
            kind,
            font_unread: FontUnread::default(),
        });
        id
    }

    pub fn element(&self, id: u32) -> Option<&Element> {
        self.elements.iter().find(|e| e.id == id)
    }
    pub fn element_mut(&mut self, id: u32) -> Option<&mut Element> {
        self.elements.iter_mut().find(|e| e.id == id)
    }

    /// Whether a map frame of the layout leaves layers of its map out (`exclude`): what a project
    /// holding it requires of its reader (`frame-layers`).
    pub fn leaves_layers_out(&self) -> bool {
        self.elements.iter().any(|e| matches!(&e.kind, ElementKind::MapFrame { exclude, .. } if !exclude.is_empty()))
    }

    /// The text of a layout file (`.rgislayout`): `{"format", "layout", "width"}`, the layout one
    /// level down.
    ///
    /// ARutGIS 0.6.2 and 0.6.3 refuse a format ([`FILE_FORMAT`]) newer than they read. RustGIS
    /// before them reads a layout file without looking at its format, and would save the layout
    /// again without what it didn't know. Written this way it finds no layout at the top and
    /// refuses the file, giving `width` (a sentence where it expects a number) as its reason.
    pub fn to_file(&self) -> serde_json::Result<String> {
        self.to_file_as(self.file_format(), &[])
    }

    /// [`Layout::to_file`] of the given `format`: a newer one than [`Layout::file_format`] for a
    /// layout holding what only the engine tells apart (what RustGIS 0.9 brought, written as
    /// [`FILE_FORMAT`]), with what it `requires` of its reader by name (the project capabilities),
    /// so a version that reads the format but not one of them refuses the file rather than reading
    /// past it.
    pub fn to_file_as(&self, format: u32, requires: &[&str]) -> serde_json::Result<String> {
        #[derive(Serialize)]
        struct Nested<'a> {
            format: u32,
            #[serde(skip_serializing_if = "<[_]>::is_empty")]
            requires: &'a [&'a str],
            layout: &'a Layout,
            width: &'static str,
        }
        serde_json::to_string_pretty(&Nested { format, requires, layout: self, width: NEEDS_NEWER })
    }

    /// The format its layout file is written as, of what this crate tells apart:
    /// [`RUSTGIS_0_8_FILE_FORMAT`] when it holds what ARutGIS before 0.8.0 doesn't know
    /// ([`Layout::uses_rustgis_0_8`]), [`FRAME_LABELS_FILE_FORMAT`] when a map frame chooses its
    /// layers' labels, which ARutGIS before 0.7.6 doesn't know, else [`PLAIN_FILE_FORMAT`], which
    /// 0.7.0 on reads. What RustGIS 0.9 brought the engine finds, and writes as [`FILE_FORMAT`].
    pub fn file_format(&self) -> u32 {
        if self.uses_rustgis_0_8() {
            RUSTGIS_0_8_FILE_FORMAT
        } else if self.chooses_frame_labels() {
            FRAME_LABELS_FILE_FORMAT
        } else {
            PLAIN_FILE_FORMAT
        }
    }

    /// Whether it holds what ARutGIS took in from RustGIS 0.8 (the project capabilities
    /// `layout-element-background`, `-ink`, `-wrap`, `layout-chart-*`, `layout-frame-border` and
    /// `layout-text-size`): what ARutGIS 0.7.6 reads past in a layout file, and would save the
    /// layout without.
    pub fn uses_rustgis_0_8(&self) -> bool {
        self.elements.iter().any(|e| {
            let k = &e.kind;
            e.background.is_some()
                || k.ink().is_some()
                || matches!(k, ElementKind::Text { wrap: true, .. })
                || k.chart_uses_data_options()
                || k.chart_uses_look_options()
                || k.chart_uses_classes()
                || k.chart_uses_stack()
                || k.has_custom_border()
                || k.has_custom_text_size()
        })
    }

    /// Whether a map frame draws or leaves out some layer's labels whatever its map does, which
    /// a project holding it requires of its reader (`frame-labels`).
    pub fn chooses_frame_labels(&self) -> bool {
        self.elements.iter().any(|e| matches!(&e.kind, ElementKind::MapFrame { frame_labels, .. } if !frame_labels.is_empty()))
    }

    /// The layers map frame `frame` labels or leaves unlabelled whatever its map does, by name.
    pub fn frame_labels(&self, frame: u32) -> Option<&BTreeMap<String, bool>> {
        match self.element(frame).map(|e| &e.kind) {
            Some(ElementKind::MapFrame { frame_labels, .. }) => Some(frame_labels),
            _ => None,
        }
    }

    /// The layout in a layout file's text: one level down, as [`Layout::to_file`] writes it, or
    /// the layout itself, as RustGIS and ARutGIS before 0.7.0 wrote one. Whether this version
    /// reads the file's format is the caller's to check first.
    pub fn from_file(text: &str) -> serde_json::Result<Layout> {
        #[derive(Deserialize)]
        struct Nested {
            layout: Layout,
        }
        if Self::file_is_nested(text) {
            return Ok(serde_json::from_str::<Nested>(text)?.layout);
        }
        serde_json::from_str(text)
    }

    /// Whether a layout file's text holds its layout one level down, as [`Layout::to_file`]
    /// writes it: ARutGIS's own, its format counted as [`FILE_FORMAT`] is. Otherwise it is the
    /// layout itself, as RustGIS writes one, of the format RustGIS's files share.
    pub fn file_is_nested(text: &str) -> bool {
        #[derive(Deserialize)]
        struct Head {
            #[serde(default)]
            layout: Option<serde::de::IgnoredAny>,
        }
        text.trim_start().starts_with('{') && serde_json::from_str::<Head>(text).is_ok_and(|h| h.layout.is_some())
    }

    /// The layers map frame `frame` doesn't draw, by name.
    pub fn frame_exclude(&self, frame: u32) -> &[String] {
        match self.element(frame).map(|e| &e.kind) {
            Some(ElementKind::MapFrame { exclude, .. }) => exclude,
            _ => &[],
        }
    }

    /// What a legend of map frame `frame` leaves out: its own `exclude`, and the layers its frame
    /// doesn't draw (a legend lists what its frame shows).
    pub fn legend_exclude<'a>(&'a self, frame: u32, exclude: &'a [String]) -> std::borrow::Cow<'a, [String]> {
        let hidden = self.frame_exclude(frame);
        if hidden.is_empty() {
            return exclude.into();
        }
        let mut all = exclude.to_vec();
        all.extend(hidden.iter().filter(|h| !exclude.iter().any(|x| x.eq_ignore_ascii_case(h))).cloned());
        all.into()
    }

    /// The first map frame.
    pub fn first_frame(&self) -> Option<u32> {
        self.elements.iter().find(|e| matches!(e.kind, ElementKind::MapFrame { .. })).map(|e| e.id)
    }

    /// The topmost element at a page point (mm). An unrotated, unfilled rectangle that encloses
    /// what lies beneath it (such as a page frame or neatline) lets clicks through to that
    /// enclosed element while remaining selectable along its own border (#5858).
    pub fn hit(&self, x: f64, y: f64) -> Option<u32> {
        let mut best: Option<&Element> = None;
        for e in &self.elements {
            if !e.visible || !e.contains(x, y) {
                continue;
            }
            if is_hollow_border(e) && best.is_some_and(|under| encloses(e, under)) {
                continue;
            }
            best = Some(e);
        }
        best.map(|e| e.id)
    }

    /// Where element `id` is drawn among the others, and how many there are: 0 is drawn first,
    /// under the rest, and the last over them.
    pub fn draw_order(&self, id: u32) -> Option<(usize, usize)> {
        Some((self.elements.iter().position(|e| e.id == id)?, self.elements.len()))
    }

    /// Moves element `id` in the drawing order: over every other, one place up, one down, or
    /// under every other. Its new place, or None when there's no such element.
    pub fn arrange(&mut self, id: u32, to: Arrange) -> Option<usize> {
        let (i, n) = self.draw_order(id)?;
        let last = n - 1;
        let j = match to {
            Arrange::Front => last,
            Arrange::Forward => (i + 1).min(last),
            Arrange::Backward => i.saturating_sub(1),
            Arrange::Back => 0,
        };
        let e = self.elements.remove(i);
        self.elements.insert(j, e);
        Some(j)
    }

    /// The locked element that removing `id` would take with it: the element itself, or one of
    /// the surrounds that belong to it.
    pub fn locked_in_removal(&self, id: u32) -> Option<&Element> {
        self.elements.iter().find(|e| e.locked && (e.id == id || e.kind.frame() == Some(id)))
    }

    /// Removes an element and the surrounds that belong to it.
    pub fn remove(&mut self, id: u32) -> bool {
        let before = self.elements.len();
        self.elements.retain(|e| e.id != id && e.kind.frame() != Some(id));
        for e in &mut self.elements {
            // An anchor to the frame goes; the element keeps the place its box was set at.
            if e.anchor.is_some_and(|a| a.frame == id) {
                e.anchor = None;
            }
            let mut indicators = e.kind.extent_indicators();
            if indicators.iter().any(|i| i.of == id) {
                indicators.retain(|i| i.of != id);
                e.kind.set_extent_indicators(indicators);
            }
        }
        if self.series.as_ref().is_some_and(|s| s.frame == id) {
            self.series = None;
        }
        self.elements.len() != before
    }

    /// Each map frame's box (x, y, w, h in mm), by its id.
    fn frame_boxes(&self) -> BTreeMap<u32, (f64, f64, f64, f64)> {
        let frames = self.elements.iter().filter(|e| matches!(e.kind, ElementKind::MapFrame { .. }));
        frames.map(|e| (e.id, (e.x, e.y, e.w, e.h))).collect()
    }

    /// Puts each profile beside its frame (#2863), as [`Profile::rect`] lays it, after the frame
    /// was moved or resized, or the profile's side, gap or thickness changed. How many moved.
    pub fn fit_profiles(&mut self) -> usize {
        let boxes = self.frame_boxes();
        let mut moved = 0;
        for e in &mut self.elements {
            if let ElementKind::Profile(p) = &e.kind
                && let Some(frame) = boxes.get(&p.frame)
            {
                let (x, y, w, h) = p.rect(*frame);
                if (e.x, e.y, e.w, e.h) != (x, y, w, h) {
                    (e.x, e.y, e.w, e.h) = (x, y, w, h);
                    moved += 1;
                }
            }
        }
        moved
    }

    /// The elements that go with `id` when it is picked: its group's, in drawing order, else
    /// itself alone.
    pub fn members(&self, id: u32) -> Vec<u32> {
        match self.element(id).and_then(|e| e.group) {
            Some(g) => self.elements.iter().filter(|e| e.group == Some(g)).map(|e| e.id).collect(),
            None => self.element(id).map(|e| vec![e.id]).unwrap_or_default(),
        }
    }

    /// `ids` with every element grouped with any of them, each once, in drawing order.
    pub fn with_groups(&self, ids: &[u32]) -> Vec<u32> {
        let groups: std::collections::HashSet<u32> = ids.iter().filter_map(|id| self.element(*id)?.group).collect();
        self.elements.iter().filter(|e| ids.contains(&e.id) || e.group.is_some_and(|g| groups.contains(&g))).map(|e| e.id).collect()
    }

    /// Puts the elements (two or more) in a new group, out of any they were in: its number.
    pub fn group(&mut self, ids: &[u32]) -> Option<u32> {
        let ids = self.with_groups(ids);
        if ids.len() < 2 {
            return None;
        }
        let g = self.elements.iter().filter_map(|e| e.group).max().unwrap_or(0).saturating_add(1);
        for e in self.elements.iter_mut().filter(|e| ids.contains(&e.id)) {
            e.group = Some(g);
        }
        Some(g)
    }

    /// Takes the elements, and every element grouped with them, out of their groups: how many
    /// were in one.
    pub fn ungroup(&mut self, ids: &[u32]) -> usize {
        let ids = self.with_groups(ids);
        let mut n = 0;
        for e in self.elements.iter_mut().filter(|e| ids.contains(&e.id)) {
            n += usize::from(e.group.take().is_some());
        }
        n
    }

    /// Lines the elements up, or spaces or sizes them alike, by the boxes they cover on the page
    /// (turned ones by their turned box). Lined up, one element goes by the page, more by the
    /// box around them all, or by the page when `page`. Sizing goes by the first. The elements
    /// moved or sized.
    pub fn align(&mut self, ids: &[u32], how: Align, page: bool) -> Vec<u32> {
        let items: Vec<(u32, (f64, f64, f64, f64))> = ids.iter().filter_map(|id| self.element(*id)).map(|e| (e.id, e.bounds())).collect();
        if items.len() < how.least() {
            return Vec::new();
        }
        let (x0, y0, x1, y1) = if page || items.len() == 1 {
            (0.0, 0.0, self.width, self.height)
        } else {
            items.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |a, (_, (x, y, w, h))| {
                (a.0.min(*x), a.1.min(*y), a.2.max(x + w), a.3.max(y + h))
            })
        };
        // Each element's move (dx, dy) or new size (w, h).
        let mut moves: Vec<(u32, f64, f64)> = Vec::new();
        let mut sizes: Vec<(u32, Option<f64>, Option<f64>)> = Vec::new();
        match how {
            Align::Left => moves = items.iter().map(|(id, b)| (*id, x0 - b.0, 0.0)).collect(),
            Align::Center => moves = items.iter().map(|(id, b)| (*id, (x0 + x1) / 2.0 - (b.0 + b.2 / 2.0), 0.0)).collect(),
            Align::Right => moves = items.iter().map(|(id, b)| (*id, x1 - (b.0 + b.2), 0.0)).collect(),
            Align::Top => moves = items.iter().map(|(id, b)| (*id, 0.0, y0 - b.1)).collect(),
            Align::Middle => moves = items.iter().map(|(id, b)| (*id, 0.0, (y0 + y1) / 2.0 - (b.1 + b.3 / 2.0))).collect(),
            Align::Bottom => moves = items.iter().map(|(id, b)| (*id, 0.0, y1 - (b.1 + b.3))).collect(),
            Align::DistributeH | Align::DistributeV => {
                let across = how == Align::DistributeH;
                let at = |b: &(f64, f64, f64, f64)| if across { (b.0, b.2) } else { (b.1, b.3) };
                let mut sorted = items.clone();
                sorted.sort_by(|a, b| {
                    let (pa, sa) = at(&a.1);
                    let (pb, sb) = at(&b.1);
                    (pa + sa / 2.0).total_cmp(&(pb + sb / 2.0))
                });
                // The first and last stay; the rest are spaced evenly between them.
                let (start, _) = at(&sorted[0].1);
                let (last, last_size) = at(&sorted[sorted.len() - 1].1);
                let total: f64 = sorted.iter().map(|(_, b)| at(b).1).sum();
                let gap = ((last + last_size) - start - total) / (sorted.len() - 1) as f64;
                let mut pos = start;
                for (id, b) in &sorted {
                    let (p, size) = at(b);
                    moves.push(if across { (*id, pos - p, 0.0) } else { (*id, 0.0, pos - p) });
                    pos += size + gap;
                }
            }
            Align::SameWidth | Align::SameHeight | Align::SameSize => {
                let Some(first) = self.element(items[0].0) else { return Vec::new() };
                let (w, h) = (first.w, first.h);
                let (sw, sh) = (how != Align::SameHeight, how != Align::SameWidth);
                sizes = items[1..].iter().map(|(id, _)| (*id, sw.then_some(w), sh.then_some(h))).collect();
            }
        }
        let mut changed = Vec::new();
        for (id, dx, dy) in moves {
            if (dx.abs() > 1e-9 || dy.abs() > 1e-9)
                && let Some(e) = self.element_mut(id)
            {
                e.x = (e.x + dx).clamp(-5000.0, 5000.0);
                e.y = (e.y + dy).clamp(-5000.0, 5000.0);
                changed.push(id);
            }
        }
        for (id, w, h) in sizes {
            if let Some(e) = self.element_mut(id) {
                // Sized about its centre, so a turned element stays where it is.
                let (cx, cy) = e.center();
                let (nw, nh) = (w.unwrap_or(e.w), h.unwrap_or(e.h));
                if (nw - e.w).abs() > 1e-9 || (nh - e.h).abs() > 1e-9 {
                    (e.w, e.h) = (nw, nh);
                    (e.x, e.y) = (cx - nw / 2.0, cy - nh / 2.0);
                    changed.push(id);
                }
            }
        }
        changed
    }

    /// Adds copies of `items` (elements of this or another layout, as copied), moved by
    /// (`dx`, `dy`) mm: their new ids, in order. Surrounds copied with their frame follow the
    /// copy; others keep their frame here when it is one, else take this layout's first; with no
    /// map frame here, they are left out. Copied groups become new groups.
    pub fn paste(&mut self, items: &[Element], (dx, dy): (f64, f64)) -> Vec<u32> {
        let frames_here: std::collections::HashSet<u32> =
            self.elements.iter().filter(|e| matches!(e.kind, ElementKind::MapFrame { .. })).map(|e| e.id).collect();
        let first_here = self.first_frame();
        // Frames first, so the surrounds after them know their new ids.
        let mut order: Vec<&Element> = items.iter().filter(|e| matches!(e.kind, ElementKind::MapFrame { .. })).collect();
        order.extend(items.iter().filter(|e| !matches!(e.kind, ElementKind::MapFrame { .. })));
        let mut ids: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut groups: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut next_group = self.elements.iter().filter_map(|e| e.group).max().unwrap_or(0).saturating_add(1);
        let mut added: Vec<(u32, u32)> = Vec::new();
        for e in order {
            let mut kind = e.kind.clone();
            if let Some(f) = kind.frame_mut() {
                let to = ids.get(f).copied().or_else(|| frames_here.contains(f).then_some(*f)).or(first_here);
                match to {
                    Some(t) => *f = t,
                    None => continue,
                }
            }
            if let ElementKind::MapFrame { extent_of, .. } = &mut kind {
                *extent_of = extent_of.and_then(|o| ids.get(&o).copied().or_else(|| frames_here.contains(&o).then_some(o)));
            }
            let id = self.add(e.name.clone(), (e.x + dx, e.y + dy, e.w, e.h), kind);
            ids.insert(e.id, id);
            if let Some(n) = self.element_mut(id) {
                n.visible = e.visible;
                n.rotation = e.rotation;
                n.group = e.group.map(|g| {
                    *groups.entry(g).or_insert_with(|| {
                        let new = next_group;
                        next_group = next_group.saturating_add(1);
                        new
                    })
                });
            }
            added.push((e.id, id));
        }
        // In the order copied, not the order added.
        items.iter().filter_map(|e| added.iter().find(|a| a.0 == e.id).map(|a| a.1)).collect()
    }

    /// Keeps the page and elements sane after loading or editing (layout files are untrusted):
    /// sizes in range, unique element ids, and no references to missing frames. Returns what it
    /// changed, so a project reader can say so.
    pub fn clamp(&mut self) -> LayoutRepairs {
        let page = (self.width, self.height, self.guides.clone(), self.series.clone());
        let count = self.elements.len();
        self.width = finite_or(self.width, 210.0).clamp(20.0, 5000.0);
        self.height = finite_or(self.height, 297.0).clamp(20.0, 5000.0);
        // A page colour is opaque (a page has nothing under it to show through) and white is the
        // page's own (#2855): a hand-edited translucent one is read as it looks on white paper,
        // and said.
        let white = Rgba::rgb(255, 255, 255);
        let translucent = self.paper.is_some_and(|c| c.a() != 255);
        self.paper = self.paper.map(|c| white.lerp(c.with_alpha(255), f64::from(c.a()) / 255.0)).filter(|c| *c != white);
        // The same limits `layout.guides` sets: the view walks these lists every frame.
        for list in [&mut self.guides.x, &mut self.guides.y] {
            list.retain(|v| v.is_finite() && v.abs() <= 5000.0);
            list.truncate(MAX_GUIDES);
        }
        let elements_over_limit = count.saturating_sub(500);
        self.elements.truncate(500);
        let mut seen = std::collections::HashSet::new();
        let mut next = self.elements.iter().map(|e| e.id).filter(|id| *id <= MAX_ID).max().unwrap_or(0).saturating_add(1);
        let mut changed = Vec::with_capacity(self.elements.len());
        let mut mgrs_off = 0usize;
        // (Upstream's grid label positions and legend levels: ARutGIS's grids and legend look
        // don't take them, so none is ever unread.)
        let label_positions_unread = 0usize;
        let styles_unread = 0usize;
        let mut halos_unread = 0usize;
        let mut turns_dropped = 0usize;
        for e in &mut self.elements {
            // A picture's image (often large) is never changed here, so it isn't copied.
            let mut before = Element {
                name: e.name.clone(),
                kind: match &e.kind {
                    ElementKind::Picture { source, clip, radius, .. } => {
                        ElementKind::Picture { image: String::new(), source: source.clone(), clip: *clip, radius: *radius }
                    }
                    kind => kind.clone(),
                },
                ..*e
            };
            // A text keeps its turn in its kind, and a map frame and a line don't turn.
            e.rotation = if matches!(e.kind, ElementKind::Text { .. }) || !e.kind.takes_rotation() {
                // Counted by `turns_dropped` and said as a loss: not an adjusted element too.
                turns_dropped += usize::from(std::mem::take(&mut before.rotation) != 0.0);
                0.0
            } else {
                rotation(e.rotation)
            };
            // A bearing past half a turn names the same direction once normalized, and a pitch
            // too small to tilt is drawn flat: neither is a change.
            if let ElementKind::MapFrame { bearing, pitch, .. } = &mut before.kind {
                if bearing.is_finite() {
                    *bearing = crate::camera::normalize_bearing(*bearing);
                }
                if (0.0..1e-6).contains(pitch) {
                    *pitch = 0.0;
                }
            }
            // One subdivision is the division whole, as none: it draws the same.
            if let ElementKind::ScaleBar { subdivisions, .. } = &mut before.kind
                && *subdivisions == 1
            {
                *subdivisions = 0;
            }
            // A bar outline of width 0 draws none, as the commands take it: letting it go is no
            // change.
            if let ElementKind::Chart { bar_outline, .. } = &mut before.kind
                && bar_outline.is_some_and(|o| o.width == 0.0)
            {
                *bar_outline = None;
            }
            // Ids stay well below u32::MAX so new elements never run out of numbers. A repeated id
            // (only a hand-edited file has one) is renumbered; references to it keep meaning the
            // first element with that id, as they did when the file was written.
            if e.id == 0 || e.id > MAX_ID || !seen.insert(e.id) {
                e.id = next;
                seen.insert(next);
                next = next.saturating_add(1);
            }
            // A profile's box is its frame's side, laid below: beside a frame at the limit, past it.
            if !e.kind.is_profile() {
                e.w = finite_or(e.w, 20.0).clamp(MIN_ELEMENT_MM, 5000.0);
                e.h = finite_or(e.h, 20.0).clamp(MIN_ELEMENT_MM, 5000.0);
                e.x = finite_or(e.x, 0.0).clamp(-5000.0, 5000.0);
                e.y = finite_or(e.y, 0.0).clamp(-5000.0, 5000.0);
            }
            let mut cut = e.name.chars().nth(200).is_some();
            e.name = e.name.chars().take(200).collect();
            e.rotation = if e.kind.turns() { normalize_rotation(e.rotation) } else { 0.0 };
            // As it is drawn: a range with nothing to draw a row between is drawn as bars (#5314).
            let range = e.kind.chart_form() == Some(ChartForm::Range);
            match &mut e.kind {
                ElementKind::MapFrame {
                    center,
                    scale,
                    shape,
                    grid,
                    grids,
                    sections,
                    bearing,
                    pitch,
                    extent_width,
                    more_extents,
                    border_width,
                    exclude,
                    frame_labels,
                    ..
                } => {
                    // (Names stay whole, as a legend's do.)
                    cut |= exclude.len() > MAX_FRAME_EXCLUDED;
                    exclude.truncate(MAX_FRAME_EXCLUDED);
                    if frame_labels.len() > MAX_FRAME_LABELS {
                        cut = true;
                        while frame_labels.len() > MAX_FRAME_LABELS {
                            frame_labels.pop_last();
                        }
                    }
                    let held = |w: f64| finite_or(w, INDICATOR_WIDTH).clamp(MIN_INDICATOR_WIDTH, MAX_INDICATOR_WIDTH);
                    for i in more_extents {
                        i.width = held(i.width);
                    }
                    *scale = finite_or(*scale, 50_000_000.0).clamp(MIN_FRAME_SCALE, MAX_FRAME_SCALE);
                    *extent_width = finite_or(*extent_width, INDICATOR_WIDTH).clamp(MIN_INDICATOR_WIDTH, MAX_INDICATOR_WIDTH);
                    *border_width = finite_or(*border_width, FRAME_BORDER_WIDTH).clamp(0.0, MAX_FRAME_BORDER_WIDTH);
                    *bearing = crate::camera::normalize_bearing(*bearing);
                    *pitch = crate::camera::normalize_pitch(*pitch);
                    if !center.is_finite() {
                        *center = Coord::new(0.0, 0.0);
                    }
                    center.x = center.x.clamp(-540.0, 540.0);
                    // A pole is a centre like any other on a polar map: the map's projection
                    // decides where the frame is drawn ([`frame_camera`], #2684).
                    center.y = center.y.clamp(-90.0, 90.0);
                    if let FrameShape::Polygon(p) = shape {
                        let points = p.len();
                        p.retain(|(u, v)| u.is_finite() && v.is_finite());
                        p.truncate(10_000);
                        cut |= p.len() < points;
                        p.iter_mut().for_each(|(u, v)| (*u, *v) = (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)));
                        if p.len() < 3 {
                            *shape = FrameShape::Rectangle;
                        }
                    }
                    if let FrameShape::Layer { buffer, .. } = shape {
                        *buffer = finite_or(*buffer, 0.0).clamp(-MAX_FRAME_SHAPE_BUFFER, MAX_FRAME_SHAPE_BUFFER);
                    }
                    // A file with `grids` alone (only a hand-edited one): its first is `grid`, so
                    // what is required of several is required of two.
                    if grid.is_none() && !grids.is_empty() {
                        *grid = Some(grids.remove(0));
                    }
                    // Past the limit they are kept but not drawn: said as a cut, as a section is.
                    cut |= usize::from(grid.is_some()) + grids.len() > MAX_GRIDS;
                    // `before` holds the same grids, in the same places.
                    if let ElementKind::MapFrame { grid: first, grids: rest, .. } = &mut before.kind {
                        if first.is_none() && !rest.is_empty() {
                            *first = Some(rest.remove(0));
                        }
                        for (g, b) in grid.iter_mut().chain(grids).zip(first.iter_mut().chain(rest)) {
                            g.clamp();
                            // MGRS labels name a WGS 84 UTM zone's squares, on a measured grid: on a
                            // graticule, or with another system named (only a hand-edited file has
                            // either), they are left off, and counted on their own.
                            let named_other = g.crs.as_deref().is_some_and(|c| !c.trim().is_empty() && utm_zone_of(c).is_none());
                            if g.mgrs && (g.kind != GridKind::Measured || named_other) {
                                g.mgrs = false;
                                mgrs_off = mgrs_off.saturating_add(1);
                                // (Counted by `mgrs_off` and said in its own notice, so `before` matches:
                                // not an adjusted element too.)
                                b.mgrs = false;
                            }
                        }
                    }
                    cut |= Section::clamp_all(sections);
                }
                ElementKind::Legend {
                    exclude,
                    layer_order,
                    column_breaks,
                    columns,
                    labels,
                    text_size,
                    fit,
                    show_layer_names,
                    class_labels,
                    hidden_classes,
                    patches,
                    headings,
                    class_details,
                    one_row,
                    wrap_width,
                    show_counts,
                    subtitle,
                    sizes,
                    look,
                    ..
                } => {
                    look.clamp();
                    let end = subtitle.char_indices().nth(MAX_LEGEND_SUBTITLE_CHARS).map_or(subtitle.len(), |(i, _)| i);
                    cut |= end < subtitle.len();
                    subtitle.truncate(end);
                    *show_counts = show_counts.kept();
                    *sizes = sizes.kept();
                    cut |= class_labels.clamp();
                    cut |= hidden_classes.clamp();
                    cut |= patches.clamp();
                    cut |= headings.clamp();
                    cut |= class_details.clamp();
                    *wrap_width = wrap_width
                        .filter(|w| w.is_finite() && *w > 0.0)
                        .map(|w| w.clamp(*LEGEND_WRAP_RANGE.start(), *LEGEND_WRAP_RANGE.end()));
                    *text_size = layout_text_in_range(*text_size, LEGEND_TEXT_PT);
                    // A file's unknown name or wrong kind of value is read as a marker: back to the
                    // default.
                    *fit = fit.kept();
                    *show_layer_names = show_layer_names.kept();
                    // Names stay whole: a layer's own name isn't cut, and a cut one would no
                    // longer match it.
                    cut |= exclude.len() > MAX_LEGEND_EXCLUDED;
                    exclude.truncate(MAX_LEGEND_EXCLUDED);
                    // The order's names too, one a name in any case: the first stays.
                    let ordered = layer_order.len();
                    let mut named = std::collections::HashSet::new();
                    layer_order.retain(|name| named.insert(name.to_ascii_lowercase()));
                    layer_order.truncate(MAX_LEGEND_EXCLUDED);
                    cut |= layer_order.len() < ordered;
                    // The names that start a column the same way, no more than the columns after
                    // the first.
                    let broken = column_breaks.len();
                    let mut breaking = std::collections::HashSet::new();
                    column_breaks.retain(|name| breaking.insert(name.to_ascii_lowercase()));
                    column_breaks.truncate(MAX_LEGEND_COLUMNS - 1);
                    cut |= column_breaks.len() < broken;
                    *columns = legend_columns_in_range(*columns);
                    // Headings lay their blocks in the columns (#5196): the breaks the commands refuse
                    // beside them go, before one row could set the columns and fit.
                    if !headings.is_empty() {
                        *one_row = false;
                        column_breaks.clear();
                    } else if *one_row {
                        // One row sets the columns: what the commands refuse beside it goes.
                        *columns = 1;
                        column_breaks.clear();
                        *fit = match *fit {
                            LegendFit::AdjustColumns => LegendFit::Manual,
                            LegendFit::AdjustColumnsAndSize => LegendFit::AdjustSize,
                            kept => kept,
                        };
                    }
                    // The same for the names labelled; a label is cut to its length, and a blank
                    // one shows the name, as it would without.
                    labels.retain(|_, label| !label.trim().is_empty());
                    let labelled = labels.len();
                    // One label per layer, as a command keeps: of two spellings of a name (any
                    // case), the first in order stays and the other is cut.
                    let mut seen = std::collections::HashSet::new();
                    labels.retain(|name, _| seen.insert(name.to_ascii_lowercase()));
                    while labels.len() > MAX_LEGEND_LABELS {
                        labels.pop_last();
                    }
                    cut |= labels.len() < labelled;
                    for label in labels.values_mut() {
                        let end = label.char_indices().nth(MAX_LEGEND_LABEL_CHARS).map_or(label.len(), |(i, _)| i);
                        cut |= end < label.len();
                        label.truncate(end);
                    }
                }
                ElementKind::Text {
                    text, size, color, letter_spacing, rotation: turn, valign, line_spacing, case, outline, fill, ..
                } => {
                    *turn = rotation(*turn);
                    // A file's unknown name or wrong kind of value is read as a marker: back to the
                    // default.
                    *valign = valign.kept();
                    *case = case.kept();
                    // A colour a file's outline couldn't be read with is the text's own.
                    let ink = *color;
                    *outline = outline
                        .map(|o| TextOutline { color: if o.color_unread { ink } else { o.color }, color_unread: false, ..o }.in_range());
                    *line_spacing = line_spacing_in_range(*line_spacing);
                    *size = finite_or(*size, 12.0).clamp(*crate::graphics::FONT_SIZE.start(), *crate::graphics::FONT_SIZE.end());
                    // Letters with neither a fill nor an outline wouldn't show: filled again. A
                    // hatch made good for the size (#3459).
                    *fill = match fill.kept() {
                        TextFill::None if outline.is_none() => TextFill::Solid,
                        TextFill::Hatch(h) => TextFill::Hatch(h.in_range(*size)),
                        f => f,
                    };
                    *letter_spacing = finite_or(*letter_spacing, 0.0).clamp(MIN_LETTER_SPACING, MAX_LETTER_SPACING);
                    let end = text.char_indices().nth(MAX_TEXT_CHARS).map_or(text.len(), |(i, _)| i);
                    cut |= end < text.len();
                    text.truncate(end);
                }
                ElementKind::Colorbar { text_size, decimals, .. } => {
                    *text_size = layout_text_in_range(*text_size, COLORBAR_TEXT_PT);
                    // A file's invalid count is read as a marker: back to automatic.
                    *decimals = match *decimals {
                        Some(SCALE_DECIMALS_INVALID) => None,
                        d => d.map(|d| d.min(MAX_COLORBAR_DECIMALS)),
                    };
                }
                ElementKind::Table { rows, text_size, .. } => {
                    *rows = (*rows).clamp(1, 500);
                    *text_size = layout_text_in_range(*text_size, TABLE_TEXT_PT);
                }
                // A maximum the chart can't draw to (only a hand-edited file has one) gives it its
                // bars' own scale back, counted with the values out of range (#2487 part 4); a bar
                // outline's width past 5 points is held to them, and one below 0 let go (part 4b). A
                // range's scale (#5314) ends at any number, kept too for bars with a second field,
                // which may be a range again; the names of its ends are cut at the most characters a
                // command gives them.
                ElementKind::Chart { max, bar_outline, field2, end_names, .. } => {
                    if !range && field2.is_none() {
                        *max = chart_max(*max);
                    }
                    for name in end_names.iter_mut().flatten() {
                        let end = name.char_indices().nth(MAX_END_NAME_CHARS).map_or(name.len(), |(i, _)| i);
                        cut |= end < name.len();
                        name.truncate(end);
                    }
                    *bar_outline = chart_outline(*bar_outline);
                }
                ElementKind::ScaleBar {
                    divisions,
                    subdivisions,
                    divisions_before_zero,
                    decimals,
                    division,
                    unit_text,
                    bar_height,
                    text,
                    text_size,
                    ..
                } => {
                    *divisions = (*divisions).clamp(1, MAX_SCALE_DIVISIONS);
                    *subdivisions = (*subdivisions).min(MAX_SCALE_DIVISIONS);
                    // A bar draws at most ten divisions in all.
                    *divisions_before_zero =
                        (*divisions_before_zero).min(MAX_SCALE_BEFORE_ZERO).min(MAX_SCALE_DIVISIONS.saturating_sub(*divisions));
                    // A file's invalid count is read as a marker: back to automatic.
                    *decimals = match *decimals {
                        Some(SCALE_DECIMALS_INVALID) => None,
                        d => d.map(|d| d.min(MAX_SCALE_DECIMALS as u8)),
                    };
                    *division = finite_or(*division, 0.0).max(0.0);
                    cut_text(unit_text, MAX_SURROUND_TEXT);
                    *bar_height = finite_or(*bar_height, 0.0).clamp(0.0, MAX_BAR_HEIGHT);
                    text.clamp();
                    *text_size = layout_text_in_range(*text_size, SCALE_BAR_TEXT_PT);
                }
                ElementKind::NorthArrow { label, text, .. } => {
                    cut_text(label, MAX_SURROUND_TEXT);
                    text.clamp();
                }
                ElementKind::Rectangle { width, .. } | ElementKind::Ellipse { width, .. } => {
                    *width = finite_or(*width, 1.0).clamp(0.0, 50.0)
                }
                ElementKind::Line { width, points, .. } => {
                    *width = finite_or(*width, 1.0).clamp(0.1, 50.0);
                    cut |= clamp_line_points(points);
                }
                ElementKind::Swatch { symbol, .. } => symbol.clamp_sizes(),
                // A picture's file `picture_source_kept` doesn't keep (only a hand-edited one) is
                // dropped.
                ElementKind::Picture { source, .. } if source.as_deref().is_some_and(|s| !picture_source_kept(s)) => *source = None,
                ElementKind::Profile(p) => cut |= p.clamp(),
                ElementKind::Bivariate(key) => cut |= key.clamp(),
                _ => {}
            }
            // A map frame draws its map and its paper itself: a background on one (a hand-edited
            // file) is dropped.
            e.background = e.background.filter(|_| e.kind.takes_background()).map(Background::clamped);
            // A shadow on an element that casts none (a line, a text without a background; a
            // hand-edited or imported file) would draw nothing: it goes. One out of range is brought into it, as it draws. Both counted.
            e.shadow = e.shadow.filter(|_| e.casts_shadow()).map(|s| s.drawn());
            let kind_changed = match (&e.kind, &before.kind) {
                // Its image isn't copied for this: its file, clip and radius are (#5200).
                (ElementKind::Picture { source, clip, radius, .. }, ElementKind::Picture { source: was, clip: c, radius: r, .. }) => {
                    (source, clip) != (was, c) || radius.to_bits() != r.to_bits()
                }
                (kind, was) => kind != was,
            };
            changed.push((
                kind_changed
                    || e.background != before.background
                    || e.shadow != before.shadow
                    || e.rotation != before.rotation
                    || (e.id, &e.name, e.x, e.y, e.w, e.h, e.visible, e.locked)
                        != (before.id, &before.name, before.x, before.y, before.w, before.h, before.visible, before.locked),
                cut,
            ));
        }
        self.next_id = next;
        // References must point at map frames that exist.
        let frames: std::collections::HashSet<u32> =
            self.elements.iter().filter(|e| matches!(e.kind, ElementKind::MapFrame { .. })).map(|e| e.id).collect();
        // A profile's box is its frame's side (#2863): one saved elsewhere (a hand-edited file) is
        // put back beside it.
        let boxes = self.frame_boxes();
        let (mut adjusted, mut cut_count) = (0usize, 0usize);
        let mut fonts_unread = 0usize;
        let elements = std::mem::take(&mut self.elements);
        for (mut e, (mut changed, mut cut)) in elements.into_iter().zip(changed) {
            if e.kind.frame().is_some_and(|f| !frames.contains(&f)) {
                continue;
            }
            // An anchor follows a map frame that exists, on a kind that takes one.
            let anchor = e.anchor.filter(|a| e.kind.takes_anchor() && frames.contains(&a.frame)).and_then(Anchor::clamped);
            changed |= anchor != e.anchor;
            e.anchor = anchor;
            // Counted of the elements kept, and said as a loss: not an adjusted element too.
            fonts_unread = fonts_unread.saturating_add(usize::from(std::mem::take(&mut e.font_unread.0)));
            if let Some(halo) = e.kind.halo_mut() {
                halos_unread = halos_unread.saturating_add(usize::from(std::mem::take(&mut halo.damaged)));
            }
            // An indicator outlines another map frame, once; a file's further ones past the limit
            // are cut.
            let mut indicators = e.kind.extent_indicators();
            let mut outlined = std::collections::HashSet::new();
            indicators.retain(|i| i.of != e.id && frames.contains(&i.of) && outlined.insert(i.of));
            cut |= indicators.len() > MAX_EXTENT_INDICATORS;
            indicators.truncate(MAX_EXTENT_INDICATORS);
            if matches!(e.kind, ElementKind::MapFrame { .. }) {
                // Set on a copy and compared: the first left goes in the first's fields.
                let mut held = e.kind.clone();
                held.set_extent_indicators(indicators);
                if held != e.kind {
                    e.kind = held;
                    changed = true;
                }
            }
            if let ElementKind::Profile(p) = &e.kind
                && let Some(frame) = boxes.get(&p.frame)
            {
                let (x, y, w, h) = p.rect(*frame);
                changed |= (e.x, e.y, e.w, e.h) != (x, y, w, h);
                (e.x, e.y, e.w, e.h) = (x, y, w, h);
            }
            adjusted = adjusted.saturating_add(usize::from(changed));
            cut_count = cut_count.saturating_add(usize::from(cut));
            self.elements.push(e);
        }
        // A group of one is no group.
        let mut members: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
        for g in self.elements.iter().filter_map(|e| e.group) {
            *members.entry(g).or_default() += 1;
        }
        for e in &mut self.elements {
            if e.group.is_some_and(|g| members.get(&g).is_none_or(|n| *n < 2)) {
                e.group = None;
            }
        }
        let mut series_removed = false;
        if let Some(s) = &mut self.series {
            if !frames.contains(&s.frame) {
                self.series = None;
                series_removed = true;
            } else {
                s.margin = finite_or(s.margin, 0.1).clamp(0.0, 5.0);
            }
        }
        let series_adjusted = !series_removed && self.series != page.3;
        let page_adjusted = series_adjusted || translucent || (self.width, self.height, &self.guides) != (page.0, page.1, &page.2);
        LayoutRepairs {
            elements_adjusted: adjusted,
            elements_cut: cut_count,
            elements_removed: count.saturating_sub(self.elements.len()),
            elements_over_limit,
            page_adjusted: usize::from(page_adjusted),
            series_removed: usize::from(series_removed),
            mgrs_off,
            label_positions_unread,
            styles_unread,
            halos_unread,
            turns_dropped,
            fonts_unread,
        }
    }
}

/// What [`Layout::clamp`] changed in a layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayoutRepairs {
    /// Elements kept with a value brought into range, a new id, a reference cleared, or a unit
    /// label's line breaks replaced.
    pub elements_adjusted: usize,
    /// Elements with a name, text, polygon or curve points, section lines, extent indicators,
    /// legend exclusions, scale bar unit labels or legend labels cut to their limits, or map frame grids
    /// past the fourth left undrawn (the same element may count as adjusted too).
    pub elements_cut: usize,
    /// Elements removed: beyond the 500 a layout holds, or tied to a map frame it doesn't have.
    pub elements_removed: usize,
    /// Of those removed, the elements beyond the 500.
    pub elements_over_limit: usize,
    /// Whether the page size, guides, page colour or map series margin changed (0 or 1).
    pub page_adjusted: usize,
    /// Whether the map series was removed, its map frame missing (0 or 1).
    pub series_removed: usize,
    /// Legends whose title, layer-name or label weight or colour couldn't be read, left unset.
    pub styles_unread: usize,
    /// Elements whose halo couldn't be read in full: what couldn't be read was left at its default,
    /// and a width past its range brought into it.
    pub halos_unread: usize,
    /// Texts, lines and map frames that gave the element a turn their kind doesn't keep, dropped.
    pub turns_dropped: usize,
    /// Map frames whose grid had MGRS labels on a graticule or over a system other than a WGS 84
    /// UTM zone, turned off.
    pub mgrs_off: usize,
    /// Map frames whose grid's label position couldn't be read, left inside.
    pub label_positions_unread: usize,
    /// Elements whose font name couldn't be kept as the file had it, left without one.
    pub fonts_unread: usize,
}

impl LayoutRepairs {
    /// Whether nothing was changed.
    pub fn is_empty(&self) -> bool {
        *self == LayoutRepairs::default()
    }
}

/// `s` cut to `n` characters.
fn cut_text(s: &mut String, n: usize) {
    s.truncate(s.char_indices().nth(n).map_or(s.len(), |(i, _)| i));
}

impl LabelText {
    fn clamp(&mut self) {
        self.size = finite_or(self.size, 0.0).clamp(0.0, MAX_LABEL_SIZE);
        if self.font_name.as_deref().is_some_and(|n| n.trim().is_empty()) {
            self.font_name = None;
        }
    }
}

fn finite_or(v: f64, d: f64) -> f64 {
    if v.is_finite() { v } else { d }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

#[cfg(test)]
mod tests;
