//! Holds [`GlassActionButton`] against recordings of the original:
//! `cargo run --example compare_action_button -- recording.json …`

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/looks.rs"]
mod looks;
#[path = "common/pixels.rs"]
mod pixels;
#[path = "common/replay.rs"]
mod replay;

use common::n;
use liquid_glass::components::action_button::{ActionSize, ActionState, GlassActionButton};
use liquid_glass::components::{Component, Event, Tick};
use liquid_glass::engine::Engine;
use liquid_glass::scene::Scene;
use liquid_glass::swap::Shown;
use replay::{Given, Part, Pictures};
use serde_json::Value;

struct One(GlassActionButton);

fn build(g: &Given, pictures: &mut Pictures) -> (Box<dyn Part>, usize) {
    let t = g.told;
    let size = match t["size"].as_str() {
        Some("sm") => ActionSize::Small,
        Some("lg") => ActionSize::Large,
        _ => ActionSize::Medium,
    };
    // (Its letters are elements of their own from the start.)
    let mut text = |says: &Value| {
        let says = says.as_str()?;
        Some(Shown::Text(pictures.words(g.text(0, says), true)))
    };
    let label = text(&t["idle"]).expect("a label");
    let mut button = GlassActionButton::new(g.id, size, label);
    button.pending_label = text(&t["doing"]);
    button.success_label = text(&t["done"]);
    button.error_label = text(&t["error"]);
    button.icon = t["icon"].as_str().map(|i| pictures.icon(i, size.icon()));
    button.at = [n(&t["at"][0]), n(&t["at"][1])];
    button.page = g.page;
    button.glass = looks::glass(t);
    button.disabled = t["disabled"] == true;
    button.reset_after = n(&t["reset"]) / 1000.0;
    (Box::new(One(button)), 1)
}

impl Component for One {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        self.0.event(event, engine)
    }
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.0.step(tick, engine)
    }
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        self.0.paint(engine, scene);
    }
}

impl Part for One {
    fn told(&mut self, entry: &[Value], engine: &mut Engine) {
        let mine = entry[2] == self.0.id;
        match entry[1].as_str() {
            Some("focusin") if mine => self.0.focus(true, entry[4] == true, engine),
            Some("focusout") if mine => self.0.focus(false, false, engine),
            // The action ends when the recording's does; what follows from that is ours.
            Some("state") if mine && entry[3] == "data-state" => {
                let well = entry[4] == "success";
                if self.0.state() == ActionState::Pending && entry[4] != "pending" {
                    self.0.finish(well, engine);
                }
            }
            // A new `resetKey`.
            Some("told") if entry[3]["k"].is_number() => self.0.reset(),
            _ => {}
        }
    }
}

fn main() {
    replay::all(build);
}
