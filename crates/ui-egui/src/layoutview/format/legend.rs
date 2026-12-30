//! A legend's Format rows.

use super::checklist::{Details, Mark, Pick, Row, Spec, checklist};
use super::legend_breaks::{break_change, break_mark, one_row_change};
use super::*;
use crate::RustGisApp;
use crate::widgets::Dragged;
use egui::{Ui, vec2};
use rustgis_engine::data::GeometryType;
use rustgis_engine::map::Drawn;
use rustgis_engine::map::Map;
use rustgis_engine::map::layout::{
    AreaPatch, Element, ElementKind, LEGEND_PATCH_OUTLINE_MAX_PT, LEGEND_WRAP_RANGE, LayerPatches, Layout, LegendFit, LegendPatch,
    LegendSizes, LinePatch, MAX_LEGEND_COLUMNS, MAX_LEGEND_SPACING, MAX_PATCH, PatchForm,
};
use rustgis_engine::render::layout::{class_row_labels, class_row_symbols, legend_lists, legend_place, legend_wrap_room_mm};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;

/// A legend's rows in the grid.
pub(super) fn legend_property_rows(app: &mut RustGisApp, ui: &mut Ui, li: usize, e: &Element, update: &dyn Fn(&mut RustGisApp, Value)) {
    let ElementKind::Legend {
        title,
        subtitle,
        all_classes,
        hide_other,
        show_no_data,
        columns,
        column_breaks,
        text_size,
        fit,
        show_layer_names,
        show_counts,
        sizes,
        look,
        headings,
        one_row,
        wrap_width,
        color,
        halo,
        ..
    } = &e.kind
    else {
        return;
    };
    let id = e.id;
    let drag_key = |field: &str| number_key(li, id, field);
    let input_label = ui.label(tl!("Title"));
    if let Some(tt) = text_field(app, ui, (li, id, "title"), title, false, input_label.id) {
        update(app, json!({"title": tt}));
    }
    ui.end_row();
    let input_label = ui.label(tl!("Subtitle"));
    if let Some(text) = text_field(app, ui, (li, id, "subtitle"), subtitle, false, input_label.id) {
        update(app, json!({"subtitle": text}));
    }
    ui.end_row();
    // Its headings (#5196), each with what it names on hover; given in its layers' rows, taken off here.
    for (k, h) in headings.list.iter().enumerate() {
        ui.label(if k == 0 { tl!("Headings") } else { Default::default() });
        ui.horizontal(|ui| {
            let shown = ui.label(egui::RichText::new(&h.text).strong());
            if h.names() > 0 {
                // Built only while hovered, not every frame.
                shown.on_hover_ui(|ui| {
                    let classes = h.classes.iter().map(|(layer, classes)| format!("{layer}: {}", classes.join(", ")));
                    let named: Vec<String> = h.layers.iter().cloned().chain(classes).collect();
                    ui.label(named.join("; "));
                });
            }
            let remove = ui.button(tl!("Remove"));
            if remove.on_hover_text(tl!("Take this heading off: what it names goes back before the first heading")).clicked() {
                let rest: Vec<_> = headings.list.iter().enumerate().filter(|&(i, _)| i != k).map(|(_, h)| h).collect();
                update(app, json!({"headings": rest}));
            }
        });
        ui.end_row();
    }
    // Off, the legend lists only what the frame draws (#207).
    let input_label = ui.label(tl!("All classes"));
    let mut all = *all_classes;
    if ui.checkbox(&mut all, "").labelled_by(input_label.id).changed() {
        update(app, json!({"allClasses": all}));
    }
    ui.end_row();
    let input_label = ui.label(tl!("Hide other values"));
    let mut hide = *hide_other;
    if ui.checkbox(&mut hide, "").labelled_by(input_label.id).changed() {
        update(app, json!({"hideOther": hide}));
    }
    ui.end_row();
    let input_label = ui.label(tl!("Show no data"));
    let mut show = *show_no_data;
    if ui.checkbox(&mut show, "").labelled_by(input_label.id).changed() {
        update(app, json!({"showNoData": show}));
    }
    ui.end_row();
    let input_label = ui.label(tl!("Columns"));
    let mut n = *columns as u64;
    let drag = Dragged::lend(ui, drag_key("columns"), &mut n);
    // Column breaks (#3445) and one row set the columns, so the command refuses these beside them.
    let broken = !column_breaks.is_empty();
    let set = broken || *one_row;
    let set_by = if *one_row { tl!("Set by One row") } else { tl!("Set by the legend's column breaks") };
    let r = ui
        .add_enabled(!set, egui::DragValue::new(&mut n).update_while_editing(false).range(1..=MAX_LEGEND_COLUMNS as u64))
        .labelled_by(input_label.id)
        .on_hover_text(tl!("The columns its rows are laid in; a fit that adds columns starts from these"))
        .on_disabled_hover_text(set_by);
    if drag.settled(ui, &r, &mut n) && n as usize != *columns {
        update(app, json!({"columns": n}));
    }
    ui.end_row();
    let input_label = ui.label(tl!("One row"));
    let mut one = *one_row;
    // Headings (#5196) lay the legend's blocks in its columns, so the command refuses one row beside them.
    if ui
        .add_enabled(headings.is_empty(), egui::Checkbox::new(&mut one, ""))
        .labelled_by(input_label.id)
        .on_hover_text(tl!("Every entry side by side in one row, the layers' names over their classes"))
        .on_disabled_hover_text(tl!("Take the legend's headings off first: they lay out its columns"))
        .changed()
    {
        update(app, one_row_change((*columns, *fit), broken, one));
    }
    ui.end_row();
    // Every break at once: one on a layer the legend no longer lists has no check of its own.
    if broken {
        ui.label("");
        let remove = ui.button(tl!("Remove Column Breaks"));
        if remove.on_hover_text(tl!("Let the legend share its rows out among its columns again")).clicked() {
            update(app, json!({"columnBreaks": []}));
        }
        ui.end_row();
    }
    let input_label = ui.label(tl!("Fit"));
    let current = fit.kept();
    egui::ComboBox::from_id_salt(("legend_fit", id))
        .selected_text(tl!(current.label()))
        // Cut short at the pane's edge: the value chosen can be longer than the column (#3757).
        .width(crate::widgets::fit(ui, ui.spacing().combo_width))
        .truncate()
        .show_ui(ui, |ui| {
            for v in LegendFit::ALL {
                let adds = matches!(v, LegendFit::AdjustColumns | LegendFit::AdjustColumnsAndSize);
                let row = egui::Button::selectable(current == v, tl!(v.label()));
                if ui.add_enabled(!(set && adds), row).on_disabled_hover_text(set_by).clicked() && current != v {
                    update(app, json!({"fit": v.code()}));
                }
            }
        })
        .response
        .labelled_by(input_label.id)
        .on_hover_text(tl!(
            "What gives way when the rows don't fit the box: the text's size, the columns, or nothing, leaving the last rows out"
        ));
    ui.end_row();
    let input_label = ui.label(tl!("Layer names"));
    let mut names = show_layer_names.shown();
    if ui
        .checkbox(&mut names, "")
        .labelled_by(input_label.id)
        .on_hover_text(tl!("The name over each layer's classes; a layer drawn in one symbol keeps its name"))
        .changed()
    {
        update(app, json!({"showLayerNames": names}));
    }
    ui.end_row();
    let input_label = ui.label(tl!("Feature counts"));
    let mut counts = show_counts.shown();
    if ui
        .checkbox(&mut counts, "")
        .labelled_by(input_label.id)
        .on_hover_text(tl!("The number of features after each class, and after the name of a layer drawn in one symbol"))
        .changed()
    {
        update(app, json!({"showCounts": counts}));
    }
    ui.end_row();
    let input_label = ui.label(tl!("Sizes"));
    let current = sizes.kept();
    egui::ComboBox::from_id_salt(("legend_sizes", id))
        .selected_text(tl!(current.label()))
        .width(crate::widgets::fit(ui, ui.spacing().combo_width))
        .truncate()
        .show_ui(ui, |ui| {
            for v in LegendSizes::ALL {
                if ui.selectable_label(current == v, tl!(v.label())).clicked() && current != v {
                    update(app, json!({"sizes": v.code()}));
                }
            }
        })
        .response
        .labelled_by(input_label.id)
        .on_hover_text(tl!("How a point layer's marker sizes are drawn: a row each, or one inside another on a common base"));
    ui.end_row();
    // The patches the symbols are drawn in, and the room between the rows.
    for (label, key, current, most) in [
        ("Patch width", "patchWidth", look.patch_width, MAX_PATCH),
        ("Patch height", "patchHeight", look.patch_height, MAX_PATCH),
        ("Row spacing", "rowSpacing", look.spacing, MAX_LEGEND_SPACING),
    ] {
        let input_label = ui.label(tl!(label));
        let mut v = current;
        let drag = Dragged::lend(ui, drag_key(key), &mut v);
        let zero = if key == "rowSpacing" { "0 pt".to_string() } else { tl!("Auto").to_string() };
        let r = ui
            .add(
                egui::DragValue::new(&mut v)
                    .update_while_editing(false)
                    .range(0.0..=most)
                    .speed(0.2)
                    .custom_formatter(move |v, _| if v <= 0.0 { zero.clone() } else { format!("{} pt", (v * 10.0).round() / 10.0) })
                    .custom_parser(|t| {
                        let t: String = t.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
                        Some(t.parse::<f64>().unwrap_or(0.0))
                    }),
            )
            .labelled_by(input_label.id);
        if drag.settled(ui, &r, &mut v) && (v - current).abs() > 1e-9 {
            update(app, json!({key: v}));
        }
        ui.end_row();
    }
    let shapes = [
        (
            "Line patch",
            "linePatch",
            (look.line_patch.code(), look.line_patch.label()),
            LinePatch::ALL.iter().map(|v| (v.code(), v.label())).collect::<Vec<_>>(),
        ),
        (
            "Area patch",
            "areaPatch",
            (look.area_patch.code(), look.area_patch.label()),
            AreaPatch::ALL.iter().map(|v| (v.code(), v.label())).collect(),
        ),
    ];
    for (label, key, now, all) in shapes {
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
    }
    // Long names and labels broken into lines (#3854); on, it starts at the room a class label has in
    // its column, so what runs past the box breaks at once.
    let input_label = ui.label(tl!("Wrap names"));
    let mut wrap = wrap_width.is_some();
    if ui
        .checkbox(&mut wrap, "")
        .labelled_by(input_label.id)
        .on_hover_text(tl!("Break a layer name or class label wider than the wrap width into lines"))
        .changed()
    {
        let room = legend_wrap_room_mm(e.w, drawn_columns(app, li, e), *text_size, look);
        let width = if wrap { room.clamp(*LEGEND_WRAP_RANGE.start(), *LEGEND_WRAP_RANGE.end()) } else { 0.0 };
        update(app, json!({"wrapWidth": width}));
    }
    ui.end_row();
    if let Some(current) = *wrap_width {
        let input_label = ui.label(tl!("Wrap width"));
        let mut mm = current;
        let drag = Dragged::lend(ui, drag_key("wrapWidth"), &mut mm);
        let r = ui
            .add(
                egui::DragValue::new(&mut mm).update_while_editing(false).range(LEGEND_WRAP_RANGE).speed(0.5).max_decimals(1).suffix(" mm"),
            )
            .labelled_by(input_label.id)
            .on_hover_text(tl!("How wide a name or label may be before it is broken into lines"));
        if drag.settled(ui, &r, &mut mm) && (mm - current).abs() > 1e-6 {
            update(app, json!({"wrapWidth": mm}));
        }
        ui.end_row();
    }
    // Its names' and labels' points; the title, rows and swatches follow (#2581).
    if let Some(pt) = text_size_row(ui, tl!("Text size"), drag_key("textSize"), *text_size) {
        update(app, json!({"textSize": pt}));
    }
    crate::textform::halo_rows(app, ui, egui::Id::unique(("legend_halo", id)), halo, color.unwrap_or(INK), update);
}

/// The layers of its frame's map a legend can list, once each and as it draws them: each vector
/// layer, each raster drawn by classes (#1679) and each WMS or WMTS layer with a legend.
pub(in crate::layoutview) fn legend_order(maps: &[Map], layout: &Layout, kind: &ElementKind) -> Vec<String> {
    let ElementKind::Legend { frame, layer_order, .. } = kind else { return Vec::new() };
    let map = layout.element(*frame).and_then(|f| match &f.kind {
        ElementKind::MapFrame { map, .. } => maps.iter().find(|m| m.name.eq_ignore_ascii_case(map)),
        _ => None,
    });
    let Some(m) = map else { return Vec::new() };
    // Once each: layers may share a name, and the legend leaves names out.
    let mut names: Vec<String> = Vec::new();
    let listed = m.stack().into_iter().filter_map(|d| match d {
        Drawn::Layer(i) => m.layers.get(i).filter(|l| legend_lists(l)).map(|l| &l.name),
        Drawn::Tile(i) => m.tiles.get(i).filter(|t| !t.legends.is_empty()).map(|t| &t.name),
    });
    for name in listed {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            names.push(name.clone());
        }
    }
    names.sort_by_cached_key(|n| legend_place(layer_order, n));
    names
}

/// The share of a label box's row its caption takes.
const CAPTION_WIDTH: f32 = 0.4;

/// A box holding the legend's own text for a layer or one of its classes, `hint` (the text shown
/// without one) while it's empty. What it sends is saved as any Format box's is (#3348).
fn label_box(app: &mut RustGisApp, ui: &mut Ui, key: &DraftKey, current: &str, hint: &str, name: &str) -> Option<String> {
    let mut buf = draft(app, key, current);
    // No limit of its own: a text too long is refused and stays here, never cut.
    let edit = egui::TextEdit::singleline(&mut buf).id_salt("label").hint_text(hint).desired_width(f32::INFINITY);
    let r = ui.add(edit);
    // Named for its layer and class, so the boxes tell apart to a screen reader.
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
    // The hint is gone once the box holds a text.
    let r = r.on_hover_text(hint);
    if r.lost_focus() {
        return send(app, key, current, buf);
    }
    if r.has_focus() {
        app.layout.typing.insert(key.clone(), buf);
    }
    None
}

/// How many columns a legend's rows are drawn in, as far as its settings say: one for each class in
/// one row (#3487, which has no limit), one more than its column breaks (#3445) else, its `columns`
/// otherwise. Counted over every class a layer can list, so with some left out it is more than are
/// drawn and the room per column less. A fit that adds columns (adjust columns, or columns and
/// size) picks its own count when it is drawn, which this doesn't know: the start is then wider
/// than the room its columns have.
fn drawn_columns(app: &RustGisApp, li: usize, e: &Element) -> usize {
    let ElementKind::Legend { frame, exclude, one_row, column_breaks, columns, .. } = &e.kind else { return 1 };
    if *one_row {
        let map = app.session.project.layouts.get(li).and_then(|l| l.element(*frame)).and_then(|f| match &f.kind {
            ElementKind::MapFrame { map, .. } => app.session.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(map)),
            _ => None,
        });
        let Some(map) = map else { return *columns };
        let left_out = |name: &str| exclude.iter().any(|x| x.eq_ignore_ascii_case(name));
        let layers = map.layers.iter().filter(|l| legend_lists(l) && !left_out(&l.name)).map(|l| class_row_labels(l).len().max(1));
        let tiles = map.tiles.iter().filter(|t| !t.legends.is_empty() && !left_out(&t.name)).map(|_| 1);
        return layers.chain(tiles).sum::<usize>().max(1);
    }
    if column_breaks.is_empty() { *columns } else { (column_breaks.len() + 1).min(MAX_LEGEND_COLUMNS) }
}

/// The layers a legend lists, below the grid.
pub(super) fn legend_layers(
    app: &mut RustGisApp,
    ui: &mut Ui,
    layout: &Layout,
    li: usize,
    e: &Element,
    update: &dyn Fn(&mut RustGisApp, Value),
) {
    let id = e.id;
    // The label boxes drawn: text typed into any other is saved.
    let mut drawn = HashSet::new();
    // The layers a legend lists: a checkbox for each vector layer of its frame's map, each raster
    // drawn by classes (#1679) and each WMS or WMTS layer with a legend, ticked when listed. Names
    // gone from the map drop out of the list as it's written back.
    if let ElementKind::Legend { frame, exclude, layer_order, column_breaks, one_row, columns, fit, headings, .. } = &e.kind {
        let frame_map = layout.element(*frame).and_then(|f| match &f.kind {
            ElementKind::MapFrame { map, .. } => Some(map),
            _ => None,
        });
        let map = frame_map.and_then(|name| app.session.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(name)));
        let names = legend_order(&app.session.project.maps, layout, &e.kind);
        let on_map = |x: &str| {
            map.is_some_and(|m| m.layers.iter().map(|l| &l.name).chain(m.tiles.iter().map(|t| &t.name)).any(|n| n.eq_ignore_ascii_case(x)))
        };
        // The names left out that the map still has, those not listed here (a raster's on a ramp)
        // too.
        let kept: Vec<String> = exclude.iter().filter(|x| on_map(x)).cloned().collect();
        // The same for the names ordered that aren't listed here.
        let unlisted: Vec<&String> = layer_order.iter().filter(|x| on_map(x) && !names.iter().any(|n| n.eq_ignore_ascii_case(x))).collect();
        // What a row or button asks for, sent once the map is no longer read, as a box's text is.
        let mut change = None;
        let mut texts = Vec::new();
        // A patch's colour picked (#3735), with the button it was picked in, for one undo step a press.
        let mut picked: Vec<(Value, egui::Response)> = Vec::new();
        // With none to list, still there to reset the legend's own order or the names left out.
        if !names.is_empty() || !layer_order.is_empty() || !kept.is_empty() {
            let left_out = |n: &str| exclude.iter().any(|x| x.eq_ignore_ascii_case(n));
            // The breaks the map still has, which a change writes back.
            let breaks_kept: Vec<String> = column_breaks.iter().filter(|x| on_map(x)).cloned().collect();
            let first = names.iter().position(|n| !left_out(n));
            let rows = || {
                names
                    .iter()
                    .enumerate()
                    .map(|(i, n)| {
                        // By the legend's own text for it, still naming its layer: to a screen reader,
                        // the keyboard and among equal texts.
                        let own = legend_text(&e.kind, n, None);
                        let text = if own.is_empty() || own == *n { n.clone() } else { format!("{own} ({n})") };
                        let on = column_breaks.iter().any(|b| b.eq_ignore_ascii_case(n));
                        let mark = Mark {
                            on,
                            name: crate::i18n::fmt("{name} starts a column", &[("name", n.as_str())]),
                            hover: tl!("Starts a column"),
                            // Headings (#5196) lay out the columns: the command refuses breaks beside them.
                            disabled: if headings.is_empty() || on {
                                break_mark(!left_out(n), first == Some(i), on, breaks_kept.len(), *one_row)
                            } else {
                                Some(tl!("Take the legend's headings off first: they lay out its columns").into())
                            },
                        };
                        Row {
                            name: n.clone(),
                            key: n.to_ascii_lowercase(),
                            text,
                            also: own,
                            ticked: !left_out(n),
                            movable: true,
                            mark: Some(mark),
                        }
                    })
                    .collect()
            };
            let reset = !layer_order.is_empty() || !kept.is_empty();
            let spec = Spec {
                title: tl!("Layers"),
                // By layout too, as element ids repeat: the section's filter, rows, scroll and
                // open classes take their ids from it.
                id: egui::Id::unique(("legend_layers", &layout.name, id)),
                open: !exclude.is_empty() || !layer_order.is_empty(),
                filter: tl!("Filter layers"),
                no_match: tl!("No layers match your search."),
                tick: tl!("List this layer in the legend"),
                select_all: tl!("List every layer shown"),
                select_none: tl!("Leave out every layer shown"),
                // The legend as it started: its texts for layers and classes stay.
                reset: reset.then(|| tl!("List every layer again in the map's order")),
                keep_one: false,
            };
            let mut body = |ui: &mut Ui, i: usize| {
                let Some(n) = names.get(i) else { return };
                let args = [("name", n.as_str())];
                let layer: Arc<str> = n.as_str().into();
                // The classes of the map's layers of this name (a web layer has none), read before
                // a box changes the app.
                let classes: Vec<String> = frame_map
                    .and_then(|name| app.session.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(name)))
                    .into_iter()
                    .flat_map(|m| &m.layers)
                    .filter(|l| l.name.eq_ignore_ascii_case(n))
                    .flat_map(class_row_labels)
                    .collect();
                // Whether its classes have a patch to write a code in: polygons' and rasters' do.
                let boxed = frame_map
                    .and_then(|name| app.session.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(name)))
                    .into_iter()
                    .flat_map(|m| &m.layers)
                    .filter(|l| l.name.eq_ignore_ascii_case(n))
                    .any(|l| l.is_raster() || !matches!(l.geometry_type(), GeometryType::Point | GeometryType::Polyline));
                // Headings lay out the columns, which one row and the breaks do too.
                let no_heading = (*one_row || !column_breaks.is_empty())
                    .then(|| tl!("Turn One row off and take the column breaks off first: headings lay out the columns"));
                // The classes it leaves out (#3735), each a box unticked beside its label.
                let hidden: Vec<&String> = match &e.kind {
                    ElementKind::Legend { hidden_classes, .. } => hidden_classes.of(n).into_iter().flatten().collect(),
                    _ => Vec::new(),
                };
                // Its own patches (#3735), and the first map layer of this name not drawn as a heat
                // map, whose symbols they stand in for.
                let patches = match &e.kind {
                    ElementKind::Legend { patches, .. } => patches.of(n),
                    _ => None,
                };
                let symbols = frame_map
                    .and_then(|name| app.session.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(name)))
                    // A heat map's colour bar takes no patch.
                    .and_then(|m| m.layers.iter().find(|l| l.name.eq_ignore_ascii_case(n) && l.heat_map().is_none()))
                    .map(PatchSymbols::of);
                let mut entry = |ui: &mut Ui, class: Option<&str>, hint: &str, name: String| {
                    // A patch of its own (#3735): a layer drawn in one symbol's, or a class's.
                    let patched = symbols.as_ref().filter(|_| class.is_some() || classes.is_empty());
                    // A class takes its layer's one patch, which its own change spreads.
                    let own = patches.and_then(|p| match (p, class) {
                        (LayerPatches::Layer(patch), _) => Some(patch),
                        (LayerPatches::Classes(c), Some(class)) => c.get(class),
                        _ => None,
                    });
                    let inherited = class.is_some() && matches!(patches, Some(LayerPatches::Layer(_)));
                    let details_id = egui::Id::unique(("legend_patch_details", li, id, &*layer, class));
                    let details_open = ui.data(|d| d.get_temp::<bool>(details_id)).unwrap_or(false);
                    let field = Field::Label { layer: layer.clone(), class: class.map(Arc::from) };
                    let current = legend_text(&e.kind, n, class);
                    drawn.insert(field.clone());
                    let key = (li, id, field);
                    ui.horizontal(|ui| {
                        // Its caption, in a column of one width: a class's always, as a box
                        // holding any text shows no hint.
                        let column = vec2(ui.available_width() * CAPTION_WIDTH, ui.spacing().interact_size.y);
                        ui.allocate_ui_with_layout(column, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_min_width(column.x);
                            if let Some(class) = class {
                                let mut listed = !hidden.iter().any(|h| *h == class);
                                let tick = ui.checkbox(&mut listed, "").on_hover_text(tl!("List this class in the legend"));
                                let named = crate::i18n::fmt("List {class} of {name}", &[("class", class), ("name", n.as_str())]);
                                tick.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, listed, &named));
                                if tick.changed() {
                                    let mut next: Vec<&str> = hidden.iter().map(|h| h.as_str()).filter(|h| *h != class).collect();
                                    if !listed {
                                        next.push(class);
                                    }
                                    texts.push(json!({"hiddenClasses": {&*layer: next}}));
                                }
                            }
                            if let Some(l) = patched
                                && let Some((patch, resp)) = patch_button(ui, l, class, own, n)
                            {
                                picked.push((json!({"patches": patch_change(&layer, class, patch)}), resp));
                            }
                            ui.add(egui::Label::new(class.unwrap_or(tl!("Label"))).truncate());
                        });
                        // The box, and past it the button that gives a row its symbol again, or
                        // opens the rest of the patch of a row without one, so a long list stays short.
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if patched.is_some() && own.is_some() {
                                if let Some(resp) = reset_button(ui, class, n) {
                                    picked.push((json!({"patches": patch_change(&layer, class, None)}), resp));
                                }
                            } else if patched.is_some_and(|l| l.row(class).is_some()) {
                                let more = ui.small_button("…").on_hover_text(tl!("Outline, width and form of its patch"));
                                let row = patch_row(class, n);
                                let named = crate::i18n::fmt("Patch options of {name}", &[("name", row.as_str())]);
                                more.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, details_open, &named));
                                if more.clicked() {
                                    ui.data_mut(|d| d.insert_temp(details_id, !details_open));
                                }
                            }
                            if let Some(text) = label_box(app, ui, &key, &current, hint, &name) {
                                texts.push(field_change(&key.2, &current, text, None));
                            }
                        });
                    });
                    // The rest of its patch, but for a row without a symbol to start from.
                    if let Some(l) = patched.filter(|l| (own.is_some() || details_open) && l.row(class).is_some()) {
                        let drag = egui::Id::unique(("legend_patch_width", li, id, &*layer, class));
                        let line = if l.draws_line(own) { tl!("Line") } else { tl!("Outline") };
                        // Its form in a row of its own, which a point's marker has none of.
                        for (caption, form) in [(line, false), (tl!("Shape"), true)] {
                            if form && l.point {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                let column = vec2(ui.available_width() * CAPTION_WIDTH, ui.spacing().interact_size.y);
                                ui.allocate_ui_with_layout(column, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.set_min_width(column.x);
                                    ui.add(egui::Label::new(egui::RichText::new(caption).weak()).truncate());
                                });
                                let of = (class, own, inherited);
                                let pick = if form { patch_form(ui, of, n) } else { patch_outline(ui, l, of, n, drag) };
                                if let Some((patch, resp)) = pick {
                                    picked.push((json!({"patches": patch_change(&layer, class, patch)}), resp));
                                }
                            });
                        }
                    }
                    // The heading its layer goes under, or a class's code and title.
                    let more: Vec<(Field, &str, &str, String)> = match class {
                        None => vec![(
                            Field::Heading { layer: layer.clone() },
                            tl!("Heading"),
                            tl!("None"),
                            crate::i18n::fmt("Heading of {name}", &[("name", n.as_str())]),
                        )],
                        Some(class) => {
                            let args = [("class", class), ("name", n.as_str())];
                            let field = |part| Field::Detail { layer: layer.clone(), class: class.into(), part };
                            let code = boxed
                                .then(|| (field("code"), tl!("Code"), tl!("None"), crate::i18n::fmt("Code of {class} in {name}", &args)));
                            let title =
                                (field("title"), tl!("Bold title"), tl!("None"), crate::i18n::fmt("Title of {class} in {name}", &args));
                            code.into_iter().chain([title]).collect()
                        }
                    };
                    for (field, caption, hint, name) in more {
                        let current = legend_field(&e.kind, &field).unwrap_or_default();
                        drawn.insert(field.clone());
                        let heading = matches!(field, Field::Heading { .. });
                        let off = no_heading.filter(|_| heading && current.is_empty());
                        let key = (li, id, field);
                        ui.push_id(caption, |ui| {
                            ui.horizontal(|ui| {
                                let column = vec2(ui.available_width() * CAPTION_WIDTH, ui.spacing().interact_size.y);
                                ui.allocate_ui_with_layout(column, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.set_min_width(column.x);
                                    ui.add(egui::Label::new(egui::RichText::new(caption).weak()).truncate()).on_hover_text(match &key.2 {
                                        Field::Heading { .. } => {
                                            tl!("The heading this layer goes under in the legend; layers given the same one share it")
                                        }
                                        Field::Detail { part: "code", .. } => {
                                            tl!("A short code written in the class's patch, such as a map unit's")
                                        }
                                        _ => tl!("Drawn in bold in place of the class's label"),
                                    });
                                });
                                let typed = ui.add_enabled_ui(off.is_none(), |ui| label_box(app, ui, &key, &current, hint, &name));
                                if let Some(why) = off {
                                    typed.response.on_disabled_hover_text(why);
                                }
                                if let Some(text) = typed.inner {
                                    texts.push(match &key.2 {
                                        Field::Heading { layer } => heading_change(&e.kind, layer, &text, &names),
                                        field => field_change(field, &current, text, None),
                                    });
                                }
                            });
                        });
                    }
                };
                ui.indent("labels", |ui| {
                    entry(ui, None, n, crate::i18n::fmt("Label of {name}", &args));
                    // One box a label: classes that share one share its text.
                    let mut seen = HashSet::new();
                    for class in classes.iter().filter(|c| seen.insert(c.as_str())) {
                        let args = [("class", class.as_str()), ("name", n.as_str())];
                        ui.push_id(class, |ui| {
                            entry(ui, Some(class), class, crate::i18n::fmt("Label of {class} in {name}", &args));
                        });
                    }
                });
            };
            let named = |open: bool, name: &str| {
                let args = [("name", name)];
                if open {
                    crate::i18n::fmt("Hide the labels of {name}", &args)
                } else {
                    crate::i18n::fmt("Show the labels of {name}", &args)
                }
            };
            let details = Details { show: tl!("Show labels"), hide: tl!("Hide labels"), named: &named, body: &mut body };
            // The names left out once `these` are listed or not, the rest as they are.
            let exclude_with = |these: &[&String], listed: bool| {
                let mut next: Vec<&String> = kept.iter().filter(|x| !these.iter().any(|n| x.eq_ignore_ascii_case(n))).collect();
                if !listed {
                    next.extend(these);
                }
                json!({"exclude": next})
            };
            change = checklist(ui, &spec, rows, Some(details)).map(|(pick, _)| match pick {
                Pick::Tick(i, on) => exclude_with(&names.get(i).into_iter().collect::<Vec<_>>(), on),
                Pick::Shown(shown, on) => exclude_with(&shown.iter().filter_map(|&i| names.get(i)).collect::<Vec<_>>(), on),
                Pick::Swap(a, b) => {
                    let mut next: Vec<&String> = names.iter().collect();
                    next.swap(a, b);
                    // Those ordered but not listed stay ordered, after these.
                    next.extend(&unlisted);
                    json!({"layerOrder": next})
                }
                Pick::Mark(i, on) => {
                    let name = names.get(i).map_or("", String::as_str);
                    // Of the breaks, only those the map has are written back.
                    let has = |x: &str| breaks_kept.iter().any(|b| b == x);
                    break_change(&names, column_breaks, has, (*columns, *fit), name, on)
                }
                Pick::Reset => json!({"exclude": [], "layerOrder": []}),
            });
        }
        for (change, resp) in picked {
            crate::widgets::one_step_per_press(app, &resp);
            update(app, change);
        }
        for change in texts.into_iter().chain(change) {
            update(app, change);
        }
    }
    super::super::save_hidden_labels(app, li, id, &drawn);
}

/// What a row's patch controls pick (#3735): its whole patch as it is now, or none, its symbol
/// again. And the control picked in.
type PatchPick = (Option<LegendPatch>, egui::Response);

/// What a layer's patch colour buttons show without a patch (#3735), read before a button changes
/// the app: whether it draws lines, its one symbol, and its classes' symbols by label.
struct PatchSymbols {
    line: bool,
    /// Whether it draws points, whose markers take no form.
    point: bool,
    one: rustgis_engine::map::Symbol,
    classes: Vec<(String, rustgis_engine::map::Symbol)>,
}

impl PatchSymbols {
    fn of(l: &rustgis_engine::map::Layer) -> PatchSymbols {
        PatchSymbols {
            line: l.geometry_type() == rustgis_engine::data::GeometryType::Polyline,
            point: !l.is_raster() && l.geometry_type() == GeometryType::Point,
            one: l.renderer.symbol_for(&l.dataset, 0),
            classes: class_row_symbols(l),
        }
    }

    /// The symbol of the row of `class` (or of the layer drawn in one, without one). None for a row
    /// the layer's classes don't hold (its "No data" row).
    fn row(&self, class: Option<&str>) -> Option<rustgis_engine::map::Symbol> {
        match class {
            Some(class) => self.classes.iter().find(|(label, _)| label == class).map(|(_, s)| *s),
            None => Some(self.one),
        }
    }

    /// Whether a row with the patch `own` is drawn as a line, not a box or a marker.
    fn draws_line(&self, own: Option<&LegendPatch>) -> bool {
        match own.and_then(|p| p.shape) {
            Some(PatchForm::Line) => true,
            Some(PatchForm::Box) => false,
            None => self.line,
        }
    }
}

/// A legend row's patch colour button (#3735), for the class `class` of a layer whose symbols are
/// `l` (or the layer drawn in one symbol, without one), showing its `own` patch's colour, else its
/// symbol's: a fill, or a line's colour. What was picked, and the button picked in.
fn patch_button(ui: &mut Ui, l: &PatchSymbols, class: Option<&str>, own: Option<&LegendPatch>, name: &str) -> Option<PatchPick> {
    // The colour its patch shows: a line's, unless drawn as a box, or a box's fill.
    let line = l.draws_line(own);
    // A row without a symbol to start from: its patch can only be reset.
    let Some(symbol) = l.row(class) else { return None };
    let mut patch = own.copied().unwrap_or_default();
    let shown = if line { patch.outline.unwrap_or(symbol.stroke) } else { patch.fill.unwrap_or(symbol.fill) };
    let named = match class {
        Some(class) => crate::i18n::fmt("Patch colour of {class} in {name}", &[("class", class), ("name", name)]),
        None => crate::i18n::fmt("Patch colour of {name}", &[("name", name)]),
    };
    let (resp, colour) = crate::widgets::rgba_button(ui, shown);
    let resp = resp.on_hover_text(tl!("The colour of its patch in this legend; the map keeps its symbol"));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColorWell, true, &named));
    colour?;
    *(if line { &mut patch.outline } else { &mut patch.fill }) = colour;
    Some((Some(patch), resp))
}

/// The button that gives the row of `class` (or the layer `name`) its symbol again (#3735).
fn reset_button(ui: &mut Ui, class: Option<&str>, name: &str) -> Option<egui::Response> {
    let reset = ui.small_button(tl!("Reset")).on_hover_text(tl!("Draw its patch with its symbol again"));
    let named = crate::i18n::fmt("Reset the patch of {name}", &[("name", class.unwrap_or(name))]);
    reset.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &named));
    reset.clicked().then_some(reset)
}

/// The row of `class` in the layer `name`, as its patch's controls are named.
fn patch_row_name(class: &str, name: &str) -> String {
    crate::i18n::fmt("{class} in {name}", &[("class", class), ("name", name)])
}

/// A row a patch may be given: its class (none for a layer drawn in one symbol), its own patch, and
/// whether that is its layer's one patch.
type PatchedRow<'a> = (Option<&'a str>, Option<&'a LegendPatch>, bool);

/// `patch` unless it changes nothing: then none.
fn kept_patch(patch: LegendPatch) -> Option<LegendPatch> {
    (!patch.is_empty()).then_some(patch)
}

/// The name of a row, as its patch's controls are named.
fn patch_row(class: Option<&str>, name: &str) -> String {
    class.map_or_else(|| name.to_string(), |class| patch_row_name(class, name))
}

/// A row's own outline: its colour (a line's is its colour button) and width. `key` names the row
/// for a drag.
fn patch_outline(ui: &mut Ui, l: &PatchSymbols, (class, own, _): PatchedRow, name: &str, key: egui::Id) -> Option<PatchPick> {
    let symbol = l.row(class)?;
    let patch = own.copied().unwrap_or_default();
    let row = patch_row(class, name);
    let args = [("name", row.as_str())];
    let mut picked = None;
    if !l.draws_line(own) {
        let (resp, colour) = crate::widgets::rgba_button(ui, patch.outline.unwrap_or(symbol.stroke));
        let resp = resp.on_hover_text(tl!("The colour of its patch's outline in this legend; the map keeps its symbol"));
        let named = crate::i18n::fmt("Outline colour of {name}", &args);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColorWell, true, &named));
        if colour.is_some() {
            picked = Some((kept_patch(LegendPatch { outline: colour, ..patch }), resp));
        }
    }
    let saved = patch.width.unwrap_or(f64::from(symbol.stroke_width));
    let mut width = saved;
    let drag = Dragged::lend(ui, key, &mut width);
    let resp = ui
        .add(
            egui::DragValue::new(&mut width)
                .update_while_editing(false)
                .range(0.0..=LEGEND_PATCH_OUTLINE_MAX_PT)
                .speed(0.1)
                .max_decimals(2)
                .suffix(" pt"),
        )
        .on_hover_text(tl!("How thick its line or outline is in this legend"));
    let named = crate::i18n::fmt("Line width of {name}", &args);
    ui.ctx().accesskit_node_builder(resp.id, |node| node.set_label(named));
    if drag.settled(ui, &resp, &mut width) && (width - saved).abs() > 1e-9 {
        picked = Some((kept_patch(LegendPatch { width: Some(width), ..patch }), resp));
    }
    picked
}

/// The form a row's patch is drawn in. A class whose patch is its layer's can change its form but
/// not let go of it.
fn patch_form(ui: &mut Ui, (class, own, inherited): PatchedRow, name: &str) -> Option<PatchPick> {
    let patch = own.copied().unwrap_or_default();
    let row = patch_row(class, name);
    let args = [("name", row.as_str())];
    let label = |form: Option<PatchForm>| match form {
        None => tl!("Automatic"),
        Some(PatchForm::Box) => tl!("Area"),
        Some(PatchForm::Line) => tl!("Line"),
    };
    let named = crate::i18n::fmt("Patch form of {name}", &args);
    let combo = egui::ComboBox::from_id_salt("patch_form")
        .width(crate::widgets::fit(ui, 70.0))
        .truncate()
        .selected_text(label(patch.shape))
        .show_ui(ui, |ui| {
            let mut chosen = None;
            for form in [None, Some(PatchForm::Box), Some(PatchForm::Line)] {
                // A class can't let go of the form its layer's patch gives it.
                if form.is_none() && inherited && patch.shape.is_some() {
                    continue;
                }
                if ui.selectable_label(patch.shape == form, label(form)).clicked() && patch.shape != form {
                    chosen = Some(form);
                }
            }
            chosen
        });
    let resp = combo.response.on_hover_text(tl!("Draw its patch as an area or a line; Automatic follows its layer"));
    ui.ctx().accesskit_node_builder(resp.id, |node| node.set_label(named));
    combo.inner.flatten().map(|shape| (kept_patch(LegendPatch { shape, ..patch }), resp))
}

/// The `patches` change that gives the class `class` of `layer` (or the layer) the patch `patch`, or
/// its symbol again without one.
fn patch_change(layer: &str, class: Option<&str>, patch: Option<LegendPatch>) -> Value {
    let patch = match patch {
        // A class's `{}`, as a class labelled like a patch's key (`fill`) takes it; a layer's `null`.
        None if class.is_some() => json!({}),
        None => Value::Null,
        Some(own) => {
            let mut o = serde_json::Map::new();
            for (k, v) in [("fill", own.fill), ("outline", own.outline)] {
                if let Some(v) = v {
                    o.insert(k.into(), json!(v.hex()));
                }
            }
            if let Some(w) = own.width {
                o.insert("width".into(), json!(w));
            }
            if let Some(f) = own.shape {
                o.insert("shape".into(), json!(f.code()));
            }
            Value::Object(o)
        }
    };
    match class {
        Some(class) => json!({layer: {class: patch}}),
        None => json!({layer: patch}),
    }
}
