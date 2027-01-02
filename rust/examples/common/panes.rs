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
use liquid_glass::scene::{Item, Matrix, Owner, Paint, PictureId, Rect, Scene, Words, hex};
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
        let asked = || std::env::var("KIND").map_or(true, |k| kind.starts_with(&k));
        if self.show && d > 0.02 && self.shown < 60 && asked() {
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

/// The numbers in a CSS value: `blur(1.5px)`, `0px 8px`. (The recording has 0 for `none`.)
pub fn numbers(v: &Value) -> Vec<f64> {
    if v.is_number() {
        return Vec::new();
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
        Item::Fill(r, _, Paint::Flat(c)) if is(r) => Some((f.on(r), f.opacity, c[3])),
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

/// A colour as the browser writes it, of those the panes have: `rgb()`, and greys in `oklab()`.
pub fn color(color: &Value) -> Option<Rgb> {
    let s = color.as_str()?;
    let (kind, rest) = s.split_once('(')?;
    let mut all = rest.split([',', ' ', ')', '/']).filter(|p| !p.is_empty());
    let all: [f64; 3] = [all.next()?, all.next()?, all.next()?].map(|p| p.parse().unwrap_or(0.0));
    Some(match kind {
        "oklab" => liquid_glass::components::parts::grey(all[0]),
        _ => all.map(|v| v / 255.0),
    })
}

/// The component of a comparison.
pub trait Part {
    fn on(&mut self) -> &mut dyn Component;
    /// What the page did: a `told` entry, and the log from there on.
    fn told(&mut self, entry: &[Value], rest: &[Value], engine: &mut Engine);
    /// The glass is there: what the recording knows from before it began can be told.
    fn ready(&mut self, _engine: &mut Engine) {}
    /// Glass that answers its page has read it.
    fn read(&mut self, _reading: &Reading, _engine: &mut Engine) {}
    /// What lies on the page under the glass on this frame, from the log from there on. (Painted, and not taken from the
    /// picture of the page: glass pictures the page smaller, and a shape has another edge then than a picture of one.)
    fn under(&self, page: Rgb, _rest: &[Value]) -> Vec<Item> {
        backdrop(page)
    }
    /// Whose canvas this is: the element it lies in, by its name in the recording.
    fn view(&self, name: &str) -> Option<Id>;
    /// An element has gone.
    fn gone(&mut self, _name: &str) {}
    /// A key the component's trait does not have.
    fn key(&mut self, _name: &str, _engine: &mut Engine) {}
    /// The browser has seen by itself that something else is under a pointer that rests. (When it looks is its own affair:
    /// 11 to 77 ms after a dialog came up. Here it is done on the next frame.)
    fn noticed(&mut self, at: [f64; 2], engine: &mut Engine) {
        self.on().event(&Event::Move(at), engine);
    }
    /// The frame is over: holds what the browser had against what is painted here.
    fn compare(&self, ms: f64, said: &Said, all: &[Flat], styles: &mut Styles);
    /// A draw that is not of this crate's lens. True if it was for this.
    fn drew(&mut self, _ms: f64, _uniforms: &Value, _engine: &Engine) -> bool {
        false
    }
}

/// The page of the stage with what the recordings have on it.
pub fn backdrop(page: Rgb) -> Vec<Item> {
    let fill = |at, round, color| Item::Fill(at, [round; 4], Paint::Flat(color));
    let all = Rect::new(0.0, 0.0, 4000.0, 4000.0);
    let shapes = [
        (40.0, 60.0, 140.0, 90.0, 0x25_63eb, 20.0),
        (200.0, 40.0, 90.0, 160.0, 0xf5_9e0b, 0.0),
        (330.0, 90.0, 200.0, 24.0, 0xdc_2626, 12.0),
        (330.0, 126.0, 200.0, 24.0, 0x16_a34a, 12.0),
        (560.0, 30.0, 120.0, 120.0, 0x7c_3aed, 60.0),
        (700.0, 60.0, 160.0, 60.0, 0x0e_a5e9, 0.0),
        (40.0, 260.0, 820.0, 4.0, 0x64_748b, 0.0),
        (40.0, 290.0, 820.0, 4.0, 0x64_748b, 0.0),
        (40.0, 320.0, 820.0, 4.0, 0x64_748b, 0.0),
        (300.0, 240.0, 60.0, 120.0, 0xec_4899, 30.0),
        (560.0, 420.0, 300.0, 40.0, 0x0e_a5e9, 20.0),
        (620.0, 480.0, 80.0, 80.0, 0xf5_9e0b, 0.0),
        (330.0, 440.0, 100.0, 100.0, 0x16_a34a, 50.0),
        (40.0, 400.0, 160.0, 120.0, 0xdc_2626, 24.0),
        (730.0, 180.0, 60.0, 60.0, 0xec_4899, 30.0),
    ]
    .map(|(x, y, w, h, color, round)| fill(Rect::new(x, y, w, h), round, hex(color, 1.0)));
    let ground = fill(all, 0.0, [page[0], page[1], page[2], 1.0]);
    [ground].into_iter().chain(shapes).collect()
}

pub const DARK: Rgb = [16.0 / 255.0, 16.0 / 255.0, 18.0 / 255.0];
pub const LIGHT: Rgb = [244.0 / 255.0, 244.0 / 255.0, 245.0 / 255.0];

/// The colour of the page of a recording.
pub fn page(trace: &Trace) -> Rgb {
    if trace.dark() { DARK } else { LIGHT }
}

/// Paints a frame (its time, whether anything moves, and the picture of the recording to hold it against).
fn picture(
    shots: &mut Shots,
    it: &mut dyn Part,
    engine: &Engine,
    under: Vec<Item>,
    (now, moving, shot): (f64, bool, Option<&str>),
) {
    let mut scene = Scene {
        items: under,
        ..Scene::default()
    };
    it.on().paint(engine, &mut scene);
    shots.frame(scene, engine, now, moving, shot);
}

/// Plays a recording through a component and says how far off it is.
pub fn play(path: &str, trace: &Trace, show: bool, it: &mut dyn Part) {
    let extra = &trace.told["extra"];
    let (log, ground) = (trace.log(), page(trace));
    let start = log
        .iter()
        .find(|l| l[1] == "tick")
        .map_or(0.0, |l| n(&l[0]));
    let mut engine = Engine::default();
    engine.dpr = n(&extra["dpr"]);
    engine.window = [n(&extra["view"][0]), n(&extra["view"][1])];
    engine.still = extra["still"] == true;
    // (The pointer comes onto the page as long before the recording as the first draws are still on their way to its
    // light: a light that goes over by 6 of what is left every second.)
    let firsts = log.iter().filter(|l| l[1] == "draw").take(20);
    let (came, more) = firsts
        .flat_map(|l| [n(&l[5]["uLightMix"][0]), n(&l[5]["uFaceAim"][0])])
        .find(|v| (0.5..1.0).contains(v))
        .map_or((499.0, 0.0), |v| {
            let left = 1.0 - 6.0 * 0.011f64;
            let frames = (1.0 - v).ln() / left.ln();
            // (What is over whole frames of 11 ms is the first one's.)
            let over = (1.0 - left.powf(1.0 + frames.fract())) / 6.0 - 0.011;
            (frames.floor() - 1.0, over * 1000.0)
        });
    let pixels = std::env::var("PIXELS").map_or(true, |v| v != "0");
    let mut shots = pixels.then(|| Shots::beside(path, engine.dpr)).flatten();
    if let Some(shots) = &mut shots {
        shots.everywhere = true;
    }
    // The stage before the recording: it has been there for a while, is told to measure itself 1.8 s ahead, and its
    // glass has read the page at times the recording tells.
    let mut read: Vec<(f64, Reading)> = extra["reads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((n(&e[0]), Reading::of(e)?)))
        .collect();
    read.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut read = read.into_iter().peekable();
    for i in (1..500).rev() {
        let early = if f64::from(i) > came { more } else { 0.0 };
        let ms = start - f64::from(i) * 11.0 - early;
        if i == 164 {
            for v in engine.views.values_mut() {
                v.read = v.read.wrapping_add(1);
            }
        }
        if f64::from(i) == came {
            it.on().event(&Event::Move([5.0; 2]), &mut engine);
        }
        let moving = engine.frame_with(ms / 1000.0, &mut [it.on()]);
        if i == 499 {
            it.ready(&mut engine);
        }
        while let Some((_, r)) = read.next_if(|r| r.0 <= ms || i == 1) {
            it.read(&r, &mut engine);
        }
        if let Some(shots) = shots.as_mut().filter(|_| i < 255) {
            let mut scene = Scene {
                items: it.under(ground, log),
                ..Scene::default()
            };
            it.on().paint(&engine, &mut scene);
            shots.frame(scene, &engine, ms / 1000.0, moving, None);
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
    let early = early(log, &trace.owner);
    let (mut check, mut styles) = (Check::default(), Styles::default());
    (check.show, styles.show) = (show, show);
    let mut said = Said::new();
    let (mut lost, mut unknown, mut frames) = (0, 0, 0);
    let mut frame = None;
    for (i, l) in log.iter().enumerate() {
        let (ms, kind) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        let at = [n(&l[2]), n(&l[3])];
        match kind {
            "pointermove" => drop(it.on().event(&Event::Move(at), &mut engine)),
            "pointerenter" | "pointerleave" => {
                let moves = |x: &&Value| x[1] == "pointermove" && x[0] == l[0];
                let near = &log[i.saturating_sub(12)..(i + 12).min(log.len())];
                if near.iter().find(moves).is_none() {
                    it.noticed(at, &mut engine);
                }
            }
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
                let rest = log[i + 1..].iter().take_while(|l| l[1] != "tick");
                let shot = rest.filter(|l| l[1] == "shot").find_map(|l| l[2].as_str());
                let shot = shot.filter(|name| !early.contains(name));
                let how = (now, moving, shot);
                match &mut shots {
                    // (A picture waits for its own entry: what the browser found under a pointer that rests, once the
                    // page's script was done with the frame, is in it.)
                    Some(_) if shot.is_some() => frame = Some((i, how)),
                    Some(shots) => {
                        let under = it.under(ground, &log[i..]);
                        picture(shots, it, &engine, under, how);
                    }
                    None => {}
                }
            }
            "shot" => {
                if let (Some(shots), Some((i, how))) = (&mut shots, frame.take()) {
                    let under = it.under(ground, &log[i..]);
                    picture(shots, it, &engine, under, how);
                }
            }
            "read" => {
                if let Some(r) = Reading::of(l) {
                    it.read(&r, &mut engine);
                }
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
        if !early.is_empty() {
            let n = early.len();
            println!(
                "{n} pictures left out: theirs still shows what stands in for glass that has no picture of the page"
            );
        }
    }
}

/// The pictures with a glass in them that has not been drawn yet: the website waits there for its picture of the page,
/// which a browser takes some frames to make, and shows a plain blur with a line around it.
fn early<'a>(log: &'a [Value], owner: &[Option<u32>]) -> Vec<&'a str> {
    let (mut there, mut drawn) = (BTreeMap::new(), Vec::new());
    let mut early = Vec::new();
    // (What was there as the recording began had its picture.)
    let start = log
        .iter()
        .find(|l| l[1] == "tick")
        .map_or(0.0, |l| n(&l[0]));
    for (i, l) in log.iter().enumerate() {
        let name = l[2].as_str().unwrap_or("");
        match l[1].as_str() {
            Some("css") if l[3]["g"].is_number() => {
                let canvas = n(&l[3]["g"]) as u32;
                there.insert(name, canvas);
                if n(&l[0]) <= start {
                    drawn.push(canvas);
                }
            }
            Some("gone") => {
                if let Some(c) = there.remove(name) {
                    drawn.retain(|d| *d != c);
                }
            }
            Some("draw") => drawn.extend(owner[i]),
            Some("shot") if there.values().any(|c| !drawn.contains(c)) => early.push(name),
            _ => {}
        }
    }
    early
}

/// A `read` entry: what glass that answers its page found in its picture of it.
pub struct Reading {
    /// How large the glass is, in CSS px (what is larger than [`Levels::size`] says is read coarser).
    pub size: [u32; 2],
    /// How many px of the picture made one CSS px.
    scale: f64,
    data: Vec<u8>,
}

impl Reading {
    /// The pixels are as the page read them back, so it is this crate that makes levels of them.
    fn of(entry: &Value) -> Option<Self> {
        let (at, size) = (&entry[2], [3, 4].map(|i| n(&entry[i]) as u32));
        // (The engine glances at whole pictures for its own ends: a quarter as large.)
        if f64::from(size[0]) * 3.5 < n(&at[2]) {
            return None;
        }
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
        // (A box a CSS px is this many px of: it is read at 1 px of its own for each, unless it is huge.)
        let scale = n(&at[2]) / f64::from(size[0].max(1));
        Some(Self { size, scale, data })
    }

    fn color(&self, x: u32, y: u32) -> Rgb {
        let i = ((y * self.size[0] + x) * 4) as usize;
        [0, 1, 2].map(|c| f64::from(self.data.get(i + c).copied().unwrap_or(0)) / 255.0)
    }

    pub fn levels(&self) -> Levels {
        Levels::read(self.size, self.scale, |x, y| self.color(x, y))
    }

    /// How far its colours are from others, on average.
    pub fn far(&self, other: impl Fn(f64, f64) -> Rgb) -> f64 {
        let [w, h] = self.size;
        let all = (0..h)
            .step_by(7)
            .flat_map(|y| (0..w).step_by(7).map(move |x| (x, y)));
        let (mut sum, mut count) = (0.0, 0.0);
        for (x, y) in all {
            let (a, b) = (
                self.color(x, y),
                other(f64::from(x) + 0.5, f64::from(y) + 0.5),
            );
            sum += a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f64>();
            count += 1.0;
        }
        sum / count
    }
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

/// Runs every recording named on the command line (`show`: with the first differences; of one kind, if `KIND` names one).
pub fn all(build: impl Fn(&Trace, &str) -> Box<dyn Part>) {
    let show = std::env::args().any(|a| a == "show");
    for path in std::env::args().skip(1).filter(|a| a != "show") {
        println!("── {path}");
        let trace = Trace::load(&path);
        play(&path, &trace, show, build(&trace, &path).as_mut());
    }
}
