//! Lithology Block Settings (ARutGIS, Groundwater › 3D Blocks): how the rocks between the wells are
//! estimated, and where the block is cut, along a line of a layer or one drawn on the map.

use egui::{Color32, RichText, Stroke, Ui, vec2};
use rustgis_engine::analysis::lithology::{MAX_NEARBY, MAX_STRETCH, NEARBY};
use rustgis_engine::cmd::section::{cut_layers, wells_at};
use rustgis_engine::geom::Coord;
use rustgis_engine::{Session, Tool};
use serde_json::{Value, json};

use crate::RustGisApp;
use crate::theme::Tokens;

/// The dialog's name.
pub(crate) const DIALOG: &str = "lithologyBlock";
/// The most a scene draws heights taller by.
const MAX_TIMES: f64 = 50.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Way {
    #[default]
    Distance,
    Nearest,
    Direction,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Cut {
    #[default]
    Whole,
    Front,
    Line,
    Sections,
}

/// What the dialog holds, kept from one opening to the next.
#[derive(Clone, Debug)]
pub struct Form {
    way: Way,
    nearby: usize,
    direction: f64,
    stretch: f64,
    far: bool,
    reach: f64,
    cut: Cut,
    /// The line layer cut along; None for the line drawn on the map.
    layer: Option<String>,
    drawn: Vec<Coord>,
    smaller: bool,
    tall: bool,
    times: f64,
    /// The project ([`Session::opened`]) the layer and the line drawn are of.
    opened: u64,
    /// The project and map a line is being drawn on.
    picking: Option<(u64, u64)>,
}

impl Default for Form {
    fn default() -> Form {
        Form {
            way: Way::default(),
            nearby: NEARBY,
            direction: 0.0,
            stretch: 3.0,
            far: false,
            reach: 1_000.0,
            cut: Cut::default(),
            layer: None,
            drawn: Vec::new(),
            smaller: false,
            tall: false,
            times: 20.0,
            opened: 0,
            picking: None,
        }
    }
}

impl Form {
    fn along(&self) -> bool {
        matches!(self.cut, Cut::Line | Cut::Sections)
    }

    /// Whether there is a line for a cut that needs one.
    fn ready(&self) -> bool {
        !self.along() || self.layer.is_some() || self.drawn.len() > 1
    }

    /// Another project's layer and line are forgotten; a layer that went, too.
    fn follow(&mut self, s: &Session) {
        if self.opened != s.opened {
            (self.opened, self.layer, self.picking) = (s.opened, None, None);
            self.drawn.clear();
        }
        let layers = cut_layers(s);
        if self.layer.as_ref().is_some_and(|l| !layers.contains(l)) {
            self.layer = None;
        }
    }

    /// The parameters of `section.lithologyScene`, or of `section.lithology` for a sheet.
    fn params(&self, sheet: bool) -> Value {
        let mut p = json!({});
        match self.way {
            Way::Distance => p["nearby"] = json!(self.nearby),
            Way::Nearest => p["method"] = json!("nearest"),
            Way::Direction => {
                p["method"] = json!("direction");
                (p["direction"], p["stretch"], p["nearby"]) = (json!(self.direction), json!(self.stretch), json!(self.nearby));
            }
        }
        if self.far {
            p["reach"] = json!(self.reach);
        }
        if self.tall {
            p["exaggeration"] = json!(self.times);
        }
        if self.along() {
            p["cutLine"] = match &self.layer {
                Some(l) => json!(l),
                None => json!(self.drawn.iter().map(|c| [c.x, c.y]).collect::<Vec<_>>()),
            };
        }
        match self.cut {
            Cut::Line if self.smaller => p["keep"] = json!("smaller"),
            Cut::Sections => p["sections"] = json!(true),
            // A sheet always has the block both whole and cut.
            Cut::Front if !sheet => p["cut"] = json!(true),
            _ => {}
        }
        p
    }
}

/// The dialog. Returns whether it should close.
pub fn show(app: &mut RustGisApp, ui: &mut Ui) -> bool {
    app.litho.follow(&app.session);
    let Some((_, wells)) = wells_at(&app.session) else {
        ui.label(tl!("Add the wells first: a point layer with a field of well IDs, such as WELL_ID."));
        return ui.button(tl!("Close")).clicked();
    };
    ui.label(RichText::new(crate::i18n::fmt("Wells: {layer}", &[("layer", &wells)])).weak());

    ui.strong(tl!("Between the wells"));
    for (way, text) in [
        (Way::Distance, tl!("By distance: the nearer a well, the more it counts")),
        (Way::Nearest, tl!("Nearest well: its beds alone, not mixed with others")),
        (Way::Direction, tl!("Along a direction: beds carry farther one way, as an old river channel does")),
    ] {
        ui.radio_value(&mut app.litho.way, way, text);
    }
    let layers = cut_layers(&app.session);
    let f = &mut app.litho;
    egui::Grid::new("litho_between").num_columns(2).spacing(vec2(10.0, 8.0)).show(ui, |ui| {
        if f.way == Way::Direction {
            let label = ui.label(tl!("Direction, from north clockwise"));
            ui.add(egui::DragValue::new(&mut f.direction).range(0.0..=360.0).speed(1.0).max_decimals(0).suffix("°")).labelled_by(label.id);
            ui.end_row();
            let label = ui.label(tl!("Times as far as across it"));
            ui.add(egui::DragValue::new(&mut f.stretch).range(1.0..=MAX_STRETCH).speed(0.1).max_decimals(1)).labelled_by(label.id);
            ui.end_row();
        }
        if f.way != Way::Nearest {
            let label = ui.label(tl!("Wells that count at a place"));
            ui.add(egui::DragValue::new(&mut f.nearby).range(1..=MAX_NEARBY).speed(0.1)).labelled_by(label.id);
            ui.end_row();
        }
        let check = ui.checkbox(&mut f.far, tl!("Leave blank farther from a well than"));
        ui.add_enabled(f.far, egui::DragValue::new(&mut f.reach).range(1.0..=1_000_000.0).speed(10.0).max_decimals(0).suffix(" m"))
            .labelled_by(check.id);
        ui.end_row();
        let check = ui.checkbox(&mut f.tall, tl!("Draw heights this many times taller"));
        ui.add_enabled(f.tall, egui::DragValue::new(&mut f.times).range(1.0..=MAX_TIMES).speed(0.2).max_decimals(0).suffix("×"))
            .labelled_by(check.id);
        ui.end_row();
    });

    ui.add_space(4.0);
    ui.strong(tl!("Where to cut"));
    for (cut, text) in [
        (Cut::Whole, tl!("The whole block")),
        (Cut::Front, tl!("Its front cut out, to look inside")),
        (Cut::Line, tl!("Cut in two along a line")),
        (Cut::Sections, tl!("Only the sections along lines")),
    ] {
        if ui.radio_value(&mut f.cut, cut, text).changed() && f.along() && f.layer.is_none() && f.drawn.len() < 2 {
            f.layer = layers.first().cloned();
        }
    }
    let mut draw = false;
    if f.along() {
        ui.horizontal(|ui| {
            let label = ui.label(tl!("Line"));
            let none = if f.drawn.len() > 1 { tl!("The line drawn on the map") } else { tl!("None yet: draw one on the map") };
            let shown = f.layer.clone().unwrap_or_else(|| none.to_string());
            egui::ComboBox::from_id_salt("litho_line")
                .selected_text(crate::i18n::shaped(&shown))
                .width(210.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut f.layer, None, none);
                    for l in &layers {
                        ui.selectable_value(&mut f.layer, Some(l.clone()), crate::i18n::shaped(l));
                    }
                })
                .response
                .labelled_by(label.id);
            draw = ui.button(tl!("Draw on the Map")).clicked();
        });
        if f.layer.is_some() {
            let hint = if f.cut == Cut::Line {
                tl!("When the layer has several lines, select the one to cut along.")
            } else {
                tl!("Every line of the layer, or those selected when some are.")
            };
            ui.label(RichText::new(hint).weak());
        }
        if f.cut == Cut::Line {
            ui.checkbox(&mut f.smaller, tl!("Keep the smaller part instead of the larger"));
        }
    }
    if draw {
        if let Err(e) = start_drawing(app) {
            app.dialogs.error = Some(e);
        }
        return false;
    }

    ui.add_space(6.0);
    let t = Tokens::get(ui.ctx());
    let (ready, sections) = (app.litho.ready(), app.litho.cut == Cut::Sections);
    let mut close = false;
    ui.horizontal(|ui| {
        let button = |ui: &mut Ui, on: bool, text: &str, fill: Option<Color32>, width: f32| {
            ui.add_enabled_ui(on, |ui| crate::widgets::dialog_button(ui, text, fill, vec2(width, 28.0))).inner
        };
        let why = tl!("Draw or choose a line first");
        let scene = button(ui, ready, tl!("Show in 3D"), Some(t.accent), 130.0).on_disabled_hover_text(why).clicked();
        let why = if sections { tl!("Sections alone are shown in 3D only") } else { why };
        let sheet = button(ui, ready && !sections, tl!("Make a Sheet"), None, 130.0).on_disabled_hover_text(why).clicked();
        if scene || sheet {
            let id = if sheet { "section.lithology" } else { "section.lithologyScene" };
            match app.run(id, app.litho.params(sheet)) {
                // What was made shows where the dialog was; its settings are kept for the next time.
                Ok(_) => close = true,
                Err(e) => app.dialogs.error = Some(e),
            }
        }
        close |= button(ui, true, tl!("Close"), None, 84.0).clicked();
    });
    close
}

/// The open project and its active map, which a line being drawn is for.
fn whose(app: &RustGisApp) -> (u64, u64) {
    (app.session.opened, app.session.map().instance_id())
}

/// Shows the wells' map to draw a line on; the dialog comes back with it ([`picked`]).
fn start_drawing(app: &mut RustGisApp) -> Result<(), String> {
    let (map, _) = wells_at(&app.session).ok_or(tl!("No layer selected"))?;
    app.mb.active = false;
    app.scene3d.shown = false;
    app.run("layout.close", Value::Null)?;
    if app.session.map().name != map {
        app.run("map.activate", json!({"name": map}))?;
    }
    app.run("tool.set", json!({"tool": "measure"}))?;
    app.dialogs.open = None;
    app.litho.picking = Some(whose(app));
    Ok(())
}

/// Whether the map's clicks draw the line to cut along.
fn picks(app: &RustGisApp) -> bool {
    app.litho.picking == Some(whose(app)) && app.session.tool == Tool::Measure
}

/// A line finished on the map: the one to cut along when it was asked for; false when it wasn't.
pub(crate) fn picked(app: &mut RustGisApp, line: &[Coord]) -> bool {
    if !picks(app) {
        return false;
    }
    if line.len() > 1 {
        (app.litho.drawn, app.litho.layer) = (line.to_vec(), None);
        // Choosing Explore ends the drawing and brings the dialog back.
        let _ = app.run("tool.set", json!({"tool": "explore"}));
    }
    true
}

/// The line stops being drawn (finished, Esc, another tool): the dialog is back.
pub(crate) fn end_drawing(app: &mut RustGisApp) {
    if app.litho.picking.take().is_some_and(|w| w == whose(app)) {
        let _ = app.dialogs.open(DIALOG, &app.session);
    }
}

/// A line being drawn for a map no longer active stops.
pub(crate) fn drop_stale(app: &mut RustGisApp) {
    if app.litho.picking.is_some_and(|w| w != whose(app)) {
        app.litho.picking = None;
    }
}

/// What the map waits for while the line is drawn, for its hint.
pub(crate) fn hint(app: &RustGisApp) -> Option<String> {
    picks(app).then(|| tl!("Line to cut along: click its points · double-click to finish · Esc goes back").to_string())
}

/// The line drawn, on the map while the dialog is open.
pub(crate) fn paint(app: &RustGisApp, p: &egui::Painter, t: &Tokens, to_screen: impl Fn(Coord) -> Option<egui::Pos2>) {
    let f = &app.litho;
    if app.dialogs.open != Some(DIALOG) || !f.along() || f.layer.is_some() || f.opened != app.session.opened {
        return;
    }
    let points: Vec<egui::Pos2> = f.drawn.iter().filter_map(|c| to_screen(*c)).collect();
    if points.len() > 1 {
        p.extend(egui::Shape::dashed_line(&points, Stroke::new(2.5, t.accent), 8.0, 5.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> RustGisApp {
        let mut app = RustGisApp::with_sample();
        let wells = "WELL_ID,lon,lat,GROUND_M\nW1,100.5,14.1,5\nW2,100.7,14.1,5\nW3,100.5,14,5\nW4,100.7,14,5\n";
        let beds: String = (1..=4).map(|w| format!("W{w},0,10,clay\nW{w},10,30,sand\n")).collect();
        app.session.run("layer.addDataText", &json!({"fileName": "points.csv", "text": wells})).unwrap();
        app.session
            .run("layer.addDataText", &json!({"fileName": "beds.csv", "text": format!("WELL_ID,FROM_M,TO_M,LITHOLOGY\n{beds}")}))
            .unwrap();
        app
    }

    #[test]
    fn every_setting_is_one_the_commands_take() {
        let mut app = app();
        let line = vec![Coord::new(100.5, 14.04), Coord::new(100.7, 14.04)];
        for way in [Way::Distance, Way::Nearest, Way::Direction] {
            for cut in [Cut::Whole, Cut::Front, Cut::Line, Cut::Sections] {
                let f = Form { way, cut, drawn: line.clone(), smaller: true, far: true, tall: true, reach: 9_000.0, ..Form::default() };
                app.session.run("section.lithologyScene", &f.params(false)).unwrap();
                assert_eq!(app.session.run("section.lithology", &f.params(true)).is_ok(), cut != Cut::Sections, "{way:?} {cut:?}");
            }
        }
    }

    #[test]
    fn a_line_drawn_on_the_map_comes_back_to_the_dialog() {
        let mut app = app();
        app.run("ui.dialog", json!({"name": DIALOG})).unwrap();
        app.litho.follow(&app.session);
        app.litho.cut = Cut::Line;
        assert!(!app.litho.ready());
        // From the scene of an earlier block, back on the wells' own map.
        let map = app.session.map().name.clone();
        app.run("section.lithologyScene", json!({})).unwrap();
        start_drawing(&mut app).unwrap();
        assert!(app.session.map().name == map && app.dialogs.open.is_none() && hint(&app).is_some());
        assert!(picked(&mut app, &[Coord::new(100.5, 14.04)]) && picks(&app), "one point is no line yet");
        assert!(picked(&mut app, &[Coord::new(100.5, 14.04), Coord::new(100.7, 14.04)]));
        assert!(app.dialogs.open == Some(DIALOG) && app.session.tool == Tool::Explore && app.litho.ready() && !picks(&app));
        // Esc: back as it was.
        start_drawing(&mut app).unwrap();
        app.run("tool.set", json!({"tool": "explore"})).unwrap();
        assert!(app.dialogs.open == Some(DIALOG) && app.litho.drawn.len() == 2);
        // A measurement of one's own isn't taken.
        app.run("tool.set", json!({"tool": "measure"})).unwrap();
        assert!(!picked(&mut app, &[Coord::new(0.0, 0.0), Coord::new(1.0, 1.0)]));
    }
}
