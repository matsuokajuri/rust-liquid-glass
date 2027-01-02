//! The sheets, in the order of the tabs.

mod buttons;
mod carousel;
mod controls;
mod menus;
mod panes;
mod reel;
mod sweep;
mod tabs;

use crate::{Kit, Sheet};

/// How a sheet is made.
pub type Make = fn(Kit<'_>) -> Box<dyn Sheet>;

pub const ALL: [(&str, Make); 8] = [
    ("Buttons", buttons::new),
    ("Tabs", tabs::new),
    ("Accordion", reel::new),
    ("Controls", controls::new),
    ("Menus", menus::new),
    ("Carousel", carousel::new),
    ("Panes", panes::new),
    ("Sweep", sweep::new),
];
