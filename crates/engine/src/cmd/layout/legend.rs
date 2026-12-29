//! Legends and colorbars.

use super::*;

pub(in crate::cmd::layout) const ONLY_LEGEND_COLUMNS: &str = "only legends have columns";
/// A legend's layer names given to another element.
pub(in crate::cmd::layout) const ONLY_LEGEND_NAMES: &str = "only legends take showLayerNames";
pub(in crate::cmd::layout) const ONLY_LEGEND_COUNTS: &str = "only legends take showCounts";
/// A legend's order of layers given to another element.
pub(in crate::cmd::layout) const ONLY_LEGEND_ORDER: &str = "only legends take layerOrder";
/// The layers a legend starts its columns at, given to another element.
pub(in crate::cmd::layout) const ONLY_LEGEND_BREAKS: &str = "only legends take columnBreaks";
/// A fit given to an element that is neither a legend nor a scale bar, each of which reads `fit`
/// as its own.
pub(in crate::cmd::layout) const ONLY_FIT: &str = "only legends take fit";
/// Refuse the optional no-data key on an element that cannot display it.
pub(in crate::cmd::layout) const ONLY_LEGEND_NO_DATA: &str = "only legends take showNoData";
pub(in crate::cmd::layout) const ONLY_LEGEND_LABELS: &str = "only legends label layers";

/// A box sized to its content, less the padding again, can come out a rounding error short of it:
/// that still fits.
pub(in crate::cmd::layout) const LEGEND_FIT_MM: f64 = 1e-6;

/// Whether a legend's rows `(w, h)` in mm are wider and taller than their room: none are when it
/// has no rows, in a box shorter than its title too.
pub(in crate::cmd::layout) fn overflows((w, h): (f64, f64), (room_w, room_h): (f64, f64)) -> (bool, bool) {
    (h > 0.0 && w > room_w + LEGEND_FIT_MM, h > 0.0 && h > room_h + LEGEND_FIT_MM)
}

/// What a legend drawn in `columns` columns loses in its box when its rows are `too_wide` or
/// `too_tall` for it, each said once. A manual legend says it as it always has; a fit that still
/// leaves them out says what it tried: the smallest text, the most columns its box takes across,
/// or both. One column that is only too narrow leaves nothing out: a long label is drawn past the
/// box, and that is said.
pub(in crate::cmd::layout) fn legend_fit_warnings(fit: LegendFit, columns: usize, (too_wide, too_tall): (bool, bool)) -> Vec<String> {
    let smallest = LAYOUT_TEXT_SIZE.start();
    let across = if columns == 1 { "one column".to_string() } else { format!("{columns} columns") };
    let even = match fit.kept() {
        LegendFit::AdjustSize => format!(" even with its text shrunk to {smallest} points"),
        LegendFit::AdjustColumns => format!(" even in {across}"),
        LegendFit::AdjustColumnsAndSize => format!(" even in {across} with its text shrunk to {smallest} points"),
        LegendFit::Manual | LegendFit::Invalid => String::new(),
    };
    let mut said = Vec::new();
    if columns > 1 {
        // Its columns close up rather than leave one out.
        if too_wide {
            said.push(format!(
                "the legend's columns are wider than its box{even}: they close up, long labels run into the next, and the last column's past the box"
            ));
        }
        if too_tall {
            said.push(format!("the legend lists more than fits its box{even}: its last rows are left out"));
        }
    } else if too_tall {
        said.push(format!("the legend lists more than fits its box{even}: its last rows or the ends of long labels are left out"));
    } else if too_wide {
        said.push(format!("the legend lists more than fits its box's width{even}: the ends of long labels run past it"));
    }
    said
}

/// What a legend of `map` can't key, or keys only in part, for the rasters it shows by classes
/// (#1679), those `exclude` leaves out aside: one warning a kind, with how many and their names.
/// A colour table over more values than a legend can list (over 256, or not whole numbers) gives
/// no class and no key; classes taken from an overview's statistics (a COG read in place), or from
/// a sample of a large raster under a mask, can miss a rare one the map draws, unless
/// `all_classes` lists every class of the renderer.
pub(in crate::cmd::layout) fn raster_key_notices(map: &Map, exclude: &[String], all_classes: bool) -> Vec<String> {
    let shown: Vec<(&str, &rustgis_map::RasterLayer)> = map
        .layers
        .iter()
        .filter(|l| map.shows(l) && !exclude.iter().any(|n| n.eq_ignore_ascii_case(&l.name)))
        .filter_map(|l| Some((l.name.as_str(), l.raster.as_ref()?)))
        .collect();
    let names = |kind: &dyn Fn(&rustgis_map::RasterLayer) -> bool| -> Vec<&str> {
        shown.iter().filter(|(_, r)| kind(r)).map(|(n, _)| *n).collect()
    };
    let unlisted = names(&rustgis_map::RasterLayer::classes_unknown);
    let reduced = names(&|r| r.classes_from_overview(all_classes));
    let sampled = names(&|r| r.classes_from_sample(all_classes));
    let mut said = Vec::new();
    if !unlisted.is_empty() {
        said.push(format!(
            "{} raster(s) drawn by a colour table over more values than a legend can list (over 256, or not whole numbers) have no key in the legend: {}",
            unlisted.len(),
            unlisted.join(", ")
        ));
    }
    if !reduced.is_empty() {
        said.push(format!(
            "{} raster(s) drawn by classes were read through an overview, so the legend lists the classes found there and may miss a rare one the map draws: {}",
            reduced.len(),
            reduced.join(", ")
        ));
    }
    if !sampled.is_empty() {
        said.push(format!(
            "{} raster(s) drawn by classes under a mask have more cells than their masked statistics read, so the legend lists the classes of a sample and may miss a rare one the map draws: {}",
            sampled.len(),
            sampled.join(", ")
        ));
    }
    said
}

/// Says, a kind once, what the legend `id` of the layout `li` can't key ([`raster_key_notices`]),
/// as `layout.publication` does for its own: for a legend added, or told what it leaves out or
/// whether it lists every class.
pub(in crate::cmd::layout) fn say_raster_keys(s: &mut Session, li: usize, id: u32) {
    let Some(l) = s.project.layouts.get(li) else { return };
    let Some(ElementKind::Legend { frame, exclude, all_classes, .. }) = l.element(id).map(|e| &e.kind) else { return };
    let Some(ElementKind::MapFrame { map, .. }) = l.element(*frame).map(|f| &f.kind) else { return };
    let said = s.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(map)).map(|m| raster_key_notices(m, exclude, *all_classes));
    for said in said.unwrap_or_default() {
        s.warn(said);
    }
}

/// Whether the legend `id` of the layout `li`, `added` or updated with `p`, says what it loses in its
/// box (#2581): the one rule `layout.addElement` and `layout.update` both take. Told when it is given
/// what sets what it needs of its box (its columns, its missing-value row, its fit, its layer names,
/// its title or subtitle, its look, or its text size, `null` included, which gives the default back)
/// or labels (text chosen for the box), and when it is added or its box or what it lists changes. A
/// move changes neither. For a legend of one column, set by hand at the usual text size, those last
/// don't tell it when its frame shows a layer read in place, which telling reads whole: its export
/// says it.
pub(in crate::cmd::layout) fn tells_legend_fit(s: &Session, li: usize, id: u32, p: &Value, added: bool) -> bool {
    let Some(l) = s.project.layouts.get(li) else { return false };
    let Some(ElementKind::Legend { frame, columns, column_breaks, text_size, fit, .. }) = l.element(id).map(|e| &e.kind) else {
        return false;
    };
    let given = |k: &str| p.get(k).is_some_and(|v| !v.is_null());
    ["columns", "showNoData", "labels", "classLabels", "hiddenClasses", "fit", "showLayerNames", "showCounts", "title", "subtitle", "sizes"]
        .iter()
        .any(|k| given(k))
        || p.get("textSize").is_some()
        || given("columnBreaks")
        || (added || ["w", "h", "allClasses", "hideOther", "exclude", "layerOrder"].iter().any(|k| given(k)))
            && (*columns > 1
                || !column_breaks.is_empty()
                || *text_size != rustgis_map::layout::LEGEND_TEXT_PT
                || fit.kept() != LegendFit::Manual
                || !shows_layer_in_place(s, l, *frame))
}

/// Whether the frame `frame` of `l` shows a map with a layer read in place in chunks, which a
/// legend's rows are found by reading whole.
fn shows_layer_in_place(s: &Session, l: &rustgis_map::layout::Layout, frame: u32) -> bool {
    let Some(ElementKind::MapFrame { map, .. }) = l.element(frame).map(|f| &f.kind) else { return false };
    s.project
        .maps
        .iter()
        .find(|m| m.name.eq_ignore_ascii_case(map))
        .is_some_and(|m| m.layers.iter().any(|layer| layer.source.as_ref().and_then(|src| src.chunk_source()).is_some()))
}

/// Says what a legend loses in its box, as `layout.publication` does for its own, or that it can't
/// tell. A manual legend is measured in its own columns at its own size; a fitted one by the
/// drawing's own fit ([`crate::render::layout::legend_fitted_mm`]), in the room its title leaves,
/// so it says nothing when the page draws it whole and what it tried when it can't.
///
/// It runs on the UI thread, within the `layout.addElement` or `layout.update` that changed the
/// legend: a notice belongs to that command's run. It fetches no legend picture, as the commands that
/// say it don't declare the network: one not held yet isn't measured.
pub(in crate::cmd::layout) fn say_legend_fit(s: &mut Session, li: usize, id: u32) {
    crate::render::layout::held_pictures(|| say_legend_held(s, li, id));
}

fn say_legend_held(s: &mut Session, li: usize, id: u32) {
    let Some(l) = s.project.layouts.get(li) else { return };
    let Some(e) = l.element(id) else { return };
    let ElementKind::Legend {
        frame,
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
        show_counts,
        subtitle,
        sizes,
        look,
        ..
    } = &e.kind
    else {
        return;
    };
    let look = (**look).clone();
    let shown = match l.element(*frame).map(|f| &f.kind) {
        Some(ElementKind::MapFrame { map, center, scale, .. }) => Some((map.clone(), *center, *scale)),
        _ => None,
    };
    let room = (e.w, e.h - crate::render::layout::legend_head_mm(title, subtitle, *text_size, &look));
    let (all_classes, hide_other, show_no_data, exclude, columns, labels, text_size) =
        (*all_classes, *hide_other, *show_no_data, exclude.clone(), *columns, labels.clone(), *text_size);
    let (fit, layer_names, class_labels, hidden_classes) =
        (fit.kept(), show_layer_names.shown(), class_labels.clone(), hidden_classes.clone());
    let show_counts = show_counts.shown();
    let layer_order = layer_order.clone();
    let column_breaks = column_breaks.clone();
    let sizes = *sizes;
    let found = shown
        .and_then(|(name, center, scale)| Some((s.project.maps.iter_mut().find(|m| m.name.eq_ignore_ascii_case(&name))?, center, scale)));
    let Some((map, center, scale)) = found else {
        s.warn("the legend's frame shows no map of this project, so the legend lists nothing");
        return;
    };
    let at = crate::render::layout::frame_render_scale(map, center, scale);
    let asked = crate::render::layout::LegendAsked {
        all_classes,
        hide_other,
        show_no_data,
        layer_names,
        text_size,
        exclude: &exclude,
        layer_order: &layer_order,
        column_breaks: &column_breaks,
        labels: &labels,
        class_labels: &class_labels,
        hidden_classes: &hidden_classes,
        show_counts,
        sizes,
        look: &look,
    };
    // Broken into columns, how many it draws is the drawing's to say.
    let measured = if fit == LegendFit::Manual && column_breaks.is_empty() {
        let n = rustgis_map::layout::legend_columns_in_range(columns);
        crate::render::layout::legend_size_asked_mm(map, at, &asked, n).map(|size| (n, overflows(size, room)))
    } else {
        crate::render::layout::legend_fitted_mm(map, at, &asked, (columns, fit), room).map(|f| (f.columns, (f.too_wide, f.too_tall)))
    };
    let Some((drawn, verdict)) = measured else {
        s.warn("a layer's source couldn't be read through, so the legend's fit in its box wasn't checked; exporting says why");
        return;
    };
    for said in legend_fit_warnings(fit, drawn, verdict) {
        s.warn(said);
    }
}

/// The legend names one unfitted-legends notice joins, in bytes: each name carries its rows-left-out
/// detail, so ten long-named legends would pass the 8 KiB a notice shows before it is cut (and the
/// 16 KiB past which it is omitted whole). The rest are counted, as a legend's own groups are.
const NOTICE_NAMES_BYTES: usize = 4 * 1024;

/// Says what the legends an export drew lose in their boxes
/// ([`rustgis_render::layout::unfitted_legends`]), in the words setting them gave
/// ([`legend_fit_warnings`]), as a loss where rows are left out: a legend can stop fitting after it
/// is set, as when a layer is added to its map. One notice a reason, with how many legends it is
/// true of and which, by name (shortened, as [`crate::project::short_name`] does) and id, the first
/// ten that fit [`NOTICE_NAMES_BYTES`], as a scale bar's notices count theirs; a legend that left
/// rows out also says how many, and of which layer ([`dropped_rows_said`], #5508).
pub(in crate::cmd::layout) fn say_unfitted_legends(s: &mut Session, unfitted: &[rustgis_render::layout::UnfittedLegend]) {
    let listed: Vec<_> = unfitted.iter().map(|l| (None, l.clone())).collect();
    say_unfitted_legends_in(s, &listed);
}

/// [`say_unfitted_legends`] of legends each in the layout it names (by its index and name), when
/// one does: a report draws several layouts, whose legends' ids can be the same, and names each
/// legend's layout (shortened as its name is), `"Legend" (3) in "Atlas"`. A legend is the same
/// legend by its layout's index and its id: listed again (another page of a series), it is named and
/// counted once under each reason.
pub(in crate::cmd) fn say_unfitted_legends_in(
    s: &mut Session,
    unfitted: &[(Option<(usize, String)>, rustgis_render::layout::UnfittedLegend)],
) {
    // Each reason, in the order first met, and whether it left rows out, with the legends it is
    // true of, each once.
    let mut said: Vec<(String, bool, Vec<((Option<usize>, u32), String)>)> = Vec::new();
    for (layout, l) in unfitted {
        let mut named = format!("\"{}\" ({})", crate::project::short_name(&l.name), l.id);
        if let Some((_, layout)) = layout {
            named.push_str(&format!(" in \"{}\"", crate::project::short_name(layout)));
        }
        let legend = (layout.as_ref().map(|(li, _)| *li), l.id);
        // Rows left out are what a legend too tall says; one too wide draws them all.
        let left_out = legend_fit_warnings(l.fit, l.columns, (false, l.too_tall));
        for reason in legend_fit_warnings(l.fit, l.columns, (l.too_wide, l.too_tall)) {
            let cut = left_out.contains(&reason);
            // The rows it left out, counted by layer, as its name says them (#5508).
            let named = if cut {
                let rows = dropped_rows_said(&l.left_out);
                if rows.is_empty() { named.clone() } else { format!("{named} [{rows}]") }
            } else {
                named.clone()
            };
            match said.iter_mut().find(|(r, ..)| *r == reason) {
                Some((.., legends)) if legends.iter().any(|(at, _)| *at == legend) => {}
                Some((.., legends)) => legends.push((legend, named)),
                None => said.push((reason, cut, vec![(legend, named)])),
            }
        }
    }
    for (reason, cut, legends) in said {
        let n = legends.len();
        // The names listed stay within what a notice can show: it is cut at 8 KiB and omitted
        // whole past 16 KiB, so the join stops at a byte budget and counts the rest, as the
        // rows' groups do.
        let mut names = String::new();
        let mut shown = 0;
        for (_, named) in legends.iter().take(10) {
            if shown > 0 && names.len() + named.len() + 2 > NOTICE_NAMES_BYTES {
                break;
            }
            if shown > 0 {
                names.push_str(", ");
            }
            names.push_str(named);
            shown += 1;
        }
        if n > shown {
            names.push_str(&format!(" and {} more", n - shown));
        }
        let notice = if n == 1 { format!("Legend {names}: {reason}") } else { format!("{n} legends ({names}): {reason}") };
        if cut {
            s.notify_loss(rustgis_data::loss::LossCode::ChangedCut, notice.into());
        } else {
            s.warn(notice);
        }
    }
}

/// What the rows a legend left out say of themselves (#5508): how many, and of which layer,
/// in the order first met — `85 rows of "zones"` or `85 rows: 60 of "zones", 25 rows`.
fn dropped_rows_said(left_out: &[(String, usize)]) -> String {
    let total: usize = left_out.iter().map(|(_, n)| *n).sum();
    if total == 0 {
        return String::new();
    }
    let rows = |n: usize| if n == 1 { "1 row".to_string() } else { format!("{n} rows") };
    // Nothing for a layer without a name.
    let of = |name: &str| if name.is_empty() { String::new() } else { format!(" of \"{}\"", crate::project::short_name(name)) };
    if let [(owner, n)] = left_out {
        return format!("{}{}", rows(*n), of(owner));
    }
    let mut parts: Vec<String> = left_out
        .iter()
        .take(10)
        .map(|(owner, n)| {
            let of = of(owner);
            if of.is_empty() { rows(*n) } else { format!("{n}{of}") }
        })
        .collect();
    if left_out.len() > 10 {
        parts.push(format!("and {} more layers", left_out.len() - 10));
    }
    format!("{}: {}", rows(total), parts.join(", "))
}

/// What a scale bar is given that changes its labels (#2581): its text size (`null` included, which
/// gives the default back), its units and divisions, which change what they say, and its details,
/// which change its rows, its labels and the room they have (`null` included: a unit label given
/// back is its abbreviation again).
pub(in crate::cmd::layout) const BAR_FIT_KEYS: [&str; 10] =
    ["textSize", "units", "divisions", "subdivisions", "division", "unitLabel", "unitText", "unitPlace", "numbers", "barHeight"];

/// The `"columns"` a legend is given, refused outside 1 to [`MAX_LEGEND_COLUMNS`]: the one reader
/// the commands and the `layout-legend-fit` capability check share.
pub(crate) fn legend_columns_param(p: &Value) -> Result<Option<usize>, String> {
    let Some(v) = p.get("columns").filter(|v| !v.is_null()) else { return Ok(None) };
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| (1..=MAX_LEGEND_COLUMNS).contains(n))
        .map(Some)
        .ok_or_else(|| format!("columns is a whole number from 1 to {MAX_LEGEND_COLUMNS}"))
}

/// The `"fit"` a legend is given, by name in any case: the one reader the commands and the
/// `layout-legend-fit` capability check share. A scale bar reads its own `fit` (`restyle`).
pub(crate) fn legend_fit_param(p: &Value) -> Result<Option<LegendFit>, String> {
    given_choice(p, "fit", LegendFit::from_name, "manual, adjustSize, adjustColumns or adjustColumnsAndSize")
}

/// The `"showLayerNames"` a legend is given, `true` or `false` only (`null` is not given): the one
/// reader the commands and the `layout-legend-fit` capability check share.
pub(crate) fn legend_names_param(p: &Value) -> Result<Option<bool>, String> {
    match p.get("showLayerNames") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(shown)) => Ok(Some(*shown)),
        Some(_) => Err("showLayerNames is true or false".into()),
    }
}

/// The refusal for `subtitle` on an element other than a legend.
pub(in crate::cmd::layout) const ONLY_LEGEND_SUBTITLE: &str = "only legends take subtitle";

/// The `"subtitle"` a legend is given (#3324), text within its limit, `""` for none (`null` is not
/// given): the one reader the commands and the `layout-legend-subtitle` capability check share.
pub(crate) fn legend_subtitle_param(p: &Value) -> Result<Option<String>, String> {
    given_name(p, "subtitle", "text")?
        .map(|t| crate::cmd::within("subtitle", "a legend's subtitle", t, rustgis_map::layout::MAX_LEGEND_SUBTITLE_CHARS))
        .transpose()
}

/// The refusal for `sizes` on an element other than a legend.
pub(in crate::cmd::layout) const ONLY_LEGEND_SIZES: &str = "only legends take sizes";

/// The `"sizes"` a legend is given (#3347), a name (`null` is not given): the one reader the
/// commands and the `layout-legend-nested-sizes` capability check share.
pub(crate) fn legend_sizes_param(p: &Value) -> Result<Option<LegendSizes>, String> {
    given_choice(p, "sizes", LegendSizes::from_name, "rows or nested")
}

/// The `"showCounts"` a legend is given, `true` or `false` only (`null` is not given): the one
/// reader the commands and the `layout-legend-counts` capability check share.
pub(crate) fn legend_counts_param(p: &Value) -> Result<Option<bool>, String> {
    match p.get("showCounts") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(shown)) => Ok(Some(*shown)),
        Some(_) => Err("showCounts is true or false".into()),
    }
}

/// What a colorbar with no layer of its own on `frame` says when the frame's map shows no raster
/// with a colour scale for it but one drawn by classes (#1679): it draws an empty placeholder; the
/// legend lists those classes, unless a colour table has more values than it can list. `None`
/// otherwise. Said when the colorbar is added, or set back to no layer.
pub(in crate::cmd::layout) fn colorbar_without_raster(s: &Session, li: usize, frame: u32) -> Option<String> {
    let l = s.project.layouts.get(li)?;
    let Some(ElementKind::MapFrame { map, .. }) = l.element(frame).map(|f| &f.kind) else { return None };
    let m = s.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(map))?;
    if rustgis_map::layout::colorbar_layer(m, None, &[]).is_some() {
        return None;
    }
    // Those the legend lists, and colour tables over more values than it can list, which nothing keys.
    let (mut listed, mut unlisted) = (Vec::new(), Vec::new());
    for l in m.layers.iter().filter(|l| m.shows(l)) {
        match l.raster.as_ref().filter(|r| r.style.renderer.draws_classes()) {
            Some(r) if r.classes_unknown() => unlisted.push(l.name.as_str()),
            Some(_) => listed.push(l.name.as_str()),
            None => {}
        }
    }
    let mut why = Vec::new();
    if !listed.is_empty() {
        why.push(format!(
            "{} is drawn by classes, which a legend lists rather than a colorbar (give \"layer\" to show its colours on one anyway)",
            listed.join(", ")
        ));
    }
    if !unlisted.is_empty() {
        why.push(format!(
            "{} draws a colour table over more values than a legend or a colorbar can list (over 256, or not whole numbers), so nothing keys it",
            unlisted.join(", ")
        ));
    }
    (!why.is_empty())
        .then(|| format!("the colorbar has no raster with a colour scale to show, so it draws an empty placeholder: {}", why.join("; ")))
}

/// What a colorbar's `layer` is, when it is given as something else than a name or an id.
pub(in crate::cmd::layout) const COLORBAR_LAYER_NAMES: &str = "the name of a raster layer or of a vector layer drawn by Graduated Colors";

/// The layer a colorbar on `frame` shows: `name` checked against the frame's map (a raster, or a
/// vector layer drawn by Graduated Colors, #5197; another is refused saying what a colorbar
/// shows), or the map's top visible raster with a colour scale, not drawn by classes
/// ([`rustgis_map::layout::colorbar_layer`]; `None` when the map has none yet).
pub(in crate::cmd::layout) fn colorbar_layer(
    input: &impl crate::cmd::InputSource,
    l: &Layout,
    frame: u32,
    name: Option<&str>,
) -> Result<Option<String>, String> {
    let context = input.input_context();
    let s = &context;
    let map = match l.element(frame).map(|e| &e.kind) {
        Some(ElementKind::MapFrame { map, .. }) => map.clone(),
        _ => return Err("no such frame".into()),
    };
    let m = s.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(&map)).ok_or_else(|| format!("no map '{map}'"))?;
    match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => {
            match (m.layer_by_name(n), rustgis_map::layout::colorbar_layer(m, Some(n), &[])) {
                (_, Some(layer)) => Ok(Some(layer.name.clone())),
                (Some(layer), None) => Err(rustgis_map::layout::colorbar_refusal(layer)
                    .unwrap_or_else(|| format!("'{n}': {}", rustgis_map::layout::COLORBAR_SHOWS))),
                (None, None) => Err(format!("no layer '{n}' in {map}: {}", rustgis_map::layout::COLORBAR_SHOWS)),
            }
        }
        None => Ok(rustgis_map::layout::colorbar_layer(m, None, l.frame_exclude(frame)).map(|l| l.name.clone())),
    }
}

/// Says which Graduated Colors classes the colorbar `id` of layout `li` leaves out, switched off
/// on the layer it names (#5197), as a notice: the map draws none of their features, so nothing
/// is lost; a warning when every class is off and it draws an empty placeholder. Also warns of
/// the class bounds it leaves unwritten, not being numbers. Nothing for a colorbar of a raster,
/// or of no layer.
pub(in crate::cmd::layout) fn say_colorbar_classes_off(s: &mut Session, li: usize, id: u32) {
    let said = (|| {
        let l = s.project.layouts.get(li)?;
        let ElementKind::Colorbar { frame, layer: Some(name), .. } = &l.element(id)?.kind else { return None };
        let Some(ElementKind::MapFrame { map, .. }) = l.element(*frame).map(|f| &f.kind) else { return None };
        let m = s.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(map))?;
        let layer = rustgis_map::layout::colorbar_layer(m, Some(name), &[])?;
        // Every class off leaves nothing to show: said as a colorbar with no raster is.
        let off = rustgis_map::layout::colorbar_classes_off(layer).map(|said| (said, rustgis_map::layout::colorbar_scale(layer).is_none()));
        Some((off, rustgis_map::layout::colorbar_bounds_unwritten(layer)))
    })();
    let Some((off, unwritten)) = said else { return };
    match off {
        Some((said, true)) => s.warn(said),
        Some((said, false)) => s.notify(said, false),
        None => {}
    }
    // Bounds that aren't numbers go unwritten on the bar (#5197).
    if let Some(said) = unwritten {
        s.warn(said);
    }
}

/// A legend's `exclude` from `p`: the names of layers in its frame's map, as the map spells them;
/// `None` when not given. Not a list of names, or a name the map hasn't, is an error.
pub(in crate::cmd::layout) fn legend_exclude(
    input: &impl crate::cmd::InputSource,
    l: &Layout,
    frame: u32,
    p: &Value,
) -> Result<Option<Vec<String>>, String> {
    let Some(v) = p.get("exclude").filter(|v| !v.is_null()) else { return Ok(None) };
    excluded_layers(legend_map(input, l, frame)?, v).map(Some)
}

/// A legend's `columnBreaks` from `p` (#3445), read as [`legend_exclude`] reads its list: no more
/// layers than it has columns after the first.
pub(in crate::cmd::layout) fn legend_column_breaks(
    input: &impl crate::cmd::InputSource,
    l: &Layout,
    frame: u32,
    p: &Value,
) -> Result<Option<Vec<String>>, String> {
    let Some(v) = p.get("columnBreaks").filter(|v| !v.is_null()) else { return Ok(None) };
    let names = listed_layers(legend_map(input, l, frame)?, v, "columnBreaks", "starts columns for")?;
    if names.len() >= MAX_LEGEND_COLUMNS {
        return Err(format!(
            "a legend has at most {MAX_LEGEND_COLUMNS} columns: columnBreaks names {} layers at most",
            MAX_LEGEND_COLUMNS - 1
        ));
    }
    Ok(Some(names))
}

/// Refuses columns of its own, or a fit that adds them, beside the layers a legend starts its
/// columns at: those set its columns. `breaks`, `columns` and `fit` are what the legend would end
/// with, each with whether this command gave it; what a legend already held is refused only when
/// the command gives it breaks.
pub(in crate::cmd::layout) fn columns_set_by_breaks(
    (breaks, breaks_given): (&[String], bool),
    (columns, columns_given): (usize, bool),
    (fit, fit_given): (LegendFit, bool),
) -> Result<(), String> {
    let adds = matches!(fit.kept(), LegendFit::AdjustColumns | LegendFit::AdjustColumnsAndSize);
    if !breaks.is_empty() && (columns > 1 && (breaks_given || columns_given) || adds && (breaks_given || fit_given)) {
        return Err(
            r#"columnBreaks sets the legend's columns: give "columns": 1 and a fit that adds none, or take the breaks off with []"#.into(),
        );
    }
    Ok(())
}

/// The layers of `map` that `v`, a legend's `exclude`, names, as the map spells them, each once.
pub(in crate::cmd::layout) fn excluded_layers(map: &Map, v: &Value) -> Result<Vec<String>, String> {
    listed_layers(map, v, "exclude", "leaves out")
}

/// A legend's `layerOrder` from `p` (#3279), read as [`legend_exclude`] reads its list.
pub(in crate::cmd::layout) fn legend_layer_order(
    input: &impl crate::cmd::InputSource,
    l: &Layout,
    frame: u32,
    p: &Value,
) -> Result<Option<Vec<String>>, String> {
    let Some(v) = p.get("layerOrder").filter(|v| !v.is_null()) else { return Ok(None) };
    listed_layers(legend_map(input, l, frame)?, v, "layerOrder", "orders").map(Some)
}

/// The layers of `map` that `v`, a legend's list `key`, names, as the map spells them, each once;
/// `does` is what the legend does with them, for the refusal of too long a list.
fn listed_layers(map: &Map, v: &Value, key: &str, does: &str) -> Result<Vec<String>, String> {
    let not_names = || format!("{key} is a list of layer names");
    let names = v.as_array().ok_or_else(not_names)?;
    if names.len() > rustgis_map::layout::MAX_LEGEND_EXCLUDED {
        return Err(format!("a legend {does} at most {} layers", rustgis_map::layout::MAX_LEGEND_EXCLUDED));
    }
    let mut out: Vec<String> = Vec::new();
    for n in names {
        let n = n.as_str().ok_or_else(not_names)?;
        let name = legend_layer(map, n)?;
        if !out.iter().any(|o| o.eq_ignore_ascii_case(name)) {
            out.push(name.clone());
        }
    }
    Ok(out)
}

/// The map a legend's frame shows.
pub(in crate::cmd::layout) fn legend_map<'m>(input: &'m impl crate::cmd::InputSource, l: &Layout, frame: u32) -> Result<&'m Map, String> {
    let context = input.input_context();
    let s = &context;
    let map_name = match l.element(frame).map(|e| &e.kind) {
        Some(ElementKind::MapFrame { map, .. }) => map,
        _ => return Err("the legend's frame isn't a map frame".into()),
    };
    s.project.maps.iter().find(|m| m.name.eq_ignore_ascii_case(map_name)).ok_or_else(|| format!("no map '{map_name}'"))
}

/// The name of the layer `n` (any case) of a legend's `map`, as the map spells it: one of its
/// layers, or a WMS or WMTS layer's (whose legend is its service's picture). `n` is looked up as
/// given first, as a layer's name may begin or end with a space, then with its ends trimmed. One
/// the map hasn't is an error.
pub(in crate::cmd::layout) fn legend_layer<'m>(map: &'m Map, n: &str) -> Result<&'m String, String> {
    let named = |n: &str| {
        map.layer_by_name(n).map(|l| &l.name).or_else(|| map.tiles.iter().find(|t| t.name.eq_ignore_ascii_case(n)).map(|t| &t.name))
    };
    named(n).or_else(|| named(n.trim())).ok_or_else(|| format!("no layer '{n}' in map '{}'", map.name))
}

/// The shape a legend's `labels` takes.
pub(in crate::cmd::layout) const LABELS_SHAPE: &str = r#"labels is an object of layer names and labels: {"<layer>": "<label>" | null}"#;

/// A legend's `labels` from `p` (#1654): each layer's name, as its frame's map spells it, with the
/// label to show for it, or `None` to show its name again (a `null` or blank label). `None` when
/// not given; an empty list for `{}`, which shows every layer's name again. Not an object of
/// labels, a name the map hasn't, or a layer named twice is an error.
pub(in crate::cmd::layout) fn legend_labels(
    input: &impl crate::cmd::InputSource,
    l: &Layout,
    frame: u32,
    p: &Value,
) -> Result<Option<Vec<(String, Option<String>)>>, String> {
    let Some(v) = p.get("labels").filter(|v| !v.is_null()) else { return Ok(None) };
    let given = v.as_object().ok_or(LABELS_SHAPE)?;
    if given.len() > MAX_LEGEND_LABELS {
        return Err(format!("a legend can label at most {MAX_LEGEND_LABELS} layers"));
    }
    let map = legend_map(input, l, frame)?;
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    for (n, label) in given {
        let label = match label {
            Value::Null => None,
            Value::String(t) if t.trim().is_empty() => None,
            // Refused rather than cut, so a label is never shown other than as given.
            Value::String(t) if t.chars().count() > MAX_LEGEND_LABEL_CHARS => {
                return Err(format!("a legend's label is at most {MAX_LEGEND_LABEL_CHARS} characters ('{n}' has {})", t.chars().count()));
            }
            Value::String(t) => Some(t.clone()),
            _ => return Err(LABELS_SHAPE.into()),
        };
        let name = legend_layer(map, n)?;
        // Which of two spellings of a name counts is not the caller's to guess: refused.
        if out.iter().any(|(o, _)| o.eq_ignore_ascii_case(name)) {
            return Err(format!("labels names layer '{name}' twice"));
        }
        out.push((name.clone(), label));
    }
    Ok(Some(out))
}

/// A legend's `labels` with those `given` ([`legend_labels`]) put in: each layer's label replaced,
/// or dropped for `None`; none at all for an empty list. More than a legend keeps is an error.
pub(in crate::cmd::layout) fn with_labels(
    labels: &BTreeMap<String, String>,
    given: Vec<(String, Option<String>)>,
) -> Result<BTreeMap<String, String>, String> {
    let mut out = if given.is_empty() { BTreeMap::new() } else { labels.clone() };
    for (name, label) in given {
        out.retain(|n, _| !n.eq_ignore_ascii_case(&name));
        if let Some(t) = label {
            out.insert(name, t);
        }
    }
    if out.len() > MAX_LEGEND_LABELS {
        return Err(format!("a legend can label at most {MAX_LEGEND_LABELS} layers"));
    }
    Ok(out)
}

/// The refusal for `classLabels` on an element other than a legend.
pub(in crate::cmd::layout) const ONLY_LEGEND_CLASS_LABELS: &str = "only legends take classLabels";

/// The shape a legend's `classLabels` takes.
pub(in crate::cmd::layout) const CLASS_LABELS_SHAPE: &str =
    r#"classLabels is an object of layer names and their classes' labels: {"<layer>": {"<class label>": "<text>" | null} | null}"#;

/// The most class names a refusal lists.
const CLASSES_SAID: usize = 10;

/// A legend's `classLabels` as given: each layer, as the map spells it, with each class and the
/// text to show for it (`None`: the layer's own label again), or `None` for the layer to show all
/// of its own labels again.
pub(in crate::cmd::layout) type GivenClassLabels = Vec<(String, Option<Vec<(String, Option<String>)>>)>;

/// A legend's `classLabels` from `p` (#3187): `None` when not given; an empty list for `{}`, which
/// shows every class's own label again. A text for a class the layer doesn't list or for a layer
/// with no classes to rename, a layer the map hasn't or a layer named twice is an error; taking a
/// text off isn't, whatever the layer lists now.
pub(in crate::cmd::layout) fn legend_class_labels(
    input: &impl crate::cmd::InputSource,
    l: &Layout,
    frame: u32,
    p: &Value,
) -> Result<Option<GivenClassLabels>, String> {
    let Some(v) = p.get("classLabels").filter(|v| !v.is_null()) else { return Ok(None) };
    let given = v.as_object().ok_or(CLASS_LABELS_SHAPE)?;
    let too_many = || format!("a legend can label at most {MAX_LEGEND_LABELS} classes");
    if given.len() > MAX_LEGEND_LABELS {
        return Err(format!("classLabels names at most {MAX_LEGEND_LABELS} layers"));
    }
    let map = legend_map(input, l, frame)?;
    let mut room = MAX_LEGEND_LABELS;
    let mut out: GivenClassLabels = Vec::new();
    for (n, classes) in given {
        let classes = match classes {
            Value::Null => None,
            Value::Object(c) if c.is_empty() => None,
            Value::Object(c) => Some(c),
            _ => return Err(CLASS_LABELS_SHAPE.into()),
        };
        let name = legend_layer(map, n)?;
        if out.iter().any(|(o, _)| o.eq_ignore_ascii_case(name)) {
            return Err(format!("classLabels names layer '{name}' twice"));
        }
        let Some(classes) = classes else {
            out.push((name.clone(), None));
            continue;
        };
        room = room.checked_sub(classes.len()).ok_or_else(too_many)?;
        // Read once a layer, and only if a text is given: layers may share a name.
        let mut listed: Option<Vec<String>> = None;
        let mut entries = Vec::new();
        for (class, text) in classes {
            let text = match text {
                Value::Null => None,
                Value::String(t) if t.trim().is_empty() => None,
                Value::String(t) if t.chars().count() > MAX_LEGEND_LABEL_CHARS => {
                    return Err(format!(
                        "a legend's label is at most {MAX_LEGEND_LABEL_CHARS} characters ('{class}' of '{name}' has {})",
                        t.chars().count()
                    ));
                }
                Value::String(t) => Some(t.clone()),
                _ => return Err(CLASS_LABELS_SHAPE.into()),
            };
            if text.is_some() {
                let listed = listed.get_or_insert_with(|| class_rows(map, name));
                if listed.is_empty() {
                    return Err(format!("'{name}' has no classes to rename; give its name in labels"));
                }
                if !listed.contains(class) {
                    return Err(not_listed(name, class, listed));
                }
            }
            entries.push((class.clone(), text));
        }
        out.push((name.clone(), Some(entries)));
    }
    Ok(Some(out))
}

/// The labels of the class rows the layers named `name` (any case) give a legend.
fn class_rows(map: &Map, name: &str) -> Vec<String> {
    map.layers.iter().filter(|l| l.name.eq_ignore_ascii_case(name)).flat_map(crate::render::layout::class_row_labels).collect()
}

/// The refusal for a class `name`'s layers don't list, naming some they do.
fn not_listed(name: &str, class: &str, listed: &[String]) -> String {
    let more = if listed.len() > CLASSES_SAID { ", …" } else { "" };
    let some = listed.iter().take(CLASSES_SAID).cloned().collect::<Vec<_>>().join(", ");
    format!("'{name}' lists no class '{class}' (it lists: {some}{more})")
}

/// The refusal for `hiddenClasses` on an element other than a legend.
pub(in crate::cmd::layout) const ONLY_LEGEND_HIDDEN_CLASSES: &str = "only legends take hiddenClasses";

/// The shape a legend's `hiddenClasses` takes.
const HIDDEN_CLASSES_SHAPE: &str =
    r#"hiddenClasses is an object of layer names and the labels of the classes to leave out: {"<layer>": ["<class label>"] | null}"#;

/// A legend's `hiddenClasses` as given: each layer, as the map spells it, with the classes to leave
/// out of it, none to list them all again.
pub(in crate::cmd::layout) type GivenHiddenClasses = Vec<(String, Vec<String>)>;

/// A legend's `hiddenClasses` from `p` (#3735): `None` when not given; an empty list for `{}`, which
/// lists every class again. A class the layer doesn't list (unless the legend, whose hidden classes
/// are `kept`, hides it already), a layer with no classes, a layer the map hasn't or a layer named
/// twice is an error; listing a layer's classes again isn't, whatever the layer lists now.
pub(in crate::cmd::layout) fn legend_hidden_classes(
    input: &impl crate::cmd::InputSource,
    (l, frame): (&Layout, u32),
    kept: &HiddenClasses,
    p: &Value,
) -> Result<Option<GivenHiddenClasses>, String> {
    let Some(v) = p.get("hiddenClasses").filter(|v| !v.is_null()) else { return Ok(None) };
    let given = v.as_object().ok_or(HIDDEN_CLASSES_SHAPE)?;
    let too_many = || format!("a legend can leave out at most {MAX_LEGEND_LABELS} classes");
    if given.len() > MAX_LEGEND_LABELS {
        return Err(format!("hiddenClasses names at most {MAX_LEGEND_LABELS} layers"));
    }
    let map = legend_map(input, l, frame)?;
    let mut room = MAX_LEGEND_LABELS;
    let mut out: GivenHiddenClasses = Vec::new();
    for (n, classes) in given {
        let classes: &[Value] = match classes {
            Value::Null => &[],
            Value::Array(c) => c,
            _ => return Err(HIDDEN_CLASSES_SHAPE.into()),
        };
        let name = legend_layer(map, n)?;
        if out.iter().any(|(o, _)| o.eq_ignore_ascii_case(name)) {
            return Err(format!("hiddenClasses names layer '{name}' twice"));
        }
        room = room.checked_sub(classes.len()).ok_or_else(too_many)?;
        let listed = if classes.is_empty() { Vec::new() } else { class_rows(map, name) };
        // A class hidden before the layer's classes changed may stay when the layer's list is sent
        // again with another, so the list can still be edited.
        let before = kept.of(name);
        let mut hidden = Vec::new();
        for class in classes {
            let class = class.as_str().ok_or(HIDDEN_CLASSES_SHAPE)?;
            let hid = before.is_some_and(|b| b.contains(class));
            if !hid && listed.is_empty() {
                return Err(format!("'{name}' has no classes to leave out; give its name in exclude"));
            }
            if !hid && !listed.iter().any(|c| c == class) {
                return Err(not_listed(name, class, &listed));
            }
            hidden.push(class.to_string());
        }
        out.push((name.clone(), hidden));
    }
    Ok(Some(out))
}

/// A legend's hidden classes with those `given` ([`legend_hidden_classes`]) put in, each layer's
/// list in place of the one it had; none at all for an empty list. More than a legend keeps is an
/// error.
pub(in crate::cmd::layout) fn with_hidden_classes(kept: &HiddenClasses, given: GivenHiddenClasses) -> Result<HiddenClasses, String> {
    let mut out = if given.is_empty() { HiddenClasses::default() } else { kept.clone() };
    for (name, classes) in given {
        out.by_layer.retain(|n, _| !n.eq_ignore_ascii_case(&name));
        if !classes.is_empty() {
            out.by_layer.insert(name, classes.into_iter().collect());
        }
    }
    if out.by_layer.values().map(std::collections::BTreeSet::len).sum::<usize>() > MAX_LEGEND_LABELS {
        return Err(format!("a legend can leave out at most {MAX_LEGEND_LABELS} classes"));
    }
    Ok(out)
}

/// A legend's class labels with those `given` ([`legend_class_labels`]) put in, class by class;
/// none at all for an empty list. More than a legend keeps is an error.
pub(in crate::cmd::layout) fn with_class_labels(kept: &ClassLabels, given: GivenClassLabels) -> Result<ClassLabels, String> {
    let mut out = if given.is_empty() { ClassLabels::default() } else { kept.clone() };
    for (name, classes) in given {
        let spellings: Vec<String> = out.by_layer.keys().filter(|n| n.eq_ignore_ascii_case(&name)).cloned().collect();
        let mut own: BTreeMap<String, String> = spellings.iter().filter_map(|n| out.by_layer.remove(n)).flatten().collect();
        let Some(classes) = classes else { continue };
        for (class, text) in classes {
            match text {
                Some(text) => own.insert(class, text),
                None => own.remove(&class),
            };
        }
        if !own.is_empty() {
            out.by_layer.insert(name, own);
        }
    }
    if out.by_layer.values().map(BTreeMap::len).sum::<usize>() > MAX_LEGEND_LABELS {
        return Err(format!("a legend can label at most {MAX_LEGEND_LABELS} classes"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use rustgis_map::layout::LegendFit;
    use rustgis_render::layout::UnfittedLegend;

    use crate::{Project, Session};

    /// What [`super::say_unfitted_legends`] says of `listed`.
    fn said(listed: &[UnfittedLegend]) -> Vec<String> {
        let mut s = Session::new(Project::default());
        super::say_unfitted_legends(&mut s, listed);
        s.notices.iter().map(|n| n.text.clone()).collect()
    }

    /// A one-column legend too wide on one page of a series and too tall on others is named once
    /// under each reason: its labels run past the box, and its rows are left out, a loss. Two legends
    /// under one reason are both counted.
    #[test]
    fn a_legend_is_named_once_under_each_reason() {
        let cut = |id: u32, name: &str, (too_wide, too_tall): (bool, bool)| UnfittedLegend {
            id,
            name: name.into(),
            fit: LegendFit::AdjustSize,
            columns: 1,
            too_wide,
            too_tall,
            left_out: Vec::new(),
        };
        let shrunk = "even with its text shrunk to 4 points";
        let past = format!("the legend lists more than fits its box's width {shrunk}: the ends of long labels run past it");
        let left_out = format!("the legend lists more than fits its box {shrunk}: its last rows or the ends of long labels are left out");
        assert_eq!(
            said(&[
                cut(7, "Roads", (true, false)),
                cut(8, "Rivers", (false, true)),
                cut(7, "Roads", (false, true)),
                cut(7, "Roads", (true, true))
            ]),
            [format!("Legend \"Roads\" (7): {past}"), format!("2 legends (\"Rivers\" (8), \"Roads\" (7)): {left_out}")]
        );
    }

    /// A legend that leaves rows out says how many and of which layer they were
    /// (#5508): all of one layer's as `N rows of "layer"`, of several with the unnamed counted
    /// apart, in the order first met.
    #[test]
    fn a_cut_legend_says_the_rows_it_left_out_by_layer() {
        let cut = |id: u32, name: &str, left_out: Vec<(String, usize)>| UnfittedLegend {
            id,
            name: name.into(),
            fit: LegendFit::AdjustSize,
            columns: 1,
            too_wide: false,
            too_tall: true,
            left_out,
        };
        let layer = |name: &str| name.to_string();
        let reason = "the legend lists more than fits its box even with its text shrunk to 4 points: its last rows or the ends of long labels are left out";
        assert_eq!(
            said(&[cut(3, "Overview", vec![(layer("zones"), 85)])]),
            [format!("Legend \"Overview\" (3) [85 rows of \"zones\"]: {reason}")]
        );
        assert_eq!(
            said(&[cut(4, "Atlas", vec![(layer("zones"), 60), (layer(""), 10), (layer("streams"), 15)])]),
            [format!("Legend \"Atlas\" (4) [85 rows: 60 of \"zones\", 10 rows, 15 of \"streams\"]: {reason}")]
        );
        // Past ten groups the list is cut, as the legends' names are.
        let many: Vec<(String, usize)> = (0..12).map(|i| (layer(&format!("l{i}")), 1)).collect();
        let groups = (0..10).map(|i| format!("1 of \"l{i}\"")).collect::<Vec<_>>().join(", ");
        assert_eq!(said(&[cut(5, "Many", many)]), [format!("Legend \"Many\" (5) [12 rows: {groups}, and 2 more layers]: {reason}")]);
    }

    /// Each legend's name carries its rows-left-out detail, so ten long-named legends would pass
    /// what a notice shows: the names join stops at a byte budget and counts the rest (#5508).
    #[test]
    fn a_notice_lists_legends_only_within_a_byte_budget() {
        let long = "x".repeat(100);
        let left_out: Vec<(String, usize)> = (0..10).map(|i| (format!("{long}{i}"), 1)).collect();
        let listed: Vec<UnfittedLegend> = (0..5)
            .map(|i| UnfittedLegend {
                id: i,
                name: format!("Legend {i}"),
                fit: LegendFit::AdjustSize,
                columns: 1,
                too_wide: false,
                too_tall: true,
                left_out: left_out.clone(),
            })
            .collect();
        let out = said(&listed);
        assert_eq!(out.len(), 1, "{out:?}");
        // Three names fit the budget; the other two are counted, and the notice stays short of
        // the 8 KiB a notice is cut at.
        assert!(out[0].contains("and 2 more"), "{}", &out[0][..out[0].len().min(500)]);
        assert!(out[0].len() < 8 * 1024, "{} bytes", out[0].len());
    }
}
