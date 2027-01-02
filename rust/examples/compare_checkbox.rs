//! Replays recordings of the website's Checkbox: `cargo run --example compare_checkbox -- checkbox-dark.json …`.

mod common;
#[path = "common/controls.rs"]
mod controls;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;

use common::n;
use liquid_glass::components::checkbox::{Checkbox, Shaped, Size};
use serde_json::{Value, json};

fn demo(name: &str) -> Value {
    if name.contains("colors") {
        json!([
            {"label": "Blue"}, {"label": "Green", "color": "#34c759"},
            {"label": "Orange", "color": "#ff9500"}, {"label": "Pink", "color": "#ff2d55"},
        ])
    } else {
        json!([{"label": "Remember this device"}, {"label": "Circle", "shape": "circle", "checked": false}])
    }
}

fn main() {
    let mut off = 0;
    for path in std::env::args().skip(1) {
        println!("{path}");
        let told = common::Trace::load(&path).told;
        let given = match &told["extra"]["v"] {
            Value::Null => demo(&path),
            v => v.clone(),
        };
        let mut all: Vec<Checkbox> = told["els"]
            .as_array()
            .expect("els")
            .iter()
            .zip(given.as_array().expect("props"))
            .map(|(el, p)| {
                let at = &el["at"];
                let mut c = Checkbox::new(
                    [controls::px(&at[0]), controls::px(&at[1])],
                    p["checked"] != false,
                );
                c.size = match p["size"].as_str() {
                    Some("sm") => Size::Sm,
                    Some("lg") => Size::Lg,
                    _ => Size::Md,
                };
                if p["shape"] == "circle" {
                    c.shape = Shaped::Circle;
                }
                c.dark = told["dark"] == true;
                c.surface = controls::surface(el);
                c.disabled = p["disabled"] == true;
                c.swell = p["swell"].as_f64().unwrap_or(c.swell);
                c.color = p["color"]
                    .as_str()
                    .map(controls::color)
                    .map(|[r, g, b, _]| [r, g, b]);
                c.label = text(el, &p["label"]).map(|t| controls::words(&t[2], ""));
                c.description = text(el, &p["description"]).map(|t| controls::words(&t[2], ""));
                c
            })
            .collect();
        off += controls::replay(
            &path,
            &told,
            &mut all,
            Checkbox::canvas,
            |_, _| {},
            |seen, ms, el, c| {
                let places = c.places();
                seen.rect("square", ms, &el["host"], &places.square, 2e-3);
                seen.told(
                    "on",
                    ms,
                    el["checked"].as_str().unwrap_or(""),
                    &c.is_on().to_string(),
                );
                // (A column makes all of them as wide as the widest.)
                let mut whole = places.whole;
                whole.w = whole.w.max(n(&el["at"][2]));
                seen.rect("whole", ms, &el["at"], &whole, 2e-3);
                let shown = if c.disabled { 0.4 } else { 1.0 };
                seen.same(
                    "opacity",
                    ms,
                    el["style"]["opacity"]
                        .as_str()
                        .and_then(|o| o.parse().ok())
                        .unwrap_or(1.0),
                    shown,
                    1e-6,
                );
                if let Some(at) = places.text {
                    let all = el["texts"]
                        .as_array()
                        .and_then(|t| t.iter().find(|t| t[0] == "LABEL"));
                    if let Some(t) = all {
                        seen.rect("text", ms, &t[2], &at, 2e-3);
                    }
                }
            },
        );
    }
    println!("{off} numbers off in all");
}

fn text<'a>(el: &'a Value, says: &Value) -> Option<&'a Value> {
    let says = says.as_str().filter(|s| !s.is_empty())?;
    el["texts"]
        .as_array()?
        .iter()
        .find(|t| t[0] == "SPAN" && t[1] == says)
}
