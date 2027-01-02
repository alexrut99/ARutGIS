//! Download DEM: the section of the Workflows pane that makes an elevation raster from elevation
//! tiles (`raster.elevationFromTiles`) for an area the user chooses: what the map shows, a box or
//! polygon drawn on it, or the polygons of a layer.

use egui::{RichText, Ui};
use rustgis_engine::Tool;
use rustgis_engine::data::Geometry;
use rustgis_engine::geom::Coord;
use serde_json::{Value, json};

use crate::{RightPane, RustGisApp, i18n};

/// The section's id in [`crate::analysispane::SECTIONS`].
pub(crate) const SECTION: &str = "elevation";

/// What the DEM covers.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Area {
    /// What the map shows.
    #[default]
    View,
    /// The shape drawn on the map.
    Drawn,
    /// A polygon layer's polygons.
    Layer,
}

/// The section's choices, kept while the app runs.
#[derive(Default)]
pub struct State {
    area: Area,
    /// The shape drawn, a polygon in longitude/latitude.
    shape: Option<Geometry>,
    /// The graphic tool's shape being drawn for the area.
    drawing: Option<&'static str>,
    /// Only the layer's selected polygons; `None` until chosen: yes while it has a selection.
    selected_only: Option<bool>,
    name: String,
    /// The elevation source picked in Data Sources (its `tiles` and `encoding`); none: the default.
    source: Option<Value>,
    error: Option<String>,
}

/// Opens the section for an elevation source of Data Sources, to choose the area.
pub(crate) fn open(app: &mut RustGisApp, source: Value) -> Result<(), String> {
    app.run("ui.pane.workflows", json!({"section": SECTION}))?;
    app.ui.dem.source = Some(source);
    Ok(())
}

fn shown(app: &RustGisApp) -> bool {
    app.ui.shows(RightPane::Workflows) && app.workflow.section == SECTION
}

/// Starts drawing `shape` with the graphic tool of that shape, or stops when it is being drawn.
fn draw(app: &mut RustGisApp, shape: &'static str) {
    if app.ui.dem.drawing == Some(shape) {
        stop(app);
        return;
    }
    app.map.cancel_sketch();
    let tool = if shape == "polygon" { "graphicPolygon" } else { "graphicRectangle" };
    match app.run("tool.set", json!({"tool": tool})) {
        Ok(_) => (app.ui.dem.drawing, app.ui.dem.error) = (Some(shape), None),
        Err(e) => app.ui.dem.error = Some(e),
    }
}

fn stop(app: &mut RustGisApp) {
    app.ui.dem.drawing = None;
    app.map.cancel_sketch();
    let _ = app.run("tool.set", json!({"tool": "explore"}));
}

/// Drawing stops when another tool is picked, or when the section is no longer shown (the tool then
/// goes back to Explore, so a later shape isn't taken for an area nobody sees).
pub(crate) fn poll(app: &mut RustGisApp) {
    let Some(drawing) = app.ui.dem.drawing else { return };
    if !matches!(app.session.tool, Tool::Graphic(shape) if shape == drawing) {
        app.ui.dem.drawing = None;
    } else if !shown(app) || app.ui.dem.area != Area::Drawn {
        stop(app);
    }
}

/// Takes a shape drawn with a graphic tool while the area is being drawn: `None` when it isn't (the
/// graphic is added as usual), `Some(true)` when it was taken, in place of the one before, and
/// `Some(false)` when it was no area (the tool stays for another try).
pub(crate) fn take_drawn(app: &mut RustGisApp, shape: &str, pts: &[Coord]) -> Option<bool> {
    if app.ui.dem.drawing.is_none_or(|d| d != shape) {
        return None;
    }
    let raw: Vec<Coord> = pts.iter().copied().filter(|c| c.is_finite()).collect();
    let drawn = match (shape, raw.as_slice()) {
        ("rectangle", [a, b, ..]) if (a.x - b.x).abs() > 1e-9 && (a.y - b.y).abs() > 1e-9 => crate::stacui::box_between(*a, *b),
        ("polygon", [first, _, _, ..]) => {
            if crate::stacui::crosses_dateline(&raw, true) {
                app.ui.dem.error = Some(tl!("The area can't cross the 180° meridian").to_string());
                return Some(false);
            }
            let ring = raw.iter().chain([first]).map(|c| crate::stacui::on_globe(*c)).collect();
            Geometry::Polygon(vec![vec![ring]])
        }
        _ => return Some(false),
    };
    // A box over the meridian comes as two, one each side: the tiles between them are the world's.
    if matches!(&drawn, Geometry::Polygon(parts) if parts.len() > 1) {
        app.ui.dem.error = Some(tl!("The area can't cross the 180° meridian").to_string());
        return Some(false);
    }
    (app.ui.dem.shape, app.ui.dem.error) = (Some(drawn), None);
    if !app.session.keep_tool {
        app.ui.dem.drawing = None;
    }
    Some(true)
}

/// Draws the area on the map while the section shows it.
pub(crate) fn paint(app: &RustGisApp, p: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    if app.ui.dem.area != Area::Drawn || !shown(app) {
        return;
    }
    let Some(Geometry::Polygon(parts)) = &app.ui.dem.shape else { return };
    for ring in parts.iter().flatten() {
        let line: Vec<egui::Pos2> = ring.iter().filter_map(|c| crate::mapview::lonlat_to_screen(app, rect, *c)).collect();
        p.add(egui::Shape::closed_line(line, egui::Stroke::new(2.5, color)));
    }
}

/// The command's parameters for the choices made, or `None` while the area is still to be given.
fn params(app: &RustGisApp, selected_only: bool) -> Option<Value> {
    let st = &app.ui.dem;
    let mut p = st.source.clone().unwrap_or_else(|| json!({}));
    match st.area {
        Area::View => p["bbox"] = json!("view"),
        Area::Drawn => p["area"] = rustgis_engine::data::io::geometry_to_geojson(st.shape.as_ref()?),
        Area::Layer => {
            let l = app.session.map().layer_by_name(&app.workflow.layer2)?;
            if selected_only && l.selection.is_empty() {
                return None;
            }
            p["polygon"] = json!(app.workflow.layer2);
            p["selectedOnly"] = json!(selected_only);
        }
    }
    let name = st.name.trim();
    p["name"] = json!(if name.is_empty() { "DEM" } else { name });
    Some(p)
}

/// The section's form. Gives the parameters to run with when its button is pressed.
pub(crate) fn section(app: &mut RustGisApp, ui: &mut Ui, polygons: &[String], t: &crate::theme::Tokens) -> Option<Value> {
    ui.label(tl!("Area"));
    for (area, label) in
        [(Area::View, tl!("What the map shows")), (Area::Drawn, tl!("Draw on the map")), (Area::Layer, tl!("From a polygon layer"))]
    {
        ui.radio_value(&mut app.ui.dem.area, area, label);
    }
    ui.add_space(4.0);
    let mut selected_only = false;
    match app.ui.dem.area {
        Area::View => {
            ui.label(RichText::new(tl!("Zoom the map to the place first.")).small().weak());
        }
        Area::Drawn => drawn_row(app, ui),
        Area::Layer if polygons.is_empty() => {
            ui.label(RichText::new(tl!("No polygon layer available in the map.")).small().weak());
        }
        Area::Layer => {
            let before = app.workflow.layer2.clone();
            crate::analysispane::combo(ui, "wf_dem_poly", "Polygon layer", &mut app.workflow.layer2, polygons);
            if app.workflow.layer2 != before {
                app.ui.dem.selected_only = None;
            }
            let selected = app.session.map().layer_by_name(&app.workflow.layer2).map_or(0, |l| l.selection.len());
            selected_only = app.ui.dem.selected_only.unwrap_or(selected > 0);
            if ui.checkbox(&mut selected_only, tl!("Selected only")).changed() {
                app.ui.dem.selected_only = Some(selected_only);
            }
            if selected_only && selected == 0 {
                ui.label(RichText::new(tl!("No features are selected in this layer.")).small().color(t.amber));
            }
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let label = ui.label(tl!("Name"));
        ui.add(egui::TextEdit::singleline(&mut app.ui.dem.name).hint_text("DEM").desired_width(160.0)).labelled_by(label.id);
    });
    if let Some(e) = &app.ui.dem.error {
        ui.label(RichText::new(e).small().color(t.red));
    }
    ui.add_space(4.0);
    let ready = params(app, selected_only);
    let pressed = ui.add_enabled(ready.is_some(), egui::Button::new(tl!("Download DEM"))).clicked();
    ready.filter(|_| pressed)
}

/// The buttons that draw the area, and what is drawn.
fn drawn_row(app: &mut RustGisApp, ui: &mut Ui) {
    let drawing = app.ui.dem.drawing;
    ui.horizontal_wrapped(|ui| {
        for (shape, label) in [("rectangle", tl!("Draw extent")), ("polygon", tl!("Draw polygon"))] {
            if ui.add(egui::Button::new(label).selected(drawing == Some(shape))).clicked() {
                draw(app, shape);
            }
        }
        if ui.add_enabled(app.ui.dem.shape.is_some(), egui::Button::new(tl!("Clear"))).clicked() {
            app.ui.dem.shape = None;
        }
    });
    let line = match (app.ui.dem.drawing, &app.ui.dem.shape) {
        (Some("polygon"), _) => tl!("Click to add points · double-click to finish · Esc to stop").to_string(),
        (Some(_), _) => tl!("Drag a box on the map · Esc to stop").to_string(),
        (None, Some(g)) => size_line(g),
        (None, None) => tl!("Draw the area the DEM should cover.").to_string(),
    };
    ui.label(RichText::new(line).small().weak());
}

/// How large the drawn area is, across and down, in kilometres on the ground.
fn size_line(g: &Geometry) -> String {
    let mut e = rustgis_engine::geom::Extent::EMPTY;
    g.for_each_coord(|c| e.expand(c));
    let km = 111.32;
    let wide = e.width() * km * ((e.min_y + e.max_y) / 2.0).to_radians().cos();
    i18n::fmt("About {width} × {height} km", &[("width", &format!("{wide:.1}")), ("height", &format!("{:.1}", e.height() * km))])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> Coord {
        Coord::new(x, y)
    }

    fn opened() -> RustGisApp {
        let mut app = RustGisApp::with_sample();
        open(&mut app, json!({"tiles": "https://dem.example/{z}/{x}/{y}.png", "encoding": "terrarium"})).unwrap();
        app
    }

    #[test]
    fn a_drawn_box_or_polygon_is_the_area_and_not_a_graphic() {
        let mut app = opened();
        app.ui.dem.area = Area::Drawn;
        assert!(params(&app, false).is_none(), "nothing drawn yet");
        let layers = app.session.map().layers.len();
        for (shape, pts, corners) in
            [("rectangle", vec![at(98.4, 18.4), at(98.7, 18.7)], 5), ("polygon", vec![at(98.4, 18.4), at(98.7, 18.4), at(98.5, 18.7)], 4)]
        {
            // Not being drawn for the area: the graphic is the usual one.
            assert_eq!(take_drawn(&mut app, shape, &pts), None);
            draw(&mut app, shape);
            poll(&mut app);
            crate::mapview::finish_graphic(&mut app, shape, pts);
            assert!(app.ui.dem.drawing.is_none() && matches!(app.session.tool, Tool::Explore));
            let p = params(&app, false).unwrap();
            assert_eq!(p["area"]["type"], "Polygon");
            assert_eq!(p["area"]["coordinates"][0].as_array().unwrap().len(), corners);
            assert!(p.get("bbox").is_none());
            assert_eq!(p["tiles"], "https://dem.example/{z}/{x}/{y}.png");
        }
        assert_eq!(app.session.map().layers.len(), layers, "no graphics layer was made");
    }

    #[test]
    fn what_is_no_area_is_not_taken() {
        let mut app = opened();
        app.ui.dem.area = Area::Drawn;
        for (shape, pts) in [
            ("rectangle", vec![at(1.0, 1.0), at(1.0, 2.0)]),
            ("rectangle", vec![]),
            ("polygon", vec![at(0.0, 0.0), at(1.0, 1.0)]),
            ("polygon", vec![at(f64::NAN, 0.0), at(1.0, 1.0), at(2.0, 0.0)]),
            // Over the 180° meridian, where the tiles between its sides are the whole world's.
            ("rectangle", vec![at(179.0, 0.0), at(181.0, 1.0)]),
            ("polygon", vec![at(179.0, 0.0), at(181.0, 0.0), at(180.5, 1.0)]),
        ] {
            app.ui.dem.drawing = None;
            draw(&mut app, shape);
            assert_eq!(take_drawn(&mut app, shape, &pts), Some(false), "{shape} {pts:?}");
            assert!(app.ui.dem.shape.is_none() && app.ui.dem.drawing == Some(shape));
        }
        assert!(app.ui.dem.error.is_some(), "the meridian is said");
    }

    #[test]
    fn drawing_stops_with_another_tool_or_section() {
        let mut app = opened();
        app.ui.dem.area = Area::Drawn;
        draw(&mut app, "polygon");
        app.run("tool.set", json!({"tool": "measure"})).unwrap();
        poll(&mut app);
        assert!(app.ui.dem.drawing.is_none() && !matches!(app.session.tool, Tool::Explore), "the tool picked stays");
        draw(&mut app, "polygon");
        app.run("ui.pane.workflows", json!({"section": "process"})).unwrap();
        poll(&mut app);
        assert!(app.ui.dem.drawing.is_none() && matches!(app.session.tool, Tool::Explore));
    }

    #[test]
    fn a_polygon_layer_is_the_area_by_its_name() {
        let mut app = opened();
        app.ui.dem.area = Area::Layer;
        app.workflow.layer2 = "Countries".into();
        assert!(params(&app, true).is_none(), "only the selected ones, and none is");
        let p = params(&app, false).unwrap();
        assert_eq!((&p["polygon"], &p["selectedOnly"], &p["name"]), (&json!("Countries"), &json!(false), &json!("DEM")));
        app.ui.dem.area = Area::View;
        assert_eq!(params(&app, false).unwrap()["bbox"], "view");
    }
}
