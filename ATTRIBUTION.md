# Attribution

Every asset file in this repository, with its source and licence. The licences of the Rust
crates RustGIS is built from, with their copyright notices, are in
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) (the Python package's in
[apps/rustgis-python/THIRD-PARTY-LICENSES.txt](apps/rustgis-python/THIRD-PARTY-LICENSES.txt)),
which every package ships next to LICENSE. They are generated from `Cargo.lock` by
`cargo xtask notices` (it needs `cargo install --locked --features cli cargo-about@0.9.2`);
`deny.toml` lists the licences a dependency may have. The code and data RustGIS's own crates
take from other projects (the colour maps, coordinate-system tables and borrowed code below) are
listed in `INCLUDED` in [xtask/src/notices.rs](xtask/src/notices.rs), which adds them to the
same files: each with its licence texts, kept in [third-party/](third-party/) as published, and
the EPSG tables with the acknowledgement of IOGP's ownership and a link to the dataset's terms
of use.

| File | Author / source | Licence |
|---|---|---|
| Noto Sans Thai (`apps/rustgis-web/fonts/NotoSansThai-Regular.ttf`, `apps/rustgis-web/fonts/NotoSansThai-Bold.ttf`), served with the web app for Thai text | Google ([notofonts/thai](https://github.com/notofonts/thai)), version 2.000 | OFL-1.1 (`apps/rustgis-web/fonts/OFL.txt`) |
| Sarabun (`crates/render/fonts/Sarabun-Regular.ttf`, `crates/render/fonts/Sarabun-Bold.ttf`), built into the app for Thai map layouts | Cadson Demak, via [Google Fonts](https://github.com/google/fonts/tree/main/ofl/sarabun) | OFL-1.1 (`crates/render/fonts/OFL.txt`) |
| Web app icons (`apps/rustgis-web/icons/`) | The ARutGIS logo, drawn by `rustgis-cli logo` | Apache-2.0 |
| ARutGIS logo (`docs/assets/arutgis-logo.svg`, and drawn in code in `crates/render/src/logo.rs`) | Made for ARutGIS | Apache-2.0 |
| Website screenshots (`website/img/`) | Screenshots of ARutGIS, taken for its website and lessons. The maps in them show the Natural Earth basemap (public domain), elevation from [Terrain Tiles](https://registry.opendata.aws/terrain-tiles) by Mapzen on AWS Open Data (SRTM over Thailand), Thai provinces from the Department of Provincial Administration via [OpenGISData-Thailand](https://github.com/chingchai/OpenGISData-Thailand) (CC BY 4.0), the AlphaEarth Foundations Satellite Embedding dataset produced by Google and Google DeepMind (CC BY 4.0), and made-up points and parcels | Apache-2.0 (the screenshots); the data as stated |
| Website top picture (`website/img/globe.webp`) | Rendered for ARutGIS from NASA Earth imagery (Blue Marble and night lights), with the cloud, relief and water maps, as packaged in the examples of [three-globe](https://github.com/vasturiano/three-globe) (MIT); Thailand's outline from Natural Earth (public domain) | Apache-2.0 (the picture); the data as stated |
| Website globe and the link picture made from it (`website/img/3d/earth*.webp`, `website/img/3d/thai.webp`, `website/img/social*.jpg`) | NASA Earth imagery (Blue Marble, night lights) and the cloud map, as packaged in the examples of [three-globe](https://github.com/vasturiano/three-globe) (MIT), resized; Thailand's outline from Natural Earth (public domain) | Public domain (NASA, Natural Earth); MIT (the packaged files) |
| Website 3D terrain, flood and land cover pictures (`website/img/3d/inthanon*`, `website/img/3d/flood-*.webp`, `website/img/3d/ai-*.webp`) | Made for ARutGIS. Contains modified Copernicus Sentinel data 2025–2026; elevation from [Terrain Tiles](https://registry.opendata.aws/terrain-tiles) by Mapzen on AWS Open Data (SRTM over Thailand); the land cover is a result of ARutGIS's own classifier | Apache-2.0 (the pictures); the data as stated |
| Website 3D city (`website/img/3d/city*`, `website/img/3d/rama8*`, `website/img/3d/bhumibol*`, `website/img/3d/kanchana*`, `website/img/3d/phut*`) | Bangkok's buildings, roads, water and parks: © OpenStreetMap contributors, Microsoft and Google Open Buildings, through [Overture Maps](https://overturemaps.org) 2026-12-16.0, simplified and repacked; heights the data lacks from [Google Open Buildings 2.5D Temporal](https://sites.research.google/gr/open-buildings/temporal) (2023), else guessed; the sources of the bridges' dimensions are [listed with the format](website/img/3d/README.md) | ODbL 1.0 (the data); CC BY 4.0 (Google's buildings and heights); Apache-2.0 (the still picture) |
| Website geoid maps and grids (`website/img/3d/geoid*`) | Drawn and thinned from the two geoid grids below: WHU-CASM-UGM2025 (Liu, Wang and Jiang, [doi:10.5880/icgem.2026.002](https://doi.org/10.5880/icgem.2026.002)) and EGM2008 (NGA); Thailand's outline from Natural Earth (public domain) | CC BY 4.0 (WHU-CASM-UGM2025); public domain (EGM2008) |
| Website lesson pictures (`website/lessons/img/`) | Stills from the ARutGIS lesson clips: screenshots of the app and of its website. The maps in them show Natural Earth (public domain); streets and labels © OpenStreetMap contributors (ODbL 1.0) in OpenFreeMap styles; satellite pictures from USGS The National Map (public domain); one-way roads and cafes from Overture Maps, as in the lesson files below, with made-up car counts; registered population from the Department of Provincial Administration; and the website's NASA globe | Apache-2.0 (the screenshots); the data as stated |
| Website sample data (`website/data/`) and its picture (`website/img/sample.webp`) | Thai provinces: Royal Thai Survey Department, published by OCHA on [HDX](https://data.humdata.org/dataset/cod-ab-tha), simplified by about 250 m, columns chosen and renamed, regions added. Cities and rivers: Natural Earth 1:10m, with Thai names added, the Nan river named (the source calls it Yom) and the Tha Chin river separated from the Chao Phraya. The picture is a screenshot of ARutGIS showing them | CC BY 3.0 IGO (provinces); public domain (Natural Earth); Apache-2.0 (the screenshot) |
| Website lesson files (`website/data/lesson-data.zip`) | Provinces and cities: Natural Earth 1:10m, with Thai names; registered population on 31 December 2024 from the Department of Provincial Administration (also in `website/data/thailand-provinces*`). One-way roads: © OpenStreetMap contributors, through Overture Maps 2026-12-16.0, with made-up car counts. Cafes: Overture Maps Foundation 2026-12-16.0, from Meta, Foursquare (Copyright 2024 Foursquare Labs, Inc. All rights reserved; filtered and reduced to name and place) and AllThePlaces | Public domain (Natural Earth); ODbL 1.0 (roads); CDLA Permissive 2.0, Apache-2.0 and CC0 1.0 (cafes) |
| Paired binary reader-loss fixtures (`crates/engine/testdata/reading-losses/xy.*`, `crates/engine/testdata/reading-losses/xyz.*`) | The RustGIS project: one made-up point, written offline with [GDAL](https://gdal.org) 3.13.3 (FlatGeobuf and FileGDB) and [PyArrow](https://arrow.apache.org/docs/python/) 26.0.1 (GeoParquet); [fixture notes](crates/engine/testdata/reading-losses/README.md) describe the minimal data and retained files | Apache-2.0 |
| Historical release projects and preferences (`crates/engine/testdata/releases/v*.rgis`, `crates/engine/testdata/releases/v*.prefs.json`) | The RustGIS project: unchanged output of the published binaries, with made-up layer data. The [fixture README](crates/engine/testdata/releases/README.md) lists writers and archive checksums. | Apache-2.0 |
| Project file fixtures (`schema/fixtures/*.rgis`, `crates/engine/testdata/label_repel_without_breaks.rgis`), read only by tests | The RustGIS project: projects with made-up layer data | Apache-2.0 |
| RustGIS 0.13 layout projects (`crates/engine/tests/rustgis_layouts/*.rgis`), read only by tests | The RustGIS project ([opengeos/rustgis](https://github.com/opengeos/rustgis) at 2ce0c8d): projects with made-up layouts | Apache-2.0 |
| Linked GeoJSON fixture (`schema/fixtures/linked_geojson_order.geojson`), read only by tests | The RustGIS project: one made-up point | Apache-2.0 |
| Shapefile Z/M reader-loss fixtures (`crates/engine/testdata/reading-losses/shp-*`) | The RustGIS project: independently encoded, made-up point and line records following the published Shapefile specification; byte layout in [SHAPEFILE.md](crates/engine/testdata/reading-losses/SHAPEFILE.md) | Apache-2.0 |
| XLSX reader-loss fixtures (`crates/engine/testdata/reading-losses/book-*.xlsx`) | The RustGIS project: made-up one-row workbooks, encoded as Office Open XML with Python standard-library ZIP/XML writing; [fixture notes](crates/engine/testdata/reading-losses/README.md#xlsx) describe their contents | Apache-2.0 |
| ODS reader-loss fixtures (`crates/engine/testdata/reading-losses/book-*.ods`) | The RustGIS project: made-up one-row OpenDocument workbooks, independently encoded with Python standard-library ZIP/XML writing; [fixture notes](crates/engine/testdata/reading-losses/README.md#ods) describe their contents | Apache-2.0 |
| XLS/XLSB reader-loss fixtures (`crates/engine/testdata/reading-losses/book-*.xls`, `crates/engine/testdata/reading-losses/book-*.xlsb`) | The RustGIS project: made-up one-row workbooks generated offline with SheetJS CE 0.18.5; XLSB package parts were minimized; except in `book-short.xlsb`, short cell records were independently re-encoded to the published full-cell layout; [fixture notes](crates/engine/testdata/reading-losses/README.md#xls-and-xlsb) describe contents and checks | Apache-2.0 |
| Feature-service PBF reader-loss fixtures (`crates/engine/testdata/reading-losses/feature-*.pbf`) | The RustGIS project: independently encoded, made-up point answers following the published FeatureCollection protocol buffer schema; [fixture notes](crates/engine/testdata/reading-losses/README.md#feature-service-pbf) describe contents and checks | Apache-2.0 |
| OSM PBF ring-loss fixtures (`crates/engine/testdata/reading-losses/hole-*.osm.pbf`) | The RustGIS project: independently encoded, made-up nodes, ways and relation from the published OSM PBF schema; contents and checksums in [OSM.md](crates/engine/testdata/reading-losses/OSM.md) | Apache-2.0 |
| Building model of Wat Arun (`building-models/th-wat-arun.rgisbuilding`) | Outlines of the buildings, river, walls, paths and piers: © OpenStreetMap contributors, Microsoft and Google Open Buildings, through [Overture Maps](https://overturemaps.org) 2026-12-16.0; heights of the houses from [Google Open Buildings 2.5D Temporal](https://sites.research.google/gr/open-buildings/temporal) (2023); the rest modelled by eye by ARutGIS, roof colours after satellite pictures seen in Google Maps, and the great prang after photographs seen there, none of which is included | ODbL 1.0 (the model, as it is derived from the data); CC BY 4.0 (Google's buildings and heights) |
| Building model of Sathorn (`building-models/th-sathorn.rgisbuilding`) | Outlines, building parts and mapped heights, the railway, roads, canals and parks: © OpenStreetMap contributors, Microsoft and Google Open Buildings, through [Overture Maps](https://overturemaps.org) 2026-12-16.0; other heights from [Google Open Buildings 2.5D Temporal](https://sites.research.google/gr/open-buildings/temporal) (2023); colours, windows, trees and the Robot Building's face by eye by ARutGIS | ODbL 1.0 (the model, as it is derived from the data); CC BY 4.0 (Google's buildings and heights) |
| Building model of the Department of Groundwater Resources (`building-models/th-dgr-main.rgisbuilding`) | ARutGIS: modelled by eye from visitors' photos and satellite pictures seen in Google Maps, none of which is included; place and heights checked against OpenStreetMap, Overture Maps and Google Open Buildings 2.5D | Apache-2.0 |
| Interface themes (`crates/ui-egui/themes/light.json`, `dark.json`) | The RustGIS project | Apache-2.0 |
| Sample data (`countries`, `cities`, `rivers`, `lakes` GeoJSON), embedded at build time from [rustgis-assets](https://github.com/opengeos/rustgis-assets/tree/main/data) | Natural Earth 1:110m, attributes trimmed | Public domain |
| Disputed areas in the World Atlas sample (`crates/engine/data/disputed.geojson`) | The sample countries above, cut by the RustGIS project along Natural Earth's 1:10m Admin 0 – Breakaway, Disputed Areas (whose names, administrators and claimants it gives), then into stripes | Public domain |
| Worldviews (`countries_<code>.geojson` and `original/countries_<code>.geojson.gz` on [source.coop](https://source.coop/opengeos/data/rustgis/worldviews)), downloaded by the app when one is chosen, not part of it | Natural Earth's Admin 0 Countries (1:10m) and its points of view, with the sample countries' attributes by `scripts/worldviews.py` in [rustgis-assets](https://github.com/opengeos/rustgis-assets): simplified to 1:110m density, or at their original detail | Public domain |
| QGIS screenshot (`qgis-world-atlas.webp` in [rustgis-assets](https://github.com/opengeos/rustgis-assets/tree/main/images)), on the [RustGIS and QGIS](docs/comparison/qgis.md) page | Taken by the RustGIS project: [QGIS](https://qgis.org) 4.2 showing the Natural Earth sample data above | QGIS is GPL-2.0-or-later; the data is public domain |
| QGIS test corpus (`crates/map/testdata/qgis/generated/`: styles, projects and their sample data) | Dominik Strebel ([@pick2510](https://github.com/pick2510)) for the RustGIS project: written by [QGIS](https://qgis.org) 4.2.3 through its API, from `generate.py` there; the raster image marker styles and their two images (`marker.png`, `marker.jpg`) added the same way by the RustGIS project, as were the SVG marker styles and project (QGIS 4.4.0) and their two SVGs (`icon.svg`, `marker.svg`, written by `generate.py` itself); the data is made up | Apache-2.0 |
| CFF test font (`crates/render/testdata/test-cff.otf`), read only by the PDF font tests | The RustGIS project: generated for this test with [fontTools](https://github.com/fonttools/fonttools) by the script in `crates/render/testdata/README.md`; its glyphs are made up | Apache-2.0 |
| Script-only and fallback test fonts (`crates/render/testdata/test-script-only.otf`, `crates/render/testdata/test-fallback.otf`, `crates/render/testdata/test-latin-catalog.otf`) | The RustGIS project: original square outlines and script cmap variants ([generation](crates/render/testdata/README.md)) | Apache-2.0 |
| JAXA Earth catalog test copy (`crates/tiles/tests/data/jaxa_catalog.v2.md`), read only by tests | JAXA: the [JAXA Earth API](https://data.earth.jaxa.jp/) dataset catalog ([catalog.v2.md](https://data.earth.jaxa.jp/app/mcp/catalog.v2.md)), copied on 2026-11-08 | JAXA's [terms of use](https://earth.jaxa.jp/en/data/policy/): free to use and redistribute, with credit to JAXA |
| CityGML test mesh (`crates/data/tests/data/rocking-chair.gml`), read only by tests | 97 faces of the rocking chair in OGC's CityGML 3.0 sample `Building_LOD3-EPSG25832.gml` ([CityGML-3.0Encodings](https://github.com/opengeospatial/CityGML-3.0Encodings/blob/master/Moved_to_CITYGML-3.0Encoding_CityGML/Examples/Examples-from-CityGML-2.0/building/CityGMLv3/Building_LOD3-EPSG25832.gml)), copyright (c) 2013 3DXScape, copied on 2026-11-12 and rewritten as a CityGML 2.0 object, coordinates unchanged | MIT |
| Datum grid test files (`crates/data/tests/data/grids/us_noaa_conus.tif`, `crates/data/tests/data/grids/us_noaa_ethpgn.tif`), read only by the datum grid tests | NOAA's NADCON and HARN grids as converted by [PROJ-data](https://github.com/OSGeo/PROJ-data) (`us_noaa`), copied unchanged from [cdn.proj.org](https://cdn.proj.org) | Public domain |
| Database connection test files (`crates/data/testdata/sde/*.sde`), read only by tests | [@m-hollis-1](https://github.com/m-hollis-1) for the RustGIS project: written by ArcGIS Pro 3 for made-up servers (`*.example.invalid`), with no password saved | Apache-2.0 |
| Control point test files (`crates/data/tests/fixtures/gcp/*.points`), read only by tests | José Gregorio Rincón Albarracín ([@jgregoriorincon](https://github.com/jgregoriorincon)) for the RustGIS project: saved by [QGIS](https://qgis.org) 4.4 | Apache-2.0 |
| Geodesic reference sample (`crates/geom/testdata/geodtest-100.dat`), read only by the geodesic tests | Every 100th line of Charles Karney's `GeodTest-short.dat`, the [GeographicLib](https://geographiclib.sourceforge.io/C++/doc/geodesic.html#testgeod) geodesic test set, copied unchanged | MIT |
| LERC GeoTIFF test files (`crates/data/tests/data/lerc/*.tif`), read only by the LERC tests | Written for the RustGIS project by `make_lerc.py` there with [GDAL](https://gdal.org) 3.9.3 through [rasterio](https://rasterio.readthedocs.io) 1.4.3, run only to write them; the values are made up | Apache-2.0 |
| WebP GeoTIFF test file (`crates/data/tests/data/webp_lossless.tif`), read only by a test | Written for the RustGIS project with [GDAL](https://gdal.org) 3.13.4 (the commands are at the test that reads it), run only to write it; the values are made up | Apache-2.0 |
| Dense GeoTIFF overview test file (`crates/data/tests/data/overview/dense-pyramid.tif`) | Synthetic data written for RustGIS with GDAL 3.10.3. [Fixture notes](crates/data/tests/data/overview/README.md) give regeneration and reference values. | Apache-2.0 |
| Dissolve contour regression (`crates/analysis/testdata/dissolve-contours.json`), read only by tests | Three polygons reduced to ten vertices from the U.S. Census Bureau's [2024 TIGER/Line Census Blocks for Oregon](https://www2.census.gov/geo/tiger/TIGER2024/TABBLOCK20/tl_2024_41_tabblock20.zip) | Public domain |
| Analysis reference corpus (`crates/analysis/tests/reference/`: layers and expected results) | Written for the RustGIS project from `generate.py` there: the layers are made up; the expected results were computed by [GEOS](https://libgeos.org) 3.13.1 through [Shapely](https://shapely.readthedocs.io) 2.1.2, and distances, buffers, areas and lengths by GeographicLib in [PROJ](https://proj.org) 9.5.1 through [pyproj](https://pyproj4.github.io/pyproj/) 3.7.2, run only to write them (GEOS is LGPL-2.1, Shapely BSD-3-Clause, PROJ and pyproj MIT; none is included in or linked into RustGIS) | Apache-2.0 |
| GeoLens publish contract fixtures (`crates/engine/testdata/geolens/*.json`), read only by tests | [GeoLens](https://github.com/geolens-io/geolens): vendored publish manifest v2 JSON schema, loss kinds, and style test fixtures (`geolens-manifest-v2.schema.json`, `geolens-loss-kinds.json`, `geolens-style-fixtures.json`) | Apache-2.0 OR MIT |

Coordinate systems are looked up by EPSG and ESRI code in the catalog of
[terrio-crs](https://github.com/opengeos/terrio) (see below), written as PROJ definitions as GDAL
3.13.3 writes them. Two EPSG codes it doesn't compute (EPSG:3752 and 22700, in
`crates/data/src/raster/crs.rs`) keep the definitions RustGIS read them by before, from PostGIS's
`spatial_ref_sys`, itself derived from the
[EPSG Geodetic Parameter Dataset](https://epsg.org) (owned by IOGP, under its
[terms of use](https://epsg.org/terms-of-use.html)): PROJ definitions that approximate it, not the
dataset itself. Two ESRI codes it lacks (ESRI:10820 and 65162, in the same file) are
Esri's projected coordinate systems from Esri's
[projection-engine-db-doc](https://github.com/Esri/projection-engine-db-doc)
(Apache-2.0), as imported into the [PROJ](https://proj.org) database (MIT) and written as
PROJ definitions by PROJ 9.7.1.
Coordinates are transformed by [terrio-crs](https://github.com/opengeos/terrio) (MIT), which
carries its own tables derived from the EPSG Geodetic Parameter Dataset (© IOGP, under its terms
of use) through PROJ's database; its NOTICE, with their sources, is in THIRD-PARTY-LICENSES.txt.
The WKT2 test corpus (`crates/data/src/raster/wkt2_corpus.tsv`) is 84 of those EPSG and Esri
coordinate systems written as WKT2 by PROJ 9.7.1 through pyproj 3.7.2 (the Italian and Swiss
rows by PROJ 9.8.1).
The ESRI datum test corpus (`crates/data/src/raster/esri_datum_corpus.tsv`) contains 42 EPSG
coordinate systems written as ESRI WKT1, 13 of them through pyproj 3.7.2, 17 Italian ones by
GDAL 3.13 and 12 on datums known by their Esri name by a PROJ 9.9.0 build. Reference coordinates
in both corpora are PROJ 9.8.1's (pyproj 3.8.0) for each row's WKT.

The GeoLibre tool suite ([geolibre-rust](https://github.com/opengeos/geolibre-rust), MIT, built
on [whitebox-wasm](https://github.com/opengeos/whitebox-wasm), MIT OR Apache-2.0) is not part of
RustGIS: the desktop app and command line run its separately downloaded `geolibre` runner, and
the web app loads its WebAssembly runner (the `geolibre-wasm` npm package, from jsDelivr, which
carries its own licence and third-party notices) when asked. Its tool names, descriptions and
categories come from the runner's manifests.

The scientific colour ramps (`crates/map/src/color/scientific.rs`) are sampled from published
colour maps: Viridis, Plasma, Inferno and Magma by Stéfan van der Walt and Nathaniel Smith (CC0),
and Cividis by Jamie R. Nuñez, Christopher R. Anderton and Ryan S. Renslow, as
[matplotlib](https://matplotlib.org) ships them (matplotlib licence); Turbo by Anton Mikhailov,
Copyright 2019 Google LLC (Apache-2.0); Batlow, Vik, Roma and Oleron from Fabio Crameri's
[Scientific colour maps](https://www.fabiocrameri.ch/colourmaps/), Copyright (c) 2020 Fabio
Crameri (MIT, through [cmcrameri](https://github.com/callumrollo/cmcrameri)); and Balance,
Haline, Deep and Topo from [cmocean](https://matplotlib.org/cmocean/), Copyright (c) 2015
Kristen M. Thyng (MIT). The Matplotlib group's colour maps (`crates/map/src/color/matplotlib.rs`)
are sampled from [rio-tiler](https://github.com/cogeotiff/rio-tiler)'s tables, Copyright (c) 2021
cogeotiff (BSD-3-Clause): matplotlib's own maps (matplotlib licence; its
ColorBrewer maps, such as Blues and RdYlBu, Copyright (c) 2002 Cynthia Brewer, Mark Harrower and
The Pennsylvania State University, Apache-2.0; its gist maps, such as gist_earth, from Yorick,
Copyright (c) 1996 The Regents of the University of California, under a BSD-style licence),
cmocean's (MIT, as above) and rio-tiler's cfastie, rplumbo and schwarzwald. The full licence
texts are in THIRD-PARTY-LICENSES.txt.

Three pieces of code follow other projects' code, and their licences are in
THIRD-PARTY-LICENSES.txt too: the reader of ArcGIS feature-service answers as protocol buffers
(`crates/data/src/esripbf.rs`) follows [Terrio](https://github.com/opengeos/terrio)'s ESRIPBF reader
(Copyright (c) 2026 Qiusheng Wu and Terrio contributors, MIT), and both follow Esri's published
[`FeatureCollection.proto`](https://github.com/Esri/arcgis-pbf) (Apache-2.0); where a label goes in an area (`pole_of_inaccessibility` in
`crates/tiles/src/symbols.rs`) follows [polylabel](https://github.com/mapbox/polylabel)
(Copyright (c) 2016 Mapbox, ISC); and telling expression filters from legacy ones
(`is_expression_filter` in `crates/tiles/src/style.rs`) follows the
[MapLibre style specification](https://github.com/maplibre/maplibre-style-spec) (Copyright (c)
2020 MapLibre contributors and Mapbox, BSD-3-Clause).

Icons are original vector drawings in code (`crates/ui-egui/src/icons.rs`). Apart from Sarabun
for map layouts (above), fonts are not bundled: the interface uses an installed system sans-serif
when one is found, otherwise the
Ubuntu Light face that ships inside `epaint_default_fonts` (Ubuntu Font Licence 1.0). For an
interface language those faces cannot draw, the app downloads a fallback from
[rustgis-assets](https://github.com/opengeos/rustgis-assets/tree/main/fonts), where each font's
licence is kept beside it: Noto Sans SC, TC, JP or KR for Simplified Chinese, Traditional Chinese,
Japanese or Korean; Noto Sans for extended Latin, Noto Sans Bengali, Noto Sans Lao; and
Vazirmatn for Arabic script (all SIL Open Font License 1.1).

## Data ARutGIS reads from the web

Not in the repository or the packages: fetched when asked for, with the credit shown in the app.

| Data | Author / source | Licence |
|---|---|---|
| WHU-CASM-UGM2025 geoid grid for Thailand (`crates/data/geoid/whu-casm-ugm2025-th.geoid`), built into the app | Computed for ARutGIS from the WHU-CASM-UGM2025 gravity field model by Cong Liu, Zhengtao Wang and Tao Jiang (Wuhan University, Chinese Academy of Surveying and Mapping), [doi:10.5880/icgem.2026.002](https://doi.org/10.5880/icgem.2026.002), via ICGEM; heights for the topographic correction from Copernicus GLO-90 (© DLR e.V. 2010–2014 and © Airbus Defence and Space GmbH 2014–2018, provided under COPERNICUS by the European Union and ESA); [how it was made](crates/data/geoid/README.md) | CC BY 4.0 (the model) |
| EGM2008 geoid grid for Thailand (`crates/data/geoid/egm2008-th.geoid`), built into the app | National Geospatial-Intelligence Agency: EGM2008 geoid heights on its 1′ grid, as [GeographicLib](https://geographiclib.sourceforge.io/C++/doc/geoid.html) distributes them (`egm2008-1.pgm`), cut to Thailand | Public domain (US Government work) |
| Thai administrative boundaries, กรมการปกครอง (`crates/tiles/src/thai_boundaries.rs`) | Department of Provincial Administration (DOPA), via [OpenGISData-Thailand](https://github.com/chingchai/OpenGISData-Thailand) | CC BY 4.0 |
| Thai administrative boundaries, กรมแผนที่ทหาร (the `boundaries-data` branch, from `.github/workflows/thai-boundaries-data.yml`) | Royal Thai Survey Department (RTSD), via OCHA ROAP on the [Humanitarian Data Exchange](https://data.humdata.org/dataset/cod-ab-tha) | CC BY-IGO |
| World elevation for 3D terrain (`crates/tiles/src/elevation.rs`) | [Terrain Tiles](https://registry.opendata.aws/terrain-tiles) by Mapzen on AWS Open Data; over Thailand from SRTM. The credit its sources require ([attribution](https://github.com/tilezen/joerd/blob/master/docs/attribution.md)): Mapzen. ArcticDEM terrain data DEM(s) were created from DigitalGlobe, Inc., imagery and funded under National Science Foundation awards 1043681, 1559691, and 1542736; Australia terrain data © Commonwealth of Australia (Geoscience Australia) 2017; Austria terrain data © offene Daten Österreichs – Digitales Geländemodell (DGM) Österreich; Canada terrain data contains information licensed under the Open Government Licence – Canada; Europe terrain data produced using Copernicus data and information funded by the European Union - EU-DEM layers; Global ETOPO1 terrain data U.S. National Oceanic and Atmospheric Administration; Mexico terrain data source: INEGI, Continental relief, 2016; New Zealand terrain data Copyright 2011 Crown copyright (c) Land Information New Zealand and the New Zealand Government (All rights reserved); Norway terrain data © Kartverket; United Kingdom terrain data © Environment Agency copyright and/or database right 2015. All rights reserved; United States 3DEP (formerly NED) and global GMTED2010 and SRTM terrain data courtesy of the U.S. Geological Survey. | As each source's terms |
| 3D buildings from OpenStreetMap (`crates/tiles/src/buildings3d.rs`, through Overpass) | © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright) | ODbL 1.0 |
| 3D buildings from Overture Maps (`crates/tiles/src/overture.rs`), read in place from the latest release | [Overture Maps Foundation](https://overturemaps.org) (from OpenStreetMap, Esri Community Maps, Google Open Buildings, Microsoft ML Buildings and others); the credit is in each release's [attribution](https://docs.overturemaps.org/attribution) | ODbL 1.0 |
| Building heights from Google Open Buildings 2.5D Temporal (`crates/tiles/src/google25d.rs`), desktop app only | Google ([sites.research.google/open-buildings](https://sites.research.google/gr/open-buildings/)) | CC BY 4.0 |
