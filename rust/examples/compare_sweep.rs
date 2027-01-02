//! Checks the sweep against recordings of the original website: the same calls and events at the same times, and for
//! every frame the parameters of every shader, the particles, where the old page is cut, and what becomes of what was
//! pressed.
//!
//! `cargo run --example compare_sweep -- recording.json …`. A recording is `{told, log}`: `told` is what `sweepPage` was called
//! with and the page it was called on, `log` a list of `[ms, kind, …]` in order, with the kinds `gl` (a draw: its program,
//! uniforms, dots and, where they were asked for, its textures and pixels), `late` (the styles at the end of a frame), `vt`,
//! `ready`, `done`, `failed`, `changed`, `input`, `press`, `lift` and `along`. With pictures recorded beside it (a folder of the
//! recording's name) the frames that have them are drawn too, and compared pixel by pixel.

#[path = "common/gpu.rs"]
mod gpu;

use std::collections::BTreeMap;

use gpu::{Gpu, load, save};
use liquid_glass::components::gather::FieldUniforms;
use liquid_glass::components::sweep::model::Tuned;
use liquid_glass::components::sweep::{
    Control, Cosine, Look, Numbers, Picture, Place, Side, Sweep, sweep_from,
};
use liquid_glass::components::{Component as _, Event};
use liquid_glass::engine::Engine;
use liquid_glass::painter::{Frame, Painter};
use liquid_glass::scene::{Item, Owner, Rect, Scene};
use serde_json::Value;

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}
fn many<const N: usize>(v: &Value) -> [f64; N] {
    std::array::from_fn(|i| n(&v[i]))
}
fn rect(v: &Value) -> Rect {
    let [x, y, w, h] = many(v);
    Rect::new(x, y, w, h)
}

fn side(v: &Value) -> Option<Side> {
    Some(match v.as_str()? {
        "top" => Side::Top,
        "bottom" => Side::Bottom,
        "left" => Side::Left,
        "right" => Side::Right,
        _ => Side::Center,
    })
}

fn colors(v: &Value) -> Vec<[f64; 3]> {
    let hex = |v: &Value| {
        let n =
            u32::from_str_radix(v.as_str().unwrap_or("").trim_start_matches('#'), 16).unwrap_or(0);
        [n >> 16, n >> 8 & 255, n & 255].map(|v| f64::from(v) / 255.0)
    };
    v.as_array().into_iter().flatten().map(hex).collect()
}

/// A name of the original (`rimWidth`) as it is here (`rim_width`).
fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// Numbers of the original, as JSON, over these.
fn over(numbers: &mut Numbers, told: &Value) {
    macro_rules! take {
        ($to:expr, $key:expr, $v:expr; $($name:ident)*) => {
            match $key { $(stringify!($name) => $to.$name = $v.into(),)* other => panic!("no number {other}") }
        };
    }
    for (key, v) in told.as_object().into_iter().flatten() {
        match key.as_str() {
            "look" => numbers.look = if v == "band" { Look::Band } else { Look::Wave },
            "from" => numbers.from = side(v).unwrap(),
            "colors" => numbers.colors = colors(v),
            "palette" => {
                let [a, b, c, d] = ["a", "b", "c", "d"].map(|k| many(&v[k]));
                numbers.palette = Cosine { a, b, c, d };
            }
            // (A browser's spare time.)
            "warm" => {}
            "wave" => {
                let mut wave = Tuned::NONE;
                for (key, v) in v.as_object().into_iter().flatten() {
                    // (Not a name of the original's, which passes it over: its own are `easeX1` to `easeY2`.)
                    if key == "easing" {
                        continue;
                    }
                    if let Some(i) = ["easeX1", "easeY1", "easeX2", "easeY2"]
                        .iter()
                        .position(|k| k == key)
                    {
                        wave.easing.get_or_insert([0.22, 1.0, 0.36, 1.0])[i] = n(v);
                        continue;
                    }
                    take!(wave, snake(key).as_str(), Some(n(v)); swell blur amplitude travel particle_count particle_size anticipation pull inhale strength rim_width);
                }
                numbers.wave = wave;
            }
            other => take!(numbers, snake(other).as_str(), n(v);
                let_go edge tones soft dusk wake line dots linger drag drag_curve drag_haze gather hold strike sink beat snap ripple
                ripple_run release run ramp peek tight curve alpha brightness dim swell),
        }
    }
}

/// The points of a CSS `polygon()`.
fn polygon(css: &str) -> Vec<[f64; 2]> {
    let inside = css
        .trim_start_matches("polygon(")
        .trim_end_matches(')')
        .trim_start_matches("evenodd,");
    inside
        .split(',')
        .map(|p| {
            let mut at = p
                .split_whitespace()
                .map(|v| v.trim_end_matches("px").parse().unwrap_or(f64::NAN));
            [at.next().unwrap_or(f64::NAN), at.next().unwrap_or(f64::NAN)]
        })
        .collect()
}

/// A difference up to this is the rounding of 32-bit numbers on the way to the GPU.
const SAME: f64 = 2e-4;

/// The worst difference of everything that is compared, and how often.
#[derive(Default)]
struct Check {
    worst: BTreeMap<String, (f64, f64, f64, f64)>,
    many: usize,
    off: usize,
    told: usize,
}

impl Check {
    fn number(&mut self, ms: f64, name: &str, theirs: f64, ours: f64, allowed: f64) {
        self.many += 1;
        let d = (theirs - ours).abs() / theirs.abs().max(ours.abs()).max(1.0);
        let d = if d.is_nan() { f64::INFINITY } else { d };
        let worst = self
            .worst
            .entry(name.to_owned())
            .or_insert((-1.0, 0.0, 0.0, 0.0));
        if d > worst.0 {
            *worst = (d, ms, theirs, ours);
        }
        if d > allowed {
            self.off += 1;
            if self.told < 12 {
                self.told += 1;
                println!("   {ms:.0} ms {name}: theirs {theirs:.6}, ours {ours:.6}");
            }
        }
    }
    fn same(&mut self, ms: f64, name: &str, theirs: bool, ours: bool) {
        self.number(
            ms,
            name,
            f64::from(u8::from(theirs)),
            f64::from(u8::from(ours)),
            0.0,
        );
    }
    fn uniforms(&mut self, ms: f64, kind: &str, theirs: &Value, ours: &BTreeMap<String, Vec<f32>>) {
        for (name, v) in theirs.as_object().into_iter().flatten() {
            if matches!(name.as_str(), "uC0" | "uC1" | "uC2" | "uC3") && kind == "main" {
                continue;
            }
            let Some(mine) = ours.get(name) else {
                // (A sampler, or `uLive`: the wave is always drawn with a front.)
                assert!(
                    ["uR0", "uR1", "uR2", "uLive", "uT", "uPage"].contains(&name.as_str()),
                    "{kind}: {name}"
                );
                continue;
            };
            for (i, v) in v.as_array().into_iter().flatten().enumerate() {
                self.number(
                    ms,
                    &format!("{kind} {name}.{i}"),
                    n(v),
                    f64::from(mine[i]),
                    SAME,
                );
            }
        }
    }
}

macro_rules! named {
    ($u:expr; $($name:ident)*) => {{
        let mut out = BTreeMap::new();
        $(out.insert(stringify!($name).to_owned(), bytemuck::cast_slice::<_, f32>(std::slice::from_ref(&$u.$name)).to_vec());)*
        out
    }};
}

fn listed(out: &mut BTreeMap<String, Vec<f32>>, name: &str, size: usize) {
    let all = out.remove(name).unwrap_or_default();
    for (i, v) in all.chunks(size).enumerate() {
        out.insert(format!("{name}[{i}]"), v.to_vec());
    }
}

fn field(u: &FieldUniforms) -> BTreeMap<String, Vec<f32>> {
    named!(u; uKeep uWave uRes uO uLean uDpr uSpan uReach uScale uGather uHaze uFront uWidth uRing uSplit uKeepR uKeepSoft)
}

struct Replay {
    engine: Engine,
    sweep: Sweep,
    told: Value,
    control: Control,
    called: bool,
    now: f64,
    /// The slide: how far along it is, and whether it is held.
    slide: Option<(f64, bool)>,
    check: Check,
    frames: BTreeMap<&'static str, usize>,
    seen: Option<Seen>,
    /// The page leaned on the frame before.
    leans: bool,
}

impl Replay {
    fn new(data: &Value) -> Self {
        let told = data["told"].clone();
        let mut engine = Engine::default();
        engine.window = many(&told["win"]);
        engine.dpr = n(&told["dpr"]);
        let mut sweep = Sweep::default();
        over(&mut sweep.numbers, &told["sweep"]);
        assert_eq!(
            sweep.numbers,
            Numbers::default(),
            "the original's own numbers"
        );
        // (`Math.random()` and the clock of the original's band, which began when it was made.)
        let mut log = data["log"].as_array().into_iter().flatten();
        if let Some(first) = log.find(|e| e[1] == "gl" && e[2]["k"] == "band") {
            let u = &first[2]["u"];
            sweep.hue = n(&u["uHue"][0]);
            sweep.born = Some(n(&first[0]) / 1000.0 - n(&u["uTime"][0]));
        }
        let place = |v: &Value, radius: &Value| Place {
            at: rect(v),
            radius: n(radius),
        };
        let some = |v: &Value| (!v.is_null()).then(|| place(&v[0], &v[1]));
        let control = Control {
            place: place(&told["keep"], &told["radius"]),
            slide: told["slide"] == true,
            thumb: some(&told["thumb"]),
            room: some(&told["room"]).map(|it| (it, n(&told["room"][2]))),
        };
        Self {
            engine,
            sweep,
            control,
            called: false,
            now: 0.0,
            slide: told["pulls"].is_array().then_some((0.0, false)),
            check: Check::default(),
            frames: BTreeMap::new(),
            seen: None,
            leans: false,
            told,
        }
    }

    fn call(&mut self, ms: f64) {
        self.called = true;
        let told = &self.told;
        let from = side(&told["from"]).unwrap();
        let mut numbers = Numbers::default();
        over(&mut numbers, &told["tune"]);
        let mut call = sweep_from(&self.control, from, self.engine.window, n(&told["above"]));
        for (i, axis) in ["x", "y"].into_iter().enumerate() {
            self.check
                .number(ms, "the point", n(&told["at"][axis]), call.at[i], 1e-9);
            if told["given"].is_object() {
                call.at[i] = n(&told["given"][axis]);
            }
        }
        self.check.number(
            ms,
            "the span",
            n(&told["span"]),
            call.span.unwrap_or(0.0),
            1e-9,
        );
        if told["nounder"] == true {
            call.under = None;
        }
        call.colors = Some(colors(&told["colors"]));
        let page = told["page"].as_str().unwrap_or("");
        let mut ground = page
            .trim_start_matches("rgb(")
            .split([',', ')'])
            .map(|v| v.trim().parse().unwrap_or(0.0) / 255.0);
        call.ground = std::array::from_fn(|_| ground.next().unwrap_or(0.0));
        call.dark = told["theme"] == "dark";
        let played = self.sweep.play(
            &mut self.engine,
            ms / 1000.0,
            call.clone(),
            Some(numbers.clone()),
        );
        self.check.same(ms, "plays", told["played"] == true, played);
        if told["again"].is_boolean() {
            let again = self
                .sweep
                .play(&mut self.engine, ms / 1000.0, call, Some(numbers));
            self.check
                .same(ms, "plays again", told["again"] == true, again);
        }
    }

    fn event(&mut self, e: &Value) {
        let now = n(&e[0]) / 1000.0;
        let slow = self.told["slow"].is_number();
        match e[1].as_str().unwrap_or("") {
            "done" => self.sweep.done(now),
            "failed" => self.sweep.failed(&mut self.engine),
            "ready" if !slow => {
                if let Some(seen) = &mut self.seen {
                    seen.changed = true;
                }
                self.sweep.turned(&mut self.engine, now, Picture::Painted);
            }
            "changed" => self.sweep.turned(&mut self.engine, now, Picture::Painted),
            "input" => {
                let _ = self.sweep.event(&Event::Down([1.0, 1.0]), &mut self.engine);
            }
            "press" => self.slide.as_mut().unwrap().1 = true,
            "lift" => self.slide.as_mut().unwrap().1 = false,
            "along" => self.slide.as_mut().unwrap().0 = n(&e[2]) / 100.0,
            _ => {}
        }
    }

    /// One frame, and what the original drew in it. `turning`: it asked for the page.
    fn frame(&mut self, ms: f64, draws: &[&Value], turning: bool) {
        self.now = ms / 1000.0;
        if let Some((along, down)) = self.slide {
            let from = side(&self.told["from"]).unwrap_or(Side::Center);
            let slide = if self.called {
                self.control
            } else {
                self.pulled()
            };
            self.sweep
                .drag(&mut self.engine, self.now, &slide, from, 0.0, along, down);
        }
        let mut parts: [&mut dyn liquid_glass::components::Component; 1] = [&mut self.sweep];
        self.engine.frame_with(self.now, &mut parts);
        let asks = self.sweep.asks();
        let check = &mut self.check;
        check.same(ms, "the page is asked for", turning, asks);

        let drawn = |kind: &str| {
            let of = |e: &&&Value| {
                e[2]["k"] == kind && (e[2]["sc"].is_null() || kind == "lean") && e[2]["fb"] != true
            };
            draws.iter().find(of).map(|e| &e[2])
        };
        let mut count = |kind| *self.frames.entry(kind).or_default() += 1;
        let wave = self.sweep.wave();
        check.same(ms, "a wave", drawn("main").is_some(), wave.is_some());
        if let (Some(theirs), Some((u, d, dots))) = (drawn("main"), wave) {
            count("main");
            let mut ours = named!(u; uF uPal uLumps uAhead uBehind uSize uPx uContent uRevealed uLens uSame uRound uFloor uRelease
                uAmplitude uLensWidth uAberration uBlur uBlurAhead uBlurBehind uNear uPalCount uLead uTail uStrength uRimWidth
                uRimSoftness uCorner uUneven uPulse uHairW uHairO uHairWhite uLight);
            listed(&mut ours, "uF", 1);
            listed(&mut ours, "uPal", 4);
            listed(&mut ours, "uLumps", 4);
            check.uniforms(ms, "main", &theirs["u"], &ours);
            let specks = drawn("dots");
            let theirs: Vec<f64> = specks
                .iter()
                .flat_map(|e| e["dots"].as_array().into_iter().flatten())
                .map(n)
                .collect();
            check.number(
                ms,
                "how many particles",
                theirs.len() as f64,
                dots.len() as f64 * 3.0,
                0.0,
            );
            for (i, (x, y)) in theirs.iter().zip(dots.as_flattened()).enumerate() {
                check.number(
                    ms,
                    ["particle x", "particle y", "particle size and opacity"][i % 3],
                    *x,
                    f64::from(*y),
                    SAME,
                );
            }
            if let Some(specks) = specks {
                count("dots");
                check.uniforms(
                    ms,
                    "dots",
                    &specks["u"],
                    &named!(d; uSize uScale uPoint uLight),
                );
            }
        }
        let band = self.sweep.band();
        check.same(ms, "a band", drawn("band").is_some(), band.is_some());
        if let (Some(theirs), Some(u)) = (drawn("band"), band) {
            count("band");
            let mut ours = named!(u; uUnder uC uPalA uPalB uPalC uPalD uRes uTravel uOrigin uTime uProgress uAlpha uTight uFrom uEdge uWake
                uLine uDots uDpr uLinger uUnderR uUnderA uDusk uTones uStops uHue uBrightness uSwell uCurve uCenter);
            let stops = ours.remove("uC").unwrap_or_default();
            for (i, v) in stops.chunks(4).enumerate() {
                ours.insert(format!("uC{i}"), v.to_vec());
            }
            // (What no shader reads stays in WebGL as it was last set, by another call maybe.)
            let mut theirs = theirs["u"].clone();
            let theirs = theirs.as_object_mut().unwrap();
            if u.uStops < 0.5 {
                theirs.retain(|name, _| !name.starts_with("uC") || name.len() > 3);
            }
            if u.uUnder[2] <= 0.0 {
                theirs.retain(|name, _| name != "uUnderR" && name != "uUnderA");
            }
            check.uniforms(ms, "band", &Value::Object(theirs.clone()), &ours);
        }
        let lean = self.engine.gather.uniforms();
        // (The original's lean is drawn before its sweep, which may take the canvas away on the same frame.)
        let gone = std::mem::replace(&mut self.leans, lean.is_some()) && lean.is_none();
        if !gone {
            check.same(ms, "a lean", drawn("lean").is_some(), lean.is_some());
        }
        if let (Some(theirs), Some(u)) = (drawn("lean"), lean) {
            count("lean");
            check.uniforms(ms, "lean", &theirs["u"], &field(u));
        }
    }

    /// What the original's styles say once the frame is over and the page has heard what came with it.
    fn styles(&mut self, ms: f64, late: &Value) {
        let check = &mut self.check;
        let mut count = |kind| *self.frames.entry(kind).or_default() += 1;
        let keep = &late["keep"];
        let scale = |css: &Value| {
            css.as_str().and_then(|s| {
                s.strip_prefix("scale(")?
                    .strip_suffix(')')?
                    .parse::<f64>()
                    .ok()
            })
        };
        check.number(
            ms,
            "how small what was pressed is",
            scale(&keep[1]).unwrap_or(1.0),
            self.sweep.sunk().0[0],
            1e-9,
        );
        if self.called && self.sweep.playing() {
            check.same(
                ms,
                "what was pressed is held",
                late["inert"].is_array(),
                self.sweep.busy(),
            );
        }
        if late["sweep"] == true && self.sweep.over() {
            count("the old page");
            if let Some(css) = late["cut"][0]
                .as_str()
                .filter(|css| css.starts_with("polygon"))
            {
                count("cut");
                points(
                    check,
                    ms,
                    &polygon(css),
                    self.sweep.cut().unwrap_or(&[]),
                    1e-9,
                );
            }
            for one in late["anim"].as_array().into_iter().flatten() {
                let name = one[0].as_str().unwrap_or("");
                let k = n(&one[1]) / 1000.0;
                let (from, to) = (&one[2][0], &one[2][1]);
                if name.contains("sweep-keep") {
                    count("what was pressed fades");
                    let last = one[2].as_array().map_or(0, |v| v.len());
                    let theirs = if last > 2 {
                        let (a, b) = (n(&to["offset"]), n(&one[2][2]["offset"]));
                        1.0 - ((k - a) / (b - a)).clamp(0.0, 1.0)
                    } else {
                        1.0 - k
                    };
                    check.number(
                        ms,
                        "how much of what was pressed is seen",
                        theirs,
                        self.sweep.fading(),
                        SAME,
                    );
                } else if name.contains("old(root)") && from["clipPath"].is_string() {
                    count("cut");
                    let [a, b] =
                        [from, to].map(|it| polygon(it["clipPath"].as_str().unwrap_or("")));
                    let theirs: Vec<_> = a
                        .iter()
                        .zip(&b)
                        .map(|(a, b)| [0, 1].map(|i| a[i] + (b[i] - a[i]) * k))
                        .collect();
                    points(check, ms, &theirs, self.sweep.cut().unwrap_or(&[]), 1e-6);
                } else if name.contains("old(root)") {
                    count("veil");
                    let veil = self.sweep.veil().unwrap_or_default();
                    let pair = |v: &Value| -> [f64; 2] {
                        let mut at = v
                            .as_str()
                            .unwrap_or("")
                            .split_whitespace()
                            .map(|v| v.trim_end_matches("px").parse().unwrap_or(f64::NAN));
                        [at.next().unwrap_or(f64::NAN), at.next().unwrap_or(f64::NAN)]
                    };
                    let (a, b, size) = (
                        pair(&from["maskPosition"]),
                        pair(&to["maskPosition"]),
                        pair(&from["maskSize"]),
                    );
                    for (i, ours) in [veil.x, veil.y].into_iter().enumerate() {
                        check.number(
                            ms,
                            "where the veil is",
                            a[i] + (b[i] - a[i]) * k,
                            ours,
                            1e-6,
                        );
                        check.number(
                            ms,
                            "how large the veil is",
                            size[i],
                            [veil.w, veil.h][i],
                            1e-6,
                        );
                    }
                }
            }
        }
    }

    fn pulled(&self) -> Control {
        let v = &self.told["pulls"];
        Control {
            place: Place {
                at: rect(&v[0]),
                radius: n(&v[1]),
            },
            slide: true,
            thumb: None,
            room: Some((
                Place {
                    at: rect(&v[2]),
                    radius: n(&v[3]),
                },
                n(&v[4]),
            )),
        }
    }
}

/// Whether two pictures are of the same page, whatever a control of it may be doing.
fn alike(a: &[u8], b: &[u8]) -> bool {
    let other = a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| a != b).count();
    a.len() == b.len() && other * 4000 < a.len()
}

/// Draws the frames a recording has pictures of, and compares what comes out with the website's canvas and with its
/// screenshots. The pages are screenshots of them, painted as what no glass pictures, and under those the website's own
/// pictures of the same pages (dom-snapshot.ts), for the wave and the lean to bend.
struct Seen {
    gpu: Gpu,
    painter: Painter,
    folder: std::path::PathBuf,
    /// The page before and after, as the browser showed it and as the website pictured it, and which of the two is there.
    pages: [u32; 2],
    under: [Option<(u32, Rect)>; 2],
    changed: bool,
    /// The browser's own picture of the old page, where one has been recorded: its dpr is emulated, and it pictures the page at 1
    /// and enlarges that.
    old: Option<u32>,
    /// What was pressed, which the caller would paint over a ring.
    keep: Rect,
    /// (A slide moves, and is no part of the pages.)
    slide: bool,
    size: [u32; 2],
    /// The offsets from the call at which there are pictures.
    times: Vec<f64>,
    /// All screens together.
    screens: Apart,
}

impl Seen {
    fn new(path: &str, told: &Value) -> Option<Self> {
        let times: Vec<f64> = told["px"].as_array()?.iter().map(n).collect();
        let folder = std::path::Path::new(path).with_extension("");
        let gpu = Gpu::new();
        let mut painter = Painter::new(&gpu.device, &gpu.queue);
        let mut size = [0; 2];
        // (The glass of the page was not all there yet where a picture was taken before the call.)
        let before = if folder.join("99.png").exists() {
            "99.png"
        } else {
            "before.png"
        };
        let mut picture = |path: std::path::PathBuf| {
            let (of, data) = load(&path.to_string_lossy());
            size = of;
            (painter.picture(of, &data), data)
        };
        let (first, page) = picture(folder.join(before));
        let (last, _) = picture(folder.join("after.png"));
        // A wave from a side has hardly begun at 319 ms, so the far half of a screenshot shows that picture alone. The page is the
        // same in all of them.
        let theme = told["theme"].as_str().unwrap_or("dark");
        let mut half = |from: &str| {
            let beside = folder.with_file_name(format!("px-{from}-{theme}"));
            let there = beside.join("99.png").exists() && beside.join("319.png").exists();
            (there && alike(&picture(beside.join("99.png")).1, &page))
                .then(|| picture(beside.join("319.png")).1)
        };
        let own = folder.join("old.png");
        let halves = (!own.exists())
            .then(|| half("right").zip(half("left")))
            .flatten();
        let old = halves.map(|(mut left, right)| {
            let row = size[0] as usize * 4;
            for (to, from) in left.chunks_mut(row).zip(right.chunks(row)) {
                to[row / 2..].copy_from_slice(&from[row / 2..]);
            }
            painter.picture(size, &left)
        });
        let old = old.or_else(|| {
            let (size, data) = own.exists().then(|| load(&own.to_string_lossy()))?;
            Some(painter.picture(size, &data))
        });
        Some(Self {
            gpu,
            painter,
            folder,
            pages: [first, last],
            under: [None, None],
            changed: false,
            old,
            keep: rect(if told["pulls"].is_array() {
                &told["pulls"][2]
            } else {
                &told["keep"]
            }),
            slide: told["pulls"].is_array(),
            size,
            times,
            screens: Apart::default(),
        })
    }

    /// A picture the website gave its shader, as the page it is of: turned back where it was taken in a mirror.
    fn given(&mut self, told: &Value, mirror: [bool; 2]) -> Option<(u32, [u32; 2])> {
        let level = &told["levels"][0];
        let (w, h) = (n(&level[0]) as u32, n(&level[1]) as u32);
        let data = std::fs::read(self.folder.join(format!("{}.rgba", level[2].as_str()?))).ok()?;
        let turned: Vec<u8> = (0..h)
            .flat_map(|y| {
                (0..w).map(move |x| {
                    (
                        if mirror[0] { w - 1 - x } else { x },
                        if mirror[1] { h - 1 - y } else { y },
                    )
                })
            })
            .flat_map(|(x, y)| {
                let i = ((y * w + x) * 4) as usize;
                [data[i], data[i + 1], data[i + 2], data[i + 3]]
            })
            .collect();
        Some((self.painter.picture([w, h], &turned), [w, h]))
    }

    fn read(&self, texture: &wgpu::Texture, level: u32) -> ([u32; 2], Vec<u8>) {
        let [w, h] = [texture.width(), texture.height()].map(|v| (v >> level).max(1));
        let row = (w * 4).next_multiple_of(256);
        let buffer = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut on = self.gpu.device.create_command_encoder(&Default::default());
        on.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                mip_level: level,
                ..texture.as_image_copy()
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.gpu.queue.submit([on.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("the pixels"));
        self.gpu
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the GPU");
        let data = buffer.slice(..).get_mapped_range().expect("the pixels");
        let data = data
            .chunks(row as usize)
            .flat_map(|r| &r[..(w * 4) as usize])
            .copied()
            .collect();
        ([w, h], data)
    }

    fn frame(
        &mut self,
        engine: &Engine,
        sweep: &Sweep,
        now: f64,
        since: f64,
        draws: &[&Value],
        turning: bool,
    ) {
        let [w, h] = engine.window;
        let all = Rect::new(0.0, 0.0, w, h);
        let mut scene = Scene::default();
        let which = usize::from(self.changed);
        if let Some(under) = self.under[which] {
            scene.items.push(Item::Picture(under.0, under.1));
        }
        let page = self.old.filter(|_| turning);
        let page = Item::Picture(page.unwrap_or(self.pages[which]), all);
        scene.within(Owner::Skip, |s| s.items.push(page));
        sweep.paint(engine, &mut scene);
        self.painter.paint_page(&Frame {
            scene: &scene,
            engine,
            now,
            moving: true,
            size: self.size,
            dpr: engine.dpr,
            // (The recorder only emulates its dpr.)
            grid: 1.0,
        });
        if !self.times.iter().any(|t| (t - since).abs() < 0.5) {
            return;
        }
        let (canvas, screens) = sweep.seen();
        let of = |kind: &str| {
            draws
                .iter()
                .map(|e| &e[2])
                .find(move |e| e["k"] == kind && e["out"].is_string() && e["sc"].is_null())
        };
        let file = |name: &Value| {
            std::fs::read(
                self.folder
                    .join(format!("{}.rgba", name.as_str().unwrap_or(""))),
            )
            .unwrap_or_default()
        };
        if let (Some(theirs), Some(canvas)) = (of("dots").or(of("main")).or(of("band")), &canvas) {
            let (size, ours) = self.read(canvas, 0);
            // (WebGL counts its rows from the bottom.)
            let theirs: Vec<u8> = file(&theirs["out"])
                .chunks(size[0] as usize * 4)
                .rev()
                .flatten()
                .copied()
                .collect();
            report(&format!("{since} the canvas"), &theirs, &ours);
        }
        if let Some(main) = of("main") {
            for (i, names) in [["uC0", "uC1", "uC2"], ["uR0", "uR1", "uR2"]]
                .iter()
                .enumerate()
            {
                let Some(ours) = screens.get(i) else { continue };
                for (name, ours) in names.iter().zip(ours) {
                    for (level, theirs) in main["t"][name]["levels"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                        .take(5)
                    {
                        let (_, ours) = self.read(ours, level as u32);
                        report(
                            &format!("{since} {name} level {level}"),
                            &file(&theirs[2]),
                            &ours,
                        );
                    }
                }
            }
        }
        let folder = self.folder.join("ours");
        std::fs::create_dir_all(&folder).expect("a folder");
        let out = |since: f64, what: &str| {
            let name = format!("{since}-{what}.png");
            folder.join(name).to_string_lossy().into_owned()
        };
        let page = self.painter.page().expect("the page");
        let (size, mut ours) = self.read(page, 0);
        let (_, theirs) = load(&self.folder.join(format!("{since}.png")).to_string_lossy());
        if self.slide || sweep.holds() {
            let keep = self.keep;
            for (i, (a, b)) in ours.chunks_mut(4).zip(theirs.chunks(4)).enumerate() {
                let (x, y) = (i as u32 % size[0], i as u32 / size[0]);
                let [x, y] = [x, y].map(|v| (f64::from(v) + 0.5) / engine.dpr);
                // (With what its glass casts.)
                let near = 8.0;
                if x > keep.x - near
                    && x < keep.x + keep.w + near
                    && y > keep.y - near
                    && y < keep.y + keep.h + near
                {
                    a.copy_from_slice(b);
                }
            }
        }
        let it = report(&format!("{since} the screen"), &theirs, &ours);
        self.screens.add(&it);
        // (Not every one of a recording that has thirty a second.)
        if it.most < 3 && self.times.len() > 20 {
            return;
        }
        save(&out(since, "ours"), size, &ours);
        let apart: Vec<u8> = theirs
            .as_chunks::<4>()
            .0
            .iter()
            .zip(ours.as_chunks::<4>().0.iter())
            .flat_map(|(a, b)| {
                [
                    a[0].abs_diff(b[0]),
                    a[1].abs_diff(b[1]),
                    a[2].abs_diff(b[2]),
                ]
                .map(|d| d.saturating_mul(20))
                .into_iter()
                .chain([255])
            })
            .collect();
        save(&out(since, "apart"), size, &apart);
    }
}

/// How far pictures are apart, in steps of 255.
#[derive(Default)]
struct Apart {
    pictures: usize,
    pixels: usize,
    most: u8,
    sum: u64,
    /// How many pixels are off by more than 0, 1 and 4.
    over: [usize; 3],
}

impl Apart {
    fn add(&mut self, it: &Self) {
        self.pictures += it.pictures;
        self.pixels += it.pixels;
        self.most = self.most.max(it.most);
        self.sum += it.sum;
        for (all, one) in self.over.iter_mut().zip(it.over) {
            *all += one;
        }
    }
}

impl std::fmt::Display for Apart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            pixels, most, sum, ..
        } = self;
        let [any, one, four] = self.over;
        let mean = *sum as f64 / (*pixels).max(1) as f64;
        write!(
            f,
            "at most {most}, {mean:.5} on average; {any} of {pixels} px differ, {one} by more than 1, {four} by more than 4"
        )
    }
}

fn report(what: &str, theirs: &[u8], ours: &[u8]) -> Apart {
    let mut it = Apart::default();
    if theirs.len() != ours.len() || theirs.is_empty() {
        println!("    {what}: {} and {} bytes", theirs.len(), ours.len());
        return it;
    }
    it.pictures = 1;
    it.pixels = theirs.len() / 4;
    for (a, b) in theirs
        .as_chunks::<4>()
        .0
        .iter()
        .zip(ours.as_chunks::<4>().0.iter())
    {
        let d = (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
        it.most = it.most.max(d);
        it.sum += u64::from(d);
        for (count, limit) in it.over.iter_mut().zip([0, 1, 4]) {
            *count += usize::from(d > limit);
        }
    }
    println!("    {what}: {it}");
    it
}

fn points(check: &mut Check, ms: f64, theirs: &[[f64; 2]], ours: &[[f64; 2]], allowed: f64) {
    check.number(
        ms,
        "how many corners",
        theirs.len() as f64,
        ours.len() as f64,
        0.0,
    );
    for (a, b) in theirs.iter().zip(ours) {
        for i in 0..2 {
            check.number(ms, "a corner of the cut", a[i], b[i], allowed);
        }
    }
}

impl Replay {
    /// The website's own pictures of its two pages, if they have been recorded.
    fn look(&mut self, path: &str, log: &[Value]) {
        let Some(mut seen) = Seen::new(path, &self.told) else {
            return;
        };
        let from = side(&self.told["from"]);
        let mirror = [from == Some(Side::Right), from == Some(Side::Top)];
        let mut first = |name: &str, mirror| {
            let mut all = log.iter().map(|e| &e[2]);
            let draw = all.find(|draw| draw["t"][name].is_object())?;
            let (picture, [w, h]) = seen.given(&draw["t"][name], mirror)?;
            // (A lean has a picture of what it covers, and a band reads no page.)
            let dpr = n(&self.told["dpr"]);
            let mut at = Rect::new(0.0, 0.0, f64::from(w) / dpr, f64::from(h) / dpr);
            if name == "uPage" {
                let given = &self.told["given"];
                let point = if given.is_object() {
                    given
                } else {
                    &self.told["at"]
                };
                at.x = n(&point["x"]) - n(&draw["u"]["uO"][0]);
                at.y = n(&point["y"]) - n(&draw["u"]["uO"][1]);
            }
            Some((picture, at))
        };
        seen.under = [
            first("uC0", mirror).or_else(|| first("uPage", [false; 2])),
            first("uR0", mirror),
        ];
        self.seen = Some(seen);
    }
}

fn replay(path: &str) -> Replay {
    let data: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the recording")).expect("JSON");
    let log = data["log"].as_array().expect("log");
    let mut it = Replay::new(&data);
    it.look(path, log);
    let called = it.told["called"].as_f64().unwrap_or(f64::INFINITY);
    let (mut draws, mut waiting): (Vec<&Value>, Vec<&Value>) = (Vec::new(), Vec::new());
    for e in log {
        if e[1] == "gl" {
            draws.push(e);
        }
        if e[1] != "late" {
            waiting.push(e);
            continue;
        }
        let ms = n(&e[0]);
        // What came before this frame, then the frame, then what came with it: a promise of the page is heard after its frames.
        let (earlier, now): (Vec<_>, Vec<_>) =
            waiting.drain(..).partition(|e| n(&e[0]) < ms - 1e-6);
        for e in &earlier {
            it.event(e);
        }
        if !it.called && ms > called + 1e-6 {
            it.call(called);
        }
        let turning = now.iter().any(|e| e[1] == "vt");
        it.frame(ms, &draws, turning);
        if let Some(seen) = it.seen.as_mut().filter(|_| it.called || it.slide.is_some()) {
            seen.frame(
                &it.engine,
                &it.sweep,
                ms / 1000.0,
                (ms - called).round() + 0.0,
                &draws,
                turning,
            );
        }
        for e in &now {
            it.event(e);
        }
        it.styles(ms, &e[2]);
        draws.clear();
    }
    it
}

fn main() {
    let mut bad = 0;
    for path in std::env::args().skip(1) {
        let name = std::path::Path::new(&path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        println!("{name}");
        let it = replay(&path);
        if let Some(seen) = &it.seen {
            println!("  {} screens: {}", seen.screens.pictures, seen.screens);
        }
        let mut worst: Vec<_> = it
            .check
            .worst
            .iter()
            .filter(|(_, v)| v.0 > SAME / 20.0)
            .collect();
        worst.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
        let most = it.check.worst.values().map(|v| v.0).fold(0.0, f64::max);
        println!(
            "  {:?}: {} numbers, {} off, at most {most:.2e}",
            it.frames, it.check.many, it.check.off
        );
        for (name, (d, ms, theirs, ours)) in worst.iter().take(8) {
            println!("  {name}: {d:.2e} at {ms:.0} ms: theirs {theirs:.6}, ours {ours:.6}");
        }
        bad += it.check.off;
    }
    println!("{bad} off in all");
}
