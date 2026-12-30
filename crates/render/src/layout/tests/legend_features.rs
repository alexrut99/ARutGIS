//! What a legend writes and where with its wrap width, one row, class codes and titles: read from
//! the pieces it is drawn and converted to graphics from.

use super::*;
use rustgis_map::layout::{ClassDetail, ClassDetails, LayerPatches, LegendHeading, LegendPatch, LegendPatches, LegendSizes, PatchForm};

const LONG: &str = "Protected areas for sustainable use and conservation";

/// A polygon layer "Land" in one red class a value of `values`.
fn land(values: &[&str]) -> Map {
    let symbol =
        rustgis_map::Symbol { fill: Rgba::rgb(200, 0, 0), stroke_width: 0.0, ..rustgis_map::Symbol::default_for(GeometryType::Polygon, 0) };
    shape_legend_map(GeometryType::Polygon, |l| {
        l.name = "Land".into();
        l.renderer = rustgis_map::Renderer::Unique {
            field: "g".into(),
            classes: values.iter().map(|v| (v.to_string(), symbol)).collect(),
            other: symbol,
            ramp: rustgis_map::Ramp::Ember,
            class_labels: Default::default(),
            other_label: None,
            class_strokes: Default::default(),
            other_strokes: Vec::new(),
            class_fills: Default::default(),
            other_fills: Vec::new(),
            expression: None,
            keep_order: false,
            off: Default::default(),
            other_off: false,
        };
    })
}

fn details(of: &[(&str, &str, &str)]) -> ClassDetails {
    let mut d = ClassDetails::default();
    for (class, code, title) in of {
        let detail = ClassDetail { code: (*code).into(), title: (*title).into(), text: String::new() };
        d.by_layer.entry("Land".into()).or_default().insert((*class).into(), detail);
    }
    d
}

/// What a legend is asked for beside its layers.
#[derive(Default)]
struct Ask {
    wrap: Option<f64>,
    one_row: bool,
    details: ClassDetails,
    headings: Vec<LegendHeading>,
    look: LegendLook,
    patches: LegendPatches,
}

/// The pieces of `map`'s legend in a box `w` by 200 mm: its texts and its patches as (x, y, width).
type Texts = Vec<(String, f64, f64, f64, bool)>;
fn pieces(map: &mut Map, w: f64, ask: &Ask) -> (Texts, Vec<(f64, f64, f64)>) {
    let (mut texts, mut patches) = (Vec::new(), Vec::new());
    for piece in all_pieces(map, w, ask) {
        match piece {
            LegendPiece::Text { text, x, y, w, t, .. } => texts.push((text, x, y, w, t.bold)),
            LegendPiece::Patch { x, y, w, .. } => patches.push((x, y, w)),
            LegendPiece::Picture { .. } => {}
        }
    }
    (texts, patches)
}

fn all_pieces(map: &mut Map, w: f64, ask: &Ask) -> Vec<LegendPiece> {
    let asked = LegendAsked {
        all_classes: true,
        hide_other: true,
        show_no_data: false,
        layer_names: true,
        text_size: LEGEND_TEXT_PT,
        exclude: &[],
        layer_order: &[],
        column_breaks: &[],
        labels: &Default::default(),
        class_labels: &Default::default(),
        hidden_classes: &Default::default(),
        patches: &ask.patches,
        headings: &ask.headings,
        show_counts: false,
        sizes: LegendSizes::Rows,
        look: &ask.look,
        one_row: ask.one_row,
        wrap: ask.wrap,
        details: Some(&ask.details),
    };
    legend_pieces_mm(map, 1e6, ("", "", 1), &asked, (w, 200.0), false).unwrap()
}

fn words(texts: &Texts) -> Vec<&str> {
    texts.iter().map(|t| t.0.as_str()).collect()
}

#[test]
fn a_long_label_is_broken_into_lines_no_wider_than_the_wrap_width() {
    let mut map = land(&[LONG, "Water"]);
    let (plain, _) = pieces(&mut map, 150.0, &Ask::default());
    assert_eq!(words(&plain), ["Land", LONG, "Water"]);
    let (texts, patches) = pieces(&mut map, 150.0, &Ask { wrap: Some(30.0), ..Default::default() });
    let lines = &texts[1..texts.len() - 1];
    assert!(lines.len() > 1, "{texts:?}");
    assert_eq!(lines.iter().map(|t| t.0.trim()).collect::<Vec<_>>().join(" "), LONG, "every word, in order");
    assert!(lines.iter().all(|t| t.3 <= 30.5), "{lines:?}");
    // One under another from the same edge, and the next class below them all.
    assert!(lines.windows(2).all(|l| l[1].2 > l[0].2 && (l[1].1 - l[0].1).abs() < 1e-6), "{lines:?}");
    assert!(texts.last().unwrap().2 > lines.last().unwrap().2, "{texts:?}");
    assert!(patches[1].1 > patches[0].1 + 3.0, "{patches:?}");
}

/// Thai has no spaces between its words: it breaks all the same, and no letter is lost. (Measured
/// in Sarabun, which is built in: a system may have no Thai font.)
#[test]
fn a_thai_label_is_broken_without_losing_a_letter() {
    let thai = "พื้นที่ป่าสงวนแห่งชาติและเขตรักษาพันธุ์สัตว์ป่าในภาคเหนือของประเทศไทย";
    let mut map = land(&[thai]);
    let mut look = LegendLook::default();
    look.label.font_name = Some("Sarabun".into());
    let (texts, _) = pieces(&mut map, 150.0, &Ask { wrap: Some(30.0), look, ..Default::default() });
    assert!(texts.len() > 2, "{texts:?}");
    assert!(texts.iter().all(|t| t.3 > 0.0 && t.3 <= 30.5), "{texts:?}");
    assert_eq!(texts[1..].iter().map(|t| t.0.as_str()).collect::<String>(), thai);
    // No line starts with a mark that belongs to the letter before it.
    let marks = |c: char| matches!(c, '\u{0E31}' | '\u{0E34}'..='\u{0E3A}' | '\u{0E47}'..='\u{0E4E}');
    assert!(texts.iter().all(|t| !t.0.starts_with(marks)), "{texts:?}");
}

#[test]
fn one_row_lays_every_class_side_by_side() {
    let mut map = land(&["Forest", "Water", "Urban"]);
    let (texts, patches) = pieces(&mut map, 200.0, &Ask { one_row: true, ..Default::default() });
    assert_eq!(words(&texts), ["Land", "Forest", "Urban", "Water"]);
    assert_eq!(patches.len(), 3);
    assert!(patches.windows(2).all(|p| p[1].0 > p[0].0 + p[0].2 && (p[1].1 - p[0].1).abs() < 1e-6), "{patches:?}");
    assert!(texts[1..].windows(2).all(|t| t[1].1 > t[0].1 + t[0].3), "no label over the next: {texts:?}");
    assert!(texts[0].2 < texts[1].2, "the layer's name over its classes");
}

/// A code is centred in its class's patch, in ink that shows over it; a title takes the label's
/// place, in bold. Neither moves the rows.
#[test]
fn a_class_draws_its_code_in_its_patch_and_its_title_in_bold() {
    let mut map = land(&["f", "w"]);
    let look = LegendLook { patch_width: 28.0, patch_height: 14.0, ..Default::default() };
    let plain = pieces(&mut map, 100.0, &Ask { look: look.clone(), ..Default::default() });
    let ask = Ask { look, details: details(&[("f", "A1", "Forest"), ("w", "", "Water")]), ..Default::default() };
    let (texts, patches) = pieces(&mut map, 100.0, &ask);
    assert_eq!(patches, plain.1);
    let mut said = words(&texts);
    said.sort_unstable();
    assert_eq!(said, ["A1", "Forest", "Land", "Water"]);
    let of = |s: &str| texts.iter().find(|t| t.0 == s).unwrap();
    assert!(of("Forest").4 && of("Water").4, "{texts:?}");
    assert_eq!(of("Forest").2, plain.0[1].2, "on the label's line");
    let (code, patch) = (of("A1"), patches[0]);
    assert!((code.1 + code.3 / 2.0 - (patch.0 + patch.2 / 2.0)).abs() < 1.0, "{code:?} in {patch:?}");
    assert!(code.1 >= patch.0 && code.1 + code.3 <= patch.0 + patch.2, "{code:?} in {patch:?}");
}

/// Headings, titles, codes and wrapping together: every text there once, headings first.
#[test]
fn every_feature_draws_together() {
    let mut map = land(&["f", LONG, "w"]);
    let class = |text: &str, class: &str| LegendHeading {
        text: text.into(),
        classes: [("Land".to_string(), vec![class.to_string()])].into(),
        ..Default::default()
    };
    let ask = Ask {
        wrap: Some(40.0),
        details: details(&[("w", "W", "Water")]),
        headings: vec![class("Wet", "w"), class("Dry", "f")],
        ..Default::default()
    };
    let (texts, _) = pieces(&mut map, 120.0, &ask);
    let place = |s: &str| texts.iter().position(|t| t.0 == s).unwrap_or_else(|| panic!("no {s}: {texts:?}"));
    assert!(place("Wet") < place("Water") && place("Water") < place("Dry") && place("Dry") < place("f"), "{texts:?}");
    assert!(texts.iter().filter(|t| t.0 == "Water").count() == 1);
}

/// The width a wrap starts from is the room a label has: its column less its patch and indents.
#[test]
fn the_wrap_room_is_what_a_label_has_in_its_column() {
    let look = LegendLook::default();
    let one = legend_wrap_room_mm(80.0, 1, LEGEND_TEXT_PT, &look);
    assert!(one > 60.0 && one < 80.0, "{one}");
    let two = legend_wrap_room_mm(80.0, 2, LEGEND_TEXT_PT, &look);
    assert!(two > 20.0 && two < one / 2.0, "{two}");
    assert_eq!(legend_wrap_room_mm(1.0, 0, LEGEND_TEXT_PT, &look), 0.0);
}

/// A class's own patch is drawn in its colours and form, in the row it had; the class without one
/// keeps its symbol, and its code is still written.
#[test]
fn a_class_draws_its_own_patch() {
    let mut map = land(&["f", "w"]);
    let look = LegendLook { patch_width: 28.0, patch_height: 14.0, ..Default::default() };
    let plain = pieces(&mut map, 100.0, &Ask { look: look.clone(), ..Default::default() });
    let grey = LegendPatch { fill: Some(Rgba::rgb(140, 140, 140)), outline: Some(Rgba::rgb(0, 0, 255)), width: Some(2.0), shape: None };
    let ask = |patch: LegendPatch| {
        let mut patches = LegendPatches::default();
        patches.by_layer.insert("Land".into(), LayerPatches::Classes([("f".to_string(), patch)].into()));
        Ask { look: look.clone(), details: details(&[("f", "A1", "")]), patches, ..Default::default() }
    };
    let drawn = |map: &mut Map, ask: &Ask| -> Vec<(GeometryType, rustgis_map::Symbol)> {
        let patch = |p| if let LegendPiece::Patch { geometry, symbol, .. } = p { Some((geometry, symbol)) } else { None };
        all_pieces(map, 100.0, ask).into_iter().filter_map(patch).collect()
    };
    let own = drawn(&mut map, &ask(grey));
    assert_eq!((own[0].1.fill, own[0].1.stroke, own[0].1.stroke_width), (Rgba::rgb(140, 140, 140), Rgba::rgb(0, 0, 255), 2.0));
    assert_eq!((own[0].0, own[1].0), (GeometryType::Polygon, GeometryType::Polygon));
    assert_eq!(own[1].1.fill, Rgba::rgb(200, 0, 0), "the other class keeps its symbol");
    let (texts, patches) = pieces(&mut map, 100.0, &ask(grey));
    assert_eq!(patches, plain.1);
    assert!(words(&texts).contains(&"A1"), "{texts:?}");
    let line = drawn(&mut map, &ask(LegendPatch { shape: Some(PatchForm::Line), ..grey }));
    assert_eq!((line[0].0, line[1].0), (GeometryType::Polyline, GeometryType::Polygon));
}
