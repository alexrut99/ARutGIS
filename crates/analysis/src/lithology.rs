//! The rocks between wells as a solid block (ARutGIS). At each depth of a place, each well round it
//! says how far inside or outside a bed of each rock that depth is; the rock most of them are
//! deepest in, the nearer wells counting more, is what lies there. A bed that one well shows and the
//! next doesn't so thins out between them. Where the logs name aquifers too, a bed is compared only
//! within its aquifer, whose top and base run straight from well to well.

use std::collections::BTreeMap;

use geo::{Area, Contains, LineString, MultiLineString, MultiPolygon, Point, Polygon, TriangulateEarcut};
use rustgis_data::overlay::{FillRule, OpType, Overlay};
use rustgis_geom::Coord;

use crate::block::{Block, BlockFace, BlockFaces, BlockUnit, BlockView, BlockWell, Flat, MAX_WELLS, SLANT, rings, triangles, twice};
pub use crate::blockplan::{Cut, MAX_NEARBY, MAX_STRETCH, Method, NEARBY, Plan};

/// Millimetres of the drawing between the places a side is worked out at.
const STEP: f64 = 0.4;
/// The volumes are summed over this many places along the block's longer side.
const CELLS: f64 = 60.0;
/// The pieces a block's outside is told in, all the way round.
const ROUND: f64 = 400.0;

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
    method: Method,
    /// The wells that have a say in a place.
    voices: usize,
}

impl Model {
    fn new(wells: &[LithoWell], plan: &Plan) -> Result<Model, String> {
        if wells.len() < 3 {
            return Err("a block takes three wells with logs or more, at different places".into());
        }
        if wells.len() > MAX_WELLS {
            return Err(format!("a block is made between {MAX_WELLS} wells at most: select some of them"));
        }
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
        let flat = flat(wells);
        let at: Vec<P2> = wells.iter().map(|w| flat.to(w.place)).collect();
        let deep = wells.iter().flat_map(|w| &w.beds).map(|b| b.to).fold(1.0, f64::max);
        let triangles = triangles(&at)?;
        Ok(Model {
            rocks,
            triangles,
            at,
            heads: wells.iter().map(|w| w.top).collect(),
            layers,
            half,
            guided,
            step: deep / 160.0,
            method: plan.method,
            voices: plan.voices(),
        })
    }

    /// The wells round the block, anticlockwise.
    fn ring(&self) -> Result<Vec<P2>, String> {
        let ids = outline(&self.triangles).ok_or("the wells make no triangle: they may lie along one line")?;
        Ok(ids.into_iter().filter_map(|i| self.at.get(i).copied()).collect())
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
        let mut near: Vec<(usize, f64)> = self.at.iter().enumerate().map(|(i, a)| (i, self.method.apart((a.0 - p.0, a.1 - p.1)))).collect();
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

    /// The rock at a height of a layer, from the nearest wells that logged it.
    fn rock(&self, voices: &[(&Say, f64)], half: &[f64], (top, thick): (f64, f64), z: f64) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for (rock, half) in half.iter().enumerate().filter(|h| *h.1 > 0.0) {
            let (mut sum, mut heard) = (0.0, 0usize);
            for (say, weight) in voices {
                let deep = say.top - say.bottom;
                let q = if self.guided { (top - z) / thick * deep } else { say.top - z };
                if q > deep + 1e-6 {
                    continue;
                }
                heard += 1;
                sum += weight * (inside(&say.beds, rock, q.max(0.0), deep) / half).clamp(-1.0, 1.0);
                if heard == self.voices {
                    break;
                }
            }
            if heard > 0 && best.is_none_or(|b| sum > b.1) {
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

fn flat(wells: &[LithoWell]) -> Flat {
    Flat::of(&wells.iter().map(|w| w.place).collect::<Vec<_>>())
}

/// The way an eye looks straight at the face a plan's line cuts, degrees clockwise from north. None
/// when it cuts along no line.
pub fn facing(wells: &[LithoWell], plan: &Plan) -> Result<Option<f64>, String> {
    if !matches!(plan.cut, Cut::Line { .. } | Cut::Sections(_)) {
        return Ok(None);
    }
    let (model, flat) = (Model::new(wells, plan)?, flat(wells));
    let ground = crate::blockplan::ground(plan, &flat, &model.ring()?, &model.at)?;
    Ok(crate::blockplan::facing(plan, &flat, &ground.kept))
}

/// The rocks between wells laid out as a block: whole, and cut as the plan says (its front cut out,
/// when that is nowhere).
pub fn lithology(wells: &[LithoWell], view: BlockView, plan: &Plan) -> Result<Block, String> {
    let plan = match plan.cut {
        Cut::Whole => Plan { cut: Cut::Front(view.heading), ..plan.clone() },
        Cut::Sections(_) => return Err("sections alone are shown in the 3D scene, not on a sheet".into()),
        _ => plan.clone(),
    };
    let model = Model::new(wells, &plan)?;
    let flat = flat(wells);
    let ring = model.ring()?;
    let ground = crate::blockplan::ground(&plan, &flat, &ring, &model.at)?;
    let (sin, cos) = view.heading.to_radians().sin_cos();
    let mut look = Look { sin, cos, metres: 1.0, rise: 0.0, right: 0.0, up: 0.0 };
    let turned: Vec<P2> = model.at.iter().map(|p| look.turn(*p)).collect();
    let ring: Vec<P2> = ring.iter().map(|p| look.turn(*p)).collect();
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

    let drawn = |g: &MultiPolygon<f64>| {
        use geo::MapCoords;
        g.map_coords(|c| look.turn((c.x, c.y)).into())
    };
    let all = drawn(&ground.all);
    let whole = faces(&model, &look, &all)?;
    let cut = faces(&model, &look, &drawn(&ground.kept))?;

    // The volumes, over a grid of places.
    let cell = (u1 - u0).max(v1 - v0) / CELLS;
    let (nu, nv) = (((u1 - u0) / cell).ceil() as usize, ((v1 - v0) / cell).ceil() as usize);
    let area = all.unsigned_area();
    let mut sums = vec![0.0f64; model.rocks.len()];
    let mut places = 0.0f64;
    for j in 0..nv {
        crate::control::check()?;
        for i in 0..nu {
            let p = (u0 + (i as f64 + 0.5) * cell, v0 + (j as f64 + 0.5) * cell);
            if !all.contains(&Point::new(p.0, p.1)) {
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
    let share = ground.share;
    let back = |l: &LineString<f64>| l.coords().map(|c| flat.back((c.x, c.y))).collect::<Vec<_>>();
    let ground = ground.all.iter().flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors())).map(back).collect();
    Ok(Block {
        whole,
        apart: cut,
        units: units.collect(),
        wells,
        ground,
        cut: if let Cut::Line { line, .. } = plan.cut { Some(line) } else { None },
        share,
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

/// A shape's rings, each with the ground on its left.
fn left_rings(shape: &Polygon<f64>) -> Vec<Vec<P2>> {
    let ring = |l: &LineString<f64>, inner: bool| {
        let mut r: Vec<P2> = l.coords().map(|c| (c.x, c.y)).collect();
        let round = r.iter().zip(r.iter().skip(1)).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f64>();
        if (round < 0.0) != inner {
            r.reverse();
        }
        r
    };
    std::iter::once(ring(shape.exterior(), false)).chain(shape.interiors().iter().map(|l| ring(l, true))).collect()
}

/// Places along a side of the drawing, a step apart.
fn along(look: &Look, a: P2, b: P2) -> Vec<P2> {
    let long = (b.0 - a.0).hypot(b.1 - a.1) / look.metres;
    let parts = (long / STEP).ceil().clamp(1.0, 2_000.0) as usize;
    (0..=parts).map(|i| i as f64 / parts as f64).map(|t| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)).collect()
}

/// A shape's ground as drawn.
fn lifted(model: &Model, look: &Look, rings: &[Vec<P2>]) -> MultiPolygon<f64> {
    let ground = |p: P2| look.at(p, model.ground(look.back(p)).unwrap_or(0.0));
    let mut lines = rings.iter().map(|ring| {
        let points: Vec<P2> = ring.iter().zip(ring.iter().skip(1)).flat_map(|(a, b)| along(look, *a, *b)).map(ground).collect();
        LineString::from(points)
    });
    let outer = lines.next().unwrap_or(LineString::new(vec![]));
    MultiPolygon::new(vec![Polygon::new(outer, lines.collect())])
}

/// All that ground between an eye and a side hides of what lies behind it, as drawn. None when
/// nothing does.
fn hidden(model: &Model, look: &Look, shapes: &MultiPolygon<f64>, (a, b): (P2, P2)) -> Option<MultiPolygon<f64>> {
    let near = shapes.iter().flat_map(|s| s.exterior().coords()).map(|c| c.y).fold(a.1.min(b.1), f64::min) - look.metres;
    let before = Polygon::new(LineString::from(vec![a, b, (b.0, near), (a.0, near)]), vec![]);
    let mut out: Vec<Polygon<f64>> = Vec::new();
    for shape in shapes.intersection(&before).iter().filter(|s| s.unsigned_area() > look.metres * look.metres * 0.01) {
        let rings = left_rings(shape);
        out.extend(lifted(model, look, &rings));
        for (a, b) in rings.iter().flat_map(|r| r.iter().zip(r.iter().skip(1))).filter(|(a, b)| b.0 - a.0 > look.metres * 0.1) {
            let ends = along(look, *a, *b).into_iter().map(|p| {
                let column = model.column(look.back(p));
                let top = column.first().map_or_else(|| model.ground(look.back(p)).unwrap_or(0.0), |r| r.1);
                (look.at(p, top), look.at(p, column.last().map_or(top, |r| r.2)))
            });
            let (tops, feet): (Vec<P2>, Vec<P2>) = ends.unzip();
            out.push(Polygon::new(LineString::from(tops.into_iter().chain(feet.into_iter().rev()).collect::<Vec<_>>()), vec![]));
        }
    }
    (!out.is_empty()).then(|| rustgis_data::overlay::union_all_owned(out))
}

/// The sides turned to the eye and the ground of a block with the outlines given. Ground is taken to
/// hide only sides behind it: it is near enough level for the ground farther off to stay in sight.
fn faces(model: &Model, look: &Look, shapes: &MultiPolygon<f64>) -> Result<BlockFaces, String> {
    let (mut out, mut shades) = (Vec::new(), Vec::new());
    for shape in shapes {
        let rings_here = left_rings(shape);
        for ring in &rings_here {
            for (a, b) in ring.iter().zip(ring.iter().skip(1)).filter(|(a, b)| b.0 - a.0 > look.metres * 0.1) {
                let places = along(look, *a, *b);
                let last = places.len().saturating_sub(1).max(1) as f64;
                // The ends are corners of several triangles: what lies a hair inside this side is drawn.
                let within = |i: usize| {
                    let t = (i as f64 / last).clamp(1e-3, 1.0 - 1e-3);
                    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
                };
                let columns: Vec<(P2, Vec<Run>)> =
                    places.iter().enumerate().map(|(i, p)| (*p, model.column(look.back(within(i))))).collect();
                crate::control::check()?;
                let shade = if b.1 > a.1 { 3 } else { 1 };
                let over = hidden(model, look, shapes, (*a, *b));
                for (rock, g) in side(look, &columns) {
                    let g = over.as_ref().map_or_else(|| g.clone(), |o| g.difference(o));
                    if !g.0.is_empty() {
                        shades.push((rings(&g), shade));
                        out.push((rock, g));
                    }
                }
            }
        }
        if let Some(ring) = rings_here.first() {
            out.extend(tops(model, look, ring, &lifted(model, look, &rings_here))?);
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
    /// The share of the ground between the wells that is near enough to one, 0 to 1.
    pub share: f64,
}

/// The outside of the rocks between wells, cut as the plan says; or the sections it asks for alone.
pub fn shell(wells: &[LithoWell], plan: &Plan) -> Result<Shell, String> {
    let model = Model::new(wells, plan)?;
    let flat = flat(wells);
    let ring = model.ring()?;
    let ground = crate::blockplan::ground(plan, &flat, &ring, &model.at)?;
    let round: f64 = ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| (b.0 - a.0).hypot(b.1 - a.1)).sum();
    let kept = &ground.kept;
    let name = |rock: usize| model.rocks.get(rock).cloned().unwrap_or_default();
    let mut out = Shell { sides: Vec::new(), faces: Vec::new(), share: ground.share };
    let mut hang = |columns: &[(P2, Vec<Run>)]| {
        stretches(columns, |rock, ends, a, b| {
            out.sides.push(ShellSide { rock: name(rock), ends: ends.map(|p| flat.back(p)), top: [a.0, b.0], bottom: [a.1, b.1] });
        });
    };
    let piece = round / ROUND;
    let between = |a: P2, b: P2, t: f64| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    let parts = |a: P2, b: P2| ((b.0 - a.0).hypot(b.1 - a.1) / piece).ceil().clamp(1.0, ROUND) as usize;
    let sections = match &plan.cut {
        Cut::Sections(lines) => {
            let lines =
                lines.iter().map(|l| Ok(LineString::from(crate::blockplan::places(&flat, l)?))).collect::<Result<Vec<_>, String>>()?;
            // A hair wider, so that a line along the block's own edge is within it.
            let wider = kept.iter().flat_map(left_rings).collect::<Vec<_>>();
            let wider = rustgis_data::overlay::offset_rings(&wider, round * 1e-4, round * 1e-5);
            let (outer, holes): (Vec<_>, Vec<_>) = wider
                .into_iter()
                .partition(|r| r.iter().zip(r.iter().cycle().skip(1)).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<f64>() > 0.0);
            let wider = joined(outer).difference(&joined(holes));
            let inside = wider.clip(&MultiLineString::new(lines), false);
            if inside.0.iter().all(|l| l.0.len() < 2) {
                return Err("the line doesn't cross the ground between the wells".into());
            }
            Some(inside)
        }
        _ => None,
    };
    let walls: Vec<&LineString<f64>> = match &sections {
        Some(lines) => lines.iter().collect(),
        None => kept.iter().flat_map(|s| std::iter::once(s.exterior()).chain(s.interiors())).collect(),
    };
    for line in walls {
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
    if sections.is_some() {
        return Ok(out);
    }
    // Where the logs beside a triangle end higher, its own side shows under them.
    let ends: Vec<Option<[P2; 3]>> = model.triangles.iter().map(|t| model.ends(*t)).collect();
    let whole = plan.cut == Cut::Whole && plan.reach.is_none();
    let cut_out = |p: P2| !whole && !kept.contains(&Point::new(p.0, p.1));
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
        // What is kept of a triangle, when that isn't all of it.
        let part = kept.intersection(&Polygon::new(LineString::from(vec![a, b, c]), vec![]));
        let share = part.unsigned_area() / (all.abs() / 2.0);
        if share < 1e-9 {
            continue;
        }
        let part = (share < 1.0 - 1e-9).then_some(part);
        let n = parts(a, b).max(parts(b, c)).max(parts(c, a)).min(200);
        let at = |s: f64, v: f64| between(between(a, b, s), c, v);
        let mut lay = |rock: usize, shape: Vec<P2>, under: bool| {
            let height = |p: P2| {
                let w = [twice(p, b, c) / all, twice(a, p, c) / all, twice(a, b, p) / all];
                ends.iter().zip(w).map(|(e, w)| if under { e.1 } else { e.0 } * w).sum::<f64>()
            };
            let mut face = |corners: [P2; 3]| {
                if twice(corners[0], corners[1], corners[2]).abs() > 1e-6 {
                    out.faces.push(ShellFace { rock: name(rock), corners: corners.map(|p| flat.back(p)), heights: corners.map(height) });
                }
            };
            match &part {
                None => {
                    let Some((first, rest)) = shape.split_first() else { return };
                    for w in rest.windows(2) {
                        face([*first, w[0], w[1]]);
                    }
                }
                Some(part) => {
                    for piece in part.intersection(&Polygon::new(LineString::from(shape), vec![])).iter() {
                        for t in piece.earcut_triangles() {
                            face(t.to_array().map(|c| (c.x, c.y)));
                        }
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
        let whole = shell(&wells, &Plan::default()).unwrap();
        let [a, _, c, _] = [0, 1, 2, 3].map(|i| flat.to(wells[i].place));
        let (w, h) = (c.0 - a.0, c.1 - a.1);
        let area = w * h;
        assert!((cover(&whole, 0.0) / area - 1.0).abs() < 1e-6 && (cover(&whole, -30.0) / area - 1.0).abs() < 1e-6);
        assert!((hung(&whole) / (2.0 * (w + h) * 30.0) - 1.0).abs() < 1e-3, "{}", hung(&whole));
        let cut = shell(&wells, &Plan { cut: Cut::Front(0.0), ..Plan::default() }).unwrap();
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
            let b = lithology(&square(&["A", "B", "C", "D"], group), view(), &Plan::default()).unwrap();
            let [clay, sand] = b.units.as_slice() else { panic!("{:?}", b.units) };
            assert!((sand.volume / sand.area - 10.0).abs() < 0.05 && (clay.volume / clay.area - 20.0).abs() < 0.05, "{:?}", b.units);
        }
    }

    #[test]
    fn a_bed_one_well_shows_thins_out_round_it() {
        let wells = square(&["A"], "");
        let m = Model::new(&wells, &Plan::default()).unwrap();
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
        let b = lithology(&square(&["A", "C"], ""), view(), &Plan::default()).unwrap();
        assert!(b.apart.shades.len() > b.whole.shades.len(), "the cut has sides of its own");
        for c in b.whole.faces.iter().chain(&b.apart.faces).flat_map(|f| &f.shape).flatten().flatten() {
            assert!((-0.1..=100.1).contains(&c.x) && (-0.1..=100.1).contains(&c.y), "{c:?}");
        }
        assert!(lithology(&square(&[], "")[..2], view(), &Plan::default()).is_err());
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
        let b = lithology(&wells, view(), &Plan::default()).unwrap();
        for f in b.whole.faces.iter().filter(|f| f.unit == "sand") {
            let x = f.shape.iter().flatten().flatten().fold((f64::MAX, f64::MIN), |(a, b), c| (a.min(c.x), b.max(c.x)));
            assert!(x.1 - x.0 > 1.0, "a line, not a side: {x:?}");
        }
    }

    #[test]
    fn nothing_is_said_below_the_logs() {
        let mut wells = square(&[], "");
        wells[0].beds[0].to = 12.0;
        let m = Model::new(&wells, &Plan::default()).unwrap();
        let bottom = |i: usize| m.column(m.at[i]).last().unwrap().2;
        assert!((bottom(0) + 12.0).abs() < 1e-6 && (bottom(1) + 30.0).abs() < 1e-6);
    }

    /// Sand in A alone: how far along the way to B, 0 to 1, it is found half way down.
    fn carried(plan: &Plan) -> f64 {
        let m = Model::new(&square(&["A"], ""), plan).unwrap();
        let (a, b) = (m.at[0], m.at[1]);
        let sand = |t: f64| m.column((a.0 + (b.0 - a.0) * t, a.1)).iter().any(|r| r.0 == 1 && r.1 > -15.0 && r.2 < -15.0);
        (0..100).map(|i| f64::from(i) / 100.0).take_while(|t| sand(*t)).last().unwrap_or(0.0)
    }

    #[test]
    fn the_method_says_how_far_a_bed_carries() {
        let of = |method| carried(&Plan { method, ..Plan::default() });
        let distance = of(Method::Distance);
        assert!((of(Method::Nearest) - 0.5).abs() < 0.02, "half way, and no further: {}", of(Method::Nearest));
        let (along, across) = (of(Method::Direction { azimuth: 90.0, stretch: 4.0 }), of(Method::Direction { azimuth: 0.0, stretch: 4.0 }));
        assert!(along > distance && distance > across, "{along} {distance} {across}");
    }

    #[test]
    fn the_nearest_well_that_logged_a_depth_speaks_for_it() {
        // A's log is short: below it the next nearest is heard.
        let mut wells = square(&["B"], "");
        wells[0].beds[0].to = 5.0;
        let m = Model::new(&wells, &Plan { method: Method::Nearest, ..Plan::default() }).unwrap();
        let (a, b) = (m.at[0], m.at[1]);
        let runs = m.column((a.0 + (b.0 - a.0) * 0.4, a.1));
        assert!(runs.iter().any(|r| r.0 == 1), "{runs:?}");
    }

    fn across(line: &[(f64, f64)]) -> Vec<Coord> {
        line.iter().map(|(x, y)| Coord::new(*x, *y)).collect()
    }

    #[test]
    fn a_block_is_cut_along_a_line() {
        let wells = square(&["A", "C"], "");
        let line = across(&[(100.02, 14.03), (100.08, 14.03)]);
        for smaller in [false, true] {
            let plan = Plan { cut: Cut::Line { line: line.clone(), smaller }, ..Plan::default() };
            let s = shell(&wells, &plan).unwrap();
            let kept = |y: f64| if smaller { y < 14.0301 } else { y > 14.0299 };
            assert!(s.faces.iter().flat_map(|f| f.corners).chain(s.sides.iter().flat_map(|q| q.ends)).all(|c| kept(c.y)));
            assert!(s.sides.iter().any(|q| q.ends.iter().all(|c| (c.y - 14.03).abs() < 1e-5)), "the cut has a side");
            let heading = facing(&wells, &plan).unwrap().unwrap();
            assert!((heading.abs() - if smaller { 180.0 } else { 0.0 }).abs() < 1e-3, "{heading}");
            let b = lithology(&wells, BlockView { heading, ..view() }, &plan).unwrap();
            assert!(b.cut.is_some() && !b.apart.faces.is_empty());
        }
    }

    #[test]
    fn sections_stand_alone() {
        let wells = square(&["A", "C"], "");
        let lines = vec![across(&[(99.9, 14.05), (100.2, 14.05)]), across(&[(100.05, 14.02), (100.05, 14.08)])];
        let plan = Plan { cut: Cut::Sections(lines), ..Plan::default() };
        let s = shell(&wells, &plan).unwrap();
        assert!(s.faces.is_empty());
        for q in &s.sides {
            let on = |c: &Coord| (c.y - 14.05).abs() < 1e-5 || (c.x - 100.05).abs() < 1e-5;
            assert!(q.ends.iter().all(|c| on(c) && (99.9999..100.1001).contains(&c.x)), "{q:?}");
        }
        assert!(lithology(&wells, view(), &plan).is_err());
        // Along the block's own edge, on it all the way.
        let edge = Plan { cut: Cut::Sections(vec![across(&[(100.0, 14.0), (100.1, 14.0), (100.1, 14.1)])]), ..Plan::default() };
        let of = |p: &Plan| {
            shell(&wells, p).unwrap().sides.iter().map(|q| (q.ends[0].x - q.ends[1].x).hypot(q.ends[0].y - q.ends[1].y)).sum::<f64>()
        };
        let rocks = of(&edge) / 0.2;
        assert!((1.0..=5.0).contains(&rocks), "{rocks}");
        let along = shell(&wells, &edge)
            .unwrap()
            .sides
            .iter()
            .flat_map(|q| q.ends)
            .fold((f64::MAX, f64::MIN), |(a, b), c| (a.min(c.x), b.max(c.y)));
        assert!((along.0 - 100.0).abs() < 1e-5 && (along.1 - 14.1).abs() < 1e-5, "{along:?}");
        let away = Plan { cut: Cut::Sections(vec![across(&[(101.0, 14.0), (101.0, 14.1)])]), ..Plan::default() };
        assert!(shell(&wells, &away).is_err());
    }

    #[test]
    fn ground_in_front_hides_the_sides_behind_it() {
        // A slot across the block, open to the east: its far side stands behind the near ground.
        let wells = square(&[], "");
        let slot = [(100.15, 14.04), (100.03, 14.04), (100.03, 14.045), (100.15, 14.045)];
        let plan = Plan { cut: Cut::Line { line: across(&slot), smaller: false }, ..Plan::default() };
        let view = BlockView { exaggeration: Some(100.0), ..view() };
        let b = lithology(&wells, view, &plan).unwrap();
        let seen: f64 = b
            .apart
            .shades
            .iter()
            .flat_map(|(g, _)| g)
            .map(|p| Polygon::new(LineString::from(p[0].iter().map(|c| (c.x, c.y)).collect::<Vec<_>>()), vec![]).unsigned_area())
            .sum();
        let front: f64 = b
            .whole
            .shades
            .iter()
            .flat_map(|(g, _)| g)
            .map(|p| Polygon::new(LineString::from(p[0].iter().map(|c| (c.x, c.y)).collect::<Vec<_>>()), vec![]).unsigned_area())
            .sum();
        assert!(seen > front * 1.005 && seen < front * 1.5, "only the top of the far side shows: {seen} {front}");
    }
}
