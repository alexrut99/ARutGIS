//! Building Library (View › Scene › 3D Buildings): the 3D building models that come with the program, to
//! place where the real building stands or at the map's centre, turned as wanted.

use rustgis_engine::map::building_models::library;
use serde_json::{Value, json};

use crate::RustGisApp;

/// The map scale a placed building is shown at, for each metre it reaches from its middle.
const SCALE_PER_METRE: f64 = 7.0;
/// The largest scale it is shown at.
const CLOSEST: f64 = 600.0;

/// Shows a placed building: off the globe, close to it and tilted, from its front.
fn show(app: &mut RustGisApp, v: &Value) {
    if app.session.map().projection.is_globe() {
        let _ = app.run("map.projection", json!({"type": "mercator"}));
    }
    let scale = (v["reach"].as_f64().unwrap_or(0.0) * SCALE_PER_METRE).max(CLOSEST);
    let _ = app.run("map.goToXY", json!({"lon": v["lon"], "lat": v["lat"], "scale": scale, "bearing": v["bearing"], "pitch": 55}));
    app.map.invalidate();
}

/// The dialog. Returns whether it should close.
pub fn building_library(app: &mut RustGisApp, ui: &mut egui::Ui) -> bool {
    let code = crate::i18n::current().code();
    ui.label(egui::RichText::new(tl!("Buildings modelled in 3D, to place on a map as a layer. More are added with new versions.")).weak());
    ui.add_space(6.0);
    let Some(first) = library().first() else { return true };
    if !library().iter().any(|m| m.id == app.dialogs.b) {
        app.dialogs.b = first.id.clone();
    }
    for m in library() {
        ui.radio_value(&mut app.dialogs.b, m.id.clone(), m.name.in_language(code));
    }
    let picked = library().iter().find(|m| m.id == app.dialogs.b).unwrap_or(first);
    ui.label(egui::RichText::new(picked.note.in_language(code)).small().weak());
    ui.label(
        egui::RichText::new(crate::i18n::fmt("About {height} m high", &[("height", &format!("{:.0}", picked.height()))])).small().weak(),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let label = ui.label(tl!("Turn clockwise (degrees)"));
        ui.add(egui::TextEdit::singleline(&mut app.dialogs.a).hint_text("0").desired_width(60.0)).labelled_by(label.id);
    });
    ui.add_space(8.0);
    let mut at: Option<Value> = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button(tl!("Place Where It Stands")).on_hover_text(tl!("At the real building's place, and shows it.")).clicked() {
            at = Some(json!({}));
        }
        if ui.button(tl!("Place at the Map's Centre")).clicked() {
            match rustgis_engine::cmd::thai_sheets::centre(&app.session) {
                Ok(c) => at = Some(json!({"lon": c.x, "lat": c.y})),
                Err(e) => app.dialogs.error = Some(e),
            }
        }
    });
    if let Some(mut p) = at {
        let turn = app.dialogs.a.trim();
        match if turn.is_empty() { Ok(0.0) } else { turn.parse::<f64>() } {
            Ok(r) if r.is_finite() => {
                p["model"] = json!(picked.id);
                p["rotation"] = json!(r);
                p["name"] = json!(picked.name.in_language(code));
                match app.run("building.place", p) {
                    Ok(v) => {
                        app.dialogs.error = None;
                        show(app, &v);
                        return true;
                    }
                    Err(e) => app.dialogs.error = Some(e),
                }
            }
            _ => app.dialogs.error = Some(tl!("Turn is a number of degrees, such as 90").to_string()),
        }
    }
    ui.add_space(4.0);
    ui.button(tl!("Close")).clicked()
}
