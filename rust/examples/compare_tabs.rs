//! Holds [`GlassTabs`] against recordings of the original: `cargo run --example compare_tabs -- recording.json …`

#[path = "common/bench.rs"]
mod bench;
mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;

use bench::{Given, Part, Pictures, Styles, rect};
use common::n;
use liquid_glass::components::tabs::{GlassTabs, TabOption, TabsSize};
use liquid_glass::components::{Component, Event, Tick};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Item, Owner, Paint, Rect, Scene};
use liquid_glass::surface::Surface;
use serde_json::Value;

struct One(GlassTabs);

fn build(g: &Given, pictures: &mut Pictures) -> One {
    let p = g.props;
    let told: Vec<&Value> = p["options"].as_array().into_iter().flatten().collect();
    let options = told
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let (text, icon) = (&g.labels[i]["text"], &g.labels[i]["icon"]);
            TabOption {
                label: text
                    .is_array()
                    .then(|| pictures.cut(rect(text), t["label"].as_str().unwrap_or(""))),
                icon: icon.is_array().then(|| pictures.cut(rect(icon), "icon")),
                disabled: t["disabled"] == true,
            }
        })
        .collect();
    let of = |v: &Value| told.iter().position(|t| t["value"] == *v);
    let mut tabs = GlassTabs::new(g.id, g.id + 1, options, g.chosen.or(of(&p["value"])));
    if let Some(ring) = g.focus {
        tabs.focus(true, ring);
    }
    tabs.at = [g.at.x, g.at.y];
    tabs.page = g.page;
    tabs.dark = Some(g.dark);
    tabs.size = match p["size"].as_str() {
        Some("sm") => TabsSize::Small,
        Some("lg") => TabsSize::Large,
        _ => TabsSize::Medium,
    };
    tabs.vertical = p["orientation"] == "vertical";
    tabs.surface = match p["surface"].as_str() {
        Some("liquid") => Some(Surface::Liquid),
        Some("frosted") => Some(Surface::Frosted),
        Some(_) => Some(Surface::Hybrid),
        None => None,
    };
    // (`bg-blue-600`, and the corners that the page's own sheet gives one of them.)
    if p["highlightClassName"].is_string() {
        tabs.highlight = bench::css(&Value::from("oklch(0.546 0.245 262.881)"));
    }
    if g.rec == "sq" {
        (tabs.highlight_corners, tabs.corners) = (Some(8.0), Some(12.0));
    }
    tabs.asked = of(&p["refuse"]).map(|no| Box::new(move |i| i != no) as _);
    One(tabs)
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
        if self.0.surface() == Surface::Liquid {
            vec![self.0.lens]
        } else {
            vec![self.0.track, self.0.lens]
        }
    }

    fn hold(&self, state: &Value, ms: f64, engine: &Engine, styles: &mut Styles) {
        let mut scene = Scene::default();
        self.0.paint(engine, &mut scene);
        styles.rect(ms, "track", &rect(&state["at"]), &self.0.rect(), 0.04);
        let options: Vec<&Value> = state["options"].as_array().into_iter().flatten().collect();
        let chosen = options.iter().position(|o| o[7] == 1);
        let said = |i: Option<usize>| i.map_or(-1.0, |i| i as f64);
        styles.hold(ms, "chosen", said(chosen), said(self.0.value()), 0.5);
        // (What only the glass still sees is not on the page.)
        if let Some(from) = scene
            .items
            .iter()
            .position(|i| matches!(i, Item::Enter(Owner::Gone)))
        {
            let to = scene.items[from..]
                .iter()
                .position(|i| matches!(i, Item::Leave));
            scene.items.drain(from..=from + to.unwrap_or(0));
        }
        // The highlight is the last fill that is the chosen option's size.
        let theirs = &state["pill"];
        let fills = scene.items.iter().filter_map(|i| match i {
            Item::Fill(r, _, Paint::Flat(c)) => Some((*r, *c)),
            _ => None,
        });
        let skip = usize::from(self.0.surface() == Surface::Liquid);
        let pill: Option<(Rect, [f64; 4])> = fills.skip(skip).last();
        if theirs.is_array() && theirs[6] != "none" {
            let clear = n(&theirs[4]);
            let base = bench::css(&theirs[5]).unwrap_or([0.0; 4]);
            match pill {
                Some((r, [red, green, blue, a])) => {
                    styles.rect(ms, "highlight", &rect(theirs), &r, 0.04);
                    styles.hold(ms, "highlight opacity", clear, a / base[3], 2e-3);
                    // (What cannot be seen has no colour here.)
                    if clear > 1e-3 {
                        let ours = [red, green, blue, a / clear];
                        styles.color(ms, "highlight", &theirs[5], ours, 6e-3);
                    }
                }
                None => styles.hold(ms, "highlight opacity", clear, 0.0, 2e-3),
            }
        }
        let inks: Vec<[f64; 4]> = scene
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Ink(_, _, c) => Some(*c),
                _ => None,
            })
            .collect();
        let each = inks.len() / options.len().max(1);
        for (i, o) in options.iter().enumerate() {
            if let Some(c) = inks.get(each * i) {
                styles.color(ms, "label", &o[4], *c, 6e-3);
            }
            let ring = o[6]
                .as_str()
                .is_some_and(|s| s.contains("rgb(50, 145, 255)"));
            let ours = scene.items.iter().any(
                |it| matches!(it, Item::Shadow { of, .. } if (of.y - n(&o[1])).abs() < 1.0 && (of.x - n(&o[0])).abs() < 1.0),
            );
            let bit = |b| f64::from(u8::from(b));
            styles.hold(ms, "ring", bit(ring), bit(ours), 0.5);
        }
    }
}

fn main() {
    bench::all("tabs", build);
}
