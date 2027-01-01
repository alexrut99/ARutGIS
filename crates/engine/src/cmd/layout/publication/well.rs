//! A well's sheet (ARutGIS): one page with its beds, geophysical logs, construction and water level
//! side by side by depth, and its particulars over them.

use rustgis_data::{Dataset, Geometry, GeometryType, Value as Cell, raster::Crs};
use rustgis_map::Projection;
use rustgis_map::layout::LayerNames;
use rustgis_map::symbology::LabelPlacement;

use super::section::{commas, dataset, order, put_layer, step, style_lines, style_texts, style_units, text_of, tiled};
use super::*;

/// The most sheets made at once.
const MOST: usize = 30;

/// The usual names of the fields the sheet reads, best first.
pub(super) const ID: &[&str] = &["WELL_ID", "WELL", "WELLID", "WELL_NO", "BORE_ID", "HOLE_ID", "รหัสบ่อ", "หมายเลขบ่อ"];
pub(super) const TOP: &[&str] = &["GROUND_M", "TOP_ELEV", "HEAD_ELEV", "ELEV_M", "ELEVATION", "ELEV", "ระดับปากบ่อ"];
const WATER: &[&str] = &["WATER_DEPTH", "WATER_M", "SWL", "DTW", "ระดับน้ำ"];
const FROM: &[&str] = &["FROM_M", "FROM", "TOP_M", "จาก"];
const TO: &[&str] = &["TO_M", "TO", "BASE_M", "ถึง"];
pub(super) const UNIT: &[&str] = &["LITHOLOGY", "UNIT", "LITHO", "ROCK", "ชนิดดินหิน"];
/// The aquifer a bed is part of.
pub(super) const GROUP: &[&str] = &["AQUIFER", "HYDRO_UNIT", "HYDROUNIT", "ชั้นน้ำ"];
const PART: &[&str] = &["PART", "MATERIAL", "COMPONENT", "ส่วนประกอบ"];
const GAMMA: &[&str] = &["NGAM", "GR", "GAM", "GAMMA"];
const RESISTIVITY: &[&str] = &["SHN", "SN", "LONG", "LN", "RES", "RT"];

pub(super) fn usual(d: &Dataset, names: &[&str]) -> Option<usize> {
    names.iter().find_map(|n| d.fields.iter().position(|f| f.name.eq_ignore_ascii_case(n)))
}

/// The field `p` names under `key`, else one with a usual name.
pub(super) fn field(d: &Dataset, p: &Value, key: &str, names: &[&str]) -> Result<Option<usize>, String> {
    match ps(p, key).map(str::trim).filter(|f| !f.is_empty()) {
        Some(f) => d.field_index(f).map(Some).ok_or_else(|| format!("'{}' has no field '{f}' ({key})", d.name)),
        None => Ok(usual(d, names)),
    }
}

pub(super) fn number(d: &Dataset, row: usize, f: usize) -> Option<f64> {
    d.value(row, f).as_f64().filter(|v| v.is_finite())
}

/// Whether the project has a layer the command can take its wells from.
pub(crate) fn has_wells(s: &Session) -> bool {
    s.project.maps.iter().flat_map(|m| &m.layers).any(|l| is_wells(&l.dataset))
}

/// Where the wells are that [`wells_layer`] finds when none are named: the map's name and the layer's.
pub(crate) fn wells_at(s: &Session) -> Option<(String, String)> {
    let id = wells_layer(s, &Value::Null).ok()?.instance_id();
    s.project.maps.iter().find_map(|m| Some((m.name.clone(), m.layers.iter().find(|l| l.instance_id() == id)?.name.clone())))
}

fn is_wells(d: &Dataset) -> bool {
    d.geometry_type == GeometryType::Point && d.coord_crs() != Crs::Engineering && usual(d, ID).is_some()
}

/// A part of a well's construction.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Casing,
    Screen,
    Gravel,
    Bentonite,
    Cement,
}

impl Part {
    /// What a part's name says it is, in Thai or English.
    fn of(name: &str) -> Option<Part> {
        let n = name.trim().to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        Some(if has(&["ท่อกรอง", "screen", "slot"]) {
            Part::Screen
        } else if has(&["กรวด", "gravel", "filter", "sand pack"]) {
            Part::Gravel
        } else if has(&["เบนโท", "ดินเหนียว", "bentonite", "clay", "seal"]) {
            Part::Bentonite
        } else if has(&["ซีเมนต์", "ปูน", "cement", "grout"]) {
            Part::Cement
        } else if has(&["ท่อกรุ", "ท่อเปล่า", "ดักทราย", "casing", "blank", "riser", "sump"]) {
            Part::Casing
        } else {
            return None;
        })
    }

    fn key(self) -> &'static str {
        match self {
            Part::Casing => "casing",
            Part::Screen => "screen",
            Part::Gravel => "gravel",
            Part::Bentonite => "bentonite",
            Part::Cement => "cement",
        }
    }

    fn name(self) -> (&'static str, &'static str) {
        match self {
            Part::Casing => ("ท่อกรุ", "Casing"),
            Part::Screen => ("ท่อกรอง", "Screen"),
            Part::Gravel => ("กรวดกรุ", "Gravel pack"),
            Part::Bentonite => ("ดินเหนียวผนึก", "Bentonite seal"),
            Part::Cement => ("ซีเมนต์ผนึก", "Cement grout"),
        }
    }
}

/// How the parts are filled, in the order they are drawn: outside the pipe, the pipe, its water.
fn part_look() -> [(&'static str, &'static str, Option<Value>); 6] {
    let slots = "<path d='M1 1.5H11' stroke='#263238' stroke-width='1.1'/>";
    let stones = "<circle cx='3' cy='3' r='1.5' fill='none' stroke='#6D4C1F' stroke-width='0.8'/><circle cx='8' cy='7.5' r='1.7' fill='none' stroke='#6D4C1F' stroke-width='0.8'/>";
    let hatch = "<path d='M0 6L6 0' stroke='#4E342E' stroke-width='0.9'/>";
    [
        ("cement", "#BDBDBD", None),
        ("bentonite", "#A58B6F", Some(tiled(6, 6, hatch))),
        ("gravel", "#F4DDAF", Some(tiled(11, 10, stones))),
        ("casing", "#FFFFFF", None),
        ("water", "#BBDEFB", None),
        ("screen", "#90CAF9", Some(tiled(12, 4, slots))),
    ]
}

struct Bed {
    from: f64,
    to: f64,
    name: String,
}

/// One geophysical curve: its field's name, its readings by depth.
struct Curve {
    name: String,
    readings: Vec<(f64, f64)>,
}

/// What is known of one well.
struct Well {
    id: String,
    place: Option<Coord>,
    top: Option<f64>,
    water: Option<f64>,
    beds: Vec<Bed>,
    gamma: Option<Curve>,
    resistivity: Vec<Curve>,
    parts: Vec<(f64, f64, Part)>,
}

impl Well {
    fn depth(&self) -> f64 {
        let curves = self.gamma.iter().chain(&self.resistivity).flat_map(|c| &c.readings).map(|r| r.0);
        self.beds.iter().map(|b| b.to).chain(self.parts.iter().map(|p| p.1)).chain(curves).fold(0.0, f64::max)
    }
}

/// The rows of a table of intervals for one well: from, to and what is there, by depth.
fn intervals(d: &Dataset, fields: [usize; 4], well: &str) -> Vec<Bed> {
    let [id, from, to, what] = fields;
    let mut out: Vec<Bed> = (0..d.features.len())
        .filter(|r| text_of(d, *r, id).is_some_and(|w| w == well))
        .filter_map(|r| {
            let (from, to) = (number(d, r, from)?, number(d, r, to)?);
            (from >= 0.0 && to > from).then_some(())?;
            Some(Bed { from, to, name: text_of(d, r, what)? })
        })
        .collect();
    out.sort_by(|a, b| a.from.total_cmp(&b.from));
    out
}

/// The table `p` names under `key`, else the first with fields of the usual names `last` and an ID,
/// a from and a to; with those fields.
pub(super) fn interval_table(s: &Session, p: &Value, key: &str, last: (&str, &[&str])) -> Result<Option<(Dataset, [usize; 4])>, String> {
    let keys = [format!("{key}Id"), format!("{key}From"), format!("{key}To"), format!("{key}{}", last.0)];
    let names = [ID, FROM, TO, last.1];
    let tables = || s.project.tables.iter().map(|t| &**t).chain(s.project.maps.iter().flat_map(|m| &m.layers).map(|l| &l.dataset));
    if let Some(n) = ps(p, key).map(str::trim).filter(|n| !n.is_empty()) {
        let d = tables().find(|t| t.name.eq_ignore_ascii_case(n)).ok_or_else(|| format!("no table '{n}'"))?;
        let mut found = [0; 4];
        for ((slot, k), names) in found.iter_mut().zip(&keys).zip(names) {
            *slot = field(d, p, k, names)?.ok_or_else(|| format!("'{n}' needs {k}, a field of it"))?;
        }
        return Ok(Some((d.clone(), found)));
    }
    Ok(tables().find_map(|d| {
        let [a, b, c, e] = names.map(|n| usual(d, n));
        Some((d.clone(), [a?, b?, c?, e?]))
    }))
}

/// The texts' heights moved apart to `gap`, in their order, within `low..=high` where they fit.
pub(super) fn spread(at: &[f64], gap: f64, low: f64, high: f64) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::with_capacity(at.len());
    for y in at {
        out.push(out.last().map_or(y.max(low), |last| y.max(last + gap)));
    }
    let mut limit = high;
    for y in out.iter_mut().rev() {
        *y = y.min(limit);
        limit = *y - gap;
    }
    out
}

/// A curve's readings evened out to one for each `bin` metres, broken where it has a gap.
pub(super) fn evened(readings: &[(f64, f64)], bin: f64) -> Vec<Vec<(f64, f64)>> {
    let gap = rustgis_data::welllog::gap_over(readings.iter().map(|r| r.0)).max(bin * 4.0).max(1.5);
    let mut bins: BTreeMap<i64, (f64, f64, f64)> = BTreeMap::new();
    for (d, v) in readings {
        let b = bins.entry((d / bin).floor() as i64).or_default();
        *b = (b.0 + d, b.1 + v, b.2 + 1.0);
    }
    let mut lines: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut last = None;
    for (d, v, n) in bins.into_values() {
        let point = (d / n, v / n);
        match (lines.last_mut(), last) {
            (Some(line), Some(before)) if point.0 - before <= gap => line.push(point),
            _ => lines.push(vec![point]),
        }
        last = Some(point.0);
    }
    lines.retain(|l| l.len() > 1);
    lines
}

/// A round end for a scale from 0 that holds nearly all of the readings: spikes, and the loud ones
/// at the casing, run off it.
fn scale_end(curves: &[&Curve]) -> f64 {
    let mut all: Vec<f64> = curves.iter().flat_map(|c| &c.readings).map(|r| r.1).collect();
    all.sort_by(f64::total_cmp);
    let most = all.get(all.len().saturating_sub(1) * 98 / 100).copied().unwrap_or(1.0).max(1e-3);
    let s = step(most, 5.0);
    (most * 1.05 / s).ceil() * s
}

/// The layer of wells `p` names, else the active one or the first there is.
pub(super) fn wells_layer<'a>(s: &'a Session, p: &Value) -> Result<&'a rustgis_map::Layer, String> {
    let named = ps(p, "wells").map(str::trim).filter(|n| !n.is_empty());
    let layers = || s.project.maps.iter().flat_map(|m| &m.layers);
    Ok(match named {
        Some(n) => layers().find(|l| l.name.eq_ignore_ascii_case(n)).ok_or_else(|| format!("no layer '{n}'"))?,
        None => s
            .active_layer
            .and_then(|id| s.map().layer(id))
            .filter(|l| is_wells(&l.dataset))
            .or_else(|| layers().find(|l| is_wells(&l.dataset)))
            .ok_or("the project has no point layer with a field of well IDs")?,
    })
}

/// Well Sheet: a page for each well asked for.
pub(crate) fn well_sheet(s: &mut Session, p: &Value) -> CmdResult {
    let thai = match ps(p, "language").unwrap_or("th") {
        "th" => true,
        "en" => false,
        l => return Err(format!("unknown language '{l}' (th, en)")),
    };
    let layer = wells_layer(s, p)?;
    let d = layer.dataset.clone();
    let id = field(&d, p, "wellsId", ID)?.ok_or_else(|| format!("'{}' needs wellsId, its field of the wells' IDs", d.name))?;
    let (top, water) = (field(&d, p, "wellsTop", TOP)?, field(&d, p, "wellsWater", WATER)?);
    let beds = interval_table(s, p, "logs", ("Unit", UNIT))?;
    let build = interval_table(s, p, "build", ("Part", PART))?;
    let curves: Vec<Dataset> = match ps(p, "curves").map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => {
            let t = s.project.tables.iter().map(|t| &**t).find(|t| t.name.eq_ignore_ascii_case(n));
            let t = t.ok_or_else(|| format!("no table '{n}'"))?;
            if !rustgis_data::welllog::is_log_table(t) {
                return Err(format!("'{n}' isn't a well log: its first fields are not WELL and DEPTH_M"));
            }
            vec![t.clone()]
        }
        None => {
            let logs: Vec<&Dataset> = s.project.tables.iter().map(|t| &**t).filter(|t| rustgis_data::welllog::is_log_table(t)).collect();
            // Joined, they are without what the probe sent when it had lost its signal.
            match logs.iter().find(|t| t.name == "Well_Logs") {
                Some(t) => vec![(*t).clone()],
                None if logs.is_empty() => Vec::new(),
                None => vec![rustgis_data::welllog::join(&logs, "Well_Logs").0],
            }
        }
    };
    let resistivities: Vec<String> = match p.get("resistivity") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(f)) => vec![f.clone()],
        Some(Value::Array(a)) if a.len() <= 2 => {
            a.iter().map(|f| f.as_str().map(str::to_string).ok_or("resistivity is a field or a list of two")).collect::<Result<_, _>>()?
        }
        Some(_) => return Err("resistivity is a field or a list of two".into()),
    };
    if let Some(t) = curves.first() {
        for f in resistivities.iter().map(String::as_str).chain(ps(p, "gamma")) {
            t.field_index(f).ok_or_else(|| format!("'{}' has no field '{f}'", t.name))?;
        }
    }

    let known: Vec<(String, usize)> = (0..d.features.len()).filter_map(|r| Some((text_of(&d, r, id)?, r))).collect();
    let find = |w: &str| known.iter().find(|k| k.0 == w).cloned().ok_or_else(|| format!("'{}' has no well '{w}'", d.name));
    let mut asked: Vec<(String, usize)> = match p.get("well") {
        None | Some(Value::Null) => {
            let picked: Vec<_> = known.iter().filter(|k| layer.selection.contains(&k.1)).cloned().collect();
            if picked.is_empty() { known.clone() } else { picked }
        }
        Some(Value::String(w)) => vec![find(w)?],
        Some(Value::Array(a)) => a
            .iter()
            .map(|w| w.as_str().ok_or_else(|| "well is an ID or a list of them".to_string()).and_then(find))
            .collect::<Result<_, _>>()?,
        Some(_) => return Err("well is an ID or a list of them".into()),
    };
    let mut seen = std::collections::BTreeSet::new();
    asked.retain(|a| seen.insert(a.0.clone()));

    let placed = d.in_lonlat()?;
    let mut unknown = std::collections::BTreeSet::new();
    let mut wells = Vec::new();
    let mut empty = Vec::new();
    for (name, row) in asked {
        let read = |f: &str| -> Option<Curve> {
            let t = curves.first()?;
            let f = t.fields.iter().position(|x| x.name.eq_ignore_ascii_case(f))?;
            let readings: Vec<(f64, f64)> = (0..t.features.len())
                .filter(|r| text_of(t, *r, 0).is_some_and(|w| w == name))
                .filter_map(|r| Some((number(t, r, 1)?, number(t, r, f)?)))
                .filter(|r| r.0 >= 0.0)
                .collect();
            (readings.len() > 1).then(|| Curve { name: t.fields.get(f).map(|f| f.name.clone()).unwrap_or_default(), readings })
        };
        let resistivity = if resistivities.is_empty() {
            RESISTIVITY.iter().filter_map(|f| read(f)).take(2).collect()
        } else {
            resistivities.iter().filter_map(|f| read(f)).collect()
        };
        let mut parts = Vec::new();
        for b in build.as_ref().map(|(t, f)| intervals(t, *f, &name)).unwrap_or_default() {
            match Part::of(&b.name) {
                Some(part) => parts.push((b.from, b.to, part)),
                None => {
                    unknown.insert(format!("'{}'", b.name));
                }
            }
        }
        let place = match placed.features.geometry(row) {
            Some(Geometry::Point(c)) => Some(*c),
            _ => None,
        };
        let w = Well {
            place,
            top: top.and_then(|f| number(&d, row, f)),
            water: water.and_then(|f| number(&d, row, f)).filter(|v| *v >= 0.0),
            beds: beds.as_ref().map(|(t, f)| intervals(t, *f, &name)).unwrap_or_default(),
            gamma: ps(p, "gamma").map_or_else(|| GAMMA.iter().find_map(|f| read(f)), read),
            resistivity,
            parts,
            id: name,
        };
        if w.depth() > 0.0 { wells.push(w) } else { empty.push(w.id) }
    }
    if wells.is_empty() {
        return Err("no beds, geophysical logs or construction were found for the wells: give logs, curves or build".into());
    }
    if wells.len() > MOST {
        return Err(format!("{} wells: at most {MOST} sheets are made at once; select some, or give well", wells.len()));
    }
    if s.project.layouts.len() + wells.len() > crate::project::MAX_LAYOUTS {
        return Err(format!("a project holds at most {} layouts; remove some first", crate::project::MAX_LAYOUTS));
    }
    let (here, active) = (s.project.active_map, s.active_layer);
    let mut made = Vec::new();
    let mut plain = std::collections::BTreeSet::new();
    for w in &wells {
        let (index, name, scale, unpatterned) = one(s, p, w, thai)?;
        plain.extend(unpatterned);
        made.push(json!({"layout": index, "name": name, "well": w.id, "scale": scale}));
    }
    (s.project.active_map, s.active_layer) = (here, active);
    if !empty.is_empty() {
        s.notify(format!("No sheet for {}: nothing is logged for them", empty.join(", ")), false);
    }
    let joined = |set: std::collections::BTreeSet<String>| set.into_iter().collect::<Vec<_>>().join(", ");
    if !plain.is_empty() {
        s.notify(format!("No rock pattern is known for {}: drawn in its colour alone (Symbology › Fills adds one)", joined(plain)), false);
    }
    if !unknown.is_empty() {
        s.notify(
            format!("Left out of the construction, as no part it draws: {} (casing, screen, gravel, bentonite, cement)", joined(unknown)),
            false,
        );
    }
    Ok(json!({"sheets": made}))
}

/// The columns across the sheet, in millimetres of an A4 page: depth, beds, their description,
/// gamma ray, resistivity and construction.
const COLUMNS: [f64; 6] = [13.0, 19.0, 54.0, 31.0, 31.0, 38.0];
/// Over and under the log, within its frame.
const CLEAR: f64 = 4.0;

/// Draws one well on a map of its own and lays its sheet out. The layout's index and name, its
/// scale, and the units no pattern is known for.
fn one(s: &mut Session, p: &Value, well: &Well, thai: bool) -> Result<(usize, String, f64, Vec<String>), String> {
    let say = |th: &str, en: &str| if thai { th.to_string() } else { en.to_string() };
    let given = |k: &str| ps(p, k).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let (w, h) = (210.0, 297.0);
    let edge = 8.0;
    let (ix, iw) = (edge + 4.0, w - 2.0 * (edge + 4.0));
    let (ly, foot) = (66.0, 40.0);
    let depth = well.depth();
    let dz = step(depth, 14.0);
    let room = h - edge - foot - 3.0 - ly - 2.0 * CLEAR;
    let scale = round_scale(depth / (room / 1000.0));
    let lh = depth * 1000.0 / scale + 2.0 * CLEAR;
    // From millimetres across the page and metres down the well.
    let across = |x: f64| x * scale / 1000.0;
    let at = |x: f64, d: f64| Coord::new(across(x), -d);
    let mut edges = [0.0; 7];
    for (i, c) in COLUMNS.iter().enumerate() {
        edges[i + 1] = edges[i] + c;
    }
    let [_, x_beds, x_text, x_gamma, x_res, x_build, x_end] = edges;

    let base = format!("{}_Log", well.id);
    let on_paper = |m: &Map| m.projection == Projection::Engineering;
    match s.project.maps.iter().position(|m| m.name == base && on_paper(m)) {
        Some(i) => s.project.active_map = i,
        None => {
            s.run("map.new", &json!({"name": base}))?;
            s.map_mut().set_projection(Projection::Engineering);
        }
    }
    let drawing = s.map().name.clone();
    let layer = |suffix: &str, gt, f: &str| dataset(format!("{}_{suffix}", well.id), gt, Some(Crs::Engineering), &[f]);
    let ring =
        |x0: f64, x1: f64, a: f64, b: f64| Geometry::Polygon(vec![vec![vec![at(x0, a), at(x1, a), at(x1, b), at(x0, b), at(x0, a)]]]);
    let mut units = layer("Beds", GeometryType::Polygon, "UNIT");
    let mut parts = layer("Construction", GeometryType::Polygon, "KIND");
    let mut curves = layer("Curves", GeometryType::Polyline, "KIND");
    let mut frame = layer("Frame", GeometryType::Polyline, "KIND");
    let mut texts = dataset(format!("{}_Texts", well.id), GeometryType::Point, Some(Crs::Engineering), &["KIND", "TEXT"]);
    let draw = |d: &mut Dataset, kind: &str, line: Vec<Coord>| {
        d.push_next(Some(Geometry::Line(vec![line])), vec![Cell::Text(kind.into())]);
    };
    let write = |d: &mut Dataset, kind: &str, at: Coord, text: String| {
        d.push_next(Some(Geometry::Point(at)), vec![Cell::Text(kind.into()), Cell::Text(text)]);
    };
    let metres = say("ม.", "m");
    let clear = CLEAR * scale / 1000.0;

    // Depths, and lines across the curves at them.
    for i in 0..=(depth / dz + 1e-9).floor() as i64 {
        let d = i as f64 * dz;
        draw(&mut frame, "tick", vec![at(x_beds - 1.8, d), at(x_beds, d)]);
        write(&mut texts, "depth", at(x_beds - 2.2, d), format!("{}", (d * 1e6).round() / 1e6));
        draw(&mut frame, "grid", vec![at(x_gamma, d), at(x_build, d)]);
    }
    for x in [x_beds, x_text, x_gamma, x_res, x_build] {
        draw(&mut frame, "column", vec![at(x, -clear), at(x, depth + clear)]);
    }

    // The beds, each named beside it, where there is room.
    let mm = scale / 1000.0;
    for b in &well.beds {
        units.push_next(Some(ring(x_beds, x_text, b.from, b.to)), vec![Cell::Text(b.name.clone())]);
        draw(&mut frame, "bed", vec![at(x_beds, b.to), at(x_text, b.to)]);
    }
    let middles: Vec<f64> = well.beds.iter().map(|b| (b.from + b.to) / 2.0).collect();
    for (b, y) in well.beds.iter().zip(spread(&middles, 4.3 * mm, 0.0, depth + clear * 0.5)) {
        let middle = (b.from + b.to) / 2.0;
        draw(&mut frame, "leader", vec![at(x_text, middle), at(x_text + 3.0, y), at(x_text + 4.0, y)]);
        write(&mut texts, "bed", at(x_text + 4.5, y), format!("{:.1}–{:.1} {metres}  {}", b.from, b.to, b.name));
    }

    // The curves, each across its column from 0.
    let mut ends = Vec::new();
    let gamma: Vec<&Curve> = well.gamma.iter().collect();
    let resistivity: Vec<&Curve> = well.resistivity.iter().collect();
    for (set, x, width, kinds) in [(&gamma, x_gamma, COLUMNS[3], ["gamma", "gamma"]), (&resistivity, x_res, COLUMNS[4], ["short", "long"])]
    {
        let end = scale_end(set);
        ends.push(end);
        if set.is_empty() {
            write(&mut texts, "none", at(x + width / 2.0, depth / 2.0), say("ไม่มีข้อมูล", "No data"));
        }
        for q in 1..4 {
            let at_x = x + width * f64::from(q) / 4.0;
            draw(&mut frame, "grid", vec![at(at_x, 0.0), at(at_x, depth)]);
        }
        for (c, kind) in set.iter().zip(kinds) {
            for line in evened(&c.readings, 0.3 * mm) {
                let line = line.into_iter().map(|(d, v)| at(x + width * (v / end).clamp(0.0, 1.0), d)).collect();
                draw(&mut curves, kind, line);
            }
        }
    }

    // The construction: the hole, what fills it round the pipe, the pipe and the water in it.
    let (hole, pipe) = ((x_build + 3.0, x_build + 15.0), (x_build + 6.5, x_build + 11.5));
    let put = |d: &mut Dataset, kind: &str, x: (f64, f64), a: f64, b: f64| {
        d.push_next(Some(ring(x.0, x.1, a, b)), vec![Cell::Text(kind.into())]);
    };
    let is_pipe = |part: Part| matches!(part, Part::Casing | Part::Screen);
    for (a, b, part) in well.parts.iter().filter(|x| !is_pipe(x.2)) {
        put(&mut parts, part.key(), (hole.0, pipe.0), *a, *b);
        put(&mut parts, part.key(), (pipe.1, hole.1), *a, *b);
    }
    for (a, b, part) in well.parts.iter().filter(|x| is_pipe(x.2)) {
        put(&mut parts, part.key(), pipe, *a, *b);
        if let Some(z) = well.water.filter(|z| *part == Part::Casing && z < b) {
            put(&mut parts, "water", pipe, z.max(*a), *b);
        }
        for x in [pipe.0, pipe.1] {
            draw(&mut frame, "wall", vec![at(x, *a), at(x, *b)]);
        }
    }
    if well.parts.is_empty() {
        write(&mut texts, "none", at((x_build + x_end) / 2.0, depth / 2.0), say("ไม่มีข้อมูล", "No data"));
    } else {
        let deepest = well.parts.iter().map(|x| x.1).fold(0.0, f64::max);
        for x in [hole.0, hole.1] {
            draw(&mut frame, "hole", vec![at(x, 0.0), at(x, deepest)]);
        }
        draw(&mut frame, "hole", vec![at(hole.0, deepest), at(hole.1, deepest)]);
        let mut named: Vec<(f64, f64, Part)> = well.parts.clone();
        named.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
        let middles: Vec<f64> = named.iter().map(|x| (x.0 + x.1) / 2.0).collect();
        for ((a, b, part), y) in named.iter().zip(spread(&middles, 8.2 * mm, 0.0, depth)) {
            let from = if is_pipe(*part) { pipe.1 - 1.0 } else { hole.1 - 1.0 };
            draw(&mut frame, "leader", vec![at(from, (a + b) / 2.0), at(hole.1 + 1.5, y), at(hole.1 + 2.2, y)]);
            let (th, en) = part.name();
            write(&mut texts, "part", at(hole.1 + 2.6, y), format!("{}¦{a:.1}–{b:.1}", say(th, en)));
        }
    }
    if let Some(z) = well.water.filter(|z| *z <= depth) {
        let x = if well.parts.is_empty() { hole.0 + 3.0 } else { x_build + 1.4 };
        draw(&mut curves, "level", vec![at(x_build, z), at(hole.1, z)]);
        let top = |dx: f64, up: f64| at(x + dx, z - up * mm);
        draw(&mut frame, "mark", vec![top(0.0, 0.0), top(-1.1, 1.8), top(1.1, 1.8), top(0.0, 0.0)]);
        draw(&mut frame, "mark", vec![top(-0.7, -0.6), top(0.7, -0.6)]);
    }

    let beds = put_layer(s, units)?;
    let unpatterned = if well.beds.is_empty() { Vec::new() } else { style_units(s, beds)? };
    s.run("layer.outline", &json!({"layer": beds, "width": 0}))?;
    let there: Vec<&str> =
        well.parts.iter().map(|x| x.2.key()).chain(parts.features.len().checked_sub(1).and(well.water.map(|_| "water"))).collect();
    let built = put_layer(s, parts)?;
    if !well.parts.is_empty() {
        s.run("layer.symbology", &json!({"layer": built, "type": "unique", "field": "KIND"}))?;
        for (key, color, fills) in part_look().into_iter().filter(|x| there.contains(&x.0)) {
            let label = [Part::Casing, Part::Screen, Part::Gravel, Part::Bentonite, Part::Cement].into_iter().find(|x| x.key() == key);
            let (th, en) = label.map_or(("น้ำในบ่อ", "Water in the well"), Part::name);
            s.run("layer.classStyle", &json!({"layer": built, "value": key, "color": format!("{color}FF"), "label": say(th, en)}))?;
            if let Some(fills) = fills {
                s.run("layer.fillLayers", &json!({"layer": built, "value": key, "fills": fills}))?;
            }
        }
        order(s, built, |v| part_look().iter().position(|x| x.0 == v).map_or(f64::MAX, |i| i as f64));
        s.run("layer.outline", &json!({"layer": built, "color": "#5D4037", "width": 0.5}))?;
    }
    let frame = put_layer(s, frame)?;
    style_lines(
        s,
        frame,
        &[
            ("grid", "#3A2C2230", 0.7, None, ""),
            ("leader", "#75757599", 0.7, None, ""),
            ("bed", "#3A2C22", 1.0, None, ""),
            ("column", "#1A1A1A", 0.8, None, ""),
            ("tick", "#1A1A1A", 0.9, None, ""),
            ("hole", "#3A2C22", 1.2, None, ""),
            ("wall", "#1A1A1A", 1.8, None, ""),
            ("mark", "#0D47A1", 1.3, None, ""),
        ],
    )?;
    let named = |c: &[&Curve], i: usize| c.get(i).map(|c| c.name.clone()).unwrap_or_default();
    let gamma_name = say("แกมมา", "Gamma ray");
    let res_name = |i: usize| format!("{} ({})", say("ความต้านทาน", "Resistivity"), named(&resistivity, i));
    let curves = put_layer(s, curves)?;
    style_lines(
        s,
        curves,
        &[
            ("gamma", "#2E7D32", 1.3, None, &gamma_name),
            ("short", "#C62828", 1.3, None, &res_name(0)),
            ("long", "#6A1B9A", 1.2, Some([5.0, 2.5]), &res_name(1)),
            ("level", "#1565C0", 1.6, Some([5.0, 3.0]), &say("ระดับน้ำ", "Water level")),
        ],
    )?;
    let texts = put_layer(s, texts)?;
    let (ink, grey) = (Rgba::rgb(0x1A, 0x1A, 0x1A), Rgba::rgb(0x75, 0x75, 0x75));
    let pt = |v: f64| (v * 96.0 / 72.0) as f32;
    style_texts(
        s,
        texts,
        &[
            ("depth", pt(7.5), ink, false, LabelPlacement::Left),
            ("bed", pt(7.2), ink, false, LabelPlacement::Right),
            ("part", pt(6.6), ink, false, LabelPlacement::Right),
            ("none", pt(8.0), grey, false, LabelPlacement::Center),
        ],
    );
    s.run("layer.color", &json!({"layer": texts, "color": "#00000000"}))?;
    s.run("layer.outline", &json!({"layer": texts, "color": "#00000000", "width": 0}))?;

    // The page.
    let middle = at(iw / 2.0, depth / 2.0);
    let middle = s.map().to_lonlat(middle).ok_or("the well is too deep to draw")?;
    let (sheet, cut) = unique_name(s, "Well Sheet", "the well", &format!("{} {}", say("บ่อ", "Well"), well.id));
    let mut l = Layout::new(sheet.clone(), w, h);
    let clear_fill = Rgba::new(0, 0, 0, 0);
    l.add("Neatline", (edge, edge, w - 2.0 * edge, h - 2.0 * edge), pub_box(clear_fill, ink, 1.4));
    let title = given("title").unwrap_or_else(|| say("แผ่นข้อมูลหลุมเจาะและบ่อน้ำบาดาล", "Borehole and Well Record"));
    l.add("Title", (ix, edge + 2.0, iw, 9.0), thai_text(title, 16.0, true, TextAlign::Center));
    l.add("Well", (ix, edge + 10.5, iw, 8.0), thai_text(well.id.clone(), 14.0, true, TextAlign::Center));

    // Its particulars, in cells.
    let none = || "–".to_string();
    let screens: Vec<String> = well.parts.iter().filter(|x| x.2 == Part::Screen).map(|(a, b, _)| format!("{a:.1}–{b:.1}")).collect();
    let cells = [
        (say("พิกัด (ละติจูด, ลองจิจูด)", "Latitude, longitude"), well.place.map_or_else(none, |c| format!("{:.5}, {:.5}", c.y, c.x))),
        (say("ระดับปากบ่อ (รทก.)", "Wellhead height (msl)"), well.top.map_or_else(none, |t| format!("{t:+.1} {metres}"))),
        (say("ความลึก", "Depth"), format!("{depth:.1} {metres}")),
        (say("ระดับน้ำจากปากบ่อ", "Depth to water"), well.water.map_or_else(none, |z| format!("{z:.1} {metres}"))),
        (say("ระดับน้ำ (รทก.)", "Water level (msl)"), well.top.zip(well.water).map_or_else(none, |(t, z)| format!("{:+.1} {metres}", t - z))),
        (
            say("ช่วงท่อกรอง", "Screened"),
            match screens.len() {
                0 => none(),
                1..=2 => format!("{} {metres}", screens.join(", ")),
                n => {
                    let all: f64 = well.parts.iter().filter(|x| x.2 == Part::Screen).map(|x| x.1 - x.0).sum();
                    if thai { format!("{n} ช่วง รวม {all:.1} ม.") } else { format!("{n} screens, {all:.1} m") }
                }
            },
        ),
    ];
    let (cw, ch, cy) = (iw / 3.0, 10.5, edge + 20.0);
    for (i, (head, value)) in cells.into_iter().enumerate() {
        let (x, y) = (ix + cw * (i % 3) as f64, cy + ch * (i / 3) as f64);
        l.add(format!("Cell {}", i + 1), (x, y, cw, ch), pub_box(clear_fill, ink, 0.5));
        l.add(format!("Cell {} Name", i + 1), (x + 1.5, y + 0.4, cw - 3.0, 4.5), thai_text(head, 7.5, false, TextAlign::Left));
        l.add(format!("Cell {} Value", i + 1), (x + 1.5, y + 4.4, cw - 3.0, 5.8), thai_text(value, 9.5, true, TextAlign::Left));
    }

    // The columns' heads: what they show and, for the curves, their scales.
    let hy = cy + 2.0 * ch + 2.0;
    let hh = ly - hy;
    let scaled = |i: usize| ends.get(i).map(|e| commas_or(*e)).unwrap_or_default();
    let heads = [
        (say("ความลึก\n(ม.)", "Depth\n(m)"), None),
        (say("ชั้นดิน\nและหิน", "Beds"), None),
        (say("คำอธิบายชั้นดินและหิน", "Description"), None),
        (say("แกมมา (API)", "Gamma ray (API)"), (!gamma.is_empty()).then(|| scaled(0))),
        (say("ความต้านทาน\n(โอห์ม-เมตร)", "Resistivity\n(ohm-m)"), (!resistivity.is_empty()).then(|| scaled(1))),
        (say("แบบก่อสร้างบ่อ (ม.)", "Construction (m)"), None),
    ];
    for (i, (head, end)) in heads.into_iter().enumerate() {
        let (x, cw) = (ix + edges[i], COLUMNS[i]);
        l.add(format!("Column {}", i + 1), (x, hy, cw, hh), pub_box(Rgba::rgb(0xEC, 0xEF, 0xF1), ink, 0.6));
        let rows = if head.contains('\n') { 8.4 } else { 4.4 };
        let up = if end.is_some() { 0.3 } else { (hh - rows) / 2.0 };
        l.add(format!("Column {} Head", i + 1), (x + 0.5, hy + up, cw - 1.0, rows), thai_text(head, 8.0, true, TextAlign::Center));
        if let Some(end) = end {
            let y = hy + hh - 3.9;
            l.add(format!("Column {} Start", i + 1), (x + 0.8, y, 10.0, 3.8), thai_text("0", 7.0, false, TextAlign::Left));
            l.add(format!("Column {} End", i + 1), (x + cw - 14.8, y, 14.0, 3.8), thai_text(end, 7.0, false, TextAlign::Right));
        }
    }
    let mut kind = frame_kind(s, &drawing, iw, FrameShape::Rectangle);
    if let ElementKind::MapFrame { scale: sc, border_width, border_color, hide_graticule, center, bearing, pitch, .. } = &mut kind {
        (*sc, *border_width, *border_color, *hide_graticule) = (scale, 0.8, ink, true);
        (*center, *bearing, *pitch) = (middle, 0.0, 0.0);
    }
    let main = l.add("Log", (ix, ly, iw, lh), kind);

    // Under it, the legend and what the sheet is made from.
    let by = ly + lh + 2.5;
    let bh = h - edge - 3.0 - by;
    let lw = iw * 0.64;
    let nx = ix + lw + 2.5;
    let nw = iw - lw - 2.5;
    for (name, x, w, head) in [("Legend", ix, lw, say("คำอธิบายสัญลักษณ์", "Legend")), ("Notes", nx, nw, say("ข้อมูลประกอบ", "About the sheet"))]
    {
        l.add(format!("{name} Box"), (x, by, w, bh), pub_box(clear_fill, ink, 0.6));
        l.add(format!("{name} Heading"), (x + 2.0, by + 0.6, w - 4.0, 5.0), thai_text(head, 9.0, true, TextAlign::Center));
    }
    let of = |suffix: &str| format!("{}_{suffix}", well.id);
    let mut look = LegendLook::default();
    look.set_name(&of("Beds"), &say("ชนิดดินและหิน", "Soil and rock"));
    look.set_name(&of("Construction"), &say("แบบก่อสร้างบ่อ", "Construction"));
    look.set_name(&of("Curves"), &say("เส้นกราฟและระดับ", "Curves and levels"));
    for t in [&mut look.title, &mut look.layer, &mut look.label] {
        t.font_name = Some(THAI_FONT.into());
    }
    (look.layer.bold, look.layer.size, look.label.size) = (true, 8.5, 8.0);
    (look.patch_width, look.patch_height) = (22.0, 11.0);
    look.line_patch = rustgis_map::layout::LinePatch::Straight;
    l.add(
        "Legend",
        (ix + 2.0, by + 6.0, lw - 4.0, bh - 7.0),
        ElementKind::Legend {
            frame: main,
            title: String::new(),
            all_classes: false,
            hide_other: true,
            show_no_data: false,
            exclude: vec![of("Frame"), of("Texts")],
            layer_order: vec![of("Beds"), of("Construction"), of("Curves")],
            column_breaks: vec![of("Construction"), of("Curves")],
            look: Box::new(look),
            columns: 3,
            labels: Default::default(),
            color: None,
            text_size: rustgis_map::layout::LEGEND_TEXT_PT,
            fit: LegendFit::AdjustSize,
            show_layer_names: LayerNames::Shown,
            class_labels: Default::default(),
            hidden_classes: Default::default(),
            show_counts: Default::default(),
            subtitle: Default::default(),
            sizes: Default::default(),
            patches: Default::default(),
            headings: Default::default(),
            class_details: Default::default(),
            one_row: false,
            wrap_width: None,
            halo: Default::default(),
        },
    );
    let mut notes = vec![
        format!("{} 1:{}", say("มาตราส่วนแนวตั้ง", "Vertical scale"), commas(scale)),
        say("ความกว้างของบ่อไม่ได้วาดตามมาตราส่วน", "The well's width is not to scale"),
        format!("{}: {}", say("ที่มาของข้อมูล", "Sources"), given("sources").unwrap_or_else(|| say("(แหล่งข้อมูล)", "(sources)"))),
        format!("{}: {}", say("จัดทำโดย", "Prepared by"), given("author").unwrap_or_else(|| say("(ชื่อผู้จัดทำ)", "(name)"))),
        format!("{}: {}", say("วันที่", "Date"), if thai { "{thaidate}" } else { "{date}" }),
    ];
    notes.extend(given("note"));
    let face = rustgis_render::layout::TextFace { font_name: Some(THAI_FONT), aligned: true, ..Default::default() };
    let notes = rustgis_render::layout::wrap_text(&notes.join("\n"), nw - 4.0, 8.0, face);
    l.add("Notes", (nx + 2.0, by + 6.5, nw - 4.0, bh - 7.5), thai_text(notes, 8.0, false, TextAlign::Left));
    s.project.layouts.push(l);
    let index = s.project.layouts.len() - 1;
    s.active_layout = Some(index);
    if let Some(cut) = cut {
        s.notify(cut, false);
    }
    Ok((index, sheet, scale, unpatterned))
}

/// A scale's end: with commas, or its decimals when it is small.
fn commas_or(n: f64) -> String {
    if n >= 10.0 { commas(n) } else { format!("{}", (n * 1e3).round() / 1e3) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_told_by_its_name_in_thai_or_english() {
        for (name, part) in [
            ("ท่อกรุ", Part::Casing),
            ("Sump", Part::Casing),
            ("ท่อกรอง", Part::Screen),
            ("กรวดกรุ", Part::Gravel),
            ("Bentonite seal", Part::Bentonite),
            ("ซีเมนต์", Part::Cement),
        ] {
            assert_eq!(Part::of(name), Some(part), "{name}");
        }
        assert_eq!(Part::of("ปั๊ม"), None);
    }

    #[test]
    fn texts_are_moved_apart_and_stay_on_the_page() {
        assert_eq!(spread(&[1.0, 2.0, 20.0], 5.0, 0.0, 100.0), [1.0, 6.0, 20.0]);
        assert_eq!(spread(&[90.0, 98.0, 99.0], 5.0, 0.0, 100.0), [90.0, 95.0, 100.0]);
    }

    #[test]
    fn a_curve_is_broken_where_it_has_a_gap() {
        let r: Vec<(f64, f64)> = (0..10).chain(40..50).map(|d| (f64::from(d) * 0.5, 1.0)).collect();
        assert_eq!(evened(&r, 0.5).iter().map(Vec::len).collect::<Vec<_>>(), [10, 10]);
        // Digitized by hand, its readings lie further apart, which is no gap.
        let r: Vec<(f64, f64)> = (0..20).map(|d| (f64::from(d) * 2.0, 1.0)).collect();
        assert_eq!(evened(&r, 0.5).len(), 1);
    }
}
