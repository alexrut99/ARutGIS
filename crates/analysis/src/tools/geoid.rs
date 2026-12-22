//! Heights turned with a geoid over Thailand ([`rustgis_data::geoid`]): between a height above
//! the WGS 84 ellipsoid (GNSS, many lidar files) and one above mean sea level, for points and for
//! elevation rasters, and the geoid itself as a raster, from WHU-CASM-UGM2025 or EGM2008.
use super::*;
use rustgis_data::geoid::{GeoidGrid, GeoidModel, HeightConversion};
use rustgis_data::raster::Raster;

/// The models, as the tools offer them.
pub(super) const MODELS: &[&str] = &["WHU-CASM-UGM2025", "EGM2008"];
/// The directions, as the tools offer them.
pub(super) const DIRECTIONS: &[&str] = &["Ellipsoidal to orthometric", "Orthometric to ellipsoidal"];
/// What Geoid Grid makes.
pub(super) const GRID_VALUES: &[&str] = &["Geoid height", "Difference from EGM2008"];

/// The model asked for (WHU-CASM-UGM2025 when left out).
fn model(p: &Json) -> Result<GeoidModel, String> {
    match s(p, "model").trim() {
        "" => Ok(GeoidModel::WhuCasmUgm2025),
        name => GeoidModel::parse(name).ok_or_else(|| format!("model must be one of {}, not '{name}'", MODELS.join(", "))),
    }
}

/// The direction asked for (ellipsoidal to orthometric when left out).
fn direction(p: &Json) -> Result<HeightConversion, String> {
    let d = s(p, "direction").trim().to_ascii_lowercase();
    if d.is_empty() || d.starts_with("ellipsoidal") {
        Ok(HeightConversion::EllipsoidalToOrthometric)
    } else if d.starts_with("orthometric") {
        Ok(HeightConversion::OrthometricToEllipsoidal)
    } else {
        Err(format!("direction must be one of {}", DIRECTIONS.join(", ")))
    }
}

/// The name of the field a converted height goes in.
fn converted_field(d: HeightConversion) -> &'static str {
    match d {
        HeightConversion::EllipsoidalToOrthometric => "H_ORTHO",
        HeightConversion::OrthometricToEllipsoidal => "H_ELLIPS",
    }
}

/// Where a point layer's feature is.
enum Place {
    At(Coord),
    /// A multipoint of more than one place: one height can't be turned for several.
    Several,
    None,
}

/// The place a point layer's feature is at: its point, or a multipoint's when it has one.
fn place(g: &Geometry) -> Place {
    match g {
        Geometry::Point(c) => Place::At(*c),
        Geometry::MultiPoint(cs) => match cs.as_slice() {
            [] => Place::None,
            [first, rest @ ..] if rest.iter().all(|c| c == first) => Place::At(*first),
            _ => Place::Several,
        },
        _ => Place::None,
    }
}

/// The area a grid covers, for messages.
fn covers(g: &GeoidGrid) -> String {
    let [w, s, e, n] = g.bounds();
    format!("{s}°N–{n}°N, {w}°E–{e}°E")
}

/// Geoid Heights: each point's geoid height in GEOID_N, and with a height field its height turned
/// the way asked, in H_ORTHO or H_ELLIPS.
pub(super) fn heights(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let ds = input(inp, p, "input")?;
    if ds.geometry_type != GeometryType::Point {
        return Err(format!("'{}' isn't a point layer: give the places heights were measured at as points", ds.name));
    }
    let model = model(p)?;
    let dir = direction(p)?;
    let grid = model.grid()?;
    let field = s(p, "heightField").trim();
    let height = match field {
        "" => None,
        f => Some(ds.field_index(f).ok_or_else(|| format!("'{}' has no field '{f}'", ds.name))?),
    };
    let to = ds.lonlat_conversion()?;
    let rows = rows(inp, p, "input", ds);
    let mut out = ds.clone();
    out.name = out_name(p, format!("{}_geoid", ds.name));
    let n_field = out.ensure_field("GEOID_N", FieldType::Double);
    let h_field = height.map(|_| out.ensure_field(converted_field(dir), FieldType::Double));
    // A field the input already had is emptied first, so no value of an earlier run stays.
    for row in 0..out.features.len() {
        for f in std::iter::once(n_field).chain(h_field) {
            out.features.set_value(row, f, Value::Null);
        }
    }
    let (mut outside, mut no_height, mut no_place, mut several, mut done) = (0usize, 0usize, 0usize, 0usize, 0usize);
    crate::control::begin(rows.len());
    for (i, &row) in rows.iter().enumerate() {
        // Each point is a lookup: Cancel is looked at every few hundred.
        if i % 256 == 0 {
            crate::control::check()?;
            crate::control::reached(i);
        }
        let at = ds.features.geometry(row).and_then(|g| Dataset::converted_to_lonlat(&to, g)).map_or(Place::None, |g| place(&g));
        let at = match at {
            Place::At(at) => at,
            Place::Several => {
                several += 1;
                continue;
            }
            Place::None => {
                no_place += 1;
                continue;
            }
        };
        let Some(n) = grid.undulation(at.x, at.y) else {
            outside += 1;
            continue;
        };
        out.features.set_value(row, n_field, Value::Float(n));
        if let (Some(src), Some(dst)) = (height, h_field) {
            match ds.features.value(row, src).as_f64().filter(|h| h.is_finite()) {
                Some(h) => {
                    out.features.set_value(row, dst, Value::Float(dir.apply(h, n)));
                }
                None => no_height += 1,
            }
        }
        done += 1;
    }
    crate::control::finish();
    if done == 0 && !rows.is_empty() {
        return Err(format!(
            "none of the {} point(s) of '{}' is within the {} grid, which covers {}",
            rows.len(),
            ds.name,
            model.name(),
            covers(grid)
        ));
    }
    let mut messages = vec![match (height, h_field) {
        (Some(src), Some(_)) => format!(
            "Geoid Heights: {done} point(s) of '{}', {} with {}: {} = {} {} GEOID_N",
            ds.name,
            ds.fields.get(src).map_or("", |f| f.name.as_str()),
            model.name(),
            converted_field(dir),
            ds.fields.get(src).map_or("", |f| f.name.as_str()),
            if dir == HeightConversion::EllipsoidalToOrthometric { "−" } else { "+" },
        ),
        _ => format!("Geoid Heights: the {} geoid height of {done} point(s) of '{}', in GEOID_N (metres)", model.name(), ds.name),
    }];
    messages.push(format!("Geoid: {}", model.credit()));
    let mut losses = Vec::new();
    if outside > 0 {
        losses.push(rustgis_data::loss::LossMessage {
            code: rustgis_data::loss::LossCode::DroppedValue,
            text: format!("{outside} point(s) are outside the {} grid ({}): their GEOID_N is empty", model.name(), covers(grid)),
        });
    }
    if no_place > 0 {
        losses.push(rustgis_data::loss::LossMessage {
            code: rustgis_data::loss::LossCode::DroppedValue,
            text: format!("{no_place} feature(s) have no point that can be placed in longitude/latitude: their GEOID_N is empty"),
        });
    }
    if several > 0 {
        losses.push(rustgis_data::loss::LossMessage {
            code: rustgis_data::loss::LossCode::DroppedValue,
            text: format!(
                "{several} feature(s) are multipoints of several places, each with its own geoid height: their geoid fields are empty; split them into single points first"
            ),
        });
    }
    if no_height > 0 {
        losses.push(rustgis_data::loss::LossMessage {
            code: rustgis_data::loss::LossCode::DroppedValue,
            text: format!(
                "{no_height} point(s) have no number in '{field}': their {} is empty",
                h_field.map_or("", |_| converted_field(dir))
            ),
        });
    }
    if out.features.len() > rows.len() {
        messages.push(format!(
            "{} feature(s) not selected (or left out by the layer's definition query) are kept with empty geoid fields",
            out.features.len() - rows.len()
        ));
    }
    Ok(ToolResult { findings: None, output: Output::Layer(out), messages, losses })
}

/// Convert Raster Heights: an elevation raster's band turned from one height to the other, cell
/// by cell, with the geoid at each cell's centre.
pub(super) fn raster(inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let name = s(p, "input");
    let r = inp.raster(name).ok_or("choose an elevation raster")?.raster;
    r.require_coordinates()?;
    let bands = zonal_bands(p.get("band").unwrap_or(&Json::Null), r.band_count())?;
    let [band] = bands.as_slice() else { return Err("choose one band of heights".into()) };
    let model = model(p)?;
    let dir = direction(p)?;
    let grid = model.grid()?;
    let src = &r.bands.get(*band).ok_or("the band isn't in the raster")?.data;
    let (w, h) = (r.width as usize, r.height as usize);
    let nodata = crate::rasterops::NODATA;
    let max = crate::rasterops::max_pixels();
    if w.saturating_mul(h) > max {
        return Err(format!(
            "'{name}' has {} cells, more than the {max} this computer's memory allows for a result: clip it to the area needed or resample it first",
            w.saturating_mul(h)
        ));
    }
    let mut cells = crate::rasterops::new_band(w, h, nodata)?;
    let tr = r.transformer();
    let outside = std::sync::atomic::AtomicUsize::new(0);
    let threads = crate::parallel::threads_for_rows(h, w.saturating_mul(h), 0);
    crate::control::begin(h);
    crate::parallel::for_each_row(
        cells.chunks_mut(w.max(1)).enumerate(),
        threads,
        || (),
        |_, _, (row, line)| {
            let mut missed = 0usize;
            for (col, cell) in line.iter_mut().enumerate() {
                let Some(v) = src.get(row * w + col).copied().filter(|v| r.is_valid(*v)) else { continue };
                let at = tr.to_lonlat(r.transform.to_world(col as f64 + 0.5, row as f64 + 0.5));
                match at.and_then(|at| grid.undulation(at.x, at.y)) {
                    Some(n) => *cell = dir.apply(f64::from(v), n) as f32,
                    None => missed += 1,
                }
            }
            outside.fetch_add(missed, std::sync::atomic::Ordering::Relaxed);
        },
    )
    .map_err(String::from)?;
    let outside = outside.into_inner();
    let converted = cells.iter().filter(|v| **v != nodata).count();
    if converted == 0 {
        return Err(format!("no cell of '{name}' with a value is within the {} grid, which covers {}", model.name(), covers(grid)));
    }
    let out = crate::rasterops::derive(
        r,
        &out_name(p, format!("{name}_{}", if dir == HeightConversion::EllipsoidalToOrthometric { "ortho" } else { "ellips" })),
        vec![cells],
    )?;
    let bytes = rustgis_data::raster::geotiff::write(&out, 0).map_err(|e| e.to_string())?;
    let messages = vec![
        format!(
            "Convert Raster Heights: band {} of '{name}', {} with {} ({} cells)",
            band + 1,
            match dir {
                HeightConversion::EllipsoidalToOrthometric => "ellipsoidal to orthometric (h − N)",
                HeightConversion::OrthometricToEllipsoidal => "orthometric to ellipsoidal (H + N)",
            },
            model.name(),
            converted
        ),
        format!("Geoid: {}", model.credit()),
    ];
    let mut losses = Vec::new();
    if outside > 0 {
        losses.push(rustgis_data::loss::LossMessage {
            code: rustgis_data::loss::LossCode::DroppedValue,
            text: format!(
                "{outside} cell(s) with a value are outside the {} grid ({}) and are left without one",
                model.name(),
                covers(grid)
            ),
        });
    }
    let name = out.name.clone();
    Ok(ToolResult {
        findings: None,
        output: Output::Layers(vec![OutputLayer::Raster { file_name: format!("{name}.tif"), name, bytes }]),
        messages,
        losses,
    })
}

/// Geoid Grid: the model's geoid heights over Thailand as a raster (longitude/latitude, one
/// arc-minute), or how far they are from EGM2008's.
pub(super) fn grid(_inp: &dyn Inputs, p: &Json) -> Result<ToolResult, String> {
    let model = model(p)?;
    let difference = match s(p, "values").trim().to_ascii_lowercase().as_str() {
        "" | "geoid height" => false,
        v if v.starts_with("difference") => true,
        v => return Err(format!("values must be one of {}, not '{v}'", GRID_VALUES.join(", "))),
    };
    if difference && model == GeoidModel::Egm2008 {
        return Err("choose another model than EGM2008 to compare with EGM2008".into());
    }
    let g = model.grid()?;
    let egm = if difference { Some(GeoidModel::Egm2008.grid()?) } else { None };
    let (rows, cols) = g.size();
    if egm.is_some_and(|e| e.size() != g.size() || e.bounds() != g.bounds()) {
        return Err("the two grids don't lie on the same points".into());
    }
    crate::control::check()?;
    let mut cells = Vec::with_capacity(rows * cols);
    for row in 0..rows {
        for col in 0..cols {
            let v = g.at(row, col).ok_or("a point of the grid is missing")?;
            let e = match egm {
                Some(e) => e.at(row, col).ok_or("a point of the EGM2008 grid is missing")?,
                None => 0.0,
            };
            cells.push(v - e);
        }
    }
    let step = g.step_deg();
    let [west, _, _, north] = g.bounds();
    // Each point the centre of its cell.
    let transform = rustgis_data::raster::GeoTransform {
        origin_x: west - step / 2.0,
        origin_y: north + step / 2.0,
        pixel_width: step,
        pixel_height: -step,
    };
    let default = if difference { format!("{}_minus_EGM2008", model.name()) } else { format!("geoid_{}", model.name()) };
    let name = out_name(p, default);
    let out = Raster::new(
        &name,
        cols as u32,
        rows as u32,
        vec![cells],
        transform,
        Crs::LonLat,
        Some(f64::from(crate::rasterops::NODATA)),
        rustgis_data::raster::ColorHint::Gray,
        "Float32",
    )
    .map_err(|e| e.to_string())?;
    let bytes = rustgis_data::raster::geotiff::write(&out, 0).map_err(|e| e.to_string())?;
    let mut messages = vec![if difference {
        format!("Geoid Grid: {} minus EGM2008 over {}, in metres, every arc-minute", model.name(), covers(g))
    } else {
        format!("Geoid Grid: the {} geoid height (N, metres above the WGS 84 ellipsoid) over {}, every arc-minute", model.name(), covers(g))
    }];
    messages.push(format!("Geoid: {}", model.credit()));
    if difference {
        messages.push(format!("Geoid: {}", GeoidModel::Egm2008.credit()));
    }
    Ok(ToolResult {
        findings: None,
        output: Output::Layers(vec![OutputLayer::Raster { file_name: format!("{name}.tif"), name, bytes }]),
        messages,
        losses: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustgis_data::raster::{ColorHint, GeoTransform};

    struct Inp {
        layers: HashMap<String, Dataset>,
        raster: Option<Raster>,
    }

    impl Inputs for Inp {
        fn dataset(&self, layer: &str) -> Option<&Dataset> {
            self.layers.get(layer)
        }
        fn selection(&self, _: &str) -> &[usize] {
            &[]
        }
        fn raster(&self, layer: &str) -> Option<crate::RasterInput<'_>> {
            let r = self.raster.as_ref().filter(|_| layer == "dem")?;
            Some(crate::RasterInput { raster: r, path: None, embedded: None, header_only: false })
        }
    }

    /// Survey points at Bangkok and Chiang Mai, and one in Tokyo, with heights in `h`.
    fn survey() -> Inp {
        let mut ds = Dataset::new("survey", GeometryType::Point, vec![Field::new("h", FieldType::Double)]);
        ds.push(Some(Geometry::Point(Coord::new(100.5, 13.75))), vec![Value::Float(-29.0)]);
        ds.push(Some(Geometry::Point(Coord::new(98.9853, 18.7883))), vec![Value::Null]);
        ds.push(Some(Geometry::Point(Coord::new(139.69, 35.69))), vec![Value::Float(40.0)]);
        Inp { layers: HashMap::from([("survey".to_string(), ds)]), raster: None }
    }

    fn number(ds: &Dataset, row: usize, field: &str) -> Option<f64> {
        ds.value(row, ds.field_index(field).unwrap()).as_f64()
    }

    #[test]
    fn points_get_the_geoid_height_and_their_heights_turned() {
        let inp = survey();
        for (model, n_bangkok) in
            [("EGM2008", -31.482), ("WHU-CASM-UGM2025", GeoidModel::WhuCasmUgm2025.grid().unwrap().undulation(100.5, 13.75).unwrap())]
        {
            let r = crate::run("geoidHeights", &inp, &serde_json::json!({"input": "survey", "heightField": "h", "model": model})).unwrap();
            let codes: Vec<_> = r.losses.iter().map(|l| l.code).collect();
            assert_eq!(
                codes,
                [rustgis_data::loss::LossCode::DroppedValue; 2],
                "Tokyo is outside, Chiang Mai has no height: {:?}",
                r.losses
            );
            assert!(r.messages.iter().any(|m| m.contains(model)), "{:?}", r.messages);
            let Output::Layer(out) = r.output else { panic!("a layer") };
            assert_eq!(out.name, "survey_geoid");
            let n = number(&out, 0, "GEOID_N").unwrap();
            assert!((n - n_bangkok).abs() < 1e-3, "{model}: {n}");
            assert!((number(&out, 0, "H_ORTHO").unwrap() - (-29.0 - n)).abs() < 1e-9);
            // Chiang Mai has a geoid height but no height to turn; Tokyo has neither.
            assert!(number(&out, 1, "GEOID_N").is_some());
            assert_eq!(number(&out, 1, "H_ORTHO"), None);
            assert_eq!(number(&out, 2, "GEOID_N"), None);
            assert_eq!(number(&out, 2, "H_ORTHO"), None);
        }
        // The other way, and without a height field only GEOID_N.
        let r = crate::run(
            "geoidHeights",
            &inp,
            &serde_json::json!({"input": "survey", "heightField": "h", "direction": "Orthometric to ellipsoidal", "model": "EGM2008"}),
        )
        .unwrap();
        let Output::Layer(out) = r.output else { panic!("a layer") };
        assert!((number(&out, 0, "H_ELLIPS").unwrap() - (-29.0 - 31.482)).abs() < 2e-3);
        let r = crate::run("geoidHeights", &inp, &serde_json::json!({"input": "survey"})).unwrap();
        let Output::Layer(out) = r.output else { panic!("a layer") };
        assert!(out.field_index("H_ORTHO").is_none() && out.field_index("GEOID_N").is_some());
    }

    #[test]
    fn a_multipoint_of_several_places_and_old_values_are_left_empty() {
        let mut ds =
            Dataset::new("pts", GeometryType::Point, vec![Field::new("h", FieldType::Double), Field::new("GEOID_N", FieldType::Double)]);
        ds.push(
            Some(Geometry::MultiPoint(vec![Coord::new(100.5, 13.75), Coord::new(98.98, 18.79)])),
            vec![Value::Float(1.0), Value::Float(99.0)],
        );
        ds.push(Some(Geometry::MultiPoint(vec![Coord::new(100.5, 13.75); 2])), vec![Value::Float(1.0), Value::Float(99.0)]);
        ds.push(Some(Geometry::Point(Coord::new(2.35, 48.85))), vec![Value::Float(1.0), Value::Float(99.0)]);
        let inp = Inp { layers: HashMap::from([("pts".to_string(), ds)]), raster: None };
        let r = crate::run("geoidHeights", &inp, &serde_json::json!({"input": "pts", "heightField": "h", "model": "EGM2008"})).unwrap();
        assert!(r.losses.iter().any(|l| l.text.starts_with("1 feature(s) are multipoints of several places")), "{:?}", r.losses);
        let Output::Layer(out) = r.output else { panic!("a layer") };
        assert_eq!(number(&out, 0, "GEOID_N"), None, "several places, and the old 99 is gone");
        assert!((number(&out, 1, "GEOID_N").unwrap() - -31.482).abs() < 2e-3, "one place twice is that place");
        assert_eq!(number(&out, 2, "GEOID_N"), None, "outside, and the old 99 is gone");
    }

    #[test]
    fn points_all_outside_thailand_are_refused() {
        let mut ds = Dataset::new("far", GeometryType::Point, vec![]);
        ds.push(Some(Geometry::Point(Coord::new(2.35, 48.85))), vec![]);
        let inp = Inp { layers: HashMap::from([("far".to_string(), ds)]), raster: None };
        let e = crate::run("geoidHeights", &inp, &serde_json::json!({"input": "far"})).err().unwrap();
        assert!(e.contains("within the WHU-CASM-UGM2025 grid"), "{e}");
        let e = crate::run("geoidHeights", &survey(), &serde_json::json!({"input": "survey", "model": "EGM96"})).err().unwrap();
        assert!(e.contains("must be one of WHU-CASM-UGM2025, EGM2008"), "{e}");
    }

    /// A 0.1° grid of 4 × 3 cells from 100.4°E, 13.8°N, all `z` but the first, which has no value.
    fn dem(z: f32) -> Raster {
        let mut cells = vec![z; 12];
        cells[0] = -9999.0;
        let transform = GeoTransform { origin_x: 100.4, origin_y: 13.8, pixel_width: 0.1, pixel_height: -0.1 };
        Raster::new("dem", 4, 3, vec![cells], transform, Crs::LonLat, Some(-9999.0), ColorHint::Gray, "Float32").unwrap()
    }

    fn raster_out(r: ToolResult) -> Raster {
        let Output::Layers(layers) = r.output else { panic!("layers") };
        let [OutputLayer::Raster { bytes, .. }] = layers.as_slice() else { panic!("one raster") };
        rustgis_data::raster::geotiff::read(std::io::Cursor::new(bytes.as_slice()), "out").unwrap()
    }

    #[test]
    fn a_raster_is_turned_cell_by_cell_and_back() {
        let inp = Inp { layers: HashMap::new(), raster: Some(dem(5.0)) };
        let r = crate::run("geoidRaster", &inp, &serde_json::json!({"input": "dem", "model": "EGM2008"})).unwrap();
        assert!(r.losses.is_empty(), "{:?}", r.losses);
        let out = raster_out(r);
        let g = GeoidModel::Egm2008.grid().unwrap();
        assert_eq!(out.value(0, 0, 0), None, "no value stays without one");
        for (col, row) in [(1, 0), (3, 2)] {
            let n = g.undulation(100.4 + 0.1 * (col as f64 + 0.5), 13.8 - 0.1 * (row as f64 + 0.5)).unwrap();
            let v = f64::from(out.value(0, col, row).unwrap());
            assert!((v - (5.0 - n)).abs() < 1e-4, "{v} vs {}", 5.0 - n);
        }
        let mut out = out;
        out.name = "dem".into();
        let back = Inp { layers: HashMap::new(), raster: Some(out) };
        let again = raster_out(
            crate::run(
                "geoidRaster",
                &back,
                &serde_json::json!({"input": "dem", "model": "EGM2008", "direction": "Orthometric to ellipsoidal"}),
            )
            .unwrap(),
        );
        assert!((again.value(0, 2, 1).unwrap() - 5.0).abs() < 1e-4);
    }

    #[test]
    fn a_raster_outside_thailand_is_refused_and_one_across_its_edge_says_so() {
        let mut far = dem(5.0);
        far.transform.origin_x = 10.0;
        let e = crate::run("geoidRaster", &Inp { layers: HashMap::new(), raster: Some(far) }, &serde_json::json!({"input": "dem"}))
            .err()
            .unwrap();
        assert!(e.contains("no cell"), "{e}");
        // Its west half west of 97°E.
        let mut edge = dem(5.0);
        edge.transform.origin_x = 96.8;
        let r =
            crate::run("geoidRaster", &Inp { layers: HashMap::new(), raster: Some(edge) }, &serde_json::json!({"input": "dem"})).unwrap();
        assert_eq!(r.losses.len(), 1);
        assert!(r.losses[0].text.starts_with("5 cell(s)"), "{}", r.losses[0].text);
    }

    #[test]
    fn the_geoid_grid_and_its_difference_from_egm2008() {
        let inp = Inp { layers: HashMap::new(), raster: None };
        let r = raster_out(crate::run("geoidGrid", &inp, &serde_json::json!({})).unwrap());
        assert_eq!((r.width, r.height), (541, 961));
        let ugm = GeoidModel::WhuCasmUgm2025.grid().unwrap();
        assert_eq!(f64::from(r.value(0, 210, 435).unwrap()), f64::from(ugm.at(435, 210).unwrap()));
        let lonlat = r.pixel_at(Coord::new(100.5, 13.75)).unwrap();
        assert_eq!(lonlat, (210, 435));
        let d = raster_out(crate::run("geoidGrid", &inp, &serde_json::json!({"values": "Difference from EGM2008"})).unwrap());
        let egm = GeoidModel::Egm2008.grid().unwrap();
        assert_eq!(d.value(0, 210, 435).unwrap(), ugm.at(435, 210).unwrap() - egm.at(435, 210).unwrap());
        let e = crate::run("geoidGrid", &inp, &serde_json::json!({"model": "EGM2008", "values": "Difference from EGM2008"})).err().unwrap();
        assert!(e.contains("another model"), "{e}");
    }
}
