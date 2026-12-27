//! Colours, palettes and rectangles: the vocabulary shared by the drawing code and the shell.
pub mod color;
pub mod geom;

pub use geom::{rect, Rect};

/// A text that begins with this invisible mark is written from right to left, in the Arabic typeface we bring along,
/// whatever the language of Windows is.
pub const RTL: char = '\u{200F}';
