//! The sheets, in the order of the tabs.

mod buttons;
mod controls;
mod panes;
mod tabs;

use crate::{Kit, Sheet};

/// How a sheet is made.
pub type Make = fn(Kit<'_>) -> Box<dyn Sheet>;

pub const ALL: [(&str, Make); 4] = [
    ("Buttons", buttons::new),
    ("Tabs", tabs::new),
    ("Controls", controls::new),
    ("Panes", panes::new),
];
