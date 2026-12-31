//! A fence diagram's sheet (ARutGIS): several geologic sections seen together at a slant, with a
//! legend, a map of the lines and its particulars.

use rustgis_analysis::fence::{Fence, FenceView, fence};
use rustgis_data::{Dataset, Geometry, GeometryType, Value as Cell, raster::Crs};
use rustgis_map::Projection;
use rustgis_map::layout::LayerNames;
use rustgis_map::symbology::LabelPlacement;

use super::section::{Well, commas, dataset, globe_map, put_layer, read_water, step, style_lines, style_texts, style_units};
use super::*;

/// Whether a layer is the panels of a geologic section, on the globe.
pub(crate) fn is_panels(d: &Dataset) -> bool {
    d.geometry_type == GeometryType::Polyline
        && d.coord_crs() != Crs::Engineering
        && ["SECTION", "UNIT", "WELL_A", "TOP_A", "BOT_B", "BASE_LINE"].iter().all(|f| d.field_index(f).is_some())
}

/// Fence Diagram: a layout of the sections of a Geologic Section layer.
pub(crate) fn fence_sheet(s: &mut Session, p: &Value) -> CmdResult {
    let thai = match ps(p, "language").unwrap_or("th") {
        "th" => true,
        "en" => false,
        l => return Err(format!("unknown language '{l}' (th, en)")),
    };
    let say = |th: &str, en: &str| if thai { th.to_string() } else { en.to_string() };
    let given = |k: &str| ps(p, k).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
    let number = |k: &str, low: f64, high: f64| match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|v| (low..=high).contains(v)).map(Some).ok_or_else(|| format!("{k} is a number, {low} to {high}")),
    };
    let (heading, exaggeration) = (number("heading", -360.0, 360.0)?, number("exaggeration", 0.1, 1_000.0)?);
    let layers = || s.project.maps.iter().flat_map(|m| &m.layers);
    let panels = match p.get("layer") {
        None | Some(Value::Null) => s
            .active_layer
            .and_then(|id| s.map().layer(id))
            .filter(|l| is_panels(&l.dataset))
            .or_else(|| layers().find(|l| is_panels(&l.dataset)))
            .ok_or("the project has no geologic section")?,
        Some(_) => {
            let id = s.layer_id(p)?;
            s.map().layer(id).filter(|l| is_panels(&l.dataset)).ok_or("give the panels Geologic Section made")?
        }
    };
    let (base, panels) = (panels.name.clone(), panels.dataset.clone());
    if s.project.layouts.len() >= crate::project::MAX_LAYOUTS {
        return Err(format!("a project holds at most {} layouts; remove one first", crate::project::MAX_LAYOUTS));
    }
    let (w, h) =
        page_size(&json!({"page": ps(p, "page").unwrap_or("a4"), "orientation": "landscape", "width": null, "height": null}), None)?;
    let k = w.min(h) / 210.0;
    let edge = 8.0 * k;
    let (ix, iw) = (edge + 4.0 * k, w - 2.0 * (edge + 4.0 * k));
    let (top, foot) = (edge + 18.0 * k, 50.0 * k);
    let fh = h - edge - foot - 3.0 * k - top;
    // Round the drawing: the ruler and its numbers, and the wells' names over it.
    let (side, over, under) = (16.0 * k, 9.0 * k, 4.0 * k);
    let view = FenceView { heading, exaggeration, width: iw - 2.0 * side, height: fh - over - under };
    let drawn = fence(&panels, view)?;
    let mut wells: Vec<Well> = drawn
        .wells
        .iter()
        .map(|w| Well { id: w.id.clone(), at: 0.0, top: w.top, bottom: w.bottom, place: Some(w.place), water: None })
        .collect();
    let has_water = read_water(s, p, &mut wells)?;

    let (here, active) = (s.project.active_map, s.active_layer);
    let name = format!("{base}_Fence");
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
    let mut units = dataset(format!("{base}_Units"), GeometryType::Polygon, Some(Crs::Engineering), &["UNIT"]);
    for f in &drawn.panels {
        units.push_next(Some(Geometry::Polygon(f.shape.clone())), vec![Cell::Text(f.unit.clone())]);
    }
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
    for (well, of) in drawn.wells.iter().zip(&wells) {
        for (a, b) in &well.seen {
            draw(&mut lines, "well", vec![*a, *b]);
        }
        draw(&mut lines, "well", vec![shift(well.head, 0.0, 2.0), well.head]);
        write(&mut texts, "well", shift(well.head, 0.0, 2.2), well.id.clone());
        // Water's sign on the well, where that stretch of it is seen.
        if let Some(z) = of.water {
            let y = well.head.y + (z - well.top) * drawn.rise();
            if well.seen.iter().any(|(a, b)| (b.y..=a.y).contains(&y)) {
                let c = Coord::new(well.head.x, y);
                draw(&mut frame, "mark", vec![c, shift(c, -1.3, 2.0), shift(c, 1.3, 2.0), c]);
                draw(&mut frame, "mark", vec![shift(c, -1.3, 0.0), shift(c, 1.3, 0.0)]);
                draw(&mut frame, "mark", vec![shift(c, -0.7, -0.7), shift(c, 0.7, -0.7)]);
            }
        }
    }
    for c in drawn.panels.iter().filter_map(|f| f.open) {
        write(&mut texts, "query", c, "?".into());
    }
    // Heights are read at the leftmost well, and hold along each well's own line from its head.
    let levelled = wells.iter().any(|w| w.top != 0.0);
    if let Some(left) = drawn.wells.iter().min_by(|a, b| a.head.x.total_cmp(&b.head.x)) {
        let low = drawn.wells.iter().map(|w| w.bottom).fold(f64::MAX, f64::min);
        let dz = step((left.top - low).max(1.0), 6.0);
        let at = |z: f64| Coord::new(left.head.x - 6.0 * k, left.head.y + (z - left.top) * drawn.rise());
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
    // North, as it lies on the drawing's ground.
    let compass = Coord::new(iw - 2.0 * side - 4.0 * k, view.height - 6.0 * k);
    north_mark(&mut frame, &mut texts, compass, drawn.north, &say("น", "N"), k);

    let unit_layer = put_layer(s, units)?;
    let unpatterned = style_units(s, unit_layer)?;
    s.run("layer.outline", &json!({"layer": unit_layer, "color": "#3A2C22", "width": 0.8}))?;
    let bores = put_layer(s, lines)?;
    style_lines(s, bores, &[("well", "#1A1A1A", 2.4, None, &say("หลุมเจาะ", "Borehole"))])?;
    let frame = put_layer(s, frame)?;
    style_lines(s, frame, &[("ruler", "#1A1A1A", 1.1, None, ""), ("mark", "#0D47A1", 1.5, None, ""), ("north", "#1A1A1A", 1.6, None, "")])?;
    let texts = put_layer(s, texts)?;
    let ink = Rgba::rgb(0x1A, 0x1A, 0x1A);
    let pt = |v: f64| (v * k * 96.0 / 72.0) as f32;
    style_texts(
        s,
        texts,
        &[
            ("well", pt(7.5), ink, true, LabelPlacement::Above),
            ("left", pt(7.5), ink, false, LabelPlacement::Left),
            ("ruler", pt(7.0), ink, false, LabelPlacement::AboveLeft),
            ("query", pt(7.5), ink, true, LabelPlacement::Center),
            ("north", pt(9.0), ink, true, LabelPlacement::Center),
        ],
    );
    s.run("layer.color", &json!({"layer": texts, "color": "#00000000"}))?;
    s.run("layer.outline", &json!({"layer": texts, "color": "#00000000", "width": 0}))?;
    let middle = Coord::new(view.width / 2.0, view.height / 2.0 + (over - under) / 2.0);
    let middle = s.map().to_lonlat(middle).ok_or("the drawing is too large")?;

    let (sheet, cut) = unique_name(
        s,
        "Fence Diagram",
        "the name given",
        &crate::cmd::within("name", "a layout's name", &given("name").unwrap_or_else(|| name.clone()), crate::cmd::MAX_NAME)?,
    );
    let mut l = Layout::new(sheet.clone(), w, h);
    let clear = Rgba::new(0, 0, 0, 0);
    l.add("Neatline", (edge, edge, w - 2.0 * edge, h - 2.0 * edge), pub_box(clear, ink, 1.4));
    let title = given("title").unwrap_or_else(|| say("แผนภาพรั้วแสดงชั้นใต้ดิน (Fence Diagram)", "Hydrogeologic Fence Diagram"));
    l.add("Title", (ix, edge + 2.0 * k, iw, 9.0 * k), thai_text(title, 17.0 * k, true, TextAlign::Center));
    let subtitle = given("subtitle").unwrap_or_else(|| {
        let (n, m) = (drawn.sections.len(), wells.len());
        if thai {
            format!("ภาพตัด {n} แนว ผ่านหลุมเจาะ {m} บ่อ")
        } else {
            format!("{n} sections through {m} wells")
        }
    });
    l.add("Subtitle", (ix, edge + 10.5 * k, iw, 6.0 * k), thai_text(subtitle, 10.0 * k, false, TextAlign::Center));
    let mut kind = frame_kind(s, &drawing, iw, FrameShape::Rectangle);
    if let ElementKind::MapFrame { scale, border_width, hide_graticule, center, bearing, pitch, .. } = &mut kind {
        (*scale, *border_width, *hide_graticule) = (SCALE, 0.0, true);
        (*center, *bearing, *pitch) = (middle, 0.0, 0.0);
    }
    let main = l.add("Fence", (ix, top, iw, fh), kind);
    let by = top + fh + 1.0 * k;
    let bh = h - edge - 3.0 * k - by;
    let gap = 2.5 * k;
    let (lw, mw) = ((iw - 2.0 * gap) * 0.42, (iw - 2.0 * gap) * 0.27);
    let nw = iw - 2.0 * gap - lw - mw;
    let legend_box = boxed(&mut l, "Legend", say("คำอธิบายสัญลักษณ์", "Legend"), (ix, by, lw, bh), k);
    let map_box = boxed(&mut l, "Map", say("แผนที่แสดงแนวตัด", "Location of the sections"), (ix + lw + gap, by, mw, bh), k);
    let note_box = boxed(&mut l, "Notes", say("ข้อมูลแผนภาพ", "About the diagram"), (ix + lw + mw + 2.0 * gap, by, nw, bh), k);
    let names = [(format!("{base}_Units"), say("ชั้นใต้ดิน", "Units")), (format!("{base}_Bores"), say("หลุมเจาะ", "Boreholes"))];
    l.add("Legend", legend_box, legend(main, &names, vec![format!("{base}_Ruler"), format!("{base}_Texts")], k));
    let ve = (drawn.exaggeration * 100.0).round() / 100.0;
    let mut notes = vec![
        format!("{} 1:{}", say("มาตราส่วนแนวซ้ายขวา", "Scale from left to right"), commas(drawn.metres * 1000.0)),
        if thai { format!("ขยายแนวตั้ง {ve} เท่า") } else { format!("Vertical exaggeration {ve}×") },
        say("ภาพมุมเฉียง ระยะแนวลึกจึงดูสั้นกว่าจริง", "Seen at a slant: distances away from the eye look shorter"),
    ];
    if drawn.panels.iter().any(|f| f.open.is_some()) {
        notes.push(say("? คือช่วงที่ไม่มีข้อมูลว่าชั้นต่อเนื่องหรือไม่", "? marks where it isn't known whether a unit goes on"));
    }
    if has_water {
        notes.push(say("▽ คือระดับน้ำในบ่อ", "▽ is the water level in a well"));
    }
    notes.push(format!("{}: {}", say("ที่มาของข้อมูล", "Sources"), given("sources").unwrap_or_else(|| say("(แหล่งข้อมูล)", "(sources)"))));
    notes.push(format!("{}: {}", say("จัดทำโดย", "Prepared by"), given("author").unwrap_or_else(|| say("(ชื่อผู้จัดทำ)", "(name)"))));
    notes.push(format!("{}: {}", say("วันที่", "Date"), if thai { "{thaidate}" } else { "{date}" }));
    notes.extend(given("note"));
    let face = rustgis_render::layout::TextFace { font_name: Some(THAI_FONT), aligned: true, ..Default::default() };
    let notes = rustgis_render::layout::wrap_text(&notes.join("\n"), note_box.2, 8.5 * k, face);
    l.add("Notes", note_box, thai_text(notes, 8.5 * k, false, TextAlign::Left));

    let (map, line) = lines_map(s, &base, &drawn, pt(6.0))?;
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
    if drawn.edge_on > 0 {
        s.notify(format!("{} panel(s) are seen edge-on and not drawn: give another heading", drawn.edge_on), false);
    }
    let (crossings, differ) = drawn.crossings;
    if crossings > 0 {
        s.notify(
            format!(
                "The sections cross at {crossings} place(s) with no well there; at {differ} of them a unit's heights differ by more than 5 m between the two. Run the lines through shared wells"
            ),
            false,
        );
    }
    Ok(
        json!({"layout": index, "name": sheet, "heading": drawn.heading, "exaggeration": ve, "crossings": crossings, "differ": differ, "elements": elements}),
    )
}

/// A box of the sheet with its heading; the room left in it.
pub(super) fn boxed(l: &mut Layout, name: &str, head: String, (x, y, w, h): (f64, f64, f64, f64), k: f64) -> (f64, f64, f64, f64) {
    l.add(format!("{name} Box"), (x, y, w, h), pub_box(Rgba::new(0, 0, 0, 0), Rgba::rgb(0x1A, 0x1A, 0x1A), 0.6));
    l.add(format!("{name} Heading"), (x + 2.0 * k, y + 0.8 * k, w - 4.0 * k, 5.5 * k), thai_text(head, 9.5 * k, true, TextAlign::Center));
    (x + 2.0 * k, y + 7.0 * k, w - 4.0 * k, h - 8.5 * k)
}

/// A legend of the layers named, each under its heading, in two columns.
pub(super) fn legend(frame: u32, names: &[(String, String)], exclude: Vec<String>, k: f64) -> ElementKind {
    let mut look = LegendLook::default();
    for (layer, name) in names {
        look.set_name(layer, name);
    }
    for t in [&mut look.title, &mut look.layer, &mut look.label] {
        t.font_name = Some(THAI_FONT.into());
    }
    (look.layer.bold, look.layer.size, look.label.size) = (true, 9.5 * k, 9.0 * k);
    (look.patch_width, look.patch_height) = (30.0 * k, 13.0 * k);
    look.line_patch = rustgis_map::layout::LinePatch::Straight;
    ElementKind::Legend {
        frame,
        title: String::new(),
        all_classes: false,
        hide_other: true,
        show_no_data: false,
        exclude,
        layer_order: names.iter().map(|n| n.0.clone()).collect(),
        column_breaks: Vec::new(),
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
    }
}

/// Puts a map of the place, its north arrow and its scale bar in a box of the sheet.
pub(super) fn location(s: &Session, l: &mut Layout, map: &str, (x, y, mw, mh): (f64, f64, f64, f64), k: f64) -> u32 {
    let mut kind = frame_kind(s, map, mw, FrameShape::Rectangle);
    if let ElementKind::MapFrame { bearing, pitch, .. } = &mut kind {
        (*bearing, *pitch) = (0.0, 0.0);
    }
    let f = l.add("Location Map", (x, y, mw, mh - 7.5 * k), kind);
    l.add("North Arrow", (x + mw - 7.0 * k, y + 0.8 * k, 6.0 * k, 8.0 * k), ElementKind::north_arrow(f));
    l.add("Scale Bar", (x, y + mh - 7.0 * k, mw, 7.0 * k), ElementKind::scale_bar(f));
    f
}

/// Shows the whole of a layer, and some ground round it, in the map of the place.
pub(super) fn zoom_location(s: &mut Session, index: usize, f: u32, layer: &str) -> Result<(), String> {
    s.run("layout.frameZoom", &json!({"layout": index, "element": f, "to": "layer", "layer": layer}))?;
    if let Some(ElementKind::MapFrame { scale, .. }) = s.project.layouts.get_mut(index).and_then(|l| l.element_mut(f)).map(|e| &mut e.kind)
    {
        *scale = round_scale(*scale * 1.35);
    }
    Ok(())
}

/// Draws which way north lies on a drawing's ground, about a point of it.
pub(super) fn north_mark(frame: &mut Dataset, texts: &mut Dataset, at: Coord, north: Coord, name: &str, k: f64) {
    let shift = |dx: f64, dy: f64| Coord::new(at.x + dx * k, at.y + dy * k);
    let long = north.x.hypot(north.y).max(1e-6);
    let (bx, by) = (north.x / long, north.y / long);
    let (nx, ny) = (bx * 6.0, by * 6.0);
    let mut draw = |line: Vec<Coord>| frame.push_next(Some(Geometry::Line(vec![line])), vec![Cell::Text("north".into())]);
    draw(vec![shift(-nx, -ny), shift(nx, ny)]);
    for turn in [-1.0, 1.0] {
        draw(vec![shift(nx, ny), shift(nx - bx * 2.4 - by * 1.2 * turn, ny - by * 2.4 + bx * 1.2 * turn)]);
    }
    texts.push_next(Some(Geometry::Point(shift(nx + bx * 3.0, ny + by * 3.0))), vec![Cell::Text("north".into()), Cell::Text(name.into())]);
}

/// Makes, or brings up to date, the map of where the sections run. Its name and the lines' layer.
fn lines_map(s: &mut Session, base: &str, drawn: &Fence, size: f32) -> Result<(String, String), String> {
    let name = format!("{base}_Lines");
    globe_map(s, &name)?;
    let map = s.map().name.clone();
    let mut line = dataset(format!("{name}_Sections"), GeometryType::Polyline, None, &["LINE"]);
    for (n, places) in drawn.sections.iter().filter(|x| x.1.len() > 1) {
        line.push_next(Some(Geometry::Line(vec![places.clone()])), vec![Cell::Text(n.to_string())]);
    }
    let mut points = dataset(format!("{name}_Wells"), GeometryType::Point, None, &["KIND", "TEXT"]);
    for w in &drawn.wells {
        points.push_next(Some(Geometry::Point(w.place)), vec![Cell::Text("well".into()), Cell::Text(w.id.clone())]);
    }
    let line_name = line.name.clone();
    let line = put_layer(s, line)?;
    s.run("layer.color", &json!({"layer": line, "color": "#C62828"}))?;
    s.run("layer.outline", &json!({"layer": line, "color": "#C62828", "width": 1.8}))?;
    let points = put_layer(s, points)?;
    s.run("layer.color", &json!({"layer": points, "color": "#FFFFFF"}))?;
    s.run("layer.outline", &json!({"layer": points, "color": "#1A1A1A", "width": 1.3}))?;
    style_texts(s, points, &[("well", size, Rgba::rgb(0x1A, 0x1A, 0x1A), false, LabelPlacement::AboveRight)]);
    Ok((map, line_name))
}
