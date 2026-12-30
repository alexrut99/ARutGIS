//! 3D building models (ARutGIS): buildings, or a whole quarter, modelled as upright blocks, each with
//! a material, a bottom and a top, in a file of their own that `building.open` places on a map. A
//! placed model is an ordinary polygon layer raised by its fields, so it is styled, saved, exported
//! and undone like any other.
//!
//! A model is a JSON file named `*.rgisbuilding`; the project's own are in `building-models/`, outside
//! the program. `place` is where the real building stands (longitude, latitude of its middle), `pieces` are `[material, bottom, top,
//! [x, y, …]]` in metres, x true east and y true north of that middle. A block's outline is best
//! convex and no two blocks should share space: a tilted view puts them in order by the planes
//! between them (`rustgis_render`'s `block_order`).

use rustgis_data::{Dataset, Field, FieldType, Geometry, GeometryType, Value};
use rustgis_geom::Coord;
use serde::Deserialize;

use crate::Rgba;

/// The version of the file this program reads.
const FORMAT: u32 = 1;
/// The most blocks of one model, corners of one block, and metres from its middle or up.
const MAX_PIECES: usize = 20_000;
const MAX_CORNERS: usize = 256;
const MAX_METRES: f64 = 2_000.0;
/// The largest file, the most materials, and the longest name or note (characters).
const MAX_BYTES: usize = 32 << 20;
const MAX_MATERIALS: usize = 256;
const MAX_TEXT: usize = 2_000;

/// The fields of a placed model's layer.
pub const PART: &str = "part";
pub const BASE: &str = "base_m";
pub const HEIGHT: &str = "height_m";

/// A text in English and Thai.
#[derive(Clone, Debug, Deserialize)]
pub struct Text {
    pub en: String,
    pub th: String,
}

impl Text {
    /// The Thai text for `th`, else the English one.
    pub fn in_language(&self, code: &str) -> &str {
        if code == "th" { &self.th } else { &self.en }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Material {
    pub name: String,
    /// `#RRGGBB`.
    pub color: String,
}

/// Material, bottom, top (metres) and the outline's x, y, x, y… (metres).
#[derive(Clone, Debug, Deserialize)]
struct Piece(usize, f64, f64, Vec<f64>);

#[derive(Clone, Debug, Deserialize)]
pub struct Model {
    format: u32,
    pub id: String,
    pub name: Text,
    /// How true to the building it is.
    pub note: Text,
    /// Where the real building stands.
    pub place: [f64; 2],
    /// The way to look at it from its front, clockwise from north.
    #[serde(default)]
    pub bearing: f64,
    pub materials: Vec<Material>,
    pieces: Vec<Piece>,
}

impl Model {
    /// Reads a model, refusing one this version can't place whole.
    pub fn parse(text: &str) -> Result<Model, String> {
        if text.len() > MAX_BYTES {
            return Err(format!("the building model is larger than {} MB", MAX_BYTES >> 20));
        }
        let m: Model = serde_json::from_str(text).map_err(|e| format!("not a building model: {e}"))?;
        if m.format != FORMAT {
            return Err(format!("building model format {}: this version reads format {FORMAT}", m.format));
        }
        if m.pieces.is_empty() || m.pieces.len() > MAX_PIECES {
            return Err(format!("a building model has 1 to {MAX_PIECES} pieces, not {}", m.pieces.len()));
        }
        if m.materials.len() > MAX_MATERIALS {
            return Err(format!("a building model has at most {MAX_MATERIALS} materials, not {}", m.materials.len()));
        }
        let texts = [&m.name.en, &m.name.th, &m.note.en, &m.note.th].into_iter().chain(m.materials.iter().map(|c| &c.name));
        if texts.into_iter().any(|t| t.chars().nth(MAX_TEXT).is_some()) {
            return Err(format!("a name or note of the building model is over {MAX_TEXT} characters"));
        }
        let [lon, lat] = m.place;
        if !((-180.0..=180.0).contains(&lon) && (-85.0..=85.0).contains(&lat)) {
            return Err("the building model's place isn't a longitude and latitude".into());
        }
        if let Some(c) = m.materials.iter().find(|c| Rgba::from_hex(&c.color).is_none()) {
            return Err(format!("the building model's material '{}' has no colour", c.name));
        }
        if !m.bearing.is_finite() {
            return Err("the building model's bearing isn't a number".into());
        }
        let within = |v: &f64| v.is_finite() && v.abs() <= MAX_METRES;
        for (i, Piece(material, bottom, top, ring)) in m.pieces.iter().enumerate() {
            if *material >= m.materials.len()
                || !within(bottom)
                || !within(top)
                || *bottom < 0.0
                || top <= bottom
                || !ring.len().is_multiple_of(2)
                || !(6..=MAX_CORNERS * 2).contains(&ring.len())
                || !ring.iter().all(within)
            {
                return Err(format!("the building model's piece {} can't be read", i + 1));
            }
        }
        Ok(m)
    }

    pub fn pieces(&self) -> usize {
        self.pieces.len()
    }

    /// How far it reaches from its middle (metres).
    pub fn reach(&self) -> f64 {
        self.pieces.iter().flat_map(|p| p.3.as_chunks::<2>().0).map(|&[x, y]| x.hypot(y)).fold(0.0, f64::max)
    }

    /// How high it stands (metres).
    pub fn height(&self) -> f64 {
        self.pieces.iter().map(|p| p.2).fold(0.0, f64::max)
    }

    /// The model with its middle at `at` (longitude and latitude), turned `rotation` degrees
    /// clockwise from how the real building stands: a polygon a block, with its material, bottom
    /// and height.
    pub fn place(&self, name: &str, at: Coord, rotation: f64) -> Dataset {
        let fields = vec![Field::new(PART, FieldType::Text), Field::new(BASE, FieldType::Double), Field::new(HEIGHT, FieldType::Double)];
        let mut ds = Dataset::new(name, GeometryType::Polygon, fields);
        for Piece(material, bottom, top, ring) in &self.pieces {
            let mut out: Vec<Coord> = ring
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[x, y]| rustgis_geom::wgs84_direct(at, x.atan2(y).to_degrees() + rotation, x.hypot(y)).0)
                .collect();
            out.extend(out.first().copied());
            let part = self.materials.get(*material).map(|m| m.name.clone()).unwrap_or_default();
            ds.push_next(
                Some(Geometry::Polygon(vec![vec![out]])),
                vec![Value::Text(part), Value::Float(*bottom), Value::Float(top - bottom)],
            );
        }
        ds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(piece: &str) -> String {
        format!(
            r##"{{"format":1,"id":"t","name":{{"en":"T","th":"ท"}},"note":{{"en":"","th":""}},"place":[100,14],"materials":[{{"name":"wall","color":"#FFFFFF"}}],"pieces":[{piece}]}}"##
        )
    }

    #[test]
    fn a_model_that_cannot_be_placed_whole_is_refused() {
        assert!(Model::parse(&one("[0,0,3,[0,0,1,0,1,1]]")).is_ok());
        for bad in [
            "[1,0,3,[0,0,1,0,1,1]]",
            "[0,3,3,[0,0,1,0,1,1]]",
            "[0,-1,3,[0,0,1,0,1,1]]",
            "[0,0,3,[0,0,1,0]]",
            "[0,0,3,[0,0,1,0,1,1,2]]",
            "[0,0,3,[0,0,1e9,0,1,1]]",
            "",
        ] {
            assert!(Model::parse(&one(bad)).is_err(), "{bad}");
        }
        assert!(Model::parse(&one("[0,0,3,[0,0,1,0,1,1]]").replace("\"format\":1", "\"format\":2")).unwrap_err().contains("format 2"));
        let long = one("[0,0,3,[0,0,1,0,1,1]]").replace("\"en\":\"T\"", &format!("\"en\":\"{}\"", "T".repeat(MAX_TEXT + 1)));
        assert!(Model::parse(&long).unwrap_err().contains("characters"));
    }

    #[test]
    fn a_model_is_placed_in_true_metres_and_turned_clockwise() {
        let m = Model::parse(&one("[0,2,5,[0,0,0,100,10,100]]")).unwrap();
        let at = Coord::new(100.5, 13.8);
        let corner = |rotation: f64| {
            let ds = m.place("t", at, rotation);
            let Some(Geometry::Polygon(p)) = ds.features.row(0).and_then(|f| f.geometry().cloned()) else { panic!("a polygon") };
            p[0][0][1]
        };
        let north = corner(0.0);
        assert!((north.x - at.x).abs() < 1e-9 && north.y > at.y, "{north:?}");
        assert!((rustgis_geom::wgs84_distance_m(at, north) - 100.0).abs() < 1e-3);
        let east = corner(90.0);
        assert!(east.x > at.x && (east.y - at.y).abs() < 1e-6, "{east:?}");
        let ds = m.place("t", at, 0.0);
        assert_eq!((ds.value(0, 1).as_f64(), ds.value(0, 2).as_f64()), (Some(2.0), Some(3.0)));
        assert!((m.reach() - 10f64.hypot(100.0)).abs() < 1e-9);
    }
}
