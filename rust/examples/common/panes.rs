//! What the comparisons of the panes share: the recording played through a component, the browser's styles of an
//! element, and the same of what is painted here.
//!
//! Beside what `common` reads, their recordings have `css` (element, what the browser computes for it; only when that
//! changed), `gone` (an element that is no longer there), `end` (the frame is over), `told` (what the page did to the
//! component) and `shot` (a picture of the frame). `extra` says what is on the stage.
#![allow(dead_code)]

use std::collections::BTreeMap;

use liquid_glass::adapt::Levels;
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Item, Matrix, Owner, PictureId, Rect, Scene, Words};
use liquid_glass::view::Rgb;
use serde_json::Value;

use crate::common::{Check, Trace, n};
use crate::pixels::Shots;

/// What the browser last said of every element, by its name (`toast#3`).
pub type Said = BTreeMap<String, Value>;

/// What the browser's own rounding of a place or a style can come to.
const ROUNDED: f64 = 1e-3;

/// The worst difference of each kind of style, and how often it was looked at.
#[derive(Default)]
pub struct Styles {
    worst: BTreeMap<String, (f64, String, usize, usize)>,
    pub show: bool,
    shown: usize,
}

impl Styles {
    pub fn same(&mut self, ms: f64, what: &str, kind: &str, theirs: f64, ours: f64) {
        let d = (theirs - ours).abs();
        let w = self.worst.entry(kind.to_string()).or_default();
        w.2 += 1;
        w.3 += usize::from(d > ROUNDED || !d.is_finite());
        if d > w.0 || !d.is_finite() {
            w.0 = d;
            w.1 = format!("{what} at {ms:.0} ms: theirs {theirs:.5}, ours {ours:.5}");
        }
        if self.show && d > 0.02 && self.shown < 60 {
            self.shown += 1;
            println!("  {ms:.1} ms {what} {kind}: theirs {theirs:.5}, ours {ours:.5}");
        }
    }
    pub fn rect(&mut self, ms: f64, what: &str, kind: &str, theirs: Rect, ours: Rect) {
        let sides = [
            (theirs.x, ours.x),
            (theirs.y, ours.y),
            (theirs.w, ours.w),
            (theirs.h, ours.h),
        ];
        for (theirs, ours) in sides {
            self.same(ms, what, kind, theirs, ours);
        }
    }
    pub fn report(&self) {
        let (all, off) = self
            .worst
            .values()
            .fold((0, 0), |a, w| (a.0 + w.2, a.1 + w.3));
        println!(
            "{all} numbers of styles and boxes, {off} off by more than {ROUNDED}; the worst of each kind:"
        );
        for (kind, (d, at, count, off)) in &self.worst {
            println!("  {kind:18} {d:.6}  ({off} of {count})  {at}");
        }
    }
}

/// `getBoundingClientRect`.
pub fn rect(v: &Value) -> Rect {
    let at = &v["r"];
    Rect::new(n(&at[0]), n(&at[1]), n(&at[2]), n(&at[3]))
}

/// The numbers in a CSS value: `blur(1.5px)`, `0px 8px`, `none`.
pub fn numbers(v: &Value) -> Vec<f64> {
    if v.is_number() {
        return vec![n(v)];
    }
    let s = v.as_str().unwrap_or("");
    s.split(|c: char| !(c.is_ascii_digit() || "+-.e".contains(c)))
        .filter_map(|s| s.parse().ok())
        .collect()
}

/// The one number of a CSS value, or what it is where there is none.
pub fn number(v: &Value, none: f64) -> f64 {
    numbers(v).first().copied().unwrap_or(none)
}

/// One thing painted, with all that is done to it on the way to the page.
#[derive(Clone)]
pub struct Flat {
    pub item: Item,
    pub matrix: Matrix,
    pub opacity: f64,
    /// Of the nearest group that has one.
    pub blur: f64,
    /// Of all of them.
    pub bright: f64,
}

impl Flat {
    pub fn on(&self, r: &Rect) -> Rect {
        let a = self.matrix.map([r.x, r.y]);
        let b = self.matrix.map([r.x + r.w, r.y + r.h]);
        Rect::new(a[0], a[1], b[0] - a[0], b[1] - a[1])
    }
}

/// A scene without its groups.
pub fn flat(scene: &Scene) -> Vec<Flat> {
    let mut all = Vec::new();
    let mut stack = vec![(Matrix::ONE, 1.0, 0.0, 1.0)];
    for item in &scene.items {
        let (matrix, opacity, blur, bright) = *stack.last().expect("a group is open");
        match item {
            Item::Open(g) => stack.push((
                matrix.then(&g.matrix),
                opacity * g.opacity,
                if g.blur > 0.0 { g.blur } else { blur },
                bright * g.brightness,
            )),
            Item::Close => {
                stack.pop();
            }
            item => all.push(Flat {
                item: item.clone(),
                matrix,
                opacity,
                blur,
                bright,
            }),
        }
    }
    all
}

/// The run of text that is this picture, as it stands on the page.
pub fn ink(all: &[Flat], picture: PictureId) -> Option<(Rect, f64, f64)> {
    all.iter().find_map(|f| match &f.item {
        Item::Ink(p, r, color) if *p == picture => Some((f.on(r), f.opacity * color[3], f.blur)),
        _ => None,
    })
}

/// A run of text that is one picture.
pub fn words(picture: PictureId, size: [f64; 2]) -> Words {
    Words::whole(picture, size, &picture.to_string())
}

/// Everything painted inside the host of this view.
pub fn host(all: &[Flat], view: Id) -> &[Flat] {
    let from = all
        .iter()
        .position(|f| matches!(f.item, Item::Enter(Owner::Host(id)) if id == view));
    let Some(from) = from else { return &[] };
    let mut deep = 0;
    let long = all[from..].iter().position(|f| {
        deep += match f.item {
            Item::Enter(_) => 1,
            Item::Leave => -1,
            _ => 0,
        };
        deep == 0
    });
    &all[from..from + long.unwrap_or(all.len() - from)]
}

/// The fill of this size that is painted first: its box, how clear it is, and its own opacity.
pub fn fill(all: &[Flat], is: impl Fn(&Rect) -> bool) -> Option<(Rect, f64, f64)> {
    all.iter().find_map(|f| match &f.item {
        Item::Fill(r, _, liquid_glass::scene::Paint::Flat(c)) if is(r) => {
            Some((f.on(r), f.opacity, c[3]))
        }
        _ => None,
    })
}

/// The opacity of a CSS colour (`rgb(… / 0.1)`, `rgba(…)`, `color(srgb … / 0.1)`).
pub fn clearness(color: &Value) -> f64 {
    let s = color.as_str().unwrap_or("");
    let last = match s.rsplit_once('/') {
        Some((_, a)) => a,
        None if s.starts_with("rgba") => s.rsplit(',').next().unwrap_or(""),
        None => return 1.0,
    };
    number(&Value::from(last.trim_end_matches([')', ' '])), 1.0)
}

/// The component of a comparison.
pub trait Part {
    fn on(&mut self) -> &mut dyn Component;
    /// What the page did: a `told` entry, and the log from there on.
    fn told(&mut self, entry: &[Value], rest: &[Value], engine: &mut Engine);
    /// The glass is there: what the recording knows from before it began can be told.
    fn ready(&mut self, _engine: &mut Engine) {}
    /// Glass that answers its page has read it: where (px of a picture of the page), and what it found there.
    fn read(&mut self, _at: Rect, _levels: Levels, _engine: &mut Engine) {}
    /// What moves on the page under the glass on this frame, from the log from there on.
    fn under(&self, _rest: &[Value]) -> Vec<Item> {
        Vec::new()
    }
    /// Whose canvas this is: the element it lies in, by its name in the recording.
    fn view(&self, name: &str) -> Option<Id>;
    /// An element has gone.
    fn gone(&mut self, _name: &str) {}
    /// A key the component's trait does not have.
    fn key(&mut self, _name: &str, _engine: &mut Engine) {}
    /// The frame is over: holds what the browser had against what is painted here.
    fn compare(&self, ms: f64, said: &Said, all: &[Flat], styles: &mut Styles);
    /// A draw that is not of this crate's lens. True if it was for this.
    fn drew(&mut self, _ms: f64, _uniforms: &Value, _engine: &Engine) -> bool {
        false
    }
}

pub const DARK: Rgb = [16.0 / 255.0, 16.0 / 255.0, 18.0 / 255.0];
pub const LIGHT: Rgb = [244.0 / 255.0, 244.0 / 255.0, 245.0 / 255.0];

/// The colour of the page of a recording.
pub fn page(trace: &Trace) -> Rgb {
    if trace.dark() { DARK } else { LIGHT }
}

/// Plays a recording through a component and says how far off it is.
pub fn play(path: &str, trace: &Trace, show: bool, it: &mut dyn Part) {
    let extra = &trace.told["extra"];
    let log = trace.log();
    let start = log
        .iter()
        .find(|l| l[1] == "tick")
        .map_or(0.0, |l| n(&l[0]));
    let mut engine = Engine::default();
    engine.dpr = n(&extra["dpr"]);
    engine.window = [n(&extra["view"][0]), n(&extra["view"][1])];
    engine.still = extra["still"] == true;
    it.on().event(&Event::Move([5.0; 2]), &mut engine);
    let pixels = std::env::var("PIXELS").map_or(true, |v| v != "0");
    let mut shots = pixels.then(|| Shots::beside(path, engine.dpr)).flatten();
    if let Some(shots) = &mut shots {
        shots.everywhere = true;
    }
    for i in (1..500).rev() {
        let now = (start - f64::from(i) * 11.0) / 1000.0;
        let moving = engine.frame_with(now, &mut [it.on()]);
        if i == 499 {
            it.ready(&mut engine);
            for entry in extra["reads"].as_array().into_iter().flatten() {
                let (at, levels) = reading(entry);
                it.read(at, levels, &mut engine);
            }
        }
        if let Some(shots) = shots.as_mut().filter(|_| i < 120) {
            let mut scene = Scene::default();
            it.on().paint(&engine, &mut scene);
            shots.frame(scene, &engine, now, moving, None);
        }
    }
    // What lies in the host of each canvas.
    let mut canvases: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    for l in log {
        if l[1] == "css" && l[3]["g"].is_number() {
            let all = canvases.entry(n(&l[3]["g"]) as u32).or_default();
            let name = l[2].as_str().unwrap_or("");
            if !all.iter().any(|x| x == name) {
                all.push(name.to_owned());
            }
        }
    }
    let (mut check, mut styles) = (Check::default(), Styles::default());
    (check.show, styles.show) = (show, show);
    let mut said = Said::new();
    let (mut lost, mut unknown, mut frames) = (0, 0, 0);
    for (i, l) in log.iter().enumerate() {
        let (ms, kind) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        let at = [n(&l[2]), n(&l[3])];
        match kind {
            "pointermove" => drop(it.on().event(&Event::Move(at), &mut engine)),
            "pointerdown" => drop(it.on().event(&Event::Down(at), &mut engine)),
            "pointerup" => drop(it.on().event(&Event::Up(at), &mut engine)),
            "told" => it.told(
                l.as_array().map_or(&[], Vec::as_slice),
                &log[i..],
                &mut engine,
            ),
            "keydown" | "keyup" => {
                let name = l[5].as_str().unwrap_or("");
                let down = kind == "keydown";
                match key(name) {
                    Some(key) => {
                        let shift = false;
                        it.on().event(&Event::Key { key, down, shift }, &mut engine);
                    }
                    None if down => it.key(name, &mut engine),
                    None => {}
                }
            }
            "tick" => {
                let now = ms / 1000.0;
                let moving = engine.frame_with(now, &mut [it.on()]);
                frames += 1;
                if let Some(shots) = &mut shots {
                    let rest = log[i + 1..].iter().take_while(|l| l[1] != "tick");
                    let shot = rest.filter(|l| l[1] == "shot").find_map(|l| l[2].as_str());
                    let mut scene = Scene {
                        items: it.under(&log[i..]),
                        ..Scene::default()
                    };
                    it.on().paint(&engine, &mut scene);
                    shots.frame(scene, &engine, now, moving, shot);
                }
            }
            "read" => {
                let (at, levels) = reading(l);
                it.read(at, levels, &mut engine);
            }
            "draw" => match trace.owner[i].map(|c| canvases.get(&c)) {
                None => {
                    if !it.drew(ms - start, &l[5], &engine) {
                        unknown += 1;
                    }
                }
                Some(names) => {
                    let id = names.into_iter().flatten().find_map(|name| it.view(name));
                    match id.and_then(|id| Some((id, engine.uniforms(id)?))) {
                        Some((id, u)) => check.draw(ms - start, id, &l[5], &u),
                        None => lost += 1,
                    }
                }
            },
            "css" => {
                said.insert(l[2].as_str().unwrap_or("").into(), l[3].clone());
            }
            "gone" => {
                let name = l[2].as_str().unwrap_or("");
                said.remove(name);
                it.gone(name);
            }
            "end" => {
                let mut scene = Scene::default();
                it.on().paint(&engine, &mut scene);
                it.compare(ms - start, &said, &flat(&scene), &mut styles);
            }
            _ => {}
        }
    }
    println!("{frames} frames");
    check.report();
    if lost + unknown > 0 {
        println!("{lost} draws of glass that is not here, {unknown} of who knows what");
    }
    styles.report();
    if let Some(shots) = &shots {
        shots.report();
    }
}

/// A `read` entry: the box that was read, in px of the picture of the page, and what there is in it. The pixels are as
/// the page read them back, so it is this crate that makes levels of them.
fn reading(entry: &Value) -> (Rect, Levels) {
    let (at, size) = (&entry[2], [3, 4].map(|i| n(&entry[i]) as u32));
    let at = Rect::new(n(&at[0]), n(&at[1]), n(&at[2]), n(&at[3]));
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let text = entry[5].as_str().unwrap_or("").trim_end_matches('=');
    let mut data = Vec::with_capacity(text.len() * 3 / 4);
    for four in text.as_bytes().chunks(4) {
        let bits = four.iter().enumerate().fold(0u32, |all, (i, c)| {
            all | u32::from(value(*c)) << (18 - 6 * i)
        });
        data.extend(&bits.to_be_bytes()[1..four.len()]);
    }
    let of = |x: u32, y: u32| {
        let i = ((y * size[0] + x) * 4) as usize;
        [0, 1, 2].map(|c| f64::from(data.get(i + c).copied().unwrap_or(0)) / 255.0)
    };
    // (A box a CSS px is this many px of: it is read at 1 px of its own for each, unless it is huge.)
    let scale = at.w / f64::from(size[0].max(1));
    (at, Levels::read(size, scale, of))
}

/// Everything of this frame on: the elements that are new in it, in the order the page has them.
pub fn news<'a>(rest: &'a [Value], said: &Said) -> Vec<(&'a str, &'a Value)> {
    let frame = rest.iter().take_while(|l| l[1] != "end");
    frame
        .filter(|l| l[1] == "css")
        .filter_map(|l| Some((l[2].as_str()?, &l[3])))
        .filter(|(k, _)| !said.contains_key(*k))
        .collect()
}

fn key(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => Key::Enter,
        " " => Key::Space,
        "Escape" => Key::Escape,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        _ => return None,
    })
}

/// Runs every recording named on the command line (`show`: with the first differences).
pub fn all(build: impl Fn(&Trace) -> Box<dyn Part>) {
    let show = std::env::args().any(|a| a == "show");
    for path in std::env::args().skip(1).filter(|a| a != "show") {
        println!("── {path}");
        let trace = Trace::load(&path);
        play(&path, &trace, show, build(&trace).as_mut());
    }
}
