//! Extruded features in the light of an hour (ARutGIS; the map's Illumination,
//! `ViewEffects::sun_time`), in a tilted view: the ground takes the hour's colour, each building
//! casts its shadow where the sun stands for the map's place and time, on the ground and on the
//! buildings behind it, and after dark some of its windows are lit.
//!
//! What the sun does to the buildings ([`Lit`]) is worked out once for a set of shapes, in the
//! map's own coordinates: it doesn't change as the view moves or turns. The settled frame
//! ([`draw`]) and the moving view's mesh both stand the shapes up through [`stand_up`], so they
//! show the same picture. With no hour set nothing here runs.
//!
//! What is approximate: a shadow's edge on a wall is drawn in pieces at most [`PIECE_M`] long
//! (longer on a wall past [`MAX_PIECES`] of them), read off a grid of heights; a roof is shaded as a whole; the lit windows
//! are made up, not data.

use rustgis_geom::Coord;
use rustgis_map::camera::FAR;
use rustgis_map::{Camera, Map, Rgba};
use tiny_skia::{FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, PixmapPaint, Point, SpreadMode, Stroke, Transform};

use crate::effects::{clip_near, clip_segment};
use crate::{ExtrudedShape, View, paint};

/// The longest piece of a wall whose shadow's edge is one straight line (metres).
const PIECE_M: f64 = 6.0;
/// The most pieces a wall is cut into.
const MAX_PIECES: usize = 64;
/// The most cells a side of the grid of heights shadows are read off, and the smallest cell (metres).
const GRID: usize = 1500;
const CELL_M: f64 = 3.0;
/// The cells a side of a block looked at as one when nothing in it is high enough to matter, and how
/// many steps of [`STEP`] cells stay within the blocks round it.
const BLOCK: usize = 8;
const STEP: f64 = 0.8;
const SKIP: u32 = 9;
/// The lowest sun a shadow's length is taken from (degrees): lower, shadows would have no end.
const LOWEST: f64 = 4.0;
/// A storey's height and a window's bay (metres).
const FLOOR_M: f64 = 3.4;
const BAY_M: f64 = 4.0;
/// The most windows across or up one piece of wall.
const MAX_WINDOWS: f64 = 200.0;
/// How dark a shadow lies on the ground.
const SHADOW: f32 = 0.42;

/// The sun over a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sun {
    /// Toward it over the ground, east and north, one long.
    pub toward: (f64, f64),
    /// Degrees above the horizon.
    pub elevation: f64,
}

impl Sun {
    /// The sun of a map's hour over the middle of its view; `None` with no hour set, or where the
    /// Earth's sun doesn't light it (another body, a drawing in its own metres).
    pub fn of(map: &Map) -> Option<Sun> {
        let t = map.view.effects.sun_time.filter(|t| t.is_finite())?;
        if !map.body().is_earth() || map.projection == rustgis_map::Projection::Engineering {
            return None;
        }
        Some(Sun::at(map.center_lonlat(), t))
    }

    /// The sun over `c` (longitude and latitude) at `t` (seconds since 1970, UTC), good to about
    /// half a degree: its declination and the equation of time from the day of the year.
    pub fn at(c: Coord, t: f64) -> Sun {
        let t = t.clamp(-1e12, 1e12);
        let day = crate::post::day_of_year(t / 86_400.0);
        // Spencer's series (radians, minutes).
        let g = std::f64::consts::TAU * day / 365.25;
        let decl = 0.006918 - 0.399912 * g.cos() + 0.070257 * g.sin() - 0.006758 * (2.0 * g).cos() + 0.000907 * (2.0 * g).sin()
            - 0.002697 * (3.0 * g).cos()
            + 0.00148 * (3.0 * g).sin();
        let eq = 229.18 * (0.000075 + 0.001868 * g.cos() - 0.032077 * g.sin() - 0.014615 * (2.0 * g).cos() - 0.040849 * (2.0 * g).sin());
        let hour = ((t / 3600.0).rem_euclid(24.0) - 12.0 + eq / 60.0) * 15.0 + c.x;
        let (hour, lat) = (hour.to_radians(), c.y.to_radians());
        let up = (lat.sin() * decl.sin() + lat.cos() * decl.cos() * hour.cos()).clamp(-1.0, 1.0);
        let east = -decl.cos() * hour.sin();
        let north = decl.sin() * lat.cos() - decl.cos() * hour.cos() * lat.sin();
        let l = east.hypot(north);
        let toward = if l > 1e-9 { (east / l, north / l) } else { (0.0, 1.0) };
        Sun { toward, elevation: up.asin().to_degrees() }
    }

    /// How strong its own light is, 0 (down) to 1.
    fn direct(&self) -> f64 {
        smooth(self.elevation / 10.0)
    }

    /// How far into the night it is, 0 to 1: windows are lit by it.
    fn night(&self) -> f64 {
        smooth((4.0 - self.elevation) / 10.0)
    }

    /// How far a shadow reaches for each unit of height; 0 with the sun down.
    pub(crate) fn reach(&self) -> f64 {
        if self.elevation <= 0.0 { 0.0 } else { 1.0 / self.elevation.max(LOWEST).to_radians().tan() }
    }

    /// The hour's light, as what each of red, green and blue is multiplied by.
    fn tint(&self) -> [f64; 3] {
        const HOURS: [(f64, [f64; 3]); 5] = [
            (-9.0, [0.15, 0.18, 0.30]),
            (-4.0, [0.38, 0.36, 0.52]),
            (1.0, [0.86, 0.68, 0.62]),
            (7.0, [1.0, 0.88, 0.74]),
            (20.0, [1.0, 1.0, 1.0]),
        ];
        let (mut below, mut above) = (HOURS[0], HOURS[4]);
        for h in HOURS {
            if h.0 <= self.elevation && h.0 >= below.0 {
                below = h;
            }
            if h.0 >= self.elevation && h.0 <= above.0 {
                above = h;
            }
        }
        let k = if above.0 > below.0 { ((self.elevation - below.0) / (above.0 - below.0)).clamp(0.0, 1.0) } else { 0.0 };
        std::array::from_fn(|i| {
            let (a, b) = (below.1.get(i).copied().unwrap_or(1.0), above.1.get(i).copied().unwrap_or(1.0));
            a + (b - a) * k
        })
    }

    /// A colour in the hour's light.
    pub(crate) fn tinted(&self, c: Rgba) -> Rgba {
        let [r, g, b] = self.tint();
        let m = |v: u8, k: f64| (f64::from(v) * k).round().clamp(0.0, 255.0) as u8;
        Rgba::new(m(c.r(), r), m(c.g(), g), m(c.b(), b), c.a())
    }

    /// A picture of the ground in the hour's light.
    pub(crate) fn light_ground(&self, pm: &mut Pixmap) {
        let table = self.tint().map(|k| -> [u8; 256] { std::array::from_fn(|v| (v as f64 * k).round().clamp(0.0, 255.0) as u8) });
        let [r, g, b] = &table;
        let at = |t: &[u8; 256], v: u8| t.get(usize::from(v)).copied().unwrap_or(v);
        for px in pm.pixels_mut() {
            if let Some(p) = tiny_skia::PremultipliedColorU8::from_rgba(at(r, px.red()), at(g, px.green()), at(b, px.blue()), px.alpha()) {
                *px = p;
            }
        }
    }
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A number from 0 to 1 that is always the same for `x`.
fn chance(x: u64) -> f64 {
    let mut x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// A wall in the sun's light, in the map's coordinates.
struct Wall {
    a: Coord,
    b: Coord,
    /// Outward, east and north.
    out: (f64, f64),
    /// How squarely the sun's light falls on it, 0 to 1.
    light: f64,
    /// How high it is in shadow (the height of what stands, map units) at both ends of each of the
    /// equal pieces it is cut into; none where no light falls on it.
    shade: Vec<(f64, f64)>,
    /// Metres along it.
    metres: f64,
    /// Names its windows.
    seed: u64,
}

/// What the sun does to a set of shapes: worked out once, whatever the view.
pub struct Lit {
    pub sun: Sun,
    /// Each shape's walls, and how much of its roof is in the sun.
    shapes: Vec<(Vec<Wall>, f64)>,
}

/// The heights of the shapes that cast shadows, on a grid.
struct Heights {
    min: Coord,
    cell: f64,
    w: usize,
    h: usize,
    top: Vec<f32>,
    /// The highest in each block of [`BLOCK`] cells a side and in the eight round it.
    blocks: Vec<f32>,
    tallest: f64,
}

impl Heights {
    fn of(shapes: &[ExtrudedShape], stop: &dyn Fn() -> bool) -> Option<Heights> {
        let mut e = rustgis_geom::Extent::EMPTY;
        let mut unit: f64 = f64::INFINITY;
        for s in shapes.iter().filter(|s| s.shadows) {
            s.rings.iter().flatten().filter(|c| c.is_finite()).for_each(|c| e.expand(*c));
            if s.metres > 0.0 && s.height > 0.0 {
                unit = unit.min(s.height / s.metres);
            }
        }
        let unit = if unit.is_finite() { unit } else { 1.0 };
        let cell = (CELL_M * unit).max((e.max_x - e.min_x).max(e.max_y - e.min_y) / GRID as f64);
        if e.is_empty() || !cell.is_finite() || cell <= 0.0 {
            return Some(Heights { min: Coord::new(0.0, 0.0), cell: 1.0, w: 0, h: 0, top: Vec::new(), blocks: Vec::new(), tallest: 0.0 });
        }
        let side = |d: f64| ((d / cell).ceil() as usize + 1).min(GRID + 2);
        let (w, h) = (side(e.max_x - e.min_x), side(e.max_y - e.min_y));
        let mut g = Heights { min: Coord::new(e.min_x, e.min_y), cell, w, h, top: vec![0.0; w * h], blocks: Vec::new(), tallest: 0.0 };
        let mut cuts: Vec<f64> = Vec::new();
        for (i, s) in shapes.iter().enumerate().filter(|(_, s)| s.shadows) {
            if i % 512 == 0 && stop() {
                return None;
            }
            let top = s.base_height + s.height;
            if !top.is_finite() || top <= 0.0 {
                continue;
            }
            g.tallest = g.tallest.max(top);
            let mut e = rustgis_geom::Extent::EMPTY;
            s.rings.iter().flatten().filter(|c| c.is_finite()).for_each(|c| e.expand(*c));
            if e.is_empty() {
                continue;
            }
            let row = |y: f64| ((y - g.min.y) / cell).floor().clamp(0.0, (h - 1) as f64) as usize;
            for y in row(e.min_y)..=row(e.max_y) {
                // The row's middle, kept inside a footprint thinner than a cell.
                let at =
                    (g.min.y + (y as f64 + 0.5) * cell).min(e.max_y - (e.max_y - e.min_y) * 0.01).max(e.min_y + (e.max_y - e.min_y) * 0.01);
                cuts.clear();
                for r in s.rings.iter().chain(&s.holes) {
                    for (k, a) in r.iter().enumerate() {
                        let Some(b) = r.get((k + 1) % r.len()) else { continue };
                        if (a.y <= at) != (b.y <= at) {
                            cuts.push(a.x + (at - a.y) / (b.y - a.y) * (b.x - a.x));
                        }
                    }
                }
                cuts.sort_by(f64::total_cmp);
                for pair in cuts.as_chunks::<2>().0 {
                    let col = |x: f64| ((x - g.min.x) / cell).clamp(0.0, (w - 1) as f64);
                    let (from, to) = (col(pair[0]).floor() as usize, col(pair[1]).floor() as usize);
                    if let Some(cells) = g.top.get_mut(y * w + from..=y * w + to) {
                        cells.iter_mut().for_each(|c| *c = c.max(top as f32));
                    }
                }
            }
        }
        g.blocks = g.highest_round();
        Some(g)
    }

    /// The highest of each block and the eight round it.
    fn highest_round(&self) -> Vec<f32> {
        let (bw, bh) = (self.w.div_ceil(BLOCK), self.h.div_ceil(BLOCK));
        let mut out = vec![0.0f32; bw * bh];
        for (y, row) in self.top.chunks(self.w.max(1)).enumerate() {
            for (x, cells) in row.chunks(BLOCK).enumerate() {
                let high = cells.iter().copied().fold(0.0, f32::max);
                let (by, bx) = (y / BLOCK, x);
                for ny in by.saturating_sub(1)..=(by + 1).min(bh - 1) {
                    for nx in bx.saturating_sub(1)..=(bx + 1).min(bw - 1) {
                        if let Some(c) = out.get_mut(ny * bw + nx) {
                            *c = c.max(high);
                        }
                    }
                }
            }
        }
        out
    }

    /// The highest within a block's length of `p`; the tallest of all off the grid.
    fn round(&self, p: Coord) -> f64 {
        let (x, y) = ((p.x - self.min.x) / self.cell, (p.y - self.min.y) / self.cell);
        if x < 0.0 || y < 0.0 || x >= self.w as f64 || y >= self.h as f64 {
            return self.tallest;
        }
        let at = y as usize / BLOCK * self.w.div_ceil(BLOCK) + x as usize / BLOCK;
        self.blocks.get(at).copied().map_or(self.tallest, f64::from)
    }

    fn at(&self, p: Coord) -> f64 {
        let (x, y) = ((p.x - self.min.x) / self.cell, (p.y - self.min.y) / self.cell);
        if x < 0.0 || y < 0.0 || x >= self.w as f64 || y >= self.h as f64 {
            return 0.0;
        }
        self.top.get(y as usize * self.w + x as usize).copied().map_or(0.0, f64::from)
    }

    /// How high the shadow lies at `p`: what stands toward the sun, less what the light drops on
    /// the way. Looked for from `from` cells away, past the walls `p` is on itself.
    fn shadow(&self, sun: &Sun, p: Coord, from: f64) -> f64 {
        let reach = sun.reach();
        if reach <= 0.0 || self.tallest <= 0.0 || !p.is_finite() {
            return 0.0;
        }
        let mut high = 0.0f64;
        // Past the grid nothing stands.
        let end = (self.w + self.h) as f64 * self.cell;
        let mut k = 0u32;
        loop {
            let d = (from + f64::from(k) * STEP) * self.cell;
            // Nothing stands higher than the tallest: past where its light passes over what is
            // found already, nothing shades it more.
            if d >= end || self.tallest - d / reach <= high {
                break;
            }
            let q = Coord::new(p.x + sun.toward.0 * d, p.y + sun.toward.1 * d);
            // Nor do the next steps, when all that stands near is too low for it.
            if self.round(q) - d / reach <= high {
                k += SKIP;
                continue;
            }
            high = high.max(self.at(q) - d / reach);
            k += 1;
        }
        high
    }
}

impl Lit {
    /// What `sun` does to `shapes`; `None` once `stop` says so (looked at every 512 shapes).
    pub fn of(shapes: &[ExtrudedShape], sun: Sun, stop: &dyn Fn() -> bool) -> Option<Lit> {
        let direct = sun.direct();
        let heights = if direct > 0.0 { Some(Heights::of(shapes, stop)?) } else { None };
        let shadow = |p: Coord, from: f64| heights.as_ref().map_or(0.0, |h| h.shadow(&sun, p, from));
        let level = sun.elevation.max(0.0).to_radians().cos();
        let mut out = Vec::with_capacity(shapes.len());
        for (i, s) in shapes.iter().enumerate() {
            if i % 512 == 0 && stop() {
                return None;
            }
            let top = s.base_height + s.height;
            let per_unit = if s.height > 0.0 && s.metres > 0.0 { s.metres / s.height } else { 1.0 };
            // The same whatever the view it was read for: from where the feature is.
            let own = (s.center.x * 16.0).round().to_bits() ^ (s.center.y * 16.0).round().to_bits().rotate_left(23);
            let mut walls = Vec::new();
            for (r, hole) in s.rings.iter().map(|r| (r, false)).chain(s.holes.iter().map(|r| (r, true))) {
                let area: f64 = r.iter().enumerate().filter_map(|(k, a)| r.get((k + 1) % r.len()).map(|b| a.x * b.y - b.x * a.y)).sum();
                for (k, a) in r.iter().enumerate() {
                    let Some(b) = r.get((k + 1) % r.len()) else { continue };
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let len = dx.hypot(dy);
                    if !(len.is_finite() && len > 0.0) {
                        continue;
                    }
                    let out = if (area > 0.0) != hole { (dy / len, -dx / len) } else { (-dy / len, dx / len) };
                    let light = if s.lighting { (out.0 * sun.toward.0 + out.1 * sun.toward.1).max(0.0) * level * direct } else { 0.0 };
                    let metres = len * per_unit;
                    let n = ((metres / PIECE_M).ceil() as usize).clamp(1, MAX_PIECES);
                    // Read a little in from the wall's ends, off the corner's neighbours.
                    let read = |t: f64| {
                        let t = (t / n as f64).clamp(0.04, 0.96);
                        shadow(Coord::new(a.x + dx * t, a.y + dy * t), 1.5)
                    };
                    let mut shade = Vec::new();
                    if light > 0.0 {
                        let mut last = read(0.0);
                        for t in 0..n {
                            let next = read(t as f64 + 1.0);
                            // A jump is the side of what casts it, upright: the piece's middle says
                            // which side of it the piece is on.
                            let jump = (next - last).abs() * n as f64 > len * 2.0;
                            let mid = if jump { read(t as f64 + 0.5) } else { 0.0 };
                            shade.push(if jump { (mid, mid) } else { (last, next) });
                            last = next;
                        }
                    }
                    let seed = own ^ ((k as u64) << 40) ^ u64::from(hole);
                    walls.push(Wall { a: *a, b: *b, out, light, shade, metres, seed });
                }
            }
            // The roof: how much of it, read at its middle and between that and its corners.
            let mut points = vec![s.center];
            if let Some(r) = s.rings.first() {
                let step = (r.len() / 8).max(1);
                points.extend(r.iter().step_by(step).map(|c| Coord::new((c.x + s.center.x) / 2.0, (c.y + s.center.y) / 2.0)));
            }
            let sunny = if direct > 0.0 {
                points.iter().filter(|p| shadow(**p, 0.0) <= top * 1.001).count() as f64 / points.len().max(1) as f64
            } else {
                1.0
            };
            out.push((walls, sunny));
        }
        Some(Lit { sun, shapes: out })
    }
}

/// A corner of what [`stand_up`] draws: its ground point and height (ground px) and colour.
#[derive(Clone, Copy)]
pub struct Corner {
    pub ground: (f64, f64),
    pub up: f64,
    pub color: Rgba,
}

/// What [`stand_up`] draws, in order: far first.
pub enum Face {
    /// Part of a wall, or a lit window on it: foot a, foot b, top b, top a.
    Wall([Corner; 4]),
    Window([Corner; 4]),
    /// The roof of the shape of this index, `up` ground px over the ground.
    Roof {
        shape: usize,
        up: f64,
        color: Rgba,
        stroke: Rgba,
    },
}

/// Stands `shapes` up in the sun's light for a tilted `h` px tall view of `cam`, far ones first, each
/// one's walls facing the eye and then its roof, fading into `fog` with distance. Windows
/// smaller than `window` (logical px) on screen are drawn as fewer, larger ones. Walls the view would
/// show once turned by `turn` degrees come too, for a mesh kept while it turns. `None` once says so (looked at every 512 shapes).
pub fn stand_up(
    shapes: &[ExtrudedShape],
    lit: &Lit,
    cam: &Camera,
    h: f64,
    fog: Rgba,
    window: f64,
    turn: f64,
    stop: &dyn Fn() -> bool,
    mut face: impl FnMut(Face),
) -> Option<()> {
    let sun = &lit.sun;
    let (direct, night) = (sun.direct(), sun.night());
    let res = cam.res.max(1e-9);
    let mut order: Vec<(f64, f64, usize)> = Vec::new();
    for (i, s) in shapes.iter().enumerate() {
        if i % 512 == 0 && stop() {
            return None;
        }
        if s.rings.iter().flatten().any(|c| cam.depth_scale(*c, h).is_some_and(|k| k * FAR >= 1.0)) {
            order.push((cam.ground_px(s.center).1, cam.depth_scale(s.center, h).map_or(1.0, |k| 1.0 / k.max(1e-9)), i));
        }
    }
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (eu, ev, _) = cam.eye(h);
    let hidden = -turn.to_radians().sin();
    let lean = cam.pitch.to_radians().sin().max(0.2);
    for (n, &(_, depth, i)) in order.iter().enumerate() {
        if n % 512 == 0 && stop() {
            return None;
        }
        let (Some(s), Some((lit_walls, sunny))) = (shapes.get(i), lit.shapes.get(i)) else { continue };
        let t = smooth((depth - FAR * 0.5) / (FAR * 0.5));
        let fill = s.fill;
        let colour = |k: f64| sun.tinted(fill.shade(k)).lerp(fog, t).with_alpha(fill.a());
        let foot = crate::base_within(s.base_height / res, 1e7);
        let up = (s.height / res).clamp(0.0, 1e7 - foot);
        let roof = foot + up;
        let v_max = cam.near_v(roof, h);
        let mut walls: Vec<(f64, &Wall, (f64, f64), (f64, f64), f64)> = Vec::new();
        for p in lit_walls {
            let (a, b) = (cam.ground_px(p.a), cam.ground_px(p.b));
            let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            // Outward on the view's ground: the wall's own direction turned as the map is.
            let o = cam.ground_px(Coord::new(cam.center.x + p.out.0 * res, cam.center.y + p.out.1 * res));
            let to_eye = (eu - mid.0, ev - mid.1);
            let facing = (o.0 * to_eye.0 + o.1 * to_eye.1) / to_eye.0.hypot(to_eye.1).max(1e-9);
            if s.face_culling && facing <= hidden {
                continue;
            }
            walls.push((mid.1, p, a, b, facing.abs()));
        }
        walls.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, p, a0, b0, facing) in walls {
            // Lighter toward the top, where more of the sky is seen.
            let at = |g: (f64, f64), z: f64, k: f64| {
                let height = if up > 0.0 { ((z - foot) / up).clamp(0.0, 1.0) } else { 1.0 };
                Corner { ground: g, up: z, color: colour(k * (0.80 + 0.20 * height)) }
            };
            let dark = 0.50;
            // Never as light as the roof, or their edge would be lost.
            let bright = dark + 0.36 * p.light;
            let mut piece = |a: (f64, f64), b: (f64, f64), shade: (f64, f64)| {
                let Some((a, b)) = clip_segment(a, b, v_max) else { return };
                let (sa, sb) = ((shade.0 / res).clamp(foot, roof), (shade.1 / res).clamp(foot, roof));
                if sa > foot || sb > foot {
                    face(Face::Wall([at(a, foot, dark), at(b, foot, dark), at(b, sb, dark), at(a, sa, dark)]));
                }
                if sa < roof || sb < roof {
                    face(Face::Wall([at(a, sa, bright), at(b, sb, bright), at(b, roof, bright), at(a, roof, bright)]));
                }
            };
            // Pieces shaded alike are drawn as one.
            let n = p.shade.len().max(1) as f64;
            let along = |t: f64| (a0.0 + (b0.0 - a0.0) * t / n, a0.1 + (b0.1 - a0.1) * t / n);
            let top = s.base_height + s.height;
            let alike = |x: (f64, f64), y: (f64, f64)| {
                let whole = |v: (f64, f64)| (v.0 <= s.base_height && v.1 <= s.base_height, v.0 >= top && v.1 >= top);
                x == y && x.0 == x.1 || whole(x) == whole(y) && whole(x) != (false, false)
            };
            let mut from = 0;
            while let Some(shade) = p.shade.get(from).copied() {
                let mut to = from + 1;
                while p.shade.get(to).is_some_and(|next| alike(shade, *next)) {
                    to += 1;
                }
                piece(along(from as f64), along(to as f64), shade);
                from = to;
            }
            if p.shade.is_empty() {
                piece(a0, b0, (0.0, 0.0));
            }
            if night <= 0.0 || t > 0.9 {
                continue;
            }
            // Its windows: whole storeys and bays, fewer and larger where they'd be too small to see.
            let k = 1.0 / depth.max(1e-9);
            let (long, high) = ((b0.0 - a0.0).hypot(b0.1 - a0.1), up);
            let (bays, floors) = ((p.metres / BAY_M).floor().min(MAX_WINDOWS), (s.metres / FLOOR_M).floor().min(MAX_WINDOWS));
            let (a, b) = (a0, b0);
            if bays < 1.0 || floors < 1.0 || a.1 > v_max || b.1 > v_max {
                continue;
            }
            let fewer = |n: f64, px: f64| (n / (window / (px / n).max(1e-6)).max(1.0).log2().ceil().exp2()).floor();
            let (bays, floors) = (fewer(bays, long * k * facing.max(0.15)), fewer(floors, high * k * lean));
            if bays < 1.0 || floors < 1.0 {
                continue;
            }
            // Each building its own light, and how many of its people are in.
            let own = lit_walls.first().map_or(0, |w| w.seed);
            let glow = if chance(own) < 0.7 { Rgba::rgb(255, 204, 128) } else { Rgba::rgb(212, 229, 255) };
            let share = (0.20 + 0.42 * chance(own ^ 0xABCD)) * night;
            for f in 0..floors as u64 {
                for c in 0..bays as u64 {
                    let id = p.seed.rotate_left(17) ^ (f << 9) ^ c;
                    if chance(id) > share {
                        continue;
                    }
                    let (x0, x1) = ((c as f64 + 0.17) / bays, (c as f64 + 0.83) / bays);
                    let (z0, z1) = (foot + up * (f as f64 + 0.28) / floors, foot + up * (f as f64 + 0.80) / floors);
                    let color =
                        colour(0.5).lerp(glow.lerp(fog, t), (0.75 + 0.25 * chance(id ^ 77)) * (0.5 + 0.5 * night)).with_alpha(fill.a());
                    let at = |x: f64, z: f64| Corner { ground: (a.0 + (b.0 - a.0) * x, a.1 + (b.1 - a.1) * x), up: z, color };
                    face(Face::Window([at(x0, z0), at(x1, z0), at(x1, z1), at(x0, z1)]));
                }
            }
        }
        let k = 0.80 + if s.lighting { 0.26 * direct * sunny * (0.55 + 0.45 * sun.elevation.max(0.0).to_radians().sin()) } else { 0.1 };
        face(Face::Roof { shape: i, up: roof, color: colour(k), stroke: sun.tinted(s.stroke).lerp(fog, t) });
    }
    Some(())
}

/// The shadows of `shapes` on the ground as a mask the size of `pm`, laid over it: every piece
/// opaque, so where shadows overlap it is no darker. `at` places a ring's points in the picture (none
/// when nothing of it is seen).
fn cast(
    pm: &mut Pixmap,
    shapes: &[ExtrudedShape],
    sun: &Sun,
    stop: &dyn Fn() -> bool,
    at: impl Fn(&[Coord]) -> Vec<(f32, f32)>,
) -> Option<()> {
    let (reach, dark) = (sun.reach(), SHADOW * sun.direct() as f32);
    if reach <= 0.0 || dark <= 0.0 {
        return Some(());
    }
    let mut mask = Pixmap::new(pm.width(), pm.height())?;
    let (w, h) = (pm.width() as f32, pm.height() as f32);
    let black = paint(Rgba::new(0, 0, 0, 255), 1.0);
    let mut all = PathBuilder::new();
    for (i, s) in shapes.iter().enumerate().filter(|(_, s)| s.shadows) {
        if i % 256 == 0 && stop() {
            return None;
        }
        // Every piece the same way round, so where two overlap the winding never cancels.
        let mut add = |pts: &[(f32, f32)]| {
            let inside = |f: &dyn Fn(&(f32, f32)) -> bool| pts.iter().any(f);
            if pts.len() < 3 || !(inside(&|p| p.0 >= 0.0) && inside(&|p| p.0 <= w) && inside(&|p| p.1 >= 0.0) && inside(&|p| p.1 <= h)) {
                return;
            }
            let mut put = |p: &(f32, f32), first: bool| if first { all.move_to(p.0, p.1) } else { all.line_to(p.0, p.1) };
            if turns(pts) >= 0.0 {
                pts.iter().enumerate().for_each(|(i, p)| put(p, i == 0));
            } else {
                pts.iter().rev().enumerate().for_each(|(i, p)| put(p, i == 0));
            }
            all.close();
        };
        let moved = |c: &Coord, up: f64| Coord::new(c.x - sun.toward.0 * up * reach, c.y - sun.toward.1 * up * reach);
        let (low, high) = (s.base_height.max(0.0), s.base_height.max(0.0) + s.height.max(0.0));
        if !high.is_finite() {
            continue;
        }
        for r in &s.rings {
            let area: f64 = r.iter().enumerate().filter_map(|(k, a)| r.get((k + 1) % r.len()).map(|b| a.x * b.y - b.x * a.y)).sum();
            for (k, a) in r.iter().enumerate() {
                let Some(b) = r.get((k + 1) % r.len()) else { continue };
                // What the walls toward the sun sweep, and the roof's own shadow at its end, are
                // the whole shadow: a point the roof's leaves behind, it left through one of them.
                let toward = (b.y - a.y) * sun.toward.0 - (b.x - a.x) * sun.toward.1;
                if toward * area < 0.0 {
                    continue;
                }
                add(&at(&[moved(a, low), moved(b, low), moved(b, high), moved(a, high)]));
            }
            let top: Vec<Coord> = r.iter().map(|c| moved(c, high)).collect();
            add(&at(&top));
        }
    }
    if let Some(p) = all.finish() {
        mask.fill_path(&p, &black, FillRule::Winding, Transform::identity(), None);
    }

    pm.draw_pixmap(0, 0, mask.as_ref(), &PixmapPaint { opacity: dark, ..PixmapPaint::default() }, Transform::identity(), None);
    Some(())
}

/// The shapes' shadows on a band of the ground drawn flat (a moving view's drape), already in the
/// hour's light. `None` once `stop` says so.
pub fn shade_patch(patch: &mut crate::TiltPatch, shapes: &[ExtrudedShape], sun: &Sun, stop: &dyn Fn() -> bool) -> Option<()> {
    let b = patch.band;
    let (kx, ky) = (f64::from(patch.pixmap.width()) / b.width.max(1e-9), f64::from(patch.pixmap.height()) / b.height.max(1e-9));
    cast(&mut patch.pixmap, shapes, sun, stop, |pts| {
        pts.iter().map(|c| b.camera.to_screen(*c, b.width, b.height)).map(|(x, y)| ((x * kx) as f32, (y * ky) as f32)).collect()
    })
}

/// Twice the area `pts` go round, positive one way round and negative the other.
fn turns(pts: &[(f32, f32)]) -> f32 {
    pts.iter().enumerate().filter_map(|(k, a)| pts.get((k + 1) % pts.len()).map(|b| a.0 * b.1 - b.0 * a.1)).sum()
}

fn path(pts: &[(f32, f32)]) -> Option<tiny_skia::Path> {
    let mut pb = PathBuilder::new();
    for (i, p) in pts.iter().enumerate() {
        if i == 0 { pb.move_to(p.0, p.1) } else { pb.line_to(p.0, p.1) }
    }
    pb.close();
    pb.finish()
}

/// Draws the shapes and their shadows over a tilted view's ground: the settled frame. A
/// see-through layer's features are drawn opaque on a picture of their own, laid over as a whole.
/// `None` when a picture can't be allocated or the frame was stopped (see `cancel`).
pub(crate) fn draw(pm: &mut Pixmap, view: &View, shapes: &[ExtrudedShape], sun: Sun, fog: Rgba) -> Option<()> {
    if shapes.is_empty() {
        return Some(());
    }
    let stop = &|| crate::cancel::requested();
    let (cam, w, h, ppp) = (view.camera, view.width, view.height, view.pixels_per_point as f32);
    let seen = |g: (f64, f64), up: f64| cam.project_raised(g.0, g.1, up, w, h).map(|(x, y)| (x as f32 * ppp, y as f32 * ppp));
    cast(pm, shapes, &sun, stop, |pts| {
        let g: Vec<(f64, f64)> = pts.iter().map(|c| cam.ground_px(*c)).collect();
        clip_near(&g, cam.near_v(0.0, h)).into_iter().filter_map(|p| seen(p, 0.0)).collect()
    })?;
    let lit = Lit::of(shapes, sun, stop)?;
    let alpha = shapes.iter().map(|s| s.fill.a()).max().unwrap_or(255);
    let mut own = if alpha < 255 { Some(Pixmap::new(pm.width(), pm.height())?) } else { None };
    let target: &mut Pixmap = own.as_mut().unwrap_or(pm);
    let solid = |c: Rgba| tiny_skia::Color::from_rgba8(c.r(), c.g(), c.b(), 255);
    stand_up(shapes, &lit, &cam, h, fog, 2.4, 0.0, stop, |f| match f {
        Face::Wall(q) => {
            let [Some(fa), Some(fb), Some(tb), Some(ta)] = q.map(|c| seen(c.ground, c.up)) else { return };
            // A hair longer each way, so neighbouring pieces leave no seam between them.
            let grow = |p: (f32, f32), q: (f32, f32)| {
                let (dx, dy) = (p.0 - q.0, p.1 - q.1);
                let l = dx.hypot(dy).max(1e-6);
                (p.0 + dx / l * 0.4, p.1 + dy / l * 0.4)
            };
            let Some(p) = path(&[grow(fa, fb), grow(fb, fa), grow(tb, ta), grow(ta, tb)]) else { return };
            let mid = |p: (f32, f32), q: (f32, f32)| Point::from_xy((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0);
            let stops = vec![GradientStop::new(0.0, solid(q[0].color)), GradientStop::new(1.0, solid(q[2].color))];
            let fill = match LinearGradient::new(mid(fa, fb), mid(ta, tb), stops, SpreadMode::Pad, Transform::identity()) {
                Some(shader) => Paint { shader, anti_alias: true, ..Paint::default() },
                None => paint(q[2].color.with_alpha(255), 1.0),
            };
            target.fill_path(&p, &fill, FillRule::Winding, Transform::identity(), None);
        }
        Face::Window(q) => {
            let [Some(a), Some(b), Some(c), Some(d)] = q.map(|c| seen(c.ground, c.up)) else { return };
            if let Some(p) = path(&[a, b, c, d]) {
                target.fill_path(&p, &paint(q[0].color.with_alpha(255), 1.0), FillRule::Winding, Transform::identity(), None);
            }
        }
        Face::Roof { shape, up, color, stroke } => {
            let Some(s) = shapes.get(shape) else { return };
            let mut pb = PathBuilder::new();
            for r in s.rings.iter().chain(&s.holes) {
                let g: Vec<(f64, f64)> = r.iter().map(|c| cam.ground_px(*c)).collect();
                let pts: Vec<_> = clip_near(&g, cam.near_v(up, h)).into_iter().filter_map(|p| seen(p, up)).collect();
                if pts.len() < 3 {
                    continue;
                }
                for (i, p) in pts.iter().enumerate() {
                    if i == 0 { pb.move_to(p.0, p.1) } else { pb.line_to(p.0, p.1) }
                }
                pb.close();
            }
            if let Some(p) = pb.finish() {
                target.fill_path(&p, &paint(color.with_alpha(255), 1.0), FillRule::EvenOdd, Transform::identity(), None);
                let edge = Stroke { width: 0.6 * ppp, ..Stroke::default() };
                target.stroke_path(&p, &paint(stroke.with_alpha(70), 1.0), &edge, Transform::identity(), None);
            }
        }
    })?;
    if let Some(own) = own {
        let over = PixmapPaint { opacity: f32::from(alpha) / 255.0, ..PixmapPaint::default() };
        pm.draw_pixmap(0, 0, own.as_ref(), &over, Transform::identity(), None);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-27 00:00 UTC.
    const DAY: f64 = 1_798_329_600.0;
    const BANGKOK: Coord = Coord { x: 100.53, y: 13.72 };

    fn azimuth(s: Sun) -> f64 {
        s.toward.0.atan2(s.toward.1).to_degrees().rem_euclid(360.0)
    }

    fn block(x: f64, side: f64, height: f64) -> ExtrudedShape {
        let ring = vec![Coord::new(x, 0.0), Coord::new(x + side, 0.0), Coord::new(x + side, side), Coord::new(x, side)];
        ExtrudedShape {
            origin: Coord::new(x, 0.0),
            center: Coord::new(x + side / 2.0, side / 2.0),
            roof: vec![[0.0, 0.0], [side as f32, 0.0], [side as f32, side as f32], [0.0, side as f32]],
            roof_indices: vec![0, 1, 2, 0, 2, 3],
            rings: vec![ring],
            holes: Vec::new(),
            metres: height,
            height,
            base_metres: 0.0,
            base_height: 0.0,
            fill: Rgba::rgb(220, 215, 205),
            stroke: Rgba::rgb(90, 90, 90),
            face_culling: true,
            lighting: true,
            shadows: true,
        }
    }

    #[test]
    fn the_sun_stands_where_an_almanac_puts_it() {
        // Bangkok, 27 December: noon is at 12:19 local time, 53° up in the south.
        let noon = Sun::at(BANGKOK, DAY + (12.0 + 19.0 / 60.0 - 7.0) * 3600.0);
        assert!((noon.elevation - 52.95).abs() < 0.5, "{noon:?}");
        assert!((azimuth(noon) - 180.0).abs() < 1.5, "{noon:?}");
        // Sunrise 06:41, sunset 17:58 (the sun's middle 0.83° under the horizon).
        for (hour, east) in [(6.0 + 41.0 / 60.0, true), (17.0 + 58.0 / 60.0, false)] {
            let s = Sun::at(BANGKOK, DAY + (hour - 7.0) * 3600.0);
            assert!((s.elevation + 0.83).abs() < 0.6, "{hour}: {s:?}");
            assert_eq!(s.toward.0 > 0.0, east);
        }
        // London at midsummer noon: 62° up.
        let london = Sun::at(Coord::new(0.0, 51.5), 1_782_043_200.0 + 120.0);
        assert!((london.elevation - 61.9).abs() < 0.5, "{london:?}");
    }

    #[test]
    fn a_tower_shades_its_neighbour_as_high_as_the_light_falls() {
        // The sun 45° up in the east: 100 m of tower 60 m east of a block shades it 40 m up.
        let sun = Sun { toward: (1.0, 0.0), elevation: 45.0 };
        let shapes = [block(0.0, 20.0, 80.0), block(80.0, 20.0, 100.0)];
        let lit = Lit::of(&shapes, sun, &|| false).unwrap();
        let east = lit.shapes[0].0.iter().find(|p| p.out.0 > 0.9).unwrap();
        assert!(east.light > 0.5);
        assert!(!east.shade.is_empty());
        assert!(east.shade.iter().all(|s| (s.0 - 40.0).abs() < 4.0 && (s.1 - 40.0).abs() < 4.0), "{:?}", east.shade);
        assert_eq!(lit.shapes[0].1, 1.0, "its roof stands clear");
        // The tower itself is in the sun, and the far walls have no light to lose.
        assert!(lit.shapes[1].0.iter().filter(|p| p.light > 0.0).all(|p| p.shade.iter().all(|s| *s == (0.0, 0.0))));
        let low = [block(0.0, 20.0, 10.0), block(40.0, 20.0, 100.0)];
        assert_eq!(Lit::of(&low, sun, &|| false).unwrap().shapes[0].1, 0.0, "a low roof is in its shadow");
    }

    /// Skipping blocks too low to matter finds the height that looking at every step does.
    #[test]
    fn a_shadow_looked_for_in_blocks_is_the_one_found_step_by_step() {
        let shapes: Vec<_> = (0..40).map(|i| block(f64::from(i) * 37.0, 20.0, 5.0 + f64::from((i * 53) % 90))).collect();
        let g = Heights::of(&shapes, &|| false).unwrap();
        let mut shaded = 0;
        for (toward, elevation) in [((1.0, 0.0), 12.0), ((-0.8, 0.6), 30.0), ((0.98, 0.199), 5.0)] {
            let sun = Sun { toward, elevation };
            for i in 0..600 {
                let p = Coord::new(f64::from(i) * 2.5, f64::from(i % 20));
                let mut every = 0.0f64;
                for k in 0..4000 {
                    let d = (1.5 + f64::from(k) * STEP) * g.cell;
                    every = every.max(g.at(Coord::new(p.x + toward.0 * d, p.y + toward.1 * d)) - d / sun.reach());
                }
                assert_eq!(g.shadow(&sun, p, 1.5), every, "{sun:?} {p:?}");
                shaded += usize::from(every > 0.0);
            }
        }
        assert!(shaded > 300, "{shaded}");
    }

    /// Shadows that overlap lie on the ground once, whichever way round a footprint is drawn.
    #[test]
    fn overlapping_shadows_leave_no_gap_and_are_no_darker() {
        let sun = Sun { toward: (1.0, 0.0), elevation: 45.0 };
        let mut turned = block(50.0, 20.0, 40.0);
        turned.rings.iter_mut().for_each(|r| r.reverse());
        let mut pm = Pixmap::new(80, 20).unwrap();
        pm.fill(tiny_skia::Color::WHITE);
        cast(&mut pm, &[block(40.0, 20.0, 30.0), turned], &sun, &|| false, |pts| pts.iter().map(|c| (c.x as f32, c.y as f32)).collect())
            .unwrap();
        let at = |x: u32| pm.pixel(x, 10).unwrap().red();
        assert_eq!(at(5), 255);
        let dark = at(20);
        assert!(dark < 200, "{dark}");
        assert!((12..60).all(|x| at(x) == dark), "{:?}", (0..80).map(at).collect::<Vec<_>>());
    }

    #[test]
    fn windows_are_lit_only_after_dark_and_stay_the_same() {
        let shapes = [block(-20.0, 40.0, 60.0)];
        let mut cam = Camera::new(Coord::new(0.0, 0.0), 0.5);
        cam.pitch = 60.0;
        let windows = |elevation: f64, cam: &Camera| {
            let lit = Lit::of(&shapes, Sun { toward: (1.0, 0.0), elevation }, &|| false).unwrap();
            let (mut n, mut walls) = (0, 0);
            stand_up(&shapes, &lit, cam, 600.0, Rgba::rgb(255, 255, 255), 2.4, 0.0, &|| false, |f| match f {
                Face::Window(_) => n += 1,
                Face::Wall(_) => walls += 1,
                Face::Roof { .. } => {}
            })
            .unwrap();
            assert!(walls > 0);
            n
        };
        assert_eq!(windows(30.0, &cam), 0);
        let dark = windows(-20.0, &cam);
        assert!(dark > 5, "{dark}");
        cam.center = Coord::new(5.0, 5.0);
        assert_eq!(windows(-20.0, &cam), dark, "the same ones as the view moves");
    }

    #[test]
    fn junk_shapes_stop_nothing() {
        let sun = Sun { toward: (0.6, 0.8), elevation: 5.0 };
        let mut bad = block(0.0, 20.0, f64::NAN);
        bad.base_height = f64::INFINITY;
        let mut line = block(0.0, 0.0, 1e300);
        line.rings.push(vec![Coord::new(f64::NAN, 0.0), Coord::new(1e18, 0.0), Coord::new(0.0, f64::INFINITY)]);
        let mut cam = Camera::new(Coord::new(0.0, 0.0), 0.5);
        cam.pitch = 60.0;
        let view = View { width: 80.0, height: 60.0, pixels_per_point: 1.0, camera: cam, sky: true };
        let mut pm = Pixmap::new(80, 60).unwrap();
        assert!(draw(&mut pm, &view, &[bad, line, block(0.0, 20.0, 50.0)], sun, Rgba::rgb(255, 255, 255)).is_some());
        assert!(Lit::of(&[block(0.0, 20.0, 50.0)], sun, &|| true).is_none(), "stopped");
    }
}
