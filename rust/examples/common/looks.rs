//! The glass of a button, as a scene of the stage says it.

use liquid_glass::components::button::{Colors, Glass};
use liquid_glass::surface::Surface;
use serde_json::Value;

use crate::common::n;
use crate::replay;

pub fn glass(t: &Value) -> Glass {
    Glass {
        surface: match t["surface"].as_str() {
            Some("liquid") => Some(Surface::Liquid),
            Some("frosted") => Some(Surface::Frosted),
            Some("hybrid") => Some(Surface::Hybrid),
            _ => None,
        },
        over_text: t["over_text"] == true,
        tint: t["tint"].as_f64(),
        tint_color: t["tint_color"].is_array().then(|| {
            let [r, g, b, _] = replay::color(&t["tint_color"]);
            [r, g, b]
        }),
        colors: t["colors"].is_object().then(|| {
            let c = &t["colors"];
            let mut colors = Colors::new(replay::color(&c["fill"]), replay::color(&c["ink"]));
            colors.border = c["border"]
                .is_array()
                .then(|| (n(&c["border"][0]), replay::color(&c["border"][1])));
            colors.hover = c["hover"].is_array().then(|| replay::color(&c["hover"]));
            colors
        }),
    }
}
