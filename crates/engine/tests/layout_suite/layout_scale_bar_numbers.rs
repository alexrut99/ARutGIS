//! A scale bar's divisions left of zero and its fixed decimals.

use super::*;

/// A world layout and its scale bar.
fn laid_out() -> (Session, u64) {
    let mut s = world();
    s.run("layout.new", &json!({"template": "map"})).unwrap();
    let bar = s.project.layouts[0].elements.iter().find(|e| e.kind.code() == "scaleBar").unwrap().id.into();
    (s, bar)
}

/// The bar's saved divisions before zero and decimals.
fn saved(s: &Session, bar: u64) -> (Value, Value) {
    let kind = serde_json::to_value(&s.project.layouts[0].element(bar as u32).unwrap().kind).unwrap();
    (kind["ScaleBar"]["divisions_before_zero"].clone(), kind["ScaleBar"]["decimals"].clone())
}

#[test]
fn both_are_set_in_one_undo_step_and_taken_off() {
    let (mut s, bar) = laid_out();
    assert_eq!(saved(&s, bar), (Value::Null, Value::Null));
    let depth = s.undo_depth();
    s.run("layout.update", &json!({"element": bar, "divisionsBeforeZero": 1, "decimals": 2})).unwrap();
    assert_eq!(saved(&s, bar), (json!(1), json!(2)));
    assert_eq!(s.undo_depth(), depth + 1);
    // Another setting leaves both; null too.
    s.run("layout.update", &json!({"element": bar, "divisions": 5, "decimals": null})).unwrap();
    assert_eq!(saved(&s, bar), (json!(1), json!(2)));
    s.run("layout.update", &json!({"element": bar, "divisionsBeforeZero": 0, "decimals": "auto"})).unwrap();
    assert_eq!(saved(&s, bar), (Value::Null, Value::Null));
    s.run("edit.undo", &Value::Null).unwrap();
    assert_eq!(saved(&s, bar), (json!(1), json!(2)));
    s.run("layout.addElement", &json!({"kind": "scaleBar", "divisions": 3, "divisionsBeforeZero": 2, "decimals": 0})).unwrap();
    let added = s.project.layouts[0].elements.last().unwrap().id.into();
    assert_eq!(saved(&s, added), (json!(2), json!(0)));
}

#[test]
fn what_a_bar_cannot_take_is_refused_and_changes_nothing() {
    let (mut s, bar) = laid_out();
    let frame = s.project.layouts[0].elements.iter().find(|e| e.kind.code() == "mapFrame").unwrap().id;
    let decimals = r#"decimals is "auto" or a whole number from 0 to 3"#;
    for (command, p, said) in [
        ("layout.update", json!({"element": bar, "divisionsBeforeZero": 3}), "divisionsBeforeZero is a whole number from 0 to 2"),
        ("layout.update", json!({"element": bar, "divisionsBeforeZero": 0.5}), "divisionsBeforeZero is a whole number from 0 to 2"),
        ("layout.update", json!({"element": bar, "divisions": 9, "divisionsBeforeZero": 2}), "at most 10 together"),
        ("layout.addElement", json!({"kind": "scaleBar", "divisions": 10, "divisionsBeforeZero": 1}), "at most 10 together"),
        ("layout.update", json!({"element": bar, "decimals": 4}), decimals),
        ("layout.update", json!({"element": bar, "decimals": "two"}), decimals),
        ("layout.update", json!({"element": frame, "divisionsBeforeZero": 1}), "only scale bars take"),
        ("layout.addElement", json!({"kind": "legend", "divisionsBeforeZero": 1}), "only scale bars take"),
    ] {
        let before = serde_json::to_value(&s.project).unwrap();
        let err = s.run(command, &p).expect_err(&p.to_string()).to_string();
        assert!(err.contains(said), "{p}: {err}");
        assert_eq!(serde_json::to_value(&s.project).unwrap(), before, "{p}");
    }
}

#[test]
fn a_files_values_out_of_range_are_brought_into_it_and_counted() {
    let (s, bar) = laid_out();
    let read = |set: Value| {
        let mut layout = serde_json::to_value(&s.project.layouts[0]).unwrap();
        let e = layout["elements"].as_array_mut().unwrap().iter_mut().find(|e| e["id"] == json!(bar)).unwrap();
        e["kind"]["ScaleBar"].as_object_mut().unwrap().extend(set.as_object().unwrap().clone());
        let mut read: rustgis_map::layout::Layout = serde_json::from_value(layout).unwrap();
        let adjusted = read.clamp().elements_adjusted;
        let kind = serde_json::to_value(&read.element(bar as u32).unwrap().kind).unwrap();
        (kind["ScaleBar"]["divisions_before_zero"].clone(), kind["ScaleBar"]["decimals"].clone(), adjusted)
    };
    assert_eq!(read(json!({"divisions": 4, "divisions_before_zero": 2, "decimals": 3})), (json!(2), json!(3), 0));
    assert_eq!(read(json!({"divisions": 9, "divisions_before_zero": 2})), (json!(1), Value::Null, 1));
    assert_eq!(read(json!({"divisions_before_zero": 99, "decimals": 99})), (json!(2), json!(3), 1));
    assert_eq!(read(json!({"decimals": "many"})), (Value::Null, Value::Null, 1));
}

#[test]
fn a_project_with_either_requires_its_capability() {
    const NUMBERS: &str = "layout-scale-bar-numbers";
    let lists = |v: Value| v["requires"].as_array().is_some_and(|r| r.contains(&json!(NUMBERS)));
    for set in [json!({"divisionsBeforeZero": 1}), json!({"decimals": 0})] {
        let (mut s, bar) = laid_out();
        assert!(!lists(serde_json::to_value(&s.project).unwrap()));
        let mut p = set.clone();
        p["element"] = json!(bar);
        s.run("layout.update", &p).unwrap();
        assert!(lists(serde_json::to_value(&s.project).unwrap()), "{set}");
        let text = serde_json::to_string(&s.project).unwrap();
        let again: Project = serde_json::from_str(&text).unwrap();
        assert_eq!(serde_json::to_string(&again).unwrap(), text);
    }
}

/// The page draws them, in pixels and as text in an SVG, the numbers left of zero negative.
#[test]
fn the_page_draws_negative_numbers_with_their_decimals() {
    let (mut s, bar) = laid_out();
    let frame = s.project.layouts[0].elements.iter().find(|e| e.kind.code() == "mapFrame").unwrap().id;
    s.run("layout.update", &json!({"element": frame, "scale": 1_000_000})).unwrap();
    let p =
        json!({"element": bar, "units": "kilometers", "division": 10, "divisions": 2, "divisionsBeforeZero": 1, "decimals": 1, "w": 80});
    s.run("layout.update", &p).unwrap();
    let layout = s.project.layouts[0].clone();
    let (svg, _) = rustgis_render::svg::layout_svg(&layout, &mut s.project.maps, 96.0, &Default::default()).unwrap();
    for text in ["-10.0", "0.0", "10.0"] {
        assert!(svg.contains(&format!(r#"aria-label="{text}""#)), "{text}");
    }
}
