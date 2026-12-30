//! The order a tilted view draws extruded features in, far to near (ARutGIS).
//!
//! A feature's middle alone puts buildings in order, but not blocks stacked on or set against one
//! another, as a building modelled in pieces is: a wide roof's middle is farther than the wall it
//! covers. Where a feature starts above the ground, its order against each feature it meets on
//! screen comes from a plane between the two: what lies on the eye's side of it is drawn later.
//! Features on the ground stay ordered by their middles among themselves, as before.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use rustgis_map::Camera;

/// The most pairs looked at; past it, the rest keep the order of their middles.
const MAX_PAIRS: usize = 4_000_000;
/// How far (ground px) past a plane a corner may reach and still count as on its side, against
/// rounding.
const SLACK: f64 = 0.02;
/// How far (logical px) two outlines may overlap on screen and still not count as meeting: an order
/// for a sliver no one sees could go against one that matters.
const MEET_PX: f64 = 0.5;

/// A feature as the order sees it: ground px, as [`Camera::ground_px`].
pub struct Block<'a> {
    pub rings: &'a [Vec<(f64, f64)>],
    /// Where it starts and ends above the ground.
    pub base: f64,
    pub top: f64,
    /// How far down the view its middle is: smaller is farther.
    pub depth: f64,
}

/// A depth with a total order, for the heap: farthest first, then as given.
#[derive(PartialEq)]
struct Far(f64, usize);
impl Eq for Far {}
impl PartialOrd for Far {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Far {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0).then(self.1.cmp(&o.1))
    }
}

/// The indices of `blocks` in the order to draw them in a tilted `w`×`h` view of `cam`. `None`
/// once `stop` says so.
pub fn block_order(cam: &Camera, w: f64, h: f64, blocks: &[Block], stop: &dyn Fn() -> bool) -> Option<Vec<usize>> {
    let mut by_depth: Vec<usize> = (0..blocks.len()).collect();
    let depth = |i: usize| blocks.get(i).map_or(0.0, |b| b.depth);
    by_depth.sort_by(|a, b| depth(*a).total_cmp(&depth(*b)));
    if blocks.iter().all(|b| b.base <= 0.0) {
        return Some(by_depth);
    }
    let eye = cam.eye(h);
    // Each one's outline on screen; one that reaches behind the eye may meet any other.
    let outlines: Vec<Option<Vec<(f64, f64)>>> = blocks
        .iter()
        .map(|b| {
            let corners = b.rings.iter().flatten().flat_map(|&(u, v)| [b.base, b.top].map(|up| cam.project_raised(u, v, up, w, h)));
            corners.collect::<Option<Vec<_>>>().map(hull)
        })
        .collect();
    let boxes = outlines.iter().map(|o| match o {
        Some(o) => o.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |e, p| {
            [e[0].min(p.0), e[1].min(p.1), e[2].max(p.0), e[3].max(p.1)]
        }),
        None => [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY],
    });
    let mut across: Vec<(usize, &Block, [f64; 4])> = blocks.iter().zip(boxes).enumerate().map(|(i, (b, e))| (i, b, e)).collect();
    across.sort_by(|a, b| a.2[0].total_cmp(&b.2[0]));
    // Which are drawn after each, and how many each still waits for.
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
    let mut waits = vec![0usize; blocks.len()];
    // Two on the ground keep the order of their middles, so one there looks only at the raised: a
    // raised feature among many on the ground doesn't make every pair of them count.
    let raised: Vec<usize> = across.iter().enumerate().filter(|(_, (_, b, _))| b.base > 0.0).map(|(n, _)| n).collect();
    let mut pairs = 0usize;
    'all: for (n, (i, a, ea)) in across.iter().enumerate() {
        if n % 64 == 0 && stop() {
            return None;
        }
        let later = if a.base > 0.0 { 0..0 } else { raised.partition_point(|r| *r <= n)..raised.len() };
        let all = if a.base > 0.0 { n + 1..across.len() } else { 0..0 };
        let others = all.chain(raised.get(later).into_iter().flatten().copied());
        for (j, b, eb) in others.filter_map(|m| across.get(m)) {
            if eb[0] >= ea[2] {
                break;
            }
            pairs += 1;
            if pairs > MAX_PAIRS {
                break 'all;
            }
            if pairs.is_multiple_of(4096) && stop() {
                return None;
            }
            if eb[1] >= ea[3] || eb[3] <= ea[1] {
                continue;
            }
            if let (Some(Some(p)), Some(Some(q))) = (outlines.get(*i), outlines.get(*j))
                && (apart(p, q) || apart(q, p))
            {
                continue;
            }
            let (first, then) = match nearer(a, b, eye) {
                Some(true) => (*j, *i),
                Some(false) => (*i, *j),
                None => continue,
            };
            if let (Some(list), Some(wait)) = (after.get_mut(first), waits.get_mut(then)) {
                list.push(then);
                *wait += 1;
            }
        }
    }
    // The farthest of those that wait for nothing; in a ring of features each in front of the
    // next, the farthest left.
    let mut ready: BinaryHeap<Reverse<Far>> =
        (0..blocks.len()).filter(|i| waits.get(*i) == Some(&0)).map(|i| Reverse(Far(depth(i), i))).collect();
    let mut drawn = vec![false; blocks.len()];
    let mut left = by_depth.into_iter();
    let mut out = Vec::with_capacity(blocks.len());
    while out.len() < blocks.len() {
        let next = match ready.pop() {
            Some(Reverse(Far(_, i))) => i,
            None => match left.find(|i| drawn.get(*i) == Some(&false)) {
                Some(i) => i,
                None => break,
            },
        };
        match drawn.get_mut(next) {
            Some(d) if !*d => *d = true,
            _ => continue,
        }
        out.push(next);
        for t in after.get(next).into_iter().flatten() {
            if let Some(wait) = waits.get_mut(*t) {
                *wait = wait.saturating_sub(1);
                if *wait == 0 && drawn.get(*t) == Some(&false) {
                    ready.push(Reverse(Far(depth(*t), *t)));
                }
            }
        }
    }
    Some(out)
}

/// The convex outline of `points`, anticlockwise (Andrew's monotone chain, 1979).
fn hull(mut points: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    points.retain(|p| p.0.is_finite() && p.1.is_finite());
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(points.len());
    let mut half = |points: &mut dyn Iterator<Item = &(f64, f64)>| {
        let from = out.len();
        for &p in points {
            while let [.., a, b] = out.get(from..).unwrap_or_default() {
                if (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
    };
    half(&mut points.iter());
    half(&mut points.iter().rev());
    out
}

/// Whether a side of the outline `a` has all of `b` beyond it, or no more than [`MEET_PX`] within.
fn apart(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    a.iter().zip(a.iter().cycle().skip(1)).any(|(p, q)| {
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let len = dx.hypot(dy);
        len > 0.0 && b.iter().all(|c| (dx * (c.1 - p.1) - dy * (c.0 - p.0)) / len <= MEET_PX)
    })
}

/// Whether `a` stands nearer than `b` to `eye` (across, down the view, up), by the level and upright
/// planes that have one on each side: the one with the eye can't be hidden by the other. `None` when
/// there is no such plane, or when each has the eye by one of them, so neither hides the other.
fn nearer(a: &Block, b: &Block, eye: (f64, f64, f64)) -> Option<bool> {
    let (mut near, mut far) = (false, false);
    let mut with_a = |yes: bool| if yes { near = true } else { far = true };
    if b.top <= a.base + SLACK {
        with_a(eye.2 > a.base);
    }
    if a.top <= b.base + SLACK {
        with_a(eye.2 <= b.base);
    }
    beyond_walls(a, b, eye, |beyond| with_a(!beyond));
    beyond_walls(b, a, eye, with_a);
    (near != far).then_some(near)
}

/// Says, for each wall of `a` that has all of `a` behind it and all of `b` before it, whether the eye
/// is on `b`'s side.
fn beyond_walls(a: &Block, b: &Block, eye: (f64, f64, f64), mut say: impl FnMut(bool)) {
    for r in a.rings {
        let edges = || r.iter().zip(r.iter().cycle().skip(1));
        let area: f64 = edges().map(|(p, q)| p.0 * q.1 - q.0 * p.1).sum();
        for (p, q) in edges() {
            let (du, dv) = (q.0 - p.0, q.1 - p.1);
            let len = du.hypot(dv) * area.signum();
            if len == 0.0 || !len.is_finite() {
                continue;
            }
            // Outward of the wall.
            let side = |u: f64, v: f64| ((u - p.0) * dv - (v - p.1) * du) / len;
            if b.rings.iter().flatten().all(|c| side(c.0, c.1) >= -SLACK) && a.rings.iter().flatten().all(|c| side(c.0, c.1) <= SLACK) {
                say(side(eye.0, eye.1) > 0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgis_geom::Coord;

    fn square(u0: f64, u1: f64, v0: f64, v1: f64) -> Vec<Vec<(f64, f64)>> {
        vec![vec![(u0, v0), (u1, v0), (u1, v1), (u0, v1)]]
    }

    fn order(shapes: &[(Vec<Vec<(f64, f64)>>, f64, f64)]) -> Vec<usize> {
        let mut cam = Camera::new(Coord::new(0.0, 0.0), 1.0);
        cam.pitch = 55.0;
        let middle = |r: &[Vec<(f64, f64)>]| r[0].iter().map(|p| p.1).sum::<f64>() / r[0].len() as f64;
        let blocks: Vec<Block> = shapes.iter().map(|(r, base, top)| Block { rings: r, base: *base, top: *top, depth: middle(r) }).collect();
        block_order(&cam, 800.0, 600.0, &blocks, &|| false).unwrap()
    }

    #[test]
    fn blocks_on_the_ground_keep_the_order_of_their_middles() {
        assert_eq!(order(&[(square(0.0, 10.0, 40.0, 50.0), 0.0, 9.0), (square(0.0, 10.0, 0.0, 10.0), 0.0, 9.0)]), [1, 0]);
    }

    #[test]
    fn a_roof_is_drawn_over_the_wall_it_covers_and_a_window_over_its_wall() {
        // The roof's middle is farther than the wall's; the window's is the nearest, but it is up.
        let wall = (square(-50.0, 50.0, 0.0, 60.0), 0.0, 40.0);
        let roof = (square(-50.0, 50.0, -40.0, 60.0), 40.0, 44.0);
        let window = (square(-5.0, 5.0, 60.0, 61.0), 10.0, 20.0);
        let back = (square(-5.0, 5.0, -1.0, 0.0), 10.0, 20.0);
        assert_eq!(order(&[roof, window, wall, back]), [3, 2, 0, 1]);
    }

    #[test]
    fn a_ring_of_blocks_that_only_touch_on_screen_waits_for_none() {
        // Side by side across the view: neither hides the other, so their middles order them.
        let left = (square(-60.0, 0.0, 0.0, 10.0), 5.0, 20.0);
        let right = (square(0.0, 60.0, -30.0, 40.0), 0.0, 20.0);
        assert_eq!(order(&[left.clone(), right.clone()]), [0, 1]);
        assert_eq!(order(&[right, left]).len(), 2);
        assert!(apart(&hull(vec![(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)]), &hull(vec![(8.8, 0.0), (20.0, 0.0), (20.0, 9.0)])));
        assert!(!apart(&hull(vec![(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)]), &[(4.0, 4.0), (6.0, 4.0), (5.0, 6.0)]));
    }

    #[test]
    fn one_raised_block_among_many_on_the_ground_is_ordered_without_looking_at_every_pair() {
        // 4,000 on the ground, all over one another across the screen: 8 million pairs, past the limit.
        let wall = (square(-50.0, 50.0, 0.0, 60.0), 0.0, 40.0);
        let mut shapes = vec![(square(-50.0, 50.0, -40.0, 60.0), 40.0, 44.0)];
        shapes.resize(4001, wall);
        let blocks: Vec<Block> = shapes
            .iter()
            .map(|(r, base, top)| Block { rings: r, base: *base, top: *top, depth: if *base > 0.0 { 10.0 } else { 30.0 } })
            .collect();
        let mut cam = Camera::new(Coord::new(0.0, 0.0), 1.0);
        cam.pitch = 55.0;
        // `stop` is asked once every 4,096 pairs, and once every 64 blocks.
        let asked = std::cell::Cell::new(0);
        let got = block_order(&cam, 800.0, 600.0, &blocks, &|| {
            asked.set(asked.get() + 1);
            false
        });
        assert_eq!(got.unwrap().last(), Some(&0), "the roof is drawn over every wall");
        assert!(asked.get() < 100, "asked {} times", asked.get());
    }

    #[test]
    fn blocks_that_share_space_are_all_still_drawn() {
        let mut got = order(&[
            (square(0.0, 10.0, 0.0, 10.0), 0.0, 9.0),
            (square(5.0, 15.0, 5.0, 15.0), 3.0, 12.0),
            (square(f64::NAN, 15.0, 5.0, 15.0), 3.0, 12.0),
        ]);
        got.sort_unstable();
        assert_eq!(got, [0, 1, 2]);
    }
}
