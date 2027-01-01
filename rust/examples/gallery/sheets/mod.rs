//! The sheets, in the order of the tabs.

mod buttons;
mod carousel;
mod tabs;

use crate::{Kit, Sheet};

/// How a sheet is made.
pub type Make = fn(Kit<'_>) -> Box<dyn Sheet>;

pub const ALL: [(&str, Make); 3] = [
    ("Buttons", buttons::new),
    ("Tabs", tabs::new),
    ("Carousel", carousel::new),
];
