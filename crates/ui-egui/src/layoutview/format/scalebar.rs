//! A scale bar's Format rows.

use super::*;
use crate::RustGisApp;
use crate::widgets::Dragged;
use egui::Ui;
use rustgis_engine::map::layout::{
    Element, ElementKind, MAX_BAR_HEIGHT, MAX_SCALE_BEFORE_ZERO, MAX_SCALE_DECIMALS, MAX_SCALE_DIVISIONS, NumberPlace, ScaleBarFit,
    ScaleUnits, UnitLabel, UnitPlace,
};
use serde_json::{Value, json};

/// A scale bar's rows in the grid (its style and the numbers' type are picked below the grid,
/// from pictures of the styles).
pub(super) fn scale_bar_rows(app: &mut RustGisApp, ui: &mut Ui, li: usize, e: &Element, update: &dyn Fn(&mut RustGisApp, Value)) {
    let ElementKind::ScaleBar {
        units,
        divisions,
        subdivisions,
        divisions_before_zero,
        decimals,
        division,
        fit,
        unit_label,
        unit_text,
        unit_place,
        numbers,
        color,
        fill,
        bar_height,
        text,
        halo,
        ..
    } = &e.kind
    else {
        return;
    };
    let id = e.id;
    let drag_key = |field: &str| number_key(li, id, field);
    let combo = |app: &mut RustGisApp, ui: &mut Ui, label: &str, key: &str, now: (&str, &str), all: Vec<(&str, &str)>| {
        let input_label = ui.label(tl!(label));
        egui::ComboBox::from_id_salt((key, id))
            .selected_text(tl!(now.1))
            .show_ui(ui, |ui| {
                for (code, shown) in all {
                    if ui.selectable_label(now.0 == code, tl!(shown)).clicked() && now.0 != code {
                        update(app, json!({key: code}));
                    }
                }
            })
            .response
            .labelled_by(input_label.id);
        ui.end_row();
    };
    let pairs = |v: Vec<(&'static str, &'static str)>| v;
    combo(app, ui, "Units", "units", (units.code(), units.label()), pairs(ScaleUnits::ALL.iter().map(|v| (v.code(), v.label())).collect()));
    let input_label = ui.label(tl!("Divisions"));
    let mut n = *divisions as u64;
    let drag = Dragged::lend(ui, drag_key("divisions"), &mut n);
    let r = ui
        .add(
            egui::DragValue::new(&mut n)
                .update_while_editing(false)
                .range(1..=MAX_SCALE_DIVISIONS.saturating_sub(*divisions_before_zero).max(1) as u64),
        )
        .labelled_by(input_label.id);
    if drag.settled(ui, &r, &mut n) && n as usize != *divisions {
        update(app, json!({"divisions": n}));
    }
    ui.end_row();
    // The first division split again, as ArcGIS's subdivisions.
    let input_label = ui.label(tl!("Subdivisions"));
    let mut n = *subdivisions as u64;
    let drag = Dragged::lend(ui, drag_key("subdivisions"), &mut n);
    let none = tl!("None");
    let r = ui
        .add(
            egui::DragValue::new(&mut n)
                .update_while_editing(false)
                .range(0..=MAX_SCALE_DIVISIONS as u64)
                .custom_formatter(move |v, _| if v < 2.0 { none.to_string() } else { format!("{v}") }),
        )
        .labelled_by(input_label.id)
        .on_hover_text(tl!("Split the first division into this many parts"));
    if drag.settled(ui, &r, &mut n) && n as usize != *subdivisions {
        update(app, json!({"subdivisions": n}));
    }
    ui.end_row();
    // Whole divisions left of zero; with those right of it, at most ten.
    let input_label = ui.label(tl!("Divisions before zero"));
    let mut n = *divisions_before_zero as u64;
    let drag = Dragged::lend(ui, drag_key("divisionsBeforeZero"), &mut n);
    let most = MAX_SCALE_BEFORE_ZERO.min(MAX_SCALE_DIVISIONS.saturating_sub(*divisions));
    let none = tl!("None");
    let r = ui
        .add(
            egui::DragValue::new(&mut n)
                .update_while_editing(false)
                .range(0..=most as u64)
                .custom_formatter(move |v, _| if v < 1.0 { none.to_string() } else { format!("{v}") }),
        )
        .labelled_by(input_label.id)
        .on_hover_text(tl!("Whole divisions drawn left of zero, labelled with negative numbers"));
    if drag.settled(ui, &r, &mut n) && n as usize != *divisions_before_zero {
        update(app, json!({"divisionsBeforeZero": n}));
    }
    ui.end_row();
    // Each division's length; 0 fits a round one to the element.
    let input_label = ui.label(tl!("Division length"));
    let unit = if *units == ScaleUnits::Auto { "m" } else { units.resolve(1.0).1 };
    let mut v = *division;
    let speed = (v * 0.01).max(0.01);
    let drag = Dragged::lend(ui, drag_key("division"), &mut v);
    let auto = tl!("Auto");
    let r = ui
        .add(
            egui::DragValue::new(&mut v)
                .update_while_editing(false)
                .range(0.0..=1.0e7)
                .speed(speed)
                .custom_formatter(move |v, _| if v <= 0.0 { auto.to_string() } else { format!("{v} {unit}") })
                .custom_parser(|t| {
                    let t: String = t.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
                    Some(t.parse::<f64>().unwrap_or(0.0))
                }),
        )
        .labelled_by(input_label.id)
        .on_hover_text(tl!("Each division's length, e.g. 1 km; Auto picks a round one that fits"));
    if drag.settled(ui, &r, &mut v) && (v - division).abs() > 1e-9 {
        update(app, json!({"division": v}));
    }
    ui.end_row();
    // What gives way without a division length; with one, nothing does.
    let input_label = ui.label(tl!("Fit"));
    ui.add_enabled_ui(*division <= 0.0, |ui| {
        egui::ComboBox::from_id_salt(("scale_fit", id))
            .selected_text(tl!(fit.label()))
            .show_ui(ui, |ui| {
                for v in ScaleBarFit::ALL {
                    if ui.selectable_label(*fit == v, tl!(v.label())).clicked() && *fit != v {
                        update(app, json!({"fit": v.code()}));
                    }
                }
            })
            .response
            .on_disabled_hover_text(tl!("The division length set above sets the bar's length"))
            .labelled_by(input_label.id);
    });
    ui.end_row();
    combo(
        app,
        ui,
        "Unit name",
        "unitLabel",
        (unit_label.code(), unit_label.label()),
        pairs(UnitLabel::ALL.iter().map(|v| (v.code(), v.label())).collect()),
    );
    // The unit as typed: anything typed here names it (custom).
    let input_label = ui.label(tl!("Unit text"));
    let key = (li, id, Field::Own("unitText"));
    let shown = if *unit_label == UnitLabel::Custom { unit_text.clone() } else { String::new() };
    let mut buf = app.layout.typing.remove(&key).unwrap_or_else(|| shown.clone());
    let abbr = if *units == ScaleUnits::Auto { "km" } else { units.resolve(1.0).1 };
    let hint = unit_label.name(abbr, "");
    let r = ui
        .add(egui::TextEdit::singleline(&mut buf).hint_text(hint).desired_width(140.0))
        .labelled_by(input_label.id)
        .on_hover_text(tl!("Type the unit as it should read, e.g. กิโลเมตร; empty goes back to the unit name"));
    if r.lost_focus() {
        if buf.trim() != shown.trim() {
            if buf.trim().is_empty() {
                update(app, json!({"unitText": "", "unitLabel": "abbreviation"}));
            } else {
                update(app, json!({"unitText": buf}));
            }
        }
    } else if r.has_focus() {
        app.layout.typing.insert(key, buf);
    }
    ui.end_row();
    combo(
        app,
        ui,
        "Unit place",
        "unitPlace",
        (unit_place.code(), unit_place.label()),
        pairs(UnitPlace::ALL.iter().map(|v| (v.code(), v.label())).collect()),
    );
    combo(
        app,
        ui,
        "Numbers",
        "numbers",
        (numbers.code(), numbers.label()),
        pairs(NumberPlace::ALL.iter().map(|v| (v.code(), v.label())).collect()),
    );
    let input_label = ui.label(tl!("Decimals"));
    let shown = |d: Option<u8>| d.map_or_else(|| tl!("Auto").to_string(), |d| d.to_string());
    egui::ComboBox::from_id_salt(("scale_decimals", id))
        .selected_text(shown(*decimals))
        .show_ui(ui, |ui| {
            for d in std::iter::once(None).chain((0..=MAX_SCALE_DECIMALS as u8).map(Some)) {
                if ui.selectable_label(*decimals == d, shown(d)).clicked() && *decimals != d {
                    update(app, json!({"decimals": d.map_or(json!("auto"), |d| json!(d))}));
                }
            }
        })
        .response
        .labelled_by(input_label.id)
        .on_hover_text(tl!("The decimal places every number shows, its thousands set apart; Auto shows as many as each needs"));
    ui.end_row();
    let input_label = ui.label(tl!("Bar height"));
    let mut v = *bar_height;
    let drag = Dragged::lend(ui, drag_key("barHeight"), &mut v);
    let auto = tl!("Auto");
    let r = ui
        .add(
            egui::DragValue::new(&mut v)
                .update_while_editing(false)
                .range(0.0..=MAX_BAR_HEIGHT)
                .speed(0.1)
                .custom_formatter(move |v, _| if v <= 0.0 { auto.to_string() } else { format!("{} pt", (v * 10.0).round() / 10.0) })
                .custom_parser(|t| {
                    let t: String = t.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
                    Some(t.parse::<f64>().unwrap_or(0.0))
                }),
        )
        .labelled_by(input_label.id);
    if drag.settled(ui, &r, &mut v) && (v - bar_height).abs() > 1e-9 {
        update(app, json!({"barHeight": v}));
    }
    ui.end_row();
    for (label, key, current) in [("Bar color", "color", *color), ("Light color", "fill", *fill)] {
        ui.label(tl!(label));
        let (resp, picked) = crate::widgets::rgba_button(ui, current);
        if let Some(c) = picked {
            crate::widgets::one_step_per_press(app, &resp);
            update(app, json!({key: c.hex()}));
        }
        ui.end_row();
    }
    crate::textform::halo_rows(app, ui, egui::Id::unique(("scale_halo", id)), halo, text.color.unwrap_or(*color), update);
}
