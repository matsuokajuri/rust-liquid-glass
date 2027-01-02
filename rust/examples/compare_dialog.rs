//! Replays recordings of the original's GlassDialog against [`liquid_glass::components::dialog`]: opened and closed at
//! the same times, with the same pointer and keys, then the shader's parameters of every draw, the boxes, opacities and
//! scales of all that moves, and the pictures, side by side.
//!
//! `cargo run --example compare_dialog -- recording.json …` (`show` prints the first differences)

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/panes.rs"]
mod panes;
#[path = "common/pixels.rs"]
mod pixels;

use common::{Trace, n};
use liquid_glass::components::dialog::{Answer, GlassDialog, Spot, Variant, lined};
use liquid_glass::components::{Component, Event, Key, Tick};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Group, Item, Matrix, Paint, PictureId, Rect, Scene, with_alpha};
use liquid_glass::surface::{Surface, luminance};
use liquid_glass::view::Rgb;
use panes::{Flat, Part, Said, Styles, clearness, news, numbers, page, rect, words};
use serde_json::Value;
use std::cell::RefCell;

/// The pictures of what a dialog says, from its id on.
const ICON: u32 = 0;
const TITLE: u32 = 1;
const TEXT: u32 = 2;
const WORDS: u32 = 3;

struct One {
    it: GlassDialog,
    /// What the recording calls it: `d`, or `e` for one that opens over it.
    name: &'static str,
    told: Value,
    /// Its elements in the recording, while it is there.
    pane: Option<String>,
    parts: Vec<String>,
    dim: Option<String>,
    /// Something was typed over what its field said.
    typed: bool,
    colors: RefCell<Colors>,
}

/// The colours of its answers, frame by frame. The original's pane learns its tone when its glass is ready, which takes
/// it one frame or several (its answers look as on light glass before, and go over): ours has it on its second.
/// What goes over is compared as of then.
#[derive(Default)]
struct Colors {
    /// When the tone came, theirs and ours.
    came: [Option<f64>; 2],
    /// Time, answer, theirs (and whether the browser rounds it), ours.
    all: Vec<(f64, usize, (Rgb, bool), Rgb)>,
}

impl Colors {
    /// The colours of a frame that is a little while past, side by side.
    fn same(&self, ms: f64, what: &str, styles: &mut Styles) {
        let frames: Vec<f64> = self.all.iter().filter(|a| a.1 == 0).map(|a| a.0).collect();
        let Some(then) = frames.len().checked_sub(4).map(|i| frames[i]) else {
            return;
        };
        let shift = match self.came {
            // (Ours is on its way, and theirs has not set out.)
            [theirs, Some(ours)] if then >= ours && theirs.is_none_or(|t| then < t) => return,
            [Some(theirs), Some(ours)] if (0.0..190.0).contains(&(then - theirs)) => ours - theirs,
            _ => 0.0,
        };
        for (_, i, (theirs, rounded), _) in self.all.iter().filter(|a| a.0 == then) {
            let near = |a: &&(f64, usize, _, Rgb)| a.1 == *i && (a.0 - then - shift).abs() < 2.0;
            let Some((.., ours)) = self.all.iter().find(near) else {
                continue;
            };
            for (theirs, ours) in theirs.iter().zip(ours) {
                let near = *rounded && (theirs - ours).abs() * 255.0 < 0.501;
                let ours = if near { theirs } else { ours };
                styles.same(
                    ms,
                    &format!("{what}'s answer {i}"),
                    "answer's colour",
                    *theirs,
                    *ours,
                );
            }
        }
    }
}

struct Stage {
    all: Vec<One>,
    /// A frame they open in (`inline`).
    frame: Option<Rect>,
    pointer: Option<[f64; 2]>,
}

fn main() {
    panes::all(|trace, _| Box::new(stage(trace)));
}

fn stage(trace: &Trace) -> Stage {
    let extra = &trace.told["extra"];
    let window = [n(&extra["view"][0]), n(&extra["view"][1])];
    let mut frame = None;
    let one = |(i, p): (usize, &Value)| {
        let mut it = GlassDialog::new(100 * (1 + i as Id), window, page(trace));
        it.alert = p["alert"] == true;
        it.modal = p["modal"] != false;
        if p["inline"] == true {
            it.window = Rect::new(120.0, 60.0, 576.0, 416.0);
            it.page = ground(luminance(it.page) <= 0.5);
            frame = Some(it.window);
        }
        it.stack = p["stack"].as_bool();
        it.fields = usize::from(p["field"] == true);
        it.tint = p["tint"].as_f64();
        it.blur = p["blur"].as_f64().unwrap_or(it.blur);
        it.dim = p["dim"].as_f64().unwrap_or(it.dim);
        if !p["optics"].is_null() {
            it.optics = Some(|o, dark| {
                lined(o, [1.0, 0.0, 0.0], None, dark);
                o.border_width = 2.0;
            });
        }
        it.around = Surface::Hybrid;
        One {
            it,
            name: ["d", "e"][i.min(1)],
            told: p.clone(),
            pane: None,
            parts: Vec::new(),
            dim: None,
            typed: false,
            colors: RefCell::default(),
        }
    };
    let all = extra["parts"].as_array();
    let all = all.into_iter().flatten().enumerate().map(one).collect();
    Stage {
        all,
        frame,
        pointer: None,
    }
}

impl Component for Stage {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        self.stack(engine);
        let mut any = false;
        for one in &mut self.all {
            if let Event::Key {
                down: true, key, ..
            } = event
            {
                let here = one.it.focused().is_some_and(|f| f.0 == Spot::Body(0));
                one.typed = one.typed && *key != Key::Tab || here && *key == Key::Space;
            }
            any |= one.it.event(event, engine);
        }
        any
    }
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.stack(engine);
        let mut any = false;
        for one in &mut self.all {
            any |= one.it.step(tick, engine);
        }
        any
    }
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let clip = Group {
            clip: self.frame.map(|r| (r, [28.0; 4])),
            ..Group::default()
        };
        scene.group(clip, |s| {
            for one in &self.all {
                one.it.paint_with(engine, s, |s, at, ink| {
                    let field = Rect::new(at.x - 8.0, at.y, at.w + 16.0, at.h);
                    s.fill(field, 24.0, with_alpha([ink[0], ink[1], ink[2]], 0.08));
                    // (The name in it, which the browser picks as the focus comes.)
                    if one.it.focused().is_some_and(|f| f.0 == Spot::Body(0)) && !one.typed {
                        let name = Rect::new(field.x + 20.0, field.y + 14.0, 91.0, 20.0);
                        s.fill(name, 0.0, liquid_glass::scene::hex(0x32_91ff, 0.25));
                    }
                });
            }
        });
    }
}

impl Stage {
    fn stack(&mut self, engine: &mut Engine) {
        let over = self.all.get(1).is_some_and(|e| e.it.is_open());
        let Some(under) = self.all.first_mut() else {
            return;
        };
        if std::mem::replace(&mut under.it.inert, over) && !over {
            // (It looks at once what the pointer rests on. The browser does so some 100 ms later, and the recording
            // says when.)
            under.it.event(&Event::Gone, engine);
            if let Some(at) = self.pointer {
                engine.pointer(at);
            }
        }
    }
}

impl One {
    /// What it says, each part as large as the browser has laid it out.
    fn content(&mut self, new: &[(&str, &Value)]) {
        let size = |name: &str| {
            let of = new.iter().find(|(k, _)| k.split('#').next() == Some(name));
            of.map(|(_, v)| [n(&v["s"][0]), n(&v["s"][1])])
        };
        let id = self.it.id;
        let text = |i: u32, size: [f64; 2]| words(id + i, size);
        self.it.icon = size("icon").map(|_| text(ICON, [24.0; 2]));
        self.it.title = size("title").map(|s| text(TITLE, s));
        self.it.description = size("text").map(|s| text(TEXT, s));
        self.it.body = (self.it.fields > 0).then_some(48.0);
        let wide = size("pane").map_or(448.0, |s| s[0]);
        let answers = self.told["answers"].as_array();
        let boxes: Vec<&Value> = new
            .iter()
            .filter(|(k, _)| k.starts_with("answer#"))
            .map(|(_, v)| *v)
            .collect();
        let answer = |(i, a): (usize, &Value)| {
            // (Two that stand one over the other did not fit beside each other.)
            let alone =
                boxes.len() == 2 && boxes.get(i).is_some_and(|b| n(&b["s"][0]) > wide / 2.0);
            let text = text(
                WORDS + i as u32,
                [if alone { wide / 2.0 } else { 50.0 }, 22.5],
            );
            let variant = match a["variant"].as_str() {
                Some("solid") => Variant::Solid,
                Some("destructive") => Variant::Destructive,
                _ => Variant::Quiet,
            };
            Answer {
                waits: a["wait"] == true,
                ..Answer::new(text, variant)
            }
        };
        let answers = answers.into_iter().flatten().enumerate().map(answer);
        self.it.answers = answers.collect();
    }
}

impl Part for Stage {
    fn on(&mut self) -> &mut dyn Component {
        self
    }

    fn noticed(&mut self, at: [f64; 2], engine: &mut Engine) {
        self.event(&Event::Move(at), engine);
    }

    fn told(&mut self, entry: &[Value], rest: &[Value], engine: &mut Engine) {
        let what = entry[3].as_str().unwrap_or("");
        let name = entry.get(4).and_then(Value::as_str).unwrap_or("d");
        let Some(one) = self.all.iter_mut().find(|o| o.name == name) else {
            return;
        };
        match what {
            "open" => {
                let known: Said = Said::new();
                let _ = &known;
                if one.pane.is_none() {
                    // Its elements are in the page on the next frame: after the last of them, nothing of another's.
                    let frame: Vec<Value> =
                        rest.iter().take_while(|l| l[1] != "end").cloned().collect();
                    let new = news(&frame, &known);
                    let id = |k: &str| k.split_once('#').and_then(|k| k.1.parse::<u32>().ok());
                    let pane = new
                        .iter()
                        .filter(|(k, _)| k.starts_with("pane#"))
                        .max_by_key(|(k, _)| id(k));
                    if let Some((pane, _)) = pane {
                        let since = id(pane).unwrap_or(0);
                        let own: Vec<_> = new
                            .iter()
                            .copied()
                            .filter(|(k, _)| id(k).is_some_and(|i| i >= since))
                            .collect();
                        (one.pane, one.typed) = (Some((*pane).into()), false);
                        one.content(&own);
                        one.parts = own.iter().map(|(k, _)| (*k).into()).collect();
                        let dim = own.iter().find(|(k, _)| k.starts_with("dim#"));
                        one.dim = dim.map(|(k, _)| (*k).into());
                    } else {
                        println!("no pane came up at {}", entry[0]);
                    }
                }
                let ring = rest.iter().take_while(|l| n(&l[0]) < n(&entry[0]) + 60.0);
                let ring = ring.filter(|l| l[1] == "css").any(|l| {
                    let k = l[2].as_str().unwrap_or("");
                    k.starts_with("answer#") && l[3]["outlineStyle"] == "solid"
                });
                one.it.open(ring);
                let until = ["pointermove", "pointerdown", "keydown", "told"];
                let mut rest = rest.iter().skip(1).filter_map(|l| l[1].as_str());
                let mut rest = rest.by_ref().take_while(|k| !until.contains(k));
                // It comes up under a pointer that rests, and the browser has not looked yet.
                let unseen = rest.any(|k| k == "pointerenter");
                for under in &mut self.all {
                    if (under.name == name) == unseen {
                        under.it.event(&Event::Gone, engine);
                    }
                }
                if let Some(at) = self.pointer {
                    engine.pointer(at);
                }
            }
            "close" => one.it.close(),
            "settle" => {
                for one in &mut self.all {
                    one.it.settle(true);
                }
            }
            what => println!("told {what}?"),
        }
    }

    fn under(&self, page: Rgb, _rest: &[Value]) -> Vec<Item> {
        let mut all = panes::backdrop(page);
        if let Some(r) = self.frame {
            let [red, green, blue] = ground(luminance(page) <= 0.5);
            let paint = Paint::Flat([red, green, blue, 1.0]);
            all.push(Item::Fill(r, [28.0; 4], paint));
        }
        all
    }

    fn view(&self, name: &str) -> Option<Id> {
        let of = self.all.iter().find(|o| o.pane.as_deref() == Some(name));
        of.map(|o| o.it.id)
    }

    fn gone(&mut self, name: &str) {
        for one in &mut self.all {
            if one.pane.as_deref() == Some(name) {
                (one.pane, one.dim) = (None, None);
                one.colors.take();
                one.parts.clear();
            }
        }
    }

    fn compare(&self, ms: f64, said: &Said, all: &[Flat], styles: &mut Styles) {
        for one in &self.all {
            let here = one.pane.as_ref().and_then(|k| said.get(k));
            let (there, shown) = (here.is_some(), one.it.is_shown());
            let what = one.name;
            styles.same(ms, what, "there", num(there), num(shown));
            let (Some(pane), true) = (here, shown) else {
                continue;
            };
            let [clear, size, dim] = one.it.now();
            styles.same(ms, what, "fades", n(&pane["o"]), clear);
            styles.same(ms, what, "scale", number(&pane["sc"], 1.0), size);
            let places = one.it.places();
            let whole = Matrix::about(places.pane.middle(), [size; 2], [0.0; 2]);
            styles.rect(ms, what, "pane", rect(pane), under(&whole, places.pane));
            let of = one.dim.as_ref().and_then(|k| said.get(k));
            styles.same(
                ms,
                what,
                "a dim",
                num(of.is_some()),
                num(one.it.modal && one.it.dim > 0.0),
            );
            if let Some(of) = of {
                let theirs = n(&of["o"]) * clearness(&of["bg"]);
                styles.same(ms, what, "dim", theirs, dim * one.it.dim);
            }
            let mine = panes::host(all, one.it.id);
            let get = |name: &str, i: usize| {
                let named = |k: &&String| k.split('#').next() == Some(name);
                said.get(one.parts.iter().filter(named).nth(i)?)
            };
            for (name, picture) in [("title", TITLE), ("text", TEXT)] {
                let ours = ink(mine, one.it.id + picture);
                if let (Some(theirs), Some((r, a))) = (get(name, 0), ours) {
                    styles.rect(ms, what, name, rect(theirs), r);
                    styles.same(ms, what, "words fade", n(&theirs["o"]) * n(&pane["o"]), a);
                }
            }
            if let (Some(theirs), Some(f)) = (get("icon", 0), filled(mine, 48.0, 48.0)) {
                styles.rect(ms, what, "icon", rect(theirs), f.on(&own(f)));
                styles.same(
                    ms,
                    what,
                    "icon's ground",
                    clearness(&theirs["bg"]),
                    clear_of(f),
                );
            }
            let mut colors = one.colors.borrow_mut();
            let frames = colors.all.iter().filter(|a| a.1 == 0).count();
            if colors.came[0].is_none() && !pane["@data-glass-tone"].is_null() {
                colors.came[0] = Some(ms);
            }
            if frames == 1 {
                colors.came[1] = Some(ms);
            }
            for (i, answer) in one.it.answers.iter().enumerate() {
                let Some(theirs) = get("answer", i) else {
                    styles.same(ms, what, "an answer", 1.0, 0.0);
                    continue;
                };
                let at = places.answers[i];
                let Some(f) = mine.iter().find(|f| {
                    matches!(f.item, Item::Fill(r, ..) if (r.x, r.y, r.w) == (at.x, at.y, at.w))
                }) else {
                    continue;
                };
                let what = format!("{what}'s answer {i}");
                styles.rect(ms, &what, "answer", rect(theirs), f.on(&at));
                styles.same(
                    ms,
                    &what,
                    "answer's ground",
                    clearness(&theirs["bg"]),
                    clear_of(f),
                );
                let bg = &theirs["bg"];
                if let (Some(theirs), Item::Fill(_, _, Paint::Flat(c))) =
                    (panes::color(bg), &f.item)
                {
                    let rounded = bg.as_str().is_some_and(|s| s.starts_with("rgb("));
                    let ours = [c[0], c[1], c[2]];
                    colors.all.push((ms, i, (theirs, rounded), ours));
                }
                let theirs_o = n(&theirs["o"]) * n(&pane["o"]);
                styles.same(ms, &what, "answer fades", theirs_o, f.opacity);
                let bright = numbers(&theirs["f"]).first().copied().unwrap_or(1.0);
                styles.same(ms, &what, "answer's brightness", bright, f.bright);
                let ring = one.it.focused() == Some((Spot::Answer(i), true)) && !answer.disabled;
                let theirs = theirs["outlineStyle"] != "none";
                styles.same(ms, &what, "a ring", num(theirs), num(ring));
            }
            colors.same(ms, what, styles);
        }
    }
}

/// What lies under a dialog in a frame.
fn ground(dark: bool) -> Rgb {
    if dark { [23.0 / 255.0; 3] } else { [1.0; 3] }
}

fn num(b: bool) -> f64 {
    f64::from(u8::from(b))
}

fn number(v: &Value, none: f64) -> f64 {
    panes::number(v, none)
}

fn under(m: &Matrix, r: Rect) -> Rect {
    let (a, b) = (m.map([r.x, r.y]), m.map([r.x + r.w, r.y + r.h]));
    Rect::new(a[0], a[1], b[0] - a[0], b[1] - a[1])
}

fn ink(all: &[Flat], picture: PictureId) -> Option<(Rect, f64)> {
    panes::ink(all, picture).map(|(r, clear, _)| (r, clear))
}

fn filled(all: &[Flat], w: f64, h: f64) -> Option<&Flat> {
    let is = |f: &&Flat| matches!(f.item, Item::Fill(r, ..) if (r.w, r.h) == (w, h));
    all.iter().find(is)
}

fn own(f: &Flat) -> Rect {
    match f.item {
        Item::Fill(r, ..) => r,
        _ => Rect::default(),
    }
}

fn clear_of(f: &Flat) -> f64 {
    match f.item {
        Item::Fill(_, _, Paint::Flat(c)) => c[3],
        _ => 0.0,
    }
}
