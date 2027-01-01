//! How a lithology block is asked for (ARutGIS): the command's parameters for the way its rocks are
//! estimated and where it is cut, and what its sheet says of them.

use rustgis_analysis::lithology::{Cut, MAX_NEARBY, MAX_STRETCH, Method, NEARBY, Plan};
use rustgis_data::{Geometry, GeometryType};

use super::*;

/// The most lines sections are made along at once.
const MAX_SECTIONS: usize = 50;
/// Metres: the farthest from a well that may be asked for.
const MAX_REACH: f64 = 1_000_000.0;
/// How far to the side of straight on a cut is looked at, degrees, so that the block's own side shows.
const ASIDE: f64 = 20.0;

/// The plan the parameters ask for, cut nowhere when they don't say where.
pub(super) fn plan(s: &Session, p: &Value) -> Result<Plan, String> {
    let given = |k: &str| p.get(k).filter(|v| !v.is_null());
    let number = |k: &str, low: f64, high: f64| {
        given(k)
            .map(|v| v.as_f64().filter(|v| (low..=high).contains(v)).ok_or_else(|| format!("{k} is a number, {low} to {high}")))
            .transpose()
    };
    let method = match ps(p, "method").unwrap_or("distance") {
        "distance" => Method::Distance,
        "nearest" => Method::Nearest,
        "direction" => Method::Direction {
            azimuth: number("direction", -360.0, 360.0)?.ok_or("the method direction needs direction: degrees clockwise from north")?,
            stretch: number("stretch", 1.0, MAX_STRETCH)?.unwrap_or(3.0),
        },
        m => return Err(format!("unknown method '{m}' (distance, nearest, direction)")),
    };
    if let Some(k) = ["direction", "stretch"].into_iter().find(|k| given(k).is_some())
        && !matches!(method, Method::Direction { .. })
    {
        return Err(format!("{k} is for the method direction"));
    }
    if method == Method::Nearest && given("nearby").is_some() {
        return Err("nearby isn't for the method nearest: one well says what lies at a place".into());
    }
    let nearby = match given("nearby") {
        None => NEARBY,
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| (1..=MAX_NEARBY).contains(n))
            .ok_or_else(|| format!("nearby is a whole number of wells, 1 to {MAX_NEARBY}"))?,
    };
    let truth = |k: &str| given(k).map_or(Ok(false), |v| v.as_bool().ok_or_else(|| format!("{k} is true or false")));
    let sections = truth("sections")?;
    let smaller = match ps(p, "keep") {
        None | Some("larger") => false,
        Some("smaller") => true,
        Some(k) => return Err(format!("unknown keep '{k}' (larger, smaller)")),
    };
    let cut = match given("cutLine") {
        None if sections => return Err("sections needs cutLine: the line or lines to make them along".into()),
        None if given("keep").is_some() => return Err("keep needs cutLine: the line to cut the block along".into()),
        None => Cut::Whole,
        Some(_) if truth("cut")? => return Err("give cut or cutLine, not both".into()),
        Some(v) => {
            let mut lines = lines(s, v)?;
            if sections {
                if lines.len() > MAX_SECTIONS {
                    return Err(format!(
                        "{} lines were given, and sections are made along {MAX_SECTIONS} at most: select some",
                        lines.len()
                    ));
                }
                Cut::Sections(lines)
            } else {
                match (lines.pop(), lines.len()) {
                    (Some(line), 0) => Cut::Line { line, smaller },
                    (_, more) => return Err(format!("a block is cut along one line, and there are {}: select one of them", more + 1)),
                }
            }
        }
    };
    Ok(Plan { method, nearby, reach: number("reach", 1.0, MAX_REACH)?, cut })
}

/// The lines `cutLine` gives: points in degrees, or a line layer's selected lines, else all it has.
fn lines(s: &Session, v: &Value) -> Result<Vec<Vec<Coord>>, String> {
    if let Value::Array(points) = v {
        let point = |p: &Value| match p.as_array().map(Vec::as_slice) {
            Some([x, y]) => {
                let (x, y) = (x.as_f64()?, y.as_f64()?);
                ((-180.0..=180.0).contains(&x) && (-90.0..=90.0).contains(&y)).then(|| Coord::new(x, y))
            }
            _ => None,
        };
        let line = points.iter().map(point).collect::<Option<Vec<_>>>();
        return Ok(vec![line.filter(|l| l.len() > 1).ok_or("cutLine is a list of two points or more, each [longitude, latitude]")?]);
    }
    let name = v.as_str().map(str::trim).filter(|n| !n.is_empty()).ok_or("cutLine is a line layer's name or a list of points")?;
    let layers = || s.project.maps.iter().flat_map(|m| &m.layers);
    let line = |l: &&rustgis_map::Layer| l.dataset.geometry_type == GeometryType::Polyline;
    // Another map's layer of the name may not be of lines.
    let layer =
        layers().filter(|l| l.name.eq_ignore_ascii_case(name)).max_by_key(|l| line(l)).ok_or_else(|| format!("no layer '{name}'"))?;
    if !line(&layer) {
        return Err(format!("'{name}' isn't a layer of lines"));
    }
    let placed = layer.dataset.in_lonlat()?;
    let rows = (0..placed.features.len()).filter(|r| layer.selection.is_empty() || layer.selection.contains(r));
    let mut out = Vec::new();
    for r in rows {
        if let Some(Geometry::Line(parts)) = placed.features.geometry(r) {
            out.extend(parts.iter().filter(|l| l.len() > 1).cloned());
        }
    }
    if out.is_empty() { Err(format!("'{name}' has no line")) } else { Ok(out) }
}

/// The parameters with the way to look at the block filled in, when its cut is to be seen and no
/// other way is asked for.
pub(super) fn aimed(p: &Value, wells: &[rustgis_analysis::lithology::LithoWell], plan: &Plan) -> Result<Value, String> {
    let mut p = p.clone();
    if p.get("heading").is_none_or(Value::is_null)
        && let Some(heading) = rustgis_analysis::lithology::facing(wells, plan)?
        && let Some(o) = p.as_object_mut()
    {
        let heading = (heading + ASIDE + 180.0).rem_euclid(360.0) - 180.0;
        o.insert("heading".into(), json!(heading));
    }
    Ok(p)
}

/// How the rocks between the wells were estimated, as the sheet says it.
pub(super) fn told(plan: &Plan, thai: bool) -> Vec<String> {
    let n = plan.nearby;
    let mut out = vec![match (plan.method, thai) {
        (Method::Distance, true) => format!("วิธีประมาณ: ไล่ตามระยะทาง ใช้ {n} บ่อใกล้ที่สุด"),
        (Method::Distance, false) => format!("Method: inverse distance, the nearest {n} wells"),
        (Method::Nearest, true) => "วิธีประมาณ: ใช้บ่อใกล้ที่สุดบ่อเดียว".into(),
        (Method::Nearest, false) => "Method: the nearest well alone".into(),
        (Method::Direction { azimuth, stretch }, true) => {
            format!("วิธีประมาณ: ตามทิศทาง {azimuth:.0}° ต่อเนื่องกว่าแนวขวาง {stretch} เท่า ใช้ {n} บ่อ")
        }
        (Method::Direction { azimuth, stretch }, false) => {
            format!("Method: along {azimuth:.0}°, {stretch} times as far as across it, {n} wells")
        }
    }];
    if let Some(reach) = plan.reach {
        out.push(if thai {
            format!("เว้นว่างเมื่อไกลจากบ่อเกิน {reach:.0} ม.")
        } else {
            format!("Left blank past {reach:.0} m from a well")
        });
    }
    out
}

/// Says how much of the ground between the wells is too far from one to be estimated.
pub(super) fn say_blank(s: &mut Session, plan: &Plan, share: f64) {
    if let Some(reach) = plan.reach.filter(|_| share < 0.9995) {
        let blank = ((1.0 - share) * 100.0).max(0.1);
        s.notify(format!("{blank:.1}% of the ground between the wells is farther than {reach:.0} m from one and is left blank"), false);
    }
}
