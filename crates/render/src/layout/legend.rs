//! The legend: its rows, columns, sizes and the wait for service legend pictures.

use super::*;
use details::Own;
use rustgis_map::effects::{HeatMap, heat_colour};
use rustgis_map::layout::{ClassDetails, ClassLabels, HiddenClasses, LayerPatches, LegendHeading, LegendPatch, LegendPatches, LegendSizes};

/// Each visible layer's legend for what it draws at a scale denominator (#207), by layer id; a
/// layer that draws nothing there isn't listed. The scale is the one the renderer draws the frame
/// at (the one its layers' scale ranges and display filters see), not the paper scale `{scale}`
/// prints, so the legend follows what the frame actually shows.
pub(super) fn shown_legends(map: &Map, scale: f64, show_no_data: bool, env: &Env) -> Vec<(u32, Vec<LegendEntry>)> {
    map.layers
        .iter()
        .filter(|l| map.draws_at(l, scale) && legend_lists(l))
        .filter_map(|l| layer_shown(l, scale, show_no_data, env).map(|entries| (l.id, entries)))
        .collect()
}

/// Whether a legend can list a layer: a vector layer, by its symbols, or a raster drawn by classes
/// (a colour table, unique values, class breaks), by its classes (#1679). Not a graphics layer,
/// nor a raster on a ramp or in RGB bands, which a colorbar keys or nothing does.
pub fn legend_lists(l: &rustgis_map::Layer) -> bool {
    !l.graphics && l.raster.as_ref().is_none_or(|r| r.style.renderer.draws_classes())
}

/// Where a legend ordering its layers `layer_order` (#3279) lists the layer `name`: its place in
/// the order, or after every layer the order names. A stable sort of the map's stack by it gives
/// the legend's order, as it draws it and as its Layers section lists it (#3294).
pub fn legend_place(layer_order: &[String], name: &str) -> usize {
    layer_order.iter().position(|o| o.eq_ignore_ascii_case(name)).unwrap_or(usize::MAX)
}

/// What a layer a legend lists draws at 1:`scale` ([`rustgis_map::Layer::shown_legend`]); for a
/// classified raster, the classes it holds ([`raster_classes`]). `None` when it draws nothing
/// there.
pub(super) fn layer_shown(l: &rustgis_map::Layer, scale: f64, show_no_data: bool, env: &Env) -> Option<Vec<LegendEntry>> {
    if l.is_raster() {
        return raster_classes(l, false).filter(|classes| l.in_scale_range(scale) && !classes.is_empty());
    }
    let mut entries = l.shown_legend_with(scale, env)?;
    if show_no_data {
        entries.extend(l.renderer.no_data_legend(&l.dataset, Some(&l.drawn_rows_with(scale, env))));
    }
    Some(entries)
}

/// A classified raster's classes as legend rows (#1679), as the Layers pane draws them
/// ([`rustgis_map::RasterLayer::legend_classes`]): a filled swatch with a thin outline, and its
/// label. `None` for a raster on a ramp or in RGB bands, and for a vector layer.
pub(super) fn raster_classes(l: &rustgis_map::Layer, all_classes: bool) -> Option<Vec<LegendEntry>> {
    let classes = l.raster.as_ref()?.legend_classes(all_classes)?;
    let symbol = |fill| rustgis_map::Symbol { fill, stroke: RASTER_SWATCH_EDGE, stroke_width: 0.5, size: 0.0, marker: Default::default() };
    Some(classes.into_iter().map(|(fill, label)| LegendEntry::plain(label, symbol(fill))).collect())
}

/// Names only the source whose read stopped this page, leaving unrelated failures generic.
pub(super) fn failed_source_error(map: &Map, failed_source: Option<u64>) -> Option<String> {
    let id = failed_source?;
    let layer = map.layers.iter().find(|layer| layer.instance_id() == id)?;
    layer.source.as_ref()?.read_error().map(|why| format!("{}: {why}", layer.name))
}

/// Complete-source legends walk each streamed layer once, counting its used classes without
/// retaining feature geometry. A layer named in `exclude` isn't read from its source. A failed
/// traversal returns its live layer identity for the page's source-error report.
pub(super) fn complete_shown_legends(
    map: &mut Map,
    scale: f64,
    show_no_data: bool,
    exclude: &[String],
    failed_source: &mut Option<u64>,
    env: &Env,
) -> Option<Vec<(u32, Vec<LegendEntry>)>> {
    *failed_source = None;
    if !map.layers.iter().any(|l| l.source.as_ref().and_then(|s| s.chunk_source()).is_some()) {
        return Some(shown_legends(map, scale, show_no_data, env));
    }
    // A layer left out is not read: its rows aren't listed, and its failure doesn't stop the rest.
    let excluded = |name: &str| exclude.iter().any(|n| n.eq_ignore_ascii_case(name));
    let wanted: Vec<usize> = map
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| map.draws_at(l, scale) && legend_lists(l) && !excluded(&l.name))
        .map(|(i, _)| i)
        .collect();
    let mut out = Vec::new();
    for index in wanted {
        let layer = map.layers.get_mut(index)?;
        let Some(source) = layer.source.as_ref().and_then(|s| s.chunk_source()) else {
            if let Some(entries) = layer_shown(layer, scale, show_no_data, env) {
                out.push((layer.id, entries));
            }
            continue;
        };
        let mut count = rustgis_map::LegendCount::default();
        read_whole(layer, source.as_ref(), failed_source, &mut |chunk, offset| {
            chunk.count_for_legend(scale, &env.at_row_offset(offset), &mut count);
        })?;
        if count.total() > 0 {
            let (mut entries, _) = layer.legend_of_count(&count, false, show_no_data);
            for entry in &mut entries {
                entry.count = None;
            }
            out.push((layer.id, entries));
        }
    }
    Some(out)
}

/// Gives `visit` each chunk of `layer`'s `source` read whole, as a copy of the layer holding it,
/// with the number of preceding rows in the source so `@row_number` keeps its position in the
/// layer. A failed traversal leaves the layer's error, gives its live identity for the page's
/// source-error report and returns `None`.
fn read_whole(
    layer: &mut rustgis_map::Layer,
    source: &dyn rustgis_data::source::FeatureSource,
    failed_source: &mut Option<u64>,
    visit: &mut dyn FnMut(&rustgis_map::Layer, usize),
) -> Option<()> {
    let mut chunk = layer.clone();
    chunk.source = None;
    // Its chunks come in the source's own system.
    chunk.dataset.held_in = source.coord_crs();
    chunk.clear_cache();
    let mut row_offset = 0usize;
    let result = crate::visit_complete(source, &mut |features| {
        let offset = row_offset;
        row_offset = row_offset.saturating_add(features.len());
        chunk.dataset.features = features.into();
        visit(&chunk, offset);
        chunk.dataset.features = Vec::new().into();
        Ok(())
    });
    if let Err(e) = result {
        if let Some(source) = &mut layer.source {
            source.error = Some(e.to_string());
        }
        *failed_source = Some(layer.instance_id());
        return None;
    }
    if let Some(source) = &mut layer.source {
        source.clear_whole_draw_error();
    }
    Some(())
}

/// What a streamed layer's legend shows from its whole source: its rows with their numbers and its
/// number of drawn features; `None` for one a legend of what its frame draws leaves out.
pub(super) type StreamedCount = (u32, Option<(Vec<LegendEntry>, u64)>);

/// Counts the features of a legend's streamed layers (#3238), whose own features are the view's:
/// one whole read of each source that offers one (a local file). A layer read from a database or
/// over the web has no entry here, and shows no numbers. With `all`, every visible layer and class;
/// without, what the frame draws at 1:`scale`. A layer named in `exclude` isn't read. It reads on
/// the caller's thread, as [`complete_shown_legends`] does: the layout view's is the UI's (#3253).
pub(super) fn complete_counted_legends(
    map: &mut Map,
    scale: f64,
    (all, show_no_data): (bool, bool),
    exclude: &[String],
    failed_source: &mut Option<u64>,
    env: &Env,
) -> Option<Vec<StreamedCount>> {
    let excluded = |name: &str| exclude.iter().any(|n| n.eq_ignore_ascii_case(name));
    let wanted: Vec<usize> = map
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            let listed = if all { map.shows(l) } else { map.draws_at(l, scale) };
            l.dataset.windowed && !l.is_raster() && listed && legend_lists(l) && !excluded(&l.name)
        })
        .map(|(i, _)| i)
        .collect();
    let mut out = Vec::new();
    for index in wanted {
        let layer = map.layers.get_mut(index)?;
        let Some(source) = layer.source.as_ref().and_then(|s| s.count_source()) else { continue };
        let mut count = rustgis_map::LegendCount::default();
        read_whole(layer, source.as_ref(), failed_source, &mut |chunk, offset| {
            chunk.count_for_legend(scale, &env.at_row_offset(offset), &mut count);
        })?;
        let shown = (all || count.total() > 0).then(|| layer.legend_of_count(&count, all, show_no_data));
        out.push((layer.id, shown));
    }
    Some(out)
}

/// The features drawn at 1:`scale` in each class of the layer `key` shows (#5197), in the order of
/// its classes, a streamed layer's from one whole read of its source, as
/// [`complete_counted_legends`] reads it; `Some(None)` where they can't be counted
/// ([`rustgis_map::layout::bivariate_said`] says why) or the key draws a placeholder.
pub(super) fn counted_classes(
    map: &mut Map,
    key: &rustgis_map::layout::BivariateKey,
    scale: f64,
    failed_source: &mut Option<u64>,
    env: &Env,
) -> Option<Option<Vec<u64>>> {
    if super::bivariate_shown(map, key).is_none() {
        return Some(None);
    }
    let Some(id) = map.layer_by_name(&key.layer).map(|l| l.id) else { return Some(None) };
    let Some(layer) = map.layers.iter_mut().find(|l| l.id == id) else { return Some(None) };
    // Before any read: a source that can't be counted by class isn't read whole for nothing.
    if rustgis_map::layout::shares_unread(layer).is_some() {
        return Some(None);
    }
    let mut count = rustgis_map::LegendCount::default();
    if layer.dataset.windowed {
        let Some(source) = layer.source.as_ref().and_then(|s| s.count_source()) else { return Some(None) };
        read_whole(layer, source.as_ref(), failed_source, &mut |chunk, offset| {
            chunk.count_for_legend(scale, &env.at_row_offset(offset), &mut count);
        })?;
    } else {
        layer.count_for_legend(scale, env, &mut count);
    }
    Some(layer.class_counts(&count).map(<[u64]>::to_vec))
}

/// The features a legend counts (#3237): those of the layers holding all of theirs, on the page
/// `env`, and the streamed layers' from [`complete_counted_legends`].
#[derive(Clone, Copy)]
pub(super) struct Counts<'a> {
    pub(super) env: &'a Env,
    pub(super) streamed: &'a [StreamedCount],
}

/// What a legend leaves out: `<all other values>`, layers' names over their classes and pictures
/// (unless `names`), and layers by name; the labels it shows for layers instead of their names; the
/// scale denominator whose legend pictures a WMS or WMTS layer shows; its text size in points, and
/// how many times its default size its rows are drawn at ([`legend_size`]): that of `text_size`,
/// until [`fit_legend`] picks another.
#[derive(Clone, Copy)]
pub(super) struct LegendOptions<'a> {
    pub(super) hide_other: bool,
    pub(super) show_no_data: bool,
    pub(super) names: bool,
    pub(super) exclude: &'a [String],
    /// The layers listed first, by name; the others follow in the map's order (#3279).
    pub(super) layer_order: &'a [String],
    /// The layers that each start a column, by name (#3445).
    pub(super) column_breaks: &'a [String],
    pub(super) labels: &'a BTreeMap<String, String>,
    pub(super) class_labels: &'a ClassLabels,
    /// The classes it leaves out, by the label their layer gives them (#3735).
    pub(super) hidden_classes: &'a HiddenClasses,
    /// Its own patches for layers and classes (#3735).
    pub(super) patches: &'a LegendPatches,
    /// Its features' numbers (#3237); none, no numbers.
    pub(super) counts: Option<Counts<'a>>,
    pub(super) scale: f64,
    pub(super) size: f32,
    pub(super) text_size: f64,
    /// How a point layer's rows of sizes are drawn (#3347).
    pub(super) sizes: LegendSizes,
    /// Its type, patches and spacing, and the texts it shows of its own ([`legend_look`]).
    pub(super) look: &'a LegendLook,
    /// Every entry side by side in one row (#3487).
    pub(super) one_row: bool,
    /// The width in mm its names and labels are broken to (#3854).
    pub(super) wrap: Option<f64>,
    /// The codes and titles it writes for classes (#5196).
    pub(super) details: Option<&'a ClassDetails>,
}

/// How a legend's rows are measured and drawn: its look, and the width in mm its names and labels
/// are broken to (#3854).
#[derive(Clone, Copy)]
pub(super) struct Look<'l> {
    pub(super) look: &'l LegendLook,
    pub(super) wrap: Option<f64>,
}

impl<'l> From<&'l LegendLook> for Look<'l> {
    fn from(look: &'l LegendLook) -> Self {
        Look { look, wrap: None }
    }
}

/// How many times the default a legend of `text_size` points draws its text, rows, swatches and
/// gaps (#2581): 1 at [`rustgis_map::layout::LEGEND_TEXT_PT`], as legends have always been drawn.
/// A point symbol keeps the size the map draws it at, so a legend of sizes still matches the map.
pub(super) fn legend_size(text_size: f64) -> f32 {
    layout_text_scale(text_size, rustgis_map::layout::LEGEND_TEXT_PT) as f32
}

impl<'a> LegendOptions<'a> {
    pub(super) fn look(&self) -> Look<'a> {
        Look { look: self.look, wrap: self.wrap }
    }

    /// What the legend shows for the layer named `name`: the name its look gives it, else its
    /// label (by name, any case), or the name when it has neither (#1654).
    pub(super) fn shown(&self, name: &'a str) -> &'a str {
        if let Some(own) = self.look.name_of(name) {
            return own;
        }
        let label = self.labels.get(name).or_else(|| self.labels.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, l)| l));
        label.map(String::as_str).filter(|l| !l.trim().is_empty()).unwrap_or(name)
    }
}

/// A row of a legend: a layer drawn in one symbol (its swatch and name), a layer's name over its
/// classes, or one of them, or a WMS or WMTS layer's legend picture (under its name). The name is
/// the one the legend shows: the layer's label, if the legend gives it one.
pub(super) enum LegendRow<'a> {
    /// A layer drawn in one symbol, what the legend shows for its name, and the patch it gives it.
    Plain(&'a rustgis_map::Layer, std::borrow::Cow<'a, str>, Option<LegendPatch>),
    /// A layer's name over its classes or picture: the layer's own, and what the legend shows.
    Head(&'a str, std::borrow::Cow<'a, str>),
    /// One of a layer's classes, and what the legend gives it of its own.
    Class(&'a rustgis_map::Layer, LegendEntry, Own<'a>),
    /// A point layer's sizes drawn nested (#3347): the tallest first, each with what its marker
    /// takes.
    Sizes(&'a rustgis_map::Layer, Vec<(LegendEntry, nested::Ink)>),
    /// A heat-mapped layer's colour bar (#5082), its high end at the top, a label at each end.
    Heat(&'a rustgis_map::Layer, &'a HeatMap),
    /// A WMS or WMTS layer's legend picture, and the layer's own name.
    Picture(std::sync::Arc<rustgis_tiles::cache::Payload>, &'a str),
    /// Where a column starts at a layer the legend names (#3445): no height, width or ink. With
    /// one among them, a legend's rows are laid in the columns these open ([`flow`]); the first
    /// row is one whenever the legend names such layers, so breaks that open no column leave one.
    Break,
    /// A heading over the block of rows under it (#5196): in the type of the layers' names, a
    /// little larger, its row a little taller so the blocks stand apart.
    Heading(std::borrow::Cow<'a, str>),
    /// The first row of a legend in one row ([`in_one_row`]): no height, width or ink. Every entry
    /// after the first has a [`LegendRow::Break`] before it.
    OneRow,
    /// In one row, the room of the name over the entry under it, whose layer the column before
    /// bears: a name tall, no width or ink. A column with one goes on its layer's ([`column_widths`]).
    Under,
}

impl LegendRow<'_> {
    /// The side of the square its point symbol takes at 1:`scale`, in points, as far as its marks
    /// reach ([`point_marks::reach`]); 0 for any other row. No larger than a legend picture.
    pub(super) fn symbol_side(&self, scale: f64) -> f32 {
        #[cfg(test)]
        tests::SYMBOL_SIDES.with(|n| n.set(n.get() + 1));
        if let LegendRow::Sizes(_, block) = self {
            return block.iter().map(|(_, ink)| ink.side).fold(0.0, f32::max);
        }
        let (l, patch) = match self {
            LegendRow::Plain(l, _, patch) => (l, *patch),
            LegendRow::Class(l, _, own) => (l, own.patch),
            _ => return 0.0,
        };
        if l.geometry_type() != GeometryType::Point {
            return 0.0;
        }
        let (s, strokes) = match self {
            LegendRow::Class(_, en, _) => (en.symbol, row_strokes(l, en)),
            _ => (l.renderer.symbol_for(&l.dataset, 0), l.line_strokes.as_slice()),
        };
        // A patch draws the point plain, in its colours and width (#3735).
        let ((s, strokes, _), _) = patched((s, strokes, &[]), patch, GeometryType::Point);
        point_side(l, &s, strokes, scale)
    }

    /// Its height at 1:`scale` in a legend `size` times the default ([`legend_size`]) in the type
    /// and patches `look` sets, in points: a picture's a pixel a point at the default size, as the
    /// Layers pane shows it; a row grows to hold its point symbol.
    #[cfg(test)]
    pub(super) fn height(&self, scale: f64, size: f32, look: &LegendLook) -> f32 {
        match self {
            LegendRow::Picture(..) => self.height_beside(0.0, size, look),
            _ => self.height_beside(self.symbol_side(scale), size, look),
        }
    }

    /// [`LegendRow::height`], its point symbol `side` points across ([`LegendRow::symbol_side`]):
    /// a text row as tall as its type and its patch need, and no less than [`LEGEND_ROW`] times
    /// the size.
    fn height_beside(&self, side: f32, size: f32, look: &LegendLook) -> f32 {
        // A line of its type, as tall as [`LEGEND_ROW`] at the legend's own sizes.
        let text = |row: &Self| row.typ(look, size).map_or(0.0, |(_, pt)| pt * 1.66);
        match self {
            LegendRow::Picture(p, _) => picture_size(p).1 * size,
            LegendRow::Break | LegendRow::OneRow => 0.0,
            LegendRow::Sizes(_, block) => nested::places(&nested::heights(block), nested::LINE * size).2,
            LegendRow::Under => LEGEND_ROW * size,
            LegendRow::Head(..) => (LEGEND_ROW * size).max(text(self)),
            LegendRow::Heading(_) => (LEGEND_ROW * LEGEND_TITLE_ROWS * size).max(text(self)),
            LegendRow::Heat(..) => HEAT_ROWS * (LEGEND_ROW * size).max(text(self)),
            _ => (LEGEND_ROW * size).max(text(self)).max(patch_height(look, size) + 6.0 * size).max(side),
        }
    }

    /// The type its text is drawn in, and its size in points: the one `look` sets for this layer
    /// or class, else the legend's for its kind of row, at `size` times its default when it sets
    /// none. `None` for a row with no text of its own.
    pub(super) fn typ<'b>(&'b self, look: &'b LegendLook, size: f32) -> Option<(&'b LabelText, f32)> {
        let (t, default) = match self {
            LegendRow::Plain(l, ..) => (look.name_type(&l.name).unwrap_or(&look.label), LEGEND_NAME_PT),
            LegendRow::Head(name, _) => (look.name_type(name).unwrap_or(&look.layer), LEGEND_NAME_PT),
            LegendRow::Class(_, _, t) => (t.typ.as_deref().unwrap_or(&look.label), LEGEND_LABEL_PT),
            // As much larger than a layer's name whatever size that is set to.
            LegendRow::Heading(_) => {
                let pt = type_size(&look.layer, LEGEND_NAME_PT, size) * LEGEND_HEADING_PT / LEGEND_NAME_PT;
                return Some((&look.layer, pt));
            }
            LegendRow::Sizes(..) | LegendRow::Heat(..) => (&look.label, LEGEND_LABEL_PT),
            LegendRow::Picture(..) | LegendRow::Break | LegendRow::OneRow | LegendRow::Under => return None,
        };
        Some((t, type_size(t, default, size)))
    }

    /// How wide its name or label is in a legend `size` times the default, in the type `look`
    /// sets, in points; 0 for a picture, which has none.
    pub(super) fn text_width(&self, size: f32, look: &LegendLook) -> f32 {
        let Some((t, pt)) = self.typ(look, size) else { return 0.0 };
        let shown = match self {
            LegendRow::Plain(_, name, _) | LegendRow::Head(_, name) | LegendRow::Heading(name) => name.as_ref(),
            LegendRow::Class(_, en, _) => en.label.as_str(),
            LegendRow::Sizes(_, block) => {
                #[cfg(test)]
                tests::TEXT_MEASURES.with(|n| n.set(n.get() + 1));
                return block.iter().map(|(en, _)| legend_text_width(&en.label, pt, t)).fold(0.0, f32::max);
            }
            LegendRow::Heat(_, heat) => {
                #[cfg(test)]
                tests::TEXT_MEASURES.with(|n| n.set(n.get() + 1));
                let (high, low) = heat_ends(heat);
                return legend_text_width(&high, pt, t).max(legend_text_width(low, pt, t));
            }
            LegendRow::Picture(..) | LegendRow::Break | LegendRow::OneRow | LegendRow::Under => return 0.0,
        };
        #[cfg(test)]
        tests::TEXT_MEASURES.with(|n| n.set(n.get() + 1));
        legend_text_width(shown, pt, t)
    }

    /// The name or label it shows on lines of its own; `None` for the rows that have none, or
    /// place theirs by their marks.
    fn label(&self) -> Option<&str> {
        match self {
            LegendRow::Plain(_, name, _) | LegendRow::Head(_, name) | LegendRow::Heading(name) => Some(name.as_ref()),
            LegendRow::Class(_, en, _) => Some(en.label.as_str()),
            _ => None,
        }
    }

    /// The lines its name or label is broken into at the legend's wrap width (#3854), at spaces
    /// and inside a longer word (Thai between its words), and the distance between two of them in
    /// points. They are measured in points as the legend lays its columns out
    /// ([`legend_text_width`]), so every resolution breaks the same ones. No line for a legend
    /// without a width, for a row without a name or label of its own, for a name that fits on one,
    /// or for one that would take more lines than a text draws: those are drawn as without a width.
    fn broken_lines(&self, size: f32, look: Look) -> (Vec<String>, f32) {
        let (Some(width), Some(shown), Some((t, pt))) = (look.wrap, self.label(), self.typ(look.look, size)) else {
            return Default::default();
        };
        // The slack a title has, so a name exactly as wide as the width stays on one line.
        let width = (width + COLORBAR_TITLE_SLACK_MM) * PT_PER_MM;
        let measure = |s: &str| f64::from(legend_text_width(s, pt, t));
        if !shown.contains('\n') && measure(shown) <= width {
            return Default::default();
        }
        let lines = crate::report::wrap_lines(shown, width, measure, MAX_TEXT_LINES);
        if lines.len() > MAX_TEXT_LINES {
            return Default::default();
        }
        (lines, self.line_pitch(size, look.look))
    }

    /// The distance between two lines of its broken name or label, in points; 0 without one.
    fn line_pitch(&self, size: f32, look: &LegendLook) -> f32 {
        self.typ(look, size).map_or(0.0, |(_, pt)| (line_pitch_mm(f64::from(pt)) * PT_PER_MM) as f32)
    }

    /// How wide the widest of the `lines` its name or label is broken into is
    /// ([`LegendRow::broken_lines`]); of none, its width on one line ([`LegendRow::text_width`]).
    fn lines_width(&self, lines: &[String], size: f32, look: &LegendLook) -> f32 {
        match self.typ(look, size) {
            Some((t, pt)) if !lines.is_empty() => {
                #[cfg(test)]
                tests::TEXT_MEASURES.with(|n| n.set(n.get() + 1));
                lines.iter().map(|line| legend_text_width(line, pt, t)).fold(0.0, f32::max)
            }
            _ => self.text_width(size, look),
        }
    }

    /// Its width beside a column of swatches `column` points wide ([`swatch_column`]) in a legend
    /// `size` times the default, its text `text` points wide ([`LegendRow::text_width`]), in points;
    /// a picture's, `text` itself ([`RowSizes::of`]).
    pub(super) fn width(&self, column: f32, size: f32, text: f32) -> f32 {
        match self {
            LegendRow::Plain(..) => column + LEGEND_INDENT * size + text,
            LegendRow::Head(..) | LegendRow::Heading(_) => text,
            LegendRow::Class(..) | LegendRow::Sizes(..) | LegendRow::Heat(..) => column + LEGEND_LABEL_INDENT * size + text,
            LegendRow::Picture(..) | LegendRow::Break | LegendRow::OneRow | LegendRow::Under => text,
        }
    }
}

/// The rows of labels a heat map's colour bar is tall.
const HEAT_ROWS: f32 = 3.0;

/// The labels at the ends of a heat map's colour bar in a layout's legend, the high end's first:
/// High and Low, or its fixed maximum and 0.
fn heat_ends(heat: &HeatMap) -> (std::borrow::Cow<'static, str>, &'static str) {
    match heat.max_label() {
        Some(max) => (max.into(), "0"),
        None => ("High".into(), "Low"),
    }
}

/// The colours of a heat map's `ramp` as the map draws its densities, the high end at the top: a
/// picture one pixel across, so the colours that fade to clear are blended once.
fn heat_cells(ramp: &rustgis_map::Ramp) -> Option<Pixmap> {
    const STEPS: u32 = 256;
    let mut cells = Pixmap::new(1, STEPS)?;
    for (i, px) in cells.pixels_mut().iter_mut().enumerate() {
        let c = heat_colour(ramp, 1.0 - i as f64 / f64::from(STEPS - 1));
        *px = tiny_skia::ColorU8::from_rgba(c.r(), c.g(), c.b(), c.a()).premultiply();
    }
    Some(cells)
}

/// A heat map's colour bar ([`heat_cells`]) in the box `(x, y, w, h)`, edged as a raster class's
/// swatch is.
fn heat_bar(pm: &mut Canvas, (x, y, w, h): (f32, f32, f32, f32), ramp: &rustgis_map::Ramp, opacity: f32, ppp: f32) {
    if !(opacity > 0.0 && w > 0.0 && h > 0.0) {
        return;
    }
    let (Some(cells), Some(edge)) = (heat_cells(ramp), Rect::from_xywh(x, y, w, h)) else { return };
    let look = PixmapPaint { opacity: opacity.min(1.0), quality: tiny_skia::FilterQuality::Nearest, ..PixmapPaint::default() };
    let down = h / cells.height() as f32;
    pm.draw_pixmap(0, 0, cells.as_ref(), &look, Transform::from_row(w, 0.0, 0.0, down, x, y), None);
    let line = Stroke { width: 0.6 * ppp, ..Stroke::default() };
    pm.stroke_path(&PathBuilder::from_rect(edge), &paint(RASTER_SWATCH_EDGE, opacity), &line, Transform::identity(), None);
}

/// The side of the square a point layer's symbol `s` with its stacked `strokes` takes at
/// 1:`scale`, in points ([`LegendRow::symbol_side`]).
fn point_side(l: &rustgis_map::Layer, s: &rustgis_map::Symbol, strokes: &[rustgis_map::LineStroke], scale: f64) -> f32 {
    (2.0 * point_marks::reach(s, strokes) * l.size_factor(scale)).min(MAX_LEGEND_SIDE as f32)
}

/// The side of each of a legend's `rows`' point symbols at 1:`scale` ([`LegendRow::symbol_side`]),
/// which no text size or column count changes, so it is measured once a legend.
pub(super) fn symbol_sides(rows: &[LegendRow], scale: f64) -> Vec<f32> {
    rows.iter().map(|row| row.symbol_side(scale)).collect()
}

/// A legend's rows measured at a size `size` times the default ([`legend_size`]), in points, in
/// their order: each row's height and the width of its text (of a legend picture, after its
/// indent), made once a size.
pub(super) struct RowSizes {
    size: f32,
    heights: Vec<f32>,
    texts: Vec<f32>,
    /// The width of a patch at this size ([`patch_width`]), which a column of swatches is at least.
    patch: f32,
    /// The room under each row its look sets ([`LegendLook::spacing`]), counted in its height.
    spacing: f32,
    /// The lines each row's name or label is broken into ([`LegendRow::broken_lines`]); none for
    /// one drawn as it is.
    lines: Vec<Vec<String>>,
    /// How much of each row's height lies under the room its first line takes, its spacing aside.
    below: Vec<f32>,
}

impl RowSizes {
    /// `rows` beside their point symbols' `sides` ([`symbol_sides`]), measured at `size` times the
    /// default in the type, patches and spacing `look` sets. A row's height holds the room under
    /// it.
    pub(super) fn of<'l>(rows: &[LegendRow], sides: &[f32], size: f32, look: impl Into<Look<'l>>) -> Self {
        let wrapped: Look = look.into();
        let look = wrapped.look;
        let spacing = look.spacing.max(0.0) as f32;
        let mut heights: Vec<f32> = rows.iter().zip(sides).map(|(row, &side)| row.height_beside(side, size, look)).collect();
        let (lines, pitches): (Vec<Vec<String>>, Vec<f32>) = rows.iter().map(|row| row.broken_lines(size, wrapped)).unzip();
        let mut below: Vec<f32> = lines.iter().zip(pitches).map(|(lines, pitch)| lines.len().saturating_sub(1) as f32 * pitch).collect();
        // In one row, every entry is as tall as the tallest, so their first lines share one line;
        // a block of nested sizes keeps its own height. So do the names over them.
        if matches!(rows.first(), Some(LegendRow::OneRow)) {
            let entry = |row: &LegendRow| matches!(row, LegendRow::Plain(..) | LegendRow::Class(..));
            let name = |row: &LegendRow| matches!(row, LegendRow::Head(..) | LegendRow::Under);
            for alike in [&entry as &dyn Fn(&LegendRow) -> bool, &name] {
                let most = |of: &[f32]| rows.iter().zip(of).filter(|(row, _)| alike(row)).map(|(_, &h)| h).fold(0.0, f32::max);
                let (first, rest) = (most(&heights), most(&below));
                for ((row, height), below) in rows.iter().zip(&mut heights).zip(&mut below) {
                    if alike(row) {
                        (*height, *below) = (first, rest);
                    }
                }
            }
        }
        for ((row, height), below) in rows.iter().zip(&mut heights).zip(&below) {
            if !matches!(row, LegendRow::Break | LegendRow::OneRow) {
                *height += below + spacing;
            }
        }
        let texts = rows
            .iter()
            .zip(&lines)
            .map(|(row, lines)| match row {
                LegendRow::Picture(p, _) => (LEGEND_INDENT + picture_size(p).0) * size,
                _ => row.lines_width(lines, size, look),
            })
            .collect();
        RowSizes { size, heights, texts, patch: patch_width(look, size), spacing, lines, below }
    }

    /// These measures as a box `room` points wide draws the rows: a legend picture wider than it,
    /// after its indent, narrowed to it and shortened with it, as [`legend_picture`] draws it
    /// ([`picture_scale`]); one that can't be narrowed to anything keeps its size.
    fn narrowed(mut self, rows: &[LegendRow], room: f32) -> Self {
        for ((row, height), width) in rows.iter().zip(&mut self.heights).zip(&mut self.texts) {
            if let LegendRow::Picture(p, _) = row
                && *width > room
            {
                let (w, h) = picture_size(p);
                let k = ((room - LEGEND_INDENT * self.size).max(0.0) / w.max(1.0)).min(self.size);
                if k > 0.0 {
                    (*width, *height) = (LEGEND_INDENT * self.size + w * k, h * k + self.spacing);
                }
            }
        }
        self
    }
}

/// A legend's rows with their measures at one size: their point symbols' sides
/// ([`symbol_sides`]), their heights and their texts' widths ([`RowSizes`]). [`flow`],
/// [`balanced`], [`widest`] and [`measure_within`] take a row's size only from these, so the drawing and
/// the fit lay rows out by the one rule, and every column count tried at a size reuses its
/// measures. Each slice is as long as the rows.
#[derive(Clone, Copy)]
pub(super) struct Measured<'m, 'a> {
    rows: &'m [LegendRow<'a>],
    sides: &'m [f32],
    heights: &'m [f32],
    texts: &'m [f32],
    lines: &'m [Vec<String>],
    below: &'m [f32],
    /// How many times the default the rows are measured at ([`legend_size`]).
    size: f32,
    /// Its patches' width and the room under each row ([`RowSizes`]).
    patch: f32,
    spacing: f32,
}

impl<'m, 'a> Measured<'m, 'a> {
    /// `rows` beside their point symbols' `sides`, with their `sizes` at one size.
    pub(super) fn new(rows: &'m [LegendRow<'a>], sides: &'m [f32], sizes: &'m RowSizes) -> Self {
        Measured {
            rows,
            sides,
            heights: &sizes.heights,
            texts: &sizes.texts,
            lines: &sizes.lines,
            below: &sizes.below,
            size: sizes.size,
            patch: sizes.patch,
            spacing: sizes.spacing,
        }
    }

    /// Its rows in `range`, with their measures.
    fn part(self, range: std::ops::Range<usize>) -> Self {
        let cut = |v: &'m [f32]| v.get(range.clone()).unwrap_or_default();
        let rows = self.rows.get(range.clone()).unwrap_or_default();
        Measured {
            rows,
            sides: cut(self.sides),
            heights: cut(self.heights),
            texts: cut(self.texts),
            lines: self.lines.get(range.clone()).unwrap_or_default(),
            below: cut(self.below),
            size: self.size,
            patch: self.patch,
            spacing: self.spacing,
        }
    }

    /// The rows of each column, from where they start, with their measures.
    fn parts(self, starts: &[usize]) -> impl Iterator<Item = Self> {
        column_ranges(starts, self.rows.len()).map(move |range| self.part(range))
    }
}

/// The rows `m` laid into at most `columns` columns `limit` points high: the row each column
/// starts at, and whether they all fit. A layer's name stays with the row under it; a row taller
/// than `limit` has a column to itself, and the last column takes what is left. Rows with a
/// [`LegendRow::Break`] among them are in the columns those open, whatever `columns` says; they
/// fit when none of those is taller than `limit`. A heading's block stays whole when it is no
/// taller than a column can hold, `capacity` points (#5196), which can be more than `limit`: the
/// height [`balanced`] tries, or the room.
pub(super) fn flow(m: Measured, columns: usize, limit: f32, capacity: f32) -> (Vec<usize>, bool) {
    // A thousandth of a row's slack, as the rows have when drawn; and the room under a column's
    // last row, which it doesn't need.
    let slack = LEGEND_ROW * m.size * 1e-3 + m.spacing;
    let (limit, capacity) = (limit + slack, capacity + slack);
    let rows = m.rows;
    if broken(rows) {
        // The one at the first row opens none: the first column starts there anyway.
        let opened = rows.iter().enumerate().skip(1).filter(|(_, row)| matches!(row, LegendRow::Break));
        let starts: Vec<usize> = std::iter::once(0).chain(opened.map(|(i, _)| i)).collect();
        let fits = m.parts(&starts).all(|part| part.heights.iter().copied().sum::<f32>() <= limit);
        return (starts, fits);
    }
    let (mut starts, mut used, mut fits, mut i) = (vec![0], 0.0f32, true, 0);
    while i < rows.len() {
        let end = match rows[i] {
            LegendRow::Head(..) => (i + 2).min(rows.len()),
            LegendRow::Heading(_) => block_part(m, i, capacity),
            _ => i + 1,
        };
        let part: f32 = m.heights.get(i..end).unwrap_or_default().iter().copied().sum();
        if used > 0.0 && used + part > limit && starts.len() < columns {
            starts.push(i);
            used = 0.0;
        }
        used += part;
        fits &= used <= limit;
        i = end;
    }
    (starts, fits)
}

/// Where the rows `m` that go into a column together from the heading at `i` end (#5196): its whole
/// block when that is no taller than a column holds, `capacity`; else the heading with the first
/// entry under it (a layer's name with the row under that), the rest flowing on as rows do.
fn block_part(m: Measured, i: usize, capacity: f32) -> usize {
    let rows = m.rows;
    let block_end = rows.iter().skip(i + 1).position(|row| matches!(row, LegendRow::Heading(_))).map_or(rows.len(), |k| i + 1 + k);
    if m.heights.get(i..block_end).unwrap_or_default().iter().sum::<f32>() <= capacity {
        return block_end;
    }
    let first = if matches!(rows.get(i + 1), Some(LegendRow::Head(..))) { i + 3 } else { i + 2 };
    first.min(block_end)
}

/// Whether a legend's rows say where their columns start.
fn broken(rows: &[LegendRow]) -> bool {
    rows.iter().any(|row| matches!(row, LegendRow::Break | LegendRow::OneRow))
}

/// The rows `m` laid into at most `columns` columns as evenly as they go: where each starts
/// ([`flow`]), and the height of the tallest, in points. A heading's block no taller than a column
/// holds, `capacity` points (the room, or without one [`f32::INFINITY`]), stays whole (#5196).
pub(super) fn balanced(m: Measured, columns: usize, capacity: f32) -> (Vec<usize>, f32) {
    let total: f32 = m.heights.iter().copied().sum::<f32>() - m.spacing;
    let (mut low, mut high) = (total / columns as f32, total);
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if flow(m, columns, middle, capacity).1 {
            high = middle;
        } else {
            low = middle;
        }
    }
    let starts = flow(m, columns, high, capacity).0;
    // The room under each column's last row left out.
    let tallest = m.parts(&starts).map(|part| (part.heights.iter().copied().sum::<f32>() - m.spacing).max(0.0)).fold(0.0f32, f32::max);
    (starts, tallest)
}

/// The rows of each column, from where they start.
#[cfg(test)]
pub(super) fn column_parts<'r, 'a>(rows: &'r [LegendRow<'a>], starts: &'r [usize]) -> impl Iterator<Item = &'r [LegendRow<'a>]> {
    column_ranges(starts, rows.len()).map(|range| rows.get(range).unwrap_or_default())
}

/// Where each column's rows run, from where they start, the last to the `len`th row.
fn column_ranges(starts: &[usize], len: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
    starts.iter().enumerate().map(move |(k, &start)| start..starts.get(k + 1).copied().unwrap_or(len))
}

/// The widest of a column's rows `m`, in points.
pub(super) fn widest(m: Measured) -> f32 {
    let column = swatch_column(m.sides.iter().copied(), m.patch);
    m.rows.iter().zip(m.texts).map(|(row, &text)| row.width(column, m.size, text)).fold(0.0, f32::max)
}

/// The stacked strokes a legend's class row draws: its class's own, else its layer's, as
/// [`rustgis_map::Layer::strokes`] finds them for a feature.
pub(super) fn row_strokes<'a>(l: &'a rustgis_map::Layer, en: &'a LegendEntry) -> &'a [rustgis_map::LineStroke] {
    if en.strokes.is_empty() { &l.line_strokes } else { &en.strokes }
}

/// The stacked fills a legend's class row draws: its class's own, else its layer's, as
/// [`rustgis_map::Layer::fills`] finds them for a feature.
pub(super) fn row_fills<'a>(l: &'a rustgis_map::Layer, en: &'a LegendEntry) -> &'a [rustgis_map::fills::FillLayer] {
    if en.fills.is_empty() { &l.fill_layers } else { &en.fills }
}

/// The width of a legend's column of swatches beside point symbols `sides` points across
/// ([`LegendRow::symbol_side`]), its patches `patch` points wide ([`patch_width`]), in points: it
/// grows to hold the widest point symbol, so the labels line up.
pub(super) fn swatch_column(sides: impl IntoIterator<Item = f32>, patch: f32) -> f32 {
    sides.into_iter().fold(patch, f32::max)
}

/// A legend picture's size in points (a pixel a point).
pub(super) fn picture_size(p: &rustgis_tiles::cache::Payload) -> (f32, f32) {
    match p {
        rustgis_tiles::cache::Payload::Image(pm) => (pm.width() as f32, pm.height() as f32),
        _ => (0.0, 0.0),
    }
}

/// Whether a legend lists a WMS or WMTS layer: drawn, and with a legend.
pub fn tile_listed(t: &rustgis_map::TileLayer) -> bool {
    t.draws() && t.opacity > 0.0 && !t.legends.is_empty()
}

thread_local! {
    /// Whether [`held_pictures`] runs on this thread.
    static HELD_PICTURES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `f`, in which a legend lists the service pictures already held and asks for none: for a check of
/// a legend by a command that says nothing of connecting. One not held counts as on its way.
pub fn held_pictures<T>(f: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            HELD_PICTURES.set(self.0);
        }
    }
    let _restore = Restore(HELD_PICTURES.replace(true));
    f()
}

/// A WMS or WMTS layer's legend picture for the map at 1:`scale`, as the Layers pane shows it:
/// the first of its legends there that is a picture. `None` while the one to show is still on
/// its way (`pending` then set), or when none can be shown. The addresses come from a service or
/// a project, so they are checked as the layer's own are.
pub(super) fn tile_legend(
    t: &rustgis_map::TileLayer,
    scale: f64,
    pending: &mut bool,
) -> Option<std::sync::Arc<rustgis_tiles::cache::Payload>> {
    use rustgis_tiles::cache::{self, Payload, State, Want};
    for l in rustgis_data::ogc::legends_at(&t.legends, scale) {
        if rustgis_tiles::address::check(&l.url, Some(&t.url)).is_err() {
            continue;
        }
        let state = if HELD_PICTURES.get() {
            cache::peek(&l.url).map_or_else(|| cache::peek_failure(&l.url).map_or(State::Pending, State::Failed), State::Ready)
        } else {
            cache::get(&l.url, Want::Image)
        };
        match state {
            // No larger than the Layers pane shows one.
            State::Ready(p) if matches!(&*p, Payload::Image(pm) if pm.width() <= MAX_LEGEND_SIDE && pm.height() <= MAX_LEGEND_SIDE) => {
                return Some(p);
            }
            State::Pending => {
                *pending = true;
                return None;
            }
            // The next, if there is one.
            _ => {}
        }
    }
    None
}

/// Whether a legend picture `map`'s WMS and WMTS layers show at 1:`scale` is still on its way
/// (asking for those not yet asked for); those `exclude` names aren't listed, so aren't waited for.
pub fn tile_legends_pending(map: &Map, scale: f64, exclude: &[String]) -> bool {
    let mut pending = false;
    for t in map.tiles.iter().filter(|t| tile_listed(t) && !exclude.iter().any(|n| n.eq_ignore_ascii_case(&t.name))) {
        let _ = tile_legend(t, scale, &mut pending);
    }
    pending
}

/// Whether an element lies at least partly on `layout`'s page. The page's drawing and the redraw
/// gate ([`legends_pending`]) share this one test, in millimetres, so no drawing resolution can make
/// them disagree about a legend at the page's edge.
pub(super) fn on_page(layout: &Layout, e: &rustgis_map::layout::Element) -> bool {
    e.x + e.w > 0.0 && e.y + e.h > 0.0 && e.x < layout.width && e.y < layout.height
}

/// Whether a legend on the page `layout` lists a WMS or WMTS layer whose legend picture is still
/// on its way, at its frame's scale. The interactive page is drawn again once it lands. A legend
/// wholly off the page shows none of its pictures, so it is not waited for.
pub fn legends_pending(layout: &Layout, maps: &[Map]) -> bool {
    // Where the page draws each legend (#3925).
    let layout = &*super::anchored_page(layout, maps);
    layout.elements.iter().filter(|e| e.visible && on_page(layout, e)).any(|e| {
        let ElementKind::Legend { frame, exclude, .. } = &e.kind else { return false };
        let Some(ElementKind::MapFrame { map, center, scale, bearing, pitch, .. }) = layout.element(*frame).map(|f| &f.kind) else {
            return false;
        };
        let Some(m) = maps.iter().find(|m| m.name.eq_ignore_ascii_case(map)) else { return false };
        let cam = frame_camera(m, *center, *scale, *bearing, *pitch);
        tile_legends_pending(m, m.ground_res_at(&cam) / rustgis_geom::PIXEL_M, exclude)
    })
}

/// Refuses an export stopped during a legend wait, or that drew a legend whose picture was still
/// on its way: it stays refused if the picture lands afterwards, as the file would still lack it.
/// The browser cannot wait; it asks the caller to export again once the pictures land.
pub(crate) fn finish_legends() -> Result<(), String> {
    rustgis_data::progress::check().map_err(|e| e.to_string())?;
    if crate::cancel::requested() {
        return Err(rustgis_data::DataError::Cancelled.to_string());
    }
    if LEGEND_MISSING.get() {
        return Err(
            "legend pictures were still on their way when the export stopped waiting for them; export again once they arrive".into()
        );
    }
    Ok(())
}

/// How long an export waits, natively, for all the legend pictures it shows.
pub(super) const LEGEND_WAIT: web_time::Duration = web_time::Duration::from_secs(30);

thread_local! {
    /// While an export draws on this thread: `Some`, holding the deadline for its legend pictures
    /// once its first legend has waited. Every page, element and fallback picture of that export
    /// shares it.
    pub(super) static LEGEND_BUDGET: std::cell::Cell<Option<Option<web_time::Instant>>> = const { std::cell::Cell::new(None) };
    /// Whether a legend of the export drawing on this thread was drawn without a picture.
    pub(super) static LEGEND_MISSING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A shorter [`LEGEND_WAIT`] for a test to reach.
    #[cfg(test)]
    pub(super) static TEST_LEGEND_WAIT: std::cell::Cell<Option<web_time::Duration>> = const { std::cell::Cell::new(None) };
}

/// Ends the budget [`legend_budget`] opened when dropped, even by a panic.
pub(crate) struct LegendBudget(bool);

impl Drop for LegendBudget {
    fn drop(&mut self) {
        if self.0 {
            LEGEND_BUDGET.set(None);
            LEGEND_MISSING.set(false);
        }
    }
}

/// Opens one legend-wait budget for the export drawing on this thread, unless one is open (an
/// export of several pages or elements, each drawn through its own call, shares it).
pub(crate) fn legend_budget() -> LegendBudget {
    let opened = LEGEND_BUDGET.get().is_none();
    if opened {
        LEGEND_BUDGET.set(Some(None));
        LEGEND_MISSING.set(false);
    }
    LegendBudget(opened)
}

/// A legend the page drew wider or taller than the room its title leaves in its box
/// ([`unfitted_legends`]): the columns its rows were drawn in, as set or as its fit
/// ([`fit_legend`]) left them, and what they lost.
#[derive(Clone, Debug, PartialEq)]
pub struct UnfittedLegend {
    /// The legend element's id.
    pub id: u32,
    /// The legend element's name, as the layout holds it.
    pub name: String,
    pub fit: LegendFit,
    /// The columns its rows were drawn in.
    pub columns: usize,
    pub too_wide: bool,
    pub too_tall: bool,
    /// The rows its drawing left out, counted by the layer each belongs to (its own name, empty for
    /// a layer without one), in the order first met ([`Fitted::left_out`]); empty unless `too_tall`.
    pub left_out: Vec<(String, usize)>,
}

thread_local! {
    /// While [`unfitted_legends`] runs on this thread: the legends drawn that don't fit, each
    /// element once for each way it didn't.
    static UNFITTED: std::cell::RefCell<Option<Vec<UnfittedLegend>>> = const { std::cell::RefCell::new(None) };
}

/// Ends the list [`unfitted_legends`] opened when dropped, even by a panic.
struct UnfittedList(bool);

impl Drop for UnfittedList {
    fn drop(&mut self) {
        if self.0 {
            UNFITTED.set(None);
        }
    }
}

/// `f`, and the legends that the pages it drew on this thread drew wider or taller than their
/// boxes, each element once for each way it was (too wide, too tall or both: a map series draws a
/// legend a page, and it can fail differently on two), the first time it was, with the columns of
/// that page: what an export says of them, as setting the legend said it, since one can stop
/// fitting after it is set (a layer added to its map, its frame's scale changed, a legend picture
/// arrived). A call inside another lists nothing and leaves its legends to the outer one.
pub fn unfitted_legends<T>(f: impl FnOnce() -> T) -> (T, Vec<UnfittedLegend>) {
    let opened = UNFITTED.with_borrow_mut(|u| {
        let none = u.is_none();
        if none {
            *u = Some(Vec::new());
        }
        none
    });
    let _list = UnfittedList(opened);
    let out = f();
    let listed = if opened { UNFITTED.with_borrow_mut(Option::take).unwrap_or_default() } else { Vec::new() };
    (out, listed)
}

/// Lists the legend `id` named `name` under `fit`, drawn as `fitted`, while [`unfitted_legends`]
/// runs.
pub(super) fn unfitted((id, name): (u32, &str), fit: LegendFit, fitted: &Fitted) {
    UNFITTED.with_borrow_mut(|u| {
        if let Some(listed) = u
            && !listed.iter().any(|l| (l.id, l.too_wide, l.too_tall) == (id, fitted.too_wide, fitted.too_tall))
        {
            listed.push(UnfittedLegend {
                id,
                name: name.to_string(),
                fit: fit.kept(),
                columns: fitted.columns,
                too_wide: fitted.too_wide,
                too_tall: fitted.too_tall,
                left_out: fitted.left_out.clone(),
            });
        }
    });
}

/// When the open budget's legend wait ends, started by the first legend that waits.
pub(super) fn legend_deadline() -> web_time::Instant {
    #[cfg(test)]
    let wait = TEST_LEGEND_WAIT.get().unwrap_or(LEGEND_WAIT);
    #[cfg(not(test))]
    let wait = LEGEND_WAIT;
    let fresh = web_time::Instant::now() + wait;
    match LEGEND_BUDGET.get() {
        Some(Some(deadline)) => deadline,
        Some(None) => {
            LEGEND_BUDGET.set(Some(Some(fresh)));
            fresh
        }
        None => fresh,
    }
}

/// Waits (natively, until `deadline`) for the legend pictures a legend of `map` at 1:`scale`
/// shows, as a frame waits for its tiles: a page needs them all. Only for those: not for the
/// cache's other fetches, nor for a layer the legend leaves out (`exclude`). `None` when the
/// run was cancelled meanwhile.
pub(super) fn wait_for_tile_legends(map: &Map, scale: f64, exclude: &[String], deadline: web_time::Instant) -> Option<()> {
    // In the browser, which can't wait, the page draws what has arrived.
    while cfg!(not(target_arch = "wasm32")) && web_time::Instant::now() < deadline && tile_legends_pending(map, scale, exclude) {
        if crate::cancel::requested() || rustgis_data::progress::check().is_err() {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    Some(())
}

/// The widest and tallest legend picture shown, in pixels, as in the Layers pane, and the largest
/// side of a legend's point symbol, in points.
pub(super) const MAX_LEGEND_SIDE: u32 = 2048;

/// The outline of a raster class's swatch in a legend, as the Layers pane draws one around it.
pub(super) const RASTER_SWATCH_EDGE: Rgba = Rgba::rgb(0x80, 0x80, 0x80);
/// A legend row's height, in points.
pub(super) const LEGEND_ROW: f32 = 15.0;
/// A legend's title, layers' names and classes' labels, in points, at its default text size; the
/// room its title takes, in rows; and how far a class's swatch and a name's or label's text sit
/// in, in points. Measuring and drawing a legend both take them, times its size ([`legend_size`]).
pub(super) const LEGEND_TITLE_PT: f32 = 12.0;
pub(super) const LEGEND_NAME_PT: f32 = 9.0;
pub(super) const LEGEND_LABEL_PT: f32 = 8.5;
/// A heading's text (#5196), between a layer's name and the title, as the title is bold.
pub(super) const LEGEND_HEADING_PT: f32 = 10.5;
pub(super) const LEGEND_TITLE_ROWS: f32 = 1.3;
pub(super) const LEGEND_INDENT: f32 = 6.0;
pub(super) const LEGEND_LABEL_INDENT: f32 = 12.0;
/// A legend swatch's width, in points.
pub(super) const LEGEND_SWATCH: f32 = 16.0;
/// The room between a legend's columns, in points.
pub(super) const LEGEND_COLUMN_GAP: f32 = 10.0;

/// The step a fit that shrinks a legend's text takes it down by, in points.
pub(super) const LEGEND_FIT_STEP_PT: f64 = 0.25;

/// The columns and text size [`fit_legend`] draws a legend's rows at, and whether its rows are
/// still wider or taller than its room there.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Fitted {
    /// 1 to [`MAX_LEGEND_COLUMNS`].
    pub(super) columns: usize,
    /// How many times the default its rows are drawn: [`legend_size`] of `text_size`, the very
    /// computation a legend's own size is made by, so a manual legend keeps its size bit for bit.
    pub(super) size: f32,
    /// In points, within [`LAYOUT_TEXT_SIZE`].
    pub(super) text_size: f64,
    /// The row each column starts at as the page draws them ([`drawn_starts`]), which its width
    /// is measured in: the drawing lays its rows out in these.
    starts: Vec<usize>,
    pub(super) too_wide: bool,
    pub(super) too_tall: bool,
    /// The rows the drawing left out, counted by the layer each belongs to, in the order first met
    /// ([`left_out_rows`]); empty unless `too_tall`.
    pub(super) left_out: Vec<(String, usize)>,
}

impl Fitted {
    /// A fit's verdict alone, for a test of what is listed.
    #[cfg(test)]
    pub(super) fn verdict(columns: usize, too_wide: bool, too_tall: bool) -> Fitted {
        Fitted { columns, size: 1.0, text_size: 9.0, starts: vec![0], too_wide, too_tall, left_out: Vec::new() }
    }

    /// Neither wider nor taller than its room.
    pub(super) fn fits(&self) -> bool {
        !self.too_wide && !self.too_tall
    }
}

/// Whether a legend's rows `measured` points across or down, `size` times the default, take more
/// than `room` points by more than a thousandth of a row: a measure that is no number never fits.
#[expect(clippy::neg_cmp_op_on_partial_ord, reason = "a measure that is no number compares as neither, and is to count as not fitting")]
pub(super) fn beyond(measured: f32, room: f32, size: f32) -> bool {
    !(measured <= room + LEGEND_ROW * size * 1e-3)
}

/// The one rule for the columns and text size a legend's `rows` are drawn at in a room of
/// `room_w` × `room_h` points (what its box leaves under its title), from its `columns` and its
/// `text_size` in points, at 1:`scale`. A candidate is measured as the page draws it: its
/// tallest column with its rows as even as they go in that many columns ([`balanced`]), and its
/// width in the columns its rows are then laid in within the room ([`drawn_starts`]), side by side
/// with their gaps ([`across`]); it fits when it is neither wider nor taller than the room by more
/// than a thousandth of a row. Too tall, its columns are filled in turn to the room's height, so
/// its width is that of those columns, not of the even ones. A legend picture wider than the room
/// is measured narrowed to it, as its column draws it ([`RowSizes::narrowed`]), where a manual
/// legend measures it a pixel a point, as it always has.
///
/// - Manual (and a value that is no fit): the columns and size as set.
/// - adjustSize: in the columns set, the size [`largest_fitting`] finds among `text_size` and the
///   sizes a quarter point apart below it down to [`LAYOUT_TEXT_SIZE`]'s least (the largest that
///   fits, as a rule); else that least.
/// - adjustColumns: at `text_size`, the fewest columns from those set up to [`MAX_LEGEND_COLUMNS`]
///   that fit; else the most whose width still fits across (those set when none does), so a fit
///   never adds a column the box hasn't the width for.
/// - adjustColumnsAndSize: the size found the same way at which some of those columns fit, in the
///   fewest that do; else the least size, in the most columns that fit across at it.
///
/// Rows with a [`LegendRow::Break`] among them are in the columns those open in every candidate
/// ([`flow`]), so only the size changes under a fit, and the columns returned are those (#3445).
///
/// A fitted legend is drawn as a manual legend of the columns and size returned, and `too_wide`
/// and `too_tall` say what still doesn't fit there. A room that is no number or below 0 is no room;
/// no rows always fit. At most 11 sizes are tried ([`largest_fitting`]), in at most
/// [`MAX_LEGEND_COLUMNS`] columns each: 66 layouts, whatever is asked. The rows' point symbols are
/// measured once, and their heights and texts once a size tried ([`Trials`]).
pub(super) fn fit_legend<'l>(
    rows: &[LegendRow],
    (columns, fit): (usize, LegendFit),
    (room_w, room_h): (f32, f32),
    (scale, text_size): (f64, f64),
    look: impl Into<Look<'l>>,
) -> Fitted {
    fit_measured(rows, &symbol_sides(rows, scale), (columns, fit), (room_w, room_h), (text_size, look.into())).0
}

/// [`fit_legend`] of `rows` beside their point symbols' `sides` ([`symbol_sides`]), and the rows'
/// measures at the size it picks, which the drawing lays them out by.
fn fit_measured(
    rows: &[LegendRow],
    sides: &[f32],
    (columns, fit): (usize, LegendFit),
    (room_w, room_h): (f32, f32),
    (text_size, look): (f64, Look),
) -> (Fitted, RowSizes) {
    let safe = |v: f32| if v.is_nan() { 0.0 } else { v.max(0.0) };
    let n = legend_columns_in_range(columns);
    let text_size = layout_text_in_range(text_size, LEGEND_TEXT_PT);
    let mut trials = Trials { rows, sides, room: (safe(room_w), safe(room_h)), sizes: Vec::new(), look };
    let fitted = match fit.kept() {
        LegendFit::Manual | LegendFit::Invalid => trials.at(n, text_size),
        LegendFit::AdjustSize => largest_fitting(text_size, |pt| {
            let f = trials.at(n, pt);
            let fits = f.fits();
            (f, fits)
        }),
        LegendFit::AdjustColumns => trials.columns_at(n, text_size).0,
        LegendFit::AdjustColumnsAndSize => largest_fitting(text_size, |pt| trials.columns_at(n, pt)),
    };
    let fitted = match fit.kept() {
        LegendFit::AdjustSize | LegendFit::AdjustColumnsAndSize if look.wrap.is_some() && !fitted.fits() => {
            trials.between(n, fit.kept(), text_size).unwrap_or(fitted)
        }
        _ => fitted,
    };
    let sizes = trials.take(fitted.size);
    (fitted, sizes)
}

/// What [`fit_measured`] tries a legend's rows at: the rows, their point symbols' sides, the room
/// they have (a number, 0 or more), and their measures at each size tried so far, which every
/// column count tried at that size shares.
struct Trials<'m, 'a> {
    rows: &'m [LegendRow<'a>],
    sides: &'m [f32],
    room: (f32, f32),
    sizes: Vec<RowSizes>,
    look: Look<'m>,
}

impl Trials<'_, '_> {
    /// The rows in `columns` columns at `pt` points, measured as the page draws them: as tall as
    /// their even columns ([`balanced`]), as wide as the columns they are laid in within the room
    /// ([`drawn_starts`]).
    fn at(&mut self, columns: usize, pt: f64) -> Fitted {
        let size = legend_size(pt);
        let sizes = self.take(size);
        let m = Measured::new(self.rows, self.sides, &sizes);
        let tallest = balanced(m, columns, self.room.1).1;
        let starts = drawn_starts(m, columns, tallest, self.room.1);
        let width = across(m, &starts);
        self.sizes.push(sizes);
        let listed = !self.rows.is_empty();
        let (too_wide, too_tall) = (listed && beyond(width, self.room.0, size), listed && beyond(tallest, self.room.1, size));
        let columns = if broken(self.rows) { starts.len() } else { columns };
        Fitted { columns, size, text_size: pt, starts, too_wide, too_tall, left_out: Vec::new() }
    }

    /// The rows' measures at `size` times the default as the room draws them
    /// ([`RowSizes::narrowed`]): those made before, else made now.
    fn take(&mut self, size: f32) -> RowSizes {
        match self.sizes.iter().position(|s| s.size.to_bits() == size.to_bits()) {
            Some(k) => self.sizes.swap_remove(k),
            None => RowSizes::of(self.rows, self.sides, size, self.look).narrowed(self.rows, self.room.0),
        }
    }

    /// For rows broken at a width (#3854), whose smaller text can make a row wider, as it puts
    /// more words on a line: when neither `text_size` nor the least size fits (what
    /// [`largest_fitting`] leaves then), the largest of the sizes between them that does, each
    /// tried in turn in `n` columns (or from `n` up under [`LegendFit::AdjustColumnsAndSize`]).
    /// None are tried when no name is broken at `text_size`, as none is at a smaller one and rows
    /// as they are only narrow with their text; nor when the rows are too tall at the least size
    /// in the most columns the fit may use, since a smaller text is never taller (both but for a
    /// name past the lines a text draws).
    fn between(&mut self, n: usize, fit: LegendFit, text_size: f64) -> Option<Fitted> {
        let start = self.take(legend_size(text_size));
        let breaks = start.lines.iter().any(|lines| !lines.is_empty());
        self.sizes.push(start);
        if !breaks {
            return None;
        }
        let least = *LAYOUT_TEXT_SIZE.start();
        let grows = fit == LegendFit::AdjustColumnsAndSize;
        let most = if grows && !broken(self.rows) { MAX_LEGEND_COLUMNS } else { n };
        if self.at(most, least).too_tall {
            return None;
        }
        let mut step = 1;
        loop {
            let pt = text_size - LEGEND_FIT_STEP_PT * f64::from(step);
            if pt <= least {
                return None;
            }
            let (fitted, fits) = if grows {
                self.columns_at(n, pt)
            } else {
                let fitted = self.at(n, pt);
                let fits = fitted.fits();
                (fitted, fits)
            };
            if fits {
                return Some(fitted);
            }
            // A size that doesn't fit is not drawn: its measures go, however many are tried.
            self.sizes.clear();
            step += 1;
        }
    }

    /// From `n` columns up at `pt` points: the fewest that fit, else the most that fit across,
    /// else `n`; and whether it fits.
    fn columns_at(&mut self, n: usize, pt: f64) -> (Fitted, bool) {
        let first = self.at(n, pt);
        // Broken into columns, the breaks set them: no other count is tried.
        if first.fits() || broken(self.rows) {
            let fits = first.fits();
            return (first, fits);
        }
        // The most beyond `n` that fit across; `n` itself when none does, whether or not it does.
        let mut across = None;
        for c in n + 1..=MAX_LEGEND_COLUMNS {
            let f = self.at(c, pt);
            if f.fits() {
                return (f, true);
            }
            if !f.too_wide {
                across = Some(f);
            }
        }
        (across.unwrap_or(first), false)
    }
}

/// Of `text_size` and the sizes a step ([`LEGEND_FIT_STEP_PT`]) apart below it down to
/// [`LAYOUT_TEXT_SIZE`]'s least (that least the last, where the steps skip it), one that `try_at`
/// says fits, found by halving the list, else the least. That is the largest that fits when a
/// smaller text fits wherever a larger one does, which holds but for a row moved to another column
/// by a rounding; then it can be a smaller size that fits, never one that doesn't. The list holds
/// at most 385 sizes, `text_size` being in range, so `try_at` is asked at most 11 times, where
/// trying each size in turn would ask up to 385. Each answer is one `try_at` measured, so a size
/// called fitting fits.
fn largest_fitting(text_size: f64, mut try_at: impl FnMut(f64) -> (Fitted, bool)) -> Fitted {
    let least = *LAYOUT_TEXT_SIZE.start();
    let most_steps = ((*LAYOUT_TEXT_SIZE.end() - least) / LEGEND_FIT_STEP_PT).ceil();
    let first = try_at(text_size);
    let steps = ((text_size - least) / LEGEND_FIT_STEP_PT).ceil().clamp(0.0, most_steps) as usize;
    if first.1 || steps == 0 {
        return first.0;
    }
    let (last, last_fits) = try_at(least);
    // The size `low` steps down doesn't fit; `high` steps down, the best so far, does.
    let (mut low, mut high, mut best) = (0, steps, last);
    if last_fits {
        while high - low > 1 {
            let middle = low + (high - low) / 2;
            let (f, fits) = try_at((text_size - LEGEND_FIT_STEP_PT * middle as f64).max(least));
            if fits {
                (high, best) = (middle, f);
            } else {
                low = middle;
            }
        }
    }
    best
}

/// The rows `dropped` (indices into `rows`) a legend too tall for its box left undrawn, counted by
/// the layer each belongs to, in the order first met. A layer's name counts under its own name, not
/// the label or count it shows; the column breaks, which take no room, count under none.
pub(super) fn left_out_rows(rows: &[LegendRow], dropped: &[usize]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for &i in dropped {
        let name = match rows.get(i) {
            // A heading goes only with the rows under it, which are counted.
            None | Some(LegendRow::Break | LegendRow::OneRow | LegendRow::Under | LegendRow::Heading(_) | LegendRow::Head("", _)) => {
                continue;
            }
            Some(LegendRow::Plain(l, ..) | LegendRow::Class(l, ..) | LegendRow::Sizes(l, ..) | LegendRow::Heat(l, ..)) => l.name.as_str(),
            Some(LegendRow::Head(owner, _) | LegendRow::Picture(_, owner)) => owner,
        };
        // A layer's rows are contiguous in `rows`, so the group just counted is almost always the
        // match; only a change of layer scans the groups.
        if let Some((_, c)) = out.last_mut().filter(|(n, _)| n == name) {
            *c += 1;
        } else if let Some((_, c)) = out.iter_mut().find(|(n, _)| n == name) {
            *c += 1;
        } else {
            out.push((name.to_string(), 1));
        }
    }
    out
}

/// The row each column of the rows `m` in `columns` columns starts at as the page draws them: as
/// even as they go when that is no taller than `room_h` points, the `tallest` of those even columns
/// ([`balanced`]); else each filled in turn to `room_h`, the last rows left out ([`flow`]).
pub(super) fn drawn_starts(m: Measured, columns: usize, tallest: f32, room_h: f32) -> Vec<usize> {
    flow(m, columns, tallest.min(room_h), room_h).0
}

/// How wide the rows `m` are in the columns starting at `starts`, side by side with their gaps, in
/// points: the widest of each column ([`widest`]).
pub(super) fn across(m: Measured, starts: &[usize]) -> f32 {
    column_widths(m, starts).iter().sum::<f32>() + LEGEND_COLUMN_GAP * m.size * starts.len().saturating_sub(1) as f32
}

/// How wide each of the columns of the rows `m` starting at `starts` is, in points, which the
/// fit measures and the drawing lays them out by.
pub(super) fn column_widths(m: Measured, starts: &[usize]) -> Vec<f32> {
    let parts: Vec<Measured> = m.parts(starts).collect();
    let mut widths: Vec<f32> = parts.iter().map(|&part| widest(part)).collect();
    let goes_on = |part: &Measured| part.rows.iter().any(|row| matches!(row, LegendRow::Under));
    // A name over several columns ([`in_one_row`]) has the room of all of them: its own column is as
    // wide as what is under it, and the last takes what the name is wider than them together.
    let mut first = 0;
    while let Some(part) = parts.get(first) {
        let end = first + 1 + parts.iter().skip(first + 1).take_while(|part| goes_on(part)).count();
        if end > first + 1 {
            let column = swatch_column(part.sides.iter().copied(), part.patch);
            let (mut name, mut under) = (0.0f32, 0.0f32);
            for (row, &text) in part.rows.iter().zip(part.texts) {
                let width = row.width(column, part.size, text);
                let most = if matches!(row, LegendRow::Head(..)) { &mut name } else { &mut under };
                *most = most.max(width);
            }
            if let Some(width) = widths.get_mut(first) {
                *width = under;
            }
            let gaps = LEGEND_COLUMN_GAP * m.size * (end - first - 1) as f32;
            let together = widths.get(first..end).unwrap_or_default().iter().sum::<f32>() + gaps;
            if let Some(last) = widths.get_mut(end - 1) {
                *last += (name - together).max(0.0);
            }
        }
        first = end;
    }
    widths
}

/// [`measure_within`] without a box: a heading's block is never split.
#[cfg(test)]
pub(super) fn measure(m: Measured, columns: usize) -> (f32, f32) {
    measure_within(m, columns, f32::INFINITY)
}

/// A legend's rows `m` laid into at most `columns` columns as evenly as they go ([`balanced`]): how
/// wide they are side by side with their gaps, and how tall the tallest, in points. In a box
/// `capacity` points high, a heading's block no taller than that stays whole and one taller is
/// split, as the drawing lays them (#5196).
fn measure_within(m: Measured, columns: usize, capacity: f32) -> (f32, f32) {
    #[cfg(test)]
    tests::LAYOUTS_MEASURED.with_borrow_mut(|n| {
        if let Some(n) = n {
            n.push(columns);
        }
    });
    let (starts, height) = balanced(m, columns, capacity);
    (across(m, &starts), height)
}

/// Every class of a layer, whatever a frame draws of it: a classified raster's (#1679), or its
/// renderer's with the sizes of its points after them.
fn every_class(l: &rustgis_map::Layer) -> Vec<LegendEntry> {
    if l.is_raster() { raster_classes(l, true).unwrap_or_default() } else { l.with_size_legend(l.renderer.legend()) }
}

/// The labels of every class row a legend can list for a layer, those a legend can give its own
/// text to (#3187): its classes, its missing-value row (drawn only under `show_no_data`) and its
/// diagram's categories. Empty for a layer with none of these, whose row bears its name.
pub fn class_row_labels(l: &rustgis_map::Layer) -> Vec<String> {
    // A heat map is listed by its colour bar, which has no classes.
    if !legend_lists(l) || l.heat_map().is_some() {
        return Vec::new();
    }
    let mut entries = every_class(l);
    entries.extend(l.renderer.no_data_legend(&l.dataset, None));
    if let Some(d) = &l.diagram {
        entries.extend(d.legend(l.geometry_type()));
    }
    entries.into_iter().map(|e| e.label).collect()
}

/// The symbols of a layer's class rows (its classes, size-by rows, classified raster classes and
/// diagram categories, without its missing-value row), in the same order as [`class_row_labels`],
/// for the Format pane's patch colour buttons (#3735).
pub fn class_row_symbols(l: &rustgis_map::Layer) -> Vec<(String, rustgis_map::Symbol)> {
    // A heat map is listed by its colour bar, which has no classes.
    if !legend_lists(l) || l.heat_map().is_some() {
        return Vec::new();
    }
    let mut entries = every_class(l);
    if let Some(d) = &l.diagram {
        entries.extend(d.legend(l.geometry_type()));
    }
    entries.into_iter().map(|e| (e.label, e.symbol)).collect()
}

/// [`legend_rows_headed`] under no headings, its rows alone.
#[cfg(test)]
pub(super) fn legend_rows<'a>(map: &'a Map, drawn: Option<&[(u32, Vec<LegendEntry>)]>, opts: &LegendOptions<'a>) -> Vec<LegendRow<'a>> {
    legend_rows_headed(map, drawn, opts, &[]).0
}

/// The rows of the legend of a frame's map. With `drawn` (from [`shown_legends`]) it shows what the
/// frame draws: only the layers listed there, with their classes. Without, every class of every
/// visible layer. `opts` leaves out `<all other values>`, the classes it hides and the layers it
/// names, either way, and without `names` the name over a layer's classes or its legend picture: a
/// layer drawn in one symbol keeps its row, whose name labels its swatch. With whether a WMS or
/// WMTS legend picture was still on its way when the lookup that makes its rows was made (the row
/// is then left out).
///
/// Under `headings` (#5196): what no heading names first, as the map orders it, then each heading
/// over its block, those of no row left out; in a block, its rows in the map's order, a layer's
/// name over its classes in each block that has some. Headings lay out the columns themselves: a
/// legend with any has no column breaks and no single row. With what the headings name that no row
/// under them shows, each as `"<heading>": layer '<name>'` or `"<heading>": class '<label>' of
/// '<layer>'`.
pub(super) fn legend_rows_headed<'a>(
    map: &'a Map,
    drawn: Option<&[(u32, Vec<LegendEntry>)]>,
    opts: &LegendOptions<'a>,
    headings: &'a [LegendHeading],
) -> (Vec<LegendRow<'a>>, bool, Vec<String>) {
    let mut blocks = Blocks { headings, ..Blocks::default() };
    let mut missing = false;
    let excluded = |name: &str| opts.exclude.iter().any(|n| n.eq_ignore_ascii_case(name));
    let mut rows = Vec::new();
    // Where each item's rows start, and the name among `column_breaks` it bears (#3445).
    let mut items = Vec::new();
    // In the order the map draws them and the Layers pane lists them, top first; those the legend
    // orders (#3279) come before the others, in its order. The sort is stable, so layers sharing a
    // name keep the map's.
    let mut stack = map.stack();
    if !opts.layer_order.is_empty() {
        stack.sort_by_cached_key(|item| {
            let name = match *item {
                rustgis_map::Drawn::Layer(i) => map.layers.get(i).map(|l| &l.name),
                rustgis_map::Drawn::Tile(i) => map.tiles.get(i).map(|t| &t.name),
            };
            name.map_or(usize::MAX, |n| legend_place(opts.layer_order, n))
        });
    }
    for item in stack {
        let name = match item {
            rustgis_map::Drawn::Layer(i) => map.layers.get(i).map(|l| &l.name),
            rustgis_map::Drawn::Tile(i) => map.tiles.get(i).map(|t| &t.name),
        };
        let breaks_at = name.and_then(|n| opts.column_breaks.iter().position(|b| b.eq_ignore_ascii_case(n)));
        items.push((rows.len(), breaks_at));
        blocks.next_item(&rows, name.map_or("", String::as_str));
        let l = match item {
            rustgis_map::Drawn::Layer(i) => match map.layers.get(i) {
                Some(l) => l,
                None => continue,
            },
            // A WMS or WMTS layer's legend is its service's picture, whatever the frame draws of it.
            rustgis_map::Drawn::Tile(i) => {
                if let Some(t) = map.tiles.get(i).filter(|t| tile_listed(t) && !excluded(&t.name))
                    && let Some(p) = tile_legend(t, opts.scale, &mut missing)
                {
                    if opts.names {
                        rows.push(LegendRow::Head(&t.name, opts.shown(&t.name).into()));
                    }
                    rows.push(LegendRow::Picture(p, &t.name));
                }
                continue;
            }
        };
        if !(map.shows(l) && legend_lists(l) && !excluded(&l.name)) {
            continue;
        }
        // A streamed layer read whole for its numbers lists what the whole source gives.
        let streamed = opts.counts.and_then(|c| c.streamed.iter().find(|(id, _)| *id == l.id));
        let (mut entries, total) = if let Some((_, shown)) = streamed {
            let Some((entries, total)) = shown else { continue };
            (entries.clone(), Some(*total))
        } else {
            let listed = match drawn {
                Some(d) => match d.iter().find(|(id, _)| *id == l.id) {
                    Some((_, entries)) => Some(entries),
                    None => continue,
                },
                None => None,
            };
            // Counted from the features themselves, so only a vector layer holding all of them: a
            // streamed one holds the view's (#3237).
            let counted = opts
                .counts
                .filter(|_| !l.is_raster() && !l.dataset.windowed)
                .map(|c| l.counted_legend(opts.scale, c.env, listed.is_none(), opts.show_no_data));
            match counted {
                Some((entries, total)) => (entries, Some(total)),
                None => {
                    let mut entries = listed.map_or_else(|| every_class(l), Clone::clone);
                    if listed.is_none() && opts.show_no_data {
                        entries.extend(l.renderer.no_data_legend(&l.dataset, None));
                    }
                    (entries, None)
                }
            }
        };
        // A heat map's colour bar stands for the layer: its symbols, classes, sizes and diagram
        // aren't drawn (#5082). Its name stays without `names`, as the bar doesn't say what it is.
        if let Some(heat) = l.heat_map() {
            rows.push(LegendRow::Head(&l.name, counted_name(opts.shown(&l.name), total)));
            rows.push(LegendRow::Heat(l, heat));
            continue;
        }
        // The fallback row only (a class that happens to bear its name stays).
        if opts.hide_other && entries.iter().any(|e| e.fallback) {
            entries.retain(|e| !e.fallback);
            // Nothing left to show for this layer: leave it out rather than draw its plain swatch
            // (unless a diagram lists its categories below).
            if entries.is_empty() && l.diagram.is_none() {
                continue;
            }
        }
        // A layer with a diagram lists its categories under its classes.
        if let Some(d) = &l.diagram {
            entries.extend(d.legend(l.geometry_type()));
        }
        // The classes the legend leaves out, by the label the layer gives them (#3735): with none
        // left, the layer goes, as one whose fallback row alone is hidden does.
        if let Some(hidden) = opts.hidden_classes.of(&l.name).filter(|h| entries.iter().any(|e| h.contains(&e.label))) {
            entries.retain(|e| !hidden.contains(&e.label));
            if entries.is_empty() {
                continue;
            }
        }
        if entries.is_empty() {
            // A Unique Values layer that lists nothing draws nothing visible (#207); a raster has
            // no symbol of its own to show.
            if !l.is_raster() && !matches!(l.renderer, rustgis_map::Renderer::Unique { .. }) {
                let patch = opts.patches.of(&l.name).and_then(|p| match p {
                    LayerPatches::Layer(patch) => Some(*patch),
                    LayerPatches::Classes(_) => None,
                });
                rows.push(LegendRow::Plain(l, counted_name(opts.shown(&l.name), total), patch));
            }
            continue;
        }
        let nested = opts.sizes == LegendSizes::Nested && l.geometry_type() == GeometryType::Point;
        if !headings.is_empty() {
            // The labels the layer gives its class rows, in their order, before the legend's own.
            blocks.classes = entries.iter().filter(|e| !(nested && e.sized)).map(|e| e.label.clone()).collect();
            // Nested, its sizes make one row: it goes under the heading that names one of them.
            blocks.sizes = entries.iter().filter(|e| nested && e.sized).map(|e| e.label.clone()).collect();
        }
        if opts.names {
            // A one-symbol layer counts beside its name over its diagram's rows too; a classed
            // layer's numbers are on its rows.
            let single = matches!(l.renderer, rustgis_map::Renderer::Single(_));
            rows.push(LegendRow::Head(&l.name, counted_name(opts.shown(&l.name), total.filter(|_| single))));
        }
        // The legend's own text for a class, by the label the layer gives it (#3187), else the one
        // its look gives it; and the type its look sets for it, by that label too.
        let own = opts.class_labels.of(&l.name);
        let look = opts.look;
        let details = opts.details.and_then(|d| d.of(&l.name));
        let patches = opts.patches.of(&l.name);
        let entries = entries.into_iter().map(|mut en| {
            let typ = look.label_type(&l.name, &en.label);
            let patch = patches.and_then(|p| p.for_row(&en.label)).copied();
            // Its title comes before every other text (#5196); nested sizes keep their labels, which
            // is said.
            let detail = details.and_then(|d| d.get(&en.label));
            let title = detail.map(|d| d.title.as_str()).filter(|t| !t.is_empty() && !(nested && en.sized));
            let labelled = own.and_then(|o| o.get(&en.label)).map(String::as_str);
            let eclipsed = title.is_some() && labelled.is_some();
            // Bold unless the class has a type of its own.
            let typ = match typ {
                Some(t) => Some(std::borrow::Cow::Borrowed(t)),
                None => title.map(|_| std::borrow::Cow::Owned(LabelText { bold: true, ..look.label.clone() })),
            };
            if let Some(text) = title.or(labelled).or_else(|| look.label_of(&l.name, &en.label)) {
                en.label = text.to_string();
                en.numbers_from = None;
            }
            // After the text the row shows, whoever's it is.
            if let Some(n) = en.count {
                en.label = format!("{} ({n})", en.label);
            }
            (en, Own { typ, patch, detail, eclipsed })
        });
        if nested {
            // Its sizes make one block, where the first of them would be listed.
            let (mut sizes, mut at) = (Vec::new(), None);
            for (en, own) in entries {
                if en.sized {
                    at.get_or_insert(rows.len());
                    sizes.push((en, own));
                } else {
                    rows.push(LegendRow::Class(l, en, own));
                }
            }
            if let Some(at) = at {
                rows.insert(at, nested::block(l, sizes, opts.scale));
            }
        } else {
            rows.extend(entries.map(|(en, own)| LegendRow::Class(l, en, own)));
        }
    }
    if !headings.is_empty() {
        blocks.next_item(&rows, "");
        let (rows, unshown) = blocks.regroup(rows);
        return (rows, missing, unshown);
    }
    if opts.one_row {
        return (in_one_row(rows), missing, Vec::new());
    }
    // A column opens at the first item of each name that lists a row, so layers sharing a name
    // open one; the first rows start one already. No more than the most a legend takes. From the
    // last, so the places before it stay.
    let ends = items.iter().skip(1).map(|&(start, _)| start).chain([rows.len()]);
    let mut taken = vec![false; opts.column_breaks.len()];
    let opened: Vec<usize> = items
        .iter()
        .zip(ends)
        .filter(|&(&(start, _), end)| end > start)
        .filter_map(|(&(start, breaks_at), _)| {
            let first = !std::mem::replace(taken.get_mut(breaks_at?)?, true);
            (first && start > 0).then_some(start)
        })
        .take(MAX_LEGEND_COLUMNS - 1)
        .collect();
    for start in opened.into_iter().rev() {
        rows.insert(start, LegendRow::Break);
    }
    // Named layers set the columns even when they open none, which the first row's mark says.
    if !opts.column_breaks.is_empty() && !rows.is_empty() {
        rows.insert(0, LegendRow::Break);
    }
    (rows, missing, Vec::new())
}

/// The tag of a layer's name row ([`Blocks`]): it goes over its layer's rows in each block.
const NAME_ROW: usize = usize::MAX;

/// Which heading's block each of a legend's rows goes in (#5196), worked out as its rows are made.
#[derive(Default)]
struct Blocks<'h> {
    headings: &'h [LegendHeading],
    /// Each row's block (0 before every heading, `k + 1` under the `k`th) or [`NAME_ROW`], and the
    /// item (a layer, or a WMS or WMTS layer) it is of.
    tags: Vec<(usize, usize)>,
    /// The item whose rows come next, its name, and the labels its layer gives its class rows.
    item: usize,
    layer: String,
    classes: std::collections::VecDeque<String>,
    /// The labels of the sizes the item's nested sizes row ([`LegendRow::Sizes`]) shows.
    sizes: Vec<String>,
    /// What a row under each heading shows of what it names: the block, the layer's name in lower
    /// case, and the class.
    hits: std::collections::HashSet<(usize, String, Option<String>)>,
}

impl<'h> Blocks<'h> {
    /// Tags the rows made so far, then takes the item named `layer`, whose rows come next.
    fn next_item(&mut self, rows: &[LegendRow], layer: &str) {
        self.catch_up(rows);
        self.item += 1;
        layer.clone_into(&mut self.layer);
        self.classes.clear();
        self.sizes.clear();
    }

    /// Tags the rows of the item that are not yet: a class by its label, under the heading that
    /// names it, else under the one that names its layer, else before every heading.
    fn catch_up(&mut self, rows: &[LegendRow]) {
        let headings = self.headings;
        if headings.is_empty() || rows.len() <= self.tags.len() {
            return;
        }
        let lower = self.layer.to_ascii_lowercase();
        let of_layer = headings.iter().position(|h| h.layers.iter().any(|n| n.eq_ignore_ascii_case(&self.layer))).map_or(0, |k| k + 1);
        let names = |h: &LegendHeading, c: &String| h.classes.iter().any(|(n, cs)| n.eq_ignore_ascii_case(&self.layer) && cs.contains(c));
        // The first heading naming each of the layer's classes, so a row looks its label up.
        let mut first = std::collections::HashMap::<&str, usize>::new();
        for (k, h) in headings.iter().enumerate() {
            for c in h.classes.iter().filter(|(n, _)| n.eq_ignore_ascii_case(&self.layer)).flat_map(|(_, cs)| cs) {
                first.entry(c).or_insert(k);
            }
        }
        for row in rows.get(self.tags.len()..).unwrap_or_default() {
            let class = matches!(row, LegendRow::Class(..)).then(|| self.classes.pop_front()).flatten();
            let of_class = match row {
                LegendRow::Class(..) => class.as_ref().and_then(|c| first.get(c.as_str()).copied()),
                LegendRow::Sizes(..) => self.sizes.iter().filter_map(|c| first.get(c.as_str()).copied()).min(),
                _ => None,
            }
            .map(|k| k + 1);
            let block = match (row, of_class) {
                (LegendRow::Head(..), _) => NAME_ROW,
                (_, Some(block)) => {
                    // The sizes row shows each size its heading names.
                    let heading = block.checked_sub(1).and_then(|k| headings.get(k));
                    let shown = self.sizes.iter().filter(|c| matches!(row, LegendRow::Sizes(..)) && heading.is_some_and(|h| names(h, c)));
                    for c in class.into_iter().chain(shown.cloned()) {
                        self.hits.insert((block, lower.clone(), Some(c)));
                    }
                    // A layer its own heading names, its classes under it, shows there too.
                    if block == of_layer {
                        self.hits.insert((of_layer, lower.clone(), None));
                    }
                    block
                }
                _ => {
                    self.hits.insert((of_layer, lower.clone(), None));
                    of_layer
                }
            };
            self.tags.push((block, self.item));
        }
    }

    /// `rows`, tagged, laid in their blocks, and what the headings name that no row under them shows.
    fn regroup<'a>(self, rows: Vec<LegendRow<'a>>) -> (Vec<LegendRow<'a>>, Vec<String>)
    where
        'h: 'a,
    {
        let mut slots: Vec<Option<LegendRow<'a>>> = rows.into_iter().map(Some).collect();
        let mut out = Vec::with_capacity(slots.len() + self.headings.len());
        for block in 0..=self.headings.len() {
            let mut headed = false;
            let mut start = 0;
            while start < slots.len() {
                let item = self.tags.get(start).map_or(0, |t| t.1);
                let end = start + self.tags.iter().skip(start).take_while(|t| t.1 == item).count().max(1);
                let tags = self.tags.get(start..end).unwrap_or_default();
                if tags.iter().any(|t| t.0 == block) {
                    if !headed && let Some(h) = block.checked_sub(1).and_then(|k| self.headings.get(k)) {
                        out.push(LegendRow::Heading(h.text.as_str().into()));
                    }
                    headed = true;
                    for (slot, &(tag, _)) in slots.get_mut(start..end).unwrap_or_default().iter_mut().zip(tags) {
                        match slot {
                            Some(LegendRow::Head(owner, name)) if tag == NAME_ROW => out.push(LegendRow::Head(owner, name.clone())),
                            _ if tag == block => out.extend(slot.take()),
                            _ => {}
                        }
                    }
                }
                start = end;
            }
        }
        let unshown =
            headings_naming(self.headings, |k, layer, class| !self.hits.contains(&(k + 1, layer.to_ascii_lowercase(), class.cloned())));
        (out, unshown)
    }
}

/// What `headings` name that `left` (given the heading's place, the layer and the class) says is
/// left out, as a legend says it (#5196).
fn headings_naming(headings: &[LegendHeading], left: impl Fn(usize, &str, Option<&String>) -> bool) -> Vec<String> {
    let mut unshown = Vec::new();
    for (k, h) in headings.iter().enumerate() {
        unshown.extend(h.layers.iter().filter(|n| left(k, n, None)).map(|n| format!("\"{}\": layer '{n}'", h.text)));
        for (layer, classes) in &h.classes {
            let lost = classes.iter().filter(|c| left(k, layer, Some(c)));
            unshown.extend(lost.map(|c| format!("\"{}\": class '{c}' of '{layer}'", h.text)));
        }
    }
    unshown
}

/// Every name `headings` hold, as a legend that lists nothing says them unshown (#5196).
pub fn legend_headings_named(headings: &[LegendHeading]) -> Vec<String> {
    headings_naming(headings, |_, _, _| true)
}

/// `rows` with a column of its own for every entry, side by side in one row (#3487): a name stays over
/// the row under it. With names shown, the other columns leave that line free, so every entry is on
/// the one under the names: after an [`LegendRow::Under`] where the layer goes on, and after an
/// empty name for a layer drawn in one symbol, which has none over it.
pub(super) fn in_one_row(rows: Vec<LegendRow>) -> Vec<LegendRow> {
    let named = rows.iter().any(|row| matches!(row, LegendRow::Head(..)));
    let mut laid = Vec::with_capacity(rows.len() * 3);
    let mut under_a_name = false;
    for row in rows {
        if !under_a_name {
            laid.push(if laid.is_empty() { LegendRow::OneRow } else { LegendRow::Break });
            match row {
                LegendRow::Class(..) | LegendRow::Sizes(..) if named => laid.push(LegendRow::Under),
                LegendRow::Plain(..) if named => laid.push(LegendRow::Head("", "".into())),
                _ => {}
            }
        }
        under_a_name = matches!(row, LegendRow::Head(..));
        laid.push(row);
    }
    laid
}

/// A layer's name as its row shows it, ending in its number of features when the row counts them.
fn counted_name(name: &str, count: Option<u64>) -> std::borrow::Cow<'_, str> {
    count.map_or_else(|| name.into(), |n| format!("{name} ({n})").into())
}

/// A piece of a legend as it is laid out, in pixels: a text (its left, its middle, its size in
/// points and its type), a symbol's patch (in its box at `x`, `y`: a column of patches `w` wide,
/// the row `h` high, for the layer's symbol and the strokes and fills stacked on it, its patch
/// `patch` pixels wide and high), a point layer's sizes drawn nested (#3347), or a WMS or WMTS
/// layer's legend picture (at `y` in its column `r`, a pixel a point times `k`, cut at the
/// legend's bottom).
pub(super) enum Piece<'a> {
    Text {
        s: String,
        x: f32,
        cy: f32,
        pt: f32,
        t: LabelText,
    },
    Swatch {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        layer: &'a rustgis_map::Layer,
        /// What it is drawn as: its layer's geometry, or the form its own patch gives it.
        gt: GeometryType,
        symbol: rustgis_map::Symbol,
        strokes: Vec<rustgis_map::LineStroke>,
        fills: Vec<rustgis_map::fills::FillLayer>,
        patch: (f32, f32),
        /// The room left and right of it that holds nothing (pixels), which its ink may reach into.
        room: (f32, f32),
        /// What its class's row has of its own (#5196), and its code with the type it is written in.
        own: details::Given,
    },
    Sizes {
        x: f32,
        y: f32,
        w: f32,
        layer: &'a rustgis_map::Layer,
        block: Vec<(LegendEntry, nested::Ink)>,
        size: f32,
        text_x: f32,
        /// How many of them have details, which nested sizes don't show.
        detailed: usize,
    },
    /// A heat map's colour bar in its box.
    Heat {
        at: (f32, f32, f32, f32),
        layer: &'a rustgis_map::Layer,
        heat: &'a HeatMap,
    },
    Picture {
        r: Rect,
        y: f32,
        pic: std::sync::Arc<rustgis_tiles::cache::Payload>,
        k: f32,
    },
}

/// The pieces of the legend of a frame's map in `r`: its title and subtitle, and its rows
/// ([`legend_rows_headed`]) under them in `columns` columns, each as wide as its widest row, in the type,
/// patches and spacing its look sets. As even as they go in the height the box leaves; in less,
/// each is filled in turn and the last rows are left out. In a box too narrow they close up, so
/// that none is left out for it: long labels run into the next, and the last column's past the
/// box, as a long label does in one column. A `fit` other than manual first picks the columns and
/// text size its rows are drawn at in the room the title leaves ([`fit_legend`]); the title keeps
/// the legend's own size, and the rows are then laid out as a manual legend of those. Either way
/// its rows' point symbols are measured once, and their heights and texts once a size.
///
/// With `comma`, the page's decimal comma ([`Layout::decimal_comma`]), the numbers RustGIS writes in
/// its rows' labels take it. Whether a picture of its rows was still on its way, and what they were
/// laid out at ([`Fitted`]), which an export says when they don't fit ([`unfitted_legends`]).
pub(super) fn legend_pieces<'a>(
    r: Rect,
    map: &'a Map,
    ((title, subtitle), columns, fit, headings): ((&str, &str), usize, LegendFit, &'a [LegendHeading]),
    drawn: Option<&[(u32, Vec<LegendEntry>)]>,
    opts: LegendOptions<'a>,
    ppp: f32,
    comma: bool,
) -> (Vec<Piece<'a>>, bool, Fitted) {
    let look = opts.look;
    let mut out = Vec::new();
    let mut y = r.y();
    if !title.is_empty() {
        // Its middle where it always was, half a row down, the rest of its row under it.
        let line = title_row(look, opts.size) * ppp;
        let cy = y + (line - LEGEND_ROW * opts.size * 0.3 * ppp) / 2.0;
        let pt = type_size(&look.title, LEGEND_TITLE_PT, opts.size);
        out.push(Piece::Text { s: title.to_string(), x: r.x(), cy, pt, t: look.title.clone() });
        y += line;
    }
    if !subtitle.is_empty() {
        // At the legend's own size, as the title is: a fit shrinks the rows alone.
        let line = LEGEND_ROW * opts.size * ppp;
        let t = LabelText { size: 0.0, ..look.label.clone() };
        out.push(Piece::Text { s: subtitle.to_string(), x: r.x(), cy: y + line / 2.0, pt: LEGEND_LABEL_PT * opts.size, t });
        y += line;
    }
    let (mut rows, missing, _) = legend_rows_headed(map, drawn, &opts, headings);
    if comma {
        decimal_commas(&mut rows);
    }
    let sides = symbol_sides(&rows, opts.scale);
    let room_h = (r.bottom() - y) / ppp;
    // As set; or the columns and size a fit picks, its rows measured at that size already and laid
    // in the columns its width was measured in.
    let (opts, columns, sizes, starts, fitted) = match fit.kept() {
        LegendFit::Manual | LegendFit::Invalid => {
            let columns = legend_columns_in_range(columns);
            let sizes = RowSizes::of(&rows, &sides, opts.size, opts.look());
            let m = Measured::new(&rows, &sides, &sizes);
            let starts = drawn_starts(m, columns, balanced(m, columns, room_h).1, room_h);
            (opts, columns, sizes, starts, None)
        }
        _ => {
            let (fitted, sizes) = fit_measured(&rows, &sides, (columns, fit), (r.width() / ppp, room_h), (opts.text_size, opts.look()));
            let starts = fitted.starts.clone();
            (LegendOptions { size: fitted.size, text_size: fitted.text_size, ..opts }, fitted.columns, sizes, starts, Some(fitted))
        }
    };
    let m = Measured::new(&rows, &sides, &sizes);
    // Broken into columns, those it starts are its columns, whatever it was given.
    let columns = if broken(&rows) { starts.len() } else { columns };
    let gap = LEGEND_COLUMN_GAP * opts.size;
    let across = across(m, &starts) * ppp;
    let close_up = if across > r.width() { r.width() / across } else { 1.0 };
    let widths = column_widths(m, &starts);
    let mut x = r.x();
    // The rows it leaves out, by where they are in `rows`.
    let mut dropped: Vec<usize> = Vec::new();
    for (k, (part, range)) in m.parts(&starts).zip(column_ranges(&starts, rows.len())).enumerate() {
        // The last has the rest of the box's width.
        let right = if k + 1 < starts.len() { x + widths.get(k).copied().unwrap_or_default() * ppp * close_up } else { r.right() };
        let Some(column) = Rect::from_ltrb(x, y, right, r.bottom()) else {
            dropped.extend(range.start..rows.len());
            break;
        };
        // The room left of it that holds nothing: none at the box's edge, the gap between columns
        // as drawn after it.
        let lead = if k == 0 { 0.0 } else { gap * ppp * close_up };
        let stop = column_pieces(&mut out, column, part, (columns > 1, lead), &opts, ppp);
        dropped.extend(range.start + stop..range.end);
        x = right + gap * ppp * close_up;
    }
    // A legend says what its drawing lost: the rows left out, and columns closed up. One column's
    // long label, as set, is drawn past the box, none of it left out. A fit measures its pictures
    // before closed-up columns narrow them, so its rows too are left out only as drawn.
    let left_out = left_out_rows(&rows, &dropped);
    let too_tall = !dropped.is_empty();
    let fitted = match fitted {
        Some(f) => Fitted { too_tall, left_out, ..f },
        None => Fitted {
            columns,
            size: opts.size,
            text_size: opts.text_size,
            too_wide: columns > 1 && beyond(across / ppp, r.width() / ppp, opts.size),
            too_tall,
            left_out,
            starts,
        },
    };
    (out, missing, fitted)
}

/// Writes with a decimal comma the numbers RustGIS put in the class and size rows' labels, once
/// everything that names a class by its label has.
fn decimal_commas(rows: &mut [LegendRow]) {
    for row in rows {
        match row {
            LegendRow::Class(_, en, _) => en.decimal_comma(),
            LegendRow::Sizes(_, block) => block.iter_mut().for_each(|(en, _)| en.decimal_comma()),
            _ => {}
        }
    }
}

/// The legend of a frame's map ([`legend_pieces`]) drawn: its texts in `ink` unless their type
/// sets a colour, its patches as its look shapes them, a point layer's symbol drawn as the map
/// draws its points. Whether a picture of its rows was still on its way, and what they were drawn
/// at.
pub(super) fn legend_headed(
    pm: &mut Canvas,
    r: Rect,
    map: &Map,
    head_fit: ((&str, &str), usize, LegendFit, &[LegendHeading]),
    drawn: Option<&[(u32, Vec<LegendEntry>)]>,
    opts: LegendOptions,
    (ink, paper, halo): (Rgba, Rgba, TextHalo),
    ppp: f64,
    comma: bool,
) -> (bool, Fitted) {
    let ppp = ppp as f32;
    let (look, scale) = (opts.look, opts.scale);
    let (pieces, missing, fitted) = legend_pieces(r, map, head_fit, drawn, opts, ppp, comma);
    let mut undrawn = details::Undrawn::default();
    // Every halo first (#3722), under all the patches and letters, so a wide one covers none.
    if halo.on {
        for piece in &pieces {
            match piece {
                Piece::Text { s, x, cy, pt, t } => {
                    if let Some(h) = halo.drawn(t.color.unwrap_or(ink)) {
                        legend_text_halo(pm, s, (*x, *cy), *pt, t, h, ppp);
                    }
                }
                Piece::Sizes { y, block, size, text_x, .. } => {
                    if let Some(h) = halo.drawn(ink) {
                        nested::draw_halos(pm, *y, block, (*size, ppp), *text_x, h);
                    }
                }
                _ => {}
            }
        }
    }
    for piece in pieces {
        match piece {
            Piece::Text { s, x, cy, pt, t } => legend_text(pm, &s, x, cy, pt, &t, ink, ppp),
            Piece::Swatch { x, y, w, h, layer, gt, symbol, strokes, fills, patch, room, own } => {
                let opacity = map.layer_opacity(layer);
                let p = Patch { gt, w: patch.0, h: patch.1, set: look.patch_height > 0.0, look };
                swatch(pm, (x, y, w, h), layer, (&symbol, &strokes, &fills), (opacity, scale), &p, (ppp, p.w, room));
                let k = layer.size_factor(scale);
                if let Some((code, t)) = &own.code {
                    match details::code_in(code, t, (layer, &symbol), (x, y, w, h), &p, (ppp, k)) {
                        Ok((at, px)) => {
                            let under = details::under_code(layer, (&symbol, &fills), (w, h), &p, (ppp, k), (opacity, paper));
                            details::write_code(pm, code, at, px, t, rustgis_map::layout::chart_ink_on(under, paper));
                        }
                        Err(how) => undrawn.count([how]),
                    }
                }
                undrawn.count(own.unwritten);
            }
            Piece::Sizes { x, y, w, layer, block, size, text_x, detailed } => {
                undrawn.count(std::iter::repeat_n(details::Unwritten::Nested, detailed));
                nested::draw(pm, (x, y, w), (layer, block.as_slice()), (map.layer_opacity(layer), scale), (size, ppp), (text_x, ink));
            }
            Piece::Heat { at, layer, heat } => heat_bar(pm, at, &heat.ramp, map.layer_opacity(layer), ppp),
            Piece::Picture { r, y, pic, k } => {
                if let rustgis_tiles::cache::Payload::Image(pic) = &*pic {
                    legend_picture(pm, r, y, pic, k);
                }
            }
        }
    }
    undrawn.say();
    (missing, fitted)
}

/// [`legend_headed`] under no headings.
#[cfg(test)]
pub(super) fn legend_missing(
    pm: &mut Canvas,
    r: Rect,
    map: &Map,
    (head, columns, fit): ((&str, &str), usize, LegendFit),
    drawn: Option<&[(u32, Vec<LegendEntry>)]>,
    opts: LegendOptions,
    ink: Rgba,
    ppp: f64,
    comma: bool,
) -> (bool, Fitted) {
    legend_headed(pm, r, map, (head, columns, fit, &[]), drawn, opts, (ink, Rgba::rgb(0xFF, 0xFF, 0xFF), TextHalo::default()), ppp, comma)
}

/// [`legend_missing`], for a legend drawn at its own size: whether a picture of its rows was still
/// on its way.
#[cfg(test)]
pub(super) fn legend(
    pm: &mut Canvas,
    r: Rect,
    map: &Map,
    (title, columns): (&str, usize),
    drawn: Option<&[(u32, Vec<LegendEntry>)]>,
    opts: LegendOptions,
    ppp: f64,
) -> bool {
    legend_missing(pm, r, map, ((title, ""), columns, LegendFit::Manual), drawn, opts, INK, ppp, false).0
}

/// The pieces of a column of a legend: its rows `m` from the top of `r`, as many as fit, by their
/// measures (their symbols' sides and heights, measured once). With `name_with_class`, a layer's
/// name only with room for the class under it, as [`flow`] keeps them together. `lead` pixels left
/// of it hold nothing, which its swatches may reach into.
/// The first of its rows it left out, or their count when it holds them all.
fn column_pieces<'a>(
    out: &mut Vec<Piece<'a>>,
    r: Rect,
    m: Measured<'_, 'a>,
    (name_with_class, lead): (bool, f32),
    opts: &LegendOptions<'a>,
    ppp: f32,
) -> usize {
    let look = opts.look;
    let mut y = r.y();
    let size = m.size;
    let line = LEGEND_ROW * size * ppp;
    let gap = m.spacing * ppp;
    let sw = swatch_column(m.sides.iter().copied(), m.patch) * ppp;
    // A patch's size, across and down.
    let patch = (m.patch * ppp, patch_height(look, size) * ppp);
    let mut rows = m.rows.iter().zip(m.heights).enumerate().peekable();
    while let Some((at, (row, &row_height))) = rows.next() {
        if let LegendRow::Picture(p, _) = row {
            match &**p {
                rustgis_tiles::cache::Payload::Image(pic) => match picture_fit(r, y, pic, ppp * size) {
                    Some((h, whole)) => {
                        out.push(Piece::Picture { r, y, pic: p.clone(), k: ppp * size });
                        if !whole {
                            // Cut at the bottom.
                            return at;
                        }
                        y += h + gap;
                    }
                    // No room for it.
                    None => return at,
                },
                _ => continue,
            }
            continue;
        }
        // Its own height, the room under it left out.
        let height = (row_height * ppp - gap).max(0.0);
        // The rectangle's own bottom, which a sum of its top and height can miss by a rounding,
        // and a thousandth of a row's slack: a legend sized to its rows keeps the last one.
        if y + height > r.bottom() + line * 1e-3 {
            return at;
        }
        // A WMS or WMTS layer's name only with room for some of its picture under it.
        if let (LegendRow::Head(..), Some((_, (LegendRow::Picture(p, _), _)))) = (&row, rows.peek())
            && let rustgis_tiles::cache::Payload::Image(pic) = &**p
            && y + height + gap + picture_scale(r, pic, ppp * size) > r.bottom() + line * 1e-3
        {
            return at;
        }
        if let (true, LegendRow::Head(..), Some(&(_, (next, next_height)))) = (name_with_class, &row, rows.peek())
            && matches!(next, LegendRow::Class(..) | LegendRow::Sizes(..) | LegendRow::Heat(..))
            && y + row_height * ppp + next_height * ppp - gap > r.bottom() + line * 1e-3
        {
            return at;
        }
        // A heading only with room for the first entry of its block (#5196): the row under it, or a
        // layer's name with the row under that, a picture's by one row of its pixels.
        if let LegendRow::Heading(_) = row {
            let named = matches!(m.rows.get(at + 1), Some(LegendRow::Head(..)));
            let last = if named { at + 2 } else { at + 1 };
            let mut under: f32 = m.heights.get(at + 1..last).unwrap_or_default().iter().sum::<f32>() * ppp;
            under += match m.rows.get(last) {
                Some(LegendRow::Picture(p, _)) => match &**p {
                    rustgis_tiles::cache::Payload::Image(pic) => {
                        let k = picture_scale(r, pic, ppp * size);
                        if k > 0.0 { k } else { f32::INFINITY }
                    }
                    _ => 0.0,
                },
                Some(_) => m.heights.get(last).copied().unwrap_or_default() * ppp - gap,
                None => 0.0,
            };
            if y + height + gap + under > r.bottom() + line * 1e-3 {
                return at;
            }
        }
        let typ = row.typ(look, size).map(|(t, pt)| (t.clone(), pt));
        // An entry given more than it takes, as in one row, is drawn at its own height in the
        // middle of it. Its patch and first line stay there; its further lines go under them.
        let room = height - m.below.get(at).copied().unwrap_or_default() * ppp;
        let own = row.height_beside(m.sides.get(at).copied().unwrap_or_default(), size, look) * ppp;
        let own = if own + line * 1e-3 < room { own } else { room };
        let top = y + (room - own) / 2.0;
        let cy = top + own / 2.0;
        let lines = m.lines.get(at).map(Vec::as_slice).unwrap_or_default();
        let pitch = row.line_pitch(size, look) * ppp;
        // Its name or label, on the lines it is broken into.
        let write = |out: &mut Vec<Piece<'a>>, s: &str, x: f32, pt: f32, t: LabelText| {
            if lines.is_empty() {
                out.push(Piece::Text { s: s.to_string(), x, cy, pt, t });
                return;
            }
            for (i, line) in lines.iter().enumerate() {
                out.push(Piece::Text { s: line.clone(), x, cy: cy + pitch * i as f32, pt, t: t.clone() });
            }
        };
        match (row, typ) {
            (LegendRow::Plain(l, name, own_patch), Some((t, pt))) => {
                let symbol = l.renderer.symbol_for(&l.dataset, 0);
                let ((symbol, strokes, fills), gt) =
                    patched((symbol, l.line_strokes.as_slice(), l.fill_layers.as_slice()), *own_patch, l.geometry_type());
                let (strokes, fills) = (strokes.to_vec(), fills.to_vec());
                // Its room: left of the column, and the gap before its name.
                let room = (lead, LEGEND_INDENT * size * ppp);
                let given = details::Given::default();
                out.push(Piece::Swatch { x: r.x(), y: top, w: sw, h: own, layer: l, gt, symbol, strokes, fills, patch, room, own: given });
                write(out, name, r.x() + sw + LEGEND_INDENT * size * ppp, pt, t);
            }
            (LegendRow::Head(_, name) | LegendRow::Heading(name), Some((t, pt))) => {
                if !name.is_empty() {
                    write(out, name, r.x(), pt, t);
                }
            }
            (LegendRow::Class(l, en, has), Some((t, pt))) => {
                let ((symbol, strokes, fills), gt) =
                    patched((en.symbol, row_strokes(l, en), row_fills(l, en)), has.patch, l.geometry_type());
                let (strokes, fills) = (strokes.to_vec(), fills.to_vec());
                // Its room: its indent and what lies left of the column, and the gap before its label.
                let room = (lead + LEGEND_INDENT * size * ppp, (LEGEND_LABEL_INDENT - LEGEND_INDENT) * size * ppp);
                let x = r.x() + LEGEND_INDENT * size * ppp;
                let given = has.given(&look.label, type_size(&look.label, LEGEND_LABEL_PT, size));
                out.push(Piece::Swatch { x, y: top, w: sw, h: own, layer: l, gt, symbol, strokes, fills, patch, room, own: given });
                write(out, &en.label, r.x() + sw + LEGEND_LABEL_INDENT * size * ppp, pt, t);
            }
            (LegendRow::Sizes(l, block), _) => out.push(Piece::Sizes {
                x: r.x() + LEGEND_INDENT * size * ppp,
                y,
                w: sw,
                layer: l,
                block: block.clone(),
                size,
                text_x: r.x() + sw + LEGEND_LABEL_INDENT * size * ppp,
                detailed: block.iter().filter(|(_, ink)| ink.detailed).count(),
            }),
            (LegendRow::Heat(l, heat), Some((t, pt))) => {
                // Its labels in the first and last of the rows the bar is tall; the bar where a
                // class's patch is, as far in as one of the usual height.
                let end = height / HEAT_ROWS / 2.0;
                let inset = (end - LEGEND_ROW * 0.3 * size * ppp).max(0.0);
                let left = r.x() + LEGEND_INDENT * size * ppp + (sw - patch.0) / 2.0;
                out.push(Piece::Heat { at: (left, y + inset, patch.0, height - 2.0 * inset), layer: l, heat });
                let (high, low) = heat_ends(heat);
                let x = r.x() + sw + LEGEND_LABEL_INDENT * size * ppp;
                out.push(Piece::Text { s: high.into_owned(), x, cy: y + end, pt, t: t.clone() });
                out.push(Piece::Text { s: low.to_string(), x, cy: y + height - end, pt, t });
            }
            _ => {}
        }
        y += height + gap;
    }
    m.rows.len()
}

/// The pixels a legend picture's pixel takes in the legend `r`: a pixel a point, narrowed to fit
/// across after its indent.
pub(super) fn picture_scale(r: Rect, pic: &Pixmap, ppp: f32) -> f32 {
    ppp.min((r.right() - r.x() - 6.0 * ppp).max(0.0) / pic.width().max(1) as f32)
}

/// The source rows of a legend picture that fit from `y` in the legend `r`, a thousandth of a
/// row's slack, as the rows have; `None` when not one does.
fn picture_rows(r: Rect, y: f32, pic: &Pixmap, ppp: f32) -> Option<f32> {
    let k = picture_scale(r, pic, ppp);
    let room = r.bottom() - y;
    let rows = if k > 0.0 { ((room + LEGEND_ROW * ppp * 1e-3) / k).floor().min(pic.height() as f32) } else { 0.0 };
    (rows >= 1.0).then_some(rows)
}

/// The height a legend picture takes from `y` in the legend `r` and whether it all fits, as
/// [`legend_picture`] draws it; `None` when none of it does.
fn picture_fit(r: Rect, y: f32, pic: &Pixmap, ppp: f32) -> Option<(f32, bool)> {
    let rows = picture_rows(r, y, pic, ppp)?;
    Some((rows * picture_scale(r, pic, ppp), (rows as u32) == pic.height()))
}

/// Draws a WMS or WMTS layer's legend picture at `y` in the legend `r`, indented as a layer's
/// classes, a pixel a point, narrowed to fit across ([`picture_scale`]). One taller than the room
/// left is cut at the bottom. The height drawn and whether it all fitted; `None` when none of it
/// did.
pub(super) fn legend_picture(pm: &mut Canvas, r: Rect, y: f32, pic: &Pixmap, ppp: f32) -> Option<(f32, bool)> {
    let x = r.x() + 6.0 * ppp;
    let k = picture_scale(r, pic, ppp);
    let room = r.bottom() - y;
    // The source rows that fit, a thousandth of a row's slack, as the rows have.
    let rows = if k > 0.0 { ((room + LEGEND_ROW * ppp * 1e-3) / k).floor().min(pic.height() as f32) } else { 0.0 };
    if rows < 1.0 {
        return None;
    }
    let shown;
    let src = if (rows as u32) < pic.height() {
        shown = tiny_skia::IntRect::from_xywh(0, 0, pic.width(), rows as u32).and_then(|c| pic.clone_rect(c))?;
        &shown
    } else {
        pic
    };
    pm.draw_pixmap(
        0,
        0,
        src.as_ref(),
        &PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..PixmapPaint::default() },
        Transform::from_row(k, 0.0, 0.0, k, x, y),
        None,
    );
    Some((rows * k, (rows as u32) == pic.height()))
}

/// The size a legend with no title takes in one column, in two and so on, in mm (width, height):
/// its rows as [`legend`] draws them, the classes a frame shows at the renderer's scale denominator
/// `scale` (as the layout finds it for a frame, a complete source read through as [`render`] reads
/// it), or every class with `all_classes`. For sizing a legend to its content. `None` when a
/// listed layer's complete source can't be read; one in `exclude` isn't read. A WMS or WMTS
/// layer's legend picture still on its way isn't waited for, nor counted
/// ([`tile_legends_pending`] says whether one is). Its layers' rows are measured by the `labels`
/// it shows for them, else their names.
pub fn legend_sizes_mm(
    map: &mut Map,
    scale: f64,
    all_classes: bool,
    hide_other: bool,
    (exclude, labels): (&[String], &BTreeMap<String, String>),
    look: &LegendLook,
) -> Option<[(f64, f64); MAX_LEGEND_COLUMNS]> {
    let text_size = rustgis_map::layout::LEGEND_TEXT_PT;
    legend_sizes_with_no_data_mm(map, scale, all_classes, hide_other, (false, text_size), (exclude, labels), look)
}

/// Sizes of an optional no-data legend whose text is `text_size` points (#2581), using the same
/// rows and filters as the drawing, its layers' names shown.
pub fn legend_sizes_with_no_data_mm(
    map: &mut Map,
    scale: f64,
    all_classes: bool,
    hide_other: bool,
    (show_no_data, text_size): (bool, f64),
    (exclude, labels): (&[String], &BTreeMap<String, String>),
    look: &LegendLook,
) -> Option<[(f64, f64); MAX_LEGEND_COLUMNS]> {
    legend_sizes_in_columns_mm(map, scale, all_classes, hide_other, (show_no_data, text_size), (exclude, labels), look)
}

/// [`legend_sizes_with_no_data_mm`] in one to `N` columns alone, `N` at most
/// [`MAX_LEGEND_COLUMNS`] (checked as it is built): for a caller that lays a legend out in no more
/// columns, which then measures no more.
pub fn legend_sizes_in_columns_mm<const N: usize>(
    map: &mut Map,
    scale: f64,
    all_classes: bool,
    hide_other: bool,
    (show_no_data, text_size): (bool, f64),
    (exclude, labels): (&[String], &BTreeMap<String, String>),
    look: &LegendLook,
) -> Option<[(f64, f64); N]> {
    // Measured with no class labels: publication's legends have none, and the public sizers that
    // come here (`legend_sizes_mm`, `legend_sizes_with_no_data_mm`) take none. A saved legend is
    // measured through `LegendAsked`, which carries its own.
    let (class_labels, hidden_classes, patches) = (&ClassLabels::NONE, &HiddenClasses::NONE, &LegendPatches::NONE);
    let asked = LegendAsked {
        all_classes,
        hide_other,
        show_no_data,
        layer_names: true,
        text_size,
        exclude,
        // Publication's legends and the public sizers list the map's order.
        layer_order: &[],
        column_breaks: &[],
        labels,
        class_labels,
        hidden_classes,
        patches,
        headings: &[],
        show_counts: false,
        sizes: Default::default(),
        look,
        one_row: false,
        wrap: None,
        details: None,
    };
    sizes_asked_mm(map, scale, &asked)
}

/// What a legend element asks of its rows, for measuring them as they are drawn: every class or
/// those its frame draws, without `<all other values>`, with its no-data classes, with its layers'
/// names, its text size in points, the layers it leaves out and the labels it shows for them.
pub struct LegendAsked<'a> {
    pub all_classes: bool,
    pub hide_other: bool,
    pub show_no_data: bool,
    pub layer_names: bool,
    pub text_size: f64,
    pub exclude: &'a [String],
    pub layer_order: &'a [String],
    /// The layers that each start a column (#3445).
    pub column_breaks: &'a [String],
    pub labels: &'a BTreeMap<String, String>,
    pub class_labels: &'a ClassLabels,
    /// The classes it leaves out (#3735).
    pub hidden_classes: &'a HiddenClasses,
    /// Its own patches (#3735).
    pub patches: &'a LegendPatches,
    /// Its headings over blocks of its rows (#5196).
    pub headings: &'a [LegendHeading],
    pub show_counts: bool,
    pub sizes: LegendSizes,
    /// Its type, patches and spacing, and the texts it shows of its own.
    pub look: &'a LegendLook,
    /// Every entry side by side in one row (#3487).
    pub one_row: bool,
    /// The width in mm its names and labels are broken to (#3854).
    pub wrap: Option<f64>,
    /// The codes and titles it writes for classes (#5196).
    pub details: Option<&'a ClassDetails>,
}

impl<'a> LegendAsked<'a> {
    fn look(&self) -> Look<'a> {
        Look { look: self.look, wrap: self.wrap }
    }
}

/// The columns and text size a legend's fit draws its rows at, and whether they are still wider
/// or taller than its box there ([`legend_fitted_mm`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LegendFitted {
    pub columns: usize,
    pub text_size: f64,
    pub too_wide: bool,
    pub too_tall: bool,
}

/// The rows of the legend `asked` of `map` at the renderer's scale denominator `scale`, as the
/// drawing makes them, given to `with` with what its headings name that no row under them shows
/// ([`legend_rows_headed`]). `None` when a listed layer's complete source can't be read.
fn asked_rows<T>(map: &mut Map, scale: f64, asked: &LegendAsked, with: impl FnOnce(&[LegendRow], &[String]) -> T) -> Option<T> {
    let LegendAsked {
        all_classes,
        hide_other,
        show_no_data,
        layer_names,
        text_size,
        exclude,
        layer_order,
        column_breaks,
        labels,
        class_labels,
        hidden_classes,
        patches,
        headings,
        show_counts,
        sizes,
        look,
        one_row,
        wrap,
        details,
    } = *asked;
    let env = Env::default();
    let drawn = if all_classes { None } else { Some(complete_shown_legends(map, scale, show_no_data, exclude, &mut None, &env)?) };
    let size = legend_size(text_size);
    let streamed =
        if show_counts { complete_counted_legends(map, scale, (all_classes, show_no_data), exclude, &mut None, &env)? } else { Vec::new() };
    let counts = show_counts.then_some(Counts { env: &env, streamed: &streamed });
    let opts = LegendOptions {
        show_no_data,
        hide_other,
        names: layer_names,
        exclude,
        layer_order,
        column_breaks,
        labels,
        class_labels,
        hidden_classes,
        patches,
        counts,
        scale,
        size,
        text_size,
        sizes,
        look,
        one_row,
        wrap,
        details,
    };
    let (rows, _, unshown) = legend_rows_headed(map, drawn.as_deref(), &opts, headings);
    Some(with(&rows, &unshown))
}

/// [`legend_sizes_mm`] of the legend `asked`: its size in one column, in two and so on, in mm.
pub fn legend_sizes_asked_mm(map: &mut Map, scale: f64, asked: &LegendAsked) -> Option<[(f64, f64); MAX_LEGEND_COLUMNS]> {
    sizes_asked_mm(map, scale, asked)
}

/// [`legend_sizes_asked_mm`] in one to `N` columns alone, `N` at most [`MAX_LEGEND_COLUMNS`]: a
/// larger `N` doesn't build.
fn sizes_asked_mm<const N: usize>(map: &mut Map, scale: f64, asked: &LegendAsked) -> Option<[(f64, f64); N]> {
    const { assert!(N <= MAX_LEGEND_COLUMNS) };
    asked_measures(map, scale, asked, |m, _| std::array::from_fn(|i| measure_mm(m, i + 1, f32::INFINITY)))
}

/// [`legend_sizes_asked_mm`] in `columns` columns alone (taken into range as a legend takes them,
/// [`legend_columns_in_range`]), in mm: what a legend laid out in them needs, no other column
/// count measured.
pub fn legend_size_asked_mm(map: &mut Map, scale: f64, asked: &LegendAsked, columns: usize) -> Option<(f64, f64)> {
    legend_size_asked_unshown_mm(map, scale, asked, columns, f64::INFINITY).map(|(size, _)| size)
}

/// [`legend_size_asked_mm`] with, from the same pass, what the legend's headings name that no row
/// under them shows (#5196): a layer or class the legend leaves out, or the frame doesn't draw at
/// the renderer's scale denominator `scale`; or a layer whose every listed class another heading
/// names. Each as `"<heading>": layer '<name>'` or `"<heading>": class '<label>' of '<layer>'`.
/// Measured in a box whose rows have `room_h_mm` mm, as the drawing lays them: a heading's block
/// taller than that is split across the columns (#5196), which a legend without headings never is.
pub fn legend_size_asked_unshown_mm(
    map: &mut Map,
    scale: f64,
    asked: &LegendAsked,
    columns: usize,
    room_h_mm: f64,
) -> Option<((f64, f64), Vec<String>)> {
    let columns = legend_columns_in_range(columns);
    let capacity = (room_h_mm * PT_PER_MM) as f32;
    asked_measures(map, scale, asked, |m, unshown| (measure_mm(m, columns, capacity), unshown.to_vec()))
}

/// What the headings of the legend `asked` name that no row under them shows, as
/// [`legend_size_asked_unshown_mm`] gives it, from its rows alone: nothing measured or fitted.
/// `None` when a listed layer's complete source can't be read.
pub fn legend_headings_unshown(map: &mut Map, scale: f64, asked: &LegendAsked) -> Option<Vec<String>> {
    if asked.headings.is_empty() {
        return Some(Vec::new());
    }
    asked_rows(map, scale, asked, |_, unshown| unshown.to_vec())
}

/// The rows of the legend `asked` ([`asked_rows`]) measured at its text size, given to `with` with
/// what its headings name that no row shows.
fn asked_measures<T>(map: &mut Map, scale: f64, asked: &LegendAsked, with: impl FnOnce(Measured<'_, '_>, &[String]) -> T) -> Option<T> {
    let size = legend_size(asked.text_size);
    asked_rows(map, scale, asked, |rows, unshown| {
        let sides = symbol_sides(rows, scale);
        let sizes = RowSizes::of(rows, &sides, size, asked.look());
        with(Measured::new(rows, &sides, &sizes), unshown)
    })
}

/// [`measure_within`] of `m` in `columns` columns of `capacity` points, in mm.
fn measure_mm(m: Measured, columns: usize, capacity: f32) -> (f64, f64) {
    let mm = 25.4 / 96.0;
    let (width, height) = measure_within(m, columns, capacity);
    (f64::from(width) * mm, f64::from(height) * mm)
}

/// The columns and text size the legend `asked` of `map` at the renderer's scale denominator
/// `scale` is drawn at under its `fit` from its `columns`, in a room of `room_mm` (its box less its
/// title, as [`legend_title_mm`] gives it), and whether it is still wider or taller than that: the
/// drawing's own rule ([`fit_legend`]). `None` when a listed layer's complete source can't be read.
pub fn legend_fitted_mm(
    map: &mut Map,
    scale: f64,
    asked: &LegendAsked,
    (columns, fit): (usize, LegendFit),
    room_mm: (f64, f64),
) -> Option<LegendFitted> {
    legend_fitted_unshown_mm(map, scale, asked, (columns, fit), room_mm).map(|(f, _)| f)
}

/// [`legend_fitted_mm`] with, from the same pass, what the legend's headings name that no row under
/// them shows, as [`legend_size_asked_unshown_mm`] gives it.
pub fn legend_fitted_unshown_mm(
    map: &mut Map,
    scale: f64,
    asked: &LegendAsked,
    (columns, fit): (usize, LegendFit),
    room_mm: (f64, f64),
) -> Option<(LegendFitted, Vec<String>)> {
    let room = ((room_mm.0 * PT_PER_MM) as f32, (room_mm.1 * PT_PER_MM) as f32);
    asked_rows(map, scale, asked, |rows, unshown| {
        let f = fit_legend(rows, (columns, fit), room, (scale, asked.text_size), asked.look());
        let fitted = LegendFitted { columns: f.columns, text_size: f.text_size, too_wide: f.too_wide, too_tall: f.too_tall };
        (fitted, unshown.to_vec())
    })
}

/// The width in mm [`legend`] draws `title` in, in a legend whose text is `text_size` points
/// (#3095), in the title's type `look` sets.
pub fn legend_title_width_mm(title: &str, text_size: f64, look: &LegendLook) -> f64 {
    let t = &look.title;
    f64::from(legend_text_width(title, type_size(t, LEGEND_TITLE_PT, legend_size(text_size)), t)) / PT_PER_MM
}

/// How wide in mm a class label can be before it runs past the legend's box: the room of one of
/// `columns` columns in a box `box_mm` wide, less the gaps between columns, the patch and the
/// indent of the label's text, in a legend whose text is `text_size` points. A point layer's larger
/// symbols and a fit that shrinks the text change it; this is the start a width is offered from.
/// Never below 0.
pub fn legend_wrap_room_mm(box_mm: f64, columns: usize, text_size: f64, look: &LegendLook) -> f64 {
    let size = legend_size(text_size);
    let columns = columns.max(1) as f64;
    let column = (box_mm * PT_PER_MM - f64::from(LEGEND_COLUMN_GAP * size) * (columns - 1.0)) / columns;
    ((column - f64::from(patch_width(look, size) + LEGEND_LABEL_INDENT * size)) / PT_PER_MM).max(0.0)
}

/// The height in mm [`legend`] gives a title above its rows, which [`legend_sizes_mm`] leaves out,
/// in a legend whose text is `text_size` points (#2581), in the title's type `look` sets.
pub fn legend_title_mm(text_size: f64, look: &LegendLook) -> f64 {
    f64::from(title_row(look, legend_size(text_size))) * 25.4 / 96.0
}

/// The height in mm [`legend`] gives what is above its rows, in a legend whose text is
/// `text_size` points: its title's ([`legend_title_mm`]) and one row for a subtitle (#3324), each
/// when it has one.
pub fn legend_head_mm(title: &str, subtitle: &str, text_size: f64, look: &LegendLook) -> f64 {
    let title = if title.is_empty() { 0.0 } else { legend_title_mm(text_size, look) };
    let row = f64::from(LEGEND_ROW * legend_size(text_size)) * 25.4 / 96.0;
    title + if subtitle.is_empty() { 0.0 } else { row }
}

/// A legend's look as legends always looked: its own type, patches and spacing, and no texts
/// of its own, for what measures a legend that has no look of its own (a publication's).
pub fn plain_legend_look() -> &'static LegendLook {
    static PLAIN: std::sync::OnceLock<LegendLook> = std::sync::OnceLock::new();
    PLAIN.get_or_init(LegendLook::default)
}

/// `t`'s size in points: its own when set, else `default` times `size` ([`legend_size`]).
pub(super) fn type_size(t: &LabelText, default: f32, size: f32) -> f32 {
    if t.size > 0.0 { t.size as f32 } else { default * size }
}

/// The title's row at `size` times the default, in the type `look` sets, in points: as tall as
/// [`LEGEND_TITLE_ROWS`] rows, or more for a larger type.
pub(super) fn title_row(look: &LegendLook, size: f32) -> f32 {
    (type_size(&look.title, LEGEND_TITLE_PT, size) * 1.625).max(LEGEND_ROW * size * LEGEND_TITLE_ROWS)
}

/// A patch's width and height at `size` times the default (points): 16 by 9 times it until set.
pub(super) fn patch_width(look: &LegendLook, size: f32) -> f32 {
    if look.patch_width > 0.0 { look.patch_width as f32 } else { LEGEND_SWATCH * size }
}

pub(super) fn patch_height(look: &LegendLook, size: f32) -> f32 {
    if look.patch_height > 0.0 { look.patch_height as f32 } else { LEGEND_ROW * 0.6 * size }
}

/// Whether `t` is the legend's own sans, drawn as it always was.
pub(super) fn plain_type(t: &LabelText) -> bool {
    !t.italic && t.font == FontFamily::Sans && t.font_name.is_none()
}

/// A legend's text `s` in type `t` at `pt` points, starting at `x`, its middle at `cy`: in `t`'s
/// colour, else in `ink`.
pub(super) fn legend_text(pm: &mut Canvas, s: &str, x: f32, cy: f32, pt: f32, t: &LabelText, ink: Rgba, ppp: f32) {
    #[cfg(test)]
    tests::LINES_DRAWN.with_borrow_mut(|d| d.as_mut().map(|d| d.push((s.to_string(), pt * 1.33 * ppp))));
    let color = t.color.unwrap_or(ink);
    if plain_type(t) {
        text::text_at(pm, s, x, cy, pt * 1.33 * ppp, color, t.bold, text::Align::Left, false);
    } else {
        label_at(pm, s, x, cy, pt * 1.33 * ppp, color, label_face(t), false);
    }
}

/// The halo behind what [`legend_text`] writes, alone.
fn legend_text_halo(pm: &mut Canvas, s: &str, (x, cy): (f32, f32), pt: f32, t: &LabelText, halo: (Rgba, f64), ppp: f32) {
    let px = pt * 1.33 * ppp;
    if plain_type(t) {
        // From the pen, as [`text::text_at`] starts it.
        text::styled_halo_at(pm, s, x, cy, px, text::Face { bold: t.bold, ..text::Face::default() }, 0.0, halo, ppp);
    } else {
        label_halo_at(pm, s, (x, cy), px, label_face(t), false, halo, f64::from(ppp));
    }
}

/// How wide [`legend_text`] draws `s`, in points.
pub(super) fn legend_text_width(s: &str, pt: f32, t: &LabelText) -> f32 {
    if plain_type(t) { text::measure(s, pt, t.bold) } else { label_width(s, pt * 1.33, label_face(t)) }
}

/// A piece of a legend turned into graphics, in millimetres from the legend's top left.
#[derive(Clone, Debug, PartialEq)]
pub enum LegendPiece {
    /// A text: its left, its middle, how wide it draws and its size in points, in the type it is
    /// drawn in.
    Text { text: String, x: f64, y: f64, w: f64, size: f64, t: LabelText },
    /// A symbol's patch filling the box `x`, `y`, `w`, `h`.
    Patch { x: f64, y: f64, w: f64, h: f64, geometry: GeometryType, symbol: rustgis_map::Symbol },
    /// A WMS or WMTS layer's legend picture (PNG) filling its box.
    Picture { x: f64, y: f64, w: f64, h: f64, png: Vec<u8> },
}

/// The pieces of the legend `asked` `w_mm` by `h_mm` (as [`legend`] draws it in `columns`
/// columns under its `title`, the rows that fit), for turning it into graphics, at the renderer's
/// scale denominator `scale` (as [`legend_sizes_mm`] reads it). A point layer's sizes drawn
/// nested give their labels alone. `None` when a complete source can't be read.
pub fn legend_pieces_mm(
    map: &mut Map,
    scale: f64,
    (title, subtitle, columns): (&str, &str, usize),
    asked: &LegendAsked,
    (w_mm, h_mm): (f64, f64),
    comma: bool,
) -> Option<Vec<LegendPiece>> {
    let env = Env::default();
    let drawn = if asked.all_classes {
        None
    } else {
        Some(complete_shown_legends(map, scale, asked.show_no_data, asked.exclude, &mut None, &env)?)
    };
    if tile_legends_pending(map, scale, asked.exclude) {
        wait_for_tile_legends(map, scale, asked.exclude, legend_deadline())?;
    }
    let r = Rect::from_xywh(0.0, 0.0, (w_mm * PT_PER_MM) as f32, (h_mm * PT_PER_MM) as f32)?;
    let look = asked.look;
    let opts = LegendOptions {
        show_no_data: asked.show_no_data,
        hide_other: asked.hide_other,
        names: asked.layer_names,
        exclude: asked.exclude,
        layer_order: asked.layer_order,
        column_breaks: asked.column_breaks,
        labels: asked.labels,
        class_labels: asked.class_labels,
        hidden_classes: asked.hidden_classes,
        patches: asked.patches,
        counts: None,
        scale,
        size: legend_size(asked.text_size),
        text_size: asked.text_size,
        sizes: asked.sizes,
        look,
        one_row: asked.one_row,
        wrap: asked.wrap,
        details: asked.details,
    };
    let mm = |v: f32| f64::from(v) / PT_PER_MM;
    let set = look.patch_height > 0.0;
    let map = &*map;
    let mut out = Vec::new();
    for piece in
        legend_pieces(r, map, ((title, subtitle), columns, LegendFit::Manual, asked.headings), drawn.as_deref(), opts, 1.0, comma).0
    {
        match piece {
            Piece::Text { s, x, cy, pt, t } => {
                let w = mm(legend_text_width(&s, pt, &t));
                out.push(LegendPiece::Text { text: s, x: mm(x), y: mm(cy), w, size: f64::from(pt), t });
            }
            // A point's symbol in the whole of its box, as the legend draws it.
            Piece::Swatch { x, y, w, h, layer, symbol, .. } if layer.geometry_type() == GeometryType::Point => {
                out.push(LegendPiece::Patch { x: mm(x), y: mm(y), w: mm(w), h: mm(h), geometry: GeometryType::Point, symbol });
            }
            Piece::Swatch { x, y, w, h, layer, gt, symbol, fills, patch: (pw, ph), own, .. } => {
                let code = own.code.as_ref().and_then(|(code, t)| {
                    let p = Patch { gt, w: pw, h: ph, set, look };
                    let (k, paper) = (layer.size_factor(scale), Rgba::new(255, 255, 255, 255));
                    let ((x, cy), px) = details::code_in(code, t, (layer, &symbol), (x, y, w, h), &p, (1.0, k)).ok()?;
                    let under = details::under_code(layer, (&symbol, &fills), (w, h), &p, (1.0, k), (map.layer_opacity(layer), paper));
                    let t = LabelText { color: Some(rustgis_map::layout::chart_ink_on(under, paper)), ..t.clone() };
                    Some((code.clone(), x, cy, px / 1.33, t))
                });
                // The box `swatch` fills in the row, in the middle of the column: the patch's height
                // set by hand, else the share of the row each kind of patch takes.
                let bh = match gt {
                    _ if set => ph,
                    GeometryType::Polyline => h * 0.4,
                    _ => h * 0.6,
                };
                let x = x + (w - pw) / 2.0;
                out.push(LegendPiece::Patch { x: mm(x), y: mm(y + (h - bh) / 2.0), w: mm(pw), h: mm(bh), geometry: gt, symbol });
                // Its code, over the patch.
                if let Some((text, x, cy, pt, t)) = code {
                    let w = mm(legend_text_width(&text, pt, &t));
                    out.push(LegendPiece::Text { text, x: mm(x), y: mm(cy), w, size: f64::from(pt), t });
                }
            }
            Piece::Sizes { y, block, size, text_x, .. } => {
                // Their labels, one under another as the block lists them.
                let pt = LEGEND_LABEL_PT * size;
                for (i, (en, _)) in block.iter().enumerate() {
                    let cy = y + LEGEND_ROW * size * (i as f32 + 0.5);
                    let t = look.label.clone();
                    let w = mm(legend_text_width(&en.label, pt, &t));
                    out.push(LegendPiece::Text { text: en.label.clone(), x: mm(text_x), y: mm(cy), w, size: f64::from(pt), t });
                }
            }
            Piece::Heat { at: (x, y, w, h), heat, .. } => {
                let Some(png) = heat_cells(&heat.ramp).and_then(|p| p.encode_png().ok()) else { continue };
                out.push(LegendPiece::Picture { x: mm(x), y: mm(y), w: mm(w), h: mm(h), png });
            }
            Piece::Picture { r, y, pic, k } => {
                let rustgis_tiles::cache::Payload::Image(pic) = &*pic else { continue };
                let Some((h, _)) = picture_fit(r, y, pic, k) else { continue };
                let k = picture_scale(r, pic, k);
                let rows = (h / k.max(f32::MIN_POSITIVE)).round().clamp(1.0, pic.height() as f32) as u32;
                let shown = tiny_skia::IntRect::from_xywh(0, 0, pic.width(), rows).and_then(|c| pic.clone_rect(c));
                let Some(png) = shown.and_then(|p| p.encode_png().ok()) else { continue };
                out.push(LegendPiece::Picture { x: mm(r.x() + 6.0), y: mm(y), w: mm(pic.width() as f32 * k), h: mm(h), png });
            }
        }
    }
    Some(out)
}

/// Draws a legend's patch on its own (a [`ElementKind::Swatch`]), filling `r`: a point's symbol as
/// the map draws it, made smaller to fit when it is larger than `r`.
pub(super) fn lone_swatch(
    pm: &mut Canvas,
    r: Rect,
    gt: GeometryType,
    symbol: &rustgis_map::Symbol,
    shapes: (LinePatch, AreaPatch),
    ppp: f32,
) {
    if gt == GeometryType::Point {
        let side = 2.0 * point_marks::reach(symbol, &[]) * ppp;
        let k = if side > r.width().min(r.height()) && side > 0.0 { r.width().min(r.height()) / side } else { 1.0 };
        // (A preview of a symbol: one that can't be drawn is left blank.)
        let _ = point_swatch(pm, (r.x(), r.y(), r.width(), r.height()), (symbol, &[]), 1.0, ppp * k);
        return;
    }
    let look = LegendLook { line_patch: shapes.0, area_patch: shapes.1, ..LegendLook::default() };
    let patch = Patch { gt, w: r.width(), h: r.height(), set: true, look: &look };
    flat_swatch(pm, (r.x(), r.y(), r.width(), r.height()), gt, symbol, (r.width(), ppp), &patch);
}

#[cfg(test)]
mod count_tests;
mod details;
mod nested;
