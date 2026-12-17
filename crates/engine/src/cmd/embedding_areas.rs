//! Areas and features compared by their embeddings, as ArcGIS Pro's Location Embeddings do:
//! AlphaEarth's vectors averaged over polygons (a similarity's reference, and each feature's own
//! vector), the cells of a similarity at or above a threshold as polygons, a vector made from a
//! layer's own fields, and the features nearest a reference by those vectors.

#[cfg(not(target_arch = "wasm32"))]
use rustgis_data::Geometry;
use rustgis_data::{Dataset, Field, FieldType, GeometryType, Value as Cell};
#[cfg(not(target_arch = "wasm32"))]
use rustgis_geom::Coord;
use serde_json::{Value, json};

use crate::{CmdResult, CommandSpec as C, Session};

pub fn commands() -> Vec<C> {
    vec![
        // On another thread from the app: it reads AlphaEarth's files.
        C::new("embeddings.zonal", "Satellite Embeddings by Area", "Home › Add › Web Data", zonal)
            .inputs(super::Inputs::single_layer)
            .roles(&[])
            .raster("Satellite Embeddings by Area", zonal_work)
            .effects(crate::policy::Effects::NONE.with(crate::policy::Effect::Network))
            .params(
                r#"{"dataset": "alphaearth", "layer": polygon layer (its selected features, or all of them when none is selected, that its definition query keeps), "year"?: number (2017–2025, default 2024), "cellSize"?: metres (the cells averaged; default the finest that keeps the layer's extent within about 900,000 cells), "name"?: text, "ran"?: (internal: a layer the app has worked out)} → a copy of the features with aef_cells (the cells averaged), aef_color (three of the values as a colour, which draws them) and aef_01 … aef_64: the mean of the embeddings of the cells whose centres fall in each, at unit length, from the AlphaEarth tile nearest the layer's centre"#,
            ),
        C::new("embeddings.fromFields", "Embeddings from Fields", "Analyze › Workflows", from_fields)
            .inputs(super::Inputs::single_layer)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .params(
                r#"{"layer": layer, "fields": [field names] (numeric fields standardised to z-scores; text fields one value a category, their 20 most common, each category weighted so that two features differing in it are as far apart as one standard deviation), "name"?: text} → a copy of the layer with emb_01 … emb_N (at most 64), and its answer lists what each holds; compare them with embeddings.similarFeatures"#,
            ),
        C::new("embeddings.similarFeatures", "Find Similar Features by Embedding", "Analyze › Workflows", similar_features)
            .inputs(super::Inputs::single_layer)
            .roles(&[])
            .effects(crate::policy::Effects::NONE)
            .params(
                r#"{"layer": layer with embedding fields, "prefix"?: "aef_" | "emb_" | text (the fields compared: the prefix followed by a number; default aef_, else emb_), "rows"?: [zero-based rows] (the reference: the mean of their vectors; default the selected features), "threshold"?: number from −1 to 1 (keep only the features at least this similar), "name"?: text} → a copy of the layer with similarity (the cosine of each feature's vector and the reference's, −1 to 1), rank (1 the most similar) and reference (1 for the reference features), drawn by similarity"#,
            ),
    ]
}

#[cfg(not(target_arch = "wasm32"))]
/// A connected area of a grid's cells (4-neighbour): its rings of the cells' edges, as corners
/// (column, row) with rows going down, its outer ring first then its holes; and its cells.
pub(crate) struct Area {
    pub rings: Vec<Vec<(i64, i64)>>,
    pub cells: Vec<usize>,
}

#[cfg(not(target_arch = "wasm32"))]
/// The connected areas (4-neighbour) of the cells of a `width` × `height` grid that `inside`
/// keeps, each a polygon traced along its cells' edges: two cells touching at a corner only are
/// two areas. Cancel is looked at every few thousand cells.
pub(crate) fn grid_areas(width: usize, height: usize, inside: &[bool]) -> Result<Vec<Area>, String> {
    use std::collections::HashMap;
    const NONE: u32 = u32::MAX;
    let n = width * height;
    if inside.len() != n {
        return Err("the mask isn't the grid's size".into());
    }
    let mut label = vec![NONE; n];
    let mut areas: Vec<Area> = Vec::new();
    let mut stack = Vec::new();
    for start in 0..n {
        if !inside[start] || label[start] != NONE {
            continue;
        }
        if areas.len().is_multiple_of(1024) {
            rustgis_data::progress::check().map_err(|e| e.to_string())?;
        }
        let id = u32::try_from(areas.len()).map_err(|_| "too many areas")?;
        let mut cells = Vec::new();
        label[start] = id;
        stack.push(start);
        while let Some(i) = stack.pop() {
            cells.push(i);
            let (c, r) = (i % width, i / width);
            let mut visit = |j: usize| {
                if inside[j] && label[j] == NONE {
                    label[j] = id;
                    stack.push(j);
                }
            };
            if c > 0 {
                visit(i - 1);
            }
            if c + 1 < width {
                visit(i + 1);
            }
            if r > 0 {
                visit(i - width);
            }
            if r + 1 < height {
                visit(i + width);
            }
        }
        cells.sort_unstable();
        areas.push(Area { rings: Vec::new(), cells });
    }
    for (id, area) in areas.iter_mut().enumerate() {
        if id.is_multiple_of(256) {
            rustgis_data::progress::check().map_err(|e| e.to_string())?;
        }
        let same = |c: i64, r: i64| {
            c >= 0 && r >= 0 && (c as usize) < width && (r as usize) < height && label[r as usize * width + c as usize] == id as u32
        };
        // Each cell's sides the area doesn't continue past, clockwise on the grid (rows going
        // down): the area is on the right of each.
        let mut edges: Vec<((i64, i64), (i64, i64))> = Vec::new();
        for &i in &area.cells {
            let (c, r) = ((i % width) as i64, (i / width) as i64);
            if !same(c, r - 1) {
                edges.push(((c, r), (c + 1, r)));
            }
            if !same(c + 1, r) {
                edges.push(((c + 1, r), (c + 1, r + 1)));
            }
            if !same(c, r + 1) {
                edges.push(((c + 1, r + 1), (c, r + 1)));
            }
            if !same(c - 1, r) {
                edges.push(((c, r + 1), (c, r)));
            }
        }
        let mut from: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (k, (a, _)) in edges.iter().enumerate() {
            from.entry(*a).or_default().push(k);
        }
        let mut used = vec![false; edges.len()];
        let mut rings = Vec::new();
        for first in 0..edges.len() {
            if used[first] {
                continue;
            }
            let mut ring = vec![edges[first].0];
            let mut at = first;
            loop {
                used[at] = true;
                let (a, b) = edges[at];
                let d = (b.0 - a.0, b.1 - a.1);
                // Where two edges leave a corner (cells touching at it only), turn right, keeping
                // to the area: its rings then meet at the corner without crossing.
                let turns = [(-d.1, d.0), d, (d.1, -d.0)];
                let next = from.get(&b).and_then(|out| {
                    turns.iter().find_map(|t| {
                        out.iter().copied().find(|k| {
                            (!used[*k] || *k == first) && {
                                let (p, q) = edges[*k];
                                (q.0 - p.0, q.1 - p.1) == *t
                            }
                        })
                    })
                });
                match next {
                    Some(k) if k == first => break,
                    Some(k) => {
                        ring.push(b);
                        at = k;
                    }
                    None => break,
                }
            }
            rings.push(straightened(ring));
        }
        // The outer ring (clockwise on the grid: a positive area with rows going down) first;
        // the area has one, its holes the rest.
        rings.sort_by_key(|r| std::cmp::Reverse(doubled_area(r)));
        area.rings = rings;
    }
    Ok(areas)
}

#[cfg(not(target_arch = "wasm32"))]
/// `ring` without the corners on a straight run.
fn straightened(ring: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    let n = ring.len();
    if n < 4 {
        return ring;
    }
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let (p, c, q) = (ring[(k + n - 1) % n], ring[k], ring[(k + 1) % n]);
        let (d1, d2) = ((c.0 - p.0, c.1 - p.1), (q.0 - c.0, q.1 - c.1));
        if d1.0 * d2.1 - d1.1 * d2.0 != 0 {
            out.push(c);
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
/// Twice a ring's signed area on the grid: positive clockwise with rows going down.
fn doubled_area(ring: &[(i64, i64)]) -> i64 {
    let n = ring.len();
    (0..n)
        .map(|k| {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum()
}

#[cfg(not(target_arch = "wasm32"))]
/// The most areas a threshold makes into polygons.
const MAX_AREAS: usize = 100_000;

#[cfg(not(target_arch = "wasm32"))]
/// A rai, the Thai measure of land, in square metres.
const RAI_M2: f64 = 1600.0;

#[cfg(not(target_arch = "wasm32"))]
/// The cells of `band` (on `r`'s grid) whose value is at least `threshold`, as polygons in
/// longitude/latitude, a feature each connected area, with its area (in square metres and rai,
/// when the grid is in metres), its cells and their mean value.
pub(crate) fn threshold_areas(name: &str, r: &rustgis_data::raster::Raster, band: &[f32], threshold: f32) -> Result<Dataset, String> {
    let (w, h) = (r.width as usize, r.height as usize);
    let inside: Vec<bool> = band.iter().map(|v| *v != rustgis_analysis::rasterops::NODATA && v.is_finite() && *v >= threshold).collect();
    let areas = grid_areas(w, h, &inside)?;
    if areas.is_empty() {
        return Err(format!("no cell is at least {threshold} similar: lower the threshold"));
    }
    if areas.len() > MAX_AREAS {
        return Err(format!("{} areas are at least {threshold} similar, more than {MAX_AREAS}: raise the threshold", areas.len()));
    }
    let fields = vec![
        Field::new("area_m2", FieldType::Double),
        Field::new("area_rai", FieldType::Double),
        Field::new("cells", FieldType::Integer),
        Field::new("similarity", FieldType::Double),
    ];
    let mut ds = Dataset::new(name, GeometryType::Polygon, fields);
    let metres = !r.transformer().is_geographic();
    let cell = (r.transform.pixel_width * r.transform.pixel_height).abs();
    for (k, a) in areas.iter().enumerate() {
        if k.is_multiple_of(1024) {
            rustgis_data::progress::check().map_err(|e| e.to_string())?;
        }
        let mut rings = Vec::with_capacity(a.rings.len());
        for ring in &a.rings {
            let mut out = Vec::with_capacity(ring.len() + 1);
            for &(c, row) in ring {
                let world = r.transform.to_world(c as f64, row as f64);
                out.push(r.transformer().to_lonlat(world).ok_or("a corner of the grid has no longitude/latitude")?);
            }
            if let Some(first) = out.first().copied() {
                out.push(first);
            }
            rings.push(out);
        }
        let sum: f64 = a.cells.iter().map(|i| f64::from(band[*i])).sum();
        let n = a.cells.len();
        let m2 = n as f64 * cell;
        ds.push(
            Some(Geometry::Polygon(vec![rings])),
            vec![
                if metres { Cell::Float(m2) } else { Cell::Null },
                if metres { Cell::Float(m2 / RAI_M2) } else { Cell::Null },
                Cell::Int(n as i64),
                Cell::Float(sum / n as f64),
            ],
        );
    }
    Ok(ds)
}

#[cfg(not(target_arch = "wasm32"))]
/// Whether polygon `g` (its parts' rings: each an outer ring and its holes) holds `p`.
fn holds(g: &[Vec<Vec<Coord>>], p: Coord) -> bool {
    g.iter().any(|part| {
        let mut rings = part.iter();
        rings.next().is_some_and(|outer| rustgis_data::geometry::ring_contains(outer, p))
            && !rings.any(|hole| rustgis_data::geometry::ring_contains(hole, p))
    })
}

#[cfg(not(target_arch = "wasm32"))]
/// The cells of `r` whose centres fall in `polygon` (longitude/latitude), in order. A polygon
/// with a corner that has no place in the raster's system holds none.
pub(crate) fn cells_in(r: &rustgis_data::raster::Raster, polygon: &Geometry) -> Vec<usize> {
    let Geometry::Polygon(parts) = polygon else { return Vec::new() };
    let to = r.transformer();
    let mut world = Vec::with_capacity(parts.len());
    let (mut lo, mut hi) = ((f64::INFINITY, f64::INFINITY), (f64::NEG_INFINITY, f64::NEG_INFINITY));
    for part in parts {
        let mut rings = Vec::with_capacity(part.len());
        for ring in part {
            let mut out = Vec::with_capacity(ring.len());
            for c in ring {
                let Some(w) = to.from_lonlat(*c) else { return Vec::new() };
                let (x, y) = r.transform.to_pixel(w);
                lo = (lo.0.min(x), lo.1.min(y));
                hi = (hi.0.max(x), hi.1.max(y));
                out.push(Coord::new(x, y));
            }
            rings.push(out);
        }
        world.push(rings);
    }
    if !(lo.0.is_finite() && hi.0.is_finite()) {
        return Vec::new();
    }
    let (w, h) = (r.width as i64, r.height as i64);
    let (c0, c1) = ((lo.0.floor() as i64).max(0), (hi.0.ceil() as i64).min(w));
    let (r0, r1) = ((lo.1.floor() as i64).max(0), (hi.1.ceil() as i64).min(h));
    let mut cells = Vec::new();
    for row in r0..r1 {
        for col in c0..c1 {
            if holds(&world, Coord::new(col as f64 + 0.5, row as f64 + 0.5)) {
                cells.push(row as usize * r.width as usize + col as usize);
            }
        }
    }
    cells
}

#[cfg(not(target_arch = "wasm32"))]
/// The rows of layer `l` a tool takes: its selected features, or all of them without a
/// selection, that its definition query keeps; with what to say of the rest.
pub(crate) fn taken_rows(l: &rustgis_map::Layer) -> Result<(Vec<usize>, Vec<String>), String> {
    use rustgis_map::rows::{Policy, Rows};
    let mut l = l.clone();
    l.selection.sort_unstable();
    l.selection.dedup();
    let total = l.dataset.features.len();
    if total == 0 {
        return Err(format!("{} has no features", l.name));
    }
    let resolved = l.resolve_rows(&l.dataset, Policy::SelectionAndQuery, None)?;
    let mut notes = Vec::new();
    if let Some(e) = &resolved.query_error {
        notes.push(format!("{}: its definition query can't be read, so it isn't applied: {e}", l.name));
    }
    let rows: Vec<usize> = match resolved.rows {
        Rows::All => (0..total).collect(),
        Rows::Subset(rows) if rows.is_empty() => return Err(format!("{}: its definition query hides every feature", l.name)),
        Rows::Subset(rows) => rows,
    };
    if rows.len() < total {
        let how = if l.selection.is_empty() { "its definition query" } else { "its selection" };
        notes.push(format!("{}: {} of its {total} features taken ({how})", l.name, rows.len()));
    }
    Ok((rows, notes))
}

/// The layer `p` names, of features read whole (not a window onto a file read in place).
fn whole_layer<'a>(s: &'a Session, p: &Value) -> Result<&'a rustgis_map::Layer, String> {
    let l = s.map().layer(s.layer_id(p)?).ok_or("no such layer")?;
    if l.is_raster() {
        return Err(format!("{}: a layer of features is needed, and it is a raster", l.name));
    }
    if l.is_streamed() {
        return Err(format!("{}: it is read in place, a view at a time: load all its features first (Layers › Load All Features)", l.name));
    }
    Ok(l)
}

/// The polygon layer `p` names, as [`whole_layer`] takes it.
pub(crate) fn polygon_layer(s: &Session, p: &Value) -> Result<rustgis_map::Layer, String> {
    let l = whole_layer(s, p)?;
    if l.geometry_type() != GeometryType::Polygon {
        return Err(format!("{}: a polygon layer is needed, and it is a {} layer", l.name, l.geometry_type().label().to_lowercase()));
    }
    let mut read = rustgis_map::Layer::new(l.id, l.dataset.clone());
    read.name = l.name.clone();
    read.definition_query = l.definition_query.clone();
    read.selection = l.selection.clone();
    Ok(read)
}

#[cfg(not(target_arch = "wasm32"))]
/// The polygons of `rows` of layer `l`, in longitude/latitude (`None` for a row without one, or
/// one that can't be given there), and the extent they cover.
pub(crate) fn lonlat_polygons(l: &rustgis_map::Layer, rows: &[usize]) -> Result<(Vec<Option<Geometry>>, Option<[f64; 4]>), String> {
    let ds = &l.dataset;
    let to = ds.lonlat_conversion().map_err(|e| format!("{}: {e}", l.name))?;
    let mut out = Vec::with_capacity(rows.len());
    let mut bbox: Option<[f64; 4]> = None;
    for (k, row) in rows.iter().enumerate() {
        if k.is_multiple_of(4096) {
            rustgis_data::progress::check().map_err(|e| e.to_string())?;
        }
        let g = ds
            .features
            .geometry(*row)
            .filter(|g| matches!(g, Geometry::Polygon(_)))
            .and_then(|g| Dataset::geometry_to_lonlat_by(&to, g).ok())
            .map(std::borrow::Cow::into_owned);
        if let Some(Geometry::Polygon(parts)) = &g {
            for c in parts.iter().flatten().flatten() {
                let b = bbox.get_or_insert([c.x, c.y, c.x, c.y]);
                *b = [b[0].min(c.x), b[1].min(c.y), b[2].max(c.x), b[3].max(c.y)];
            }
        }
        out.push(g);
    }
    Ok((out, bbox))
}

#[cfg(not(target_arch = "wasm32"))]
/// The cell size (metres) that keeps `area` (longitude/latitude) within about 900,000 cells,
/// doubling from AlphaEarth's 10 m; `None` at 10 m.
pub(crate) fn cell_for(area: [f64; 4]) -> Option<f64> {
    const MOST_CELLS: f64 = 900_000.0;
    let mid = ((area[1] + area[3]) / 2.0).to_radians();
    let w = (area[2] - area[0]).abs() * 111_320.0 * mid.cos().abs().max(0.01);
    let h = (area[3] - area[1]).abs() * 110_574.0;
    let mut cell = 10.0;
    while (w / cell) * (h / cell) > MOST_CELLS && cell < 10_240.0 {
        cell *= 2.0;
    }
    (cell > 10.0).then_some(cell)
}

/// `embeddings.zonal`: AlphaEarth's embeddings averaged over each polygon, made on its caller's
/// thread or handed over by the app (`ran`), as `embeddings.similarity` is.
fn zonal(s: &mut Session, p: &Value) -> CmdResult {
    super::workflows::made_or_ran(s, p, "embeddings.zonal")
}

/// The name of a vector field: the prefix and its number from 1, two digits at least.
pub(crate) fn vector_field(prefix: &str, k: usize) -> String {
    format!("{prefix}{:02}", k + 1)
}

/// A copy of `rows` of `src` (their geometry and fields, in its system) with `fields` added,
/// each row's values for them from `values`.
pub(crate) fn copy_with(
    name: &str,
    src: &Dataset,
    rows: &[usize],
    fields: Vec<Field>,
    mut values: impl FnMut(usize, usize) -> Vec<Cell>,
) -> Result<Dataset, String> {
    let mut out = src.clone();
    out.name = name.to_string();
    out.source = None;
    out.windowed = false;
    out.features = Default::default();
    for f in &fields {
        if out.field_index(&f.name).is_some() {
            return Err(format!("{} already has a field {}: rename it first", src.name, f.name));
        }
    }
    let kept = out.fields.len();
    out.fields.extend(fields);
    for (k, row) in rows.iter().enumerate() {
        if k.is_multiple_of(4096) {
            rustgis_data::progress::check().map_err(|e| e.to_string())?;
        }
        let Some(r) = src.features.row(*row) else { continue };
        let mut attrs: Vec<Cell> = (0..kept).map(|fi| r.value(fi).clone()).collect();
        attrs.extend(values(k, *row));
        out.push(r.geometry().cloned(), attrs);
    }
    Ok(out)
}

/// What `embeddings.zonal` reads of the session, and the work that reads AlphaEarth's tile over
/// the layer and averages each polygon's cells.
pub(crate) fn zonal_work(s: &Session, p: &Value) -> Result<super::workflows::Work, String> {
    let d = super::embeddings::alphaearth(p)?;
    let year = super::embeddings::year_of(d, p)?;
    let l = polygon_layer(s, p)?;
    let given = match p.get("cellSize").filter(|v| !v.is_null()) {
        None => None,
        Some(_) => Some(super::f(p, "cellSize").filter(|c| c.is_finite() && *c > 0.0).ok_or("cellSize is a size in metres above 0")?),
    };
    let name = super::name_given(p, "the output's name", 200)?.unwrap_or_else(|| format!("{} · AlphaEarth {year}", l.name));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (year, l, given, name);
        Err(super::embeddings::IN_THE_BROWSER.into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    let anonymous = s.web_logins.is_anonymous();
    #[cfg(not(target_arch = "wasm32"))]
    Ok(Box::new(move || {
        use rustgis_data::loss::Note;
        rustgis_data::progress::check().map_err(|e| e.to_string())?;
        let (rows, taken) = taken_rows(&l)?;
        let (polygons, bbox) = lonlat_polygons(&l, &rows)?;
        let area = bbox.ok_or_else(|| format!("{} has no polygons to average over", l.name))?;
        let cell = given.or_else(|| cell_for(area));
        let (files, place, searched) = super::embeddings::tile_files(area, &[year])?;
        let mut notes: Vec<Note> = searched.into_iter().map(Note::plain).collect();
        let file = files.first().ok_or("AlphaEarth has no file there")?;
        let w = super::embeddings::read_window(file, area, cell, anonymous)?;
        notes.extend(w.notes());
        notes.extend(taken.into_iter().map(Note::plain));
        let r = &w.raster;
        let k = r.bands.len();
        let mut fields = vec![Field::new("aef_cells", FieldType::Integer), Field::new("aef_color", FieldType::Text)];
        fields.extend((0..k).map(|b| Field::new(vector_field("aef_", b), FieldType::Double)));
        let (mut empty, mut v) = (0usize, vec![0.0f32; k]);
        let mut vectors = Vec::with_capacity(rows.len());
        for (i, g) in polygons.iter().enumerate() {
            if i.is_multiple_of(256) {
                rustgis_data::progress::check().map_err(|e| e.to_string())?;
            }
            let mut sum = vec![0.0f64; k];
            let mut used = 0usize;
            for c in g.as_ref().map(|g| cells_in(r, g)).unwrap_or_default() {
                if super::embeddings::unit_at(r, c, &mut v) {
                    sum.iter_mut().zip(&v).for_each(|(s, x)| *s += f64::from(*x));
                    used += 1;
                }
            }
            let norm = sum.iter().map(|s| s * s).sum::<f64>().sqrt();
            if used == 0 || norm <= 0.0 {
                empty += 1;
                vectors.push((0usize, None));
            } else {
                vectors.push((used, Some(sum.iter().map(|s| s / norm).collect::<Vec<f64>>())));
            }
        }
        if empty == polygons.len() {
            return Err(format!(
                "no polygon of {} holds a cell's centre with an embedding in AlphaEarth's tile {place}: are they inside it, and larger than its cells?",
                l.name
            ));
        }
        if empty > 0 {
            notes.push(Note::plain(format!(
                "{empty} of the {} polygons hold no cell's centre with an embedding (outside the tile, or smaller than its cells): their aef_ fields are empty",
                polygons.len()
            )));
        }
        let ds = copy_with(&name, &l.dataset, &rows, fields, |i, _| {
            let (used, vector) = &vectors[i];
            let mut cells = vec![Cell::Int(*used as i64)];
            match vector {
                Some(v) => {
                    // Three of its values as a colour, as AlphaEarth's layer shows them: alike
                    // areas look alike.
                    let channel = |b: usize| {
                        let x = v.get(b).copied().unwrap_or(0.0) / f64::from(crate::render::rustgis_tiles::embeddings::AEF_DEFAULT_STRETCH);
                        (((x + 1.0) / 2.0).clamp(0.0, 1.0) * 255.0).round() as u8
                    };
                    let [r, g, b] = crate::render::rustgis_tiles::embeddings::AEF_DEFAULT_BANDS;
                    cells.push(Cell::Text(crate::render::rustgis_tiles::embeddings::class_color([channel(r), channel(g), channel(b)])));
                    cells.extend(v.iter().map(|x| Cell::Float(*x)));
                }
                None => {
                    cells.push(Cell::Null);
                    cells.extend((0..k).map(|_| Cell::Null));
                }
            }
            cells
        })?;
        let n = ds.features.len();
        let cell_m = (r.transform.pixel_width).abs();
        Ok(super::workflows::made_features(
            ds,
            notes,
            json!({"year": year, "tile": place, "features": n, "cellSize": cell_m, "without": empty}),
            |s, id| super::embeddings::style_by_colors(s, id, "aef_color"),
        ))
    }))
}

/// The most values an embedding from fields holds.
const MAX_DIMENSIONS: usize = 64;

/// The most categories of a text field that each get a value of their own.
const MAX_CATEGORIES: usize = 20;

/// `embeddings.fromFields`: a vector for each feature from the layer's fields, numbers
/// standardised and categories one-hot.
fn from_fields(s: &mut Session, p: &Value) -> CmdResult {
    let l = whole_layer(s, p)?;
    let ds = &l.dataset;
    let asked = p.get("fields").and_then(Value::as_array).filter(|a| !a.is_empty()).ok_or("fields is a list of the layer's fields")?;
    let mut columns: Vec<(usize, &str)> = Vec::new();
    for f in asked {
        let name = f.as_str().ok_or("fields is a list of field names")?;
        let fi = ds.field_index(name).ok_or_else(|| format!("{}: no field {name}", l.name))?;
        if !columns.iter().any(|(i, _)| *i == fi) {
            columns.push((fi, name));
        }
    }
    let rows: Vec<usize> = (0..ds.features.len()).collect();
    if rows.is_empty() {
        return Err(format!("{} has no features", l.name));
    }
    // Each dimension: what it holds, and the value of a row.
    enum Dim {
        Number { field: usize, mean: f64, sd: f64 },
        Category { field: usize, value: String },
    }
    let mut dims: Vec<(String, Dim)> = Vec::new();
    let mut dropped = Vec::new();
    let weight = std::f64::consts::FRAC_1_SQRT_2;
    for (fi, name) in &columns {
        let numeric = matches!(ds.fields[*fi].ty, FieldType::Integer | FieldType::Double);
        if numeric {
            let vals: Vec<f64> = ds.features.column(*fi).filter_map(Cell::as_f64).filter(|v| v.is_finite()).collect();
            if vals.len() < 2 {
                dropped.push(format!("{name} (fewer than two values)"));
                continue;
            }
            let mean = vals.iter().sum::<f64>() / vals.len() as f64;
            let sd = (vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (vals.len() - 1) as f64).sqrt();
            if sd <= 0.0 || !sd.is_finite() {
                dropped.push(format!("{name} (the same value everywhere)"));
                continue;
            }
            dims.push((name.to_string(), Dim::Number { field: *fi, mean, sd }));
        } else {
            let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
            for v in ds.features.column(*fi) {
                if !matches!(v, Cell::Null) {
                    *counts.entry(v.to_string()).or_default() += 1;
                }
            }
            if counts.len() < 2 {
                dropped.push(format!("{name} (fewer than two values)"));
                continue;
            }
            let mut by: Vec<(String, usize)> = counts.into_iter().collect();
            by.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            for (value, _) in by.into_iter().take(MAX_CATEGORIES) {
                dims.push((format!("{name} = {value}"), Dim::Category { field: *fi, value }));
            }
        }
    }
    if dims.is_empty() {
        return Err(format!("none of the fields can make a vector: {}", dropped.join(", ")));
    }
    if dims.len() > MAX_DIMENSIONS {
        return Err(format!(
            "the fields make {} values, more than {MAX_DIMENSIONS}: choose fewer fields, or text fields with fewer categories",
            dims.len()
        ));
    }
    let name = super::name_given(p, "the output's name", 200)?.unwrap_or_else(|| format!("{} embedding", l.name));
    let fields: Vec<Field> = (0..dims.len()).map(|k| Field::new(vector_field("emb_", k), FieldType::Double)).collect();
    let out = copy_with(&name, ds, &rows, fields, |_, row| {
        dims.iter()
            .map(|(_, d)| match d {
                Dim::Number { field, mean, sd } => {
                    let v = ds.features.value(row, *field).as_f64().filter(|v| v.is_finite());
                    Cell::Float(v.map_or(0.0, |v| (v - mean) / sd))
                }
                Dim::Category { field, value } => {
                    let v = ds.features.value(row, *field);
                    Cell::Float(if !matches!(v, Cell::Null) && v.to_string() == *value { weight } else { 0.0 })
                }
            })
            .collect()
    })?;
    let holds: Vec<Value> =
        dims.iter().enumerate().map(|(k, (what, _))| json!({"field": vector_field("emb_", k), "holds": what})).collect();
    if !dropped.is_empty() {
        s.notify(format!("{name}: fields left out: {}", dropped.join(", ")), false);
    }
    let n = out.features.len();
    let id = super::layer::add_dataset(s, out);
    Ok(json!({"layer": id, "features": n, "dimensions": holds}))
}

/// The fields of `ds` named `prefix` and a number, in their numbers' order.
pub fn vector_fields(ds: &Dataset, prefix: &str) -> Vec<usize> {
    let mut found: Vec<(u32, usize)> = ds
        .fields
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let rest = f.name.get(..prefix.len()).filter(|p| p.eq_ignore_ascii_case(prefix)).and(f.name.get(prefix.len()..))?;
            let n: u32 = rest.parse().ok().filter(|_| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))?;
            matches!(f.ty, FieldType::Double | FieldType::Integer).then_some((n, i))
        })
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, i)| i).collect()
}

/// Row `row`'s vector of `fields`, at unit length: `None` where a value is missing or every value
/// is 0.
fn unit_row(ds: &Dataset, row: usize, fields: &[usize]) -> Option<Vec<f64>> {
    let v: Option<Vec<f64>> = fields.iter().map(|f| ds.features.value(row, *f).as_f64().filter(|x| x.is_finite())).collect();
    let v = v?;
    let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    (norm > 0.0).then(|| v.iter().map(|x| x / norm).collect())
}

/// `embeddings.similarFeatures`: each feature's cosine similarity to the reference features'
/// mean vector, as a copy of the layer drawn by it.
fn similar_features(s: &mut Session, p: &Value) -> CmdResult {
    let l = whole_layer(s, p)?;
    let ds = &l.dataset;
    let prefix = match super::ps(p, "prefix").map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => t.to_string(),
        None if !vector_fields(ds, "aef_").is_empty() => "aef_".into(),
        None => "emb_".into(),
    };
    let fields = vector_fields(ds, &prefix);
    if fields.is_empty() {
        return Err(format!(
            "{} has no fields {prefix}01, {prefix}02 …: make them with Satellite Embeddings by Area or Embeddings from Fields",
            l.name
        ));
    }
    let n = ds.features.len();
    let reference: Vec<usize> = match p.get("rows").filter(|v| !v.is_null()) {
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| v.as_u64().map(|r| r as usize).filter(|r| *r < n).ok_or("rows are the layer's rows, from 0"))
            .collect::<Result<_, _>>()?,
        Some(_) => return Err("rows is a list of the layer's rows, from 0".into()),
        None => l.selection.clone(),
    };
    if reference.is_empty() {
        return Err("select the features to compare with (or give rows)".into());
    }
    let threshold = match p.get("threshold").filter(|v| !v.is_null()) {
        None => None,
        Some(_) => Some(super::f(p, "threshold").filter(|t| (-1.0..=1.0).contains(t)).ok_or("threshold is a number from −1 to 1")?),
    };
    let mut sum = vec![0.0f64; fields.len()];
    let mut used = 0usize;
    for r in &reference {
        if let Some(v) = unit_row(ds, *r, &fields) {
            sum.iter_mut().zip(&v).for_each(|(s, x)| *s += x);
            used += 1;
        }
    }
    let norm = sum.iter().map(|x| x * x).sum::<f64>().sqrt();
    if used == 0 {
        return Err(format!("none of the reference features has all of {prefix}01 … filled in"));
    }
    if norm <= 0.0 {
        return Err("the reference features' vectors cancel out: their mean is zero".into());
    }
    let unit: Vec<f64> = sum.iter().map(|x| x / norm).collect();
    let mut scored: Vec<(usize, Option<f64>)> = (0..n)
        .map(|row| (row, unit_row(ds, row, &fields).map(|v| v.iter().zip(&unit).map(|(a, b)| a * b).sum::<f64>().clamp(-1.0, 1.0))))
        .collect();
    let without = scored.iter().filter(|(_, v)| v.is_none()).count();
    // The most similar first; rank them so.
    let mut order: Vec<usize> = (0..n).filter(|r| scored[*r].1.is_some()).collect();
    order.sort_by(|a, b| scored[*b].1.partial_cmp(&scored[*a].1).unwrap_or(std::cmp::Ordering::Equal));
    let mut rank = vec![None; n];
    for (k, r) in order.iter().enumerate() {
        rank[*r] = Some(k as i64 + 1);
    }
    if let Some(t) = threshold {
        scored.retain(|(_, v)| v.is_some_and(|v| v >= t));
        if scored.is_empty() {
            return Err(format!("no feature is at least {t} similar: lower the threshold"));
        }
    }
    let rows: Vec<usize> = scored.iter().map(|(r, _)| *r).collect();
    let score: std::collections::HashMap<usize, Option<f64>> = scored.into_iter().collect();
    let name = super::name_given(p, "the output's name", 200)?.unwrap_or_else(|| format!("{} similar", l.name));
    let fields_out = vec![
        Field::new("similarity", FieldType::Double),
        Field::new("rank", FieldType::Integer),
        Field::new("reference", FieldType::Integer),
    ];
    let out = copy_with(&name, ds, &rows, fields_out, |_, row| {
        vec![
            score.get(&row).copied().flatten().map_or(Cell::Null, Cell::Float),
            rank[row].map_or(Cell::Null, Cell::Int),
            Cell::Int(i64::from(reference.contains(&row))),
        ]
    })?;
    let kept = out.features.len();
    let top: Vec<Value> = order
        .iter()
        .filter(|r| score.contains_key(r))
        .take(10)
        .map(|r| json!({"row": r, "similarity": scored_value(&score, *r)}))
        .collect();
    let id = super::layer::add_dataset(s, out);
    let _ = s.run(
        "layer.symbology",
        &json!({"layer": id, "type": "graduated", "field": "similarity", "classes": 5, "method": "quantile", "ramp": "Inferno"}),
    );
    if without > 0 {
        s.notify(format!("{name}: {without} features have no {prefix} vector and no similarity"), false);
    }
    Ok(json!({"layer": id, "features": kept, "reference": used, "fields": fields.len(), "top": top}))
}

fn scored_value(score: &std::collections::HashMap<usize, Option<f64>>, row: usize) -> Value {
    score.get(&row).copied().flatten().map_or(Value::Null, |v| json!(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(rows: &[&str]) -> (usize, usize, Vec<bool>) {
        let h = rows.len();
        let w = rows[0].len();
        (w, h, rows.iter().flat_map(|r| r.chars().map(|c| c == '#')).collect())
    }

    #[test]
    fn areas_are_traced_along_cell_edges() {
        // A block with a hole, a lone cell, and two cells touching at a corner only.
        let (w, h, m) = grid(&["###..#", "#.#...", "###.#.", ".....#"]);
        let areas = grid_areas(w, h, &m).unwrap();
        let mut sizes: Vec<usize> = areas.iter().map(|a| a.cells.len()).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [1, 1, 1, 8]);
        let ring = areas.iter().find(|a| a.cells.len() == 8).unwrap();
        assert_eq!(ring.rings.len(), 2, "an outer ring and its hole");
        assert_eq!(doubled_area(&ring.rings[0]), 18, "3 × 3 cells");
        assert_eq!(doubled_area(&ring.rings[1]), -2, "the hole, one cell, the other way round");
        assert_eq!(ring.rings[0].len(), 4, "a square's corners only");
    }

    #[test]
    fn a_shape_that_meets_itself_at_a_corner_keeps_its_rings_apart() {
        // A ring of cells closed by two cells touching at a corner: its outer ring and a hole.
        let (w, h, m) = grid(&["###.", "#.##", "##..", "...."]);
        let areas = grid_areas(w, h, &m).unwrap();
        assert_eq!(areas.len(), 1);
        let total: i64 = areas[0].rings.iter().map(|r| doubled_area(r)).sum();
        assert_eq!(total, 2 * 8, "the cells' area, holes taken out");
    }

    #[test]
    fn vector_fields_are_found_in_their_numbers_order() {
        let fields = ["name", "emb_10", "emb_02", "emb_01", "emb_x", "aef_01"].map(|n| Field::new(n, FieldType::Double));
        let ds = Dataset::new("t", GeometryType::Point, fields.to_vec());
        assert_eq!(vector_fields(&ds, "emb_"), [3, 2, 1]);
        assert_eq!(vector_fields(&ds, "aef_"), [5]);
    }

    fn districts() -> Session {
        use rustgis_data::Value as V;
        let fields =
            vec![Field::new("name", FieldType::Text), Field::new("density", FieldType::Double), Field::new("use", FieldType::Text)];
        let mut ds = Dataset::new("Districts", GeometryType::Point, fields);
        for (n, d, u) in [("a", 100.0, "farm"), ("b", 110.0, "farm"), ("c", 5000.0, "city"), ("d", 4800.0, "city"), ("e", 120.0, "city")] {
            ds.push(Some(Geometry::Point(Coord::new(100.0, 13.0))), vec![V::Text(n.into()), V::Float(d), V::Text(u.into())]);
        }
        let mut s = Session::new(crate::Project::default());
        s.map_mut().add_dataset(ds);
        s
    }

    #[test]
    fn features_compared_by_a_vector_of_their_fields() {
        let mut s = districts();
        let v = s.run("embeddings.fromFields", &json!({"layer": "Districts", "fields": ["density", "use"]})).unwrap();
        assert_eq!(v["dimensions"].as_array().unwrap().len(), 3, "density, use = city, use = farm");
        let made = s.map().layer_by_name("Districts embedding").unwrap();
        assert_eq!(vector_fields(&made.dataset, "emb_").len(), 3);
        let v = s.run("embeddings.similarFeatures", &json!({"layer": "Districts embedding", "rows": [0]})).unwrap();
        let top: Vec<u64> = v["top"].as_array().unwrap().iter().map(|t| t["row"].as_u64().unwrap()).collect();
        assert_eq!(top[..2], [0, 1], "a farm district of like density is nearest the first");
        assert_eq!(*top.last().unwrap(), 2, "the densest city district is farthest");
        // A threshold keeps only the nearest.
        let v = s
            .run("embeddings.similarFeatures", &json!({"layer": "Districts embedding", "rows": [0], "threshold": 0.9, "name": "Near"}))
            .unwrap();
        assert_eq!(v["features"], 2);
        assert_eq!(v["top"].as_array().unwrap().len(), 2, "only the features kept are listed");
        let near = s.map().layer_by_name("Near").unwrap();
        assert!(matches!(near.renderer, rustgis_map::Renderer::Graduated { .. }), "drawn by similarity");
    }

    #[test]
    fn refusals_say_what_is_missing() {
        let mut s = districts();
        for (p, says) in
            [(json!({"layer": "Districts", "fields": []}), "list"), (json!({"layer": "Districts", "fields": ["nope"]}), "no field")]
        {
            let e = s.run("embeddings.fromFields", &p).unwrap_err();
            assert!(e.contains(says), "{e}");
        }
        let e = s.run("embeddings.similarFeatures", &json!({"layer": "Districts"})).unwrap_err();
        assert!(e.contains("no fields"), "{e}");
        s.run("embeddings.fromFields", &json!({"layer": "Districts", "fields": ["density"]})).unwrap();
        let e = s.run("embeddings.similarFeatures", &json!({"layer": "Districts embedding"})).unwrap_err();
        assert!(e.contains("select"), "{e}");
        let e = s.run("embeddings.zonal", &json!({"dataset": "alphaearth", "layer": "Districts"})).unwrap_err();
        assert!(e.contains("polygon layer"), "{e}");
    }
}
