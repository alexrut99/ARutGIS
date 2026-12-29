//! Water levels through time (ARutGIS): the levels measured at the wells drawn as lines by date,
//! beside a map of where the water falls and where it rises.

use rustgis_analysis::trend::{Test, trend};
use rustgis_data::date::{civil_from_days, days_from_civil, days_in_month};
use rustgis_data::{Dataset, Date, Field, FieldType, Geometry, GeometryType, Value as Cell, ValueRef, raster::Crs};
use rustgis_map::Projection;
use rustgis_map::symbology::LabelPlacement;

use super::fence::{boxed, legend, location, zoom_location};
use super::section::{dataset, globe_map, put_layer, step, style_lines, style_texts, text_of};
use super::well::{ID, evened, field, number, spread, usual, wells_layer};
use super::*;

/// The most wells drawn as lines: more can't be told apart by colour.
const MOST: usize = 6;
const COLORS: [&str; MOST] = ["#257DE0", "#F47230", "#00B894", "#F2A600", "#EE7FAC", "#008A17"];

const DATE: &[&str] = &["DATE", "MEAS_DATE", "DATETIME", "DATE_TIME", "วันที่", "วันที่วัด"];
const DEPTH: &[&str] = &["WATER_DEPTH", "DEPTH_TO_WATER", "WATER_M", "SWL", "DTW", "ระดับน้ำ", "ความลึกระดับน้ำ"];
const HEIGHT: &[&str] = &["WATER_LEVEL", "WATER_ELEV", "HEAD_M", "GWL", "ระดับน้ำ_รทก"];

/// The fewest months with readings, and the fewest years between the first and the last, a trend
/// is told from.
const MONTHS: usize = 8;
const YEARS: f64 = 2.0;
const DAYS: f64 = 365.25;
/// The chance of a trend where there is none, below which one is said to be there.
const LEVEL: f64 = 0.05;

/// Whether the project has a table of water levels by date.
pub(crate) fn has_levels(s: &Session) -> bool {
    tables(s).any(is_levels)
}

fn tables(s: &Session) -> impl Iterator<Item = &Dataset> {
    s.project.tables.iter().map(|t| &**t).chain(s.project.maps.iter().flat_map(|m| &m.layers).map(|l| &l.dataset))
}

fn is_levels(d: &Dataset) -> bool {
    usual(d, ID).is_some() && usual(d, DATE).is_some() && (usual(d, DEPTH).is_some() || usual(d, HEIGHT).is_some())
}

/// A date's day, counted from 1970, and whether its year is of the Buddhist era. A text is year,
/// month and day, or day, month and year, as Thai tables write it.
fn day(v: ValueRef<'_>) -> Option<(i64, bool)> {
    let of = |y: i64, m: i64, d: i64| {
        let buddhist = y >= 2400;
        let y = if buddhist { y - 543 } else { y };
        ((1000..2400).contains(&y) && (1..=12).contains(&m) && (1..=days_in_month(y, m)).contains(&d))
            .then(|| (days_from_civil(y, m, d), buddhist))
    };
    let whole = |d: Date| {
        let (y, m, d) = d.ymd();
        of(y, m, d)
    };
    match v {
        ValueRef::Date(d) => whole(d),
        ValueRef::DateTime(t) => whole(t.date()),
        ValueRef::Text(t) => {
            let t = t.split(['T', ' ']).find(|w| !w.is_empty())?;
            let parts: Vec<i64> = t.split(['/', '-', '.']).map(|n| n.parse().ok()).collect::<Option<_>>()?;
            match parts.as_slice() {
                [y, m, d] if *y >= 1000 => of(*y, *m, *d),
                [d, m, y] => of(*y, *m, *d),
                _ => None,
            }
        }
        _ => None,
    }
}

/// What a well's water does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Falling,
    Rising,
    Unclear,
    Few,
}

impl State {
    const ALL: [State; 4] = [State::Falling, State::Rising, State::Unclear, State::Few];

    fn key(self) -> &'static str {
        match self {
            State::Falling => "falling",
            State::Rising => "rising",
            State::Unclear => "unclear",
            State::Few => "few",
        }
    }

    fn look(self) -> (&'static str, &'static str, &'static str) {
        match self {
            State::Falling => ("#D32F2F", "น้ำลดลง", "Falling"),
            State::Rising => ("#1E6FD0", "น้ำเพิ่มขึ้น", "Rising"),
            State::Unclear => ("#9E9E9E", "ไม่เห็นแนวโน้มชัดเจน", "No clear trend"),
            State::Few => ("#FFFFFF", "ข้อมูลน้อยเกินไป", "Too few readings"),
        }
    }
}

/// The means of the months with readings, at the mean of their days.
fn monthly(readings: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut months: BTreeMap<(i64, i64), (f64, f64, f64)> = BTreeMap::new();
    for (d, v) in readings {
        let (y, m, _) = civil_from_days(d.floor() as i64);
        let b = months.entry((y, m)).or_default();
        *b = (b.0 + d, b.1 + v, b.2 + 1.0);
    }
    months.into_values().map(|(d, v, n)| (d / n, v / n)).collect()
}

/// How a well's readings go: what its water does, the rise in metres a year (below 0 where it
/// falls), the chance of that with no trend, and the line's value at a day.
struct Fit {
    state: State,
    rise: f64,
    p: f64,
    slope: f64,
    intercept: f64,
}

/// The trend of a well's readings by day, `down` where they are depths to the water: Sen's slope
/// of the months' means, by Hamed and Rao's Mann-Kendall test.
fn fit(readings: &[(f64, f64)], down: bool) -> Option<Fit> {
    let months = monthly(readings);
    let long = months.first().zip(months.last()).is_some_and(|(a, b)| (b.0 - a.0) / DAYS >= YEARS);
    if months.len() < MONTHS || !long {
        return None;
    }
    let (t, y): (Vec<f64>, Vec<f64>) = months.into_iter().map(|(d, v)| (d / DAYS, v)).unzip();
    let f = trend(&t, &y, Test::HamedRao, LEVEL)?;
    let rise = if down { -f.slope } else { f.slope };
    let state = if f.p >= LEVEL || rise == 0.0 {
        State::Unclear
    } else if rise < 0.0 {
        State::Falling
    } else {
        State::Rising
    };
    Some(Fit { state, rise, p: f.p, slope: f.slope, intercept: f.intercept })
}

/// A well's readings, down the days, and their trend.
struct Series {
    id: String,
    place: Option<Coord>,
    readings: Vec<(f64, f64)>,
    fit: Option<Fit>,
}

impl Series {
    fn state(&self) -> State {
        self.fit.as_ref().map_or(State::Few, |f| f.state)
    }

    fn rise(&self) -> f64 {
        self.fit.as_ref().map_or(0.0, |f| f.rise)
    }
}

/// The days marked under a chart from `a` to `b`, each with its month or year, in the Buddhist
/// era where `thai`.
fn dates(a: f64, b: f64, thai: bool) -> Vec<(f64, String)> {
    let era = if thai { 543 } else { 0 };
    let month = |d: f64| {
        let (y, m, _) = civil_from_days(d.floor() as i64);
        (y + era) * 12 + m - 1
    };
    let (first, last) = (month(a), month(b) + 1);
    let every = [1, 2, 3, 6, 12, 24, 60, 120, 240, 600].into_iter().find(|n| (last - first) / n <= 11).unwrap_or(1200);
    (first.div_euclid(every)..=last.div_euclid(every))
        .map(|i| i * every)
        .filter_map(|n| {
            let (y, m) = (n.div_euclid(12), n.rem_euclid(12) + 1);
            let d = days_from_civil(y - era, m, 1) as f64;
            let label = if every >= 12 { format!("{y}") } else { format!("{m}/{y}") };
            (d >= a - 1e-9 && d <= b + 1e-9).then_some((d, label))
        })
        .collect()
}

/// Water Level Chart: the levels of up to six wells by date, and the trend of every well on a map.
pub(crate) fn levels_sheet(s: &mut Session, p: &Value) -> CmdResult {
    let thai = match ps(p, "language").unwrap_or("th") {
        "th" => true,
        "en" => false,
        l => return Err(format!("unknown language '{l}' (th, en)")),
    };
    let say = |th: &str, en: &str| if thai { th.to_string() } else { en.to_string() };
    let given = |k: &str| ps(p, k).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let layer = wells_layer(s, p)?;
    let (d, picked) = (layer.dataset.clone(), layer.selection.clone());
    let id = field(&d, p, "wellsId", ID)?.ok_or_else(|| format!("'{}' needs wellsId, its field of the wells' IDs", d.name))?;
    let table = match given("levels") {
        Some(n) => tables(s).find(|t| t.name.eq_ignore_ascii_case(&n)).ok_or_else(|| format!("no table '{n}'"))?,
        None => tables(s)
            .find(|t| is_levels(t))
            .ok_or("the project has no table of water levels: give levels, with a well's ID, a date and a level in each row")?,
    }
    .clone();
    let need = |k: &str, names: &[&str]| field(&table, p, k, names)?.ok_or_else(|| format!("'{}' needs {k}, a field of it", table.name));
    let (row_id, date) = (need("levelsId", ID)?, need("levelsDate", DATE)?);
    // Depths to the water, else its heights above sea level.
    let (level, down) = match (given("levelsDepth"), given("levelsHeight")) {
        (Some(_), Some(_)) => return Err("give levelsDepth or levelsHeight, not both".into()),
        (None, Some(_)) => (need("levelsHeight", HEIGHT)?, false),
        (None, None) if usual(&table, DEPTH).is_none() => (need("levelsHeight", HEIGHT)?, false),
        _ => (need("levelsDepth", DEPTH)?, true),
    };

    let mut read: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    let (mut undated, mut empty, mut buddhist) = (0usize, 0usize, false);
    for r in 0..table.features.len() {
        let (Some(w), Some(v)) = (text_of(&table, r, row_id), number(&table, r, level)) else {
            empty += 1;
            continue;
        };
        let Some((at, era)) = day(table.value(r, date)) else {
            undated += 1;
            continue;
        };
        buddhist |= era;
        read.entry(w).or_default().push((at as f64, v));
    }
    let placed = d.in_lonlat()?;
    let mut all: Vec<Series> = Vec::new();
    let mut chosen: Vec<String> = Vec::new();
    let mut unread = Vec::new();
    for r in 0..d.features.len() {
        let Some(name) = text_of(&d, r, id) else { continue };
        if picked.contains(&r) && !chosen.contains(&name) {
            chosen.push(name.clone());
        }
        if all.iter().any(|w| w.id == name) || unread.contains(&name) {
            continue;
        }
        let Some(mut readings) = read.remove(&name) else {
            unread.push(name);
            continue;
        };
        readings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let place = match placed.features.geometry(r) {
            Some(Geometry::Point(c)) => Some(*c),
            _ => None,
        };
        let fit = fit(&readings, down);
        all.push(Series { id: name, place, readings, fit });
    }
    if all.is_empty() {
        return Err(format!("'{}' has no dated level of a well of '{}': check that both name the wells alike", table.name, d.name));
    }
    let known = |w: &str| -> Result<String, String> {
        all.iter().find(|x| x.id == w).map(|x| x.id.clone()).ok_or_else(|| format!("'{}' has no levels of well '{w}'", table.name))
    };
    let asked = p.get("well").filter(|w| !w.is_null());
    match asked {
        None => chosen.retain(|w| all.iter().any(|x| x.id == *w)),
        Some(Value::String(w)) => chosen = vec![known(w)?],
        Some(Value::Array(a)) => {
            chosen.clear();
            for w in a {
                let w = known(w.as_str().ok_or("well is an ID or a list of them")?)?;
                if !chosen.contains(&w) {
                    chosen.push(w);
                }
            }
        }
        Some(_) => return Err("well is an ID or a list of them".into()),
    }
    if chosen.len() > MOST {
        return Err(format!("{} wells: at most {MOST} are drawn as lines at once; select fewer, or give well", chosen.len()));
    }
    let by_itself = chosen.is_empty();
    if by_itself {
        // The wells whose water changes most, in the wells' order.
        let mut fast: Vec<&Series> = all.iter().filter(|w| w.readings.len() > 1).collect();
        let clear = |w: &Series| matches!(w.state(), State::Falling | State::Rising);
        fast.sort_by(|a, b| clear(b).cmp(&clear(a)).then(b.rise().abs().total_cmp(&a.rise().abs())));
        fast.truncate(MOST);
        chosen = all.iter().filter(|w| fast.iter().any(|f| f.id == w.id)).map(|w| w.id.clone()).collect();
    }
    let drawn: Vec<&Series> = chosen.iter().filter_map(|c| all.iter().find(|w| w.id == *c)).filter(|w| w.readings.len() > 1).collect();
    let values = || drawn.iter().flat_map(|w| &w.readings);
    let (a, b) = values().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), r| (a.min(r.0), b.max(r.0)));
    if drawn.is_empty() || b <= a {
        return Err("a line needs levels of two days or more at a well".into());
    }
    if s.project.layouts.len() >= crate::project::MAX_LAYOUTS {
        return Err(format!("a project holds at most {} layouts; remove one first", crate::project::MAX_LAYOUTS));
    }
    let (here, active) = (s.project.active_map, s.active_layer);

    // The chart: a millimetre of the page is a metre of the drawing.
    const SCALE: f64 = 1_000.0;
    let (w, h, edge) = (297.0, 210.0, 8.0);
    let (ix, iw, top) = (edge + 4.0, w - 2.0 * (edge + 4.0), edge + 18.0);
    let (cw, fh, gap) = (168.0, 137.0, 3.0);
    let (left, right, under, over) = (13.0, 19.0, 8.0, 8.5);
    let (pw, ph) = (cw - left - right, fh - under - over);
    let (least, most) = values().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), r| (a.min(r.1), b.max(r.1)));
    let dv = step((most - least).max(0.1), 8.0);
    let (low, high) = ((least / dv - 0.15).floor(), (most / dv + 0.15).ceil());
    let up = |v: f64| {
        let share = (v / dv - low) / (high - low);
        if down { ph * (1.0 - share) } else { ph * share }
    };
    let at = |t: f64, v: f64| Coord::new((t - a) / (b - a) * pw, up(v));
    let base = format!("{}_Water_Levels", d.name);
    match s.project.maps.iter().position(|m| m.name == base && m.projection == Projection::Engineering) {
        Some(i) => s.project.active_map = i,
        None => {
            s.run("map.new", &json!({"name": base}))?;
            s.map_mut().set_projection(Projection::Engineering);
        }
    }
    let drawing = s.map().name.clone();
    let of = |suffix: &str, gt, fields: &[&str]| dataset(format!("{base}_{suffix}"), gt, Some(Crs::Engineering), fields);
    let mut frame = of("Frame", GeometryType::Polyline, &["KIND"]);
    let mut trends = of("Trends", GeometryType::Polyline, &["KIND"]);
    let mut lines = of("Lines", GeometryType::Polyline, &["KIND"]);
    let mut texts = of("Texts", GeometryType::Point, &["KIND", "TEXT"]);
    let draw = |d: &mut Dataset, kind: &str, line: Vec<Vec<Coord>>| {
        d.push_next(Some(Geometry::Line(line)), vec![Cell::Text(kind.into())]);
    };
    let write = |d: &mut Dataset, kind: &str, at: Coord, text: String| {
        d.push_next(Some(Geometry::Point(at)), vec![Cell::Text(kind.into()), Cell::Text(text)]);
    };
    for i in low as i64..=high as i64 {
        let v = i as f64 * dv;
        draw(&mut frame, "grid", vec![vec![Coord::new(0.0, up(v)), Coord::new(pw, up(v))]]);
        write(&mut texts, "value", Coord::new(-1.6, up(v)), format!("{}", (v * 1e6).round() / 1e6 + 0.0));
    }
    for (t, label) in dates(a, b, thai) {
        let x = at(t, least).x;
        draw(&mut frame, "tick", vec![vec![Coord::new(x, 0.0), Coord::new(x, -1.5)]]);
        write(&mut texts, "date", Coord::new(x, -1.9), label);
    }
    draw(&mut frame, "axis", vec![vec![Coord::new(0.0, ph), Coord::new(0.0, 0.0), Coord::new(pw, 0.0)]]);
    let axis = if down {
        say("ระดับน้ำจากปากบ่อ (ม.)", "Depth to water (m)")
    } else {
        say("ระดับน้ำ (ม. รทก.)", "Water level (m, msl)")
    };
    write(&mut texts, "axis", Coord::new(-left + 1.0, ph + 4.6), axis);
    let mut isolated = 0usize;
    let mut ends: Vec<(f64, String, usize)> = Vec::new();
    for (i, well) in drawn.iter().enumerate() {
        let parts = evened(&well.readings, 0.3 / pw * (b - a));
        if parts.is_empty() {
            isolated += 1;
        } else {
            draw(&mut lines, &well.id, parts.iter().map(|l| l.iter().map(|(t, v)| at(*t, *v)).collect()).collect());
        }
        let (Some(first), Some(last)) = (well.readings.first(), well.readings.last()) else { continue };
        if let Some(f) = well.fit.as_ref().filter(|f| matches!(f.state, State::Falling | State::Rising)) {
            let on = |t: f64| at(t, f.slope * t / DAYS + f.intercept);
            draw(&mut trends, &well.id, vec![vec![on(first.0), on(last.0)]]);
        }
        ends.push((at(last.0, last.1).y, well.id.clone(), i));
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let ys: Vec<f64> = ends.iter().map(|e| e.0).collect();
    for ((_, id, i), y) in ends.into_iter().zip(spread(&ys, 4.2, 0.0, ph)) {
        write(&mut texts, &format!("end{i}"), Coord::new(pw + 1.0, y), id);
    }
    let rate = |w: &Series| {
        let r = w.rise().abs();
        match w.state() {
            State::Falling => format!("{} {r:.2} {}", say("ลด", "falls"), say("ม./ปี", "m a year")),
            State::Rising => format!("{} {r:.2} {}", say("เพิ่ม", "rises"), say("ม./ปี", "m a year")),
            State::Unclear => say("ไม่มีแนวโน้มชัด", "no clear trend"),
            State::Few => say("ข้อมูลน้อย", "too few readings"),
        }
    };
    let frame = put_layer(s, frame)?;
    style_lines(s, frame, &[("grid", "#3A2C2226", 0.7, None, ""), ("tick", "#1A1A1A", 0.9, None, ""), ("axis", "#1A1A1A", 1.0, None, "")])?;
    let labels: Vec<String> = drawn.iter().map(|w| format!("{}: {}", w.id, rate(w))).collect();
    let color = |i: usize| COLORS.get(i).copied().unwrap_or("#1A1A1A");
    let id = put_layer(s, trends)?;
    let dashes = Some([5.0, 3.0]);
    let classes: Vec<_> = drawn.iter().enumerate().map(|(i, w)| (w.id.as_str(), color(i), 1.2, dashes, "")).collect();
    style_lines(s, id, &classes)?;
    let id = put_layer(s, lines)?;
    let classes: Vec<_> =
        drawn.iter().zip(&labels).enumerate().map(|(i, (w, label))| (w.id.as_str(), color(i), 1.9, None, label.as_str())).collect();
    style_lines(s, id, &classes)?;
    let texts = put_layer(s, texts)?;
    let ink = Rgba::rgb(0x1A, 0x1A, 0x1A);
    let pt = |v: f64| (v * 96.0 / 72.0) as f32;
    let kinds: Vec<String> = (0..drawn.len()).map(|i| format!("end{i}")).collect();
    let mut classes = vec![
        ("value", pt(8.0), ink, false, LabelPlacement::Left),
        ("date", pt(8.0), ink, false, LabelPlacement::Below),
        ("axis", pt(8.5), ink, true, LabelPlacement::Right),
    ];
    classes.extend(kinds.iter().map(|k| (k.as_str(), pt(8.0), ink, true, LabelPlacement::Right)));
    style_texts(s, texts, &classes);
    s.run("layer.color", &json!({"layer": texts, "color": "#00000000"}))?;
    s.run("layer.outline", &json!({"layer": texts, "color": "#00000000", "width": 0}))?;
    let middle = Coord::new(cw / 2.0 - left, fh / 2.0 - under);
    let middle = s.map().to_lonlat(middle).ok_or("the chart is too large")?;

    // The map: every well with levels, by what its water does.
    let around = format!("{}_Water_Trend", d.name);
    globe_map(s, &around)?;
    let around_map = s.map().name.clone();
    let fields = [
        ("WELL", FieldType::Text),
        ("KIND", FieldType::Text),
        ("TEXT", FieldType::Text),
        ("READINGS", FieldType::Integer),
        ("FIRST_DATE", FieldType::Date),
        ("LAST_DATE", FieldType::Date),
        ("LAST_VALUE", FieldType::Double),
        ("RISE_M_YR", FieldType::Double),
        ("P_VALUE", FieldType::Double),
    ];
    let wells_name = format!("{around}_Wells");
    let mut points = Dataset::new(wells_name.clone(), GeometryType::Point, fields.iter().map(|(n, t)| Field::new(*n, *t)).collect());
    let real = |v: Option<f64>| v.map_or(Cell::Null, Cell::Float);
    let on = |t: Option<&(f64, f64)>| t.and_then(|t| Date::from_days(t.0 as i64)).map_or(Cell::Null, Cell::Date);
    for w in all.iter().filter(|w| w.place.is_some()) {
        let text = match w.state() {
            State::Falling | State::Rising => format!("{}¦{:+.2}", w.id, w.rise()),
            _ => w.id.clone(),
        };
        points.push_next(
            w.place.map(Geometry::Point),
            vec![
                Cell::Text(w.id.clone()),
                Cell::Text(w.state().key().into()),
                Cell::Text(text),
                Cell::Int(w.readings.len() as i64),
                on(w.readings.first()),
                on(w.readings.last()),
                real(w.readings.last().map(|r| r.1)),
                real(w.fit.as_ref().map(|f| f.rise)),
                real(w.fit.as_ref().map(|f| f.p)),
            ],
        );
    }
    let located = !points.features.is_empty();
    let id = put_layer(s, points)?;
    if located {
        s.run("layer.symbology", &json!({"layer": id, "type": "unique", "field": "KIND"}))?;
        for state in State::ALL.into_iter().filter(|x| all.iter().any(|w| w.place.is_some() && w.state() == *x)) {
            let (color, th, en) = state.look();
            s.run("layer.classStyle", &json!({"layer": id, "value": state.key(), "color": color, "label": say(th, en)}))?;
        }
        super::section::order(s, id, |v| State::ALL.iter().position(|x| x.key() == v).map_or(f64::MAX, |i| i as f64));
        s.run("layer.marker", &json!({"layer": id, "size": 9}))?;
        s.run("layer.outline", &json!({"layer": id, "color": "#1A1A1A", "width": 1}))?;
        let classes = State::ALL.map(|x| (x.key(), pt(7.0), ink, false, LabelPlacement::AboveRight));
        style_texts(s, id, &classes);
        if let Some(l) = s.map_mut().layer_mut(id) {
            l.selectable = true;
        }
    }

    // The page.
    let title = given("title").unwrap_or_else(|| say("กราฟระดับน้ำบาดาลตามเวลา", "Groundwater Levels through Time"));
    let year = |t: f64| civil_from_days(t as i64).0 + if thai { 543 } else { 0 };
    let subtitle = given("subtitle").unwrap_or_else(|| {
        let (n, m, from, to) = (drawn.len(), all.len(), year(a), year(b));
        if thai {
            format!("กราฟ {n} บ่อ แผนที่แนวโน้ม {m} บ่อ พ.ศ. {from}–{to}")
        } else {
            format!("{n} wells drawn, the trends of {m} mapped, {from}–{to}")
        }
    });
    let named = given("name").unwrap_or_else(|| base.clone());
    let (sheet, cut) = unique_name(
        s,
        "Water Level Chart",
        "the name given",
        &crate::cmd::within("name", "a layout's name", &named, crate::cmd::MAX_NAME)?,
    );
    let mut l = Layout::new(sheet.clone(), w, h);
    let clear_fill = Rgba::new(0, 0, 0, 0);
    l.add("Neatline", (edge, edge, w - 2.0 * edge, h - 2.0 * edge), pub_box(clear_fill, ink, 1.4));
    l.add("Title", (ix, edge + 2.0, iw, 9.0), thai_text(title, 17.0, true, TextAlign::Center));
    l.add("Subtitle", (ix, edge + 10.5, iw, 6.0), thai_text(subtitle, 10.0, false, TextAlign::Center));
    let mut kind = frame_kind(s, &drawing, cw, FrameShape::Rectangle);
    if let ElementKind::MapFrame { scale, border_width, hide_graticule, center, bearing, pitch, .. } = &mut kind {
        (*scale, *border_width, *hide_graticule) = (SCALE, 0.0, true);
        (*center, *bearing, *pitch) = (middle, 0.0, 0.0);
    }
    let chart = l.add("Chart", (ix, top, cw, fh), kind);
    let mx = ix + cw + gap;
    let head = say("ระดับน้ำเปลี่ยนไปกี่เมตรต่อปี (− คือลดลง)", "Rise of the water, in metres a year");
    let map_box = boxed(&mut l, "Map", head, (mx, top, iw - cw - gap, fh), 1.0);
    let by = top + fh + 2.5;
    let bh = h - edge - 3.0 - by;
    let (lw, sw) = (112.0, 55.0);
    let nx = ix + lw + sw + 2.0 * gap;
    let lines_box = boxed(&mut l, "Legend", say("บ่อที่แสดงในกราฟ", "Wells in the chart"), (ix, by, lw, bh), 1.0);
    let states_box = boxed(&mut l, "Trends", say("แนวโน้มในแผนที่", "Trends on the map"), (ix + lw + gap, by, sw, bh), 1.0);
    let note_box = boxed(&mut l, "Notes", say("ข้อมูลประกอบ", "About the chart"), (nx, by, ix + iw - nx, bh), 1.0);
    let shown = [(format!("{base}_Lines"), say("เส้นทึบ: ระดับน้ำที่วัดได้  เส้นประ: แนวโน้ม", "Solid: measured. Dashed: trend"))];
    let hidden = ["Frame", "Texts", "Trends"].map(|n| format!("{base}_{n}")).to_vec();
    l.add("Legend", lines_box, legend(chart, &shown, hidden, 0.95));
    let mut notes = vec![
        say(
            "แนวโน้มคิดจากค่าเฉลี่ยรายเดือนด้วยความชันของ Sen และทดสอบแบบ Mann-Kendall (Hamed-Rao) ที่ระดับ 0.05",
            "Trends: Sen's slope of monthly means, Mann-Kendall test (Hamed-Rao) at 0.05",
        ),
        say("ต้องมีข้อมูลอย่างน้อย 8 เดือน และยาวอย่างน้อย 2 ปี", "They need readings in 8 months or more, over 2 years or more"),
        format!("{}: {}", say("ที่มาของข้อมูล", "Sources"), given("sources").unwrap_or_else(|| say("(แหล่งข้อมูล)", "(sources)"))),
        format!("{}: {}", say("จัดทำโดย", "Prepared by"), given("author").unwrap_or_else(|| say("(ชื่อผู้จัดทำ)", "(name)"))),
        format!("{}: {}", say("วันที่", "Date"), if thai { "{thaidate}" } else { "{date}" }),
    ];
    notes.extend(given("note"));
    let face = rustgis_render::layout::TextFace { font_name: Some(THAI_FONT), aligned: true, ..Default::default() };
    let notes = rustgis_render::layout::wrap_text(&notes.join("\n"), note_box.2, 8.0, face);
    l.add("Notes", note_box, thai_text(notes, 8.0, false, TextAlign::Left));
    let f = located.then(|| {
        let f = location(s, &mut l, &around_map, map_box, 1.0);
        let shown = [(wells_name.clone(), say("ระดับน้ำ", "Water level"))];
        let mut key = legend(f, &shown, Vec::new(), 0.95);
        if let ElementKind::Legend { columns, .. } = &mut key {
            *columns = 1;
        }
        l.add("Trend Legend", states_box, key);
        f
    });
    let elements = element_list(&l);
    s.project.layouts.push(l);
    let index = s.project.layouts.len() - 1;
    if let Some(f) = f {
        zoom_location(s, index, f, &wells_name)?;
    }
    (s.project.active_map, s.active_layer) = (here, active);
    s.active_layout = Some(index);
    if let Some(cut) = cut {
        s.notify(cut, false);
    }
    if by_itself && all.len() > drawn.len() {
        s.notify(format!("Drawn as lines: the {} wells whose water changes most; select wells to draw them", drawn.len()), false);
    }
    if buddhist {
        s.notify("Years of 2400 and later were read as Buddhist era, 543 years ahead".to_string(), false);
    }
    if undated + empty > 0 {
        s.notify(format!("{undated} row(s) have no date that can be read and {empty} no well or level: left out"), false);
    }
    if isolated > 0 {
        s.notify(format!("{isolated} well(s) have readings too far apart to join into a line"), false);
    }
    if !unread.is_empty() || !read.is_empty() {
        s.notify(
            format!("{} well(s) have no levels, and levels of {} well(s) not on the map are left out", unread.len(), read.len()),
            false,
        );
    }
    let wells: Vec<Value> = all
        .iter()
        .map(|w| {
            let f = w.fit.as_ref();
            json!({"well": w.id, "state": w.state().key(), "readings": w.readings.len(), "riseMPerYear": f.map(|f| f.rise), "p": f.map(|f| f.p)})
        })
        .collect();
    let drawn: Vec<&str> = drawn.iter().map(|w| w.id.as_str()).collect();
    Ok(json!({"layout": index, "name": sheet, "drawn": drawn, "wells": wells, "elements": elements}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_is_read_in_either_era_and_order() {
        let jan = Date::from_ymd(2024, 1, 15).map(|d| i64::from(d.days()));
        for (text, buddhist) in [("2024-01-15", false), ("15/01/2024", false), ("15/1/2567", true), ("2567-01-15 08:30", true)] {
            assert_eq!(day(ValueRef::Text(text)), jan.map(|d| (d, buddhist)), "{text}");
        }
        let held = Date::from_ymd(2567, 1, 15).unwrap();
        assert_eq!(day(ValueRef::Date(held)), jan.map(|d| (d, true)));
        // A leap day of the Gregorian year.
        assert!(day(ValueRef::Text("29/02/2567")).is_some());
        for text in ["", "มกราคม", "31/02/2567", "15/01/67"] {
            assert_eq!(day(ValueRef::Text(text)), None, "{text}");
        }
    }

    #[test]
    fn water_that_falls_is_told_from_water_that_only_swings_with_the_seasons() {
        let by_month = |per_year: f64| -> Vec<(f64, f64)> {
            (0..120)
                .map(|m| {
                    let year = f64::from(m) / 12.0;
                    (year * DAYS, 20.0 + per_year * year + (year * std::f64::consts::TAU).sin())
                })
                .collect()
        };
        // Deeper by half a metre a year.
        let f = fit(&by_month(0.5), true).unwrap();
        assert!(f.state == State::Falling && (f.rise + 0.5).abs() < 0.05, "{}", f.rise);
        assert_eq!(fit(&by_month(0.5), false).unwrap().state, State::Rising);
        assert_eq!(fit(&by_month(0.0), true).unwrap().state, State::Unclear);
        assert!(fit(&by_month(0.5)[..20], true).is_none(), "under two years");
    }

    #[test]
    fn the_dates_under_a_chart_are_round_and_few() {
        let on = |y, m, d| days_from_civil(y, m, d) as f64;
        let years = dates(on(2014, 3, 1), on(2024, 6, 1), true);
        assert_eq!(years.first().map(|y| (y.0, y.1.as_str())), Some((on(2015, 1, 1), "2558")));
        assert_eq!(years.len(), 10);
        let months = dates(on(2024, 1, 1), on(2024, 6, 30), false);
        assert_eq!(months.iter().map(|m| m.1.as_str()).collect::<Vec<_>>(), ["1/2024", "2/2024", "3/2024", "4/2024", "5/2024", "6/2024"]);
    }
}
