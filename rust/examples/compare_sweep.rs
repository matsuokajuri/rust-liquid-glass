//! Checks the sweep against recordings of the original website: the same calls and events at the same times, and for
//! every frame the parameters of every shader, the particles, where the old page is cut, and what becomes of what was
//! pressed.
//!
//! `cargo run --example compare_sweep -- recording.json …`. A recording is `{told, log}`: `told` is what `sweepPage` was called
//! with and the page it was called on, `log` a list of `[ms, kind, …]` in order, with the kinds `gl` (a draw: its program,
//! uniforms, dots and, where they were asked for, its textures and pixels), `late` (the styles at the end of a frame), `vt`,
//! `ready`, `done`, `failed`, `changed`, `input`, `press`, `lift` and `along`. With pictures recorded beside it (a folder of the
//! recording's name) the frames that have them are drawn too, and compared pixel by pixel.

use std::collections::BTreeMap;

use liquid_glass::components::gather::FieldUniforms;
use liquid_glass::components::sweep::model::Tuned;
use liquid_glass::components::sweep::{
    Control, Cosine, Look, Numbers, Picture, Place, Side, Sweep, sweep_from,
};
use liquid_glass::components::{Component as _, Event};
use liquid_glass::engine::Engine;
use liquid_glass::scene::Rect;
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
                    if key == "easing" {
                        wave.easing = Some(many(v));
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
                    ["uR0", "uR1", "uR2", "uLive", "uT"].contains(&name.as_str()),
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
    before: Picture,
    after: Picture,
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
            before: Picture::Painted,
            after: Picture::Painted,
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
        call.before = self.before.clone();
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
            "ready" if !slow => self.sweep.turned(&mut self.engine, now, self.after.clone()),
            "changed" => self.sweep.turned(&mut self.engine, now, self.after.clone()),
            "input" => {
                let _ = self.sweep.event(&Event::Down([1.0, 1.0]), &mut self.engine);
            }
            "press" => self.slide.as_mut().unwrap().1 = true,
            "lift" => self.slide.as_mut().unwrap().1 = false,
            "along" => self.slide.as_mut().unwrap().0 = n(&e[2]) / 100.0,
            _ => {}
        }
    }

    /// One frame: what the original drew in it, and its styles at its end.
    fn frame(&mut self, ms: f64, draws: &[&Value], late: &Value, turning: bool) {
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
            check.uniforms(ms, "band", &theirs["u"], &ours);
        }
        let lean = self.engine.gather.uniforms();
        check.same(ms, "a lean", drawn("lean").is_some(), lean.is_some());
        if let (Some(theirs), Some(u)) = (drawn("lean"), lean) {
            count("lean");
            check.uniforms(ms, "lean", &theirs["u"], &field(u));
        }

        // What the styles say.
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

fn replay(path: &str) -> Replay {
    let data: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the recording")).expect("JSON");
    let log = data["log"].as_array().expect("log");
    let mut it = Replay::new(&data);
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
        it.frame(ms, &draws, &e[2], turning);
        for e in &now {
            it.event(e);
        }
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
