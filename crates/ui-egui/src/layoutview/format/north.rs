//! A north arrow's Format rows.

use super::*;
use crate::RustGisApp;
use egui::Ui;
use rustgis_engine::map::layout::{Element, ElementKind};
use serde_json::{Value, json};

/// A north arrow's rows in the grid: its colours and the letter over it (its style and the
/// letter's type are picked below the grid, from pictures of the styles).
pub(super) fn north_arrow_rows(app: &mut RustGisApp, ui: &mut Ui, li: usize, e: &Element, update: &dyn Fn(&mut RustGisApp, Value)) {
    let ElementKind::NorthArrow { fill, outline, label, text, svg, halo, .. } = &e.kind else { return };
    let id = e.id;
    for (label, key, current) in [("Fill", "fill", *fill), ("Outline", "outline", *outline)] {
        ui.label(tl!(label));
        let (resp, picked) = crate::widgets::rgba_button(ui, current);
        if let Some(c) = picked {
            crate::widgets::one_step_per_press(app, &resp);
            update(app, json!({key: c.hex()}));
        }
        ui.end_row();
    }
    ui.label(tl!("SVG"));
    ui.label(if svg.is_some() { tl!("Custom") } else { tl!("None") });
    ui.end_row();
    // The browser has no file paths to read an SVG from: there the row is only for Remove.
    if cfg!(not(target_arch = "wasm32")) || svg.is_some() {
        ui.label("");
        ui.horizontal(|ui| {
            #[cfg(not(target_arch = "wasm32"))]
            if ui.button(tl!("Choose File…")).clicked()
                && let Some(path) = crate::dialogs::pick_open(&["svg"], tl!("SVG"))
            {
                update(app, json!({"path": path}));
            }
            if svg.is_some() && ui.button(tl!("Remove")).clicked() {
                update(app, json!({"svg": null}));
            }
        });
        ui.end_row();
    }
    // The letter over the arrow, typed as wanted: N, น, North, ทิศเหนือ; none.
    let input_label = ui.label(tl!("Letter"));
    if let Some(t) = text_field(app, ui, (li, id, "label"), label, false, input_label.id) {
        update(app, json!({"label": t}));
    }
    ui.end_row();
    // The SVG draws its own letter, if any.
    if svg.is_none() {
        crate::textform::halo_rows(app, ui, egui::Id::unique(("arrow_halo", id)), halo, text.color.unwrap_or(*outline), update);
    }
}
