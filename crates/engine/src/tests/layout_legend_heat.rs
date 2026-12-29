//! A legend of a heat-mapped layer, which it lists by a colour bar (#5082).

use super::*;

/// A layout with a legend of the sample, whose Cities are drawn as a heat map.
fn laid_out() -> (Session, u64) {
    let mut s = world();
    s.run("layer.aggregation", &json!({"layer": "Cities", "shape": "heatmap"})).unwrap();
    s.run("layout.new", &json!({"template": "map"})).unwrap();
    let legend = s.project.layouts[0].elements.iter().find(|e| e.kind.code() == "legend").unwrap().id.into();
    (s, legend)
}

#[test]
fn a_heat_mapped_layers_legend_takes_no_class_settings() {
    let (mut s, legend) = laid_out();
    let depth = s.undo_depth();
    for (given, said) in [
        (json!({"hiddenClasses": {"Cities": ["Small"]}}), "'Cities' has no classes to leave out"),
        (json!({"classLabels": {"Cities": {"Small": "Few"}}}), "'Cities' has no classes to rename"),
    ] {
        let mut params = given.clone();
        params["element"] = json!(legend);
        let err = s.run("layout.update", &params).expect_err(said);
        assert!(err.to_string().contains(said), "{given}: {err}");
    }
    assert_eq!(s.undo_depth(), depth);
    // The layer's name can still be changed.
    s.run("layout.update", &json!({"element": legend, "labels": {"Cities": "Density"}})).unwrap();
}
