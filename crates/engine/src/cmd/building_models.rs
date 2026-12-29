//! The building library (ARutGIS, `rustgis_map::building_models`): its models listed, and one placed on
//! the map as a polygon layer raised by its fields, where the real building stands or anywhere else.

use rustgis_geom::Coord;
use rustgis_map::building_models::{BASE, HEIGHT, Model, PART, library};
use rustgis_map::{Renderer, Rgba};
use serde_json::{Value, json};

use super::{f, ps};
use crate::policy::Effects;
use crate::{CmdResult, CommandSpec as C, Session};

pub fn commands() -> Vec<C> {
    vec![
        C::new("building.library", "Building Library", "View › Scene", list).roles(&[]).effects(Effects::NONE).view().params(
            r#"{} (the 3D building models that come with the program: id, name, note on how true each is, height in metres, and lon and lat where the real building stands)"#,
        ),
        C::new("building.place", "Place Library Building", "View › Scene", place).roles(&[]).effects(Effects::NONE).params(
            r#"{"model": "an id from building.library", "lon"?: number, "lat"?: number (WGS 84, the building's middle; default where the real building stands), "rotation"?: degrees clockwise from how the real building stands, "name"?: text} (adds a polygon layer raised by its fields; it stands up on a tilted map)"#,
        ),
    ]
}

fn list(_: &mut Session, _: &Value) -> CmdResult {
    let models: Vec<Value> = library()
        .iter()
        .map(|m| {
            json!({"id": m.id, "name": m.name.en, "nameTh": m.name.th, "note": m.note.en, "height": m.height(), "pieces": m.pieces(), "lon": m.place[0], "lat": m.place[1]})
        })
        .collect();
    Ok(json!({"models": models}))
}

fn model(p: &Value) -> Result<&'static Model, String> {
    let id = ps(p, "model").ok_or("model is required: an id from building.library")?;
    library().iter().find(|m| m.id == id).ok_or_else(|| {
        let ids: Vec<&str> = library().iter().map(|m| m.id.as_str()).collect();
        format!("the building library has no '{id}': it has {}", ids.join(", "))
    })
}

fn place(s: &mut Session, p: &Value) -> CmdResult {
    let m = model(p)?;
    let number = |k: &str| match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(_) => f(p, k).filter(|v| v.is_finite()).map(Some).ok_or(format!("{k} is a number")),
    };
    let at = match (number("lon")?, number("lat")?) {
        (Some(lon), Some(lat)) => Coord::new(lon, lat),
        (None, None) => Coord::new(m.place[0], m.place[1]),
        _ => return Err("give both lon and lat, or neither (where the real building stands)".into()),
    };
    if !(-180.0..=180.0).contains(&at.x) || !(-85.0..=85.0).contains(&at.y) {
        return Err("lon is -180 to 180 and lat -85 to 85".into());
    }
    let rotation = number("rotation")?.unwrap_or(0.0).rem_euclid(360.0);
    let name = ps(p, "name").map(str::trim).filter(|n| !n.is_empty()).unwrap_or(&m.name.en);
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
    s.notify(format!("{name}: {}", m.note.en), false);
    Ok(
        json!({"layer": id, "name": name, "pieces": m.pieces(), "height": m.height(), "lon": at.x, "lat": at.y, "rotation": rotation, "bearing": (m.bearing + rotation).rem_euclid(360.0), "reach": m.reach()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_building_is_placed_undone_and_reopened() {
        let mut s = Session::new(crate::Project::default());
        let models = s.run("building.library", &json!({})).unwrap();
        let first = &models["models"][0];
        let before = s.map().layers.len();
        let v = s.run("building.place", &json!({"model": first["id"], "name": "ตึก"})).unwrap();
        assert_eq!((v["lon"].as_f64(), v["name"].as_str()), (first["lon"].as_f64(), Some("ตึก")));
        let check = |s: &Session| {
            let l = s.map().layer_by_name("ตึก").unwrap();
            assert_eq!(l.dataset.features.len() as u64, first["pieces"].as_u64().unwrap());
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

    #[test]
    fn a_place_that_is_not_one_is_refused() {
        let mut s = Session::new(crate::Project::default());
        let id = library()[0].id.as_str();
        for bad in [
            json!({}),
            json!({"model": "nope"}),
            json!({"model": id, "lon": 100.5}),
            json!({"model": id, "lon": 100.5, "lat": 95}),
            json!({"model": id, "rotation": "x"}),
        ] {
            assert!(s.run("building.place", &bad).is_err(), "{bad}");
        }
        assert!(s.map().layer_by_name(&library()[0].name.en).is_none());
    }
}
