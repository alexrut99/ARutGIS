//! A map frame's grid: graticule, measured and MGRS lines, and their labels.

use super::*;

/// A graticule label as [`Grid::label`] writes it, with plain `'` and `"` for minutes and seconds
/// when the label font has no prime marks.
pub(super) fn grid_label(g: &Grid, v: f64, lon: bool, step: f64) -> String {
    let s = g.label(v, lon, step);
    if text::covers(&s, false) { s } else { s.replace('′', "'").replace('″', "\"") }
}

/// One of a grid's lines: its points in longitude/latitude, its label and its label written
/// whole (as the grid writes them, before a decimal comma), whether it runs north–south
/// (labelled along the top and bottom first), whether it is labelled (every
/// [`label_every`](Grid::label_every)th), and whether it is a minor line, drawn as a short
/// tick at the edges only.
#[derive(Clone, Debug)]
pub(super) struct GridLine {
    pub(super) pts: Vec<Coord>,
    pub(super) label: String,
    pub(super) full: String,
    pub(super) lon: bool,
    pub(super) labelled: bool,
    pub(super) minor: bool,
}

/// The most minor lines a grid draws each way.
const MAX_MINOR_LINES: usize = 2000;

/// Whether the line `v` (on lines `step` apart) is one of every `every` labelled.
fn labelled(v: f64, step: f64, every: u32) -> bool {
    let k = (v / step).round();
    every <= 1 || !k.is_finite() || (k as i64).rem_euclid(i64::from(every)) == 0
}

/// The values of the minor lines between `first` and `last` (lines `step` apart, each step split
/// into `parts`): none when `parts` is under 2.
fn minor_values(first: f64, last: f64, step: f64, parts: u32) -> Vec<f64> {
    let mut out = Vec::new();
    if parts < 2 || step.is_nan() || step <= 0.0 {
        return out;
    }
    let sub = step / f64::from(parts);
    let mut v = first - step;
    while v <= last + step * 1e-9 && out.len() < MAX_MINOR_LINES {
        for j in 1..parts {
            out.push(v + sub * f64::from(j));
        }
        v += step;
    }
    out
}

/// The most lines a graticule draws up, and across (the lines across share the budget with the
/// lines up unless a step across is set, #4019): a step that would take more is widened.
const MAX_UP_LINES: usize = 200;
const MAX_ACROSS_LINES: usize = 400;

/// A graticule's lines over `ext` (longitude/latitude), each with its label.
pub(super) fn graticule_lines(g: &Grid, ext: Extent, lines: &mut Vec<GridLine>) {
    if ext.is_empty() {
        return;
    }
    let span = ext.width().max(ext.height());
    let step = if g.step > 0.0 {
        g.step.max(0.001)
    } else {
        *[0.01, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 45.0].iter().find(|s| span / **s <= 8.0).unwrap_or(&60.0)
    };
    // A step too fine for the frame would be cut off from its bottom and left, leaving the rest bare:
    // widened to about `WIDENED_LINES` lines, as a measured grid's is, and said (#4068). Only where
    // the loops below would cut it, counting the lines as they do. With a step across of its own, each
    // way is counted and widened along its own side; without, one step serves both, which share the
    // budget, and is widened over the longer side.
    let own_y = g.step_y.filter(|y| y.is_finite() && *y > 0.0).map(|y| y.max(0.001));
    let count = |lo: f64, hi: f64, step: f64| ((hi + step * 1e-9) / step).floor() - (lo / step).floor() + 1.0;
    let (up, across) = (|s: f64| count(ext.min_x, ext.max_x, s), |s: f64| count(ext.min_y, ext.max_y, s));
    let wider = |asked: f64, along: f64| if along.is_finite() { nice_step(along * 8.0 / WIDENED_LINES, asked) } else { asked };
    let asked = step;
    let step = match own_y {
        Some(_) if up(asked) > MAX_UP_LINES as f64 => wider(asked, ext.width()),
        None if up(asked) > MAX_UP_LINES as f64 || up(asked) + across(asked) > MAX_ACROSS_LINES as f64 => wider(asked, span),
        _ => asked,
    };
    // The lines across keep the same step unless a Y step is given.
    let step_y = own_y.map_or(step, |y| if across(y) > MAX_ACROSS_LINES as f64 { wider(y, ext.height()) } else { y });
    if step > asked {
        crate::approximations::grid_step_widened(asked, step, MAX_UP_LINES, false);
    }
    if let Some(y) = own_y.filter(|y| step_y > *y) {
        crate::approximations::grid_step_widened(y, step_y, MAX_ACROSS_LINES, true);
    }
    // Lines run a little past the frame so they cross its edges rather than end on them.
    let pad = span * 0.02;
    let (lat0, lat1) = ((ext.min_y - pad).max(-89.9), (ext.max_y + pad).min(89.9));
    let (lon0, lon1) = (ext.min_x - pad, ext.max_x + pad);
    let meridian = |lon: f64| (0..=48).map(|i| Coord::new(lon, lat0 + (lat1 - lat0) * f64::from(i) / 48.0)).collect();
    let parallel = |lat: f64| (0..=48).map(|i| Coord::new(lon0 + (lon1 - lon0) * f64::from(i) / 48.0, lat)).collect();
    let mut n = 0;
    let first_lon = (ext.min_x / step).floor() * step;
    let mut lon = first_lon;
    while lon <= ext.max_x + step * 1e-9 && n < MAX_UP_LINES {
        let label = grid_label(g, lon, true, step);
        let labelled = labelled(lon, step, g.label_every);
        lines.push(GridLine { pts: meridian(lon), full: label.clone(), label, lon: true, labelled, minor: false });
        lon += step;
        n += 1;
    }
    let last_lon = lon - step;
    // The step across, when it has one of its own (#4019): it then has a count of its own, so the
    // lines up don't cut it short; without one the lines share the budget, as they always have.
    let mut m = if own_y.is_some() { 0 } else { n };
    let first_lat = (ext.min_y / step_y).floor() * step_y;
    let mut lat = first_lat;
    while lat <= ext.max_y + step_y * 1e-9 && m < MAX_ACROSS_LINES {
        if lat.abs() <= 90.0 {
            let label = grid_label(g, lat, false, step_y);
            let labelled = labelled(lat, step_y, g.label_every);
            lines.push(GridLine { pts: parallel(lat), full: label.clone(), label, lon: false, labelled, minor: false });
        }
        lat += step_y;
        m += 1;
    }
    let last_lat = lat - step_y;
    let minor = |pts: Vec<Coord>, lon: bool| GridLine { pts, label: String::new(), full: String::new(), lon, labelled: false, minor: true };
    for v in minor_values(first_lon, last_lon, step, g.minor_ticks) {
        lines.push(minor(meridian(v), true));
    }
    for v in minor_values(first_lat, last_lat, step_y, g.minor_ticks).into_iter().filter(|v| v.abs() <= 90.0) {
        lines.push(minor(parallel(v), false));
    }
}

/// The most lines a measured grid draws each way: past them its step is widened to draw at most
/// [`WIDENED_LINES`].
pub(super) const MAX_MEASURED_LINES: f64 = 100.0;
/// About how many lines a step too fine for the frame is widened to.
pub(super) const WIDENED_LINES: f64 = 50.0;

/// A measured grid's bounds and steps over a frame, in its system's units.
struct MeasuredSteps {
    ext: Extent,
    /// The step asked for, 0 when one is picked for the frame.
    given: f64,
    /// The step before a step too fine for the frame is widened, and the one drawn.
    asked: f64,
    step: f64,
    asked_y: Option<f64>,
    step_y: f64,
}

/// The steps of a measured grid over the frame whose edges are `lonlats`, in the coordinate system
/// of `tr`: `None` where none of them has a place there.
fn measured_steps(g: &Grid, tr: &rustgis_data::raster::Transformer, lonlats: &[Coord]) -> Option<MeasuredSteps> {
    let mut ext = Extent::EMPTY;
    for c in lonlats.iter().filter_map(|c| tr.from_lonlat(*c)) {
        ext.expand(c);
    }
    if ext.is_empty() || !(ext.width().is_finite() && ext.height().is_finite()) {
        return None;
    }
    let span = ext.width().max(ext.height());
    let given = g.step.clamp(0.0, rustgis_map::layout::MAX_MEASURED_STEP);
    let step = if given > 0.0 {
        given.max(rustgis_map::layout::MIN_MEASURED_STEP)
    } else if g.mgrs {
        // (At most 100 km apart, so MGRS's squares are drawn whole.)
        nice_step(span, rustgis_map::layout::MIN_MEASURED_STEP).min(100_000.0)
    } else {
        nice_step(span, rustgis_map::layout::MIN_MEASURED_STEP)
    };
    // A step too fine for the frame (a 1 m grid over a country) is widened, not drawn as a blur.
    let widen = |step: f64| if span / step > MAX_MEASURED_LINES { nice_step(span * 8.0 / WIDENED_LINES, step) } else { step };
    let asked = step;
    let step = widen(step);
    // The northings keep the same step unless a Y step is given.
    let asked_y = g.step_y.filter(|_| !g.mgrs).map(|y| y.clamp(0.0, rustgis_map::layout::MAX_MEASURED_STEP));
    let step_y = match asked_y {
        Some(y) if y > 0.0 => widen(y.max(rustgis_map::layout::MIN_MEASURED_STEP)),
        _ => step,
    };
    Some(MeasuredSteps { ext, given, asked, step, asked_y, step_y })
}

/// A measured grid's lines over the frame whose edges are `lonlats`, in the coordinate system of
/// `tr`: eastings (north–south) and northings, each back in longitude/latitude, with its label.
pub(super) fn measured_grid_lines(g: &Grid, tr: &rustgis_data::raster::Transformer, lonlats: &[Coord], lines: &mut Vec<GridLine>) {
    measured_grid_lines_saying(g, tr, lonlats, lines, true);
}

/// [`measured_grid_lines`], saying a step it widens when `say` (a step the code picked itself, as
/// the map view's, is no step asked).
pub(super) fn measured_grid_lines_saying(
    g: &Grid,
    tr: &rustgis_data::raster::Transformer,
    lonlats: &[Coord],
    lines: &mut Vec<GridLine>,
    say: bool,
) {
    let Some(MeasuredSteps { ext, given, asked, step, asked_y, step_y }) = measured_steps(g, tr, lonlats) else { return };
    // Said of a step asked for, not of one picked for the frame (`step` 0).
    if say && given > 0.0 && step > asked {
        crate::approximations::measured_step_widened(asked, step, MAX_MEASURED_LINES as usize, false);
    }
    if let Some(y) = asked_y.filter(|y| say && *y > 0.0).map(|y| y.max(rustgis_map::layout::MIN_MEASURED_STEP))
        && step_y > y
    {
        crate::approximations::measured_step_widened(y, step_y, MAX_MEASURED_LINES as usize, true);
    }
    let pad = ext.width().max(ext.height()) * 0.02;
    let (x0, x1, y0, y1) = (ext.min_x - pad, ext.max_x + pad, ext.min_y - pad, ext.max_y + pad);
    let back = |x: f64, y: f64| tr.to_lonlat(Coord::new(x, y));
    // (A point that doesn't convert is left out.)
    let easting = |x: f64| -> Vec<Coord> { (0..=48).filter_map(|i| back(x, y0 + (y1 - y0) * f64::from(i) / 48.0)).collect() };
    let northing = |y: f64| -> Vec<Coord> { (0..=48).filter_map(|i| back(x0 + (x1 - x0) * f64::from(i) / 48.0, y)).collect() };
    // Counted too: at coordinates far larger than the step, adding it may not move a line on.
    let most = 2 * MAX_MEASURED_LINES as usize;
    let values = |min: f64, max: f64, step: f64| -> Vec<f64> {
        let first = (min / step).floor() * step;
        std::iter::successors(Some(first), |v| Some(v + step)).take_while(|v| *v <= max + step * 1e-9).take(most).collect()
    };
    let (xs, ys) = (values(ext.min_x, ext.max_x, step), values(ext.min_y, ext.max_y, step_y));
    let all: Vec<(f64, bool)> = xs.iter().map(|x| (*x, true)).chain(ys.iter().map(|y| (*y, false))).collect();
    for (v, east) in all {
        let step = if east { step } else { step_y };
        lines.push(GridLine {
            pts: if east { easting(v) } else { northing(v) },
            label: g.measured_text(v, step, east, false),
            full: g.measured_text(v, step, east, true),
            lon: east,
            labelled: labelled(v, step, g.label_every),
            minor: false,
        });
    }
    let minor = |pts: Vec<Coord>, lon: bool| GridLine { pts, label: String::new(), full: String::new(), lon, labelled: false, minor: true };
    if let (Some(a), Some(z)) = (xs.first(), xs.last()) {
        for v in minor_values(*a, *z, step, g.minor_ticks) {
            lines.push(minor(easting(v), true));
        }
    }
    if let (Some(a), Some(z)) = (ys.first(), ys.last()) {
        for v in minor_values(*a, *z, step_y, g.minor_ticks) {
            lines.push(minor(northing(v), false));
        }
    }
}

/// A measured grid's lines for the map's own graticule ([`crate::mapgrid`]): each line's points
/// in longitude and latitude, its label (with a decimal comma or not) and whether it is an
/// easting. The lines a layout's grid draws ([`measured_grid_lines`]), without its minor ticks.
#[cfg(test)]
pub(crate) fn measured_lines(
    g: &Grid,
    tr: &rustgis_data::raster::Transformer,
    lonlats: &[Coord],
    comma: bool,
    lines: &mut Vec<(Vec<Coord>, String, bool)>,
) {
    measured_lines_saying(g, tr, lonlats, comma, lines, true);
}

/// [`measured_lines`], saying a step it widens when `say`.
pub(crate) fn measured_lines_saying(
    g: &Grid,
    tr: &rustgis_data::raster::Transformer,
    lonlats: &[Coord],
    comma: bool,
    lines: &mut Vec<(Vec<Coord>, String, bool)>,
    say: bool,
) {
    let mut all = Vec::new();
    measured_grid_lines_saying(g, tr, lonlats, &mut all, say);
    lines.extend(all.into_iter().filter(|l| !l.minor).map(|l| (l.pts, decimal(l.label, comma), l.lon)));
}

/// Where a polyline (in pixels) crosses the edges of a `w` × `h` frame, as (edge, position along
/// it): the top and bottom edges give x, the left and right ones y.
pub(super) fn edge_crossings(pts: &[(f32, f32)], w: f32, h: f32) -> Vec<(Edge, f32)> {
    let mut out = Vec::new();
    for pair in pts.windows(2) {
        let &[(x0, y0), (x1, y1)] = pair else { continue };
        for (edge, a, b, at) in [(Edge::Top, y0, y1, 0.0), (Edge::Bottom, y0, y1, h), (Edge::Left, x0, x1, 0.0), (Edge::Right, x0, x1, w)] {
            let (da, db) = (a - at, b - at);
            // Counted once where a vertex sits on the edge, and never along it.
            if !((da <= 0.0 && db > 0.0) || (da > 0.0 && db <= 0.0)) {
                continue;
            }
            let t = da / (da - db);
            let (along, limit) = match edge {
                Edge::Top | Edge::Bottom => (x0 + (x1 - x0) * t, w),
                Edge::Left | Edge::Right => (y0 + (y1 - y0) * t, h),
            };
            if along.is_finite() && (0.0..=limit).contains(&along) {
                out.push((edge, along));
            }
        }
    }
    out
}

/// A frame's edge, as the map crate names it for its grids' labels.
pub(super) use rustgis_map::layout::GridEdge as Edge;

/// The coordinate system of a measured grid on `map`: the grid's own, else the map's when it is
/// projected, else the WGS 84 UTM zone at `center` (longitude/latitude). With MGRS labels, only a
/// WGS 84 UTM zone: the one named, else the map's when it is one, else MGRS's zone at `center`,
/// or past 84° N and 80° S, where MGRS leaves UTM, the UPS grid of that pole.
/// `None` for one that can't be read or isn't projected.
pub fn measured_crs(g: &Grid, map: &Map, center: Coord) -> Option<rustgis_data::raster::Crs> {
    use rustgis_data::raster::Crs;
    use rustgis_map::layout::utm_zone_of;
    let utm = |(zone, north): (u8, bool)| Crs::from_epsg(if north { 32_600 } else { 32_700 } + u32::from(zone));
    let named = g.crs.as_deref().map(str::trim).filter(|c| !c.is_empty());
    let crs = match named {
        // (One longer than a command keeps, from a crafted project, isn't read each frame.)
        Some(c) if c.chars().count() > rustgis_map::layout::MAX_GRID_CRS => return None,
        Some(c) if g.mgrs => utm(utm_zone_of(c)?)?,
        Some(c) => Crs::parse(c).ok()?,
        // The map's own: its code (a preset, EPSG:, ESRI: or local:) as its PROJ definition.
        None => match &map.projection {
            rustgis_map::Projection::Custom(code) if g.mgrs => utm_zone_of(code).and_then(utm),
            rustgis_map::Projection::Custom(code) => rustgis_map::projection::lookup(code)
                .ok()
                .and_then(|(def, _)| Crs::parse(&def).ok())
                .or_else(|| Crs::parse(code).ok())
                .filter(|c| !c.is_geographic()),
            _ => None,
        }
        .map_or_else(
            || {
                // MGRS's zone at the centre keeps southern Norway's and Svalbard's wider zones.
                let c = Coord::new((center.x + 180.0).rem_euclid(360.0) - 180.0, center.y);
                match rustgis_geom::utm::utm_zone(c).filter(|_| g.mgrs) {
                    Some(zone) => utm((zone, center.y >= 0.0)),
                    // (No zone at a finite latitude: past the zones, at a pole.)
                    None if g.mgrs && c.is_finite() => Crs::from_epsg(u32::from(if center.y >= 0.0 { UPS_NORTH } else { UPS_SOUTH })),
                    None => Crs::from_epsg(rustgis_map::layout::utm_epsg(center.x, center.y)),
                }
            },
            Some,
        )?,
    };
    (!crs.is_geographic()).then_some(crs)
}

/// A step that draws about eight lines across `span`: 1, 2 or 5 times a power of ten.
pub(crate) fn nice_step(span: f64, smallest: f64) -> f64 {
    let rough = (span / 8.0).max(smallest);
    let p = 10f64.powf(rough.log10().floor());
    [1.0, 2.0, 5.0, 10.0].iter().map(|k| k * p).find(|s| *s >= rough).unwrap_or(10.0 * p)
}

/// The dark grey grid labels are in until a colour is set.
pub(super) const GRID_LABEL: Rgba = Rgba::rgb(0x20, 0x20, 0x20);

/// The places on the edges of a frame seen as `view` (its corners and points along each side) in
/// longitude/latitude, and whether an edge is past a globe's rim, places over the frame then added:
/// it sees the globe's limb, and a measured grid takes its bounds from the part of the globe inside
/// the frame too, the edges missing it.
fn edge_places(map: &Map, view: &View, globe: Option<&rustgis_map::globe::Globe>) -> (Vec<Coord>, bool) {
    let (w, h) = (view.width, view.height);
    let lonlat_at = |sx: f64, sy: f64| crate::mapgrid::at(map, view, globe, sx, sy);
    let mut edge_points = Vec::new();
    for i in 0..=8 {
        let t = f64::from(i) / 8.0;
        edge_points.extend([(w * t, 0.0), (w * t, h), (0.0, h * t), (w, h * t)]);
    }
    let mut lonlats: Vec<Coord> = edge_points.iter().filter_map(|&(sx, sy)| lonlat_at(sx, sy)).collect();
    let rim = globe.is_some() && lonlats.len() < edge_points.len();
    if rim {
        for i in 0..=16 {
            for j in 0..=16 {
                lonlats.extend(lonlat_at(w * f64::from(i) / 16.0, h * f64::from(j) / 16.0));
            }
        }
    }
    (lonlats, rim)
}

/// The coordinate system a measured grid is drawn in on a frame seen as `view`, and its
/// conversion; `ext` is the frame's extent, for a frame whose middle shows no place.
fn frame_system(
    map: &Map,
    view: &View,
    globe: Option<&rustgis_map::globe::Globe>,
    g: &Grid,
    ext: Extent,
) -> Option<(rustgis_data::raster::Crs, rustgis_data::raster::Transformer)> {
    let center = crate::mapgrid::at(map, view, globe, view.width / 2.0, view.height / 2.0).unwrap_or_else(|| ext.center());
    let crs = measured_crs(g, map, center)?;
    let tr = crs.transformer().ok()?;
    Some((crs, tr))
}

/// What a measured grid draws on a frame seen as `view`: its coordinate system and the steps
/// between eastings and between northings, one too fine for the frame as widened. `None` where no
/// grid is drawn.
pub fn measured_drawn(map: &Map, view: &View, g: &Grid) -> Option<(rustgis_data::raster::Crs, f64, f64)> {
    if map.projection == rustgis_map::Projection::Engineering {
        return None;
    }
    let globe = map.projection.is_globe().then(|| rustgis_map::globe::Globe::new(&view.camera, view.width, view.height));
    let (lonlats, rim) = edge_places(map, view, globe.as_ref());
    // As draw_one_grid takes it: a frame past the globe's rim has the whole Earth for its extent.
    let mut ext = if rim { Extent::new(-180.0, -90.0, 180.0, 90.0) } else { Extent::EMPTY };
    for c in &lonlats {
        ext.expand(*c);
    }
    if ext.is_empty() {
        return None;
    }
    let (crs, tr) = frame_system(map, view, globe.as_ref(), g, ext)?;
    let steps = measured_steps(g, &tr, &lonlats)?;
    Some((crs, steps.step, steps.step_y))
}

/// How large an emphasised label's small figures are, of its large ones.
pub(super) const SMALL_FIGURES: f32 = 0.7;

/// How a grid's labels are drawn: their type, size (pixels), colour and halo.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GridInk {
    t: LabelText,
    px: f32,
    color: Rgba,
    halo: Option<Rgba>,
    /// How far (pixels) a halo given a width reaches; 0 for the usual thin border, or none.
    reach: f32,
    /// Pixels a point.
    ppp: f32,
}

impl GridInk {
    /// `g`'s labels at `ppp` pixels a point, inside the frame (`inside`) or past it, upright or
    /// turned (`turned`).
    fn of(g: &Grid, ppp: f32, inside: bool, turned: bool) -> GridInk {
        let halo = g.halo_color(inside, turned);
        GridInk {
            t: g.text.clone(),
            px: g.label_pt() as f32 * 1.33 * ppp,
            color: g.text.color.unwrap_or(GRID_LABEL),
            halo,
            reach: if halo.is_some() { text::halo_reach_px(g.halo_width as f32, ppp) } else { 0.0 },
            ppp,
        }
    }

    /// Drawn as grid labels always were: the sans, one piece, a white halo or none.
    fn plain(&self, runs: &[(String, f32)]) -> bool {
        plain_type(&self.t) && runs.len() == 1 && self.reach <= 0.0 && self.halo.is_none_or(|h| h == rustgis_map::layout::DEFAULT_GRID_HALO)
    }

    /// How wide `s` is at `k` times the size.
    fn width(&self, s: &str, k: f32) -> f32 {
        let px = self.px * k;
        if plain_type(&self.t) { text::measure(s, px / 1.33, self.t.bold) } else { label_width(s, px, label_face(&self.t)) }
    }

    /// How wide the pieces `runs` are, side by side.
    fn runs_width(&self, runs: &[(String, f32)]) -> f32 {
        runs.iter().map(|(s, k)| self.width(s, *k)).sum()
    }

    /// `s` at `k` times the size in `color`, starting at `left`, its middle at `cy`.
    fn ink(&self, pm: &mut Canvas, s: &str, k: f32, left: f32, cy: f32, color: Rgba) {
        let px = self.px * k;
        if plain_type(&self.t) {
            text::text_at(pm, s, left, cy, px, color, self.t.bold, text::Align::Left, false);
        } else {
            label_at(pm, s, left, cy, px, color, label_face(&self.t), false);
        }
    }

    /// The pieces `runs` side by side, centred on (`cx`, `cy`): the small ones raised to the
    /// large ones' tops, every halo under every piece.
    fn draw(&self, pm: &mut Canvas, runs: &[(String, f32)], cx: f32, cy: f32) {
        if self.plain(runs) {
            if let Some((s, _)) = runs.first() {
                text::text_at(pm, s, cx, cy, self.px, self.color, self.t.bold, text::Align::Center, self.halo.is_some());
            }
            return;
        }
        let raised = |k: f32| cy - (self.px - self.px * k) * 0.45;
        let left = cx - self.runs_width(runs) / 2.0;
        if let Some(h) = self.halo.filter(|_| self.reach > 0.0) {
            // Its own width: all round the letters, as a text's.
            let mut x = left;
            for (s, k) in runs {
                let (px, at) = (self.px * k, (x, raised(*k)));
                let halo = (h, f64::from(self.reach / (1.33 * self.ppp)));
                if plain_type(&self.t) {
                    let face = text::Face { bold: self.t.bold, ..text::Face::default() };
                    text::styled_halo_at(pm, s, at.0, at.1, px, face, 0.0, halo, self.ppp);
                } else {
                    label_halo_at(pm, s, at, px, label_face(&self.t), false, halo, f64::from(self.ppp));
                }
                x += self.width(s, *k);
            }
        } else if let Some(h) = self.halo {
            let r = (self.px * 0.09).max(1.0);
            let mut x = left;
            for (s, k) in runs {
                for (dx, dy) in [(-r, 0.0), (r, 0.0), (0.0, -r), (0.0, r)] {
                    self.ink(pm, s, *k, x + dx, raised(*k) + dy, h);
                }
                x += self.width(s, *k);
            }
        }
        let mut x = left;
        for (s, k) in runs {
            self.ink(pm, s, *k, x, raised(*k), self.color);
            x += self.width(s, *k);
        }
    }

    /// The pieces `runs` centred on (`cx`, `cy`), turned to read from bottom to top.
    /// Kept as glyphs turned when `pm` records, else drawn upright and turned as pixels.
    fn draw_turned(&self, pm: &mut Canvas, runs: &[(String, f32)], cx: f32, cy: f32) {
        // Whole pixels throughout, so the quarter turn moves pixels without resampling them.
        let tw = (self.runs_width(runs) + self.px * 0.4 + 2.0 * self.reach).ceil().max(1.0);
        let th = (self.px * 1.6 + 2.0 * self.reach).ceil().max(1.0);
        let (x, y) = ((cx - th / 2.0).round(), (cy + tw / 2.0).round());
        let t = Transform::from_row(0.0, -1.0, 1.0, 0.0, x, y);
        if pm.is_recording() {
            pm.with_transform(t, |c| self.draw(c, runs, tw / 2.0, th / 2.0));
            return;
        }
        let Some(mut tmp) = Canvas::new(tw as u32, th as u32) else { return };
        self.draw(&mut tmp, runs, tw / 2.0, th / 2.0);
        pm.draw_pixmap(
            0,
            0,
            tmp.pixmap().as_ref(),
            &PixmapPaint { quality: tiny_skia::FilterQuality::Nearest, ..PixmapPaint::default() },
            t,
            None,
        );
    }

    /// The pieces `runs` across an `edge`'s line (turned when `turned`): how far they reach
    /// from it, and how long they are along it.
    fn extent(&self, edge: Edge, runs: &[(String, f32)], turned: bool) -> (f32, f32) {
        // A wide halo's room is the label's.
        let (w, h) = (self.runs_width(runs) + 2.0 * self.reach, self.px + 2.0 * self.reach);
        let side = matches!(edge, Edge::Left | Edge::Right);
        // Along a side upright, or along the top or bottom turned: a line high along the edge.
        if side != turned { (w, h) } else { (h, w) }
    }

    /// The pieces `runs` beside `edge`, `gap` pixels from its line at `line` (inside the frame
    /// when `inward`), centred on `at` along it, turned when `turned`.
    /// Gives the label's box as drawn: left, top, right, bottom, in pixels.
    fn draw_at(
        &self,
        pm: &mut Canvas,
        runs: &[(String, f32)],
        edge: Edge,
        (line, at): (f32, f32),
        gap: f32,
        inward: bool,
        turned: bool,
    ) -> [f32; 4] {
        let (depth, along) = self.extent(edge, runs, turned);
        // A line high out from the edge: its middle 0.4 of a line in (0.45 outside), as the
        // labels always sat; a label's length out: its middle half of it in.
        let side = matches!(edge, Edge::Left | Edge::Right);
        let half = if side != turned {
            depth / 2.0
        } else if inward {
            self.px * 0.4 + self.reach
        } else {
            self.px * 0.45 + self.reach
        };
        let out = gap + half;
        // Away from the frame's middle: outward from the top and left edges is up and left.
        let sign = match (edge, inward) {
            (Edge::Top | Edge::Left, true) | (Edge::Bottom | Edge::Right, false) => 1.0,
            _ => -1.0,
        };
        let (cx, cy) = if side { (line + sign * out, at) } else { (at, line + sign * out) };
        if turned {
            self.draw_turned(pm, runs, cx, cy)
        } else {
            self.draw(pm, runs, cx, cy)
        }
        // Half its size across and down, its halo and descenders included.
        let pad = self.px * 0.1;
        let (hw, hh) = if side { (depth / 2.0 + pad, along / 2.0 + pad) } else { (along / 2.0 + pad, depth / 2.0 + pad) };
        [cx - hw, cy - hh, cx + hw, cy + hh]
    }
}

/// A label's pieces as drawn, each with its size (of the label's): the decimal comma applied, and
/// an emphasised measured value split into its small leading figures, its large kilometres and
/// its small rest.
pub(super) fn label_runs(g: &Grid, s: &str, comma: bool) -> Vec<(String, f32)> {
    let pieces = if g.kind == GridKind::Measured && g.emphasis { emphasis(s) } else { vec![(s.to_string(), 1.0)] };
    pieces.into_iter().filter(|(t, _)| !t.is_empty()).map(|(t, k)| (decimal(t, comma), k)).collect()
}

/// `s` (a measured value: a sign, figures perhaps with thousands apart, decimals and a unit) as
/// topographic maps print it: the two figures before the last three of its whole part large,
/// the rest small. A value of fewer than four whole figures is large throughout.
pub(super) fn emphasis(s: &str) -> Vec<(String, f32)> {
    let chars: Vec<char> = s.chars().collect();
    let start = usize::from(chars.first() == Some(&'-'));
    let end = chars.iter().skip(start).position(|c| !(c.is_ascii_digit() || *c == ',')).map_or(chars.len(), |i| i + start);
    let figures: Vec<usize> = (start..end).filter(|&i| chars.get(i).is_some_and(char::is_ascii_digit)).collect();
    let n = figures.len();
    if n < 4 {
        return vec![(s.to_string(), 1.0)];
    }
    // The two figures before the last three (the one, of four).
    let (Some(&from), Some(&to)) = (figures.get(n.saturating_sub(5)), figures.get(n - 4)) else {
        return vec![(s.to_string(), 1.0)];
    };
    let part = |a: usize, z: usize| chars.get(a..z).map(|c| c.iter().collect::<String>()).unwrap_or_default();
    vec![(part(0, from), SMALL_FIGURES), (part(from, to + 1), 1.0), (part(to + 1, chars.len()), SMALL_FIGURES)]
}

/// A label kept, to draw past the frame's edges: its edge, place along it (pixels of the frame's
/// picture), pieces, look, whether it is turned, and how far it is moved off the edge (mm).
#[derive(Clone, Debug)]
pub(super) struct OutsideLabel {
    edge: Edge,
    at: f32,
    runs: Vec<(String, f32)>,
    /// Its look at one pixel a point.
    ink: GridInk,
    turned: bool,
    offset: f64,
}

/// A grid over a frame: lines across it, ticks along its edges or both, labelled at the edges the
/// grid names. A graticule's lines are latitudes and longitudes; a measured grid's are eastings and
/// northings in its coordinate system, bent through it onto the map.
/// Draws `g` (and its second) over a frame's picture `pm`; their labels too, unless they go
/// outside the frame (`Grid::outside`): those are returned for the page to draw past the
/// frame's edges ([`outside_labels`]). With them, the labels drawn on the frame: each one's edge
/// and its box in points (left, top, right, bottom).
pub(super) fn draw_grid(pm: &mut Canvas, map: &Map, view: &View, g: &Grid, comma: bool) -> (Vec<OutsideLabel>, Vec<(Edge, [f32; 4])>) {
    let (mut out, mut drawn) = draw_one_grid(pm, map, view, g, comma);
    if let Some(second) = &g.second {
        let (o, d) = draw_one_grid(pm, map, view, second, comma);
        out.extend(o);
        drawn.extend(d);
    }
    (out, drawn)
}

pub(super) fn draw_one_grid(pm: &mut Canvas, map: &Map, view: &View, g: &Grid, comma: bool) -> (Vec<OutsideLabel>, Vec<(Edge, [f32; 4])>) {
    // A local engineering drawing's frame shows no place on the Earth (#1971).
    if map.projection == rustgis_map::Projection::Engineering {
        return Default::default();
    }
    let ppp = view.pixels_per_point as f32;
    // Its labels' size against the default (#2581): their room from the edge and between them,
    // and MGRS squares' names, follow in proportion, a point at the default being `unit` pixels.
    let k = (g.label_pt() / GRID_LABEL_PT).max(0.0) as f32;
    let unit = ppp * k;
    let (w, h) = (view.width, view.height);
    // On a globe, through the globe as the frame draws it (#2337): through the flat camera the
    // lines would be laid out as a flat world around it.
    let globe = map.projection.is_globe().then(|| rustgis_map::globe::Globe::new(&view.camera, w, h));
    let lonlat_at = |sx: f64, sy: f64| crate::mapgrid::at(map, view, globe.as_ref(), sx, sy);
    // The frame's edges in longitude/latitude. A frame with an edge past the globe's rim has the
    // whole Earth's graticule, the lines behind the globe left out where they are drawn.
    let (lonlats, rim) = edge_places(map, view, globe.as_ref());
    let world = Extent::new(-180.0, -90.0, 180.0, 90.0);
    let mut ext = if rim { world } else { Extent::EMPTY };
    for c in &lonlats {
        ext.expand(*c);
    }
    if ext.is_empty() {
        return Default::default();
    }
    let mut lines: Vec<GridLine> = Vec::new();
    // A measured grid's MGRS squares: each one's name and middle, in the frame's points.
    let mut squares = Vec::new();
    match g.kind {
        GridKind::Graticule => {
            // Over the extent of the frame's corners and midpoints, as it always was (its step and
            // lines unchanged for the layouts made before measured grids).
            let mut corners = if rim { world } else { Extent::EMPTY };
            for (sx, sy) in [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h), (w / 2.0, 0.0), (w / 2.0, h), (0.0, h / 2.0), (w, h / 2.0)] {
                if let Some(c) = lonlat_at(sx, sy) {
                    corners.expand(c);
                }
            }
            graticule_lines(g, corners, &mut lines);
        }
        GridKind::Measured => {
            let Some((crs, tr)) = frame_system(map, view, globe.as_ref(), g, ext) else { return Default::default() };
            measured_grid_lines(g, &tr, &lonlats, &mut lines);
            // The grid's UTM zone, or 0 for a UPS grid, as MGRS writes no zone number there.
            let zone = match crs.epsg() {
                UPS_NORTH | UPS_SOUTH => Some(0),
                code => rustgis_map::layout::utm_zone_of(&code.to_string()).map(|(zone, _)| zone),
            };
            if g.mgrs
                && g.labels
                && let Some(zone) = zone
            {
                let size = |s: &str| (text::measure(s, MGRS_LABEL_PT * k, true), MGRS_LABEL_PT * k * 1.33 * 1.2);
                squares = mgrs_squares(map, view, globe.as_ref(), zone, &tr, size);
            }
        }
    }
    // A tilted frame's lines break where they pass behind the eye, a globe's behind its horizon.
    let to_px = |c: Coord| {
        match &globe {
            Some(on) => on.forward(c),
            None => map.to_map(c).and_then(|m| view.camera.try_to_screen(m, w, h)),
        }
        .map(|(x, y)| (x as f32 * ppp, y as f32 * ppp))
        .filter(|(x, y)| x.is_finite() && y.is_finite())
    };
    let (pw, ph) = (pm.width() as f32, pm.height() as f32);
    let width = g.width.max(0.0) as f32 * ppp;
    let tick = if g.style.ticks() { (g.tick_length * PT_PER_MM) as f32 * ppp } else { 0.0 };
    // Minor ticks half a tick long (half the length set when the grid draws lines only).
    let minor_tick = (g.tick_length * PT_PER_MM) as f32 * ppp * 0.5;
    let mut lines_pb = PathBuilder::new();
    let mut ticks: Vec<((f32, f32), (f32, f32))> = Vec::new();
    // Each label's edge, place along it, text (and whole), and whether it is a meridian's.
    let mut labels: Vec<(Edge, f32, String, bool)> = Vec::new();
    let mut whole: Vec<(Edge, f32, String)> = Vec::new();
    for line in lines {
        let px: Vec<Option<(f32, f32)>> = line.pts.into_iter().map(to_px).collect();
        // Runs of points that projected, so a line breaks where its projection does.
        for run in px.split(|p| p.is_none()) {
            let run: Vec<(f32, f32)> = run.iter().flatten().copied().collect();
            if g.style.lines() && !line.minor {
                for (i, (x, y)) in run.iter().enumerate() {
                    if i == 0 { lines_pb.move_to(*x, *y) } else { lines_pb.line_to(*x, *y) }
                }
            }
            for (edge, at) in edge_crossings(&run, pw, ph) {
                let len = if line.minor { minor_tick } else { tick };
                if len > 0.0 {
                    let (a, b) = match edge {
                        Edge::Top => ((at, 0.0), (at, len)),
                        Edge::Bottom => ((at, ph), (at, ph - len)),
                        Edge::Left => ((0.0, at), (len, at)),
                        Edge::Right => ((pw, at), (pw - len, at)),
                    };
                    ticks.push((a, b));
                }
                let shown = match edge {
                    Edge::Top => g.edges.top,
                    Edge::Bottom => g.edges.bottom,
                    Edge::Left => g.edges.left,
                    Edge::Right => g.edges.right,
                };
                if g.labels && shown && line.labelled && !line.minor {
                    labels.push((edge, at, line.label.clone(), line.lon));
                    whole.push((edge, at, line.full.clone()));
                }
            }
        }
    }
    let paint_line = paint(g.color, 1.0);
    // Solid lines and their ticks are one path, so a see-through colour isn't darker where they
    // meet; dashed or dotted lines leave the ticks solid.
    let solid = g.dash == rustgis_map::layout::GridDash::Solid;
    let mut ticks_pb = PathBuilder::new();
    for (a, b) in ticks {
        let pb = if solid { &mut lines_pb } else { &mut ticks_pb };
        pb.move_to(a.0, a.1);
        pb.line_to(b.0, b.1);
    }
    if let Some(p) = lines_pb.finish() {
        let dash = match g.dash {
            rustgis_map::layout::GridDash::Solid => None,
            rustgis_map::layout::GridDash::Dashed => tiny_skia::StrokeDash::new(vec![width.max(ppp) * 6.0, width.max(ppp) * 4.0], 0.0),
            rustgis_map::layout::GridDash::Dotted => tiny_skia::StrokeDash::new(vec![width.max(ppp) * 0.01, width.max(ppp) * 2.5], 0.0),
        };
        let cap = if g.dash == rustgis_map::layout::GridDash::Dotted { LineCap::Round } else { LineCap::Butt };
        pm.stroke_path(&p, &paint_line, &Stroke { width, dash, line_cap: cap, ..Stroke::default() }, Transform::identity(), None);
    }
    if let Some(p) = ticks_pb.finish() {
        pm.stroke_path(&p, &paint_line, &Stroke { width, ..Stroke::default() }, Transform::identity(), None);
    }
    let inside = !g.outside;
    let runs = |s: &str| label_runs(g, s, comma);
    let ink = |edge: Edge| GridInk::of(g, ppp, inside, g.vertical(edge));
    let along = |edge: Edge, s: &str| ink(edge).extent(edge, &runs(s), g.vertical(edge)).1;
    let label_px = g.label_pt() as f32 * 1.33 * ppp;
    // How far a label inside the frame reaches in from its edge, past the ticks and its offset;
    // one past the frame takes no room in it.
    let label_inset = tick + 3.0 * unit + (g.label_offset * PT_PER_MM) as f32 * ppp;
    let across = |edge: Edge, s: &str| if inside { label_inset + ink(edge).extent(edge, &runs(s), g.vertical(edge)).0 } else { 0.0 };
    let mut kept = kept_labels(labels.clone(), (pw, ph), (along, across), label_px, ppp);
    // The labels nearest each corner written whole, where they still fit.
    if g.kind == GridKind::Measured && g.full_corners && !kept.is_empty() {
        let mut ends: Vec<(Edge, f32)> = Vec::new();
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            let on: Vec<f32> = kept.iter().filter(|(e, ..)| *e == edge).map(|(_, at, _)| *at).collect();
            if let (Some(a), Some(z)) = (on.iter().copied().reduce(f32::min), on.iter().copied().reduce(f32::max)) {
                ends.push((edge, a));
                ends.push((edge, z));
            }
        }
        let is_end = |edge: Edge, at: f32| ends.iter().any(|(e, a)| *e == edge && *a == at);
        let relabelled: Vec<(Edge, f32, String, bool)> = labels
            .iter()
            .zip(&whole)
            .filter(|((e, at, ..), _)| kept.iter().any(|(ke, ka, _)| ke == e && ka == at))
            .map(|((e, at, s, lon), (_, _, full))| (*e, *at, if is_end(*e, *at) { full.clone() } else { s.clone() }, *lon))
            .collect();
        kept = kept_labels(relabelled, (pw, ph), (along, across), label_px, ppp);
    }
    for (s, x, y) in squares {
        text::text_at(
            pm,
            &s,
            x * ppp,
            y * ppp,
            MGRS_LABEL_PT * 1.33 * unit,
            g.text.color.unwrap_or(GRID_LABEL),
            true,
            text::Align::Center,
            true,
        );
    }
    if g.outside {
        // Their look at one pixel a point: the page draws them at its own.
        let out = kept
            .into_iter()
            .map(|(edge, at, s)| OutsideLabel {
                edge,
                at,
                runs: runs(&s),
                ink: GridInk::of(g, 1.0, false, g.vertical(edge)),
                turned: g.vertical(edge),
                offset: g.label_offset,
            })
            .collect();
        return (out, Vec::new());
    }
    // Labels sit just inside the frame, past the ticks: 3 points at the default size, in
    // proportion at another (#2581).
    let inset = tick + 3.0 * unit + (g.label_offset * PT_PER_MM) as f32 * ppp;
    // Each label drawn: its edge and its box in points, for the attribution to keep clear of.
    let mut drawn = Vec::new();
    for (edge, at, s) in kept {
        let line = match edge {
            Edge::Top | Edge::Left => 0.0,
            Edge::Bottom => ph,
            Edge::Right => pw,
        };
        let b = ink(edge).draw_at(pm, &runs(&s), edge, (line, at), inset, true, g.vertical(edge));
        drawn.push((edge, b.map(|v| v / ppp)));
    }
    (Vec::new(), drawn)
}

/// How far (mm) a grid's outside labels reach past its frame's edges, at least (see
/// [`Grid::outside_reach`]).
pub const OUTSIDE_LABEL_MM: f64 = rustgis_map::layout::MIN_OUTSIDE_REACH;

/// A grid's labels past its frame's edges (`Grid::outside`), on the page `pm`: `labels` from
/// [`draw_grid`] in pixels of the frame's picture, which is `up` page pixels each and placed at
/// (`x0`, `y0`), `w` × `h` page pixels.
pub(super) fn outside_labels(pm: &mut Canvas, labels: Vec<OutsideLabel>, (x0, y0, w, h): (f32, f32, f32, f32), up: f32, ppp: f32) {
    for l in labels {
        let ink = GridInk { px: l.ink.px * ppp, reach: l.ink.reach * ppp, ppp, ..l.ink };
        let gap = (1.5 + l.offset) as f32 * PT_PER_MM as f32 * ppp;
        let (line, at) = match l.edge {
            Edge::Top => (y0, x0 + l.at * up),
            Edge::Bottom => (y0 + h, x0 + l.at * up),
            Edge::Left => (x0, y0 + l.at * up),
            Edge::Right => (x0 + w, y0 + l.at * up),
        };
        let _ = ink.draw_at(pm, &l.runs, l.edge, (line, at), gap, false, l.turned);
    }
}

/// The size of a measured grid's MGRS square labels, in points.
pub(super) const MGRS_LABEL_PT: f32 = 10.0;
/// The places across and down a frame where [`mgrs_squares`] looks which square shows.
pub(super) const MGRS_SAMPLES: u32 = 32;

/// WGS 84's UPS grids, north and south.
const UPS_NORTH: u16 = 32_661;
const UPS_SOUTH: u16 = 32_761;

/// Where a measured grid in UTM zone `zone`, or a UPS grid for zone 0 (`tr` its transformer), names its MGRS 100 km squares on
/// a frame showing `map` in `view` (through `globe` on a globe, as its lines): each square of the
/// zone, and of each latitude band, that shows, by its grid zone designation and letters
/// (`32T MT`), at the middle of what shows of it, in the frame's points. Only where all of the
/// label, `size(text)` points across and down, stays in its square and well inside the frame,
/// clear of the edge labels. Squares the zone's eastings reach past its edges (a frame across two
/// zones) are named in the other zone, so not here. A UPS grid's squares are named by their polar
/// half and letters (`Z AH`), with no zone number.
pub(super) fn mgrs_squares(
    map: &Map,
    view: &View,
    globe: Option<&rustgis_map::globe::Globe>,
    zone: u8,
    tr: &rustgis_data::raster::Transformer,
    size: impl Fn(&str) -> (f32, f32),
) -> Vec<(String, f32, f32)> {
    use rustgis_geom::utm;
    let (w, h) = (view.width, view.height);
    // The square, and band, a place on the frame is in: none outside the zone. On a globe, the
    // place the globe draws there, as the grid's lines (#2337).
    let square = |sx: f64, sy: f64| -> Option<(i64, i64, char)> {
        let c = crate::mapgrid::at(map, view, globe, sx, sy)?;
        // (A copy of the world past ±180° is the same place.)
        let c = Coord::new((c.x + 180.0).rem_euclid(360.0) - 180.0, c.y);
        // Zone 0 is UPS's, which has the places no UTM zone does.
        if utm::utm_zone(c).unwrap_or(0) != zone {
            return None;
        }
        // The latitude band, or in the polar areas the half's letter.
        let band = if zone == 0 { rustgis_geom::to_mgrs(c, 0)?.to_string().chars().next()? } else { utm::latitude_band(c.y)? };
        let p = tr.from_lonlat(c)?;
        // Across the Equator from the grid's hemisphere, the northing MGRS gives there: the other
        // hemisphere's, 10,000 km apart.
        let y = match (c.y < 0.0, p.y) {
            _ if zone == 0 => p.y,
            (true, y) if y < 0.0 => y + 10_000_000.0,
            (false, y) if y >= 10_000_000.0 => y - 10_000_000.0,
            (_, y) => y,
        };
        let (e, n) = ((p.x / 100_000.0).floor(), (y / 100_000.0).floor());
        (e.is_finite() && n.is_finite()).then_some((e as i64, n as i64, band))
    };
    // Each square's samples: their sum across and down, and how many.
    let mut seen: std::collections::BTreeMap<(i64, i64, char), (f64, f64, u32)> = std::collections::BTreeMap::new();
    for i in 0..MGRS_SAMPLES {
        for j in 0..MGRS_SAMPLES {
            let (sx, sy) = (w * (f64::from(i) + 0.5) / f64::from(MGRS_SAMPLES), h * (f64::from(j) + 0.5) / f64::from(MGRS_SAMPLES));
            if let Some(k) = square(sx, sy) {
                let e = seen.entry(k).or_default();
                *e = (e.0 + sx, e.1 + sy, e.2 + 1);
            }
        }
    }
    let mut out = Vec::new();
    for ((e, n, band), (sx, sy, count)) in seen {
        let (cx, cy) = (sx / f64::from(count), sy / f64::from(count));
        let text = if zone == 0 {
            // UPS's letters are those of the place at the label's middle, in the square.
            let at = crate::mapgrid::at(map, view, globe, cx, cy).filter(|_| square(cx, cy) == Some((e, n, band)));
            let Some(name) = at.and_then(|c| rustgis_geom::to_mgrs(c, 0)) else { continue };
            name.to_string()
        } else {
            let mid = |k: i64| (k as f64 + 0.5) * 100_000.0;
            let Some((column, row)) = utm::square_letters(zone, mid(e), mid(n)) else { continue };
            format!("{zone:02}{band} {column}{row}")
        };
        let (tw, th) = size(&text);
        let (hw, hh) = (f64::from(tw) / 2.0 + 2.0, f64::from(th) / 2.0 + 2.0);
        // Clear of the edges' labels: three label heights in from each edge.
        let margin = 3.0 * f64::from(th);
        if cx - hw < margin || cx + hw > w - margin || cy - hh < margin || cy + hh > h - margin {
            continue;
        }
        let corners = [(cx - hw, cy - hh), (cx + hw, cy - hh), (cx - hw, cy + hh), (cx + hw, cy + hh)];
        if corners.iter().all(|&(x, y)| square(x, y) == Some((e, n, band))) {
            out.push((text, cx as f32, cy as f32));
        }
    }
    out
}

/// The graticule labels drawn, of those at each edge crossing (`labels`: edge, place along it,
/// text, a meridian's or not) on a frame `size` pixels, `label_h` tall: away from the corners (all
/// of a label, `along` its edge, fits, and none at a side's ends by a top or bottom label), within
/// the frame across (how far it reaches in from its edge, `across`, at most the frame's other side:
/// one reaching further in is left out, at any size, rather than cut by the frame), and none over
/// another. Meridians are labelled along the top and bottom and parallels along the sides first; a
/// line that leaves the frame through the other edges (a slanting meridian on a projected map) is
/// labelled there only well clear of the labels already set on that edge. Their room from the
/// corners and between them is in `unit`s, a point at the labels' default size in pixels, so it
/// follows their size.
/// A label left out for want of room is thinning, as on any map, not a loss to report: the grid
/// still shows its lines, and the user guide says labels go where there is room.
pub(super) fn kept_labels(
    mut labels: Vec<(Edge, f32, String, bool)>,
    (pw, ph): (f32, f32),
    (along, across): (impl Fn(Edge, &str) -> f32, impl Fn(Edge, &str) -> f32),
    label_h: f32,
    unit: f32,
) -> Vec<(Edge, f32, String)> {
    let own_edge = |edge: Edge, lon: bool| matches!(edge, Edge::Top | Edge::Bottom) == lon;
    labels.sort_by_key(|(edge, _, _, lon)| !own_edge(*edge, *lon));
    let mut taken: Vec<(Edge, f32, f32)> = Vec::new();
    let mut kept = Vec::new();
    for (edge, at, s, lon) in labels {
        let length = along(edge, &s);
        let side = matches!(edge, Edge::Left | Edge::Right);
        let (limit, room) = if side { (ph, pw) } else { (pw, ph) };
        if across(edge, &s) > room {
            continue;
        }
        // A side's labels keep two label heights from the corners, below the top's labels and
        // above the bottom's, so a corner holds no two.
        let margin = (length / 2.0 + 3.0 * unit).max(12.0 * unit).max(if side { 2.0 * label_h } else { 0.0 });
        if at < margin || at > limit - margin {
            continue;
        }
        let (a, z) = (at - length / 2.0 - 2.0 * unit, at + length / 2.0 + 2.0 * unit);
        // Off its own edge, a label keeps a further length of its own clear of the others, so
        // it doesn't read as one of theirs.
        let clear = if own_edge(edge, lon) { 0.0 } else { length };
        if taken.iter().any(|(e, ta, tz)| *e == edge && a - clear < *tz && *ta < z + clear) {
            continue;
        }
        taken.push((edge, a, z));
        kept.push((edge, at, s));
    }
    kept
}
