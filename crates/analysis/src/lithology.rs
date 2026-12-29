//! The rocks between wells as a solid block (ARutGIS). At each depth of a place, each well round it
//! says how far inside or outside a bed of each rock that depth is; the rock most of them are
//! deepest in, the nearer wells counting more, is what lies there. A bed that one well shows and the
//! next doesn't so thins out between them. Where the logs name aquifers too, a bed is compared only
//! within its aquifer, whose top and base run straight from well to well.

use std::collections::BTreeMap;

use geo::{LineString, MultiPolygon, Polygon};
use rustgis_data::overlay::{FillRule, OpType, Overlay};
use rustgis_geom::Coord;

use crate::block::{
    Block, BlockFace, BlockFaces, BlockUnit, BlockView, BlockWell, Flat, MAX_WELLS, SLANT, flatten, rings, triangles, twice,
};

/// The wells round a place that have a say in it.
const NEAREST: usize = 8;
/// Millimetres of the drawing between the places a side is worked out at.
const STEP: f64 = 0.4;
/// The volumes are summed over this many places along the block's longer side.
const CELLS: f64 = 60.0;
/// The pieces a block's outside is told in, all the way round.
const ROUND: f64 = 400.0;
/// How much of the front is cut out, degrees to either side of the way the eye looks.
const NOTCH: f64 = 52.0;

/// One logged bed, depths in metres below the wellhead.
#[derive(Clone, Debug)]
pub struct LithoBed {
    pub from: f64,
    pub to: f64,
    pub rock: String,
    /// The aquifer or confining bed it is part of; empty where the log names none.
    pub group: String,
}

/// A well with its beds.
#[derive(Clone, Debug)]
pub struct LithoWell {
    pub id: String,
    pub place: Coord,
    /// The wellhead's height, metres.
    pub top: f64,
    pub beds: Vec<LithoBed>,
}

type P2 = (f64, f64);
/// A stretch of a column: its rock, top and bottom.
type Run = (usize, f64, f64);

/// What one well says of one layer: its top and bottom there, and the rocks in it by metres below
/// its top.
struct Say {
    top: f64,
    bottom: f64,
    beds: Vec<(usize, f64, f64)>,
}

/// The model: the wells on flat ground, the triangles between them and what each says.
struct Model {
    rocks: Vec<String>,
    at: Vec<P2>,
    heads: Vec<f64>,
    triangles: Vec<[usize; 3]>,
    /// By layer, then by well.
    layers: Vec<Vec<Option<Say>>>,
    /// By layer, then by rock: half its thickest bed there, metres.
    half: Vec<Vec<f64>>,
    /// Whether the layers are aquifers: beds are then compared by their share of the layer's
    /// thickness, else by height.
    guided: bool,
    /// Metres between the heights a column is looked at.
    step: f64,
}

impl Model {
    fn new(wells: &[LithoWell]) -> Result<Model, String> {
        let mut rocks: Vec<String> = Vec::new();
        for b in wells.iter().flat_map(|w| &w.beds) {
            if !rocks.contains(&b.rock) {
                rocks.push(b.rock.clone());
            }
        }
        let guided = wells.iter().flat_map(|w| &w.beds).all(|b| !b.group.is_empty());
        let spans: Vec<Vec<Option<(f64, f64)>>> = if guided {
            crate::tools::groundwater::surfaces(wells)?
        } else {
            vec![wells.iter().map(|w| w.beds.iter().map(|b| b.to).reduce(f64::max).map(|d| (w.top, w.top - d))).collect()]
        };
        let mut layers = Vec::new();
        let mut half = Vec::new();
        for layer in spans {
            let mut thickest = vec![0.0f64; rocks.len()];
            let says: Vec<Option<Say>> = layer
                .into_iter()
                .zip(wells)
                .map(|(span, w)| {
                    let (top, bottom) = span?;
                    let mut beds: Vec<(usize, f64, f64)> = Vec::new();
                    for b in &w.beds {
                        let (a, z) = ((w.top - b.from).min(top), (w.top - b.to).max(bottom));
                        let Some(rock) = rocks.iter().position(|r| *r == b.rock).filter(|_| a - z > 1e-6) else { continue };
                        match beds.last_mut() {
                            Some(l) if l.0 == rock && (l.2 - (top - a)).abs() < 1e-6 => l.2 = top - z,
                            _ => beds.push((rock, top - a, top - z)),
                        }
                    }
                    for (rock, a, z) in &beds {
                        if let Some(t) = thickest.get_mut(*rock) {
                            *t = t.max((z - a) / 2.0);
                        }
                    }
                    Some(Say { top, bottom, beds })
                })
                .collect();
            layers.push(says);
            half.push(thickest);
        }
        let at = flatten(&wells.iter().map(|w| w.place).collect::<Vec<_>>());
        let deep = wells.iter().flat_map(|w| &w.beds).map(|b| b.to).fold(1.0, f64::max);
        let triangles = triangles(&at)?;
        Ok(Model { rocks, triangles, at, heads: wells.iter().map(|w| w.top).collect(), layers, half, guided, step: deep / 160.0 })
    }

    /// The triangle a place lies in, or by, and how much each corner counts there.
    fn within(&self, p: P2) -> Option<([usize; 3], [f64; 3])> {
        let mut best: Option<([usize; 3], [f64; 3], f64)> = None;
        for t in &self.triangles {
            let [Some(a), Some(b), Some(c)] = t.map(|i| self.at.get(i).copied()) else { continue };
            let all = twice(a, b, c);
            let w = [twice(p, b, c) / all, twice(a, p, c) / all, twice(a, b, p) / all];
            let least = w.iter().copied().fold(f64::MAX, f64::min);
            if best.is_none_or(|b| least > b.2) {
                best = Some((*t, w, least));
            }
        }
        best.filter(|b| b.2 > -0.02).map(|(t, w, _)| {
            let w = w.map(|v| v.max(0.0));
            let sum: f64 = w.iter().sum();
            (t, w.map(|v| v / sum))
        })
    }

    fn ground(&self, p: P2) -> Option<f64> {
        let (t, w) = self.within(p)?;
        Some(t.iter().zip(w).filter_map(|(i, w)| Some(self.heads.get(*i)? * w)).sum())
    }

    /// The ground and the base of the logs at a triangle's corners, metres.
    fn ends(&self, corners: [usize; 3]) -> Option<[P2; 3]> {
        let mut out: Option<[P2; 3]> = None;
        for layer in &self.layers {
            let [Some(a), Some(b), Some(c)] = corners.map(|i| layer.get(i).and_then(Option::as_ref)) else { continue };
            let first = out.map_or([a.top, b.top, c.top], |e| e.map(|e| e.0));
            out = Some([(first[0], a.bottom), (first[1], b.bottom), (first[2], c.bottom)]);
        }
        out
    }

    /// The rocks under a place, from the ground down, one for each stretch.
    fn column(&self, p: P2) -> Vec<Run> {
        let mut out: Vec<Run> = Vec::new();
        let Some((corners, w)) = self.within(p) else { return out };
        let mut near: Vec<(usize, f64)> = self.at.iter().enumerate().map(|(i, a)| (i, (a.0 - p.0).powi(2) + (a.1 - p.1).powi(2))).collect();
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (layer, half) in self.layers.iter().zip(&self.half) {
            let says = corners.map(|i| layer.get(i).and_then(Option::as_ref));
            let [Some(a), Some(b), Some(c)] = says else { continue };
            let top = a.top * w[0] + b.top * w[1] + c.top * w[2];
            let bottom = a.bottom * w[0] + b.bottom * w[1] + c.bottom * w[2];
            let thick = top - bottom;
            if thick < 0.05 {
                continue;
            }
            // A well that passes the layer by has no say in what it is made of.
            let voices: Vec<(&Say, f64)> = near
                .iter()
                .filter_map(|(i, d)| Some((layer.get(*i)?.as_ref().filter(|s| s.top - s.bottom > 0.05)?, 1.0 / d.max(1.0))))
                .take(NEAREST)
                .collect();
            let rock = |z: f64| self.rock(&voices, half, (top, thick), z);
            let n = (thick / self.step).ceil().clamp(2.0, 400.0) as usize;
            let level = |i: usize| top - thick * (i as f64 + 0.5) / n as f64;
            let mut from = (top, rock(level(0)));
            for i in 1..n {
                let next = rock(level(i));
                if next == from.1 {
                    continue;
                }
                let (mut hi, mut lo) = (level(i - 1), level(i));
                for _ in 0..10 {
                    let mid = (hi + lo) / 2.0;
                    if rock(mid) == from.1 { hi = mid } else { lo = mid }
                }
                let z = (hi + lo) / 2.0;
                add(&mut out, from.1, from.0, z);
                from = (z, next);
            }
            add(&mut out, from.1, from.0, bottom);
        }
        out
    }

    /// The rock at a height of a layer.
    fn rock(&self, voices: &[(&Say, f64)], half: &[f64], (top, thick): (f64, f64), z: f64) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for (rock, half) in half.iter().enumerate().filter(|h| *h.1 > 0.0) {
            let (mut sum, mut heard) = (0.0, false);
            for (say, weight) in voices {
                let deep = say.top - say.bottom;
                let q = if self.guided { (top - z) / thick * deep } else { say.top - z };
                if q > deep + 1e-6 {
                    continue;
                }
                heard = true;
                sum += weight * (inside(&say.beds, rock, q.max(0.0), deep) / half).clamp(-1.0, 1.0);
            }
            if heard && best.is_none_or(|b| sum > b.1) {
                best = Some((rock, sum));
            }
        }
        best.map(|b| b.0)
    }
}

/// Metres inside the nearest bed of a rock, below 0 outside one. A bed at the layer's own top or
/// base has no end there.
fn inside(beds: &[(usize, f64, f64)], rock: usize, q: f64, deep: f64) -> f64 {
    let mut far = f64::MIN;
    for (_, a, z) in beds.iter().filter(|b| b.0 == rock) {
        let (over, under) = (if *a < 1e-6 { f64::MAX } else { q - a }, if deep - z < 1e-6 { f64::MAX } else { z - q });
        far = far.max(over.min(under));
    }
    far
}

fn add(out: &mut Vec<Run>, rock: Option<usize>, top: f64, bottom: f64) {
    let Some(rock) = rock.filter(|_| top - bottom > 1e-6) else { return };
    match out.last_mut() {
        Some(l) if l.0 == rock && (l.2 - top).abs() < 1e-6 => l.2 = bottom,
        _ => out.push((rock, top, bottom)),
    }
}

/// How the drawing lies over the ground.
struct Look {
    sin: f64,
    cos: f64,
    metres: f64,
    rise: f64,
    right: f64,
    up: f64,
}

impl Look {
    fn turn(&self, (x, y): P2) -> P2 {
        (x * self.cos - y * self.sin, x * self.sin + y * self.cos)
    }

    fn back(&self, (u, v): P2) -> P2 {
        (u * self.cos + v * self.sin, v * self.cos - u * self.sin)
    }

    fn at(&self, (u, v): P2, z: f64) -> P2 {
        (u / self.metres + self.right, v * SLANT / self.metres + z * self.rise + self.up)
    }
}

/// Many pieces that touch or overlap, as one area.
fn joined(pieces: Vec<Vec<P2>>) -> MultiPolygon<f64> {
    let all = MultiPolygon::new(pieces.into_iter().map(|p| Polygon::new(LineString::from(p), vec![])).collect());
    all.boolean_op_with_fill_rule(&MultiPolygon::<f64>::new(vec![]), OpType::Union, FillRule::NonZero)
}

/// The rocks between wells laid out as a block: whole, and with its front cut out.
pub fn lithology(wells: &[LithoWell], view: BlockView) -> Result<Block, String> {
    if wells.len() < 3 {
        return Err("a block takes three wells with logs or more, at different places".into());
    }
    if wells.len() > MAX_WELLS {
        return Err(format!("a block is made between {MAX_WELLS} wells at most: select some of them"));
    }
    let model = Model::new(wells)?;
    let ring = outline(&model.triangles).ok_or("the wells make no triangle: they may lie along one line")?;
    let (sin, cos) = view.heading.to_radians().sin_cos();
    let mut look = Look { sin, cos, metres: 1.0, rise: 0.0, right: 0.0, up: 0.0 };
    let turned: Vec<P2> = model.at.iter().map(|p| look.turn(*p)).collect();
    let ring: Vec<P2> = ring.iter().filter_map(|i| turned.get(*i).copied()).collect();
    let span = |f: &dyn Fn(&P2) -> f64| ring.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let ((u0, u1), (v0, v1)) = (span(&|p| p.0), span(&|p| p.1));
    let high = wells.iter().map(|w| w.top).fold(f64::MIN, f64::max);
    let low = wells.iter().map(|w| w.top - w.beds.iter().map(|b| b.to).fold(0.0, f64::max)).fold(f64::MAX, f64::min);
    if !(u1 - u0 > 1.0 && high - low > 0.0) {
        return Err("the block is too small to draw".into());
    }
    let away = (v1 - v0) * SLANT;
    (look.metres, look.rise) = crate::block::scales(u1 - u0, away, high - low, view, 0.5);
    look.right = (view.width - (u1 - u0) / look.metres) / 2.0 - u0 / look.metres;
    let tall = away / look.metres + (high - low) * look.rise;
    look.up = (view.height - tall) / 2.0 - v0 * SLANT / look.metres - low * look.rise;

    let whole = Polygon::new(LineString::from(ring.clone()), vec![]);
    let (cu, cv) = ring.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / ring.len() as f64, s.1 + p.1 / ring.len() as f64));
    let far = (u1 - u0 + v1 - v0) * 4.0;
    let (s, c) = NOTCH.to_radians().sin_cos();
    let notch = Polygon::new(LineString::from(vec![(cu, cv), (cu - far * s, cv - far * c), (cu + far * s, cv - far * c)]), vec![]);
    let cut = MultiPolygon::new(vec![whole.clone()]).difference(&notch);
    let whole = faces(&model, &look, &[whole])?;
    let cut = faces(&model, &look, &cut.0)?;

    // The volumes, over a grid of places.
    let cell = (u1 - u0).max(v1 - v0) / CELLS;
    let (nu, nv) = (((u1 - u0) / cell).ceil() as usize, ((v1 - v0) / cell).ceil() as usize);
    let area = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f64>().abs() / 2.0;
    let mut sums = vec![0.0f64; model.rocks.len()];
    let mut places = 0.0f64;
    for j in 0..nv {
        crate::control::check()?;
        for i in 0..nu {
            let p = (u0 + (i as f64 + 0.5) * cell, v0 + (j as f64 + 0.5) * cell);
            let across = |a: &P2, b: &P2| (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
            if ring.iter().zip(ring.iter().cycle().skip(1)).filter(|(a, b)| across(a, b)).count() % 2 == 0 {
                continue;
            }
            places += 1.0;
            for (rock, top, bottom) in model.column(look.back(p)) {
                if let Some(s) = sums.get_mut(rock) {
                    *s += top - bottom;
                }
            }
        }
    }
    let each = area / places.max(1.0);
    let units =
        model.rocks.iter().zip(sums).map(|(r, s)| BlockUnit { unit: r.clone(), area, volume: s * each, at_least: false, side: None });
    let wells = wells
        .iter()
        .zip(&turned)
        .map(|(w, p)| {
            let head = look.at(*p, w.top);
            let deep = w.beds.iter().map(|b| b.to).fold(0.0, f64::max);
            BlockWell { id: w.id.clone(), place: w.place, top: w.top, bottom: w.top - deep, head: Coord::new(head.0, head.1) }
        })
        .collect::<Vec<_>>();
    let ground = {
        let ids = outline(&model.triangles).unwrap_or_default();
        let mut line: Vec<Coord> = ids.iter().filter_map(|i| wells.get(*i).map(|w| w.place)).collect();
        line.extend(line.first().copied());
        vec![line]
    };
    Ok(Block {
        whole,
        apart: cut,
        units: units.collect(),
        wells,
        ground,
        metres: look.metres,
        exaggeration: look.rise * look.metres,
        north: Coord::new(-sin, cos * SLANT),
    })
}

/// The corners round the triangles, anticlockwise.
fn outline(triangles: &[[usize; 3]]) -> Option<Vec<usize>> {
    let mut next: BTreeMap<usize, usize> = BTreeMap::new();
    let edges: std::collections::BTreeSet<(usize, usize)> =
        triangles.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).collect();
    for (a, b) in edges.iter().filter(|(a, b)| !edges.contains(&(*b, *a))) {
        next.insert(*a, *b);
    }
    let first = *next.keys().next()?;
    let mut out = vec![first];
    let mut here = *next.get(&first)?;
    while here != first && out.len() <= next.len() {
        out.push(here);
        here = *next.get(&here)?;
    }
    Some(out)
}

/// The sides turned to the eye and the ground of a block with the outlines given.
fn faces(model: &Model, look: &Look, shapes: &[Polygon<f64>]) -> Result<BlockFaces, String> {
    let (mut out, mut shades) = (Vec::new(), Vec::new());
    for shape in shapes {
        let mut ring: Vec<P2> = shape.exterior().coords().map(|c| (c.x, c.y)).collect();
        if ring.iter().zip(ring.iter().skip(1)).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f64>() < 0.0 {
            ring.reverse();
        }
        let ground = |p: P2| look.at(p, model.ground(look.back(p)).unwrap_or(0.0));
        let mut edge: Vec<P2> = Vec::new();
        let mut sides = Vec::new();
        for (a, b) in ring.iter().zip(ring.iter().skip(1)) {
            let long = (b.0 - a.0).hypot(b.1 - a.1) / look.metres;
            let parts = (long / STEP).ceil().clamp(1.0, 2_000.0) as usize;
            let along = |i: usize| (a.0 + (b.0 - a.0) * i as f64 / parts as f64, a.1 + (b.1 - a.1) * i as f64 / parts as f64);
            edge.extend((0..parts).map(|i| ground(along(i))));
            if b.0 - a.0 <= look.metres * 0.1 {
                continue;
            }
            // The ends are corners of several triangles: what lies a hair inside this side is drawn.
            let within = |i: usize| {
                let t = (i as f64 / parts as f64).clamp(1e-3, 1.0 - 1e-3);
                (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
            };
            let columns: Vec<(P2, Vec<Run>)> = (0..=parts).map(|i| (along(i), model.column(look.back(within(i))))).collect();
            crate::control::check()?;
            let shade = if b.1 > a.1 { 3 } else { 1 };
            sides.extend(side(look, &columns).into_iter().map(|(rock, g)| (rock, g, shade)));
        }
        let top = MultiPolygon::new(vec![Polygon::new(LineString::from(edge), vec![])]);
        for (rock, g) in tops(model, look, &ring, &top)? {
            out.push((rock, g));
        }
        for (rock, g, shade) in sides {
            shades.push((rings(&g), shade));
            out.push((rock, g));
        }
    }
    let faces = out.into_iter().filter_map(|(r, g)| Some(BlockFace { unit: model.rocks.get(r)?.clone(), shape: rings(&g) })).collect();
    Ok(BlockFaces { faces, shades })
}

/// The rocks along one side, from the columns under it.
fn side(look: &Look, columns: &[(P2, Vec<Run>)]) -> Vec<(usize, MultiPolygon<f64>)> {
    let mut pieces: BTreeMap<usize, Vec<Vec<P2>>> = BTreeMap::new();
    // A hair wider than its stretch, so that neighbours overlap and merge.
    stretches(columns, |rock, [a, b], za, zb| {
        let ([la, ha], [lb, hb]) = ([za.1, za.0].map(|z| look.at(a, z)), [zb.1, zb.0].map(|z| look.at(b, z)));
        pieces.entry(rock).or_default().push(vec![(la.0 - 0.005, la.1), (lb.0 + 0.005, lb.1), (hb.0 + 0.005, hb.1), (ha.0 - 0.005, ha.1)]);
    });
    pieces.into_iter().map(|(rock, p)| (rock, joined(p))).filter(|g| !g.1.0.is_empty()).collect()
}

/// Each rock's stretches between columns side by side: its two ends, and its top and bottom at each.
fn stretches(columns: &[(P2, Vec<Run>)], mut quad: impl FnMut(usize, [P2; 2], P2, P2)) {
    for pair in columns.windows(2) {
        let [(a, left), (b, right)] = pair else { continue };
        if left.len() == right.len() && left.iter().zip(right).all(|(l, r)| l.0 == r.0) {
            for (l, r) in left.iter().zip(right) {
                quad(l.0, [*a, *b], (l.1, l.2), (r.1, r.2));
            }
        } else {
            let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            for l in left {
                quad(l.0, [*a, mid], (l.1, l.2), (l.1, l.2));
            }
            for r in right {
                quad(r.0, [mid, *b], (r.1, r.2), (r.1, r.2));
            }
        }
    }
}

/// An upright piece of a block's outside: its rock, and its top and bottom (metres) at each end.
#[derive(Clone, Debug)]
pub struct ShellSide {
    pub rock: String,
    pub ends: [Coord; 2],
    pub top: [f64; 2],
    pub bottom: [f64; 2],
}

/// A triangle of a block's ground or base: its rock, and its height (metres) at each corner.
#[derive(Clone, Debug)]
pub struct ShellFace {
    pub rock: String,
    pub corners: [Coord; 3],
    pub heights: [f64; 3],
}

/// The outside of the rocks between wells, to be looked at from any side.
#[derive(Clone, Debug)]
pub struct Shell {
    pub sides: Vec<ShellSide>,
    pub faces: Vec<ShellFace>,
}

/// The outside of the block [`lithology`] draws: whole, or with the side towards an eye that looks
/// `cut` degrees clockwise from north cut out.
pub fn shell(wells: &[LithoWell], cut: Option<f64>) -> Result<Shell, String> {
    if wells.len() < 3 {
        return Err("a block takes three wells with logs or more, at different places".into());
    }
    if wells.len() > MAX_WELLS {
        return Err(format!("a block is made between {MAX_WELLS} wells at most: select some of them"));
    }
    let model = Model::new(wells)?;
    let flat = Flat::of(&wells.iter().map(|w| w.place).collect::<Vec<_>>());
    let ring: Vec<P2> = outline(&model.triangles)
        .ok_or("the wells make no triangle: they may lie along one line")?
        .into_iter()
        .filter_map(|i| model.at.get(i).copied())
        .collect();
    let round: f64 = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| (b.0 - a.0).hypot(b.1 - a.1)).sum();
    let n = ring.len() as f64;
    let middle = ring.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let whole = Polygon::new(LineString::from(ring), vec![]);
    // The two edges of what is cut out, anticlockwise from the first to the second.
    let edges = cut.map(|heading| {
        let way = |off: f64| {
            let (s, c) = (heading + 180.0 + off).to_radians().sin_cos();
            (s, c)
        };
        [way(NOTCH), way(-NOTCH)]
    });
    let shapes = match edges {
        None => MultiPolygon::new(vec![whole]),
        Some(e) => {
            let far = |d: P2| (middle.0 + d.0 * round, middle.1 + d.1 * round);
            MultiPolygon::new(vec![whole]).difference(&Polygon::new(LineString::from(vec![middle, far(e[0]), far(e[1])]), vec![]))
        }
    };
    let name = |rock: usize| model.rocks.get(rock).cloned().unwrap_or_default();
    let mut out = Shell { sides: Vec::new(), faces: Vec::new() };
    let mut hang = |columns: &[(P2, Vec<Run>)]| {
        stretches(columns, |rock, ends, a, b| {
            out.sides.push(ShellSide { rock: name(rock), ends: ends.map(|p| flat.back(p)), top: [a.0, b.0], bottom: [a.1, b.1] });
        });
    };
    let piece = round / ROUND;
    let between = |a: P2, b: P2, t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let parts = |a: P2, b: P2| ((b.0 - a.0).hypot(b.1 - a.1) / piece).ceil().clamp(1.0, ROUND) as usize;
    for line in shapes.0.iter().map(|s| s.exterior()) {
        for (a, b) in line.0.iter().zip(line.0.iter().skip(1)).map(|(a, b)| ((a.x, a.y), (b.x, b.y))) {
            crate::control::check()?;
            let n = parts(a, b);
            // The ends are corners of several triangles: what lies a hair inside this side is taken.
            let at = |i: usize| i as f64 / n as f64;
            let columns: Vec<_> =
                (0..=n).map(|i| (between(a, b, at(i)), model.column(between(a, b, at(i).clamp(1e-3, 1.0 - 1e-3))))).collect();
            hang(&columns);
        }
    }
    // Where the logs beside a triangle end higher, its own side shows under them.
    let ends: Vec<Option<[P2; 3]>> = model.triangles.iter().map(|t| model.ends(*t)).collect();
    let cut_out = |p: P2| {
        edges.is_some_and(|[e, f]| turn(e, (p.0 - middle.0, p.1 - middle.1)) > 0.0 && turn(f, (p.0 - middle.0, p.1 - middle.1)) < 0.0)
    };
    for (t, own) in model.triangles.iter().zip(&ends) {
        let Some(own) = own else { continue };
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            let beside = model.triangles.iter().zip(&ends).find_map(|(o, e)| {
                let j = (0..3).find(|j| o[*j] == b && o[(*j + 1) % 3] == a)?;
                let e = e.as_ref()?;
                Some((e[(j + 1) % 3].1, e[j].1))
            });
            let Some((ba, bb)) = beside else { continue };
            if ba - own[i].1 < 0.05 && bb - own[(i + 1) % 3].1 < 0.05 {
                continue;
            }
            let [Some(a), Some(b), Some(c)] = [a, b, t[(i + 2) % 3]].map(|i| model.at.get(i).copied()) else { continue };
            crate::control::check()?;
            let n = parts(a, b);
            let mut columns = Vec::new();
            for k in 0..=n {
                let s = k as f64 / n as f64;
                let p = between(a, b, s);
                if cut_out(p) {
                    hang(&columns);
                    columns.clear();
                    continue;
                }
                let over = ba + (bb - ba) * s;
                let runs = model.column(between(between(a, b, s.clamp(1e-3, 1.0 - 1e-3)), c, 1e-3));
                columns.push((p, runs.into_iter().map(|r| (r.0, r.1.min(over), r.2)).filter(|r| r.1 - r.2 > 0.0).collect()));
            }
            hang(&columns);
        }
    }
    // The ground and the base, in rows across each triangle, a rock's places in a row together.
    for (t, ends) in model.triangles.iter().zip(&ends) {
        let Some(ends) = ends else { continue };
        let [Some(a), Some(b), Some(c)] = t.map(|i| model.at.get(i).copied()) else { continue };
        let all = twice(a, b, c);
        let n = parts(a, b).max(parts(b, c)).max(parts(c, a)).min(200);
        let at = |s: f64, v: f64| between(between(a, b, s), c, v);
        let mut lay = |rock: usize, shape: Vec<P2>, under: bool| {
            let height = |p: P2| {
                let w = [twice(p, b, c) / all, twice(a, p, c) / all, twice(a, b, p) / all];
                ends.iter().zip(w).map(|(e, w)| if under { e.1 } else { e.0 } * w).sum::<f64>()
            };
            // Outside either edge of what is cut out, the shape is kept.
            let kept = match edges {
                None => vec![shape],
                Some([e, f]) => {
                    let of = |d: P2, sign: f64| move |p: P2| turn(d, (p.0 - middle.0, p.1 - middle.1)) * sign;
                    let inside = half(&shape, of(e, 1.0));
                    vec![half(&shape, of(e, -1.0)), half(&inside, of(f, 1.0))]
                }
            };
            for shape in kept {
                let Some((first, rest)) = shape.split_first() else { continue };
                for w in rest.windows(2) {
                    let corners = [*first, w[0], w[1]];
                    if twice(corners[0], corners[1], corners[2]).abs() > 1e-6 {
                        out.faces.push(ShellFace {
                            rock: name(rock),
                            corners: corners.map(|p| flat.back(p)),
                            heights: corners.map(height),
                        });
                    }
                }
            }
        };
        for j in 0..n {
            crate::control::check()?;
            let (v0, v1) = (j as f64 / n as f64, (j + 1) as f64 / n as f64);
            let m = n - j;
            let runs: Vec<_> = (0..m).map(|i| model.column(at((i as f64 + 0.5) / m as f64, (v0 + v1) / 2.0))).collect();
            for under in [false, true] {
                let rock = |i: usize| runs.get(i).and_then(|r| if under { r.last() } else { r.first() }).map(|r| r.0);
                let mut from = 0;
                for i in 1..=m {
                    if i < m && rock(i) == rock(from) {
                        continue;
                    }
                    let (s0, s1) = (from as f64 / m as f64, i as f64 / m as f64);
                    if let Some(r) = rock(from) {
                        let mut shape = vec![at(s0, v0), at(s1, v0), at(s1, v1)];
                        if j + 1 < n {
                            shape.push(at(s0, v1));
                        }
                        lay(r, shape, under);
                    }
                    from = i;
                }
            }
        }
    }
    Ok(out)
}

/// Above 0 when `p` lies left of the way `d`.
fn turn(d: P2, p: P2) -> f64 {
    d.0 * p.1 - d.1 * p.0
}

/// The part of a convex shape where `keep` is 0 or more.
fn half(shape: &[P2], keep: impl Fn(P2) -> f64) -> Vec<P2> {
    let mut out = Vec::new();
    for (p, q) in shape.iter().zip(shape.iter().cycle().skip(1)) {
        let (a, c) = (keep(*p), keep(*q));
        if a >= 0.0 {
            out.push(*p);
        }
        if (a > 0.0 && c < 0.0) || (a < 0.0 && c > 0.0) {
            let t = a / (a - c);
            out.push((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t));
        }
    }
    out
}

/// The rocks at the ground, within its outline as drawn.
fn tops(model: &Model, look: &Look, ring: &[P2], top: &MultiPolygon<f64>) -> Result<Vec<(usize, MultiPolygon<f64>)>, String> {
    let span = |f: &dyn Fn(&P2) -> f64| ring.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let ((u0, u1), (v0, v1)) = (span(&|p| p.0), span(&|p| p.1));
    let cell = look.metres;
    let mut pieces: BTreeMap<usize, Vec<Vec<P2>>> = BTreeMap::new();
    let (nu, nv) = (((u1 - u0) / cell).ceil() as usize, ((v1 - v0) / cell).ceil() as usize);
    for j in 0..nv.min(2_000) {
        crate::control::check()?;
        for i in 0..nu.min(2_000) {
            let (u, v) = (u0 + (i as f64 + 0.5) * cell, v0 + (j as f64 + 0.5) * cell);
            // Places just outside take what lies at the edge.
            let Some((rock, z, _)) = model.column(look.back((u, v))).first().copied() else { continue };
            let (x, y) = look.at((u, v), z);
            let (w, h) = (0.505, 0.505 * SLANT + 0.05);
            pieces.entry(rock).or_default().push(vec![(x - w, y - h), (x + w, y - h), (x + w, y + h), (x - w, y + h)]);
        }
    }
    if pieces.len() == 1 {
        return Ok(pieces.into_keys().map(|r| (r, top.clone())).collect());
    }
    Ok(pieces.into_iter().map(|(r, p)| (r, joined(p).intersection(top))).filter(|g| !g.1.0.is_empty()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn well(id: &str, x: f64, y: f64, beds: &[(f64, f64, &str, &str)]) -> LithoWell {
        let beds = beds.iter().map(|(from, to, r, g)| LithoBed { from: *from, to: *to, rock: (*r).into(), group: (*g).into() }).collect();
        LithoWell { id: id.into(), place: Coord::new(x, y), top: 0.0, beds }
    }

    /// The outside of a block closes: its ground and base each cover the wells' square, less what is
    /// cut out, and its sides are as tall as the logs.
    #[test]
    fn a_shell_covers_the_block() {
        let beds: &[(f64, f64, &str, &str)] = &[(0.0, 10.0, "clay", ""), (10.0, 30.0, "sand", "")];
        let wells =
            [well("a", 100.0, 14.0, beds), well("b", 100.1, 14.0, beds), well("c", 100.1, 14.1, beds), well("d", 100.0, 14.1, beds)];
        let flat = Flat::of(&wells.iter().map(|w| w.place).collect::<Vec<_>>());
        let cover = |s: &Shell, height: f64| -> f64 {
            let of = |f: &&ShellFace| f.heights.iter().all(|h| (h - height).abs() < 1e-6);
            s.faces.iter().filter(of).map(|f| f.corners.map(|c| flat.to(c))).map(|[a, b, c]| twice(a, b, c).abs() / 2.0).sum()
        };
        let hung = |s: &Shell| -> f64 {
            let long = |e: [Coord; 2]| {
                let [a, b] = e.map(|c| flat.to(c));
                (b.0 - a.0).hypot(b.1 - a.1)
            };
            s.sides.iter().map(|q| long(q.ends) * (q.top[0] - q.bottom[0] + q.top[1] - q.bottom[1]) / 2.0).sum()
        };
        let whole = shell(&wells, None).unwrap();
        let [a, _, c, _] = [0, 1, 2, 3].map(|i| flat.to(wells[i].place));
        let (w, h) = (c.0 - a.0, c.1 - a.1);
        let area = w * h;
        assert!((cover(&whole, 0.0) / area - 1.0).abs() < 1e-6 && (cover(&whole, -30.0) / area - 1.0).abs() < 1e-6);
        assert!((hung(&whole) / (2.0 * (w + h) * 30.0) - 1.0).abs() < 1e-3, "{}", hung(&whole));
        let cut = shell(&wells, Some(0.0)).unwrap();
        // Looking north, the south is cut out: a wedge of the two southern quarters and more.
        assert!(cover(&cut, 0.0) < area * 0.75 && cover(&cut, 0.0) > area * 0.6, "{}", cover(&cut, 0.0) / area);
        assert!((cover(&cut, 0.0) / cover(&cut, -30.0) - 1.0).abs() < 1e-6);
        let south = flat.back((0.0, a.1 / 2.0));
        assert!(!cut.faces.iter().any(|f| f.corners.iter().all(|c| (c.x - south.x).abs() < 0.01 && (c.y - south.y).abs() < 0.01)));
    }

    fn view() -> BlockView {
        BlockView { heading: 0.0, exaggeration: None, width: 100.0, height: 100.0 }
    }

    /// A square of clay 30 m deep, with sand from 10 to 20 m in the wells named.
    fn square(sand: &[&str], group: &str) -> Vec<LithoWell> {
        [("A", 100.0, 14.0), ("B", 100.1, 14.0), ("C", 100.1, 14.1), ("D", 100.0, 14.1)]
            .map(|(id, x, y)| {
                if sand.contains(&id) {
                    well(id, x, y, &[(0.0, 10.0, "clay", group), (10.0, 20.0, "sand", group), (20.0, 30.0, "clay", group)])
                } else {
                    well(id, x, y, &[(0.0, 30.0, "clay", group)])
                }
            })
            .to_vec()
    }

    #[test]
    fn a_bed_all_wells_show_keeps_its_place_and_volume() {
        for group in ["", "Aquifer 1"] {
            let b = lithology(&square(&["A", "B", "C", "D"], group), view()).unwrap();
            let [clay, sand] = b.units.as_slice() else { panic!("{:?}", b.units) };
            assert!((sand.volume / sand.area - 10.0).abs() < 0.05 && (clay.volume / clay.area - 20.0).abs() < 0.05, "{:?}", b.units);
        }
    }

    #[test]
    fn a_bed_one_well_shows_thins_out_round_it() {
        let wells = square(&["A"], "");
        let m = Model::new(&wells).unwrap();
        let sand = |t: f64| {
            let (a, b) = (m.at[0], m.at[1]);
            m.column((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)).iter().filter(|r| r.0 == 1).map(|r| r.1 - r.2).sum::<f64>()
        };
        assert!((sand(0.0) - 10.0).abs() < 0.1, "at the well, as logged: {}", sand(0.0));
        assert!(sand(0.2) < sand(0.05) && sand(0.2) > 0.0, "{} {}", sand(0.05), sand(0.2));
        assert_eq!(sand(0.6), 0.0, "gone before the next well");
    }

    #[test]
    fn the_front_is_cut_out_and_all_fits_its_room() {
        let b = lithology(&square(&["A", "C"], ""), view()).unwrap();
        assert!(b.apart.shades.len() > b.whole.shades.len(), "the cut has sides of its own");
        for c in b.whole.faces.iter().chain(&b.apart.faces).flat_map(|f| &f.shape).flatten().flatten() {
            assert!((-0.1..=100.1).contains(&c.x) && (-0.1..=100.1).contains(&c.y), "{c:?}");
        }
        assert!(lithology(&square(&[], "")[..2], view()).is_err());
    }

    #[test]
    fn a_layer_beside_a_side_is_not_drawn_at_its_corner() {
        // B's log ends above the sand, so the triangle it is a corner of has none.
        let deep: &[(f64, f64, &str, &str)] = &[(0.0, 10.0, "clay", "Top"), (10.0, 90.0, "sand", "Deep")];
        let wells = [
            well("A", 100.0, 14.0, deep),
            well("B", 100.1, 14.0, &[(0.0, 10.0, "clay", "Top")]),
            well("C", 100.1, 14.1, deep),
            well("D", 100.0, 14.1, deep),
        ];
        let b = lithology(&wells, view()).unwrap();
        for f in b.whole.faces.iter().filter(|f| f.unit == "sand") {
            let x = f.shape.iter().flatten().flatten().fold((f64::MAX, f64::MIN), |(a, b), c| (a.min(c.x), b.max(c.x)));
            assert!(x.1 - x.0 > 1.0, "a line, not a side: {x:?}");
        }
    }

    #[test]
    fn nothing_is_said_below_the_logs() {
        let mut wells = square(&[], "");
        wells[0].beds[0].to = 12.0;
        let m = Model::new(&wells).unwrap();
        let bottom = |i: usize| m.column(m.at[i]).last().unwrap().2;
        assert!((bottom(0) + 12.0).abs() < 1e-6 && (bottom(1) + 30.0).abs() < 1e-6);
    }
}
