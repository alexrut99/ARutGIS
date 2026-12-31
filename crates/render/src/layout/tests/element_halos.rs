//! The halos behind a scale bar's numbers, a north arrow's letter and a legend's texts: under
//! everything else each draws, so that a wide one covers none of it.

use super::*;
use rustgis_map::layout::TextHalo;

const MAGENTA: Rgba = Rgba::rgb(255, 0, 255);

/// `kind` drawn in `at` on a white page over a frame, with a wide magenta halo when `on`.
fn drawn(kind: impl Fn(u32) -> ElementKind, at: (f64, f64, f64, f64), on: bool) -> tiny_skia::Pixmap {
    let mut maps = [shape_legend_map(GeometryType::Polygon, |l| l.name = "Land".into())];
    let mut l = Layout::new("Halo", 120.0, 80.0);
    let frame = serde_json::json!({"MapFrame": {"map": "m", "center": {"x": 0, "y": 0}, "scale": 1000000}});
    let frame = l.add("Map", (0.0, 0.0, 1.0, 1.0), serde_json::from_value(frame).unwrap());
    let mut kind = kind(frame);
    match &mut kind {
        ElementKind::NorthArrow { halo, .. } | ElementKind::ScaleBar { halo, .. } | ElementKind::Legend { halo, .. } => {
            *halo = TextHalo { on, color: Some(MAGENTA), width: 6.0, damaged: false }
        }
        _ => {}
    }
    l.add("Element", at, kind);
    render(&l, &mut maps, 96.0, &PageInfo::default()).unwrap()
}

/// The halo shows, and every pixel drawn solid without it is as solid with it.
#[test]
fn a_halo_shows_and_covers_nothing_its_element_draws() {
    let at = (30.0, 15.0, 70.0, 30.0);
    let bar = |frame| {
        let mut k = ElementKind::scale_bar(frame);
        if let ElementKind::ScaleBar { division, units, .. } = &mut k {
            (*division, *units) = (0.0, ScaleUnits::Kilometers);
        }
        k
    };
    let legend = |frame| {
        let kind = serde_json::json!({"Legend": {"frame": frame, "title": "Key", "all_classes": true}});
        serde_json::from_value::<ElementKind>(kind).unwrap()
    };
    let kinds: [(&str, &dyn Fn(u32) -> ElementKind); 3] =
        [("northArrow", &ElementKind::north_arrow), ("scaleBar", &bar), ("legend", &legend)];
    for (name, kind) in kinds {
        let (plain, haloed) = (drawn(kind, at, false), drawn(kind, at, true));
        let magenta = |p: &tiny_skia::PremultipliedColorU8| p.red() > 200 && p.green() < 60 && p.blue() > 200;
        assert_eq!(plain.pixels().iter().filter(|p| magenta(p)).count(), 0, "{name}");
        assert!(haloed.pixels().iter().filter(|p| magenta(p)).count() > 50, "{name}: the halo shows");
        let solid = |p: &tiny_skia::PremultipliedColorU8| u16::from(p.red()) + u16::from(p.green()) + u16::from(p.blue()) < 3 * 0x24;
        let mut seen = 0;
        for (before, after) in plain.pixels().iter().zip(haloed.pixels()) {
            if solid(before) {
                seen += 1;
                // Within a few levels: a pixel at a letter's edge isn't wholly the letter's.
                let near = |a: u8, b: u8| a.abs_diff(b) <= 4;
                assert!(
                    near(before.red(), after.red()) && near(before.green(), after.green()) && near(before.blue(), after.blue()),
                    "{name}: the halo covers what the element draws: {before:?} became {after:?}"
                );
            }
        }
        assert!(seen > 20, "{name}: {seen} solid pixels");
    }
}
