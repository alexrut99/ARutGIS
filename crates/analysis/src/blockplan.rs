//! How a lithology block is asked for (ARutGIS): the way its ground is estimated between the wells,
//! how far from them, and where it is cut.

use geo::{Area, Contains, Intersects, Line, LineString, MultiPolygon, Point, Polygon};
use rustgis_data::overlay::Overlay;
use rustgis_geom::Coord;

use crate::block::Flat;

type P2 = (f64, f64);

/// The wells round a place that have a say in it, when it isn't said how many.
pub const NEARBY: usize = 8;
/// The most wells that may have a say in a place.
pub const MAX_NEARBY: usize = 50;
/// How many times as far a bed carries along the direction given as across it.
pub const MAX_STRETCH: f64 = 10.0;
/// How much of the front is cut out, degrees to either side of the way the eye looks.
const NOTCH: f64 = 52.0;
/// The most points of a line a block is cut along.
const MAX_POINTS: usize = 1_000;
/// The corners of the circle round a well that stands for how far from it is estimated.
const ROUND: usize = 48;

/// How the rock between the wells is estimated.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    /// The nearer a well, the more it counts (inverse distance squared).
    Distance,
    /// The nearest well that logged the depth alone.
    Nearest,
    /// As [`Method::Distance`], with beds that carry `stretch` times as far along `azimuth` (degrees
    /// clockwise from north) as across it.
    Direction { azimuth: f64, stretch: f64 },
}

impl Method {
    /// How far apart two places count as being, squared, from the metres east and north between them.
    pub(crate) fn apart(self, (x, y): P2) -> f64 {
        match self {
            Method::Distance | Method::Nearest => x * x + y * y,
            Method::Direction { azimuth, stretch } => {
                let (s, c) = azimuth.to_radians().sin_cos();
                let (along, across) = ((x * s + y * c) / stretch.clamp(1.0, MAX_STRETCH), x * c - y * s);
                along * along + across * across
            }
        }
    }
}

/// Where a block is cut.
#[derive(Clone, Debug, PartialEq)]
pub enum Cut {
    Whole,
    /// The side towards an eye that looks this many degrees clockwise from north is cut out.
    Front(f64),
    /// Cut in two along a line, run straight on to the block's edge where it ends short of it, and
    /// the larger part kept, or the smaller.
    Line {
        line: Vec<Coord>,
        smaller: bool,
    },
    /// Only the upright sections along these lines.
    Sections(Vec<Vec<Coord>>),
}

/// How a lithology block is made.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub method: Method,
    /// The wells that have a say in a place.
    pub nearby: usize,
    /// Metres from the nearest well past which nothing is estimated.
    pub reach: Option<f64>,
    pub cut: Cut,
}

impl Default for Plan {
    fn default() -> Plan {
        Plan { method: Method::Distance, nearby: NEARBY, reach: None, cut: Cut::Whole }
    }
}

impl Plan {
    /// The wells that have a say in a place, by the method too.
    pub(crate) fn voices(&self) -> usize {
        if self.method == Method::Nearest { 1 } else { self.nearby.clamp(1, MAX_NEARBY) }
    }
}

/// The ground of a block on its plan, in metres.
pub(crate) struct Ground {
    /// All that is estimated.
    pub all: MultiPolygon<f64>,
    /// The share of the ground between the wells that is, 0 to 1.
    pub share: f64,
    /// What is left once it is cut.
    pub kept: MultiPolygon<f64>,
}

/// The ground within the wells' outline `ring`, by the plan.
pub(crate) fn ground(plan: &Plan, flat: &Flat, ring: &[P2], wells: &[P2]) -> Result<Ground, String> {
    let whole = Polygon::new(LineString::from(ring.to_vec()), vec![]);
    let size = whole.unsigned_area();
    let all = match plan.reach {
        None => MultiPolygon::new(vec![whole]),
        Some(reach) => {
            let circle = |(x, y): &P2| {
                let at = |i: usize| (i as f64 / ROUND as f64 * std::f64::consts::TAU).sin_cos();
                Polygon::new(LineString::from((0..ROUND).map(at).map(|(s, c)| (x + reach * c, y + reach * s)).collect::<Vec<_>>()), vec![])
            };
            rustgis_data::overlay::union_all_owned(wells.iter().map(circle).collect()).intersection(&whole)
        }
    };
    let n = ring.len().max(1) as f64;
    let middle = ring.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let round: f64 = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| (b.0 - a.0).hypot(b.1 - a.1)).sum();
    let kept = match &plan.cut {
        Cut::Whole | Cut::Sections(_) => all.clone(),
        Cut::Front(heading) => {
            let way = |off: f64| {
                let (s, c) = (heading + 180.0 + off).to_radians().sin_cos();
                (middle.0 + s * round, middle.1 + c * round)
            };
            all.difference(&Polygon::new(LineString::from(vec![middle, way(NOTCH), way(-NOTCH)]), vec![]))
        }
        Cut::Line { line, smaller } => {
            let [left, right] = halves(&all, middle, round, &places(flat, line)?)?;
            if (left.unsigned_area() >= right.unsigned_area()) != *smaller { left } else { right }
        }
    };
    Ok(Ground { share: if size > 0.0 { all.unsigned_area() / size } else { 0.0 }, all, kept })
}

/// A line's points in metres, without repeats.
pub(crate) fn places(flat: &Flat, line: &[Coord]) -> Result<Vec<P2>, String> {
    let mut out: Vec<P2> = Vec::new();
    for c in line {
        if !c.x.is_finite() || !c.y.is_finite() {
            return Err("a point of the line isn't a place".into());
        }
        let p = flat.to(*c);
        if out.last().is_none_or(|l| (l.0 - p.0).hypot(l.1 - p.1) > 0.01) {
            out.push(p);
        }
    }
    if out.len() < 2 {
        return Err("a line to cut along takes two points or more".into());
    }
    if out.len() > MAX_POINTS {
        return Err(format!("a line to cut along takes {MAX_POINTS} points at most: simplify it first"));
    }
    Ok(out)
}

/// The parts of some ground left and right of a line.
fn halves(all: &MultiPolygon<f64>, middle: P2, round: f64, line: &[P2]) -> Result<[MultiPolygon<f64>; 2], String> {
    let ([first, second, ..], [.., before, last]) = (line, line) else {
        return Err("a line to cut along takes two points or more".into());
    };
    let out = |p: &P2| (p.0 - middle.0).hypot(p.1 - middle.1);
    let far = line.iter().map(out).fold(round, f64::max) * 3.0;
    // An end short of the edge runs straight on; one past it goes straight away from the block.
    let on = |end: P2, from: P2| {
        let from = if all.contains(&Point::new(end.0, end.1)) { from } else { middle };
        let long = (end.0 - from.0).hypot(end.1 - from.1).max(1e-9);
        (end.0 + (end.0 - from.0) / long * far, end.1 + (end.1 - from.1) / long * far)
    };
    let mut path = vec![on(*first, *second)];
    path.extend(line);
    path.push(on(*last, *before));
    let pieces: Vec<Line<f64>> = path.iter().zip(path.iter().skip(1)).map(|(a, b)| Line::new(*a, *b)).collect();
    for (i, a) in pieces.iter().enumerate() {
        crate::control::check()?;
        if pieces.iter().skip(i + 2).any(|b| a.intersects(b)) {
            return Err("the line crosses itself on its way through the block: give one that doesn't".into());
        }
    }
    let angle = |p: Option<&P2>| p.map_or(0.0, |p| (p.1 - middle.1).atan2(p.0 - middle.0));
    let (from, to) = (angle(path.last()), angle(path.first()));
    let sweep = (to - from).rem_euclid(std::f64::consts::TAU);
    let mut left = path;
    left.extend((0..=36).map(|i| {
        let (s, c) = (from + sweep * f64::from(i) / 36.0).sin_cos();
        (middle.0 + c * far * 3.0, middle.1 + s * far * 3.0)
    }));
    let left = Polygon::new(LineString::from(left), vec![]);
    let parts = [all.intersection(&left), all.difference(&left)];
    let least = all.unsigned_area() * 1e-4;
    if parts.iter().any(|p| p.unsigned_area() <= least) {
        return Err("the line doesn't cut the block in two: give one that crosses the ground between the wells".into());
    }
    Ok(parts)
}

/// The way an eye looks straight at the cut, degrees clockwise from north, when the plan cuts along a
/// line.
pub(crate) fn facing(plan: &Plan, flat: &Flat, kept: &MultiPolygon<f64>) -> Option<f64> {
    use geo::Centroid;
    let line = match &plan.cut {
        Cut::Line { line, .. } => line,
        Cut::Sections(lines) => lines.first()?,
        _ => return None,
    };
    let (a, b) = (flat.to(*line.first()?), flat.to(*line.last()?));
    let (mut x, mut y) = (-(b.1 - a.1), b.0 - a.0);
    let middle = kept.centroid()?;
    let side = (middle.x() - (a.0 + b.0) / 2.0, middle.y() - (a.1 + b.1) / 2.0);
    if x.hypot(y) < 1.0 {
        (x, y) = side;
    }
    // A section is looked at from the south, a cut from where the ground was taken away.
    let turned = if matches!(plan.cut, Cut::Sections(_)) { y < 0.0 } else { x * side.0 + y * side.1 < 0.0 };
    let heading = x.atan2(y).to_degrees();
    Some(if turned { heading + 180.0 } else { heading }).map(|h| (h + 180.0).rem_euclid(360.0) - 180.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Flat {
        Flat::of(&[Coord::new(100.0, 14.0), Coord::new(100.1, 14.1)])
    }
    const SQUARE: [P2; 4] = [(-500.0, -500.0), (500.0, -500.0), (500.0, 500.0), (-500.0, 500.0)];

    fn cut(line: &[P2], smaller: bool) -> Result<(f64, Option<f64>), String> {
        let f = flat();
        let plan = Plan { cut: Cut::Line { line: line.iter().map(|p| f.back(*p)).collect(), smaller }, ..Plan::default() };
        let g = ground(&plan, &f, &SQUARE, &SQUARE)?;
        Ok((g.kept.unsigned_area() / 1e6, facing(&plan, &f, &g.kept)))
    }

    #[test]
    fn a_line_cuts_a_block_in_two() {
        // West to east, 200 m south of the middle: the north is kept, and looked at from the south.
        for line in [vec![(-600.0, -200.0), (600.0, -200.0)], vec![(100.0, -200.0), (-100.0, -200.0)]] {
            let (area, heading) = cut(&line, false).unwrap();
            assert!((area - 0.7).abs() < 1e-3 && heading.unwrap().abs() < 1e-6, "{area} {heading:?}");
            let (area, heading) = cut(&line, true).unwrap();
            assert!((area - 0.3).abs() < 1e-3 && (heading.unwrap().abs() - 180.0).abs() < 1e-6, "{area} {heading:?}");
        }
        // A corner: in from the south, out to the east.
        let (area, _) = cut(&[(0.0, -900.0), (0.0, 0.0), (900.0, 0.0)], false).unwrap();
        assert!((area - 0.75).abs() < 1e-3, "{area}");
        // In and out by the same side.
        let (area, _) = cut(&[(-100.0, -900.0), (-100.0, 0.0), (100.0, 0.0), (100.0, -900.0)], false).unwrap();
        assert!((area - 0.9).abs() < 1e-3, "{area}");
    }

    #[test]
    fn a_line_that_cannot_cut_is_refused() {
        assert!(cut(&[(600.0, -900.0), (600.0, 900.0)], false).unwrap_err().contains("in two"));
        assert!(cut(&[(0.0, 0.0)], false).is_err());
        let loops = [(-600.0, 0.0), (200.0, 0.0), (200.0, 200.0), (0.0, 200.0), (0.0, -600.0)];
        assert!(cut(&loops, false).unwrap_err().contains("crosses itself"));
        assert!(cut(&[(f64::NAN, 0.0), (1.0, 1.0)], false).is_err());
    }

    #[test]
    fn nothing_is_estimated_past_the_reach() {
        let plan = Plan { reach: Some(300.0), ..Plan::default() };
        let g = ground(&plan, &flat(), &SQUARE, &SQUARE).unwrap();
        assert!((g.share - std::f64::consts::PI * 0.09).abs() < 0.002 && g.all.0.len() == 4, "{}", g.share);
    }

    #[test]
    fn a_direction_brings_what_lies_along_it_nearer() {
        let m = Method::Direction { azimuth: 90.0, stretch: 3.0 };
        assert!((m.apart((300.0, 0.0)).sqrt() - 100.0).abs() < 1e-9 && (m.apart((0.0, 300.0)).sqrt() - 300.0).abs() < 1e-9);
    }
}
