//! The halo behind a north arrow's letter (#3645), a scale bar's numbers (#3633) and a legend's
//! texts (#3722), and the width of a grid labels' halo.

use super::*;

/// The halo each kind saves, its capability and its key in a saved element.
const KINDS: [(&str, &str, &str); 3] = [
    ("northArrow", "NorthArrow", "layout-north-arrow-halo"),
    ("scaleBar", "ScaleBar", "layout-scale-bar-halo"),
    ("legend", "Legend", "layout-legend-halo"),
];

/// A world map layout, and its element of `kind`.
fn laid_out(kind: &str) -> (Session, u64) {
    let mut s = world();
    s.run("layout.new", &json!({"template": "map"})).unwrap();
    let id = s.project.layouts[0].elements.iter().find(|e| e.kind.code() == kind).unwrap().id.into();
    (s, id)
}

fn saved(s: &Session, id: u64, key: &str) -> Value {
    serde_json::to_value(&s.project.layouts[0].element(id as u32).unwrap().kind).unwrap()[key].clone()
}

fn requires(s: &Session, capability: &str) -> bool {
    let v = serde_json::to_value(&s.project).unwrap();
    v["requires"].as_array().is_some_and(|r| r.contains(&json!(capability)))
}

fn svg(s: &mut Session) -> String {
    let layout = s.project.layouts[0].clone();
    rustgis_render::svg::layout_svg(&layout, &mut s.project.maps, 72.0, &Default::default()).unwrap().0
}

#[test]
fn a_halo_is_turned_on_drawn_and_taken_off_in_single_steps() {
    for (kind, key, capability) in KINDS {
        let (mut s, id) = laid_out(kind);
        assert_eq!(saved(&s, id, key)["halo"], Value::Null, "{kind}: none is saved until one is set");
        assert!(!requires(&s, capability));
        let (plain, depth) = (svg(&mut s), s.undo_depth());
        s.run("layout.update", &json!({"element": id, "halo": true, "haloColor": "#FF00FF", "haloWidth": 3})).unwrap();
        assert_eq!(s.undo_depth(), depth + 1, "{kind}");
        let halo = saved(&s, id, key)["halo"].clone();
        assert_eq!((&halo["on"], &halo["width"]), (&json!(true), &json!(3.0)), "{kind}");
        assert!(requires(&s, capability), "{kind}");
        let drawn = svg(&mut s).to_lowercase();
        assert!(drawn.contains(r##"stroke="#ff00ff""##) && !plain.to_lowercase().contains("#ff00ff"), "{kind}: the halo is drawn");
        // Off, it keeps its colour and width, needs nothing and draws as before.
        s.run("layout.update", &json!({"element": id, "halo": false})).unwrap();
        assert_eq!(saved(&s, id, key)["halo"]["width"], json!(3.0), "{kind}");
        assert!(!requires(&s, capability), "{kind}");
        assert_eq!(svg(&mut s), plain, "{kind}");
        s.run("edit.undo", &Value::Null).unwrap();
        assert_eq!(saved(&s, id, key)["halo"], halo, "{kind}");
        let opened = Project::from_json(&serde_json::to_string(&s.project).unwrap()).unwrap();
        assert!(opened.layouts == s.project.layouts, "{kind}: reopened the same");
    }
}

#[test]
fn an_added_element_takes_its_halo() {
    for (kind, key, _) in KINDS {
        let (mut s, _) = laid_out(kind);
        let id = s.run("layout.addElement", &json!({"kind": kind, "halo": true})).unwrap()["element"].as_u64().unwrap();
        assert_eq!(saved(&s, id, key)["halo"], json!({"on": true, "width": 1.0}), "{kind}");
    }
}

/// Changing something else keeps the halo.
#[test]
fn another_setting_leaves_the_halo() {
    for ((kind, key, _), other) in KINDS.into_iter().zip([json!({"fill": "#FF0000"}), json!({"divisions": 3}), json!({"title": "Key"})]) {
        let (mut s, id) = laid_out(kind);
        s.run("layout.update", &json!({"element": id, "halo": true, "haloWidth": 2})).unwrap();
        let mut p = other;
        p["element"] = json!(id);
        s.run("layout.update", &p).unwrap();
        assert_eq!(saved(&s, id, key)["halo"], json!({"on": true, "width": 2.0}), "{kind}");
    }
}

#[test]
fn what_takes_no_halo_or_no_such_value_is_refused_and_changes_nothing() {
    let (mut s, arrow) = laid_out("northArrow");
    let frame = s.project.layouts[0].elements.iter().find(|e| e.kind.code() == "mapFrame").unwrap().id;
    for (p, said) in [
        (json!({"element": frame, "halo": true}), "take a halo"),
        (json!({"element": arrow, "halo": "yes"}), "halo is true or false"),
        (json!({"element": arrow, "haloColor": "purplish"}), "haloColor must be"),
        (json!({"element": arrow, "haloWidth": "wide"}), "haloWidth must be"),
        (json!({"element": frame, "grid": {"haloWidth": "wide"}}), "haloWidth"),
    ] {
        let before = serde_json::to_value(&s.project).unwrap();
        let err = s.run("layout.update", &p).expect_err(&p.to_string()).to_string();
        assert!(err.contains(said), "{p}: {err}");
        assert_eq!(serde_json::to_value(&s.project).unwrap(), before, "{p}");
    }
}

/// Projects RustGIS saved with these halos open and keep them.
#[test]
fn rustgis_projects_with_halos_open() {
    for (text, key) in [
        (include_str!("../../../../schema/fixtures/layout_north_arrow_halo.rgis"), "NorthArrow"),
        (include_str!("../../../../schema/fixtures/layout_scale_bar_halo.rgis"), "ScaleBar"),
        (include_str!("../../../../schema/fixtures/layout_legend_halo.rgis"), "Legend"),
    ] {
        let s = crate::common::new_session(Project::from_json(text).unwrap());
        assert_eq!(saved(&s, 2, key)["halo"]["on"], json!(true), "{key}");
    }
}

#[test]
fn a_grids_halo_takes_a_width() {
    const WIDTH: &str = "layout-grid-halo-width";
    let (mut s, frame) = laid_out("mapFrame");
    s.run("layout.addElement", &json!({"kind": "grid", "step": 30, "halo": "#FF00FF"})).unwrap();
    let plain = svg(&mut s);
    let width = |s: &Session| saved(s, frame, "MapFrame")["grid"]["halo_width"].clone();
    assert_eq!(width(&s), Value::Null);
    assert!(!requires(&s, WIDTH));
    s.run("layout.update", &json!({"element": frame, "grid": {"haloWidth": 3}})).unwrap();
    assert_eq!(width(&s), json!(3.0));
    assert!(requires(&s, WIDTH));
    assert_ne!(svg(&mut s), plain, "drawn wider");
    s.run("layout.update", &json!({"element": frame, "grid": {"haloWidth": 99}})).unwrap();
    assert_eq!(width(&s), json!(10.0), "held to its range");
    s.run("layout.update", &json!({"element": frame, "grid": {"haloWidth": null}})).unwrap();
    assert_eq!(width(&s), Value::Null);
    assert_eq!(svg(&mut s), plain, "the usual border again");
}
