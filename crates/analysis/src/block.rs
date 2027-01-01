//! A block of the ground between wells (ARutGIS): the triangles they make, and the prisms Aquifer
//! Block fills them with seen from above at a slant, drawn flat, whole and with its units apart.

use std::collections::BTreeMap;

use geo::{Area, BoundingRect, LineString, MultiPolygon, Polygon};
use rustgis_data::overlay::Overlay;
use rustgis_data::{Dataset, Geometry};
use rustgis_geom::Coord;

/// The most wells a block is made between.
pub const MAX_WELLS: usize = 1_000;
/// How much shorter than across the ground is drawn away from the eye.
pub(crate) const SLANT: f64 = 0.55;

/// Flat ground round the middle of some places near enough to be flat: metres east and north of it.
pub(crate) struct Flat {
    mid: P2,
    east: f64,
    north: f64,
}

impl Flat {
    pub(crate) fn of(places: &[Coord]) -> Flat {
        let n = places.len().max(1) as f64;
        let mid = places.iter().fold((0.0, 0.0), |s, c| (s.0 + c.x / n, s.1 + c.y / n));
        let ground = |a: (f64, f64), b: (f64, f64)| rustgis_geom::wgs84_distance_m(Coord::new(a.0, a.1), Coord::new(b.0, b.1)) * 100.0;
        let east = ground((mid.0 - 0.005, mid.1), (mid.0 + 0.005, mid.1));
        let north = ground((mid.0, mid.1 - 0.005), (mid.0, mid.1 + 0.005));
        Flat { mid, east, north }
    }

    pub(crate) fn to(&self, c: Coord) -> P2 {
        ((c.x - self.mid.0) * self.east, (c.y - self.mid.1) * self.north)
    }

    pub(crate) fn back(&self, p: P2) -> Coord {
        Coord::new(self.mid.0 + p.0 / self.east, self.mid.1 + p.1 / self.north)
    }
}

/// Metres east and north of the middle of some places, for ones near enough to be flat.
pub(crate) fn flatten(places: &[Coord]) -> Vec<P2> {
    let flat = Flat::of(places);
    places.iter().map(|c| flat.to(*c)).collect()
}

type P2 = (f64, f64);

/// Twice a triangle's area, above 0 when it runs anticlockwise.
pub(crate) fn twice(a: P2, b: P2, c: P2) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

/// The middle of the circle through a triangle's corners, and its radius squared.
fn circle(a: P2, b: P2, c: P2) -> Option<(P2, f64)> {
    let d = 2.0 * twice(a, b, c);
    if d.abs() < 1e-9 {
        return None;
    }
    let (p, q) = ((b.0 - a.0, b.1 - a.1), (c.0 - a.0, c.1 - a.1));
    let (pp, qq) = (p.0 * p.0 + p.1 * p.1, q.0 * q.0 + q.1 * q.1);
    let (x, y) = ((q.1 * pp - p.1 * qq) / d, (p.0 * qq - q.0 * pp) / d);
    Some(((a.0 + x, a.1 + y), x * x + y * y))
}

/// The Delaunay triangles of some places, each anticlockwise: no place lies in the circle through
/// the corners of a triangle. Slivers along the outside, under a degree wide, are left out.
pub(crate) fn triangles(places: &[P2]) -> Result<Vec<[usize; 3]>, String> {
    let far = places.iter().fold(1.0f64, |m, p| m.max(p.0.abs()).max(p.1.abs())) * 1.0e4;
    let n = places.len();
    let mut all = places.to_vec();
    all.extend([(-far, -far), (far, -far), (0.0, far)]);
    let at = |all: &[P2], t: [usize; 3]| -> Option<[P2; 3]> { Some([*all.get(t[0])?, *all.get(t[1])?, *all.get(t[2])?]) };
    let round = |all: &[P2], t: [usize; 3]| at(all, t).and_then(|[a, b, c]| circle(a, b, c)).map(|(c, r)| (t, c, r));
    let mut made: Vec<_> = round(&all, [n, n + 1, n + 2]).into_iter().collect();
    for (i, p) in places.iter().enumerate() {
        crate::control::check()?;
        let mut edges: BTreeMap<(usize, usize), (usize, usize, u8)> = BTreeMap::new();
        made.retain(|(t, c, r)| {
            let inside = (p.0 - c.0).powi(2) + (p.1 - c.1).powi(2) < r * (1.0 - 1e-12);
            if inside {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    edges.entry((a.min(b), a.max(b))).or_insert((a, b, 0)).2 += 1;
                }
            }
            !inside
        });
        made.extend(edges.into_values().filter(|e| e.2 == 1).filter_map(|(a, b, _)| round(&all, [a, b, i])));
    }
    let narrow = |[a, b, c]: [P2; 3]| {
        let long = [(a, b), (b, c), (c, a)].iter().map(|(p, q)| (p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).fold(0.0, f64::max);
        twice(a, b, c).abs() < long * 0.0175
    };
    Ok(made.into_iter().map(|m| m.0).filter(|t| t.iter().all(|i| *i < n) && at(&all, *t).is_some_and(|c| !narrow(c))).collect())
}

/// How a block is seen and the room it is drawn in.
#[derive(Clone, Copy, Debug)]
pub struct BlockView {
    /// Degrees clockwise from north the eye looks.
    pub heading: f64,
    /// How many times as tall as distances heights are. None: as fits the room.
    pub exaggeration: Option<f64>,
    /// The room, millimetres: each of the two drawings has all of it.
    pub width: f64,
    pub height: f64,
}

/// What is seen of one unit's top, or of one of its sides.
#[derive(Clone, Debug)]
pub struct BlockFace {
    pub unit: String,
    /// The polygons seen, each its rings.
    pub shape: Shape,
}

/// The polygons of a face, each its rings.
pub type Shape = Vec<Vec<Vec<Coord>>>;

/// A drawing of the block.
#[derive(Clone, Debug)]
pub struct BlockFaces {
    pub faces: Vec<BlockFace>,
    /// What is drawn darker for the way it slopes, 1 to 3.
    pub shades: Vec<(Shape, u8)>,
}

/// One unit of the block.
#[derive(Clone, Debug)]
pub struct BlockUnit {
    pub unit: String,
    /// Square metres it is known over, and cubic metres it fills there.
    pub area: f64,
    pub volume: f64,
    /// Whether a log ends in it, so that it may go deeper.
    pub at_least: bool,
    /// Where its name goes when the units are apart: its right end. None: it isn't among them.
    pub side: Option<Coord>,
}

/// One well as the whole block shows it.
#[derive(Clone, Debug)]
pub struct BlockWell {
    pub id: String,
    pub place: Coord,
    /// Heights of its head and of the lowest unit's base there, metres.
    pub top: f64,
    pub bottom: f64,
    pub head: Coord,
}

/// A block laid out.
#[derive(Clone, Debug)]
pub struct Block {
    pub whole: BlockFaces,
    pub apart: BlockFaces,
    /// From the top one down.
    pub units: Vec<BlockUnit>,
    pub wells: Vec<BlockWell>,
    /// The outline of the ground it covers.
    pub ground: Vec<Vec<Coord>>,
    /// The line it is cut along, when it is along one.
    pub cut: Option<Vec<Coord>>,
    /// The share of the ground between the wells it covers, 0 to 1: less than 1 when what lies far
    /// from a well is left blank.
    pub share: f64,
    /// Metres to a millimetre across the drawing.
    pub metres: f64,
    pub exaggeration: f64,
    /// Which way north runs on the drawing, a millimetre on the ground long.
    pub north: Coord,
}

/// One unit within one triangle.
struct Prism {
    /// Its corners' wells, anticlockwise.
    at: [usize; 3],
    unit: usize,
    top: [f64; 3],
    bottom: [f64; 3],
}

/// Metres to a millimetre across the drawing, and millimetres to a metre of height, for ground
/// `wide` across and `away` from the eye as drawn, and `tall` metres of heights: at most `share` of
/// the room's height goes to them.
pub(crate) fn scales(wide: f64, away: f64, tall: f64, view: BlockView, share: f64) -> (f64, f64) {
    let metres = (wide / view.width).max(away / (view.height * 0.5));
    let metres = view.exaggeration.map_or(metres, |e| metres.max((away + tall * e) / view.height));
    // A scale that reads easily: two figures, rounded up.
    let two = 10f64.powf(metres.log10().floor() - 1.0);
    let metres = (metres / two * (1.0 - 1e-9)).ceil() * two;
    let exaggeration = view.exaggeration.unwrap_or_else(|| {
        let left = view.height - away / metres;
        crate::fence::plain((left.min(view.height * share) * metres / tall).max(1.0))
    });
    (metres, exaggeration / metres)
}

/// The fields of a block's prisms.
const NUMBERS: [&str; 6] = ["TOP_A", "TOP_B", "TOP_C", "BOT_A", "BOT_B", "BOT_C"];

/// Lays the prisms Aquifer Block made out as a drawing: whole, and with the units `apart` says yes
/// to lifted off each other.
pub fn block(prisms: &Dataset, view: BlockView, apart: impl Fn(&str) -> bool) -> Result<Block, String> {
    let col = |n: &str| prisms.field_index(n).ok_or_else(|| format!("'{}' has no field {n}: give what Aquifer Block made", prisms.name));
    let (unit, rank, status, volume) = (col("UNIT")?, col("ORDER")?, col("STATUS")?, col("VOLUME_M3")?);
    let area = col("AREA_M2")?;
    let names = [col("WELL_A")?, col("WELL_B")?, col("WELL_C")?];
    let mut heights = [0usize; 6];
    for (h, n) in heights.iter_mut().zip(NUMBERS) {
        *h = col(n)?;
    }
    let number = |r: usize, f: usize| prisms.value(r, f).as_f64().filter(|v| v.is_finite());
    let mut ids: BTreeMap<String, usize> = BTreeMap::new();
    let mut wells: Vec<BlockWell> = Vec::new();
    let mut units: BTreeMap<i64, BlockUnit> = BTreeMap::new();
    let mut read = Vec::new();
    for r in 0..prisms.features.len() {
        let Some(Geometry::Polygon(shape)) = prisms.features.geometry(r) else { continue };
        let Some(ring) = shape.first().and_then(|p| p.first()) else { continue };
        let (Some(rank), Some(v), Some(a)) = (number(r, rank), number(r, volume), number(r, area)) else { continue };
        let h = heights.map(|f| number(r, f));
        let [Some(ta), Some(tb), Some(tc), Some(ba), Some(bb), Some(bc)] = h else { continue };
        let (top, bottom) = ([ta, tb, tc], [ba, bb, bc]);
        let mut at = [0usize; 3];
        for i in 0..3 {
            let Some(place) = ring.get(i).copied() else { continue };
            let id = prisms.value(r, names[i]).to_string();
            let w = *ids.entry(id.clone()).or_insert_with(|| {
                wells.push(BlockWell { id, place, top: top[i], bottom: bottom[i], head: Coord::new(0.0, 0.0) });
                wells.len() - 1
            });
            if let Some(w) = wells.get_mut(w) {
                (w.top, w.bottom) = (w.top.max(top[i]), w.bottom.min(bottom[i]));
            }
            at[i] = w;
        }
        let rank = rank as i64;
        let name = prisms.value(r, unit).to_string();
        let u = units.entry(rank).or_insert(BlockUnit { unit: name, area: 0.0, volume: 0.0, at_least: false, side: None });
        (u.area, u.volume) = (u.area + a, u.volume + v);
        u.at_least |= prisms.value(r, status).to_string() == AT_LEAST;
        read.push((rank, at, top, bottom));
    }
    if read.is_empty() {
        return Err(format!("'{}' has no prisms", prisms.name));
    }
    let ranks: Vec<i64> = units.keys().copied().collect();
    let mut units: Vec<BlockUnit> = units.into_values().collect();
    let flat = flatten(&wells.iter().map(|w| w.place).collect::<Vec<_>>());
    let prism: Vec<Prism> = read
        .into_iter()
        .filter_map(|(rank, mut at, mut top, mut bottom)| {
            let [a, b, c] = at.map(|i| flat.get(i).copied());
            if twice(a?, b?, c?) < 0.0 {
                at.swap(1, 2);
                top.swap(1, 2);
                bottom.swap(1, 2);
            }
            Some(Prism { at, unit: ranks.iter().position(|r| *r == rank)?, top, bottom })
        })
        .collect();

    let (sin, cos) = view.heading.to_radians().sin_cos();
    // Across, and away from the eye.
    let turned: Vec<P2> = flat.iter().map(|(x, y)| (x * cos - y * sin, x * sin + y * cos)).collect();
    let span = |f: &dyn Fn(&P2) -> f64| turned.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let ((u0, u1), (v0, v1)) = (span(&|p| p.0), span(&|p| p.1));
    let high = wells.iter().map(|w| w.top).fold(f64::MIN, f64::max);
    let low = wells.iter().map(|w| w.bottom).fold(f64::MAX, f64::min);
    if !((u1 - u0).is_finite() && u1 - u0 > 1.0 && high - low > 0.0) {
        return Err("the block is too small to draw".into());
    }
    let away = (v1 - v0) * SLANT;
    let (metres, rise) = scales(u1 - u0, away, high - low, view, 0.36);
    let shown: Vec<usize> = units.iter().enumerate().filter(|(_, u)| apart(&u.unit)).map(|(i, _)| i).collect();
    let mut lift: Vec<Option<f64>> = vec![None; units.len()];
    // Apart, the units share what height is left.
    let point = |w: usize, z: f64, up: f64| turned.get(w).map(|(u, v)| (u / metres, v * SLANT / metres + z * rise + up));
    let reach = |lift: &[Option<f64>]| {
        let mut r = (f64::MAX, f64::MIN);
        for p in &prism {
            let Some(up) = lift.get(p.unit).copied().flatten() else { continue };
            for i in 0..3 {
                for z in [p.top[i], p.bottom[i]] {
                    if let Some((_, y)) = point(p.at[i], z, up) {
                        r = (r.0.min(y), r.1.max(y));
                    }
                }
            }
        }
        r
    };
    for i in &shown {
        if let Some(l) = lift.get_mut(*i) {
            *l = Some(0.0);
        }
    }
    let (a, b) = reach(&lift);
    let gap = if shown.len() > 1 { ((view.height - (b - a)) / (shown.len() - 1) as f64).max(0.0) } else { 0.0 };
    for (k, i) in shown.iter().enumerate() {
        if let Some(l) = lift.get_mut(*i) {
            *l = Some((shown.len() - 1 - k) as f64 * gap);
        }
    }
    let right = (view.width - (u1 - u0) / metres) / 2.0 - u0 / metres;
    let centred = |lift: Vec<Option<f64>>| {
        let (a, b) = reach(&lift);
        let up = (view.height - (b - a)) / 2.0 - a;
        lift.into_iter().map(|l| l.map(|l| l + up)).collect::<Vec<_>>()
    };
    let (joined, apart) = (centred(vec![Some(0.0); units.len()]), centred(lift));
    let whole = seen(&prism, &units, &turned, &joined, (metres, rise, right))?;
    let parted = seen(&prism, &units, &turned, &apart, (metres, rise, right))?;
    // The right end of what is seen of each.
    for i in shown {
        let Some(u) = units.get_mut(i) else { continue };
        let corners: Vec<Coord> =
            parted.faces.iter().filter(|f| f.unit == u.unit).flat_map(|f| &f.shape).flatten().flatten().copied().collect();
        let x = corners.iter().map(|c| c.x).fold(f64::MIN, f64::max);
        let (a, b) = corners.iter().filter(|c| c.x > x - 0.5).fold((f64::MAX, f64::MIN), |(a, b), c| (a.min(c.y), b.max(c.y)));
        u.side = (!corners.is_empty()).then(|| Coord::new(x, (a + b) / 2.0));
    }
    let up = joined.first().copied().flatten().unwrap_or(0.0);
    for (i, w) in wells.iter_mut().enumerate() {
        if let Some((x, y)) = point(i, w.top, up) {
            w.head = Coord::new(x + right, y);
        }
    }
    // Its outline: the edges only one triangle has, as they are wherever it has any unit.
    let mut over: BTreeMap<[usize; 3], ()> = BTreeMap::new();
    let mut edges: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for p in &prism {
        let mut k = p.at;
        k.sort_unstable();
        if over.insert(k, ()).is_none() {
            for (a, b) in [(k[0], k[1]), (k[1], k[2]), (k[0], k[2])] {
                *edges.entry((a, b)).or_default() += 1;
            }
        }
    }
    let place = |i: usize| wells.get(i).map(|w| w.place);
    let ground = edges.iter().filter(|e| *e.1 == 1).filter_map(|((a, b), _)| Some(vec![place(*a)?, place(*b)?])).collect();
    Ok(Block {
        whole,
        apart: parted,
        units,
        wells,
        ground,
        cut: None,
        share: 1.0,
        metres,
        exaggeration: rise * metres,
        north: Coord::new(-sin, cos * SLANT),
    })
}

/// A prism whose base a log ends in, so it is that thick at least.
pub(crate) const AT_LEAST: &str = "at least";

/// What the eye sees of the prisms: tops one for each unit and shade, sides one by one.
fn seen(
    prisms: &[Prism],
    units: &[BlockUnit],
    turned: &[P2],
    lift: &[Option<f64>],
    (metres, rise, right): (f64, f64, f64),
) -> Result<BlockFaces, String> {
    let mut columns: BTreeMap<[usize; 3], Vec<&Prism>> = BTreeMap::new();
    let mut beside: BTreeMap<(usize, usize, usize), usize> = BTreeMap::new();
    for p in prisms.iter().filter(|p| lift.get(p.unit).copied().flatten().is_some()) {
        columns.entry(p.at).or_default().push(p);
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = (p.at[i], p.at[j]);
            *beside.entry((a.min(b), a.max(b), p.unit)).or_default() += 1;
        }
    }
    // Nearest first: of Delaunay triangles, the one whose circle's middle is nearer never lies
    // behind the other.
    let mut order: Vec<(f64, Vec<&Prism>)> = columns
        .into_iter()
        .filter_map(|(k, mut c)| {
            let [a, b, d] = k.map(|i| turned.get(i).copied());
            c.sort_by_key(|p| p.unit);
            Some((circle(a?, b?, d?)?.0.1, c))
        })
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut hidden = MultiPolygon::<f64>::new(vec![]);
    let mut tops: BTreeMap<usize, MultiPolygon<f64>> = BTreeMap::new();
    let (mut out, mut shades) = (Vec::new(), Vec::new());
    for (_, column) in order {
        crate::control::check()?;
        for p in column {
            let Some(up) = lift.get(p.unit).copied().flatten() else { continue };
            let at = |i: usize, z: f64| turned.get(p.at[i]).map(|(u, v)| (u / metres + right, v * SLANT / metres + z * rise + up));
            // Only what turns to the eye runs anticlockwise on the drawing.
            // `wide` is the face a hair larger, so that neighbours of one top overlap and merge.
            let mut look = |ring: Vec<P2>, wide: Option<Vec<P2>>| -> Option<MultiPolygon<f64>> {
                let shape = |r: Vec<P2>| MultiPolygon::new(vec![Polygon::new(LineString::from(r), vec![])]);
                let g = shape(ring);
                if g.signed_area() <= 1e-3 {
                    return None;
                }
                let drawn = wide.map_or_else(|| g.clone(), shape);
                let mut left = if apart_from(&hidden, &drawn) { drawn } else { drawn.difference(&hidden) };
                left.0.retain(|g| g.unsigned_area() > 0.01);
                hidden = hidden.union(&g);
                (!left.0.is_empty()).then_some(left)
            };
            let [Some(a), Some(b), Some(c)] = [0, 1, 2].map(|i| at(i, p.top[i])) else { continue };
            if let Some(g) = look(vec![a, b, c], Some(widened([a, b, c]))) {
                let shade = slope_shade(p, turned, rise * metres);
                if shade > 0 {
                    shades.push((rings(&g), shade));
                }
                let t = tops.entry(p.unit).or_insert_with(|| MultiPolygon::new(vec![]));
                *t = t.union(&g);
            }
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                let (wa, wb) = (p.at[i], p.at[j]);
                if beside.get(&(wa.min(wb), wa.max(wb), p.unit)).is_some_and(|n| *n > 1) {
                    continue;
                }
                let [Some(a), Some(b), Some(c), Some(d)] = [at(i, p.bottom[i]), at(j, p.bottom[j]), at(j, p.top[j]), at(i, p.top[i])]
                else {
                    continue;
                };
                if let (Some(g), Some(unit)) = (look(vec![a, b, c, d], None), units.get(p.unit)) {
                    // A side that turns away to the right is darker than one to the left.
                    let away = turned.get(wa).zip(turned.get(wb)).map_or(0.0, |(a, b)| b.1 - a.1);
                    shades.push((rings(&g), if away > 0.0 { 3 } else { 1 }));
                    out.push(BlockFace { unit: unit.unit.clone(), shape: rings(&g) });
                }
            }
        }
    }
    let tops = tops.into_iter().filter_map(|(u, g)| Some(BlockFace { unit: units.get(u)?.unit.clone(), shape: rings(&g) }));
    Ok(BlockFaces { faces: tops.chain(out).collect(), shades })
}

/// A triangle a hundredth of a millimetre larger all round, no more than a fiftieth larger.
fn widened([a, b, c]: [P2; 3]) -> Vec<P2> {
    let m = ((a.0 + b.0 + c.0) / 3.0, (a.1 + b.1 + c.1) / 3.0);
    let long = [(a, b), (b, c), (c, a)].iter().map(|(p, q)| (p.0 - q.0).hypot(p.1 - q.1)).fold(0.0, f64::max);
    // From the middle to the nearest side.
    let near = twice(a, b, c).abs() / (3.0 * long.max(1e-9));
    let by = 1.0 + (0.01 / near.max(1e-9)).min(0.02);
    [a, b, c].map(|p| (m.0 + (p.0 - m.0) * by, m.1 + (p.1 - m.1) * by)).to_vec()
}

fn apart_from(a: &MultiPolygon<f64>, b: &MultiPolygon<f64>) -> bool {
    match (a.bounding_rect(), b.bounding_rect()) {
        (Some(a), Some(b)) => a.max().x < b.min().x || b.max().x < a.min().x || a.max().y < b.min().y || b.max().y < a.min().y,
        _ => true,
    }
}

/// How dark a top is drawn: 0 where it lies level or rises away from the eye, 2 where it falls to
/// the right most.
fn slope_shade(p: &Prism, turned: &[P2], tall: f64) -> u8 {
    let [Some(a), Some(b), Some(c)] = p.at.map(|i| turned.get(i).copied()) else { return 0 };
    let d = twice(a, b, c);
    if d.abs() < 1e-9 {
        return 0;
    }
    let (zb, zc) = ((p.top[1] - p.top[0]) * tall, (p.top[2] - p.top[0]) * tall);
    let across = (zb * (c.1 - a.1) - zc * (b.1 - a.1)) / d;
    match -across {
        s if s > 0.3 => 2,
        s if s > 0.08 => 1,
        _ => 0,
    }
}

pub(crate) fn rings(g: &MultiPolygon<f64>) -> Shape {
    let ring = |l: &LineString| l.coords().map(|c| Coord::new(c.x, c.y)).collect::<Vec<_>>();
    g.0.iter().map(|g| std::iter::once(g.exterior()).chain(g.interiors()).map(ring).collect()).collect()
}

#[cfg(test)]
mod tests {
    use rustgis_data::{Field, FieldType, GeometryType, Value};

    use super::*;

    #[test]
    fn triangles_cover_the_ground_between_the_places_once() {
        // A square of 25 places, the same distance apart: many lie on one circle.
        let grid: Vec<P2> = (0..25).map(|i| (f64::from(i % 5) * 100.0, f64::from(i / 5) * 100.0)).collect();
        let t = triangles(&grid).unwrap();
        let area: f64 = t.iter().map(|t| twice(grid[t[0]], grid[t[1]], grid[t[2]]) / 2.0).sum();
        assert_eq!(t.len(), 32);
        assert!((area - 160_000.0).abs() < 1e-3, "{area}");
        assert!(triangles(&[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)]).unwrap().is_empty(), "along a line");
    }

    /// Two units over a square of four wells; the lower one is in one triangle only.
    fn prisms() -> Dataset {
        let texts = ["UNIT", "STATUS", "WELL_A", "WELL_B", "WELL_C"];
        let numbers = ["ORDER", "TOP_A", "TOP_B", "TOP_C", "BOT_A", "BOT_B", "BOT_C", "AREA_M2", "VOLUME_M3"];
        let mut fields = texts.map(|n| Field::new(n, FieldType::Text)).to_vec();
        fields.extend(numbers.map(|n| Field::new(n, FieldType::Double)));
        let mut d = Dataset::new("B", GeometryType::Polygon, fields);
        let place = |w: &str| match w {
            "SW" => Coord::new(100.0, 14.0),
            "SE" => Coord::new(100.1, 14.0),
            "NE" => Coord::new(100.1, 14.1),
            _ => Coord::new(100.0, 14.1),
        };
        for (order, unit, wells, top) in [
            (1.0, "Aquifer 1", ["SW", "SE", "NE"], 0.0),
            (1.0, "Aquifer 1", ["SW", "NE", "NW"], 0.0),
            (2.0, "Aquifer 2", ["SW", "NE", "NW"], -10.0),
        ] {
            let mut v: Vec<Value> = [unit, "logged"].iter().chain(&wells).map(|t| Value::Text((*t).into())).collect();
            v.extend([order, top, top, top, top - 10.0, top - 10.0, top - 10.0, 10.0, 100.0].map(Value::Float));
            let ring = [wells[0], wells[1], wells[2], wells[0]].map(place).to_vec();
            d.push_next(Some(Geometry::Polygon(vec![vec![ring]])), v);
        }
        d
    }

    fn view(heading: f64, exaggeration: Option<f64>) -> BlockView {
        BlockView { heading, exaggeration, width: 100.0, height: 100.0 }
    }

    #[test]
    fn a_block_shows_its_top_and_the_sides_turned_to_the_eye() {
        let b = block(&prisms(), view(0.0, Some(100.0)), |_| true).unwrap();
        // Seen from the south: the top as one, the south side; the unit under it only behind it.
        let first: Vec<_> = b.whole.faces.iter().filter(|f| f.unit == "Aquifer 1").collect();
        assert_eq!(first.len(), 2, "{first:?}");
        assert_eq!((first[0].shape.len(), first[0].shape[0].len()), (1, 1), "the triangles' tops are one, with no slit");
        assert_eq!((b.units.len(), b.units[0].volume, b.wells.len(), b.ground.len()), (2, 200.0, 4, 4));
        // From the north the side of the lower unit is seen too.
        let north = block(&prisms(), view(180.0, Some(100.0)), |_| true).unwrap();
        assert!(north.whole.faces.iter().any(|f| f.unit == "Aquifer 2"));
        // Apart, only what is asked for.
        let one = block(&prisms(), view(0.0, None), |u| u == "Aquifer 2").unwrap();
        assert!(one.apart.faces.iter().all(|f| f.unit == "Aquifer 2") && !one.apart.faces.is_empty());
        assert_eq!(one.units.iter().map(|u| u.side.is_some()).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn it_fits_its_room() {
        for heading in [0.0, 35.0, -120.0] {
            let b = block(&prisms(), view(heading, None), |_| true).unwrap();
            for c in b.whole.faces.iter().chain(&b.apart.faces).flat_map(|f| &f.shape).flatten().flatten() {
                assert!((-0.1..=100.1).contains(&c.x) && (-0.1..=100.1).contains(&c.y), "{heading}: {c:?}");
            }
        }
    }
}
