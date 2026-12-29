//! A fence diagram (ARutGIS): the panels of several geologic sections seen together from above at
//! a slant, drawn flat, those behind cut where those in front hide them.

use std::collections::BTreeMap;

use geo::{LineString, MultiPolygon, Polygon};
use rustgis_data::overlay::Overlay;
use rustgis_data::{Dataset, Geometry};
use rustgis_geom::Coord;

/// How the panels are seen and the room they are drawn in.
#[derive(Clone, Copy, Debug)]
pub struct FenceView {
    /// Degrees clockwise from north the eye looks. None: a way that shows every section well.
    pub heading: Option<f64>,
    /// How many times as tall as distances heights are. None: as fits the room.
    pub exaggeration: Option<f64>,
    /// The room, millimetres.
    pub width: f64,
    pub height: f64,
}

/// What is seen of one panel, millimetres across and up the drawing.
#[derive(Clone, Debug)]
pub struct FencePanel {
    pub unit: String,
    /// The polygons seen, each its rings.
    pub shape: Vec<Vec<Vec<Coord>>>,
    /// The middle of the edge where it ends with no well, when that is seen.
    pub open: Option<Coord>,
}

/// One well as the drawing shows it.
#[derive(Clone, Debug)]
pub struct FenceWell {
    pub id: String,
    pub place: Coord,
    /// Heights of its head and foot, metres.
    pub top: f64,
    pub bottom: f64,
    /// Its head across and up the drawing.
    pub head: Coord,
    /// The stretches of it that are seen, each from its upper end.
    pub seen: Vec<(Coord, Coord)>,
}

/// A fence diagram laid out.
#[derive(Clone, Debug)]
pub struct Fence {
    pub panels: Vec<FencePanel>,
    pub wells: Vec<FenceWell>,
    /// Each section's wells, in order, by its number.
    pub sections: BTreeMap<i64, Vec<Coord>>,
    pub heading: f64,
    /// Metres to a millimetre across the drawing.
    pub metres: f64,
    pub exaggeration: f64,
    /// Which way north runs on the drawing, a millimetre on the ground long.
    pub north: Coord,
    /// Where sections cross with no well there: how many places, and at how many the units of the
    /// two are not at the same heights (more than 5 m apart).
    pub crossings: (usize, usize),
    /// Panels seen edge-on, and so not drawn.
    pub edge_on: usize,
}

impl Fence {
    /// Millimetres a metre of height takes.
    pub fn rise(&self) -> f64 {
        self.exaggeration / self.metres
    }
}

/// How much shorter than across the ground is drawn away from the eye.
const SLANT: f64 = 0.55;
/// Heights nearer than this, metres, are told as the same where sections cross.
const SAME: f64 = 5.0;

/// A panel on the ground: its ends, metres east and north, and its top and bottom there.
struct Piece {
    section: i64,
    unit: String,
    ends: [(f64, f64); 2],
    top: [f64; 2],
    bottom: [f64; 2],
    /// Which end has no well.
    open: Option<usize>,
}

/// A panel as it is seen: `u` across, `v` away, its lesser `u` first; heights at both.
#[derive(Clone, Copy)]
struct Seen {
    u: [f64; 2],
    v: [f64; 2],
    top: [f64; 2],
    bottom: [f64; 2],
}

fn mix(a: [f64; 2], t: f64) -> f64 {
    a[0] + (a[1] - a[0]) * t
}

impl Seen {
    fn of(p: &Piece, turn: f64) -> Seen {
        let (sin, cos) = turn.to_radians().sin_cos();
        let at = |(x, y): (f64, f64)| (x * cos - y * sin, x * sin + y * cos);
        let [(ua, va), (ub, vb)] = p.ends.map(at);
        if ua <= ub {
            Seen { u: [ua, ub], v: [va, vb], top: p.top, bottom: p.bottom }
        } else {
            let turned = |a: [f64; 2]| [a[1], a[0]];
            Seen { u: [ub, ua], v: [vb, va], top: turned(p.top), bottom: turned(p.bottom) }
        }
    }

    fn part(&self, u: f64) -> f64 {
        if self.u[1] > self.u[0] { (u - self.u[0]) / (self.u[1] - self.u[0]) } else { 0.0 }
    }

    /// The stretch of it nearer the eye than `other`, or none.
    fn before(&self, other: &Seen, near: f64) -> Option<(f64, f64)> {
        let (lo, hi) = (self.u[0].max(other.u[0]), self.u[1].min(other.u[1]));
        if hi - lo <= near {
            return None;
        }
        let gap = |u: f64| mix(self.v, self.part(u)) - mix(other.v, other.part(u));
        let (a, b) = (gap(lo), gap(hi));
        if a.min(b) >= -near {
            return None;
        }
        if a.max(b) <= near {
            return Some((lo, hi));
        }
        let cross = lo + (hi - lo) * a / (a - b);
        Some(if a < 0.0 { (lo, cross) } else { (cross, hi) })
    }
}

/// Lays the panels of a Geologic Section layer out as a fence diagram.
pub fn fence(panels: &Dataset, view: FenceView) -> Result<Fence, String> {
    let col = |n: &str| panels.field_index(n).ok_or_else(|| format!("'{}' has no field {n}: give what Geologic Section made", panels.name));
    let (section, unit, wa, wb) = (col("SECTION")?, col("UNIT")?, col("WELL_A")?, col("WELL_B")?);
    let heights = [col("TOP_A")?, col("BOT_A")?, col("TOP_B")?, col("BOT_B")?];
    let text = |r: usize, f: usize| {
        let v = panels.value(r, f);
        let t = v.to_string().trim().to_string();
        (!v.is_null() && !t.is_empty()).then_some(t)
    };
    let number = |r: usize, f: usize| panels.value(r, f).as_f64().filter(|v| v.is_finite());
    let mut rows = Vec::new();
    for r in 0..panels.features.len() {
        let Some(Geometry::Line(parts)) = panels.features.geometry(r) else { continue };
        let Some(line) = parts.first() else { continue };
        let (Some(a), Some(b)) = (line.first(), line.last()) else { continue };
        let [Some(ta), Some(ba), Some(tb), Some(bb)] = heights.map(|f| number(r, f)) else { continue };
        let Some(unit) = text(r, unit) else { continue };
        rows.push((number(r, section).unwrap_or(1.0) as i64, unit, [*a, *b], [ta, tb], [ba, bb], [text(r, wa), text(r, wb)]));
    }
    let count = rows.len() as f64;
    if rows.is_empty() {
        return Err(format!("'{}' has no panels", panels.name));
    }
    // Metres about the middle of them.
    let mid = rows.iter().flat_map(|r| r.2).fold((0.0, 0.0), |s, c| (s.0 + c.x / (2.0 * count), s.1 + c.y / (2.0 * count)));
    let ground = |a: Coord, b: Coord| rustgis_geom::wgs84_distance_m(a, b) * 100.0;
    let east = ground(Coord::new(mid.0 - 0.005, mid.1), Coord::new(mid.0 + 0.005, mid.1));
    let north = ground(Coord::new(mid.0, mid.1 - 0.005), Coord::new(mid.0, mid.1 + 0.005));
    let flat = |c: Coord| ((c.x - mid.0) * east, (c.y - mid.1) * north);

    let mut wells: BTreeMap<String, (Coord, f64, f64)> = BTreeMap::new();
    let mut sections: BTreeMap<i64, Vec<Coord>> = BTreeMap::new();
    let mut pieces = Vec::new();
    for (section, unit, ends, top, bottom, names) in rows {
        let open = names.iter().position(Option::is_none);
        for (i, name) in names.into_iter().enumerate() {
            let Some(id) = name else { continue };
            let w = wells.entry(id).or_insert((ends[i], top[i], bottom[i]));
            (w.1, w.2) = (w.1.max(top[i]), w.2.min(bottom[i]));
            let run = sections.entry(section).or_default();
            if !run.contains(&ends[i]) {
                run.push(ends[i]);
            }
        }
        pieces.push(Piece { section, unit, ends: ends.map(flat), top, bottom, open });
    }
    if wells.len() < 3 || sections.len() < 2 {
        return Err("a fence diagram takes two sections or more: give Geologic Section a layer with several lines".into());
    }

    let turn = view.heading.unwrap_or_else(|| best_heading(&pieces));
    let seen: Vec<Seen> = pieces.iter().map(|p| Seen::of(p, turn)).collect();
    let span = |f: &dyn Fn(&Seen) -> [f64; 2]| seen.iter().flat_map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let (u0, u1) = span(&|s| s.u);
    let (v0, v1) = span(&|s| s.v);
    let (high, low) = (span(&|s| s.top).1, span(&|s| s.bottom).0);
    if !((u1 - u0).is_finite() && u1 - u0 > 1.0 && high - low > 0.0) {
        return Err("the sections are too small to draw".into());
    }
    // Across as fits; away, no more than 60 % of the height, so that heights have the rest.
    let metres = ((u1 - u0) / view.width).max((v1 - v0) * SLANT / (view.height * 0.6));
    let metres = view.exaggeration.map_or(metres, |e| metres.max(((v1 - v0) * SLANT + (high - low) * e) / view.height));
    // A scale that reads easily: two figures, rounded up.
    let two = 10f64.powf(metres.log10().floor() - 1.0);
    let metres = (metres / two * (1.0 - 1e-9)).ceil() * two;
    let exaggeration = view.exaggeration.unwrap_or_else(|| {
        let left = view.height - (v1 - v0) * SLANT / metres;
        plain((left.min(view.height * 0.42) * metres / (high - low)).max(1.0))
    });
    let rise = exaggeration / metres;
    // Centred in the room, whatever of it is left.
    let (mut least, mut most) = (f64::MAX, f64::MIN);
    for s in &seen {
        for i in 0..2 {
            least = least.min(s.v[i] * SLANT / metres + s.bottom[i] * rise);
            most = most.max(s.v[i] * SLANT / metres + s.top[i] * rise);
        }
    }
    let up = (view.height - (most - least)) / 2.0 - least;
    let right = (view.width - (u1 - u0) / metres) / 2.0 - u0 / metres;
    let at = |u: f64, v: f64, z: f64| Coord::new(u / metres + right, v * SLANT / metres + z * rise + up);
    let near = metres * 0.02;
    let quad = |s: &Seen, lo: f64, hi: f64| {
        let corner = |u: f64, h: [f64; 2]| {
            let t = s.part(u);
            let c = at(u, mix(s.v, t), mix(h, t));
            (c.x, c.y)
        };
        Polygon::new(LineString::from(vec![corner(lo, s.top), corner(hi, s.top), corner(hi, s.bottom), corner(lo, s.bottom)]), vec![])
    };

    let mut drawn = Vec::new();
    let mut edge_on = 0;
    for (p, s) in pieces.iter().zip(&seen) {
        crate::control::check()?;
        if s.u[1] - s.u[0] <= near * 5.0 {
            edge_on += 1;
            continue;
        }
        let mut left = MultiPolygon::new(vec![quad(s, s.u[0], s.u[1])]);
        for front in &seen {
            if let Some((lo, hi)) = front.before(s, near) {
                left = left.difference(&quad(front, lo, hi));
            }
        }
        // Slivers between panels that touch are not seen.
        left.0.retain(|g| geo::Area::unsigned_area(g) > 0.01);
        if left.0.is_empty() {
            continue;
        }
        // The middle of its open end, unless something nearer stands before it.
        let open = p.open.and_then(|i| {
            let (sin, cos) = turn.to_radians().sin_cos();
            let (x, y) = p.ends[i];
            let (u, v) = (x * cos - y * sin, x * sin + y * cos);
            let c = at(u, v, (p.top[i] + p.bottom[i]) / 2.0);
            let hides = |f: &Seen| {
                let t = f.part(u);
                let away = mix(f.v, t);
                let (top, bottom) = (at(u, away, mix(f.top, t)).y, at(u, away, mix(f.bottom, t)).y);
                (f.u[0]..=f.u[1]).contains(&u) && away < v - near && (bottom..=top).contains(&c.y)
            };
            (!seen.iter().any(hides)).then_some(c)
        });
        let ring = |l: &LineString| l.coords().map(|c| Coord::new(c.x, c.y)).collect::<Vec<_>>();
        let shape = left.0.iter().map(|g| std::iter::once(g.exterior()).chain(g.interiors()).map(ring).collect()).collect();
        drawn.push(FencePanel { unit: p.unit.clone(), shape, open });
    }

    let (sin, cos) = turn.to_radians().sin_cos();
    let wells = wells
        .into_iter()
        .map(|(id, (place, top, bottom))| {
            let (x, y) = flat(place);
            let (u, v) = (x * cos - y * sin, x * sin + y * cos);
            // What stands before it hides a stretch of heights.
            let mut open = vec![(at(u, v, top).y, at(u, v, bottom).y)];
            for f in &seen {
                let t = f.part(u);
                if u <= f.u[0] + near || u >= f.u[1] - near || mix(f.v, t) >= v - near {
                    continue;
                }
                let (a, b) = (at(u, mix(f.v, t), mix(f.top, t)).y, at(u, mix(f.v, t), mix(f.bottom, t)).y);
                open = open.into_iter().flat_map(|(hi, lo)| [(hi, lo.max(a)), (hi.min(b), lo)]).filter(|(hi, lo)| hi - lo > 0.05).collect();
                open.dedup();
            }
            let head = at(u, v, top);
            let seen = open.into_iter().map(|(hi, lo)| (Coord::new(head.x, hi), Coord::new(head.x, lo))).collect();
            FenceWell { id, place, top, bottom, head, seen }
        })
        .collect();
    Ok(Fence {
        panels: drawn,
        wells,
        sections,
        heading: turn,
        metres,
        exaggeration,
        north: Coord::new(-sin, cos * SLANT),
        crossings: crossings(&pieces),
        edge_on,
    })
}

/// An exaggeration that reads easily, no more than `v`.
pub(crate) fn plain(v: f64) -> f64 {
    let ten = 10f64.powf(v.log10().floor());
    [7.5, 6.0, 5.0, 4.0, 3.0, 2.5, 2.0, 1.5, 1.0].into_iter().map(|k| k * ten).find(|r| *r <= v * (1.0 + 1e-9)).unwrap_or(ten)
}

/// The way to look, of every 15 degrees, that shows the sections widest: none too near edge-on.
fn best_heading(pieces: &[Piece]) -> f64 {
    let score = |turn: f64| -> f64 {
        pieces
            .iter()
            .map(|p| {
                let s = Seen::of(p, turn);
                let long = (p.ends[1].0 - p.ends[0].0).hypot(p.ends[1].1 - p.ends[0].1);
                if long > 0.0 { long * ((s.u[1] - s.u[0]) / long).min(0.45) } else { 0.0 }
            })
            .sum()
    };
    // From the south first: another way must show the sections clearly wider.
    let ways = [0, 15, -15, 30, -30, 45, -45, 60, -60, 75, -75, 90].map(f64::from);
    let mut best = (0.0, f64::MIN);
    for w in ways {
        let s = score(w);
        if s > best.1 * 1.04 || best.1 == f64::MIN {
            best = (w, s);
        }
    }
    best.0
}

/// Where two sections cross with no well there: how many places, and how many where they disagree.
fn crossings(pieces: &[Piece]) -> (usize, usize) {
    let mut places: BTreeMap<(i64, i64, i64, i64), bool> = BTreeMap::new();
    for (i, p) in pieces.iter().enumerate() {
        for q in pieces.iter().skip(i + 1).filter(|q| q.section != p.section) {
            let Some((t, w)) = meet(p.ends, q.ends) else { continue };
            let (x, y) = (mix([p.ends[0].0, p.ends[1].0], t), mix([p.ends[0].1, p.ends[1].1], t));
            let key = (p.section.min(q.section), p.section.max(q.section), x.round() as i64, y.round() as i64);
            let differs = places.entry(key).or_insert(false);
            if p.unit == q.unit {
                *differs |= (mix(p.top, t) - mix(q.top, w)).abs() > SAME || (mix(p.bottom, t) - mix(q.bottom, w)).abs() > SAME;
            }
        }
    }
    (places.len(), places.values().filter(|d| **d).count())
}

/// Where along each of two lines they cross, away from their ends.
fn meet(a: [(f64, f64); 2], b: [(f64, f64); 2]) -> Option<(f64, f64)> {
    let (r, s) = ((a[1].0 - a[0].0, a[1].1 - a[0].1), (b[1].0 - b[0].0, b[1].1 - b[0].1));
    let d = r.0 * s.1 - r.1 * s.0;
    if d.abs() < 1e-9 {
        return None;
    }
    let o = (b[0].0 - a[0].0, b[0].1 - a[0].1);
    let (t, w) = ((o.0 * s.1 - o.1 * s.0) / d, (o.0 * r.1 - o.1 * r.0) / d);
    let inside = |v: f64| (0.01..=0.99).contains(&v);
    (inside(t) && inside(w)).then_some((t, w))
}

#[cfg(test)]
mod tests {
    use rustgis_data::{Field, FieldType, GeometryType, Value};

    use super::*;

    /// Two sections of one unit, 10 m thick, one 0.1° behind the other, and one across both.
    fn panels(rows: &[(i64, [f64; 4], [&str; 2])]) -> Dataset {
        let names = ["SECTION", "TOP_A", "BOT_A", "TOP_B", "BOT_B"];
        let mut fields: Vec<Field> = names.map(|n| Field::new(n, FieldType::Double)).to_vec();
        fields.extend(["UNIT", "WELL_A", "WELL_B"].map(|n| Field::new(n, FieldType::Text)));
        let mut d = Dataset::new("P", GeometryType::Polyline, fields);
        for (s, [x0, y0, x1, y1], wells) in rows {
            let mut v: Vec<Value> = [*s as f64, 0.0, -10.0, 0.0, -10.0].map(Value::Float).to_vec();
            v.push(Value::Text("sand".into()));
            v.extend(wells.map(|w| if w.is_empty() { Value::Null } else { Value::Text(w.into()) }));
            d.push_next(Some(Geometry::Line(vec![vec![Coord::new(*x0, *y0), Coord::new(*x1, *y1)]])), v);
        }
        d
    }

    fn view(heading: f64, exaggeration: f64) -> FenceView {
        FenceView { heading: Some(heading), exaggeration: Some(exaggeration), width: 200.0, height: 100.0 }
    }

    fn area(f: &Fence) -> Vec<f64> {
        let ring = |r: &Vec<Coord>| r.windows(2).map(|w| w[0].x * w[1].y - w[1].x * w[0].y).sum::<f64>().abs() / 2.0;
        f.panels.iter().map(|p| p.shape.iter().filter_map(|g| g.first()).map(ring).sum()).collect()
    }

    #[test]
    fn what_stands_in_front_hides_what_is_behind() {
        let rows = [(1, [100.0, 14.1, 100.2, 14.1], ["A", "B"]), (2, [100.0, 14.0, 100.2, 14.0], ["C", "D"])];
        // Low, both are seen whole; tall, the front one hides part of the back one, and its wells.
        let low = fence(&panels(&rows), view(0.0, 50.0)).unwrap();
        let (a, b) = (area(&low)[0], area(&low)[1]);
        assert!((a - b).abs() < 1e-6 * a, "{a} {b}");
        let tall = fence(&panels(&rows), view(0.0, 1_000.0)).unwrap();
        let (a, b) = (area(&tall)[0], area(&tall)[1]);
        assert!(a < b * 0.95 && a > 0.0, "{a} {b}");
        // From the other side it is the other way round.
        let turned = fence(&panels(&rows), view(180.0, 1_000.0)).unwrap();
        assert!(area(&turned)[1] < area(&turned)[0] * 0.95);
    }

    #[test]
    fn crossings_with_no_well_are_counted_and_edge_on_panels_said() {
        let rows = [(1, [100.0, 14.0, 100.2, 14.0], ["A", "B"]), (2, [100.1, 13.9, 100.1, 14.1], ["C", "D"])];
        let f = fence(&panels(&rows), view(0.0, 100.0)).unwrap();
        assert_eq!((f.crossings, f.edge_on), ((1, 0), 1));
        let mut own = view(0.0, 100.0);
        own.heading = None;
        assert_eq!(fence(&panels(&rows), own).unwrap().edge_on, 0, "a way that shows both is found");
        assert!(fence(&panels(&rows[..1]), view(0.0, 1.0)).unwrap_err().contains("two sections"));
    }

    #[test]
    fn an_open_end_is_marked_only_where_it_is_seen() {
        let rows = [
            (1, [100.0, 14.1, 100.1, 14.1], ["A", ""]),
            (2, [100.0, 14.0, 100.2, 14.0], ["C", "D"]),
            (3, [100.0, 14.1, 100.0, 14.0], ["A", "C"]),
        ];
        let open = |tall: f64| fence(&panels(&rows), view(0.0, tall)).unwrap().panels.iter().filter(|p| p.open.is_some()).count();
        // Its middle is 5 m down, 10 km as drawn, and the one in front starts 6 km under its top.
        assert_eq!((open(50.0), open(2_000.0)), (1, 0));
    }

    #[test]
    fn it_fits_its_room() {
        let rows = [
            (1, [100.0, 14.1, 100.2, 14.1], ["A", "B"]),
            (2, [100.0, 14.1, 100.1, 13.9], ["A", ""]),
            (3, [100.0, 14.0, 100.2, 14.0], ["C", "D"]),
        ];
        let f = fence(&panels(&rows), FenceView { heading: None, exaggeration: None, width: 200.0, height: 100.0 }).unwrap();
        for c in f.panels.iter().flat_map(|p| &p.shape).flatten().flatten() {
            assert!((-1e-6..=200.0 + 1e-6).contains(&c.x) && (-1e-6..=100.0 + 1e-6).contains(&c.y), "{c:?}");
        }
        assert_eq!(f.wells.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["A", "B", "C", "D"]);
    }
}
