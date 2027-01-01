//! Replays recordings of the website's Slider and checks every parameter, what is painted beneath the
//! glass, and where the parts are: `cargo run --example compare_slider -- slider-dark.json …`.

mod common;
#[path = "common/controls.rs"]
mod controls;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;

use common::n;
use liquid_glass::components::range_slider::{Feel, RangeSlider, Size};
use liquid_glass::icon::Icon;
use serde_json::{Value, json};

/// The demos of the page: what they give their slider.
fn demo(name: &str) -> Value {
    match name {
        n if n.contains("colors") => json!([
            {"label": "Blue", "value": 30}, {"label": "Green", "color": "#34c759", "value": 45},
            {"label": "Orange", "color": "#ff9500", "value": 60}, {"label": "Pink", "color": "#ff2d55", "value": 75},
        ]),
        _ => json!([{"label": "Brightness", "value": 40, "startIcon": "moon", "endIcon": "sun"}]),
    }
}

fn icon(v: &Value) -> Option<Icon> {
    Some(match v.as_str()? {
        "moon" => Icon::Moon,
        "sun" => Icon::Sun,
        "volume" => Icon::Volume,
        "plus" => Icon::Plus,
        "search" => Icon::Search,
        _ => return None,
    })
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
        let mut sliders: Vec<RangeSlider> = told["els"]
            .as_array()
            .expect("els")
            .iter()
            .zip(given.as_array().expect("props"))
            .map(|(el, p)| {
                let at = &el["at"];
                let mut s = RangeSlider::new(
                    [controls::px(&at[0]), controls::px(&at[1])],
                    controls::px(&at[2]),
                    p["value"].as_f64().unwrap_or(50.0),
                );
                let get = |k: &str, or: f64| p[k].as_f64().unwrap_or(or);
                (s.min, s.max, s.step) = (get("min", 0.0), get("max", 100.0), get("step", 1.0));
                let usual = Feel::default();
                s.feel = Feel {
                    rest_frost: get("restFrost", 1.0),
                    lens_scale: get("lensScale", 1.0),
                    refraction: get("refraction", 37.0),
                    dispersion: get("dispersion", 0.12),
                    rim: get("rimIntensity", 0.55),
                    magnification: get("magnification", 0.0),
                    motion_stretch: get("motionStretch", 3.0),
                    motion_smoothing: get("motionSmoothing", 30.0),
                    press_speed: get("pressSpeed", usual.press_speed),
                    press_bounce: get("pressBounce", usual.press_bounce),
                };
                s.size = match p["size"].as_str() {
                    Some("sm") => Size::Sm,
                    Some("lg") => Size::Lg,
                    Some("xl") => Size::Xl,
                    _ => Size::Md,
                };
                s.dark = told["dark"] == true;
                s.surface = controls::surface(el);
                s.color = p["color"].as_str().map(|c| {
                    let [r, g, b, _] = controls::color(c);
                    [r, g, b]
                });
                (s.start_icon, s.end_icon) = (icon(&p["startIcon"]), icon(&p["endIcon"]));
                s.show_value = p["showValue"] != false;
                let text = p["label"].as_str().unwrap_or("");
                s.label = (!text.is_empty())
                    .then(|| label(el, text))
                    .flatten()
                    .map(|l| controls::words(&l[2], text));
                s.start_at(s.value());
                s
            })
            .collect();
        let log = told["log"].as_array().expect("log");
        off += controls::replay(
            &path,
            &told,
            &mut sliders,
            RangeSlider::canvas,
            |sliders, entry| {
                // Only the first is reached with the Tab key here, and it is one that shows its focus.
                if entry[1] == "keydown" && entry[5] == "Tab" {
                    sliders[0].focus(true);
                }
                // The page scrolls under its keys, and what is on it goes along.
                if entry[1] == "scroll" {
                    let t = n(&entry[0]);
                    let next = log.iter().find(|l| l[1] == "state" && n(&l[0]) >= t);
                    for (i, s) in sliders.iter_mut().enumerate() {
                        s.at[1] = next.map_or(s.at[1], |l| controls::px(&l[2][i]["at"][1]));
                    }
                }
            },
            |seen, ms, el, s| {
                let places = s.places();
                seen.rect("track", ms, &el["host"], &places.track, 2e-3);
                seen.told(
                    "value",
                    ms,
                    el["value"].as_str().unwrap_or(""),
                    &format!("{}", s.value()),
                );
                if let (Some(words), Some(line)) = (&s.label, places.line)
                    && let Some(l) = label(el, &words.says)
                {
                    let top = line.y + (line.h - words.size[1]) / 2.0;
                    seen.same("label.x", ms, n(&l[2][0]), line.x, 1e-3);
                    seen.same("label.y", ms, n(&l[2][1]), top, 1e-3);
                }
                let svgs: Vec<&Value> = el["texts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|t| t[0] == "svg")
                    .collect();
                let ours: Vec<_> = [places.start_icon, places.end_icon]
                    .into_iter()
                    .flatten()
                    .collect();
                seen.same("icons", ms, svgs.len() as f64, ours.len() as f64, 0.0);
                for (t, r) in svgs.iter().zip(&ours) {
                    seen.rect("icon", ms, &t[2], r, 2e-3);
                }
            },
        );
    }
    println!("{off} numbers off in all");
}

fn label<'a>(el: &'a Value, text: &str) -> Option<&'a Value> {
    el["texts"].as_array()?.iter().find(|t| t[1] == text)
}
