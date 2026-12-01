//! The scale bar's options: units, style, divisions and labels.

use super::*;

/// The units a scale bar counts in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScaleUnits {
    /// Millimetres, centimetres, metres or kilometres, whichever reads better at the frame's scale.
    #[default]
    Auto,
    Kilometers,
    Meters,
    Miles,
    Feet,
    NauticalMiles,
}

impl ScaleUnits {
    pub const ALL: [ScaleUnits; 6] =
        [ScaleUnits::Auto, ScaleUnits::Kilometers, ScaleUnits::Meters, ScaleUnits::Miles, ScaleUnits::Feet, ScaleUnits::NauticalMiles];

    pub fn code(self) -> &'static str {
        match self {
            ScaleUnits::Auto => "auto",
            ScaleUnits::Kilometers => "kilometers",
            ScaleUnits::Meters => "meters",
            ScaleUnits::Miles => "miles",
            ScaleUnits::Feet => "feet",
            ScaleUnits::NauticalMiles => "nauticalMiles",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ScaleUnits::Auto => "Automatic (mm to km)",
            ScaleUnits::Kilometers => "Kilometers",
            ScaleUnits::Meters => "Meters",
            ScaleUnits::Miles => "Miles",
            ScaleUnits::Feet => "Feet",
            ScaleUnits::NauticalMiles => "Nautical miles",
        }
    }

    pub fn from_name(s: &str) -> Option<ScaleUnits> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(ScaleUnits::Auto),
            "kilometers" | "kilometres" | "km" => Some(ScaleUnits::Kilometers),
            "meters" | "metres" | "m" => Some(ScaleUnits::Meters),
            "miles" | "mi" => Some(ScaleUnits::Miles),
            "feet" | "ft" => Some(ScaleUnits::Feet),
            "nauticalmiles" | "nautical miles" | "nmi" | "nm" => Some(ScaleUnits::NauticalMiles),
            _ => None,
        }
    }

    /// The unit to count `total_m` metres in, and its metres and abbreviation.
    pub fn resolve(self, total_m: f64) -> (f64, &'static str) {
        match self {
            ScaleUnits::Auto if total_m >= 1000.0 => (1000.0, "km"),
            // A plan of a find, larger than life (#902), counts in what's drawn on it.
            ScaleUnits::Auto if total_m < 0.01 => (0.001, "mm"),
            ScaleUnits::Auto if total_m < 1.0 => (0.01, "cm"),
            ScaleUnits::Auto | ScaleUnits::Meters => (1.0, "m"),
            ScaleUnits::Kilometers => (1000.0, "km"),
            ScaleUnits::Miles => (1609.344, "mi"),
            ScaleUnits::Feet => (0.3048, "ft"),
            ScaleUnits::NauticalMiles => (1852.0, "NM"),
        }
    }
}

/// How a scale bar names its unit (#scale-labels): the abbreviation, the name in English or in
/// Thai, text typed for it, or nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitLabel {
    /// `km`.
    #[default]
    Abbreviation,
    /// `Kilometers`.
    Name,
    /// `กม.`
    ThaiAbbreviation,
    /// `กิโลเมตร`
    Thai,
    /// The scale bar's `unit_text`.
    Custom,
    /// No unit.
    None,
}

impl UnitLabel {
    pub const ALL: [UnitLabel; 6] =
        [UnitLabel::Abbreviation, UnitLabel::Name, UnitLabel::ThaiAbbreviation, UnitLabel::Thai, UnitLabel::Custom, UnitLabel::None];

    pub fn code(self) -> &'static str {
        match self {
            UnitLabel::Abbreviation => "abbreviation",
            UnitLabel::Name => "name",
            UnitLabel::ThaiAbbreviation => "thaiAbbreviation",
            UnitLabel::Thai => "thai",
            UnitLabel::Custom => "custom",
            UnitLabel::None => "none",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UnitLabel::Abbreviation => "Abbreviation (km)",
            UnitLabel::Name => "Name (Kilometers)",
            UnitLabel::ThaiAbbreviation => "Thai abbreviation (กม.)",
            UnitLabel::Thai => "Thai (กิโลเมตร)",
            UnitLabel::Custom => "Custom text",
            UnitLabel::None => "None",
        }
    }

    pub fn from_name(s: &str) -> Option<UnitLabel> {
        UnitLabel::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }

    pub fn codes() -> String {
        or_list(&UnitLabel::ALL.map(UnitLabel::code))
    }

    /// The unit with abbreviation `abbr` (as [`ScaleUnits::resolve`] gives it) named this way;
    /// `custom` for [`UnitLabel::Custom`].
    pub fn name(self, abbr: &str, custom: &str) -> String {
        let names: [&str; 4] = match abbr {
            "mm" => ["mm", "Millimeters", "มม.", "มิลลิเมตร"],
            "cm" => ["cm", "Centimeters", "ซม.", "เซนติเมตร"],
            "m" => ["m", "Meters", "ม.", "เมตร"],
            "km" => ["km", "Kilometers", "กม.", "กิโลเมตร"],
            "mi" => ["mi", "Miles", "ไมล์", "ไมล์"],
            "ft" => ["ft", "Feet", "ฟุต", "ฟุต"],
            "NM" => ["NM", "Nautical Miles", "ไมล์ทะเล", "ไมล์ทะเล"],
            other => [other, other, other, other],
        };
        match self {
            UnitLabel::Abbreviation => names[0].to_string(),
            UnitLabel::Name => names[1].to_string(),
            UnitLabel::ThaiAbbreviation => names[2].to_string(),
            UnitLabel::Thai => names[3].to_string(),
            UnitLabel::Custom => custom.to_string(),
            UnitLabel::None => String::new(),
        }
    }
}

/// Where a scale bar's unit goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitPlace {
    /// After the last number: `10 km`.
    #[default]
    AfterLabel,
    /// Right of the bar.
    AfterBar,
    /// Centred over the bar and its numbers.
    Above,
    /// Centred under the bar and its numbers.
    Below,
}

impl UnitPlace {
    pub const ALL: [UnitPlace; 4] = [UnitPlace::AfterLabel, UnitPlace::AfterBar, UnitPlace::Above, UnitPlace::Below];

    pub fn code(self) -> &'static str {
        match self {
            UnitPlace::AfterLabel => "afterLabel",
            UnitPlace::AfterBar => "afterBar",
            UnitPlace::Above => "above",
            UnitPlace::Below => "below",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UnitPlace::AfterLabel => "After the last number",
            UnitPlace::AfterBar => "After the bar",
            UnitPlace::Above => "Above the bar",
            UnitPlace::Below => "Below the bar",
        }
    }

    pub fn from_name(s: &str) -> Option<UnitPlace> {
        UnitPlace::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }

    pub fn codes() -> String {
        or_list(&UnitPlace::ALL.map(UnitPlace::code))
    }
}

/// Where a scale bar's numbers go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NumberPlace {
    /// Over the bar.
    #[default]
    Above,
    /// Under the bar.
    Below,
    /// Only the ends' numbers, over the bar.
    Ends,
    /// No numbers.
    None,
}

impl NumberPlace {
    pub const ALL: [NumberPlace; 4] = [NumberPlace::Above, NumberPlace::Below, NumberPlace::Ends, NumberPlace::None];

    pub fn code(self) -> &'static str {
        match self {
            NumberPlace::Above => "above",
            NumberPlace::Below => "below",
            NumberPlace::Ends => "ends",
            NumberPlace::None => "none",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            NumberPlace::Above => "Above the bar",
            NumberPlace::Below => "Below the bar",
            NumberPlace::Ends => "Ends only",
            NumberPlace::None => "None",
        }
    }

    pub fn from_name(s: &str) -> Option<NumberPlace> {
        NumberPlace::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }

    pub fn codes() -> String {
        or_list(&NumberPlace::ALL.map(NumberPlace::code))
    }
}

/// A scale bar's look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScaleBarStyle {
    /// A bar of alternating dark and light divisions.
    #[default]
    Alternating,
    /// A line stepping up and down at each division.
    Stepped,
    /// A single line with a tick up at each division.
    Line,
    /// Two rows of alternating divisions, offset by one.
    DoubleAlternating,
    /// Outlined divisions, light inside.
    Hollow,
    /// A single line with a tick down at each division.
    LineDown,
    /// A single line with ticks across it at each division.
    LineCross,
    /// A thin solid bar, a tick up at each division.
    Ruler,
}

impl ScaleBarStyle {
    pub const ALL: [ScaleBarStyle; 8] = [
        ScaleBarStyle::Alternating,
        ScaleBarStyle::DoubleAlternating,
        ScaleBarStyle::Hollow,
        ScaleBarStyle::Stepped,
        ScaleBarStyle::Line,
        ScaleBarStyle::LineDown,
        ScaleBarStyle::LineCross,
        ScaleBarStyle::Ruler,
    ];

    pub fn code(self) -> &'static str {
        match self {
            ScaleBarStyle::Alternating => "alternating",
            ScaleBarStyle::Stepped => "stepped",
            ScaleBarStyle::Line => "line",
            ScaleBarStyle::DoubleAlternating => "doubleAlternating",
            ScaleBarStyle::Hollow => "hollow",
            ScaleBarStyle::LineDown => "lineDown",
            ScaleBarStyle::LineCross => "lineCross",
            ScaleBarStyle::Ruler => "ruler",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ScaleBarStyle::Alternating => "Alternating bar",
            ScaleBarStyle::Stepped => "Stepped line",
            ScaleBarStyle::Line => "Single line",
            ScaleBarStyle::DoubleAlternating => "Double alternating bar",
            ScaleBarStyle::Hollow => "Hollow bar",
            ScaleBarStyle::LineDown => "Line, ticks down",
            ScaleBarStyle::LineCross => "Line, ticks across",
            ScaleBarStyle::Ruler => "Ruler",
        }
    }

    pub fn from_name(s: &str) -> Option<ScaleBarStyle> {
        ScaleBarStyle::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }

    pub fn codes() -> String {
        or_list(&ScaleBarStyle::ALL.map(ScaleBarStyle::code))
    }
}

/// The type of a north arrow's letter or a scale bar's numbers and unit: its size (points; 0
/// sizes it to the element), colour, weight, slant and family, as a text element's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LabelText {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size: f64,
    /// None: a north arrow's outline colour, a scale bar's dark colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgba>,
    #[serde(default)]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_sans")]
    pub font: FontFamily,
    #[serde(default, deserialize_with = "crate::symbology::de_font", skip_serializing_if = "Option::is_none")]
    pub font_name: Option<String>,
}

impl LabelText {
    /// A north arrow's letter: bold, sized to the arrow.
    pub fn arrow() -> LabelText {
        LabelText { bold: true, ..LabelText::scale_bar() }
    }

    /// A scale bar's numbers: regular, 8 points.
    pub fn scale_bar() -> LabelText {
        LabelText { size: 0.0, color: None, bold: false, italic: false, font: FontFamily::Sans, font_name: None }
    }

    pub(super) fn is_arrow(&self) -> bool {
        *self == LabelText::arrow()
    }

    pub(super) fn is_scale_bar(&self) -> bool {
        *self == LabelText::scale_bar()
    }
}

/// The shape a legend draws a line layer's symbol in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinePatch {
    /// Up and down across the patch, as the legend always drew it.
    #[default]
    Zigzag,
    Straight,
    Curve,
}

impl LinePatch {
    pub const ALL: [LinePatch; 3] = [LinePatch::Zigzag, LinePatch::Straight, LinePatch::Curve];

    pub fn code(self) -> &'static str {
        match self {
            LinePatch::Zigzag => "zigzag",
            LinePatch::Straight => "straight",
            LinePatch::Curve => "curve",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LinePatch::Zigzag => "Zigzag",
            LinePatch::Straight => "Straight",
            LinePatch::Curve => "Curve",
        }
    }

    pub fn from_name(s: &str) -> Option<LinePatch> {
        LinePatch::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }

    pub fn codes() -> String {
        or_list(&LinePatch::ALL.map(LinePatch::code))
    }
}

/// The shape a legend draws a polygon layer's symbol in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AreaPatch {
    #[default]
    Rectangle,
    Rounded,
    Circle,
    /// A rounded, irregular outline, as a lake or a parcel.
    Natural,
}

impl AreaPatch {
    pub const ALL: [AreaPatch; 4] = [AreaPatch::Rectangle, AreaPatch::Rounded, AreaPatch::Circle, AreaPatch::Natural];

    pub fn code(self) -> &'static str {
        match self {
            AreaPatch::Rectangle => "rectangle",
            AreaPatch::Rounded => "rounded",
            AreaPatch::Circle => "circle",
            AreaPatch::Natural => "natural",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AreaPatch::Rectangle => "Rectangle",
            AreaPatch::Rounded => "Rounded rectangle",
            AreaPatch::Circle => "Circle",
            AreaPatch::Natural => "Natural area",
        }
    }

    pub fn from_name(s: &str) -> Option<AreaPatch> {
        AreaPatch::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }

    pub fn codes() -> String {
        or_list(&AreaPatch::ALL.map(AreaPatch::code))
    }
}

/// How a legend looks: the type of its title, its layers' names and its classes' labels; the
/// size and shape of its symbol patches; the room between its rows; and the text it shows for a
/// layer or a class in place of its own (the layer and its renderer are left as they are). The
/// default is the legend as it always looked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LegendLook {
    /// Size 0 is 12 points; no colour is dark grey.
    #[serde(default = "LabelText::arrow", skip_serializing_if = "LabelText::is_arrow")]
    pub title: LabelText,
    /// A layer's name over its classes. Size 0 is 9 points.
    #[serde(default = "LabelText::arrow", skip_serializing_if = "LabelText::is_arrow")]
    pub layer: LabelText,
    /// A class's label, and the name of a layer drawn in one symbol beside it. Size 0 is 8.5
    /// points for a class, 9 for a layer's name.
    #[serde(default = "LabelText::scale_bar", skip_serializing_if = "LabelText::is_scale_bar")]
    pub label: LabelText,
    /// Points; 0 is 16 across and sized to the row down.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub patch_width: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub patch_height: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub line_patch: LinePatch,
    #[serde(default, skip_serializing_if = "is_default")]
    pub area_patch: AreaPatch,
    /// Points added under each row.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spacing: f64,
    /// A layer's name as the legend shows it, by the layer's name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
    /// A class's label as the legend shows it, by its layer's name and its own label.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, BTreeMap<String, String>>,
    /// A layer's name in a type of its own, in place of `layer` (or `label`, for a layer drawn in
    /// one symbol), by the layer's name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub name_types: BTreeMap<String, LabelText>,
    /// A class's label in a type of its own, in place of `label`, by its layer's name and its
    /// own label.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub label_types: BTreeMap<String, BTreeMap<String, LabelText>>,
}

impl Default for LegendLook {
    fn default() -> LegendLook {
        LegendLook {
            title: LabelText::arrow(),
            layer: LabelText::arrow(),
            label: LabelText::scale_bar(),
            patch_width: 0.0,
            patch_height: 0.0,
            line_patch: LinePatch::Zigzag,
            area_patch: AreaPatch::Rectangle,
            spacing: 0.0,
            names: BTreeMap::new(),
            labels: BTreeMap::new(),
            name_types: BTreeMap::new(),
            label_types: BTreeMap::new(),
        }
    }
}

/// The largest legend patch, each way (points).
pub const MAX_PATCH: f64 = 72.0;
/// The most room under a legend row (points).
pub const MAX_LEGEND_SPACING: f64 = 36.0;
/// The most layers' names or classes' labels a legend shows in place of their own.
pub const MAX_LEGEND_TEXTS: usize = 500;

impl LegendLook {
    pub fn is_default(&self) -> bool {
        *self == LegendLook::default()
    }

    /// The name the legend shows for the layer `layer` (any case), when one is set.
    pub fn name_of(&self, layer: &str) -> Option<&str> {
        self.names.iter().find(|(k, _)| k.eq_ignore_ascii_case(layer)).map(|(_, v)| v.as_str())
    }

    /// The label the legend shows for the class labelled `class` of the layer `layer`.
    pub fn label_of(&self, layer: &str, class: &str) -> Option<&str> {
        self.labels.iter().find(|(k, _)| k.eq_ignore_ascii_case(layer)).and_then(|(_, m)| m.get(class)).map(String::as_str)
    }

    /// Sets the name shown for `layer`; `""` shows its own again.
    pub fn set_name(&mut self, layer: &str, text: &str) {
        self.names.retain(|k, _| !k.eq_ignore_ascii_case(layer));
        let text = legend_text(text);
        if !text.is_empty() && self.names.len() < MAX_LEGEND_TEXTS {
            self.names.insert(layer.to_string(), text);
        }
    }

    /// Sets the label shown for `layer`'s class `class`; `""` shows its own again.
    pub fn set_label(&mut self, layer: &str, class: &str, text: &str) {
        let key = self.labels.keys().find(|k| k.eq_ignore_ascii_case(layer)).cloned().unwrap_or_else(|| layer.to_string());
        let text = legend_text(text);
        let count: usize = self.labels.values().map(BTreeMap::len).sum();
        let m = self.labels.entry(key.clone()).or_default();
        m.remove(class);
        if !text.is_empty() && count < MAX_LEGEND_TEXTS {
            m.insert(class.to_string(), text);
        }
        if m.is_empty() {
            self.labels.remove(&key);
        }
    }

    /// The type of its own the legend shows the layer `layer`'s name in, when one is set.
    pub fn name_type(&self, layer: &str) -> Option<&LabelText> {
        self.name_types.iter().find(|(k, _)| k.eq_ignore_ascii_case(layer)).map(|(_, v)| v)
    }

    /// The type of its own the legend shows `layer`'s class `class` in, when one is set.
    pub fn label_type(&self, layer: &str, class: &str) -> Option<&LabelText> {
        self.label_types.iter().find(|(k, _)| k.eq_ignore_ascii_case(layer)).and_then(|(_, m)| m.get(class))
    }

    /// Sets the type `layer`'s name is shown in; `None` shows it in the legend's again.
    pub fn set_name_type(&mut self, layer: &str, t: Option<LabelText>) {
        self.name_types.retain(|k, _| !k.eq_ignore_ascii_case(layer));
        if let Some(mut t) = t
            && self.name_types.len() < MAX_LEGEND_TEXTS
        {
            t.clamp();
            self.name_types.insert(layer.to_string(), t);
        }
    }

    /// Sets the type `layer`'s class `class` is shown in; `None` shows it in the legend's again.
    pub fn set_label_type(&mut self, layer: &str, class: &str, t: Option<LabelText>) {
        let key = self.label_types.keys().find(|k| k.eq_ignore_ascii_case(layer)).cloned().unwrap_or_else(|| layer.to_string());
        let count: usize = self.label_types.values().map(BTreeMap::len).sum();
        let m = self.label_types.entry(key.clone()).or_default();
        m.remove(class);
        if let Some(mut t) = t
            && count < MAX_LEGEND_TEXTS
        {
            t.clamp();
            m.insert(class.to_string(), t);
        }
        if m.is_empty() {
            self.label_types.remove(&key);
        }
    }

    /// Follows the layer `from` renamed to `to`.
    pub fn rename(&mut self, from: &str, to: &str) {
        if let Some(k) = self.names.keys().find(|k| k.eq_ignore_ascii_case(from)).cloned()
            && let Some(v) = self.names.remove(&k)
        {
            self.names.insert(to.to_string(), v);
        }
        if let Some(k) = self.labels.keys().find(|k| k.eq_ignore_ascii_case(from)).cloned()
            && let Some(v) = self.labels.remove(&k)
        {
            self.labels.insert(to.to_string(), v);
        }
        if let Some(k) = self.name_types.keys().find(|k| k.eq_ignore_ascii_case(from)).cloned()
            && let Some(v) = self.name_types.remove(&k)
        {
            self.name_types.insert(to.to_string(), v);
        }
        if let Some(k) = self.label_types.keys().find(|k| k.eq_ignore_ascii_case(from)).cloned()
            && let Some(v) = self.label_types.remove(&k)
        {
            self.label_types.insert(to.to_string(), v);
        }
    }

    /// Forgets the texts set for the layer `layer`, gone from the map.
    pub fn forget(&mut self, layer: &str) {
        self.names.retain(|k, _| !k.eq_ignore_ascii_case(layer));
        self.labels.retain(|k, _| !k.eq_ignore_ascii_case(layer));
        self.name_types.retain(|k, _| !k.eq_ignore_ascii_case(layer));
        self.label_types.retain(|k, _| !k.eq_ignore_ascii_case(layer));
    }

    pub(super) fn clamp(&mut self) {
        self.title.clamp();
        self.layer.clamp();
        self.label.clamp();
        self.patch_width = finite_or(self.patch_width, 0.0).clamp(0.0, MAX_PATCH);
        self.patch_height = finite_or(self.patch_height, 0.0).clamp(0.0, MAX_PATCH);
        self.spacing = finite_or(self.spacing, 0.0).clamp(0.0, MAX_LEGEND_SPACING);
        for v in self.names.values_mut() {
            *v = legend_text(v);
        }
        self.names.retain(|_, v| !v.is_empty());
        for m in self.labels.values_mut() {
            for v in m.values_mut() {
                *v = legend_text(v);
            }
            m.retain(|_, v| !v.is_empty());
        }
        self.labels.retain(|_, m| !m.is_empty());
        // At most as many as `set_name_type` and `set_label_type` keep.
        while self.name_types.len() > MAX_LEGEND_TEXTS {
            self.name_types.pop_last();
        }
        self.name_types.values_mut().for_each(LabelText::clamp);
        let mut left = MAX_LEGEND_TEXTS;
        for m in self.label_types.values_mut() {
            while m.len() > left {
                m.pop_last();
            }
            left -= m.len();
            m.values_mut().for_each(LabelText::clamp);
        }
        self.label_types.retain(|_, m| !m.is_empty());
    }
}

/// A legend text as kept: one line, trimmed, at most [`crate::symbology::MAX_LABEL`] characters.
pub fn legend_text(s: &str) -> String {
    crate::symbology::normalize_label(s)
}

/// The most text a north arrow's letter or a scale bar's unit takes.
pub const MAX_SURROUND_TEXT: usize = 80;

/// The largest type a north arrow or scale bar labels in (points).
pub const MAX_LABEL_SIZE: f64 = 72.0;

/// The thickest scale bar (points).
pub const MAX_BAR_HEIGHT: f64 = 36.0;

pub(super) fn north() -> String {
    "N".into()
}

pub(super) fn is_north(s: &String) -> bool {
    s == "N"
}

pub(super) fn white() -> Rgba {
    Rgba::rgb(0xFF, 0xFF, 0xFF)
}

pub(super) fn is_white(c: &Rgba) -> bool {
    *c == white()
}

pub(super) fn is_ink(c: &Rgba) -> bool {
    *c == ink()
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

pub(super) fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}

/// The most divisions a scale bar has.
pub const MAX_SCALE_DIVISIONS: usize = 10;

pub(super) fn divisions() -> usize {
    4
}

/// The most subdivisions the first division after zero of a scale bar is split into.
pub const MAX_SCALE_SUBDIVISIONS: usize = 10;

/// The most divisions a scale bar draws to the left of its zero.
pub const MAX_SCALE_BEFORE_ZERO: usize = 2;

/// The most decimal places a scale bar's numbers show.
pub const MAX_SCALE_DECIMALS: usize = 3;

/// The most characters a scale bar's unit label has.
pub const MAX_UNIT_LABEL_CHARS: usize = 100;

/// Where a scale bar's numbers sit against the bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScaleLabelPosition {
    /// Over the bar.
    #[default]
    Above,
    /// Under the bar.
    Below,
}

impl ScaleLabelPosition {
    pub const ALL: [ScaleLabelPosition; 2] = [ScaleLabelPosition::Above, ScaleLabelPosition::Below];

    pub fn code(self) -> &'static str {
        match self {
            ScaleLabelPosition::Above => "above",
            ScaleLabelPosition::Below => "below",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ScaleLabelPosition::Above => "Above the bar",
            ScaleLabelPosition::Below => "Below the bar",
        }
    }

    pub fn from_name(s: &str) -> Option<ScaleLabelPosition> {
        ScaleLabelPosition::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }
}

/// Where a scale bar's unit label sits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnitLabelPosition {
    /// After the last number, on the same line.
    #[default]
    AfterLabels,
    /// Beside the end of the bar.
    AfterBar,
    /// Over the bar.
    Above,
    /// Under the bar.
    Below,
}

impl UnitLabelPosition {
    pub const ALL: [UnitLabelPosition; 4] =
        [UnitLabelPosition::AfterLabels, UnitLabelPosition::AfterBar, UnitLabelPosition::Above, UnitLabelPosition::Below];

    pub fn code(self) -> &'static str {
        match self {
            UnitLabelPosition::AfterLabels => "afterLabels",
            UnitLabelPosition::AfterBar => "afterBar",
            UnitLabelPosition::Above => "above",
            UnitLabelPosition::Below => "below",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UnitLabelPosition::AfterLabels => "After the labels",
            UnitLabelPosition::AfterBar => "After the bar",
            UnitLabelPosition::Above => "Above the bar",
            UnitLabelPosition::Below => "Below the bar",
        }
    }

    pub fn from_name(s: &str) -> Option<UnitLabelPosition> {
        UnitLabelPosition::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }
}

/// What a scale bar gives way on when its length does not fit its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScaleBarFit {
    /// Keep the number of divisions and the bar's width; the value of a division changes.
    #[default]
    AdjustDivisionValue,
    /// Keep the value of a division and the bar's width; the number of divisions changes.
    AdjustDivision,
    /// Keep the value and the number of divisions; the bar's width changes.
    AdjustWidth,
}

impl ScaleBarFit {
    pub const ALL: [ScaleBarFit; 3] = [ScaleBarFit::AdjustDivisionValue, ScaleBarFit::AdjustDivision, ScaleBarFit::AdjustWidth];

    pub fn code(self) -> &'static str {
        match self {
            ScaleBarFit::AdjustDivisionValue => "adjustDivisionValue",
            ScaleBarFit::AdjustDivision => "adjustDivision",
            ScaleBarFit::AdjustWidth => "adjustWidth",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ScaleBarFit::AdjustDivisionValue => "Adjust division value",
            ScaleBarFit::AdjustDivision => "Adjust number of divisions",
            ScaleBarFit::AdjustWidth => "Adjust width",
        }
    }

    pub fn from_name(s: &str) -> Option<ScaleBarFit> {
        ScaleBarFit::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }
}

/// What a file's scale bar or colorbar decimals that are no count at all (negative, fractional,
/// not a number) read as: read from a file only, never kept. `Layout::clamp` sends it back to
/// automatic and counts it.
pub(super) const SCALE_DECIMALS_INVALID: u8 = u8::MAX;

/// A scale bar's or colorbar's decimals as a file holds them, of whatever JSON kind: null or the
/// word "auto" (any case, trimmed) as automatic, a whole number from 0 to 253 as it is, a whole
/// number past that as 254 (more than any count, so `Layout::clamp` cuts it to the most), and
/// anything else (negative, fractional, another word, a flag, a list, an object) as
/// [`SCALE_DECIMALS_INVALID`]. So `Layout::clamp` brings every invalid value into range and says
/// so, rather than the whole layout failing to load or a bad value passing as a good one.
pub(super) fn de_scale_decimals<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
    let v: Option<serde_json::Value> = serde::Deserialize::deserialize(d)?;
    Ok(match v {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) if s.trim().eq_ignore_ascii_case("auto") => None,
        Some(serde_json::Value::Number(n)) => {
            if let Some(whole) = n.as_u64() {
                // 254 is the cap.
                Some(whole.min(254) as u8)
            } else {
                match n.as_f64() {
                    // Whole and not negative (a float such as 2.0 or 1e30): 254 is the cap.
                    Some(f) if f.fract() == 0.0 && f >= 0.0 => Some(f.min(254.0) as u8),
                    _ => Some(SCALE_DECIMALS_INVALID),
                }
            }
        }
        Some(_) => Some(SCALE_DECIMALS_INVALID),
    })
}
