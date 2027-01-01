//! Checks a component against a recording of the original website: the same input at the same times,
//! and the shader's parameters of every draw side by side.
//!
//! A recording is the JSON of the recorder (compare/README.md): `views` (each glass canvas: whose it
//! is and where), and `log`, in order: `[ms, kind, …]` with the kinds `tick` (an animation frame),
//! `pointermove|pointerdown|pointerup` (x, y, view), `pointerenter|pointerleave` (x, y, view),
//! `keydown|keyup`, `draw` (gl canvas, viewport, canvas height, uniforms) and `copy` (host canvas, gl canvas, drawImage arguments).
#![allow(dead_code)]

use std::collections::BTreeMap;

use liquid_glass::view::Uniforms;
use serde_json::Value;

pub fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

pub struct Trace {
    pub told: Value,
    /// For every entry of the log that is a draw: the id of the view it was drawn for.
    pub owner: Vec<Option<u32>>,
}

impl Trace {
    pub fn load(path: &str) -> Self {
        let told: Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("the recording"))
                .expect("JSON");
        let log = told["log"].as_array().expect("log");
        // A draw belongs to the canvas that the picture is copied to next.
        let owner = log
            .iter()
            .enumerate()
            .map(|(i, l)| {
                if l[1] != "draw" {
                    return None;
                }
                let vp = &l[3];
                let top = n(&l[4]) - n(&vp[1]) - n(&vp[3]);
                log[i..]
                    .iter()
                    .take(400)
                    .find(|x| {
                        x[1] == "copy"
                            && x[3] == l[2]
                            && x[4].as_array().is_some_and(|c| {
                                c.len() >= 8
                                    && n(&c[0]) >= n(&vp[0]) - 0.5
                                    && n(&c[1]) >= top - 0.5
                                    && n(&c[0]) + n(&c[2]) <= n(&vp[0]) + n(&vp[2]) + 0.5
                                    && n(&c[1]) + n(&c[3]) <= top + n(&vp[3]) + 0.5
                            })
                    })
                    .and_then(|x| x[2].as_u64())
                    .map(|x| x as u32)
            })
            .collect();
        Self { told, owner }
    }
    pub fn log(&self) -> &[Value] {
        self.told["log"].as_array().map_or(&[], Vec::as_slice)
    }
    pub fn dark(&self) -> bool {
        self.told["dark"] == true
    }
}

/// The worst difference of every parameter, over all draws.
#[derive(Default)]
pub struct Check {
    worst: BTreeMap<String, (f64, f64, f64, f64)>,
    pub draws: usize,
    pub bad: usize,
    /// Print the first draws that differ.
    pub show: bool,
}

/// Where the picture of the page lies: the painter's business, not the component's.
const PLACED: [&str; 8] = [
    "uFrostPass",
    "uKeptAt",
    "uAroundBox",
    "uAroundScale",
    "uOrigin",
    "uAt",
    "uKept",
    "uNever",
];
/// A relative difference up to this is the rounding of 32-bit numbers on the way to the GPU.
pub const SAME: f64 = 2e-4;

impl Check {
    /// One draw at `ms`: what the website gave its shader, and what this crate gives its own.
    pub fn draw(&mut self, ms: f64, view: u32, theirs: &Value, ours: &Uniforms) {
        self.draws += 1;
        let ours = named(ours);
        let count = n(&theirs["uNearCount"][0]) as usize;
        let drops = theirs.get("uDropCount").map_or(4.0, |d| n(&d[0])) as usize;
        let mut off = String::new();
        for (k, v) in theirs.as_object().into_iter().flatten() {
            let base = k.split('[').next().unwrap_or(k);
            if PLACED.contains(&base) {
                continue;
            }
            // (What is left in a slot that nothing stands in is not read.)
            let held = match base {
                "uDrops" => drops,
                _ if base.starts_with("uNear") => count,
                _ => usize::MAX,
            };
            if let Some(slot) = k[base.len()..]
                .trim_matches(['[', ']'])
                .parse::<usize>()
                .ok()
                && slot >= held
            {
                continue;
            }
            let Some(m) = ours.get(k) else { continue };
            for (j, x) in v.as_array().into_iter().flatten().enumerate() {
                let (mut x, y) = (n(x), f64::from(m[j]));
                // (A direction: half a turn one way is half a turn the other.)
                if base == "uNearLook" && j == 3 && (x - y).abs() > 6.0 {
                    x += if x < y { 1.0 } else { -1.0 } * std::f64::consts::TAU;
                }
                let d = (x - y).abs() / x.abs().max(y.abs()).max(1.0);
                let w = self.worst.entry(format!("{k}.{j}")).or_default();
                if d > w.0 {
                    *w = (d, ms, x, y);
                }
                if d > SAME {
                    off += &format!(" {k}.{j}:{x:.4}/{y:.4}");
                }
            }
        }
        if !off.is_empty() {
            self.bad += 1;
            if self.show && self.bad < 12 {
                println!("{ms:.0} ms, view {view}:{off}");
            }
        }
    }

    pub fn report(&self) {
        println!(
            "{} draws, {} with a parameter off by more than {SAME}",
            self.draws, self.bad
        );
        let mut all: Vec<_> = self
            .worst
            .iter()
            .filter(|(_, v)| v.0 > SAME / 10.0)
            .collect();
        all.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
        for (k, v) in all.iter().take(24) {
            println!(
                "  {k:16} off {:.6} at {:.0} ms: theirs {:.5}, ours {:.5}",
                v.0, v.1, v.2, v.3
            );
        }
    }
}

/// The parameters by the names they have in the shader.
pub fn named(u: &Uniforms) -> BTreeMap<String, Vec<f32>> {
    fields(
        include_str!("../../src/lens.wgsl"),
        "struct Lens {",
        bytemuck::cast_slice(bytemuck::bytes_of(u)),
    )
}

pub fn fields(source: &str, head: &str, values: &[f32]) -> BTreeMap<String, Vec<f32>> {
    let body = source
        .split(head)
        .nth(1)
        .and_then(|s| s.split("\n}").next())
        .expect("the struct");
    let mut at = 0;
    let mut out = BTreeMap::new();
    for line in body.lines().map(|l| l.split("//").next().unwrap_or("")) {
        let mut rest = line;
        while let Some(c) = rest.find(':') {
            let name = rest[..c].trim().trim_start_matches(',').trim().to_string();
            let ty = rest[c + 1..].trim_start();
            const NEAR: &str = "array<vec4<f32>, 4>";
            let (count, len, cut) = match ty {
                t if t.starts_with(NEAR) => (4, 4, NEAR.len()),
                t if t.starts_with("vec4") => (1, 4, 9),
                t if t.starts_with("vec3") => (1, 3, 9),
                t if t.starts_with("vec2") => (1, 2, 9),
                _ => (1, 1, 3),
            };
            for i in 0..count {
                let k = if count > 1 {
                    format!("{name}[{i}]")
                } else {
                    name.clone()
                };
                out.insert(k, values[at..at + len].to_vec());
                at += len;
            }
            rest = &ty[cut..];
        }
    }
    assert_eq!(
        at,
        values.len(),
        "the struct in Rust and the one in the shader"
    );
    out
}
