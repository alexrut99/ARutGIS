//! Open 3D Building Model (View › Scene › 3D Buildings): a `.rgisbuilding` file placed where the real
//! building stands or at the map's centre, turned as wanted. Dropped on the window, one is placed
//! where the real building stands.

use serde_json::{Value, json};

use crate::RustGisApp;

/// The map scale a placed model is shown at, for each metre it reaches from its middle.
const SCALE_PER_METRE: f64 = 7.0;
/// The largest scale it is shown at.
const CLOSEST: f64 = 600.0;

/// Shows a placed model: off the globe, close to it and tilted, from its front.
fn show(app: &mut RustGisApp, v: &Value) {
    if app.session.map().projection.is_globe() {
        let _ = app.run("map.projection", json!({"type": "mercator"}));
    }
    let scale = (v["reach"].as_f64().unwrap_or(0.0) * SCALE_PER_METRE).max(CLOSEST);
    let _ = app.run("map.goToXY", json!({"lon": v["lon"], "lat": v["lat"], "scale": scale, "bearing": v["bearing"], "pitch": 55}));
}

/// Places the model file `p` names (`path` or `data`) and shows it: as the dialog said when it
/// `asked` for the file, else where the real building stands.
pub(crate) fn open(app: &mut RustGisApp, mut p: Value, asked: bool) -> Result<Value, String> {
    let at = app.ui.building_at.take();
    if let Some(Value::Object(at)) = at.filter(|_| asked) {
        for (k, v) in at {
            p[k] = v;
        }
    }
    p["language"] = json!(if crate::i18n::current().code() == "th" { "th" } else { "en" });
    let r = app.run_by_user("building.open", p);
    if let Ok(v) = &r {
        show(app, v);
    }
    app.map.invalidate();
    r
}

/// The dialog. Returns whether it should close.
pub(crate) fn dialog(app: &mut RustGisApp, ui: &mut egui::Ui) -> bool {
    ui.label(egui::RichText::new(tl!("Places a building model file (.rgisbuilding) on the map as a layer.")).weak());
    ui.add_space(6.0);
    ui.radio_value(&mut app.dialogs.b, String::new(), tl!("Where the real building stands"));
    ui.radio_value(&mut app.dialogs.b, "centre".to_string(), tl!("At the map's centre"));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let label = ui.label(tl!("Turn clockwise (degrees)"));
        ui.add(egui::TextEdit::singleline(&mut app.dialogs.a).hint_text("0").desired_width(60.0)).labelled_by(label.id);
    });
    ui.add_space(8.0);
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(tl!("Choose a File…")).clicked() {
            match chosen(app) {
                Ok(at) => {
                    app.dialogs.error = None;
                    app.ui.building_at = Some(at);
                    // A file that can't be placed is said as a notice, as for every opened item.
                    let _ = app.run("ui.openItem", json!({"kind": "building"}));
                    close = true;
                }
                Err(e) => app.dialogs.error = Some(e),
            }
        }
        close |= ui.button(tl!("Close")).clicked();
    });
    close
}

/// Where the dialog says to put the model.
fn chosen(app: &RustGisApp) -> Result<Value, String> {
    let turn = app.dialogs.a.trim();
    let turn = if turn.is_empty() { Some(0.0) } else { turn.parse::<f64>().ok().filter(|v| v.is_finite()) };
    let mut at = json!({"rotation": turn.ok_or_else(|| tl!("Turn is a number of degrees, such as 90").to_string())?});
    if app.dialogs.b == "centre" {
        let c = rustgis_engine::cmd::thai_sheets::centre(&app.session)?;
        (at["lon"], at["lat"]) = (json!(c.x), json!(c.y));
    }
    Ok(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = r##"{"format":1,"id":"t","name":{"en":"House","th":"บ้าน"},"note":{"en":"By eye","th":"ประมาณ"},"place":[100.5,13.8],"materials":[{"name":"wall","color":"#FFFFFF"}],"pieces":[[0,0,3,[0,0,8,0,8,6]]]}"##;

    /// The dialog's place and turn go to the file it asked for, not to one dropped later.
    #[test]
    fn only_the_file_the_dialog_asked_for_takes_its_place() {
        let mut app = RustGisApp::new(rustgis_engine::Session::new(rustgis_engine::Project::default()));
        app.ui.building_at = Some(json!({"lon": 10.0, "lat": 20.0, "rotation": 90.0}));
        app.ui.pending_open = Some("building.open");
        let v = app.open_picked("a.rgisbuilding", MODEL.as_bytes()).unwrap();
        assert_eq!((v["lon"].as_f64(), v["rotation"].as_f64()), (Some(10.0), Some(90.0)));
        app.ui.building_at = Some(json!({"lon": 10.0, "lat": 20.0}));
        let v = app.open_picked("A.RGISBUILDING", MODEL.as_bytes()).unwrap();
        assert_eq!((v["lon"].as_f64(), v["rotation"].as_f64()), (Some(100.5), Some(0.0)));
        assert!(app.ui.building_at.is_none());
        assert!(app.open_picked("b.rgisbuilding", b"{}").is_err());
    }
}
