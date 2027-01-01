//! Holds [`GlassCounter`] against recordings of the original: `cargo run --example compare_counter -- recording.json …`

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;
#[path = "common/replay.rs"]
mod replay;

use common::n;
use liquid_glass::components::counter::{GlassCounter, Glyphs};
use liquid_glass::components::{Component, Event, Tick};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Owner, Scene};
use replay::{Given, Part, Pictures};
use serde_json::Value;

struct One {
    counter: GlassCounter,
    /// No glass: only to know whose the digits are.
    id: Id,
    at: [f64; 2],
}

fn build(g: &Given, pictures: &mut Pictures) -> (Box<dyn Part>, usize) {
    let t = g.told;
    let mut glyphs = Glyphs {
        em: n(&t["em"]),
        ..Glyphs::default()
    };
    for one in t["glyphs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let (Some(ch), mut words) = (one.chars().next(), pictures.words(g.text(0, one), false))
        else {
            continue;
        };
        if ch.is_ascii_digit() {
            words.letters[0].0 = pictures.id(&format!("d:{ch}"));
            glyphs.column = words.size[0];
            // (The box of a digit in the recording is the whole cell.)
            words.size[1] = glyphs.em * liquid_glass::components::counter::LINE;
            (words.letters[0].1.y, words.letters[0].1.h) = (0.0, words.size[1]);
        }
        glyphs.of.insert(ch, words);
    }
    let text = t["text"].as_str().unwrap_or("");
    let counter = GlassCounter::new(glyphs, n(&t["start"]), text, t["follow"] == true);
    // (It stands on a line of text, which is taller than the number.)
    let at = g.boxes.first().map_or([0.0; 2], |b| [n(&b[0]), n(&b[1])]);
    (
        Box::new(One {
            counter,
            id: g.id,
            at,
        }),
        1,
    )
}

impl Component for One {
    fn event(&mut self, _event: &Event, _engine: &mut Engine) -> bool {
        false
    }
    fn step(&mut self, tick: Tick, _engine: &mut Engine) -> bool {
        self.counter.step(tick)
    }
    fn paint(&self, _engine: &Engine, scene: &mut Scene) {
        let color = [120.0 / 255.0, 130.0 / 255.0, 140.0 / 255.0, 1.0];
        scene.within(Owner::Host(self.id), |s| {
            self.counter.paint(self.at, color, s)
        });
    }
}

impl Part for One {
    fn told(&mut self, entry: &[Value], _engine: &mut Engine) {
        if entry[1] == "told" && entry[3]["n"].is_number() {
            let text = entry[3]["s"].as_str().unwrap_or("");
            self.counter
                .set(n(&entry[3]["n"]), text, n(&entry[0]) / 1000.0);
        }
    }
}

fn main() {
    replay::all(build);
}
