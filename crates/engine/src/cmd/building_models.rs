//! 3D building models (ARutGIS, `rustgis_map::building_models`): a `.rgisbuilding` file placed on the map
//! as a polygon layer raised by its fields, where the real building stands or anywhere else.

use rustgis_geom::Coord;
use rustgis_map::building_models::{BASE, HEIGHT, Model, PART};
use rustgis_map::{Renderer, Rgba};
use serde_json::{Value, json};

use super::{f, ps};
use crate::policy::{Effect, Effects};
use crate::{CmdResult, CommandSpec as C, Session};

pub fn commands() -> Vec<C> {
    vec![C::new("building.open", "Open 3D Building Model", "View › Scene", open).roles(&[]).effects(Effects::NONE.with(Effect::Files)).params(
        r#"{"path"?: "*.rgisbuilding", "text"?: the model's JSON, "data"?: base64 file, "lon"?: number, "lat"?: number (WGS 84, the model's middle; default where the real building stands), "rotation"?: degrees clockwise from how the real building stands, "name"?: text, "language"?: en|th (of the layer's name without "name"; default en)} (adds a polygon layer raised by its fields; it stands up on a tilted map)"#,
    )]
}

/// Runs where it is called: a model is at most 20,000 blocks, placed in well under a second.
fn open(s: &mut Session, p: &Value) -> CmdResult {
    let number = |k: &str| match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => f(p, k).filter(|v| v.is_finite()).map(Some).ok_or(format!("{k} is a number")),
    };
    let (lon, lat, rotation) = (number("lon")?, number("lat")?, number("rotation")?.unwrap_or(0.0).rem_euclid(360.0));
    let language = ps(p, "language").unwrap_or("en");
    if !["en", "th"].contains(&language) {
        return Err("language is en or th".into());
    }
    let m = Model::parse(&super::items::read_text(p)?)?;
    let at = match (lon, lat) {
        (Some(lon), Some(lat)) => Coord::new(lon, lat),
        (None, None) => Coord::new(m.place[0], m.place[1]),
        _ => return Err("give both lon and lat, or neither (where the real building stands)".into()),
    };
    if !(-180.0..=180.0).contains(&at.x) || !(-85.0..=85.0).contains(&at.y) {
        return Err("lon is -180 to 180 and lat -85 to 85".into());
    }
    let name = ps(p, "name").map(str::trim).filter(|n| !n.is_empty()).unwrap_or(m.name.in_language(language));
    let id = super::layer::add_dataset(s, m.place(name, at, rotation));
    s.run("layer.symbology", &json!({"layer": id, "type": "unique", "field": PART}))?;
    if let Some(Renderer::Unique { classes, .. }) = s.map_mut().layer_mut(id).map(|l| &mut l.renderer) {
        for (value, symbol) in classes {
            if let Some(c) = m.materials.iter().find(|c| c.name == *value).and_then(|c| Rgba::from_hex(&c.color)) {
                symbol.fill = c;
                // A block's edges in its own colour: a wall in pieces shows no seams.
                symbol.stroke = c;
            }
        }
    }
    s.run("layer.extrusion", &json!({"layer": id, "type": "field", "field": HEIGHT, "factor": 1}))?;
    s.run("layer.extrusionBase", &json!({"layer": id, "field": BASE}))?;
    s.run("layer.lightShadow", &json!({"layer": id, "lighting": true, "shadows": true}))?;
    let name = s.map().layer(id).map(|l| l.name.clone()).unwrap_or_default();
    s.notify(format!("{name}: {}", m.note.in_language(language)), false);
    Ok(
        json!({"layer": id, "name": name, "pieces": m.pieces(), "height": m.height(), "lon": at.x, "lat": at.y, "rotation": rotation, "bearing": (m.bearing + rotation).rem_euclid(360.0), "reach": m.reach()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> String {
        json!({"format": 1, "id": "t", "name": {"en": "House", "th": "บ้าน"}, "note": {"en": "By eye", "th": "ประมาณ"}, "place": [100.5, 13.8], "bearing": 30,
            "materials": [{"name": "wall", "color": "#FFFFFF"}, {"name": "brick", "color": "#8C3B2E"}],
            "pieces": [[0, 0, 3, [0, 0, 8, 0, 8, 6, 0, 6]], [1, 3, 5, [0, 0, 8, 0, 8, 6, 0, 6]]]})
        .to_string()
    }

    #[test]
    fn a_model_file_is_placed_undone_and_reopened() {
        let mut s = Session::new(crate::Project::default());
        let before = s.map().layers.len();
        let v = s.run("building.open", &json!({"text": small(), "language": "th"})).unwrap();
        assert_eq!((v["lon"].as_f64(), v["name"].as_str(), v["pieces"].as_u64()), (Some(100.5), Some("บ้าน"), Some(2)));
        let check = |s: &Session| {
            let l = s.map().layer_by_name("บ้าน").unwrap();
            assert_eq!(l.dataset.features.len(), 2);
            let x = l.extrusion.as_ref().unwrap();
            assert_eq!((x.field.as_deref(), x.base_field.as_deref()), (Some(HEIGHT), Some(BASE)));
            let Renderer::Unique { classes, .. } = &l.renderer else { panic!("a class a material") };
            assert_eq!(classes.iter().find(|c| c.0 == "brick").map(|c| c.1.fill), Rgba::from_hex("#8C3B2E"));
        };
        check(&s);
        let text = serde_json::to_string(&s.project).unwrap();
        s.run("edit.undo", &json!({})).unwrap();
        assert_eq!(s.map().layers.len(), before, "one undo takes it all away");
        check(&Session::new(crate::Project::from_json(&text).unwrap()));
    }

    /// The project's own models, which are files beside the program.
    #[test]
    fn every_model_of_the_project_opens() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../building-models");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.extension().is_some_and(|x| x == "rgisbuilding") {
                let mut s = Session::new(crate::Project::default());
                let v = s.run("building.open", &json!({"path": path.to_string_lossy()})).unwrap();
                assert!(v["height"].as_f64().unwrap() > 10.0, "{path:?}");
                n += 1;
            }
        }
        assert!(n >= 3, "{n}");
    }

    #[test]
    fn a_file_or_place_that_is_not_one_is_refused() {
        let mut s = Session::new(crate::Project::default());
        let before = s.map().layers.len();
        let text = small();
        for bad in [
            json!({}),
            json!({"text": "{}"}),
            json!({"text": "no"}),
            json!({"text": text, "lon": 100.5}),
            json!({"text": text, "lon": 100.5, "lat": 95}),
            json!({"text": text, "rotation": "x"}),
            json!({"text": text, "language": "xx"}),
        ] {
            assert!(s.run("building.open", &bad).is_err(), "{bad}");
        }
        assert_eq!(s.map().layers.len(), before);
    }
}
