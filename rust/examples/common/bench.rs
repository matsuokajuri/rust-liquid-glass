//! Plays a recording of Tabs, Tab Bars or Badges through this crate's own: a page with several of them on it, the same
//! input at the same times. What it holds against each other: the shader's parameters of every draw, the styles and
//! boxes of what moves (`state`), and the page's pixels where the recording has pictures (`pixels.rs`).
//!
//! Beside `behind.png`, the page without them, a recording's folder has `plain.png`: their words and icons alone, white
//! on black on a dark page and black on white on a light one. Each is cut out of it, as the picture the caller gives.
#![allow(dead_code)]

use std::collections::BTreeMap;

use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{PictureId, Rect, Scene, Words};
use liquid_glass::view::Rgb;
use serde_json::Value;

use crate::common::{Check, Trace, n};
use crate::gpu::{decode, load};
use crate::pixels::Shots;

pub fn rect(v: &Value) -> Rect {
    Rect::new(n(&v[0]), n(&v[1]), n(&v[2]), n(&v[3]))
}

/// `#rrggbb`.
pub fn hex(v: u32) -> Rgb {
    [v >> 16, v >> 8 & 255, v & 255].map(|v| f64::from(v & 255) / 255.0)
}

/// A colour as `getComputedStyle` writes it.
pub fn css(v: &Value) -> Option<[f64; 4]> {
    let s = v.as_str()?;
    let (kind, rest) = s.split_once('(')?;
    let v: Vec<f64> = rest
        .trim_end_matches(')')
        .split([' ', ',', '/'])
        .filter(|s| !s.is_empty())
        .filter_map(|s| {
            let s = if s == "none" { "0" } else { s };
            s.strip_suffix('%').map_or_else(
                || s.parse().ok(),
                |p| p.parse().ok().map(|p: f64| p / 100.0),
            )
        })
        .collect();
    let a = v.get(3).copied().unwrap_or(1.0);
    Some(match kind {
        "rgb" | "rgba" => [v[0] / 255.0, v[1] / 255.0, v[2] / 255.0, a],
        "oklab" => lab([v[0], v[1], v[2]], a),
        "oklch" => {
            let (sin, cos) = v[2].to_radians().sin_cos();
            lab([v[0], v[1] * cos, v[1] * sin], a)
        }
        _ => return None,
    })
}

fn lab([l, a, b]: [f64; 3], alpha: f64) -> [f64; 4] {
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548 * b;
    let [l, m, s] = [l_, m_, s_].map(|v| v * v * v);
    let to = |v: f64| {
        if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
        .clamp(0.0, 1.0)
    };
    [
        to(4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s),
        to(-1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s),
        to(-0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s),
        alpha,
    ]
}

/// A PNG as a `data:` address.
pub fn inline(address: &str) -> ([u32; 2], Vec<u8>) {
    let (mut out, mut bits, mut held) = (Vec::new(), 0u32, 0);
    for c in address.rsplit(',').next().unwrap_or("").bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => break,
        };
        (bits, held) = (bits << 6 | u32::from(v), held + 6);
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    decode(&out)
}

/// The pictures of a page's words and icons.
pub struct Pictures<'a> {
    pub shots: Option<&'a mut Shots>,
    plain: Option<([u32; 2], Vec<u8>)>,
    pub dpr: f64,
    dark: bool,
    next: PictureId,
}

impl Pictures<'_> {
    pub fn give(&mut self, size: [u32; 2], rgba: &[u8]) -> PictureId {
        self.next += 1;
        match &mut self.shots {
            Some(s) => s.painter.picture(size, rgba),
            None => self.next,
        }
    }

    /// What `plain.png` has in this box of the page, with a pixel to spare.
    pub fn cut(&mut self, at: Rect, says: &str) -> Words {
        let mut words = Words {
            size: [at.w, at.h],
            letters: Vec::new(),
            says: says.to_owned(),
        };
        let Some(([wide, tall], rgba)) = &self.plain else {
            return words;
        };
        let k = self.dpr;
        let (l, t) = ((at.x * k).floor() as u32 - 1, (at.y * k).floor() as u32 - 1);
        let r = (((at.x + at.w) * k).ceil() as u32 + 1).min(*wide);
        let b = (((at.y + at.h) * k).ceil() as u32 + 1).min(*tall);
        let mut out = Vec::new();
        for y in t..b {
            for x in l..r {
                let v = rgba[((y * wide + x) * 4 + 1) as usize];
                out.extend([255, 255, 255, if self.dark { v } else { 255 - v }]);
            }
        }
        let id = self.give([r - l, b - t], &out);
        let of = Rect::new(
            f64::from(l) / k - at.x,
            f64::from(t) / k - at.y,
            f64::from(r - l) / k,
            f64::from(b - t) / k,
        );
        words.letters.push((id, of));
        words
    }
}

/// One of the page's parts, and how to hold it against a `state` entry.
pub trait Part: Component {
    /// Its views, in the order of its canvases on the page.
    fn views(&self) -> Vec<Id>;
    fn hold(&self, _state: &Value, _ms: f64, _engine: &Engine, _styles: &mut Styles) {}
    /// Where the first of its flowing words stands.
    fn flows(&self) -> Option<f64> {
        None
    }
}

/// Where each badge's first word stands in the picture it bends, on the frame these entries begin with: every picture
/// is cleared, painted over in the badge's own colour (which is told too), and the first word in it is the first painted.
fn flowing(log: &[Value]) -> Vec<(f64, &Value)> {
    let (mut out, mut cleared, mut paint) = (Vec::new(), false, &Value::Null);
    for l in log.iter().take_while(|l| l[1] != "tick") {
        if l[1] == "op" && l[3] == "clearRect" {
            cleared = true;
        } else if l[1] == "op" && l[3] == "fillText" && std::mem::take(&mut cleared) {
            out.push((n(&l[4][1]), paint));
        } else if l[1] == "op" && l[3] == "fillRect" && cleared {
            paint = &l[7];
        }
    }
    out
}

/// The worst difference of every style and box.
#[derive(Default)]
pub struct Styles {
    worst: BTreeMap<String, (f64, f64, f64, f64)>,
    pub seen: usize,
    pub bad: usize,
    pub show: bool,
}

impl Styles {
    /// `most`: what the browser's own rounding makes of it.
    pub fn hold(&mut self, ms: f64, name: &str, theirs: f64, ours: f64, most: f64) {
        self.seen += 1;
        let off = (theirs - ours).abs();
        let w = self.worst.entry(name.to_owned()).or_default();
        if off > w.0 {
            *w = (off, ms, theirs, ours);
        }
        if off > most {
            self.bad += 1;
            if self.show && self.bad < 20 {
                println!("{ms:.0} ms, {name}: theirs {theirs:.4}, ours {ours:.4}");
            }
        }
    }
    pub fn rect(&mut self, ms: f64, name: &str, theirs: &Rect, ours: &Rect, most: f64) {
        let sides = |r: &Rect| [r.x, r.y, r.x + r.w, r.y + r.h];
        for (side, (a, b)) in ["left", "top", "right", "bottom"]
            .iter()
            .zip(sides(theirs).into_iter().zip(sides(ours)))
        {
            self.hold(ms, &format!("{name} {side}"), a, b, most);
        }
    }
    pub fn color(&mut self, ms: f64, name: &str, theirs: &Value, ours: [f64; 4], most: f64) {
        let Some(c) = css(theirs) else {
            self.hold(ms, &format!("{name} unread {theirs}"), 1.0, 0.0, 0.5);
            return;
        };
        for (i, (a, b)) in c.into_iter().zip(ours).enumerate() {
            self.hold(ms, &format!("{name} .{i}"), a, b, most);
        }
    }
    pub fn report(&self) {
        println!(
            "{} styles and boxes, {} past the browser's own rounding",
            self.seen, self.bad
        );
        let mut all: Vec<_> = self.worst.iter().collect();
        all.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
        for (k, v) in all.iter().take(12) {
            println!(
                "  {k:26} off {:.5} at {:.0} ms: theirs {:.4}, ours {:.4}",
                v.0, v.1, v.2, v.3
            );
        }
    }
}

/// So many frames are run before the recording's first.
const BEFORE: u32 = 400;

/// What there is to build a part from.
pub struct Given<'a> {
    pub rec: &'a str,
    pub props: &'a Value,
    /// What the page gives the element around it, and where that is (where the recording says so).
    pub css: &'a Value,
    pub around: Rect,
    /// The option that was chosen as the recording began.
    pub chosen: Option<usize>,
    /// It had the keyboard's focus then, and whether that shows.
    pub focus: Option<bool>,
    /// Where its flowing words stand on the recording's first frame, and how many frames are run before that one.
    pub flows: Option<(f64, &'a Value)>,
    pub before: u32,
    /// Its options as measured: `text` and `icon`, each a box on the page, or null.
    pub labels: &'a Value,
    /// The box of its host.
    pub at: Rect,
    pub dark: bool,
    pub page: Rgb,
    /// The first of its ids: two for each.
    pub id: Id,
}

fn key(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => Key::Enter,
        " " => Key::Space,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        _ => return None,
    })
}

fn frame<P: Part>(engine: &mut Engine, parts: &mut [P], now: f64) -> (bool, Scene) {
    let mut all: Vec<&mut dyn Component> =
        parts.iter_mut().map(|p| p as &mut dyn Component).collect();
    let moving = engine.frame_with(now, &mut all);
    let mut scene = Scene::default();
    for p in parts.iter() {
        p.paint(engine, &mut scene);
    }
    (moving, scene)
}

/// So many ms of the page's clock in seconds, the ones that are those ms again to the last bit when the engine counts
/// them back: whether a hold of 50 ms takes three frames of a sixtieth or four is decided there.
fn seconds(ms: f64) -> f64 {
    let near = ms / 1000.0;
    let all = [near, near.next_up(), near.next_down()];
    all.into_iter().find(|s| s * 1000.0 == ms).unwrap_or(near)
}

pub fn run<P: Part>(
    path: &str,
    show: bool,
    kind: &str,
    build: impl Fn(&Given, &mut Pictures) -> P,
) {
    println!("== {path}");
    let trace = Trace::load(path);
    let told = &trace.told;
    let dark = trace.dark();
    let page = hex(if dark { 0x12_13_15 } else { 0xec_ec_ee });
    let mut engine = Engine::default();
    engine.dpr = n(&told["dpr"]);
    engine.still = told["extra"]["still"] == true;
    engine.window = [n(&told["size"][0]), n(&told["size"][1])];
    let bare = std::env::var("PIXELS").is_ok_and(|v| v == "0");
    let mut shots = Shots::beside(path, engine.dpr).filter(|_| !bare);
    let plain = shots
        .as_ref()
        .map(|s| load(&format!("{}/plain.png", s.folder)));
    if let Some(s) = &mut shots {
        s.bare = false;
    }
    let mut pictures = Pictures {
        shots: shots.as_mut(),
        plain,
        dpr: engine.dpr,
        dark,
        next: 0,
    };
    let list = match &told["extra"] {
        Value::Array(list) => list,
        other => other["parts"].as_array().expect("what is on the page"),
    };
    let views = told["views"].as_array().expect("views");
    let log = trace.log();
    let start = log.iter().position(|l| l[1] == "tick").unwrap_or(0);
    let first = seconds(log.get(start).map_or(0.0, |l| n(&l[0])));
    let flows = flowing(log.get(start + 1..).unwrap_or(&[]));
    let mut parts = Vec::new();
    let mut ids = BTreeMap::new();
    for (i, part) in list.iter().enumerate() {
        if part["kind"].as_str().is_some_and(|k| k != kind) {
            continue;
        }
        let rec = part["rec"].as_str().expect("its name");
        let own: Vec<&Value> = views.iter().filter(|v| v["rec"] == rec).collect();
        let host = own.first().expect("its canvas");
        let p = build(
            &Given {
                rec,
                props: &part["props"],
                css: &part["css"],
                around: rect(&told["extra"]["at"][rec]),
                flows: flows.get(i).copied(),
                before: BEFORE,
                chosen: told["chosen"][rec].as_u64().map(|i| i as usize),
                focus: told["focus"][rec].as_u64().map(|f| f > 1),
                labels: &told["labels"][rec],
                at: Rect::new(n(&host["x"]), n(&host["y"]), n(&host["rw"]), n(&host["rh"])),
                dark,
                page,
                id: 2 * i as Id + 1,
            },
            &mut pictures,
        );
        for (canvas, id) in own.iter().zip(p.views()) {
            ids.insert(n(&canvas["id"]) as u32, id);
        }
        parts.push((rec.to_owned(), p));
    }
    let (names, mut parts): (Vec<_>, Vec<_>) = parts.into_iter().unzip();
    // Where the pointer was on the page before.
    if told["pointer"].is_array() {
        engine.pointer([n(&told["pointer"][0]), n(&told["pointer"][1])]);
    }
    for i in 0..BEFORE {
        let now = first - f64::from(BEFORE - i) / 60.0;
        let (moving, scene) = frame(&mut engine, &mut parts, now);
        // (As long as a picture of the surroundings takes to come and to fade in.)
        if let Some(shots) = shots.as_mut().filter(|_| i + 100 >= BEFORE) {
            shots.frame(scene, &engine, now, moving, None);
        }
    }
    let (mut draws, mut styles) = (Check::default(), Styles::default());
    (draws.show, styles.show) = (show, show);
    let mut state = &told["state"];
    for (i, l) in log.iter().enumerate() {
        let (ms, kind) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        let mut tell = |event: Event, engine: &mut Engine| {
            for p in &mut parts {
                p.event(&event, engine);
            }
        };
        let at = [n(&l[2]), n(&l[3])];
        match kind {
            "pointermove" => tell(Event::Move(at), &mut engine),
            "pointerdown" => tell(Event::Down(at), &mut engine),
            "pointerup" => tell(Event::Up(at), &mut engine),
            "gone" => tell(Event::Gone, &mut engine),
            "keydown" | "keyup" => {
                if let Some(key) = key(l[4].as_str().unwrap_or("")) {
                    let (down, shift) = (kind == "keydown", l[5] == true);
                    tell(Event::Key { key, down, shift }, &mut engine);
                }
            }
            "tick" => {
                let (moving, scene) = frame(&mut engine, &mut parts, seconds(ms));
                // (The state is there when it has changed: else it is still the one before.)
                let mut rest = log[i + 1..].iter().take_while(|l| l[1] != "tick");
                if let Some(l) = rest.find(|l| l[1] == "state") {
                    state = &l[2];
                }
                for (name, p) in names.iter().zip(&parts) {
                    if let Some(state) = state.get(name) {
                        p.hold(state, ms, &engine, &mut styles);
                    }
                }
                let ours = parts.iter().filter_map(|p| p.flows());
                for ((theirs, _), ours) in flowing(&log[i + 1..]).into_iter().zip(ours) {
                    styles.hold(ms, "word", theirs, ours, 1e-3);
                }
                if let Some(shots) = &mut shots {
                    let rest = log[i + 1..].iter().take_while(|l| l[1] != "tick");
                    let shot = rest.filter(|l| l[1] == "shot").find_map(|l| l[2].as_str());
                    shots.frame(scene, &engine, seconds(ms), moving, shot);
                }
            }
            "draw" => {
                let id = trace.owner[i].and_then(|c| ids.get(&c).copied());
                let Some(id) = id else { continue };
                match engine.uniforms(id) {
                    Some(u) => draws.draw(ms, id, &l[5], &u),
                    None => styles.hold(ms, &format!("view {id} is not drawn"), 1.0, 0.0, 0.5),
                }
            }
            _ => {}
        }
    }
    draws.report();
    styles.report();
    if let Some(shots) = &shots {
        shots.report();
    }
}

/// `kind`: what the page's parts are called that `build` makes. Others on it are left out.
pub fn all<P: Part>(kind: &str, build: impl Fn(&Given, &mut Pictures) -> P) {
    let show = std::env::var("SHOW").is_ok();
    for path in std::env::args().skip(1) {
        run(&path, show, kind, &build);
    }
}
