//! The sheets, in the order of the tabs.

mod buttons;
mod controls;
mod panes;
mod reel;
mod tabs;

use crate::{Kit, Sheet};

/// How a sheet is made.
pub type Make = fn(Kit<'_>) -> Box<dyn Sheet>;

pub const ALL: [(&str, Make); 5] = [
    ("Buttons", buttons::new),
    ("Tabs", tabs::new),
    ("Accordion", reel::new),
    ("Controls", controls::new),
    ("Panes", panes::new),
];
