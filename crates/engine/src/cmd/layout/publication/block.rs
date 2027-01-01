//! A block diagram's sheet (ARutGIS): the ground between wells as a solid block, whole and with
//! its aquifers lifted apart, each with its thickness and volume; or the rocks of the wells' logs as
//! one, whole and with its front cut out.

use rustgis_analysis::block::{Block, BlockFace, BlockView, Shape, block};
use rustgis_analysis::lithology::{Cut, LithoBed, LithoWell, lithology};
use rustgis_data::{Dataset, Geometry, GeometryType, Value as Cell, raster::Crs};
use rustgis_map::Projection;
use rustgis_map::symbology::LabelPlacement;

use super::blockplan::{aimed, plan, say_blank, told};
use super::fence::{boxed, legend, location, north_mark, zoom_location};
use super::section::{commas, dataset, drop_layer, globe_map, is_aquifer, put_layer, step, style_lines, style_texts, style_units, text_of};
use super::well::{GROUP, ID, TOP, UNIT, field, interval_table, number, wells_layer};
use super::*;

/// Whether a layer is the prisms Aquifer Block made, on the globe.
pub(crate) fn is_block(d: &Dataset) -> bool {
    d.geometry_type == GeometryType::Polygon
        && d.coord_crs() != Crs::Engineering
        && ["ORDER", "UNIT", "WELL_C", "TOP_A", "BOT_C", "VOLUME_M3"].iter().all(|f| d.field_index(f).is_some())
}

/// Block Sheet: a layout of an Aquifer Block layer.
pub(crate) fn block_sheet(s: &mut Session, p: &Value) -> CmdResult {
    let thai = match ps(p, "language").unwrap_or("th") {
        "th" => true,
        "en" => false,
        l => return Err(format!("unknown language '{l}' (th, en)")),
    };
    let say = |th: &str, en: &str| if thai { th.to_string() } else { en.to_string() };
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
    let (base, prisms) = (prisms.name.clone(), prisms.dataset.clone());
    let room = Room::of(p)?;
    let view = room.view(p)?;
    // The aquifers alone are lifted apart, where the names tell them.
    let unit = prisms.field_index("UNIT").ok_or("the block has no field UNIT")?;
    let told = (0..prisms.features.len()).any(|r| is_aquifer(&prisms.value(r, unit).to_string()));
    let drawn = block(&prisms, view, |u| !told || is_aquifer(u))?;
    // The names stand in a column right of the units, in their order, none on another.
    let right = room.right(&view);
    let mut above = f64::MAX;
    let mut column = Vec::new();
    for u in &drawn.units {
        let Some(c) = u.side else { continue };
        let at = Coord::new(right + view.width + 3.0 * room.k, c.y.min(above - 15.5 * room.k));
        above = at.y;
        let (thick, volume) = (figure(u.volume / u.area.max(1.0)), figure(u.volume / 1e6));
        let least = if u.at_least { "≥ " } else { "" };
        let of = if thai {
            format!("{}¦หนาเฉลี่ย {least}{thick} ม.¦{least}{volume} ล้าน ลบ.ม.", u.unit)
        } else {
            format!("{}¦{least}{thick} m thick¦{least}{volume} million m³", u.unit)
        };
        column.push((Some(Coord::new(c.x + right, c.y)), at, of));
    }
    let (n, m) = (drawn.units.len(), drawn.wells.len());
    let cover = figure(drawn.units.iter().map(|u| u.area).fold(0.0, f64::max) / 1e6);
    let mut notes = vec![
        say("ผิวชั้นเชื่อมตรงจากบ่อถึงบ่อ ไม่รวมนอกแนวบ่อ", "Straight from well to well, nothing beyond the outer ones"),
        say("ปริมาตรรวมดินและน้ำ ไม่ใช่ปริมาณน้ำที่สูบได้", "Volumes are of the ground, not of water to be drawn"),
    ];
    if drawn.units.iter().any(|u| u.at_least) {
        notes.push(say("≥ คือบางบ่อเจาะไม่ทะลุชั้นนั้น", "≥ marks a unit some wells don't go through"));
    }
    let words = Words {
        thai,
        base,
        suffix: "Block",
        beside: if told {
            say("แยกเฉพาะชั้นน้ำ", "The aquifers apart")
        } else {
            say("แยกทีละชั้น", "The units apart")
        },
        title: say("แบบจำลองชั้นน้ำบาดาล 3 มิติ (Block Diagram)", "Hydrogeologic Block Diagram"),
        subtitle: if thai {
            format!("ชั้นใต้ดิน {n} ชั้น จากหลุมเจาะ {m} บ่อ พื้นที่ {cover} ตร.กม.")
        } else {
            format!("{n} units from {m} wells over {cover} km²")
        },
        column,
        notes,
    };
    publish(s, p, &room, view, &drawn, words)
}

/// A number as it is read: to a tenth under a hundred, else whole.
fn figure(v: f64) -> String {
    if v < 100.0 { format!("{v:.1}") } else { commas(v) }
}

/// The page, millimetres, and the parts of it round the two drawings.
struct Room {
    w: f64,
    h: f64,
    /// The page's size against A4's.
    k: f64,
    edge: f64,
    ix: f64,
    iw: f64,
    top: f64,
    fh: f64,
    ruler: f64,
    names: f64,
    between: f64,
    over: f64,
    under: f64,
}

impl Room {
    fn of(p: &Value) -> Result<Room, String> {
        let page = json!({"page": ps(p, "page").unwrap_or("a4"), "orientation": "landscape", "width": null, "height": null});
        let (w, h) = page_size(&page, None)?;
        let k = w.min(h) / 210.0;
        let edge = 8.0 * k;
        let (top, foot) = (edge + 18.0 * k, 50.0 * k);
        Ok(Room {
            w,
            h,
            k,
            edge,
            ix: edge + 4.0 * k,
            iw: w - 2.0 * (edge + 4.0 * k),
            top,
            fh: h - edge - foot - 3.0 * k - top,
            // The ruler left of the first drawing, the names right of the second.
            ruler: 20.0 * k,
            names: 36.0 * k,
            between: 4.0 * k,
            over: 16.0 * k,
            under: 3.0 * k,
        })
    }

    /// How the block is seen, as the command was asked, and the room each of its drawings has.
    fn view(&self, p: &Value) -> Result<BlockView, String> {
        let number = |k: &str, low: f64, high: f64| match p.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_f64().filter(|v| (low..=high).contains(v)).map(Some).ok_or_else(|| format!("{k} is a number, {low} to {high}")),
        };
        Ok(BlockView {
            heading: number("heading", -360.0, 360.0)?.unwrap_or(-30.0),
            exaggeration: number("exaggeration", 0.1, 1_000.0)?,
            width: (self.iw - self.ruler - self.names - self.between) / 2.0,
            height: self.fh - self.over - self.under,
        })
    }

    /// How far right of the first drawing the second is.
    fn right(&self, view: &BlockView) -> f64 {
        view.width + self.between
    }
}

/// What a block's sheet says besides its drawings.
struct Words {
    /// Whether it is written in Thai, else in English.
    thai: bool,
    /// The layer the drawing is made of.
    base: String,
    /// What the drawing's map is named by, after the layer.
    suffix: &'static str,
    /// Over the second drawing.
    beside: String,
    title: String,
    subtitle: String,
    /// The texts right of the drawings: the place each belongs to, where it stands, and it.
    column: Vec<(Option<Coord>, Coord, String)>,
    notes: Vec<String>,
}

/// Makes a block's drawing, on a map of its own, and its layout.
fn publish(s: &mut Session, p: &Value, room: &Room, view: BlockView, drawn: &Block, words: Words) -> CmdResult {
    let (thai, base) = (words.thai, words.base.clone());
    let base = base.as_str();
    if s.project.layouts.len() >= crate::project::MAX_LAYOUTS {
        return Err(format!("a project holds at most {} layouts; remove one first", crate::project::MAX_LAYOUTS));
    }
    let say = |th: &str, en: &str| if thai { th.to_string() } else { en.to_string() };
    let given = |k: &str| ps(p, k).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let Room { w, h, k, edge, ix, iw, top, fh, ruler, over, under, .. } = *room;
    let (here, active) = (s.project.active_map, s.active_layer);
    let name = format!("{base}_{}", words.suffix);
    match s.project.maps.iter().position(|m| m.name == name && m.projection == Projection::Engineering) {
        Some(i) => s.project.active_map = i,
        None => {
            s.run("map.new", &json!({"name": name}))?;
            s.map_mut().set_projection(Projection::Engineering);
        }
    }
    let drawing = s.map().name.clone();
    // A millimetre of the page is a metre of the drawing.
    const SCALE: f64 = 1_000.0;
    let right = room.right(&view);
    let mut units = dataset(format!("{base}_Units"), GeometryType::Polygon, Some(Crs::Engineering), &["UNIT"]);
    let mut shades = dataset(format!("{base}_Shades"), GeometryType::Polygon, Some(Crs::Engineering), &["KIND"]);
    // The legend's order is the order the units come in: from the top one down.
    let order = |f: &&BlockFace| drawn.units.iter().position(|u| u.unit == f.unit);
    let mut faces: Vec<(&BlockFace, f64)> =
        drawn.whole.faces.iter().map(|f| (f, 0.0)).chain(drawn.apart.faces.iter().map(|f| (f, right))).collect();
    faces.sort_by_key(|(f, _)| order(f));
    let moved = |shape: &Shape, dx: f64| -> Shape {
        let ring = |r: &Vec<Coord>| r.iter().map(|c| Coord::new(c.x + dx, c.y)).collect::<Vec<_>>();
        shape.iter().map(|g| g.iter().map(ring).collect()).collect()
    };
    for (f, dx) in faces {
        units.push_next(Some(Geometry::Polygon(moved(&f.shape, dx))), vec![Cell::Text(f.unit.clone())]);
    }
    for (drawing, dx) in [(&drawn.whole, 0.0), (&drawn.apart, right)] {
        for (shape, shade) in &drawing.shades {
            shades.push_next(Some(Geometry::Polygon(moved(shape, dx))), vec![Cell::Text(shade.to_string())]);
        }
    }
    // A shade no face has is no class of the layer.
    let mut tones = vec![("1", "#00000014"), ("2", "#00000028"), ("3", "#0000003C")];
    tones.retain(|(kind, _)| [&drawn.whole, &drawn.apart].iter().any(|d| d.shades.iter().any(|(_, shade)| shade.to_string() == *kind)));
    let mut lines = dataset(format!("{base}_Bores"), GeometryType::Polyline, Some(Crs::Engineering), &["KIND"]);
    let mut frame = dataset(format!("{base}_Ruler"), GeometryType::Polyline, Some(Crs::Engineering), &["KIND"]);
    let mut texts = dataset(format!("{base}_Texts"), GeometryType::Point, Some(Crs::Engineering), &["KIND", "TEXT"]);
    let draw = |d: &mut Dataset, kind: &str, line: Vec<Coord>| {
        d.push_next(Some(Geometry::Line(vec![line])), vec![Cell::Text(kind.into())]);
    };
    let write = |d: &mut Dataset, kind: &str, at: Coord, text: String| {
        d.push_next(Some(Geometry::Point(at)), vec![Cell::Text(kind.into()), Cell::Text(text)]);
    };
    let shift = |c: Coord, dx: f64, dy: f64| Coord::new(c.x + dx * k, c.y + dy * k);
    for well in &drawn.wells {
        draw(&mut lines, "well", vec![shift(well.head, 0.0, 2.6), well.head]);
        write(&mut texts, "well", shift(well.head, 0.0, 2.8), well.id.clone());
    }
    for (from, at, of) in words.column {
        if let Some(c) = from {
            draw(&mut frame, "lead", vec![shift(c, 0.6, 0.0), at]);
        }
        write(&mut texts, "unit", shift(at, 0.8, 0.0), of);
    }
    let levelled = drawn.wells.iter().any(|w| w.top != 0.0);
    let rise = drawn.exaggeration / drawn.metres;
    if let Some(left) = drawn.wells.iter().min_by(|a, b| a.head.x.total_cmp(&b.head.x)) {
        let low = left.bottom;
        let dz = step((left.top - low).max(1.0), 5.0);
        let at = |z: f64| Coord::new(left.head.x - 6.5 * k, left.head.y + (z - left.top) * rise);
        let (from, to) = ((low / dz).ceil() as i64, (left.top / dz).floor() as i64);
        draw(&mut frame, "ruler", vec![at(left.top), at(low)]);
        let height = if levelled {
            say("ระดับ¦(ม. รทก.)", "Height¦(m, msl)")
        } else {
            say("ความลึก¦(ม.)", "Depth¦(m)")
        };
        write(&mut texts, "ruler", shift(at(left.top), 0.0, 1.0), height);
        for i in from..=to {
            let z = i as f64 * dz;
            draw(&mut frame, "ruler", vec![at(z), shift(at(z), -1.4, 0.0)]);
            write(&mut texts, "left", shift(at(z), -1.8, 0.0), format!("{}", (z * 1e6).round() / 1e6 + 0.0));
        }
    }
    let head = view.height + over - 7.0 * k;
    write(&mut texts, "head", Coord::new(view.width / 2.0, head), say("ก้อนชั้นใต้ดินทั้งหมด", "The whole block"));
    write(&mut texts, "head", Coord::new(right + view.width / 2.0, head), words.beside);
    let compass = Coord::new(iw - ruler - 8.0 * k, view.height + over - 12.0 * k);
    north_mark(&mut frame, &mut texts, compass, drawn.north, &say("น", "N"), k);

    let unit_layer = put_layer(s, units)?;
    let unpatterned = style_units(s, unit_layer)?;
    s.run("layer.outline", &json!({"layer": unit_layer, "color": "#3A2C22", "width": 0.8}))?;
    let shade_layer = put_layer(s, shades)?;
    s.run("layer.symbology", &json!({"layer": shade_layer, "type": "unique", "field": "KIND"}))?;
    for (kind, color) in tones {
        s.run("layer.classStyle", &json!({"layer": shade_layer, "value": kind, "color": color}))?;
    }
    s.run("layer.outline", &json!({"layer": shade_layer, "color": "#00000000", "width": 0}))?;
    let ink = Rgba::rgb(0x1A, 0x1A, 0x1A);
    let bores = put_layer(s, lines)?;
    style_lines(s, bores, &[("well", "#1A1A1A", 2.4, None, &say("หลุมเจาะ", "Borehole"))])?;
    let frame = put_layer(s, frame)?;
    style_lines(s, frame, &[("ruler", "#1A1A1A", 1.1, None, ""), ("lead", "#1A1A1A", 0.9, None, ""), ("north", "#1A1A1A", 1.6, None, "")])?;
    let texts = put_layer(s, texts)?;
    let pt = |v: f64| (v * k * 96.0 / 72.0) as f32;
    style_texts(
        s,
        texts,
        &[
            ("head", pt(10.0), ink, true, LabelPlacement::Center),
            ("unit", pt(7.5), ink, false, LabelPlacement::Right),
            ("well", pt(7.0), ink, true, LabelPlacement::Above),
            ("left", pt(7.5), ink, false, LabelPlacement::Left),
            ("ruler", pt(7.0), ink, false, LabelPlacement::AboveLeft),
            ("north", pt(9.0), ink, true, LabelPlacement::Center),
        ],
    );
    s.run("layer.color", &json!({"layer": texts, "color": "#00000000"}))?;
    s.run("layer.outline", &json!({"layer": texts, "color": "#00000000", "width": 0}))?;
    let middle = Coord::new(iw / 2.0 - ruler, fh / 2.0 - under);
    let middle = s.map().to_lonlat(middle).ok_or("the drawing is too large")?;

    let (sheet, cut) = unique_name(
        s,
        "Block Diagram",
        "the name given",
        &crate::cmd::within("name", "a layout's name", &given("name").unwrap_or_else(|| name.clone()), crate::cmd::MAX_NAME)?,
    );
    let mut l = Layout::new(sheet.clone(), w, h);
    l.add("Neatline", (edge, edge, w - 2.0 * edge, h - 2.0 * edge), pub_box(Rgba::new(0, 0, 0, 0), ink, 1.4));
    let title = given("title").unwrap_or(words.title);
    l.add("Title", (ix, edge + 2.0 * k, iw, 9.0 * k), thai_text(title, 17.0 * k, true, TextAlign::Center));
    let subtitle = given("subtitle").unwrap_or(words.subtitle);
    l.add("Subtitle", (ix, edge + 10.5 * k, iw, 6.0 * k), thai_text(subtitle, 10.0 * k, false, TextAlign::Center));
    let mut kind = frame_kind(s, &drawing, iw, FrameShape::Rectangle);
    if let ElementKind::MapFrame { scale, border_width, hide_graticule, center, bearing, pitch, .. } = &mut kind {
        (*scale, *border_width, *hide_graticule) = (SCALE, 0.0, true);
        (*center, *bearing, *pitch) = (middle, 0.0, 0.0);
    }
    let main = l.add("Block", (ix, top, iw, fh), kind);
    let by = top + fh + 1.0 * k;
    let bh = h - edge - 3.0 * k - by;
    let gap = 2.5 * k;
    let (lw, mw) = ((iw - 2.0 * gap) * 0.42, (iw - 2.0 * gap) * 0.27);
    let nw = iw - 2.0 * gap - lw - mw;
    let legend_box = boxed(&mut l, "Legend", say("คำอธิบายสัญลักษณ์", "Legend"), (ix, by, lw, bh), k);
    let map_box = boxed(&mut l, "Map", say("แผนที่แสดงพื้นที่", "Location"), (ix + lw + gap, by, mw, bh), k);
    let note_box = boxed(&mut l, "Notes", say("ข้อมูลแผนภาพ", "About the diagram"), (ix + lw + mw + 2.0 * gap, by, nw, bh), k);
    let shown = [(format!("{base}_Units"), say("ชั้นใต้ดิน", "Units")), (format!("{base}_Bores"), say("หลุมเจาะ", "Boreholes"))];
    let hidden = ["Ruler", "Texts", "Shades"].map(|n| format!("{base}_{n}")).to_vec();
    l.add("Legend", legend_box, legend(main, &shown, hidden, k));
    let ve = (drawn.exaggeration * 100.0).round() / 100.0;
    let mut notes = vec![
        format!("{} 1:{}", say("มาตราส่วนแนวซ้ายขวา", "Scale from left to right"), commas(drawn.metres * 1000.0)),
        if thai { format!("ขยายแนวตั้ง {ve} เท่า") } else { format!("Vertical exaggeration {ve}×") },
    ];
    notes.extend(words.notes);
    notes.push(format!("{}: {}", say("ที่มาของข้อมูล", "Sources"), given("sources").unwrap_or_else(|| say("(แหล่งข้อมูล)", "(sources)"))));
    notes.push(format!("{}: {}", say("จัดทำโดย", "Prepared by"), given("author").unwrap_or_else(|| say("(ชื่อผู้จัดทำ)", "(name)"))));
    notes.push(format!("{}: {}", say("วันที่", "Date"), if thai { "{thaidate}" } else { "{date}" }));
    notes.extend(given("note"));
    let face = rustgis_render::layout::TextFace { font_name: Some(THAI_FONT), aligned: true, ..Default::default() };
    let notes = rustgis_render::layout::wrap_text(&notes.join("\n"), note_box.2, 8.5 * k, face);
    l.add("Notes", note_box, thai_text(notes, 8.5 * k, false, TextAlign::Left));

    let (map, line) = area_map(s, base, drawn, pt(6.0))?;
    let f = location(s, &mut l, &map, map_box, k);
    let elements = element_list(&l);
    s.project.layouts.push(l);
    let index = s.project.layouts.len() - 1;
    zoom_location(s, index, f, &line)?;
    (s.project.active_map, s.active_layer) = (here, active);
    s.active_layout = Some(index);
    if let Some(cut) = cut {
        s.notify(cut, false);
    }
    if !unpatterned.is_empty() {
        s.notify(
            format!("No rock pattern is known for {}: drawn in its colour alone (Symbology › Fills adds one)", unpatterned.join(", ")),
            false,
        );
    }
    let units: Vec<Value> =
        drawn.units.iter().map(|u| json!({"unit": u.unit, "areaM2": u.area, "volumeM3": u.volume, "atLeast": u.at_least})).collect();
    Ok(json!({"layout": index, "name": sheet, "heading": view.heading, "exaggeration": ve, "units": units, "elements": elements}))
}

/// Lithology Block: the rocks of the wells' logs as a solid block, whole and with its front cut out.
pub(crate) fn lithology_sheet(s: &mut Session, p: &Value) -> CmdResult {
    let thai = match ps(p, "language").unwrap_or("th") {
        "th" => true,
        "en" => false,
        l => return Err(format!("unknown language '{l}' (th, en)")),
    };
    let say = |th: &str, en: &str| if thai { th.to_string() } else { en.to_string() };
    let Logged { name, wells, left, nameless, grouped } = logged(s, p)?;
    let plan = plan(s, p)?;
    let room = Room::of(p)?;
    let view = room.view(&aimed(p, &wells, &plan)?)?;
    let mut drawn = lithology(&wells, view, &plan)?;
    let guided = grouped && nameless == 0;
    let all: f64 = drawn.units.iter().map(|u| u.volume).sum();
    drawn.units.sort_by(|a, b| b.volume.total_cmp(&a.volume));
    let x = room.right(&view) + view.width + 3.0 * room.k;
    let gap = (view.height / (drawn.units.len() as f64 + 1.0)).min(12.0 * room.k);
    let start = view.height / 2.0 + gap * (drawn.units.len() as f64 - 1.0) / 2.0;
    let mut column = vec![(None, Coord::new(x, start + gap), say("ปริมาตรแต่ละชนิด¦(ล้าน ลบ.ม.)", "Volume of each¦(million m³)"))];
    for (i, u) in drawn.units.iter().enumerate() {
        let (share, volume) = (u.volume / all.max(1.0) * 100.0, figure(u.volume / 1e6));
        let of = format!("{}¦{volume} ({share:.0}%)", u.unit);
        column.push((None, Coord::new(x, start - gap * i as f64), of));
    }
    let (n, m) = (drawn.units.len(), drawn.wells.len());
    let cover = figure(drawn.units.iter().map(|u| u.area).fold(0.0, f64::max) / 1e6);
    let words = Words {
        thai,
        base: name,
        suffix: "Lithology",
        beside: if matches!(plan.cut, Cut::Line { .. }) {
            say("ตัดตามแนวที่กำหนด", "Cut along the line given")
        } else {
            say("ผ่าด้านหน้าให้เห็นข้างใน", "The front cut out")
        },
        title: say("แบบจำลองชนิดดินหิน 3 มิติ (Lithology Block)", "Lithology Block Diagram"),
        subtitle: if thai {
            format!("ดินหิน {n} ชนิด จากหลุมเจาะ {m} บ่อ พื้นที่ {cover} ตร.กม.")
        } else {
            format!("{n} rocks and soils from {m} wells over {cover} km²")
        },
        column,
        notes: told(&plan, thai)
            .into_iter()
            .chain([
                say("ระหว่างบ่อเป็นการประมาณจากบ่อใกล้เคียง ไม่ใช่ข้อมูลที่เจาะพบ", "Between the wells: estimated from those near, not logged"),
                if guided {
                    say("เทียบชนิดดินหินเฉพาะภายในชั้นน้ำเดียวกัน", "Rocks are compared only within the same aquifer")
                } else {
                    say("เทียบชนิดดินหินที่ระดับเดียวกัน", "Rocks are compared at the same height")
                },
                say("ปริมาตรรวมดินและน้ำ ไม่ใช่ปริมาณน้ำที่สูบได้", "Volumes are of the ground, not of water to be drawn"),
            ])
            .collect(),
    };
    let out = publish(s, p, &room, view, &drawn, words)?;
    say_blank(s, &plan, drawn.share);
    say_estimate(s, &left, if grouped { nameless } else { 0 });
    Ok(out)
}

/// What a block of the rocks between wells leaves out, and that it is an estimate.
pub(super) fn say_estimate(s: &mut Session, left: &[String], nameless: usize) {
    if !left.is_empty() {
        s.notify(format!("{} well(s) have no beds, place or height and are left out: {}", left.len(), some(left)), false);
    }
    if nameless > 0 {
        s.notify(format!("{nameless} bed(s) name no aquifer, so rocks are compared by height and not within aquifers"), false);
    }
    s.notify("What lies between the wells is an estimate from the wells near it: have a geologist check it".to_string(), false);
}

/// The wells a lithology block is asked of, with their logs.
pub(super) struct Logged {
    /// The wells' layer.
    pub(super) name: String,
    pub(super) wells: Vec<LithoWell>,
    /// The IDs of those with no beds, place or height.
    pub(super) left: Vec<String>,
    /// How many beds name no aquifer.
    pub(super) nameless: usize,
    /// Whether the beds have a field of aquifers.
    pub(super) grouped: bool,
}

pub(super) fn logged(s: &Session, p: &Value) -> Result<Logged, String> {
    let layer = wells_layer(s, p)?;
    let (d, picked) = (layer.dataset.clone(), layer.selection.clone());
    let id = field(&d, p, "wellsId", ID)?.ok_or_else(|| format!("'{}' needs wellsId, its field of the wells' IDs", d.name))?;
    let top = field(&d, p, "wellsTop", TOP)?;
    let (beds, [bed_id, from, to, rock]) =
        interval_table(s, p, "logs", ("Unit", UNIT))?.ok_or("the project has no table of beds: give logs, with a row for each bed")?;
    let group = if ps(p, "logsGroup") == Some("none") { None } else { field(&beds, p, "logsGroup", GROUP)? };
    let placed = d.in_lonlat()?;
    let mut logs: BTreeMap<String, Vec<LithoBed>> = BTreeMap::new();
    let mut nameless = 0usize;
    for r in 0..beds.features.len() {
        let (Some(id), Some(from), Some(to), Some(rock)) =
            (text_of(&beds, r, bed_id), number(&beds, r, from), number(&beds, r, to), text_of(&beds, r, rock))
        else {
            continue;
        };
        if from < 0.0 || to <= from {
            continue;
        }
        let group = group.and_then(|f| text_of(&beds, r, f)).unwrap_or_default();
        nameless += usize::from(group.is_empty());
        logs.entry(id).or_default().push(LithoBed { from, to, rock, group });
    }
    let mut wells: Vec<LithoWell> = Vec::new();
    let mut left = Vec::new();
    for r in (0..d.features.len()).filter(|r| picked.is_empty() || picked.contains(r)) {
        let Some(id) = text_of(&d, r, id) else { continue };
        if wells.iter().any(|w| w.id == id) {
            continue;
        }
        let place = match placed.features.geometry(r) {
            Some(Geometry::Point(c)) => Some(*c),
            _ => None,
        };
        let height = top.map_or(Some(0.0), |f| number(&d, r, f));
        match (place, height, logs.remove(&id)) {
            (Some(place), Some(top), Some(mut beds)) => {
                beds.sort_by(|a, b| a.from.total_cmp(&b.from));
                wells.push(LithoWell { id, place, top, beds });
            }
            _ => left.push(id),
        }
    }
    Ok(Logged { name: d.name.clone(), wells, left, nameless, grouped: group.is_some() })
}

/// The first few of some names.
fn some(names: &[String]) -> String {
    let more = if names.len() > 5 { ", …" } else { "" };
    format!("{}{more}", names.iter().take(5).cloned().collect::<Vec<_>>().join(", "))
}

/// Makes, or brings up to date, the map of the ground the block covers. Its name and the outline's
/// layer.
fn area_map(s: &mut Session, base: &str, drawn: &Block, size: f32) -> Result<(String, String), String> {
    let name = format!("{base}_Area");
    globe_map(s, &name)?;
    let map = s.map().name.clone();
    let mut line = dataset(format!("{name}_Outline"), GeometryType::Polyline, None, &["KIND"]);
    line.push_next(Some(Geometry::Line(drawn.ground.clone())), vec![Cell::Text("outline".into())]);
    let mut points = dataset(format!("{name}_Wells"), GeometryType::Point, None, &["KIND", "TEXT"]);
    for w in &drawn.wells {
        points.push_next(Some(Geometry::Point(w.place)), vec![Cell::Text("well".into()), Cell::Text(w.id.clone())]);
    }
    let line_name = line.name.clone();
    let line = put_layer(s, line)?;
    s.run("layer.color", &json!({"layer": line, "color": "#C62828"}))?;
    s.run("layer.outline", &json!({"layer": line, "color": "#C62828", "width": 1.8}))?;
    if drawn.cut.is_none() {
        drop_layer(s, &format!("{name}_Cut"))?;
    }
    if let Some(cut) = &drawn.cut {
        let mut along = dataset(format!("{name}_Cut"), GeometryType::Polyline, None, &["KIND"]);
        along.push_next(Some(Geometry::Line(vec![cut.clone()])), vec![Cell::Text("cut".into())]);
        let along = put_layer(s, along)?;
        style_lines(s, along, &[("cut", "#1A1A1A", 1.6, Some([6.0, 3.0]), "")])?;
    }
    let points = put_layer(s, points)?;
    s.run("layer.color", &json!({"layer": points, "color": "#FFFFFF"}))?;
    s.run("layer.outline", &json!({"layer": points, "color": "#1A1A1A", "width": 1.3}))?;
    style_texts(s, points, &[("well", size, Rgba::rgb(0x1A, 0x1A, 0x1A), false, LabelPlacement::AboveRight)]);
    Ok((map, line_name))
}
