//! Geologic sections drawn flat and corrected by hand (ARutGIS): the units of a Section Drawing
//! are polygons that share the points of the lines between them, so dragging one moves the units
//! on both sides (`edit.moveSharedVertex`). What is made from them follows here: the contacts,
//! solid, dashed or queried, and the section's upright panels for the 3D scene.

use rustgis_analysis::{Redrawn, redraw_section};
use rustgis_data::Dataset;
use rustgis_data::raster::Crs;
use rustgis_map::{Layer, Projection};
use serde_json::{Value, json};

use crate::{CmdResult, CommandSpec as C, Session};

pub fn commands() -> Vec<C> {
    vec![
        C::new("section.redraw", "Redraw Section", "Groundwater › Geologic Sections", redraw)
            .inputs(super::Inputs::single_layer)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .when(need_drawing)
            .params(
                r#"{"layer"? (the units Section Drawing drew, changed by hand; default: the active layer, or the drawing its map holds)} (redraws the lines between the units, <layer>_Contacts, and makes or updates the section's panels for the 3D scene, <layer>_3D, on the map the section came from; both then follow each vertex moved)"#,
            ),
        C::new("section.sheet", "Section Sheet", "Groundwater › Geologic Sections", sheet)
            .inputs(super::Inputs::single_layer)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .when(need_drawing)
            .params(
                r#"{"layer"? (the units Section Drawing drew; default: the active layer, or the drawing its map holds), "section"?: 1..26 (which of the drawing's sections; default 1), "line"?: text (its letter, for its ends A and A′; default by its number), "title"?: text, "subtitle"?: text, "sources"?: text, "author"?: text, "datum"?: text (what heights are measured from; default mean sea level), "note"?: text, "wells"?: a layer of the wells (default: one Bore Lines made of them with a water field; none: no water is drawn), "wellsId"?: its field of the wells' IDs, "wellsWater"?: its field of the depth to water in metres (both needed with "wells"), "page"?: a page size as layout.new takes (default "a4"), always landscape, "language"?: "th" (the default)|"en", "name"?: the layout's name} (makes a layout of the section with its axes, wells, ground, water levels, rock patterns, legend, a map of the line, scales, vertical exaggeration, datum, sources, maker and date; draws the units with patterns by their names, sand, clay, gravel and so on in Thai or English, and adds the layers <layer>_Axes, _Lines, _Levels and _Texts to the drawing, which hide its _Grid and _Contacts, and a map <layer>_Location)"#,
            ),
        C::new("section.fence", "Fence Diagram", "Groundwater › Geologic Sections", super::layout::fence_sheet)
            .inputs(super::Inputs::single_layer)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .when(need_panels)
            .params(
                r#"{"layer"? (the panels Geologic Section made from a layer of two lines or more; default: the active layer, or the first such), "heading"?: degrees clockwise from north the eye looks (default: a way that shows every section well), "exaggeration"?: how many times as tall as distances heights are (default: as fits the page), "wells"?: a layer of the wells (default: one Bore Lines made of them with a water field; none: no water is drawn), "wellsId"?: its field of the wells' IDs, "wellsWater"?: its field of the depth to water in metres (both needed with "wells"), "title"?: text, "subtitle"?: text, "sources"?: text, "author"?: text, "note"?: text, "page"?: a page size as layout.new takes (default "a4"), always landscape, "language"?: "th" (the default)|"en", "name"?: the layout's name} (makes a layout of the sections seen together from above at a slant, those in front hiding those behind, with rock patterns, wells, water levels, a ruler of heights, a legend, a map of the lines, scales and sources; the drawing is a map of its own, <layer>_Fence, and the lines' map <layer>_Lines)"#,
            ),
        C::new("section.block", "Block Sheet", "Groundwater › 3D Blocks", super::layout::block_sheet)
            .inputs(super::Inputs::single_layer)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .when(need_block)
            .params(
                r#"{"layer"? (the prisms Aquifer Block made; default: the active layer, or the first such), "heading"?: degrees clockwise from north the eye looks (default -30), "exaggeration"?: how many times as tall as distances heights are (default: as fits the page), "title"?: text, "subtitle"?: text, "sources"?: text, "author"?: text, "note"?: text, "page"?: a page size as layout.new takes (default "a4"), always landscape, "language"?: "th" (the default)|"en", "name"?: the layout's name} (makes a layout of the ground between the wells as a solid block seen from above at a slant, whole and beside it with its aquifers lifted apart, each with its mean thickness and volume, with rock patterns, a ruler of heights, a legend, a map of the ground it covers, scales and sources; the drawing is a map of its own, <layer>_Block, and the ground's map <layer>_Area)"#,
            ),
        C::new("section.lithology", "Lithology Block", "Groundwater › 3D Blocks", super::layout::lithology_sheet)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .when(need_wells)
            .params(
                r#"{"wells"?: a point layer of wells (default: the active layer, or the first with a well ID field; only the wells selected, when some are), "wellsId"?: its field of IDs, "wellsTop"?: its field of the wellhead's height, "logs"?: a table with a row for each bed, "logsId"?, "logsFrom"?, "logsTo"?, "logsUnit"?: its fields, the last the rock or soil, "logsGroup"?: its field of the aquifer or confining bed each bed is part of, each once down a well: rocks are then compared only within it (default: one with a usual name; "none": they are compared at the same height), "method"?: how the rocks between the wells are estimated: "distance" (the default; the nearer a well the more it counts)|"nearest" (the nearest well alone)|"direction" (beds carry farther one way), "direction"?: for that method, which way: degrees clockwise from north, "stretch"?: for that method, how many times as far as across it, 1 to 10 (default 3), "nearby"?: the wells that have a say in a place, 1 to 50 (default 8), "reach"?: metres from a well past which the ground is left blank (default: none is), "cutLine"?: a line to cut the block in two along: a line layer's name, for its selected line or the only one it has, or [[longitude, latitude], …]; it is run straight on to the block's edge where it ends short of it, "keep"?: "larger" (the default)|"smaller" part, "heading"?: degrees clockwise from north the eye looks (default -30, or towards the cut), "exaggeration"?: how many times as tall as distances heights are (default: as fits the page), "title"?: text, "subtitle"?: text, "sources"?: text, "author"?: text, "note"?: text, "page"?: a page size as layout.new takes (default "a4"), always landscape, "language"?: "th" (the default)|"en", "name"?: the layout's name} (makes a layout of the rocks between the wells as a solid block seen from above at a slant, whole and beside it cut along the line, or with its front cut out when none is given, with each rock's volume and share, rock patterns, a ruler of heights, a legend, a map of the ground it covers, scales and sources; a bed one well shows and the next doesn't thins out between them; fields not given are found by their usual names; the drawing is a map of its own, <wells>_Lithology)"#,
            ),
        C::new("section.blockScene", "Aquifer Block in 3D", "Groundwater › 3D Blocks", super::layout::block_scene)
            .inputs(super::Inputs::single_layer)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .when(need_block)
            .params(
                r#"{"layer"? (the prisms Aquifer Block made; default: the active layer, or the first such), "aquifersOnly"?: true leaves the other units out (default false), "heading"?: degrees clockwise from north the eye looks at first (default -30), "exaggeration"?: how many times as tall as distances heights are, at most 50 (default: as shows it well)} → the map, the exaggeration, the layers and the count of wells (stands the ground between the wells up as a solid block in the 3D scene, to be turned and looked at from any side, each unit in its colour, with the wells and a ruler of heights; it is the scene of a map of its own, <layer>_Block_3D, which becomes the active map)"#,
            ),
        C::new("section.lithologyScene", "Lithology Block in 3D", "Groundwater › 3D Blocks", super::layout::lithology_scene)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .when(need_wells)
            .params(
                r#"{"wells"?: a point layer of wells (default: the active layer, or the first with a well ID field; only the wells selected, when some are), "wellsId"?, "wellsTop"?, "logs"?, "logsId"?, "logsFrom"?, "logsTo"?, "logsUnit"?, "logsGroup"?, "method"?, "direction"?, "stretch"?, "nearby"?, "reach"?, "cutLine"?, "keep"?: as section.lithology takes them, "sections"?: true shows only the sections along cutLine, up to 50 lines of a layer, and not the block (default false), "cut"?: true cuts the side towards the eye out, to look inside (default false), "heading"?: degrees clockwise from north the eye looks at first (default -30, or towards the cut), "exaggeration"?: how many times as tall as distances heights are, at most 50 (default: as shows it well)} → the map, the exaggeration, the layers and the count of wells (stands the rocks between the wells up as a block in the 3D scene, to be turned and looked at from any side, each rock in its colour, with the wells and a ruler of heights; what lies between the wells is an estimate; it is the scene of a map of its own, <wells>_Lithology_3D, which becomes the active map)"#,
            ),
        C::new("section.wellSheet", "Well Sheet", "Groundwater › Wells and Water Levels", super::layout::well_sheet)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .when(need_wells)
            .params(
                r#"{"wells"?: a point layer of wells (default: the active layer, or the first with a well ID field), "wellsId"?: its field of IDs, "wellsTop"?: its field of the wellhead's height, "wellsWater"?: its field of the depth to water, "well"?: an ID or a list of them, at most 30 (default: the wells selected, else every well with a log), "logs"?: a table with a row for each bed, "logsId"?, "logsFrom"?, "logsTo"?, "logsUnit"?: its fields, "curves"?: a table of geophysical logs with fields WELL and DEPTH_M (default Well_Logs, else the logs added from LAS files), "gamma"?: its gamma ray field, "resistivity"?: a field or a list of two, "build"?: a table of how the wells are built, a row for each part, "buildId"?, "buildFrom"?, "buildTo"?, "buildPart"?: its fields (casing, screen, gravel pack, bentonite seal, cement grout or sump, in Thai or English), "title"?: text, "sources"?: text, "author"?: text, "note"?: text, "language"?: "th" (the default)|"en"} (makes an A4 layout for each well: its beds with rock patterns, gamma ray and resistivity, casing, screens and fill, and water level by depth, with its particulars and a legend; tables and fields not given are found by their usual names, and what a well has no data for is said on its sheet; the drawing is a map of its own, <well>_Log)"#,
            ),
        C::new("section.levels", "Water Level Chart", "Groundwater › Wells and Water Levels", super::layout::levels_sheet)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .when(need_levels)
            .params(
                r#"{"wells"?: a point layer of wells (default: the active layer, or the first with a well ID field), "wellsId"?: its field of IDs, "levels"?: a table with a row for each reading, "levelsId"?, "levelsDate"?: its fields of the well and the date (dates, or texts as year-month-day or day/month/year; years of 2400 and later are of the Buddhist era), "levelsDepth"?: its field of the depth to water from the wellhead, or "levelsHeight"?: of the water's height above sea level, "well"?: an ID or a list of them, at most 6, to draw as lines (default: the wells selected, else those whose water changes most), "title"?: text, "subtitle"?: text, "sources"?: text, "author"?: text, "note"?: text, "language"?: "th" (the default)|"en", "name"?: the layout's name} → the layout, its name, the wells drawn, each well with its state (falling, rising, unclear or few readings), readings, rise in metres a year and p, and the elements (makes an A4 landscape layout of the wells' water levels by date, with their trends, beside a map of every well by whether its water falls or rises and by how many metres a year: Sen's slope of the monthly means, with the Hamed-Rao Mann-Kendall test at 0.05, of wells with readings in 8 months or more over 2 years or more; tables and fields not given are found by their usual names; the chart is a map of its own, <wells>_Water_Levels, and the trends a layer of the map <wells>_Water_Trend)"#,
            ),
        C::new("section.joinLogs", "Join Well Logs", "Groundwater › Wells and Water Levels", join_logs)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .when(need_logs)
            .params(
                r#"{"tables"?: [names of well logs added from LAS files, two or more; default: every one the project has], "name"? (default Well_Logs)} (puts the logs of several wells in one table, for Log Curves and Units From Logs to draw and read all at once; readings a probe sends when it lost its signal are left empty)"#,
            ),
    ]
}

fn need_panels(s: &Session) -> Option<&'static str> {
    let there = s.project.maps.iter().flat_map(|m| &m.layers).any(|l| super::layout::is_panels(&l.dataset));
    if there { None } else { Some("the project has no geologic section: make one with Geologic Section first") }
}

fn need_block(s: &Session) -> Option<&'static str> {
    let there = s.project.maps.iter().flat_map(|m| &m.layers).any(|l| super::layout::is_block(&l.dataset));
    if there { None } else { Some("the project has no aquifer block: make one with Aquifer Block first") }
}

/// The wells the Groundwater commands take when none are named: their map's name and their layer's.
pub fn wells_at(s: &Session) -> Option<(String, String)> {
    super::layout::wells_at(s)
}

/// The line layers a block may be cut along, by name: not the lines the block commands draw.
pub fn cut_layers(s: &Session) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in s.project.maps.iter().flat_map(|m| &m.layers) {
        let d = &l.dataset;
        let own = d.field_index("TOP_A").is_some() || (d.fields.len() == 1 && d.field_index("KIND").is_some());
        let lines = d.geometry_type == rustgis_data::GeometryType::Polyline && d.coord_crs() != rustgis_data::raster::Crs::Engineering;
        if lines && !own && !out.contains(&l.name) {
            out.push(l.name.clone());
        }
    }
    out
}

fn need_wells(s: &Session) -> Option<&'static str> {
    if super::layout::has_wells(s) { None } else { Some("the project has no point layer with a field of well IDs, such as WELL_ID") }
}

fn need_levels(s: &Session) -> Option<&'static str> {
    need_wells(s).or_else(|| {
        (!super::layout::has_levels(s))
            .then_some("the project has no table of water levels, with fields such as WELL_ID, DATE and WATER_DEPTH")
    })
}

/// The table Join Well Logs makes.
const JOINED: &str = "Well_Logs";

/// The project's well logs, as LAS files are added: not what Join Well Logs made of them.
fn logs(s: &Session) -> Vec<&Dataset> {
    let one = |t: &&Dataset| {
        let first = t.features.len().checked_sub(1).map(|last| (t.value(0, 0).to_string(), t.value(last, 0).to_string()));
        rustgis_data::welllog::is_log_table(t) && first.is_some_and(|(a, b)| a == b)
    };
    s.project.tables.iter().map(|t| &**t).filter(one).collect()
}

fn need_logs(s: &Session) -> Option<&'static str> {
    if logs(s).is_empty() { Some("the project has no well logs: add LAS files with Add Data first") } else { None }
}

fn join_logs(s: &mut Session, p: &Value) -> CmdResult {
    let name = p.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).unwrap_or(JOINED).to_string();
    let picked = match p.get("tables") {
        None | Some(Value::Null) => logs(s),
        Some(Value::Array(names)) => {
            let mut picked = Vec::new();
            for n in names {
                let n = n.as_str().ok_or("tables is a list of table names")?;
                let t = s.project.tables.iter().map(|t| &**t).find(|t| t.name == n).ok_or_else(|| format!("no table '{n}'"))?;
                if !rustgis_data::welllog::is_log_table(t) {
                    return Err(format!("'{n}' isn't a well log: its first fields are not WELL and DEPTH_M"));
                }
                picked.push(t);
            }
            picked
        }
        Some(_) => return Err("tables is a list of table names".into()),
    };
    if picked.is_empty() {
        return Err("there are no well logs to join".into());
    }
    if picked.iter().any(|t| t.name == name) {
        return Err(format!("'{name}' is one of the logs to join: give the new table another name"));
    }
    if s.project.tables.iter().any(|t| t.name == name && !rustgis_data::welllog::is_log_table(t)) {
        return Err(format!("the project has another table named '{name}': give a name"));
    }
    let wells: std::collections::BTreeSet<String> =
        picked.iter().filter(|t| !t.features.is_empty()).map(|t| t.value(0, 0).to_string()).collect();
    let count = picked.len();
    let (joined, lost) = rustgis_data::welllog::join(&picked, &name);
    let rows = joined.features.len();
    s.project.put_table(joined);
    let mut said = format!("{count} well log(s) of {} well(s) joined as '{name}', {rows} depth(s)", wells.len());
    if wells.len() < count {
        said += ": some logs name the same well";
    }
    s.notify(said, false);
    if lost > 0 {
        s.notify(format!("The probe had lost its signal at {lost} depth(s): their readings are left empty"), false);
    }
    Ok(json!({"table": name, "wells": wells.len(), "rows": rows, "lost": lost}))
}

/// Whether a layer is the units of a section drawing.
fn is_drawing(l: &Layer) -> bool {
    l.dataset.coord_crs() == Crs::Engineering
        && ["EXAG", "OFFSET_M", "TOP_LINE", "LON_A"].iter().all(|f| l.dataset.field_index(f).is_some())
}

/// The drawing a command without a layer means: the active layer, or the first its map holds.
fn drawing(s: &Session) -> Option<u32> {
    let map = s.map();
    let active = s.active_layer.filter(|id| map.layer(*id).is_some_and(is_drawing));
    active.or_else(|| map.layers.iter().find(|l| is_drawing(l)).map(|l| l.id))
}

fn need_drawing(s: &Session) -> Option<&'static str> {
    if drawing(s).is_some() { None } else { Some("the map has no section drawing: make one with Section Drawing first") }
}

fn sheet(s: &mut Session, p: &Value) -> CmdResult {
    let id = match p.get("layer") {
        None | Some(Value::Null) => drawing(s).ok_or("the map has no section drawing")?,
        Some(_) => s.layer_id(p)?,
    };
    if !s.map().layer(id).is_some_and(is_drawing) {
        return Err("give the units Section Drawing drew".into());
    }
    super::layout::section_sheet(s, id, p)
}

fn redraw(s: &mut Session, p: &Value) -> CmdResult {
    let id = match p.get("layer") {
        None | Some(Value::Null) => drawing(s).ok_or("the map has no section drawing")?,
        Some(_) => s.layer_id(p)?,
    };
    let (contacts, Rest { panels, messages, losses }) = remake(s, id, true)?;
    for m in &messages {
        s.notify(m.clone(), false);
    }
    for loss in losses {
        s.notify_loss(loss.code, loss.text.into());
    }
    let (map, panels) = put_panels(s, id, panels, true)?.ok_or("the section's panels have no map")?;
    Ok(json!({"contacts": contacts, "panels": panels, "map": map, "messages": messages}))
}

/// After a drawing's units were changed: its contacts and its panels, where it has them, follow.
/// A layer that is no drawing is left alone.
pub(crate) fn follow(s: &mut Session, id: u32) {
    if !s.map().layer(id).is_some_and(is_drawing) {
        return;
    }
    let followed = remake(s, id, false).and_then(|(_, rest)| put_panels(s, id, rest.panels, false));
    // The edit itself stands.
    if let Err(e) = followed {
        s.notify(format!("The section's contacts and panels weren't redrawn: {e}"), true);
    }
}

/// After a tool's output was added: a section drawing's lines, wells, grid and curves are drawn
/// over its units and aren't picked by a click, so that one lands on the unit to correct.
pub(crate) fn landed(s: &mut Session, tool: &str, layer: u32) {
    if matches!(tool, "sectionDrawing" | "logCurves")
        && let Some(l) = s.map_mut().layer_mut(layer)
        && !is_drawing(l)
    {
        l.selectable = false;
    }
}

/// What is made of a drawing besides its contacts.
struct Rest {
    panels: Dataset,
    messages: Vec<String>,
    losses: Vec<rustgis_data::loss::LossMessage>,
}

/// Redraws the contacts of the drawing `id`, made again when they are gone and `add` says so.
/// Their layer's id and what else was made.
fn remake(s: &mut Session, id: u32, add: bool) -> Result<(Option<u32>, Rest), String> {
    let layer = s.map().layer(id).ok_or("no such layer")?;
    let name = layer.name.clone();
    let Redrawn { contacts, panels, messages, losses } = redraw_section(&layer.dataset, format!("{name}_Contacts"), format!("{name}_3D"))?;
    let there = s.map().layers.iter().find(|l| l.name == contacts.name && l.dataset.coord_crs() == Crs::Engineering).map(|l| l.id);
    let contacts = match there {
        Some(at) => {
            put(s.map_mut().layer_mut(at).ok_or("no such layer")?, contacts);
            Some(at)
        }
        None if add => {
            let at = super::layer::add_dataset(s, contacts);
            landed(s, "sectionDrawing", at);
            s.active_layer = Some(id);
            Some(at)
        }
        None => None,
    };
    // The sheet's own lines, drawn in place of the contacts.
    let lines = format!("{name}_Lines");
    if let Some(at) = s.map().layers.iter().find(|l| l.name == lines && l.dataset.coord_crs() == Crs::Engineering).map(|l| l.id) {
        let drawn = rustgis_analysis::section_lines(&s.map().layer(id).ok_or("no such layer")?.dataset, lines)?;
        put(s.map_mut().layer_mut(at).ok_or("no such layer")?, drawn);
    }
    Ok((contacts, Rest { panels, messages, losses }))
}

/// Puts new rows in a layer that keeps its style.
pub(crate) fn put(l: &mut Layer, mut ds: Dataset) {
    ds.name.clone_from(&l.name);
    l.dataset = ds;
    l.selection.clear();
    l.touch_geometry();
}

/// Puts a drawing's panels on a map of the globe: in the layer made for them before, or, when
/// `add` says so, in a new one with the drawing's symbology, on the map the section came from.
/// The map's name and the layer's id.
fn put_panels(s: &mut Session, id: u32, panels: Dataset, add: bool) -> Result<Option<(String, u32)>, String> {
    for m in &mut s.project.maps {
        let named = m.projection != Projection::Engineering;
        if let Some(l) = m.layers.iter_mut().find(|l| named && l.name == panels.name && l.dataset.field_index("BASE_LINE").is_some()) {
            put(l, panels);
            let at = l.id;
            return Ok(Some((m.name.clone(), at)));
        }
    }
    if !add {
        return Ok(None);
    }
    let renderer = s.map().layer(id).ok_or("no such layer")?.renderer.clone();
    let (here, active) = (s.project.active_map, s.active_layer);
    // The map with a section's panels, else any with a place on the globe; with none, one is made.
    let on_globe = |m: &rustgis_map::Map| m.projection != Projection::Engineering;
    let maps = &s.project.maps;
    let to = maps
        .iter()
        .position(|m| on_globe(m) && m.layers.iter().any(|l| l.dataset.field_index("BASE_LINE").is_some()))
        .or_else(|| maps.iter().position(on_globe));
    if let Some(to) = to {
        s.project.active_map = to;
    }
    let at = super::layer::add_dataset(s, panels);
    let map = s.map().name.clone();
    if let Some(l) = s.map_mut().layer_mut(at) {
        l.renderer = renderer;
    }
    (s.project.active_map, s.active_layer) = (here, active);
    Ok(Some((map, at)))
}
