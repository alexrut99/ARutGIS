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
use std::collections::{BTreeMap, BTreeSet};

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
/// A body of its own inside another unit, that closes midway to the next well.
const LENS: &str = "lens";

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
    /// Whether the logs mark it as a lens.
    lens: bool,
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

/// Whether what a log has in its lens field marks a lens: anything but a no.
fn is_marked(v: &str) -> bool {
    !["0", "no", "n", "false", "f", "ไม่", "ไม่ใช่"].contains(&v.to_lowercase().as_str())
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
    let lens = optional_field(logs, p, "logs_lens")?;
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
            let lens = lens.and_then(|f| key(logs.value(row, f))).is_some_and(|v| is_marked(&v));
            (a >= 0.0 && b > a).then_some(Interval { from: a, to: b, unit: name, group, lens })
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
    /// Whether the log marks it as a lens.
    lens: bool,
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
            out.push(Stretch { top: b.top - end, bottom: b.top - i.from, unit: None, group, open: false, capped: false, lens: false });
        }
        end = i.to;
        let capped = out.last().is_some_and(|l| l.unit.is_none());
        match out.last_mut() {
            Some(l) if l.unit.as_deref() == Some(i.unit.as_str()) && l.group.as_deref() == Some(i.group.as_str()) && l.lens == i.lens => {
                l.bottom = b.top - i.to;
            }
            _ => out.push(Stretch {
                top: b.top - i.from,
                bottom: b.top - i.to,
                unit: Some(i.unit.clone()),
                group: Some(i.group.clone()),
                open: false,
                capped,
                lens: i.lens,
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
#[derive(Clone, Debug, PartialEq)]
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
    /// The heights the beds' own are measured from to tell how far apart two of them lie.
    level: (f64, f64),
    /// Whether each log goes on below, so that what it doesn't show above `base` isn't there.
    through: (bool, bool),
}

/// The stretches found in both wells, in the same order, matched so that as much of the logs'
/// thickness as can be is (a longest common subsequence, weighted by thickness). Where a well has a
/// unit more than once, as sand and clay take turns, which of them is meant isn't told by its name:
/// the further apart in height two lie, measured from `level`, the less their match counts. A gap
/// matches nothing.
fn matches(a: &[Stretch], b: &[Stretch], level: (f64, f64)) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let again = |s: &[Stretch]| {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        s.iter().filter_map(|x| x.unit.as_deref()).for_each(|u| *seen.entry(u).or_default() += 1);
        seen.into_iter().filter(|(_, n)| *n > 1).map(|(u, _)| u.to_string()).collect::<HashSet<_>>()
    };
    let repeated: HashSet<String> = again(a).union(&again(b)).cloned().collect();
    let spans = |s: &[Stretch]| s.first().zip(s.last()).map_or(0.0, |(x, y)| x.top - y.bottom);
    // A tenth of the shorter log apart, a match counts half.
    let near = (spans(a).min(spans(b)) / 10.0).max(1.0);
    let score = |x: &Stretch, y: &Stretch| {
        let unit = x.unit.as_ref().filter(|u| Some(*u) == y.unit.as_ref())?;
        // A match is worth something of itself, so one of two thin beds isn't passed over.
        let thick = 1.0 + (x.top - x.bottom).min(y.top - y.bottom);
        if !repeated.contains(unit) {
            return Some(thick);
        }
        let apart = |x: f64, y: f64| ((x - level.0) - (y - level.1)).abs();
        // Its top or its base, whichever agrees better: beds thicken, and logs end in them.
        let off = apart(x.top, y.top).min(apart(x.bottom, y.bottom)) / near;
        Some(thick / (1.0 + off * off))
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
    let Span { a, b, top, base, level, through } = *span;
    let mut out = Vec::new();
    let (mut i, mut j, mut z) = (0, 0, top);
    let found = matches(a, b, level);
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
                    lens: false,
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
    for g in joins(&Span { a: &ga, b: &gb, top: (top(a), top(b)), base: (0.0, 0.0), level: (0.0, 0.0), through: (false, false) }) {
        let ra = g.i.and_then(|i| runs_a.get(i)).copied().unwrap_or_default();
        let rb = g.j.and_then(|j| runs_b.get(j)).copied().unwrap_or_default();
        if g.i.is_some() && g.j.is_some() {
            let through = |i: Option<usize>, v: &[Stretch]| i.and_then(|i| v.get(i)).is_some_and(|s| !s.open);
            let through = (through(g.i, &ga), through(g.j, &gb));
            // Inside an aquifer beds follow its top as it dips; without one, height alone tells.
            let within = ra.first().and_then(|s| s.group.as_deref()).is_some_and(|g| !g.is_empty());
            let level = if within { (g.a.0, g.b.0) } else { (0.0, 0.0) };
            for v in joins(&Span { a: ra, b: rb, top: (g.a.0, g.b.0), base: (g.a.1, g.b.1), level, through }) {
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

/// Whether a stretch can be drawn as a lens: it lies between two units, with no gap and no end of
/// the log next to it, and neither of them is a lens too.
fn can_be_lens(log: &[Stretch], lenses: &BTreeSet<usize>, k: usize) -> bool {
    let rock = |k: Option<usize>| k.filter(|k| !lenses.contains(k)).and_then(|k| log.get(k)).is_some_and(|s| s.unit.is_some());
    log.get(k).is_some_and(|s| s.unit.is_some() && !s.open && !s.capped) && rock(k.checked_sub(1)) && rock(k.checked_add(1))
}

/// The lenses a log marks, and how many of its marks are where no lens can be drawn.
fn marked(log: &[Stretch]) -> (BTreeSet<usize>, usize) {
    let (mut lenses, mut refused) = (BTreeSet::new(), 0);
    for (k, _) in log.iter().enumerate().filter(|(_, s)| s.lens) {
        if can_be_lens(log, &lenses, k) {
            lenses.insert(k);
        } else {
            refused += 1;
        }
    }
    (lenses, refused)
}

/// A log as it would be without its lenses: the unit above and below one is a single stretch, and
/// two different units meet at its middle.
fn without(log: &[Stretch], lenses: &BTreeSet<usize>) -> Vec<Stretch> {
    let mut out: Vec<Stretch> = Vec::with_capacity(log.len());
    let mut lens: Option<f64> = None;
    for (k, s) in log.iter().enumerate() {
        if lenses.contains(&k) {
            lens = Some((s.top + s.bottom) / 2.0);
            continue;
        }
        let mut s = s.clone();
        if let Some(middle) = lens.take()
            && let Some(l) = out.last_mut()
        {
            if l.unit == s.unit && l.group == s.group {
                (l.bottom, l.open) = (s.bottom, s.open);
                continue;
            }
            (l.bottom, s.top) = (middle, middle);
        }
        out.push(s);
    }
    out
}

/// Joins two wells' logs as [`correlate`] does, around their lenses: those marked, and each bed
/// thinner than `thin` that lies inside one unit and that only one of the two wells shows. A lens
/// closes midway to the other well, and the units next to it are joined as if it weren't there.
fn correlate_around_lenses(a: &[Stretch], b: &[Stretch], mut lenses: [BTreeSet<usize>; 2], thin: f64) -> Result<Vec<Panel>, String> {
    let logs = [a, b];
    let mut panels = correlate(&without(a, &lenses[0]), &without(b, &lenses[1]));
    // With a lens out of the way other beds may turn out to be joined, or not to be. The rounds
    // are few, as each takes every bed it can.
    for _ in 0..if thin > 0.0 { 8 } else { 0 } {
        crate::control::check()?;
        let mut more = false;
        for (end, (log, lenses)) in logs.iter().zip(&mut lenses).enumerate() {
            let mut beds: Vec<(f64, usize)> = Vec::new();
            for (k, w) in log.windows(3).enumerate() {
                let [above, s, below] = w else { continue };
                let inside = above.unit == below.unit && above.group == below.group;
                let alone =
                    |p: &Panel| p.status == PINCHES_OUT && [p.a, p.b].get(end).is_some_and(|z| *z == (s.top, s.bottom) && s.top > s.bottom);
                if inside && s.top - s.bottom < thin && !lenses.contains(&(k + 1)) && panels.iter().any(alone) {
                    beds.push((s.top - s.bottom, k + 1));
                }
            }
            // Of two next to each other, the thinner is in the thicker.
            beds.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            for (_, k) in beds {
                more |= can_be_lens(log, lenses, k) && lenses.insert(k);
            }
        }
        if !more {
            break;
        }
        panels = correlate(&without(a, &lenses[0]), &without(b, &lenses[1]));
    }
    if lenses.iter().all(BTreeSet::is_empty) {
        return Ok(panels);
    }
    let mut out = Vec::new();
    // Where each lens closes: told by the first unit it is cut from, so that all agree.
    let mut closed: [BTreeMap<usize, f64>; 2] = Default::default();
    for p in panels {
        let cuts = |end: usize, z: (f64, f64)| -> Vec<(usize, &Stretch)> {
            let Some((log, lenses)) = logs.get(end).zip(lenses.get(end)) else { return Vec::new() };
            lenses.iter().filter_map(|k| Some((*k, log.get(*k)?))).filter(|(_, s)| s.top > z.1 + 1e-9 && s.bottom < z.0 - 1e-9).collect()
        };
        let (cuts_a, cuts_b) = (cuts(0, p.a), cuts(1, p.b));
        if (p.reach == Reach::FromB || cuts_a.is_empty()) && (p.reach == Reach::FromA || cuts_b.is_empty()) {
            out.push(p);
            continue;
        }
        let mid = ((p.a.0 + p.b.0) / 2.0, (p.a.1 + p.b.1) / 2.0);
        let halves = [
            (0, Reach::FromA, p.a, if p.reach == Reach::Across { mid } else { p.b }, cuts_a),
            (1, Reach::FromB, p.b, if p.reach == Reach::Across { mid } else { p.a }, cuts_b),
        ];
        // Lenses of one unit at both wells, at about one height, close towards each other.
        let middles =
            [&halves[0].4, &halves[1].4].map(|c| c.iter().map(|(_, s)| (s.unit.clone(), (s.top + s.bottom) / 2.0)).collect::<Vec<_>>());
        let facing = |end: usize, s: &Stretch| {
            let middle = (s.top + s.bottom) / 2.0;
            let others = middles.get(1 - end).map(Vec::as_slice).unwrap_or_default();
            let other =
                others.iter().filter(|o| o.0 == s.unit).map(|o| o.1).min_by(|x, y| (x - middle).abs().total_cmp(&(y - middle).abs()))?;
            ((other - middle).abs() <= (mid.0 - mid.1) / 4.0).then_some((other + middle) / 2.0)
        };
        for (end, reach, well, far, cuts) in halves {
            if p.reach != Reach::Across && p.reach != reach {
                continue;
            }
            // From the top down, the unit between one lens and the next.
            let mut piece = |top: (f64, f64), base: (f64, f64), lines| {
                let (at_well, at_far) = ((top.0, base.0), (top.1, base.1));
                let (a, b) = if end == 0 { (at_well, at_far) } else { (at_far, at_well) };
                out.push(Panel { a, b, reach, lines, ..p.clone() });
            };
            let (mut top, mut line) = ((well.0, far.0), p.lines.0);
            for (k, s) in cuts {
                let at = closed.get_mut(end).map_or(far.0, |c| {
                    *c.entry(k).or_insert_with(|| {
                        let at = facing(end, s).unwrap_or_else(|| carried((s.top + s.bottom) / 2.0, well, far));
                        // Below the lens above it, and inside its unit.
                        at.min(top.1).max(far.1)
                    })
                });
                if top.0 > s.top + 1e-9 {
                    piece(top, (s.top, at), (line, INFERRED));
                }
                (top, line) = ((s.bottom, at), INFERRED);
            }
            if top.0 > well.1 + 1e-9 || well.0 - well.1 <= 1e-9 {
                piece(top, (well.1, far.1), (line, p.lines.1));
            }
        }
    }
    for (end, (log, closed)) in logs.iter().zip(&closed).enumerate() {
        for (k, at) in closed {
            let Some((s, unit)) = log.get(*k).and_then(|s| Some((s, s.unit.clone()?))) else { continue };
            let (well, far) = ((s.top, s.bottom), (*at, *at));
            let (a, b, reach) = if end == 0 { (well, far, Reach::FromA) } else { (far, well, Reach::FromB) };
            let group = s.group.clone().unwrap_or_default();
            out.push(Panel { unit, group, a, b, reach, status: LENS, lines: (INFERRED, INFERRED) });
        }
    }
    Ok(out)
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
    let thin = num(p, "lens_thickness").unwrap_or(0.0);
    if !(0.0..=10_000.0).contains(&thin) {
        return Err("lens_thickness is 0 (none) to 10000 metres".into());
    }
    let convert = lines.lonlat_conversion()?;
    let mut out = Dataset::new(
        out_name(p, "Geologic_Section".into()),
        GeometryType::Polyline,
        PANEL_FIELDS.iter().copied().chain(grouped.then_some((GROUP_FIELD, FieldType::Text))).map(|(n, t)| Field::new(n, t)).collect(),
    );
    let picked = rows(inp, p, "line", lines);
    let logs: Vec<Vec<Stretch>> = bores.iter().map(stretches).collect();
    let marks: Vec<(BTreeSet<usize>, usize)> = logs.iter().map(|l| marked(l)).collect();
    let mut lens = 0usize;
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
                let marks = [ia, ib].map(|i| marks.get(i).map(|m| m.0.clone()).unwrap_or_default());
                for panel in correlate_around_lenses(la, lb, marks, thin)? {
                    half += usize::from([NO_DATA, NOT_CORRELATED].contains(&panel.status));
                    lens += usize::from(panel.status == LENS);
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
    if lens > 0 {
        messages.push(format!(
            "{lens} panel(s) are lenses (STATUS '{LENS}'), closed midway to the next well: the logs don't say where a lens ends, so check them"
        ));
    }
    let refused: usize = used.iter().filter_map(|i| marks.get(*i)).map(|m| m.1).sum();
    if refused > 0 {
        messages.push(format!(
            "{refused} interval(s) marked as lenses are joined as other units are: a lens needs a unit above and below it in the log, neither of them a lens"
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

/// What a well's log says of one unit: its top and bottom, the same where the well passes it by,
/// and whether the log ends in it. `None`: the log doesn't say.
type Found = Option<(f64, f64, bool)>;

/// The units of the wells from the top one down, so that every log has them in this order.
fn succession(logs: &[Vec<Stretch>], ids: &[&str]) -> Result<Vec<String>, String> {
    let advice =
        "give a unit field that has each aquifer and confining bed once down a well, such as the aquifer's name rather than its rock";
    let mut above: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut depth: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for (log, id) in logs.iter().zip(ids) {
        let named: Vec<(&str, f64)> = log.iter().filter_map(|s| Some((s.unit.as_deref()?, s.top + s.bottom))).collect();
        let mut met: BTreeSet<&str> = BTreeSet::new();
        for (i, (u, z)) in named.iter().enumerate() {
            if !met.insert(u) {
                return Err(format!("well {id} meets '{u}' more than once: {advice}"));
            }
            let d = depth.entry(u).or_insert((0.0, 0.0));
            *d = (d.0 + z, d.1 + 1.0);
            let over = above.entry(u).or_default();
            if let Some((o, _)) = i.checked_sub(1).and_then(|i| named.get(i)) {
                over.insert(o);
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    while !above.is_empty() {
        crate::control::check()?;
        // Of those with nothing left above them, the highest.
        let high = |u: &str| depth.get(u).map_or(0.0, |d| d.0 / d.1);
        let next = above.iter().filter(|(_, over)| over.is_empty()).map(|(u, _)| *u).max_by(|a, b| high(a).total_cmp(&high(b)));
        let Some(next) = next else {
            let left: Vec<String> = above.keys().take(4).map(|u| format!("'{u}'")).collect();
            return Err(format!("the wells have {} in different orders: {advice}", left.join(", ")));
        };
        above.remove(next);
        for over in above.values_mut() {
            over.remove(next);
        }
        out.push(next.to_string());
    }
    Ok(out)
}

/// What one log says of each unit of the succession.
fn found(log: &[Stretch], units: &[String]) -> Vec<Found> {
    let mut out: Vec<Found> = vec![None; units.len()];
    let mut next = 0usize;
    let mut sure = true;
    let mut z = log.first().map_or(0.0, |s| s.top);
    for s in log {
        let Some(k) = s.unit.as_ref().and_then(|u| units.iter().position(|x| x == u)) else {
            // Anything may lie in a gap of the log.
            sure = false;
            continue;
        };
        if sure {
            for f in out.iter_mut().take(k).skip(next) {
                *f = Some((z, z, false));
            }
        }
        if let Some(f) = out.get_mut(k) {
            *f = Some((s.top, s.bottom, s.open));
        }
        (next, sure, z) = (k + 1, !s.open, s.bottom);
    }
    out
}

/// The tops and bottoms of the aquifers of wells' beds, by aquifer from the top one down and then by
/// well: `None` where a log doesn't say, the same twice where it passes one by.
pub(crate) fn surfaces(wells: &[crate::lithology::LithoWell]) -> Result<Vec<Vec<Option<(f64, f64)>>>, String> {
    let logs: Vec<Vec<Stretch>> = wells
        .iter()
        .map(|w| {
            let log = w.beds.iter().map(|b| Interval { from: b.from, to: b.to, unit: b.group.clone(), group: String::new(), lens: false });
            stretches(&Bore { id: w.id.clone(), at: w.place, top: w.top, water: None, log: log.collect() })
        })
        .collect();
    let units = succession(&logs, &wells.iter().map(|w| w.id.as_str()).collect::<Vec<_>>())?;
    let says: Vec<Vec<Found>> = logs.iter().map(|l| found(l, &units)).collect();
    Ok((0..units.len()).map(|k| says.iter().map(|s| s.get(k).copied().flatten().map(|f| (f.0, f.1))).collect()).collect())
}

/// Aquifer Block: the ground between the wells filled unit by unit, a prism for each unit in each
/// triangle of wells, with its thickness and volume.
pub(super) fn block(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let Bores { mut bores, levelled, mut losses, .. } = read_bores(inp, p)?;
    let reach = num(p, "distance").unwrap_or(0.0);
    if reach < 0.0 {
        return Err("distance is metres, 0 for no limit".into());
    }
    bores.retain(|b| !b.log.is_empty());
    let mut together = 0usize;
    let mut places: HashSet<(i64, i64)> = HashSet::new();
    bores.retain(|b| {
        // Two wells at one place make no triangle: about 0.1 m.
        let own = places.insert(((b.at.x * 1e6).round() as i64, (b.at.y * 1e6).round() as i64));
        together += usize::from(!own);
        own
    });
    if bores.len() < 3 {
        return Err("a block takes three wells with logs or more, at different places".into());
    }
    if bores.len() > crate::block::MAX_WELLS {
        return Err(format!("a block is made between {} wells at most: select some of them", crate::block::MAX_WELLS));
    }
    let logs: Vec<Vec<Stretch>> = bores.iter().map(stretches).collect();
    let units = succession(&logs, &bores.iter().map(|b| b.id.as_str()).collect::<Vec<_>>())?;
    let says: Vec<Vec<Found>> = logs.iter().map(|l| found(l, &units)).collect();
    let flat = crate::block::flatten(&bores.iter().map(|b| b.at).collect::<Vec<_>>());
    let triangles = crate::block::triangles(&flat)?;
    let texts = ["UNIT", "STATUS", "WELL_A", "WELL_B", "WELL_C"].map(|n| Field::new(n, FieldType::Text));
    let numbers = ["TOP_A", "TOP_B", "TOP_C", "BOT_A", "BOT_B", "BOT_C", "THICK_M", "AREA_M2", "VOLUME_M3"];
    let fields =
        std::iter::once(Field::new("ORDER", FieldType::Integer)).chain(texts).chain(numbers.map(|n| Field::new(n, FieldType::Double)));
    let mut out = Dataset::new(out_name(p, "Aquifer_Block".into()), GeometryType::Polygon, fields.collect());
    // Of each unit: square metres, cubic metres, whether a log ends in it, square metres not known.
    let mut sums = vec![(0.0f64, 0.0f64, false, 0.0f64); units.len()];
    let (mut wide, mut ground) = (0usize, 0.0f64);
    crate::control::begin(triangles.len());
    for (done, t) in triangles.iter().enumerate() {
        crate::control::check()?;
        crate::control::reached(done);
        let [Some(a), Some(b), Some(c)] = t.map(|i| bores.get(i).zip(flat.get(i)).zip(says.get(i))) else { continue };
        let corners = [a, b, c];
        let far = [(a, b), (b, c), (c, a)].iter().any(|(p, q)| rustgis_geom::wgs84_distance_m(p.0.0.at, q.0.0.at) > reach);
        if reach > 0.0 && far {
            wide += 1;
            continue;
        }
        let [p, q, r] = corners.map(|w| *w.0.1);
        let area = ((q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)).abs() / 2.0;
        ground += area;
        for (k, (unit, sum)) in units.iter().zip(&mut sums).enumerate() {
            let [Some(x), Some(y), Some(z)] = corners.map(|w| w.1.get(k).copied().flatten()) else {
                sum.3 += area;
                continue;
            };
            let thick = [x, y, z].iter().map(|f| f.0 - f.1).sum::<f64>() / 3.0;
            if thick <= 1e-9 {
                continue;
            }
            let open = x.2 || y.2 || z.2;
            let status = if open { crate::block::AT_LEAST } else { "logged" };
            *sum = (sum.0 + area, sum.1 + area * thick, sum.2 || open, sum.3);
            let mut row = vec![Value::Int(k as i64 + 1), Value::Text(unit.clone()), Value::Text(status.into())];
            row.extend(corners.map(|w| Value::Text(w.0.0.id.clone())));
            row.extend([x.0, y.0, z.0, x.1, y.1, z.1, thick, area, area * thick].map(Value::Float));
            let ring = vec![a.0.0.at, b.0.0.at, c.0.0.at, a.0.0.at];
            out.push_next(Some(Geometry::Polygon(vec![vec![ring]])), row);
        }
    }
    crate::control::finish();
    if out.features.is_empty() {
        return Err(if wide > 0 {
            format!("no three wells are within {reach} m of each other: give a larger distance")
        } else {
            "the wells make no triangle with a unit all three logs show: they may lie along one line".into()
        });
    }
    let mut messages = vec![format!(
        "Aquifer Block: {} unit(s) between {} wells over {:.1} km², straight from well to well and nothing beyond the outer ones",
        sums.iter().filter(|s| s.0 > 0.0).count(),
        bores.len(),
        ground / 1e6
    )];
    for (unit, (area, volume, open, unknown)) in units.iter().zip(&sums) {
        if *area <= 0.0 {
            messages.push(format!("{unit}: not known at three neighbouring wells, so not in the block"));
            continue;
        }
        let least = if *open { "at least " } else { "" };
        let rest = if *unknown > 0.0 { format!("; not known over {:.1} km²", unknown / 1e6) } else { String::new() };
        messages.push(format!(
            "{unit}: {least}{:.1} million m³ over {:.1} km², {:.1} m thick on average{rest}",
            volume / 1e6,
            area / 1e6,
            volume / area
        ));
    }
    messages.push("The volumes are of the ground, grains and water together: not of the water that can be drawn from it".into());
    if wide > 0 {
        messages.push(format!("{wide} triangle(s) of wells farther apart than {reach} m are left empty"));
    }
    messages.extend(heights_note(levelled));
    if together > 0 {
        losses.push(loss(LossCode::DroppedFeature, format!("{together} well(s) are at the place of another: left out")));
    }
    Ok(ToolResult { findings: None, output: Output::Layer(out), messages, losses })
}

/// A plain exaggeration no less than `v`, in steps fine enough for the drawing to fill its page.
fn round_exaggeration(v: f64) -> f64 {
    let ten = 10f64.powf(v.log10().floor());
    let steps = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 7.5, 10.0];
    steps.into_iter().map(|k| k * ten).find(|r| *r >= v * (1.0 - 1e-9)).unwrap_or(ten * 10.0)
}

/// A round number (1, 2 or 5 times a power of ten) no less than `v`.
fn round_up(v: f64) -> f64 {
    let ten = 10f64.powf(v.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * ten).find(|r| *r >= v * (1.0 - 1e-9)).unwrap_or(ten * 10.0)
}

/// A line as dashes of about `dash`, half as far apart, one at each of its ends. They are drawn
/// in the line itself, so they show however the layer is styled and wherever it is exported.
fn dashes(line: &[Coord], dash: f64) -> Vec<Vec<Coord>> {
    let mut runs = vec![0.0];
    let mut len = 0.0;
    for w in line.windows(2) {
        len += (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
        runs.push(len);
    }
    if !(len > 0.0 && dash > 0.0) {
        return vec![line.to_vec()];
    }
    let at = |d: f64| {
        let k = runs.partition_point(|r| *r < d).clamp(1, line.len() - 1);
        let (from, to, span) = (line[k - 1], line[k], runs[k] - runs[k - 1]);
        let t = if span > 0.0 { ((d - runs[k - 1]) / span).clamp(0.0, 1.0) } else { 0.0 };
        Coord::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
    };
    // n dashes and the n - 1 gaps between them.
    let n = ((len / dash + 0.5) / 1.5).round().clamp(1.0, 1_000.0);
    let step = len * 1.5 / (1.5 * n - 0.5);
    (0..n as usize)
        .map(|k| {
            let (a, b) = (k as f64 * step, (k as f64 * step + step / 1.5).min(len));
            let bends = line.iter().zip(&runs).filter(|(_, r)| **r > a && **r < b).map(|(c, _)| *c);
            std::iter::once(at(a)).chain(bends).chain([at(b)]).collect()
        })
        .collect()
}

/// The fields of a drawn unit that say where it is on the globe and in the drawing, after those
/// of its panel, so that a drawing changed by hand can be read back ([`redraw`]).
const PLACE_FIELDS: [(&str, FieldType); 6] = [
    ("LON_A", FieldType::Double),
    ("LAT_A", FieldType::Double),
    ("LON_B", FieldType::Double),
    ("LAT_B", FieldType::Double),
    ("OFFSET_M", FieldType::Double),
    (EXAG_FIELD, FieldType::Double),
];
/// How many times as tall as distances a drawing's heights are.
const EXAG_FIELD: &str = "EXAG";

/// Gives points that are the same but for rounding the same coordinates to the last bit: units
/// next to each other then share the points of the line between them, and move together
/// (Shared Vertices).
#[derive(Default)]
struct Shared(HashMap<(i64, i64), Coord>);

impl Shared {
    fn at(&mut self, x: f64, z: f64, ve: f64) -> Coord {
        let (kx, kz) = ((x * 1_000.0).round() as i64, (z * 1_000.0).round() as i64);
        let c = Coord::new(x, z * ve);
        let near = |o: &Coord| (o.x - c.x).abs() < 1e-5 && (o.y - c.y).abs() < 1e-5 * ve;
        for dx in -1..=1 {
            for dz in -1..=1 {
                if let Some(o) = self.0.get(&(kx + dx, kz + dz)).filter(|o| near(o)) {
                    return *o;
                }
            }
        }
        self.0.insert((kx, kz), c);
        c
    }
}

/// A drawn unit's top and base, each from left to right: its ring split at the corners of its
/// left and right ends.
fn top_and_base(ring: &[Coord]) -> Option<(Vec<Coord>, Vec<Coord>)> {
    let ring = if ring.len() > 1 && ring.first() == ring.last() { &ring[..ring.len() - 1] } else { ring };
    let n = ring.len();
    if n < 3 || ring.iter().any(|c| !c.is_finite()) {
        return None;
    }
    let (x0, x1) = ring.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), c| (a.min(c.x), b.max(c.x)));
    if x1 - x0 < 1e-3 {
        return None;
    }
    let corner =
        |x: f64, up: f64| (0..n).filter(|i| (ring[*i].x - x).abs() < 1e-4).max_by(|i, j| (ring[*i].y * up).total_cmp(&(ring[*j].y * up)));
    let (tl, bl, tr, br) = (corner(x0, 1.0)?, corner(x0, -1.0)?, corner(x1, 1.0)?, corner(x1, -1.0)?);
    let walk = |from: usize, to: usize, step: usize| {
        let mut out = vec![from];
        let mut i = from;
        while i != to && out.len() <= n {
            i = (i + step) % n;
            out.push(i);
        }
        out
    };
    let ways = [(1, n - 1), (n - 1, 1)].map(|(there, back)| (walk(tl, tr, there), walk(bl, br, back)));
    // The way over the top passes neither lower corner; between two points, the higher way does.
    let clear = |w: &[usize]| (bl == tl || !w.contains(&bl)) && (br == tr || !w.contains(&br));
    let height = |w: &[usize]| w.iter().map(|i| ring[*i].y).sum::<f64>() / w.len() as f64;
    let (top, base) = ways.into_iter().filter(|(t, _)| clear(t)).max_by(|a, b| height(&a.0).total_cmp(&height(&b.0)))?;
    let points = |w: Vec<usize>| w.into_iter().map(|i| ring[i]).collect();
    Some((points(top), points(base)))
}

/// The height of a line at `x`: where it folds back, the one furthest `up`.
fn height_at(line: &[Coord], x: f64, up: f64) -> Option<f64> {
    line.windows(2)
        .filter(|w| x >= w[0].x.min(w[1].x) - 1e-6 && x <= w[0].x.max(w[1].x) + 1e-6)
        .map(|w| {
            let run = w[1].x - w[0].x;
            if run.abs() < 1e-9 {
                (w[0].y * up).max(w[1].y * up) * up
            } else {
                w[0].y + (w[1].y - w[0].y) * ((x - w[0].x) / run).clamp(0.0, 1.0)
            }
        })
        .max_by(|a, b| (a * up).total_cmp(&(b * up)))
}

/// A layer of a drawing: in its metres, with no place on the globe.
fn drawn_layer(name: String, gt: GeometryType, fields: &[(&str, FieldType)]) -> Dataset {
    let mut d = Dataset::new(name, gt, fields.iter().map(|(n, t)| Field::new(*n, *t)).collect());
    (d.held_in, d.crs) = (Crs::Engineering, Some(Crs::Engineering));
    d
}

/// The rings of a layer's row, the outer ring of its first part.
fn outer(ds: &Dataset, row: usize) -> Option<&[Coord]> {
    match ds.features.geometry(row)? {
        Geometry::Polygon(parts) => parts.first()?.first().map(Vec::as_slice),
        _ => None,
    }
}

/// The lines between a drawing's units: solid, short dashes where a line is inferred, and dashes
/// that end at a question mark where it is questionable. Two units share the line between them,
/// and what the surer one says of it holds.
fn contact_lines(units: &Dataset, name: String) -> Result<Dataset, String> {
    contacts(units, name, true)
}

/// The lines between a section drawing's units as [`redraw`] draws them, but each whole, for a
/// layer to dash by its style and name in a legend.
pub fn section_lines(units: &Dataset, name: String) -> Result<Dataset, String> {
    contacts(units, name, false)
}

fn contacts(units: &Dataset, name: String, dashed: bool) -> Result<Dataset, String> {
    let col =
        |n: &str| units.field_index(n).ok_or_else(|| format!("'{}' has no field {n}: give the units Section Drawing drew", units.name));
    let (section, top_line, base_line, well_a, well_b) =
        (col("SECTION")?, col("TOP_LINE")?, col("BASE_LINE")?, col("WELL_A")?, col("WELL_B")?);
    struct Contact {
        section: i64,
        sure: u8,
        from_b: bool,
        line: Vec<Coord>,
    }
    let mm = |c: &Coord| ((c.x * 1_000.0).round() as i64, (c.y * 1_000.0).round() as i64);
    let mut contacts: BTreeMap<Vec<(i64, i64)>, Contact> = BTreeMap::new();
    let mut spans: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
    for row in 0..units.features.len() {
        if row % 256 == 0 {
            crate::control::check()?;
        }
        let Some((top, base)) = outer(units, row).and_then(top_and_base) else { continue };
        let id = units.value(row, section).as_f64().unwrap_or(0.0) as i64;
        let from_b = key(units.value(row, well_a)).is_none() && key(units.value(row, well_b)).is_some();
        for (line, field) in [(top, top_line), (base, base_line)] {
            let sure = match units.value(row, field).as_str() {
                Some(CERTAIN) => 0,
                Some(QUESTIONABLE) => 2,
                _ => 1,
            };
            let e = spans.entry(id).or_insert((f64::INFINITY, f64::NEG_INFINITY));
            for c in &line {
                *e = (e.0.min(c.x), e.1.max(c.x));
            }
            let e = contacts.entry(line.iter().map(mm).collect()).or_insert(Contact { section: id, sure, from_b, line });
            e.sure = e.sure.min(sure);
        }
    }
    let longest = spans.values().map(|e| e.1 - e.0).fold(0.0, f64::max);
    // The stretches drawn for a line that runs on: a questionable line on them isn't drawn again.
    let drawn: HashSet<[(i64, i64); 2]> =
        contacts.iter().filter(|(_, c)| c.sure < 2).flat_map(|(k, _)| k.windows(2).map(|w| [w[0], w[1]])).collect();
    let mut lines = drawn_layer(
        name,
        GeometryType::Polyline,
        &[("SECTION", FieldType::Integer), ("KIND", FieldType::Text), ("LABEL", FieldType::Text)],
    );
    for (k, mut c) in contacts {
        // Away from the well it starts at.
        if c.from_b {
            c.line.reverse();
        }
        let kind = [CERTAIN, INFERRED, QUESTIONABLE][usize::from(c.sure.min(2))];
        if c.sure < 2 || !k.windows(2).all(|w| drawn.contains(&[w[0], w[1]])) {
            let parts = if c.sure == 0 || !dashed { vec![c.line.clone()] } else { dashes(&c.line, longest * 0.005) };
            lines.push_next(Some(Geometry::Line(parts)), vec![Value::Int(c.section), Value::Text(kind.into()), Value::Null]);
        }
        if c.sure == 2
            && let Some(to) = c.line.last()
        {
            // A dash past its end, for the question mark to be written at.
            let out = Coord::new(to.x + longest * if c.from_b { -0.008 } else { 0.008 }, to.y);
            lines.push_next(
                Some(Geometry::Line(vec![vec![*to, out]])),
                vec![Value::Int(c.section), Value::Text(kind.into()), Value::Text("?".into())],
            );
        }
    }
    Ok(lines)
}

/// What [`redraw`] makes of a drawing changed by hand.
pub struct Redrawn {
    /// The lines between the units, as they now run.
    pub contacts: Dataset,
    /// The units as panels on the globe, for the 3D scene, as Geologic Section makes them.
    pub panels: Dataset,
    pub messages: Vec<String>,
    pub losses: Vec<LossMessage>,
}

/// Reads back a section drawing whose units were changed by hand: the lines between them, named
/// `contacts`, and the units as upright panels at their places on the globe, named `panels`. A
/// unit whose top or base bends between its wells is as many panels as it has bends.
pub fn redraw(units: &Dataset, contacts: String, panels: String) -> Result<Redrawn, String> {
    let col =
        |n: &str| units.field_index(n).ok_or_else(|| format!("'{}' has no field {n}: give the units Section Drawing drew", units.name));
    let mut cols = [0usize; PANEL_FIELDS.len()];
    for (slot, (name, _)) in cols.iter_mut().zip(PANEL_FIELDS) {
        *slot = col(name)?;
    }
    let [section, unit, status, well_a, well_b, dist_a, dist_b, top_a, bot_a, top_b, bot_b, _, _, top_line, base_line] = cols;
    let mut place = [0usize; PLACE_FIELDS.len()];
    for (slot, (name, _)) in place.iter_mut().zip(PLACE_FIELDS) {
        *slot = col(name)?;
    }
    let group = units.field_index(GROUP_FIELD);
    let mut out = Dataset::new(
        panels,
        GeometryType::Polyline,
        PANEL_FIELDS.iter().copied().chain(group.map(|_| (GROUP_FIELD, FieldType::Text))).map(|(n, t)| Field::new(n, t)).collect(),
    );
    let (mut unread, mut drawn) = (0usize, 0usize);
    // Tops and bases at wells that are no longer where the log has them: how far, by place.
    let mut moved: BTreeMap<(i64, i64), f64> = BTreeMap::new();
    let mut wells: BTreeSet<String> = BTreeSet::new();
    // The units across a few upright lines between each two wells, to find any that cross.
    let mut across: BTreeMap<i64, Vec<(f64, f64, String)>> = BTreeMap::new();
    for row in 0..units.features.len() {
        if row % 256 == 0 {
            crate::control::check()?;
        }
        let n = |f: usize| units.value(row, f).as_f64().filter(|v| v.is_finite());
        let read = (|| {
            let [lon_a, lat_a, lon_b, lat_b, offset, ve] = place.map(n);
            let (from, to) = (Coord::new(lon_a?, lat_a?), Coord::new(lon_b?, lat_b?));
            let (da, db, ve) = (n(dist_a)?, n(dist_b)?, ve.filter(|v| *v > 0.0)?);
            (db > da).then_some(())?;
            Some((from, to, da, db, offset?, ve, top_and_base(outer(units, row)?)?))
        })();
        let Some((from, to, da, db, offset, ve, (top, base))) = read else {
            unread += 1;
            continue;
        };
        drawn += 1;
        let v = |c: usize| units.value(row, c).to_value();
        let (a, b) = (key(units.value(row, well_a)), key(units.value(row, well_b)));
        for (id, x, line, logged) in
            [(&a, da, top.first(), top_a), (&a, da, base.first(), bot_a), (&b, db, top.last(), top_b), (&b, db, base.last(), bot_b)]
        {
            if let (Some(id), Some(c), Some(z)) = (id, line, n(logged))
                && (c.y / ve - z).abs() > 0.01
            {
                moved.insert(((x * 1_000.0).round() as i64, (z * 1_000.0).round() as i64), (c.y / ve - z).abs());
                wells.insert(id.clone());
            }
        }
        let at = |x: f64| height_at(&top, x, 1.0).zip(height_at(&base, x, -1.0)).map(|(t, b)| (t / ve, b / ve));
        // Half a unit's ground is half the way between its wells.
        let (start, whole) = match (&a, &b) {
            (Some(_), None) => (da, 2.0 * (db - da)),
            (None, Some(_)) => (2.0 * da - db, 2.0 * (db - da)),
            _ => (da, db - da),
        };
        for k in 0..8 {
            let d = start + whole * (f64::from(k) + 0.5) / 8.0;
            if d > da
                && d < db
                && let Some((t, b)) = at(d + offset)
            {
                across.entry(((d + offset) * 1_000.0).round() as i64).or_default().push((t, b, units.value(row, unit).to_string()));
            }
        }
        let mut xs: Vec<f64> = top.iter().chain(&base).map(|c| c.x - offset).filter(|d| *d > da + 0.01 && *d < db - 0.01).collect();
        xs.extend([da, db]);
        xs.sort_by(f64::total_cmp);
        xs.dedup_by(|x, y| (*x - *y).abs() < 0.01);
        let spot = |d: f64| {
            let t = (d - da) / (db - da);
            Coord::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
        };
        let last = xs.len().saturating_sub(2);
        for (k, w) in xs.windows(2).enumerate() {
            let (Some(l), Some(r)) = (at(w[0] + offset), at(w[1] + offset)) else { continue };
            let end = |well: &Option<String>, here: bool| well.clone().filter(|_| here).map_or(Value::Null, Value::Text);
            let thick = |well: &Option<String>, here: bool, z: (f64, f64)| {
                if here && well.is_some() { Value::Float(z.0 - z.1) } else { Value::Null }
            };
            let mut attrs = vec![
                v(section),
                v(unit),
                v(status),
                end(&a, k == 0),
                end(&b, k == last),
                Value::Float(w[0]),
                Value::Float(w[1]),
                Value::Float(l.0),
                Value::Float(l.1),
                Value::Float(r.0),
                Value::Float(r.1),
                thick(&a, k == 0, l),
                thick(&b, k == last, r),
                v(top_line),
                v(base_line),
            ];
            attrs.extend(group.map(v));
            out.push_next(Some(Geometry::Line(vec![vec![spot(w[0]), spot(w[1])]])), attrs);
        }
    }
    if out.features.is_empty() {
        return Err(format!("'{}' has no unit with its shape, distances and places: give the units Section Drawing drew", units.name));
    }
    let mut messages = vec![format!("{drawn} unit(s) of '{}' read back, as {} panel(s) for the 3D scene", units.name, out.features.len())];
    if !moved.is_empty() {
        messages.push(format!(
            "{} contact(s) at well(s) {} are no longer where the logs have them, by up to {:.1} m: undo if that wasn't meant",
            moved.len(),
            wells.into_iter().collect::<Vec<_>>().join(", "),
            moved.values().copied().fold(0.0, f64::max)
        ));
    }
    let mut crossed: BTreeSet<String> = BTreeSet::new();
    for column in across.values_mut() {
        column.sort_by(|x, y| (y.0 + y.1).total_cmp(&(x.0 + x.1)));
        for w in column.windows(2) {
            if w[1].0 > w[0].1 + 0.01 {
                crossed.insert(format!("{} / {}", w[0].2, w[1].2));
            }
        }
    }
    if !crossed.is_empty() {
        messages.push(format!(
            "Units overlap ({}): turn on Shared Vertices so both sides of a line move together, and keep each line below the one above it",
            crossed.into_iter().take(5).collect::<Vec<_>>().join(", ")
        ));
    }
    let losses = if unread > 0 {
        vec![loss(
            LossCode::DroppedFeature,
            format!("{unread} unit(s) of '{}' lack their shape, distances or places: left out", units.name),
        )]
    } else {
        Vec::new()
    };
    Ok(Redrawn { contacts: contact_lines(units, contacts)?, panels: out, messages, losses })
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
    let [section, _, _, well_a, well_b, dist_a, dist_b, top_a, bot_a, top_b, bot_b, ..] = cols;
    let group = ds.field_index(GROUP_FIELD);
    let asked = num(p, "exaggeration").unwrap_or(0.0);
    if !(0.0..=1_000.0).contains(&asked) {
        return Err("exaggeration is 0 (worked out) to 1000".into());
    }
    // An odd number, so that one is midway, where the units that go no further end.
    let handles = num(p, "handles").unwrap_or(3.0);
    if !(1.0..=21.0).contains(&handles) {
        return Err("handles is 1 to 21".into());
    }
    let steps = (handles.ceil() as usize / 2 * 2 + 2).min(22);
    let picked = rows(inp, p, "input", ds);
    struct Flat {
        row: usize,
        section: i64,
        x: [f64; 2],
        a: [f64; 2],
        b: [f64; 2],
        /// Its ends on the globe.
        ends: [Option<Coord>; 2],
    }
    let mut flats: Vec<Flat> = Vec::new();
    let mut unread = 0usize;
    for (i, &row) in picked.iter().enumerate() {
        if i % 256 == 0 {
            crate::control::check()?;
        }
        let n = |f: usize| ds.value(row, f).as_f64().filter(|v| v.is_finite() && v.abs() < 1e7);
        let ends = match ds.features.geometry(row) {
            Some(Geometry::Line(parts)) => [parts.first().and_then(|l| l.first()).copied(), parts.last().and_then(|l| l.last()).copied()],
            _ => [None, None],
        };
        let read = (|| {
            Some(Flat {
                ends,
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
    let ve = if asked > 0.0 { asked } else { round_exaggeration((longest / tallest / 3.0).max(1.0)).min(1_000.0) };
    let mut shift: BTreeMap<i64, f64> = BTreeMap::new();
    let mut next = 0.0;
    for (id, e) in &spans {
        shift.insert(*id, next - e[0]);
        next += e[1] - e[0] + longest * 0.15;
    }

    let name = out_name(p, format!("{}_Drawing", ds.name));
    let layer = |suffix: &str, gt: GeometryType, fields: &[(&str, FieldType)]| drawn_layer(format!("{name}{suffix}"), gt, fields);
    let mut fields = PANEL_FIELDS.to_vec();
    fields.extend(PLACE_FIELDS);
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
            (EXAG_FIELD, FieldType::Double),
        ],
    );
    let mut grid =
        layer("_Grid", GeometryType::Polyline, &[("KIND", FieldType::Text), ("VALUE", FieldType::Double), ("LABEL", FieldType::Text)]);
    // A well by its section and how far along it is (millimetres): its ID, highest and lowest.
    let mut sticks: BTreeMap<(i64, i64), (String, f64, f64)> = BTreeMap::new();
    let mut shared = Shared::default();
    for (i, f) in flats.iter().enumerate() {
        if i % 256 == 0 {
            crate::control::check()?;
        }
        let dx = shift.get(&f.section).copied().unwrap_or(0.0);
        // Points along its top and base to drag, at the same distances for every unit between the
        // two wells: one drawn to midway has half of them, and a piece between no wells none.
        let parts = match (key(ds.value(f.row, well_a)), key(ds.value(f.row, well_b))) {
            (Some(_), Some(_)) => steps,
            (None, None) => 1,
            _ => steps / 2,
        };
        let mut line = |l: f64, r: f64| -> Vec<Coord> {
            (0..=parts)
                .map(|k| {
                    let t = k as f64 / parts as f64;
                    shared.at(f.x[0] + (f.x[1] - f.x[0]) * t + dx, l + (r - l) * t, ve)
                })
                .collect()
        };
        let mut ring = line(f.a[0], f.b[0]);
        ring.extend(line(f.a[1], f.b[1]).into_iter().rev());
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
        let mut attrs: Vec<Value> = cols.iter().map(|c| v(*c)).collect();
        let deg = |c: Option<f64>| c.map_or(Value::Null, Value::Float);
        attrs.extend(f.ends.iter().flat_map(|e| [deg(e.map(|c| c.x)), deg(e.map(|c| c.y))]));
        attrs.extend([Value::Float(dx), Value::Float(ve)]);
        attrs.extend(group.map(v));
        units.push_next(Some(Geometry::Polygon(vec![vec![ring]])), attrs);
    }
    let lines = contact_lines(&units, format!("{name}_Contacts"))?;
    for ((id, x), (well, top, bottom)) in sticks {
        let x = x as f64 / 1_000.0;
        let dx = shift.get(&id).copied().unwrap_or(0.0);
        // Up from its foot to a little over the ground, where a line's label is written: at its end.
        let over = top + tallest * 0.04;
        wells.push_next(
            Some(Geometry::Line(vec![vec![Coord::new(x + dx, bottom * ve), Coord::new(x + dx, over * ve)]])),
            vec![Value::Int(id), Value::Text(well), Value::Float(x), Value::Float(top), Value::Float(bottom), Value::Float(ve)],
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

/// The most values of one curve drawn.
const MAX_CURVE_POINTS: usize = 2_000_000;

/// Log Curves: a geophysical log's curve drawn beside each well of a section drawing, by depth,
/// with its scale over it.
pub(super) fn curves(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let (wells, logs) = (input(inp, p, "input")?, input(inp, p, "logs")?);
    let col = |n: &str| {
        wells.field_index(n).ok_or_else(|| format!("'{}' has no field {n}: give the _Wells layer Section Drawing made", wells.name))
    };
    let (well, top, exag) = (col("WELL")?, col("TOP_ELEV")?, col(EXAG_FIELD)?);
    let field = |k: &str| find_field_case_insensitive(logs, s(p, k).trim());
    let (id, depth, curve) = (field("logs_id")?, field("logs_depth")?, field("curve")?);
    let left = s(p, "side").eq_ignore_ascii_case("left");
    let log = p.get("log").and_then(Json::as_bool).unwrap_or(false);
    let share = num(p, "width").unwrap_or(25.0);
    if !(share > 0.0 && share <= 100.0) {
        return Err("width is a percentage of the distance to the nearest well, above 0 and at most 100".into());
    }
    // The wells: where each stands in the drawing, its head and how tall heights are drawn.
    let mut stands: Vec<(String, f64, f64, f64)> = Vec::new();
    for row in rows(inp, p, "input", wells) {
        let n = |f: usize| wells.value(row, f).as_f64().filter(|v| v.is_finite());
        let x = match wells.features.geometry(row) {
            Some(Geometry::Line(l)) => l.first().and_then(|l| l.first()).map(|c| c.x),
            _ => None,
        };
        if let (Some(id), Some(x), Some(top), Some(ve)) = (key(wells.value(row, well)), x, n(top), n(exag)) {
            stands.push((id, x, top, ve));
        }
    }
    // Each well's values, down it; an empty one is left out, and one not above 0 on a log
    // scale breaks it.
    let mut read: HashMap<String, Vec<(f64, Option<f64>)>> = HashMap::new();
    let (mut unread, mut below) = (0usize, 0usize);
    let picked = rows(inp, p, "logs", logs);
    if picked.len() > MAX_CURVE_POINTS {
        return Err(format!("'{}' has {} rows, more than the {MAX_CURVE_POINTS} drawn: select the ones to draw", logs.name, picked.len()));
    }
    let ids: HashSet<&str> = stands.iter().map(|s| s.0.as_str()).collect();
    for (i, row) in picked.into_iter().enumerate() {
        if i % 1_024 == 0 {
            crate::control::check()?;
        }
        let n = |f: usize| logs.value(row, f).as_f64().filter(|v| v.is_finite());
        let (Some(id), Some(d)) = (key(logs.value(row, id)), n(depth).filter(|d| *d >= 0.0)) else {
            unread += 1;
            continue;
        };
        if !ids.contains(id.as_str()) {
            continue;
        }
        let mut v = n(curve);
        if log && v.is_some_and(|v| v <= 0.0) {
            below += 1;
            v = None;
        } else if v.is_none() {
            continue;
        }
        read.entry(id).or_default().push((d, v));
    }
    let values = || read.values().flatten().filter_map(|v| v.1);
    let (least, most) = values().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    if !least.is_finite() {
        return Err(format!(
            "'{}' has no value of {} at a well of '{}': check that {} holds the wells' IDs",
            logs.name,
            s(p, "curve").trim(),
            wells.name,
            s(p, "logs_id").trim()
        ));
    }
    // A scale of round numbers, or whole powers of ten.
    let (low, high) = if log {
        let from = (least.log10() + 1e-9).floor();
        (10f64.powf(from), 10f64.powf((most.log10() - 1e-9).ceil().max(from + 1.0)))
    } else {
        let step = round_up(((most - least) / 5.0).max(most.abs() * 1e-6).max(1e-9));
        ((least / step).floor() * step, (most / step).ceil() * step)
    };
    let (low, high) = (num(p, "low").unwrap_or(low), num(p, "high").unwrap_or(high));
    if !(high > low && (!log || low > 0.0)) {
        return Err(format!("the scale runs from {low} to {high}: 'high' is above 'low', and on a log scale 'low' is above 0"));
    }
    let scaled = |v: f64| if log { (v.log10() - low.log10()) / (high.log10() - low.log10()) } else { (v - low) / (high - low) };
    let mut places: Vec<f64> = stands.iter().map(|s| s.1).collect();
    places.sort_by(f64::total_cmp);
    let nearest = places.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 0.01).fold(f64::INFINITY, f64::min);
    let width = if nearest.is_finite() { nearest } else { stands.iter().map(|s| s.2.abs() * s.3).fold(1_000.0, f64::max) } * share / 100.0;

    let name = s(p, "curve").trim().to_string();
    let mut out = drawn_layer(
        out_name(p, format!("{}_{name}", wells.name)),
        GeometryType::Polyline,
        &[("WELL", FieldType::Text), ("CURVE", FieldType::Text), ("KIND", FieldType::Text), ("LABEL", FieldType::Text)],
    );
    let (mut drawn, mut off) = (0usize, 0usize);
    let tall = stands.iter().map(|s| s.3).fold(0.0, f64::max);
    for (id, x, top, ve) in &stands {
        crate::control::check()?;
        let Some(values) = read.get_mut(id) else { continue };
        values.sort_by(|a, b| a.0.total_cmp(&b.0));
        let from = if left { x - width } else { *x };
        let mut parts: Vec<Vec<Coord>> = vec![Vec::new()];
        let gap = rustgis_data::welllog::gap_over(values.iter().filter(|v| v.1.is_some()).map(|v| v.0));
        let mut before = None;
        for (d, v) in values.iter() {
            if before.replace(*d).is_some_and(|b| d - b > gap) && parts.last().is_some_and(|l| !l.is_empty()) {
                parts.push(Vec::new());
            }
            match v {
                Some(v) => {
                    let t = scaled(*v);
                    off += usize::from(!(-1e-9..=1.0 + 1e-9).contains(&t));
                    let c = Coord::new(from + width * t.clamp(0.0, 1.0), (top - d) * ve);
                    if let Some(l) = parts.last_mut() {
                        l.push(c);
                    }
                }
                None if parts.last().is_some_and(|l| !l.is_empty()) => parts.push(Vec::new()),
                None => {}
            }
        }
        parts.retain(|l| l.len() > 1);
        let (Some(first), Some(last)) = (parts.first().and_then(|l| l.first()).copied(), parts.last().and_then(|l| l.last()).copied())
        else {
            continue;
        };
        drawn += 1;
        let text = |kind: &str, label: Value| vec![Value::Text(id.clone()), Value::Text(name.clone()), Value::Text(kind.into()), label];
        // The scale's frame down the curve, and its ends' values over it.
        let rail = |x: f64| vec![Coord::new(x, first.y), Coord::new(x, last.y)];
        out.push_next(Some(Geometry::Line(vec![rail(from), rail(from + width)])), text("scale", Value::Null));
        let over = first.y + tall;
        out.push_next(
            Some(Geometry::Line(vec![vec![Coord::new(from, over), Coord::new(from + width, over)]])),
            text("scale", Value::Text(format!("{name} {low}\u{2013}{high}"))),
        );
        out.push_next(Some(Geometry::Line(parts)), text("curve", Value::Null));
    }
    if drawn == 0 {
        return Err(format!("no well of '{}' has two values of {name} in a row to draw", wells.name));
    }
    let mut messages = vec![format!(
        "Log Curves: {name} at {drawn} of {} well(s), from {low} to {high}{}",
        stands.len(),
        if log { " on a log scale" } else { "" }
    )];
    if off > 0 {
        messages.push(format!("{off} value(s) are off the scale: drawn at its edge"));
    }
    if below > 0 {
        messages.push(format!("{below} value(s) of 0 or less have no place on a log scale: the curve breaks there"));
    }
    let losses = if unread > 0 {
        vec![loss(LossCode::DroppedFeature, format!("{unread} row(s) of '{}' have no well ID or no depth: left out", logs.name))]
    } else {
        Vec::new()
    };
    Ok(ToolResult { findings: None, output: Output::Layer(out), messages, losses })
}

/// A stretch of a gamma log told apart by Units From Logs: its depths, its kind (sand 0, between 1,
/// clay 2).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bed {
    from: f64,
    to: f64,
    kind: usize,
}

/// The share `q` of the way up the sorted values.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let at = (q * sorted.len().saturating_sub(1) as f64).round() as usize;
    sorted.get(at).copied().unwrap_or(0.0)
}

/// A log's beds by its gamma ray: `log` is depths and values, deepest last. A spike is evened out
/// by the median of a metre around each value. The well's own quiet and loud ends (its 5th and
/// 95th percentile) are its sand and its clay, so that logs of different probes compare; `cuts`
/// are the shares between them up to which it is sand, and from which it is clay. Beds thinner
/// than `thinnest` go to the thicker bed next to them; a gap in the log parts beds. `None` where
/// the log hardly changes, with its two ends.
fn beds(log: &[(f64, f64)], cuts: (f64, f64), thinnest: f64) -> Option<(Vec<Bed>, f64, f64)> {
    let mut steps: Vec<f64> = log.windows(2).map(|w| w[1].0 - w[0].0).filter(|d| *d > 0.0).collect();
    steps.sort_by(f64::total_cmp);
    let step = quantile(&steps, 0.5).max(1e-3);
    let half = ((0.5 / step).round() as usize).min(500);
    let smooth: Vec<f64> = (0..log.len())
        .map(|i| {
            let around = log.get(i.saturating_sub(half)..(i + half + 1).min(log.len())).unwrap_or_default();
            let mut v: Vec<f64> = around.iter().map(|x| x.1).collect();
            v.sort_by(f64::total_cmp);
            quantile(&v, 0.5)
        })
        .collect();
    let mut sorted = smooth.clone();
    sorted.sort_by(f64::total_cmp);
    let (sand, clay) = (quantile(&sorted, 0.05), quantile(&sorted, 0.95));
    if clay - sand <= 0.1 * clay.abs() {
        return None;
    }
    // Further apart than this is a gap in the log.
    let gap = rustgis_data::welllog::gap_over(log.iter().map(|x| x.0));
    // Parts of the log without a gap, each its beds.
    let mut parts: Vec<Vec<Bed>> = Vec::new();
    let mut last = f64::NEG_INFINITY;
    for ((d, _), v) in log.iter().zip(&smooth) {
        let share = (v - sand) / (clay - sand);
        let kind = if share <= cuts.0 {
            0
        } else if share < cuts.1 {
            1
        } else {
            2
        };
        if d - last > gap {
            parts.push(Vec::new());
        }
        last = *d;
        let Some(part) = parts.last_mut() else { continue };
        match part.last_mut() {
            Some(b) if b.kind == kind => b.to = *d,
            Some(b) => {
                b.to = *d;
                part.push(Bed { from: *d, to: *d, kind });
            }
            None => part.push(Bed { from: *d, to: *d, kind }),
        }
    }
    for part in &mut parts {
        // The thinnest first, so that what is left doesn't hang on the order.
        while part.len() > 1 {
            let thin = part.iter().enumerate().min_by(|a, b| (a.1.to - a.1.from).total_cmp(&(b.1.to - b.1.from)));
            let Some((i, b)) = thin.map(|(i, b)| (i, *b)).filter(|(_, b)| b.to - b.from < thinnest) else { break };
            let thick = |j: Option<usize>| j.and_then(|j| part.get(j)).map_or(-1.0, |b| b.to - b.from);
            let to = if thick(i.checked_sub(1)) >= thick(Some(i + 1)) { i - 1 } else { i + 1 };
            if let Some(n) = part.get_mut(to) {
                (n.from, n.to) = (n.from.min(b.from), n.to.max(b.to));
            }
            part.remove(i);
            part.dedup_by(|b, a| {
                let same = a.kind == b.kind;
                if same {
                    a.to = b.to;
                }
                same
            });
        }
        part.retain(|b| b.to > b.from);
    }
    Some((parts.concat(), sand, clay))
}

/// Units From Logs: a first guess at the units of wells with a gamma log and no driller's log, as
/// the table of intervals Bore Lines and Geologic Section read.
pub(super) fn units_from_logs(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let logs = input(inp, p, "logs")?;
    let field = |k: &str| find_field_case_insensitive(logs, s(p, k).trim());
    let (id, depth, gamma) = (field("logs_id")?, field("logs_depth")?, field("gamma")?);
    let resistivity = if s(p, "resistivity").trim().is_empty() { None } else { Some(field("resistivity")?) };
    let cuts = (num(p, "sand").unwrap_or(40.0) / 100.0, num(p, "clay").unwrap_or(60.0) / 100.0);
    if !(cuts.0 > 0.0 && cuts.0 <= cuts.1 && cuts.1 < 1.0) {
        return Err("sand and clay are percentages between 0 and 100, sand no more than clay".into());
    }
    let thinnest = num(p, "thickness").unwrap_or(2.0);
    if !(0.0..=1_000.0).contains(&thinnest) {
        return Err("thickness is 0 to 1000 metres".into());
    }
    let named = s(p, "names").trim();
    let names: Vec<&str> = if named.is_empty() { "Sand; Sandy clay; Clay" } else { named }.split(';').map(str::trim).collect();
    if names.len() != 3 || names.iter().any(|n| n.is_empty()) {
        return Err("names gives three units separated by semicolons: sand, what lies between, clay".into());
    }
    let picked = rows(inp, p, "logs", logs);
    if picked.len() > MAX_CURVE_POINTS {
        return Err(format!("'{}' has {} rows, more than the {MAX_CURVE_POINTS} read: select the ones to read", logs.name, picked.len()));
    }
    // Each well's depths with their gamma ray and resistivity.
    let mut wells: BTreeMap<String, Vec<(f64, f64, Option<f64>)>> = BTreeMap::new();
    let mut unread = 0usize;
    for (i, row) in picked.into_iter().enumerate() {
        if i % 1_024 == 0 {
            crate::control::check()?;
        }
        let n = |f: usize| logs.value(row, f).as_f64().filter(|v| v.is_finite());
        let (Some(id), Some(d)) = (key(logs.value(row, id)), n(depth).filter(|d| *d >= 0.0)) else {
            unread += 1;
            continue;
        };
        if let Some(v) = n(gamma).filter(|v| *v >= 0.0) {
            wells.entry(id).or_default().push((d, v, resistivity.and_then(n).filter(|r| *r > 0.0)));
        }
    }
    let mut out = Dataset::new(
        out_name(p, format!("{}_Units", logs.name)),
        GeometryType::None,
        vec![
            Field::new("WELL", FieldType::Text),
            Field::new("FROM_M", FieldType::Double),
            Field::new("TO_M", FieldType::Double),
            Field::new("UNIT", FieldType::Text),
            Field::new("GAMMA_MEAN", FieldType::Double),
            Field::new("RES_MEAN", FieldType::Double),
        ],
    );
    let (mut read, mut flat) = (0usize, Vec::new());
    for (id, mut log) in wells {
        crate::control::check()?;
        log.sort_by(|a, b| a.0.total_cmp(&b.0));
        let gamma: Vec<(f64, f64)> = log.iter().map(|v| (v.0, v.1)).collect();
        let Some((found, ..)) = beds(&gamma, cuts, thinnest) else {
            flat.push(id);
            continue;
        };
        read += 1;
        let (mut at, mut rows) = (0usize, Vec::new());
        for b in found {
            let from = at + log.get(at..).unwrap_or_default().partition_point(|v| v.0 < b.from);
            at = from + log.get(from..).unwrap_or_default().partition_point(|v| v.0 < b.to);
            let inside = log.get(from..at).unwrap_or_default();
            let mean = |v: Vec<f64>| if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / v.len() as f64) };
            rows.push((
                b,
                mean(inside.iter().map(|v| v.1).collect()),
                mean(inside.iter().filter_map(|v| v.2).map(f64::ln).collect()).map(f64::exp),
            ));
        }
        for (b, gamma, res) in rows {
            let number = |v: Option<f64>| v.map_or(Value::Null, |v| Value::Float((v * 100.0).round() / 100.0));
            let unit = names.get(b.kind).copied().unwrap_or_default();
            let round = |d: f64| Value::Float((d * 100.0).round() / 100.0);
            out.push_next(
                None,
                vec![Value::Text(id.clone()), round(b.from), round(b.to), Value::Text(unit.into()), number(gamma), number(res)],
            );
        }
    }
    if read == 0 {
        return Err(format!("no well of '{}' has a gamma ray that changes with depth: check the fields", logs.name));
    }
    let mut messages = vec![
        format!("Units From Logs: {} interval(s) at {read} well(s)", out.features.len()),
        "The units are a first guess from the gamma ray alone: check them against cuttings, and against the other curves".to_string(),
    ];
    if !flat.is_empty() {
        messages.push(format!("the gamma ray hardly changes with depth at {}: left out", flat.join(", ")));
    }
    let losses = if unread > 0 {
        vec![loss(LossCode::DroppedFeature, format!("{unread} row(s) of '{}' have no well ID or no depth: left out", logs.name))]
    } else {
        Vec::new()
    };
    Ok(ToolResult { findings: None, output: Output::Table(out), messages, losses })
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
                    lens: false,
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
                Interval { from: 0.0, to: 2.0, unit: "clay".into(), group: String::new(), lens: false },
                Interval { from: 2.0, to: 4.0, unit: "clay".into(), group: String::new(), lens: false },
                Interval { from: 6.0, to: 9.0, unit: "sand".into(), group: String::new(), lens: false },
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
        let deep = [("upper", "sand", 10.0), ("upper", "gravel", 2.0), ("aquitard", "clay", 5.0), ("lower", "gravel", 20.0)];
        let plain = |v: &[(&str, &str, f64)]| column(&v.iter().map(|(_, u, t)| (*u, *t)).collect::<Vec<_>>());
        // By name alone the much thicker gravel a little deeper, the wrong one, is the better match.
        let p = correlate(&plain(&shallow), &plain(&deep));
        assert!(p.iter().any(|p| p.reach == Reach::Across && p.unit == "gravel" && p.b == (-17.0, -37.0)), "{p:?}");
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
        assert_eq!(p[1].b, (-10.0, -12.0));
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

    /// What is read of panels: unit, status, reach and heights.
    fn read(p: &[Panel]) -> Vec<(&str, &'static str, Reach, (f64, f64), (f64, f64))> {
        p.iter().map(|p| (p.unit.as_str(), p.status, p.reach, p.a, p.b)).collect()
    }

    #[test]
    fn a_thin_bed_at_one_well_is_a_lens_when_asked() {
        // The clay is inside the first well's sand; the second has none.
        let a = column(&[("top", 10.0), ("sand", 20.0), ("clay", 4.0), ("sand", 16.0), ("rock", 5.0)]);
        let b = column(&[("top", 10.0), ("sand", 40.0), ("rock", 5.0)]);
        let none = || [BTreeSet::new(), BTreeSet::new()];
        assert_eq!(correlate_around_lenses(&a, &b, none(), 0.0).unwrap(), correlate(&a, &b), "off: as before");
        assert_eq!(correlate_around_lenses(&a, &b, none(), 4.0).unwrap(), correlate(&a, &b), "not thinner");
        let p = correlate_around_lenses(&a, &b, none(), 5.0).unwrap();
        assert_eq!(
            read(&p),
            [
                ("top", CORRELATED, Reach::Across, (0.0, -10.0), (0.0, -10.0)),
                ("sand", CORRELATED, Reach::FromA, (-10.0, -30.0), (-10.0, -32.0)),
                ("sand", CORRELATED, Reach::FromA, (-34.0, -50.0), (-32.0, -50.0)),
                ("sand", CORRELATED, Reach::FromB, (-10.0, -50.0), (-10.0, -50.0)),
                ("rock", PARTLY_LOGGED, Reach::Across, (-50.0, -55.0), (-50.0, -55.0)),
                ("clay", LENS, Reach::FromA, (-30.0, -34.0), (-32.0, -32.0)),
            ]
        );
        assert_eq!((p[1].lines, p[2].lines, p[5].lines), ((CERTAIN, INFERRED), (INFERRED, CERTAIN), (INFERRED, INFERRED)));
        // The same from the other side.
        let p = correlate_around_lenses(&b, &a, none(), 5.0).unwrap();
        assert!(read(&p).contains(&("clay", LENS, Reach::FromB, (-32.0, -32.0), (-30.0, -34.0))), "{p:?}");
        // Found at both wells it is joined, however thin: the logs alone can't tell.
        let p = correlate_around_lenses(&a, &a, none(), 5.0).unwrap();
        assert!(p.iter().all(|p| p.reach == Reach::Across && p.status != LENS), "{p:?}");
    }

    #[test]
    fn a_marked_lens_is_one_at_both_wells_and_between_two_units() {
        let mut a = column(&[("sand", 20.0), ("clay", 4.0), ("gravel", 16.0)]);
        a[1].lens = true;
        let (marks, refused) = marked(&a);
        assert_eq!((marks.len(), refused), (1, 0));
        let p = correlate_around_lenses(&a, &a, [marks.clone(), marks], 0.0).unwrap();
        assert_eq!(p.iter().filter(|p| p.status == LENS).count(), 2, "{p:?}");
        // The sand and the gravel meet where the lenses close.
        assert!(read(&p).contains(&("sand", CORRELATED, Reach::FromA, (0.0, -20.0), (0.0, -22.0))), "{p:?}");
        assert!(read(&p).contains(&("gravel", PARTLY_LOGGED, Reach::FromB, (-22.0, -40.0), (-24.0, -40.0))), "{p:?}");
        // The panels fill the ground: at the first well as thick as its log, with no overlap.
        let thick: f64 = p.iter().filter(|p| p.reach != Reach::FromB).map(|p| p.a.0 - p.a.1).sum();
        assert!((thick - 40.0).abs() < 1e-9, "{p:?}");
        // Two that face each other close at one height, though the sand around them differs.
        let log = |head: f64| {
            let mut c = column(&[("top", head), ("sand", 30.0 - head), ("clay", 4.0), ("sand", 20.0), ("rock", 5.0)]);
            c[2].lens = true;
            c
        };
        let (x, y) = (log(5.0), log(20.0));
        let p = correlate_around_lenses(&x, &y, [marked(&x).0, marked(&y).0], 0.0).unwrap();
        let tips: Vec<f64> = p.iter().filter(|p| p.status == LENS).map(|p| if p.reach == Reach::FromA { p.b.0 } else { p.a.0 }).collect();
        assert_eq!(tips, [-32.0, -32.0]);
        // The first and the last of a log, and the second of two in a row, can't be.
        for s in &mut a {
            s.lens = true;
        }
        assert_eq!(marked(&a).1, 2);
        assert!(is_marked("yes") && is_marked("x") && !is_marked("No") && !is_marked("0"));
    }

    #[test]
    fn dashes_fill_a_line_from_end_to_end() {
        let line = [Coord::new(0.0, 0.0), Coord::new(12.0, 0.0), Coord::new(100.0, 0.0)];
        let d = dashes(&line, 10.0);
        assert_eq!((d.len(), d[0][0].x), (7, 0.0));
        assert!((d[6][1].x - 100.0).abs() < 1e-9 && (d[1][0].x - d[0].last().unwrap().x * 1.5).abs() < 1e-9);
        // A bend inside a dash is kept.
        assert_eq!(
            dashes(&[line[0], Coord::new(5.0, 5.0), Coord::new(10.0, 0.0)], 100.0),
            [vec![line[0], Coord::new(5.0, 5.0), Coord::new(10.0, 0.0)]]
        );
    }

    #[test]
    fn units_joined_within_groups_fill_just_what_the_groups_fill() {
        let a = grouped(&[("A", "clay", 4.0), ("A", "silt", 6.0), ("B", "sand", 9.0), ("C", "clay", 5.0), ("D", "sand", 7.0)]);
        let b = grouped(&[("A", "clay", 8.0), ("B", "gravel", 3.0), ("B", "silt", 2.0), ("D", "gravel", 5.0), ("D", "sand", 6.0)]);
        let p = correlate(&a, &b);
        no_gaps(&p);
        // B's beds share no rock, so they pinch out, but none leaves B: D is joined below it.
        assert!(p.iter().filter(|p| p.group == "B").all(|p| p.status == PINCHES_OUT), "{p:?}");
        for g in joins(&Span {
            a: &groups(&a).0,
            b: &groups(&b).0,
            top: (0.0, 0.0),
            base: (0.0, 0.0),
            level: (0.0, 0.0),
            through: (false, false),
        }) {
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

    /// The units of a drawing of FULL, and all its layers.
    fn drawn_section(inp: &mut Inp) -> Vec<Dataset> {
        let r = crate::run("geologicSection", inp, &params(json!({"line": "line", "distance": 500}))).unwrap();
        inp.layers.insert("panels".into(), layer(&r).clone());
        let r = crate::run("sectionDrawing", inp, &json!({"input": "panels", "exaggeration": 10, "output": "D"})).unwrap();
        let Output::Layers(layers) = r.output else { panic!("layers") };
        layers.into_iter().map(|l| if let OutputLayer::Vector(d) = l { d } else { panic!("vector") }).collect()
    }

    #[test]
    fn units_share_the_points_of_the_line_between_them() {
        let units = drawn_section(&mut ground(FULL)).remove(0);
        let mut seen: HashMap<[u64; 2], usize> = HashMap::new();
        for row in 0..units.features.len() {
            for c in &outer(&units, row).unwrap()[1..] {
                *seen.entry([c.x.to_bits(), c.y.to_bits()]).or_default() += 1;
            }
        }
        // To the last bit, or not near each other: every point midway but the ground's and the feet's.
        let places: Vec<Coord> = seen.keys().map(|k| Coord::new(f64::from_bits(k[0]), f64::from_bits(k[1]))).collect();
        for (i, a) in places.iter().enumerate() {
            assert!(places[i + 1..].iter().all(|b| (a.x - b.x).hypot(a.y - b.y) > 0.1), "{a:?}");
        }
        assert!(seen.values().filter(|n| **n > 1).count() >= 12, "{seen:?}");
    }

    #[test]
    fn a_drawing_changed_by_hand_is_read_back() {
        let mut inp = ground(FULL);
        let layers = drawn_section(&mut inp);
        let mut units = layers[0].clone();
        let same = redraw(&units, "C".into(), "P".into()).unwrap();
        assert_eq!(same.messages.len(), 1, "{:?}", same.messages);
        assert_eq!(same.contacts.features.len(), layers[2].features.len());
        assert_eq!((same.contacts.coord_crs(), same.panels.coord_crs()), (Crs::Engineering, Crs::LonLat));
        // The first clay's base midway, which the unit under it shares, 5 m deeper.
        let base = top_and_base(outer(&units, 0).unwrap()).unwrap().1;
        let (old, new) = (base[2], Coord::new(base[2].x, base[2].y - 50.0));
        let mut touched = 0;
        let move_to = |units: &mut Dataset, old: Coord, new: Coord, touched: &mut usize| {
            for row in 0..units.features.len() {
                let mut ring = outer(units, row).unwrap().to_vec();
                if ring.contains(&old) {
                    *touched += 1;
                    ring.iter_mut().filter(|c| **c == old).for_each(|c| *c = new);
                    units.features.set_geometry(row, Some(Geometry::Polygon(vec![vec![ring]])), &mut Default::default());
                }
            }
        };
        move_to(&mut units, old, new, &mut touched);
        assert_eq!(touched, 2);
        let r = redraw(&units, "C".into(), "P".into()).unwrap();
        assert_eq!(r.messages.len(), 1, "{:?}", r.messages);
        let deep = |d: &Dataset| {
            (0..d.features.len()).filter(|i| t(d, *i, "UNIT") == "clay" && t(d, *i, "WELL_A") == "W3").map(|i| n(d, i, "BOT_B")).next()
        };
        assert_eq!(deep(&same.panels), Some(n(&same.panels, 0, "BOT_B")));
        // The panel that ends midway ends 5 m deeper, on the globe midway between the wells.
        let mid = (0..r.panels.features.len()).find(|i| (n(&r.panels, *i, "BOT_B") * 10.0 - new.y).abs() < 1e-6).unwrap();
        assert!((n(&same.panels, mid, "BOT_B") - n(&r.panels, mid, "BOT_B") - 5.0).abs() < 1e-6);
        let Some(Geometry::Line(l)) = r.panels.features.geometry(mid) else { panic!("line") };
        assert!((l[0][1].x - 100.515).abs() < 1e-9 && (l[0][1].y - 13.75).abs() < 1e-9, "{l:?}");
        // A contact moved at a well is said, and so are units that cross.
        let (old, new) = (base[0], Coord::new(base[0].x, base[0].y - 20.0));
        move_to(&mut units, old, new, &mut touched);
        let mut ring = outer(&units, 0).unwrap().to_vec();
        ring.iter_mut().filter(|c| **c == base[1]).for_each(|c| c.y -= 80.0);
        units.features.set_geometry(0, Some(Geometry::Polygon(vec![vec![ring]])), &mut Default::default());
        let said = redraw(&units, "C".into(), "P".into()).unwrap().messages;
        assert!(said.iter().any(|m| m.contains("well(s) W3") && m.contains("2.0 m")), "{said:?}");
        assert!(said.iter().any(|m| m.contains("clay / gravel")), "{said:?}");
        assert!(redraw(&layers[1], "C".into(), "P".into()).err().unwrap().contains("Section Drawing"));
    }

    /// Sand and clay by turns, one well without the first clay: the clays at one height are joined,
    /// though matching each to the next one up would join more of them.
    #[test]
    fn units_that_come_again_are_joined_at_their_height() {
        let log = |clays: &[f64]| {
            let (mut out, mut z) = (Vec::new(), 0.0);
            let bed = |top: f64, bottom: f64, unit: &str| Stretch {
                top,
                bottom,
                unit: Some(unit.into()),
                group: None,
                open: false,
                lens: false,
                capped: false,
            };
            for c in clays {
                out.extend([bed(z, *c, "sand"), bed(*c, c - 10.0, "clay")]);
                z = c - 10.0;
            }
            out.push(bed(z, -200.0, "sand"));
            out
        };
        let (a, b) = (log(&[-80.0, -115.0, -140.0]), log(&[-40.0, -88.0, -120.0]));
        let clays: Vec<_> = matches(&a, &b, (0.0, 0.0)).into_iter().filter(|(i, _)| i % 2 == 1).collect();
        assert_eq!(clays, [(1, 3), (3, 5)]);
        // Measured from tops 40 m apart, the same beds lie one up.
        let clays: Vec<_> = matches(&a, &b, (-40.0, 0.0)).into_iter().filter(|(i, _)| i % 2 == 1).collect();
        assert_eq!(clays.first(), Some(&(1, 1)));
    }

    #[test]
    fn units_are_told_from_the_gamma_ray() {
        // Clay to 10 m, sand to 20 m with a clay seam of half a metre and a spike, then clay.
        let gamma = |d: f64| match d {
            d if (14.0..14.5).contains(&d) => 100.0,
            d if (17.0..17.05).contains(&d) => 9_000.0,
            d if (10.0..20.0).contains(&d) => 20.0,
            _ => 100.0,
        };
        let fields = ["w", "d", "GR", "R"].map(|n| Field::new(n, if n == "w" { FieldType::Text } else { FieldType::Double }));
        let mut logs = Dataset::new("logs", GeometryType::None, fields.to_vec());
        // Logged upwards, with a gap from 24 to 27 m.
        for i in (0..300).rev().filter(|i| !(240..270).contains(i)) {
            let d = f64::from(i) / 10.0;
            let r = if gamma(d) < 50.0 { 40.0 } else { 4.0 };
            logs.push(None, vec![Value::Text("A".into()), Value::Float(d), Value::Float(gamma(d)), Value::Float(r)]);
            logs.push(None, vec![Value::Text("B".into()), Value::Float(d), Value::Float(50.0), Value::Null]);
        }
        let mut inp = ground(FULL);
        inp.layers.insert("logs".into(), logs);
        let mut p = json!({"logs": "logs", "logs_id": "w", "logs_depth": "d", "gamma": "gr", "resistivity": "R"});
        let r = crate::run("logUnits", &inp, &p).unwrap();
        assert!(r.messages.iter().any(|m| m.contains("hardly changes with depth at B")), "{:?}", r.messages);
        let Output::Table(ds) = &r.output else { panic!("a table") };
        let n = |row: usize, f: &str| ds.value(row, ds.field_index(f).unwrap()).as_f64().unwrap();
        let found: Vec<_> = (0..ds.features.len()).map(|r| (n(r, "FROM_M"), n(r, "TO_M"), t(ds, r, "UNIT"))).collect();
        let want = [(0.0, 10.0, "Clay"), (10.0, 20.0, "Sand"), (20.0, 23.9, "Clay"), (27.0, 29.9, "Clay")];
        assert_eq!(found.len(), want.len(), "{found:?}");
        for (f, w) in found.iter().zip(want) {
            assert!((f.0 - w.0).abs() < 0.3 && (f.1 - w.1).abs() < 0.3 && f.2 == w.2, "{found:?}");
        }
        assert!(n(1, "RES_MEAN") > 30.0 && n(0, "RES_MEAN") < 5.0);
        p["names"] = json!("one; two");
        assert!(crate::run("logUnits", &inp, &p).err().unwrap().contains("three units"));
    }

    #[test]
    fn a_curve_is_drawn_beside_its_well() {
        let mut inp = ground(FULL);
        let wells = drawn_section(&mut inp).remove(3);
        inp.layers.insert("D_Wells".into(), wells);
        let fields = vec![Field::new("w", FieldType::Text), Field::new("d", FieldType::Double), Field::new("GR", FieldType::Double)];
        let mut logs = Dataset::new("curves", GeometryType::None, fields);
        for (d, v) in [(0.0, Some(20.0)), (1.0, Some(100.0)), (2.0, None), (8.0, Some(60.0)), (9.0, Some(0.0))] {
            logs.push(None, vec![Value::Text("W2".into()), Value::Float(d), v.map_or(Value::Null, Value::Float)]);
        }
        inp.layers.insert("curves".into(), logs);
        let mut p = json!({"input": "D_Wells", "logs": "curves", "logs_id": "w", "logs_depth": "d", "curve": "gr", "width": 50});
        let r = crate::run("logCurves", &inp, &p).unwrap();
        let ds = layer(&r);
        assert_eq!((ds.features.len(), t(ds, 1, "LABEL")), (3, "gr 0\u{2013}100".to_string()));
        let Some(Geometry::Line(parts)) = ds.features.geometry(2) else { panic!("line") };
        let apart = rustgis_geom::wgs84_distance_m(Coord::new(100.5, 13.75), Coord::new(100.51, 13.75));
        // The stretch without values breaks it. The well's head is 3 m up, and heights are ten times as tall.
        assert_eq!(parts.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2]);
        assert!((parts[0][0].x - apart * 1.1).abs() < 0.01 && (parts[0][0].y - 30.0).abs() < 1e-9, "{parts:?}");
        assert!((parts[0][1].x - apart * 1.5).abs() < 0.01 && (parts[1][1].y + 60.0).abs() < 1e-9, "{parts:?}");
        // Another curve's rows, empty in this one, don't.
        let mut both = inp.layers["curves"].clone();
        for d in [0.5, 1.5] {
            both.push(None, vec![Value::Text("W2".into()), Value::Float(d), Value::Null]);
        }
        inp.layers.insert("curves".into(), both);
        let again = crate::run("logCurves", &inp, &p).unwrap();
        assert_eq!(layer(&again).features.geometry(2), ds.features.geometry(2));
        p["side"] = json!("Left");
        p["log"] = json!(true);
        let r = crate::run("logCurves", &inp, &p).unwrap();
        assert!(r.messages.iter().any(|m| m.starts_with("1 value(s) of 0 or less")), "{:?}", r.messages);
        let Some(Geometry::Line(parts)) = layer(&r).features.geometry(2) else { panic!("line") };
        assert!((parts[0][1].x - apart).abs() < 0.01, "100 is the scale's end, at the well: {parts:?}");
        p["curve"] = json!("nothing");
        assert!(crate::run("logCurves", &inp, &p).is_err());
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
