//! Groundwater (ARutGIS): what a hydrogeologist makes from borehole logs. Bore Lines stands each
//! logged interval at its well, Geologic Section joins the same units from well to well into
//! panels, Section Drawing lays those panels out flat as a drawing in metres, and Groundwater
//! Flow draws which way the water runs down a water level surface.
//!
//! A well's log is rows of a table: the well's ID, the depths an interval lies between and its
//! unit (its rock or its aquifer). Heights are metres above sea level, depths metres below the
//! wellhead.
use super::*;
use rustgis_data::loss::{LossCode, LossMessage};
use std::collections::BTreeMap;

/// The most logged intervals of one well: two wells' logs are matched every interval of one
/// against every one of the other.
const MAX_INTERVALS: usize = 2_000;
/// The most arrows Groundwater Flow draws.
const MAX_ARROWS: f64 = 250_000.0;
/// The most lines of heights, and of distances, a drawing's grid has.
const GRID_LINES: f64 = 12.0;

/// How a panel of a section was drawn, as its STATUS says.
const CORRELATED: &str = "correlated";
const PINCHES_OUT: &str = "pinches out";
const INFERRED: &str = "inferred";

/// One interval of a well's log, depths in metres below the wellhead.
#[derive(Clone, Debug, PartialEq)]
struct Interval {
    from: f64,
    to: f64,
    unit: String,
}

/// A well with its log.
struct Bore {
    id: String,
    at: Coord,
    /// The wellhead's height above sea level (0 where the wells give none).
    top: f64,
    water: Option<f64>,
    log: Vec<Interval>,
}

/// The wells and their logs as the tools' parameters name them, with what was left out.
struct Bores {
    bores: Vec<Bore>,
    /// Whether the wells gave the heights of their heads.
    levelled: bool,
    losses: Vec<LossMessage>,
}

fn loss(code: LossCode, text: String) -> LossMessage {
    LossMessage { code, text }
}

/// A well's ID as both tables are matched by, or a unit's name: a whole number the same however
/// it is held; `None` when empty.
fn key(v: ValueRef<'_>) -> Option<String> {
    if matches!(v, ValueRef::Null) {
        return None;
    }
    let text = match v.as_f64() {
        Some(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < 1e15 && v.as_str().is_none() => format!("{n:.0}"),
        _ => v.to_string().trim().to_string(),
    };
    (!text.is_empty()).then_some(text)
}

/// The column a parameter names, which may be left out.
fn optional_field(ds: &Dataset, p: &Json, k: &str) -> Result<Option<usize>, String> {
    match s(p, k).trim() {
        "" => Ok(None),
        name => find_field_case_insensitive(ds, name).map(Some),
    }
}

/// Reads the wells and their logs.
fn read_bores(inp: &dyn Inputs, p: &Json) -> Result<Bores, String> {
    let (wells, logs) = (input(inp, p, "wells")?, input(inp, p, "logs")?);
    if wells.geometry_type != GeometryType::Point {
        return Err(format!("'{}' isn't a point layer: give the wells as points", wells.name));
    }
    let need = |ds: &Dataset, k: &str| find_field_case_insensitive(ds, s(p, k).trim());
    let id = need(wells, "wells_id")?;
    let (top, water) = (optional_field(wells, p, "wells_top")?, optional_field(wells, p, "wells_water")?);
    let (log_id, from, to, unit) = (need(logs, "logs_id")?, need(logs, "logs_from")?, need(logs, "logs_to")?, need(logs, "logs_unit")?);
    let convert = wells.lonlat_conversion()?;
    let number = |ds: &Dataset, row: usize, f: usize| ds.value(row, f).as_f64().filter(|v| v.is_finite());

    let mut bores: Vec<Bore> = Vec::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    let (mut unplaced, mut unlevelled, mut repeated) = (0usize, 0usize, 0usize);
    let picked = rows(inp, p, "wells", wells);
    // The wells left out by a selection or a query, whose logs are not orphans.
    let all_ids: HashSet<String> = (0..wells.features.len()).filter_map(|r| key(wells.value(r, id))).collect();
    for (i, &row) in picked.iter().enumerate() {
        if i % 256 == 0 {
            crate::control::check()?;
        }
        let place = wells.features.geometry(row).and_then(|g| Dataset::converted_to_lonlat(&convert, g)).map(Cow::into_owned).and_then(
            |g| match g {
                Geometry::Point(c) => Some(c),
                Geometry::MultiPoint(v) => v.first().copied().filter(|a| v.iter().all(|c| c == a)),
                _ => None,
            },
        );
        let (Some(at), Some(id)) = (place.filter(|c| c.is_finite()), key(wells.value(row, id))) else {
            unplaced += 1;
            continue;
        };
        let head = match top {
            None => 0.0,
            Some(f) => match number(wells, row, f) {
                Some(h) => h,
                None => {
                    unlevelled += 1;
                    continue;
                }
            },
        };
        if by_id.contains_key(&id) {
            repeated += 1;
            continue;
        }
        by_id.insert(id.clone(), bores.len());
        bores.push(Bore { id, at, top: head, water: water.and_then(|f| number(wells, row, f)).filter(|w| *w >= 0.0), log: Vec::new() });
    }

    let (mut unread, mut orphans) = (0usize, 0usize);
    let mut first_orphan = None;
    for (i, row) in rows(inp, p, "logs", logs).into_iter().enumerate() {
        if i % 256 == 0 {
            crate::control::check()?;
        }
        let interval = (|| {
            let (a, b) = (number(logs, row, from)?, number(logs, row, to)?);
            let name = key(logs.value(row, unit))?;
            (a >= 0.0 && b > a).then_some(Interval { from: a, to: b, unit: name })
        })();
        let (Some(id), Some(interval)) = (key(logs.value(row, log_id)), interval) else {
            unread += 1;
            continue;
        };
        match by_id.get(&id).and_then(|i| bores.get_mut(*i)) {
            Some(b) if b.log.len() >= MAX_INTERVALS => {
                return Err(format!("well {id} has more than {MAX_INTERVALS} logged intervals: merge the thin ones first"));
            }
            Some(b) => b.log.push(interval),
            None if all_ids.contains(&id) => {}
            None => {
                orphans += 1;
                first_orphan.get_or_insert(id);
            }
        }
    }
    let mut overlapping = 0usize;
    for b in &mut bores {
        b.log.sort_by(|x, y| x.from.total_cmp(&y.from).then(x.to.total_cmp(&y.to)));
        let mut end = 0.0f64;
        b.log.retain_mut(|i| {
            if i.from < end - 1e-9 {
                overlapping += 1;
                i.from = end;
            }
            end = end.max(i.to);
            i.to - i.from > 1e-9
        });
    }
    let logged = bores.len();
    bores.retain(|b| !b.log.is_empty());
    let unlogged = logged - bores.len();
    if bores.is_empty() {
        return Err(format!(
            "no well of '{}' has a log in '{}' that can be read: check the ID fields hold the same IDs, and that the depths are numbers with 'from' above 'to'",
            wells.name, logs.name
        ));
    }

    let mut losses = Vec::new();
    let mut say = |n: usize, code: LossCode, text: String| {
        if n > 0 {
            losses.push(loss(code, format!("{n} {text}")));
        }
    };
    say(unplaced, LossCode::DroppedFeature, format!("well(s) of '{}' have no ID or no single place: left out", wells.name));
    say(unlevelled, LossCode::DroppedFeature, format!("well(s) have no number in '{}': left out", s(p, "wells_top").trim()));
    say(repeated, LossCode::DroppedFeature, "well(s) repeat the ID of one before them: left out".into());
    say(
        unread,
        LossCode::DroppedFeature,
        format!("row(s) of '{}' have no ID, no unit, or depths that aren't numbers going down: left out", logs.name),
    );
    say(
        orphans,
        LossCode::DroppedFeature,
        format!(
            "row(s) of '{}' are of wells '{}' doesn't have (the first: {}): left out",
            logs.name,
            wells.name,
            first_orphan.unwrap_or_default()
        ),
    );
    say(overlapping, LossCode::DroppedOverlap, "logged interval(s) overlap the one above them: each starts where that one ends".into());
    say(unlogged, LossCode::DroppedFeature, "well(s) have no logged interval: left out".into());
    Ok(Bores { bores, levelled: top.is_some(), losses })
}

/// What a run says of heights when the wells gave none.
fn heights_note(levelled: bool) -> Option<String> {
    (!levelled)
        .then(|| "No wellhead height was given, so every wellhead is at 0 m and heights are depths below the ground, negative".to_string())
}

/// Bore Lines: a point at its well for each logged interval, with its depths, heights, thickness
/// and unit, for the 3D scene to stand up.
pub(super) fn bore_lines(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let Bores { bores, levelled, losses } = read_bores(inp, p)?;
    let field = Field::new;
    let mut out = Dataset::new(
        out_name(p, "Bore_Lines".into()),
        GeometryType::Point,
        vec![
            field("WELL", FieldType::Text),
            field("UNIT", FieldType::Text),
            field("FROM_M", FieldType::Double),
            field("TO_M", FieldType::Double),
            field("THICK_M", FieldType::Double),
            field("HEAD_ELEV", FieldType::Double),
            field("TOP_ELEV", FieldType::Double),
            field("BOT_ELEV", FieldType::Double),
            field("WATER_M", FieldType::Double),
        ],
    );
    let mut units: HashSet<&str> = HashSet::new();
    for (i, b) in bores.iter().enumerate() {
        if i % 64 == 0 {
            crate::control::check()?;
        }
        for v in &b.log {
            units.insert(&v.unit);
            out.push_next(
                Some(Geometry::Point(b.at)),
                vec![
                    Value::Text(b.id.clone()),
                    Value::Text(v.unit.clone()),
                    Value::Float(v.from),
                    Value::Float(v.to),
                    Value::Float(v.to - v.from),
                    Value::Float(b.top),
                    Value::Float(b.top - v.from),
                    Value::Float(b.top - v.to),
                    b.water.map_or(Value::Null, Value::Float),
                ],
            );
        }
    }
    let mut messages =
        vec![format!("Bore Lines: {} interval(s) of {} unit(s) in {} well(s)", out.features.len(), units.len(), bores.len())];
    messages.extend(heights_note(levelled));
    Ok(ToolResult { findings: None, output: Output::Layer(out), messages, losses })
}

/// A stretch of a well for matching: heights above sea level, and its unit (`None` where the log
/// has a gap).
#[derive(Clone, Debug, PartialEq)]
struct Stretch {
    top: f64,
    bottom: f64,
    unit: Option<String>,
}

/// A well's log as stretches that meet from the head to the bottom: neighbours of one unit are
/// one, and a gap in the log is a stretch with no unit.
fn stretches(b: &Bore) -> Vec<Stretch> {
    let mut out: Vec<Stretch> = Vec::new();
    let mut end = 0.0;
    for i in &b.log {
        if i.from - end > 1e-9 {
            out.push(Stretch { top: b.top - end, bottom: b.top - i.from, unit: None });
        }
        end = i.to;
        match out.last_mut() {
            Some(l) if l.unit.as_deref() == Some(i.unit.as_str()) => l.bottom = b.top - i.to,
            _ => out.push(Stretch { top: b.top - i.from, bottom: b.top - i.to, unit: Some(i.unit.clone()) }),
        }
    }
    out
}

/// A panel between two wells: a unit's top and bottom at each.
#[derive(Debug, PartialEq)]
struct Panel {
    unit: String,
    a: (f64, f64),
    b: (f64, f64),
    status: &'static str,
}

/// Joins two wells' logs, unit by unit from the top down. The units found in both, in the same
/// order, are matched so that as much of the logs' thickness as can be is (a longest common
/// subsequence, weighted by thickness); a unit found in one thins to nothing at the other, at the
/// depth between the matched units round it. Together the panels fill the ground between the two
/// wells with no gap and no overlap. Below the last match, where the wells no longer agree or one
/// has ended, a panel is inferred.
fn correlate(a: &[Stretch], b: &[Stretch]) -> Vec<Panel> {
    let (n, m) = (a.len(), b.len());
    let score = |x: &Stretch, y: &Stretch| {
        // A match is worth something of itself, so one of two thin beds isn't passed over.
        (x.unit == y.unit).then(|| 1.0 + (x.top - x.bottom).min(y.top - y.bottom))
    };
    // best[i][j]: the most that a's stretches from i and b's from j can match.
    let mut best = vec![0.0f64; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for (i, x) in a.iter().enumerate().rev() {
        for (j, y) in b.iter().enumerate().rev() {
            let skip = best[at(i + 1, j)].max(best[at(i, j + 1)]);
            best[at(i, j)] = score(x, y).map_or(skip, |s| skip.max(s + best[at(i + 1, j + 1)]));
        }
    }
    let (mut i, mut j) = (0, 0);
    // Where the last panel ended at each well.
    let mut za = a.first().map_or(0.0, |x| x.top);
    let mut zb = b.first().map_or(0.0, |x| x.top);
    let mut out = Vec::new();
    while i < n || j < m {
        let left = best[at(i, j)];
        let single = if left > 0.0 { PINCHES_OUT } else { INFERRED };
        match (a.get(i), b.get(j)) {
            (Some(x), Some(y)) if score(x, y).is_some_and(|s| s + best[at(i + 1, j + 1)] >= left - 1e-9) => {
                (za, zb) = (x.bottom, y.bottom);
                if let Some(unit) = &x.unit {
                    out.push(Panel { unit: unit.clone(), a: (x.top, x.bottom), b: (y.top, y.bottom), status: CORRELATED });
                }
                i += 1;
                j += 1;
            }
            (Some(x), _) if j >= m || best[at(i + 1, j)] >= left - 1e-9 => {
                za = x.bottom;
                if let Some(unit) = &x.unit {
                    out.push(Panel { unit: unit.clone(), a: (x.top, x.bottom), b: (zb, zb), status: single });
                }
                i += 1;
            }
            (_, Some(y)) => {
                zb = y.bottom;
                if let Some(unit) = &y.unit {
                    out.push(Panel { unit: unit.clone(), a: (za, za), b: (y.top, y.bottom), status: single });
                }
                j += 1;
            }
            // Not reached: one of the arms above takes every other case.
            _ => break,
        }
    }
    out
}

/// How far along a line a place is, and how far from it (metres on the ground, on a plane that
/// touches it there: true near the line, which is where wells are kept).
fn along(line: &[Coord], at: Coord) -> Option<(f64, f64)> {
    let east = rustgis_geom::wgs84_distance_m(Coord::new(at.x - 0.005, at.y), Coord::new(at.x + 0.005, at.y)) * 100.0;
    let north = rustgis_geom::wgs84_distance_m(Coord::new(at.x, at.y - 0.005), Coord::new(at.x, at.y + 0.005)) * 100.0;
    let flat = |c: Coord| ((c.x - at.x) * east, (c.y - at.y) * north);
    let mut run = 0.0;
    let mut nearest: Option<(f64, f64)> = None;
    for w in line.windows(2) {
        let ((ax, ay), (bx, by)) = (flat(w[0]), flat(w[1]));
        let (dx, dy) = (bx - ax, by - ay);
        let len = dx.hypot(dy);
        let t = if len > 0.0 { (-(ax * dx + ay * dy) / (len * len)).clamp(0.0, 1.0) } else { 0.0 };
        let off = (ax + dx * t).hypot(ay + dy * t);
        if off.is_finite() && nearest.is_none_or(|(_, o)| off < o) {
            nearest = Some((run + len * t, off));
        }
        run += len;
    }
    nearest
}

/// A section's panels as a layer holds them: the fields Section Drawing and the 3D scene read.
const PANEL_FIELDS: [(&str, FieldType); 13] = [
    ("SECTION", FieldType::Integer),
    ("UNIT", FieldType::Text),
    ("STATUS", FieldType::Text),
    ("WELL_A", FieldType::Text),
    ("WELL_B", FieldType::Text),
    ("DIST_A", FieldType::Double),
    ("DIST_B", FieldType::Double),
    ("TOP_A", FieldType::Double),
    ("BOT_A", FieldType::Double),
    ("TOP_B", FieldType::Double),
    ("BOT_B", FieldType::Double),
    ("THICK_A", FieldType::Double),
    ("THICK_B", FieldType::Double),
];

/// Geologic Section: the wells near each section line, in order along it, and between each two of
/// them a panel for each unit.
pub(super) fn section(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let Bores { bores, levelled, mut losses } = read_bores(inp, p)?;
    let lines = input(inp, p, "line")?;
    if lines.geometry_type != GeometryType::Polyline {
        return Err(format!("'{}' isn't a line layer: draw the section as a line past the wells", lines.name));
    }
    let reach = num(p, "distance").unwrap_or(1_000.0);
    if reach <= 0.0 {
        return Err("distance is metres, above 0".into());
    }
    let convert = lines.lonlat_conversion()?;
    let mut out = Dataset::new(
        out_name(p, "Geologic_Section".into()),
        GeometryType::Polyline,
        PANEL_FIELDS.iter().map(|(n, t)| Field::new(*n, *t)).collect(),
    );
    let picked = rows(inp, p, "line", lines);
    let logs: Vec<Vec<Stretch>> = bores.iter().map(stretches).collect();
    let (mut drawn, mut inferred, mut short, mut together) = (0i64, 0usize, 0usize, 0usize);
    let mut used: HashSet<usize> = HashSet::new();
    crate::control::begin(picked.len());
    for (done, &row) in picked.iter().enumerate() {
        crate::control::check()?;
        crate::control::reached(done);
        let parts = match lines.features.geometry(row).and_then(|g| Dataset::converted_to_lonlat(&convert, g)).map(Cow::into_owned) {
            Some(Geometry::Line(parts)) => parts,
            _ => Vec::new(),
        };
        // A line in several parts is several sections.
        for line in &parts {
            let mut near: Vec<(f64, usize)> = Vec::new();
            for (i, b) in bores.iter().enumerate() {
                if i % 256 == 0 {
                    crate::control::check()?;
                }
                if let Some((run, off)) = along(line, b.at)
                    && off <= reach
                {
                    near.push((run, i));
                }
            }
            near.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            if near.len() < 2 {
                short += 1;
                continue;
            }
            drawn += 1;
            used.extend(near.iter().map(|n| n.1));
            let mut run = 0.0;
            for pair in near.windows(2) {
                crate::control::check()?;
                let (ia, ib) = (pair[0].1, pair[1].1);
                let (Some(a), Some(b), Some(la), Some(lb)) = (bores.get(ia), bores.get(ib), logs.get(ia), logs.get(ib)) else { continue };
                let len = rustgis_geom::wgs84_distance_m(a.at, b.at);
                // Two wells at one place have no ground between them.
                if !(len.is_finite() && len > 0.01) {
                    together += 1;
                    continue;
                }
                for panel in correlate(la, lb) {
                    inferred += usize::from(panel.status == INFERRED);
                    out.push_next(
                        Some(Geometry::Line(vec![vec![a.at, b.at]])),
                        vec![
                            Value::Int(drawn),
                            Value::Text(panel.unit),
                            Value::Text(panel.status.into()),
                            Value::Text(a.id.clone()),
                            Value::Text(b.id.clone()),
                            Value::Float(run),
                            Value::Float(run + len),
                            Value::Float(panel.a.0),
                            Value::Float(panel.a.1),
                            Value::Float(panel.b.0),
                            Value::Float(panel.b.1),
                            Value::Float(panel.a.0 - panel.a.1),
                            Value::Float(panel.b.0 - panel.b.1),
                        ],
                    );
                }
                run += len;
            }
        }
    }
    crate::control::finish();
    if out.features.is_empty() {
        return Err(format!(
            "no section line of '{}' has two wells with logs within {reach} m of it: draw it past them, or give a larger distance",
            lines.name
        ));
    }
    let mut messages = vec![format!(
        "Geologic Section: {} panel(s) in {drawn} section(s) through {} well(s) within {reach} m, drawn straight from well to well",
        out.features.len(),
        used.len()
    )];
    if inferred > 0 {
        messages.push(format!(
            "{inferred} panel(s) are inferred (STATUS): below the last unit two neighbouring wells share, a unit is drawn thinning to nothing at the well that doesn't show it"
        ));
    }
    messages.extend(heights_note(levelled));
    if short > 0 {
        losses
            .push(loss(LossCode::DroppedFeature, format!("{short} section line(s) have fewer than two wells within {reach} m: not drawn")));
    }
    if together > 0 {
        losses.push(loss(
            LossCode::DroppedFeature,
            format!("{together} pair(s) of wells next to each other on a section are at one place: no panel is drawn between them"),
        ));
    }
    Ok(ToolResult { findings: None, output: Output::Layer(out), messages, losses })
}

/// A round number (1, 2 or 5 times a power of ten) no less than `v`.
fn round_up(v: f64) -> f64 {
    let ten = 10f64.powf(v.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * ten).find(|r| *r >= v * (1.0 - 1e-9)).unwrap_or(ten * 10.0)
}

/// Section Drawing: a geologic section's panels laid flat, distance across and height up, as a
/// drawing in metres of its own (no place on the globe), with its wells and a grid of heights and
/// distances.
pub(super) fn drawing(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let ds = input(inp, p, "input")?;
    let mut cols = [0usize; PANEL_FIELDS.len()];
    for (slot, (name, _)) in cols.iter_mut().zip(PANEL_FIELDS) {
        *slot = ds.field_index(name).ok_or_else(|| format!("'{}' has no field {name}: give a layer Geologic Section made", ds.name))?;
    }
    let [section, unit, status, well_a, well_b, dist_a, dist_b, top_a, bot_a, top_b, bot_b, _, _] = cols;
    let asked = num(p, "exaggeration").unwrap_or(0.0);
    if !(0.0..=1_000.0).contains(&asked) {
        return Err("exaggeration is 0 (worked out) to 1000".into());
    }
    let picked = rows(inp, p, "input", ds);
    struct Flat {
        row: usize,
        section: i64,
        x: [f64; 2],
        a: [f64; 2],
        b: [f64; 2],
    }
    let mut flats: Vec<Flat> = Vec::new();
    let mut unread = 0usize;
    for (i, &row) in picked.iter().enumerate() {
        if i % 256 == 0 {
            crate::control::check()?;
        }
        let n = |f: usize| ds.value(row, f).as_f64().filter(|v| v.is_finite() && v.abs() < 1e7);
        let read = (|| {
            Some(Flat {
                row,
                section: n(section)? as i64,
                x: [n(dist_a)?, n(dist_b)?],
                a: [n(top_a)?, n(bot_a)?],
                b: [n(top_b)?, n(bot_b)?],
            })
        })();
        match read {
            Some(f) => flats.push(f),
            None => unread += 1,
        }
    }
    if flats.is_empty() {
        return Err(format!("'{}' has no panel with its distances and heights", ds.name));
    }
    // Each section's length and heights; one after another across the drawing.
    let mut spans: BTreeMap<i64, [f64; 4]> = BTreeMap::new();
    for f in &flats {
        let e = spans.entry(f.section).or_insert([f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY]);
        for x in f.x {
            (e[0], e[1]) = (e[0].min(x), e[1].max(x));
        }
        for z in f.a.iter().chain(&f.b) {
            (e[2], e[3]) = (e[2].min(*z), e[3].max(*z));
        }
    }
    let longest = spans.values().map(|e| e[1] - e[0]).fold(0.0, f64::max);
    let tallest = spans.values().map(|e| e[3] - e[2]).fold(0.0, f64::max);
    if !(longest > 0.0 && tallest > 0.0) {
        return Err(format!("the panels of '{}' have no length or no height to draw", ds.name));
    }
    // Worked out: the longest section about three times as wide as it is tall.
    let ve = if asked > 0.0 { asked } else { round_up((longest / tallest / 3.0).max(1.0)).min(1_000.0) };
    let mut shift: BTreeMap<i64, f64> = BTreeMap::new();
    let mut next = 0.0;
    for (id, e) in &spans {
        shift.insert(*id, next - e[0]);
        next += e[1] - e[0] + longest * 0.15;
    }

    let name = out_name(p, format!("{}_Drawing", ds.name));
    let layer = |suffix: &str, gt: GeometryType, fields: &[(&str, FieldType)]| {
        let mut d = Dataset::new(format!("{name}{suffix}"), gt, fields.iter().map(|(n, t)| Field::new(*n, *t)).collect());
        (d.held_in, d.crs) = (Crs::Engineering, Some(Crs::Engineering));
        d
    };
    let mut units = layer(
        "",
        GeometryType::Polygon,
        &[
            ("SECTION", FieldType::Integer),
            ("UNIT", FieldType::Text),
            ("STATUS", FieldType::Text),
            ("WELL_A", FieldType::Text),
            ("WELL_B", FieldType::Text),
        ],
    );
    let mut wells = layer(
        "_Wells",
        GeometryType::Polyline,
        &[
            ("SECTION", FieldType::Integer),
            ("WELL", FieldType::Text),
            ("DIST_M", FieldType::Double),
            ("TOP_ELEV", FieldType::Double),
            ("BOT_ELEV", FieldType::Double),
        ],
    );
    let mut grid =
        layer("_Grid", GeometryType::Polyline, &[("KIND", FieldType::Text), ("VALUE", FieldType::Double), ("LABEL", FieldType::Text)]);
    // A well by its section and how far along it is (millimetres): its ID, highest and lowest.
    let mut sticks: BTreeMap<(i64, i64), (String, f64, f64)> = BTreeMap::new();
    for (i, f) in flats.iter().enumerate() {
        if i % 256 == 0 {
            crate::control::check()?;
        }
        let dx = shift.get(&f.section).copied().unwrap_or(0.0);
        let at = |x: f64, z: f64| Coord::new(x + dx, z * ve);
        let mut ring = vec![at(f.x[0], f.a[0]), at(f.x[1], f.b[0]), at(f.x[1], f.b[1]), at(f.x[0], f.a[1])];
        ring.dedup();
        if ring.first() == ring.last() {
            ring.pop();
        }
        for (x, z, w) in [(f.x[0], f.a, well_a), (f.x[1], f.b, well_b)] {
            let stick = sticks
                .entry((f.section, (x * 1_000.0).round() as i64))
                .or_insert_with(|| (ds.value(f.row, w).to_string(), f64::NEG_INFINITY, f64::INFINITY));
            (stick.1, stick.2) = (stick.1.max(z[0]), stick.2.min(z[1]));
        }
        // A panel with no thickness at either well has nothing to draw.
        if ring.len() < 3 {
            continue;
        }
        if let Some(first) = ring.first().copied() {
            ring.push(first);
        }
        let v = |c: usize| ds.value(f.row, c).to_value();
        units.push_next(Some(Geometry::Polygon(vec![vec![ring]])), vec![Value::Int(f.section), v(unit), v(status), v(well_a), v(well_b)]);
    }
    for ((id, x), (well, top, bottom)) in sticks {
        let x = x as f64 / 1_000.0;
        let dx = shift.get(&id).copied().unwrap_or(0.0);
        // Up from its foot to a little over the ground, where a line's label is written: at its end.
        let over = top + tallest * 0.04;
        wells.push_next(
            Some(Geometry::Line(vec![vec![Coord::new(x + dx, bottom * ve), Coord::new(x + dx, over * ve)]])),
            vec![Value::Int(id), Value::Text(well), Value::Float(x), Value::Float(top), Value::Float(bottom)],
        );
    }
    let (z_step, x_step) = (round_up(tallest / GRID_LINES), round_up(longest / GRID_LINES));
    for (id, [x0, x1, z0, z1]) in &spans {
        let dx = shift.get(id).copied().unwrap_or(0.0);
        let (first, last) = ((z0 / z_step).floor() as i64, (z1 / z_step).ceil() as i64);
        for k in first..=last {
            let z = k as f64 * z_step;
            grid.push_next(
                Some(Geometry::Line(vec![vec![Coord::new(x0 + dx, z * ve), Coord::new(x1 + dx, z * ve)]])),
                vec![Value::Text("height".into()), Value::Float(z), Value::Text(format!("{z} m"))],
            );
        }
        let foot = first as f64 * z_step * ve;
        for k in 0..=((x1 - x0) / x_step).floor() as i64 {
            let x = k as f64 * x_step;
            let label = if x_step >= 1_000.0 { format!("{} km", x / 1_000.0) } else { format!("{x} m") };
            grid.push_next(
                Some(Geometry::Line(vec![vec![Coord::new(x0 + x + dx, foot), Coord::new(x0 + x + dx, foot - tallest * 0.02 * ve)]])),
                vec![Value::Text("distance".into()), Value::Float(x), Value::Text(label)],
            );
        }
    }
    let messages = vec![
        format!(
            "Section Drawing: {} panel(s) of {} section(s), distance across and height up, in metres",
            units.features.len(),
            spans.len()
        ),
        format!("Heights are drawn {ve} times as tall as distances: read true heights off the grid's labels, not off the coordinates"),
    ];
    let losses = if unread > 0 {
        vec![loss(LossCode::DroppedFeature, format!("{unread} panel(s) of '{}' lack a distance or a height: left out", ds.name))]
    } else {
        Vec::new()
    };
    Ok(ToolResult {
        findings: None,
        output: Output::Layers(vec![OutputLayer::Vector(units), OutputLayer::Vector(grid), OutputLayer::Vector(wells)]),
        messages,
        losses,
    })
}

/// Groundwater Flow: arrows down the slope of a water level surface, with the slope (the hydraulic
/// gradient), and from a conductivity and a porosity the water's speed by Darcy's law.
pub(super) fn flow(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let name = s(p, "input");
    let r = inp.raster(name).ok_or("choose a raster of water levels")?.raster;
    r.require_coordinates()?;
    let given = |k: &str| match num(p, k) {
        None => Ok(None),
        Some(v) if v > 0.0 => Ok(Some(v)),
        Some(_) => Err(format!("{k} is a number above 0")),
    };
    let (spacing, conductivity, porosity) = (given("spacing")?, given("conductivity")?, given("porosity")?);
    if porosity.is_some_and(|n| n > 1.0) {
        return Err("porosity is a share of the ground, above 0 and at most 1 (0.2 for 20 %)".into());
    }
    let (w, h) = (f64::from(r.width), f64::from(r.height));
    let to = r.transformer();
    let place = |col: f64, row: f64| to.to_lonlat(r.transform.to_world(col, row)).filter(|c| c.is_finite());
    let middle = place(w / 2.0, h / 2.0).ok_or_else(|| format!("'{name}' can't be placed on the map"))?;
    // The ground a cell spans at the raster's middle.
    let span = |c: Option<Coord>| c.map(|c| rustgis_geom::wgs84_distance_m(middle, c)).filter(|d| d.is_finite() && *d > 0.0);
    let (Some(cw), Some(ch)) = (span(place(w / 2.0 + 1.0, h / 2.0)), span(place(w / 2.0, h / 2.0 + 1.0))) else {
        return Err(format!("the cells of '{name}' have no size on the ground"));
    };
    let spacing = spacing.unwrap_or_else(|| round_up((w * cw).max(h * ch) / 25.0)).max(cw.max(ch));
    let (step_col, step_row) = (spacing / cw, spacing / ch);
    let (cols, rows) = ((w / step_col).floor().max(1.0), (h / step_row).floor().max(1.0));
    if cols * rows > MAX_ARROWS {
        return Err(format!(
            "a spacing of {spacing} m makes {:.0} arrows, more than the {MAX_ARROWS} drawn: give a larger spacing",
            cols * rows
        ));
    }
    let mut fields =
        vec![Field::new("HEAD_M", FieldType::Double), Field::new("GRADIENT", FieldType::Double), Field::new("AZIMUTH", FieldType::Double)];
    if conductivity.is_some() {
        fields.push(Field::new("FLUX_M_DAY", FieldType::Double));
        if porosity.is_some() {
            fields.push(Field::new("SPEED_M_DAY", FieldType::Double));
        }
    }
    let mut out = Dataset::new(out_name(p, format!("{name}_Flow")), GeometryType::Polyline, fields);
    // The slope is taken over a stretch of the surface, not cell to cell.
    let reach = (spacing / 4.0).max(cw.max(ch));
    let walk = |c: Coord, azimuth: f64, d: f64| rustgis_geom::wgs84_direct(c, azimuth, d).0;
    let (mut flat, mut empty) = (0usize, 0usize);
    let (mut least, mut most) = (f64::INFINITY, 0.0f64);
    crate::control::begin(rows as usize);
    for j in 0..rows as usize {
        crate::control::check()?;
        crate::control::reached(j);
        for i in 0..cols as usize {
            let at = place((i as f64 + 0.5) * w / cols, (j as f64 + 0.5) * h / rows);
            let level = |az: f64| at.and_then(|c| r.bilinear(0, walk(c, az, reach)));
            let (Some(c), Some(head), Some(n), Some(e), Some(so), Some(we)) =
                (at, at.and_then(|c| r.bilinear(0, c)), level(0.0), level(90.0), level(180.0), level(270.0))
            else {
                empty += 1;
                continue;
            };
            let (gx, gy) = ((e - we) / (2.0 * reach), (n - so) / (2.0 * reach));
            let gradient = gx.hypot(gy);
            if !(gradient.is_finite() && gradient > 1e-12) {
                flat += 1;
                continue;
            }
            (least, most) = (least.min(gradient), most.max(gradient));
            let azimuth = (-gx).atan2(-gy).to_degrees().rem_euclid(360.0);
            let (tail, tip) = (walk(c, azimuth + 180.0, spacing * 0.36), walk(c, azimuth, spacing * 0.36));
            let barb = |turn: f64| walk(tip, azimuth + turn, spacing * 0.2);
            let mut attrs = vec![Value::Float(head), Value::Float(gradient), Value::Float(azimuth)];
            if let Some(k) = conductivity {
                attrs.push(Value::Float(k * gradient));
                if let Some(n) = porosity {
                    attrs.push(Value::Float(k * gradient / n));
                }
            }
            out.push_next(Some(Geometry::Line(vec![vec![tail, tip], vec![barb(152.0), tip, barb(-152.0)]])), attrs);
        }
    }
    crate::control::finish();
    if out.features.is_empty() {
        return Err(format!("'{name}' has no slope to follow: it is flat, or has no values where arrows would stand"));
    }
    let mut messages = vec![format!(
        "Groundwater Flow: {} arrow(s) every {spacing} m down the slope of '{name}', the gradient {least:.2e} to {most:.2e} (metres a metre)",
        out.features.len()
    )];
    messages.push("The arrows take the ground as the same in every direction: water runs straight down the slope of its level".into());
    if porosity.is_some() && conductivity.is_none() {
        messages.push("The porosity isn't used: a speed needs the hydraulic conductivity too".into());
    }
    if flat + empty > 0 {
        messages.push(format!("No arrow at {empty} place(s) with no water level round them and {flat} where it is flat"));
    }
    Ok(ToolResult { findings: None, output: Output::Layer(out), messages, losses: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgis_data::raster::{ColorHint, GeoTransform, Raster};
    use serde_json::json;

    struct Inp {
        layers: HashMap<String, Dataset>,
        raster: Option<Raster>,
    }

    impl Inputs for Inp {
        fn dataset(&self, layer: &str) -> Option<&Dataset> {
            self.layers.get(layer)
        }
        fn selection(&self, _: &str) -> &[usize] {
            &[]
        }
        fn raster(&self, layer: &str) -> Option<crate::RasterInput<'_>> {
            let r = self.raster.as_ref().filter(|_| layer == "level")?;
            Some(crate::RasterInput { raster: r, path: None, embedded: None, header_only: false })
        }
    }

    type Log<'a> = &'a [(&'a str, f64, f64, &'a str)];

    /// Three wells about 1.08 km apart on 13.75°N, 2, 3 and 4 m above sea level, `log`, and a line.
    fn ground(log: Log) -> Inp {
        let mut wells = Dataset::new(
            "wells",
            GeometryType::Point,
            vec![Field::new("id", FieldType::Text), Field::new("elev", FieldType::Double), Field::new("swl", FieldType::Double)],
        );
        for (i, id) in ["W1", "W2", "W3"].into_iter().enumerate() {
            let at = Coord::new(100.5 + 0.01 * i as f64, 13.75);
            wells.push(Some(Geometry::Point(at)), vec![Value::Text(id.into()), Value::Float(2.0 + i as f64), Value::Float(12.0)]);
        }
        let mut logs = Dataset::new(
            "logs",
            GeometryType::None,
            vec![
                Field::new("id", FieldType::Text),
                Field::new("a", FieldType::Double),
                Field::new("b", FieldType::Double),
                Field::new("rock", FieldType::Text),
            ],
        );
        for (id, a, b, unit) in log {
            logs.push(None, vec![Value::Text((*id).into()), Value::Float(*a), Value::Float(*b), Value::Text((*unit).into())]);
        }
        let mut line = Dataset::new("line", GeometryType::Polyline, Vec::new());
        // Drawn from the east, so the section starts at the third well.
        line.push(Some(Geometry::Line(vec![vec![Coord::new(100.53, 13.751), Coord::new(100.49, 13.751)]])), Vec::new());
        Inp { layers: HashMap::from([("wells".into(), wells), ("logs".into(), logs), ("line".into(), line)]), raster: None }
    }

    const FULL: Log<'static> = &[
        ("W1", 0.0, 10.0, "clay"),
        ("W1", 10.0, 30.0, "sand"),
        ("W1", 30.0, 40.0, "clay"),
        ("W2", 0.0, 12.0, "clay"),
        ("W2", 12.0, 20.0, "gravel"),
        ("W2", 20.0, 45.0, "clay"),
        ("W3", 0.0, 15.0, "clay"),
        ("W3", 15.0, 25.0, "gravel"),
    ];

    fn params(more: Json) -> Json {
        let mut p = json!({"wells": "wells", "wells_id": "id", "wells_top": "elev", "logs": "logs", "logs_id": "ID",
            "logs_from": "a", "logs_to": "b", "logs_unit": "rock"});
        if let (Some(p), Some(more)) = (p.as_object_mut(), more.as_object()) {
            p.extend(more.clone());
        }
        p
    }

    fn layer(r: &ToolResult) -> &Dataset {
        let Output::Layer(ds) = &r.output else { panic!("a layer") };
        ds
    }

    fn n(ds: &Dataset, row: usize, field: &str) -> f64 {
        ds.value(row, ds.field_index(field).unwrap()).as_f64().unwrap()
    }

    fn t(ds: &Dataset, row: usize, field: &str) -> String {
        ds.value(row, ds.field_index(field).unwrap()).to_string()
    }

    #[test]
    fn each_logged_interval_becomes_a_bore_line() {
        let r = crate::run("boreLines", &ground(FULL), &params(json!({"wells_water": "swl"}))).unwrap();
        assert!(r.losses.is_empty(), "{:?}", r.losses);
        let ds = layer(&r);
        assert_eq!(ds.features.len(), 8);
        assert_eq!((t(ds, 4, "WELL"), t(ds, 4, "UNIT")), ("W2".to_string(), "gravel".to_string()));
        assert_eq!((n(ds, 4, "TOP_ELEV"), n(ds, 4, "BOT_ELEV"), n(ds, 4, "THICK_M")), (-9.0, -17.0, 8.0));
        assert_eq!((n(ds, 4, "HEAD_ELEV"), n(ds, 4, "WATER_M")), (3.0, 12.0));
    }

    #[test]
    fn what_a_log_loses_is_said_and_counted() {
        let bad: Log = &[
            ("W1", 0.0, 10.0, "clay"),
            ("W1", 8.0, 20.0, "sand"),
            ("W1", 30.0, 25.0, "sand"),
            ("W9", 0.0, 5.0, "clay"),
            ("W2", 0.0, 5.0, "clay"),
        ];
        let r = crate::run("boreLines", &ground(bad), &params(json!({}))).unwrap();
        let said: Vec<(LossCode, &str)> = r.losses.iter().map(|l| (l.code, l.text.as_str())).collect();
        assert_eq!(said.len(), 4, "{said:?}");
        assert!(said.iter().any(|(c, m)| *c == LossCode::DroppedFeature && m.contains("1 row(s) of 'logs' have no ID")), "{said:?}");
        assert!(said.iter().any(|(_, m)| m.contains("(the first: W9)")), "{said:?}");
        assert!(said.iter().any(|(c, _)| *c == LossCode::DroppedOverlap), "{said:?}");
        assert!(said.iter().any(|(_, m)| m.starts_with("1 well(s) have no logged interval")), "W3: {said:?}");
        // The overlapping interval starts where the one above it ends.
        assert_eq!((n(layer(&r), 1, "FROM_M"), n(layer(&r), 1, "TO_M")), (10.0, 20.0));
        let e = crate::run("boreLines", &ground(&[("X", 0.0, 1.0, "clay")]), &params(json!({}))).err().unwrap();
        assert!(e.contains("same IDs"), "{e}");
    }

    #[test]
    fn whole_number_ids_match_however_they_are_held() {
        assert_eq!(key(Value::Int(7).view()), key(Value::Float(7.0).view()));
        assert_eq!(key(Value::Text(" 7 ".into()).view()).as_deref(), Some("7"));
        assert_eq!(key(Value::Text("007".into()).view()).as_deref(), Some("007"));
        assert_eq!(key(Value::Null.view()), None);
    }

    /// The panels between two wells meet: each starts where the one above it ends, at both wells.
    fn no_gaps(panels: &[Panel]) {
        for w in panels.windows(2) {
            assert!((w[0].a.1 - w[1].a.0).abs() < 1e-9 && (w[0].b.1 - w[1].b.0).abs() < 1e-9, "{w:?}");
        }
    }

    fn column(units: &[(&str, f64)]) -> Vec<Stretch> {
        let mut top = 0.0;
        units
            .iter()
            .map(|(u, thick)| {
                let s = Stretch { top, bottom: top - thick, unit: Some((*u).to_string()) };
                top -= thick;
                s
            })
            .collect()
    }

    #[test]
    fn units_are_joined_in_order_and_the_rest_pinch_out() {
        let a = column(&[("clay", 10.0), ("sand", 20.0), ("clay", 10.0)]);
        let b = column(&[("clay", 12.0), ("gravel", 8.0), ("clay", 25.0)]);
        let p = correlate(&a, &b);
        let read: Vec<(&str, &str)> = p.iter().map(|p| (p.unit.as_str(), p.status)).collect();
        assert_eq!(read, [("clay", CORRELATED), ("sand", PINCHES_OUT), ("gravel", PINCHES_OUT), ("clay", CORRELATED)]);
        // Sand thins to the gravel's top, gravel to the sand's bottom.
        assert_eq!((p[1].a, p[1].b), ((-10.0, -30.0), (-12.0, -12.0)));
        assert_eq!((p[2].a, p[2].b), ((-30.0, -30.0), (-12.0, -20.0)));
        no_gaps(&p);
        // Joined from the other well it is the same units, joined the same.
        let back = correlate(&b, &a);
        no_gaps(&back);
        assert_eq!(back.iter().filter(|p| p.status == CORRELATED).count(), 2);
    }

    #[test]
    fn below_the_last_shared_unit_a_panel_is_inferred() {
        let deep = column(&[("clay", 10.0), ("sand", 20.0), ("shale", 30.0)]);
        let shallow = column(&[("clay", 10.0), ("sand", 5.0)]);
        let p = correlate(&deep, &shallow);
        assert_eq!(p.iter().map(|p| p.status).collect::<Vec<_>>(), [CORRELATED, CORRELATED, INFERRED]);
        assert_eq!(p[2].b, (-15.0, -15.0));
        no_gaps(&p);
        // Wells that share nothing are all inferred.
        assert!(correlate(&column(&[("a", 1.0)]), &column(&[("b", 1.0)])).iter().all(|p| p.status == INFERRED));
    }

    #[test]
    fn a_gap_in_a_log_is_not_drawn_as_rock() {
        let b = Bore {
            id: "W".into(),
            at: Coord::new(0.0, 0.0),
            top: 5.0,
            water: None,
            log: vec![
                Interval { from: 0.0, to: 2.0, unit: "clay".into() },
                Interval { from: 2.0, to: 4.0, unit: "clay".into() },
                Interval { from: 6.0, to: 9.0, unit: "sand".into() },
            ],
        };
        let s = stretches(&b);
        assert_eq!(s.len(), 3, "the two clays are one: {s:?}");
        assert_eq!((s[1].top, s[1].bottom, s[1].unit.as_deref()), (1.0, -1.0, None));
        assert!(correlate(&s, &s).iter().all(|p| !p.unit.is_empty()));
        assert_eq!(correlate(&s, &s).len(), 2);
    }

    #[test]
    fn a_section_runs_along_its_line_and_is_drawn_flat() {
        let mut inp = ground(FULL);
        let r = crate::run("geologicSection", &inp, &params(json!({"line": "line", "distance": 500}))).unwrap();
        assert!(r.losses.is_empty(), "{:?}", r.losses);
        let ds = layer(&r).clone();
        // The line runs west: the first pair is W3 and W2, and distances run on.
        assert_eq!((t(&ds, 0, "WELL_A"), t(&ds, 0, "WELL_B")), ("W3".to_string(), "W2".to_string()));
        let apart = rustgis_geom::wgs84_distance_m(Coord::new(100.5, 13.75), Coord::new(100.51, 13.75));
        let last = ds.features.len() - 1;
        assert!((n(&ds, last, "DIST_B") - 2.0 * apart).abs() < 0.01);
        assert_eq!(n(&ds, 0, "TOP_A"), 4.0);
        let fine = |status: &str| (0..ds.features.len()).filter(|r| t(&ds, *r, "STATUS") == status).count();
        assert_eq!((fine(CORRELATED), fine(PINCHES_OUT), fine(INFERRED)), (4, 2, 1));
        // Too narrow a reach finds no wells.
        let e = crate::run("geologicSection", &inp, &params(json!({"line": "line", "distance": 50}))).err().unwrap();
        assert!(e.contains("two wells"), "{e}");

        inp.layers.insert("panels".into(), ds.clone());
        let r = crate::run("sectionDrawing", &inp, &json!({"input": "panels", "exaggeration": 10})).unwrap();
        assert!(r.losses.is_empty());
        let Output::Layers(layers) = &r.output else { panic!("layers") };
        let ds: Vec<&Dataset> = layers.iter().map(|l| if let OutputLayer::Vector(d) = l { d } else { panic!("vector") }).collect();
        assert!(ds.iter().all(|d| d.coord_crs() == Crs::Engineering));
        assert_eq!((ds[0].features.len(), ds[2].features.len()), (7, 3), "panels and wells");
        // Its area is the ground's between the wells, its heights drawn ten times as tall.
        let area: f64 = (0..ds[0].features.len())
            .map(|i| {
                let Some(Geometry::Polygon(p)) = ds[0].features.geometry(i) else { panic!("polygon") };
                p[0][0].windows(2).map(|w| w[0].x * w[1].y - w[1].x * w[0].y).sum::<f64>().abs() / 2.0
            })
            .sum();
        let ground = apart * ((25.0 + 45.0) / 2.0 + (45.0 + 40.0) / 2.0) * 10.0;
        assert!((area - ground).abs() < ground * 1e-3, "{area} {ground}");
        // The third well stands at the start, its foot at 21 m below sea level.
        assert_eq!((t(ds[2], 0, "WELL"), n(ds[2], 0, "BOT_ELEV")), ("W3".to_string(), -21.0));
        let e = crate::run("sectionDrawing", &inp, &json!({"input": "line"})).err().unwrap();
        assert!(e.contains("Geologic Section"), "{e}");
    }

    /// Water levels falling to the east by `per` metres a cell of 0.001°.
    fn level(per: f32) -> Inp {
        let cells = (0..40 * 40).map(|i| 50.0 - per * (i % 40) as f32).collect();
        let transform = GeoTransform { origin_x: 100.5, origin_y: 13.8, pixel_width: 0.001, pixel_height: -0.001 };
        let r = Raster::new("level", 40, 40, vec![cells], transform, Crs::LonLat, None, ColorHint::Gray, "Float32").unwrap();
        Inp { layers: HashMap::new(), raster: Some(r) }
    }

    #[test]
    fn water_flows_down_the_slope_of_its_level() {
        let p = json!({"input": "level", "spacing": 500, "conductivity": 20, "porosity": 0.25});
        let r = crate::run("groundwaterFlow", &level(0.1), &p).unwrap();
        let ds = layer(&r);
        assert!(ds.features.len() > 50);
        let cell = rustgis_geom::wgs84_distance_m(Coord::new(100.52, 13.78), Coord::new(100.521, 13.78));
        for i in 0..ds.features.len() {
            assert!((n(ds, i, "AZIMUTH") - 90.0).abs() < 0.5, "{}", n(ds, i, "AZIMUTH"));
            assert!((n(ds, i, "GRADIENT") - 0.1 / cell).abs() < 1e-5, "{}", n(ds, i, "GRADIENT"));
            assert!((n(ds, i, "SPEED_M_DAY") - 80.0 * n(ds, i, "GRADIENT")).abs() < 1e-9);
            let Some(Geometry::Line(l)) = ds.features.geometry(i) else { panic!("a line") };
            assert!(l[0][1].x > l[0][0].x, "its tip is to the east");
        }
        let e = crate::run("groundwaterFlow", &level(0.0), &json!({"input": "level"})).err().unwrap();
        assert!(e.contains("no slope"), "{e}");
        let e = crate::run("groundwaterFlow", &level(0.1), &json!({"input": "level", "spacing": 0.001})).unwrap();
        assert!(!layer(&e).features.is_empty(), "no closer than the cells");
        let e = crate::run("groundwaterFlow", &level(0.1), &json!({"input": "level", "porosity": 20})).err().unwrap();
        assert!(e.contains("share"), "{e}");
    }
}
