//! The sheets, in the order of the tabs.

mod buttons;
mod tabs;

use crate::{Kit, Sheet};

/// How a sheet is made.
pub type Make = fn(Kit<'_>) -> Box<dyn Sheet>;

pub const ALL: [(&str, Make); 2] = [("Buttons", buttons::new), ("Tabs", tabs::new)];
