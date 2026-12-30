//! A scale bar's divisions left of zero and its fixed decimals.

use super::*;

/// A bar of `divisions` with `before` left of zero and `decimals`, drawn 300 by 60 at 100 m a point.
fn drawn(divisions: usize, before: usize, decimals: Option<u8>, style: ScaleBarStyle) -> Pixmap {
    let mut pm = Pixmap::new(300, 60).unwrap();
    pm.fill(tiny_skia::Color::WHITE);
    let kind = bar_kind(|k| {
        if let ElementKind::ScaleBar { units, divisions: d, divisions_before_zero, decimals: n, style: s, .. } = k {
            (*units, *d, *divisions_before_zero, *n, *s) = (ScaleUnits::Kilometers, divisions, before, decimals, style);
        }
    });
    let look = ScaleLook::of(&kind).unwrap();
    let r = Rect::from_xywh(0.0, 0.0, 300.0, 60.0).unwrap();
    crate::canvas::with_canvas(&mut pm, |c| scale_bar(c, r, 100.0, &look, 1.0, false));
    pm
}

/// The dark stretches along the bar's middle row, as their first and last pixel.
fn dark(pm: &Pixmap) -> Vec<(u32, u32)> {
    let y = (60.0 * 0.62) as u32;
    let mut out: Vec<(u32, u32)> = Vec::new();
    for x in (0..pm.width()).filter(|&x| pm.pixel(x, y).is_some_and(ink)) {
        match out.last_mut() {
            Some(run) if run.1 + 1 == x => run.1 = x,
            _ => out.push((x, x)),
        }
    }
    out
}

/// The division right of zero is dark whatever is drawn left of it, and every division is as wide.
#[test]
fn divisions_left_of_zero_are_as_wide_and_take_turns_from_zero() {
    let one = dark(&drawn(3, 1, None, ScaleBarStyle::Alternating));
    // Light, dark (from zero), light, dark; the light one's outline is a thin dark line of its own.
    let wide: Vec<u32> = one.iter().map(|(a, b)| b - a).filter(|w| *w > 5).collect();
    assert_eq!(wide.len(), 2, "{one:?}");
    assert!(wide[0].abs_diff(wide[1]) <= 3, "{one:?}");
    let two = dark(&drawn(2, 2, None, ScaleBarStyle::Alternating));
    let wide: Vec<u32> = two.iter().map(|(a, b)| b - a).filter(|w| *w > 5).collect();
    assert_eq!(wide.len(), 2, "dark, light, dark (from zero), light: {two:?}");
    // Each style draws more to the left, and all of it within the element.
    for style in [ScaleBarStyle::Alternating, ScaleBarStyle::Line, ScaleBarStyle::Stepped] {
        assert_ne!(drawn(3, 1, None, style).data(), drawn(4, 0, None, style).data(), "{style:?}");
    }
}

/// Too many divisions left of zero draw as many as a bar has room for, never past ten in all.
#[test]
fn a_bar_draws_ten_divisions_at_most() {
    assert_eq!(drawn(10, 2, None, ScaleBarStyle::Alternating).data(), drawn(10, 0, None, ScaleBarStyle::Alternating).data());
    assert_eq!(drawn(9, 2, None, ScaleBarStyle::Alternating).data(), drawn(9, 1, None, ScaleBarStyle::Alternating).data());
}

/// The numbers: as many decimals as each needs, or as many as asked with the thousands apart.
#[test]
fn numbers_take_the_decimals_asked() {
    use crate::layout::scale_bar::bar_number;
    assert_eq!(bar_number(2500.0, 500.0, None, false), "2500");
    assert_eq!(bar_number(2500.0, 500.0, Some(1), false), "2,500.0");
    assert_eq!(bar_number(0.25, 0.25, Some(0), false), bar_number(0.0, 1.0, Some(0), false), "rounded to none");
    assert_eq!(bar_number(-0.5, 0.5, None, true), "-0,5");
    assert_eq!(bar_number(-0.5, 0.5, Some(2), false), "-0.50");
    assert_eq!(bar_number(1.0e300, 1.0, Some(3), false).len(), "1,000,000,000,000,000.000".len());
    assert_ne!(drawn(3, 0, Some(2), ScaleBarStyle::Line).data(), drawn(3, 0, None, ScaleBarStyle::Line).data());
}

/// What gives way when no division length is set: the bar never passes its room or ten divisions.
#[test]
fn a_fit_changes_the_divisions_or_the_width() {
    use crate::layout::scale_bar::bar_fit;
    use rustgis_map::layout::ScaleBarFit::{self, AdjustDivision, AdjustDivisionValue, AdjustWidth};
    let fit = |count, division, fit, room| {
        let b = bar_fit(ScaleUnits::Kilometers, count, division, fit, room);
        (b.total, b.divisions)
    };
    // 7,300 m of room: 5 km in four, seven of a kilometre, or four of one.
    assert_eq!(fit((0, 4), 0.0, AdjustDivisionValue, 7300.0), (5.0, 4));
    assert_eq!(fit((0, 4), 0.0, AdjustDivision, 7300.0), (7.0, 7));
    assert_eq!(fit((0, 4), 0.0, AdjustWidth, 7300.0), (4.0, 4));
    // One left of zero takes a division of the room.
    assert_eq!(fit((1, 4), 0.0, AdjustDivision, 7300.0), (6.0, 6));
    // A division set is taken as it is.
    assert_eq!(fit((0, 4), 3.0, AdjustDivision, 7300.0), (12.0, 4));
    for room in [0.7, 12.0, 999.0, 7300.0, 4.2e6] {
        for before in 0..=2usize {
            for asked in 1..=(10 - before) {
                for f in ScaleBarFit::ALL {
                    let (total, n) = fit((before, asked), 0.0, f, room);
                    let whole = total / n as f64 * (n + before) as f64 * 1000.0;
                    assert!(whole > 0.0 && whole <= room * (1.0 + 1e-6), "{f:?} {before}+{asked} in {room}: {whole}");
                    assert!(n >= 1 && n + before <= 10, "{f:?} {before}+{asked} in {room}: {n}");
                }
            }
        }
    }
    assert!(!bar_fit(ScaleUnits::Auto, (0, 4), 0.0, AdjustDivision, f64::NAN).total.is_normal());
}
