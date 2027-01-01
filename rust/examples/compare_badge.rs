//! Holds [`GlassBadge`] against recordings of the original: `cargo run --example compare_badge -- recording.json …`

#[path = "common/bench.rs"]
mod bench;
mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;

use bench::{Given, Part, Pictures, css, rect};
use common::n;
use liquid_glass::components::badge::GlassBadge;
use liquid_glass::components::{Component, Event, Tick};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Owner, Rect, Rgba, Scene, Words};
use serde_json::Value;

/// Between one word and the next, and from the start of a loop to its word.
const GAP: f64 = 12.0;
const INSET: f64 = 6.0;

/// A badge, and the box it hangs on.
struct One {
    badge: GlassBadge,
    card: (Rect, f64, Rgba),
}

fn css_hex(v: &Value) -> Option<Rgba> {
    let v = v.as_str()?.strip_prefix('#')?;
    if v.len() == 3 {
        return Some([1.0; 4]);
    }
    let v = u32::from_str_radix(v, 16).ok()?;
    let [r, g, b] = bench::hex(v);
    Some([r, g, b, 1.0])
}

fn build(g: &Given, pictures: &mut Pictures) -> One {
    let told = &g.labels[0];
    // Its text as a canvas draws it: 2 px from the left, its middle 12 px down.
    let mut words = |png: &Value| {
        let (size, rgba) = bench::inline(png.as_str().unwrap_or(""));
        let id = pictures.give(size, &rgba);
        let of = Rect::new(-2.0, 0.0, f64::from(size[0]) / pictures.dpr, 24.0);
        Words {
            size: [n(&told["wide"]), 24.0],
            letters: vec![(id, of)],
            says: g.props["children"].as_str().unwrap_or("").to_owned(),
        }
    };
    let mut badge = GlassBadge::new(g.id, words(&told["png"]));
    let steps = told["steps"].as_array();
    badge.steps = steps.into_iter().flatten().map(words).collect();
    let at = rect(&told["at"]);
    (badge.at, badge.size) = ([at.x, at.y], [at.w, at.h]);
    let under = css_hex(&g.css["background"]);
    badge.page = under.map_or(g.page, |[r, g, b, _]| [r, g, b]);
    badge.ink = css(&told["color"]).unwrap_or([1.0; 4]);
    badge.dot = css_hex(&g.props["dotColor"]);
    badge.tint = g.props["tint"].as_f64().unwrap_or(badge.tint);
    badge.speed = g.props["speed"].as_f64().unwrap_or(badge.speed);
    let round = n(&g.css["borderRadius"]);
    if let Some((x, paint)) = g.flows {
        badge.fill = css_hex(paint).unwrap_or(badge.fill);
        let each = badge.text.size[0] + GAP;
        // (The first of those frames is a 60th of a second long, as all of them are; and so is the recording's own.)
        let gone = f64::from(g.before + 1) / 60.0 * badge.speed;
        badge.flow_from((INSET - x - each) / each - gone);
    }
    badge.parent = Some((g.around, round));
    badge.part = Some(g.id);
    One {
        badge,
        card: (g.around, round, under.unwrap_or([0.0; 4])),
    }
}

impl Component for One {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        self.badge.event(event, engine)
    }
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.badge.step(tick, engine)
    }
    fn shape(&mut self, engine: &mut Engine) {
        self.badge.shape(engine);
    }
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        scene.within(Owner::Part(self.badge.id), |s| {
            let (at, round, color) = self.card;
            s.fill(at, round, color);
            self.badge.paint(engine, s);
        });
    }
}

impl Part for One {
    fn views(&self) -> Vec<Id> {
        vec![self.badge.id]
    }
    fn flows(&self) -> Option<f64> {
        let each = self.badge.text.size[0] + GAP;
        Some(INSET - each - self.badge.flow()[0].rem_euclid(1.0) * each)
    }
}

fn main() {
    bench::all("badge", build);
}
