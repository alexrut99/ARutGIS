//! The 3D scene's commands (ARutGIS): `scene.set`, `scene.layer`, `scene.camera`,
//! `scene.remove` and its exports.

use serde_json::json;

use super::{dem_b64, world};
use crate::Session;

/// The world's sample with a DEM (about 3 km a side at 45° N) and a layer of two wells on it.
fn with_wells() -> (Session, String) {
    let mut s = world();
    s.run("layer.addDataBytes", &json!({"fileName": "dem.tif", "data": dem_b64()})).unwrap();
    let dem = s.map().layers.iter().find(|l| l.is_raster()).unwrap().name.clone();
    let wells = json!({"type": "FeatureCollection", "features": [
        {"type": "Feature", "properties": {"ชื่อ": "บ่อ 1", "ลึก": 80, "น้ำ": 12.5}, "geometry": {"type": "Point", "coordinates": [10.01, 45.02]}},
        {"type": "Feature", "properties": {"ชื่อ": "บ่อ 2", "ลึก": null, "น้ำ": null}, "geometry": {"type": "Point", "coordinates": [10.03, 45.02]}}]});
    s.run("layer.addDataText", &json!({"fileName": "บ่อ.geojson", "text": wells.to_string()})).unwrap();
    (s, dem)
}

#[test]
fn a_scene_is_set_over_a_dem_and_stands_wells_up() {
    let (mut s, dem) = with_wells();
    // No scene yet: the layer and camera commands say so.
    assert!(s.run("scene.layer", &json!({"layer": "บ่อ"})).unwrap_err().contains("no 3D scene"));
    assert!(s.run("scene.camera", &json!({"turn": 10})).unwrap_err().contains("no 3D scene"));
    let v = s.run("scene.set", &json!({"dem": dem, "exaggeration": 2})).unwrap();
    // Over the DEM's extent by default, about 3.2 × 4.5 km... at 45° N, 0.04° a side.
    let size = v["groundSize"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
    assert!((3_000.0..3_300.0).contains(&size[0]) && (4_300.0..4_600.0).contains(&size[1]), "{size:?}");
    assert_eq!(v["exaggeration"], 2.0);
    // A well layer finds its fields, whatever their case, and needs a depth.
    assert!(s.run("scene.layer", &json!({"layer": "บ่อ"})).unwrap_err().contains("depth field"));
    assert!(s.run("scene.layer", &json!({"layer": "บ่อ", "depth": "nope"})).unwrap_err().contains("no field 'nope'"));
    assert!(s.run("scene.layer", &json!({"layer": "บ่อ", "kind": "extrude", "height": "ลึก"})).unwrap_err().contains("of polygons"));
    let v = s.run("scene.layer", &json!({"layer": "บ่อ", "depth": "ลึก", "water": "น้ำ", "label": "ชื่อ", "color": "#c03030"})).unwrap();
    assert_eq!(
        v["layers"][0],
        json!({"layer": "บ่อ", "kind": "well", "depth": "ลึก", "water": "น้ำ", "label": "ชื่อ", "color": [192, 48, 48, 255], "heightM": 10.0})
    );
    // Changed again, the rest kept.
    let v = s.run("scene.layer", &json!({"layer": "บ่อ", "size": 30, "color": null})).unwrap();
    assert_eq!(v["layers"][0]["size"], 30.0);
    assert!(v["layers"][0].get("color").is_none() && v["layers"][0]["water"] == "น้ำ");
    // The camera keeps to its ranges, and resets.
    let c = s.run("scene.camera", &json!({"heading": 350, "turn": 20, "tilt": 120})).unwrap();
    assert_eq!((c["heading"].as_f64().unwrap().round(), c["tilt"].as_f64().unwrap()), (10.0, 120.0));
    assert!(s.run("scene.camera", &json!({"tilt": 200})).unwrap_err().contains("tilt"));
    assert!(s.run("scene.camera", &json!({"spin": 1})).unwrap_err().contains("no 'spin'"));
    let c = s.run("scene.camera", &json!({"reset": true})).unwrap();
    assert_eq!(c["heading"], 30.0);
    // Wrong settings are refused, the scene as it was.
    for (bad, said) in [
        (json!({"exaggeration": 0}), "exaggeration"),
        (json!({"groundOpacity": 2}), "groundOpacity"),
        (json!({"dem": "บ่อ"}), "isn't a raster layer"),
        (json!({"bbox": [10, 45, 10.0000001, 45.0000001]}), "degrees"),
        (json!({"extent": "view", "bbox": [10, 45, 11, 46]}), "one of"),
        (json!({"walls": "#12345678"}), "opaque"),
        (json!({"colour": "#ffffff"}), "no 'colour'"),
    ] {
        assert!(s.run("scene.set", &bad).unwrap_err().contains(said), "{bad}");
    }
    assert_eq!(s.map().scene.as_ref().unwrap().exaggeration, 2.0);
    // A layer taken out of the scene, then the scene off the map.
    let v = s.run("scene.layer", &json!({"layer": "บ่อ", "remove": true})).unwrap();
    assert!(v.get("layers").is_none());
    assert_eq!(s.run("scene.remove", &json!({})).unwrap()["removed"], true);
    assert!(s.map().scene.is_none());
}

#[test]
fn a_scene_follows_its_layers_renamed_and_is_saved_with_its_map() {
    let (mut s, dem) = with_wells();
    s.run("scene.set", &json!({"dem": dem})).unwrap();
    s.run("scene.layer", &json!({"layer": "บ่อ", "depth": "ลึก"})).unwrap();
    s.run("layer.rename", &json!({"layer": "บ่อ", "name": "บ่อบาดาล"})).unwrap();
    s.run("layer.rename", &json!({"layer": dem, "name": "ความสูง"})).unwrap();
    let scene = s.map().scene.clone().unwrap();
    assert_eq!((scene.dem.as_deref(), scene.layers[0].layer.as_str()), (Some("ความสูง"), "บ่อบาดาล"));
    // Saved, the project requires what keeps it; opened, it is there.
    let (text, _) = s.project.saved_text(None).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(doc["requires"].as_array().unwrap().iter().any(|r| r == "scene-3d"), "{}", doc["requires"]);
    let mut t = Session::new(crate::Project::default());
    t.run("project.openText", &json!({"text": text})).unwrap();
    assert_eq!(t.map().scene.as_ref(), Some(&scene));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_scene_is_written_as_an_image_and_an_orbit() {
    let (mut s, dem) = with_wells();
    let dir = std::env::temp_dir().join(format!("rustgis-scene3d-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Not without a scene.
    let png = dir.join("ฉาก.png").display().to_string();
    assert!(s.run("scene.export", &json!({"path": png})).unwrap_err().contains("no 3D scene"));
    s.run("scene.set", &json!({"dem": dem})).unwrap();
    s.run("scene.layer", &json!({"layer": "บ่อ", "depth": "ลึก"})).unwrap();
    assert!(s.run("scene.export", &json!({"path": dir.join("a.jpg").display().to_string()})).unwrap_err().contains(".png"));
    assert!(s.run("scene.export", &json!({"path": png, "width": 10})).unwrap_err().contains("width"));
    let v = s.run("scene.export", &json!({"path": png, "width": 200, "height": 120, "smooth": 1})).unwrap();
    assert_eq!((v["width"].as_u64(), v["height"].as_u64()), (Some(200), Some(120)));
    let img = image::load_from_memory(&std::fs::read(&png).unwrap()).unwrap();
    assert_eq!((img.width(), img.height()), (200, 120));
    // The well without a depth is said.
    assert!(
        s.notices.iter().any(|n| n.text.contains("1 wells of บ่อ have no depth")),
        "{:?}",
        s.notices.iter().map(|n| &n.text).collect::<Vec<_>>()
    );
    let gif = dir.join("orbit.gif").display().to_string();
    let v = s.run("scene.exportOrbit", &json!({"path": gif, "frames": 4, "width": 96, "height": 64})).unwrap();
    assert_eq!(v["frames"], 4);
    assert!(std::fs::read(&gif).unwrap().starts_with(b"GIF89a"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A saved project's scene is read back whole (the schema fixture `scene_3d.rgis`), its
/// layers as they were named though the map doesn't hold them: drawing leaves them out, said.
#[test]
fn a_saved_scene_is_read_back() {
    let p = crate::Project::from_json(include_str!("../../../../schema/fixtures/scene_3d.rgis")).unwrap();
    let scene = p.maps[0].scene.clone().unwrap();
    assert_eq!((scene.dem.as_deref(), scene.exaggeration, scene.ground_opacity, scene.depth), (Some("dem"), 2.0, 0.5, Some(120.0)));
    assert_eq!(scene.layers.iter().map(|l| l.kind.code()).collect::<Vec<_>>(), ["well", "extrude", "point", "well", "panel"]);
    assert_eq!(scene.layers[3].from.as_deref(), Some("FROM_M"), "a borehole by its intervals");
    assert_eq!(scene.layers[4].bottom_end.as_deref(), Some("BOT_B"), "a section's panels");
    assert_eq!(scene.camera.tilt, 110.0);
    assert!(!scene.ruler, "its ruler turned off");
    assert_eq!(scene.depth_exaggeration, 3.0, "what is under the ground stretched");
    assert_eq!(scene.ruler_step, Some(25.0), "its ruler marked every 25 m");
    assert_eq!(
        (scene.ruler_min, scene.ruler_max, scene.ruler_from),
        (Some(-200.0), Some(1500.0), Some(10.0)),
        "from -200 m to 1,500 m, counted from 10 m"
    );
    assert_eq!((scene.grid, scene.grid_step, scene.grid_z_step), (true, Some(500.0), Some(25.5)), "its grid, every 500 m and 25.5 m");
    // Saved again, it requires what the fixture says.
    let mut again = crate::Project::from_json(include_str!("../../../../schema/fixtures/scene_3d.rgis")).unwrap();
    let (text, _) = again.saved_text(None).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(doc["requires"].as_array().is_some_and(|r| r.contains(&json!("scene-grid"))), "{}", doc["requires"]);
    assert!(scene.check().is_ok());
}

/// A saved scene that can't be drawn (a hand-edited file) is left out on reading, and said.
#[test]
fn a_saved_scene_that_cant_be_drawn_is_left_out_and_said() {
    let mut doc: serde_json::Value = serde_json::from_str(include_str!("../../../../schema/fixtures/scene_3d.rgis")).unwrap();
    doc["maps"][0]["scene"]["exaggeration"] = json!(-2);
    let p = crate::Project::from_json(&doc.to_string()).unwrap();
    assert!(p.maps[0].scene.is_none());
    let said: Vec<String> = p.read_notices.iter().map(|(_, n)| n.english()).collect();
    assert!(said.iter().any(|n| n.contains("its 3D scene can't be drawn") && n.contains("exaggeration")), "{said:?}");
    // A good one says nothing.
    let p = crate::Project::from_json(include_str!("../../../../schema/fixtures/scene_3d.rgis")).unwrap();
    assert!(!p.read_notices.iter().any(|(_, n)| n.english().contains("3D scene")));
}

/// A scene over the map's view is placed in Web Mercator whatever the map is drawn in.
#[test]
fn a_scene_over_the_view_of_a_projected_map_is_where_the_view_is() {
    let mut s = world();
    s.view_size = (800.0, 600.0);
    s.run("map.goToXY", &json!({"lon": 100.5, "lat": 13.75, "scale": 200000})).unwrap();
    s.run("map.viewMode", &json!({"mode": "local"})).unwrap();
    assert_ne!(s.map().projection, rustgis_map::Projection::WebMercator);
    let v = s.run("scene.set", &json!({"extent": "view"})).unwrap();
    let e: Vec<f64> = v["extent"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    let mid = rustgis_geom::merc_to_lonlat(rustgis_geom::Coord::new((e[0] + e[2]) / 2.0, (e[1] + e[3]) / 2.0));
    assert!((mid.x - 100.5).abs() < 0.05 && (mid.y - 13.75).abs() < 0.05, "{mid:?} from {e:?}");
}

/// A streamed layer whose source can't be read for the scene's export has its failure shown on
/// the live layer, as Export Map's does.
#[test]
fn a_scene_export_marks_a_streamed_layer_it_couldnt_read() {
    let (mut s, dem) = with_wells();
    let dir = std::env::temp_dir().join(format!("rustgis-scene3d-gone-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    s.run("scene.set", &json!({"dem": dem, "extent": "dem"})).unwrap();
    s.run("scene.layer", &json!({"layer": "บ่อ", "depth": "ลึก"})).unwrap();
    let li = s.map().layers.iter().position(|l| l.name == "บ่อ").unwrap();
    let mut src = rustgis_map::source::SourceLayer::default();
    src.path = Some(dir.join("gone.fgb").display().to_string());
    s.map_mut().layers[li].source = Some(src);
    let png = dir.join("ฉาก.png").display().to_string();
    s.run("scene.export", &json!({"path": png, "width": 120, "height": 80, "smooth": 1})).unwrap();
    // The OS's own words for a missing file differ (Windows: "cannot find the file").
    let error = s.map().layers[li].source.as_ref().and_then(|src| src.error.clone());
    assert!(error.is_some_and(|e| !e.is_empty()), "the failure shows on the layer");
    let said: Vec<&String> = s.notices.iter().map(|n| &n.text).collect();
    assert!(said.iter().any(|n| n.contains("บ่อ may be missing from the scene")), "{said:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A study area over a streamed layer's extent takes the whole of its source, not the part read.
#[test]
fn a_scene_over_a_streamed_layers_extent_takes_its_whole_source() {
    use rustgis_data::source::{Batch, FeatureSource, Request, SourceInfo};
    struct Nothing(SourceInfo);
    impl FeatureSource for Nothing {
        fn info(&self) -> &SourceInfo {
            &self.0
        }
        fn read(&self, _: &Request) -> rustgis_data::Result<Batch> {
            Ok(Batch::default())
        }
    }
    let (mut s, _) = with_wells();
    let li = s.map().layers.iter().position(|l| l.name == "บ่อ").unwrap();
    let ds = s.map().layers[li].dataset.clone();
    let info = SourceInfo {
        name: ds.name.clone(),
        crs_block: None,
        format: "test",
        geometry_type: ds.geometry_type,
        fields: ds.fields.clone(),
        extent: rustgis_geom::Extent::new(10.0, 45.0, 10.2, 45.1),
        count: Some(1000),
        crs: "EPSG:4326".into(),
        indexed: true,
        notes: Default::default(),
        zm_dropped: false,
    };
    // Nothing read of it yet.
    s.map_mut().layers[li].dataset.features = Vec::new().into();
    s.map_mut().layers[li].source = Some(rustgis_map::source::SourceLayer::from_path("บ่อ.fgb", None, Box::new(Nothing(info))));
    let v = s.run("scene.set", &json!({"extentOf": "บ่อ"})).unwrap();
    let e: Vec<f64> = v["extent"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    let (a, c) = (
        rustgis_geom::merc_to_lonlat(rustgis_geom::Coord::new(e[0], e[1])),
        rustgis_geom::merc_to_lonlat(rustgis_geom::Coord::new(e[2], e[3])),
    );
    assert!(a.x < 10.0 && a.y < 45.0 && c.x > 10.2 && c.y > 45.1, "{a:?} {c:?}");
}

/// A scene's ruler of heights: on by default, turned off and on by `scene.set`, kept with the
/// map (only when off: a scene saved before it had one shows it), and drawn on an exported image
/// as on the screen.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_scene_ruler_is_set_kept_and_exported() {
    let (mut s, dem) = with_wells();
    let dir = std::env::temp_dir().join(format!("rustgis-scene3d-ruler-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let v = s
        .run("scene.set", &json!({"dem": dem, "exaggeration": 5, "depth": 1500, "camera": {"heading": 30, "tilt": 75, "zoom": 1.5}}))
        .unwrap();
    assert_eq!(v["ruler"], true);
    let shot = |s: &mut Session, name: &str| {
        let p = dir.join(name).display().to_string();
        s.run("scene.export", &json!({"path": p, "width": 400, "height": 300, "smooth": 1})).unwrap();
        image::load_from_memory(&std::fs::read(&p).unwrap()).unwrap().to_rgba8().into_raw()
    };
    let on = shot(&mut s, "on.png");
    assert!(s.run("scene.set", &json!({"ruler": "no"})).unwrap_err().contains("true or false"));
    assert_eq!(s.run("scene.set", &json!({"ruler": false})).unwrap()["ruler"], false);
    let off = shot(&mut s, "off.png");
    let differ = on.chunks(4).zip(off.chunks(4)).filter(|(a, b)| a != b).count();
    assert!(differ > 100, "the ruler is on the image: {differ} pixels");
    let (text, _) = s.project.saved_text(None).unwrap();
    assert!(text.contains("\"ruler\":false"));
    // Off, the project and a map file require what keeps it: 0.7.1 knew scenes but not their
    // ruler, and would save the scene with it on again.
    let requires = |text: &str| -> Vec<String> {
        let doc: serde_json::Value = serde_json::from_str(text).unwrap();
        doc["requires"].as_array().map(|r| r.iter().filter_map(|c| c.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    assert!(requires(&text).contains(&"scene-ruler".to_string()), "{:?}", requires(&text));
    let map_file = crate::project::map_file_bytes(s.map()).unwrap();
    assert!(requires(std::str::from_utf8(&map_file).unwrap()).contains(&"scene-ruler".to_string()));
    assert!(crate::project::CAPABILITIES.contains(&"scene-ruler"), "this version reads what it writes");
    let mut t = Session::new(crate::Project::default());
    t.run("project.openText", &json!({"text": text})).unwrap();
    assert!(!t.map().scene.as_ref().unwrap().ruler);
    s.run("scene.set", &json!({"ruler": true})).unwrap();
    let (text, _) = s.project.saved_text(None).unwrap();
    assert!(!text.contains("\"ruler\""), "on, as a scene saved before it, it isn't written");
    assert!(!requires(&text).contains(&"scene-ruler".to_string()) && requires(&text).contains(&"scene-3d".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What is under the lowest ground stretched: the block drawn deeper, its depth still the
/// metres asked; saved, a project and a map file require what keeps it (0.7.2 would draw it in
/// true metres and save it so).
#[test]
fn what_is_under_the_ground_is_stretched_and_kept() {
    let (mut s, dem) = with_wells();
    s.run("scene.set", &json!({"dem": dem, "exaggeration": 2, "depth": 200})).unwrap();
    for bad in [json!(0), json!(51), json!("two")] {
        assert!(s.run("scene.set", &json!({"depthExaggeration": bad})).unwrap_err().contains("depthExaggeration"));
    }
    let v = s.run("scene.set", &json!({"depthExaggeration": 4})).unwrap();
    assert_eq!((v["depthExaggeration"].as_f64(), v["depth"].as_f64()), (Some(4.0), Some(200.0)));
    let (text, _) = s.project.saved_text(None).unwrap();
    let requires = |text: &str| -> Vec<String> {
        let doc: serde_json::Value = serde_json::from_str(text).unwrap();
        doc["requires"].as_array().map(|r| r.iter().filter_map(|c| c.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    assert!(requires(&text).contains(&"scene-depth-exaggeration".to_string()), "{:?}", requires(&text));
    let map_file = crate::project::map_file_bytes(s.map()).unwrap();
    assert!(requires(std::str::from_utf8(&map_file).unwrap()).contains(&"scene-depth-exaggeration".to_string()));
    assert!(crate::project::CAPABILITIES.contains(&"scene-depth-exaggeration"), "this version reads what it writes");
    let mut t = Session::new(crate::Project::default());
    t.run("project.openText", &json!({"text": text})).unwrap();
    assert_eq!(t.map().scene.as_ref().unwrap().depth_exaggeration, 4.0);
    // Back to true metres: not written, nor required.
    s.run("scene.set", &json!({"depthExaggeration": 1})).unwrap();
    let (text, _) = s.project.saved_text(None).unwrap();
    assert!(!text.contains("depthExaggeration") && !requires(&text).contains(&"scene-depth-exaggeration".to_string()));
}

/// The ruler marked at a step asked, and the block's colour: set, saved, read back; the step
/// requires what keeps it (0.7.3 would mark its own and save the scene without it). Null is
/// automatic again, and nothing is written for it.
#[test]
fn the_rulers_step_and_the_blocks_colour_are_set_and_kept() {
    let (mut s, dem) = with_wells();
    s.run("scene.set", &json!({"dem": dem})).unwrap();
    for bad in [json!(0), json!(-5), json!(30_000), json!("ten")] {
        assert!(s.run("scene.set", &json!({"rulerStep": bad})).unwrap_err().contains("rulerStep"), "{bad}");
    }
    assert!(s.run("scene.set", &json!({"walls": "#11223380"})).unwrap_err().contains("opaque"));
    let v = s.run("scene.set", &json!({"rulerStep": 25, "walls": "#6B4F3A"})).unwrap();
    assert_eq!(v["rulerStep"].as_f64(), Some(25.0));
    let (text, _) = s.project.saved_text(None).unwrap();
    let requires = |text: &str| -> Vec<String> {
        let doc: serde_json::Value = serde_json::from_str(text).unwrap();
        doc["requires"].as_array().map(|r| r.iter().filter_map(|c| c.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    assert!(requires(&text).contains(&"scene-ruler-step".to_string()), "{:?}", requires(&text));
    let map_file = crate::project::map_file_bytes(s.map()).unwrap();
    assert!(requires(std::str::from_utf8(&map_file).unwrap()).contains(&"scene-ruler-step".to_string()));
    assert!(crate::project::CAPABILITIES.contains(&"scene-ruler-step"), "this version reads what it writes");
    let mut t = Session::new(crate::Project::default());
    t.run("project.openText", &json!({"text": text})).unwrap();
    let back = t.map().scene.clone().unwrap();
    assert_eq!((back.ruler_step, back.walls), (Some(25.0), rustgis_map::Rgba::rgb(0x6B, 0x4F, 0x3A)));
    // Undone, the scene is as it was.
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.map().scene.as_ref().unwrap().ruler_step, None);
    s.run("edit.redo", &json!({})).unwrap();
    s.run("scene.set", &json!({"rulerStep": null})).unwrap();
    let (text, _) = s.project.saved_text(None).unwrap();
    assert!(!text.contains("rulerStep") && !requires(&text).contains(&"scene-ruler-step".to_string()));
}

/// The ruler between heights asked and counted from one: set, saved, read back, required (0.7.4
/// would stand it on the block and count from 0 m); a foot not below its top is refused, and
/// null is automatic again, nothing written for it.
#[test]
fn the_rulers_heights_are_set_and_kept() {
    let (mut s, dem) = with_wells();
    s.run("scene.set", &json!({"dem": dem})).unwrap();
    for key in ["rulerMin", "rulerMax", "rulerFrom"] {
        for bad in [json!(25_000), json!(-25_000), json!("high")] {
            assert!(s.run("scene.set", &json!({key: bad})).unwrap_err().contains(key), "{key} {bad}");
        }
    }
    assert!(s.run("scene.set", &json!({"rulerMin": 900, "rulerMax": 400})).unwrap_err().contains("below"));
    assert!(s.map().scene.as_ref().unwrap().ruler_min.is_none(), "nothing set by a refused change");
    let v = s.run("scene.set", &json!({"rulerMin": -150, "rulerMax": 1200.5, "rulerFrom": 37})).unwrap();
    assert_eq!((v["rulerMin"].as_f64(), v["rulerMax"].as_f64(), v["rulerFrom"].as_f64()), (Some(-150.0), Some(1200.5), Some(37.0)));
    let (text, _) = s.project.saved_text(None).unwrap();
    let requires = |text: &str| -> Vec<String> {
        let doc: serde_json::Value = serde_json::from_str(text).unwrap();
        doc["requires"].as_array().map(|r| r.iter().filter_map(|c| c.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    assert!(requires(&text).contains(&"scene-ruler-range".to_string()), "{:?}", requires(&text));
    let map_file = crate::project::map_file_bytes(s.map()).unwrap();
    assert!(requires(std::str::from_utf8(&map_file).unwrap()).contains(&"scene-ruler-range".to_string()));
    assert!(crate::project::CAPABILITIES.contains(&"scene-ruler-range"), "this version reads what it writes");
    let mut t = Session::new(crate::Project::default());
    t.run("project.openText", &json!({"text": text})).unwrap();
    let back = t.map().scene.clone().unwrap();
    assert_eq!((back.ruler_min, back.ruler_max, back.ruler_from), (Some(-150.0), Some(1200.5), Some(37.0)));
    // Undone, the scene is as it was.
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!(s.map().scene.as_ref().unwrap().ruler_max, None);
    s.run("edit.redo", &json!({})).unwrap();
    // One alone is enough to require it.
    s.run("scene.set", &json!({"rulerMin": null, "rulerMax": null})).unwrap();
    let (text, _) = s.project.saved_text(None).unwrap();
    assert!(requires(&text).contains(&"scene-ruler-range".to_string()));
    s.run("scene.set", &json!({"rulerFrom": null})).unwrap();
    let (text, _) = s.project.saved_text(None).unwrap();
    assert!(!text.contains("rulerFrom") && !text.contains("rulerMin") && !requires(&text).contains(&"scene-ruler-range".to_string()));
}

/// The scene's grid of eastings, northings and heights: off by default, turned on with its
/// steps in range or automatic, kept in the project (which then requires `scene-grid`), undone,
/// and drawn on an exported picture.
#[test]
fn the_scenes_grid_is_set_kept_and_exported() {
    let (mut s, dem) = with_wells();
    s.run("scene.set", &json!({"dem": dem})).unwrap();
    assert!(!s.map().scene.as_ref().unwrap().grid, "off by default");
    for (key, bad) in [("gridStep", json!(0.5)), ("gridStep", json!(3_000_000)), ("gridZStep", json!(0.01)), ("gridZStep", json!("tall"))] {
        assert!(s.run("scene.set", &json!({key: bad})).unwrap_err().contains(key), "{key} {bad}");
    }
    assert!(s.run("scene.set", &json!({"grid": "yes"})).unwrap_err().contains("grid is true or false"));
    let v = s.run("scene.set", &json!({"grid": true, "gridStep": 500, "gridZStep": 25.5})).unwrap();
    assert_eq!((v["grid"].as_bool(), v["gridStep"].as_f64(), v["gridZStep"].as_f64()), (Some(true), Some(500.0), Some(25.5)));
    let requires = |s: &mut Session| -> Vec<String> {
        let (text, _) = s.project.saved_text(None).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        doc["requires"].as_array().map(|r| r.iter().filter_map(|c| c.as_str().map(String::from)).collect()).unwrap_or_default()
    };
    assert!(requires(&mut s).contains(&"scene-grid".to_string()), "{:?}", requires(&mut s));
    assert!(crate::project::CAPABILITIES.contains(&"scene-grid"), "this version reads what it writes");
    let (text, _) = s.project.saved_text(None).unwrap();
    let mut t = Session::new(crate::Project::default());
    t.run("project.openText", &json!({"text": text})).unwrap();
    let back = t.map().scene.clone().unwrap();
    assert_eq!((back.grid, back.grid_step, back.grid_z_step), (true, Some(500.0), Some(25.5)));
    // Drawn on an export: the picture differs from one without it.
    let dir = std::env::temp_dir().join(format!("arutgis-scene-grid-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let export = |s: &mut Session, name: &str| {
        let path = dir.join(name);
        s.run("scene.export", &json!({"path": path.display().to_string(), "width": 320, "height": 240})).unwrap();
        std::fs::read(path).unwrap()
    };
    let with = export(&mut s, "with.png");
    s.run("edit.undo", &json!({})).unwrap();
    assert!(!s.map().scene.as_ref().unwrap().grid, "undone");
    assert!(!requires(&mut s).contains(&"scene-grid".to_string()));
    let without = export(&mut s, "without.png");
    assert_ne!(with, without, "the grid is drawn on the picture");
    // Automatic steps given back, then off: nothing of it saved.
    s.run("edit.redo", &json!({})).unwrap();
    s.run("scene.set", &json!({"grid": false, "gridStep": null, "gridZStep": null})).unwrap();
    let (text, _) = s.project.saved_text(None).unwrap();
    assert!(!text.contains("gridStep") && !text.contains("\"grid\"") && !requires(&mut s).contains(&"scene-grid".to_string()));
    std::fs::remove_dir_all(&dir).ok();
}

/// Two wells about 1.6 km apart on the DEM, their logs and a section line past them, and what the
/// groundwater tools make of them.
fn with_logs() -> (Session, String) {
    let (mut s, dem) = with_wells();
    let wells = json!({"type": "FeatureCollection", "features": [
        {"type": "Feature", "properties": {"id": 1, "z": 100.0, "swl": 12.0}, "geometry": {"type": "Point", "coordinates": [10.01, 45.02]}},
        {"type": "Feature", "properties": {"id": 2, "z": 110.0, "swl": 20.0}, "geometry": {"type": "Point", "coordinates": [10.03, 45.02]}}]});
    s.run("layer.addDataText", &json!({"fileName": "bores.geojson", "text": wells.to_string()})).unwrap();
    let logs = "id,from,to,unit\n1,0,20,clay\n1,20,60,sand\n2,0,30,clay\n2,30,45,gravel\n2,45,80,sand\n";
    s.run("layer.addDataText", &json!({"fileName": "logs.csv", "text": logs})).unwrap();
    let line = json!({"type": "FeatureCollection", "features": [
        {"type": "Feature", "properties": {}, "geometry": {"type": "LineString", "coordinates": [[10.005, 45.02], [10.035, 45.02]]}}]});
    s.run("layer.addDataText", &json!({"fileName": "line.geojson", "text": line.to_string()})).unwrap();
    let mut p = json!({"wells": "bores", "wells_id": "id", "wells_top": "z", "wells_water": "swl", "logs": "logs", "logs_id": "id",
        "logs_from": "from", "logs_to": "to", "logs_unit": "unit", "output": "Bore"});
    s.run("gp.run", &json!({"tool": "boreLines", "params": p})).unwrap();
    p.as_object_mut().unwrap().remove("wells_water");
    p["line"] = json!("line");
    p["output"] = json!("Section");
    s.run("gp.run", &json!({"tool": "geologicSection", "params": p})).unwrap();
    (s, dem)
}

#[test]
fn boreholes_by_interval_and_a_section_stand_in_the_scene() {
    let (mut s, dem) = with_logs();
    s.run("scene.set", &json!({"dem": dem})).unwrap();
    let requires = |s: &mut Session| {
        let (text, _) = s.project.saved_text(None).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        (doc["requires"].as_array().unwrap().iter().any(|r| r == "scene-sections"), text)
    };
    s.run("scene.layer", &json!({"layer": "Bore", "depth": "TO_M", "top": "HEAD_ELEV"})).unwrap();
    assert!(!requires(&mut s).0, "wells from their heads are what older versions know");
    let v = s.run("scene.layer", &json!({"layer": "Bore", "from": "FROM_M", "water": "WATER_M"})).unwrap();
    assert_eq!((v["layers"][0]["from"].as_str(), v["layers"][0]["depth"].as_str()), (Some("FROM_M"), Some("TO_M")));
    assert!(requires(&mut s).0);
    // A line layer hangs as panels, and needs their heights.
    assert!(s.run("scene.layer", &json!({"layer": "Section"})).unwrap_err().contains("top and bottom"));
    assert!(s.run("scene.layer", &json!({"layer": "Section", "kind": "well", "depth": "TOP_A"})).unwrap_err().contains("of points"));
    let panels = json!({"layer": "Section", "top": "TOP_A", "bottom": "BOT_A", "topEnd": "TOP_B", "bottomEnd": "BOT_B"});
    let v = s.run("scene.layer", &panels).unwrap();
    assert_eq!(v["layers"][1]["kind"], "panel");
    // Saved and opened, the scene is the same.
    let (_, text) = requires(&mut s);
    let scene = s.map().scene.clone();
    let mut t = Session::new(crate::Project::default());
    t.run("project.openText", &json!({"text": text})).unwrap();
    assert_eq!(t.map().scene, scene);
    // All of it is drawn: nothing left out.
    let b = rustgis_render::scene3d::build(
        s.map().detached(),
        scene.as_ref().unwrap(),
        rustgis_render::scene3d::Detail { drape_px: 64, cells: 16 },
    )
    .unwrap();
    assert!(!b.notes.iter().any(|n| n.contains("left out")), "{:?}", b.notes);
    // The deepest is the second well's foot, 30 m above sea level.
    let foot = b.height_of(b.z_range.0) + b.depth;
    assert!(foot <= 30.0 + 1e-6, "{foot}");
}

#[test]
fn a_section_drawing_lands_on_a_map_of_its_own() {
    let (mut s, _) = with_logs();
    let maps = s.project.maps.len();
    s.run("gp.run", &json!({"tool": "sectionDrawing", "params": {"input": "Section"}})).unwrap();
    assert_eq!(s.project.maps.len(), maps + 1);
    let drawing = s.project.maps.iter().find(|m| m.projection == rustgis_map::Projection::Engineering).unwrap();
    let names: Vec<&str> = drawing.layers.iter().map(|l| l.name.as_str()).collect();
    // The units, the lines between them, the grid and the wells.
    assert_eq!(names.len(), 4, "{names:?}");
}

/// A drawing's point, dragged with both units that share it: the lines between the units and the
/// panels for the 3D scene go with it, in one step to undo.
#[test]
fn a_section_corrected_by_hand_takes_its_contacts_and_panels_along() {
    let (mut s, _) = with_logs();
    assert!(s.run("section.redraw", &json!({})).unwrap_err().contains("Section Drawing"));
    s.run("gp.run", &json!({"tool": "sectionDrawing", "params": {"input": "Section", "output": "Drawn"}})).unwrap();
    let globe = s.project.maps.iter().position(|m| m.projection != rustgis_map::Projection::Engineering).unwrap();
    let here = s.project.active_map;
    let v = s.run("section.redraw", &json!({"layer": "Drawn"})).unwrap();
    assert_eq!((v["map"].as_str(), s.project.active_map), (Some(s.project.maps[globe].name.as_str()), here), "{v}");
    let rows = |s: &Session, map: usize, layer: &str| s.project.maps[map].layer_by_name(layer).unwrap().dataset.features.clone();
    let (lines, panels) = (rows(&s, here, "Drawn_Contacts"), rows(&s, globe, "Drawn_3D"));
    let picked = s.map().layers.iter().filter(|l| l.selectable).map(|l| l.name.as_str()).collect::<Vec<_>>();
    assert_eq!(picked, ["Drawn"], "a click lands on a unit, not on a line over it");
    let layers = s.project.maps.iter().map(|m| m.layers.len()).sum::<usize>();
    // The first clay's base midway: its ring runs along its top, five points, and back along its base.
    let ring = |s: &Session, row: usize| match s.map().layer_by_name("Drawn").unwrap().dataset.features.geometry(row) {
        Some(rustgis_data::Geometry::Polygon(p)) => p[0][0].clone(),
        _ => panic!("a polygon"),
    };
    let at = ring(&s, 0)[7];
    let moved = json!({"layer": "Drawn", "row": 0, "index": 7, "x": at.x, "y": at.y - 5.0});
    assert_eq!(s.run("edit.moveSharedVertex", &moved).unwrap()["modified"], 2, "the clay and what lies under it");
    let shapes = |f: &rustgis_data::Features| (0..f.len()).filter_map(|r| f.geometry(r).cloned()).collect::<Vec<_>>();
    let changed = shapes(&rows(&s, here, "Drawn_Contacts")).iter().filter(|g| !shapes(&lines).contains(g)).count();
    assert_eq!(changed, 1, "one line runs elsewhere");
    let bottoms = |f: &rustgis_data::Features| (0..f.len()).map(|r| f.value(r, 10).as_f64().unwrap()).collect::<Vec<_>>();
    assert_ne!(bottoms(&rows(&s, globe, "Drawn_3D")), bottoms(&panels));
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!((ring(&s, 0)[7], bottoms(&rows(&s, globe, "Drawn_3D"))), (at, bottoms(&panels)));
    // Redrawn again, it is the same layers.
    s.run("section.redraw", &json!({})).unwrap();
    assert_eq!(s.project.maps.iter().map(|m| m.layers.len()).sum::<usize>(), layers);
}

#[test]
fn a_well_log_is_added_as_a_table_and_drawn_beside_its_well() {
    let (mut s, _) = with_logs();
    let las = "~Version\n VERS. 2.0 :\n WRAP. NO :\n~Well\n NULL. -999.25 :\n WELL. 1 :\n~Curve\n DEPT.M :\n GR.GAPI :\n~A\n 0 40\n 10 90\n 20 30\n";
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(las);
    s.run("layer.addDataBytes", &json!({"fileName": "gamma.las", "data": data})).unwrap();
    let dir = std::env::temp_dir().join(format!("rustgis-welllog-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("on disk.las"), las).unwrap();
    s.run("layer.addData", &json!({"path": dir.join("on disk.las").display().to_string()})).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let tables: Vec<(&str, usize)> = s.project.tables.iter().map(|t| (t.dataset.name.as_str(), t.dataset.features.len())).collect();
    assert!(tables.contains(&("gamma", 3)) && tables.contains(&("on disk", 3)), "{tables:?}");
    s.run("gp.run", &json!({"tool": "sectionDrawing", "params": {"input": "Section", "output": "Drawn"}})).unwrap();
    let p = json!({"input": "Drawn_Wells", "logs": "gamma", "logs_id": "WELL", "logs_depth": "DEPTH_M", "curve": "GR", "output": "Gamma"});
    s.run("gp.run", &json!({"tool": "logCurves", "params": p})).unwrap();
    assert_eq!(s.map().layer_by_name("Gamma").unwrap().dataset.features.len(), 3);
}

#[test]
fn logs_of_several_wells_are_joined_and_told_apart_into_units() {
    let (mut s, _) = with_logs();
    assert!(s.run("section.joinLogs", &json!({})).unwrap_err().contains("no well logs"));
    use base64::Engine;
    for well in ["A", "B"] {
        let mut las = "~V\n~W\nWELL. N/A:\n~C\nDEPTH.M:\nNGAM.API:\nSHN.OHMM:\n~A\n".to_string();
        for d in (0..60).rev() {
            las += &if d > 57 { format!("{d} 0 0\n") } else { format!("{d} {} 5\n", if d < 30 { 90 } else { 20 }) };
        }
        let data = base64::engine::general_purpose::STANDARD.encode(las);
        s.run("layer.addDataBytes", &json!({"fileName": format!("{well}.las"), "data": data})).unwrap();
    }
    let v = s.run("section.joinLogs", &json!({})).unwrap();
    assert_eq!(v, json!({"table": "Well_Logs", "wells": 2, "rows": 120, "lost": 4}));
    // Joined again, it is the same logs and the same table.
    assert_eq!(s.run("section.joinLogs", &json!({})).unwrap(), v);
    assert_eq!(s.project.tables.iter().filter(|t| t.name == "Well_Logs").count(), 1);
    assert!(s.run("section.joinLogs", &json!({"tables": ["A"], "name": "A"})).unwrap_err().contains("another name"));
    let p = json!({"logs": "Well_Logs", "logs_id": "WELL", "logs_depth": "DEPTH_M", "gamma": "NGAM", "output": "Units"});
    s.run("gp.run", &json!({"tool": "logUnits", "params": p})).unwrap();
    let units = s.project.tables.iter().find(|t| t.name == "Units").unwrap();
    let found: Vec<String> = (0..units.features.len()).map(|r| format!("{} {}", units.value(r, 0), units.value(r, 3))).collect();
    assert_eq!(found, ["A Clay", "A Sand", "B Clay", "B Sand"]);
}

#[test]
fn a_clay_lens_closes_midway_and_is_drawn_and_read_back() {
    let (mut s, _) = with_logs();
    let logs = "id,from,to,unit,lens\n1,0,20,sand,\n1,20,30,clay,yes\n1,30,60,sand,no\n2,0,60,sand,\n";
    s.run("layer.addDataText", &json!({"fileName": "lenses.csv", "text": logs})).unwrap();
    let mut p = json!({"wells": "bores", "wells_id": "id", "logs": "lenses", "logs_id": "id", "logs_from": "from", "logs_to": "to",
        "logs_unit": "unit", "line": "line", "logs_lens": "lens", "output": "Marked"});
    s.run("gp.run", &json!({"tool": "geologicSection", "params": p})).unwrap();
    p.as_object_mut().unwrap().remove("logs_lens");
    (p["lens_thickness"], p["output"]) = (json!(12), json!("Thin"));
    s.run("gp.run", &json!({"tool": "geologicSection", "params": p})).unwrap();
    let panels = |s: &Session, name: &str| {
        let layer = s.project.maps.iter().flat_map(|m| &m.layers).find(|l| l.name == name).unwrap();
        let d = &layer.dataset;
        let of = |r: usize, f: &str| d.value(r, d.field_index(f).unwrap()).to_string();
        (0..d.features.len())
            .map(|r| ["UNIT", "STATUS", "TOP_A", "BOT_A", "TOP_B", "BOT_B"].map(|f| of(r, f)).join(" "))
            .collect::<Vec<_>>()
    };
    let made = panels(&s, "Marked");
    assert_eq!(made.len(), 4, "{made:?}");
    assert_eq!(made.last().map(String::as_str), Some("clay lens -20 -30 -25 -25"));
    assert_eq!(panels(&s, "Thin"), made, "found by its thickness, the same");
    s.run("gp.run", &json!({"tool": "sectionDrawing", "params": {"input": "Marked", "handles": 1, "output": "Flat"}})).unwrap();
    s.run("section.redraw", &json!({"layer": "Flat"})).unwrap();
    assert_eq!(panels(&s, "Flat_3D"), made, "read back as it was drawn");
}

/// The sheet of a section drawing: what it needs beside the units, once, however often it's made.
#[test]
fn a_section_sheet_holds_the_axes_the_legend_and_where_the_section_runs() {
    let (mut s, _) = with_logs();
    assert!(s.run("section.sheet", &json!({})).unwrap_err().contains("Section Drawing"));
    s.run("gp.run", &json!({"tool": "sectionDrawing", "params": {"input": "Section", "output": "Drawn"}})).unwrap();
    let here = s.project.active_map;
    for bad in [json!({"section": 9}), json!({"section": 0}), json!({"language": "xx"}), json!({"page": "a99"})] {
        assert!(s.run("section.sheet", &bad).is_err(), "{bad}");
        assert!(s.project.layouts.is_empty(), "nothing made: {bad}");
    }
    let p = json!({"layer": "Drawn", "language": "en", "title": "My section", "sources": "Made up"});
    let v = s.run("section.sheet", &p).unwrap();
    assert_eq!(s.project.active_map, here, "the drawing stays open");
    let names: Vec<String> = s.project.layouts[0].elements.iter().map(|e| e.name.clone()).collect();
    for part in ["Title", "Start Letter", "End Direction", "Section", "Left Axis", "Distance Axis", "Legend", "Notes", "Location Map"] {
        assert!(names.iter().any(|n| n == part), "{part}: {names:?}");
    }
    let (scale, ve) = (v["scale"].as_f64().unwrap(), v["exaggeration"].as_f64().unwrap());
    assert!((v["verticalScale"].as_f64().unwrap() - scale / ve).abs() < 1e-6);
    // The frame's middle is the drawing's.
    let whole = s.map().layer_by_name("Drawn_Axes").unwrap().dataset.extent();
    let center = s.project.layouts[0].elements.iter().find(|e| e.name == "Section").and_then(|e| match &e.kind {
        rustgis_map::layout::ElementKind::MapFrame { center, .. } => s.map().to_map(*center),
        _ => None,
    });
    assert!((center.unwrap().x - whole.center().x).abs() < whole.width() * 0.01, "{center:?} {whole:?}");
    let shown = |s: &Session, l: &str| s.map().layer_by_name(l).map(|l| l.visible);
    assert_eq!((shown(&s, "Drawn_Contacts"), shown(&s, "Drawn_Lines")), (Some(false), Some(true)));
    // Again: another sheet, on the same layers and the same location map.
    let count = |s: &Session| (s.project.maps.len(), s.project.maps.iter().map(|m| m.layers.len()).sum::<usize>());
    let before = count(&s);
    s.run("section.sheet", &p).unwrap();
    assert_eq!((count(&s), s.project.layouts.len()), (before, 2));
}

/// A page for each well, found by the usual names of the fields; what a well has no data for is said on it.
#[test]
fn a_well_sheet_is_made_for_each_well_with_something_logged() {
    let (mut s, _) = with_logs();
    let wells = "WELL_ID,lon,lat,GROUND_M,WATER_DEPTH\nW1,100.5,14,5,12\nW2,100.6,14,4,\nW3,100.7,14,4,\n";
    let beds = "WELL_ID,FROM_M,TO_M,LITHOLOGY\nW1,0,20,clay\nW1,20,60,coarse sand\nW2,0,30,mystery\n";
    let build = "WELL_ID,FROM_M,TO_M,PART\nW1,0,40,casing\nW1,40,55,screen\nW1,0,30,cement\nW1,30,60,gravel\nW1,1,2,pump\n";
    for (name, text) in [("points.csv", wells), ("beds.csv", beds), ("build.csv", build)] {
        s.run("layer.addDataText", &json!({"fileName": name, "text": text})).unwrap();
    }
    let here = s.project.active_map;
    let p = json!({"wells": "points", "logs": "beds", "build": "build", "language": "en"});
    for (key, bad) in
        [("well", json!("W9")), ("logs", json!("none")), ("logsUnit", json!("none")), ("curves", json!("beds")), ("well", json!("W3"))]
    {
        let mut q = p.clone();
        q[key] = bad;
        assert!(s.run("section.wellSheet", &q).is_err(), "{q}");
        assert!(s.project.layouts.is_empty(), "nothing made: {q}");
    }
    s.notices.clear();
    let v = s.run("section.wellSheet", &p).unwrap();
    let sheets: Vec<&str> = v["sheets"].as_array().unwrap().iter().filter_map(|x| x["well"].as_str()).collect();
    assert_eq!(sheets, ["W1", "W2"]);
    let said = s.notices.iter().map(|n| n.text.to_string()).collect::<Vec<_>>().join("\n");
    for part in ["W3", "mystery", "pump"] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert_eq!(s.project.active_map, here);
    let cell = |s: &Session, sheet: usize, name: &str| {
        s.project.layouts[sheet].elements.iter().find(|e| e.name == name).and_then(|e| match &e.kind {
            rustgis_map::layout::ElementKind::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
    };
    assert_eq!(cell(&s, 0, "Cell 5 Value").as_deref(), Some("-7.0 m"), "the water's height");
    assert_eq!(cell(&s, 0, "Cell 6 Value").as_deref(), Some("40.0–55.0 m"));
    assert_eq!(cell(&s, 1, "Cell 4 Value").as_deref(), Some("–"), "no water is said, not made up");
    // Again, it is another sheet of the same drawing.
    let maps = s.project.maps.len();
    s.run("section.wellSheet", &json!({"wells": "points", "logs": "beds", "build": "build", "well": "W1"})).unwrap();
    assert_eq!((s.project.maps.len(), s.project.layouts.len()), (maps, 3));
}

/// Sections that cross are drawn together; one alone is no fence.
#[test]
fn a_fence_diagram_is_laid_out_from_several_sections() {
    let (mut s, _) = with_logs();
    assert!(s.run("section.fence", &json!({"layer": "Section"})).unwrap_err().contains("two sections"));
    assert!(s.project.layouts.is_empty());
    let wells = "WELL_ID,lon,lat,GROUND_M,WATER_DEPTH\nW1,100.5,14.1,5,12\nW2,100.7,14.1,4,\nW3,100.5,14,4,3\nW4,100.7,14,4,3\n";
    let beds: String = (1..=4).map(|w| format!("W{w},0,20,clay\nW{w},20,{},Aquifer 1\n", if w == 4 { 25 } else { 60 })).collect();
    s.run("layer.addDataText", &json!({"fileName": "points.csv", "text": wells})).unwrap();
    s.run("layer.addDataText", &json!({"fileName": "beds.csv", "text": format!("WELL_ID,FROM_M,TO_M,LITHOLOGY\n{beds}")})).unwrap();
    let line =
        |a: [f64; 2], b: [f64; 2]| json!({"type": "Feature", "properties": {}, "geometry": {"type": "LineString", "coordinates": [a, b]}});
    let lines = json!({"type": "FeatureCollection", "features": [line([100.5, 14.1], [100.7, 14.1]), line([100.5, 14.0], [100.7, 14.0]),
        line([100.5, 14.1], [100.5, 14.0]), line([100.5, 14.0], [100.7, 14.1]), line([100.5, 14.1], [100.7, 14.0])]});
    s.run("layer.addDataText", &json!({"fileName": "lines.geojson", "text": lines.to_string()})).unwrap();
    let p = json!({"wells": "points", "wells_id": "WELL_ID", "wells_top": "GROUND_M", "logs": "beds", "logs_id": "WELL_ID", "logs_from": "FROM_M",
        "logs_to": "TO_M", "logs_unit": "LITHOLOGY", "line": "lines", "distance": 100, "output": "Five"});
    s.run("gp.run", &json!({"tool": "geologicSection", "params": p})).unwrap();
    let here = s.project.active_map;
    let q = json!({"layer": "Five", "wells": "points", "wellsId": "WELL_ID", "wellsWater": "WATER_DEPTH", "language": "en"});
    for (key, bad) in [("heading", json!("north")), ("exaggeration", json!(0)), ("language", json!("xx")), ("layer", json!("points"))] {
        let mut r = q.clone();
        r[key] = bad;
        assert!(s.run("section.fence", &r).is_err(), "{r}");
        assert!(s.project.layouts.is_empty(), "nothing made: {r}");
    }
    let v = s.run("section.fence", &q).unwrap();
    assert_eq!((v["crossings"].as_u64(), s.project.active_map), (Some(1), here), "the diagonals cross with no well there: {v}");
    assert!(s.notices.iter().any(|n| n.text.contains("no well there")));
    let map = s.project.maps.iter().find(|m| m.name == "Five_Fence").unwrap();
    let texts = &map.layer_by_name("Five_Texts").unwrap().dataset;
    let written: Vec<String> = (0..texts.features.len()).map(|r| format!("{} {}", texts.value(r, 0), texts.value(r, 1))).collect();
    let named = written.iter().filter(|t| t.starts_with("well ")).collect::<Vec<_>>();
    assert_eq!(named, ["well W1", "well W2", "well W3", "well W4"], "an end with no well has no name");
    let names: Vec<&str> = s.project.layouts[0].elements.iter().map(|e| e.name.as_str()).collect();
    for part in ["Title", "Fence", "Legend", "Location Map", "Notes"] {
        assert!(names.contains(&part), "{part}: {names:?}");
    }
    let maps = s.project.maps.len();
    s.run("section.fence", &q).unwrap();
    assert_eq!((s.project.maps.len(), s.project.layouts.len()), (maps, 2));
}

/// The ground between wells is filled, measured and drawn; a log that ends early leaves it open.
#[test]
fn an_aquifer_block_is_measured_and_laid_out() {
    let (mut s, _) = with_logs();
    assert!(s.run("section.block", &json!({})).is_err(), "no block yet");
    let wells = "WELL_ID,lon,lat,GROUND_M\nW1,100.5,14.1,5\nW2,100.7,14.1,5\nW3,100.5,14,5\nW4,100.7,14,5\n";
    // W4 ends in the first aquifer; W3 has no clay between the two.
    let beds = "W1,0,10,Aquifer 1\nW1,10,20,Aquitard\nW1,20,40,Aquifer 2\nW2,0,10,Aquifer 1\nW2,10,20,Aquitard\nW2,20,40,Aquifer 2\n\
        W3,0,10,Aquifer 1\nW3,10,40,Aquifer 2\nW4,0,10,Aquifer 1\n";
    s.run("layer.addDataText", &json!({"fileName": "points.csv", "text": wells})).unwrap();
    s.run("layer.addDataText", &json!({"fileName": "beds.csv", "text": format!("WELL_ID,FROM_M,TO_M,AQUIFER\n{beds}")})).unwrap();
    let p = json!({"wells": "points", "wells_id": "WELL_ID", "wells_top": "GROUND_M", "logs": "beds", "logs_id": "WELL_ID", "logs_from": "FROM_M",
        "logs_to": "TO_M", "logs_unit": "AQUIFER", "output": "Ground"});
    s.run("gp.run", &json!({"tool": "aquiferBlock", "params": p})).unwrap();
    let v = s.run("section.block", &json!({"layer": "Ground", "language": "en"})).unwrap();
    let of = |i: usize, k: &str| v["units"][i][k].as_f64().unwrap();
    assert_eq!(
        v["units"].as_array().unwrap().iter().map(|u| u["unit"].as_str().unwrap()).collect::<Vec<_>>(),
        ["Aquifer 1", "Aquitard", "Aquifer 2"]
    );
    assert!((of(0, "volumeM3") / of(0, "areaM2") - 10.0).abs() < 1e-6);
    assert_eq!((v["units"][0]["atLeast"].as_bool(), v["units"][1]["atLeast"].as_bool()), (Some(true), Some(false)));
    // Known only between the three deeper wells: half the ground, the clay thinning to nothing.
    assert!((of(2, "areaM2") / of(0, "areaM2") - 0.5).abs() < 0.01, "{v}");
    assert!((of(1, "volumeM3") / of(1, "areaM2") - 20.0 / 3.0).abs() < 1e-6);
    assert!((of(2, "volumeM3") / of(2, "areaM2") - 70.0 / 3.0).abs() < 1e-6);
    let names: Vec<&str> = s.project.layouts[0].elements.iter().map(|e| e.name.as_str()).collect();
    for part in ["Title", "Block", "Legend", "Location Map", "Notes"] {
        assert!(names.contains(&part), "{part}: {names:?}");
    }
    let maps = s.project.maps.len();
    s.run("section.block", &json!({"layer": "Ground"})).unwrap();
    assert_eq!((s.project.maps.len(), s.project.layouts.len()), (maps, 2));
    // A rock met twice down a well has no one surface.
    s.run("layer.addDataText", &json!({"fileName": "rocks.csv", "text": "WELL_ID,FROM_M,TO_M,R\nW1,0,5,sand\nW1,5,9,clay\nW1,9,12,sand\nW2,0,5,sand\nW3,0,5,sand\n"}))
        .unwrap();
    let mut q = p.clone();
    (q["logs"], q["logs_unit"]) = (json!("rocks"), json!("R"));
    assert!(s.run("gp.run", &json!({"tool": "aquiferBlock", "params": q})).unwrap_err().contains("more than once"));
}

/// Rocks that come again down a well are drawn as a block, within the aquifers where beds name them.
#[test]
fn a_lithology_block_is_laid_out() {
    let (mut s, _) = with_logs();
    let wells = "WELL_ID,lon,lat,GROUND_M\nW1,100.5,14.1,5\nW2,100.7,14.1,5\nW3,100.5,14,5\nW4,100.7,14,5\nW5,100.6,14.05,5\n";
    let beds: String = (1..=4)
        .map(|w| format!("W{w},0,10,clay,Top clay\nW{w},10,20,sand,Aquifer 1\nW{w},20,25,clay,Aquifer 1\nW{w},25,40,sand,Aquifer 1\n"))
        .collect();
    s.run("layer.addDataText", &json!({"fileName": "points.csv", "text": wells})).unwrap();
    s.run("layer.addDataText", &json!({"fileName": "beds.csv", "text": format!("WELL_ID,FROM_M,TO_M,LITHOLOGY,AQUIFER\n{beds}")})).unwrap();
    let q = json!({"wells": "points", "logs": "beds", "language": "en"});
    for (key, bad) in [("wells", json!("none")), ("logsUnit", json!("none")), ("heading", json!("north")), ("language", json!("xx"))] {
        let mut r = q.clone();
        r[key] = bad;
        assert!(s.run("section.lithology", &r).is_err(), "{r}");
        assert!(s.project.layouts.is_empty(), "nothing made: {r}");
    }
    let here = s.project.active_map;
    let v = s.run("section.lithology", &q).unwrap();
    assert_eq!(s.project.active_map, here);
    let of = |v: &serde_json::Value, rock: &str| {
        let u = v["units"].as_array().unwrap().iter().find(|u| u["unit"] == rock).unwrap();
        u["volumeM3"].as_f64().unwrap() / u["areaM2"].as_f64().unwrap()
    };
    assert!((of(&v, "sand") - 25.0).abs() < 0.1 && (of(&v, "clay") - 15.0).abs() < 0.1, "{v}");
    assert!(s.notices.iter().any(|n| n.text.contains("W5")), "the well with no beds is said");
    let mut r = q.clone();
    r["logsGroup"] = json!("none");
    let by_height = s.run("section.lithology", &r).unwrap();
    assert!((of(&by_height, "sand") - 25.0).abs() < 0.1, "{by_height}");
    let names: Vec<&str> = s.project.layouts[0].elements.iter().map(|e| e.name.as_str()).collect();
    for part in ["Title", "Block", "Legend", "Location Map", "Notes"] {
        assert!(names.contains(&part), "{part}: {names:?}");
    }
}

/// Both blocks stand up in a scene of their own, all of them drawn, and are saved with the project.
#[test]
fn blocks_stand_in_the_scene_to_be_turned() {
    let (mut s, _) = with_logs();
    let wells = "WELL_ID,lon,lat,GROUND_M\nW1,100.5,14.1,5\nW2,100.7,14.1,5\nW3,100.5,14,5\nW4,100.7,14,5\n";
    let beds: String =
        (1..=4).map(|w| format!("W{w},0,10,clay,Top clay\nW{w},10,{},sand,Aquifer 1\n", if w == 1 { 40 } else { 30 })).collect();
    s.run("layer.addDataText", &json!({"fileName": "points.csv", "text": wells})).unwrap();
    s.run("layer.addDataText", &json!({"fileName": "beds.csv", "text": format!("WELL_ID,FROM_M,TO_M,LITHOLOGY,AQUIFER\n{beds}")})).unwrap();
    assert!(s.run("section.blockScene", &json!({})).is_err(), "no aquifer block yet");
    let p = json!({"wells": "points", "wells_id": "WELL_ID", "wells_top": "GROUND_M", "logs": "beds", "logs_id": "WELL_ID", "logs_from": "FROM_M", "logs_to": "TO_M", "logs_unit": "AQUIFER", "output": "Prisms"});
    s.run("gp.run", &json!({"tool": "aquiferBlock", "params": p})).unwrap();
    let detail = || rustgis_render::scene3d::Detail { drape_px: 64, cells: 16 };
    let built = |s: &Session| {
        let b = rustgis_render::scene3d::build(s.map().detached(), s.map().scene.as_ref().unwrap(), detail()).unwrap();
        assert!(b.notes.is_empty(), "{:?}", b.notes);
        // From the wellheads, 5 m, down to the deepest well's foot.
        let foot = b.height_of(b.z_range.0) + b.depth;
        assert!((foot + 35.0).abs() < 1e-6, "{foot}");
    };
    for bad in [json!({"exaggeration": 51}), json!({"heading": "north"}), json!({"aquifersOnly": 1})] {
        assert!(s.run("section.blockScene", &bad).is_err(), "{bad}");
    }
    let v = s.run("section.blockScene", &json!({"layer": "Prisms", "exaggeration": 20})).unwrap();
    assert_eq!((v["map"].as_str(), v["wells"].as_u64()), (Some("Prisms_Block_3D"), Some(4)));
    assert_eq!(s.map().name, "Prisms_Block_3D");
    built(&s);
    let count = |s: &Session| s.map().layer_by_name("Prisms_3D_Units").unwrap().dataset.features.len();
    let all = count(&s);
    s.run("section.blockScene", &json!({"layer": null, "aquifersOnly": true})).unwrap();
    assert_eq!(count(&s) * 2, all, "the clay is left out");
    let q = json!({"wells": "points", "logs": "beds"});
    s.run("section.lithologyScene", &q).unwrap();
    built(&s);
    let ground = |s: &Session| s.map().layer_by_name("points_3D_Ground").unwrap().dataset.features.len();
    let whole = ground(&s);
    // The wells it stands up aren't taken for the project's own.
    let bores = s.map().layer_by_name("points_3D_Wells").unwrap();
    assert!(["WELL", "WELL_ID"].iter().all(|f| bores.dataset.field_index(f).is_none()));
    let mut r = q.clone();
    r["cut"] = json!(true);
    s.run("section.lithologyScene", &r).unwrap();
    built(&s);
    assert_ne!(ground(&s), whole);
    lithology_is_cut_as_asked(&mut s, built);
    // Saved and opened, the scene is the same; older versions are told they can't read it.
    let (text, _) = s.project.saved_text(None).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(doc["requires"].as_array().unwrap().iter().any(|r| r == "scene-prisms"));
    let scene = s.map().scene.clone();
    let mut t = Session::new(crate::Project::default());
    t.run("project.openText", &json!({"text": text})).unwrap();
    assert!(t.project.maps.iter().any(|m| m.scene == scene));
}

/// The ways to estimate a lithology block and the places to cut it, on the sheet and in the scene.
fn lithology_is_cut_as_asked(s: &mut Session, built: impl Fn(&Session)) {
    let q = |more: serde_json::Value| {
        let mut q = json!({"wells": "points", "logs": "beds"});
        more.as_object().unwrap().iter().for_each(|(k, v)| q[k] = v.clone());
        q
    };
    for bad in [
        json!({"method": "kriging"}),
        json!({"method": "direction"}),
        json!({"stretch": 2}),
        json!({"method": "nearest", "nearby": 3}),
        json!({"nearby": 0}),
        json!({"reach": -5}),
        json!({"keep": "smaller"}),
        json!({"sections": true}),
        json!({"cutLine": "none"}),
        json!({"cutLine": "points"}),
        json!({"cutLine": [[100.5, 14.05]]}),
        json!({"cutLine": [[100.5, 14.05], [100.7, "x"]]}),
        json!({"cutLine": [[101.5, 14.05], [101.7, 14.05]], "sections": true}),
        json!({"cutLine": [[100.5, 14.05], [100.7, 14.05]], "cut": true}),
    ] {
        assert!(s.run("section.lithologyScene", &q(bad.clone())).is_err(), "{bad}");
    }
    let corners = |s: &Session| -> Vec<f64> {
        let d = &s.map().layer_by_name("points_3D_Sides").unwrap().dataset;
        (0..d.features.len())
            .flat_map(|r| match d.features.geometry(r) {
                Some(rustgis_data::Geometry::Line(l)) => l.iter().flatten().map(|c| c.y).collect::<Vec<_>>(),
                g => panic!("{g:?}"),
            })
            .collect()
    };
    let line = json!([[100.52, 14.04], [100.68, 14.04]]);
    s.run("section.lithologyScene", &q(json!({"cutLine": line}))).unwrap();
    built(s);
    assert!(corners(s).iter().all(|y| *y > 14.0399));
    let heading = s.map().scene.as_ref().unwrap().camera.heading;
    assert!((heading - 20.0).abs() < 1.0, "the cut is looked at: {heading}");
    s.run("section.lithologyScene", &q(json!({"cutLine": line, "keep": "smaller", "method": "nearest"}))).unwrap();
    assert!(corners(s).iter().all(|y| *y < 14.0401));
    // Two lines of a layer: both as sections, but a block is cut along one.
    let lines = r#"{"type":"FeatureCollection","features":[
        {"type":"Feature","properties":{},"geometry":{"type":"LineString","coordinates":[[100.5,14.04],[100.7,14.04]]}},
        {"type":"Feature","properties":{},"geometry":{"type":"LineString","coordinates":[[100.5,14.06],[100.7,14.06]]}}]}"#;
    s.run("layer.addDataText", &json!({"fileName": "cuts.geojson", "text": lines})).unwrap();
    assert!(s.run("section.lithologyScene", &q(json!({"cutLine": "cuts"}))).unwrap_err().contains("select one"));
    s.run("section.lithologyScene", &q(json!({"cutLine": "cuts", "sections": true}))).unwrap();
    assert!(corners(s).iter().all(|y| (y - 14.04).abs() < 1e-5 || (y - 14.06).abs() < 1e-5));
    assert!(s.map().layer_by_name("points_3D_Ground").is_none(), "the block's ground goes with it");
    built(s);
    let blank = |s: &Session| s.notices.iter().filter(|n| n.text.contains("left blank")).count();
    assert_eq!(blank(s), 0);
    s.run("section.lithologyScene", &q(json!({"reach": 3000, "method": "direction", "direction": 45}))).unwrap();
    assert_eq!(blank(s), 1);
    built(s);
    s.run("section.lithologyScene", &q(json!({"reach": 300_000}))).unwrap();
    assert_eq!(blank(s), 1, "nothing is too far");
    let v = s
        .run("section.lithology", &q(json!({"cutLine": line, "method": "direction", "direction": 90, "stretch": 2, "nearby": 3})))
        .unwrap();
    assert!((v["heading"].as_f64().unwrap() - 20.0).abs() < 1.0, "{v}");
    assert!(s.project.maps.iter().any(|m| m.layer_by_name("points_Area_Cut").is_some()), "the map shows the line");
    s.run("section.lithology", &q(json!({}))).unwrap();
    assert!(s.project.maps.iter().all(|m| m.layer_by_name("points_Area_Cut").is_none()), "and no longer, when none is given");
    assert!(s.run("section.lithology", &q(json!({"cutLine": line, "sections": true}))).is_err());
}

#[test]
fn water_levels_are_charted_with_their_trends() {
    let (mut s, _) = with_logs();
    let wells = "WELL_ID,lon,lat\nW1,100.5,14.1\nW2,100.7,14.1\nW3,100.5,14\nW4,100.7,14\n";
    s.run("layer.addDataText", &json!({"fileName": "points.csv", "text": wells})).unwrap();
    // W1 falls by 0.6 m a year, W2 rises by 0.3, W3 is new and W4 isn't measured; W9 isn't on the map.
    let mut rows = String::from("WELL_ID,DATE,WATER_DEPTH\nW9,15/01/2560,5\nW1,sometime,5\n");
    for m in 0..48 {
        let (year, month, t) = (2560 + m / 12, m % 12 + 1, f64::from(m) / 12.0);
        rows += &format!("W1,15/{month:02}/{year},{:.3}\nW2,15/{month:02}/{year},{:.3}\n", 10.0 + 0.6 * t, 20.0 - 0.3 * t);
        if m < 3 {
            rows += &format!("W3,15/{month:02}/{year},7\n");
        }
    }
    s.run("layer.addDataText", &json!({"fileName": "levels.csv", "text": rows})).unwrap();
    let q = json!({"wells": "points", "levels": "levels", "language": "en"});
    for (key, bad) in [
        ("wells", json!("none")),
        ("levels", json!("none")),
        ("levelsDate", json!("none")),
        ("levelsHeight", json!("none")),
        ("well", json!("W4")),
        ("well", json!(3)),
        ("language", json!("xx")),
    ] {
        let mut r = q.clone();
        r[key] = bad;
        assert!(s.run("section.levels", &r).is_err(), "{r}");
        assert!(s.project.layouts.is_empty(), "nothing made: {r}");
    }
    let here = s.project.active_map;
    let v = s.run("section.levels", &q).unwrap();
    assert_eq!(s.project.active_map, here);
    assert_eq!(v["drawn"], json!(["W1", "W2", "W3"]));
    let states: Vec<&str> = v["wells"].as_array().unwrap().iter().map(|w| w["state"].as_str().unwrap()).collect();
    assert_eq!(states, ["falling", "rising", "few"]);
    assert!((v["wells"][0]["riseMPerYear"].as_f64().unwrap() + 0.6).abs() < 0.01, "{v}");
    for said in ["Buddhist era", "1 row(s) have no date", "1 well(s) have no levels, and levels of 1 well(s)"] {
        assert!(s.notices.iter().any(|n| n.text.contains(said)), "{said}");
    }
    let names: Vec<&str> = s.project.layouts[0].elements.iter().map(|e| e.name.as_str()).collect();
    for part in ["Title", "Chart", "Legend", "Location Map", "Trend Legend", "Notes"] {
        assert!(names.contains(&part), "{part}: {names:?}");
    }
    // The selected wells are the ones drawn; as heights, a deeper number is water that rises.
    let mut r = q.clone();
    r["levelsHeight"] = json!("WATER_DEPTH");
    let id = s.project.maps[here].layers.iter().find(|l| l.name == "points").unwrap().id;
    s.map_mut().layer_mut(id).unwrap().selection = vec![1];
    let v = s.run("section.levels", &r).unwrap();
    assert_eq!((&v["drawn"], v["wells"][1]["state"].as_str()), (&json!(["W2"]), Some("falling")));
}
