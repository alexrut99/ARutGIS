//! ARutGIS's layout options: a legend's look, a north arrow's and a scale bar's type, a map
//! frame's left-out layers and its own labels, and wrapping a text.

use super::*;

/// The most characters a text element holds.
pub(in crate::cmd::layout) const MAX_TEXT_CHARS: usize = 5000;

/// Whether `p` asks for a text element's text to be wrapped (`wrapText`): not when not given; one
/// given but not true or false is an error.
pub(in crate::cmd::layout) fn wrap_text_given(p: &Value) -> Result<bool, String> {
    match p.get("wrapText") {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(v)) => Ok(*v),
        Some(_) => Err("wrapText must be true or false".into()),
    }
}

/// A map frame's `frameLabels` from `p`, over those it has (`now`): `{"<layer>": true|false|null}`,
/// each entry the layer's labels drawn, left out, or as the map `map_name` draws them (`null`),
/// `{}` every layer's as the map's; `None` when not given. A layer the map hasn't, or a raster,
/// is refused, and the names are kept as the map spells them.
pub(in crate::cmd::layout) fn frame_labels_param(
    input: &impl crate::cmd::InputSource,
    map_name: &str,
    now: &BTreeMap<String, bool>,
    p: &Value,
) -> Result<Option<BTreeMap<String, bool>>, String> {
    const WHAT: &str = r#"frameLabels is {"<layer>": true|false|null}: its labels drawn, left out, or as the map draws them"#;
    let Some(v) = p.get("frameLabels").filter(|v| !v.is_null()) else { return Ok(None) };
    let given = v.as_object().ok_or(WHAT)?;
    let context = input.input_context();
    let map = context.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(map_name)).ok_or_else(|| format!("no map '{map_name}'"))?;
    let mut next = if given.is_empty() { BTreeMap::new() } else { now.clone() };
    for (n, on) in given {
        let layer = map.layer_by_name(n.trim()).ok_or_else(|| format!("no layer '{n}' in map '{map_name}'"))?;
        if layer.is_raster() {
            return Err(format!("'{}' is a raster, which has no labels", layer.name));
        }
        let on = match on {
            Value::Null => None,
            Value::Bool(b) => Some(*b),
            _ => return Err(WHAT.into()),
        };
        next.retain(|k, _| !k.eq_ignore_ascii_case(&layer.name));
        if let Some(on) = on {
            next.insert(layer.name.clone(), on);
        }
    }
    if next.len() > rustgis_map::layout::MAX_FRAME_LABELS {
        return Err(format!("a map frame chooses the labels of at most {} layers", rustgis_map::layout::MAX_FRAME_LABELS));
    }
    Ok(Some(next))
}

/// The keys of a north arrow's letter's or a scale bar's numbers' type.
pub(in crate::cmd::layout) const LABEL_KEYS: &[&str] = &["textSize", "textColor", "bold", "italic", "font", "fallback"];

/// The keys that set how a legend looks.
pub(in crate::cmd::layout) const LEGEND_KEYS: &[&str] = &[
    "titleType",
    "layerType",
    "labelType",
    "patchWidth",
    "patchHeight",
    "linePatch",
    "areaPatch",
    "rowSpacing",
    "layerNames",
    "layerTypes",
    "classTypes",
];

pub(in crate::cmd::layout) const ONLY_LEGEND_LOOK: &str = "only legends take titleType, layerType, labelType, patchWidth, patchHeight, linePatch, areaPatch, rowSpacing, layerNames, layerTypes or classTypes";

/// `look` with the options in `p`; `None` when it has none. The texts by layer and class are
/// merged with those set, `""` showing a layer's or class's own again. A bad value is an error.
pub(in crate::cmd::layout) fn legend_look(
    p: &Value,
    look: &LegendLook,
    one_symbol: &dyn Fn(&str) -> bool,
) -> Result<Option<LegendLook>, String> {
    if !LEGEND_KEYS.iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null())) {
        return Ok(None);
    }
    let mut lk = look.clone();
    for (key, t) in [("titleType", &mut lk.title), ("layerType", &mut lk.layer), ("labelType", &mut lk.label)] {
        if let Some(v) = p.get(key).filter(|v| !v.is_null()) {
            *t = legend_type(v, key, t)?;
        }
    }
    let points = |key: &str, most: f64| -> Result<Option<f64>, String> {
        match given_num(p, key, "a number of points")? {
            Some(v) if v < 0.0 => Err(format!("{key} is 0 (the default) or a number of points")),
            v => Ok(v.map(|v| v.min(most))),
        }
    };
    if let Some(v) = points("patchWidth", rustgis_map::layout::MAX_PATCH)? {
        lk.patch_width = v;
    }
    if let Some(v) = points("patchHeight", rustgis_map::layout::MAX_PATCH)? {
        lk.patch_height = v;
    }
    if let Some(v) = points("rowSpacing", rustgis_map::layout::MAX_LEGEND_SPACING)? {
        lk.spacing = v;
    }
    if let Some(v) = ps(p, "linePatch") {
        lk.line_patch = LinePatch::from_name(v).ok_or_else(|| format!("unknown line patch '{v}' ({})", LinePatch::codes()))?;
    } else if p.get("linePatch").is_some_and(|v| !v.is_null()) {
        return Err(format!("linePatch is {}", LinePatch::codes()));
    }
    if let Some(v) = ps(p, "areaPatch") {
        lk.area_patch = AreaPatch::from_name(v).ok_or_else(|| format!("unknown area patch '{v}' ({})", AreaPatch::codes()))?;
    } else if p.get("areaPatch").is_some_and(|v| !v.is_null()) {
        return Err(format!("areaPatch is {}", AreaPatch::codes()));
    }
    let text = |v: &Value, what: &str| match v {
        Value::Null => Ok(String::new()),
        Value::String(t) => Ok(t.clone()),
        _ => Err(format!("{what} is a text (\"\" for its own)")),
    };
    match p.get("layerNames").filter(|v| !v.is_null()) {
        Some(Value::Object(m)) => {
            for (layer, v) in m {
                lk.set_name(layer, &text(v, "a layer's name in layerNames")?);
            }
        }
        Some(_) => return Err("layerNames is an object: {layer name: the text shown}".into()),
        None => {}
    }
    // A class's text is RustGIS's classLabels (#3187); one set in ARutGIS 0.8 is still drawn.
    // A layer's or a class's own type: what it is shown in now, with the options given (a layer
    // drawn in one symbol is named in the labels' type, the others in the layers' names').
    match p.get("layerTypes").filter(|v| !v.is_null()) {
        Some(Value::Object(m)) => {
            for (layer, v) in m {
                let t = match v {
                    Value::Null => None,
                    v => {
                        let base = if one_symbol(layer) { &lk.label } else { &lk.layer };
                        Some(legend_type(v, "a type in layerTypes", lk.name_type(layer).unwrap_or(base))?)
                    }
                };
                lk.set_name_type(layer, t);
            }
        }
        Some(_) => {
            return Err("layerTypes is an object: {layer name: {size, color, bold, italic, font, fallback} (null the legend's)}".into());
        }
        None => {}
    }
    match p.get("classTypes").filter(|v| !v.is_null()) {
        Some(Value::Object(m)) => {
            for (layer, classes) in m {
                let Value::Object(classes) = classes else {
                    return Err("classTypes is an object: {layer name: {class label: {size, color, …} (null the legend's)}}".into());
                };
                for (class, v) in classes {
                    let t = match v {
                        Value::Null => None,
                        v => Some(legend_type(v, "a type in classTypes", lk.label_type(layer, class).unwrap_or(&lk.label))?),
                    };
                    lk.set_label_type(layer, class, t);
                }
            }
        }
        Some(_) => return Err("classTypes is an object: {layer name: {class label: {size, color, …} (null the legend's)}}".into()),
        None => {}
    }
    Ok(Some(lk))
}

/// Whether a layer of the map `frame` shows is drawn in one symbol, so a legend names it beside
/// its patch, in the labels' type, rather than over its classes.
pub(in crate::cmd::layout) fn one_symbol_layers(s: &Session, l: &Layout, frame: u32) -> Vec<String> {
    let Some(ElementKind::MapFrame { map, .. }) = l.element(frame).map(|e| &e.kind) else { return Vec::new() };
    let Some(m) = s.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(map)) else { return Vec::new() };
    m.layers.iter().filter(|l| l.renderer.legend().is_empty()).map(|l| l.name.clone()).collect()
}

/// `t` with the type in the object `v` (the option `key`): its size (points, 0 the default),
/// colour (`""` the legend's dark grey), boldness, slant, font and fallback.
pub(in crate::cmd::layout) fn legend_type(v: &Value, key: &str, t: &LabelText) -> Result<LabelText, String> {
    if !v.is_object() {
        return Err(format!("{key} is an object: {{size, color, bold, italic, font, fallback}}"));
    }
    let mut t = t.clone();
    if let Some(n) = v.get("size").filter(|n| !n.is_null()) {
        let n = n
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .ok_or_else(|| format!("{key}'s size is 0 (the default) or a number of points"))?;
        t.size = n.min(MAX_LABEL_SIZE);
    }
    match v.get("color").filter(|c| !c.is_null()) {
        Some(Value::String(c)) if c.trim().is_empty() => t.color = None,
        Some(Value::String(c)) => t.color = Some(Rgba::from_hex(c).ok_or_else(|| format!("{key}'s color must be #RRGGBB or #RRGGBBAA"))?),
        Some(_) => return Err(format!("{key}'s color must be #RRGGBB or #RRGGBBAA")),
        None => {}
    }
    for (k, b) in [("bold", &mut t.bold), ("italic", &mut t.italic)] {
        if let Some(x) = v.get(k).filter(|x| !x.is_null()) {
            *b = x.as_bool().ok_or_else(|| format!("{key}'s {k} is true or false"))?;
        }
    }
    (t.font, t.font_name) = text_font(v, (t.font, t.font_name.clone()))?;
    Ok(t)
}

/// A north arrow's letter or a scale bar's unit typed in `v`, kept as a label is (control
/// characters out, [`MAX_SURROUND_TEXT`] characters at most).
pub(in crate::cmd::layout) fn surround_text(v: &Value, key: &str) -> Result<String, String> {
    let t = v.as_str().ok_or_else(|| format!("{key} is text"))?;
    Ok(t.chars().filter(|c| !c.is_control()).take(MAX_SURROUND_TEXT).collect::<String>().trim().to_string())
}

/// `text` with the type options in `p`: `textSize` (points, 0 sizes it to the element, null as
/// 0, as RustGIS's `textSize` gives its default back), `textColor` (`""` follows the element's
/// colour), `bold`, `italic`, `font` and `fallback`.
pub(in crate::cmd::layout) fn label_text(p: &Value, text: &LabelText) -> Result<LabelText, String> {
    let mut t = text.clone();
    if p.get("textSize").is_some_and(Value::is_null) {
        t.size = 0.0;
    }
    if let Some(v) = given_num(p, "textSize", "a number of points (0 sizes it to the element)")? {
        if v < 0.0 {
            return Err("textSize is 0 (sized to the element) or a number of points".into());
        }
        t.size = v.min(MAX_LABEL_SIZE);
    }
    match p.get("textColor").filter(|v| !v.is_null()) {
        Some(Value::String(c)) if c.trim().is_empty() => t.color = None,
        Some(Value::String(c)) => {
            t.color = Some(Rgba::from_hex(c).ok_or("textColor must be #RRGGBB or #RRGGBBAA (\"\" for the element's own)")?)
        }
        Some(_) => return Err("textColor must be #RRGGBB or #RRGGBBAA".into()),
        None => {}
    }
    if let Some(v) = p.get("bold").filter(|v| !v.is_null()) {
        t.bold = v.as_bool().ok_or("bold is true or false")?;
    }
    if let Some(v) = p.get("italic").filter(|v| !v.is_null()) {
        t.italic = v.as_bool().ok_or("italic is true or false")?;
    }
    (t.font, t.font_name) = text_font(p, (t.font, t.font_name.clone()))?;
    Ok(t)
}

/// The `exclude` of `p` for a legend or a map frame (`who`, with the most layers it leaves out):
/// the names of layers in the map `map_name`, as the map spells them; `None` when not given. Not
/// a list of names, or a name the map hasn't, is an error.
pub(in crate::cmd::layout) fn left_out(
    input: &impl crate::cmd::InputSource,
    map_name: &str,
    p: &Value,
    (who, most): (&str, usize),
) -> Result<Option<Vec<String>>, String> {
    let context = input.input_context();
    let s = &context;
    let Some(v) = p.get("exclude").filter(|v| !v.is_null()) else { return Ok(None) };
    let names = v.as_array().ok_or("exclude is a list of layer names")?;
    if names.len() > most {
        return Err(format!("{who} leaves out at most {most} layers"));
    }
    let map = s.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(map_name)).ok_or_else(|| format!("no map '{map_name}'"))?;
    let mut out: Vec<String> = Vec::new();
    for n in names {
        let n = n.as_str().ok_or("exclude is a list of layer names")?;
        // A layer of the map's, or a web layer's (a WMS or WMTS layer's legend is its service's
        // picture).
        let name = map
            .layer_by_name(n.trim())
            .map(|l| &l.name)
            .or_else(|| map.tiles.iter().find(|t| t.name.eq_ignore_ascii_case(n.trim())).map(|t| &t.name))
            .ok_or_else(|| format!("no layer '{n}' in map '{map_name}'"))?;
        if !out.iter().any(|o| o.eq_ignore_ascii_case(name)) {
            out.push(name.clone());
        }
    }
    Ok(Some(out))
}
