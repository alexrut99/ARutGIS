//! Publication sheets, figures and styles, and the boxes they are drawn with.

use super::*;

/// The font of a Thai standard map: Sarabun, bundled (`rustgis_render::families::BUILTIN`).
pub const THAI_FONT: &str = "Sarabun";

/// Text in [`THAI_FONT`].
pub(super) fn thai_text(text: impl Into<String>, size: f64, bold: bool, align: TextAlign) -> ElementKind {
    ElementKind::Text {
        text: text.into(),
        markup: false,
        size,
        color: Rgba::rgb(0x1A, 0x1A, 0x1A),
        bold,
        italic: false,
        align,
        justify: false,
        letter_spacing: 0.0,
        font: FontFamily::Sans,
        font_name: Some(THAI_FONT.to_string()),
        rotation: 0.0,
        wrap: false,
        valign: Default::default(),
        line_spacing: LINE_SPACING,
        case: Default::default(),
        halo: Default::default(),
        outline: None,
        fill: Default::default(),
    }
}

/// A Thai standard map sheet on `l`, as Thai agencies and ArcGIS layouts arrange one: a double
/// neatline; the title; the map at a round scale with a UTM grid labelled on every side; and a
/// panel (at the right on a landscape page, under the map on a portrait one) with the north
/// arrow, scale bar and scale, the legend, a locator map of Thailand and the map's particulars
/// (coordinate system, sources, maker, date in the Buddhist Era).
pub(crate) fn thai_standard(s: &mut Session, p: &Value, l: &mut Layout) -> Result<(), String> {
    let (w, h) = (l.width, l.height);
    // Drawn in UTM, as Thai maps are: the zone the map's centre is in (47N west of 102°E).
    if b(p, "utm") == Some(true) && !s.map().projection.is_globe() {
        let zone = if s.map().center_lonlat().x >= 102.0 { "thaiUtm48" } else { "thaiUtm47" };
        let utm = rustgis_map::Projection::from_code(zone)?;
        if s.map().projection.code() != utm.code() {
            s.map_mut().set_projection(utm);
        }
    }
    let map = s.map().name.clone();
    let title = ps(p, "title").map(str::trim).filter(|t| !t.is_empty()).map_or_else(|| map.clone(), str::to_string);
    let sources = ps(p, "sources").map(str::trim).filter(|t| !t.is_empty()).unwrap_or("(แหล่งข้อมูล)").to_string();
    let author = ps(p, "author").map(str::trim).filter(|t| !t.is_empty()).unwrap_or("(ชื่อผู้จัดทำ)").to_string();
    let k = w.min(h) / 210.0;
    let ink = Rgba::rgb(0x1A, 0x1A, 0x1A);
    let clear = Rgba::new(0, 0, 0, 0);
    let lines = Rgba::new(0x1A, 0x1A, 0x1A, 160);
    // The double neatline.
    let m = 7.0 * k;
    l.add("Neatline", (m, m, w - 2.0 * m, h - 2.0 * m), pub_box(clear, ink, 1.6));
    let m2 = m + 1.6 * k;
    l.add("Inner Neatline", (m2, m2, w - 2.0 * m2, h - 2.0 * m2), pub_box(clear, ink, 0.5));
    let (x0, y0) = (m2 + 4.0 * k, m2 + 3.0 * k);
    let (iw, ih) = (w - 2.0 * (m2 + 4.0 * k), h - 2.0 * (m2 + 3.0 * k));
    // A title longer than the sheet is wide is broken into lines between its words (Thai has no
    // spaces to break at), and the map starts below them (below three at most: a longer title
    // runs on under them).
    let title_size = 20.0 * k;
    let face = rustgis_render::layout::TextFace { bold: true, font_name: Some(THAI_FONT), aligned: true, ..Default::default() };
    let title = rustgis_render::layout::wrap_text(&title, iw, title_size, face);
    let title_lines = title.lines().count().clamp(1, 3);
    let title_h = 11.0 * k + (title_lines - 1) as f64 * rustgis_render::layout::line_pitch_mm(title_size);
    l.add("Title", (x0, y0, iw, title_h), thai_text(title, title_size, true, TextAlign::Center));
    let top = y0 + title_h + 2.0 * k;
    let bottom = y0 + ih;
    // Room round the map for its grid's labels.
    let gap = (rustgis_render::layout::OUTSIDE_LABEL_MM + 1.0) * k;
    let landscape = w >= h;
    let (frame_rect, panel) = if landscape {
        let pw = (0.27 * iw).max(60.0 * k);
        ((x0 + gap, top + gap, iw - pw - 2.0 * gap - 3.0 * k, bottom - top - 2.0 * gap), (x0 + iw - pw, top, pw, bottom - top))
    } else {
        let ph = (0.3 * (bottom - top)).max(55.0 * k);
        ((x0 + gap, top + gap, iw - 2.0 * gap, bottom - top - ph - 2.0 * gap - 3.0 * k), (x0, bottom - ph, iw, ph))
    };
    let (fx, fy, fw, fh) = frame_rect;
    // The map at a round scale (1:25,000, not 1:23,817), its UTM grid labelled on every side.
    let mut kind = frame_kind(s, &map, fw, FrameShape::Rectangle);
    if let ElementKind::MapFrame { scale, grid, .. } = &mut kind {
        *scale = round_scale(*scale);
        *grid = Some(rustgis_map::layout::Grid {
            kind: rustgis_map::layout::GridKind::Measured,
            color: lines,
            width: 0.4,
            edges: rustgis_map::layout::GridEdges { top: true, bottom: true, left: true, right: true },
            // Outside the frame, the sides' reading up their edges, as ArcGIS and topographic
            // maps print them.
            outside: true,
            label_orientation: Orientation::Vertical,
            ..Default::default()
        });
    }
    let frame = l.add("Map Frame", (fx, fy, fw, fh), kind);
    // The panel's boxes, each a heading and its contents.
    let boxed = |l: &mut Layout, name: &str, heading: &str, (bx, by, bw, bh): (f64, f64, f64, f64)| -> (f64, f64, f64, f64) {
        l.add(format!("{name} Box"), (bx, by, bw, bh), pub_box(clear, ink, 0.6));
        let hh = 6.0 * k;
        if !heading.is_empty() {
            l.add(
                format!("{name} Heading"),
                (bx + 2.0 * k, by + 1.0 * k, bw - 4.0 * k, hh),
                thai_text(heading, 10.0 * k, true, TextAlign::Center),
            );
        }
        let pad = 2.0 * k;
        let head = if heading.is_empty() { 0.0 } else { hh + 1.0 * k };
        (bx + pad, by + pad + head, bw - 2.0 * pad, bh - 2.0 * pad - head)
    };
    let (px, py, pw, ph) = panel;
    let spacing = 2.5 * k;
    // North arrow, scale bar and scale.
    let scale_box = |l: &mut Layout, r: (f64, f64, f64, f64)| {
        let (cx, cy, cw, ch) = boxed(l, "Scale", "", r);
        let aw = (ch * 0.55).min(cw * 0.25);
        l.add("North Arrow", (cx, cy, aw, ch), ElementKind::north_arrow(frame));
        let sx = cx + aw + 3.0 * k;
        let sw = cw - aw - 3.0 * k;
        l.add("Scale Text", (sx, cy, sw, ch * 0.35), thai_text("มาตราส่วน {scale}", 10.0 * k, true, TextAlign::Center));
        l.add("Scale Bar", (sx, cy + ch * 0.4, sw, ch * 0.5), ElementKind::scale_bar(frame));
    };
    // A locator map of Thailand, the map's extent outlined on it.
    let locator = |l: &mut Layout, r: (f64, f64, f64, f64)| {
        let (cx, cy, cw, ch) = boxed(l, "Locator", "แผนที่แสดงที่ตั้ง", r);
        // Thailand runs about 1,650 km north to south and 800 km across.
        let scale = round_scale((1_700_000.0 / (ch / 1000.0)).max(850_000.0 / (cw / 1000.0)));
        let mut kind = frame_kind(s, &map, cw, FrameShape::Rectangle);
        if let ElementKind::MapFrame { center, scale: sc, extent_of, bearing, pitch, .. } = &mut kind {
            *center = Coord::new(100.9, 13.0);
            *sc = scale;
            *extent_of = Some(frame);
            (*bearing, *pitch) = (0.0, 0.0);
        }
        l.add("Locator Map", (cx, cy, cw, ch), kind);
    };
    // The map's particulars, the date in the Buddhist Era.
    let info = |l: &mut Layout, r: (f64, f64, f64, f64)| {
        let (cx, cy, cw, ch) = boxed(l, "Information", "", r);
        let text = format!("ระบบพิกัด: {{crs}}\nที่มาของข้อมูล: {sources}\nจัดทำโดย: {author}\nวันที่จัดทำ: {{thaidate}}");
        // Smaller in a narrow column, so the coordinate system's name fits on its line.
        let size = (8.5 * k).min(cw / 8.0);
        l.add("Information", (cx, cy, cw, ch), thai_text(text, size, false, TextAlign::Left));
    };
    let legend = |l: &mut Layout, r: (f64, f64, f64, f64)| {
        let (cx, cy, cw, ch) = boxed(l, "Legend", "คำอธิบายสัญลักษณ์", r);
        l.add(
            "Legend",
            (cx, cy, cw, ch),
            ElementKind::Legend {
                frame,
                title: String::new(),
                all_classes: false,
                hide_other: true,
                show_no_data: false,
                exclude: Vec::new(),
                layer_order: Vec::new(),
                column_breaks: Vec::new(),
                look: Default::default(),
                columns: 1,
                labels: Default::default(),
                color: None,
                text_size: rustgis_map::layout::LEGEND_TEXT_PT,
                fit: LegendFit::Manual,
                show_layer_names: LayerNames::Shown,
                class_labels: Default::default(),
                hidden_classes: Default::default(),
                patches: Default::default(),
                headings: Default::default(),
                class_details: Default::default(),
                one_row: false,
                wrap_width: None,
                halo: Default::default(),
                show_counts: Default::default(),
                subtitle: Default::default(),
                sizes: Default::default(),
            },
        );
    };
    if landscape {
        // Top to bottom: scale, legend, locator, particulars.
        let (sh, lh, ih2) = (24.0 * k, (pw * 0.95).min(ph * 0.4), 24.0 * k);
        let legend_h = ph - sh - lh - ih2 - 3.0 * spacing;
        scale_box(l, (px, py, pw, sh));
        legend(l, (px, py + sh + spacing, pw, legend_h));
        locator(l, (px, py + sh + legend_h + 2.0 * spacing, pw, lh));
        info(l, (px, py + ph - ih2, pw, ih2));
    } else {
        // Left to right: legend; scale over the particulars; the locator.
        let cw = (pw - 2.0 * spacing) / 3.0;
        legend(l, (px, py, cw, ph));
        let sh = ph * 0.45;
        scale_box(l, (px + cw + spacing, py, cw, sh));
        info(l, (px + cw + spacing, py + sh + spacing, cw, ph - sh - spacing));
        locator(l, (px + 2.0 * (cw + spacing), py, cw, ph));
    }
    Ok(())
}

/// One of `layout.publication`'s profiles.
#[derive(Clone, Copy, Debug)]
pub struct PublicationProfile {
    pub id: &'static str,
    pub label: &'static str,
    /// A sheet (a frame, title and boxed footer), else a figure (the map edge to edge, its title
    /// and sources left to the caption).
    pub sheet: bool,
    /// The page, in mm. A height of 0 follows the map's shape.
    pub width: f64,
    pub height: f64,
}

/// `layout.publication`'s figures, for a journal or a thesis: the map edge to edge, its title and
/// sources left to the caption.
pub(in crate::cmd::layout) const FIGURES: &[PublicationProfile] = &[
    PublicationProfile { id: "figure-1col", label: "Journal figure, 1 column (90 mm)", sheet: false, width: 90.0, height: 0.0 },
    PublicationProfile { id: "figure-1.5col", label: "Journal figure, 1.5 columns (140 mm)", sheet: false, width: 140.0, height: 0.0 },
    PublicationProfile { id: "figure-2col", label: "Journal figure, 2 columns (190 mm)", sheet: false, width: 190.0, height: 0.0 },
    PublicationProfile { id: "thesis-full", label: "Thesis figure, full page (160 × 225 mm)", sheet: false, width: 160.0, height: 225.0 },
    PublicationProfile { id: "thesis-half", label: "Thesis figure, half page (160 × 110 mm)", sheet: false, width: 160.0, height: 110.0 },
];

/// `layout.publication`'s profiles, in [`PAGES`] order: paper in portrait then landscape
/// (`a4-portrait`, "A4 portrait sheet"), slides once under their landscape page ids, then figures.
/// Built once from the page and figure lists, so a new page size is a sheet too; generated names
/// live for the program, as a constant's would.
pub static PUBLICATION_PROFILES: LazyLock<Vec<PublicationProfile>> = LazyLock::new(|| {
    let name = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    let sheets = PAGES.iter().flat_map(|&(size, label, w, h)| {
        if rustgis_map::layout::is_slide_page(size) {
            vec![PublicationProfile { id: size, label, sheet: true, width: w, height: h }]
        } else {
            [("portrait", w, h), ("landscape", h, w)]
                .map(|(orientation, width, height)| PublicationProfile {
                    id: name(format!("{size}-{orientation}")),
                    label: name(format!("{label} {orientation} sheet")),
                    sheet: true,
                    width,
                    height,
                })
                .to_vec()
        }
    });
    sheets.chain(FIGURES.iter().copied()).collect()
});

/// `layout.publication`'s styles for a sheet, by the name `"style"` takes, with their names in
/// English: the default first.
pub const PUBLICATION_STYLES: &[(&str, &str)] = &[
    ("classic", "Classic"),
    ("banner", "Banner"),
    ("panel", "Panel"),
    ("editorial", "Editorial"),
    ("modular", "Modular"),
    ("poster", "Poster"),
    ("edge", "Edge"),
];

/// The mosaic style, which `"style"` takes with a list of `"panels"`: not in [`PUBLICATION_STYLES`],
/// which lists the styles that need no more than their name (the one-click menu makes those), and
/// listed by the layout wizard, which asks for the panels.
pub const PUBLICATION_MOSAIC: (&str, &str) = ("mosaic", "Mosaic");

/// The most panels a mosaic takes: past six, A4's cells are too small to read.
pub const PUBLICATION_MAX_PANELS: usize = 6;

/// The most characters a mosaic panel's label takes.
pub const PUBLICATION_MAX_PANEL_LABEL: usize = 80;

/// The credit line `layout.publication` writes when `"author"` isn't given (`{date}` is filled
/// with today's date when the layout is drawn), in English; another `"language"` writes its own
/// ([`SheetLanguage::credit`](super::SheetLanguage::credit)).
pub const PUBLICATION_DEFAULT_CREDIT: &str = super::SheetLanguage::ENGLISH.credit;

/// The headings of a publication's sources and cartographic reference when `"headings"` doesn't
/// give them.
/// In English; another `"language"` writes its own.
pub const PUBLICATION_HEADINGS: [&str; 2] = super::SheetLanguage::ENGLISH.headings;

/// The publication's layout name when `"name"` doesn't give one (numbered when a layout already
/// has it): data, not translated.
pub const PUBLICATION_NAME: &str = "Publication";

/// The most texts a publication layout takes in one list, such as its sources.
pub const MAX_PUBLICATION_LINES: usize = 50;

/// The longest text a publication layout takes in one field, in characters.
pub const MAX_PUBLICATION_TEXT: usize = 2000;

/// The default accent colour of a [`PUBLICATION_STYLES`] style id, or `None` if unknown.
pub fn publication_style_accent(style: &str) -> Option<Rgba> {
    Style::parse(style).map(Style::accent)
}

/// Whether a [`PUBLICATION_STYLES`] style id keeps the locator and legend in a column beside the
/// map, leaving only the north arrow and scale bar to the frame's corners.
pub fn publication_style_has_column(style: &str) -> bool {
    Style::parse(style).is_some_and(Style::has_column)
}

/// Whether a [`PUBLICATION_STYLES`] style id sets its surrounds on cards, each with its own box.
pub fn publication_style_cards(style: &str) -> bool {
    Style::parse(style).is_some_and(Style::cards)
}

/// How a publication sheet is arranged around its map.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::cmd::layout) enum Style {
    /// The title over the map, the footer's boxes under it.
    Classic,
    /// The title and subtitle in a band of the accent colour across the top.
    Banner,
    /// The map at the left; a panel at the right with the title, the locator, the legend, the
    /// sources and the reference.
    Panel,
    /// A magazine's page: the title large in serif, a column at the right with the note, the
    /// locator and the legend.
    Editorial,
    /// Cards on a light page: the map in one, the locator and the legend in one each beside it,
    /// the sources and the reference in tinted ones under them.
    Modular,
    /// The page in the accent colour: the title and subtitle in light text across the top, the
    /// map in a light card, the footer in darker blocks.
    Poster,
    /// The map from one side of the page to the other, on a paper of its own colour: a kicker and
    /// the title over it, up to three headline figures under it, the footer unboxed under a thin
    /// rule.
    Edge,
    /// A classic sheet whose map area holds a key map and detail frames numbered on it (#3513).
    /// Not in [`PUBLICATION_STYLES`], which lists the styles that need no more than their name (see [`PUBLICATION_MOSAIC`]):
    /// this one takes `"panels"`.
    Mosaic,
}

impl Style {
    pub(in crate::cmd::layout) fn parse(code: &str) -> Option<Self> {
        match code.trim() {
            "classic" => Some(Style::Classic),
            "banner" => Some(Style::Banner),
            "panel" => Some(Style::Panel),
            "editorial" => Some(Style::Editorial),
            "modular" => Some(Style::Modular),
            "poster" => Some(Style::Poster),
            "edge" => Some(Style::Edge),
            "mosaic" => Some(Style::Mosaic),
            _ => None,
        }
    }

    pub(in crate::cmd::layout) fn code(self) -> &'static str {
        match self {
            Style::Classic => "classic",
            Style::Banner => "banner",
            Style::Panel => "panel",
            Style::Editorial => "editorial",
            Style::Modular => "modular",
            Style::Poster => "poster",
            Style::Edge => "edge",
            Style::Mosaic => "mosaic",
        }
    }

    /// The accent colour when none is given: a deep blue, green or brown (a poster's page), or an
    /// edge sheet's brick red, the same on a light paper and on a dark one.
    pub(in crate::cmd::layout) fn accent(self) -> Rgba {
        match self {
            Style::Classic | Style::Mosaic => Rgba::rgb(0x2B, 0x26, 0x20),
            Style::Banner => Rgba::rgb(0x4A, 0x34, 0x26),
            Style::Panel => Rgba::rgb(0x2E, 0x5E, 0x3A),
            Style::Editorial => Rgba::rgb(0x1F, 0x2D, 0x4D),
            Style::Modular => Rgba::rgb(0x2F, 0x6B, 0x4F),
            Style::Poster => Rgba::rgb(0x3A, 0x26, 0x18),
            Style::Edge => Rgba::rgb(0xB4, 0x43, 0x2E),
        }
    }

    /// Whether it has a column beside the map for the locator and legend.
    pub(in crate::cmd::layout) fn has_column(self) -> bool {
        matches!(self, Style::Panel | Style::Editorial | Style::Modular)
    }

    /// Whether its surrounds sit on cards with rounded corners.
    pub(in crate::cmd::layout) fn cards(self) -> bool {
        matches!(self, Style::Modular | Style::Poster)
    }
}

/// How a style draws its footer: its boxes' fill, outline and corners, and its texts' colours.
#[derive(Clone, Copy)]
pub(in crate::cmd::layout) struct Look {
    pub(in crate::cmd::layout) head: Rgba,
    pub(in crate::cmd::layout) body: Rgba,
    pub(in crate::cmd::layout) small: Rgba,
    pub(in crate::cmd::layout) fill: Rgba,
    pub(in crate::cmd::layout) outline: Rgba,
    pub(in crate::cmd::layout) width: f64,
    pub(in crate::cmd::layout) radius: f64,
}

/// Where a style sets the locator and the legend (under it) beside the map rather than over it:
/// the room left for them there, in page millimetres.
#[derive(Clone, Copy, Debug)]
pub(in crate::cmd::layout) struct Column {
    pub(in crate::cmd::layout) x: f64,
    pub(in crate::cmd::layout) y: f64,
    pub(in crate::cmd::layout) w: f64,
    pub(in crate::cmd::layout) h: f64,
}

/// A rectangle with no outline (`width` 0) or no fill (`fill` transparent).
pub(in crate::cmd::layout) fn pub_box(fill: Rgba, outline: Rgba, width: f64) -> ElementKind {
    pub_card(fill, outline, width, 0.0)
}

/// [`pub_box`] with its corners rounded by `radius` millimetres.
pub(in crate::cmd::layout) fn pub_card(fill: Rgba, outline: Rgba, width: f64, radius: f64) -> ElementKind {
    ElementKind::Rectangle { fill, outline, width, radius, dash: None }
}

/// Where a page's visual centre sits down it, as a share of its height: a little above its middle,
/// where the eye takes a page's centre to be.
pub(in crate::cmd::layout) const VISUAL_CENTRE_DOWN: f64 = 0.45;

/// How far `at` (page mm) is from the visual centre of a page `page` (mm) wide and tall.
pub(in crate::cmd::layout) fn visual_centre_offset(at: (f64, f64), (w, h): (f64, f64)) -> f64 {
    (at.0 - w / 2.0).hypot(at.1 - h * VISUAL_CENTRE_DOWN)
}

/// `accent` as a small text on `paper`: as given where it reaches [`TEXT_CONTRAST`] against it,
/// else mixed toward `ink`, that paper's text colour, in twentieths until it does. A paper on
/// which no mix reaches it (a mid grey) gives `ink`, as the other texts have.
pub(in crate::cmd::layout) fn accent_ink(accent: Rgba, paper: Rgba, ink: Rgba) -> Rgba {
    (0..20u8)
        .map(|step| {
            let t = f64::from(step) / 20.0;
            let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
            Rgba::rgb(mix(accent.r(), ink.r()), mix(accent.g(), ink.g()), mix(accent.b(), ink.b()))
        })
        .find(|&c| contrast(c, paper) >= TEXT_CONTRAST)
        .unwrap_or(ink)
}

/// The least contrast WCAG asks of a small text against its background.
const TEXT_CONTRAST: f64 = 4.5;

/// The WCAG contrast ratio of two opaque colours, 1 to 21.
fn contrast(a: Rgba, b: Rgba) -> f64 {
    let luminance = |c: Rgba| {
        let linear = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
