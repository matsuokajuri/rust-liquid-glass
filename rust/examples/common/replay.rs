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

/// A piece of the page: its box, and its opacity, blur, brightness and how much of its line is not drawn yet
/// (`stroke-dashoffset`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    pub at: Rect,
    pub how: [f64; 4],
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
        // (`text|500`: measured in another weight than its host's.)
        let text = measured["text"].as_str().unwrap_or("");
        let text = text.split_once('|').map_or(text, |t| t.0);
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
    /// Takes out of a scene what the recording's pictures do not show either, where it is no word and no icon: a line
    /// in the text's colour.
    fn bare(&self, _scene: &mut Scene) {}
}

/// What there is to build a part from.
pub struct Given<'a> {
    pub told: &'a Value,
    /// The texts of the scene, measured in each host's type.
    pub words: &'a Value,
    /// Where each host was when the recording began: `[x, y, w, h, …]`.
    pub boxes: &'a [Value],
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
    missing: BTreeMap<String, (usize, f64)>,
    pub lacking: usize,
    pub colors_off: usize,
    pub show: bool,
}

/// What a browser rounds on its own: boxes to 1/64 px (twice: an edge and a width, and again in a box in a box), and a
/// style to so many digits.
pub const CLOSE: [(&str, f64); 5] = [
    ("box", 0.04),
    ("opacity", 2e-3),
    ("blur", 2e-2),
    ("brightness", 2e-3),
    ("dash", 2e-2),
];

impl Leaves {
    fn hold(&mut self, ms: f64, name: &str, theirs: &Leaf, ours: &Leaf) {
        self.seen += 1;
        let boxes = |r: &Rect| [r.x, r.y, r.x + r.w, r.y + r.h];
        let pairs = boxes(&theirs.at)
            .into_iter()
            .zip(boxes(&ours.at))
            .map(|p| (0, p));
        let pairs = pairs.chain((0..4).map(|i| (i + 1, (theirs.how[i], ours.how[i]))));
        let mut wrong = false;
        for (kind, (a, b)) in pairs {
            let (what, most) = CLOSE[kind];
            // (The check is a little shorter than its dash: under 0.29 all of it shows.)
            let (a, b) = if what == "dash" {
                (a.max(0.3), b.max(0.3))
            } else {
                (a, b)
            };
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

    /// The colour of a host's text.
    fn ink(&mut self, ms: f64, id: Id, theirs: Rgba, ours: Option<Rgba>) {
        let Some(ours) = ours else { return };
        for (a, b) in theirs.into_iter().zip(ours) {
            let w = self.worst.entry("color").or_default();
            if (a - b).abs() > w.off {
                *w = Worst {
                    off: (a - b).abs(),
                    ms,
                    of: format!("host {id}"),
                    theirs: a,
                    ours: b,
                };
            }
            self.colors_off += usize::from((a - b).abs() > 3e-3);
        }
    }

    fn lacks(&mut self, what: String, ms: f64) {
        self.lacking += 1;
        self.missing.entry(what).or_insert((0, ms)).0 += 1;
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
        if self.colors_off > 0 {
            println!("  the text's colour is off {} times", self.colors_off);
        }
        for (what, (times, ms)) in self.missing.iter().take(12) {
            println!("  {what}: {times} times from {ms:.0} ms");
        }
    }
}

/// By host and name.
type Shown = BTreeMap<(Id, String), Leaf>;

/// Everything a scene paints that has a name, as it is on the page, by its host and name.
pub fn flat(scene: &Scene, pictures: &Pictures) -> Shown {
    use liquid_glass::scene::{Owner, Paint};
    let fainter = |(m, mut how): (Matrix, [f64; 4]), a: f64| {
        how[0] *= a;
        (m, how)
    };
    let mut out = BTreeMap::new();
    let mut stack = vec![(Matrix::ONE, [1.0, 0.0, 1.0, 0.0])];
    let mut host = Vec::new();
    let mut put = |host: &[Id], name: &str, at: Rect, (m, how): (Matrix, [f64; 4])| {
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
        // (A digit of a drum is known by the place of its column.)
        let mut key = name.to_owned();
        if name.starts_with("d:") {
            key += &format!("@{}", (leaf.at.middle()[0] + 0.2718).floor());
        }
        let name = key.clone();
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
                    [
                        top.1[0] * opacity,
                        top.1[1] + blur,
                        top.1[2] * brightness,
                        0.0,
                    ],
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
            Item::Picture(id, at) => put(&host, &pictures.names[*id as usize], *at, top),
            // (What is fainter than its host's text by its colour here is so by its `opacity` there.)
            Item::Ink(id, at, color) => {
                let name = &pictures.names[*id as usize];
                put(&host, name, *at, fainter(top, color[3]));
            }
            Item::Fill(at, _, paint) => {
                let a = match paint {
                    Paint::Flat(c) => c[3],
                    _ => 1.0,
                };
                put(&host, "sep", *at, fainter(top, a));
            }
            Item::Stroke { points, width, .. } => {
                // (The Action Button's check, as far as it is drawn.)
                let (a, b) = (points[0], points[points.len() - 1]);
                let check = ("i:M4.5 12.75l6 6 9", [4.5, 12.75], 2.5);
                let named = (a[0] != b[0] && points.len() < 4).then_some(check);
                if let Some((name, from, thick)) = named {
                    let k = width / thick;
                    let long = points
                        .windows(2)
                        .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]));
                    let left = 25.0 - long.sum::<f64>() / k;
                    let at = Rect::new(a[0] - from[0] * k, a[1] - from[1] * k, 24.0 * k, 24.0 * k);
                    let [o, blur, bright, _] = top.1;
                    put(&host, name, at, (top.0, [o, blur, bright, left]));
                }
            }
            // (An icon is known by its path, the arrow by its head.)
            Item::Drawn { d, at, scale, .. } if d != "M4 12h14" => {
                let name = format!("i:{}", d.chars().take(16).collect::<String>());
                let at = Rect::new(at[0], at[1], 24.0 * scale, 24.0 * scale);
                put(&host, &name, at, top);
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
        let boxes = extra["hosts"].as_array().map_or(&[][..], |all| &all[..]);
        let given = Given {
            told,
            words: &words,
            boxes: boxes.get(first..).unwrap_or(&[]),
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
    if let Some(shots) = &mut shots {
        // (Wherever a host ever is, and the digits of a drum go past the line they stand on.)
        let hosts = log.iter().filter(|l| l[1] == "leaf" && l[3] == "host");
        let mut near: BTreeMap<String, Rect> = BTreeMap::new();
        for (id, r) in hosts.map(|l| (l[2].to_string(), rect(&l[4]))) {
            let r = r.grown(r.h);
            near.entry(id)
                .and_modify(|all| {
                    let (x, y) = (all.x.min(r.x), all.y.min(r.y));
                    let right = (all.x + all.w).max(r.x + r.w);
                    let bottom = (all.y + all.h).max(r.y + r.h);
                    *all = Rect::new(x, y, right - x, bottom - y);
                })
                .or_insert(r);
        }
        let near: Vec<Rect> = near.into_values().collect();
        shots.letters(|name| pictures.id(name), &near);
    }
    // (Recorded with only the words and the caller's icons hidden: what the kit itself draws in their colour is held
    // against theirs too.)
    let inked = trace.told["extra"]["inked"] == true;
    if let Some(shots) = shots.as_mut() {
        (shots.bare, shots.faint) = (!inked, true);
    }
    let bare = |parts: &[Box<dyn Part>], scene: &mut Scene| {
        if inked {
            let drawn = |i: &Item| !matches!(i, Item::Ink(..) | Item::Picture(..));
            return scene.items.retain(drawn);
        }
        parts.iter().for_each(|p| p.bare(scene));
    };
    // While something moves, a picture of the surroundings is kept for 2 s (AROUND_WAIT). So the first one in the log says
    // how long before it the last one was taken at the latest, and ours is taken then: 37 frames (AROUND_EVERY) after the
    // first frame that is painted. (Early enough for its fade to be over when the log begins.)
    // (What the glass had read before the log began is said in front of its first frame.)
    let before = log
        .iter()
        .position(|l| l[1] != "read")
        .filter(|i| log[*i][1] == "tick")
        .unwrap_or(0);
    let pictured = log[before..].iter().find(|l| l[1] == "read" && l[2] == -1);
    let pictured = pictured.map_or(0.0, |l| n(&l[0]) - first * 1000.0);
    let painted_from = 463 - ((2002.0 - pictured).clamp(700.0, 2013.0) / 11.0) as i32;
    for i in 0..500 {
        let now = first - f64::from(500 - i) * 0.011;
        let moving = frame(&mut engine, &mut parts, now);
        for l in log[..before].iter().filter(|_| i == painted_from - 50) {
            let mut entry = l.as_array().cloned().unwrap_or_default();
            entry[2] = Value::from(0);
            parts.iter_mut().for_each(|p| p.told(&entry, &mut engine));
        }
        if i == painted_from + 37 {
            engine.views.values_mut().for_each(|v| v.again());
        }
        if let Some(shots) = shots.as_mut().filter(|_| i >= painted_from) {
            let mut scene = painted(&parts, &engine);
            bare(&parts, &mut scene);
            shots.frame(scene, &engine, now, moving, None);
        }
    }
    let mut out = Outcome {
        draws: Check::default(),
        leaves: Leaves::default(),
    };
    (out.draws.show, out.leaves.show) = (show, show);
    let (mut theirs, mut shown) = (Shown::new(), Shown::new());
    let (mut their_ink, mut ink) = (BTreeMap::<Id, Rgba>::new(), BTreeMap::new());
    // The last frame's time: it is compared when everything the recording says of it has been read.
    let mut framed: Option<f64> = None;
    for (i, l) in log.iter().enumerate() {
        let (ms, kind) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        if kind == "tick"
            && let Some(at) = framed.replace(ms)
        {
            compare(&mut out.leaves, at, &theirs, &shown);
            for (id, c) in &their_ink {
                out.leaves.ink(at, *id, *c, ink.get(id).copied());
            }
        }
        let entry = l.as_array().map_or(&[][..], Vec::as_slice);
        match kind {
            "tick" => {
                let moving = frame(&mut engine, &mut parts, ms / 1000.0);
                let mut scene = painted(&parts, &engine);
                (shown, ink) = (flat(&scene, &pictures), inks(&scene));
                bare(&parts, &mut scene);
                if let Some(shots) = &mut shots {
                    let rest = log[i + 1..].iter().take_while(|l| l[1] != "tick");
                    let shot = rest.filter(|l| l[1] == "shot").find_map(|l| l[2].as_str());
                    shots.frame(scene, &engine, ms / 1000.0, moving, shot);
                }
            }
            "behind" => {
                if let (Some(shots), Some(name)) = (&mut shots, l[2].as_str()) {
                    shots.page(name);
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
                if name == "host" {
                    // (Where the words are hidden for the pictures, the tone says what colour they would be.)
                    let says = match (l[10].as_str().and_then(css_color), l[9].as_str()) {
                        (Some([.., 0.0]), tone) => match tone {
                            Some("dark") => Some([1.0; 4]),
                            Some("light") => css_color("oklch(0.205 0 0)"),
                            _ => None,
                        },
                        (c, _) => c,
                    };
                    if let Some(c) = says {
                        their_ink.insert(id, c);
                    }
                    continue;
                }
                if kind == "gone" {
                    theirs.remove(&(id, name));
                } else {
                    theirs.insert(
                        (id, name),
                        Leaf {
                            at: rect(&l[4]),
                            how: [n(&l[5]), n(&l[6]), n(&l[7]), n(&l[9])],
                        },
                    );
                }
            }
            "state" | "focusin" | "focusout" | "told" | "read" | "lit" => {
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

/// The boxes that cut words are only told apart by their number: the ones that show anything are counted.
fn counted(all: &Shown) -> Shown {
    let mut next = BTreeMap::<Id, usize>::new();
    let number = |name: &str| match name.strip_prefix("clip")? {
        "" => Some(0),
        n => n.strip_prefix('~')?.parse::<usize>().ok(),
    };
    let mut clips: Vec<_> = all
        .iter()
        .filter_map(|(k, v)| Some((k.0, number(&k.1)?, v)))
        .collect();
    clips.sort_by_key(|c| (c.0, c.1));
    let rest = all.iter().filter(|(k, _)| number(&k.1).is_none());
    let mut out: Shown = rest.map(|(k, v)| (k.clone(), *v)).collect();
    for (id, _, leaf) in clips {
        if leaf.how[0] <= 0.0 || leaf.at.w <= 0.0 {
            continue;
        }
        let n = next.entry(id).or_default();
        out.insert((id, format!("clip#{n}")), *leaf);
        *n += 1;
    }
    out
}

fn compare(leaves: &mut Leaves, ms: f64, theirs: &Shown, ours: &Shown) {
    let (theirs, ours) = (&counted(theirs), &counted(ours));
    let seen =
        |leaf: &Leaf| leaf.how[0] > 0.0 && leaf.at.w > 0.0 && leaf.at.h > 0.0 && leaf.how[3] < 25.0;
    for ((id, name), leaf) in theirs {
        match ours.get(&(*id, name.clone())) {
            Some(m) => leaves.hold(ms, &format!("{id} {name}"), leaf, m),
            // (A bend that came to rest is left in the style as "1 1".)
            None if name == "i:bend" && leaf.at.x == 1.0 && leaf.at.y == 1.0 => {}
            None if seen(leaf) => leaves.lacks(format!("host {id} has no {name}"), ms),
            None => {}
        }
    }
    for ((id, name), leaf) in ours {
        if seen(leaf) && !theirs.contains_key(&(*id, name.clone())) {
            leaves.lacks(format!("host {id} has {name} too"), ms);
        }
    }
}

/// A colour as a computed style says it. (The kit's own are `rgb()` and Tailwind's greys in `oklch()`.)
fn css_color(says: &str) -> Option<Rgba> {
    let (kind, rest) = says.trim_end_matches(')').split_once('(')?;
    let all: Vec<f64> = rest
        .split([' ', ',', '/'])
        .filter_map(|v| v.parse().ok())
        .collect();
    let alpha = all.get(3).copied().unwrap_or(1.0);
    match kind {
        "rgb" | "rgba" => Some([all[0] / 255.0, all[1] / 255.0, all[2] / 255.0, alpha]),
        "oklch" if all[1] == 0.0 => {
            let light = all[0].powi(3);
            let v = if light <= 0.003_130_8 {
                light * 12.92
            } else {
                1.055 * light.powf(1.0 / 2.4) - 0.055
            };
            Some([v, v, v, alpha])
        }
        _ => None,
    }
}

/// The text's colour in each host: the one that is least clear.
fn inks(scene: &Scene) -> BTreeMap<Id, Rgba> {
    use liquid_glass::scene::Owner;
    let (mut out, mut host) = (BTreeMap::<Id, Rgba>::new(), Vec::new());
    for item in &scene.items {
        match item {
            Item::Enter(Owner::Host(id)) => host.push(*id),
            Item::Enter(_) => host.push(Id::MAX),
            Item::Leave => {
                host.pop();
            }
            Item::Ink(.., c) | Item::Stroke { color: c, .. } | Item::Drawn { color: c, .. } => {
                if let Some(id) = host.last() {
                    let was = out.entry(*id).or_insert(*c);
                    if c[3] > was[3] {
                        *was = *c;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Runs every recording named on the command line and says what each came to.
pub fn all(build: impl Fn(&Given, &mut Pictures) -> (Box<dyn Part>, usize)) {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let show = std::env::var("SHOW").is_ok();
    let mut sum = [0; 5];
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
            out.leaves.lacking + out.leaves.colors_off,
        ]) {
            *s += v;
        }
    }
    println!(
        "all: {} draws, {} bad; {} boxes, {} bad, {} on one side only",
        sum[0], sum[1], sum[2], sum[3], sum[4]
    );
}
