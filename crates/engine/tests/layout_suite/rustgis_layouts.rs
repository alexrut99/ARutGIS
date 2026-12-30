//! Projects and layout files RustGIS 0.13 saved with what ARutGIS keeps in a form of its own
//! (`rustgis_map::layout::reading_rustgis_layouts`). The fixtures in `../rustgis_layouts` are
//! RustGIS's own.

use super::*;

const FIXTURES: [(&str, &str); 12] = [
    ("layout-element-rotation", include_str!("../rustgis_layouts/layout_element_rotation.rgis")),
    ("layout-grid-halo", include_str!("../rustgis_layouts/layout_grid_halo.rgis")),
    ("layout-grid-labels-outside", include_str!("../rustgis_layouts/layout_grid_labels_outside.rgis")),
    ("layout-legend-font", include_str!("../rustgis_layouts/layout_legend_font.rgis")),
    ("layout-legend-level-size", include_str!("../rustgis_layouts/layout_legend_level_size.rgis")),
    ("layout-legend-level-style", include_str!("../rustgis_layouts/layout_legend_level_style.rgis")),
    ("layout-legend-patch-shape", include_str!("../rustgis_layouts/layout_legend_patch_shape.rgis")),
    ("layout-legend-patch-size", include_str!("../rustgis_layouts/layout_legend_patch_size.rgis")),
    ("layout-north-arrow-font", include_str!("../rustgis_layouts/layout_north_arrow_font.rgis")),
    ("layout-scale-bar-details", include_str!("../rustgis_layouts/layout_scale_bar_details.rgis")),
    ("layout-scale-bar-division-value", include_str!("../rustgis_layouts/layout_scale_bar_division_value.rgis")),
    ("layout-scale-bar-font", include_str!("../rustgis_layouts/layout_scale_bar_font.rgis")),
];

fn fixture(capability: &str) -> &'static str {
    FIXTURES.iter().find(|(name, _)| *name == capability).unwrap().1
}

/// The project in `text` opened in a session, and what opening it said.
fn opened(text: &str) -> (Session, String) {
    let mut s = crate::common::new_session(Project::default());
    s.run("project.openText", &json!({"text": text})).unwrap();
    let said = s.notices.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>().join("\n");
    (s, said)
}

/// The `kind` parameters of element `id` of the first layout as the project saves them.
fn saved(s: &Session, id: u64) -> Value {
    let project: Value = serde_json::from_str(&serde_json::to_string(&s.project).unwrap()).unwrap();
    project["layouts"][0]["elements"].as_array().unwrap().iter().find(|e| e["id"] == id).unwrap().clone()
}

#[test]
fn every_rustgis_layout_opens_converted_and_saves_in_arutgis_form() {
    for (capability, text) in FIXTURES {
        let (s, said) = opened(text);
        assert!(said.contains("were converted to ARutGIS's form"), "{capability}: {said}");
        let written = serde_json::to_string(&s.project).unwrap();
        assert!(!written.contains(&format!("\"{capability}\"")), "{capability} is RustGIS's name");
        let (again, said) = opened(&written);
        assert!(!said.contains("RustGIS saved"), "{capability}: said once: {said}");
        assert_eq!(again.project.layouts, s.project.layouts, "{capability}");
    }
}

#[test]
fn a_rustgis_turn_is_drawn_the_same_way() {
    let (s, said) = opened(fixture("layout-element-rotation"));
    assert_eq!(s.project.layouts[0].elements[0].rotation(), 30.0, "clockwise, as RustGIS drew it");
    assert_eq!(saved(&s, 1)["rotation"], -30.0, "kept anticlockwise");
    assert!(!said.contains("slightly different"), "{said}");
    // One that requires nothing is ARutGIS's, kept as it is.
    let mut own: Value = serde_json::from_str(fixture("layout-element-rotation")).unwrap();
    own.as_object_mut().unwrap().remove("requires");
    let (s, said) = opened(&own.to_string());
    assert_eq!(saved(&s, 1)["rotation"], 30.0);
    assert!(!said.contains("converted"), "{said}");
}

#[test]
fn a_rustgis_scale_bar_keeps_its_details() {
    let (s, said) = opened(fixture("layout-scale-bar-details"));
    let bar = &saved(&s, 2)["kind"]["ScaleBar"];
    assert_eq!(bar["numbers"], "Below", "{bar}");
    assert_eq!(bar["unit_label"], "Custom");
    assert_eq!(bar["unit_text"], "Kilometres");
    assert_eq!(bar["unit_place"], "AfterBar");
    assert_eq!(bar["subdivisions"], 4);
    assert_eq!(bar["divisions_before_zero"], 1);
    assert_eq!(bar["decimals"], 1);
    // Its fit changes the divisions, which ARutGIS's bar keeps.
    assert!(said.contains("1 layout element(s) RustGIS saved may look slightly different"), "{said}");
    let (s, _) = opened(fixture("layout-scale-bar-division-value"));
    assert_eq!(saved(&s, 2)["kind"]["ScaleBar"]["division"], 200.0);
}

#[test]
fn a_rustgis_legend_and_grid_keep_their_look() {
    let (s, _) = opened(fixture("layout-legend-level-size"));
    let look = &saved(&s, 2)["kind"]["Legend"]["look"];
    assert_eq!((&look["title"]["size"], &look["layer"]["size"], &look["label"]["size"]), (&json!(18.0), &json!(4.5), &json!(17.0)));
    assert_eq!(look["label"]["bold"], true);
    let (s, said) = opened(fixture("layout-legend-patch-size"));
    let look = &saved(&s, 2)["kind"]["Legend"]["look"];
    assert_eq!((&look["patch_width"], &look["patch_height"]), (&json!(30.0), &json!(14.0)));
    assert!(!said.contains("slightly different"), "{said}");
    let (s, _) = opened(fixture("layout-legend-patch-shape"));
    assert_eq!(saved(&s, 2)["kind"]["Legend"]["look"]["area_patch"], "Circle");
    let (s, _) = opened(fixture("layout-grid-halo"));
    let grid = &saved(&s, 1)["kind"]["MapFrame"]["grid"];
    assert_eq!((&grid["halo"], &grid["halo_width"]), (&json!([255, 255, 255, 255]), &json!(2.0)));
    let (s, _) = opened(fixture("layout-grid-labels-outside"));
    assert_eq!(saved(&s, 1)["kind"]["MapFrame"]["grid"]["outside"], true);
}

/// A capability none of the layouts has is needed by something that wasn't converted.
#[test]
fn a_rustgis_capability_no_element_has_is_refused_by_name() {
    let mut project: Value = serde_json::from_str(fixture("layout-grid-halo")).unwrap();
    project["requires"] = json!(["layout-grid-halo", "layout-legend-font"]);
    let err = crate::common::new_session(Project::default()).run("project.openText", &json!({"text": project.to_string()})).unwrap_err();
    assert!(err.contains("layout-legend-font") && !err.contains("layout-grid-halo"), "{err}");
    // A saved step may be what needs it: kept, and said.
    project["tasks"] =
        json!([{"name": "T", "steps": [{"title": "Add", "command": "layout.addElement", "params": {"kind": "legend", "font": "Serif"}}]}]);
    let (_, said) = opened(&project.to_string());
    assert!(said.contains("saved steps that add or change layout elements"), "{said}");
}

#[test]
fn keys_a_converted_element_does_not_read_are_said() {
    let mut project: Value = serde_json::from_str(fixture("layout-grid-halo")).unwrap();
    project["layouts"][0]["elements"][0]["hologram"] = json!(1);
    let (_, said) = opened(&project.to_string());
    assert!(said.contains("hologram"), "{said}");
}

#[test]
fn a_rustgis_layout_file_is_converted_too() {
    let project: Value = serde_json::from_str(fixture("layout-element-rotation")).unwrap();
    let mut layout = project["layouts"][0].clone();
    layout["format"] = json!(2);
    layout["requires"] = json!(["layout-element-rotation"]);
    let mut s = crate::common::new_session(Project::default());
    s.run("layout.import", &json!({"text": layout.to_string()})).unwrap();
    assert_eq!(s.project.layouts.last().unwrap().elements[0].rotation(), 30.0);
    let said = s.notices.iter().map(|n| format!("{n:?}")).collect::<String>();
    assert!(said.contains("were converted"), "{said}");
}

/// A project past the size read whole is converted as it is read from its file.
#[test]
fn a_large_rustgis_project_file_is_converted() {
    let mut project: Value = serde_json::from_str(fixture("layout-grid-halo")).unwrap();
    project["layouts"][0]["name"] = json!("Large");
    // White space makes it as large as a project read in passes.
    let text = format!("{}{}", project, " ".repeat(9 << 20));
    // `requires` comes first, as RustGIS writes it.
    let text = text.replacen('{', "{\"requires\":[\"layout-grid-halo\"],", 1).replacen(",\"requires\":[\"layout-grid-halo\"]", "", 1);
    let path = std::env::temp_dir().join(format!("rustgis-layouts-large-{}.rgis", std::process::id()));
    std::fs::write(&path, &text).unwrap();
    let read = rustgis_engine::Project::load(&path);
    let _ = std::fs::remove_file(&path);
    let written: Value = serde_json::from_str(&serde_json::to_string(&read.unwrap()).unwrap()).unwrap();
    assert_eq!(written["layouts"][0]["elements"][0]["kind"]["MapFrame"]["grid"]["halo_width"], 2.0);
}
