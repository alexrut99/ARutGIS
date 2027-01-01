//! The ground between wells as a block in the 3D scene (ARutGIS), to be turned and looked at from any
//! side: Aquifer Block's units, or the rocks of the wells' logs.

use rustgis_analysis::lithology::{Cut, ShellFace, ShellSide, shell};
use rustgis_data::{Dataset, Field, FieldType, Geometry, GeometryType, Value as Cell};
use rustgis_map::scene::MAX_EXAGGERATION;

use super::block::{Logged, is_block, logged, say_estimate};
use super::blockplan::{aimed, plan, say_blank};
use super::section::{drop_layer, globe_map, is_aquifer, put_layer, style_units, text_of};
use super::well::number;
use super::*;

/// How tall a block is drawn against its longer side, when it isn't said.
const TALL: f64 = 0.28;
/// A prism's heights by corner, as Aquifer Block names their fields.
const HEIGHTS: [&str; 6] = ["TOP_A", "BOT_A", "TOP_B", "BOT_B", "TOP_C", "BOT_C"];

/// A well as it stands in the scene: its ID, place, head and foot, metres.
type Bore = (String, Coord, f64, f64);

/// Aquifer Block in 3D: its units stood up in a scene of a map of their own.
pub(crate) fn block_scene(s: &mut Session, p: &Value) -> CmdResult {
    let layers = || s.project.maps.iter().flat_map(|m| &m.layers);
    let prisms = match p.get("layer") {
        None | Some(Value::Null) => s
            .active_layer
            .and_then(|id| s.map().layer(id))
            .filter(|l| is_block(&l.dataset))
            .or_else(|| layers().find(|l| is_block(&l.dataset)))
            .ok_or("the project has no aquifer block")?,
        Some(_) => {
            let id = s.layer_id(p)?;
            s.map().layer(id).filter(|l| is_block(&l.dataset)).ok_or("give the prisms Aquifer Block made")?
        }
    };
    let d = prisms.dataset.clone();
    let alone = truth(p, "aquifersOnly")?;
    let ask = Ask::of(p)?;
    let col = |n: &str| d.field_index(n).ok_or_else(|| format!("the block has no field {n}"));
    let (unit, rank) = (col("UNIT")?, col("ORDER")?);
    let names = [col("WELL_A")?, col("WELL_B")?, col("WELL_C")?];
    let heights = HEIGHTS.iter().map(|n| col(n)).collect::<Result<Vec<_>, _>>()?;
    let placed = d.in_lonlat()?;
    // From the top unit down, as the legend lists them.
    let mut rows: Vec<usize> = (0..d.features.len()).collect();
    rows.sort_by(|a, b| number(&d, *a, rank).unwrap_or(0.0).total_cmp(&number(&d, *b, rank).unwrap_or(0.0)));
    let mut units = heights_layer(format!("{}_3D_Units", d.name), GeometryType::Polygon, &HEIGHTS);
    let mut wells: Vec<Bore> = Vec::new();
    for r in rows {
        let (Some(Geometry::Polygon(shape)), Some(name)) = (placed.features.geometry(r), text_of(&d, r, unit)) else { continue };
        let Some(h) = heights.iter().map(|f| number(&d, r, *f)).collect::<Option<Vec<f64>>>() else { continue };
        for (i, corner) in names.iter().enumerate() {
            let (Some(id), Some(at), Some(top), Some(foot)) =
                (text_of(&d, r, *corner), shape.first().and_then(|r| r.first()?.get(i)), h.get(2 * i), h.get(2 * i + 1))
            else {
                continue;
            };
            match wells.iter_mut().find(|w| w.0 == id) {
                Some(w) => (w.2, w.3) = (w.2.max(*top), w.3.min(*foot)),
                None => wells.push((id, *at, *top, *foot)),
            }
        }
        if alone && !is_aquifer(&name) {
            continue;
        }
        let cells = std::iter::once(Cell::Text(name)).chain(h.into_iter().map(Cell::Float)).collect();
        units.push_next(Some(Geometry::Polygon(shape.clone())), cells);
    }
    if units.features.is_empty() {
        return Err(if alone { "no unit's name says it is an aquifer" } else { "the block has no prisms" }.into());
    }
    stand(s, &d.name, "Block", &ask, vec![(units, "prism")], &wells)
}

/// Lithology Block in 3D: the rocks between the wells, whole, cut, or as sections alone.
pub(crate) fn lithology_scene(s: &mut Session, p: &Value) -> CmdResult {
    let mut plan = plan(s, p)?;
    let Logged { name, wells, left, nameless, grouped } = logged(s, p)?;
    let ask = Ask::of(&aimed(p, &wells, &plan)?)?;
    if truth(p, "cut")? {
        plan.cut = Cut::Front(ask.heading);
    }
    let made = shell(&wells, &plan)?;
    let mut sides = heights_layer(format!("{name}_3D_Sides"), GeometryType::Polyline, &HEIGHTS[..4]);
    for ShellSide { rock, ends, top, bottom } in made.sides {
        let cells = vec![Cell::Text(rock), Cell::Float(top[0]), Cell::Float(bottom[0]), Cell::Float(top[1]), Cell::Float(bottom[1])];
        sides.push_next(Some(Geometry::Line(vec![ends.to_vec()])), cells);
    }
    let mut faces = heights_layer(format!("{name}_3D_Ground"), GeometryType::Polygon, &HEIGHTS);
    for ShellFace { rock, corners: [a, b, c], heights } in made.faces {
        // A sheet: its top is its bottom.
        let cells = std::iter::once(Cell::Text(rock)).chain(heights.into_iter().flat_map(|h| [Cell::Float(h), Cell::Float(h)])).collect();
        faces.push_next(Some(Geometry::Polygon(vec![vec![vec![a, b, c, a]]])), cells);
    }
    let bores: Vec<Bore> = wells
        .into_iter()
        .map(|w| {
            let deep = w.beds.iter().map(|b| b.to).fold(0.0, f64::max);
            (w.id, w.place, w.top, w.top - deep)
        })
        .collect();
    let mut parts = vec![(sides, "panel"), (faces, "prism")];
    // Sections alone have no ground.
    let ground = parts.iter().any(|(d, _)| d.features.is_empty()).then(|| format!("{name}_3D_Ground"));
    parts.retain(|(d, _)| !d.features.is_empty());
    let out = stand(s, &name, "Lithology", &ask, parts, &bores)?;
    if let Some(ground) = ground {
        drop_layer(s, &ground)?;
    }
    say_blank(s, &plan, made.share);
    say_estimate(s, &left, if grouped { nameless } else { 0 });
    Ok(out)
}

fn truth(p: &Value, key: &str) -> Result<bool, String> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(v) => v.as_bool().ok_or_else(|| format!("{key} is true or false")),
    }
}

/// How the block is asked to be looked at first.
struct Ask {
    heading: f64,
    exaggeration: Option<f64>,
}

impl Ask {
    fn of(p: &Value) -> Result<Ask, String> {
        let number = |k: &str, low: f64, high: f64| match p.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_f64().filter(|v| (low..=high).contains(v)).map(Some).ok_or_else(|| format!("{k} is a number, {low} to {high}")),
        };
        Ok(Ask {
            heading: number("heading", -360.0, 360.0)?.unwrap_or(-30.0),
            exaggeration: number("exaggeration", 0.1, MAX_EXAGGERATION)?,
        })
    }
}

fn heights_layer(name: String, gt: GeometryType, heights: &[&str]) -> Dataset {
    let fields = std::iter::once(Field::new("UNIT", FieldType::Text)).chain(heights.iter().map(|n| Field::new(*n, FieldType::Double)));
    Dataset::new(name, gt, fields.collect())
}

/// Puts a block's layers on a map of their own and stands them up in its scene, with the wells.
fn stand(s: &mut Session, base: &str, what: &str, ask: &Ask, parts: Vec<(Dataset, &str)>, wells: &[Bore]) -> CmdResult {
    let flat = |c: Coord| rustgis_geom::lonlat_to_merc(c);
    let span = |f: &dyn Fn(&Bore) -> f64| wells.iter().map(f).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let ((x0, x1), (y0, y1)) = (span(&|w| flat(w.1).x), span(&|w| flat(w.1).y));
    let ((low, _), (_, high)) = (span(&|w| w.3), span(&|w| w.2));
    let deep = high - low;
    if !(deep > 0.0 && x1 - x0 + y1 - y0 > 1.0) {
        return Err("the block is too small to stand up".into());
    }
    // Metres on the ground of a Web Mercator metre there.
    let true_size = (span(&|w| w.1.y).0.to_radians()).cos().max(0.05);
    let long = (x1 - x0).max(y1 - y0) * true_size;
    let fits = long * TALL / deep;
    let exaggeration = ask.exaggeration.unwrap_or(if fits >= 2.0 { fits.round() } else { fits.max(0.1) }).min(MAX_EXAGGERATION);

    globe_map(s, &format!("{base}_{what}_3D"))?;
    let map = s.map().name.clone();
    let mut layers = Vec::new();
    let mut unpatterned = Vec::new();
    for (d, kind) in parts {
        let name = d.name.clone();
        let flat = d.field_index("TOP_C").is_none();
        let id = put_layer(s, d)?;
        for u in style_units(s, id)? {
            if !unpatterned.contains(&u) {
                unpatterned.push(u);
            }
        }
        let mut l = json!({"layer": name, "kind": kind, "top": "TOP_A", "bottom": "BOT_A", "topEnd": "TOP_B", "bottomEnd": "BOT_B"});
        if !flat && let Some(o) = l.as_object_mut() {
            o.insert("topThird".into(), json!("TOP_C"));
            o.insert("bottomThird".into(), json!("BOT_C"));
        }
        layers.push(l);
    }
    let mut bores = Dataset::new(
        format!("{base}_3D_Wells"),
        GeometryType::Point,
        // Not a field name wells are found by: the commands go on taking the wells' own layer.
        vec![Field::new("NAME", FieldType::Text), Field::new("TOP_M", FieldType::Double), Field::new("DEPTH_M", FieldType::Double)],
    );
    for (id, at, top, foot) in wells {
        bores.push_next(Some(Geometry::Point(*at)), vec![Cell::Text(id.clone()), Cell::Float(*top), Cell::Float(top - foot)]);
    }
    let name = bores.name.clone();
    put_layer(s, bores)?;
    layers.push(json!({"layer": name, "kind": "well", "top": "TOP_M", "depth": "DEPTH_M", "label": "NAME", "color": "#303030"}));
    let pad = (x1 - x0).max(y1 - y0) * 0.04;
    // Turned about the middle of the block, not of the ground over it.
    let middle = (high + low) / 2.0 * exaggeration;
    s.run(
        "scene.set",
        &json!({
            "extent": [x0 - pad, y0 - pad, x1 + pad, y1 + pad],
            "dem": null,
            "exaggeration": exaggeration,
            "depthExaggeration": exaggeration,
            "groundOpacity": 0.0,
            "depth": (deep * 0.02).max(0.1),
            "layers": layers,
            "camera": {"heading": ask.heading, "tilt": 62.0, "zoom": 1.15, "target": [0.0, 0.0, middle]},
        }),
    )?;
    s.active_layout = None;
    s.run("map.zoomFull", &json!({}))?;
    if !unpatterned.is_empty() {
        s.notify(format!("No usual colour is known for {}: drawn in the one Symbology gives", unpatterned.join(", ")), false);
    }
    Ok(json!({"map": map, "exaggeration": exaggeration, "layers": layers.len(), "wells": wells.len()}))
}
