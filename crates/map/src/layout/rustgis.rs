//! Layouts RustGIS saved with what ARutGIS keeps in a form of its own: an element's turn, the type
//! of a north arrow's letter, a scale bar's or a legend's texts, a scale bar's details, a legend's
//! patches and a grid's labels. RustGIS names each in what its file requires; while such a file is
//! read ([`reading`]), every element's are put in ARutGIS's form as it is read, one at a time.

use super::*;
use serde_json::{Map as Object, Value, json};
use std::cell::RefCell;

/// The capabilities RustGIS (0.13) requires for what [`reading`] converts, by its names. ARutGIS
/// never writes them.
pub const RUSTGIS_LAYOUT_CAPABILITIES: [&str; 12] = [
    TURN,
    "layout-grid-halo",
    "layout-grid-labels-outside",
    "layout-legend-font",
    "layout-legend-level-size",
    "layout-legend-level-style",
    "layout-legend-patch-shape",
    "layout-legend-patch-size",
    "layout-north-arrow-font",
    DETAILS,
    "layout-scale-bar-division-value",
    "layout-scale-bar-font",
];

const TURN: &str = "layout-element-rotation";
const DETAILS: &str = "layout-scale-bar-details";

/// The unread keys of elements kept by name; the rest are counted alone.
const MAX_UNREAD_NAMED: usize = 50;

/// What a file's elements were converted from ([`reading`]).
#[derive(Debug, Default)]
pub struct Converted {
    requires: Vec<&'static str>,
    met: std::collections::BTreeSet<&'static str>,
    /// Elements converted.
    pub elements: usize,
    /// Elements whose look isn't quite what RustGIS draws.
    pub approximated: usize,
    /// Keys of its elements this version doesn't read: the first few, and how many.
    pub unread: Vec<String>,
    pub unread_count: usize,
}

impl Converted {
    /// Whether nothing was asked to be converted.
    pub fn is_empty(&self) -> bool {
        self.requires.is_empty()
    }

    /// The capabilities the file requires that none of its elements has: what needs them (a saved
    /// command, say) wasn't converted.
    pub fn unmet(&self) -> Vec<&'static str> {
        self.requires.iter().copied().filter(|c| !self.met.contains(c)).collect()
    }
}

thread_local! {
    static READING: RefCell<Option<Converted>> = const { RefCell::new(None) };
}

/// Runs `read`, converting every layout element it reads on this thread from RustGIS's form, for a
/// file that `requires` these of [`RUSTGIS_LAYOUT_CAPABILITIES`]. For a file that requires none,
/// `read` reads as it always does.
pub fn reading<T>(requires: Vec<&'static str>, read: impl FnOnce() -> T) -> (T, Converted) {
    if requires.is_empty() {
        return (read(), Converted::default());
    }
    /// Stops the conversion however `read` ends.
    struct Stop;
    impl Drop for Stop {
        fn drop(&mut self) {
            READING.with(|r| r.try_borrow_mut().map(|mut r| *r = None).ok());
        }
    }
    READING.set(Some(Converted { requires, ..Converted::default() }));
    let stop = Stop;
    let out = read();
    let converted = READING.take().unwrap_or_default();
    drop(stop);
    (out, converted)
}

/// Whether elements read now are RustGIS's.
pub(super) fn active() -> bool {
    READING.with_borrow(Option::is_some)
}

/// The element `v` of a RustGIS file, in ARutGIS's form.
pub(super) fn element(mut v: Value) -> Value {
    let requires = READING.with_borrow(|r| r.as_ref().map(|r| r.requires.clone()).unwrap_or_default());
    let mut c = Change { requires, ..Change::default() };
    c.element(&mut v);
    READING.with_borrow_mut(|r| {
        if let Some(r) = r {
            r.elements += usize::from(!c.met.is_empty());
            r.approximated += usize::from(c.approximated);
            r.met.extend(c.met);
        }
    });
    v
}

/// Counts the key at `path` of an element, which isn't read.
pub(super) fn unread(path: &str) {
    READING.with_borrow_mut(|r| {
        if let Some(r) = r {
            r.unread_count += 1;
            if r.unread.len() < MAX_UNREAD_NAMED {
                r.unread.push(path.to_string());
            }
        }
    });
}

/// One element's conversion.
#[derive(Default)]
struct Change {
    requires: Vec<&'static str>,
    met: Vec<&'static str>,
    approximated: bool,
}

impl Change {
    fn element(&mut self, v: &mut Value) {
        let Some(e) = v.as_object_mut() else { return };
        let Some(Value::Object(kind)) = e.get_mut("kind") else { return };
        let Some((name, Value::Object(k))) = kind.iter_mut().next() else { return };
        let turns = name != "Line" && name != "MapFrame";
        match name.as_str() {
            "NorthArrow" => {
                if let Some(face) = self.face(k, "layout-north-arrow-font") {
                    k.insert("text".into(), typed(json!({"bold": true}), &face));
                }
            }
            "ScaleBar" => self.scale_bar(k),
            "Legend" => self.legend(k),
            "MapFrame" => {
                if let Some(Value::Object(grid)) = k.get_mut("grid") {
                    self.grid(grid);
                }
            }
            _ => {}
        }
        // Clockwise there, anticlockwise here; a text's own turn is the same in both.
        if let Some(degrees) = e.get("rotation").and_then(Value::as_f64).filter(|d| *d != 0.0)
            && self.requires.contains(&TURN)
        {
            self.met.push(TURN);
            if turns {
                e.insert("rotation".into(), json!(-degrees));
            } else {
                e.remove("rotation");
                self.approximated = true;
            }
        }
    }

    /// Takes the family `k` sets its texts in, `font` and `font_name`.
    fn face(&mut self, k: &mut Object<String, Value>, capability: &'static str) -> Option<Object<String, Value>> {
        let face: Object<String, Value> =
            ["font", "font_name"].into_iter().filter_map(|key| k.remove(key).filter(|v| !v.is_null()).map(|v| (key.into(), v))).collect();
        (!face.is_empty()).then(|| {
            self.met.push(capability);
            face
        })
    }

    fn scale_bar(&mut self, k: &mut Object<String, Value>) {
        if let Some(face) = self.face(k, "layout-scale-bar-font") {
            k.insert("text".into(), typed(json!({"bold": false}), &face));
        }
        if let Some(length) = k.remove("division_value").filter(|v| !v.is_null()) {
            self.met.push("layout-scale-bar-division-value");
            k.insert("division".into(), length);
        }
        if !self.requires.contains(&DETAILS) {
            return;
        }
        let mut given = ["subdivisions", "divisions_before_zero", "decimals"].iter().any(|key| k.contains_key(*key));
        if let Some(place) = k.remove("label_position") {
            given = true;
            if place == "below" {
                k.insert("numbers".into(), json!("Below"));
            }
        }
        // Text printed for the unit: none at all when empty.
        if let Some(label) = k.remove("unit_label").filter(|v| !v.is_null()) {
            given = true;
            match label.as_str().map(str::trim) {
                Some("") => {
                    k.insert("unit_label".into(), json!("None"));
                }
                Some(text) => {
                    k.insert("unit_label".into(), json!("Custom"));
                    k.insert("unit_text".into(), json!(text));
                }
                None => self.approximated = true,
            }
        }
        if let Some(place) = k.remove("unit_label_position") {
            given = true;
            let place = match place.as_str() {
                Some("afterBar") => "AfterBar",
                Some("above") => "Above",
                Some("below") => "Below",
                _ => "AfterLabel",
            };
            k.insert("unit_place".into(), json!(place));
        }
        // Kept as it is; one this version doesn't know would refuse the whole layout.
        if let Some(fit) = k.get("fit") {
            given = true;
            if !fit.as_str().is_some_and(|f| super::ScaleBarFit::ALL.iter().any(|known| known.code() == f)) {
                k.remove("fit");
                self.approximated = true;
            }
        }
        if given {
            self.met.push(DETAILS);
        }
    }

    fn legend(&mut self, k: &mut Object<String, Value>) {
        // How much larger than usual its text is: the sizes here are points, there of the usual.
        let usual = LEGEND_TEXT_PT;
        let scale = k.get("text_size").and_then(Value::as_f64).filter(|s| s.is_finite()).unwrap_or(usual) / usual;
        let mut look = Object::new();
        let face = self.face(k, "layout-legend-font");
        let styles = match k.remove("styles") {
            Some(Value::Object(styles)) => styles,
            _ => Object::new(),
        };
        let mut sized = false;
        for (level, bold, points) in [("title", true, 12.0), ("layer", true, 9.0), ("label", false, 8.5)] {
            let style = styles.get(level).and_then(Value::as_object).filter(|s| !s.is_empty());
            if face.is_none() && style.is_none() {
                continue;
            }
            let given = |key: &str| style.and_then(|s| s.get(key)).filter(|v| !v.is_null());
            let mut text = json!({"bold": given("bold").and_then(Value::as_bool).unwrap_or(bold)});
            if let Some(color) = given("color") {
                text["color"] = color.clone();
            }
            if let Some(times) = given("size").and_then(Value::as_f64) {
                text["size"] = json!(points * scale * times);
                self.met.push("layout-legend-level-size");
                sized = true;
            }
            if style.is_some() {
                self.met.push("layout-legend-level-style");
                // A layer drawn in one symbol has its name in the labels' type here.
                self.approximated |= level != "title";
            }
            look.insert(level.into(), typed(text, face.as_ref().unwrap_or(&Object::new())));
        }
        for (from, usual) in [("patch_width", 16.0), ("patch_height", 9.0)] {
            if let Some(points) = k.remove(from).and_then(|v| v.as_f64()).filter(|p| *p != usual) {
                self.met.push("layout-legend-patch-size");
                let points = points * scale;
                self.approximated |= points > MAX_PATCH;
                look.insert(from.into(), json!(points.min(MAX_PATCH)));
                sized = true;
            }
        }
        if let Some(shape) = k.remove("patch_shape") {
            self.met.push("layout-legend-patch-shape");
            match shape.as_str() {
                Some("rounded") => drop(look.insert("area_patch".into(), json!("Rounded"))),
                Some("circle") => drop(look.insert("area_patch".into(), json!("Circle"))),
                _ => {}
            }
        }
        // Sizes in points stay as they are while a fit shrinks the rest.
        self.approximated |= sized && k.get("fit").is_some_and(|f| f != "manual");
        if !look.is_empty() {
            k.insert("look".into(), Value::Object(look));
        }
    }

    fn grid(&mut self, grid: &mut Object<String, Value>) {
        if let Some(place) = grid.remove("label_position") {
            self.met.push("layout-grid-labels-outside");
            if place == "outside" {
                grid.insert("outside".into(), json!(true));
            }
        }
        // Its colour unless set is white, behind the grid's dark labels; a clear one is none.
        if let Some(Value::Object(halo)) = grid.get("halo").cloned() {
            self.met.push("layout-grid-halo");
            let on = halo.get("on").and_then(Value::as_bool).unwrap_or(true);
            let color = halo.get("color").filter(|c| !c.is_null()).cloned().unwrap_or(json!([255, 255, 255, 255]));
            grid.insert("halo".into(), if on { color } else { json!([0, 0, 0, 0]) });
            if let Some(width) = halo.get("width").filter(|w| on && w.is_number()) {
                grid.insert("halo_width".into(), width.clone());
            }
        }
    }
}

/// The type `text` in the family of `face`.
fn typed(mut text: Value, face: &Object<String, Value>) -> Value {
    if let Some(text) = text.as_object_mut() {
        text.extend(face.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    text
}
