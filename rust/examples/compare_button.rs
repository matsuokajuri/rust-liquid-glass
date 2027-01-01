//! Holds [`GlassButton`] against recordings of the original: `cargo run --example compare_button -- recording.json …`

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;
#[path = "common/replay.rs"]
mod replay;

use common::n;
use liquid_glass::components::button::{ButtonSize, Colors, Glass, GlassButton, PILL};
use liquid_glass::components::{Component, Event, Tick};
use liquid_glass::engine::Engine;
use liquid_glass::scene::Scene;
use liquid_glass::spring::Tempo;
use liquid_glass::surface::Surface;
use liquid_glass::swap::Shown;
use replay::{Given, Part, Pictures};
use serde_json::Value;

struct One {
    button: GlassButton,
    /// The labels it may take, each as a run and as letters, and the icons.
    texts: Vec<Shown>,
    icons: Vec<Shown>,
    follow: bool,
}

fn build(g: &Given, pictures: &mut Pictures) -> (Box<dyn Part>, usize) {
    let t = g.told;
    let size = match t["size"].as_str() {
        Some("sm") => ButtonSize::Small,
        Some("md") => ButtonSize::Medium,
        Some("xl") => ButtonSize::ExtraLarge,
        _ => ButtonSize::Large,
    };
    let icon_size = size.measures()[3];
    let label = match t["text"].as_str() {
        Some(says) => Shown::Text(pictures.words(g.text(0, says), false)),
        None => Shown::Piece(pictures.icon(t["icon"].as_str().unwrap_or(""), icon_size)),
    };
    let mut button = GlassButton::new(g.id, size, label);
    if let (Some(name), true) = (t["icon"].as_str(), t["text"].is_string()) {
        button = button.with_icon(
            Shown::Piece(pictures.icon(name, icon_size)),
            t["first"] == true,
        );
    }
    button.at = [n(&t["at"][0]), n(&t["at"][1])];
    button.page = g.page;
    button.glass = glass(t);
    button.corners = t["corners"].as_f64().unwrap_or(PILL);
    button.width = t["width"].as_f64();
    button.padding = t["pad"].as_f64();
    button.pull = t["pull"] != false;
    button.disabled = t["disabled"] == true;
    button.link = t["link"] == true;
    button.tempo = match t["tempo"].as_str() {
        Some("quick") => Some(Tempo::Quick),
        Some(_) => Some(Tempo::Default),
        None => None,
    };
    let texts = t["texts"].as_array().into_iter().flatten();
    let texts = texts
        .filter_map(Value::as_str)
        .map(|s| Shown::Text(pictures.words(g.text(0, s), true)))
        .collect();
    let icons = ["plus", "dot"]
        .map(|i| Shown::Piece(pictures.icon(i, icon_size)))
        .into();
    (
        Box::new(One {
            button,
            texts,
            icons,
            follow: t["follow"] == true,
        }),
        1,
    )
}

pub fn glass(t: &Value) -> Glass {
    Glass {
        surface: match t["surface"].as_str() {
            Some("liquid") => Some(Surface::Liquid),
            Some("frosted") => Some(Surface::Frosted),
            Some("hybrid") => Some(Surface::Hybrid),
            _ => None,
        },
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
            colors
        }),
    }
}

impl Component for One {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        self.button.event(event, engine)
    }
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.button.step(tick, engine)
    }
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        self.button.paint(engine, scene);
    }
}

impl Part for One {
    fn told(&mut self, entry: &[Value], engine: &mut Engine) {
        match entry[1].as_str() {
            Some("focusin") if entry[2] == self.button.id => {
                self.button.focus(true, entry[4] == true, engine)
            }
            Some("focusout") if entry[2] == self.button.id => {
                self.button.focus(false, false, engine)
            }
            // (The scene says which text and icon it shows from here on.)
            Some("told") if self.follow => {
                let says = entry[3]["t"].as_str().unwrap_or("Save");
                let icon = entry[3]["i"].as_str().unwrap_or("plus");
                let find = |all: &[Shown], s: &str| {
                    all.iter()
                        .find(|x| x.words().is_some_and(|w| w.says == s))
                        .cloned()
                };
                self.button
                    .set_label(find(&self.texts, says).expect("a text of the scene"));
                self.button
                    .set_icon(find(&self.icons, icon).expect("an icon of the scene"));
            }
            _ => {}
        }
    }
}

fn main() {
    replay::all(build);
}
