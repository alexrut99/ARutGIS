//! A layer's drop shadow and outer glow in its legend rows (#3734).

use super::*;
use rustgis_map::effects::{DropShadow, OuterGlow};

/// The pixels a point the legends below are drawn at.
const PPP: f32 = 4.0;

/// The legend of `map` in a 300-point box at [`PPP`], drawn on white; recorded for a vector export
/// and drawn back on white when `record`.
fn drawn(map: &Map, opts: LegendOptions, record: bool) -> Pixmap {
    let side = 1200;
    let r = Rect::from_xywh(0.0, 0.0, side as f32, side as f32).unwrap();
    let mut pm = Pixmap::new(side, side).unwrap();
    pm.fill(tiny_skia::Color::WHITE);
    if record {
        let mut c = Canvas::recording(side, side).unwrap();
        legend(&mut c, r, map, ("", 1), None, opts, f64::from(PPP));
        let (_, _, items) = c.into_drawing().unwrap().finish();
        crate::vector::replay(&items, &mut pm, Transform::identity());
    } else {
        crate::canvas::with_canvas(&mut pm, |c| legend(c, r, map, ("", 1), None, opts, f64::from(PPP)));
    }
    pm
}

fn near(pm: &Pixmap, (x, y): (u32, u32), [r, g, b]: [u8; 3]) -> bool {
    pm.pixel(x, y).is_some_and(|p| p.red().abs_diff(r) < 40 && p.green().abs_diff(g) < 40 && p.blue().abs_diff(b) < 40)
}

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const BLACK: [u8; 3] = [0, 0, 0];
const WHITE: [u8; 3] = [255, 255, 255];

/// A blue glow 1 point wide, unblurred.
fn blue_glow() -> OuterGlow {
    OuterGlow { spread: 1.0, blur: 0.0, color: Rgba::rgb(0, 0, 255), opacity: 1.0 }
}

/// A black shadow `dy` points down, unblurred.
fn black_shadow(dy: f64) -> DropShadow {
    DropShadow { dx: 0.0, dy, blur: 0.0, color: Rgba::rgb(0, 0, 0), opacity: 1.0 }
}

/// A red polygon layer with no outline, and `effects` set on it.
fn red_polygon(effects: impl FnOnce(&mut rustgis_map::Layer)) -> Map {
    let fill =
        rustgis_map::Symbol { fill: Rgba::rgb(255, 0, 0), stroke_width: 0.0, ..rustgis_map::Symbol::default_for(GeometryType::Polygon, 0) };
    shape_legend_map(GeometryType::Polygon, |l| {
        l.renderer = rustgis_map::Renderer::Single(fill);
        effects(l);
    })
}

/// A polygon's row, on pixels and recorded alike: its 16 × 9 point patch (64 × 36 px, 12 px down
/// its 60 px row) is lit blue a point round, over a black shadow 2.5 points down that shows below
/// the glow; its middle stays red. Without them, white there.
#[test]
fn a_polygon_row_casts_its_glow_and_shadow() {
    let lit = red_polygon(|l| {
        l.glow = Some(blue_glow());
        l.shadow = Some(black_shadow(2.5));
    });
    let plain = red_polygon(|_| {});
    for record in [false, true] {
        let pm = drawn(&lit, opts(true), record);
        assert!(near(&pm, (32, 30), RED), "the patch, recorded {record}");
        // 2 px above the patch, 2 px right of it (in the gap before its name) and 2 px below.
        for at in [(32, 10), (66, 30), (32, 50)] {
            assert!(near(&pm, at, BLUE), "the glow at {at:?}, recorded {record}");
        }
        // The shadow, 10 px down, past the glow's 4 px.
        assert!(near(&pm, (32, 55), BLACK), "the shadow, recorded {record}");
        // Nothing above the glow.
        assert!(near(&pm, (32, 5), WHITE), "above the glow, recorded {record}");
        let pm = drawn(&plain, opts(true), record);
        for at in [(32, 10), (66, 30), (32, 50), (32, 55)] {
            assert!(near(&pm, at, WHITE), "no effect at {at:?}, recorded {record}");
        }
    }
}

/// A point's row is the map's own marker with the shadow and glow cast from it by the map's own
/// pass, at the row's scale: in a 64 px swatch column, 60 px tall, with the 24 px gap before its
/// name.
#[test]
fn a_point_row_casts_as_the_map_does() {
    let s = rustgis_map::Symbol {
        fill: Rgba::rgb(255, 0, 0),
        size: 6.0,
        stroke_width: 0.0,
        ..rustgis_map::Symbol::default_for(GeometryType::Point, 0)
    };
    let (shadow, glow) = (DropShadow { dx: 1.0, dy: 1.5, blur: 2.0, ..black_shadow(0.0) }, OuterGlow { blur: 0.5, ..blue_glow() });
    let map = point_legend_map(|l| {
        l.renderer = rustgis_map::Renderer::Single(s);
        (l.shadow, l.glow) = (Some(shadow), Some(glow));
    });
    let mut own = Pixmap::new(88, 60).unwrap();
    crate::canvas::with_canvas(&mut own, |c| {
        draw_point(c, (32.0, 30.0), &s, &[], PPP);
        assert!(crate::shadow::under(c, crate::shadow::Beneath { shadow: Some(shadow), glow: Some(glow) }, PPP));
    });
    let mut want = Pixmap::new(1200, 1200).unwrap();
    want.fill(tiny_skia::Color::WHITE);
    want.draw_pixmap(0, 0, own.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    let got = drawn(&map, opts(true), false);
    // (Its name starts at 88 px.)
    assert!(near_corner(&got, &want, 86, 60));
    // Both show: the glow 2 px left of the marker, and the shadow, which the row without it lacks.
    assert!(near(&got, (32 - 14, 30), BLUE));
    let unshaded = drawn(&point_legend_map(|l| (l.renderer, l.glow) = (rustgis_map::Renderer::Single(s), Some(glow))), opts(true), false);
    assert!(!near_corner(&got, &unshaded, 86, 60), "the shadow shows");
}

/// A shadow moved mostly past its row is said as a dropped effect (#4109), with what falls within
/// still drawn; one that falls within it, or a glow alone, says nothing.
#[test]
fn a_shadow_past_its_row_is_said() {
    let said = |map: &Map| {
        let _ = crate::approximations::take();
        drawn(map, opts(true), false);
        crate::approximations::take().into_iter().map(|n| (n.loss, n.text)).collect::<Vec<_>>()
    };
    let named = |shadow: Option<DropShadow>, glow: Option<OuterGlow>| {
        red_polygon(|l| {
            l.name = "Parks".into();
            (l.shadow, l.glow) = (shadow, glow);
        })
    };
    // 9 points down: 3 of the 9-point patch's points are left within its 15-point row.
    assert_eq!(
        said(&named(Some(black_shadow(9.0)), None)),
        [(
            Some(rustgis_data::loss::LossCode::DroppedEffect),
            "Parks: its drop shadow's offset moves it mostly outside its legend rows, so a row shows only part of it or none; a taller legend patch or a smaller offset may show it"
                .to_string()
        )]
    );
    // 4 points down: 8 of its 9 points still within.
    assert!(said(&named(Some(black_shadow(4.0)), None)).is_empty());
    assert!(said(&named(None, Some(OuterGlow { spread: 50.0, ..blue_glow() }))).is_empty());
    // A swatch of no ink, its fill and outline wholly transparent, casts no shadow to cut off.
    let clear = red_polygon(|l| {
        let s = rustgis_map::Symbol { fill: Rgba::rgb(255, 0, 0).with_alpha(0), stroke: Rgba::rgb(0, 0, 0).with_alpha(0), ..l.symbol(0) };
        (l.renderer, l.shadow) = (rustgis_map::Renderer::Single(s), Some(black_shadow(9.0)));
    });
    assert!(said(&clear).is_empty());
    // Nor does one whose only outline has no width, where its fill is clear or its stacked fills
    // draw nothing: a point's and a stacked fill's outline of no width isn't drawn.
    let unedged =
        |s: &mut rustgis_map::Symbol| (s.fill, s.stroke, s.stroke_width) = (Rgba::rgb(255, 0, 0).with_alpha(0), Rgba::rgb(0, 0, 0), 0.0);
    let point = point_legend_map(|l| {
        let mut s = l.symbol(0);
        unedged(&mut s);
        (l.renderer, l.shadow) = (rustgis_map::Renderer::Single(s), Some(black_shadow(9.0)));
    });
    assert!(said(&point).is_empty());
    let stacked = red_polygon(|l| {
        let mut s = l.symbol(0);
        unedged(&mut s);
        l.renderer = rustgis_map::Renderer::Single(s);
        l.fill_layers = vec![rustgis_map::fills::FillLayer::default()];
        l.shadow = Some(black_shadow(9.0));
    });
    assert!(said(&stacked).is_empty());
    // A stacked fill that draws, or a plain area's opaque outline of no width (stroked at least
    // half a point), shows: said.
    let past = said(&named(Some(black_shadow(9.0)), None));
    let filled = red_polygon(|l| {
        let mut s = l.symbol(0);
        unedged(&mut s);
        l.renderer = rustgis_map::Renderer::Single(s);
        l.fill_layers = vec![rustgis_map::fills::FillLayer { color: Some(Rgba::rgb(255, 0, 0)), ..Default::default() }];
        (l.name, l.shadow) = ("Parks".into(), Some(black_shadow(9.0)));
    });
    assert_eq!(said(&filled), past);
    let outlined = red_polygon(|l| {
        let mut s = l.symbol(0);
        unedged(&mut s);
        l.renderer = rustgis_map::Renderer::Single(s);
        (l.name, l.shadow) = ("Parks".into(), Some(black_shadow(9.0)));
    });
    assert_eq!(said(&outlined), past);
    // An area's stacked strokes (a QGIS style can bring them) aren't drawn, on the map or in its
    // swatch: a clear area with them says nothing, an opaque one still says it.
    let stroked = |fill: Rgba| {
        red_polygon(|l| {
            let mut s = l.symbol(0);
            (s.fill, s.stroke) = (fill, Rgba::rgb(0, 0, 0).with_alpha(0));
            l.renderer = rustgis_map::Renderer::Single(s);
            l.line_strokes = vec![rustgis_map::LineStroke { color: Some(Rgba::rgb(0, 0, 255)), width: Some(2.0), ..Default::default() }];
            (l.name, l.shadow) = ("Parks".into(), Some(black_shadow(9.0)));
        })
    };
    assert!(said(&stroked(Rgba::rgb(255, 0, 0).with_alpha(0))).is_empty());
    assert_eq!(said(&stroked(Rgba::rgb(255, 0, 0))), past);
    // Nor with a stack of fills that draw nothing.
    let mut stacked = stroked(Rgba::rgb(255, 0, 0).with_alpha(0));
    stacked.layers[0].fill_layers = vec![rustgis_map::fills::FillLayer::default()];
    assert!(said(&stacked).is_empty());
    // A point sized 0 is still drawn a point wide, and its shadow past its row is said.
    let dot = point_legend_map(|l| {
        let s = rustgis_map::Symbol { size: 0.0, fill: Rgba::rgb(255, 0, 0), stroke: Rgba::rgb(0, 0, 0).with_alpha(0), ..l.symbol(0) };
        (l.name, l.renderer, l.shadow) = ("Dots".into(), rustgis_map::Renderer::Single(s), Some(black_shadow(9.0)));
    });
    assert_eq!(
        said(&dot),
        [(
            Some(rustgis_data::loss::LossCode::DroppedEffect),
            "Dots: its drop shadow's offset moves it mostly outside its legend rows, so a row shows only part of it or none; a taller legend patch or a smaller offset may show it"
                .to_string()
        )]
    );
    // A layer of no opacity casts nothing on the map, and in its row neither: nothing to say.
    let unseen = red_polygon(|l| {
        (l.shadow, l.transparency) = (Some(black_shadow(9.0)), 100.0);
    });
    assert!(said(&unseen).is_empty());
}

/// A line's row glows round its zigzag, on pixels and recorded alike; without a glow it doesn't.
#[test]
fn a_line_row_glows() {
    let line = |glow: Option<OuterGlow>| {
        let s = rustgis_map::Symbol {
            stroke: Rgba::rgb(255, 0, 0),
            stroke_width: 1.0,
            ..rustgis_map::Symbol::default_for(GeometryType::Polyline, 0)
        };
        shape_legend_map(GeometryType::Polyline, |l| (l.renderer, l.glow) = (rustgis_map::Renderer::Single(s), glow))
    };
    // Within its row, left of its name.
    let blue = |pm: &Pixmap| (0..60).flat_map(|y| (0..86).map(move |x| (x, y))).filter(|&at| near(pm, at, BLUE)).count();
    for record in [false, true] {
        assert!(blue(&drawn(&line(Some(blue_glow())), opts(true), record)) > 100, "recorded {record}");
        assert_eq!(blue(&drawn(&line(None), opts(true), record)), 0, "recorded {record}");
    }
}

/// Without memory for the pictures they are cast with, the row draws its swatch alone and says so,
/// as a dropped effect (#4109).
#[test]
fn a_row_without_memory_for_its_effects_says_so() {
    let map = red_polygon(|l| {
        l.name = "Parks".into();
        (l.shadow, l.glow) = (Some(black_shadow(2.5)), Some(blue_glow()));
    });
    let _ = crate::approximations::take();
    crate::shadow::GRID_LIMIT.with(|l| l.set(Some(1)));
    let pm = drawn(&map, opts(true), false);
    crate::shadow::GRID_LIMIT.with(|l| l.set(None));
    let said: Vec<_> = crate::approximations::take().into_iter().map(|n| (n.loss, n.text)).collect();
    assert_eq!(
        said,
        [(
            Some(rustgis_data::loss::LossCode::DroppedEffect),
            "Parks: its drop shadow and outer glow aren't drawn in its legend rows, as there isn't memory for the pictures cast under their swatches"
                .to_string()
        )]
    );
    assert!(near(&pm, (32, 30), RED) && near(&pm, (32, 10), WHITE) && near(&pm, (32, 55), WHITE));
}

/// A line's stack of marks with ink casts its shadow past its row and says so; one whose marks
/// draw nothing (a clear colour, no outline) casts none and says nothing.
#[test]
fn a_line_of_marks_says_its_shadow_past_its_row_only_when_they_show() {
    use rustgis_map::{LineMarkers, LineStroke};
    let said = |color: Rgba| {
        let marks = LineMarkers { size: 4.0, interval: 4.0, outline: None, ..LineMarkers::default() };
        let map = shape_legend_map(GeometryType::Polyline, |l| {
            l.line_strokes = vec![LineStroke { color: Some(color), width: Some(1.0), markers: Some(marks), ..LineStroke::default() }];
            (l.name, l.shadow) = ("Trails".into(), Some(black_shadow(100.0)));
        });
        let _ = crate::approximations::take();
        drawn(&map, opts(true), false);
        crate::approximations::take().into_iter().map(|n| (n.loss, n.text)).collect::<Vec<_>>()
    };
    let past = "Trails: its drop shadow's offset moves it mostly outside its legend rows, so a row shows only part of it or none; a taller legend patch or a smaller offset may show it";
    assert_eq!(said(Rgba::rgb(200, 0, 0)), [(Some(rustgis_data::loss::LossCode::DroppedEffect), past.to_string())]);
    assert!(said(Rgba::rgb(200, 0, 0).with_alpha(0)).is_empty());
}

/// A line's marks of a blank character (a space, which no font shapes) draw nothing, whatever
/// their colour: they cast no shadow, and say nothing.
#[test]
fn a_line_of_blank_character_marks_says_nothing_of_its_shadow() {
    use rustgis_map::{LineMarkers, LineStroke, Marker, symbology::Glyph};
    let marks = LineMarkers {
        size: 4.0,
        interval: 4.0,
        mark: rustgis_map::LineMark::Marker(Marker::Char(Glyph::new(' ', ""))),
        outline: None,
        ..LineMarkers::default()
    };
    let map = shape_legend_map(GeometryType::Polyline, |l| {
        l.line_strokes =
            vec![LineStroke { color: Some(Rgba::rgb(200, 0, 0)), width: Some(1.0), markers: Some(marks), ..LineStroke::default() }];
        (l.name, l.shadow) = ("Trails".into(), Some(black_shadow(100.0)));
    });
    let _ = crate::approximations::take();
    drawn(&map, opts(true), false);
    let said = crate::approximations::take();
    assert!(said.is_empty(), "{said:?}");
}
