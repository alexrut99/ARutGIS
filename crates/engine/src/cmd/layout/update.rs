//! `layout.update`: an element's properties.

use super::*;

/// A scale bar's keys beyond its details ([`SCALE_BAR_KEYS`]).
pub(in crate::cmd::layout) const SCALE_BAR_LOOK_KEYS: [&str; 13] =
    ["style", "units", "divisions", "color", "fill", "altColor", "textSize", "textColor", "bold", "italic", "font", "fallback", "decimals"];

/// Keys read by [`changed_indicators`] (`layout.update`'s `"extentIndicator"` object).
const UPDATE_INDICATOR_KEYS: &[&str] = &["of", "color", "width", "fill", "remove"];

/// A legend's keys that change which layers and classes it shows, and so what its headings
/// (#5196) can find: its headings themselves, what it leaves out or hides, its `Other` and
/// missing-value rows, whether it lists every class, and whether nested sizes make one row. Its
/// order, labels and look change none of that.
const LEGEND_LISTS_KEYS: &[&str] = &["headings", "exclude", "hiddenClasses", "allClasses", "hideOther", "showNoData", "sizes"];

/// A map frame's extent indicators with the one the object `v` names restyled, or removed with
/// `"remove": true`. `of` is the frame it outlines; left out, the frame's only one (#3394).
fn changed_indicators(kind: &ElementKind, v: &Value) -> Result<Vec<ExtentIndicator>, String> {
    let mut list = kind.extent_indicators();
    if list.is_empty() {
        return Err("this frame has no extent indicator: add one with layout.addElement (kind extentIndicator)".into());
    }
    let remove = match v.get("remove") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err("remove is true or false".into()),
    };
    let at = match v.get("of").filter(|of| !of.is_null()) {
        Some(of) => {
            let of = of.as_u64().ok_or("of is the id of a frame this one outlines")?;
            list.iter().position(|i| u64::from(i.of) == of).ok_or_else(|| format!("this frame doesn't outline {of}"))?
        }
        None if list.len() == 1 => 0,
        None => return Err(format!("this frame outlines {} frames: say which with of", list.len())),
    };
    if let Some(i) = list.get_mut(at) {
        // Read before a removal too: a bad colour or width is refused either way.
        (i.color, i.width) = indicator_style(v, (i.color, i.width))?;
        i.fill = indicator_fill(v, i.fill)?;
    }
    if remove {
        list.remove(at);
    }
    Ok(list)
}

/// What a north arrow that is given an `image` is told: its drawing is an SVG.
const NORTH_NO_IMAGE: &str = "a north arrow takes an svg or a path, not an image";

/// Why an arrow's SVG of more than [`rustgis_render::NORTH_SVG_BYTES`] is refused.
fn too_long() -> String {
    format!("the north arrow's SVG is over {} KiB", rustgis_render::NORTH_SVG_BYTES >> 10)
}

/// What a north arrow that has an SVG after `p` is told of the keys `p` gives that it takes and
/// doesn't draw (#4308), said as `title`: `style`, `font`, `fallback` and the halo keys, since the
/// SVG draws the whole arrow, the `N` too; and `fill` or `outline`, which reach the SVG only
/// through its `param(fill)` and `param(outline)`, when it has none for them.
pub(in crate::cmd::layout) fn say_svg_arrow_keys_ignored(s: &mut Session, li: usize, id: u32, p: &Value, title: &str) {
    let Some(ElementKind::NorthArrow { svg: Some(text), fill, outline, .. }) =
        s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind)
    else {
        return;
    };
    // Nothing to report unless a key the SVG doesn't draw is given: most updates give none and cost nothing here.
    if !["style", "label", "fill", "outline"].into_iter().chain(LABEL_KEYS.iter().copied()).any(|k| gives(p, k)) {
        return;
    }
    // An SVG that can't be drawn leaves the built-in arrow, which applies every one of these keys:
    // the view and every export say what happened to the SVG.
    if rustgis_render::north_svg(text, *fill, *outline).is_err() {
        return;
    }
    // Only read when a colour is given: the SVG may be 256 KiB.
    let takes = if gives(p, "fill") || gives(p, "outline") {
        rustgis_render::north_svg_takes_colours(text)
    } else {
        rustgis_render::NorthSvgParams::ALL
    };
    // Each colour given: neither its colour nor its opacity reaches the SVG, only its opacity does,
    // or only its colour does and the colour given isn't opaque.
    let mut bare: Vec<&str> = Vec::new();
    let mut partly: Vec<String> = Vec::new();
    for (key, colour, alpha, a) in
        [("fill", takes.fill, takes.fill_opacity, fill.a()), ("outline", takes.outline, takes.outline_opacity, outline.a())]
    {
        if !gives(p, key) {
            continue;
        }
        match (colour, alpha) {
            (false, false) => bare.push(key),
            (false, true) => partly.push(format!("{key}'s colour isn't applied, only its opacity: the SVG has no param({key}) to set")),
            (true, false) if a < 255 => partly.push(format!("{key}'s opacity isn't applied: the SVG has no param({key}-opacity) to set")),
            _ => {}
        }
    }
    // (ARutGIS's arrow: its style, and the letter over it with that letter's type.)
    let given: Vec<&str> = ["style", "label"].into_iter().chain(LABEL_KEYS.iter().copied()).filter(|k| gives(p, k)).collect();
    let verb = |n: usize| if n == 1 { "isn't" } else { "aren't" };
    if !given.is_empty() {
        s.notify(format!("{title}: {} {} drawn: the SVG draws the arrow, its letter too", given.join(", "), verb(given.len())), false);
    }
    if !bare.is_empty() {
        let mut missing: Vec<String> = bare.iter().flat_map(|k| [format!("param({k})"), format!("param({k}-opacity)")]).collect();
        let last = missing.pop().unwrap_or_default();
        let missing = if missing.is_empty() { last } else { format!("{} or {last}", missing.join(", ")) };
        s.notify(format!("{title}: {} {} applied: the SVG has no {missing} to set", bare.join(", "), verb(bare.len())), false);
    }
    if !partly.is_empty() {
        s.notify(format!("{title}: {}", partly.join("; ")), false);
    }
}

/// A north arrow's SVG after `p` (#4308): `svg` (its text) or `path` (a file), checked to draw in
/// `fill` and `outline` as a marker's image is, before anything changes; `null` or blank removes it;
/// `now` when `p` gives neither (checked again then, as a new colour may change what it costs, unless
/// it already couldn't be drawn in the colours `was`: it stays, said by the view and every export).
/// A file is read on the command's thread, at most the [`rustgis_render::NORTH_SVG_BYTES`] an
/// arrow's SVG may be, as [`picture_given`] reads a picture.
fn north_svg_given(
    p: &Value,
    now: Option<&std::sync::Arc<str>>,
    was: (Rgba, Rgba),
    fill: Rgba,
    outline: Rgba,
) -> Result<Option<std::sync::Arc<str>>, String> {
    // Null or blank gives none: beside a `path` it gives the path, alone it takes the SVG away.
    let svg = p.get("svg").filter(|v| !v.is_null() && v.as_str().is_none_or(|t| !t.trim().is_empty()));
    let path = north_path_param(p)?;
    let text = match (svg, path) {
        (Some(_), Some(_)) => return Err("give a north arrow an svg or a path, not both".into()),
        // Refused before it is copied, as the file is before it is read.
        (Some(Value::String(t)), None) if t.len() > rustgis_render::NORTH_SVG_BYTES => return Err(too_long()),
        (Some(Value::String(t)), None) => t.as_str().into(),
        (Some(_), None) => return Err("svg is the text of an SVG image".into()),
        (None, Some(path)) => {
            let max = rustgis_render::NORTH_SVG_BYTES;
            let bytes = crate::cmd::graphics::read_picture_file(path, max).map_err(|e| match e {
                crate::cmd::graphics::PictureFileError::TooLarge(_) => too_long(),
                e => e.message(picture_named(path)),
            })?;
            let text = String::from_utf8(bytes).map_err(|_| "the north arrow's SVG file isn't UTF-8 text".to_string())?;
            // A blank file is no SVG: it would take the arrow's away, which only `svg: null` says.
            if text.trim().is_empty() {
                return Err("the north arrow's SVG file is empty".into());
            }
            text.into()
        }
        // `svg: null` alone takes it away.
        (None, None) if p.get("svg").is_some() => return Ok(None),
        (None, None) => match now {
            // Only a new colour can change what the SVG costs: other edits keep the one there is.
            Some(t) if p.get("fill").is_none() && p.get("outline").is_none() => return Ok(Some(t.clone())),
            // A saved text that already can't be drawn stays as it is: the view and every export say
            // so and draw the built-in arrow, and a colour edit isn't refused for it.
            Some(t) if rustgis_render::north_svg(t, was.0, was.1).is_err() => return Ok(Some(t.clone())),
            // The same text, so what the element holds stays where its drawn answers are kept.
            Some(t) => t.clone(),
            None => return Ok(None),
        },
    };
    if text.trim().is_empty() {
        return Ok(None);
    }
    // Drawn once here, from the text the element will hold, so its first frame finds it kept.
    rustgis_render::north_svg(&text, fill, outline).map_err(|why| match why {
        rustgis_render::MarkerRefusal::TooManyBytes => too_long(),
        why => format!("the north arrow's image {}", why.what()),
    })?;
    Ok(Some(text))
}

/// A north arrow or scale bar with the options in `p` over `kind`'s; `None` for other elements
/// or when `p` has none. A bad value is an error, leaving nothing changed.
pub(in crate::cmd::layout) fn restyle(kind: &ElementKind, p: &Value) -> Result<Option<ElementKind>, String> {
    match kind {
        ElementKind::NorthArrow { frame, style, fill, outline, label, text, svg, halo } => {
            // The mistake the call says, before a `path` is read.
            if gives(p, "image") {
                return Err(NORTH_NO_IMAGE.into());
            }
            if !["style", "fill", "outline", "label", "svg", "path"].iter().chain(LABEL_KEYS).chain(&HALO_KEYS).any(|k| p.get(*k).is_some())
            {
                return Ok(None);
            }
            // A style of the wrong type is refused, not ignored (RustGIS #3161).
            let style = match given_name(p, "style", &ArrowStyle::codes())?.map(str::trim) {
                Some(v) => ArrowStyle::from_name(v).ok_or_else(|| format!("unknown north arrow style '{v}' ({})", ArrowStyle::codes()))?,
                None => *style,
            };
            let label = match p.get("label").filter(|v| !v.is_null()) {
                Some(v) => surround_text(v, "label")?,
                None => label.clone(),
            };
            let was = (*fill, *outline);
            let (fill, outline) = (color(p, "fill", *fill)?, color(p, "outline", *outline)?);
            let svg = north_svg_given(p, svg.as_ref(), was, fill, outline)?;
            Ok(Some(ElementKind::NorthArrow {
                frame: *frame,
                style,
                fill,
                outline,
                label,
                text: label_text(p, text)?,
                svg,
                halo: text_halo(p, *halo)?,
            }))
        }
        ElementKind::ScaleBar {
            frame,
            units,
            divisions,
            style,
            subdivisions,
            divisions_before_zero,
            decimals,
            division,
            fit,
            unit_label,
            unit_text,
            unit_place,
            numbers,
            color: bar_color,
            fill,
            bar_height,
            text,
            text_size,
            halo,
        } => {
            // The light parts as "fill", or "altColor" as ARutGIS 0.5 named them.
            const KEYS: [&str; 17] = [
                "style",
                "units",
                "divisions",
                "subdivisions",
                "divisionsBeforeZero",
                "decimals",
                "division",
                "fit",
                "unitLabel",
                "unitText",
                "unitPlace",
                "numbers",
                "color",
                "fill",
                "altColor",
                "barHeight",
                "label",
            ];
            if !KEYS.iter().chain(LABEL_KEYS).chain(&HALO_KEYS).any(|k| p.get(*k).is_some()) {
                return Ok(None);
            }
            if p.get("label").is_some_and(|v| !v.is_null()) {
                return Err("a scale bar's unit is unitText (with unitLabel custom), not label".into());
            }
            let pick = |key: &str, what: &str, codes: String, find: &dyn Fn(&str) -> bool| -> Result<bool, String> {
                match ps(p, key) {
                    Some(v) if find(v) => Ok(true),
                    Some(v) => Err(format!("unknown {what} '{v}' ({codes})")),
                    None if p.get(key).is_some_and(|v| !v.is_null()) => Err(format!("{key} is text ({codes})")),
                    None => Ok(false),
                }
            };
            // A style, units or divisions of the wrong type, or divisions out of range, are
            // refused, not ignored or held (RustGIS #3161).
            let style = match given_name(p, "style", &ScaleBarStyle::codes())?.map(str::trim) {
                Some(v) => {
                    ScaleBarStyle::from_name(v).ok_or_else(|| format!("unknown scale bar style '{v}' ({})", ScaleBarStyle::codes()))?
                }
                None => *style,
            };
            let unit_names = "auto, kilometers, meters, miles, feet or nauticalMiles";
            let units = match given_name(p, "units", unit_names)?.map(str::trim) {
                Some(v) => ScaleUnits::from_name(v)
                    .ok_or_else(|| format!("unknown units '{v}' (auto, kilometers, meters, miles, feet or nauticalMiles)"))?,
                None => *units,
            };
            let count = |key: &str, now: usize, lo: f64| -> Result<usize, String> {
                match p.get(key).filter(|v| !v.is_null()) {
                    Some(_) => {
                        Ok(f(p, key).ok_or_else(|| format!("{key} is a number"))?.round().clamp(lo, MAX_SCALE_DIVISIONS as f64) as usize)
                    }
                    None => Ok(now),
                }
            };
            let divisions = given_count_from(p, "divisions", 1, MAX_SCALE_DIVISIONS)?.unwrap_or(*divisions);
            let subdivisions = count("subdivisions", *subdivisions, 0.0)?;
            let divisions_before_zero = given_count(p, "divisionsBeforeZero", MAX_SCALE_BEFORE_ZERO)?.unwrap_or(*divisions_before_zero);
            // A bar draws at most ten divisions in all: more is refused, not quietly cut.
            if divisions.saturating_add(divisions_before_zero) > MAX_SCALE_DIVISIONS {
                return Err("divisions and divisionsBeforeZero are at most 10 together".into());
            }
            // "auto", the decimals each label needs, or that many with the thousands apart; null
            // leaves them as they are.
            let decimals = given_decimals(p, MAX_SCALE_DECIMALS)?.unwrap_or(*decimals);
            let division = match given_num(p, "division", "a length in the scale bar's units (0 for a round one)")? {
                Some(v) if v >= 0.0 => v,
                Some(_) => return Err("division is 0 (a round one) or a length".into()),
                None => *division,
            };
            let fit = given_choice(p, "fit", ScaleBarFit::from_name, &ScaleBarFit::codes())?.unwrap_or(*fit);
            let unit_text = match p.get("unitText").filter(|v| !v.is_null()) {
                Some(v) => surround_text(v, "unitText")?,
                None => unit_text.clone(),
            };
            pick("unitLabel", "unit label", UnitLabel::codes(), &|v| UnitLabel::from_name(v).is_some())?;
            let unit_label = match ps(p, "unitLabel").and_then(UnitLabel::from_name) {
                Some(l) => l,
                // Text typed for the unit names it.
                None if p.get("unitText").is_some_and(|v| !v.is_null()) => UnitLabel::Custom,
                None => *unit_label,
            };
            pick("unitPlace", "unit place", UnitPlace::codes(), &|v| UnitPlace::from_name(v).is_some())?;
            pick("numbers", "number place", NumberPlace::codes(), &|v| NumberPlace::from_name(v).is_some())?;
            let bar_height = match given_num(p, "barHeight", "a number of points (0 sizes it to the element)")? {
                Some(v) => v.clamp(0.0, MAX_BAR_HEIGHT),
                None => *bar_height,
            };
            Ok(Some(ElementKind::ScaleBar {
                frame: *frame,
                units,
                divisions,
                style,
                subdivisions,
                divisions_before_zero,
                decimals,
                division,
                fit,
                unit_label,
                unit_text,
                unit_place: ps(p, "unitPlace").and_then(UnitPlace::from_name).unwrap_or(*unit_place),
                numbers: ps(p, "numbers").and_then(NumberPlace::from_name).unwrap_or(*numbers),
                color: color(p, "color", *bar_color)?,
                fill: color(p, "fill", color(p, "altColor", *fill)?)?,
                bar_height,
                text: label_text(p, text)?,
                text_size: *text_size,
                halo: text_halo(p, *halo)?,
            }))
        }
        ElementKind::Rectangle { fill, outline, width, dash, .. } | ElementKind::Ellipse { fill, outline, width, dash } => {
            if ["fill", "outline", "color", "width", "radius", "dash"].iter().all(|k| p.get(k).is_none()) {
                return Ok(None);
            }
            let dash = element_dash(p)?.unwrap_or(*dash);
            // The outline's colour is "outline", or "color" as when adding one.
            let (fill, outline) = (color(p, "fill", *fill)?, color(p, "outline", color(p, "color", *outline)?)?);
            let width = shape_width(p, *width)?.clamp(super::elements::SHAPE_WIDTH.0, super::elements::SHAPE_WIDTH.1);
            Ok(Some(match kind {
                ElementKind::Rectangle { radius, .. } => {
                    ElementKind::Rectangle { fill, outline, width, radius: corner_radius(p, *radius)?, dash }
                }
                _ => ElementKind::Ellipse { fill, outline, width, dash },
            }))
        }
        ElementKind::Line { color: c, width, dir, head, dash, points } => {
            if ["color", "width", "dir", "head", "dash"].iter().all(|k| p.get(k).is_none()) {
                return Ok(None);
            }
            let dash = element_dash(p)?.unwrap_or(*dash);
            let dir = line_dir(p, *dir)?;
            let head = line_head(p, *head)?;
            let width = shape_width(p, *width)?.clamp(super::elements::LINE_WIDTH.0, super::elements::LINE_WIDTH.1);
            Ok(Some(ElementKind::Line { color: color(p, "color", *c)?, width, dir, head, dash, points: points.clone() }))
        }
        _ => Ok(None),
    }
}

/// `layout.update`. A change that leaves the layout as it was (no key given, nulls, a value it
/// already has) is no step to undo and leaves the project as saved: the layout is compared before
/// and after, as only it changes. The copy is of one layout, never of a layer's rows. Not while a
/// raster waits to give the project its system: the next command that changes the project takes
/// it, inside that command's step, so this one keeps its step to hold it
/// ([`crate::cmd::project::first_layer_watch`]).
pub(in crate::cmd::layout) fn update(s: &mut Session, p: &Value) -> CmdResult {
    let before = index(s, p).ok().and_then(|li| s.project.layouts.get(li).map(|l| (li, l.clone())));
    let res = update_element(s, p);
    if res.is_ok() && s.project.first_layer.pending.is_empty() && before.is_some_and(|(li, l)| s.project.layouts.get(li) == Some(&l)) {
        s.request_only = true;
    }
    res
}

fn update_element(s: &mut Session, p: &Value) -> CmdResult {
    let id = element_id(s, p)?;
    // A profile reads its own keys (#2863 part 2), several of them other kinds' too.
    if let Ok(li) = index(s, p)
        && is_profile(s, li, id)
    {
        // An svg is a north arrow's alone, even null.
        if p.get("svg").is_some() {
            return Err("only a north arrow takes an svg".into());
        }
        // A scale bar's division (#3741), even null, is no profile's: refused, not ignored.
        if p.get("divisionValue").is_some() {
            return Err(ONLY_SCALE_BAR_DETAILS.into());
        }
        return update_profile(s, p, li, id);
    }
    // The first frame's map as it is, to say what the texts lose only when it changes (#2853).
    let map_before = index(s, p).ok().and_then(|li| first_frame_map(s, li));
    // Checked before anything changes, so a bad value leaves the element as it was.
    let new_center = match p.get("center") {
        Some(c) => {
            let a = c.as_array().ok_or("center is [lon, lat]")?;
            match (a.first().and_then(Value::as_f64), a.get(1).and_then(Value::as_f64)) {
                // A pole too: the frame's map decides where it's drawn (#2684).
                (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Some(Coord::new(x.clamp(-540.0, 540.0), y.clamp(-90.0, 90.0))),
                _ => return Err("center is [lon, lat]".into()),
            }
        }
        None => None,
    };
    for k in ["bearing", "pitch"] {
        if p.get(k).is_some_and(|v| !v.is_null()) && f(p, k).is_none() {
            return Err(format!("{k} must be a number of degrees"));
        }
    }
    // A name, text or title over its limit is refused, not cut.
    let new_name = crate::cmd::name_given(p, "an element's name", 200)?;
    let new_text =
        ps(p, "text").map(|t| crate::cmd::within("text", "a text element's text", t, rustgis_map::layout::MAX_TEXT_CHARS)).transpose()?;
    let new_title = ps(p, "title").map(|t| crate::cmd::within("title", "a legend's, colorbar's or chart's title", t, 200)).transpose()?;
    let li = index(s, p)?;
    if let (Some(n), Some(l)) = (&new_name, s.project.layouts.get(li)) {
        name_free(l, id, n)?;
    }
    // How the element and its frame's profiles run off the page before this change (#3389): said
    // after it only where that changed, so a move, a resize, a turn, a wider stroke or an element
    // shown again is told, and a colour picked step by step isn't told again.
    let off_before = off_page(s, li, id);
    let profiles_before: Vec<_> = frame_profiles(s, li, id).into_iter().map(|pid| (pid, off_page(s, li, pid))).collect();
    // The elements anchored to this frame are drawn where it shows their place, so a frame that
    // moves or changes its view moves them (#3925).
    let frame_keys = ["x", "y", "w", "h", "center", "scale", "bearing", "pitch", "map"];
    let anchored_ids =
        if frame_keys.iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null())) { frame_anchored(s, li, id) } else { Vec::new() };
    let anchored_before = anchored_off_pages(s, li, &anchored_ids);
    // What a publication's scale bar box was measured from, before this change.
    let basis = scale_box_basis(s, li);
    // Locked, it takes no change but being unlocked, which may come with other changes.
    // "dash": null makes a line solid, "background": null takes the background away, and
    // "border": null gives a map frame its default border,
    // "color": null gives a legend, colorbar, table or chart its default ink, "title",
    // "barColor", "endColors", "endNames", "min", "max" or "barOutline": null a chart its given
    // title, default bars, a range's own ends, its bars' own scale or no outline, and "unitLabel": null a scale bar its
    // unit's abbreviation
    // ([`ElementKind::null_resets`]), so they are changes too.
    let current = s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind);
    let bar = matches!(current, Some(ElementKind::ScaleBar { .. }));
    // A chart's title is read with its options, which refuse one that isn't text.
    if matches!(current, Some(ElementKind::Legend { .. } | ElementKind::Colorbar { .. })) {
        given_name(p, "title", "text")?;
    }
    let null_changes =
        |k: &str| matches!(k, "dash" | "background" | "border" | "anchor" | "shadow") || current.is_some_and(|kind| kind.null_resets(k));
    let changes = p.as_object().is_some_and(|o| {
        o.iter().any(|(k, v)| (!v.is_null() || null_changes(k.as_str())) && !matches!(k.as_str(), "layout" | "element" | "locked"))
    });
    if changes && b(p, "locked") != Some(false) {
        unlocked(s.project.layouts.get(li).ok_or("no layout")?, id)?;
    }
    // A new layer (tables and charts) or field (charts) must exist in the frame's map.
    let checked = checked_update(s, p, li, id)?;
    // A map frame's new shape (#3457): any `layout.addFrame` takes.
    let new_shape = match (current, p.get("shape").filter(|v| !v.is_null())) {
        (_, None) => None,
        (Some(ElementKind::MapFrame { .. }), Some(_)) => Some(super::frame::frame_shape(p)?),
        (_, Some(_)) => return Err("only map frames have a shape".into()),
    };
    // Only tables have rows: read before anything changes.
    let new_rows = match s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind) {
        Some(ElementKind::Table { .. }) => table_rows(p)?,
        _ => None,
    };
    // A table's fields, read against the layer it will show; its header.
    if !matches!(current, Some(ElementKind::Table { .. })) && TABLE_ONLY_KEYS.iter().any(|k| gives(p, k)) {
        return Err(ONLY_TABLE_LOOK.into());
    }
    let new_header = table_header(p)?;
    let new_fields = table_update(s, p, li, id, checked.as_ref())?;
    let new_sort = table_sort_update(s, p, li, id, checked.as_ref())?;
    let new_descending = table_switch(p, "descending")?;
    let new_selected_only = table_switch(p, "selectedOnly")?;
    let new_in_frame_only = table_switch(p, "inFrameOnly")?;
    // A chart's options, read over its own on the layer it will chart.
    let (new_chart, chart_field, chart_said) = match chart_update(s, p, li, id, checked.as_ref())? {
        Some((o, f, said)) => (Some(o), f, said),
        None => (None, None, Vec::new()),
    };
    // What its form doesn't read of what it is given (#2860), kept for its bars.
    let chart_unread = new_chart.as_ref().and_then(|o| unread_by_form(p, o));
    // A colorbar's new layer must be a raster, or a vector layer drawn by Graduated Colors, in its
    // frame's map; empty follows the top visible raster with a colour scale, not drawn by classes.
    let colorbar = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Colorbar { frame, .. }) => {
                // The frame's map is read only for a layer given: a colorbar whose map is gone still
                // takes its other changes, and empty sets it back to the map's default.
                let layer = match p.get("layer").filter(|v| !v.is_null()) {
                    None => None,
                    Some(Value::String(n)) if n.trim().is_empty() => Some(None),
                    Some(_) => {
                        let named = given_layer_in(frame_map(s, l, *frame)?, p, COLORBAR_LAYER_NAMES)?;
                        Some(colorbar_layer(s, l, *frame, named)?)
                    }
                };
                Some((layer, orientation(p)?, tick_side(p)?, ticks(p)?))
            }
            _ => None,
        }
    };
    // A bivariate key's options (#5197), read over its own.
    let new_key = bivariate_update(s, p, li, id)?;
    // Set back to no layer: it follows the map's default, which may have nothing to show (#1679).
    let emptied_colorbar = matches!(&colorbar, Some((Some(None), ..)));
    // Given a layer, it says which classes switched off it leaves out (#5197).
    let named_colorbar = matches!(&colorbar, Some((Some(Some(_)), ..)));
    // A north arrow's or scale bar's new look, and a map frame's grid: `"grid": false` removes it,
    // `true` adds the default one, an object changes the options it names, and null (not set)
    // leaves it as it is.
    let held;
    // The steps a change of grid type clears, said once the update is made (#4067).
    let mut cleared = None;
    let (restyled, new_grid, new_indicator, new_numbers, new_hidden, new_border, new_sections) = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        let kind = &l.element(id).ok_or_else(|| format!("no element {id}"))?.kind;
        // `"extentIndicator": false` takes the frame's indicators away; an object restyles or
        // removes one.
        let indicator = match (kind, p.get("extentIndicator").filter(|v| !v.is_null())) {
            (ElementKind::MapFrame { .. }, Some(Value::Bool(false))) => Some(Vec::new()),
            (ElementKind::MapFrame { .. }, Some(v @ Value::Object(_))) => Some(changed_indicators(kind, v)?),
            (ElementKind::MapFrame { .. }, Some(_)) => return Err("extentIndicator is an object, or false".into()),
            (_, Some(_)) => return Err("only map frames have an extent indicator".into()),
            _ => None,
        };
        // Whether the frame numbers its extent indicators (#3394).
        let numbers = match (kind, p.get("extentNumbers").filter(|v| !v.is_null())) {
            (ElementKind::MapFrame { .. }, Some(Value::Bool(on))) => Some(*on),
            (ElementKind::MapFrame { .. }, Some(_)) => return Err("extentNumbers is true or false".into()),
            (_, Some(_)) => return Err("only map frames number their extent indicators".into()),
            _ => None,
        };
        // Whether the frame leaves out its map's graticule (#3261).
        let hidden = map_graticule_off(p)?;
        if hidden.is_some() && !matches!(kind, ElementKind::MapFrame { .. }) {
            return Err("only map frames take mapGraticule".into());
        }
        // `"border": null` gives the frame the default border back; an object changes the colour
        // and width it names, a width of 0 drawing none (#2557).
        let border = match (kind, p.get("border")) {
            (_, None) => None,
            (ElementKind::MapFrame { .. }, Some(Value::Null)) => {
                Some((rustgis_map::layout::FRAME_BORDER_COLOR, rustgis_map::layout::FRAME_BORDER_WIDTH))
            }
            (ElementKind::MapFrame { .. }, Some(v @ Value::Object(_))) => Some(border_style(v, kind)?),
            (ElementKind::MapFrame { .. }, Some(_)) => {
                return Err("border is an object of color and width (points, 0 for none), or null for the default".into());
            }
            (_, Some(_)) => return Err("only map frames have a border".into()),
        };
        let grid = match (kind, p.get("grid").filter(|v| !v.is_null())) {
            (ElementKind::MapFrame { .. }, Some(v)) => Some(match v {
                Value::Bool(false) => Vec::new(),
                // The default grid where there is none; the frame's grids as they are otherwise.
                Value::Bool(true) if kind.grid_list().next().is_none() => vec![Grid::default()],
                Value::Bool(true) => kind.grid_list().cloned().collect(),
                Value::Object(_) => {
                    let (new, said) = grids_changed(kind, v, false)?;
                    cleared = said;
                    new
                }
                _ => return Err("grid is an object of grid options, or false to remove it".into()),
            }),
            (_, Some(_)) => return Err("only map frames have a grid".into()),
            _ => None,
        };
        let sections = match (kind, p.get("section").filter(|v| !v.is_null())) {
            (ElementKind::MapFrame { sections, .. }, Some(v)) => Some(sections_updated(v, sections)?),
            (_, Some(_)) => return Err("only map frames have section lines".into()),
            _ => None,
        };
        let mut said = held_to_limits(p, Shape::of_kind(kind));
        if matches!(kind, ElementKind::Table { .. }) {
            said.extend(held_rows(p));
        }
        if let (Some((_, Some(_))), Some(v)) = (&sections, p.get("section")) {
            said.extend(held_width(v, "section width", rustgis_map::layout::SECTION_WIDTHS));
        }
        if let (ElementKind::MapFrame { .. }, Some(v @ Value::Object(_))) = (kind, p.get("extentIndicator"))
            && v.get("remove") != Some(&Value::Bool(true))
        {
            let range = (rustgis_map::layout::MIN_INDICATOR_WIDTH, rustgis_map::layout::MAX_INDICATOR_WIDTH);
            said.extend(held_width(v, "extent indicator width", range));
        }
        if let (ElementKind::MapFrame { .. }, Some(v @ Value::Object(_))) = (kind, p.get("border")) {
            said.extend(held_width(v, "border width", (0.0, rustgis_map::layout::MAX_FRAME_BORDER_WIDTH)));
        }
        held = said;
        (restyle(kind, p)?, grid, indicator, numbers, hidden, border, sections)
    };
    // The points a line or arrow curves through (#5199), checked before anything changes; a map frame's
    // are its shape's corners.
    let kind_now = s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind);
    let new_points = match kind_now {
        Some(ElementKind::Line { .. }) => super::elements::line_points(p)?,
        // Alone they would change nothing, and mark the project as one with a curve.
        Some(ElementKind::MapFrame { .. }) if gives(p, "points") && !gives(p, "shape") => {
            return Err("a map frame takes points with its shape: give \"shape\" as well".into());
        }
        Some(ElementKind::MapFrame { .. }) => None,
        _ if gives(p, "points") => return Err("only lines and arrows take points, and a map frame with its shape".into()),
        _ => None,
    };
    if new_points.is_none()
        && kind_now.is_some_and(ElementKind::line_curves)
        && let Some(k) = ["dir", "angle", "length"].into_iter().find(|k| gives(p, k))
    {
        return Err(format!("a curved line takes no {k}: move its points, or give \"points\": null for a straight one"));
    }
    // A curve made straight again runs between its ends, unless a "dir" says otherwise.
    let now = s.project.layouts.get(li).and_then(|l| l.element(id));
    let straight = match now.map(|e| (e, &e.kind)) {
        Some((e, ElementKind::Line { points, head, .. })) if new_points == Some(None) && !points.is_empty() && !gives(p, "dir") => {
            if let Some(k) = ["w", "h"].into_iter().find(|k| gives(p, k)) {
                return Err(format!("a curve made straight runs between its ends: give a \"dir\" with the {k}, or no {k}"));
            }
            let head = match &restyled {
                Some(ElementKind::Line { head, .. }) => *head,
                _ => *head,
            };
            let line = rustgis_map::layout::curve_straight(points, (e.x, e.y, e.w, e.h), head);
            // An angle or a length turns the box about its centre, whichever way it ran.
            if line.is_none() && !gives(p, "angle") && !gives(p, "length") {
                return Err("the curve ends where it starts, so no straight line joins its ends: give a \"dir\" as well".into());
            }
            line
        }
        _ => None,
    };
    // Stretched, the curve through the points bends another way: the box is again what it takes.
    // It is kept from where the box was put, for whatever moves the box as well.
    let side = |k: &str, held: f64| f(p, k).map_or(held, |v| v.clamp(MIN_ELEMENT_MM, 5000.0));
    let stretched = match now.map(|e| (e, &e.kind)) {
        Some((e, ElementKind::Line { points, .. }))
            if new_points.is_none() && !points.is_empty() && (f(p, "w").is_some() || f(p, "h").is_some()) =>
        {
            let place = |k: &str, held: f64| f(p, k).map_or(held, |v| v.clamp(-5000.0, 5000.0));
            let (x, y, w, h) = (place("x", e.x), place("y", e.y), side("w", e.w), side("h", e.h));
            let placed: Vec<_> = points.iter().map(|(u, v)| (x + u * w, y + v * h)).collect();
            // Nearer than points may be given, they would be read back as one.
            if placed.windows(2).any(|s| (s[1].0 - s[0].0).hypot(s[1].1 - s[0].1) < MIN_ELEMENT_MM) {
                return Err("that size puts two of the curve's points at the same place".into());
            }
            let (rect, across) = super::elements::checked_curve_box(&placed)?;
            Some(((rect.0 - x, rect.1 - y, rect.2, rect.3), across))
        }
        _ => None,
    };
    // A line turned to an "angle" or made a "length" long, about its centre: its new box,
    // direction and heads.
    let (angle, length) = (given_num(p, "angle", "a number of degrees")?, given_num(p, "length", "a number of mm")?);
    let new_line = match (angle, length) {
        (None, None) => straight,
        _ => {
            let e = s.project.layouts.get(li).and_then(|l| l.element(id)).ok_or_else(|| format!("no element {id}"))?;
            let ElementKind::Line { dir, head, .. } = &e.kind else {
                return Err("only lines and arrows take an angle or a length".into());
            };
            // The angle and length set the direction, so a "dir" as well would be overruled.
            if p.get("dir").is_some_and(|v| !v.is_null()) {
                return Err("give a line a dir or an angle and length, not both".into());
            }
            // A length given is held to what layout.addElement takes, refused outside it rather
            // than changed by line_at_angle without a word.
            if length.is_some_and(|n| n < super::elements::LINE_LENGTH_MM.0 || n > super::elements::LINE_LENGTH_MM.1) {
                return Err("length is 0.1 mm or more and up to 5000 mm".into());
            }
            let (r, dir, head) = straight.unwrap_or(((e.x, e.y, e.w, e.h), *dir, *head));
            let length = length.unwrap_or_else(|| line_length(r, dir));
            if length <= 0.0 {
                return Err("length is more than 0 mm".into());
            }
            // The angle the line points now, read with its current heads; it turns with the new.
            let angle = angle.unwrap_or_else(|| line_angle(r, dir, head));
            let head = match &restyled {
                Some(ElementKind::Line { head, .. }) => *head,
                _ => head,
            };
            Some(checked_line_at_angle((r.0 + r.2 / 2.0, r.1 + r.3 / 2.0), length, angle, head)?)
        }
    };
    let map_name = match ps(p, "map") {
        Some(n) => Some(
            s.project
                .maps
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(n))
                .map(|m| m.name.clone())
                .ok_or_else(|| format!("no map '{n}'"))?,
        ),
        None => None,
    };
    let kind_now = s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind);
    if gives(p, "color") && matches!(kind_now, Some(ElementKind::NorthArrow { .. })) {
        return Err(NORTH_ARROW_NO_COLOR.into());
    }
    if p.get("svg").is_some() && !matches!(kind_now, Some(ElementKind::NorthArrow { .. })) {
        return Err("only a north arrow takes an svg".into());
    }
    if gives(p, "outline") && matches!(kind_now, Some(ElementKind::ScaleBar { .. })) {
        return Err(SCALE_BAR_NO_OUTLINE.into());
    }
    if gives(p, "color")
        && !kind_now.is_some_and(ElementKind::takes_ink)
        && !matches!(
            kind_now,
            Some(
                ElementKind::Text { .. }
                    | ElementKind::Line { .. }
                    | ElementKind::ScaleBar { .. }
                    | ElementKind::Rectangle { .. }
                    | ElementKind::Ellipse { .. }
            )
        )
    {
        return Err(ONLY_COLOR_UPDATED.into());
    }
    let shape = matches!(kind_now, Some(ElementKind::NorthArrow { .. } | ElementKind::Rectangle { .. } | ElementKind::Ellipse { .. }));
    // A text's fill and outline (#3459) are its letters', read below.
    let text = matches!(kind_now, Some(ElementKind::Text { .. }));
    if gives(p, "fill") && !shape && !text && !matches!(kind_now, Some(ElementKind::ScaleBar { .. })) {
        return Err(ONLY_FILL.into());
    }
    if gives(p, "outline") && !shape && !text {
        return Err(ONLY_OUTLINE.into());
    }
    // A colour that isn't text is refused, as `color` does when adding.
    let col = given_color(p, "color")?;
    // Wrapping is a text's: checked, and refused elsewhere, before anything changes.
    let wrap_text = wrap_text_given(p)?;
    if wrap_text && !matches!(s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind), Some(ElementKind::Text { .. })) {
        return Err("only text elements wrap their text".into());
    }
    // A text's outline and fill, checked before anything changes; a new outline takes the
    // text's colour, the new one when it is given too.
    let new_outline_fill = match kind_now {
        Some(ElementKind::Text { outline, fill, color, size, .. }) => {
            // At the size it will have: a hatch's lines are checked against their spacing there.
            let fonts = rustgis_map::graphics::FONT_SIZE;
            let size = f(p, "size").map_or(*size, |v| v.clamp(*fonts.start(), *fonts.end()));
            Some(text_outline_fill(p, (*outline, *fill), (col.unwrap_or(*color), size))?)
        }
        _ => None,
    };
    // Only a text is justified (#5198); another kind's alignment is read nowhere.
    if gives_justify(p) && !matches!(kind_now, Some(ElementKind::Text { .. })) {
        return Err(ONLY_TEXT_JUSTIFY.into());
    }
    // A text element's italic, alignment and spacing, checked before anything changes.
    let new_text_style = match s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind) {
        Some(ElementKind::Text { italic, align, justify, letter_spacing, font, font_name, .. }) => {
            Some((text_style(p, *italic, (*align, Some(*justify)), *letter_spacing)?, text_font(p, (*font, font_name.clone()))?))
        }
        Some(ElementKind::NorthArrow { .. } | ElementKind::ScaleBar { .. }) => None,
        _ if gives_font(p) => return Err(ONLY_TEXT_FONT.into()),
        _ => None,
    };
    let new_wrap = match text_wrap(p)? {
        Some(_) if !matches!(kind_now, Some(ElementKind::Text { .. })) => return Err(ONLY_TEXT_WRAP.into()),
        w => w,
    };
    let new_markup = match super::text::text_markup(p)? {
        Some(_) if !matches!(kind_now, Some(ElementKind::Text { .. })) => return Err(super::text::ONLY_TEXT_MARKUP.into()),
        m => m,
    };
    // A text's block alignment, line spacing and case, checked before anything changes.
    let new_block = match kind_now {
        Some(ElementKind::Text { valign, line_spacing, case, .. }) => Some(text_block_settings(p, (*valign, *line_spacing, *case))?),
        _ if gives_text_block(p) => return Err(ONLY_TEXT_BLOCK.into()),
        _ => None,
    };
    // A grid's is in its own options.
    let takes_halo = matches!(
        kind_now,
        Some(ElementKind::Text { .. } | ElementKind::NorthArrow { .. } | ElementKind::ScaleBar { .. } | ElementKind::Legend { .. })
    );
    if !takes_halo && HALO_KEYS.iter().any(|k| gives(p, k)) {
        return Err(ONLY_HALO.into());
    }
    // A text's or legend's halo, checked before anything changes.
    let new_halo = match kind_now {
        Some(ElementKind::Text { halo, .. } | ElementKind::Legend { halo, .. }) => Some(text_halo(p, *halo)?),
        _ => None,
    };
    // "unitLabel": null too, since it means something on a scale bar.
    if !bar && (gives_scale_bar_details(p) || p.get("unitLabel").is_some()) {
        return Err(ONLY_SCALE_BAR_DETAILS.into());
    }
    // A family asked for that isn't drawn as asked: said whenever the call asks for one (again
    // too, as `layout.addElement` says it), so a script is told what it gets; a call that changes
    // something else on such a text isn't told again.
    let bold_now = match s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind) {
        Some(ElementKind::Text { bold, .. }) => b(p, "bold").unwrap_or(*bold),
        _ => false,
    };
    // A marked text (#5198) draws its parts in the family's own faces too.
    let faces = |style| match s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind) {
        Some(ElementKind::Text { text, markup, .. }) => {
            super::text::text_faces(ps(p, "text").unwrap_or(text), new_markup.unwrap_or(*markup), style)
        }
        _ => vec![style],
    };
    let fallback_given = p.get("fallback").is_some_and(|v| !v.is_null());
    let font_told = match &new_text_style {
        Some(((italic, _, _), (f, n))) if gives_font(p) => {
            faces((bold_now, *italic)).into_iter().find_map(|face| font_warning(*f, n.as_deref(), fallback_given, face))
        }
        _ => None,
    };
    if p.get("radius").is_some_and(|v| !v.is_null())
        && !matches!(
            s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind),
            Some(ElementKind::Rectangle { .. } | ElementKind::Picture { .. })
        )
    {
        return Err(ONLY_RECTANGLE_RADIUS.into());
    }
    // `null` too: it makes a line solid, so elsewhere it is refused rather than ignored.
    if p.get("dash").is_some()
        && !matches!(
            s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind),
            Some(ElementKind::Line { .. } | ElementKind::Rectangle { .. } | ElementKind::Ellipse { .. })
        )
    {
        return Err(ONLY_DASH.into());
    }
    // A legend's left-out layers, checked against its frame's map before anything changes.
    let new_exclude = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Legend { frame, .. }) => legend_exclude(s, l, *frame, p)?,
            // A map frame's, against the map it shows once this call is done.
            Some(ElementKind::MapFrame { map, .. }) => {
                left_out(s, map_name.as_deref().unwrap_or(map), p, ("a map frame", rustgis_map::layout::MAX_FRAME_EXCLUDED))?
            }
            _ if p.get("exclude").is_some_and(|v| !v.is_null()) => return Err("only legends and map frames leave layers out".into()),
            _ => None,
        }
    };
    // Its look, checked before anything changes too.
    let legend = s.project.layouts.get(li).and_then(|l| match l.element(id).map(|e| &e.kind) {
        Some(ElementKind::Legend { look, frame, .. }) => Some((l, look, *frame)),
        _ => None,
    });
    let new_look = match legend {
        Some((l, look, frame)) => {
            let plain = one_symbol_layers(s, l, frame);
            legend_look(p, look, &|n: &str| plain.iter().any(|p| p.eq_ignore_ascii_case(n)))?
        }
        _ if LEGEND_KEYS.iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null())) => return Err(ONLY_LEGEND_LOOK.into()),
        _ => None,
    };
    // And its layers' order (#3279).
    let new_order = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Legend { frame, .. }) => legend_layer_order(s, l, *frame, p)?,
            _ if p.get("layerOrder").is_some_and(|v| !v.is_null()) => return Err(ONLY_LEGEND_ORDER.into()),
            _ => None,
        }
    };
    // And the layers it starts its columns at (#3445).
    let new_breaks = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Legend { frame, .. }) => legend_column_breaks(s, l, *frame, p)?,
            _ if p.get("columnBreaks").is_some_and(|v| !v.is_null()) => return Err(ONLY_LEGEND_BREAKS.into()),
            _ => None,
        }
    };
    // And its labels, put in over those it has.
    let new_labels = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Legend { frame, labels, .. }) => match legend_labels(s, l, *frame, p)? {
                Some(given) => Some(with_labels(labels, given)?),
                None => None,
            },
            // A map frame's grid takes its labels under "grid", as its other options: said where.
            Some(ElementKind::MapFrame { .. }) if p.get("labels").is_some_and(|v| !v.is_null()) => {
                return Err(r#"a map frame's grid labels go under "grid": {"grid": {"labels": false}}"#.into());
            }
            _ if p.get("labels").is_some_and(|v| !v.is_null()) => return Err(ONLY_LEGEND_LABELS.into()),
            _ => None,
        }
    };
    // And its classes' labels, the same way.
    let new_class_labels = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Legend { frame, class_labels, .. }) => match legend_class_labels(s, l, *frame, p)? {
                Some(given) => Some(with_class_labels(class_labels, given)?),
                None => None,
            },
            _ if p.get("classLabels").is_some_and(|v| !v.is_null()) => return Err(ONLY_LEGEND_CLASS_LABELS.into()),
            _ => None,
        }
    };
    // A map frame's own choice of its layers' labels, put in over what it has.
    let new_frame_labels = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::MapFrame { map, frame_labels, .. }) => {
                frame_labels_param(s, map_name.as_deref().unwrap_or(map), frame_labels, p)?
            }
            _ if p.get("frameLabels").is_some_and(|v| !v.is_null()) => return Err("only map frames choose their layers' labels".into()),
            _ => None,
        }
    };
    // And the classes it leaves out (#3735), each layer's list in place of its own.
    // And its own patches (#3735), each layer's in place of its own, a class's class by class.
    let new_patches = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Legend { frame, patches, .. }) => match legend_patches(s, (l, *frame), patches, p)? {
                Some(given) => Some(with_patches(patches, given)?),
                None => None,
            },
            _ if p.get("patches").is_some_and(|v| !v.is_null()) => return Err(ONLY_LEGEND_PATCHES.into()),
            _ => None,
        }
    };
    let new_hidden_classes = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Legend { frame, hidden_classes, .. }) => match legend_hidden_classes(s, (l, *frame), hidden_classes, p)? {
                Some(given) => Some(with_hidden_classes(hidden_classes, given)?),
                None => None,
            },
            _ if p.get("hiddenClasses").is_some_and(|v| !v.is_null()) => return Err(ONLY_LEGEND_HIDDEN_CLASSES.into()),
            _ => None,
        }
    };
    // And its classes' details (#5196), a class's in place of its own.
    let new_class_details = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Legend { frame, class_labels, class_details, .. }) => {
                let new = match legend_class_details(s, (l, *frame), p)? {
                    Some(given) => Some(with_class_details(class_details, given)?),
                    None => None,
                };
                if new.is_some() || new_class_labels.is_some() {
                    titles_beside_labels(p, new_class_labels.as_ref().unwrap_or(class_labels), new.as_ref().unwrap_or(class_details))?;
                }
                new
            }
            _ if p.get("classDetails").is_some_and(|v| !v.is_null()) => return Err(ONLY_LEGEND_CLASS_DETAILS.into()),
            _ => None,
        }
    };
    // And its headings (#5196), the list given in place of its own.
    let new_headings = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Legend { frame, headings, .. }) => legend_headings(s, (l, *frame), &headings.list, p)?,
            _ if p.get("headings").is_some_and(|v| !v.is_null()) => return Err(ONLY_LEGEND_HEADINGS.into()),
            _ => None,
        }
    };
    // Its background (#2257): the keys given over those it has, or none with null.
    let new_background = {
        let e = s.project.layouts.get(li).and_then(|l| l.element(id)).ok_or_else(|| format!("no element {id}"))?;
        match element_background(p, e.background)? {
            BackgroundParam::Set(_) if !e.kind.takes_background() => return Err(NO_FRAME_BACKGROUND.into()),
            BackgroundParam::Set(b) => Some(Some(b)),
            BackgroundParam::Remove => Some(None),
            BackgroundParam::Absent => None,
        }
    };
    // Its soft shadow (#3458): the keys given over those it has, or none with null. A text casts
    // one only with a background, the one it has or the one the same call gives it; a text whose
    // background is taken away loses its shadow with it, and is told.
    let (new_shadow, shadow_taken) = {
        let e = s.project.layouts.get(li).and_then(|l| l.element(id)).ok_or_else(|| format!("no element {id}"))?;
        // Whether it casts one after this call (not cloned: a picture's image may be large).
        let background = new_background.unwrap_or(e.background);
        let casts = e.kind.casts_shadow() || (matches!(e.kind, ElementKind::Text { .. }) && background.is_some());
        match element_shadow(p, e.shadow)? {
            ShadowParam::Set(_) if !casts => return Err(no_shadow(&e.kind).into()),
            ShadowParam::Set(sh) => (Some(Some(sh)), false),
            ShadowParam::Remove => (Some(None), false),
            ShadowParam::Absent if e.shadow.is_some() && e.casts_shadow() && !casts => (Some(None), true),
            ShadowParam::Absent => (None, false),
        }
    };
    // Where it follows its frame's map (#3925): the keys given over those it has, or none with null.
    let new_anchor = {
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        let e = l.element(id).ok_or_else(|| format!("no element {id}"))?;
        match element_anchor(p, l, e.anchor)? {
            AnchorParam::Set(_) if !e.kind.takes_anchor() => return Err(NO_ANCHOR.into()),
            AnchorParam::Set(a) => Some(Some(a)),
            AnchorParam::Remove => Some(None),
            AnchorParam::Absent => None,
        }
    };
    let new_columns = legend_columns_param(p)?;
    let new_names = legend_names_param(p)?;
    let new_counts = legend_counts_param(p)?;
    let kind_of = s.project.layouts.get(li).and_then(|l| l.element(id)).map(|e| &e.kind);
    let is_legend = kind_of.is_some_and(|k| matches!(k, ElementKind::Legend { .. }));
    let is_table = kind_of.is_some_and(|k| matches!(k, ElementKind::Table { .. }));
    let is_colorbar = kind_of.is_some_and(|k| matches!(k, ElementKind::Colorbar { .. }));
    let new_decimals = if is_colorbar { given_decimals(p, usize::from(MAX_COLORBAR_DECIMALS))? } else { None };
    let sized = is_legend || kind_of.is_some_and(|k| matches!(k, ElementKind::ScaleBar { .. } | ElementKind::NorthArrow { .. }));
    // A legend's fit; a scale bar's is read with its other settings.
    let new_fit = if is_legend { legend_fit_param(p)? } else { None };
    if gives(p, "fit") && !is_legend && !kind_of.is_some_and(|k| matches!(k, ElementKind::ScaleBar { .. })) {
        return Err(ONLY_FIT.into());
    }
    if new_names.is_some() && !is_legend {
        return Err(ONLY_LEGEND_NAMES.into());
    }
    if new_counts.is_some() && !is_legend {
        return Err(ONLY_LEGEND_COUNTS.into());
    }
    if gives(p, "subtitle") && !is_legend {
        return Err(ONLY_LEGEND_SUBTITLE.into());
    }
    let new_subtitle = legend_subtitle_param(p)?;
    if gives(p, "sizes") && !is_legend {
        return Err(ONLY_LEGEND_SIZES.into());
    }
    let new_sizes = legend_sizes_param(p)?;
    if p.get("textSize").is_some_and(|v| !v.is_null()) && !sized && !is_table && !is_colorbar && new_key.is_none() {
        return Err(ONLY_LAYOUT_TEXT_SIZE.into());
    }
    // A grid's label size is one of its options, given in "grid".
    if p.get("labelSize").is_some_and(|v| !v.is_null()) {
        return Err(ONLY_GRID_LABEL_SIZE.into());
    }
    // A legend's, a table's or a colorbar's; a scale bar's is set with its other options.
    let new_text_size = if is_legend {
        text_size_param(p, "textSize", rustgis_map::layout::LEGEND_TEXT_PT)?
    } else if is_table {
        text_size_param(p, "textSize", TABLE_TEXT_PT)?
    } else if is_colorbar {
        text_size_param(p, "textSize", COLORBAR_TEXT_PT)?
    } else {
        None
    };
    if p.get("showNoData").is_some_and(|v| !v.is_null()) && !is_legend {
        return Err(ONLY_LEGEND_NO_DATA.into());
    }
    if new_columns.is_some() && !is_legend {
        return Err(ONLY_LEGEND_COLUMNS.into());
    }
    let new_one_row = legend_one_row_param(p)?;
    if new_one_row.is_some() && !is_legend {
        return Err(ONLY_LEGEND_ONE_ROW.into());
    }
    if gives(p, "wrapWidth") && !is_legend {
        return Err(ONLY_LEGEND_WRAP_WIDTH.into());
    }
    let new_wrap_width = legend_wrap_width_param(p)?;
    if let Some(ElementKind::Legend { column_breaks, one_row, columns, fit, headings, .. }) = kind_of {
        columns_set_elsewhere(
            new_one_row.unwrap_or(*one_row),
            (new_breaks.as_deref().unwrap_or(column_breaks), new_breaks.is_some()),
            (new_columns.unwrap_or(*columns), new_columns.is_some()),
            (new_fit.unwrap_or(*fit), new_fit.is_some()),
        )?;
        headings_beside_breaks(
            new_headings.as_ref().map_or(!headings.is_empty(), |h| !h.is_empty()),
            new_one_row.unwrap_or(*one_row),
            new_breaks.as_deref().unwrap_or(column_breaks),
        )?;
    }
    // A picture's new image, or its file read again, before anything changes; refused before any
    // file is read on another element.
    let new_picture = match kind_now {
        Some(ElementKind::Picture { .. }) => picture_given(p)?,
        // (`restyle` has refused an `image` for a north arrow already.)
        Some(ElementKind::NorthArrow { .. }) => None,
        _ if gives_picture(p) => return Err(ONLY_PICTURE_FILE.into()),
        _ => None,
    };
    // Its shape (#5200), checked before anything changes.
    let new_clip = match kind_now {
        Some(ElementKind::Picture { clip, radius, .. }) => picture_clip_param(p, (*clip, *radius))?,
        _ if p.get("clip").is_some_and(|v| !v.is_null()) => return Err(ONLY_PICTURE_CLIP.into()),
        _ => None,
    };
    let unremembered = new_picture.as_ref().is_some_and(|g| g.unremembered);
    // Given an image, a picture that remembered its file forgets it, which is said.
    let forgotten =
        matches!(kind_now, Some(ElementKind::Picture { source: Some(_), .. })) && new_picture.as_ref().is_some_and(|g| g.given_image);
    // Given another layer and no fields of it, a table that had chosen some drops them, which is
    // said.
    let moved = checked.as_ref().map(|(to, _)| to);
    let fields_dropped = match (s.project.layouts.get(li).and_then(|l| l.element(id)), moved) {
        (Some(rustgis_map::layout::Element { name, kind: ElementKind::Table { layer, fields, .. }, .. }), Some(to))
            if new_fields.is_none() && !fields.is_empty() && !to.eq_ignore_ascii_case(layer) =>
        {
            Some(format!(
                "Update Element: {name} ({id}) shows every field of {to}: its {} chosen field(s) belonged to {layer}",
                fields.len()
            ))
        }
        _ => None,
    };
    let rotation = given_num(p, "rotation", "a number of degrees")?;
    if rotation.is_some() && s.project.layouts.get(li).and_then(|l| l.element(id)).is_some_and(|e| !e.kind.turns()) {
        return Err("a line turns by its angle, not a rotation".into());
    }
    // And one that was sorted is no longer, unless a field of the new layer comes.
    let sort_dropped = match (s.project.layouts.get(li).and_then(|l| l.element(id)), moved) {
        (Some(rustgis_map::layout::Element { name, kind: ElementKind::Table { layer, sort: Some(sort), .. }, .. }), Some(to))
            if new_sort.is_none() && !to.eq_ignore_ascii_case(layer) =>
        {
            Some(format!("Update Element: {name} ({id}) is no longer sorted: {sort} was a field of {layer}"))
        }
        _ => None,
    };
    let l = active(s, p)?;
    let e = l.element_mut(id).ok_or_else(|| format!("no element {id}"))?;
    // Text is wrapped after the call's other changes, and may then be too long to keep: the
    // element is put back as it was, so the call changes nothing.
    let unwrapped = wrap_text.then(|| e.clone());
    let mut wrapped_too_long = false;
    if let Some(r) = rotation {
        e.rotation = normalize_rotation(r);
    }
    // A text or scale bar with no ink isn't measured: given a colour that shows it, it is told
    // (#2346, #2581), as a text that showed nothing is when its outline or fill comes to show
    // (#3459).
    let shown = match &e.kind {
        ElementKind::Text { color, outline, fill, .. } => {
            let (o, f) = new_outline_fill.unwrap_or((*outline, *fill));
            !rustgis_map::layout::text_shows(*color, *fill, *outline) && rustgis_map::layout::text_shows(col.unwrap_or(*color), f, o)
        }
        ElementKind::ScaleBar { color, .. } => col.is_some_and(|c| c.a() > 0) && color.a() == 0,
        _ => false,
    };
    // A text's outline reaching further past its letters can take their ink off the page (#3459):
    // measured then, not on a colour alone, which the pane gives at each step of a pick.
    let reach = |o: Option<rustgis_map::layout::TextOutline>| o.filter(|o| o.color.a() > 0).map_or(0.0, |o| o.in_range().width);
    let outline_reaches = match (&e.kind, new_outline_fill) {
        (ElementKind::Text { outline, .. }, Some((o, _))) => reach(o) > reach(*outline),
        _ => false,
    };
    let num = |k: &str, lo: f64, hi: f64| f(p, k).map(|v| v.clamp(lo, hi));
    if let Some(v) = num("x", -5000.0, 5000.0) {
        e.x = v;
    }
    if let Some(v) = num("y", -5000.0, 5000.0) {
        e.y = v;
    }
    if let Some(v) = num("w", MIN_ELEMENT_MM, 5000.0) {
        e.w = v;
    }
    if let Some(v) = num("h", MIN_ELEMENT_MM, 5000.0) {
        e.h = v;
    }
    if let Some(n) = new_name {
        e.name = n;
    }
    if let Some(v) = b(p, "visible") {
        e.visible = v;
    }
    if let Some(v) = b(p, "locked") {
        e.locked = v;
    }
    if let Some(v) = new_background {
        e.background = v;
    }
    if let Some(v) = new_shadow {
        e.shadow = v;
    }
    if let Some(v) = new_anchor {
        e.anchor = v;
    }
    // A legend's, colorbar's, table's or chart's ink (#2257); null gives it the default again.
    if p.get("color").is_some()
        && let Some(ink) = e.kind.ink_mut()
    {
        *ink = col;
    }
    // A colorbar turned keeps its size: its length and thickness swap, unless given.
    if let (ElementKind::Colorbar { orientation, .. }, Some((_, Some(o), ..))) = (&e.kind, &colorbar)
        && o != orientation
        && f(p, "w").is_none()
        && f(p, "h").is_none()
    {
        std::mem::swap(&mut e.w, &mut e.h);
    }
    if let Some(k) = restyled {
        e.kind = k;
    }
    // The turned line's box; an "x" or "y" in the same call still moves it.
    if let Some(((x, y, w, h), d, hd)) = new_line {
        (e.x, e.y, e.w, e.h) = (num("x", -5000.0, 5000.0).unwrap_or(x), num("y", -5000.0, 5000.0).unwrap_or(y), w, h);
        if let ElementKind::Line { dir, head, .. } = &mut e.kind {
            (*dir, *head) = (d, hd);
        }
    }
    if let Some(curve) = new_points
        && let ElementKind::Line { points, .. } = &mut e.kind
    {
        *points = curve.map_or_else(Vec::new, |(rect, across)| {
            (e.x, e.y, e.w, e.h) = rect;
            across
        });
    } else if let Some(((dx, dy, w, h), across)) = stretched
        && let ElementKind::Line { points, .. } = &mut e.kind
    {
        (e.x, e.y, e.w, e.h) = (e.x + dx, e.y + dy, w, h);
        *points = across;
    }
    if let Some(indicators) = new_indicator {
        e.kind.set_extent_indicators(indicators);
    }
    if let Some(on) = new_hidden
        && let ElementKind::MapFrame { hide_graticule, .. } = &mut e.kind
    {
        *hide_graticule = on;
    }
    if let Some(on) = new_numbers
        && let ElementKind::MapFrame { extent_numbers, .. } = &mut e.kind
    {
        *extent_numbers = on;
    }
    if let Some(list) = new_grid {
        e.kind.set_grid_list(list);
    }
    match &mut e.kind {
        ElementKind::Text {
            text,
            size,
            color,
            bold,
            italic,
            align,
            justify,
            letter_spacing,
            font,
            font_name,
            rotation: _,
            wrap,
            valign,
            line_spacing,
            case,
            halo,
            outline,
            fill,
            markup,
            ..
        } => {
            if let Some(m) = new_markup {
                *markup = m;
            }
            if let Some(h) = new_halo {
                *halo = h;
            }
            if let Some((o, f)) = new_outline_fill {
                (*outline, *fill) = (o, f);
            }
            if let Some(((i, (a, j), l), (f, n))) = new_text_style {
                (*italic, *align, *justify, *letter_spacing, *font, *font_name) = (i, a, j, l, f, n);
            }
            if let Some(w) = new_wrap {
                *wrap = w;
            }
            if let Some((v, l, c)) = new_block {
                (*valign, *line_spacing, *case) = (v, l, c);
            }
            if let Some(t) = new_text {
                *text = t;
            }
            if let Some(v) = num("size", *rustgis_map::graphics::FONT_SIZE.start(), *rustgis_map::graphics::FONT_SIZE.end()) {
                *size = v;
            }
            if let Some(c) = col {
                *color = c;
            }
            if let Some(v) = b(p, "bold") {
                *bold = v;
            }
            // Last, so the text is broken as it is now drawn: in its new size, face and width.
            if wrap_text {
                let face = rustgis_render::layout::TextFace {
                    bold: *bold,
                    italic: *italic,
                    serif: *font == FontFamily::Serif,
                    font_name: font_name.as_deref(),
                    letter_spacing: *letter_spacing,
                    aligned: *align != TextAlign::Left,
                };
                // Breaking between Thai words adds a character at each break. Text a break
                // would take past the most an element holds is refused, never cut short.
                let wrapped = rustgis_render::layout::wrap_text(text, e.w, *size, face);
                if wrapped.chars().count() > MAX_TEXT_CHARS {
                    wrapped_too_long = true;
                } else {
                    *text = wrapped;
                }
            }
        }
        ElementKind::Legend {
            title,
            all_classes,
            hide_other,
            show_no_data,
            exclude,
            layer_order,
            column_breaks,
            columns,
            labels,
            text_size,
            fit,
            show_layer_names,
            class_labels,
            hidden_classes,
            patches,
            headings,
            class_details,
            one_row,
            wrap_width,
            show_counts,
            subtitle,
            sizes,
            look,
            halo,
            ..
        } => {
            if let Some(h) = new_halo {
                *halo = h;
            }
            if let Some(lk) = new_look {
                **look = lk;
            }
            if let Some(new) = new_sizes {
                *sizes = new;
            }
            if let Some(text) = new_subtitle {
                *subtitle = text;
            }
            if let Some(shown) = new_counts {
                *show_counts = FeatureCounts::from_shown(shown);
            }
            if let Some(given) = new_class_labels {
                *class_labels = given;
            }
            if let Some(given) = new_patches {
                *patches = given;
            }
            if let Some(given) = new_hidden_classes {
                *hidden_classes = given;
            }
            if let Some(given) = new_class_details {
                *class_details = given;
            }
            if let Some(one) = new_one_row {
                *one_row = one;
            }
            if let Some(width) = new_wrap_width {
                *wrap_width = width;
            }
            if let Some(list) = new_headings {
                headings.list = list;
            }
            if let Some(names) = new_exclude {
                *exclude = names;
            }
            if let Some(names) = new_order {
                *layer_order = names;
            }
            if let Some(names) = new_breaks {
                *column_breaks = names;
            }
            if let Some(v) = new_fit {
                *fit = v;
            }
            if let Some(shown) = new_names {
                *show_layer_names = LayerNames::from_shown(shown);
            }
            if let Some(pt) = new_text_size {
                *text_size = pt;
            }
            if let Some(given) = new_labels {
                *labels = given;
            }
            if let Some(n) = new_columns {
                *columns = n;
            }
            if let Some(t) = new_title {
                *title = t;
            }
            if let Some(v) = b(p, "allClasses") {
                *all_classes = v;
            }
            if let Some(v) = b(p, "hideOther") {
                *hide_other = v;
            }
            if let Some(v) = b(p, "showNoData") {
                *show_no_data = v;
            }
        }
        ElementKind::Colorbar { layer, title, orientation, ticks: n, tick_side, reverse, text_size, decimals, .. } => {
            if let Some(v) = new_text_size {
                *text_size = v;
            }
            if let Some(v) = new_decimals {
                *decimals = v;
            }
            if let Some(t) = new_title {
                *title = t;
            }
            if let Some((new_layer, new_orientation, new_side, new_ticks)) = colorbar {
                if let Some(nl) = new_layer {
                    *layer = nl;
                }
                if let Some(o) = new_orientation {
                    *orientation = o;
                }
                if let Some(t) = new_side {
                    *tick_side = t;
                }
                if let Some(v) = new_ticks {
                    *n = v;
                }
            }
            if let Some(v) = b(p, "reverse") {
                *reverse = v;
            }
        }
        ElementKind::Bivariate(key) => {
            if let Some((new, _)) = &new_key {
                key.clone_from(new);
            }
        }
        ElementKind::MapFrame {
            map,
            center,
            scale,
            bearing,
            pitch,
            border_color,
            border_width,
            sections,
            exclude,
            frame_labels,
            shape,
            ..
        } => {
            if let Some(v) = new_shape {
                *shape = v;
            }
            if let Some((new, _)) = &new_sections {
                sections.clone_from(new);
            }
            if let Some((c, w)) = new_border {
                (*border_color, *border_width) = (c, w);
            }
            if let Some(m) = map_name {
                *map = m;
            }
            if let Some(names) = new_exclude {
                *exclude = names;
            }
            if let Some(chosen) = new_frame_labels {
                *frame_labels = chosen;
            }
            if let Some(v) = f(p, "bearing") {
                *bearing = rustgis_map::camera::normalize_bearing(v);
            }
            if let Some(v) = f(p, "pitch") {
                *pitch = rustgis_map::camera::normalize_pitch(v);
            }
            if let Some(v) = num("scale", rustgis_map::layout::MIN_FRAME_SCALE, rustgis_map::layout::MAX_FRAME_SCALE) {
                *scale = v;
            }
            if let Some(c) = new_center {
                *center = c;
            }
        }
        ElementKind::Table { rows, layer, fields, text_size, header, sort, descending, selected_only, in_frame_only, .. } => {
            if let Some(v) = new_rows {
                *rows = v;
            }
            if let Some((l, _)) = &checked {
                // Another layer's fields aren't this one's: they go unless new ones come.
                if !l.eq_ignore_ascii_case(layer) {
                    fields.clear();
                    *sort = None;
                }
                *layer = l.clone();
            }
            if let Some(v) = new_fields {
                *fields = v;
            }
            if let Some(v) = new_text_size {
                *text_size = v;
            }
            if let Some(v) = new_header {
                *header = v;
            }
            if let Some(v) = new_sort {
                *sort = v;
            }
            if let Some(v) = new_descending {
                *descending = v;
            }
            if let Some(v) = new_selected_only {
                *selected_only = v;
            }
            if let Some(v) = new_in_frame_only {
                *in_frame_only = v;
            }
        }
        ElementKind::Chart {
            field,
            layer,
            label,
            group,
            statistic,
            order,
            bars,
            other,
            orientation,
            values,
            decimals,
            title,
            bar_color,
            label_align,
            classes,
            stack,
            mirror,
            max,
            hide_labels,
            bar_outline,
            form,
            percent,
            field2,
            end_colors,
            end_names,
            min,
            ..
        } => {
            if let Some((l, f)) = &checked {
                *layer = l.clone();
                if let Some(f) = f {
                    *field = f.clone();
                }
            }
            if let Some(o) = new_chart {
                (*label, *group, *statistic, *order, *bars, *other) = (o.label, o.group, o.statistic, o.order, o.bars, o.other);
                (*orientation, *values, *decimals, *title, *bar_color, *label_align) =
                    (o.orientation, o.values, o.decimals, o.title, o.bar_color, o.label_align);
                (*classes, *stack) = (o.classes, o.stack);
                (*mirror, *max, *hide_labels, *bar_outline, *form, *percent) =
                    (o.mirror, o.max, o.hide_labels, o.bar_outline, o.form, o.percent);
                (*field2, *end_colors, *end_names, *min) = (o.field2, o.end_colors, o.end_names, o.min);
            }
            if let Some(f) = chart_field {
                *field = f;
            }
        }
        ElementKind::Picture { image, source, clip, radius } => {
            if let Some(g) = new_picture {
                (*image, *source) = (g.image, g.source);
            }
            if let Some(c) = new_clip {
                (*clip, *radius) = c;
            }
        }
        _ => {}
    }
    if wrapped_too_long {
        if let Some(before) = unwrapped {
            *e = before;
        }
        return Err(format!("the text broken into lines is longer than the {MAX_TEXT_CHARS} characters a text holds: nothing was changed"));
    }
    // Told what it leaves out, or whether it lists every class, it says again which rasters it
    // can't key.
    let excluding =
        matches!(&e.kind, ElementKind::Legend { .. }) && (p.get("exclude").is_some_and(|v| !v.is_null()) || b(p, "allClasses").is_some());
    // A legend with headings says what they name that it doesn't show (#5196) when what it lists
    // changes; a move or a change of its look builds no rows.
    let headed = matches!(&e.kind, ElementKind::Legend { headings, .. } if !headings.is_empty())
        && LEGEND_LISTS_KEYS.iter().any(|k| p.get(*k).is_some());
    // `null` included: it gives a text size or the header back.
    let tells_table_fit = TABLE_FIT_KEYS.iter().any(|k| p.get(*k).is_some());
    let grid_keys = [GRID_OPTION_KEYS, &["index"]].concat();
    for (key, name, known) in [
        ("extentIndicator", "layout.update extentIndicator", UPDATE_INDICATOR_KEYS),
        ("border", "layout.update border", OUTLINE_STYLE_KEYS),
        ("grid", "layout.update grid", grid_keys.as_slice()),
        ("barOutline", "layout.update barOutline", OUTLINE_STYLE_KEYS),
    ] {
        if let Some(v) = p.get(key)
            && let Some(said) = nested_ignored_keys(name, v, known)
        {
            s.warn(said);
        }
    }
    if shadow_taken {
        s.notify(SHADOW_TAKEN_WITH_BACKGROUND, false);
    }
    if unremembered {
        s.notify(picture_unremembered(), false);
    }
    if forgotten {
        s.notify(PICTURE_FORGOTTEN, false);
    }
    for said in [fields_dropped, sort_dropped].into_iter().flatten() {
        s.notify(said, false);
    }
    if tells_legend_fit(s, li, id, p, false) {
        say_legend_fit(s, li, id);
    } else if headed {
        say_legend_headings(s, li, id);
    }
    if excluding {
        say_raster_keys(s, li, id);
    }
    if tells_table_fit {
        say_table_cut(s, li, id);
    }
    // A chart told what to draw, or coloured by classes, says what it leaves out of it.
    // Given a maximum or a minimum, it says the bars past it.
    if let Some(said) = chart_unread {
        s.notify(said, false);
    }
    // Drawn in another form, it says what that form leaves out (#2860).
    if !chart_said.is_empty()
        || ((checked.is_some()
            || gives_chart_data(p)
            || b(p, "classes") == Some(true)
            || ["max", "min", "form"].iter().any(|k| gives(p, k))
            || range_limit_let_go(s, li, id, p))
            && is_chart(s, li, id))
    {
        for said in chart_said {
            s.warn(said);
        }
        say_chart_losses(s, li, id);
    } else if (gives(p, "w") || gives(p, "h") || CHART_ROOM_KEYS.iter().any(|k| p.get(*k).is_some())) && is_chart(s, li, id) {
        // Resized, retitled (`null` too, its given title back), turned or given values, it says
        // only whether its bars still have room.
        say_chart_crowded(s, li, id);
    }
    if named_colorbar {
        say_colorbar_classes_off(s, li, id);
    }
    if let Some((_, dropped)) = &new_key {
        if let Some(said) = dropped {
            s.say_warning(crate::data::loss::Note::loss(crate::data::loss::LossCode::DroppedReference, said.clone()));
        }
        if changes_bivariate(p) {
            say_bivariate(s, li, id, p);
        }
    }
    if emptied_colorbar {
        let frame = s.project.layouts.get(li).and_then(|l| match l.element(id).map(|e| &e.kind) {
            Some(ElementKind::Colorbar { frame, layer: None, .. }) => Some(*frame),
            _ => None,
        });
        if let Some(said) = frame.and_then(|frame| colorbar_without_raster(s, li, frame)) {
            s.warn(said);
        }
    }
    if let Some(text) = p.get("grid").and_then(|grid| grid.get("crs")).and_then(Value::as_str) {
        crate::cmd::say_crs_note(s, text);
    }
    if let Some(text) = cleared {
        s.notify_loss(rustgis_data::loss::LossCode::ChangedGridTypeStep, text);
    }
    // Its frame drawn at another scale or width, or the text under its bar changed: a
    // publication's scale bar box measured again.
    let given = |keys: &[&str]| keys.iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null()));
    // A box moved on an element that follows a place on its frame's map changes nothing it draws
    // (#3925): said, so the move isn't taken as applied.
    if given(&["x", "y"]) && s.project.layouts.get(li).and_then(|l| l.element(id)).is_some_and(|e| e.anchor.is_some()) {
        s.warn(format!(
            "layout.update: element {id} is anchored to a place on its frame's map, so \"x\" and \"y\" don't move it; change its \"anchor\", or set it to null"
        ));
    }
    let refit = basis.filter(|basis| {
        // Anything that changes the bar's labels or their room, a text size or unit label given
        // back (`null`) included.
        let restyled = id == basis.bar_id && BAR_FIT_KEYS.iter().any(|k| p.get(*k).is_some());
        // Its frame's centre and map fill the text's tokens and set the bar's ground too.
        (id == basis.frame && given(&["scale", "w", "center", "map"]))
            || (id == basis.text_id && given(&["text", "size", "bold", "case", "markup"]))
            || restyled
    });
    // A map frame drawn at another view: its scale bars' lengths and labels change (#2581).
    let frame_view = given(&["scale", "center", "bearing", "pitch", "map"])
        && s.project.layouts.get(li).and_then(|l| l.element(id)).is_some_and(|e| matches!(e.kind, ElementKind::MapFrame { .. }));
    if frame_view {
        frame_view_changed(s, li, id, refit.as_ref());
    } else if let Some(basis) = &refit {
        refit_scale_box(s, li, basis);
    }
    // After the scale box is refitted: a text is measured in the box it is saved with, and a text
    // or scale bar moved, whose ink can then run off the page, too.
    // A legend's title or subtitle too: its lines may not fit the box they are wrapped to (#3129).
    if shown
        || TEXT_FIT_KEYS.iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null()))
        || BAR_FIT_KEYS.iter().any(|k| p.get(*k).is_some())
        || given(&["title", "subtitle"])
        || (new_key.is_some() && changes_bivariate(p))
        // `null` too, which gives the title its own type back.
        || (is_legend && p.get("titleType").is_some())
    {
        say_text_fit(s, li, id, true);
    } else if given(&["x", "y", "rotation", "valign"]) || p.get("anchor").is_some() || outline_reaches {
        // A move, a turn or a block alignment changes no line a text breaks into, but can take its
        // ink past the page's edge (#2703); a scale bar's labels move with it (#2581). An anchor,
        // given or taken away with `null`, moves where the page draws it (#3925). A text's wider
        // outline reaches further past its letters (#3459).
        say_text_fit(s, li, id, false);
    }
    super::text::say_justify_unwrapped(s, li, id, p);
    super::text::say_marks_unread(s, li, id, p);
    say_fit_unread(s, li, id, p);
    if p.get("text").is_some_and(Value::is_string) {
        say_text_statistics(s, li, id);
    }
    // The first frame's map decides every text's figures (#2853): another map, which may lack a
    // layer or a field, says what the layout's texts lose.
    if given(&["map"])
        && s.project.layouts.get(li).is_some_and(|l| l.first_frame() == Some(id))
        && !same_map(first_frame_map(s, li).as_deref(), map_before.as_deref())
    {
        say_layout_text_statistics(s, li);
    }
    // A centre the frame's map can't place (a pole on Web Mercator) is said (#2684).
    if new_center.is_some() || given(&["map"]) {
        let said = s.project.layouts.get(li).and_then(|l| {
            unplaced_notice(
                std::slice::from_ref(&l.name),
                &unplaced_center(&s.project.maps, l, id).map(|(n, lat)| (None, n, lat)).into_iter().collect::<Vec<_>>(),
            )
        });
        if let Some(said) = said {
            s.notify(said, false);
        }
    }
    if let Some((_, Some(name))) = &new_sections {
        say_section_not_drawn(s, li, id, name);
    }
    // A frame moved or resized takes its profiles with it, and a section line renamed its
    // profiles (#2863).
    if let Some(l) = s.project.layouts.get_mut(li) {
        if let (Some((_, Some(new))), Some(old)) = (&new_sections, p.get("section").and_then(|v| ps(v, "name"))) {
            profiles_follow_section(l, id, old.trim(), new);
        }
        l.fit_profiles();
    }
    // The element keeps its own notice, which says how far past which edge; its frame's profiles
    // and the elements anchored to it are said in one (#4013).
    // Compared with before even when its ink comes to show: a background already past the edge
    // isn't told again, and an element hidden before has nothing to compare with.
    if let Some(own) = off_page_changed(s, li, id, off_before.as_ref()) {
        s.warn(rustgis_render::layout::element_off_page_notice(&own));
    }
    let mut off = Vec::new();
    for pid in frame_profiles(s, li, id) {
        let before = profiles_before.iter().find(|(p, _)| *p == pid).and_then(|(_, o)| o.as_ref());
        off.extend(off_page_changed(s, li, pid, before));
    }
    for ((_, before), (_, now)) in anchored_before.iter().zip(anchored_off_pages(s, li, &anchored_ids)) {
        off.extend(now.filter(|o| !before.as_ref().is_some_and(|b| same_off_page(o, b))));
    }
    say_off_pages(s, &off);
    // A frame given a layer's polygons as its shape, or another map, says when they can't shape
    // it (#3457).
    if gives(p, "shape") || gives(p, "map") {
        super::frame::say_frame_shape(s, li, id);
    }
    say_text_fits(s, li, &anchored_ids, false);
    say_held(s, "Element Properties", held);
    say_svg_arrow_keys_ignored(s, li, id, p, "Element Properties");
    if let Some(w) = font_told {
        return Ok(json!({"warning": w}));
    }
    Ok(Value::Null)
}

/// The fields a table is given, read against the layer it will show (`checked`'s, which
/// [`checked_update`] gives whenever fields come); `None` for another element or when none come.
fn table_update(
    s: &Session,
    p: &Value,
    li: usize,
    id: u32,
    checked: Option<&(String, Option<String>)>,
) -> Result<Option<Vec<String>>, String> {
    let Some(l) = s.project.layouts.get(li) else { return Ok(None) };
    let Some(ElementKind::Table { frame, layer: shown, fields, .. }) = l.element(id).map(|e| &e.kind) else { return Ok(None) };
    let Some(names) = table_fields(p)? else { return Ok(None) };
    let Some((layer, _)) = checked else { return Err("fields need the table's layer".into()) };
    // Another layer's fields aren't held for this one.
    let held: &[String] = if layer.eq_ignore_ascii_case(shown) { fields } else { &[] };
    Ok(Some(table_columns(frame_dataset(s, l, *frame, layer).ok_or("no such layer")?, &names, held)?))
}

/// The sort a table is given, read against the layer it will show: `Some(None)` takes it away.
fn table_sort_update(
    s: &Session,
    p: &Value,
    li: usize,
    id: u32,
    checked: Option<&(String, Option<String>)>,
) -> Result<Option<Option<String>>, String> {
    let Some(l) = s.project.layouts.get(li) else { return Ok(None) };
    let Some(ElementKind::Table { frame, layer: shown, sort, .. }) = l.element(id).map(|e| &e.kind) else { return Ok(None) };
    if p.get("sort").is_some_and(Value::is_null) {
        return Ok(Some(None));
    }
    let Some(name) = given_name(p, "sort", "a field's name")? else { return Ok(None) };
    let Some((layer, _)) = checked else { return Err("sort needs the table's layer".into()) };
    // Another layer's sort field isn't held for this one.
    let held = sort.as_deref().filter(|_| layer.eq_ignore_ascii_case(shown));
    Ok(Some(Some(table_sort(frame_dataset(s, l, *frame, layer).ok_or("no such layer")?, name, held)?)))
}

/// Validates a table/chart's effective layer and field before mutation; input binding uses this same choice.
pub(in crate::cmd::layout) fn checked_update(
    input: &impl crate::cmd::InputSource,
    p: &Value,
    li: usize,
    id: u32,
) -> Result<Option<(String, Option<String>)>, String> {
    let context = input.input_context();
    let s = &context;
    Ok({
        let l = s.project.layouts.get(li).ok_or("no layout")?;
        let e = l.element(id).ok_or_else(|| format!("no element {id}"))?;
        let new_layer = match &e.kind {
            ElementKind::Table { .. } | ElementKind::Chart { .. } => p.get("layer").is_some_and(|v| !v.is_null()),
            _ => false,
        };
        let new_field = match &e.kind {
            ElementKind::Chart { .. } => given_name(p, "field", "a field's name")?,
            _ => ps(p, "field"),
        };
        // A table's fields and sort are read against its layer, so they bind it too.
        let columns = matches!(e.kind, ElementKind::Table { .. }) && (gives(p, "fields") || gives(p, "sort"));
        match (&e.kind, new_layer, new_field) {
            (ElementKind::Table { frame, layer, .. } | ElementKind::Chart { frame, layer, .. }, nl, nf)
                if nl || nf.is_some() || columns =>
            {
                let map = match l.element(*frame).map(|f| &f.kind) {
                    Some(ElementKind::MapFrame { map, .. }) => map.clone(),
                    _ => return Err("the element's map frame is gone".into()),
                };
                let m = s.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(&map)).ok_or_else(|| format!("no map '{map}'"))?;
                let nl = if nl { given_layer_in(m, p, "a feature layer's name")? } else { None };
                let target = m
                    .layer_by_name(nl.unwrap_or(layer))
                    .filter(|l| !l.is_raster())
                    .ok_or_else(|| format!("no feature layer '{}' in {map}", nl.unwrap_or(layer)))?;
                // A chart that groups and counts (or is told to) charts any field; the others a
                // number.
                let count = match ps(p, "statistic") {
                    Some(st) => StatKind::from_code(st) == Some(StatKind::Count),
                    None => matches!(e.kind, ElementKind::Chart { statistic: StatKind::Count, .. }),
                } && match p.get("group").filter(|v| !v.is_null()) {
                    Some(g) => g.as_str().is_some_and(|g| !g.trim().is_empty()),
                    None => matches!(e.kind, ElementKind::Chart { group: Some(_), .. }),
                };
                // Only charts have a field.
                let field = match nf.filter(|_| matches!(e.kind, ElementKind::Chart { .. })) {
                    Some(fl) => Some(
                        target
                            .dataset
                            .field_index(fl)
                            .and_then(|i| target.dataset.fields.get(i))
                            .filter(|f| count || f.ty.is_numeric())
                            .map(|f| f.name.clone())
                            .ok_or_else(|| format!("no numeric field '{fl}' in {}", target.name))?,
                    ),
                    // A chart moved to another layer keeps its field only if that layer has it as a
                    // number (any field, counting); otherwise it charts the layer's first numeric field,
                    // or, counting a layer without one, its first field.
                    None => match &e.kind {
                        ElementKind::Chart { field, .. } if nl.is_some() => {
                            let numeric = |f: &&rustgis_data::Field| count || f.ty.is_numeric();
                            let keep = target.dataset.field_index(field).and_then(|i| target.dataset.fields.get(i)).filter(numeric);
                            let f = keep
                                .or_else(|| target.dataset.fields.iter().find(|f| f.ty.is_numeric()))
                                .or_else(|| target.dataset.fields.first().filter(|_| count))
                                .ok_or_else(|| format!("{} has no numeric field to chart", target.name))?;
                            Some(f.name.clone())
                        }
                        _ => None,
                    },
                };
                Some((target.name.clone(), field))
            }
            _ => None,
        }
    })
}

/// How each of the elements `ids` of the layout `li` runs off the page where it is drawn, from one
/// placement of the layout for all of them (#3925).
fn anchored_off_pages(s: &Session, li: usize, ids: &[u32]) -> Vec<(u32, Option<rustgis_render::layout::OffPage>)> {
    let Some(l) = s.project.layouts.get(li).filter(|_| !ids.is_empty()) else { return Vec::new() };
    let off = rustgis_render::layout::elements_off_page_placed(l, &s.project.maps);
    ids.iter().map(|id| (*id, off.iter().find(|o| o.id == *id).cloned())).collect()
}

/// The elements anchored to the frame `id` of the layout `li` (#3925): none when it isn't a frame.
fn frame_anchored(s: &Session, li: usize, id: u32) -> Vec<u32> {
    s.project
        .layouts
        .get(li)
        .map_or_else(Vec::new, |l| l.elements.iter().filter(|e| e.anchor.is_some_and(|a| a.frame == id)).map(|e| e.id).collect())
}

/// The profiles that follow the frame `id` of the layout `li` (#2863): none when it isn't a frame.
fn frame_profiles(s: &Session, li: usize, id: u32) -> Vec<u32> {
    s.project.layouts.get(li).map_or_else(Vec::new, |l| {
        l.elements.iter().filter(|e| matches!(&e.kind, ElementKind::Profile(pr) if pr.frame == id)).map(|e| e.id).collect()
    })
}
