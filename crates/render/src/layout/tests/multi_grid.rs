//! Several grids on one map frame (#4019).

use super::*;

/// A 100 × 100 mm page with a 50 mm frame drawing `grids`, at ten pixels a millimetre.
fn page(grids: &[serde_json::Value]) -> Pixmap {
    let mut l = Layout::new("L", 100.0, 100.0);
    let mut kind = serde_json::json!({"MapFrame": {"map": "m", "center": Coord::new(0.0, 0.0), "scale": 1e8, "border_width": 0}});
    if let Some((first, rest)) = grids.split_first() {
        kind["MapFrame"]["grid"] = first.clone();
        kind["MapFrame"]["grids"] = serde_json::Value::from(rest.to_vec());
    }
    l.add("Frame", (25.0, 25.0, 50.0, 50.0), serde_json::from_value(kind).unwrap());
    render(&l, &mut [Map::new("m")], 254.0, &PageInfo::default()).unwrap()
}

fn grid(step: f64, color: [u8; 4]) -> serde_json::Value {
    let edges = serde_json::json!({"top": true, "bottom": true, "left": true, "right": true});
    serde_json::json!({"step": step, "color": color, "edges": edges})
}

#[test]
fn every_grid_draws_its_lines() {
    let one = page(&[grid(20.0, [255, 0, 0, 255])]);
    let two = page(&[grid(20.0, [255, 0, 0, 255]), grid(7.0, [0, 0, 255, 255])]);
    let blue = |pm: &Pixmap| pm.pixels().iter().filter(|p| p.blue() > 200 && p.red() < 80 && p.green() < 80).count();
    assert_eq!(blue(&one), 0);
    assert!(blue(&two) > 100);
}
