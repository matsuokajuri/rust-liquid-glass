//! Plays a recording of the original's components on a stage of its own through the components of this crate, and
//! holds both against each other: the shader's parameters of every draw, and on every frame each letter, icon and box
//! as it is on the page (where, how clear, how blurred, how bright).
//!
//! Besides what [`Trace`] reads, the log has `leaf` (host, name, box, opacity, blur, brightness, …), `gone`,
//! `state` (an attribute of a host has changed) and `focusin`, and `extra` says what is on the stage.
#![allow(dead_code)]

use std::collections::BTreeMap;

use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Group, Item, Matrix, PictureId, Rect, Rgba, Scene, Words};
use liquid_glass::view::Rgb;
use serde_json::Value;

use crate::common::{Check, Trace, n};
use crate::pixels::Shots;

/// A piece of the page: its box, opacity, blur and brightness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    pub at: Rect,
    pub how: [f64; 3],
}

/// The pictures of a stage: each letter and icon has an id, and a name as the recording names it.
#[derive(Default)]
pub struct Pictures {
    names: Vec<String>,
}

impl Pictures {
    pub fn id(&mut self, name: &str) -> PictureId {
        if let Some(i) = self.names.iter().position(|x| x == name) {
            return i as PictureId;
        }
        self.names.push(name.to_owned());
        (self.names.len() - 1) as PictureId
    }

    /// A text as the recording measured it. `split`: each letter an element of its own (no kerning).
    pub fn words(&mut self, measured: &Value, split: bool) -> Words {
        let text = measured["text"].as_str().unwrap_or("");
        let (boxes, wide) = if split {
            ("split", "wide2")
        } else {
            ("run", "wide")
        };
        let letters = measured[boxes].as_array().into_iter().flatten().enumerate();
        Words {
            size: [n(&measured[wide]), n(&measured["tall"])],
            letters: letters
                .map(|(i, r)| (self.id(&format!("t:{text}:{i}")), rect(r)))
                .collect(),
            says: text.to_owned(),
        }
    }

    pub fn icon(&mut self, name: &str, size: f64) -> Words {
        Words::whole(self.id(&format!("i:{name}")), [size; 2], name)
    }
}

pub fn rect(v: &Value) -> Rect {
    Rect::new(n(&v[0]), n(&v[1]), n(&v[2]), n(&v[3]))
}

/// `[r, g, b, a]` in the units of CSS, as the page's own 8-bit canvas reads it.
pub fn color(v: &Value) -> Rgba {
    let a = v[3].as_f64().unwrap_or(1.0);
    [
        n(&v[0]) / 255.0,
        n(&v[1]) / 255.0,
        n(&v[2]) / 255.0,
        (a * 255.0).round() / 255.0,
    ]
}

/// Something on the stage, in the place of one or more of the recording's hosts.
pub trait Part: Component {
    /// What the page did to it: a `state` or `focusin` entry, or one of the scene's own.
    fn told(&mut self, _entry: &[Value], _engine: &mut Engine) {}
}

/// What there is to build a part from.
pub struct Given<'a> {
    pub told: &'a Value,
    /// The texts of the scene, measured in each host's type.
    pub words: &'a Value,
    pub page: Rgb,
    /// The first of its ids: one for each host, in the page's order.
    pub id: Id,
}

impl Given<'_> {
    /// The text `says` as measured in the type of host `i`.
    pub fn text(&self, host: usize, says: &str) -> &Value {
        let all = self.words[host].as_array();
        all.into_iter()
            .flatten()
            .find(|w| w["text"] == says)
            .unwrap_or(&Value::Null)
    }
}

#[derive(Default)]
struct Worst {
    off: f64,
    ms: f64,
    of: String,
    theirs: f64,
    ours: f64,
}

/// The worst difference of everything that is laid out or faded.
#[derive(Default)]
pub struct Leaves {
    worst: BTreeMap<&'static str, Worst>,
    pub seen: usize,
    pub bad: usize,
    missing: BTreeMap<String, usize>,
    pub show: bool,
}

/// What a browser rounds on its own: boxes to 1/64 px (twice: an edge and a width, and again in a box in a box), and a
/// style to so many digits.
pub const CLOSE: [(&str, f64); 4] = [
    ("box", 0.04),
    ("opacity", 2e-3),
    ("blur", 2e-2),
    ("brightness", 2e-3),
];

impl Leaves {
    fn hold(&mut self, ms: f64, name: &str, theirs: &Leaf, ours: &Leaf) {
        self.seen += 1;
        let boxes = |r: &Rect| [r.x, r.y, r.x + r.w, r.y + r.h];
        let pairs = boxes(&theirs.at)
            .into_iter()
            .zip(boxes(&ours.at))
            .map(|p| (0, p));
        let pairs = pairs.chain((0..3).map(|i| (i + 1, (theirs.how[i], ours.how[i]))));
        let mut wrong = false;
        for (kind, (a, b)) in pairs {
            let (what, most) = CLOSE[kind];
            let off = (a - b).abs();
            wrong |= off > most;
            let w = self.worst.entry(what).or_default();
            if off > w.off {
                *w = Worst {
                    off,
                    ms,
                    of: name.to_owned(),
                    theirs: a,
                    ours: b,
                };
            }
        }
        if wrong {
            self.bad += 1;
            if self.show && self.bad < 16 {
                println!("{ms:.0} ms, {name}: theirs {theirs:.3?}, ours {ours:.3?}");
            }
        }
    }

    pub fn report(&self) {
        println!(
            "{} boxes, letters and icons over all frames, {} past the browser's own rounding",
            self.seen, self.bad
        );
        for (what, w) in &self.worst {
            println!(
                "  {what:10} off {:.4} at {:.0} ms, {}: theirs {:.4}, ours {:.4}",
                w.off, w.ms, w.of, w.theirs, w.ours
            );
        }
        for (what, times) in self.missing.iter().take(8) {
            println!("  {what}: {times} times");
        }
    }
}

/// Everything a scene paints that has a name, as it is on the page, by its host and name.
pub fn flat(scene: &Scene, pictures: &Pictures) -> BTreeMap<(Id, String), Leaf> {
    use liquid_glass::scene::Owner;
    let mut out = BTreeMap::new();
    let mut stack = vec![(Matrix::ONE, [1.0, 0.0, 1.0])];
    let mut host = Vec::new();
    let mut put = |host: &[Id], name: &str, at: Rect, (m, how): (Matrix, [f64; 3])| {
        let Some(&id) = host.last() else { return };
        let all = [
            [at.x, at.y],
            [at.x + at.w, at.y],
            [at.x, at.y + at.h],
            [at.x + at.w, at.y + at.h],
        ]
        .map(|p| m.map(p));
        let side =
            |i: usize, f: fn(f64, f64) -> f64| all.iter().map(|p| p[i]).reduce(f).unwrap_or(0.0);
        let (x, y) = (side(0, f64::min), side(1, f64::min));
        let leaf = Leaf {
            at: Rect::new(x, y, side(0, f64::max) - x, side(1, f64::max) - y),
            how,
        };
        let mut key = name.to_owned();
        let mut i = 1;
        while out.contains_key(&(id, key.clone())) {
            key = format!("{name}~{i}");
            i += 1;
        }
        out.insert((id, key), leaf);
    };
    for item in &scene.items {
        let top = *stack.last().expect("a group");
        match item {
            Item::Open(g) => {
                let Group {
                    matrix,
                    opacity,
                    blur,
                    brightness,
                    clip,
                    ..
                } = g.as_ref();
                let now = (
                    top.0.then(matrix),
                    [top.1[0] * opacity, top.1[1] + blur, top.1[2] * brightness],
                );
                if let Some((at, _)) = clip {
                    put(&host, "clip", *at, now);
                }
                stack.push(now);
            }
            Item::Close => {
                stack.pop();
            }
            Item::Enter(Owner::Host(id)) => host.push(*id),
            Item::Enter(_) => host.push(Id::MAX),
            Item::Leave => {
                host.pop();
            }
            Item::Ink(id, at, _) | Item::Picture(id, at) => {
                put(&host, &pictures.names[*id as usize], *at, top);
            }
            Item::Fill(at, ..) => put(&host, "sep", *at, top),
            Item::Stroke { points, width, .. } => {
                // (Known by how many points its line has: the arrow's shaft, the check, the spinner.)
                let (a, b) = (points[0], points[points.len() - 1]);
                let box_ = |left: f64, top: f64, size: f64| Rect::new(left, top, size, size);
                let named = match points.len() {
                    2 if a[1] == b[1] => {
                        let size = (b[0] - a[0]) / 14.0 * 24.0;
                        Some((
                            "i:M4 12h14",
                            box_(a[0] - size / 6.0, a[1] - size / 2.0, size),
                        ))
                    }
                    20.. => {
                        let size = width / 2.5 * 24.0;
                        Some((
                            "i:M21 12a9 9 0 1 1",
                            box_(a[0] - 21.0 / 24.0 * size, a[1] - size / 2.0, size),
                        ))
                    }
                    _ if *width > 0.0 && a[1] != b[1] && points.len() != 3 => None,
                    _ => {
                        let size = width / 2.5 * 24.0;
                        Some((
                            "i:M4.5 12.75l6 6 9",
                            box_(a[0] - 4.5 / 24.0 * size, a[1] - 12.75 / 24.0 * size, size),
                        ))
                    }
                };
                if let Some((name, at)) = named {
                    put(&host, name, at, top);
                }
            }
            _ => {}
        }
    }
    out
}

/// What a whole recording came to.
pub struct Outcome {
    pub draws: Check,
    pub leaves: Leaves,
}

/// Plays it. `build` makes the parts, in the page's order, and says how many of the recording's hosts each stands for.
/// `skip`: names of boxes that are not compared.
pub fn run(
    path: &str,
    show: bool,
    build: impl Fn(&Given, &mut Pictures) -> (Box<dyn Part>, usize),
) -> Outcome {
    let trace = Trace::load(path);
    let extra = &trace.told["extra"];
    let dark = trace.dark();
    let page = if dark {
        [16.0 / 255.0, 16.0 / 255.0, 18.0 / 255.0]
    } else {
        [244.0 / 255.0, 244.0 / 255.0, 245.0 / 255.0]
    };
    let mut engine = Engine::default();
    engine.dpr = n(&extra["dpr"]);
    engine.window = [n(&extra["view"][0]), n(&extra["view"][1])];
    engine.still = extra["still"] == true;
    let mut pictures = Pictures::default();
    let mut parts: Vec<Box<dyn Part>> = Vec::new();
    let mut ids: Id = 1;
    for told in extra["parts"].as_array().into_iter().flatten() {
        let first = (ids - 1) as usize;
        let words = Value::Array(
            extra["words"]
                .as_array()
                .into_iter()
                .flatten()
                .skip(first)
                .cloned()
                .collect(),
        );
        let given = Given {
            told,
            words: &words,
            page,
            id: ids,
        };
        let (part, hosts) = build(&given, &mut pictures);
        parts.push(part);
        ids += hosts as Id;
    }
    // The recording's canvases, in the page's order, are our ids from 1.
    let views: Vec<u32> = trace.told["views"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| n(&v["id"]) as u32)
        .collect();
    let ours = |id: u32| {
        views
            .iter()
            .position(|v| *v == id)
            .map(|i| i as Id + 1)
            .or((id >= 1000).then(|| id - 1000 + 1))
    };
    let log = trace.log();
    let first = log.iter().map(|l| n(&l[0])).next().unwrap_or(0.0) / 1000.0;
    let spot = log.iter().find(|l| l[1] == "pointermove");
    let start = spot.map_or([5.0; 2], |_| [5.0; 2]);
    engine.pointer(start);
    let mut shots = Shots::beside(path, engine.dpr);
    for i in 0..500 {
        let now = first - f64::from(500 - i) * 0.011;
        let moving = frame(&mut engine, &mut parts, now);
        // (As long as a picture of the surroundings takes to come and to fade in.)
        if let Some(shots) = shots.as_mut().filter(|_| i >= 380) {
            shots.frame(painted(&parts, &engine), &engine, now, moving, None);
        }
    }
    let mut out = Outcome {
        draws: Check::default(),
        leaves: Leaves::default(),
    };
    (out.draws.show, out.leaves.show) = (show, show);
    let mut theirs: BTreeMap<(Id, String), Leaf> = BTreeMap::new();
    let mut shown: BTreeMap<(Id, String), Leaf> = BTreeMap::new();
    let mut held: Option<f64> = None;
    for (i, l) in log.iter().enumerate() {
        let (ms, kind) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        if kind != "leaf"
            && kind != "gone"
            && let Some(at) = held.take()
        {
            compare(&mut out.leaves, at, &theirs, &shown);
        }
        let entry = l.as_array().map_or(&[][..], Vec::as_slice);
        match kind {
            "tick" => {
                let moving = frame(&mut engine, &mut parts, ms / 1000.0);
                let scene = painted(&parts, &engine);
                shown = flat(&scene, &pictures);
                if let Some(shots) = &mut shots {
                    let rest = log[i + 1..].iter().take_while(|l| l[1] != "tick");
                    let shot = rest.filter(|l| l[1] == "shot").find_map(|l| l[2].as_str());
                    shots.frame(scene, &engine, ms / 1000.0, moving, shot);
                }
            }
            "pointermove" | "pointerdown" | "pointerup" => {
                let at = [n(&l[2]), n(&l[3])];
                let event = match kind {
                    "pointermove" => Event::Move(at),
                    "pointerdown" => Event::Down(at),
                    _ => Event::Up(at),
                };
                for p in &mut parts {
                    p.event(&event, &mut engine);
                }
            }
            "keydown" | "keyup" => {
                if let Some(key) = key(l[5].as_str().unwrap_or("")) {
                    for p in &mut parts {
                        p.event(
                            &Event::Key {
                                key,
                                down: kind == "keydown",
                                shift: false,
                            },
                            &mut engine,
                        );
                    }
                }
            }
            "draw" => {
                let Some(id) = trace.owner[i].and_then(ours) else {
                    continue;
                };
                if let Some(u) = engine.uniforms(id) {
                    out.draws.draw(ms, id, &l[5], &u);
                }
            }
            "leaf" | "gone" => {
                let Some(id) = ours(n(&l[2]) as u32) else {
                    continue;
                };
                let name = l[3].as_str().unwrap_or("").to_owned();
                held = Some(ms);
                if name == "host" {
                    continue;
                }
                if kind == "gone" {
                    theirs.remove(&(id, name));
                } else {
                    theirs.insert(
                        (id, name),
                        Leaf {
                            at: rect(&l[4]),
                            how: [n(&l[5]), n(&l[6]), n(&l[7])],
                        },
                    );
                }
            }
            "state" | "focusin" | "focusout" | "told" => {
                let id = ours(
                    l[2].as_i64()
                        .and_then(|v| u32::try_from(v).ok())
                        .unwrap_or(u32::MAX),
                )
                .unwrap_or(0);
                let mut entry = entry.to_vec();
                entry[2] = Value::from(id);
                for p in &mut parts {
                    p.told(&entry, &mut engine);
                }
            }
            _ => {}
        }
    }
    if let Some(shots) = &shots {
        shots.report();
    }
    out
}

fn key(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => Key::Enter,
        " " => Key::Space,
        "Tab" => Key::Tab,
        "Escape" => Key::Escape,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        _ => return None,
    })
}

fn painted(parts: &[Box<dyn Part>], engine: &Engine) -> Scene {
    let mut scene = Scene::default();
    for p in parts {
        p.paint(engine, &mut scene);
    }
    scene
}

fn frame(engine: &mut Engine, parts: &mut [Box<dyn Part>], now: f64) -> bool {
    let mut all: Vec<&mut dyn Component> = parts
        .iter_mut()
        .map(|p| p.as_mut() as &mut dyn Component)
        .collect();
    engine.frame_with(now, &mut all)
}

fn compare(
    leaves: &mut Leaves,
    ms: f64,
    theirs: &BTreeMap<(Id, String), Leaf>,
    ours: &BTreeMap<(Id, String), Leaf>,
) {
    for ((id, name), leaf) in theirs {
        match ours.get(&(*id, name.clone())) {
            Some(m) => leaves.hold(ms, &format!("{id} {name}"), leaf, m),
            None if leaf.how[0] > 0.0 && leaf.at.w > 0.0 => {
                *leaves
                    .missing
                    .entry(format!("host {id} has no {name}"))
                    .or_default() += 1;
            }
            None => {}
        }
    }
}

/// Runs every recording named on the command line and says what each came to.
pub fn all(build: impl Fn(&Given, &mut Pictures) -> (Box<dyn Part>, usize)) {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let show = std::env::var("SHOW").is_ok();
    let mut sum = [0; 4];
    for path in &paths {
        println!("== {path}");
        let out = run(path, show, &build);
        out.draws.report();
        out.leaves.report();
        for (s, v) in sum.iter_mut().zip([
            out.draws.draws,
            out.draws.bad,
            out.leaves.seen,
            out.leaves.bad,
        ]) {
            *s += v;
        }
    }
    println!(
        "all: {} draws, {} bad; {} boxes, {} bad",
        sum[0], sum[1], sum[2], sum[3]
    );
}
