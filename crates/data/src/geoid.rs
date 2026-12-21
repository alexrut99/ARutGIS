//! Geoid heights over Thailand, built in: the height of the geoid above the WGS 84 ellipsoid
//! (its undulation, N), to turn a height above the ellipsoid (GNSS, many lidar files) into one
//! above mean sea level and back:
//!
//! - orthometric height H = ellipsoidal height h − N
//! - ellipsoidal height h = H + N
//!
//! Two models, each a grid of N every arc-minute (about 1.85 km) from 5°N to 21°N and 97°E to
//! 106°E, which holds Thailand and its seas, both in the tide-free system with EGM2008's
//! zero-degree term (−0.41 m), so they can be compared and used with GNSS heights:
//!
//! - **WHU-CASM-UGM2025** (Liu, Wang and Jiang, 2026; Wuhan University and the Chinese Academy of
//!   Surveying and Mapping), the combined global gravity field model to degree and order 11000,
//!   CC BY 4.0 (<https://doi.org/10.5880/icgem.2026.002>). Its grid was synthesized for RustGIS
//!   from the model's coefficients at the Earth's surface, with the Bouguer correction from
//!   height anomaly to geoid; `crates/data/geoid/README.md` gives how, and how it was checked.
//! - **EGM2008** (Pavlis et al., 2012; NGA), to degree 2190: NGA's own 1′ grid of geoid heights,
//!   unchanged (as GeographicLib distributes it, to 3 mm).
//!
//! A grid is read once a run, when first asked for: about a megabyte each in memory.
//! Between grid points N is interpolated bilinearly, as PROJ does with its geoid grids.

use std::sync::OnceLock;

/// A geoid model RustGIS carries a grid of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GeoidModel {
    /// WHU-CASM-UGM2025, degree and order 11000.
    WhuCasmUgm2025,
    /// EGM2008, degree 2190.
    Egm2008,
}

impl GeoidModel {
    /// Every model, the newest first.
    pub const ALL: [GeoidModel; 2] = [GeoidModel::WhuCasmUgm2025, GeoidModel::Egm2008];

    /// Its name, as tools take and show it.
    pub fn name(self) -> &'static str {
        match self {
            GeoidModel::WhuCasmUgm2025 => "WHU-CASM-UGM2025",
            GeoidModel::Egm2008 => "EGM2008",
        }
    }

    /// The model named `name` (its [`GeoidModel::name`], any case, spaces and dashes ignored).
    pub fn parse(name: &str) -> Option<GeoidModel> {
        let key = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        let k = key(name);
        Self::ALL.into_iter().find(|m| key(m.name()) == k || (k == "ugm2025" && *m == GeoidModel::WhuCasmUgm2025))
    }

    /// Who made it and its licence, to say with what is made from it.
    pub fn credit(self) -> &'static str {
        match self {
            GeoidModel::WhuCasmUgm2025 => {
                "WHU-CASM-UGM2025 (Liu, Wang & Jiang 2026, Wuhan University and Chinese Academy of Surveying and Mapping, doi:10.5880/icgem.2026.002), CC BY 4.0"
            }
            GeoidModel::Egm2008 => "EGM2008 (Pavlis et al. 2012, National Geospatial-Intelligence Agency)",
        }
    }

    /// Its grid, read the first time it is asked for.
    pub fn grid(self) -> Result<&'static GeoidGrid, String> {
        static UGM: OnceLock<Result<GeoidGrid, String>> = OnceLock::new();
        static EGM: OnceLock<Result<GeoidGrid, String>> = OnceLock::new();
        let (cell, bytes): (_, &[u8]) = match self {
            GeoidModel::WhuCasmUgm2025 => (&UGM, include_bytes!("../geoid/whu-casm-ugm2025-th.geoid")),
            GeoidModel::Egm2008 => (&EGM, include_bytes!("../geoid/egm2008-th.geoid")),
        };
        cell.get_or_init(|| GeoidGrid::decode(bytes)).as_ref().map_err(|e| format!("the {} geoid grid can't be read: {e}", self.name()))
    }
}

/// A grid of geoid undulations, in metres, at whole arc-minutes, rows from north to south.
#[derive(Debug, Clone, PartialEq)]
pub struct GeoidGrid {
    /// The latitude of the first row, in arc-minutes.
    north_min: i32,
    /// The longitude of the first column, in arc-minutes.
    west_min: i32,
    /// The distance between points, in arc-minutes.
    step_min: i32,
    rows: usize,
    cols: usize,
    /// N in metres, row by row.
    values: Vec<f32>,
}

/// What a grid file starts with.
const MAGIC: &[u8; 8] = b"RGGEOID1";

/// The length of a grid file's header: [`MAGIC`] and six `i32`s.
const HEADER: usize = 32;

/// The most points a grid file may give: past this it is refused, not read.
const MAX_POINTS: usize = 4_000_000;

impl GeoidGrid {
    /// A grid from its file: [`MAGIC`], then the first row's latitude, the first column's
    /// longitude and the step in arc-minutes, the rows and columns, and a base N in millimetres
    /// (each a little-endian `i32`), then, zlib-compressed, N in millimetres as little-endian
    /// `i16`s: each row's first point as the change from the row above's first (the first row's
    /// from the base), each other point as the change from the one to its west.
    pub fn decode(bytes: &[u8]) -> Result<GeoidGrid, String> {
        let head = bytes.get(..HEADER).ok_or("the file is too short")?;
        if head.get(..8) != Some(MAGIC.as_slice()) {
            return Err("it isn't a RustGIS geoid grid".into());
        }
        let int = |at: usize| head.get(at..at + 4).and_then(|b| b.try_into().ok()).map(i32::from_le_bytes).ok_or("the header is cut short");
        let (north_min, west_min, step_min, rows, cols, base) = (int(8)?, int(12)?, int(16)?, int(20)?, int(24)?, int(28)?);
        let (rows, cols) = (
            usize::try_from(rows).map_err(|_| "its rows aren't a count")?,
            usize::try_from(cols).map_err(|_| "its columns aren't a count")?,
        );
        let points = rows.checked_mul(cols).filter(|n| (1..=MAX_POINTS).contains(n)).ok_or("its size is out of range")?;
        if step_min <= 0 || rows < 2 || cols < 2 {
            return Err("its step or size is out of range".into());
        }
        let south = i64::from(north_min) - i64::from(step_min) * (rows as i64 - 1);
        let east = i64::from(west_min) + i64::from(step_min) * (cols as i64 - 1);
        if i64::from(north_min) > 90 * 60 || south < -90 * 60 || i64::from(west_min) < -180 * 60 || east > 360 * 60 {
            return Err("it reaches past the poles or round the world".into());
        }
        let packed = bytes.get(HEADER..).ok_or("the file is too short")?;
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(packed, points * 2)
            .map_err(|e| format!("its values can't be unpacked ({e:?})"))?;
        if raw.len() != points * 2 {
            return Err(format!("it holds {} values, not the {points} its header gives", raw.len() / 2));
        }
        let mut values = Vec::with_capacity(points);
        let (mut row_start, mut prev) = (i64::from(base), 0i64);
        for (i, pair) in raw.chunks_exact(2).enumerate() {
            let delta = i64::from(i16::from_le_bytes([pair[0], pair[1]]));
            let mm = if i % cols == 0 {
                row_start += delta;
                row_start
            } else {
                prev + delta
            };
            prev = mm;
            values.push((mm as f64 / 1000.0) as f32);
        }
        Ok(GeoidGrid { north_min, west_min, step_min, rows, cols, values })
    }

    /// The grid's bounds, in degrees: west, south, east, north (of its points' centres).
    pub fn bounds(&self) -> [f64; 4] {
        let deg = |m: i64| m as f64 / 60.0;
        let step = i64::from(self.step_min);
        [
            deg(i64::from(self.west_min)),
            deg(i64::from(self.north_min) - step * (self.rows as i64 - 1)),
            deg(i64::from(self.west_min) + step * (self.cols as i64 - 1)),
            deg(i64::from(self.north_min)),
        ]
    }

    /// The distance between points, in degrees.
    pub fn step_deg(&self) -> f64 {
        f64::from(self.step_min) / 60.0
    }

    /// Its rows and columns.
    pub fn size(&self) -> (usize, usize) {
        (self.rows, self.cols)
    }

    /// The value at a row and column (row 0 the northernmost).
    pub fn at(&self, row: usize, col: usize) -> Option<f32> {
        (row < self.rows && col < self.cols).then(|| self.values.get(row * self.cols + col).copied()).flatten()
    }

    /// N in metres at a longitude and latitude (WGS 84), interpolated bilinearly between the four
    /// points around it; `None` outside the grid or for a place that isn't one (not finite).
    pub fn undulation(&self, lon: f64, lat: f64) -> Option<f64> {
        if !lon.is_finite() || !lat.is_finite() {
            return None;
        }
        let step = f64::from(self.step_min);
        let col = (lon * 60.0 - f64::from(self.west_min)) / step;
        let row = (f64::from(self.north_min) - lat * 60.0) / step;
        let (last_row, last_col) = ((self.rows - 1) as f64, (self.cols - 1) as f64);
        // A hair past an edge (a rounding of its own coordinates) is on it.
        const EDGE: f64 = 1e-9;
        if !(-EDGE..=last_row + EDGE).contains(&row) || !(-EDGE..=last_col + EDGE).contains(&col) {
            return None;
        }
        let (row, col) = (row.clamp(0.0, last_row), col.clamp(0.0, last_col));
        let (r0, c0) = ((row.floor() as usize).min(self.rows - 2), (col.floor() as usize).min(self.cols - 2));
        let (fr, fc) = (row - r0 as f64, col - c0 as f64);
        let v = |r: usize, c: usize| self.at(r, c).map(f64::from);
        let (a, b, c, d) = (v(r0, c0)?, v(r0, c0 + 1)?, v(r0 + 1, c0)?, v(r0 + 1, c0 + 1)?);
        Some((a * (1.0 - fc) + b * fc) * (1.0 - fr) + (c * (1.0 - fc) + d * fc) * fr)
    }
}

/// Which way a height is turned with the geoid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeightConversion {
    /// From above the ellipsoid (GNSS) to above mean sea level: H = h − N.
    EllipsoidalToOrthometric,
    /// From above mean sea level to above the ellipsoid: h = H + N.
    OrthometricToEllipsoidal,
}

impl HeightConversion {
    /// `height` turned with the undulation `n`.
    pub fn apply(self, height: f64, n: f64) -> f64 {
        match self {
            HeightConversion::EllipsoidalToOrthometric => height - n,
            HeightConversion::OrthometricToEllipsoidal => height + n,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid file of `rows × cols` points from `mm(row, col)`, as the build script writes one.
    fn encode(north_min: i32, west_min: i32, step_min: i32, rows: usize, cols: usize, mm: impl Fn(usize, usize) -> i64) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        let base = mm(0, 0);
        for v in [north_min, west_min, step_min, rows as i32, cols as i32, base as i32] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        let mut raw = Vec::new();
        let mut above = base;
        for r in 0..rows {
            let mut west = 0i64;
            for c in 0..cols {
                let v = mm(r, c);
                let delta = if c == 0 { v - above } else { v - west };
                if c == 0 {
                    above = v;
                }
                west = v;
                raw.extend_from_slice(&(delta as i16).to_le_bytes());
            }
        }
        out.extend(miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
        out
    }

    #[test]
    fn a_grid_reads_back_and_interpolates_between_its_points() {
        // N = -30 m + 1 mm per column + 10 mm per row, so bilinear interpolation is exact.
        let bytes = encode(60 * 10, 60 * 100, 1, 3, 4, |r, c| -30_000 + c as i64 + 10 * r as i64);
        let g = GeoidGrid::decode(&bytes).unwrap();
        assert_eq!(g.size(), (3, 4));
        assert_eq!(g.bounds(), [100.0, 10.0 - 2.0 / 60.0, 100.0 + 3.0 / 60.0, 10.0]);
        assert_eq!(g.at(2, 3), Some(-29.977));
        let n = g.undulation(100.0 + 1.5 / 60.0, 10.0 - 0.5 / 60.0).unwrap();
        assert!((n - (-30.0 + 0.0015 + 0.005)).abs() < 1e-6, "{n}");
        // The corners are in, a step past them isn't.
        assert!(g.undulation(100.0, 10.0).is_some());
        assert!(g.undulation(100.0 + 3.0 / 60.0, 10.0 - 2.0 / 60.0).is_some());
        assert_eq!(g.undulation(99.99, 10.0), None);
        assert_eq!(g.undulation(100.01, 10.01), None);
        assert_eq!(g.undulation(f64::NAN, 10.0), None);
    }

    #[test]
    fn a_damaged_grid_is_refused() {
        let good = encode(600, 6000, 1, 3, 4, |_, _| 0);
        assert!(GeoidGrid::decode(&good[..20]).is_err());
        let mut wrong = good.clone();
        wrong[0] = b'X';
        assert!(GeoidGrid::decode(&wrong).is_err());
        // A header promising more values than the file holds.
        let mut more = good.clone();
        more[20..24].copy_from_slice(&5i32.to_le_bytes());
        assert!(GeoidGrid::decode(&more).is_err());
        // A size past the limit, and a step of nothing.
        let mut huge = good.clone();
        huge[20..24].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(GeoidGrid::decode(&huge).is_err());
        let mut flat = good;
        flat[16..20].copy_from_slice(&0i32.to_le_bytes());
        assert!(GeoidGrid::decode(&flat).is_err());
    }

    #[test]
    fn both_built_in_grids_cover_thailand() {
        for model in GeoidModel::ALL {
            let g = model.grid().unwrap();
            assert_eq!(g.bounds(), [97.0, 5.0, 106.0, 21.0], "{}", model.name());
            assert_eq!(g.size(), (961, 541));
            assert_eq!(GeoidModel::parse(model.name()), Some(model));
            // Thailand's geoid is between about -45 m (the north) and +8 m (the far south-east).
            for (lon, lat) in [(100.5018, 13.7563), (98.9853, 18.7883), (98.39, 7.88), (102.83, 16.43)] {
                let n = g.undulation(lon, lat).unwrap();
                assert!((-45.0..-10.0).contains(&n), "{} at {lon}, {lat}: {n}", model.name());
            }
        }
        // Bangkok, from NGA's EGM2008 grid; the two models agree there to a few decimetres.
        let egm = GeoidModel::Egm2008.grid().unwrap().undulation(100.5, 13.75).unwrap();
        assert!((egm - -31.482).abs() < 0.002, "{egm}");
        let ugm = GeoidModel::WhuCasmUgm2025.grid().unwrap().undulation(100.5, 13.75).unwrap();
        assert!((ugm - egm).abs() < 0.5, "{ugm} vs {egm}");
        assert_eq!(GeoidModel::parse("ugm2025"), Some(GeoidModel::WhuCasmUgm2025));
        assert_eq!(GeoidModel::parse("egm96"), None);
    }

    #[test]
    fn heights_turn_both_ways() {
        let n = -31.5;
        let h = HeightConversion::OrthometricToEllipsoidal.apply(2.0, n);
        assert_eq!(h, -29.5);
        assert_eq!(HeightConversion::EllipsoidalToOrthometric.apply(h, n), 2.0);
    }
}
