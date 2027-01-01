//! Replays a recording of the controls (slider, switch, checkbox) and checks what they give their
//! shader, what they paint beneath the glass, and where their parts are.
//!
//! The recording has, besides what `common` says: `els` (what was watched: a list, one for each
//! control), `state` entries (every frame, what each of them looks like), `paint` (what was painted
//! beneath the glass, as calls of the 2D canvas) and draws that name that layer, and `owners` (the
//! layer's canvas → the one on the page).
#![allow(dead_code)]

use std::collections::BTreeMap;

use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::Engine;
use liquid_glass::knob::{Canvas, KnobUniforms};
use liquid_glass::scene::{Item, Paint, Rect, Scene, Words};
use serde_json::Value;

use crate::common::{SAME, fields, n};
use crate::pixels::Shots;

/// Words are left out of the pictures on both sides: here there are none to draw them with.
pub fn wordless(mut scene: Scene) -> Scene {
    fn plain(items: &mut Vec<Item>) {
        items.retain(|i| !matches!(i, Item::Ink(..) | Item::Picture(..)));
    }
    plain(&mut scene.items);
    scene.backs.values_mut().for_each(plain);
    scene.fronts.values_mut().for_each(plain);
    scene
}

/// The picture taken on the frame whose entries begin here, if one was.
pub fn shot(rest: &[Value]) -> Option<&str> {
    rest.iter()
        .enumerate()
        .take_while(|(i, l)| *i == 0 || l[1] != "tick")
        .find_map(|(_, l)| (l[1] == "shot").then(|| l[2].as_str()).flatten())
}

/// The worst difference of every number, and how many were compared.
#[derive(Default)]
pub struct Table {
    worst: BTreeMap<String, (f64, f64, f64, f64, usize, usize)>,
    limit: BTreeMap<String, f64>,
}

impl Table {
    /// `limit`: how far apart is still the same.
    pub fn same(&mut self, name: &str, ms: f64, theirs: f64, ours: f64, limit: f64) {
        let d = (theirs - ours).abs();
        let w = self
            .worst
            .entry(name.to_owned())
            .or_insert((-1.0, 0.0, 0.0, 0.0, 0, 0));
        w.4 += 1;
        if d.is_nan() || d > limit {
            w.5 += 1;
        }
        if d.is_nan() || d > w.0 {
            (w.0, w.1, w.2, w.3) = (d, ms, theirs, ours);
        }
        self.limit.insert(name.to_owned(), limit);
    }

    pub fn told(&mut self, name: &str, ms: f64, theirs: &str, ours: &str) {
        let w = self
            .worst
            .entry(name.to_owned())
            .or_insert((0.0, 0.0, 0.0, 0.0, 0, 0));
        w.4 += 1;
        if theirs != ours {
            if w.5 < 3 {
                println!("  {name} at {ms:.0} ms: theirs {theirs}, ours {ours}");
            }
            w.5 += 1;
            w.0 = f64::INFINITY;
        }
        self.limit.insert(name.to_owned(), 0.0);
    }

    pub fn rect(&mut self, name: &str, ms: f64, theirs: &Value, ours: &Rect, limit: f64) {
        for (i, v) in [ours.x, ours.y, ours.w, ours.h].into_iter().enumerate() {
            self.same(
                &format!("{name}.{}", ["x", "y", "w", "h"][i]),
                ms,
                n(&theirs[i]),
                v,
                limit,
            );
        }
    }

    pub fn report(&self) -> usize {
        let mut off = 0;
        for (k, (d, ms, x, y, count, bad)) in &self.worst {
            off += bad;
            println!(
                "  {k:18} {count:6} compared, {bad:5} over {:.0e}; the worst {d:.1e} at {ms:.0} ms ({x:.5} / {y:.5})",
                self.limit[k]
            );
        }
        off
    }
}

fn key(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => Key::Enter,
        " " => Key::Space,
        "Tab" => Key::Tab,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        _ => return None,
    })
}

/// What the user did, if an entry of the log is that.
pub fn event(entry: &Value) -> Option<Event> {
    let at = [n(&entry[2]), n(&entry[3])];
    Some(match entry[1].as_str()? {
        "pointerdown" => Event::Down(at),
        "pointermove" => Event::Move(at),
        "pointerup" => Event::Up(at),
        "gone" => Event::Gone,
        k @ ("keydown" | "keyup") => Event::Key {
            key: key(entry[5].as_str()?)?,
            down: k == "keydown",
            shift: entry[6] == true,
        },
        _ => return None,
    })
}

/// A computed colour: `#rrggbb`, `rgb()`, `rgba()`, `lab()` or `oklch()` (grey, as the kit's are), or `color(srgb …)`.
pub fn computed(text: &str) -> [f64; 4] {
    let v: Vec<f64> = text
        .split(['(', ')', ',', ' ', '/'])
        .filter_map(|p| p.trim_end_matches('%').parse().ok())
        .collect();
    let get = |i: usize, or: f64| v.get(i).copied().unwrap_or(or);
    let srgb = |v: f64| {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    if text.starts_with("lab(") && get(1, 0.0).abs() + get(2, 0.0).abs() < 1.0 {
        let l = get(0, 0.0);
        let f = (l + 16.0) / 116.0;
        let y = if l > 8.0 { f * f * f } else { l / 903.296_3 };
        let g = srgb(y);
        return [g, g, g, get(3, 1.0)];
    }
    if text.starts_with("lab(") {
        // (D50, to sRGB by way of D65.)
        let fy = (get(0, 0.0) + 16.0) / 116.0;
        let (fx, fz) = (fy + get(1, 0.0) / 500.0, fy - get(2, 0.0) / 200.0);
        let un = |f: f64| {
            if f * f * f > 216.0 / 24389.0 {
                f * f * f
            } else {
                (116.0 * f - 16.0) / 903.296_3
            }
        };
        let (x, y, z) = (un(fx) * 0.964_295_68, un(fy), un(fz) * 0.825_104_6);
        let rgb = [
            3.134_135_9 * x - 1.617_385_9 * y - 0.490_662_2 * z,
            -0.978_795_5 * x + 1.916_254_3 * y + 0.033_442_9 * z,
            0.071_955_4 * x - 0.228_976_8 * y + 1.405_386 * z,
        ]
        .map(srgb);
        return [rgb[0], rgb[1], rgb[2], get(3, 1.0)];
    }
    if text.starts_with("oklch(") || text.starts_with("oklab(") {
        let (l, mut a, mut b) = (get(0, 0.0), get(1, 0.0), get(2, 0.0));
        if text.starts_with("oklch(") {
            let (sin, cos) = b.to_radians().sin_cos();
            (a, b) = (a * cos, a * sin);
        }
        let cube = |v: f64| v * v * v;
        let (x, y, z) = (
            cube(l + 0.396_337_777_4 * a + 0.215_803_757_3 * b),
            cube(l - 0.105_561_345_8 * a - 0.063_854_172_8 * b),
            cube(l - 0.089_484_177_5 * a - 1.291_485_548 * b),
        );
        let rgb = [
            4.076_741_662_1 * x - 3.307_711_591_3 * y + 0.230_969_929_2 * z,
            -1.268_438_004_6 * x + 2.609_757_401_1 * y - 0.341_319_396_5 * z,
            -0.004_196_086_3 * x - 0.703_418_614_7 * y + 1.707_614_701 * z,
        ]
        .map(srgb);
        return [rgb[0], rgb[1], rgb[2], get(3, 1.0)];
    }
    if text.starts_with("color(srgb") {
        return [get(0, 0.0), get(1, 0.0), get(2, 0.0), get(3, 1.0)];
    }
    color(text)
}

/// `--glass-surface` where a control stood, if the page sets it.
pub fn surface(el: &Value) -> Option<[f64; 3]> {
    let [r, g, b, _] = color(el["surface"].as_str().filter(|c| c.starts_with('#'))?);
    Some([r, g, b])
}

/// Text as large as it stood on the page.
pub fn words(at: &Value, says: &str) -> Words {
    Words::whole(1, [n(&at[2]), n(&at[3])], says)
}

/// What a canvas's colour says: `#rrggbb` or `rgba(…)`.
pub fn color(text: &str) -> [f64; 4] {
    if let Some(hex) = text.strip_prefix('#') {
        let v = u32::from_str_radix(hex, 16).unwrap_or(0);
        return [(v >> 16) & 255, (v >> 8) & 255, v & 255, 255].map(|c| f64::from(c) / 255.0);
    }
    let parts: Vec<f64> = text
        .split(['(', ')', ',', ' '])
        .filter_map(|p| p.parse().ok())
        .collect();
    let get = |i: usize| parts.get(i).copied();
    [get(0), get(1), get(2)]
        .map(|v| v.unwrap_or(0.0) / 255.0)
        .into_iter()
        .chain([get(3).unwrap_or(1.0)])
        .collect::<Vec<_>>()
        .try_into()
        .unwrap_or([0.0; 4])
}

/// A place in the page: the browser lays out in 64ths of a px, and a recording keeps four digits of them.
pub fn px(v: &Value) -> f64 {
    (n(v) * 64.0).round() / 64.0
}

/// What was painted beneath the glass: the calls of the original against our list.
fn beneath(table: &mut Table, ms: f64, theirs: &Value, ours: &[Item]) {
    let calls: Vec<&Value> = theirs.as_array().into_iter().flatten().collect();
    table.same("painted", ms, calls.len() as f64, ours.len() as f64, 0.0);
    for (call, item) in calls.iter().zip(ours) {
        let c = color(call[2].as_str().unwrap_or(""));
        let alpha = c[3] * n(&call[3]);
        let mut colors = |ours: &[f64; 4]| {
            for i in 0..3 {
                table.same("painted.color", ms, c[i], ours[i], 1e-3);
            }
            table.same("painted.alpha", ms, alpha, ours[3], 1e-4);
        };
        match item {
            Item::Fill(at, corners, Paint::Flat(color)) => {
                colors(color);
                let rr = &call[1][0];
                for (i, v) in [at.x, at.y, at.w, at.h, corners[0]].into_iter().enumerate() {
                    table.same("painted.box", ms, n(&rr[i + 1]), v, 1e-3);
                }
            }
            Item::Stroke {
                points,
                width,
                color,
            } => {
                colors(color);
                table.same("painted.stroke", ms, n(&call[4]), *width, 1e-6);
                let path: Vec<[f64; 2]> = call[1]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| [n(&p[0]), n(&p[1])])
                    .collect();
                let long = n(&call[5][0]) - n(&call[6]);
                table.same(
                    "painted.length",
                    ms,
                    long,
                    liquid_glass::path::length(points),
                    1e-3,
                );
                table.same("painted.start", ms, path[0][0], points[0][0], 1e-6);
            }
            _ => table.told("painted.what", ms, &call.to_string(), "something else"),
        }
    }
}

pub fn named(u: &KnobUniforms) -> BTreeMap<String, Vec<f32>> {
    fields(
        include_str!("../../src/knob.wgsl"),
        "struct Lens {",
        bytemuck::cast_slice(bytemuck::bytes_of(u)),
    )
}

/// Plays the recording. `event` may look at an entry of the log before it is handed on; `look` compares
/// what a control looks like on a frame with what was seen of it.
pub fn replay<C: Component>(
    path: &str,
    told: &Value,
    parts: &mut [C],
    canvas: impl Fn(&C) -> &Canvas,
    mut before: impl FnMut(&mut [C], &Value),
    mut look: impl FnMut(&mut Table, f64, &Value, &C),
) -> usize {
    let log = told["log"].as_array().expect("log");
    let mut e = Engine::default();
    (e.dpr, e.window) = (n(&told["dpr"]), [n(&told["size"][0]), n(&told["size"][1])]);
    e.still = told["extra"]["still"] == true;
    let ids: Vec<u64> = told["els"]
        .as_array()
        .expect("els")
        .iter()
        .map(|el| el["canvas"]["id"].as_u64().unwrap_or(u64::MAX))
        .collect();
    let owner = |layer: &Value| {
        let id = told["owners"][layer.as_u64()?.to_string()].as_u64()?;
        ids.iter().position(|i| *i == id)
    };
    // Before the recording the pointer had come and everything had settled.
    let first = n(&log[0][0]) / 1000.0;
    let at = [n(&told["extra"]["from"][0]), n(&told["extra"]["from"][1])];
    for part in parts.iter_mut() {
        part.event(&Event::Move(at), &mut e);
    }
    let frame = |e: &mut Engine, parts: &mut [C], now: f64| {
        let mut all: Vec<&mut dyn Component> =
            parts.iter_mut().map(|p| p as &mut dyn Component).collect();
        e.frame_with(now, &mut all)
    };
    let mut shots = Shots::beside(path, e.dpr);
    if let Some(shots) = &mut shots {
        shots.bare = false;
    }
    let painted = |e: &Engine, parts: &[C]| {
        let mut scene = Scene::default();
        parts.iter().for_each(|p| p.paint(e, &mut scene));
        wordless(scene)
    };
    for i in (0..200).rev() {
        frame(&mut e, parts, first - 0.011 * f64::from(i));
    }
    let mut now = first;
    let mut params = Table::default();
    let mut seen = Table::default();
    let (mut draws, mut bad, mut missed) = (0, 0, 0);
    let mut was: Vec<KnobUniforms> = parts.iter().map(|p| *canvas(p).uniforms()).collect();
    let mut drawn = vec![false; parts.len()];
    let mut away = false;
    for (k, entry) in log.iter().enumerate() {
        let t = n(&entry[0]) / 1000.0;
        let kind = entry[1].as_str().unwrap_or("");
        before(parts, entry);
        if t > now + 1e-9 && matches!(kind, "tick" | "draw" | "paint" | "state") {
            now = t;
            let moving = frame(&mut e, parts, now);
            drawn.fill(false);
            if let Some(shots) = &mut shots {
                shots.frame(painted(&e, parts), &e, now, moving, shot(&log[k..]));
            }
        }
        let ms = (t - first) * 1000.0;
        match kind {
            "draw" => {
                let Some(i) = owner(&entry[6]) else { continue };
                let ours = named(canvas(&parts[i]).uniforms());
                // (Drawn in two parts, it is one draw.)
                if std::mem::replace(&mut drawn[i], true) {
                    continue;
                }
                draws += 1;
                let mut off = false;
                for (k, v) in entry[5].as_object().into_iter().flatten() {
                    let Some(m) = ours.get(k) else {
                        println!("  no {k} in ours");
                        continue;
                    };
                    for (j, x) in v.as_array().into_iter().flatten().enumerate() {
                        let (x, y) = (n(x), f64::from(m[j]));
                        let large = x.abs().max(y.abs()).max(1.0);
                        params.same(&format!("{k}.{j}"), ms, x / large, y / large, SAME);
                        off |= (x - y).abs() > SAME * large;
                    }
                }
                bad += usize::from(off);
            }
            "paint" => {
                if let Some(i) = owner(&entry[2])
                    && entry[3].is_array()
                {
                    let Item::Small(small) = canvas(&parts[i]).small() else {
                        continue;
                    };
                    beneath(&mut seen, ms, &entry[3], &small.back);
                }
            }
            "state" => {
                for (i, part) in parts.iter().enumerate() {
                    let c = canvas(part);
                    // What moved without being drawn on the website.
                    let moved = bytemuck::cast_slice::<_, f32>(bytemuck::bytes_of(c.uniforms()))
                        .iter()
                        .zip(bytemuck::cast_slice::<_, f32>(bytemuck::bytes_of(&was[i])))
                        .any(|(a, b)| (a - b).abs() > SAME as f32 * a.abs().max(1.0));
                    if moved && !drawn[i] && ms > 0.0 {
                        missed += 1;
                        if missed < 4 {
                            println!(
                                "  {ms:.0} ms: control {i} moved here and was not drawn there"
                            );
                        }
                    }
                    was[i] = *c.uniforms();
                    let el = &entry[2][i];
                    if let Item::Small(small) = c.small() {
                        seen.rect("canvas", ms, &el["canvas"]["at"], &small.at, 1e-3);
                    }
                    look(&mut seen, ms, el, part);
                    part.paint(&e, &mut Scene::default());
                }
            }
            "shot" => {}
            _ => {
                e.clock = t;
                // (Only the light follows a pointer out of the window: what lies there takes no press.)
                let out = n(&entry[2]) >= e.window[0] || n(&entry[3]) >= e.window[1];
                if kind == "pointerdown" {
                    away = out;
                }
                let event = match event(entry) {
                    Some(Event::Down(_) | Event::Up(_)) if away => None,
                    other => other,
                };
                if let Some(event) = event {
                    for part in parts.iter_mut() {
                        part.event(&event, &mut e);
                    }
                }
            }
        }
    }
    println!(
        "{draws} draws, {bad} with a parameter off by more than {SAME}; {missed} frames that only we moved on"
    );
    if let Some(shots) = &shots {
        shots.report();
    }
    let off = params.report() + seen.report();
    off + missed
}
