//! Holds [`GlassTabBar`] against recordings of the original: `cargo run --example compare_tab_bar -- recording.json …`

#[path = "common/bench.rs"]
mod bench;
mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;

use bench::{Given, Part, Pictures, Styles, rect};
use common::n;
use liquid_glass::components::tab_bar::{GlassTabBar, TabBarItem};
use liquid_glass::components::{Component, Event, Tick};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Item, Rect, Scene};
use liquid_glass::surface::Surface;
use serde_json::Value;

struct One(GlassTabBar);

fn build(g: &Given, pictures: &mut Pictures) -> One {
    let p = g.props;
    let told: Vec<&Value> = p["items"].as_array().into_iter().flatten().collect();
    let items = told
        .iter()
        .enumerate()
        .map(|(i, t)| TabBarItem {
            icon: Some(pictures.cut(rect(&g.labels[i]["icon"]), "icon")),
            label: pictures.cut(
                rect(&g.labels[i]["text"]),
                t["label"].as_str().unwrap_or(""),
            ),
            disabled: t["disabled"] == true,
        })
        .collect();
    let of = |v: &Value| told.iter().position(|t| t["value"] == *v);
    let mut bar = GlassTabBar::new(g.id, g.id + 1, items, g.chosen.or(of(&p["value"])));
    if let Some(ring) = g.focus {
        bar.focus(ring);
    }
    bar.at = [g.at.x, g.at.y];
    bar.width = Some(g.at.w);
    bar.page = g.page;
    bar.dark = Some(g.dark);
    bar.surface = surface(&p["surface"]);
    bar.clear_lens = p["lens"].as_str().map(|l| l == "liquid");
    bar.asked = of(&p["refuse"]).map(|no| Box::new(move |i| i != no) as _);
    One(bar)
}

fn surface(v: &Value) -> Option<Surface> {
    match v.as_str()? {
        "liquid" => Some(Surface::Liquid),
        "frosted" => Some(Surface::Frosted),
        _ => Some(Surface::Hybrid),
    }
}

impl Component for One {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        self.0.event(event, engine)
    }
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.0.step(tick, engine)
    }
    fn waits(&self) -> bool {
        self.0.waits()
    }
    fn shape(&mut self, engine: &mut Engine) {
        self.0.shape(engine);
    }
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        self.0.paint(engine, scene);
    }
}

impl Part for One {
    fn views(&self) -> Vec<Id> {
        vec![self.0.bar, self.0.lens]
    }

    fn hold(&self, state: &Value, ms: f64, engine: &Engine, styles: &mut Styles) {
        let mut scene = Scene::default();
        self.0.paint(engine, &mut scene);
        let Some(view) = engine.views.get(&self.0.bar) else {
            return;
        };
        let m = view.carry();
        let on = |r: &Rect| {
            let ([x, y], [right, low]) = (m.map([r.x, r.y]), m.map([r.x + r.w, r.y + r.h]));
            Rect::new(x, y, right - x, low - y)
        };
        styles.rect(ms, "bar", &rect(&state["at"]), &on(&self.0.rect()), 0.04);
        // The pill is the first fill of the bar.
        let pill = scene.items.iter().find_map(|i| match i {
            Item::Fill(r, _, liquid_glass::scene::Paint::Flat(c)) => Some((on(r), c[3])),
            _ => None,
        });
        let theirs = &state["pill"];
        let base = bench::css(&theirs[5]).map_or(1.0, |c| c[3]);
        match pill {
            Some((r, a)) => {
                styles.rect(ms, "pill", &rect(theirs), &r, 0.04);
                styles.hold(ms, "pill opacity", n(&theirs[4]), a / base, 2e-3);
            }
            None => styles.hold(ms, "pill opacity", n(&theirs[4]), 0.0, 2e-3),
        }
        let lens = scene.items.iter().rev().find_map(|i| match i {
            Item::Open(g) if g.opacity < 1.0 => Some(g.opacity),
            _ => None,
        });
        let frame = self.0.frame();
        let shown = lens.unwrap_or(f64::from(u8::from(frame.is_some())));
        let canvas = state["canvas"].as_array().and_then(|c| c.last());
        let theirs = canvas.and_then(|c| c[5].as_str()?.parse().ok());
        styles.hold(ms, "lens opacity", theirs.unwrap_or(0.0), shown, 2e-3);
        let chosen = state["options"].as_array().into_iter().flatten();
        let chosen = chosen.enumerate().find(|(_, o)| o[7] == 1).map(|o| o.0);
        let none = f64::NAN;
        styles.hold(
            ms,
            "chosen",
            chosen.map_or(none, |i| i as f64),
            self.0.value().map_or(none, |i| i as f64),
            0.5,
        );
        for (i, o) in state["options"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let color = scene.items.iter().filter_map(|it| match it {
                Item::Ink(_, _, c) => Some(*c),
                _ => None,
            });
            if let Some([r, g, b, a]) = color.clone().nth(2 * i) {
                let clear = o[5].as_str().and_then(|s| s.parse().ok()).unwrap_or(1.0);
                styles.color(ms, "label", &o[4], [r, g, b, 1.0], 6e-3);
                styles.hold(ms, "label opacity", clear, a, 1e-3);
            }
        }
    }
}

fn main() {
    bench::all("bar", build);
}
