//! A map frame's grid: its kinds, steps, styles and coordinate labels.

use super::*;

/// A grid drawn over a map frame, labelled at the frame's edges: a graticule of latitudes and
/// longitudes, or (as ArcGIS Pro's measured grid) eastings and northings in a projected
/// coordinate system.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    /// Between lines: degrees for a graticule, the coordinate system's units (metres) for a
    /// measured grid; 0 picks a step from the frame's extent.
    #[serde(default)]
    pub step: f64,
    /// Between the lines that run across (latitudes, northings), when not the same as `step`,
    /// which then is the one between the lines that run up (longitudes, eastings): in the same
    /// units, within the same limits. Left out unless set, so layouts saved before keep their bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_y: Option<f64>,
    pub color: Rgba,
    #[serde(default = "yes")]
    pub labels: bool,
    /// Lines across the frame, ticks along its edges (the neatline), or both.
    #[serde(default)]
    pub style: GridStyle,
    /// Length of the edge ticks, in mm.
    #[serde(default = "tick_length")]
    pub tick_length: f64,
    /// Width of the lines and ticks, in points.
    #[serde(default = "grid_width")]
    pub width: f64,
    #[serde(default)]
    pub format: CoordFormat,
    /// Label with a hemisphere letter (`112.5°W`); off, with a sign (`-112.5°`).
    #[serde(default = "yes")]
    pub hemisphere: bool,
    /// The edges that carry labels: longitudes along the top and bottom, latitudes along the left
    /// and right.
    #[serde(default)]
    pub edges: GridEdges,
    /// Vertical runs the left and right labels along their edge.
    #[serde(default)]
    pub label_orientation: Orientation,
    /// A graticule, or a measured grid.
    #[serde(default, skip_serializing_if = "GridKind::is_graticule")]
    pub kind: GridKind,
    /// A measured grid's coordinate system (`EPSG:25832`, WKT or a PROJ string): none is the map's
    /// own when it is projected, else the UTM zone (WGS 84) at the frame's centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crs: Option<String>,
    /// A measured grid's labels shortened as topographic maps print them: the kilometres' last two
    /// digits (`43` for 543,000 m); off, the whole value.
    #[serde(default, skip_serializing_if = "is_false")]
    pub short: bool,
    /// A measured grid labelled as MGRS: each 100 km square named with its grid zone designation
    /// (`32T MT`), and the lines by their kilometres' last two digits (`05`). Its system is a WGS 84 UTM
    /// zone: the one named, else the map's own when it is one, else the zone at the frame's centre.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mgrs: bool,
    /// The size of its labels, in points, within [`LAYOUT_TEXT_SIZE`] (#2581): their room from
    /// the frame's edge and MGRS squares' names follow in proportion. [`GRID_LABEL_PT`] unless
    /// set, and left out then, so layouts saved before keep their bytes.
    #[serde(default = "grid_label_pt", skip_serializing_if = "is_grid_label_pt")]
    pub label_size: f64,
    /// The labels outside the frame, past its edges, as ArcGIS and topographic maps print them;
    /// off, just inside it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub outside: bool,
    /// The labels' type: size (points, 0 for 8), colour (none: dark grey), weight, slant and
    /// family, as a scale bar's numbers.
    #[serde(default = "LabelText::scale_bar", skip_serializing_if = "LabelText::is_scale_bar")]
    pub text: LabelText,
    /// The halo round each label: none set, white inside the frame and none outside it (as the
    /// labels always were); a colour, that one everywhere, see-through for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub halo: Option<Rgba>,
    /// How far the halo reaches beyond the letters, in points, within
    /// [`crate::symbology::HALO_WIDTH`]; 0 for the thin border labels always had.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub halo_width: f64,
    /// Millimetres more between the frame's edge (past its ticks) and the labels.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub label_offset: f64,
    /// Each edge's labels upright or turned to read upward; none set, the top and bottom upright
    /// and the sides as [`label_orientation`](Grid::label_orientation).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orientations: Option<EdgeOrientations>,
    /// A measured grid's whole values printed as topographic maps print them: the kilometres'
    /// last two digits large, the digits before and after them small (⁵43⁰⁰⁰).
    #[serde(default, skip_serializing_if = "is_false")]
    pub emphasis: bool,
    /// A measured grid's labels nearest each corner written whole, with their unit, the others as
    /// they are (shortened, as topographic maps print them).
    #[serde(default, skip_serializing_if = "is_false")]
    pub full_corners: bool,
    /// The unit written after a measured grid's whole values.
    #[serde(default, skip_serializing_if = "is_default")]
    pub suffix: GridSuffix,
    /// A second grid over the same frame (a graticule's ticks over a UTM grid, say), its own
    /// options; it has no second of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<Box<Grid>>,
    /// Short ticks along the edges dividing each step into this many parts (0 or 1: none), up to
    /// [`MAX_MINOR_TICKS`].
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub minor_ticks: u32,
    /// Every line drawn, and every this many of them labelled (1 to [`MAX_LABEL_EVERY`]).
    #[serde(default = "one_u32", skip_serializing_if = "is_one_u32")]
    pub label_every: u32,
    /// Decimals in the labels (up to [`MAX_GRID_DECIMALS`]); none: as many as the step needs.
    /// Degrees, minutes and seconds take [`dms_parts`](Grid::dms_parts) instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
    /// What of degrees, minutes and seconds a label writes.
    #[serde(default, skip_serializing_if = "is_default")]
    pub dms_parts: DmsParts,
    /// A measured grid's whole values with thousands apart (`543,000`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub thousands: bool,
    /// The lines solid, dashed or dotted (the edge ticks always solid).
    #[serde(default, skip_serializing_if = "is_default")]
    pub dash: GridDash,
    /// Tells this grid from the frame's other grids in this session (#4353). Never saved: a loaded
    /// grid gets a new one.
    #[serde(skip)]
    pub instance: Instance,
}

/// Each edge's grid labels, upright or turned to read upward.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeOrientations {
    #[serde(default)]
    pub top: Orientation,
    #[serde(default)]
    pub bottom: Orientation,
    #[serde(default)]
    pub left: Orientation,
    #[serde(default)]
    pub right: Orientation,
}

/// The unit after a measured grid's whole values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridSuffix {
    #[default]
    None,
    /// `E` and `N`.
    Letter,
    /// `mE` and `mN`, as UTM grids are printed.
    Metres,
}

impl GridSuffix {
    pub const ALL: [GridSuffix; 3] = [GridSuffix::None, GridSuffix::Letter, GridSuffix::Metres];

    pub fn code(self) -> &'static str {
        match self {
            GridSuffix::None => "none",
            GridSuffix::Letter => "letter",
            GridSuffix::Metres => "metres",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GridSuffix::None => "None",
            GridSuffix::Letter => "E / N",
            GridSuffix::Metres => "mE / mN",
        }
    }

    pub fn from_name(s: &str) -> Option<GridSuffix> {
        match s.trim().to_ascii_lowercase().as_str() {
            "meters" | "m" => Some(GridSuffix::Metres),
            o => GridSuffix::ALL.into_iter().find(|v| v.code() == o),
        }
    }

    /// The unit after an easting (`easting`) or a northing.
    pub fn text(self, easting: bool) -> &'static str {
        match (self, easting) {
            (GridSuffix::None, _) => "",
            (GridSuffix::Letter, true) => "E",
            (GridSuffix::Letter, false) => "N",
            (GridSuffix::Metres, true) => "mE",
            (GridSuffix::Metres, false) => "mN",
        }
    }
}

/// What of degrees, minutes and seconds a graticule's labels write.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DmsParts {
    /// As much as the step needs.
    #[default]
    Auto,
    Degrees,
    Minutes,
    Seconds,
}

impl DmsParts {
    pub const ALL: [DmsParts; 4] = [DmsParts::Auto, DmsParts::Degrees, DmsParts::Minutes, DmsParts::Seconds];

    pub fn code(self) -> &'static str {
        match self {
            DmsParts::Auto => "auto",
            DmsParts::Degrees => "degrees",
            DmsParts::Minutes => "minutes",
            DmsParts::Seconds => "seconds",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DmsParts::Auto => "As the step needs",
            DmsParts::Degrees => "Degrees",
            DmsParts::Minutes => "Degrees and minutes",
            DmsParts::Seconds => "Degrees, minutes and seconds",
        }
    }

    pub fn from_name(s: &str) -> Option<DmsParts> {
        DmsParts::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }
}

/// How a grid's lines are stroked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridDash {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl GridDash {
    pub const ALL: [GridDash; 3] = [GridDash::Solid, GridDash::Dashed, GridDash::Dotted];

    pub fn code(self) -> &'static str {
        match self {
            GridDash::Solid => "solid",
            GridDash::Dashed => "dashed",
            GridDash::Dotted => "dotted",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GridDash::Solid => "Solid",
            GridDash::Dashed => "Dashed",
            GridDash::Dotted => "Dotted",
        }
    }

    pub fn from_name(s: &str) -> Option<GridDash> {
        GridDash::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }
}

/// The most parts minor ticks divide a grid's step into.
pub const MAX_MINOR_TICKS: u32 = 10;
/// The most lines between a grid's labelled ones.
pub const MAX_LABEL_EVERY: u32 = 10;
/// The most decimals a grid's labels write.
pub const MAX_GRID_DECIMALS: u8 = 6;
/// The most millimetres a grid's labels are moved off its frame.
pub const MAX_LABEL_OFFSET: f64 = 20.0;

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn one_u32() -> u32 {
    1
}

fn is_one_u32(v: &u32) -> bool {
    *v == 1
}

/// What a grid's lines are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GridKind {
    /// Latitudes and longitudes.
    #[default]
    Graticule,
    /// Eastings and northings in a projected coordinate system, its units apart.
    Measured,
}

impl GridKind {
    pub const ALL: [GridKind; 2] = [GridKind::Graticule, GridKind::Measured];

    pub fn code(self) -> &'static str {
        match self {
            GridKind::Graticule => "graticule",
            GridKind::Measured => "measured",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GridKind::Graticule => "Graticule",
            GridKind::Measured => "Measured grid",
        }
    }

    pub fn from_name(s: &str) -> Option<GridKind> {
        GridKind::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }

    pub(super) fn is_graticule(&self) -> bool {
        *self == GridKind::Graticule
    }
}

/// The widest step of a measured grid, in its units.
pub const MAX_MEASURED_STEP: f64 = 10_000_000.0;
/// The narrowest step of a measured grid, in its units (a metre).
pub const MIN_MEASURED_STEP: f64 = 1.0;
/// The longest coordinate system a measured grid keeps (a WKT's characters, counted as such).
pub const MAX_GRID_CRS: usize = 4096;
/// The widest step of a graticule, in degrees.
pub const MAX_GRATICULE_STEP: f64 = 90.0;

/// The WGS 84 UTM zone's EPSG code at a point (32601–32660 north of the Equator, 32701–32760
/// south): a measured grid's coordinate system when neither it nor the map names one.
pub fn utm_epsg(lon: f64, lat: f64) -> u32 {
    // (A longitude past ±180°, on a copy of the world, wraps round.)
    let zone = if lon.is_finite() { ((lon + 180.0).rem_euclid(360.0) / 6.0).floor().clamp(0.0, 59.0) as u32 + 1 } else { 31 };
    if lat < 0.0 { 32_700 + zone } else { 32_600 + zone }
}

/// The WGS 84 UTM zone a coordinate system names by its EPSG code (`EPSG:32632`, `32632`, any
/// case, also `epsg 32632`): its zone and whether it is the northern hemisphere's. `None` for any
/// other system, and for a UTM zone given as WKT or a PROJ string, which MGRS labels don't read.
pub fn utm_zone_of(crs: &str) -> Option<(u8, bool)> {
    let t = crs.trim();
    let digits = match t.get(..5) {
        Some(p) if p.eq_ignore_ascii_case("EPSG:") || p.eq_ignore_ascii_case("EPSG ") => t.get(5..)?.trim(),
        _ => t,
    };
    if !(digits.len() == 5 && digits.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let code: u32 = digits.parse().ok()?;
    let zone = u8::try_from(code % 100).ok()?;
    match code / 100 {
        326 | 327 if (1..=60).contains(&zone) => Some((zone, code / 100 == 326)),
        _ => None,
    }
}

impl Default for Grid {
    fn default() -> Grid {
        Grid {
            step: 0.0,
            step_y: None,
            color: Rgba::new(0x40, 0x48, 0x55, 150),
            labels: true,
            style: GridStyle::default(),
            tick_length: tick_length(),
            width: grid_width(),
            format: CoordFormat::default(),
            hemisphere: true,
            edges: GridEdges::default(),
            label_orientation: Orientation::default(),
            kind: GridKind::Graticule,
            crs: None,
            short: false,
            outside: false,
            text: LabelText::scale_bar(),
            halo: None,
            halo_width: 0.0,
            label_offset: 0.0,
            orientations: None,
            emphasis: false,
            full_corners: false,
            suffix: GridSuffix::None,
            second: None,
            minor_ticks: 0,
            label_every: 1,
            decimals: None,
            dms_parts: DmsParts::Auto,
            thousands: false,
            dash: GridDash::Solid,
            mgrs: false,
            label_size: GRID_LABEL_PT,
            instance: Instance::default(),
        }
    }
}

/// The longest edge tick a grid draws, in mm.
pub const MAX_TICK_MM: f64 = 20.0;
/// The widest grid line, in points.
pub const MAX_GRID_WIDTH: f64 = 10.0;

pub(super) fn tick_length() -> f64 {
    2.0
}

pub(super) fn grid_width() -> f64 {
    0.6
}

impl Grid {
    /// Whether it writes its edge labels on the page, outside its frame.
    pub fn labels_outside(&self) -> bool {
        self.labels && self.outside
    }

    /// A graticule label: `v` degrees of longitude (`lon`) or latitude, on lines `step` apart.
    ///
    /// Longitudes past ±180° (a map frame across the antimeridian) wrap into −180..180; those
    /// inside it are used as given. A longitude that rounds to 0° or 180° at the shown precision
    /// is unsigned; latitudes keep their N/S letter or sign as before. The Equator and prime
    /// meridian are `0°` (neither hemisphere), and so is the antimeridian (`180°`). Decimal degrees
    /// show as many decimals as the step needs; degrees, minutes and seconds leave out the minutes
    /// and seconds the step doesn't need.
    pub fn label(&self, v: f64, lon: bool, step: f64) -> String {
        // Subtracting whole turns keeps the value exact where `rem_euclid` would round it again;
        // far out the whole-turn product rounds itself, and the plain remainder (exact) is used.
        let v = if !lon || (-180.0..=180.0).contains(&v) {
            v
        } else if v.abs() < 4.5e15 {
            v - 360.0 * ((v + 180.0) / 360.0).floor()
        } else {
            let r = v.rem_euclid(360.0);
            if r > 180.0 { r - 360.0 } else { r }
        };
        // A stepped loop accumulates `+= step`, so 0 and ±180 can be off by rounding error.
        let eps = step.abs().max(1e-9) * 1e-6;
        let a = v.abs();
        let (d, rounded_unsigned) = match self.format {
            CoordFormat::Decimal => {
                let s = self.places(a, step);
                let u = s.parse::<f64>().is_ok_and(|r| r == 0.0 || r == 180.0);
                (format!("{s}°"), u)
            }
            CoordFormat::Dms => {
                let secs = (a * 3600.0).round();
                let u = !secs.is_finite() || secs == 0.0 || secs == 180.0 * 3600.0;
                (dms(a, step, self.dms_parts, self.decimals), u)
            }
        };
        let unsigned = a < eps || (a - 180.0).abs() < eps || (lon && rounded_unsigned);
        if unsigned {
            d
        } else if self.hemisphere {
            let letter = match (lon, v > 0.0) {
                (true, true) => 'E',
                (true, false) => 'W',
                (false, true) => 'N',
                (false, false) => 'S',
            };
            format!("{d}{letter}")
        } else if v < 0.0 {
            format!("-{d}")
        } else {
            d
        }
    }
}

impl Grid {
    /// A measured grid's label: easting or northing `v` on lines `step` apart, whole (`543000`),
    /// or [`short`](Grid::short) its kilometres' last two digits (`43`, `43.5` for a 500 m step).
    pub fn measured_label(&self, v: f64, step: f64) -> String {
        self.measured_text(v, step, true, false)
    }

    /// A measured grid's label of easting (`easting`) or northing `v`: shortened as
    /// [`measured_label`](Grid::measured_label) unless `whole`; a whole value with thousands
    /// apart when [`thousands`](Grid::thousands), and its unit ([`suffix`](Grid::suffix)) after it.
    pub fn measured_text(&self, v: f64, step: f64, easting: bool, whole: bool) -> String {
        // Off by rounding error from the stepped loop: put back on the step.
        let v = if step > 0.0 { (v / step).round() * step } else { v };
        // (Short labels of a step of 100 km or more would all read 0: whole ones.)
        if (self.short || self.mgrs) && !whole && step < 100_000.0 {
            let km = (v / 1000.0).rem_euclid(100.0);
            // (99.9999… after rounding error is 0 again.)
            let km = if (km - 100.0).abs() < 1e-6 { 0.0 } else { km };
            let s = match self.decimals {
                Some(n) => format!("{km:.prec$}", prec = usize::from(n.min(MAX_GRID_DECIMALS))),
                None => decimal(km, step / 1000.0),
            };
            // MGRS prints its two digits always: `05`, `00`.
            return if self.mgrs && km < 10.0 { format!("0{s}") } else { s };
        }
        let s = self.places(v.abs(), step);
        let s = if self.thousands { thousands(&s) } else { s };
        let s = if v < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') { format!("-{s}") } else { s };
        format!("{s}{}", self.suffix.text(easting))
    }

    /// `a` with the decimals set, else with as many as `step` needs.
    fn places(&self, a: f64, step: f64) -> String {
        match self.decimals {
            Some(n) => format!("{a:.prec$}", prec = usize::from(n.min(MAX_GRID_DECIMALS))),
            None => decimal(a, step),
        }
    }

    /// Whether an edge's labels are turned to read upward.
    pub fn vertical(&self, edge: GridEdge) -> bool {
        let o = match (self.orientations, edge) {
            (Some(o), GridEdge::Top) => o.top,
            (Some(o), GridEdge::Bottom) => o.bottom,
            (Some(o), GridEdge::Left) => o.left,
            (Some(o), GridEdge::Right) => o.right,
            (None, GridEdge::Top | GridEdge::Bottom) => Orientation::Horizontal,
            (None, GridEdge::Left | GridEdge::Right) => self.label_orientation,
        };
        o == Orientation::Vertical
    }

    /// Each edge's labels' orientation, as set or as they follow from
    /// [`label_orientation`](Grid::label_orientation).
    pub fn edge_orientations(&self) -> EdgeOrientations {
        self.orientations.unwrap_or(EdgeOrientations {
            top: Orientation::Horizontal,
            bottom: Orientation::Horizontal,
            left: self.label_orientation,
            right: self.label_orientation,
        })
    }

    /// The labels' halo: inside the frame (`inside`) or turned (`turned`), white unless set; else
    /// none unless set. `None` for none.
    pub fn halo_color(&self, inside: bool, turned: bool) -> Option<Rgba> {
        match self.halo {
            Some(c) if c.a() == 0 => None,
            Some(c) => Some(c),
            None if inside || turned => Some(DEFAULT_GRID_HALO),
            None => None,
        }
    }

    /// How far (points) a halo given a width reaches past the letters outside the frame; 0 for the
    /// usual thin border, or for none.
    pub fn halo_reach(&self) -> f64 {
        if self.halo_color(false, false).is_some() { self.halo_width } else { 0.0 }
    }

    /// The labels' size in points: their type's when it sets one, else the grid's label size
    /// ([`Grid::label_size`], RustGIS's, 8 unless set), brought into range as
    /// [`layout_text_in_range`] does.
    pub fn label_pt(&self) -> f64 {
        if self.text.size > 0.0 { self.text.size } else { layout_text_in_range(self.label_size, GRID_LABEL_PT) }
    }

    /// How far (mm) the labels of this grid and its second reach past the frame's edges when
    /// drawn outside it: at least [`MIN_OUTSIDE_REACH`], further for large type, an offset, or
    /// long labels standing out from an edge.
    pub fn outside_reach(&self) -> f64 {
        let own = if self.outside && self.labels {
            let pt = self.label_pt();
            let across = |edge: GridEdge| {
                // Upright on the top or bottom, or turned on a side: a line's height; else a
                // label's length (about ten figures).
                let along = matches!(edge, GridEdge::Top | GridEdge::Bottom) != self.vertical(edge);
                if along { pt * 1.4 } else { pt * 6.5 }
            };
            // A wide halo keeps clear of the frame's edge and is drawn whole past the label.
            let halo = 2.0 * self.halo_reach();
            let edges = [
                (self.edges.top, GridEdge::Top),
                (self.edges.bottom, GridEdge::Bottom),
                (self.edges.left, GridEdge::Left),
                (self.edges.right, GridEdge::Right),
            ];
            let most = edges.iter().filter(|(on, _)| *on).map(|(_, e)| across(*e)).fold(0.0, f64::max);
            (1.5 + self.label_offset.clamp(0.0, MAX_LABEL_OFFSET) + (most + halo) / PT_PER_MM).max(MIN_OUTSIDE_REACH)
        } else {
            0.0
        };
        own.max(self.second.as_ref().map_or(0.0, |g| g.outside_reach()))
    }

    /// Its values held to what the commands set: steps, ticks and widths in range, its second's
    /// too, and that one with no second of its own.
    pub fn clamp(&mut self) {
        // A graticule's step in degrees, a measured grid's in its system's units.
        let step = finite_or(self.step, 0.0);
        self.step = match self.kind {
            GridKind::Graticule => step.clamp(0.0, MAX_GRATICULE_STEP),
            GridKind::Measured if step <= 0.0 => 0.0,
            GridKind::Measured => step.clamp(MIN_MEASURED_STEP, MAX_MEASURED_STEP),
        };
        // The step across too; one that isn't a positive number is the first's again.
        self.step_y = self.step_y.filter(|y| y.is_finite() && *y > 0.0).map(|y| match self.kind {
            GridKind::Graticule => y.clamp(0.0, MAX_GRATICULE_STEP),
            GridKind::Measured => y.clamp(MIN_MEASURED_STEP, MAX_MEASURED_STEP),
        });
        self.tick_length = finite_or(self.tick_length, tick_length()).clamp(0.0, MAX_TICK_MM);
        self.width = finite_or(self.width, grid_width()).clamp(0.0, MAX_GRID_WIDTH);
        self.label_size = layout_text_in_range(self.label_size, GRID_LABEL_PT);
        self.text.clamp();
        self.halo_width = finite_or(self.halo_width, 0.0).clamp(*crate::symbology::HALO_WIDTH.start(), *crate::symbology::HALO_WIDTH.end());
        self.label_offset = finite_or(self.label_offset, 0.0).clamp(0.0, MAX_LABEL_OFFSET);
        self.minor_ticks = self.minor_ticks.min(MAX_MINOR_TICKS);
        self.label_every = self.label_every.clamp(1, MAX_LABEL_EVERY);
        self.decimals = self.decimals.map(|d| d.min(MAX_GRID_DECIMALS));
        if let Some(g) = &mut self.second {
            g.second = None;
            g.clamp();
        }
    }
}

/// A frame's edge, as grids label them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridEdge {
    Top,
    Bottom,
    Left,
    Right,
}

/// The halo grid labels have inside the frame until one is set.
pub const DEFAULT_GRID_HALO: Rgba = Rgba::new(255, 255, 255, 230);
/// The least a grid's outside labels are given past its frame's edges (mm).
pub const MIN_OUTSIDE_REACH: f64 = 6.0;

/// `s` (digits, perhaps a point and decimals) with its whole part's thousands apart.
fn thousands(s: &str) -> String {
    let (whole, rest) = s.split_at(s.find('.').unwrap_or(s.len()));
    let n = whole.chars().count();
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (n - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out + rest
}

/// `a` with the fewest decimals (up to 4) that show a multiple of `step` exactly.
pub(super) fn decimal(a: f64, step: f64) -> String {
    let places = (0..4usize).find(|&n| {
        let k = step * 10f64.powi(n as i32);
        (k - k.round()).abs() < 1e-6
    });
    format!("{a:.prec$}", prec = places.unwrap_or(4))
}

/// `a` degrees as `12°30′15″`, leaving out the minutes and seconds `step` doesn't need, or
/// writing those `parts` asks for (seconds with `decimals`).
pub(super) fn dms(a: f64, step: f64, parts: DmsParts, decimals: Option<u8>) -> String {
    let places = match parts {
        DmsParts::Seconds => usize::from(decimals.unwrap_or(0).min(MAX_GRID_DECIMALS)),
        _ => 0,
    };
    let unit = 10f64.powi(places as i32);
    // Rounded to what is written: whole degrees, minutes, or seconds to their decimals.
    let ticks = match parts {
        DmsParts::Degrees => (a.round() * 3600.0 * unit).round(),
        DmsParts::Minutes => ((a * 60.0).round() * 60.0 * unit).round(),
        _ => (a * 3600.0 * unit).round(),
    };
    if !ticks.is_finite() || ticks < 0.0 {
        return "0°".into();
    }
    let ticks = ticks as u64;
    let per_deg = (3600.0 * unit) as u64;
    let per_min = (60.0 * unit) as u64;
    let (d, m, rest) = (ticks / per_deg, ticks % per_deg / per_min, ticks % per_min);
    let s = rest as f64 / unit;
    let step_secs = (step.abs() * 3600.0).round() as u64;
    let show = match parts {
        DmsParts::Degrees => 0,
        DmsParts::Minutes => 1,
        DmsParts::Seconds => 2,
        DmsParts::Auto if step_secs.is_multiple_of(3600) && m == 0 && rest == 0 => 0,
        DmsParts::Auto if step_secs.is_multiple_of(60) && rest == 0 => 1,
        DmsParts::Auto => 2,
    };
    match show {
        0 => format!("{d}°"),
        1 => format!("{d}°{m:02}′"),
        _ if places > 0 => format!("{d}°{m:02}′{s:0w$.places$}″", w = places + 3),
        _ => format!("{d}°{m:02}′{s:02}″"),
    }
}

/// How a grid is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridStyle {
    /// Lines across the frame.
    #[default]
    Lines,
    /// Short ticks along the frame's edges only.
    Ticks,
    /// Lines across the frame and ticks along its edges.
    LinesAndTicks,
}

impl GridStyle {
    pub const ALL: [GridStyle; 3] = [GridStyle::Lines, GridStyle::Ticks, GridStyle::LinesAndTicks];

    pub fn code(self) -> &'static str {
        match self {
            GridStyle::Lines => "lines",
            GridStyle::Ticks => "ticks",
            GridStyle::LinesAndTicks => "linesAndTicks",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GridStyle::Lines => "Full lines",
            GridStyle::Ticks => "Ticks only",
            GridStyle::LinesAndTicks => "Lines and ticks",
        }
    }

    pub fn from_name(s: &str) -> Option<GridStyle> {
        GridStyle::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }

    pub fn lines(self) -> bool {
        self != GridStyle::Ticks
    }

    pub fn ticks(self) -> bool {
        self != GridStyle::Lines
    }
}

/// How grid labels write a coordinate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoordFormat {
    /// Decimal degrees: `112.5°`.
    #[default]
    Decimal,
    /// Degrees, minutes and seconds: `112°30′`.
    Dms,
}

impl CoordFormat {
    pub fn from_name(s: &str) -> Option<CoordFormat> {
        match s.trim().to_ascii_lowercase().as_str() {
            "decimal" | "dd" => Some(CoordFormat::Decimal),
            "dms" => Some(CoordFormat::Dms),
            _ => None,
        }
    }
}

/// The edges of a map frame that carry grid labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridEdges {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
}

impl Default for GridEdges {
    /// The bottom and left edges, as grids were labelled before edges could be picked.
    fn default() -> GridEdges {
        GridEdges { top: false, bottom: true, left: true, right: false }
    }
}
