//! Replays recordings of the original's GlassCard against [`liquid_glass::components::card`]: the same pointer at the
//! same times and the same readings of the page, then the shader's parameters of every draw, the tone and the shadow
//! of every card, and the pictures, side by side.
//!
//! `cargo run --example compare_card -- recording.json …` (`show` prints the first differences)

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/panes.rs"]
mod panes;
#[path = "common/pixels.rs"]
mod pixels;

use common::{Trace, n};
use liquid_glass::adapt::Levels;
use liquid_glass::components::card::GlassCard;
use liquid_glass::components::{Component, Event, Tick};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::layer::{Optics, Painted};
use liquid_glass::scene::{Group, Item, Matrix, Paint, Rect, Scene, hex};
use liquid_glass::surface::Surface;
use liquid_glass::view::Rgb;
use panes::{Flat, Part, Reading, Said, Styles, page, rect};
use serde_json::Value;

/// All cards of a page.
struct Stage {
    cards: Vec<GlassCard>,
    /// The widgets demo.
    wall: bool,
    /// The page without its cards, and how many px of that make one CSS px.
    behind: ([u32; 2], Vec<u8>),
    dpr: f64,
    /// The time, in ms.
    now: f64,
}

impl Component for Stage {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        let mut any = false;
        for card in &mut self.cards {
            any |= card.event(event, engine);
        }
        any
    }
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let mut any = false;
        self.now = tick.now * 1000.0;
        for card in &mut self.cards {
            any |= card.step(tick, engine);
        }
        any
    }
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        for card in &self.cards {
            // (Nothing to see: it carries the colour of the card's text to the comparison.)
            let speck = Rect::new(card.at.x, card.at.y, 0.0, 0.0);
            card.paint_with(engine, scene, |s, ink| s.fill(speck, 0.0, ink));
        }
    }
}

fn main() {
    panes::all(|trace, path| Box::new(stage(trace, path)));
}

/// `#rrggbb` or `#rrggbbaa`.
fn color(v: &Value) -> Option<(Rgb, f64)> {
    let s = v.as_str()?.strip_prefix('#')?;
    let all = u32::from_str_radix(s, 16).ok()?;
    let (rgb, a) = if s.len() == 8 {
        (all >> 8, f64::from(all & 255) / 255.0)
    } else {
        (all, 1.0)
    };
    let [r, g, b, _] = hex(rgb, 1.0);
    Some(([r, g, b], a))
}

fn stage(trace: &Trace, path: &str) -> Stage {
    let page = page(trace);
    let parts = trace.told["extra"]["parts"].as_array();
    let card = |(i, p): (usize, &Value)| {
        let at = Rect::new(
            n(&p["at"][0]),
            n(&p["at"][1]),
            n(&p["size"][0]),
            n(&p["size"][1]),
        );
        let mut card = GlassCard::new(1 + i as Id, at);
        card.page = page;
        card.live = p["live"] == true;
        let own = ["tint", "blur", "optics"].iter().any(|k| !p[k].is_null());
        let look = &mut card.look;
        look.surface = match p["surface"].as_str() {
            Some("clear") => Surface::Clear,
            Some("liquid") => Surface::Liquid,
            Some("hybrid") => Surface::Hybrid,
            Some("frosted") => Surface::Frosted,
            _ if own => Surface::Liquid,
            _ => Surface::Frosted,
        };
        look.amount = match &p["tintAmount"] {
            Value::String(s) if s == "clear" => 0.0,
            Value::String(s) if s == "tinted" => 1.0,
            v => v.as_f64().unwrap_or(0.5),
        };
        look.color = color(&p["tintColor"]);
        look.adaptive = p["adaptive"] != false;
        look.tint = p["tint"].as_f64();
        look.blur = p["blur"].as_f64().unwrap_or(look.blur);
        if p["material"] == "tinted" {
            // (`bg-sky-500`)
            let fill = hex(0x00_a6f4, 1.0);
            look.painted = Some(Painted { fill, border: None });
        }
        if !p["optics"].is_null() {
            card.optics = Some(|o: &mut Optics, dark| {
                let line = if dark { [1.0; 3] } else { [0.0; 3] };
                o.border = Some((line, 0.5));
            });
        }
        let class = p["cls"].as_str().unwrap_or("");
        let corners = match () {
            () if class.contains("rounded-none") => 0.0,
            () if class.contains("rounded-2xl") => 16.0,
            () if class.contains("rounded-full") => 1e9,
            // (The website's stylesheet has no such class, as none of its pages uses it: the card is square there.)
            () if class.contains("rounded-[48px]") => 0.0,
            () => 28.0,
        };
        card.corners = [corners; 4];
        card
    };
    Stage {
        cards: parts.into_iter().flatten().enumerate().map(card).collect(),
        now: 0.0,
        wall: path.contains("wall"),
        behind: gpu::load(&path.replace(".json", "/behind.png")),
        dpr: n(&trace.told["extra"]["dpr"]),
    }
}

impl Stage {
    /// Which card an element of the recording is, or lies in: they are numbered as the page has them.
    fn nth(&self, name: &str, all: &[String]) -> Option<usize> {
        all.iter().position(|k| k == name)
    }
}

/// Left, top, across, colour. (Shares of the wallpaper, by sixty-fourths of a px as the browser lays them out.)
const DISCS: [(f64, f64, f64, u32); 3] = [
    (53.75, -40.0, 160.0, 0xff_d60a),
    (407.6875, 177.828_125, 224.0, 0x30_d158),
    (147.828_125, 340.0, 192.0, 0xff_ffff),
];

/// The widgets demo's wallpaper: hard bands of colour under three discs.
fn wall(page: Rgb) -> Vec<Item> {
    let at = Rect::new(114.0, 46.0, 672.0, 468.0);
    let bands = [
        (0.0, 0.24, 0x0a_84ff),
        (0.24, 0.46, 0x5e_5ce6),
        (0.46, 0.66, 0xbf_5af2),
        (0.66, 0.84, 0xff_375f),
        (0.84, 1.0, 0xff_9f0a),
    ];
    let stops = bands.iter().flat_map(|(a, b, color)| {
        let color = hex(*color, 1.0);
        [(*a, color), (*b, color)]
    });
    let mut s = Scene::default();
    s.items.extend(panes::backdrop(page).into_iter().take(1));
    let cut = Group {
        clip: Some((at, [24.0; 4])),
        ..Group::default()
    };
    s.group(cut, |s| {
        let paint = Paint::Linear(155.0, stops.collect());
        s.items.push(Item::Fill(at, [0.0; 4], paint));
        for (x, y, d, color) in DISCS {
            let disc = Rect::new(at.x + x, at.y + y, d, d);
            s.fill(disc, d / 2.0, hex(color, 1.0));
        }
    });
    s.items
}

/// The numbers of the elements of one name, in the page's order.
fn named(said: &Said, name: &str) -> Vec<String> {
    let mut all: Vec<(u32, String)> = said
        .keys()
        .filter_map(|k| {
            let (of, i) = k.split_once('#')?;
            (of == name).then(|| (i.parse().unwrap_or(0), k.clone()))
        })
        .collect();
    all.sort();
    all.into_iter().map(|(_, k)| k).collect()
}

impl Part for Stage {
    fn on(&mut self) -> &mut dyn Component {
        self
    }

    fn told(&mut self, _entry: &[Value], _rest: &[Value], _engine: &mut Engine) {}

    fn read(&mut self, reading: &Reading, engine: &mut Engine) {
        // (The recording does not say whose it is: of the cards of this size, that with the most of it behind it.)
        let ([w, h], rgba) = &self.behind;
        let far = |c: &&GlassCard| {
            reading.far(|x, y| {
                let px =
                    |v: f64, most: u32| (v * self.dpr).clamp(0.0, f64::from(most - 1)) as usize;
                let i = (px(c.at.y + y, *h) * *w as usize + px(c.at.x + x, *w)) * 4;
                [0, 1, 2].map(|c| f64::from(rgba[i + c]) / 255.0)
            })
        };
        let card = self
            .cards
            .iter()
            .filter(|c| c.look.adaptive)
            .filter(|c| {
                // (From a picture of half the size it is read at a little more than the card's: one px at most.)
                let of = Levels::size([c.at.w, c.at.h]);
                (0..2).all(|i| of[i].abs_diff(reading.size[i]) < 2)
            })
            .min_by(|a, b| far(a).total_cmp(&far(b)));
        match card {
            Some(c) => drop(c.read(reading.levels(), engine)),
            None => println!("a reading of {:?}?", reading.size),
        }
    }

    fn view(&self, name: &str) -> Option<Id> {
        // (The cards are watched first, in the page's order.)
        let i: usize = name.strip_prefix("card#")?.parse().ok()?;
        let rows = usize::from(self.cards.iter().any(|c| c.live)) * 2;
        self.cards.get(i - rows).map(|c| c.id)
    }

    fn under(&self, page: Rgb, rest: &[Value]) -> Vec<Item> {
        if self.wall {
            return wall(page);
        }
        let frame = rest.iter().take_while(|l| l[1] != "end");
        let rows: Vec<Rect> = frame
            .filter(|l| l[1] == "css" && l[2].as_str().is_some_and(|k| k.starts_with("row#")))
            .map(|l| {
                // (It moved as evenly before the recording.)
                let same = |x: &&Value| x[1] == "css" && x[2] == l[2] && n(&x[0]) > n(&l[0]);
                let (here, time) = (rect(&l[3]), n(&l[0]));
                let pace = rest
                    .iter()
                    .find(same)
                    .map_or(0.0, |x| (rect(&x[3]).x - here.x) / (n(&x[0]) - time));
                Rect::new(here.x + (self.now - time) * pace, here.y, here.w, here.h)
            })
            .collect();
        let mut all = panes::backdrop(page);
        if !self.cards.iter().any(|c| c.live) {
            return all;
        }
        all.truncate(1);
        const CHIPS: [u32; 6] = [
            0x0a_84ff, 0xff_6b3d, 0x30_d158, 0xff_375f, 0xff_d60a, 0xbf_5af2,
        ];
        for row in rows {
            // (A `translate` that the browser animates: the row is a layer of its own, and lies between the px.)
            all.push(Item::Open(Box::new(Group {
                matrix: Matrix::shift(row.x, 0.0),
                stands: Some([0.0, row.y]),
                layer: Some([0.0, row.y]),
                ..Group::default()
            })));
            for i in 0..24 {
                let at = Rect::new(108.0 * f64::from(i), row.y, 96.0, 48.0);
                let paint = Paint::Flat(hex(CHIPS[i as usize % 6], 1.0));
                all.push(Item::Fill(at, [24.0; 4], paint));
            }
            all.push(Item::Close);
        }
        all
    }

    fn compare(&self, ms: f64, said: &Said, all: &[Flat], styles: &mut Styles) {
        let cards = named(said, "card");
        for (name, of) in said.iter().filter(|(k, _)| k.starts_with("card#")) {
            let Some(card) = self.nth(name, &cards).and_then(|i| self.cards.get(i)) else {
                continue;
            };
            let what = format!("card {}", card.id);
            styles.rect(ms, &what, "card", rect(of), card.at);
            let mine = panes::host(all, card.id);
            let shadows = mine
                .iter()
                .filter(|f| matches!(f.item, Item::Shadow { .. }))
                .count();
            // (Their shadow lies in the card: its box is the card's less the border.)
            let theirs = said.iter().filter(|(k, v)| {
                k.starts_with("under#") && v["display"] != "none" && {
                    let r = rect(v);
                    (r.x - card.at.x).abs() < 2.0 && (r.y - card.at.y).abs() < 2.0
                }
            });
            let theirs = theirs.count() * 2;
            styles.same(ms, &what, "shadows", theirs as f64, shadows as f64);
            let ink = mine.iter().find_map(|f| match f.item {
                Item::Fill(r, _, Paint::Flat(c)) if r.w == 0.0 => Some(c[0]),
                _ => None,
            });
            if card.look.painted.is_none() {
                let light = f64::from(u8::from(of["@data-glass-tone"] == "dark"));
                let ours = f64::from(u8::from(ink.is_some_and(|c| c > 0.5)));
                styles.same(ms, &what, "light text", light, ours);
            }
        }
    }
}
