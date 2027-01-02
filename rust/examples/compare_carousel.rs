//! Holds [`GlassCarousel`] against recordings of the original: `compare_carousel recording.json …`
//!
//! The same input at the same times, and then, on every frame: the parameters of the glass, the numbers the glass on the
//! two ends draws with, and where every moving part is and how it looks (`snap`: boxes, scales, opacities, blurs).
//! Where there are pictures beside the recording, the painted frames are held against them as well.
//! `SHOW=1` names the first differences; `WORST=…` how many of them.

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;

use std::collections::BTreeMap;
use std::rc::Rc;

use common::{Check, Trace, n};
use liquid_glass::components::carousel::{
    Bend, BendUniforms, Colors, Controls, Cursor, Fade, Glass, GlassCarousel, Options, Part, Slide,
};
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::Engine;
use liquid_glass::scene::{Group, Item, Matrix, Paint, Rect, Rgba, Scene, hex};
use liquid_glass::surface::Surface;
use serde_json::Value;

/// How far two things may be apart: a box by the 64ths of a px a browser lays out in, and what it makes of them; a
/// style by the digits it is written with.
const CLOSE: [(&str, f64); 12] = [
    ("box", 0.032),
    ("scroll", 1e-6),
    ("face scale", 1.01e-4),
    ("face opacity", 1.01e-4),
    ("face shift", 0.0101),
    ("bar", 0.02),
    ("tone", 4e-3),
    ("fill", 1e-5),
    ("opacity", 1.01e-3),
    ("drop", 0.04),
    ("rider", 5e-3),
    ("swap", 1e-4),
];

#[derive(Default)]
struct Worst {
    off: f64,
    ms: f64,
    of: String,
    theirs: f64,
    ours: f64,
    seen: usize,
    bad: usize,
}

#[derive(Default)]
struct Styles {
    all: BTreeMap<&'static str, Worst>,
    told: BTreeMap<String, (usize, f64)>,
    show: usize,
}

impl Styles {
    fn hold(&mut self, ms: f64, what: &'static str, of: &str, theirs: f64, ours: f64) {
        let most = CLOSE.iter().find(|c| c.0 == what).map_or(0.0, |c| c.1);
        let w = self.all.entry(what).or_default();
        let off = (theirs - ours).abs();
        w.seen += 1;
        if off.is_nan() || off > most {
            w.bad += 1;
            if w.bad <= self.show {
                println!("{ms:.0} ms, {what} of {of}: theirs {theirs:.4}, ours {ours:.4}");
            }
        }
        if off > w.off || w.of.is_empty() {
            (w.off, w.ms, w.of, w.theirs, w.ours) = (off, ms, of.to_owned(), theirs, ours);
        }
    }
    fn boxes(&mut self, ms: f64, what: &'static str, of: &str, theirs: &Value, ours: Rect) {
        let t = rect(theirs);
        for (side, a, b) in [
            ("left", t.x, ours.x),
            ("top", t.y, ours.y),
            ("right", t.x + t.w, ours.x + ours.w),
            ("bottom", t.y + t.h, ours.y + ours.h),
        ] {
            self.hold(ms, what, &format!("{of}, {side}"), a, b);
        }
    }
    /// What is so or not so.
    fn same(
        &mut self,
        ms: f64,
        what: &str,
        theirs: impl std::fmt::Debug,
        ours: impl std::fmt::Debug,
    ) {
        let (a, b) = (format!("{theirs:?}"), format!("{ours:?}"));
        if a != b {
            let t = self
                .told
                .entry(format!("{what}: {a}, ours {b}"))
                .or_insert((0, ms));
            t.0 += 1;
        }
    }
    fn report(&self) -> [usize; 2] {
        let mut sum = [0; 2];
        for (what, w) in &self.all {
            println!(
                "  {what:12} {:6} seen, {:4} too far; worst {:.5} at {:.0} ms, {}: theirs {:.4}, ours {:.4}",
                w.seen, w.bad, w.off, w.ms, w.of, w.theirs, w.ours
            );
            sum = [sum[0] + w.seen, sum[1] + w.bad];
        }
        for (what, (times, ms)) in &self.told {
            println!("  {what}: {times} times, first at {ms:.0} ms");
            sum[1] += times;
        }
        sum
    }
}

fn rect(v: &Value) -> Rect {
    Rect::new(n(&v[0]), n(&v[1]), n(&v[2]), n(&v[3]))
}

/// The first number in a style, or `or` where it says nothing.
fn number(v: &Value, or: f64) -> f64 {
    numbers(v.as_str().unwrap_or(""))
        .first()
        .copied()
        .unwrap_or(or)
}
fn numbers(s: &str) -> Vec<f64> {
    s.split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | 'e')))
        .filter_map(|p| p.parse().ok())
        .collect()
}

// ── The demo's slides ───────────────────────────────────────────────────────

/// `border-radius` of a box that is round all the way: as much as its box takes, once that is on whole px.
const ROUND: f64 = 9999.0;

thread_local! {
    /// The slides are being painted on the page, and not for the picture of them that the ends bend.
    static ON_PAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What the carousel paints on the page.
fn scene(c: &GlassCarousel, engine: &Engine) -> Scene {
    let mut scene = Scene::default();
    ON_PAGE.set(true);
    c.paint(engine, &mut scene);
    ON_PAGE.set(false);
    scene
}

/// The melon on the wall: what the demo shows, painted with boxes of one colour.
fn melon([w, h]: [f64; 2], [wall, table, plate]: [Rgba; 3], s: &mut Scene) {
    let pic = Rect::new(0.0, 0.0, w, h);
    let whole = Group {
        clip: Some((pic, [20.0; 4])),
        ..Group::default()
    };
    s.group(whole, |s| {
        s.fill(pic, 0.0, wall);
        let share = |x: f64| (x * 64.0).floor() / 64.0;
        let tall = share(h * 0.3);
        s.fill(Rect::new(0.0, h - tall, w, tall), 0.0, table);
        // An ellipse is a circle drawn wider, in a box that the page has on whole px.
        let (pw, ph) = (share(w * 0.72), share(h * 0.1));
        let (x, y) = (share(w * 0.14), h - share(h * 0.19) - ph);
        let whole = |v: f64| if ON_PAGE.get() { v.round() } else { v };
        let [left, top, right, bottom] = [x, y, x + pw, y + ph].map(whole);
        let wide = Group {
            matrix: Matrix([
                (right - left) / 100.0,
                0.0,
                0.0,
                (bottom - top) / 100.0,
                left,
                top,
            ]),
            ..Group::default()
        };
        s.group(wide, |s| {
            s.fill(Rect::new(0.0, 0.0, 100.0, 100.0), 50.0, plate)
        });
        let (mw, mh) = (share(w * 0.78), share(share(w * 0.78) / 2.0));
        let (left, top) = (share(w * 0.11), h - share(h * 0.24) - mh);
        for (x, bottom, color) in [
            (0.0, 0.0, 0x1F_6B_3F),
            (0.03, 0.06, 0x7D_B8_5A),
            (0.055, 0.11, 0xF7_F3_E3),
            (0.08, 0.16, 0xE0_38_3E),
        ] {
            let x = share(mw * x);
            let (w, h) = (mw - 2.0 * x, mh - share(mh * bottom));
            let at = Rect::new(left + x, top, w, h);
            s.items.push(Item::Fill(
                at,
                [0.0, 0.0, ROUND, ROUND],
                Paint::Flat(hex(color, 1.0)),
            ));
        }
        for (x, y) in [
            (0.237, 0.24),
            (0.342, 0.45),
            (0.485, 0.525),
            (0.628, 0.45),
            (0.733, 0.24),
            (0.378, 0.17),
            (0.485, 0.255),
            (0.592, 0.17),
        ] {
            let (w, h) = (share(mw * 0.03), share(mh * 0.09));
            let at = Rect::new(left + share(mw * x), top + share(mh * y), w, h);
            s.fill(at, ROUND, hex(0x1B_1B_1D, 1.0));
        }
    });
}

const WALLS: [[u32; 3]; 7] = [
    [0xF6_ED_DC, 0xEA_DC_C2, 0xFB_F7_EC],
    [0xB5_30_2F, 0x9E_28_28, 0xCC_4A_45],
    [0xCF_E5_EE, 0xB9_D5_E1, 0xE8_F3_F7],
    [0x26_26_2A, 0x1B_1B_1D, 0x3A_3A_3F],
    [0xF4_D5_8D, 0xE8_C2_6E, 0xFA_E6_B4],
    [0x0F_3D_26, 0x0B_30_1E, 0x1B_52_36],
    [0xF7_CF_CB, 0xEF_BA_B5, 0xFB_E3_E0],
];
/// Under each picture: its name and a line, as tall as the page lays them out.
const WORDS: f64 = 32.09375;

fn slides() -> Vec<Slide> {
    WALLS
        .iter()
        .map(|wall| {
            let colors = wall.map(|c| hex(c, 1.0));
            Slide {
                paint: Rc::new(move |[w, h], s| melon([w, h - 12.0 - WORDS], colors, s)),
                tall: Rc::new(|w| w + 12.0 + WORDS),
            }
        })
        .collect()
}

/// The carousel the recording was made of: its name says which.
fn build(name: &str, first: &Value, stage: [f64; 3]) -> GlassCarousel {
    let root = rect(&first["root"]);
    let vertical = name.starts_with("v-");
    let mut o = if vertical {
        Options::column()
    } else {
        Options::row()
    };
    if vertical {
        o.slide = Rc::new(|[w, h]| (0.6 * h).min(308.0).min(w - 52.0));
        o.height = root.h;
    }
    o.page = 2;
    o.interval = Some(3.0);
    o.bend = Some(Bend::default());
    o.loops = name.contains("loop");
    o.drag_free = name.starts_with("free");
    o.skip_snaps = name.starts_with("skip");
    if name.contains("fade") || name.contains("flat") {
        o = o.fading();
    }
    if name.contains("flat") {
        o.bend = None;
    }
    if name.contains("edge") {
        o.fade = Some(Fade {
            edge: Rc::new(|_| 90.0),
            blur: 0.0,
        });
    }
    if name.starts_with("h-play") || name.starts_with("d-") {
        o.controls = Controls::Written {
            parts: vec![Part::Play, Part::Pill],
            middle: true,
            before: false,
        };
    }
    o.surface = match name {
        n if n.contains("frosted") => Some(Surface::Frosted),
        n if n.contains("liquid") => Some(Surface::Liquid),
        _ => None,
    };
    if name.contains("own") {
        o.controls = Controls::Written {
            parts: vec![Part::Play, Part::Pill, Part::Previous, Part::Next],
            middle: false,
            before: false,
        };
        let red = Glass::tinted(Colors::new(hex(0xb5_30_2f, 1.0), [1.0; 4]));
        let tint = |t| Glass {
            tint: Some(t),
            ..Glass::default()
        };
        (o.play, o.dots, o.previous, o.next) = (red, tint(0.2), tint(0.9), red);
    }
    let mut c = GlassCarousel::new(1, o, slides());
    (c.at, c.width, c.page) = ([root.x, root.y], root.w, stage);
    c
}

const ROLES: [Part; 5] = [
    Part::Play,
    Part::Pill,
    Part::Previous,
    Part::Next,
    Part::Next,
];

/// One frame as the page shows it, against ours.
fn hold(s: &mut Styles, ms: f64, o: &Value, c: &GlassCarousel, engine: &Engine) {
    let vertical = c.options.vertical;
    s.same(ms, "page", n(&o["page"]) as usize, c.page());
    s.same(ms, "playing", o["playing"] == true, c.playing());
    s.same(ms, "paused", o["paused"] == true, c.paused());
    s.same(
        ms,
        "progress",
        o["progress"].as_str().unwrap_or(""),
        format!("{:.4}", c.progress()),
    );
    let cursor = match c.cursor() {
        Cursor::Default => "auto",
        Cursor::Pointer => "pointer",
        Cursor::Grab => "grab",
        Cursor::Grabbing => "grabbing",
    };
    if matches!(c.cursor(), Cursor::Grab | Cursor::Grabbing) {
        s.same(ms, "cursor", o["cursor"].as_str().unwrap_or(""), cursor);
    }
    s.boxes(ms, "box", "root", &o["root"], c.rect());
    s.boxes(ms, "box", "window", &o["vp"], c.window());
    let [at, most] = c.scroll();
    let way = usize::from(vertical);
    s.hold(ms, "scroll", "the row", n(&o["sl"][way]), at);
    s.hold(ms, "scroll", "the end", n(&o["max"][way]), most);
    for (i, it) in o["items"].as_array().into_iter().flatten().enumerate() {
        let Some((at, scale, opacity, slid)) = c.slide(i) else {
            s.same(ms, "a slide", i, "none");
            continue;
        };
        let of = format!("slide {i}");
        s.boxes(ms, "box", &of, it, at);
        s.hold(ms, "face scale", &of, number(&it[4], 1.0), scale);
        s.hold(ms, "face opacity", &of, number(&it[5], 1.0), opacity);
        let moved = numbers(it[6].as_str().unwrap_or(""));
        let moved = if vertical {
            moved.get(1)
        } else {
            moved.first()
        };
        s.hold(ms, "face shift", &of, moved.copied().unwrap_or(0.0), slid);
    }
    // (Controls that nobody sees yet have not been put where they will come from.)
    let unseen = |i: usize| o["arrive"][i][1] == "0";
    let dots = o["dots"].as_array().filter(|_| !unseen(0));
    for (i, d) in dots.into_iter().flatten().enumerate() {
        let (Some((bar, tone, fill)), Some(button)) = (c.bar(i), c.part(Part::Dot(i))) else {
            s.same(ms, "a dot", i, "none");
            continue;
        };
        let of = format!("dot {i}");
        s.boxes(ms, "box", &of, &d[0], button);
        s.boxes(ms, "bar", &of, &d[1], bar);
        let alpha = numbers(d[4].as_str().unwrap_or(""));
        s.hold(ms, "tone", &of, alpha.last().copied().unwrap_or(1.0), tone);
        let m = numbers(d[5].as_str().unwrap_or(""));
        if let (Some(x), Some(y)) = (m.first(), m.get(3)) {
            s.hold(ms, "fill", &of, if vertical { *y } else { *x }, fill);
        }
    }
    for (i, h) in o["hosts"].as_array().into_iter().flatten().enumerate() {
        let Some(part) = ROLES.get(i).filter(|_| !unseen(usize::from(i > 1))) else {
            continue;
        };
        let id = 1 + i as u32;
        let Some(view) = engine.views.get(&id) else {
            if h["vis"] == "visible" {
                s.same(ms, "a view", part, "none");
            }
            continue;
        };
        let of = format!("host {i}");
        let (Some(host), true) = (view.host, h["vis"] == "visible") else {
            continue;
        };
        let (wide, tall) = (view.wide.unwrap_or(host.w), view.tall.unwrap_or(host.h));
        let m = host.middle();
        let rest = Rect::new(m[0] - wide / 2.0, m[1] - tall / 2.0, wide, tall);
        let c0 = view.carried();
        let (w, hh) = (rest.w * c0.sx, rest.h * c0.sy);
        let now = Rect::new(m[0] + c0.x - w / 2.0, m[1] + c0.y - hh / 2.0, w, hh);
        // (The twin's box is written at the end of a frame: its glass is a frame behind it.)
        let twin = c.twin().filter(|_| i == 4);
        let now = twin.unwrap_or(now);
        let whole = twin.map_or([host.w, host.h], |t| [t.w.round(), t.h.round()]);
        s.boxes(ms, "box", &of, &h["at"], now);
        s.same(
            ms,
            "size in whole px",
            [n(&h["size"][0]), n(&h["size"][1])],
            whole,
        );
        s.hold(
            ms,
            "opacity",
            &of,
            n(&h["op"]),
            c.opacity(*part, i == 4, engine),
        );
        // (Nobody sees what the droplet is like before the controls begin to come.)
        if n(&h["op"]) == 0.0 && c.opacity(*part, i == 4, engine) == 0.0 {
            continue;
        }
        let drop = &h["drop"];
        let ours = c.rider(i == 4, engine);
        if matches!(i, 1 | 4) && drop.is_null() != ours.is_none() {
            s.same(ms, "a droplet", !drop.is_null(), ours.is_some());
        }
        if let (false, Some((at, [focus, scale, blur]))) = (drop.is_null(), ours) {
            s.boxes(ms, "drop", &of, &drop[0], at);
            s.hold(
                ms,
                "rider",
                &format!("{of}, opacity"),
                number(&drop[3], 1.0),
                focus,
            );
            s.hold(
                ms,
                "rider",
                &format!("{of}, scale"),
                number(&drop[4], 1.0),
                scale,
            );
            s.hold(
                ms,
                "rider",
                &format!("{of}, blur"),
                number(&drop[5], 0.0),
                blur,
            );
        }
        if i == 0 && !h["swap"].is_null() {
            let (w, g) = (&h["swap"], c.swapping(engine));
            s.hold(ms, "swap", "opacity", number(&w[0], 1.0), g.opacity);
            s.hold(ms, "swap", "blur", number(&w[1], 0.0), g.blur);
            let m = numbers(w[2].as_str().unwrap_or(""));
            s.hold(
                ms,
                "swap",
                "down",
                m.get(5).copied().unwrap_or(0.0),
                g.matrix.0[5],
            );
        }
    }
    if let (Some(ends), Some(all)) = (c.ends(), o["cv"].as_array()) {
        let frame = rect(&o["frame"]);
        for (i, (e, t)) in ends.iter().zip(all).enumerate() {
            let of = format!("canvas {i}");
            s.hold(ms, "box", &of, number(&t[0], 0.0) + frame.x, e.at[0]);
            s.hold(ms, "box", &of, number(&t[1], 0.0) + frame.y, e.at[1]);
            s.hold(ms, "box", &of, n(&t[2]), e.size[0]);
            s.hold(ms, "box", &of, n(&t[3]), e.size[1]);
        }
    }
}

/// The worst difference of each number the ends' shader is handed.
#[derive(Default)]
struct Ends {
    worst: BTreeMap<String, (f64, f64, f64, f64)>,
    draws: usize,
    bad: usize,
    show: usize,
}

impl Ends {
    fn draw(&mut self, ms: f64, t: &Value, u: &BendUniforms) {
        self.draws += 1;
        let ours: [(&str, Vec<f32>); 16] = [
            ("uOrigin", u.origin.to_vec()),
            ("uWindow", u.window.to_vec()),
            ("uAtlas", u.atlas.to_vec()),
            ("uCell", u.cell.to_vec()),
            ("uRatio", vec![u.ratio]),
            ("uCanvas", vec![u.canvas]),
            ("uDepth", vec![u.depth]),
            ("uMeet", vec![u.meet]),
            ("uPush", vec![u.push]),
            ("uReach", vec![u.reach]),
            ("uSwell", vec![u.swell]),
            ("uSwellReach", vec![u.swell_reach]),
            ("uBow", vec![u.bow]),
            ("uCols", vec![u.cols]),
            ("uSplit", vec![u.split]),
            ("uTurn", vec![u.turn]),
        ];
        let mut off = String::new();
        let mut hold = |k: &str, a: f64, b: f64| {
            let d = (a - b).abs() / a.abs().max(b.abs()).max(1.0);
            let w = self.worst.entry(k.to_owned()).or_default();
            if d > w.0 {
                *w = (d, ms, a, b);
            }
            if d > common::SAME {
                off += &format!(" {k}:{a:.4}/{b:.4}");
            }
        };
        for (k, v) in &ours {
            for (i, b) in v.iter().enumerate() {
                if t.get(*k).is_some() {
                    hold(k, n(&t[*k][i]), f64::from(*b));
                }
            }
        }
        // (Only so many of them are read. What never changes is not in every recording.)
        let count = t
            .get("uCount")
            .map_or(u.count as usize, |c| n(&c[0]) as usize);
        hold("uCount", count as f64, f64::from(u.count));
        for i in 0..count.min(u.boxes.len()) {
            for j in 0..4 {
                hold(
                    &format!("uBox[{i}].{j}"),
                    n(&t[format!("uBox[{i}]")][j]),
                    f64::from(u.boxes[i][j]),
                );
            }
            for j in 0..2 {
                hold(
                    &format!("uLook[{i}].{j}"),
                    n(&t[format!("uLook[{i}]")][j]),
                    f64::from(u.look[i][j]),
                );
            }
        }
        if !off.is_empty() {
            self.bad += 1;
            if self.bad <= self.show {
                println!("{ms:.0} ms, an end:{off}");
            }
        }
    }
    fn report(&self) {
        println!(
            "{} draws of the ends, {} with a number off by more than {}",
            self.draws,
            self.bad,
            common::SAME
        );
        let mut all: Vec<_> = self
            .worst
            .iter()
            .filter(|(_, v)| v.0 > common::SAME / 10.0)
            .collect();
        all.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
        for (k, v) in all.iter().take(8) {
            println!(
                "  {k:16} off {:.6} at {:.0} ms: theirs {:.5}, ours {:.5}",
                v.0, v.1, v.2, v.3
            );
        }
    }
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

/// How long the recorder holds the clock before it begins (ms).
const HELD: f64 = 900.0;

fn play(path: &str, show: usize) -> [usize; 6] {
    let trace = Trace::load(path);
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let log = trace.log();
    let snaps: Vec<&Value> = log.iter().filter(|l| l[1] == "snap").collect();
    let Some(first) = snaps.first() else {
        println!("nothing of a carousel in it");
        return [0; 6];
    };
    let dpr = n(&trace.told["dpr"]);
    let stage = [0, 1, 2].map(|i| n(&trace.told["stage"][i]));
    let mut c = build(name, &first[2], stage);
    let mut engine = Engine::default();
    engine.dpr = dpr;
    engine.window = [n(&trace.told["view"][0]), n(&trace.told["view"][1])];
    engine.still = trace.told["still"] == true;
    // When the controls begin to come: the frame before the first one that has them on their way.
    // (With reduced motion they only fade in.)
    let fades = first[2]["hosts"][0]["op"] == 0;
    let arrives = |s: &Value| fades || s["arrive"].as_array().is_some_and(|a| !a.is_empty());
    let comes = arrives(&first[2]).then(|| {
        let moved = snaps.iter().find(|l| {
            let a = &l[2]["arrive"][0];
            if a.is_null() {
                return n(&l[2]["hosts"][0]["op"]) > 0.0;
            }
            a[1].as_str()
                .is_some_and(|o| !o.is_empty() && number(&a[1], 0.0) > 0.0)
                || a[3].as_str().is_some_and(|o| o != "0")
        });
        moved.map_or(f64::MAX, |l| n(&l[0]))
    });
    c.held_back = comes.is_some();
    // (What lies under the pointer as the recording begins swells once its glass is there: after the first frame, where that
    // is the frame that makes its programs, and its canvases have no size yet.)
    let cold = log
        .iter()
        .skip_while(|l| l[1] != "tick")
        .skip(1)
        .take_while(|l| l[1] != "tick")
        .any(|l| l[1] == "draw" && l[5]["uSize"][0] == 0);
    let begins = if cold {
        n(&log[0][0])
    } else {
        f64::NEG_INFINITY
    };
    let mut early: Vec<&Value> = Vec::new();
    if comes.is_none() {
        c.arrived();
    }
    let start = n(&log[0][0]);
    let step = |c: &mut GlassCarousel, engine: &mut Engine, ms: f64| {
        engine.frame_with(ms / 1e3, &mut [c as &mut dyn Component])
    };
    // (How long the page had stood still before a recording: how old the pictures of the surroundings are as it begins.)
    let held = trace.told["held"].as_f64().unwrap_or(HELD);
    let mut shots = pixels::Shots::beside(path, dpr);
    if let Some(s) = &mut shots {
        s.bare = false;
        // The carousel's own box, and where its row reaches past it.
        let of = |v: &Value| Rect::new(n(&v[0]), n(&v[1]), n(&v[2]), n(&v[3]));
        s.around = ["root", "frame"]
            .map(|k| of(&first[2][k]).grown(20.0))
            .to_vec();
    }
    for i in (1..200).rev() {
        // (The page has seen them before its first frame.)
        let first = log
            .iter()
            .find(|l| l[1] == "tick")
            .map_or(start, |l| n(&l[0]));
        if i == 1 && comes.is_some_and(|t| t <= first) {
            c.held_back = false;
        }
        // (The glass last pictured its surroundings as the recorder began to hold the clock: it then let the page stand for
        // `HELD`, which is less than such a picture is kept for while something moves.)
        if i == 40 && comes.is_none() {
            for view in engine.views.values_mut() {
                view.read = view.read.wrapping_add(1);
            }
        }
        let back = f64::from(i);
        // (One that arrives has been put on the page as the clock stood still.)
        let ms = match i {
            _ if comes.is_some() => start - back * 1e-4,
            ..20 => start - back * 11.0,
            20..=40 => start - held - back * 0.1,
            _ => start - held - back * 11.0,
        };
        let moving = step(&mut c, &mut engine, ms);
        // (One whose controls are still to rise has pictured what is around them already, from where they rest.)
        let seen = if comes.is_some() {
            !engine.still && i == 2
        } else {
            i < 120
        };
        if let Some(s) = shots.as_mut().filter(|_| seen) {
            s.frame(scene(&c, &engine), &engine, ms / 1e3, moving, None);
        }
    }
    let mut glass = Check::default();
    glass.show = show > 0;
    let (mut styles, mut ends) = (
        Styles {
            show,
            ..Styles::default()
        },
        Ends {
            show,
            ..Ends::default()
        },
    );
    // The canvases of the hosts, by the order they have on the page.
    let order: Vec<u64> = snaps
        .iter()
        .max_by_key(|l| l[2]["hosts"].as_array().map_or(0, Vec::len))
        .and_then(|l| l[2]["hosts"].as_array())
        .into_iter()
        .flatten()
        .map(|h| h["id"].as_u64().unwrap_or(u64::MAX))
        .collect();
    let mut shown = first[2].clone();
    let mut side = 0;
    // (Within a frame the ends may be drawn twice, before and after the row has written where it is: the last is seen.)
    let mut last: [Option<&Value>; 2] = [None; 2];
    let mut framed = None;
    for (i, l) in log.iter().enumerate() {
        let (ms, kind) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        if !matches!(
            kind,
            "draw" | "copy" | "pick" | "snap" | "scroll" | "scrollend" | "shot"
        ) && let Some(at) = framed.take()
        {
            hold(&mut styles, at, &shown, &c, &engine);
            if let Some(all) = c.ends() {
                for (t, e) in last.iter_mut().zip(&all) {
                    if let Some(t) = t.take() {
                        ends.draw(at, t, &e.uniforms);
                    }
                }
            }
        }
        let at = [n(&l[2]), n(&l[3])];
        c.at_time(ms / 1e3);
        // The first events come before the first frame: see `early`.
        let kind = if ms <= begins && kind == "pointermove" {
            engine.pointer(at);
            early.push(l);
            ""
        } else {
            kind
        };
        match kind {
            "tick" => {
                let next = log[i + 1..].iter().find(|l| l[1] == "tick");
                let late = c.held_back;
                if comes.is_some_and(|t| next.is_none_or(|l| n(&l[0]) >= t)) {
                    c.held_back = false;
                }
                let moving = step(&mut c, &mut engine, ms);
                if late && !c.held_back {
                    // (The original's engine was awake on that frame: it had just made the glass's programs.)
                    engine.last = Some(ms / 1e3);
                }
                for l in early.drain(..) {
                    c.event(&Event::Move([n(&l[2]), n(&l[3])]), &mut engine);
                    c.restyle(ms / 1e3, engine.still);
                }
                side = 0;
                framed = Some(ms);
                if let Some(s) = &mut shots {
                    let shot = log[i + 1..]
                        .iter()
                        .take_while(|l| l[1] != "tick")
                        .find(|l| l[1] == "shot")
                        .and_then(|l| l[2].as_str());
                    s.frame(scene(&c, &engine), &engine, ms / 1e3, moving, shot);
                }
            }
            "snap" => shown = l[2].clone(),
            "pointermove" | "pointerdown" | "pointerup" | "keydown" | "keyup" => {
                let down = kind == "keydown";
                let event = match kind {
                    "pointermove" => Event::Move(at),
                    "pointerdown" => Event::Down(at),
                    "pointerup" => Event::Up(at),
                    _ => match key(l[5].as_str().unwrap_or("")) {
                        Some(key) => Event::Key {
                            key,
                            down,
                            shift: false,
                        },
                        None => continue,
                    },
                };
                c.event(&event, &mut engine);
                // (The recorder holds the clock, and asks for the page's animations before it moves it on.)
                c.restyle(ms / 1e3, engine.still);
            }
            "draw" if l[5].get("uBox[0]").is_some() => {
                last[side % 2] = Some(&l[5]);
                side += 1;
            }
            "draw" => {
                let of = trace.owner[i].and_then(|o| order.iter().position(|x| *x == u64::from(o)));
                let Some(of) = of else { continue };
                if let Some(u) = engine.uniforms(1 + of as u32) {
                    glass.draw(ms, of as u32, &l[5], &u);
                }
            }
            _ => {}
        }
    }
    if let Some(at) = framed.take() {
        hold(&mut styles, at, &shown, &c, &engine);
    }
    glass.report();
    ends.report();
    let [seen, bad] = styles.report();
    if let Some(s) = &shots {
        s.report();
    }
    [glass.draws, glass.bad, ends.draws, ends.bad, seen, bad]
}

/// The layout at rest, for every size and make of a list (`--layout list.json`).
fn layouts(path: &str, show: usize) {
    let all: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the list")).expect("JSON");
    let mut s = Styles {
        show,
        ..Styles::default()
    };
    for (i, l) in all.as_array().into_iter().flatten().enumerate() {
        let (o, r) = (&l["o"], &l["r"]);
        let vertical = o["vertical"] == true;
        let name = if vertical { "v-" } else { "h-" };
        let mut c = build(name, r, [0.5; 3]);
        if let Some(count) = o["slides"].as_u64() {
            c.set_slides(slides().into_iter().take(count as usize).collect());
        }
        if o["controls"] == "demo" {
            c.options.controls = Controls::Written {
                parts: vec![Part::Play, Part::Pill],
                middle: true,
                before: false,
            };
        }
        let ends = &o["ends"];
        if ends["bend"] == false {
            c.options.bend = None;
        }
        if ends["fade"] == true {
            c.options = c.options.fading();
        } else if let Some(blur) = ends["fade"]["blur"].as_f64() {
            c.options.fade = Some(Fade {
                edge: Rc::new(|[w, _]| 0.3 * w),
                blur,
            });
        }
        // (They were measured while the controls were still on their way.)
        c.held_back = true;
        let mut engine = Engine::default();
        engine.dpr = 2.0;
        engine.window = [1200.0, 900.0];
        for k in 0..60 {
            engine.frame_with(f64::from(k) * 0.011, &mut [&mut c as &mut dyn Component]);
        }
        let of = |what: &str| format!("{what} of {i} {o}");
        s.boxes(0.0, "box", &of("root"), &r["root"], c.rect());
        s.boxes(0.0, "box", &of("window"), &r["vp"], c.window());
        s.boxes(0.0, "box", &of("frame"), &r["frame"], c.frame());
        let way = usize::from(vertical);
        let [at, most] = c.scroll();
        s.hold(0.0, "scroll", &of("the row"), n(&r["sl"][way]), at);
        s.hold(0.0, "scroll", &of("the end"), n(&r["max"][way]), most);
        for (k, it) in r["items"].as_array().into_iter().flatten().enumerate() {
            let at = c.slide(k).map_or(Rect::default(), |s| s.0);
            s.boxes(0.0, "box", &of(&format!("slide {k}")), it, at);
        }
        let ends = c.ends();
        let count = r["cv"].as_array().map_or(0, Vec::len);
        s.same(
            0.0,
            &of("ends"),
            count,
            ends.as_ref().map_or(0, |e| e.len()),
        );
        for (k, (e, t)) in ends
            .iter()
            .flatten()
            .zip(r["cv"].as_array().into_iter().flatten())
            .enumerate()
        {
            let (frame, what) = (c.frame(), of(&format!("canvas {k}")));
            s.hold(0.0, "box", &what, number(&t[0], 0.0), e.at[0] - frame.x);
            s.hold(0.0, "box", &what, number(&t[1], 0.0), e.at[1] - frame.y);
            s.hold(0.0, "box", &what, n(&t[2]), e.size[0]);
            s.hold(0.0, "box", &what, n(&t[3]), e.size[1]);
        }
        // (The controls were caught on their way up: their own way is not looked at here.)
        let mut up = 0.0;
        for (k, h) in r["hosts"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .take(4)
        {
            let Some(at) = c.part(ROLES[k]) else {
                s.same(0.0, &of("a control"), k, "none");
                continue;
            };
            let mut t = rect(h);
            up = t.y - at.y;
            t.y = at.y;
            let t = serde_json::json!([t.x, t.y, t.w, t.h]);
            s.boxes(0.0, "box", &of(&format!("control {k}")), &t, at);
            s.same(
                0.0,
                &of("a control is too low"),
                false,
                !(-3.0..=40.1).contains(&up),
            );
        }
        for (k, d) in r["dots"].as_array().into_iter().flatten().enumerate() {
            let (Some((bar, ..)), Some(button)) = (c.bar(k), c.part(Part::Dot(k))) else {
                s.same(0.0, &of("a dot"), k, "none");
                continue;
            };
            for (what, t, ours) in [("dot", &d[0], button), ("bar", &d[1], bar)] {
                let mut t = rect(t);
                t.y = ours.y + (t.y - ours.y) - up;
                if (t.y - ours.y).abs() < 1.0 && !vertical {
                    t.y = ours.y;
                }
                let t = serde_json::json!([t.x, t.y, t.w, t.h]);
                s.boxes(0.0, "box", &of(&format!("{what} {k}")), &t, ours);
            }
        }
    }
    s.report();
}

fn main() {
    let show = std::env::var("SHOW")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut sum = [0; 6];
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().is_some_and(|a| a == "--layout") {
        for path in args.skip(1) {
            layouts(&path, show);
        }
        return;
    }
    for path in args {
        println!("== {path}");
        for (s, v) in sum.iter_mut().zip(play(&path, show)) {
            *s += v;
        }
    }
    let [a, b, c, d, e, f] = sum;
    println!(
        "all: {a} draws of glass, {b} off; {c} of the ends, {d} off; {e} numbers of the page, {f} off"
    );
}
