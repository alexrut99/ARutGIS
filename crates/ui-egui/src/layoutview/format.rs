//! The Format pane of the selected layout element; each element's own rows are in its file under `format/`.

mod anchor;
mod bivariate;
mod chart;
mod checklist;
mod colorbar;
mod frame;
mod legend;
mod legend_breaks;
mod north;
mod picture;
mod scalebar;
mod shadow;
mod shapes;
mod table;
mod text;

use super::*;
use crate::RustGisApp;
use crate::points::Unit;
use crate::theme::{Tokens, semibold};
use crate::widgets::Dragged;
use anchor::*;
use bivariate::*;
pub(super) use bivariate::{class_orders, order_settles};
use chart::*;
use colorbar::*;
use egui::{Color32, Ui, vec2};
use frame::*;
pub(super) use legend::legend_order;
use legend::*;
use north::*;
use picture::*;
use rustgis_engine::map::layout::{
    Arrange, Element, ElementKind, FrameShape, INK, LAYOUT_TEXT_SIZE, Layout, LegendHeading, MAX_BACKGROUND_PADDING, MAX_BACKGROUND_RADIUS,
    MAX_BACKGROUND_WIDTH, Orientation, PictureClip,
};
use rustgis_engine::map::symbology::Dash;
use scalebar::*;
use serde_json::{Value, json};
use shadow::*;
use shapes::*;
use std::sync::Arc;
use table::*;
use text::*;

/// A row picking horizontal or vertical: the one picked when it changes, as its command code.
pub(super) fn orientation_row(ui: &mut Ui, current: Orientation) -> Option<&'static str> {
    ui.label(tl!("Orientation"));
    let mut picked = None;
    ui.horizontal(|ui| {
        for (label, o, code) in [("Horizontal", Orientation::Horizontal, "horizontal"), ("Vertical", Orientation::Vertical, "vertical")] {
            if ui.selectable_label(current == o, tl!(label)).clicked() && current != o {
                picked = Some(code);
            }
        }
    });
    ui.end_row();
    picked
}

/// A field text is typed into.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Field {
    /// One of the element's own, by its command key.
    Own(&'static str),
    /// A legend's own text for a layer, or for one of that layer's classes (#3436).
    Label { layer: Arc<str>, class: Option<Arc<str>> },
    /// A class's `code` or `title` in a legend (`part`, its command key).
    Detail { layer: Arc<str>, class: Arc<str>, part: &'static str },
    /// The heading a legend's layer goes under, by its text.
    Heading { layer: Arc<str> },
    /// A map frame's grid's coordinate system, by the grid's instance, not its place (#4353).
    Grid(u64),
    /// A section line's name box, by the line's instance and the name it has: a line renamed
    /// from outside drops the text, as one removed does.
    Section(u64, Arc<str>),
}

impl From<&'static str> for Field {
    fn from(key: &'static str) -> Self {
        Field::Own(key)
    }
}

/// A field's text, by the layout's place, the element and the field.
pub(super) type DraftKey = (usize, u32, Field);

/// The text a legend has of its own for a layer or a class of it; empty without one, or on any
/// other element.
pub(super) fn legend_text(kind: &ElementKind, layer: &str, class: Option<&str>) -> String {
    let ElementKind::Legend { labels, class_labels, .. } = kind else { return String::new() };
    let text = match class {
        Some(class) => class_labels.of(layer).and_then(|own| own.get(class)),
        // By its name in any case, as the legend draws it.
        None => labels.get(layer).or_else(|| labels.iter().find(|(n, _)| n.eq_ignore_ascii_case(layer)).map(|(_, l)| l)),
    };
    text.cloned().unwrap_or_default()
}

/// The text a legend's own field (a label, a class's code or title, a layer's heading) holds in
/// `kind`; `None` for another field or element.
pub(super) fn legend_field(kind: &ElementKind, field: &Field) -> Option<String> {
    let ElementKind::Legend { class_details, headings, .. } = kind else { return None };
    match field {
        Field::Label { layer, class } => Some(legend_text(kind, layer, class.as_deref())),
        Field::Detail { layer, class, part } => {
            let detail = class_details.of(layer).and_then(|own| own.get(&**class));
            Some(detail.map(|d| if *part == "code" { d.code.clone() } else { d.title.clone() }).unwrap_or_default())
        }
        Field::Heading { layer } => Some(
            headings
                .list
                .iter()
                .find(|h| h.layers.iter().any(|n| n.eq_ignore_ascii_case(layer)))
                .map(|h| h.text.clone())
                .unwrap_or_default(),
        ),
        _ => None,
    }
}

/// The `layout.update` that puts a legend's `layer` under the heading `text`, or under none when it
/// is blank: with the layers a heading of that text has already, else under a new one, placed by
/// the first of the layers each heading names in `order`, the legend's. One left naming nothing
/// goes; one that named this layer alone is renamed where it is.
pub(super) fn heading_change(kind: &ElementKind, layer: &str, text: &str, order: &[String]) -> Value {
    let ElementKind::Legend { headings, .. } = kind else { return json!({}) };
    let text = text.trim();
    let mut list = headings.list.clone();
    let named = |h: &LegendHeading| h.layers.iter().any(|n| n.eq_ignore_ascii_case(layer));
    let joins = !text.is_empty() && list.iter().any(|h| h.text.trim() == text && !named(h));
    if !text.is_empty()
        && !joins
        && let Some(own) = list.iter_mut().find(|h| named(h) && h.names() == 1)
    {
        own.text = text.to_string();
        return json!({"headings": list});
    }
    for h in &mut list {
        h.layers.retain(|n| !n.eq_ignore_ascii_case(layer));
    }
    if joins {
        if let Some(h) = list.iter_mut().find(|h| h.text.trim() == text) {
            h.layers.push(layer.to_string());
        }
    } else if !text.is_empty() {
        let place = |n: &str| order.iter().position(|o| o.eq_ignore_ascii_case(n));
        let first = |h: &LegendHeading| h.layers.iter().chain(h.classes.keys()).filter_map(|n| place(n)).min();
        let at = place(layer).and_then(|own| list.iter().position(|h| first(h).is_some_and(|f| f > own))).unwrap_or(list.len());
        let new = LegendHeading { text: text.to_string(), layers: vec![layer.to_string()], ..Default::default() };
        list.insert(at.min(list.len()), new);
    }
    list.retain(|h| h.names() > 0);
    json!({"headings": list})
}

/// The Filter box of a map frame shaped by a layer's polygons (#3457): it is sent inside the
/// frame's `shape`, with its layer.
pub(super) const SHAPE_FILTER: &str = "shape filter";

/// A frame's grid with that instance, and its place.
pub(super) fn grid_at(kind: &ElementKind, instance: u64) -> Option<(usize, &rustgis_engine::map::layout::Grid)> {
    kind.grid_list().enumerate().find(|(_, g)| g.instance.id() == instance)
}

/// Whether a frame has a grid with that instance, among its grids or as one's second grid.
pub(super) fn has_grid(kind: &ElementKind, instance: u64) -> bool {
    kind.grid_list().any(|g| g.instance.id() == instance || g.second.as_ref().is_some_and(|s| s.instance.id() == instance))
}

/// A frame's section line with that instance, while it has that name.
pub(super) fn section_of<'a>(kind: &'a ElementKind, instance: u64, name: &str) -> Option<&'a rustgis_engine::map::layout::Section> {
    let ElementKind::MapFrame { sections, .. } = kind else { return None };
    sections.iter().find(|s| s.instance.id() == instance && s.name == name)
}

/// The `layout.update` parameters giving `field`, whose value is `current`, the text `text`.
/// `place` is a grid's among its frame's, as it is now; `None` for any other field.
pub(super) fn field_change(field: &Field, current: &str, text: String, place: Option<usize>) -> Value {
    match field {
        // A section line is told by its name.
        Field::Section(..) => json!({"section": {"name": current, "newName": text}}),
        // Trimmed again: the command reads the text as given, and `save_fields` already trimmed it.
        Field::Grid(_) => match place {
            Some(n @ 1..) => json!({"grid": {"crs": text.trim(), "index": n}}),
            _ => json!({"grid": {"crs": text.trim()}}),
        },
        // An emptied unit label gives the unit's abbreviation back.
        Field::Own("unitLabel") if text.is_empty() => json!({"unitLabel": Value::Null}),
        // A bivariate key's order box is a list.
        Field::Own(key @ ("xClasses" | "yClasses")) => json!({*key: order_named(&text)}),
        Field::Own(key) => json!({*key: text}),
        Field::Detail { layer, class, part } => json!({"classDetails": {&**layer: {&**class: {*part: text}}}}),
        // Sent whole by [`heading_change`], which has the legend's others.
        Field::Heading { .. } => json!({}),
        Field::Label { layer, class: None } => json!({"labels": {&**layer: text}}),
        Field::Label { layer, class: Some(class) } => json!({"classLabels": {&**layer: {&**class: text}}}),
    }
}

/// A text a field sent to its element ([`send`]).
pub(super) struct Sent {
    /// The value the element had: another one drops the text.
    pub(super) was: String,
    text: String,
    /// Set when its field was drawn or saved this frame. [`super::save_drafts`] keeps the text of
    /// the element shown: an own field's while drawn, a legend label's while its value is `was`.
    pub(super) drawn: bool,
}

/// What a text field holding `current` shows: the text being typed, else the one it sent while the
/// element still has the value it was typed over (so the command refused it, #3348), else `current`.
pub(super) fn draft(app: &mut RustGisApp, key: &DraftKey, current: &str) -> String {
    // A value set since, by this text or from elsewhere, drops what was sent.
    if app.layout.sent.get(key).is_some_and(|s| s.was != current) {
        app.layout.sent.remove(key);
    }
    let kept = app.layout.sent.get_mut(key).map(|s| {
        s.drawn = true;
        s.text.clone()
    });
    app.layout.typing.remove(key).or(kept).unwrap_or_else(|| current.to_string())
}

/// What a text field gives its element on losing focus: `text`, when it differs from `current`
/// and wasn't sent already, kept for [`draft`] in case it is refused. A field is left more than
/// once with the same refused text (egui says so again, the user clicks in and out): it is said
/// once.
pub(super) fn send(app: &mut RustGisApp, key: &DraftKey, current: &str, text: String) -> Option<String> {
    // A name is trimmed by its command: spaces alone around it change nothing. A blank element
    // name is ignored without a word, so it isn't kept either.
    // A blank label where the legend has none of its own changes nothing either.
    let unchanged = match &key.2 {
        Field::Own("name") => text.trim() == current || text.trim().is_empty(),
        Field::Section(..) => text.trim() == current,
        Field::Own(_) | Field::Grid(_) => false,
        Field::Label { .. } | Field::Detail { .. } | Field::Heading { .. } => current.is_empty() && text.trim().is_empty(),
    };
    if text == current || unchanged {
        app.layout.sent.remove(key);
        return None;
    }
    if app.layout.sent.get(key).is_some_and(|s| s.was == current && s.text == text) {
        return None;
    }
    app.layout.sent.insert(key.clone(), Sent { was: current.to_string(), text: text.clone(), drawn: true });
    Some(text)
}

/// A text field whose typing is kept in the view's state while it has focus. Returns the new text
/// when the field loses focus with a change; one the element doesn't take stays in the field.
pub(super) fn text_field(
    app: &mut RustGisApp,
    ui: &mut Ui,
    key: (usize, u32, &'static str),
    current: &str,
    multiline: bool,
    label_id: egui::Id,
) -> Option<String> {
    hinted_text_field(app, ui, key, current, multiline, None, label_id)
}

/// [`text_field`] showing `hint` while it's empty.
pub(super) fn hinted_text_field(
    app: &mut RustGisApp,
    ui: &mut Ui,
    key: (usize, u32, &'static str),
    current: &str,
    multiline: bool,
    hint: Option<&str>,
    label_id: egui::Id,
) -> Option<String> {
    let key = (key.0, key.1, Field::Own(key.2));
    let mut buf = draft(app, &key, current);
    let mut edit = if multiline {
        egui::TextEdit::multiline(&mut buf).desired_rows(3).desired_width(240.0)
    } else {
        egui::TextEdit::singleline(&mut buf)
    };
    if let Some(hint) = hint {
        edit = edit.hint_text(hint);
    }
    let r = ui.add(edit).labelled_by(label_id);
    if r.lost_focus() {
        return send(app, &key, current, buf);
    }
    if r.has_focus() {
        app.layout.typing.insert(key, buf);
    }
    None
}

/// An outline in a map frame's properties (its extent indicator, its border): the command key its
/// changes go under, its width's drag id, and its colour and width (points) within `range`.
pub(super) struct Outline {
    key: &'static str,
    drag: egui::Id,
    color: rustgis_engine::map::Rgba,
    width: f64,
    range: std::ops::RangeInclusive<f64>,
}

/// An outline's Color and Line width rows, one component for the extent indicator and the border
/// (#2557): each change goes to `update` as `{key: {"color"|"width": …}}`, the width with `hint`
/// on hover.
pub(super) fn outline_rows(
    app: &mut RustGisApp,
    ui: &mut Ui,
    grid: impl egui::AsIdSalt,
    line: Outline,
    hint: Option<&str>,
    update: &dyn Fn(&mut RustGisApp, Value),
) {
    egui::Grid::new(grid).num_columns(2).show(ui, |ui| {
        ui.label(tl!("Color"));
        let (resp, picked) = crate::widgets::rgba_button(ui, line.color);
        if let Some(c) = picked {
            crate::widgets::one_step_per_press(app, &resp);
            update(app, json!({line.key: {"color": c.hex()}}));
        }
        ui.end_row();
        let input_label = ui.label(tl!("Line width"));
        let mut w = line.width;
        let drag = Dragged::lend(ui, line.drag, &mut w);
        let r = Unit::SymbolPt
            .add_with(ui, egui::DragValue::new(&mut w).update_while_editing(false).range(line.range).speed(0.05).max_decimals(2), hint)
            .labelled_by(input_label.id);
        if drag.settled(ui, &r, &mut w) && (w - line.width).abs() > 1e-6 {
            update(app, json!({line.key: {"width": w}}));
        }
        ui.end_row();
    });
}

/// Marks a frame's second grid's widgets' ids apart from its first's.
pub(super) const SECOND_GRID: u32 = 1 << 31;

/// The Format pane (#516): the selected layout element's properties, while its layout is on
/// screen: in its own window, or in the view unless Model Designer is there. Otherwise it waits
/// for a selection.
pub fn format(app: &mut RustGisApp, ui: &mut Ui, t: &Tokens) {
    // Not changed while another project is read to open: what changed would keep it from landing,
    // and an edit refused meanwhile would be left only in the field.
    let frozen = crate::reading_a_project(app);
    ui.add_enabled_ui(!frozen, |ui| element_format(app, ui, t));
}

fn element_format(app: &mut RustGisApp, ui: &mut Ui, t: &Tokens) {
    let on_screen = app.session.active_layout.filter(|_| !app.mb.shown() || super::window::detached(app));
    let layout = on_screen.and_then(|li| Some((li, shown_layout(app, li)?)));
    let selected = layout.as_ref().and_then(|(li, l)| Some((*li, app.layout.selected.filter(|id| l.element(*id).is_some())?)));
    // More than one selected: what they can do together.
    if let Some((li, l)) = layout.as_ref()
        && app.layout.selection(l).len() > 1
    {
        let (li, l) = (*li, l.clone());
        app.layout.drawn = selected;
        many(app, ui, &l, li);
        return;
    }
    match (layout, selected) {
        (Some((li, layout)), Some(drawn)) => {
            app.layout.drawn = Some(drawn);
            let Some(e) = layout.element(drawn.1) else { return };
            // Where it is ("Layout: Text"), as the pane also formats a text on the map ("Map: Text").
            let heading = crate::i18n::fmt("Layout: {kind}", &[("kind", tl_raw!(e.kind.label()))]);
            ui.label(egui::RichText::new(heading).font(semibold(14.0)));
            ui.separator();
            // Locked (#536), its properties show but take no change until it is unlocked.
            let mut lock = e.locked;
            if ui
                .checkbox(&mut lock, tl!("Locked"))
                .on_hover_text(tl!("Keep it from being moved, resized, deleted or edited by mistake"))
                .changed()
            {
                let _ = app.run("layout.update", json!({"layout": li, "element": e.id, "locked": lock}));
            }
            ui.add_enabled_ui(!e.locked, |ui| properties(app, ui, &layout, li));
            // The list stays usable on a locked frame: selecting one of them changes nothing of it.
            if let Some(placed) = placed_layout(app, li) {
                anchored_list(app, ui, &layout, &placed, e);
            }
            element_actions(app, ui, &layout, li, e.id);
        }
        _ => {
            ui.label(egui::RichText::new(tl!("Select an element to format it.")).color(t.text_dim));
        }
    }
}

/// What the Format pane says of a text's lines left out (#2346), below its box or past the 200
/// a text draws, as the page drawn counts them: `None` when they all fit.
pub(super) fn lines_left_out_label(loss: &rustgis_engine::render::layout::TextLoss) -> Option<String> {
    // Lines past the 200 a text draws aren't the box's: no box draws them. Lines left out of
    // both are said of both, as the command's notice says them.
    let n = || loss.left_out.max(1).to_string();
    match (loss.left_out, loss.at_least, loss.below_box, loss.past_limit) {
        (0, false, ..) => None,
        (1, false, _, false) => Some(tl!("1 line doesn't fit the box").to_string()),
        (_, false, _, false) => Some(crate::i18n::fmt("{n} lines don't fit the box", &[("n", &n())])),
        (_, true, _, false) => Some(crate::i18n::fmt("{n} or more lines don't fit the box", &[("n", &n())])),
        (_, false, true, true) => Some(crate::i18n::fmt("{n} lines don't fit the box or the 200 a text draws", &[("n", &n())])),
        (_, true, true, true) => Some(crate::i18n::fmt("{n} or more lines don't fit the box or the 200 a text draws", &[("n", &n())])),
        (1, false, false, true) => Some(tl!("1 line isn't drawn: a text draws 200 at most").to_string()),
        (_, false, false, true) => Some(crate::i18n::fmt("{n} lines aren't drawn: a text draws 200 at most", &[("n", &n())])),
        (_, true, false, true) => Some(crate::i18n::fmt("{n} or more lines aren't drawn: a text draws 200 at most", &[("n", &n())])),
    }
}

/// Each number kept across a drag until it is let go (#607): one key per layout, element and field.
pub(super) fn number_key(li: usize, element: u32, field: &str) -> egui::Id {
    egui::Id::unique(("layout_drag", li, element, field))
}

/// The selected element's properties.
pub(super) fn properties(app: &mut RustGisApp, ui: &mut Ui, layout: &Layout, li: usize) {
    let Some(e) = app.layout.selected.and_then(|id| layout.element(id)).cloned() else { return };
    let id = e.id;
    // Each number kept across a drag until it is let go (#607): one key per layout, element and field.
    let drag_key = |field: &str| number_key(li, id, field);
    let update = |app: &mut RustGisApp, p: Value| {
        let mut p = p;
        p["layout"] = json!(li);
        p["element"] = json!(id);
        let _ = app.run("layout.update", p);
    };
    // Where the page draws it, for an element anchored to a place: its box stored isn't.
    let Some(placed) = placed_layout(app, li) else { return };
    let drawn = placed.element(id).unwrap_or(&e);
    crate::textform::section(ui, "Element", |ui| {
        egui::Grid::new(("layout_props", id)).num_columns(2).min_col_width(crate::textform::LABEL_W).spacing(vec2(8.0, 6.0)).show(
            ui,
            |ui| {
                let input_label = ui.label(tl!("Name"));
                if let Some(name) = text_field(app, ui, (li, id, "name"), &e.name, false, input_label.id) {
                    update(app, json!({"name": name}));
                }
                ui.end_row();
                for (label, key, v) in [("X (mm)", "x", e.x), ("Y (mm)", "y", e.y), ("Width (mm)", "w", e.w), ("Height (mm)", "h", e.h)] {
                    let input_label = ui.label(tl!(label));
                    // An anchored element's box is where its anchor puts it: read, not set.
                    if e.anchor.is_some() && matches!(key, "x" | "y") {
                        let shown = if key == "x" { drawn.x } else { drawn.y };
                        // One the frame doesn't show is drawn nowhere.
                        ui.label(if e.visible && !drawn.visible { "–".to_string() } else { format!("{shown:.1}") });
                        ui.end_row();
                        continue;
                    }
                    let mut val = v;
                    let drag = Dragged::lend(ui, drag_key(key), &mut val);
                    let r = ui
                        .add(egui::DragValue::new(&mut val).update_while_editing(false).speed(0.5).max_decimals(1))
                        .labelled_by(input_label.id);
                    if drag.settled(ui, &r, &mut val) && (val - v).abs() > 1e-6 {
                        update(app, json!({key: val}));
                    }
                    ui.end_row();
                }
                // Turned about its centre; a line turns by its angle, below.
                if e.kind.turns() {
                    let input_label = ui.label(tl!("Rotation (°)"));
                    let v = e.rotation;
                    let mut val = v;
                    let drag = Dragged::lend(ui, drag_key("rotation"), &mut val);
                    let r = ui
                        .add(egui::DragValue::new(&mut val).update_while_editing(false).speed(1.0).range(-180.0..=180.0).max_decimals(1))
                        .labelled_by(input_label.id)
                        .on_hover_text(tl!("Degrees anticlockwise about its centre; or drag its round handle"));
                    if drag.settled(ui, &r, &mut val) && (val - v).abs() > 1e-6 {
                        update(app, json!({"rotation": val}));
                    }
                    ui.end_row();
                }
                let input_label = ui.label(tl!("Visible"));
                let mut vis = e.visible;
                if ui.checkbox(&mut vis, "").labelled_by(input_label.id).changed() {
                    update(app, json!({"visible": vis}));
                }
                ui.end_row();
                if e.kind.takes_anchor() {
                    anchor_rows(app, ui, layout, li, &e, drawn, &update);
                }
                match &e.kind {
                    ElementKind::Text { .. } => text_rows(app, ui, &e, &update),
                    ElementKind::Legend { .. } => legend_property_rows(app, ui, li, &e, &update),
                    ElementKind::Colorbar { .. } => colorbar_rows(app, ui, layout, li, &e, &update),
                    ElementKind::Bivariate(_) => bivariate_rows(app, ui, layout, li, &e, &update),
                    ElementKind::MapFrame { .. } => frame_rows(app, ui, li, &e, &update),
                    ElementKind::NorthArrow { .. } => north_arrow_rows(app, ui, li, &e, &update),
                    ElementKind::Picture { .. } => picture_rows(app, ui, li, &e, &update),
                    ElementKind::ScaleBar { .. } => scale_bar_rows(app, ui, li, &e, &update),
                    ElementKind::Chart { .. } => chart_rows(app, ui, layout, li, &e, &update),
                    ElementKind::Table { .. } => table_look(app, ui, li, &e, &update),
                    ElementKind::Rectangle { .. } | ElementKind::Ellipse { .. } => shape_rows(app, ui, li, &e, &update),
                    ElementKind::Line { .. } => line_rows(app, ui, li, &e, &update),
                    _ => {}
                }
                // A legend's, colorbar's, table's, chart's or bivariate key's ink (#2257), on and off
                // as a background is: off is the default dark grey, which isn't the same as a dark grey ink (a table
                // keeps its white cells only without one). Turned on, it starts white over a dark
                // colour and dark grey otherwise (`first_ink`), so its text never disappears.
                if e.kind.takes_ink() {
                    let ink = e.kind.ink();
                    let input_label = ui.label(tl!("Ink"));
                    ui.horizontal(|ui| {
                        let mut on = ink.is_some();
                        let hint = tl!("Its own colour for its text and lines; off, the default dark grey");
                        if ui.checkbox(&mut on, "").labelled_by(input_label.id).on_hover_text(hint).changed() {
                            let ink = on.then(|| ink_where_drawn(layout, &app.session.project.maps, &e).hex());
                            update(app, json!({"color": ink}));
                        }
                        let Some(current) = ink else { return };
                        let (resp, picked) = crate::widgets::rgba_button(ui, current);
                        if let Some(c) = picked {
                            crate::widgets::one_step_per_press(app, &resp);
                            update(app, json!({"color": c.hex()}));
                        }
                    });
                    ui.end_row();
                }
            },
        );
    });
    text_section(app, ui, layout, li, &e, &update);
    legend_layers(app, ui, layout, li, &e, &update);
    table_columns(app, ui, layout, &e, &update);
    frame_sections(app, ui, layout, li, &e, &update);
    // Its background (#2257): a box behind its content, which a map frame, drawing its own paper,
    // doesn't take.
    if e.kind.takes_background() {
        crate::textform::section(ui, "Background", |ui| {
            let mut on = e.background.is_some();
            if ui.checkbox(&mut on, tl!("Background")).on_hover_text(tl!("A box behind the element, which moves with it.")).changed() {
                // Turned on, it starts white with no outline; the options below change it.
                update(app, json!({"background": if on { json!({}) } else { Value::Null }}));
            }
            let Some(b) = e.background else { return };
            egui::Grid::new(("layout_background", id)).num_columns(2).min_col_width(crate::textform::LABEL_W).spacing(vec2(8.0, 6.0)).show(
                ui,
                |ui| {
                    for (label, key, current) in [("Fill", "fill", b.fill), ("Outline", "outline", b.outline)] {
                        ui.label(tl!(label));
                        let (resp, picked) = crate::widgets::rgba_button(ui, current);
                        if let Some(c) = picked {
                            crate::widgets::one_step_per_press(app, &resp);
                            update(app, json!({"background": {key: c.hex()}}));
                        }
                        ui.end_row();
                    }
                    for (label, key, drag_id, current, max, unit) in [
                        ("Outline width", "width", "background_width", b.width, MAX_BACKGROUND_WIDTH, Unit::SymbolPt),
                        ("Corner radius", "radius", "background_radius", b.radius, MAX_BACKGROUND_RADIUS, Unit::Other(" mm")),
                        ("Padding", "padding", "background_padding", b.padding, MAX_BACKGROUND_PADDING, Unit::Other(" mm")),
                    ] {
                        let input_label = ui.label(tl!(label));
                        let mut v = current;
                        let drag = Dragged::lend(ui, drag_key(drag_id), &mut v);
                        let r = ui
                            .add(
                                egui::DragValue::new(&mut v)
                                    .update_while_editing(false)
                                    .range(0.0..=max)
                                    .speed(0.1)
                                    .max_decimals(1)
                                    .suffix(unit.suffix()),
                            )
                            .labelled_by(input_label.id);
                        let r = unit.hint(r);
                        if drag.settled(ui, &r, &mut v) && (v - current).abs() > 1e-6 {
                            update(app, json!({"background": {key: v}}));
                        }
                        ui.end_row();
                    }
                },
            );
        });
    }
    // Its soft shadow (#3458), for every element that casts one.
    shadow_section(app, ui, li, &e, &update);
    ui.add_space(8.0);
    if let ElementKind::MapFrame { .. } = e.kind {
        ui.toggle_value(&mut app.layout.navigate, tl!("Pan and Zoom Map"))
            .on_hover_text(tl!("Drag inside map frames to pan their maps and turn the wheel to zoom them, instead of moving them."));
        ui.horizontal_wrapped(|ui| {
            for (label, to) in [("Zoom To Map View", "view"), ("Full Extent", "full"), ("Selection", "selection")] {
                if ui.button(tl!(label)).clicked() {
                    let _ = app.run("layout.frameZoom", json!({"layout": li, "element": id, "to": to}));
                }
            }
            ui.menu_button(tl!("Zoom To Layer"), |ui| zoom_to_layer(app, ui, layout, li, id));
        });
    }
}

/// The align buttons for `ids`: lined up by the box around them, or one by the page; spaced and
/// sized alike when there are enough of them.
pub(super) fn align_buttons(app: &mut RustGisApp, ui: &mut Ui, li: usize, ids: &[u32], heading: &str) {
    use rustgis_engine::map::layout::Align;
    ui.add_space(6.0);
    ui.label(egui::RichText::new(heading).strong());
    let rows: [&[(Align, &str)]; 3] = [
        &[
            (Align::Left, "Line up the left edges"),
            (Align::Center, "Line up the centres, across"),
            (Align::Right, "Line up the right edges"),
            (Align::Top, "Line up the top edges"),
            (Align::Middle, "Line up the middles, down"),
            (Align::Bottom, "Line up the bottom edges"),
        ],
        &[
            (Align::DistributeH, "The same space between each, left to right (three or more)"),
            (Align::DistributeV, "The same space between each, top to bottom (three or more)"),
        ],
        &[
            (Align::SameWidth, "As wide as the one picked first"),
            (Align::SameHeight, "As high as the one picked first"),
            (Align::SameSize, "As large as the one picked first"),
        ],
    ];
    for (i, row) in rows.iter().enumerate() {
        if i > 0 && ids.len() < 2 {
            break;
        }
        ui.horizontal_wrapped(|ui| {
            for (how, tip) in row.iter() {
                let text = tl!(how.label());
                let enough = ids.len() >= how.least();
                if ui.add_enabled(enough, egui::Button::new(text)).on_hover_text(tl!(tip)).clicked() {
                    let _ = app.run("layout.align", json!({"layout": li, "elements": ids, "to": how.code()}));
                }
            }
        });
    }
}

/// The Format pane for several elements: lining them up, spacing and sizing them alike,
/// grouping, copying and deleting them together.
fn many(app: &mut RustGisApp, ui: &mut Ui, layout: &Layout, li: usize) {
    let ids = app.layout.selection(layout);
    let heading = crate::i18n::fmt("Layout: {n} elements", &[("n", &ids.len().to_string())]);
    ui.label(egui::RichText::new(heading).font(semibold(14.0)));
    ui.label(
        egui::RichText::new(tl!("Shift- or Ctrl-click adds or takes one away; Ctrl-drag selects those inside a box."))
            .small()
            .color(ui.visuals().weak_text_color()),
    );
    ui.separator();
    let locked = ids.iter().filter_map(|id| layout.element(*id)).any(|e| e.locked);
    if locked {
        ui.label(egui::RichText::new(tl!("One of them is locked: unlock it to move them together.")).color(ui.visuals().warn_fg_color));
    }
    ui.add_enabled_ui(!locked, |ui| {
        align_buttons(app, ui, li, &ids, tl!("Align"));
        if ui.button(tl!("Align to the page")).on_hover_text(tl!("Centre them all on the page, across and down")).clicked() {
            let _ = app.run("layout.align", json!({"layout": li, "elements": ids, "to": "center", "page": true}));
            let _ = app.run("layout.align", json!({"layout": li, "elements": ids, "to": "middle", "page": true}));
        }
    });
    ui.add_space(8.0);
    let grouped = ids.iter().filter_map(|id| layout.element(*id)?.group).collect::<std::collections::HashSet<_>>();
    let all_one = grouped.len() == 1 && ids.iter().all(|id| layout.element(*id).is_some_and(|e| e.group.is_some()));
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(!all_one, egui::Button::new(tl!("Group"))).on_hover_text(tl!("Pick and move them as one (Ctrl+G)")).clicked() {
            let _ = app.run("layout.group", json!({"layout": li, "elements": ids}));
        }
        if ui
            .add_enabled(!grouped.is_empty(), egui::Button::new(tl!("Ungroup")))
            .on_hover_text(tl!("Take the group apart (Ctrl+Shift+G)"))
            .clicked()
        {
            let _ = app.run("layout.ungroup", json!({"layout": li, "elements": ids}));
            // Still selected, each now on its own.
            app.layout.select_all(layout, &ids);
        }
        if ui.button(tl!("Copy")).on_hover_text(tl!("Copy them, to paste here or in another layout (Ctrl+C, Ctrl+V)")).clicked() {
            copy_selection(app, li, &ids);
        }
        if ui.button(tl!("Duplicate")).on_hover_text(tl!("Copy them (Ctrl+D, ⌘D on a Mac)")).clicked() {
            duplicate_selection(app, li, &ids);
        }
        let can_delete = ids.iter().all(|id| layout.locked_in_removal(*id).is_none());
        if ui
            .add_enabled(can_delete, egui::Button::new(tl!("Delete Elements")))
            .on_hover_text(tl!("Delete (or Backspace)"))
            .on_disabled_hover_text(locked_delete())
            .clicked()
            && app.run("layout.removeElements", json!({"layout": li, "elements": ids})).is_ok()
        {
            app.layout.select(layout, None);
        }
    });
}

/// The right-click menu on the page: the selected elements' copy, paste, group, order and
/// delete.
pub(super) fn element_menu(app: &mut RustGisApp, ui: &mut Ui, layout: &Layout, li: usize) {
    let ids = app.layout.selection(layout);
    if ids.is_empty() {
        ui.label(egui::RichText::new(tl!("Right-click an element for what it can do; paste with Ctrl+V.")).small());
        return;
    }
    let locked = ids.iter().any(|id| layout.locked_in_removal(*id).is_some());
    if ui.button(tl!("Copy")).on_hover_text("Ctrl+C").clicked() {
        copy_selection(app, li, &ids);
        ui.close();
    }
    if ui.add_enabled(!locked, egui::Button::new(tl!("Cut"))).on_hover_text("Ctrl+X").clicked() {
        if copy_selection(app, li, &ids) && app.run("layout.removeElements", json!({"layout": li, "elements": ids})).is_ok() {
            app.layout.select(layout, None);
        }
        ui.close();
    }
    if ui.button(tl!("Duplicate")).on_hover_text("Ctrl+D").clicked() {
        duplicate_selection(app, li, &ids);
        ui.close();
    }
    ui.separator();
    let grouped = ids.iter().any(|id| layout.element(*id).is_some_and(|e| e.group.is_some()));
    if ids.len() > 1 && ui.button(tl!("Group")).on_hover_text("Ctrl+G").clicked() {
        let _ = app.run("layout.group", json!({"layout": li, "elements": ids}));
        ui.close();
    }
    if grouped && ui.button(tl!("Ungroup")).on_hover_text("Ctrl+Shift+G").clicked() {
        let _ = app.run("layout.ungroup", json!({"layout": li, "elements": ids}));
        app.layout.select_all(layout, &ids);
        ui.close();
    }
    if let [id] = ids.as_slice()
        && matches!(layout.element(*id).map(|e| &e.kind), Some(ElementKind::MapFrame { .. }))
    {
        // As double-clicking the frame does: its map follows the map view.
        if ui.button(tl!("Zoom Frame")).on_hover_text(tl!("Show the map view's extent in this frame")).clicked() {
            let _ = app.run("layout.frameZoom", json!({"layout": li, "element": id, "to": "view"}));
            ui.close();
        }
        ui.add_enabled_ui(!locked, |ui| ui.menu_button(tl!("Zoom To Layer"), |ui| zoom_to_layer(app, ui, layout, li, *id)));
        ui.separator();
    }
    // The four drawing-order steps, each greyed where the element can't take it.
    if let [id] = ids.as_slice() {
        for to in Arrange::ALL {
            let can = !locked && actions::can_arrange(layout, *id, to);
            if ui.add_enabled(can, egui::Button::new(tl!(to.label()))).on_hover_text(tl!(actions::arrange_tip(to))).clicked() {
                let _ = app.run("layout.arrange", json!({"layout": li, "element": id, "to": to.code()}));
                ui.close();
            }
        }
    }
    ui.separator();
    let delete = if ids.len() > 1 { "Delete Elements" } else { "Delete Element" };
    if ui.add_enabled(!locked, egui::Button::new(tl!(delete))).on_hover_text("Delete").on_disabled_hover_text(locked_delete()).clicked() {
        if app.run("layout.removeElements", json!({"layout": li, "elements": ids})).is_ok() {
            app.layout.select(layout, None);
        }
        ui.close();
    }
}

/// A map frame's layers to zoom it to, each once, in the map's order: those the frame draws
/// (layers left out of it are not listed). Their extents are not worked out here, as that reads
/// every feature of a large layer on each frame the menu is open: one with nothing to show says
/// so when it is clicked.
pub(super) fn zoom_to_layer(app: &mut RustGisApp, ui: &mut Ui, layout: &Layout, li: usize, id: u32) {
    let Some(ElementKind::MapFrame { map, exclude, .. }) = layout.element(id).map(|e| &e.kind) else { return };
    let mut layers: Vec<String> = Vec::new();
    if let Some(m) = app.session.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(map)) {
        for l in &m.layers {
            let left_out = exclude.iter().any(|x| x.eq_ignore_ascii_case(&l.name));
            if !left_out && !layers.iter().any(|n| n.eq_ignore_ascii_case(&l.name)) {
                layers.push(l.name.clone());
            }
        }
    }
    if layers.is_empty() {
        ui.label(egui::RichText::new(tl!("This map frame shows no layers.")).small());
        return;
    }
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for name in layers {
            if ui.button(name.as_str()).clicked() {
                let _ = app.run("layout.frameZoom", json!({"layout": li, "element": id, "to": "layer", "layer": name}));
                ui.close();
            }
        }
    });
}

/// Puts the elements on the clipboard, as text `layout.paste` takes, here or in another layout.
pub(crate) fn copy_selection(app: &mut RustGisApp, li: usize, ids: &[u32]) -> bool {
    match app.run("layout.copyElements", json!({"layout": li, "elements": ids})) {
        Ok(v) => {
            app.ui.copy_out = v["text"].as_str().map(str::to_string);
            true
        }
        Err(_) => false,
    }
}

/// Copies of the elements 5 mm off, selected.
pub(crate) fn duplicate_selection(app: &mut RustGisApp, li: usize, ids: &[u32]) {
    let Ok(v) = app.run("layout.copyElements", json!({"layout": li, "elements": ids})) else { return };
    let Some(text) = v["text"].as_str().map(str::to_string) else { return };
    if let Ok(r) = app.run("layout.paste", json!({"layout": li, "text": text, "dx": 5, "dy": 5})) {
        select_pasted(app, li, &r);
    }
}

/// Selects what a paste added.
pub(crate) fn select_pasted(app: &mut RustGisApp, li: usize, r: &Value) {
    let ids: Vec<u32> = r["elements"].as_array().into_iter().flatten().filter_map(|v| u32::try_from(v.as_u64()?).ok()).collect();
    if let Some(l) = app.session.project.layouts.get(li).cloned() {
        app.layout.select_all(&l, &ids);
    }
}

/// The dash pattern of a layout line or outline `width` points wide, picked from the Symbology
/// pane's presets (#1763), scaled by the width as that pane scales them: the pattern
/// `layout.update` takes (`[]` for solid) when one other than `dash` is picked. A pattern set by
/// command that isn't a preset shows as its lengths.
pub(super) fn dash_picked(ui: &mut Ui, salt: (&str, u32), dash: Option<Dash>, width: f64, label: egui::Id) -> Option<Vec<f32>> {
    let scale = (width as f32).max(1.0);
    let preset = |steps: Option<&[f32]>| steps.and_then(|s| Dash::new(&s.iter().map(|v| v * scale).collect::<Vec<_>>()));
    let shown = match crate::panes::DASH_PRESETS.iter().find(|(_, steps)| preset(*steps) == dash) {
        Some((name, _)) => tl!(name).to_string(),
        None => dash.map(|d| d.steps().iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")).unwrap_or_default(),
    };
    let mut picked = None;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for (name, steps) in crate::panes::DASH_PRESETS {
                let d = preset(steps);
                if ui.selectable_label(d == dash, tl!(name)).clicked() && d != dash {
                    picked = Some(d.map_or_else(Vec::new, |d| d.steps().to_vec()));
                }
            }
        })
        .response
        .labelled_by(label);
    picked
}

/// A drop-down of `items` (shown text, whether it is the one set, the value it sends) showing
/// `current`, labelled by `label`; the value of the item picked, when it isn't the one set.
pub(super) fn choice(ui: &mut Ui, salt: (&str, u32), label: egui::Id, current: &str, items: &[(String, bool, Value)]) -> Option<Value> {
    let mut picked = None;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(crate::i18n::shaped(current))
        .show_ui(ui, |ui| {
            for (text, set, value) in items {
                if ui.selectable_label(*set, crate::i18n::shaped(text)).clicked() && !*set {
                    picked = Some(value.clone());
                }
            }
        })
        .response
        .labelled_by(label);
    picked
}

/// [`first_ink`] for `e` where the page draws it: an anchored element is read at the place its
/// anchor gives it, over what is drawn there, the pictures' bytes still in the stored layout.
pub(super) fn ink_where_drawn(layout: &Layout, maps: &[rustgis_engine::map::Map], e: &Element) -> rustgis_engine::map::Rgba {
    let page = rustgis_engine::render::layout::anchored_page(layout, maps);
    first_ink(&page, page.element(e.id).unwrap_or(e))
}

/// The ink an element starts with when Ink is turned on (#2257): white over what shows under its
/// text when that is dark, else the default dark grey, so its text never disappears. What shows is
/// read at the centre of its box: the page's colour (#2855), the fills drawn there by the visible
/// elements under it (#2953), those under a map or a picture hidden by it, then its own background.
pub(super) fn first_ink(layout: &Layout, e: &Element) -> rustgis_engine::map::Rgba {
    let centre = (e.x + e.w / 2.0, e.y + e.h / 2.0);
    let page = layout.paper.unwrap_or(rustgis_engine::map::Rgba::rgb(0xFF, 0xFF, 0xFF));
    let under = layout.elements.split(|u| u.id == e.id).next().unwrap_or_default();
    // What lies under the topmost map or picture there doesn't show.
    let from = under.iter().rposition(|u| u.visible && hides(u, centre)).map_or(0, |i| i + 1);
    let shown_under = under.iter().skip(from).filter(|u| u.visible);
    let fills = shown_under.flat_map(|u| fills_at(u, centre)).chain(e.background.map(|b| b.fill));
    let shown = fills.fold(Color32::from_rgb(page.r(), page.g(), page.b()), |below, fill| {
        let a = u16::from(fill.a());
        let over = |c: u8, under: u8| u8::try_from((u16::from(c) * a + u16::from(under) * (255 - a)) / 255).unwrap_or(u8::MAX);
        Color32::from_rgb(over(fill.r(), below.r()), over(fill.g(), below.g()), over(fill.b(), below.b()))
    });
    let white = rustgis_engine::map::Rgba::rgb(0xFF, 0xFF, 0xFF);
    if crate::theme::contrast(shown, Color32::WHITE) > crate::theme::contrast(shown, crate::theme::c32(INK)) { white } else { INK }
}

/// Whether `e` is a map or a picture covering a page point (mm): what lies under it there doesn't
/// show, and it has no one colour of its own. A map covers its shape, a picture its image as drawn,
/// fitted and centred in its box (transparent pixels counted as covering), or the whole box where
/// it doesn't decode and a placeholder is drawn; a picture cut to a shape (#5200) covers that
/// shape, with its image or its placeholder, turned as the picture is. Only an uncut picture whose
/// box holds the point is decoded.
fn hides(e: &Element, (x, y): (f64, f64)) -> bool {
    // A turned picture is drawn turned about its centre, so the point is read in its unturned box.
    let (x, y) = e.unturned(x, y);
    // The point in the box's unit square, and from the box's centre in millimetres.
    let (u, v) = ((x - e.x) / e.w, (y - e.y) / e.h);
    let (dx, dy) = (x - e.x - e.w / 2.0, y - e.y - e.h / 2.0);
    let in_box = (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v);
    match &e.kind {
        ElementKind::Picture { clip, radius, .. } if *clip != PictureClip::Rectangle => clip.holds((e.x, e.y, e.w, e.h), *radius, (x, y)),
        ElementKind::Picture { image, .. } => {
            in_box
                && rustgis_engine::render::picture_drawn_size(image).is_none_or(|(iw, ih)| {
                    let s = (e.w / f64::from(iw)).min(e.h / f64::from(ih));
                    dx.abs() <= f64::from(iw) * s / 2.0 && dy.abs() <= f64::from(ih) * s / 2.0
                })
        }
        ElementKind::MapFrame { shape, .. } => match shape {
            // A shape from a layer's polygons (#3457) is placed only as the frame is drawn: its box.
            FrameShape::Rectangle | FrameShape::Layer { .. } => in_box,
            FrameShape::Circle => dx.hypot(dy) <= e.w.min(e.h) / 2.0,
            FrameShape::Ellipse => (dx / e.w).hypot(dy / e.h) <= 0.5,
            FrameShape::Polygon(points) => winds_around(points, (u, v)),
        },
        _ => false,
    }
}

/// Whether the closed ring `points` winds around the point, as a frame's shape is filled.
fn winds_around(points: &[(f64, f64)], (x, y): (f64, f64)) -> bool {
    let edges = points.iter().zip(points.iter().cycle().skip(1));
    let turns: i64 = edges
        .map(|(&(ax, ay), &(bx, by))| {
            let left = (bx - ax) * (y - ay) - (x - ax) * (by - ay);
            if ay <= y && by > y && left > 0.0 {
                1
            } else if ay > y && by <= y && left < 0.0 {
                -1
            } else {
                0
            }
        })
        .sum();
    turns != 0
}

/// The fills `e` draws at a page point (mm), the lower first: its background's, rounded corners
/// counted as square (a cut picture's along its shape, #5200), then a rectangle's or an ellipse's
/// own. Maps, pictures, text and lines have no one fill to read.
fn fills_at(e: &Element, (x, y): (f64, f64)) -> impl Iterator<Item = rustgis_engine::map::Rgba> {
    let (x, y) = e.unturned(x, y);
    let inside = |(bx, by, bw, bh): (f64, f64, f64, f64)| x >= bx && x <= bx + bw && y >= by && y <= by + bh;
    let holds = |b: &rustgis_engine::map::layout::Background| match e.kind.picture_clip() {
        Some((clip, radius)) if clip != PictureClip::Rectangle => {
            // As the page draws it: the clip's corners grown by the padding, or the background's own.
            let corner = if radius > 0.0 { radius + b.padding } else { 0.0 };
            clip.holds(e.background_box(), b.radius.max(corner), (x, y))
        }
        _ => inside(e.background_box()),
    };
    let background = e.background.filter(holds).map(|b| b.fill);
    // The point from the box's centre, in half widths and half heights: within 1 of it, the ellipse.
    let from_centre = (((x - e.x) / e.w) * 2.0 - 1.0).hypot(((y - e.y) / e.h) * 2.0 - 1.0);
    let shape = match e.kind {
        ElementKind::Rectangle { fill, .. } if inside((e.x, e.y, e.w, e.h)) => Some(fill),
        ElementKind::Ellipse { fill, .. } if from_centre <= 1.0 => Some(fill),
        _ => None,
    };
    background.into_iter().chain(shape)
}

/// A row of a layout element's text size in points, within [`LAYOUT_TEXT_SIZE`], labelled `label`
/// (#2581): the size it settles on when it differs from `current`.
pub(super) fn text_size_row(ui: &mut egui::Ui, label: impl Into<egui::WidgetText>, key: egui::Id, current: f64) -> Option<f64> {
    points_row(ui, label, key, current, LAYOUT_TEXT_SIZE, Unit::TextPt, None)
}

/// A row of a length in points, `unit`'s, within `range`, labelled `label` and with `hover` over
/// its box: the value it settles on when it differs from `current`.
pub(super) fn points_row(
    ui: &mut egui::Ui,
    label: impl Into<egui::WidgetText>,
    key: egui::Id,
    current: f64,
    range: std::ops::RangeInclusive<f64>,
    unit: Unit,
    hover: Option<&str>,
) -> Option<f64> {
    let input_label = ui.label(label);
    let mut pt = current;
    let drag = Dragged::lend(ui, key, &mut pt);
    let r = unit
        .add_with(ui, egui::DragValue::new(&mut pt).update_while_editing(false).range(range).speed(0.1).max_decimals(1), hover)
        .labelled_by(input_label.id);
    let settled = drag.settled(ui, &r, &mut pt) && (pt - current).abs() > 1e-6;
    ui.end_row();
    settled.then_some(pt)
}
