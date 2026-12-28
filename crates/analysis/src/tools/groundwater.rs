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

/// How a panel of a section was drawn, as its STATUS says. Joined, with its top and base seen at both
/// wells.
const CORRELATED: &str = "correlated";
/// Joined, but a log ends in it, or has a gap next to it, so its base or top there is only where
/// the log stops or starts.
const PARTLY_LOGGED: &str = "partly logged";
/// Logged at one well and not found at the other, between units the two share.
const PINCHES_OUT: &str = "pinches out";
/// Logged at one well where the other has other units, and nothing below ties the two together.
const NOT_CORRELATED: &str = "not correlated";
/// Logged at one well where the other has no log: it ends above, or has a gap.
const NO_DATA: &str = "no data";

/// How sure a panel's top or base is, as TOP_LINE and BASE_LINE say, and how Section Drawing draws
/// it: the usual signs of a geologic section, which the FGDC standard for geologic maps
/// (FGDC-STD-013-2006, section 4) also uses. Logged at both wells: a solid line.
const CERTAIN: &str = "certain";
/// Not logged at one of the wells: short dashes.
const INFERRED: &str = "inferred";
/// Whether it goes on at all isn't known: short dashes that end at a question mark.
const QUESTIONABLE: &str = "questionable";

/// One interval of a well's log, depths in metres below the wellhead.
#[derive(Clone, Debug, PartialEq)]
struct Interval {
    from: f64,
    to: f64,
    unit: String,
    /// What the unit is joined within (its aquifer, say): empty where the log gives none.
    group: String,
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
    /// Whether the logs gave the groups their units are joined within.
    grouped: bool,
    /// The intervals with no group, where the others have one.
    ungrouped: usize,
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
    let group = optional_field(logs, p, "logs_group")?;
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
            let group = group.and_then(|f| key(logs.value(row, f))).unwrap_or_default();
            (a >= 0.0 && b > a).then_some(Interval { from: a, to: b, unit: name, group })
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
    let ungrouped = if group.is_some() { bores.iter().flat_map(|b| &b.log).filter(|i| i.group.is_empty()).count() } else { 0 };
    Ok(Bores { bores, levelled: top.is_some(), grouped: group.is_some(), ungrouped, losses })
}

/// What a run says of heights when the wells gave none.
fn heights_note(levelled: bool) -> Option<String> {
    (!levelled)
        .then(|| "No wellhead height was given, so every wellhead is at 0 m and heights are depths below the ground, negative".to_string())
}

/// Bore Lines: a point at its well for each logged interval, with its depths, heights, thickness
/// and unit, for the 3D scene to stand up.
pub(super) fn bore_lines(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let Bores { bores, levelled, losses, .. } = read_bores(inp, p)?;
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

/// A stretch of a well for matching: heights above sea level, its unit and what that is joined
/// within (`None` where the log has a gap).
#[derive(Clone, Debug, PartialEq)]
struct Stretch {
    top: f64,
    bottom: f64,
    unit: Option<String>,
    group: Option<String>,
    /// Whether the log ends, or breaks off, at its bottom, so its true base isn't known.
    open: bool,
    /// Whether the log has a gap right above it, so its true top isn't known.
    capped: bool,
}

/// A well's log as stretches that meet from the head to the bottom: neighbours of one unit and
/// group are one, and a gap in the log is a stretch with no unit, in a group only when the
/// intervals above and below it are both of that group.
fn stretches(b: &Bore) -> Vec<Stretch> {
    let mut out: Vec<Stretch> = Vec::new();
    let mut end = 0.0;
    for i in &b.log {
        if i.from - end > 1e-9 {
            if let Some(l) = out.last_mut() {
                l.open = true;
            }
            let group = out.last().and_then(|l| l.group.clone()).filter(|g| *g == i.group);
            out.push(Stretch { top: b.top - end, bottom: b.top - i.from, unit: None, group, open: false, capped: false });
        }
        end = i.to;
        let capped = out.last().is_some_and(|l| l.unit.is_none());
        match out.last_mut() {
            Some(l) if l.unit.as_deref() == Some(i.unit.as_str()) && l.group.as_deref() == Some(i.group.as_str()) => {
                l.bottom = b.top - i.to;
            }
            _ => out.push(Stretch {
                top: b.top - i.from,
                bottom: b.top - i.to,
                unit: Some(i.unit.clone()),
                group: Some(i.group.clone()),
                open: false,
                capped,
            }),
        }
    }
    if let Some(l) = out.last_mut() {
        l.open = true;
    }
    out
}

/// Which part of the ground between two wells a panel takes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Reach {
    /// All of it.
    Across,
    /// From the first well to midway.
    FromA,
    /// From midway to the second well.
    FromB,
}

/// A panel between two wells: a unit's top and bottom at each end, an end being a well or midway.
#[derive(Debug, PartialEq)]
struct Panel {
    unit: String,
    group: String,
    a: (f64, f64),
    b: (f64, f64),
    reach: Reach,
    status: &'static str,
    /// How sure its top and its base are.
    lines: (&'static str, &'static str),
}

/// How a stretch of one well, or one of each, runs between the two: which they are, and its top
/// and bottom at each end.
struct Join {
    i: Option<usize>,
    j: Option<usize>,
    a: (f64, f64),
    b: (f64, f64),
    reach: Reach,
    status: &'static str,
    /// How sure its top and its base are.
    lines: (&'static str, &'static str),
}

/// The stretches of two wells to join, or some of them, with the heights they start at and, where
/// the ground below is joined too, the heights they end at.
struct Span<'a> {
    a: &'a [Stretch],
    b: &'a [Stretch],
    top: (f64, f64),
    base: (f64, f64),
    /// Whether each log goes on below, so that what it doesn't show above `base` isn't there.
    through: (bool, bool),
}

/// The stretches found in both wells, in the same order, matched so that as much of the logs'
/// thickness as can be is (a longest common subsequence, weighted by thickness). A gap matches
/// nothing.
fn matches(a: &[Stretch], b: &[Stretch]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let score = |x: &Stretch, y: &Stretch| {
        // A match is worth something of itself, so one of two thin beds isn't passed over.
        (x.unit.is_some() && x.unit == y.unit).then(|| 1.0 + (x.top - x.bottom).min(y.top - y.bottom))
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
    let mut out = Vec::new();
    while let (Some(x), Some(y)) = (a.get(i), b.get(j)) {
        let left = best[at(i, j)];
        if score(x, y).is_some_and(|s| s + best[at(i + 1, j + 1)] >= left - 1e-9) {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if best[at(i + 1, j)] >= left - 1e-9 {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Where a height between `from`'s two lies between `to`'s two.
fn carried(z: f64, from: (f64, f64), to: (f64, f64)) -> f64 {
    let thick = from.0 - from.1;
    if thick > 0.0 { to.0 + (to.1 - to.0) * ((from.0 - z) / thick).clamp(0.0, 1.0) } else { to.0 }
}

/// Joins two wells' stretches from the top down, going no further than the logs do. A stretch
/// found in both runs across. One found in a single well between two that are joined thins to
/// nothing at the other, at the depth between them, unless the other's log has a gap there. There,
/// and below the last match, where one log has ended or the two no longer agree, a stretch is
/// drawn from its own well to midway only, and what lies beyond is left open. No two joins overlap.
fn joins(span: &Span) -> Vec<Join> {
    let Span { a, b, top, base, through } = *span;
    let mut out = Vec::new();
    let (mut i, mut j, mut z) = (0, 0, top);
    let found = matches(a, b);
    for next in found.iter().map(|m| Some(*m)).chain([None]) {
        let (ie, je) = next.unwrap_or((a.len(), b.len()));
        let (ra, rb) = (a.get(i..ie).unwrap_or_default(), b.get(j..je).unwrap_or_default());
        let below = match next.and_then(|(i, j)| Some((a.get(i)?.top, b.get(j)?.top))) {
            Some(z) => Some(z),
            // One log ended here. What only the other shows is known to be missing from a log that
            // goes on, and only then.
            None if through == (true, true) || (through.0 && ra.is_empty()) || (through.1 && rb.is_empty()) => Some(base),
            None => None,
        };
        unmatched(&mut out, (i, ra), (j, rb), z, below);
        let Some((x, y)) = next.and_then(|(i, j)| Some((a.get(i)?, b.get(j)?))) else { break };
        let line = |unseen: bool| if unseen { INFERRED } else { CERTAIN };
        let lines = (line(x.capped || y.capped), line(x.open || y.open));
        let status = if lines == (CERTAIN, CERTAIN) { CORRELATED } else { PARTLY_LOGGED };
        out.push(Join { i: Some(ie), j: Some(je), a: (x.top, x.bottom), b: (y.top, y.bottom), reach: Reach::Across, status, lines });
        (i, j, z) = (ie + 1, je + 1, (x.bottom, y.bottom));
    }
    out
}

/// Joins the stretches of a run in which the two wells share nothing, from the heights `z` down to
/// `below` (`None`: nothing under them is joined). Each run comes with its first stretch's index.
fn unmatched(out: &mut Vec<Join>, (i, a): (usize, &[Stretch]), (j, b): (usize, &[Stretch]), z: (f64, f64), below: Option<(f64, f64)>) {
    let gap = |v: &[Stretch]| v.iter().any(|s| s.unit.is_none());
    let rock = |v: &[Stretch]| v.iter().any(|s| s.unit.is_some());
    let mid = |z: (f64, f64)| (z.0 + z.1) / 2.0;
    // At the other end: between these heights, or as far down as it is at its own well.
    let (ends_a, ends_b, status) = match below {
        Some(d) if (gap(a) && rock(b)) || (gap(b) && rock(a)) => ((mid(z), mid(d)), (mid(z), mid(d)), Some(NO_DATA)),
        Some(d) => {
            for (k, s) in a.iter().enumerate() {
                out.push(Join {
                    i: Some(i + k),
                    j: None,
                    a: (s.top, s.bottom),
                    b: (z.1, z.1),
                    reach: Reach::Across,
                    status: PINCHES_OUT,
                    lines: (INFERRED, INFERRED),
                });
            }
            for (k, s) in b.iter().enumerate() {
                out.push(Join {
                    i: None,
                    j: Some(j + k),
                    a: (d.0, d.0),
                    b: (s.top, s.bottom),
                    reach: Reach::Across,
                    status: PINCHES_OUT,
                    lines: (INFERRED, INFERRED),
                });
            }
            return;
        }
        None => {
            let foot = |v: &[Stretch], z: f64| v.last().map_or(z, |s| s.bottom);
            let fall = |z: f64, bottom: f64, m: f64| (m, m - (z - bottom));
            (fall(z.0, foot(a, z.0), mid(z)), fall(z.1, foot(b, z.1), mid(z)), None)
        }
    };
    let own = |v: &[Stretch], z: f64, d: Option<f64>| (z, d.unwrap_or_else(|| v.last().map_or(z, |s| s.bottom)));
    let (own_a, own_b) = (own(a, z.0, below.map(|d| d.0)), own(b, z.1, below.map(|d| d.1)));
    // Below the last match the other log says something only where it goes on, without a gap.
    let says = |s: &Stretch, other: &[Stretch]| {
        status.unwrap_or(match other.last() {
            Some(l) if !gap(other) && s.top > l.bottom + 1e-9 => NOT_CORRELATED,
            _ => NO_DATA,
        })
    };
    for (k, s) in a.iter().enumerate() {
        let far = (carried(s.top, own_a, ends_a), carried(s.bottom, own_a, ends_a));
        out.push(Join {
            i: Some(i + k),
            j: None,
            a: (s.top, s.bottom),
            b: far,
            reach: Reach::FromA,
            status: says(s, b),
            lines: (QUESTIONABLE, QUESTIONABLE),
        });
    }
    for (k, s) in b.iter().enumerate() {
        let far = (carried(s.top, own_b, ends_b), carried(s.bottom, own_b, ends_b));
        out.push(Join {
            i: None,
            j: Some(j + k),
            a: far,
            b: (s.top, s.bottom),
            reach: Reach::FromB,
            status: says(s, a),
            lines: (QUESTIONABLE, QUESTIONABLE),
        });
    }
}

/// The stretches of one group next to each other as one stretch, whose unit is the group, with
/// which stretches they are.
fn groups(log: &[Stretch]) -> (Vec<Stretch>, Vec<&[Stretch]>) {
    log.chunk_by(|x, y| x.group == y.group)
        .filter_map(|run| {
            let (first, last) = (run.first()?, run.last()?);
            Some((
                Stretch {
                    top: first.top,
                    bottom: last.bottom,
                    unit: first.group.clone(),
                    group: None,
                    open: last.open,
                    capped: first.capped,
                },
                run,
            ))
        })
        .unzip()
}

/// Joins two wells' logs into panels, a unit only to the same unit of the same group: the groups
/// are joined first, then the units inside each. Logs with no groups are one group throughout.
fn correlate(a: &[Stretch], b: &[Stretch]) -> Vec<Panel> {
    let ((ga, runs_a), (gb, runs_b)) = (groups(a), groups(b));
    let top = |s: &[Stretch]| s.first().map_or(0.0, |x| x.top);
    let mut out = Vec::new();
    let mut push = |s: Option<&Stretch>, a, b, reach, status, lines| {
        if let Some(s) = s
            && let Some(unit) = s.unit.clone()
        {
            out.push(Panel { unit, group: s.group.clone().unwrap_or_default(), a, b, reach, status, lines });
        }
    };
    for g in joins(&Span { a: &ga, b: &gb, top: (top(a), top(b)), base: (0.0, 0.0), through: (false, false) }) {
        let ra = g.i.and_then(|i| runs_a.get(i)).copied().unwrap_or_default();
        let rb = g.j.and_then(|j| runs_b.get(j)).copied().unwrap_or_default();
        if g.i.is_some() && g.j.is_some() {
            let through = |i: Option<usize>, v: &[Stretch]| i.and_then(|i| v.get(i)).is_some_and(|s| !s.open);
            let through = (through(g.i, &ga), through(g.j, &gb));
            for v in joins(&Span { a: ra, b: rb, top: (g.a.0, g.b.0), base: (g.a.1, g.b.1), through }) {
                push(v.i.and_then(|i| ra.get(i)).or_else(|| v.j.and_then(|j| rb.get(j))), v.a, v.b, v.reach, v.status, v.lines);
            }
        } else {
            for s in ra {
                push(Some(s), (s.top, s.bottom), (carried(s.top, g.a, g.b), carried(s.bottom, g.a, g.b)), g.reach, g.status, g.lines);
            }
            for s in rb {
                push(Some(s), (carried(s.top, g.b, g.a), carried(s.bottom, g.b, g.a)), (s.top, s.bottom), g.reach, g.status, g.lines);
            }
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
const PANEL_FIELDS: [(&str, FieldType); 15] = [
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
    ("TOP_LINE", FieldType::Text),
    ("BASE_LINE", FieldType::Text),
];

/// The field that holds a panel's group, on a section joined within groups.
const GROUP_FIELD: &str = "GROUP";

/// Geologic Section: the wells near each section line, in order along it, and between each two of
/// them a panel for each unit.
pub(super) fn section(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let Bores { bores, levelled, grouped, ungrouped, mut losses } = read_bores(inp, p)?;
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
        PANEL_FIELDS.iter().copied().chain(grouped.then_some((GROUP_FIELD, FieldType::Text))).map(|(n, t)| Field::new(n, t)).collect(),
    );
    let picked = rows(inp, p, "line", lines);
    let logs: Vec<Vec<Stretch>> = bores.iter().map(stretches).collect();
    let (mut drawn, mut half, mut unseen, mut short, mut together) = (0i64, 0usize, 0usize, 0usize, 0usize);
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
                let mid = Coord::new((a.at.x + b.at.x) / 2.0, (a.at.y + b.at.y) / 2.0);
                for panel in correlate(la, lb) {
                    half += usize::from(panel.reach != Reach::Across);
                    unseen += usize::from(panel.status == PARTLY_LOGGED);
                    // An end midway has no well and no thickness seen.
                    let (from, to) = (panel.reach != Reach::FromB, panel.reach != Reach::FromA);
                    let well = |b: &Bore, seen: bool| if seen { Value::Text(b.id.clone()) } else { Value::Null };
                    let thick = |z: (f64, f64), seen: bool| if seen { Value::Float(z.0 - z.1) } else { Value::Null };
                    let mut attrs = vec![
                        Value::Int(drawn),
                        Value::Text(panel.unit),
                        Value::Text(panel.status.into()),
                        well(a, from),
                        well(b, to),
                        Value::Float(if from { run } else { run + len / 2.0 }),
                        Value::Float(if to { run + len } else { run + len / 2.0 }),
                        Value::Float(panel.a.0),
                        Value::Float(panel.a.1),
                        Value::Float(panel.b.0),
                        Value::Float(panel.b.1),
                        thick(panel.a, from),
                        thick(panel.b, to),
                        Value::Text(panel.lines.0.into()),
                        Value::Text(panel.lines.1.into()),
                    ];
                    if grouped {
                        attrs.push(if panel.group.is_empty() { Value::Null } else { Value::Text(panel.group) });
                    }
                    let ends = vec![if from { a.at } else { mid }, if to { b.at } else { mid }];
                    out.push_next(Some(Geometry::Line(vec![ends])), attrs);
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
    if half > 0 {
        messages.push(format!(
            "{half} panel(s) stop midway (STATUS '{NO_DATA}' or '{NOT_CORRELATED}'): the next well's log ends above them, has a gap there or shows other units, so the logs don't say how far they go"
        ));
    }
    if unseen > 0 {
        messages.push(format!(
            "{unseen} panel(s) have STATUS '{PARTLY_LOGGED}': a log ends in the unit or has a gap next to it, so its base or top is drawn where the log stops or starts, not where the unit does"
        ));
    }
    if grouped {
        messages.push(format!(
            "Units are joined only within the same '{}', which GROUP holds: one found under two of them is not joined across",
            s(p, "logs_group").trim()
        ));
    }
    if ungrouped > 0 {
        messages.push(format!(
            "{ungrouped} logged interval(s) have nothing in '{}': they are joined only to each other",
            s(p, "logs_group").trim()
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

/// A line as dashes of about `dash`, half as far apart, one at each of its ends. They are drawn
/// in the line itself, so they show however the layer is styled and wherever it is exported.
fn dashes(from: Coord, to: Coord, dash: f64) -> Vec<Vec<Coord>> {
    let len = (to.x - from.x).hypot(to.y - from.y);
    // n dashes and the n - 1 gaps between them.
    let n = ((len / dash + 0.5) / 1.5).round().clamp(1.0, 1_000.0);
    let step = 1.5 / (1.5 * n - 0.5);
    let at = |t: f64| Coord::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
    (0..n as usize).map(|k| vec![at(k as f64 * step), at((k as f64 * step + step / 1.5).min(1.0))]).collect()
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
    let [section, unit, status, well_a, well_b, dist_a, dist_b, top_a, bot_a, top_b, bot_b, _, _, top_line, base_line] = cols;
    let group = ds.field_index(GROUP_FIELD);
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
    let mut fields = vec![
        ("SECTION", FieldType::Integer),
        ("UNIT", FieldType::Text),
        ("STATUS", FieldType::Text),
        ("WELL_A", FieldType::Text),
        ("WELL_B", FieldType::Text),
    ];
    fields.extend(group.map(|_| (GROUP_FIELD, FieldType::Text)));
    let mut units = layer("", GeometryType::Polygon, &fields);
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
    // The panels' tops and bases, by their section and ends (millimetres), each with how sure it is:
    // two panels share the line between them, and what the surer one says of it holds.
    let mut contacts: BTreeMap<(i64, [i64; 4]), (u8, bool)> = BTreeMap::new();
    let mm = |v: f64| (v * 1_000.0).round() as i64;
    for (i, f) in flats.iter().enumerate() {
        if i % 256 == 0 {
            crate::control::check()?;
        }
        for (z, line) in [((f.a[0], f.b[0]), top_line), ((f.a[1], f.b[1]), base_line)] {
            let sure = match ds.value(f.row, line).as_str() {
                Some(CERTAIN) => 0,
                Some(QUESTIONABLE) => 2,
                _ => 1,
            };
            let from_b = key(ds.value(f.row, well_a)).is_none();
            let e = contacts.entry((f.section, [mm(f.x[0]), mm(z.0), mm(f.x[1]), mm(z.1)])).or_insert((sure, from_b));
            e.0 = e.0.min(sure);
        }
        let dx = shift.get(&f.section).copied().unwrap_or(0.0);
        let at = |x: f64, z: f64| Coord::new(x + dx, z * ve);
        let mut ring = vec![at(f.x[0], f.a[0]), at(f.x[1], f.b[0]), at(f.x[1], f.b[1]), at(f.x[0], f.a[1])];
        ring.dedup();
        if ring.first() == ring.last() {
            ring.pop();
        }
        for (x, z, w) in [(f.x[0], f.a, well_a), (f.x[1], f.b, well_b)] {
            // An end midway has no well.
            let Some(id) = key(ds.value(f.row, w)) else { continue };
            let stick = sticks.entry((f.section, (x * 1_000.0).round() as i64)).or_insert_with(|| (id, f64::NEG_INFINITY, f64::INFINITY));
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
        let mut attrs = vec![Value::Int(f.section), v(unit), v(status), v(well_a), v(well_b)];
        attrs.extend(group.map(v));
        units.push_next(Some(Geometry::Polygon(vec![vec![ring]])), attrs);
    }
    let mut lines = layer(
        "_Contacts",
        GeometryType::Polyline,
        &[("SECTION", FieldType::Integer), ("KIND", FieldType::Text), ("LABEL", FieldType::Text)],
    );
    for (&(id, [x0, z0, x1, z1]), &(sure, from_b)) in &contacts {
        // Half a line that is there from well to well.
        let whole = if from_b { [2 * x0 - x1, 2 * z0 - z1, x1, z1] } else { [x0, z0, 2 * x1 - x0, 2 * z1 - z0] };
        // The middle was rounded, so the far end can be out by two millimetres.
        let near = |k: &[i64; 4]| k.iter().zip(&whole).all(|(p, q)| (p - q).abs() <= 2);
        let (low, high) = (whole.map(|v| v - 2), whole.map(|v| v + 2));
        let drawn = sure == 2 && contacts.range((id, low)..=(id, high)).any(|((_, k), v)| v.0 < 2 && near(k));
        let dx = shift.get(&id).copied().unwrap_or(0.0);
        let at = |x: i64, z: i64| Coord::new(x as f64 / 1_000.0 + dx, z as f64 / 1_000.0 * ve);
        // Away from the well it starts at.
        let (from, to) = if from_b { (at(x1, z1), at(x0, z0)) } else { (at(x0, z0), at(x1, z1)) };
        let kind = [CERTAIN, INFERRED, QUESTIONABLE][usize::from(sure.min(2))];
        if !drawn {
            let parts = if sure == 0 { vec![vec![from, to]] } else { dashes(from, to, longest * 0.005) };
            lines.push_next(Some(Geometry::Line(parts)), vec![Value::Int(id), Value::Text(kind.into()), Value::Null]);
        }
        if sure == 2 {
            // A dash past its end, for the question mark to be written at.
            let out = Coord::new(to.x + longest * if from_b { -0.008 } else { 0.008 }, to.y);
            lines.push_next(
                Some(Geometry::Line(vec![vec![to, out]])),
                vec![Value::Int(id), Value::Text(kind.into()), Value::Text("?".into())],
            );
        }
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
        output: Output::Layers(vec![
            OutputLayer::Vector(units),
            OutputLayer::Vector(grid),
            OutputLayer::Vector(lines),
            OutputLayer::Vector(wells),
        ]),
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
                let s = Stretch {
                    top,
                    bottom: top - thick,
                    unit: Some((*u).to_string()),
                    group: Some(String::new()),
                    open: false,
                    capped: false,
                };
                top -= thick;
                s
            })
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .enumerate()
            .map(|(k, s)| Stretch { open: k == 0, ..s })
            .rev()
            .collect()
    }

    #[test]
    fn units_are_joined_in_order_and_the_rest_pinch_out() {
        let a = column(&[("clay", 10.0), ("sand", 20.0), ("clay", 10.0)]);
        let b = column(&[("clay", 12.0), ("gravel", 8.0), ("clay", 25.0)]);
        let p = correlate(&a, &b);
        let read: Vec<(&str, &str)> = p.iter().map(|p| (p.unit.as_str(), p.status)).collect();
        assert_eq!(read, [("clay", CORRELATED), ("sand", PINCHES_OUT), ("gravel", PINCHES_OUT), ("clay", PARTLY_LOGGED)]);
        // Sand thins to the gravel's top, gravel to the sand's bottom.
        assert_eq!((p[1].a, p[1].b), ((-10.0, -30.0), (-12.0, -12.0)));
        assert_eq!((p[2].a, p[2].b), ((-30.0, -30.0), (-12.0, -20.0)));
        no_gaps(&p);
        // Joined from the other well it is the same units, joined the same.
        let back = correlate(&b, &a);
        no_gaps(&back);
        assert_eq!(back.iter().filter(|p| p.unit == "clay" && p.reach == Reach::Across).count(), 2);
    }

    #[test]
    fn a_unit_below_the_end_of_the_other_log_is_not_joined_to_it() {
        let deep = column(&[("clay", 10.0), ("sand", 20.0), ("shale", 30.0)]);
        let shallow = column(&[("clay", 10.0), ("sand", 5.0)]);
        let p = correlate(&deep, &shallow);
        assert_eq!(p.iter().map(|p| p.status).collect::<Vec<_>>(), [CORRELATED, PARTLY_LOGGED, NO_DATA]);
        // The shale goes on from its own well to midway, as thick as it is there, under the sand.
        assert_eq!((p[2].reach, p[2].a, p[2].b), (Reach::FromA, (-30.0, -60.0), (-22.5, -52.5)));
        // From the other side it is the same.
        let back = correlate(&shallow, &deep);
        assert_eq!((back[2].reach, back[2].b, back[2].a), (Reach::FromB, p[2].a, p[2].b));
    }

    #[test]
    fn units_that_disagree_where_both_wells_were_logged_are_not_joined() {
        let a = column(&[("clay", 10.0), ("sand", 20.0), ("shale", 40.0)]);
        let b = column(&[("clay", 10.0), ("gravel", 15.0)]);
        let p = correlate(&a, &b);
        let read: Vec<(&str, Reach, &str)> = p.iter().map(|p| (p.unit.as_str(), p.reach, p.status)).collect();
        // The sand starts where the other well was still logged and shows gravel; the shale doesn't.
        assert_eq!(
            read,
            [
                ("clay", Reach::Across, CORRELATED),
                ("sand", Reach::FromA, NOT_CORRELATED),
                ("shale", Reach::FromA, NO_DATA),
                ("gravel", Reach::FromB, NOT_CORRELATED)
            ]
        );
        assert!(correlate(&column(&[("a", 1.0)]), &column(&[("b", 1.0)])).iter().all(|p| p.status == NOT_CORRELATED));
    }

    #[test]
    fn a_unit_across_from_a_gap_is_not_said_to_pinch_out() {
        let full = column(&[("clay", 10.0), ("sand", 10.0), ("silt", 10.0), ("clay", 10.0)]);
        let mut broken = column(&[("clay", 10.0), ("none", 20.0), ("clay", 10.0)]);
        (broken[0].open, broken[1].unit, broken[2].capped) = (true, None, true);
        let p = correlate(&full, &broken);
        let read: Vec<(&str, Reach, &str)> = p.iter().map(|p| (p.unit.as_str(), p.reach, p.status)).collect();
        assert_eq!(
            read,
            [
                ("clay", Reach::Across, PARTLY_LOGGED),
                ("sand", Reach::FromA, NO_DATA),
                ("silt", Reach::FromA, NO_DATA),
                ("clay", Reach::Across, PARTLY_LOGGED)
            ]
        );
        assert_eq!((p[1].b, p[2].b), ((-10.0, -20.0), (-20.0, -30.0)));
        assert_eq!((p[0].lines, p[1].lines), ((CERTAIN, INFERRED), (QUESTIONABLE, QUESTIONABLE)));
        // The last clay's top is under the gap at one well, and its base under both logs.
        assert_eq!(p[3].lines, (INFERRED, INFERRED));
    }

    #[test]
    fn a_gap_in_a_log_is_not_drawn_as_rock() {
        let b = Bore {
            id: "W".into(),
            at: Coord::new(0.0, 0.0),
            top: 5.0,
            water: None,
            log: vec![
                Interval { from: 0.0, to: 2.0, unit: "clay".into(), group: String::new() },
                Interval { from: 2.0, to: 4.0, unit: "clay".into(), group: String::new() },
                Interval { from: 6.0, to: 9.0, unit: "sand".into(), group: String::new() },
            ],
        };
        let s = stretches(&b);
        assert_eq!(s.len(), 3, "the two clays are one: {s:?}");
        assert_eq!((s[1].top, s[1].bottom, s[1].unit.as_deref()), (1.0, -1.0, None));
        assert!(correlate(&s, &s).iter().all(|p| !p.unit.is_empty()));
        assert_eq!(correlate(&s, &s).len(), 2);
    }

    /// A column whose units are each in a group.
    fn grouped(units: &[(&str, &str, f64)]) -> Vec<Stretch> {
        let mut out = column(&units.iter().map(|(_, u, thick)| (*u, *thick)).collect::<Vec<_>>());
        for (s, (g, ..)) in out.iter_mut().zip(units) {
            s.group = Some((*g).to_string());
        }
        out
    }

    #[test]
    fn a_unit_is_joined_only_within_its_group() {
        // The shallow well ends in the upper aquifer's gravel; the deep one has gravel in both.
        let shallow = [("upper", "sand", 10.0), ("upper", "gravel", 20.0)];
        let deep = [("upper", "sand", 10.0), ("upper", "gravel", 5.0), ("aquitard", "clay", 5.0), ("lower", "gravel", 20.0)];
        let plain = |v: &[(&str, &str, f64)]| column(&v.iter().map(|(_, u, t)| (*u, *t)).collect::<Vec<_>>());
        // By name alone the thicker gravel, the wrong one, is the better match.
        let p = correlate(&plain(&shallow), &plain(&deep));
        assert!(p.iter().any(|p| p.reach == Reach::Across && p.unit == "gravel" && p.b == (-20.0, -40.0)), "{p:?}");
        let p = correlate(&grouped(&shallow), &grouped(&deep));
        let read: Vec<(&str, &str, &str)> = p.iter().map(|p| (p.group.as_str(), p.unit.as_str(), p.status)).collect();
        assert_eq!(
            read,
            [
                ("upper", "sand", CORRELATED),
                ("upper", "gravel", PARTLY_LOGGED),
                ("aquitard", "clay", NO_DATA),
                ("lower", "gravel", NO_DATA)
            ]
        );
        assert_eq!(p[1].b, (-10.0, -15.0));
    }

    #[test]
    fn a_unit_the_deeper_well_went_through_without_finding_pinches_out() {
        // The shallow well ends in the aquifer's gravel; the deep one leaves the aquifer without any.
        let shallow = grouped(&[("aquifer", "sand", 10.0), ("aquifer", "gravel", 10.0)]);
        let deep = grouped(&[("aquifer", "sand", 12.0), ("aquitard", "clay", 9.0)]);
        for (p, near) in [(correlate(&deep, &shallow), Reach::FromA), (correlate(&shallow, &deep), Reach::FromB)] {
            let read: Vec<(&str, Reach, &str)> = p.iter().map(|p| (p.unit.as_str(), p.reach, p.status)).collect();
            assert_eq!(read, [("sand", Reach::Across, CORRELATED), ("gravel", Reach::Across, PINCHES_OUT), ("clay", near, NO_DATA)]);
        }
    }

    #[test]
    fn dashes_fill_a_line_from_end_to_end() {
        let d = dashes(Coord::new(0.0, 0.0), Coord::new(100.0, 0.0), 10.0);
        assert_eq!((d.len(), d[0][0].x), (7, 0.0));
        assert!((d[6][1].x - 100.0).abs() < 1e-9 && (d[1][0].x - d[0][1].x - d[0][1].x / 2.0).abs() < 1e-9);
        assert_eq!(dashes(Coord::new(0.0, 0.0), Coord::new(1.0, 0.0), 10.0).len(), 1);
    }

    #[test]
    fn units_joined_within_groups_fill_just_what_the_groups_fill() {
        let a = grouped(&[("A", "clay", 4.0), ("A", "silt", 6.0), ("B", "sand", 9.0), ("C", "clay", 5.0), ("D", "sand", 7.0)]);
        let b = grouped(&[("A", "clay", 8.0), ("B", "gravel", 3.0), ("B", "silt", 2.0), ("D", "gravel", 5.0), ("D", "sand", 6.0)]);
        let p = correlate(&a, &b);
        no_gaps(&p);
        // B's beds share no rock, so they pinch out, but none leaves B: D is joined below it.
        assert!(p.iter().filter(|p| p.group == "B").all(|p| p.status == PINCHES_OUT), "{p:?}");
        for g in joins(&Span { a: &groups(&a).0, b: &groups(&b).0, top: (0.0, 0.0), base: (0.0, 0.0), through: (false, false) }) {
            let name = g.i.map_or("", |i| ["A", "B", "C", "D"][i]);
            let of: Vec<&Panel> = p.iter().filter(|p| p.group == name).collect();
            let (first, last) = (of[0], of[of.len() - 1]);
            assert_eq!(((first.a.0, last.a.1), (first.b.0, last.b.1)), (g.a, g.b), "{name}");
        }
    }

    #[test]
    fn a_section_keeps_the_groups_its_units_were_joined_within() {
        let mut inp = ground(FULL);
        let logs = inp.layers.get_mut("logs").unwrap();
        let mut with =
            Dataset::new("logs", GeometryType::None, logs.fields.iter().cloned().chain([Field::new("aq", FieldType::Text)]).collect());
        for r in 0..logs.features.len() {
            let mut row: Vec<Value> = (0..4).map(|f| logs.value(r, f).to_value()).collect();
            row.push(if r == 7 { Value::Null } else { Value::Text(if n(logs, r, "a") < 1.0 { "top" } else { "below" }.into()) });
            with.push(None, row);
        }
        *logs = with;
        let r = crate::run("geologicSection", &inp, &params(json!({"line": "line", "logs_group": "AQ"}))).unwrap();
        assert!(r.messages.iter().any(|m| m.starts_with("1 logged interval(s) have nothing in 'AQ'")), "{:?}", r.messages);
        let ds = layer(&r).clone();
        let groups: HashSet<String> = (0..ds.features.len()).filter_map(|r| key(ds.value(r, ds.field_index("GROUP").unwrap()))).collect();
        assert_eq!(groups, HashSet::from(["top".to_string(), "below".to_string()]));
        inp.layers.insert("panels".into(), ds);
        let r = crate::run("sectionDrawing", &inp, &json!({"input": "panels"})).unwrap();
        let Output::Layers(layers) = &r.output else { panic!("layers") };
        let OutputLayer::Vector(units) = &layers[0] else { panic!("vector") };
        assert_eq!(t(units, 0, "GROUP"), "top");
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
        assert_eq!((fine(CORRELATED), fine(PARTLY_LOGGED), fine(PINCHES_OUT), fine(NO_DATA)), (2, 2, 2, 1));
        // The second well's lower clay is under the third's foot: it has no well at its other end.
        let half = (0..ds.features.len()).find(|r| t(&ds, *r, "STATUS") == NO_DATA).unwrap();
        assert_eq!((key(ds.value(half, ds.field_index("WELL_A").unwrap())), t(&ds, half, "WELL_B")), (None, "W2".to_string()));
        assert!((n(&ds, half, "DIST_A") - apart / 2.0).abs() < 0.01);
        // Too narrow a reach finds no wells.
        let e = crate::run("geologicSection", &inp, &params(json!({"line": "line", "distance": 50}))).err().unwrap();
        assert!(e.contains("two wells"), "{e}");

        inp.layers.insert("panels".into(), ds.clone());
        let r = crate::run("sectionDrawing", &inp, &json!({"input": "panels", "exaggeration": 10})).unwrap();
        assert!(r.losses.is_empty());
        let Output::Layers(layers) = &r.output else { panic!("layers") };
        let ds: Vec<&Dataset> = layers.iter().map(|l| if let OutputLayer::Vector(d) = l { d } else { panic!("vector") }).collect();
        assert!(ds.iter().all(|d| d.coord_crs() == Crs::Engineering));
        assert_eq!((ds[0].features.len(), ds[3].features.len()), (7, 3), "panels and wells");
        // Its area is the ground's between the wells, its heights drawn ten times as tall.
        let area: f64 = (0..ds[0].features.len())
            .map(|i| {
                let Some(Geometry::Polygon(p)) = ds[0].features.geometry(i) else { panic!("polygon") };
                p[0][0].windows(2).map(|w| w[0].x * w[1].y - w[1].x * w[0].y).sum::<f64>().abs() / 2.0
            })
            .sum();
        let ground = apart * ((25.0 + 45.0) / 2.0 + (45.0 + 40.0) / 2.0) * 10.0;
        assert!((area - ground).abs() < ground * 1e-3, "{area} {ground}");
        let count = |k: &str, label: Option<&str>| {
            let f = |r: &usize| t(ds[2], *r, "KIND") == k && key(ds[2].value(*r, 2)).as_deref() == label;
            (0..ds[2].features.len()).filter(f).count()
        };
        // Its top and base are marked where they end; its top is half the gravel's base, drawn once.
        assert_eq!((count(QUESTIONABLE, Some("?")), count(QUESTIONABLE, None)), (2, 1));
        // The ground, the clay's base and what lies on the pinched-out units, and between them.
        assert_eq!((count(CERTAIN, None), count(INFERRED, None)), (5, 3));
        // The third well stands at the start, its foot at 21 m below sea level.
        assert_eq!((t(ds[3], 0, "WELL"), n(ds[3], 0, "BOT_ELEV")), ("W3".to_string(), -21.0));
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
