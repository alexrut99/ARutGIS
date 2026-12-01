//! The north arrow's look.

use super::*;

/// A north arrow's look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArrowStyle {
    /// A split arrowhead, one half filled.
    #[default]
    Classic,
    /// A four-point compass rose.
    Compass,
    /// A plain filled triangle.
    Triangle,
    /// An eight-point star.
    Star,
    /// A compass needle: a filled north half, a light south half.
    Needle,
    /// A split arrowhead in a ring.
    Circle,
    /// A shaft with an open arrowhead, drawn in lines.
    Simple,
    /// A filled arrowhead with a notch at its base.
    Chevron,
    /// A broad arrow on a shaft, as a block.
    Block,
    /// An eight-point star in a ring.
    Rose,
}

impl ArrowStyle {
    pub const ALL: [ArrowStyle; 10] = [
        ArrowStyle::Classic,
        ArrowStyle::Compass,
        ArrowStyle::Triangle,
        ArrowStyle::Star,
        ArrowStyle::Needle,
        ArrowStyle::Circle,
        ArrowStyle::Simple,
        ArrowStyle::Chevron,
        ArrowStyle::Block,
        ArrowStyle::Rose,
    ];

    pub fn code(self) -> &'static str {
        match self {
            ArrowStyle::Classic => "classic",
            ArrowStyle::Compass => "compass",
            ArrowStyle::Triangle => "triangle",
            ArrowStyle::Star => "star",
            ArrowStyle::Needle => "needle",
            ArrowStyle::Circle => "circle",
            ArrowStyle::Simple => "simple",
            ArrowStyle::Chevron => "chevron",
            ArrowStyle::Block => "block",
            ArrowStyle::Rose => "rose",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ArrowStyle::Classic => "Classic arrow",
            ArrowStyle::Compass => "Compass rose",
            ArrowStyle::Triangle => "Triangle",
            ArrowStyle::Star => "Star",
            ArrowStyle::Needle => "Compass needle",
            ArrowStyle::Circle => "Arrow in a ring",
            ArrowStyle::Simple => "Line arrow",
            ArrowStyle::Chevron => "Chevron",
            ArrowStyle::Block => "Block arrow",
            ArrowStyle::Rose => "Star in a ring",
        }
    }

    pub fn from_name(s: &str) -> Option<ArrowStyle> {
        ArrowStyle::ALL.into_iter().find(|v| v.code().eq_ignore_ascii_case(s.trim()))
    }

    /// The codes, for a message: `classic, compass, … or rose`.
    pub fn codes() -> String {
        or_list(&ArrowStyle::ALL.map(ArrowStyle::code))
    }
}

/// `a, b or c`.
pub(super) fn or_list(codes: &[&str]) -> String {
    match codes.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        Some((last, _)) => last.to_string(),
        None => String::new(),
    }
}
