//! Plays a recording of something that opens out of its control through a component of this crate, and holds the two
//! against each other: the shader's parameters of every draw, every box, letter and light on every frame, and the
//! pictures, where there are any.
//!
//! The recorder writes after every frame what has changed (`part`, name, index): `b` the box on the page, `o` the
//! opacity, `f` the filter, `c` the clip path, `g` the background, `k` the text colour, `w` what sticks out is cut off,
//! `y` how far it is scrolled. `extra` has the boxes of everything at rest.
#![allow(dead_code)]

use std::collections::BTreeMap;

use liquid_glass::components::opener::Opener;
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Item, Matrix, PictureId, Rect, Scene, Words};
use serde_json::Value;

use crate::common::{Check, Trace, n};
use crate::pixels::Shots;

pub const TRIGGER: Id = 1;
pub const PANEL: Id = 2;
/// The glass of the first submenu; those after it count on.
pub const SUBS: Id = 3;

/// The pictures of a recording's words and icons, by name.
#[derive(Default)]
pub struct Pictures {
    names: Vec<String>,
}

impl Pictures {
    pub fn id(&mut self, name: &str) -> PictureId {
        let at = self.names.iter().position(|x| x == name);
        at.unwrap_or_else(|| {
            self.names.push(name.to_owned());
            self.names.len() - 1
        }) as PictureId
    }

    /// A text as the recording has it: `[says, x, y, width, height, size, weight, spacing, line height]`.
    pub fn words(&mut self, told: &Value) -> Words {
        let says = told[0].as_str().unwrap_or("").trim();
        let high = told[8].as_str().and_then(|s| s.strip_suffix("px"));
        let high = high.and_then(|s| s.parse().ok()).unwrap_or(n(&told[4]));
        let high = high * (n(&told[4]) / high).round().max(1.0);
        Words::whole(self.id(&format!("t:{says}")), [n(&told[3]), high], says)
    }
}

/// What there is to build a component from.
pub struct Given<'a> {
    pub extra: &'a Value,
    pub name: &'a str,
    pub dark: bool,
    /// The control's box at rest.
    pub host: Rect,
}

impl Given<'_> {
    /// The colour of the recorder's page.
    pub fn page(&self) -> [f64; 3] {
        let c = if self.dark {
            [0x10, 0x10, 0x12]
        } else {
            [0xe8, 0xe6, 0xe3]
        };
        c.map(|v| f64::from(v) / 255.0)
    }

    /// A text of the list (`words`), or of the control (`host_words`).
    pub fn words(&self, list: &str, says: &str, pictures: &mut Pictures) -> Words {
        let all = self.extra[list].as_array().into_iter().flatten();
        let found = all
            .into_iter()
            .find(|w| w[0].as_str().is_some_and(|s| s.trim() == says));
        let Some(w) = found else {
            println!("  no words for {says:?} in {list}");
            return Words::whole(pictures.id(&format!("t:{says}")), [0.0, 22.5], says);
        };
        pictures.words(w)
    }

    /// The same in bold, whose width the recording does not have: as wide as it is.
    pub fn bold(&self, says: &str, pictures: &mut Pictures) -> Words {
        let plain = self.words("words", says, pictures);
        Words::whole(pictures.id(&format!("b:{says}")), plain.size, says)
    }

    /// A text letter by letter, as the recording has measured it (`texts`).
    pub fn spelt(&self, says: &str, size: f64, weight: f64, pictures: &mut Pictures) -> Words {
        let all = self.extra["texts"].as_array().into_iter().flatten();
        let mut all = all.filter(|t| t[0] == says && n(&t[1]) == size && n(&t[2]) == weight);
        let Some(t) = all.next() else {
            println!("  {says:?} was not measured letter by letter");
            return Words::default();
        };
        let high = size * 1.5;
        let kind = if weight > 500.0 { "b" } else { "t" };
        let letters = t[4].as_array().into_iter().flatten().enumerate();
        let letters = letters.map(|(i, l)| {
            let id = pictures.id(&format!("{kind}:{says}\u{1}{i}"));
            (id, Rect::new(n(&l[0]), 0.0, n(&l[1]), high))
        });
        Words {
            size: [n(&t[3]), high],
            letters: letters.collect(),
            says: says.to_owned(),
        }
    }

    /// The box of one of the things in the control, by its `data-slot` or tag.
    pub fn inner(&self, of: &str, which: usize) -> Option<Rect> {
        let all = self.extra["host_rects"].as_array()?.iter();
        let is =
            |r: &&Value| r[1] == of || r[0].as_str().is_some_and(|t| t.eq_ignore_ascii_case(of));
        all.filter(is).nth(which).map(tagged)
    }

    /// The control's letters, each where the recording has it.
    pub fn letters(&self, says: &str, pictures: &mut Pictures) -> Words {
        let all: Vec<&Value> = self.extra["host_words"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        let count = says.chars().filter(|c| !c.is_whitespace()).count();
        let Some(first) = all.first().filter(|_| all.len() == count) else {
            return self.words("host_words", says, pictures);
        };
        let (x, last) = (n(&first[1]), all[all.len() - 1]);
        let high = first[8].as_str().and_then(|s| s.strip_suffix("px"));
        let high = high.and_then(|s| s.parse().ok()).unwrap_or(22.5);
        let mut words = Words {
            size: [n(&last[1]) + n(&last[3]) - x, high],
            letters: Vec::new(),
            says: says.to_owned(),
        };
        let mut glyphs = all.iter().peekable();
        for (i, c) in says.chars().enumerate() {
            let at = if c.is_whitespace() {
                let at = words.letters.last().map_or(0.0, |l| l.1.right());
                let next = glyphs.peek().map_or(at, |w| n(&w[1]) - x);
                let like = words.letters.last().map_or(Rect::default(), |l| l.1);
                Rect::new(at, like.y, next - at, like.h)
            } else if let Some(w) = glyphs.next() {
                // (A browser puts letters in their line by whole px.)
                let y = ((high - n(&w[4])) / 2.0).floor();
                Rect::new(n(&w[1]) - x, y, n(&w[3]), n(&w[4]))
            } else {
                continue;
            };
            words.letters.push((pictures.id(&format!("c:{i}")), at));
        }
        words
    }
}

/// A component that opens: what it opens with.
pub trait Opens: Component {
    fn opener(&self) -> &Opener;
    /// The names the recording's rows have in the scene: the picture of what each says.
    fn rows(&self) -> Vec<PictureId>;
    /// Those of its submenu.
    fn inner(&self) -> Vec<PictureId> {
        Vec::new()
    }
    /// The names of groups that stand in a list with a search field, from its top.
    fn names(&self) -> Vec<String> {
        Vec::new()
    }
    /// An `opacity-…` of its own on what says this, which is not in the recording.
    fn faint(&self, _says: &str) -> f64 {
        1.0
    }
}

/// Something a scene paints, as it is on the page.
#[derive(Clone, Debug)]
pub struct Flat {
    pub what: What,
    pub at: Rect,
    /// Opacity, blur, brightness.
    pub how: [f64; 3],
    pub color: [f64; 4],
    pub clip: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Ink(PictureId),
    Fill,
    Shadow,
    Glass(Id),
}

/// The list as it was at rest: its box, its rows, and what is written in it.
struct AtRest {
    sheet: Rect,
    list: Rect,
    rows: Vec<Rect>,
    /// What the recording calls a row.
    row: &'static str,
    /// `[says, its box, its row]`; the box's height is none, its top the middle of the line.
    words: Vec<(String, Rect, Option<usize>)>,
    icons: Vec<Rect>,
    /// The names of its groups, where they are something of their own.
    names: Vec<Rect>,
}

impl AtRest {
    fn of(extra: &Value, [rects, words]: [&str; 2]) -> Self {
        let items = [
            "option",
            "menuitem",
            "menuitemcheckbox",
            "menuitemradio",
            "item",
        ];
        let mut rows = boxes_of(extra, rects, &items);
        let row = if rows.is_empty() { "pick" } else { "item" };
        if rows.is_empty() {
            rows = boxes_of(extra, rects, &["popover-close"]);
        }
        let all = extra[rects].as_array().into_iter().flatten();
        let inner = |r: &&Value| r[0] == "DIV" && (r[1] == "" || r[1] == "listbox");
        let sheet = all.clone().next().map(tagged).unwrap_or_default();
        let list = all.clone().find(inner).map(tagged).unwrap_or_default();
        let icons = all.filter(|r| r[0] == "svg").map(tagged).collect();
        let words = extra[words].as_array().into_iter().flatten();
        let words = words.map(|w| {
            // (The letters stand in their line by whole px: the line's middle is what they are off by.)
            let high = w[8].as_str().and_then(|s| s.strip_suffix("px"));
            let high = high.and_then(|s| s.parse().ok()).unwrap_or(n(&w[4]));
            let lines = (n(&w[4]) / high).round().max(1.0);
            let middle = n(&w[2]) + n(&w[4]) / 2.0 + ((high * lines - n(&w[4])) / 2.0).fract();
            let at = Rect::new(n(&w[1]), middle, n(&w[3]), 0.0);
            let row = rows
                .iter()
                .position(|r: &Rect| at.x >= r.x && middle >= r.y && middle < r.bottom());
            (w[0].as_str().unwrap_or("").trim().to_owned(), at, row)
        });
        let words = words.collect();
        let names = boxes_of(extra, rects, &["select-group-label"]);
        Self {
            names,
            sheet,
            list,
            row,
            words,
            icons,
            rows,
        }
    }
}

fn tagged(r: &Value) -> Rect {
    Rect::new(n(&r[2]), n(&r[3]), n(&r[4]), n(&r[5]))
}

/// Where something in a box lies once the box has moved.
fn moved(at: Rect, rest: Rect, now: Rect) -> Rect {
    let (kx, ky) = (
        now.w / rest.w.max(1e-6),
        if rest.h > 0.0 { now.h / rest.h } else { 1.0 },
    );
    Rect::new(
        now.x + (at.x - rest.x) * kx,
        now.y + (at.y - rest.y) * ky,
        at.w * kx,
        at.h * ky,
    )
}

pub fn flat(scene: &Scene) -> Vec<Flat> {
    let mut out = Vec::new();
    let mut stack = vec![(Matrix::ONE, [1.0, 0.0, 1.0], None::<Rect>)];
    let on = |m: &Matrix, r: &Rect| {
        let [a, b] = [m.map([r.x, r.y]), m.map([r.right(), r.bottom()])];
        Rect::new(a[0], a[1], b[0] - a[0], b[1] - a[1])
    };
    for item in &scene.items {
        let (matrix, how, clip) = *stack.last().expect("a group");
        let (what, at, color) = match item {
            Item::Open(g) => {
                let inner = matrix.then(&g.matrix);
                // (A square one within another is where a layer ends, which no style says.)
                let own = g
                    .clip
                    .as_ref()
                    .filter(|(_, c)| *c != [0.0; 4] || clip.is_none());
                let cut = own.map(|(r, _)| on(&inner, r)).or(clip);
                let how = [how[0] * g.opacity, how[1] + g.blur, how[2] * g.brightness];
                stack.push((inner, how, cut));
                continue;
            }
            Item::Close => {
                stack.pop();
                continue;
            }
            Item::Ink(id, r, c) => (What::Ink(*id), on(&matrix, r), *c),
            Item::Fill(r, _, liquid_glass::scene::Paint::Flat(c)) => {
                (What::Fill, on(&matrix, r), *c)
            }
            Item::Shadow { of, color, .. } => (What::Shadow, on(&matrix, of), *color),
            Item::Glass(id) => (What::Glass(*id), Rect::default(), [0.0; 4]),
            _ => continue,
        };
        out.push(Flat {
            what,
            at,
            how,
            color,
            clip,
        });
    }
    out
}

/// The worst difference of one kind of thing.
#[derive(Default)]
struct Worst {
    off: f64,
    said: String,
    seen: usize,
    bad: usize,
}

#[derive(Default)]
pub struct Parts {
    worst: BTreeMap<String, Worst>,
    pub show: bool,
    /// Details are printed from this ms on (`FROM`).
    from: f64,
    shown: usize,
    /// For how many frames the surface has been there without a box.
    unseen: usize,
}

impl Parts {
    pub fn watching(show: bool) -> Self {
        let from = std::env::var("FROM").ok().and_then(|v| v.parse().ok());
        Self {
            show,
            from: from.unwrap_or(0.0),
            unseen: 1,
            ..Self::default()
        }
    }

    /// `most`: what the browser rounds on its own.
    pub fn hold(&mut self, ms: f64, what: &str, theirs: f64, ours: f64, most: f64) {
        let w = self.worst.entry(what.to_owned()).or_default();
        let off = (theirs - ours).abs();
        w.seen += 1;
        if off > w.off {
            (w.off, w.said) = (
                off,
                format!("{ms:.0} ms: theirs {theirs:.4}, ours {ours:.4}"),
            );
        }
        if off > most || off.is_nan() {
            w.bad += 1;
            if self.show && ms >= self.from && self.shown < 60 {
                self.shown += 1;
                println!("{ms:.0} ms, {what}: theirs {theirs:.4}, ours {ours:.4}");
            }
        }
    }

    pub fn boxes(&mut self, ms: f64, what: &str, theirs: Rect, ours: Rect, most: f64) {
        for (side, a, b) in [
            ("x", theirs.x, ours.x),
            ("y", theirs.y, ours.y),
            ("right", theirs.right(), ours.right()),
            ("bottom", theirs.bottom(), ours.bottom()),
        ] {
            self.hold(ms, &format!("{what} {side}"), a, b, most);
        }
    }

    pub fn sums(&self) -> [usize; 2] {
        let all = self.worst.values();
        all.fold([0; 2], |[a, b], w| [a + w.seen, b + w.bad])
    }

    pub fn report(&self) {
        let [seen, bad] = self.sums();
        println!("{seen} boxes and styles, {bad} past the browser's own rounding");
        for (what, w) in &self.worst {
            if w.bad > 0 || self.show {
                println!(
                    "  {what:18} {} of {} off, {:.4} at {}",
                    w.bad, w.seen, w.off, w.said
                );
            }
        }
    }
}

pub fn rect(v: &Value) -> Rect {
    Rect::new(n(&v[0]), n(&v[1]), n(&v[2]), n(&v[3]))
}

/// A number of a filter: `blur(3px) brightness(0.5)`.
pub fn filter(part: &Value, name: &str, none: f64) -> f64 {
    let all = part["f"].as_str().unwrap_or("");
    let at = all.find(&format!("{name}("));
    at.and_then(|i| {
        let rest = &all[i + name.len() + 1..];
        let end = rest.find(|c: char| c != '.' && c != '-' && c != 'e' && !c.is_ascii_digit())?;
        rest[..end].parse().ok()
    })
    .unwrap_or(none)
}

/// A colour of a computed style: its alpha, and its red, green and blue where the notation has them.
pub fn alpha(css: &Value) -> Option<f64> {
    let s = css.as_str()?;
    let inner = s.split('(').nth(1)?.trim_end_matches(')');
    if let Some((_, a)) = inner.split_once('/') {
        return a.trim().parse().ok();
    }
    Some(
        inner
            .split(',')
            .nth(3)
            .map_or(1.0, |a| a.trim().parse().unwrap_or(1.0)),
    )
}

pub fn rgb(css: &Value) -> Option<[f64; 3]> {
    let (kind, inner) = css.as_str()?.split_once('(')?;
    let inner = inner.trim_end_matches(')').split('/').next()?;
    let all = inner.split([',', ' ']).filter(|v| !v.is_empty());
    let all: Vec<f64> = all.map(|v| v.parse().unwrap_or(0.0)).collect();
    let [a, b, c] = *all.first_chunk::<3>()?;
    match kind {
        "rgb" | "rgba" => Some([a, b, c].map(|v| v / 255.0)),
        "oklab" => Some(oklab([a, b, c])),
        "oklch" => Some(oklab([
            a,
            b * c.to_radians().cos(),
            b * c.to_radians().sin(),
        ])),
        _ => None,
    }
}

/// CSS Color 4: what of it a screen can show.
fn oklab([l, a, b]: [f64; 3]) -> [f64; 3] {
    let lms = [
        l + 0.396_337_777_4 * a + 0.215_803_757_3 * b,
        l - 0.105_561_345_8 * a - 0.063_854_172_8 * b,
        l - 0.089_484_177_5 * a - 1.291_485_548 * b,
    ];
    let [l, m, s] = lms.map(|v| v * v * v);
    let linear = [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s,
    ];
    linear.map(|v| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    })
}

/// The rounding of a browser: a box is laid out in 1/64 px, and its edges in the recording in 1/10000.
pub const BOX: f64 = 0.04;
pub const CLEAR: f64 = 2e-3;

/// Plays one recording.
pub fn run(
    path: &str,
    show: bool,
    build: impl Fn(&Given, &mut Pictures) -> Box<dyn Opens>,
) -> [usize; 4] {
    let trace = Trace::load(path);
    let extra = &trace.told["extra"];
    let dark = trace.dark();
    let mut engine = Engine::default();
    let of = |v: &Value, none: f64| v.as_f64().unwrap_or(none);
    engine.dpr = of(&extra["dpr"], 1.5);
    engine.window = [of(&extra["view"][0], 1440.0), of(&extra["view"][1], 900.0)];
    engine.still = extra["still"] == true;
    let mut pictures = Pictures::default();
    let given = Given {
        extra,
        name: extra["name"].as_str().unwrap_or(""),
        dark,
        host: rect(&extra["host"]),
    };
    let mut part = build(&given, &mut pictures);
    let log = trace.log();
    let first = log.iter().map(|l| n(&l[0])).next().unwrap_or(0.0) / 1000.0;
    engine.pointer([given.host.x - 90.0, given.host.y - 50.0]);
    let mut shots = Shots::beside(path, engine.dpr);
    for i in 0..400 {
        let now = first - f64::from(400 - i) * 0.011;
        let moving = engine.frame_with(now, &mut [part.as_mut()]);
        // (What a rim mirrors was pictured long before the recording begins.)
        if let Some(shots) = shots.as_mut().filter(|_| !(120..300).contains(&i)) {
            shots.frame(painted(part.as_ref(), &engine), &engine, now, moving, None);
        }
    }
    let mut draws = Check::default();
    draws.show = show;
    let mut parts = Parts::watching(show);
    // The control's canvas is the recording's first, the surface's the one that opens; the rest are submenus.
    let mut canvases: Vec<(u64, Id)> =
        vec![(trace.told["views"][0]["id"].as_u64().unwrap_or(0), TRIGGER)];
    let mut out = false;
    let rest = [["rects", "words"], ["sub_rects", "sub_words"]].map(|of| AtRest::of(extra, of));
    let mut theirs: BTreeMap<(String, usize), Value> = BTreeMap::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut due: Option<f64> = None;
    let mut let_go = None;
    let mut undrawn = 0usize;
    let mut glide = (f64::INFINITY, [0.0; 2], [0.0; 2]);
    for (i, l) in log.iter().enumerate() {
        let (ms, kind) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        if !matches!(
            kind,
            "part" | "count" | "draw" | "copy" | "style" | "panel" | "open" | "shot"
        ) && let Some(at) = due.take()
        {
            let scene = flat(&painted(part.as_ref(), &engine));
            compare(
                &mut parts,
                at,
                &theirs,
                &counts,
                &scene,
                part.as_ref(),
                &engine,
                &rest,
                &pictures,
            );
        }
        match kind {
            "tick" => {
                // (That the pointer leaves the window is not written down: its next step, 22 ms on, lies outside.)
                let (since, at, by) = glide;
                let inside = |k: usize| (0.0..=engine.window[k]).contains(&(at[k] + by[k]));
                if ms - since > 32.5 {
                    glide.0 = f64::INFINITY;
                    if !(inside(0) && inside(1)) {
                        part.event(&Event::Gone, &mut engine);
                    }
                }
                let moving = engine.frame_with(ms / 1000.0, &mut [part.as_mut()]);
                let_go = None;
                due = Some(ms);
                if let Some(shots) = &mut shots {
                    let rest = log[i + 1..].iter().take_while(|l| l[1] != "tick");
                    let shot = rest.filter(|l| l[1] == "shot").find_map(|l| l[2].as_str());
                    shots.frame(
                        painted(part.as_ref(), &engine),
                        &engine,
                        ms / 1000.0,
                        moving,
                        shot,
                    );
                }
            }
            "pointermove" | "pointerdown" | "pointerup" => {
                let at = [n(&l[2]), n(&l[3])];
                if kind == "pointermove" {
                    glide = (ms, at, [0, 1].map(|k| at[k] - glide.1[k]));
                }
                // (Nobody can press beyond the window, and the page takes no notice of it.)
                if kind != "pointermove" && !(0.0..=engine.window[1]).contains(&at[1]) {
                    continue;
                }
                let event = match kind {
                    "pointermove" => Event::Move(at),
                    // (The press that is handed on once the real one is let go: glass-popup.tsx's own doing.)
                    "pointerdown" if let_go == Some(at) => continue,
                    "pointerdown" => Event::Down(at),
                    _ => {
                        let_go = Some(at);
                        Event::Up(at)
                    }
                };
                part.event(&event, &mut engine);
            }
            // (A browser looks again what a pointer at rest is on once it has laid something out or drawn a picture. Where a
            // surface has opened under it that is no move: the component sees to it, and no row is highlighted.)
            "pointerenter" if [n(&l[2]), n(&l[3])] == glide.1 => {
                part.event(&Event::Move(glide.1), &mut engine);
            }
            "keydown" | "keyup" => {
                let name = l[5].as_str().or(l[2].as_str()).unwrap_or("");
                let down = kind == "keydown";
                if let Some(key) = key(name) {
                    part.event(
                        &Event::Key {
                            key,
                            down,
                            shift: false,
                        },
                        &mut engine,
                    );
                } else if down && name.chars().count() == 1 {
                    part.event(&Event::Text(name.to_owned()), &mut engine);
                }
            }
            "draw" => {
                let Some(canvas) = trace.owner[i].map(u64::from) else {
                    continue;
                };
                let id = canvases
                    .iter()
                    .find(|c| c.0 == canvas)
                    .map(|c| c.1)
                    .unwrap_or_else(|| {
                        canvases.push((canvas, SUBS));
                        SUBS
                    });
                if let Some(u) = engine.uniforms(id) {
                    draws.draw(ms, id, &l[5], &u);
                } else {
                    undrawn += 1;
                    if show && undrawn < 6 {
                        println!("{ms:.0} ms: the glass {id} is not drawn here");
                    }
                }
            }
            "open" => {
                let (canvas, opens) = (l[2].as_u64().unwrap_or(0), l[3] == true);
                let known = canvases.iter().find(|c| c.0 == canvas).map(|c| c.1);
                // (A surface that was gone comes back with a canvas of its own.)
                let id = known.unwrap_or_else(|| {
                    let id = if out { SUBS } else { PANEL };
                    canvases.push((canvas, id));
                    id
                });
                if id == PANEL {
                    out = opens;
                }
            }
            "part" => {
                let at = (l[2].as_str().unwrap_or("").to_owned(), n(&l[3]) as usize);
                theirs.insert(at, l[4].clone());
            }
            "count" => {
                let (name, count) = (l[2].as_str().unwrap_or("").to_owned(), n(&l[3]) as usize);
                counts.insert(name, count);
            }
            _ => {}
        }
    }
    draws.report();
    if undrawn > 0 {
        println!("{undrawn} draws of glass that is not there here");
    }
    parts.report();
    if let Some(shots) = &shots {
        shots.report();
    }
    let [seen, bad] = parts.sums();
    [draws.draws, draws.bad + undrawn, seen, bad]
}

/// The boxes of the rows at rest: what has one of these roles, in the page's order.
fn boxes_of(extra: &Value, list: &str, roles: &[&str]) -> Vec<Rect> {
    let all = extra[list].as_array().into_iter().flatten();
    all.filter(|r| r[1].as_str().is_some_and(|s| roles.contains(&s)))
        .map(tagged)
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn compare(
    parts: &mut Parts,
    ms: f64,
    theirs: &BTreeMap<(String, usize), Value>,
    counts: &BTreeMap<String, usize>,
    scene: &[Flat],
    part: &dyn Opens,
    engine: &Engine,
    [rest, sub_rest]: &[AtRest; 2],
    pictures: &Pictures,
) {
    // (A part that goes and comes back as it was is not written down again.)
    let of = |name: &str, i: usize| {
        let there = counts.get(name).is_none_or(|n| i < *n);
        let t = theirs.get(&(name.to_owned(), i)).filter(|_| there);
        t.unwrap_or(&Value::Null)
    };
    let o = |v: &Value| v["o"].as_f64().unwrap_or(1.0);
    let opener = part.opener();
    let host = of("host", 0);
    if let Some((p, _)) = engine.popups.get(&opener.trigger) {
        let stretch = engine
            .views
            .get(&opener.trigger)
            .map_or_else(Default::default, |v| v.stretch);
        if let Some(r) = p.anchor(stretch) {
            parts.boxes(ms, "control", rect(&host["b"]), r, BOX);
        }
    }
    // (Some stay on the page shut, without a box; and every surface is hidden for the frame on which it goes.)
    let counted = counts.get("panel").copied().unwrap_or(0) > 0;
    let boxed = counted && n(&of("panel", 0)["b"][2]) > 0.0;
    parts.unseen = if counted && !boxed {
        parts.unseen + 1
    } else {
        0
    };
    let there = boxed || parts.unseen == 1;
    let sheet = opener.sheet(engine);
    parts.hold(
        ms,
        "surface there",
        f64::from(u8::from(there)),
        f64::from(u8::from(sheet.is_some())),
        0.0,
    );
    // The label's letters and icons.
    let inside = o(of("label", 0)) * filter(of("label", 0), "opacity", 1.0) * o(host);
    let soft = filter(of("label", 0), "blur", 0.0);
    let light = filter(of("label", 0), "brightness", 1.0);
    let ink = |name: &str| {
        let id = pictures.names.iter().position(|x| x == name)? as PictureId;
        scene.iter().find(|f| f.what == What::Ink(id))
    };
    for (name, count) in [("icon", 1), ("char", 40)] {
        for i in 0..count {
            let t = of(name, i);
            if t.is_null() || t["b"][2] == 0 {
                continue;
            }
            let ours = ink(&match name {
                "icon" => "i:host".to_owned(),
                _ => format!("c:{i}"),
            });
            let clear = o(t) * inside;
            let ours_clear = ours.map_or(0.0, |f| f.how[0] * f.color[3]);
            parts.hold(ms, &format!("{name} opacity"), clear, ours_clear, CLEAR);
            if let Some(f) = ours.filter(|_| clear > 0.0) {
                parts.boxes(ms, name, rect(&t["b"]), f.at, BOX);
                let blur = filter(t, "blur", 0.0) + soft;
                parts.hold(ms, &format!("{name} blur"), blur, f.how[1], 2e-2);
                let bright = filter(t, "brightness", 1.0) * light;
                parts.hold(ms, &format!("{name} light"), bright, f.how[2], 2e-3);
                if let Some(c) = rgb(&t["k"]) {
                    parts.hold(ms, &format!("{name} colour"), c[0], f.color[0], 3e-3);
                }
            }
        }
    }
    let Some(sheet) = sheet.filter(|_| there) else {
        return;
    };
    let stands = rect(&of("panel", 0)["b"]);
    if !boxed {
        return;
    }
    parts.boxes(ms, "surface", stands, sheet, BOX);
    // The shadow: its opacity is on the element, ours in its colour.
    let t = of("shadow", 0);
    if !t.is_null() {
        // (The one a list of shadows names first lies on top.)
        // (A submenu lies on its own.)
        let cards = engine
            .views
            .range(SUBS..)
            .filter_map(|(_, v)| v.host.as_ref());
        let cards: Vec<Rect> = cards
            .map(|h| Rect::new(h.x + 1.0, h.y + 1.0, h.w - 2.0, h.h - 2.0))
            .collect();
        let ours = scene
            .iter()
            .rfind(|f| f.what == What::Shadow && !cards.contains(&f.at));
        let full = t["h"]
            .as_str()
            .and_then(|h| alpha(&Value::from(h.split(')').next().unwrap_or(""))));
        let clear = o(t) * full.unwrap_or(1.0);
        parts.hold(
            ms,
            "shadow opacity",
            clear,
            ours.map_or(0.0, |f| f.color[3]),
            CLEAR,
        );
        if let Some(f) = ours.filter(|_| clear > 0.0) {
            parts.boxes(ms, "shadow", rect(&t["b"]), f.at, BOX);
        }
    }
    // The list, by what each of its rows says: where the words lie at rest in their row, they lie in it as it moves.
    let list = of("list", 0);
    let (clear, soft, light) = (
        o(list),
        filter(list, "blur", 0.0),
        filter(list, "brightness", 1.0),
    );
    // (A list that is scaled is painted from a whole px, which is not in its box: `opener::ride`.)
    let scaled = list["s"]
        .as_str()
        .is_some_and(|s| s.split(' ').next_back() != Some("1"));
    let over = engine.popups.get(&opener.trigger);
    let over = over.map_or(0.0, |(p, _)| p.transform(&stands));
    let laid = stands.y - over + rest.list.y - rest.sheet.y;
    let drop = if scaled {
        (laid + 0.5 + 1e-6).floor() - laid
    } else {
        0.0
    };
    let dropped = |r: Rect| Rect::new(r.x, r.y + drop, r.w, r.h);
    let rows = part.rows();
    let name = |id: PictureId| pictures.names.get(id as usize).map_or("", |s| s.as_str());
    // (What is written in bold is the recording's too, by its first letter; a label of letters is as long as them all.)
    let says = |id: PictureId| {
        let s = name(id).split_once(':').map_or("", |s| s.1);
        s.split_once('\u{1}').map_or(s, |s| s.0)
    };
    let inks = |s: &str| -> Vec<&Flat> {
        let of = |f: &&Flat| matches!(f.what, What::Ink(id) if says(id) == s && !name(id).starts_with("i:"));
        scene.iter().filter(of).collect()
    };
    let hold = |parts: &mut Parts, what: &str, ours: &[&Flat], want: Rect, clear: f64| {
        // (What is chosen is written in the control too.)
        let here: Vec<&Flat> = ours
            .iter()
            .filter(|f| (f.at.middle()[1] - want.y).abs() < 12.0)
            .copied()
            .collect();
        let ours = &here;
        let shown = ours.first().map_or(0.0, |f| f.how[0]);
        parts.hold(ms, &format!("{what} opacity"), clear, shown, CLEAR);
        let Some(f) = ours.first().filter(|_| clear > 0.0) else {
            return;
        };
        let last = ours[ours.len() - 1];
        let wide = if matches!(f.what, What::Ink(id) if name(id).starts_with("b:")) {
            want.w
        } else {
            last.at.right() - f.at.x
        };
        let line = Rect::new(f.at.x, f.at.y + f.at.h / 2.0, wide, 0.0);
        parts.boxes(ms, what, want, line, BOX);
        parts.hold(ms, &format!("{what} blur"), soft, f.how[1], 2e-2);
        parts.hold(ms, &format!("{what} light"), light, f.how[2], 2e-3);
    };
    // (The rows of a submenu count as rows of its menu too.)
    let count = |name: &str| counts.get(name).copied().unwrap_or(0);
    let inner = part.inner();
    let inside: Vec<Rect> = (0..count("subitem"))
        .map(|i| rect(&of("subitem", i)["b"]))
        .collect();
    // (The field of a searched list and its names arrive like its rows.)
    let row = if count("option") > 0 {
        "option"
    } else {
        rest.row
    };
    // (What the search leaves out stays in the page without a box. What is scrolled out of the list is not painted.)
    let boxed = |name: &str, i: usize| n(&of(name, i)["b"][2]) > 0.0;
    let scrolls = usize::from(count("list") > 1);
    let window = rect(&of("list", scrolls)["b"]);
    let seen = |r: &Rect| window.h == 0.0 || r.bottom() > window.y && r.y < window.bottom();
    let own = (0..count(row)).filter(|i| {
        let searched = row == "option" && !boxed(row, *i);
        !searched && !inside.contains(&rect(&of(row, *i)["b"]))
    });
    let sub = engine.views.get(&SUBS).and_then(|v| v.host.as_ref());
    let there = f64::from(u8::from(sub.is_some()));
    parts.hold(ms, "submenu there", count("sub") as f64, there, 0.0);
    if let Some(h) = sub.filter(|_| count("sub") > 0) {
        parts.boxes(
            ms,
            "submenu",
            rect(&of("sub", 0)["b"]),
            Rect::new(h.x, h.y, h.w, h.h),
            BOX,
        );
    }
    let all = own
        .enumerate()
        .map(|(i, at)| (rest, row, [i, at], &rows, clear));
    let all = all.chain((0..inside.len()).map(|i| (sub_rest, "subitem", [i; 2], &inner, 1.0)));
    for (rest, kind, [i, at], rows, clear) in all {
        let t = of(kind, at);
        if t.is_null() || n(&t["b"][2]) == 0.0 {
            continue;
        }
        let now = rect(&t["b"]);
        let now = if kind == "subitem" { now } else { dropped(now) };
        if !seen(&now) {
            continue;
        }
        let row_clear = clear * o(t);
        let lit = scene.iter().find(|f| {
            f.what == What::Fill
                && (f.at.x - now.x).abs() < 0.5
                && (f.at.y - now.y).abs() < 0.5
                && (f.at.h - now.h).abs() < 1.0
        });
        let marked = alpha(&t["g"]).unwrap_or(0.0);
        parts.hold(
            ms,
            "highlight",
            marked * row_clear,
            lit.map_or(0.0, |f| f.color[3] * f.how[0]),
            CLEAR,
        );
        if let (Some(c), Some(f)) = (rgb(&t["g"]).filter(|_| marked > 0.0), lit) {
            for (j, name) in ["red", "green", "blue"].iter().enumerate() {
                parts.hold(ms, &format!("highlight {name}"), c[j], f.color[j], 3e-3);
            }
        }
        // By what the row says: a list that is being searched has others in these places.
        let Some(id) = rows.get(i) else {
            parts.hold(ms, "row there", 1.0, 0.0, 0.0);
            continue;
        };
        let Some((s, at, Some(row))) = rest.words.iter().find(|w| w.0 == says(*id)) else {
            continue;
        };
        let ours = inks(s);
        let want = moved(*at, rest.rows[*row], now);
        hold(parts, "row", &ours, want, row_clear);
        if let (Some(c), Some(f)) = (rgb(&t["k"]), ours.first().filter(|_| row_clear > 0.0)) {
            for (j, name) in ["red", "green", "blue"].iter().enumerate() {
                parts.hold(ms, &format!("row {name}"), c[j], f.color[j], 3e-3);
            }
        }
        let icons = rest.icons.iter().filter(|_| row_clear > 0.0);
        for at in icons.filter(|r| rest.rows[*row].has(r.middle())) {
            let want = moved(*at, rest.rows[*row], now);
            let near = |f: &&&Flat| {
                let [a, b] = [f.at.middle(), want.middle()];
                (a[0] - b[0]).hypot(a[1] - b[1]) < 4.0
            };
            let icon = |f: &&Flat| matches!(f.what, What::Ink(id) if name(id).starts_with("i:"));
            let icons: Vec<&Flat> = scene.iter().filter(icon).collect();
            let found = icons.iter().find(near).map(|f| f.at);
            // (The recording does not say when a tick goes.)
            if found.is_none() && at.x > rest.rows[*row].middle()[0] {
                continue;
            }
            parts.boxes(ms, "row icon", want, found.unwrap_or_default(), BOX);
        }
    }
    let (named, mut names) = (part.names(), Vec::new());
    if !rest.names.is_empty() {
        let all = (0..count("name")).filter(|i| boxed("name", *i));
        names.extend(all);
        let (n, ours) = (names.len() as f64, named.len() as f64);
        parts.hold(ms, "names there", n, ours, 0.0);
    }
    for (i, s) in names.iter().zip(&named) {
        let t = of("name", *i);
        if !seen(&rect(&t["b"])) {
            continue;
        }
        let at = rest.words.iter().find(|w| w.0 == *s).map(|w| w.1);
        let Some((at, from)) = at.and_then(|at| {
            let from = rest.names.iter().find(|r| r.has([at.x, at.y]))?;
            Some((at, *from))
        }) else {
            continue;
        };
        let want = moved(at, from, dropped(rect(&t["b"])));
        hold(parts, "name", &inks(s), want, clear * o(t));
    }
    if count("input") > 0 && clear > 0.0 {
        search(parts, ms, &of, &count, scene, pictures, clear);
    }
    let mut loose = rest.words.clone();
    loose.retain(|w| w.2.is_none() && !named.contains(&w.0) && rest.names.is_empty());
    for (s, at, _) in &loose {
        let ours = inks(s);
        if list["b"].is_null() || rest.list.w == 0.0 {
            continue;
        }
        let want = moved(*at, rest.list, dropped(rect(&list["b"])));
        hold(parts, "text", &ours, want, clear * part.faint(s));
    }
    // (The cut of a list: `inset(top right bottom left round …)`, in its own px.)
    if let Some(cut) = list["c"].as_str().filter(|_| clear > 0.0)
        && let Some(f) = rows
            .iter()
            .find_map(|id| scene.iter().find(|f| f.what == What::Ink(*id)))
    {
        let px: Vec<f64> = cut
            .trim_start_matches("inset(")
            .split(' ')
            .take_while(|v| *v != "round")
            .filter_map(|v| v.trim_end_matches(')').trim_end_matches("px").parse().ok())
            .collect();
        let at = |i: usize| {
            px.get(i)
                .or(px.get(i.saturating_sub(2)))
                .or(px.first())
                .copied()
                .unwrap_or(0.0)
        };
        let now = dropped(rect(&list["b"]));
        let k: Vec<f64> = list["s"]
            .as_str()
            .unwrap_or("1")
            .split(' ')
            .filter_map(|v| v.parse().ok())
            .collect();
        let (kx, ky) = (
            k.first().copied().unwrap_or(1.0),
            k.get(1).or(k.first()).copied().unwrap_or(1.0),
        );
        let want = Rect::new(
            now.x + at(3) * kx,
            now.y + at(0) * ky,
            now.w - (at(1) + at(3)) * kx,
            now.h - (at(0) + at(2)) * ky,
        );
        parts.boxes(ms, "cut", want, f.clip.unwrap_or_default(), 0.06);
    }
}

/// The field over a list, and what it does to the list's words.
fn search<'a>(
    parts: &mut Parts,
    ms: f64,
    of: &dyn Fn(&str, usize) -> &'a Value,
    count: &dyn Fn(&str) -> usize,
    scene: &[Flat],
    pictures: &Pictures,
    clear: f64,
) {
    let name = |f: &Flat| match f.what {
        What::Ink(id) => pictures.names.get(id as usize).map_or("", |s| s.as_str()),
        _ => "",
    };
    let opacity = |v: &Value| v["o"].as_f64().unwrap_or(1.0);
    let field = rect(&of("input", 0)["b"]);
    let inside = clear * opacity(of("item", 0));
    let glass = scene.iter().find(|f| name(f) == "i:glass");
    parts.hold(
        ms,
        "glass opacity",
        inside * 0.6,
        glass.map_or(0.0, |f| f.how[0] * f.color[3]),
        CLEAR,
    );
    if let Some(f) = glass.filter(|_| inside > 0.0) {
        let want = Rect::new(field.x - 26.0, field.y + 12.0, 16.0, 16.0);
        parts.boxes(ms, "glass", want, f.at, BOX);
    }
    // (What is typed, or stands there instead, is the one line in the middle of the field.)
    let line = scene
        .iter()
        .find(|f| name(f).starts_with("t:") && (f.at.middle()[1] - field.middle()[1]).abs() < 6.0);
    if let Some(f) = line.filter(|_| inside > 0.0) {
        parts.hold(ms, "field x", field.x, f.at.x, BOX);
        parts.hold(ms, "field y", field.middle()[1], f.at.middle()[1], BOX);
    }
    // The letters that stand back, run by run.
    let all: Vec<Rect> = (0..count("mute"))
        .map(|i| rect(&of("mute", i)["b"]))
        .collect();
    let mut runs: Vec<(Rect, String)> = Vec::new();
    for f in scene.iter().filter(|f| (f.color[3] - 0.6).abs() < 1e-3) {
        let Some((word, _)) = name(f).split_once('\u{1}') else {
            continue;
        };
        if line.is_some_and(|l| (l.at.y - f.at.y).abs() < 1.0) {
            continue;
        }
        match runs.last_mut() {
            Some((r, w)) if w == word && (r.right() - f.at.x).abs() < 0.1 => {
                r.w = f.at.right() - r.x;
            }
            _ => runs.push((f.at, word.to_owned())),
        }
    }
    for (r, _) in &runs {
        let off = |a: &Rect| {
            let [a, b] = [a.middle(), r.middle()];
            (a[0] - b[0]).hypot(a[1] - b[1])
        };
        let near = all.iter().copied().min_by(|a, b| off(a).total_cmp(&off(b)));
        let want = near.unwrap_or_default();
        parts.hold(ms, "faint x", want.x, r.x, BOX);
        parts.hold(ms, "faint right", want.right(), r.right(), BOX);
        // (Its letters stand in their line by whole px.)
        parts.hold(ms, "faint y", want.middle()[1] + 0.25, r.middle()[1], BOX);
    }
    parts.hold(
        ms,
        "faint there",
        f64::from(u8::from(!all.is_empty())),
        f64::from(u8::from(!runs.is_empty())),
        0.0,
    );
    let check = scene.iter().find(|f| name(f) == "i:check");
    let want = count("tick") > 0;
    let there = f64::from(u8::from(check.is_some()));
    parts.hold(ms, "tick there", f64::from(u8::from(want)), there, 0.0);
    if let Some(f) = check.filter(|f| want && f.how[0] > 0.0) {
        parts.boxes(ms, "tick", rect(&of("tick", 0)["b"]), f.at, BOX);
    }
    let t = of("empty", 0);
    let none = rect(&t["b"]);
    let ours: Vec<&Flat> = scene
        .iter()
        .filter(|f| name(f).starts_with("t:No results"))
        .collect();
    let shown = none.h > 0.0;
    parts.hold(
        ms,
        "empty opacity",
        if shown { clear * opacity(t) } else { 0.0 },
        ours.first().map_or(0.0, |f| f.how[0] * f.color[3]),
        CLEAR,
    );
    if let (true, Some(a), Some(b)) = (shown, ours.first(), ours.last()) {
        let [x, y] = none.middle();
        parts.hold(ms, "empty x", x, f64::midpoint(a.at.x, b.at.right()), BOX);
        parts.hold(ms, "empty y", y, a.at.middle()[1], BOX);
    }
}

fn painted(part: &dyn Opens, engine: &Engine) -> Scene {
    let mut scene = Scene::default();
    part.paint(engine, &mut scene);
    // (The pictures were taken without the caret of a search field.)
    scene
        .items
        .retain(|i| !matches!(i, Item::Fill(r, ..) if r.w == 1.0 && r.h > 20.0));
    scene
}

pub fn key(name: &str) -> Option<Key> {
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
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        _ => return None,
    })
}

/// Runs every recording named on the command line.
pub fn all(build: impl Fn(&Given, &mut Pictures) -> Box<dyn Opens>) {
    let show = std::env::var("SHOW").is_ok();
    let mut sum = [0; 4];
    for path in std::env::args().skip(1) {
        println!("== {}", path.rsplit(['/', '\\']).next().unwrap_or(&path));
        for (s, v) in sum.iter_mut().zip(run(&path, show, &build)) {
            *s += v;
        }
    }
    println!(
        "all: {} draws, {} bad; {} boxes and styles, {} bad",
        sum[0], sum[1], sum[2], sum[3]
    );
}
