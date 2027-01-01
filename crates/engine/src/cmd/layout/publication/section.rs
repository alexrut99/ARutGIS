//! A section drawing's sheet (ARutGIS): the section with its axes, wells, ground, water and rock
//! patterns, and under it the legend, a map of where it runs and its particulars.

use rustgis_analysis::section_lines;
use rustgis_data::{Dataset, Field, FieldType, Geometry, GeometryType, Value as Cell, raster::Crs};
use rustgis_map::Projection;
use rustgis_map::layout::LayerNames;
use rustgis_map::symbology::{LabelPlacement, Renderer};

use super::*;

/// The kinds of rock and soil a pattern is drawn for, from fine to coarse. The patterns follow the
/// signs of the FGDC's Digital Cartographic Standard for Geologic Map Symbolization, section 37
/// (dots for sand, circles for gravel, broken lines for clay, bricks for limestone), drawn anew.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
enum Rock {
    Clay,
    SandyClay,
    Silt,
    FineSand,
    Sand,
    CoarseSand,
    Gravel,
    Shale,
    Sandstone,
    Limestone,
    Granite,
}

impl Rock {
    /// What a unit's name says it is, in Thai or English.
    fn of(name: &str) -> Option<Rock> {
        let n = name.trim().to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        let sand = (n.starts_with("ทราย") && !n.starts_with("ทรายแป้ง")) || n.ends_with("sand");
        Some(if has(&["หินปูน", "limestone", "dolomite"]) {
            Rock::Limestone
        } else if has(&["แกรนิต", "granite"]) {
            Rock::Granite
        } else if has(&["หินทราย", "sandstone"]) {
            Rock::Sandstone
        } else if has(&["หินดินดาน", "หินโคลน", "shale", "mudstone", "claystone"]) {
            Rock::Shale
        } else if has(&["กรวด", "gravel", "conglomerate"]) {
            Rock::Gravel
        } else if sand && has(&["ละเอียด", "fine"]) {
            Rock::FineSand
        } else if sand && has(&["หยาบ", "coarse"]) {
            Rock::CoarseSand
        } else if sand {
            Rock::Sand
        } else if has(&["ปนทราย", "ดินทราย", "sandy"]) {
            Rock::SandyClay
        } else if has(&["ทรายแป้ง", "silt"]) {
            Rock::Silt
        } else if has(&["ดินเหนียว", "clay"]) {
            Rock::Clay
        } else if has(&["ทราย", "sand"]) {
            Rock::Sand
        } else {
            return None;
        })
    }

    fn color(self) -> &'static str {
        match self {
            Rock::Clay => "#B4C2B0",
            Rock::SandyClay => "#D8D6AE",
            Rock::Silt => "#CFCBBE",
            Rock::FineSand => "#FBEDBE",
            Rock::Sand => "#F8E0A0",
            Rock::CoarseSand => "#F3CD78",
            Rock::Gravel => "#EBB877",
            Rock::Shale => "#A9A9B4",
            Rock::Sandstone => "#E5C49A",
            Rock::Limestone => "#A9CBE0",
            Rock::Granite => "#EFB6B0",
        }
    }

    /// Its pattern as a tile that repeats: its width and height in points, and what is on it.
    fn tile(self) -> (u32, u32, String) {
        let dots = |at: &[(f32, f32)], r: f32| -> String {
            at.iter().map(|(x, y)| format!("<circle cx='{x}' cy='{y}' r='{r}' fill='#4A3F35'/>")).collect()
        };
        let lines = |at: &[[f32; 4]]| -> String {
            at.iter().map(|[a, b, c, d]| format!("<path d='M{a} {b}L{c} {d}' stroke='#4A3F35' stroke-width='0.8'/>")).collect()
        };
        // Scattered, as sand is drawn, and clear of the tile's edges, where a dot would be cut.
        const SCATTER: [(f32, f32); 14] = [
            (3.0, 4.0),
            (10.5, 2.5),
            (18.0, 5.5),
            (26.0, 3.0),
            (6.5, 11.0),
            (14.5, 10.0),
            (22.5, 12.0),
            (29.5, 10.0),
            (2.5, 18.5),
            (11.5, 18.0),
            (19.0, 20.0),
            (27.0, 18.5),
            (7.0, 26.5),
            (23.0, 27.5),
        ];
        match self {
            Rock::Clay => (24, 12, lines(&[[2.0, 3.0, 13.0, 3.0], [17.0, 3.0, 22.0, 3.0], [1.5, 9.0, 6.5, 9.0], [10.5, 9.0, 21.5, 9.0]])),
            Rock::SandyClay => {
                let rows = lines(&[[2.0, 3.0, 12.0, 3.0], [12.0, 9.0, 22.0, 9.0]]);
                (24, 12, rows + &dots(&[(17.5, 3.0), (6.5, 9.0)], 0.9))
            }
            Rock::Silt => {
                let rows = lines(&[[1.5, 3.0, 9.5, 3.0], [13.5, 9.0, 21.5, 9.0]]);
                (24, 12, rows + &dots(&[(13.0, 3.0), (16.5, 3.0), (20.0, 3.0), (2.5, 9.0), (6.0, 9.0), (9.5, 9.0)], 0.8))
            }
            Rock::FineSand => (24, 24, dots(&SCATTER.map(|(x, y)| (x * 0.75, y * 0.75)), 0.6)),
            Rock::Sand => (32, 32, dots(&SCATTER, 0.9)),
            Rock::CoarseSand => (38, 38, dots(&SCATTER.map(|(x, y)| (x * 1.18, y * 1.18)), 1.35)),
            Rock::Gravel => {
                let stones: String = [(8.0, 8.0, 3.4, 2.5), (27.0, 13.0, 2.6, 3.2), (14.0, 27.0, 3.0, 2.3), (33.0, 31.0, 2.6, 2.1)]
                    .iter()
                    .map(|(x, y, a, b)| {
                        format!("<ellipse cx='{x}' cy='{y}' rx='{a}' ry='{b}' fill='none' stroke='#4A3F35' stroke-width='0.9'/>")
                    })
                    .collect();
                (
                    38,
                    38,
                    stones + &dots(&[(18.0, 4.5), (34.0, 4.0), (4.0, 18.0), (16.5, 16.0), (24.0, 23.0), (5.0, 33.5), (24.0, 34.0)], 0.9),
                )
            }
            Rock::Shale => (24, 5, lines(&[[0.0, 2.5, 24.0, 2.5]])),
            Rock::Sandstone => (32, 34, dots(&SCATTER, 0.9) + &lines(&[[0.0, 33.0, 32.0, 33.0]])),
            Rock::Limestone => (
                24,
                16,
                lines(&[
                    [0.0, 1.0, 24.0, 1.0],
                    [0.0, 9.0, 24.0, 9.0],
                    [6.0, 1.0, 6.0, 9.0],
                    [18.0, 9.0, 18.0, 16.0],
                    [18.0, 0.0, 18.0, 1.0],
                ]),
            ),
            Rock::Granite => (
                28,
                28,
                lines(&[
                    [4.0, 6.0, 10.0, 6.0],
                    [7.0, 3.0, 7.0, 9.0],
                    [18.0, 20.0, 24.0, 20.0],
                    [21.0, 17.0, 21.0, 23.0],
                    [18.0, 5.0, 22.0, 9.0],
                    [5.0, 22.0, 9.0, 18.0],
                ]),
            ),
        }
    }

    /// Its fills: the class's colour under its pattern.
    fn fills(self) -> Value {
        let (w, h, body) = self.tile();
        tiled(w, h, &body)
    }
}

/// A class's fills: its colour under a tile `w` by `h` points that repeats, with `body` on it.
pub(super) fn tiled(w: u32, h: u32, body: &str) -> Value {
    use base64::Engine;
    let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='{w}' height='{h}' viewBox='0 0 {w} {h}'>{body}</svg>");
    let image = base64::engine::general_purpose::STANDARD.encode(svg);
    json!([{"color": null}, {"pattern": "dots", "marker": "image", "image": image, "size": w, "spacing": [w, h]}])
}

/// One well of the section.
pub(super) struct Well {
    pub(super) id: String,
    /// Along the section, metres.
    pub(super) at: f64,
    pub(super) top: f64,
    pub(super) bottom: f64,
    pub(super) place: Option<Coord>,
    /// The height of its water.
    pub(super) water: Option<f64>,
}

/// A drawing's section, as its sheet needs it.
struct Drawn {
    wells: Vec<Well>,
    /// Where the section starts across the drawing.
    offset: f64,
    exaggeration: f64,
}

pub(super) fn text_of(d: &Dataset, row: usize, f: usize) -> Option<String> {
    let v = d.value(row, f);
    let t = v.to_string().trim().to_string();
    (!v.is_null() && !t.is_empty()).then_some(t)
}

/// Reads the wells of the drawing `units` and how it is laid out.
fn read(units: &Dataset, sticks: &Dataset, section: i64) -> Result<Drawn, String> {
    let col = |d: &Dataset, n: &str| d.field_index(n).ok_or_else(|| format!("'{}' has no field {n}", d.name));
    let number = |d: &Dataset, row: usize, f: usize| d.value(row, f).as_f64().filter(|v| v.is_finite());
    let (sec, offset, exag) = (col(units, "SECTION")?, col(units, "OFFSET_M")?, col(units, "EXAG")?);
    let ends = [("WELL_A", "LON_A", "LAT_A"), ("WELL_B", "LON_B", "LAT_B")];
    let mut places: BTreeMap<String, Coord> = BTreeMap::new();
    let mut laid = None;
    for row in 0..units.features.len() {
        if number(units, row, sec) != Some(section as f64) {
            continue;
        }
        laid = laid.or(number(units, row, offset).zip(number(units, row, exag).filter(|v| *v > 0.0)));
        for (w, x, y) in ends {
            if let (Some(id), Some(x), Some(y)) =
                (text_of(units, row, col(units, w)?), number(units, row, col(units, x)?), number(units, row, col(units, y)?))
            {
                places.insert(id, Coord::new(x, y));
            }
        }
    }
    let (offset, exaggeration) = laid.ok_or_else(|| format!("'{}' has no section {section}", units.name))?;
    let (sec, id, at) = (col(sticks, "SECTION")?, col(sticks, "WELL")?, col(sticks, "DIST_M")?);
    let (top, bottom) = (col(sticks, "TOP_ELEV")?, col(sticks, "BOT_ELEV")?);
    let mut wells: Vec<Well> = (0..sticks.features.len())
        .filter(|r| number(sticks, *r, sec) == Some(section as f64))
        .filter_map(|r| {
            let id = text_of(sticks, r, id)?;
            let place = places.get(&id).copied();
            let n = |f| number(sticks, r, f);
            Some(Well { id, at: n(at)?, top: n(top)?, bottom: n(bottom)?, place, water: None })
        })
        .collect();
    wells.sort_by(|a, b| a.at.total_cmp(&b.at));
    if wells.len() < 2 || wells.first().zip(wells.last()).is_none_or(|(a, b)| b.at - a.at <= 0.0) {
        return Err(format!("section {section} of '{}' has fewer than two wells", units.name));
    }
    Ok(Drawn { wells, offset, exaggeration })
}

/// Gives the wells the heights of their water: from the layer and fields named, else from a layer
/// Bore Lines made of the same wells. Whether any has one.
pub(super) fn read_water(s: &Session, p: &Value, wells: &mut [Well]) -> Result<bool, String> {
    let named = ps(p, "wells").map(str::trim).filter(|n| !n.is_empty());
    let mut layers = s.project.maps.iter().flat_map(|m| &m.layers).map(|l| (l.name.as_str(), &l.dataset));
    let (d, id, depth) = if let Some(n) = named {
        let (_, d) = layers.find(|(l, _)| l.eq_ignore_ascii_case(n)).ok_or_else(|| format!("no layer '{n}'"))?;
        let field = |k: &str| {
            let f = ps(p, k).map(str::trim).filter(|f| !f.is_empty()).ok_or_else(|| format!("wells needs {k}, a field of it"))?;
            d.field_index(f).ok_or_else(|| format!("'{n}' has no field '{f}'"))
        };
        (d, field("wellsId")?, field("wellsWater")?)
    } else {
        let of = |d: &Dataset| Some((d.field_index("WELL")?, d.field_index("WATER_M")?));
        let ours =
            |d: &Dataset, id: usize| (0..d.features.len()).any(|r| text_of(d, r, id).is_some_and(|w| wells.iter().any(|o| o.id == w)));
        match layers.find_map(|(_, d)| of(d).filter(|(id, _)| ours(d, *id)).map(|(id, w)| (d, id, w))) {
            Some(found) => found,
            None => return Ok(false),
        }
    };
    for r in 0..d.features.len() {
        let Some(name) = text_of(d, r, id) else { continue };
        if let Some(w) = wells.iter_mut().find(|w| w.id == name)
            && let Some(v) = d.value(r, depth).as_f64().filter(|v| v.is_finite())
        {
            w.water = Some(w.top - v);
        }
    }
    Ok(wells.iter().any(|w| w.water.is_some()))
}

/// A round step that takes `span` in about `parts`: 1, 2 or 5 times a power of ten.
pub(super) fn step(span: f64, parts: f64) -> f64 {
    let raw = (span / parts).max(1e-6);
    let unit = 10f64.powf(raw.log10().floor());
    unit * [1.0, 2.0, 5.0].into_iter().find(|m| raw <= m * unit * 1.0001).unwrap_or(10.0)
}

/// Puts `ds` in the active map's layer of its name, or in a new one, under its style's name.
pub(super) fn put_layer(s: &mut Session, ds: Dataset) -> Result<u32, String> {
    match s.map().layer_by_name(&ds.name).map(|l| l.id) {
        Some(id) => {
            crate::cmd::section::put(s.map_mut().layer_mut(id).ok_or("no such layer")?, ds);
            Ok(id)
        }
        None => Ok(crate::cmd::layer::add_dataset(s, ds)),
    }
}

pub(super) fn dataset(name: String, gt: GeometryType, crs: Option<Crs>, fields: &[&str]) -> Dataset {
    let mut d = Dataset::new(name, gt, fields.iter().map(|f| Field::new(*f, FieldType::Text)).collect());
    if let Some(crs) = crs {
        (d.held_in, d.crs) = (crs, Some(crs));
    }
    d
}

/// One class of a line layer: its value, colour, width, dashes and name in the legend.
pub(super) type LineClass<'a> = (&'a str, &'a str, f64, Option<[f64; 2]>, &'a str);

/// Draws a line layer by `KIND`, in the order given.
pub(super) fn style_lines(s: &mut Session, id: u32, classes: &[LineClass]) -> Result<(), String> {
    s.run("layer.symbology", &json!({"layer": id, "type": "unique", "field": "KIND"}))?;
    let there: Vec<String> = match s.map().layer(id).map(|l| &l.renderer) {
        Some(Renderer::Unique { classes, .. }) => classes.iter().map(|c| c.0.clone()).collect(),
        _ => Vec::new(),
    };
    for (kind, color, width, dash, label) in classes.iter().filter(|c| there.iter().any(|t| t == c.0)) {
        s.run("layer.classStyle", &json!({"layer": id, "value": kind, "color": color, "label": label}))?;
        let stroke = json!({"color": color, "width": width, "dash": dash, "cap": "flat"});
        s.run("layer.lineStrokes", &json!({"layer": id, "value": kind, "strokes": [stroke]}))?;
    }
    order(s, id, |v| classes.iter().position(|c| c.0 == v).map_or(f64::MAX, |i| i as f64));
    Ok(())
}

/// Lists a layer's classes by `rank`.
pub(super) fn order(s: &mut Session, id: u32, rank: impl Fn(&str) -> f64) {
    if let Some(l) = s.map_mut().layer_mut(id)
        && let Renderer::Unique { classes, keep_order, .. } = &mut l.renderer
    {
        classes.sort_by(|a, b| rank(&a.0).total_cmp(&rank(&b.0)));
        *keep_order = true;
    }
}

/// One kind of a label layer's texts: its `KIND`, size, colour, boldness and where it stands.
pub(super) type TextClass<'a> = (&'a str, f32, Rgba, bool, LabelPlacement);

/// Shows a point layer as its texts alone, each `KIND` in its own type.
pub(super) fn style_texts(s: &mut Session, id: u32, classes: &[TextClass]) {
    let Some(l) = s.map_mut().layer_mut(id) else { return };
    l.selectable = false;
    let mut base = l.labels.default.clone();
    (base.field, base.font, base.visible) = ("TEXT".into(), Some(THAI_FONT.into()), true);
    (base.halo, base.halo_color, base.halo_width) = (true, Some(Rgba::rgb(255, 255, 255)), Some(1.2));
    (base.show_all, base.wrap_char, base.offset) = (true, Some("¦".into()), [0.0, 0.0]);
    l.labels.classes = classes
        .iter()
        .map(|(kind, size, color, bold, placement)| {
            let mut c = base.clone();
            (c.name, c.where_) = ((*kind).to_string(), Some(format!("KIND = '{kind}'")));
            (c.size, c.color, c.bold, c.placement) = (*size, *color, *bold, *placement);
            c
        })
        .collect();
    l.labels.default.visible = false;
    l.labels.enabled = true;
}

/// The way from one place to another, by the eight points of the compass, in Thai and English.
fn heading(from: Coord, to: Coord) -> (&'static str, &'static str) {
    let east = (to.x - from.x) * ((from.y + to.y) / 2.0).to_radians().cos();
    let turn = (east.atan2(to.y - from.y).to_degrees() + 360.0) % 360.0;
    const NAMES: [(&str, &str); 8] = [
        ("เหนือ", "N"),
        ("ตะวันออกเฉียงเหนือ", "NE"),
        ("ตะวันออก", "E"),
        ("ตะวันออกเฉียงใต้", "SE"),
        ("ใต้", "S"),
        ("ตะวันตกเฉียงใต้", "SW"),
        ("ตะวันตก", "W"),
        ("ตะวันตกเฉียงเหนือ", "NW"),
    ];
    NAMES.get((turn / 45.0).round() as usize % 8).copied().unwrap_or(("", ""))
}

/// `n` with commas between its thousands.
pub(super) fn commas(n: f64) -> String {
    let digits = format!("{n:.0}");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Section Sheet: a layout of the drawing `id` with all a hydrogeologic section is read by.
pub(crate) fn section_sheet(s: &mut Session, id: u32, p: &Value) -> CmdResult {
    let thai = match ps(p, "language").unwrap_or("th") {
        "th" => true,
        "en" => false,
        l => return Err(format!("unknown language '{l}' (th, en)")),
    };
    let say = |th: &str, en: &str| if thai { th.to_string() } else { en.to_string() };
    let given = |k: &str| ps(p, k).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let section = f(p, "section").unwrap_or(1.0);
    if !(1.0..=26.0).contains(&section) || section.fract() != 0.0 {
        return Err("section is a section's number in the drawing, 1 to 26".into());
    }
    let section = section as i64;
    if s.project.layouts.len() >= crate::project::MAX_LAYOUTS {
        return Err(format!("a project holds at most {} layouts; remove one first", crate::project::MAX_LAYOUTS));
    }
    let (w, h) =
        page_size(&json!({"page": ps(p, "page").unwrap_or("a4"), "orientation": "landscape", "width": null, "height": null}), None)?;
    let units = s.map().layer(id).ok_or("no such layer")?.dataset.clone();
    let base = units.name.clone();
    let sticks = s
        .map()
        .layer_by_name(&format!("{base}_Wells"))
        .map(|l| l.dataset.clone())
        .ok_or_else(|| format!("the map has no layer '{base}_Wells', the wells Section Drawing drew with '{base}'"))?;
    let Drawn { mut wells, offset, exaggeration: ve } = read(&units, &sticks, section)?;
    let has_water = read_water(s, p, &mut wells)?;
    let (Some(first), Some(last)) = (wells.first(), wells.last()) else { return Err("the section has no wells".into()) };
    let (x0, x1) = (first.at, last.at);
    let ends = first.place.zip(last.place);
    let (high, low) = wells.iter().fold((f64::MIN, f64::MAX), |(a, b), w| (a.max(w.top), b.min(w.bottom)));
    if high.partial_cmp(&low) != Some(std::cmp::Ordering::Greater) {
        return Err("the section has no height".into());
    }
    // Heights with nothing above sea level given are depths.
    let levelled = wells.iter().any(|w| w.top != 0.0);
    let letter = given("line").unwrap_or_else(|| char::from(b'A' + (section - 1).clamp(0, 25) as u8).to_string());
    let length = x1 - x0;

    // The page: a title, the section, and what is said of it under them.
    let k = w.min(h) / 210.0;
    let edge = 8.0 * k;
    let (ix, iw) = (edge + 4.0 * k, w - 2.0 * (edge + 4.0 * k));
    let top = edge + 24.0 * k;
    let foot = 53.0 * k;
    let (side, over, under) = (13.0 * k, 7.0 * k, 13.0 * k);
    let dz = step(high - low, 12.0);
    // Between the outer wells and the axes, for the wells' names.
    let clear_of = 7.0 * k;
    let zhi = ((high + dz * 0.75) / dz).ceil() * dz;
    let mut zlo = ((low - dz * 0.35) / dz).floor() * dz;
    let room = (iw - 2.0 * side, h - edge - foot - 4.0 * k - top - over - under);
    let across = length / ((room.0 - 2.0 * clear_of) / 1000.0);
    let fit = |zlo: f64| round_scale(across.max((zhi - zlo) * ve / (room.1 / 1000.0)));
    // Room for the deepest well's depth over the axis.
    if (low - zlo) * ve < 5.5 * k * fit(zlo) / 1000.0 {
        zlo -= dz;
    }
    let scale = fit(zlo);
    let mm = |v: f64| v * k * scale / 1000.0;
    let at = |x: f64, z: f64| Coord::new(x + offset, z * ve);
    let (a0, a1) = (x0 - mm(7.0), x1 + mm(7.0));

    // The layers the drawing lacks: its axes, its levels, its texts and its lines undashed.
    let line_layer = |suffix: &str| dataset(format!("{base}_{suffix}"), GeometryType::Polyline, Some(Crs::Engineering), &["KIND"]);
    let (mut frame, mut levels) = (line_layer("Axes"), line_layer("Levels"));
    let mut texts = dataset(format!("{base}_Texts"), GeometryType::Point, Some(Crs::Engineering), &["KIND", "TEXT"]);
    let draw = |d: &mut Dataset, kind: &str, line: Vec<Coord>| {
        d.push_next(Some(Geometry::Line(vec![line])), vec![Cell::Text(kind.into())]);
    };
    let write = |d: &mut Dataset, kind: &str, at: Coord, text: String| {
        d.push_next(Some(Geometry::Point(at)), vec![Cell::Text(kind.into()), Cell::Text(text)]);
    };
    let shift = |c: Coord, dx: f64, dy: f64| Coord::new(c.x + mm(dx), c.y + mm(dy));
    draw(&mut frame, "axis", vec![at(a0, zhi), at(a0, zlo), at(a1, zlo), at(a1, zhi)]);
    for i in 0..=((zhi - zlo) / dz).round() as i64 {
        let z = zlo + i as f64 * dz;
        // Not "-0".
        let label = format!("{}", if z.abs() < dz * 1e-6 { 0.0 } else { (z * 1e6).round() / 1e6 });
        if i > 0 && z < zhi - dz * 0.5 {
            draw(&mut frame, "grid", vec![at(a0, z), at(a1, z)]);
        }
        draw(&mut frame, "tick", vec![at(a0, z), shift(at(a0, z), -1.5, 0.0)]);
        draw(&mut frame, "tick", vec![at(a1, z), shift(at(a1, z), 1.5, 0.0)]);
        write(&mut texts, "left", shift(at(a0, z), -2.0, 0.0), label.clone());
        write(&mut texts, "right", shift(at(a1, z), 2.0, 0.0), label);
    }
    let dx = step(length, 10.0);
    let far = length >= 3_000.0;
    for i in 0..=(length / dx + 1e-9).floor() as i64 {
        let x = i as f64 * dx;
        draw(&mut frame, "tick", vec![at(x0 + x, zlo), shift(at(x0 + x, zlo), 0.0, -1.5)]);
        let label = if far { x / 1000.0 } else { x };
        write(&mut texts, "below", shift(at(x0 + x, zlo), 0.0, -2.0), format!("{}", (label * 1e3).round() / 1e3));
    }
    draw(&mut levels, "ground", wells.iter().map(|w| at(w.at, w.top)).collect());
    let metres = say("ม.", "m");
    for w in &wells {
        let mut name = w.id.clone();
        if levelled {
            name += &format!("¦{:+.1} {metres}", w.top);
        }
        write(&mut texts, "well", shift(at(w.at, w.top), 0.0, 2.2), name);
        write(
            &mut texts,
            "depth",
            shift(at(w.at, w.bottom), 0.0, -0.8),
            format!("{} {:.0} {metres}", say("ลึก", "depth"), w.top - w.bottom),
        );
        // Water's sign: a triangle standing on its level, two lines under it.
        if let Some(z) = w.water {
            let c = shift(at(w.at, z), if w.at < x1 { 3.0 } else { -3.0 }, 0.0);
            draw(&mut frame, "mark", vec![c, shift(c, -1.3, 2.0), shift(c, 1.3, 2.0), c]);
            draw(&mut frame, "mark", vec![shift(c, -0.9, -0.6), shift(c, 0.9, -0.6)]);
            draw(&mut frame, "mark", vec![shift(c, -0.45, -1.1), shift(c, 0.45, -1.1)]);
        }
    }
    let wet: Vec<Coord> = wells.iter().filter_map(|w| Some(at(w.at, w.water?))).collect();
    if wet.len() > 1 {
        draw(&mut levels, "water", wet);
    }
    let lines = section_lines(&units, format!("{base}_Lines"))?;
    for r in 0..lines.features.len() {
        let asks = lines.field_index("LABEL").and_then(|f| text_of(&lines, r, f)).is_some_and(|t| t == "?");
        if let Some(Geometry::Line(parts)) = lines.features.geometry(r).filter(|_| asks)
            && let Some(c) = parts.last().and_then(|l| l.last())
        {
            write(&mut texts, "query", *c, "?".into());
        }
    }

    let (here, active) = (s.project.active_map, s.active_layer);
    let patterned = style_units(s, id)?;
    let lines = put_layer(s, lines)?;
    style_lines(
        s,
        lines,
        &[
            ("certain", "#3A2C22", 1.5, None, &say("รอยต่อชั้น พบในทั้งสองบ่อ", "Contact, logged at both wells")),
            ("inferred", "#3A2C22", 1.3, Some([6.0, 3.5]), &say("รอยต่อชั้น อนุมาน", "Contact, inferred")),
            ("questionable", "#3A2C22", 1.3, Some([3.0, 3.0]), &say("ไม่ทราบว่าต่อเนื่องหรือไม่ (?)", "Not known to go on (?)")),
        ],
    )?;
    let levels = put_layer(s, levels)?;
    style_lines(
        s,
        levels,
        &[
            ("ground", "#5D7A2E", 2.6, None, &say("ผิวดิน (ระหว่างปากบ่อ)", "Ground (between wellheads)")),
            ("water", "#1565C0", 2.0, Some([8.0, 4.0]), &say("ระดับน้ำในบ่อ", "Water level in the wells")),
        ],
    )?;
    let frame_layer = put_layer(s, frame)?;
    style_lines(
        s,
        frame_layer,
        &[
            ("axis", "#1A1A1A", 1.4, None, ""),
            ("tick", "#1A1A1A", 1.1, None, ""),
            ("mark", "#0D47A1", 1.4, None, ""),
            ("grid", "#3A2C2226", 0.8, None, ""),
        ],
    )?;
    let texts = put_layer(s, texts)?;
    let (ink, blue) = (Rgba::rgb(0x1A, 0x1A, 0x1A), Rgba::rgb(0x55, 0x55, 0x55));
    let pt = |v: f64| (v * k * 96.0 / 72.0) as f32;
    style_texts(
        s,
        texts,
        &[
            ("well", pt(7.5), ink, true, LabelPlacement::Above),
            ("depth", pt(6.5), blue, false, LabelPlacement::Below),
            ("left", pt(7.5), ink, false, LabelPlacement::Left),
            ("right", pt(7.5), ink, false, LabelPlacement::Right),
            ("below", pt(7.5), ink, false, LabelPlacement::Below),
            ("query", pt(8.0), ink, true, LabelPlacement::Center),
        ],
    );
    s.run("layer.color", &json!({"layer": texts, "color": "#00000000"}))?;
    s.run("layer.outline", &json!({"layer": texts, "color": "#00000000", "width": 0}))?;
    for id in [lines, levels, frame_layer] {
        if let Some(l) = s.map_mut().layer_mut(id) {
            l.selectable = false;
        }
    }
    s.run("layer.outline", &json!({"layer": id, "width": 0}))?;
    s.run("layer.outline", &json!({"layer": format!("{base}_Wells"), "color": "#1A1A1A", "width": 2.4}))?;
    s.run("labels.enable", &json!({"layer": format!("{base}_Wells"), "on": false}))?;
    // What the new layers say in their place.
    let mut left_out = Vec::new();
    for old in ["Grid", "Contacts"] {
        let name = format!("{base}_{old}");
        if s.map().layer_by_name(&name).is_some() {
            s.run("layer.visibility", &json!({"layer": name, "visible": false}))?;
            left_out.push(name);
        }
    }

    // The section's frame: the drawing's middle at a round scale.
    let page = |x: f64| x * 1000.0 / scale;
    let fh = over + page((zhi - zlo) * ve) + under;
    let (cx, cy) = ((x0 + x1) / 2.0, (zhi + zlo) / 2.0);
    let middle = shift(at(cx, cy), 0.0, (over - under) / 2.0 / k);
    // A frame's centre is kept as a place, whatever its map's coordinates.
    let middle = s.map().to_lonlat(middle).ok_or("the section is too large to draw")?;
    let drawing = s.map().name.clone();
    let (sheet, cut) = unique_name(
        s,
        "Section Sheet",
        "the name given",
        &crate::cmd::within(
            "name",
            "a layout's name",
            &given("name").unwrap_or_else(|| format!("{base} {letter}–{letter}′")),
            crate::cmd::MAX_NAME,
        )?,
    );
    let mut l = Layout::new(sheet.clone(), w, h);
    let clear = Rgba::new(0, 0, 0, 0);
    l.add("Neatline", (edge, edge, w - 2.0 * edge, h - 2.0 * edge), pub_box(clear, ink, 1.4));
    let title = given("title")
        .unwrap_or_else(|| format!("{} {letter}–{letter}′", say("ภาพตัดขวางทางอุทกธรณีวิทยา แนว", "Hydrogeologic Cross Section")));
    l.add("Title", (ix, edge + 2.5 * k, iw, 9.0 * k), thai_text(title, 17.0 * k, true, TextAlign::Center));
    let distance = if far { format!("{:.1} {}", length / 1000.0, say("กม.", "km")) } else { format!("{length:.0} {metres}") };
    let subtitle = given("subtitle").unwrap_or_else(|| {
        if thai {
            format!("ผ่านหลุมเจาะ {} บ่อ ระยะทาง {distance}", wells.len())
        } else {
            format!("Through {} wells, {distance}", wells.len())
        }
    });
    l.add("Subtitle", (ix, edge + 11.0 * k, iw, 6.0 * k), thai_text(subtitle, 10.0 * k, false, TextAlign::Center));
    // The ends, named and turned to the compass, over the axes they stand on.
    let used = page(a1 - a0);
    let (left, right) = (ix + (iw - used) / 2.0, ix + (iw + used) / 2.0);
    for (name, x, align, mark, way) in [
        ("Start", left, TextAlign::Left, letter.clone(), ends.map(|(a, b)| heading(b, a))),
        ("End", right - 60.0 * k, TextAlign::Right, format!("{letter}′"), ends.map(|(a, b)| heading(a, b))),
    ] {
        l.add(format!("{name} Letter"), (x, edge + 8.0 * k, 60.0 * k, 9.0 * k), thai_text(mark, 18.0 * k, true, align));
        if let Some((th, en)) = way {
            l.add(format!("{name} Direction"), (x, edge + 16.5 * k, 60.0 * k, 5.0 * k), thai_text(say(th, en), 8.5 * k, false, align));
        }
    }
    // Only as wide as the axes and their numbers: the drawing's next section stands beside this one.
    let fw = (right - left + 22.0 * k).min(iw);
    let mut kind = frame_kind(s, &drawing, fw, FrameShape::Rectangle);
    if let ElementKind::MapFrame { scale: sc, border_width, exclude, hide_graticule, center, bearing, pitch, .. } = &mut kind {
        (*sc, *border_width, *hide_graticule) = (scale, 0.0, true);
        (*center, *bearing, *pitch) = (middle, 0.0, 0.0);
        exclude.clone_from(&left_out);
    }
    let main = l.add("Section", (ix + (iw - fw) / 2.0, top, fw, fh), kind);
    let height = if levelled {
        say("ระดับ (ม. รทก.)", "Height (m above sea level)")
    } else {
        say("ความลึกจากปากบ่อ (ม.)", "Depth below the wellhead (m)")
    };
    for (name, x, turn) in [("Left Axis", left - 14.0 * k, 270.0), ("Right Axis", right + 14.0 * k, 90.0)] {
        let mut t = thai_text(height.clone(), 9.0 * k, false, TextAlign::Center);
        if let ElementKind::Text { rotation, .. } = &mut t {
            *rotation = turn;
        }
        // Turned about its centre.
        let (tw, th) = (70.0 * k, 5.0 * k);
        l.add(name, (x - tw / 2.0, top + over + page((zhi - zlo) * ve) / 2.0 - th / 2.0, tw, th), t);
    }
    let along = if far {
        say("ระยะทางตามแนวตัด (กม.)", "Distance along the section (km)")
    } else {
        say("ระยะทางตามแนวตัด (ม.)", "Distance along the section (m)")
    };
    l.add("Distance Axis", (ix, top + fh - 5.0 * k, iw, 5.0 * k), thai_text(along, 9.0 * k, false, TextAlign::Center));

    // Under it: the legend, the map of the line and the particulars, side by side.
    let (by, gap) = (top + fh + 2.0 * k, 2.5 * k);
    let bh = h - edge - 3.0 * k - by;
    let (lw, mw) = ((iw - 2.0 * gap) * 0.47, (iw - 2.0 * gap) * 0.25);
    let nw = iw - 2.0 * gap - lw - mw;
    let boxed = |l: &mut Layout, name: &str, head: String, x: f64, w: f64| -> (f64, f64, f64, f64) {
        l.add(format!("{name} Box"), (x, by, w, bh), pub_box(clear, ink, 0.6));
        l.add(
            format!("{name} Heading"),
            (x + 2.0 * k, by + 0.8 * k, w - 4.0 * k, 5.5 * k),
            thai_text(head, 9.5 * k, true, TextAlign::Center),
        );
        (x + 2.0 * k, by + 7.0 * k, w - 4.0 * k, bh - 8.5 * k)
    };
    let legend_box = boxed(&mut l, "Legend", say("คำอธิบายสัญลักษณ์", "Legend"), ix, lw);
    let map_box = boxed(&mut l, "Map", say("แผนที่แสดงแนวตัด", "Location of the section"), ix + lw + gap, mw);
    let note_box = boxed(&mut l, "Notes", say("ข้อมูลภาพตัด", "About the section"), ix + lw + mw + 2.0 * gap, nw);
    let mut look = LegendLook::default();
    look.set_name(&base, &say("ชนิดดินและหิน", "Soil and rock"));
    look.set_name(&format!("{base}_Lines"), &say("รอยต่อชั้น", "Contacts"));
    look.set_name(&format!("{base}_Levels"), &say("ระดับ", "Levels"));
    look.set_name(&format!("{base}_Wells"), &say("หลุมเจาะ", "Borehole"));
    for t in [&mut look.title, &mut look.layer, &mut look.label] {
        t.font_name = Some(THAI_FONT.into());
    }
    (look.layer.bold, look.layer.size, look.label.size) = (true, 10.0 * k, 9.5 * k);
    (look.patch_width, look.patch_height, look.spacing) = (32.0 * k, 14.0 * k, 0.5 * k);
    look.line_patch = rustgis_map::layout::LinePatch::Straight;
    left_out.extend([format!("{base}_Axes"), format!("{base}_Texts")]);
    l.add(
        "Legend",
        legend_box,
        ElementKind::Legend {
            frame: main,
            title: String::new(),
            all_classes: false,
            hide_other: true,
            show_no_data: false,
            exclude: left_out,
            layer_order: vec![base.clone(), format!("{base}_Lines"), format!("{base}_Levels"), format!("{base}_Wells")],
            column_breaks: vec![format!("{base}_Lines")],
            look: Box::new(look),
            columns: 2,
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
        format!("{} 1:{}", say("มาตราส่วนแนวนอน", "Horizontal scale"), commas(scale)),
        format!("{} 1:{}", say("มาตราส่วนแนวตั้ง", "Vertical scale"), commas(scale / ve)),
        if thai { format!("ขยายแนวตั้ง {ve} เท่า") } else { format!("Vertical exaggeration {ve}×") },
    ];
    let datum = say("ระดับน้ำทะเลปานกลาง (รทก.)", "mean sea level");
    let datum = given("datum").unwrap_or(if levelled { datum } else { say("ปากบ่อ", "the wellheads") });
    notes.push(format!("{}: {datum}", say("ระดับอ้างอิง", "Datum")));
    notes.push(format!("{}: {}", say("ที่มาของข้อมูล", "Sources"), given("sources").unwrap_or_else(|| say("(แหล่งข้อมูล)", "(sources)"))));
    notes.push(format!("{}: {}", say("จัดทำโดย", "Prepared by"), given("author").unwrap_or_else(|| say("(ชื่อผู้จัดทำ)", "(name)"))));
    notes.push(format!("{}: {}", say("วันที่", "Date"), if thai { "{thaidate}" } else { "{date}" }));
    let caution = say("หมายเหตุ: ชั้นระหว่างบ่อเป็นการแปลความจากหลุมเจาะ", "Note: between the wells, the section is interpreted");
    notes.push(given("note").map_or(caution.clone(), |n| format!("{caution}\n{n}")));
    let face = rustgis_render::layout::TextFace { font_name: Some(THAI_FONT), aligned: true, ..Default::default() };
    let notes = rustgis_render::layout::wrap_text(&notes.join("\n"), note_box.2, 9.0 * k, face);
    l.add("Notes", note_box, thai_text(notes, 9.0 * k, false, TextAlign::Left));

    let placed = locate(s, &base, &letter, &wells, pt(7.0))?;
    let map_frame = placed.as_ref().map(|(map, _)| {
        let (x, y, w, h) = map_box;
        let mut kind = frame_kind(s, map, w, FrameShape::Rectangle);
        if let ElementKind::MapFrame { bearing, pitch, .. } = &mut kind {
            (*bearing, *pitch) = (0.0, 0.0);
        }
        let f = l.add("Location Map", (x, y, w, h - 7.5 * k), kind);
        l.add("North Arrow", (x + w - 8.0 * k, y + 1.0 * k, 7.0 * k, 9.0 * k), ElementKind::north_arrow(f));
        l.add("Scale Bar", (x, y + h - 7.0 * k, w, 7.0 * k), ElementKind::scale_bar(f));
        f
    });
    let elements = element_list(&l);
    s.project.layouts.push(l);
    let index = s.project.layouts.len() - 1;
    if let (Some(f), Some((_, line))) = (map_frame, &placed) {
        s.run("layout.frameZoom", &json!({"layout": index, "element": f, "to": "layer", "layer": line}))?;
        // Room for the names round the line.
        if let Some(ElementKind::MapFrame { scale, .. }) =
            s.project.layouts.get_mut(index).and_then(|l| l.element_mut(f)).map(|e| &mut e.kind)
        {
            *scale = round_scale(*scale * 1.6);
        }
    }
    (s.project.active_map, s.active_layer) = (here, active);
    s.active_layout = Some(index);
    if let Some(cut) = cut {
        s.notify(cut, false);
    }
    if !patterned.is_empty() {
        s.notify(
            format!("No rock pattern is known for {}: drawn in its colour alone (Symbology › Fills adds one)", patterned.join(", ")),
            false,
        );
    }
    if !has_water {
        s.notify(
            "No water levels are drawn: give wells, wellsId and wellsWater (the depth to water), or run Bore Lines with a water field"
                .to_string(),
            false,
        );
    }
    if placed.is_none() {
        s.notify("The wells' places aren't in the drawing: the sheet has no location map".to_string(), false);
    }
    Ok(json!({"layout": index, "name": sheet, "scale": scale, "verticalScale": scale / ve, "exaggeration": ve, "elements": elements}))
}

/// Whether a unit's name says it is an aquifer, and not what confines one.
pub(super) fn is_aquifer(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n.starts_with("ชั้นน้ำ") || (n.contains("aquifer") && !n.contains("non"))
}

/// Whether a unit's name says it confines an aquifer.
fn is_confining(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n.contains("กั้นน้ำ") || ["confining", "aquitard", "aquiclude"].iter().any(|w| n.contains(w))
}

/// Aquifers' colours, from the top one down.
const AQUIFERS: [&str; 8] = ["#F9DC7C", "#8EC3E6", "#F3A868", "#A5D191", "#C8A7DA", "#F2B3BF", "#7FCAC0", "#DCC48A"];

/// Gives the drawing's units their rocks' colours, unless they are classed by unit already, and
/// patterns; aquifers named as such are coloured one by one, in the order they come in, and dotted.
/// The units with no pattern.
pub(super) fn style_units(s: &mut Session, id: u32) -> Result<Vec<String>, String> {
    let classed = |s: &Session| match s.map().layer(id).map(|l| &l.renderer) {
        Some(Renderer::Unique { field, classes, .. }) if field == "UNIT" => Some(classes.iter().map(|c| c.0.clone()).collect::<Vec<_>>()),
        _ => None,
    };
    let own = classed(s).is_some();
    let patterned = s.map().layer(id).is_some_and(|l| l.dataset.geometry_type == GeometryType::Polygon);
    if !own {
        s.run("layer.symbology", &json!({"layer": id, "type": "unique", "field": "UNIT"}))?;
    }
    let mut met: Vec<String> = Vec::new();
    if let Some(d) = s.map().layer(id).map(|l| &l.dataset)
        && let Some(f) = d.field_index("UNIT")
    {
        for u in (0..d.features.len()).filter_map(|r| text_of(d, r, f)) {
            if !met.contains(&u) {
                met.push(u);
            }
        }
    }
    let aquifers: Vec<&String> = met.iter().filter(|u| is_aquifer(u)).collect();
    let mut unknown = Vec::new();
    for unit in classed(s).unwrap_or_default() {
        let look = if let Some(i) = aquifers.iter().position(|a| **a == unit) {
            Some((AQUIFERS[i % AQUIFERS.len()], Rock::Sand))
        } else if is_confining(&unit) {
            Some((Rock::Clay.color(), Rock::Clay))
        } else {
            Rock::of(&unit).map(|r| (r.color(), r))
        };
        let Some((color, rock)) = look else {
            unknown.push(format!("'{unit}'"));
            continue;
        };
        if !own {
            s.run("layer.classStyle", &json!({"layer": id, "value": unit, "color": format!("{color}FF")}))?;
        }
        if patterned {
            s.run("layer.fillLayers", &json!({"layer": id, "value": unit, "fills": rock.fills()}))?;
        }
    }
    if aquifers.is_empty() {
        order(s, id, |v| Rock::of(v).map_or(f64::MAX, |r| f64::from(r as u8)));
    } else {
        order(s, id, |v| met.iter().position(|m| m == v).map_or(f64::MAX, |i| i as f64));
    }
    Ok(unknown)
}

/// Opens the map `name` on the globe, made like the project's first such map when it isn't there.
pub(super) fn globe_map(s: &mut Session, name: &str) -> Result<(), String> {
    let on_globe = |m: &Map| m.projection != Projection::Engineering;
    match s.project.maps.iter().position(|m| m.name == name && on_globe(m)) {
        Some(i) => s.project.active_map = i,
        None => {
            let like = s.project.maps.iter().find(|m| on_globe(m)).map(|m| (m.basemap, m.paper, m.tiles.clone(), m.projection.clone()));
            s.run("map.new", &json!({"name": name}))?;
            if let Some((basemap, paper, tiles, projection)) = like {
                let m = s.map_mut();
                (m.basemap, m.paper, m.tiles) = (basemap, paper, tiles);
                m.set_projection(projection);
            }
        }
    }
    Ok(())
}

/// Takes a layer an earlier run put on the active map off it, when this one has none such.
pub(super) fn drop_layer(s: &mut Session, name: &str) -> Result<(), String> {
    if let Some(id) = s.map().layer_by_name(name).map(|l| l.id) {
        s.run("layer.remove", &json!({"layer": id}))?;
    }
    Ok(())
}

/// Makes, or brings up to date, the map of where the section runs: its wells and its line, on the
/// basemap of the project's first map with a place on the globe. The map's name and the line's
/// layer; `None` when the drawing doesn't say where its wells are.
fn locate(s: &mut Session, base: &str, letter: &str, wells: &[Well], size: f32) -> Result<Option<(String, String)>, String> {
    let places: Vec<(&str, Coord)> = wells.iter().filter_map(|w| Some((w.id.as_str(), w.place?))).collect();
    let (Some(start), Some(end), true) = (places.first(), places.last(), places.len() > 1) else { return Ok(None) };
    let name = format!("{base}_Location");
    globe_map(s, &name)?;
    let map = s.map().name.clone();
    let mut line = dataset(format!("{name}_Line"), GeometryType::Polyline, None, &["LINE"]);
    line.push_next(Some(Geometry::Line(vec![places.iter().map(|p| p.1).collect()])), vec![Cell::Text(format!("{letter}–{letter}′"))]);
    let mut points = dataset(format!("{name}_Wells"), GeometryType::Point, None, &["KIND", "TEXT"]);
    for (id, at) in &places {
        points.push_next(Some(Geometry::Point(*at)), vec![Cell::Text("well".into()), Cell::Text((*id).to_string())]);
    }
    let mut marks = dataset(format!("{name}_Ends"), GeometryType::Point, None, &["KIND", "TEXT"]);
    // Each letter on the side its end points to, clear of the wells' names.
    let west = start.1.x <= end.1.x;
    for (at, text, left) in [(start.1, letter.to_string(), west), (end.1, format!("{letter}′"), !west)] {
        marks.push_next(Some(Geometry::Point(at)), vec![Cell::Text(if left { "left" } else { "right" }.into()), Cell::Text(text)]);
    }
    let line_name = line.name.clone();
    let line = put_layer(s, line)?;
    s.run("layer.color", &json!({"layer": line, "color": "#C62828"}))?;
    s.run("layer.outline", &json!({"layer": line, "color": "#C62828", "width": 2.2}))?;
    let points = put_layer(s, points)?;
    s.run("layer.color", &json!({"layer": points, "color": "#FFFFFF"}))?;
    s.run("layer.outline", &json!({"layer": points, "color": "#1A1A1A", "width": 1.4}))?;
    style_texts(s, points, &[("well", size, Rgba::rgb(0x1A, 0x1A, 0x1A), false, LabelPlacement::AboveRight)]);
    let marks = put_layer(s, marks)?;
    let red = Rgba::rgb(0xC6, 0x28, 0x28);
    style_texts(
        s,
        marks,
        &[("left", size * 1.8, red, true, LabelPlacement::Left), ("right", size * 1.8, red, true, LabelPlacement::BelowRight)],
    );
    s.run("layer.color", &json!({"layer": marks, "color": "#00000000"}))?;
    s.run("layer.outline", &json!({"layer": marks, "color": "#00000000", "width": 0}))?;
    Ok(Some((map, line_name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_is_told_by_its_name_in_thai_or_english() {
        for (name, rock) in [
            ("ดินเหนียว", Rock::Clay),
            ("ดินเหนียวปนทราย", Rock::SandyClay),
            ("Sandy clay", Rock::SandyClay),
            ("ทรายแป้ง", Rock::Silt),
            ("ทรายละเอียด", Rock::FineSand),
            ("ทราย", Rock::Sand),
            ("Coarse sand", Rock::CoarseSand),
            ("กรวดปนทราย", Rock::Gravel),
            ("หินทราย", Rock::Sandstone),
            ("หินดินดาน", Rock::Shale),
            ("Limestone", Rock::Limestone),
            ("หินแกรนิต", Rock::Granite),
        ] {
            assert_eq!(Rock::of(name), Some(rock), "{name}");
        }
        assert_eq!(Rock::of("Aquifer 2"), None);
    }

    #[test]
    fn the_ends_are_named_by_the_compass() {
        let o = Coord::new(100.0, 14.0);
        assert_eq!(heading(o, Coord::new(100.0, 15.0)).1, "N");
        assert_eq!(heading(o, Coord::new(101.0, 13.0)).1, "SE");
        assert_eq!(heading(o, Coord::new(99.0, 14.0)).1, "W");
        assert_eq!((commas(210_000.0), commas(950.0)), ("210,000".to_string(), "950".to_string()));
    }
}
