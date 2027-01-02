//! Replays recordings of the website's Accordion page against [`liquid_glass::components::accordion`]:
//! the same pointer and keys at the same times, then the shader's parameters of every draw and the
//! boxes, opacities, transforms and blurs of every element, side by side.
//!
//! `cargo run --example compare_accordion -- recording.json …` (`show` prints the first differences;
//! `one.json+two.json` goes on with the second where the first ended)
//!
//! Beside what `common` reads, the log has `css` (element, what the browser computes for it; only when that
//! changed), `gone` (kind, how many of it are left) and `shown` (the frame is over; the text of what has the focus).

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;

use std::collections::BTreeMap;

use common::{Check, Trace, n};
use liquid_glass::components::accordion::{
    Accordion, Align, Control, Entry, Focus, Setup, Variant,
};
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::Engine;
use liquid_glass::scene::{Rect, Scene, Words};
use liquid_glass::surface::Surface;
use pixels::Shots;
use serde_json::Value;

type Said = BTreeMap<String, Value>;

/// The worst difference of each kind of style, and how often it was looked at.
#[derive(Default)]
struct Styles {
    worst: BTreeMap<String, (f64, String)>,
    count: usize,
    show: bool,
    shown: usize,
}

impl Styles {
    fn same(&mut self, ms: f64, what: &str, kind: &str, theirs: f64, ours: f64) {
        self.count += 1;
        let d = (theirs - ours).abs();
        let w = self.worst.entry(kind.to_string()).or_default();
        if d > w.0 {
            *w = (
                d,
                format!("{what} at {ms:.0} ms: theirs {theirs:.5}, ours {ours:.5}"),
            );
        }
        if self.show && d > 2e-3 && self.shown < 40 {
            self.shown += 1;
            println!("  {ms:.1} ms {what} {kind}: theirs {theirs:.5}, ours {ours:.5}");
        }
    }
    fn rect(&mut self, ms: f64, what: &str, theirs: &Value, ours: Rect) {
        for (i, v) in [ours.x, ours.y, ours.w, ours.h].into_iter().enumerate() {
            self.same(ms, what, "box", n(&theirs["at"][i]), v);
        }
    }
    fn report(&self) {
        println!(
            "{} style numbers; the worst difference of each kind:",
            self.count
        );
        for (kind, (d, at)) in &self.worst {
            println!("  {kind:14} {d:.6}  {at}");
        }
    }
}

fn rect(v: &Value) -> Rect {
    let at = &v["at"];
    Rect::new(n(&at[0]), n(&at[1]), n(&at[2]), n(&at[3]))
}

/// The first number of a CSS value: `blur(1.5px)`, `30.7deg`, `none`.
fn number(v: &Value) -> f64 {
    let s = v.as_str().unwrap_or("");
    let digits = |c: char| c.is_ascii_digit() || "+-.e".contains(c);
    let from = s
        .find(|c: char| c.is_ascii_digit() || c == '-')
        .unwrap_or(s.len());
    let s = &s[from..];
    let to = s.find(|c| !digits(c)).unwrap_or(s.len());
    s[..to].parse().unwrap_or(0.0)
}

/// A `scale`: none is 1.
fn part(v: &Value) -> f64 {
    if v == "none" { 1.0 } else { number(v) }
}

fn key(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => Key::Enter,
        " " => Key::Space,
        "Escape" => Key::Escape,
        "Tab" => Key::Tab,
        _ => return None,
    })
}

fn words(size: [f64; 2]) -> Words {
    Words::whole(0, size, "")
}

fn main() {
    let show = std::env::args().any(|a| a == "show");
    for path in std::env::args().skip(1).filter(|a| a != "show") {
        println!("── {path}");
        let mut parts = path.split('+').map(Trace::load);
        let Some(mut trace) = parts.next() else {
            continue;
        };
        for mut next in parts {
            trace.owner.append(&mut next.owner);
            if let (Some(log), Some(more)) = (
                trace.told["log"].as_array_mut(),
                next.told["log"].as_array_mut(),
            ) {
                log.append(more);
            }
        }
        replay(&trace, &path, show);
    }
}

fn replay(trace: &Trace, path: &str, show: bool) {
    let log = trace.log();
    // (What the page was given besides its defaults.)
    let opts = &trace.told["extra"];
    let quick = path.contains("quick");
    let dpr = opts["dpr"].as_f64().unwrap_or(1.5);
    let mut shots = Shots::beside(path, dpr);
    let start = n(&log[0][0]);
    let first: Said = log
        .iter()
        .take_while(|l| n(&l[0]) == start)
        .filter(|l| l[1] == "css")
        .filter_map(|l| Some((l[2].as_str()?.to_string(), l[3].clone())))
        .collect();
    let all = |kind: &str| -> Vec<&Value> {
        (0..)
            .map_while(|i| first.get(&format!("{kind}.{i}")))
            .collect()
    };
    let (items, labels) = (all("item"), all("label"));
    let tiles = !first.contains_key("root.0");
    // How large the content of each is, from the panels that were ever open: a panel stands in its item.
    let mut content: BTreeMap<usize, [f64; 2]> = BTreeMap::new();
    let mut now: Said = Said::new();
    for l in log {
        match l[1].as_str() {
            Some("css") => {
                now.insert(l[2].as_str().unwrap_or("").to_string(), l[3].clone());
            }
            Some("shown") => {
                for (k, v) in now.iter().filter(|(k, _)| k.starts_with("content")) {
                    let panel = rect(&now[&k.replace("content", "panel")]);
                    let over = |i: &usize| {
                        let at = rect(&now[&format!("item.{i}")]);
                        panel.y >= at.y - 0.01 && panel.y < at.y + at.h.max(1.0) - 0.01
                    };
                    if let Some(i) = (0..items.len()).find(over) {
                        content.entry(i).or_insert([n(&v["w"]), n(&v["h"])]);
                    }
                }
            }
            Some("gone") => {
                let (kind, left) = (l[2].as_str().unwrap_or(""), n(&l[3]) as usize);
                now.retain(|k, _| {
                    let mut parts = k.split('.');
                    parts.next() != Some(kind)
                        || parts
                            .next()
                            .is_none_or(|i| i.parse::<usize>().is_ok_and(|i| i < left))
                });
            }
            _ => {}
        }
    }
    let views = trace.told["views"].as_array().cloned().unwrap_or_default();
    let view = |at: Rect| {
        let [x, y] = at.middle();
        let on = |v: &&Value| {
            (n(&v["x"]) + n(&v["rw"]) / 2.0 - x).abs() < 0.3
                && (n(&v["y"]) + n(&v["rh"]) / 2.0 - y).abs() < 0.3
        };
        views.iter().find(on).map_or(900, |v| n(&v["id"]) as u32)
    };
    let entries: Vec<Entry> = (0..items.len())
        .map(|i| {
            let (at, [w, h]) = (
                rect(labels[i]),
                content.get(&i).copied().unwrap_or([400.0, 104.0]),
            );
            Entry {
                id: view(rect(items[i])),
                label: words(if tiles {
                    [200.0, at.h - 20.0]
                } else {
                    // (An open one's label is hidden, and smaller.)
                    [at.w / part(&labels[i]["scale"]) - 86.0, 24.0]
                }),
                content: words(if tiles {
                    [w, h - 10.0]
                } else {
                    [w - 56.0, h - 56.0]
                }),
                disabled: opts["off"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| n(x) as usize == i)),
                ..Entry::default()
            }
        })
        .collect();
    let ids: Vec<u32> = entries.iter().map(|e| e.id).collect();
    // The page's colour under the glass, as the website found it. (A program may be tried out with nothing first.)
    let behind = log
        .iter()
        .zip(&trace.owner)
        .find(|(l, o)| l[1] == "draw" && o.is_some() && n(&l[5]["uSize"][0]) > 0.0)
        .map_or([0.0; 3], |(l, _)| {
            [0, 1, 2].map(|i| n(&l[5]["uSurface"][i]))
        });
    let dark = trace.dark();
    let mut engine = Engine::default();
    let window = match &opts["view"] {
        Value::Null => [1440.0, 900.0],
        v => [n(&v[0]), n(&v[1])],
    };
    (engine.dpr, engine.window) = (dpr, window);
    let setup = Setup {
        variant: if tiles {
            Variant::Tiles
        } else {
            Variant::Pills
        },
        quick,
        dark,
        behind,
        multiple: opts["multiple"] == true,
        collapsible: opts["collapsible"] != false,
        bounce: opts["bounce"] != false,
        disabled: opts["disabled"] == true,
        tint: opts["tint"].as_f64(),
        blur: opts["blur"].as_f64().unwrap_or(Setup::default().blur),
        surface: match opts["surface"].as_str() {
            Some("liquid") => Some(Surface::Liquid),
            Some("frosted") => Some(Surface::Frosted),
            Some("hybrid") => Some(Surface::Hybrid),
            _ => None,
        },
        ..Setup::default()
    };
    let top = rect(items[0]);
    let room = if tiles {
        let margin = |i: usize, side: &str| number(&items[i][side]);
        let last = items.len() - 1;
        let over = top.y - margin(0, "margin-top");
        let end = rect(items[last]);
        let under = end.y + end.h + margin(last, "margin-bottom");
        // (30rem tall, and the block in its middle.)
        Rect::new(top.x, (over + under) / 2.0 - 240.0, top.w, 480.0)
    } else {
        let root = rect(&first["root.0"]);
        Rect::new(top.x, root.y, 400.0, root.h)
    };
    let open: Vec<u32> = (0..items.len())
        .filter(|i| !items[*i]["@data-open"].is_null())
        .map(|i| ids[i])
        .collect();
    let mut it =
        Accordion::new(setup, entries, room, Align::Center, &mut engine).opened(&open, &mut engine);
    let controls = [Control::Previous, Control::Next, Control::Close];
    let mut knobs = Vec::new();
    for (c, at) in controls.iter().zip(all("control")) {
        let [x, y] = rect(at).middle();
        let id = view(rect(at));
        it = it.with_control(*c, id, [x - 18.0, y - 18.0], &mut engine);
        knobs.push(id);
    }

    // The pointer has been on the page for a while, in its corner.
    it.event(&Event::Move([5.0; 2]), &mut engine);
    for i in (1..200).rev() {
        // (The page had been there for longer than AROUND_WAIT, which a picture of the surroundings waits at most.)
        let before = if i < 20 { 0.0 } else { 2000.0 };
        let now = (start - before - f64::from(i) * 11.0) / 1000.0;
        let moving = engine.frame_with(now, &mut [&mut it]);
        // (As long as a picture of the surroundings takes to come and to fade in.)
        if let Some(shots) = shots.as_mut().filter(|_| i < 120) {
            shots.frame(painted(&it, &engine), &engine, now, moving, None);
        }
    }

    let mut check = Check::default();
    check.show = show;
    let mut styles = Styles {
        show,
        ..Styles::default()
    };
    let (mut theirs, mut frame, mut lost) = (Said::new(), -1.0, 0);
    let mut pointer = [5.0; 2];
    for (at, (l, owner)) in log.iter().zip(&trace.owner).enumerate() {
        let (ms, kind) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        if matches!(kind, "tick" | "draw" | "copy" | "shown") && ms != frame {
            frame = ms;
            let moving = engine.frame_with(ms / 1000.0, &mut [&mut it]);
            if let Some(shots) = &mut shots {
                let here = log[at..].iter().take_while(|l| n(&l[0]) == ms);
                let shot = here.filter(|l| l[1] == "shot").find_map(|l| l[2].as_str());
                // (With the shadow round an item.)
                shots.around = it.looks().iter().map(|l| l.at.grown(10.0)).collect();
                shots.frame(painted(&it, &engine), &engine, ms / 1000.0, moving, shot);
            }
        }
        let at = [n(&l[2]), n(&l[3])];
        let said = |down: bool| {
            key(l[5].as_str().unwrap_or("")).map(|key| Event::Key {
                key,
                down,
                shift: false,
            })
        };
        let event = match kind {
            "pointermove" => Some(Event::Move(at)),
            "pointerdown" => Some(Event::Down(at)),
            "pointerup" => Some(Event::Up(at)),
            "keydown" => said(true),
            "keyup" => said(false),
            _ => None,
        };
        if let Some(event) = event {
            if let Event::Move(at) | Event::Down(at) | Event::Up(at) = event {
                pointer = at;
            }
            it.event(&event, &mut engine);
        }
        if kind == "pointerleave" && at == pointer {
            // What lay under a pointer at rest has gone: the browser looks again when it likes.
            it.event(&Event::Move(at), &mut engine);
        }
        match kind {
            "draw" => {
                let Some(id) = owner.filter(|o| ids.contains(o) || knobs.contains(o)) else {
                    continue;
                };
                match engine.uniforms(id) {
                    Some(u) => check.draw(ms - start, id, &l[5], &u),
                    None => lost += 1,
                }
            }
            "css" => {
                theirs.insert(l[2].as_str().unwrap_or("").to_string(), l[3].clone());
            }
            "gone" => {
                let (kind, left) = (l[2].as_str().unwrap_or(""), n(&l[3]) as usize);
                theirs.retain(|k, _| {
                    let mut parts = k.split('.');
                    parts.next() != Some(kind)
                        || parts
                            .next()
                            .is_none_or(|i| i.parse::<usize>().is_ok_and(|i| i < left))
                });
            }
            "shown" => {
                compare(&it, &theirs, tiles, ms - start, &mut styles);
                let name = l[2].as_str().unwrap_or("");
                let ours = match it.focus() {
                    Some(Focus::Label(id)) | Some(Focus::Card(id)) => {
                        views.iter().find(|v| n(&v["id"]) as u32 == id)
                    }
                    Some(Focus::Control(c)) => {
                        let i = controls.iter().position(|x| *x == c).unwrap_or(0);
                        views.iter().find(|v| n(&v["id"]) as u32 == knobs[i])
                    }
                    None => None,
                };
                let ours = ours.map_or("", |v| v["text"].as_str().unwrap_or(""));
                // (A card is called by its name and a full stop.)
                let short = |s: &str| {
                    s.chars()
                        .take_while(|c| c.is_alphanumeric())
                        .collect::<String>()
                };
                let is = |v: &Value| {
                    let text = v["text"].as_str().unwrap_or("");
                    let rest = name.strip_prefix(text).filter(|_| !text.is_empty());
                    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(". "))
                };
                let card = matches!(it.focus(), Some(Focus::Card(_)));
                // (With no focus in the accordion it is on the page, or on a button of it. A card without a name is
                // called by what it says.)
                let same = match ours.is_empty() {
                    true => !views.iter().any(is),
                    false if card && !views.iter().any(is) => name.len() > 30,
                    false => short(name) == short(ours),
                };
                styles.same(
                    ms - start,
                    &format!("focus ({name} / {ours})"),
                    "focus",
                    1.0,
                    f64::from(u8::from(same)),
                );
            }
            _ => {}
        }
    }
    check.report();
    if lost > 0 {
        println!("{lost} draws of glass that has no shape here");
    }
    styles.report();
    if let Some(shots) = shots {
        shots.report();
    }
}

fn painted(it: &Accordion, engine: &Engine) -> Scene {
    let mut scene = Scene::default();
    it.paint(engine, &mut scene);
    scene
}

/// Every element of the page as the browser had it on this frame, and as the component has it.
fn compare(it: &Accordion, theirs: &Said, tiles: bool, ms: f64, styles: &mut Styles) {
    let looks = it.looks();
    for (i, look) in looks.iter().enumerate() {
        let what = format!("item {i}");
        if let Some(v) = theirs.get(&format!("item.{i}")) {
            styles.rect(ms, &what, v, look.at);
            styles.same(
                ms,
                &what,
                "top corner",
                number(&v["border-top-left-radius"]),
                look.corners[0],
            );
            if tiles {
                styles.same(
                    ms,
                    &what,
                    "low corner",
                    number(&v["border-bottom-left-radius"]),
                    look.corners[2],
                );
            }
        }
        if let Some(v) = theirs.get(&format!("label.{i}")) {
            let (l, s) = (look.label, look.label_scale);
            let at = Rect::new(l.x, l.y + l.h * (1.0 - s) / 2.0, l.w * s, l.h * s);
            styles.rect(ms, &format!("label {i}"), v, at);
            if !tiles {
                styles.same(
                    ms,
                    &format!("label {i}"),
                    "label fades",
                    // (Out of sight it may be as opaque as it likes.)
                    if v["visibility"] == "hidden" {
                        0.0
                    } else {
                        number(&v["opacity"])
                    },
                    look.label_opacity,
                );
            }
        }
        if let Some(v) = theirs.get(&format!("arrow.{i}")) {
            styles.same(
                ms,
                &format!("arrow {i}"),
                "arrow turns",
                number(&v["rotate"]),
                look.turned,
            );
        }
    }
    let there: Vec<(usize, _)> = looks.iter().enumerate().filter(|(_, l)| l.there).collect();
    let count = theirs.keys().filter(|k| k.starts_with("panel.")).count();
    styles.same(
        ms,
        "panels",
        "panels there",
        count as f64,
        there.len() as f64,
    );
    for (k, (i, look)) in there.iter().enumerate() {
        if let Some(v) = theirs.get(&format!("panel.{k}")) {
            styles.rect(ms, &format!("panel {i}"), v, look.panel);
        }
        if let Some(v) = theirs.get(&format!("content.{k}")) {
            let what = format!("content {i}");
            styles.same(
                ms,
                &what,
                "content fades",
                number(&v["opacity"]),
                look.opacity,
            );
            styles.same(ms, &what, "blur", number(&v["filter"]), look.blur);
            if !tiles {
                styles.same(ms, &what, "box", n(&v["at"][1]), look.panel.y + look.down);
            }
        }
    }
    for (i, c) in [Control::Previous, Control::Next, Control::Close]
        .into_iter()
        .enumerate()
    {
        if let (Some(v), Some([fade, scale])) =
            (theirs.get(&format!("control.{i}")), it.control_look(c))
        {
            let what = format!("control {i}");
            styles.same(ms, &what, "control fades", number(&v["opacity"]), fade);
            styles.same(ms, &what, "control grows", part(&v["scale"]), scale);
        }
    }
}
