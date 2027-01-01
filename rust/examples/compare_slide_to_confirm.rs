//! Replays recordings of the website's Slide to Confirm and checks every parameter of its glass and every
//! number of its styles: `cargo run --example compare_slide_to_confirm -- slide-compact-dark.json …`.

mod common;
#[path = "common/controls.rs"]
mod controls;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;

use common::{Check, Trace, n};
use controls::{Table, computed};
use liquid_glass::components::slide_to_confirm::{Look, Mark, Size, SlideToConfirm, State};
use liquid_glass::components::{Component, Event};
use liquid_glass::engine::Engine;
use liquid_glass::scene::{Scene, Words};
use liquid_glass::surface::Surface;
use serde_json::{Value, json};

/// A style number is written with two or three decimals: the last of them may differ by one.
const CENT: f64 = 0.0101;
const MIL: f64 = 0.00101;

fn demo(name: &str) -> Value {
    if name.contains("mirror") {
        json!([{"children": "Slide to stop", "size": "xl", "fill": false, "mirror": true, "square": [28.0, 6.0],
            "successLabel": "Stopped", "resetAfter": 2600}])
    } else {
        json!([{"children": "Send", "size": "xl", "pendingLabel": "Sending", "successLabel": "Sent", "resetAfter": 2600}])
    }
}

fn rgb(c: [f64; 4]) -> [f64; 3] {
    [c[0], c[1], c[2]]
}

fn px(v: &Value) -> Option<f64> {
    v.as_str()?.trim().trim_end_matches("px").parse().ok()
}

/// Every number of a text: what a path, a matrix or a filter is made of.
fn numbers(text: &str) -> Vec<f64> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e'))
        .filter_map(|t| t.parse().ok())
        .collect()
}

fn main() {
    let mut off = 0;
    for path in std::env::args().skip(1) {
        println!("{path}");
        off += replay(&path);
    }
    println!("{off} numbers off in all");
}

#[allow(clippy::too_many_lines)]
fn replay(path: &str) -> usize {
    let trace = Trace::load(path);
    let told = &trace.told;
    let extra = &told["extra"];
    let given = match &extra["v"] {
        Value::Null => demo(path),
        v => v.clone(),
    };
    let mut e = Engine::default();
    (e.dpr, e.window) = (n(&told["dpr"]), [n(&told["size"][0]), n(&told["size"][1])]);
    e.still = extra["still"] == true;
    let log = trace.log();
    let start = log.iter().find(|l| l[1] == "state").expect("a state");
    let els = start[2].as_array().expect("its slides");
    let first = n(&log[0][0]) / 1000.0;
    let words = |text: &str, el: &Value| {
        let line = &el["line"];
        let (w, h) = el["text"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t[0] == text)
            .map_or((40.0, 30.0), |t| {
                (
                    n(&t[1][2]),
                    if line.is_array() {
                        n(&line[3])
                    } else {
                        n(&t[1][3])
                    },
                )
            });
        Words::whole(1, [w, h], text)
    };
    // How wide a text was when it was seen later on.
    let later = |i: usize, text: &str, of: &str| {
        log.iter().filter(|l| l[1] == "state").find_map(|l| {
            let el = &l[2][i];
            if of == "said" {
                let s = &el["said"];
                return (s["text"] == text)
                    .then(|| Words::whole(1, [n(&s["at"][2]), n(&s["at"][3])], text));
            }
            el["text"]
                .as_array()?
                .iter()
                .find(|t| t[0] == text)
                .map(|t| Words::whole(1, [n(&t[1][2]), n(&t[1][3])], text))
        })
    };
    let mut ids = Vec::new();
    let mut slides: Vec<SlideToConfirm> = els
        .iter()
        .zip(given.as_array().expect("props"))
        .enumerate()
        .map(|(i, (el, p))| {
            let id = el["canvas"]["id"].as_u64().expect("its canvas") as u32;
            ids.push(id);
            let at = &el["at"];
            let text = p["children"].as_str().unwrap_or("");
            let mut s = SlideToConfirm::new(
                id,
                [controls::px(&at[0]), controls::px(&at[1])],
                controls::px(&at[2]),
                words(text, el),
            );
            s.size = match p["size"].as_str() {
                Some("sm") => Size::Sm,
                Some("lg") => Size::Lg,
                Some("xl") => Size::Xl,
                _ => Size::Md,
            };
            let said = |k: &str, of: &str| p[k].as_str().and_then(|t| later(i, t, of));
            s.pending_label = said("pendingLabel", "said");
            s.success_label = said("successLabel", "said");
            s.error_label = said("errorLabel", "text");
            s.reset_after = n(&p["resetAfter"]) / 1000.0;
            s.threshold = p["threshold"].as_f64().unwrap_or(0.9);
            s.hint = p["hint"] != false;
            s.shimmer = p["shimmer"] != false;
            s.fill = p["fill"] != false;
            s.mirror = p["mirror"] == true;
            s.disabled = p["disabled"] == true;
            s.mark = if let Some(v) = p["square"].as_array() {
                Some(Mark::Square(n(&v[0]), n(&v[1])))
            } else {
                p["icon"].is_string().then_some(Mark::Square(16.0, 0.0))
            };
            s.dark = trace.dark();
            s.surface = match extra["surface"].as_str() {
                Some("liquid") => Surface::Liquid,
                Some("frosted") => Surface::Frosted,
                _ => Surface::Hybrid,
            };
            s.fill_ink = rgb(computed(el["fillc"][0].as_str().unwrap_or("")));
            // (The original asks a canvas for the colour it gives its glass, and is told in whole numbers.)
            s.fill_color = rgb(computed(el["fillc"][1].as_str().unwrap_or("")))
                .map(|v| (v * 255.0).round() / 255.0);
            // (The page's colour is nowhere in the recording but in the draws.)
            if let Some((_, l)) = log
                .iter()
                .enumerate()
                .find(|(k, l)| l[1] == "draw" && trace.owner[*k] == Some(id))
            {
                let c = &l[5]["uSurface"];
                s.page = [n(&c[0]), n(&c[1]), n(&c[2])];
            }
            s
        })
        .collect();
    let from = [n(&extra["from"][0]), n(&extra["from"][1])];
    // (Where the pointer had not come to this page before, the light begins with the first move in the recording.)
    let came = log
        .iter()
        .find(|l| l[1] == "draw")
        .is_none_or(|l| n(&l[5]["uLightMix"][0]) > 0.5);
    for s in slides.iter_mut().filter(|_| came) {
        s.event(&Event::Move(from), &mut e);
    }
    let frame = |e: &mut Engine, slides: &mut [SlideToConfirm], now: f64| {
        let mut all: Vec<&mut dyn Component> =
            slides.iter_mut().map(|p| p as &mut dyn Component).collect();
        e.frame_with(now, &mut all)
    };
    let mut shots = pixels::Shots::beside(path, e.dpr);
    if let Some(shots) = &mut shots {
        shots.bare = false;
    }
    // Long before the recording begins: the pictures of the surroundings are older than what the next waits for.
    for i in (0..400).rev() {
        for s in &mut slides {
            s.nudge_at(f64::INFINITY);
        }
        let now = first - 0.011 * f64::from(i);
        let moving = frame(&mut e, &mut slides, now);
        // (The first picture and the one at rest are taken and fade in, and then a few more frames.)
        if let Some(shots) = shots.as_mut().filter(|_| i > 240 && i % 3 == 0 || i < 12) {
            let mut scene = Scene::default();
            slides.iter().for_each(|s| s.paint(&e, &mut scene));
            shots.frame(controls::wordless(scene), &e, now, moving, None);
        }
    }
    // What had been running before: the light over the label.
    for (i, s) in slides.iter_mut().enumerate() {
        let shift = els[i]["lit"]["transform"]
            .as_str()
            .map(numbers)
            .and_then(|m| m.get(4).copied());
        s.phases(
            shift.map(|x| (0.75 - x / s.label.size[0]) / 1.5 * 2.0),
            None,
        );
    }
    let nudges = nudges(log, els.len());
    let mut params = Check::default();
    params.show = true;
    let mut seen = Table::default();
    let mut now = first;
    let mut drawn = vec![false; slides.len()];
    let mut turning = vec![false; slides.len()];
    let mut extra_draws = 0;
    // (Where keys are pressed the slide has been given the focus before.)
    if log.iter().any(|l| l[1] == "keydown") {
        slides[0].focus(true);
    }
    for (k, entry) in log.iter().enumerate() {
        let t = n(&entry[0]) / 1000.0;
        let kind = entry[1].as_str().unwrap_or("");
        if t > now + 1e-9 && matches!(kind, "tick" | "draw" | "state") {
            // What the page's own action has answered by this frame is known to it already.
            if let Some(state) = log[k..].iter().find(|l| l[1] == "state") {
                for (i, s) in slides.iter_mut().enumerate() {
                    let goal = state[2][i]["state"].as_str().unwrap_or("");
                    if s.state() == State::Pending && goal == "success" {
                        s.succeed();
                    } else if s.state() == State::Pending && goal == "idle" {
                        s.fail();
                    }
                }
            }
            now = t;
            for (s, due) in slides.iter_mut().zip(&nudges) {
                let due = due.iter().any(|d| (d - t).abs() < 1e-6);
                s.nudge_at(if due { t } else { f64::INFINITY });
            }
            let moving = frame(&mut e, &mut slides, now);
            drawn.fill(false);
            if let Some(shots) = &mut shots {
                let mut scene = Scene::default();
                slides.iter().for_each(|s| s.paint(&e, &mut scene));
                let shot = controls::shot(&log[k..]);
                shots.frame(controls::wordless(scene), &e, now, moving, shot);
            }
        }
        let ms = (t - first) * 1000.0;
        match kind {
            "draw" => {
                let Some(i) = trace.owner[k].and_then(|o| ids.iter().position(|id| *id == o))
                else {
                    continue;
                };
                drawn[i] = true;
                match e.uniforms(ids[i]) {
                    Some(u) => params.draw(ms, ids[i], &entry[5], &u),
                    None => extra_draws += 1,
                }
            }
            "state" => {
                for (i, s) in slides.iter_mut().enumerate() {
                    if s.take_confirm() {
                        // (An action that is done at once has answered before the next frame.)
                        if entry[2][i]["state"] == "success" {
                            s.succeed();
                        }
                    }
                    // (With the time held, the recording's spinner stands until it is seen and turns on from there: in a
                    // browser it goes on all the while. So only how fast it turns is compared.)
                    let spins = s.look().spinner > 0.0;
                    if spins && !std::mem::replace(&mut turning[i], spins) {
                        let m = entry[2][i]["spin"]
                            .as_str()
                            .map(numbers)
                            .unwrap_or_default();
                        let at = |i: usize| m.get(i).copied().unwrap_or(0.0);
                        let turn = at(1).atan2(at(0)).rem_euclid(std::f64::consts::TAU);
                        s.phases(None, Some(turn / std::f64::consts::TAU * 0.8));
                    }
                    turning[i] = spins;
                    compare(&mut seen, ms, &entry[2][i], s);
                    s.paint(&e, &mut Scene::default());
                }
            }
            // (A picture of the page that the browser had to wait for has come: the original measures everything again.)
            "measured" => {
                if let Some(s) = entry[2].as_u64().and_then(|i| slides.get_mut(i as usize)) {
                    s.measure();
                }
            }
            "shot" => {}
            _ => {
                e.clock = t;
                if let Some(event) = controls::event(entry) {
                    for s in &mut slides {
                        s.event(&event, &mut e);
                    }
                }
            }
        }
    }
    if let Some(shots) = &shots {
        shots.report();
    }
    params.report();
    if extra_draws > 0 {
        println!("{extra_draws} draws where ours has no glass");
    }
    seen.report() + params.bad + extra_draws
}

/// When each thumb moved with nobody touching it: on the frame after its interval had run out.
fn nudges(log: &[Value], count: usize) -> Vec<Vec<f64>> {
    let mut out = vec![Vec::new(); count];
    // (For how many frames each has stood at the start: one that swings back passes it too.)
    let mut rested = vec![11; count];
    let mut quiet = true;
    for l in log {
        match l[1].as_str().unwrap_or("") {
            "keydown" => quiet = false,
            "keyup" => quiet = true,
            "state" => {
                for (i, rested) in rested.iter_mut().enumerate() {
                    let x = translate(&l[2][i]["thumb"]);
                    if quiet
                        && *rested > 10
                        && x > 0.0
                        && l[2][i]["state"] == "idle"
                        && l[2][i]["cursor"] != "grabbing"
                    {
                        out[i].push(n(&l[0]) / 1000.0);
                    }
                    *rested = if x == 0.0 { *rested + 1 } else { 0 };
                }
            }
            _ => {}
        }
    }
    out
}

fn translate(part: &Value) -> f64 {
    part["translate"]
        .as_str()
        .map(numbers)
        .and_then(|v| v.first().copied())
        .unwrap_or(0.0)
}

fn scale(part: &Value) -> [f64; 2] {
    let v = part["scale"].as_str().map(numbers).unwrap_or_default();
    let x = v.first().copied().unwrap_or(1.0);
    [x, v.get(1).copied().unwrap_or(x)]
}

fn path(seen: &mut Table, name: &str, ms: f64, theirs: &Value, ours: Option<&String>) {
    let theirs = theirs.as_str().unwrap_or("");
    let drawn = theirs.starts_with("path(");
    seen.same(
        &format!("{name}.is"),
        ms,
        f64::from(u8::from(drawn)),
        f64::from(u8::from(ours.is_some())),
        0.0,
    );
    if let (true, Some(ours)) = (drawn, ours) {
        let (a, b) = (numbers(theirs), numbers(ours));
        seen.same(
            &format!("{name}.count"),
            ms,
            a.len() as f64,
            b.len() as f64,
            0.0,
        );
        for (x, y) in a.iter().zip(&b) {
            seen.same(name, ms, *x, *y, 0.101);
        }
    }
}

fn compare(seen: &mut Table, ms: f64, el: &Value, s: &SlideToConfirm) {
    let look: &Look = s.look();
    let of = |part: &str, style: &str| {
        el[part][style]
            .as_str()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(f64::NAN)
    };
    let state = match s.state() {
        State::Idle => "idle",
        State::Pending => "pending",
        State::Success => "success",
    };
    seen.told("state", ms, el["state"].as_str().unwrap_or(""), state);
    seen.same("thumb", ms, translate(&el["thumb"]), look.thumb, CENT);
    let (a, b) = (scale(&el["disc"]), look.disc_scale);
    seen.same("disc.w", ms, a[0], b[0], MIL);
    seen.same("disc.h", ms, a[1], b[1], MIL);
    seen.same(
        "left",
        ms,
        px(&el["track"]["left"]).unwrap_or(0.0),
        look.track[0],
        CENT,
    );
    seen.same(
        "right",
        ms,
        px(&el["track"]["right"]).unwrap_or(0.0),
        look.track[1],
        CENT,
    );
    seen.same("bed", ms, of("bed", "opacity"), look.bed, MIL);
    seen.same("done", ms, of("done", "opacity"), look.done, MIL);
    path(
        seen,
        "bed path",
        ms,
        &el["bed"]["clip"],
        look.bed_path.as_ref(),
    );
    path(
        seen,
        "fill path",
        ms,
        &el["fill"]["clip"],
        look.fill_path.as_ref(),
    );
    seen.same("fill.x", ms, translate(&el["fill"]), look.fill[0], CENT);
    seen.same(
        "fill.w",
        ms,
        px(&el["fill"]["width"]).unwrap_or(0.0),
        look.fill[1],
        CENT,
    );
    let veil = if el["fill"]["visibility"] == "hidden" {
        0.0
    } else {
        of("fill", "opacity")
    };
    seen.same("veil", ms, veil, look.veil, MIL);
    seen.same("label.x", ms, translate(&el["label"]), look.label, CENT);
    seen.same("fade", ms, of("label", "opacity"), look.fade, MIL);
    seen.same("copy.x", ms, translate(&el["copy"]), look.copy, CENT);
    seen.same("status", ms, of("status", "opacity"), look.status, MIL);
    for (name, ours) in [
        ("mark", look.mark),
        ("spinner", look.spinner),
        ("check", look.check),
    ] {
        seen.same(name, ms, of(name, "opacity"), ours, MIL);
    }
    if s.mark.is_none() {
        let theirs = numbers(&el["ink"][0].as_str().unwrap_or("").replace(['M', 'L'], " "));
        for (x, y) in theirs.iter().zip(look.ink) {
            seen.same("ink", ms, *x, y, CENT);
        }
    } else {
        for (name, ours) in [("glyph", look.leaves), ("check", look.comes)] {
            seen.same(
                &format!("{name}.scale"),
                ms,
                scale(&el[name])[0],
                ours[0],
                MIL,
            );
            let blur = el[name]["filter"]
                .as_str()
                .map(numbers)
                .and_then(|v| v.first().copied())
                .unwrap_or(0.0);
            seen.same(&format!("{name}.blur"), ms, blur, ours[1], CENT);
        }
    }
    let (color, glow) = s.mark_color();
    let theirs = computed(el["thumb"]["color"].as_str().unwrap_or(""));
    for i in 0..3 {
        seen.same("mark.color", ms, theirs[i], color[i], 0.004);
    }
    // `drop-shadow(rgba(…) 0px 0px 5px)`
    let shadow = el["mark"]["filter"]
        .as_str()
        .map(numbers)
        .unwrap_or_default();
    seen.same(
        "mark.glow",
        ms,
        shadow.last().copied().unwrap_or(0.0),
        5.0 * glow,
        0.01,
    );
    seen.same(
        "value",
        ms,
        el["value"]
            .as_str()
            .and_then(|v| v.parse().ok())
            .unwrap_or(f64::NAN),
        look.value,
        0.0,
    );
    if let (Some(lit), Some(band)) = (el["lit"]["transform"].as_str(), s.band()) {
        let wide = s.label.size[0];
        let x = numbers(lit).get(4).copied().unwrap_or(0.0);
        seen.same("band", ms, x / wide, 0.75 - 1.5 * band, 1e-3);
    }
    if look.spinner > 0.0
        && let Some(m) = el["spin"].as_str().map(numbers)
        && m.len() >= 2
    {
        let (sin, cos) = (s.spun() * std::f64::consts::TAU).sin_cos();
        seen.same("spin.cos", ms, m[0], cos, 2e-3);
        seen.same("spin.sin", ms, m[1], sin, 2e-3);
    }
    if let Some((words, come)) = s.said() {
        let said = &el["said"];
        seen.told("said", ms, said["text"].as_str().unwrap_or(""), &words.says);
        seen.same(
            "said.opacity",
            ms,
            said["opacity"]
                .as_str()
                .and_then(|v| v.parse().ok())
                .unwrap_or(f64::NAN),
            come,
            2e-3,
        );
        let blur = said["filter"]
            .as_str()
            .map(numbers)
            .and_then(|v| v.first().copied())
            .unwrap_or(0.0);
        let down = said["transform"]
            .as_str()
            .map(numbers)
            .and_then(|v| v.get(5).copied())
            .unwrap_or(0.0);
        let most = if said["transform"] == "none" && come < 1.0 && blur == 0.0 {
            0.0
        } else {
            1.0
        };
        seen.same("said.blur", ms, blur, 3.0 * (1.0 - come) * most, 0.01);
        seen.same("said.down", ms, down, 4.0 * (1.0 - come) * most, 0.01);
    }
}
