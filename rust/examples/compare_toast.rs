//! Replays recordings of the website's Toast page against [`liquid_glass::components::toast`]: the same pointer, keys
//! and news at the same times, then the shader's parameters of every draw (of the glass and of the page's lean), and
//! the boxes, opacities and blurs of everything that moves, side by side.
//!
//! `cargo run --example compare_toast -- recording.json …` (`show` prints the first differences)

mod common;

use std::collections::BTreeMap;

use common::panes::{Flat, Said, Styles, flat, ink, number, numbers, rect, words};
use common::{Check, SAME, Trace, fields, n};
use liquid_glass::components::toast::{Kind, Mark, Toast, ToastId, Toaster};
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Item, Owner, Rect, Scene};
use serde_json::Value;

const FIRST: Id = 100;
const LESS: u32 = 1;
const CLEAR: u32 = 2;
const NAME: u32 = 3;
const PARTS: [&str; 4] = ["title", "text", "action", "disc"];

/// A toast of the recording: its element, and those in it.
struct Theirs {
    key: String,
    parts: BTreeMap<String, String>,
    all: Vec<String>,
    id: ToastId,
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

fn kind(v: &Value) -> Kind {
    match v["@data-type"].as_str().unwrap_or("") {
        "success" => Kind::Success,
        "info" => Kind::Info,
        "warning" => Kind::Warning,
        "error" => Kind::Error,
        "loading" => Kind::Loading,
        _ => Kind::Plain,
    }
}

/// What a toast of theirs says: its elements, each as large as it is laid out.
fn content(of: &Theirs, said: &Said, n_th: u32) -> Toast {
    let host = &said[&of.key];
    let scale = number(&host["sc"], 1.0);
    let size = |name: &str| {
        let r = rect(said.get(of.parts.get(name)?)?);
        (r.w > 0.0).then_some([r.w / scale, r.h / scale])
    };
    let text = |i: usize, size: [f64; 2]| Some(words(n_th * 10 + i as u32, size));
    let mut toast = Toast {
        kind: kind(host),
        title: size("title").and_then(|s| text(0, s)),
        description: size("text").and_then(|s| text(1, s)),
        action: size("action").and_then(|[w, _]| text(2, [w - 28.0, 19.5])),
        ..Toast::default()
    };
    if let Some(size) = size("disc") {
        let item = Item::Ink(
            n_th * 10 + 3,
            Rect::new(0.0, 0.0, size[0], size[1]),
            [1.0; 4],
        );
        toast.mark = Mark::Own(size, vec![item]);
    }
    let lines: f64 = [&toast.title, &toast.description]
        .into_iter()
        .flatten()
        .map(|w| w.size[1])
        .sum();
    let both = toast.title.is_some() && toast.description.is_some();
    let tall = number(&host["--toast-height"], 70.5);
    toast.inset =
        ((tall - 26.0 - lines - if both { 2.0 } else { 0.0 }) / 2.0 * 64.0).round() / 64.0;
    if toast.inset < 1.0 {
        toast.inset = 0.0;
    }
    toast
}

fn main() {
    let show = std::env::args().any(|a| a == "show");
    for path in std::env::args().skip(1).filter(|a| a != "show") {
        println!("── {path}");
        replay(&Trace::load(&path), show);
    }
}

fn replay(trace: &Trace, show: bool) {
    let log = trace.log();
    let start = n(&log[0][0]);
    let window = [n(&trace.told["view"][0]), n(&trace.told["view"][1])];
    let behind = log
        .iter()
        .find(|l| l[1] == "draw" && !l[5]["uSurface"].is_null())
        .map_or([0.0; 3], |l| [0, 1, 2].map(|i| n(&l[5]["uSurface"][i])));
    let first = |name: &str, nth: usize| {
        let at = log.iter().filter(|l| {
            l[1] == "css"
                && l[2]
                    .as_str()
                    .is_some_and(|k| k.split('#').next() == Some(name))
        });
        at.map(|l| &l[3]).nth(nth)
    };
    let word = |nth: usize, or: f64| {
        let r = first("hpart", nth).map(rect).unwrap_or_default();
        [if r.w > 0.0 { r.w } else { or }, 19.5]
    };
    let mut it = Toaster::new(
        FIRST,
        window,
        behind,
        words(LESS, word(0, 63.4375)),
        words(CLEAR, word(2, 33.5)),
    );
    if let Some(r) = first("name", 0).map(rect) {
        it.title = (r.h > 0.0).then(|| words(NAME, [r.w, r.h]));
    }
    let mut engine = Engine::default();
    (engine.dpr, engine.window) = (n(&trace.told["dpr"]), window);
    it.event(&Event::Move([5.0; 2]), &mut engine);
    for i in (1..100).rev() {
        engine.frame_with((start - f64::from(i) * 11.0) / 1000.0, &mut [&mut it]);
    }

    let mut check = Check {
        show,
        ..Check::default()
    };
    let mut leans = Leans {
        show,
        ..Leans::default()
    };
    let mut styles = Styles {
        show,
        ..Styles::default()
    };
    let mut said = Said::new();
    let mut toasts: Vec<Theirs> = Vec::new();
    // Whose each of their canvases is.
    let mut views: BTreeMap<u32, Id> = BTreeMap::new();
    let others = trace.told["views"].as_array().map_or(0, Vec::len) as u32;
    let (mut shown, mut buttons, mut lost, mut frames) = (0, 0, 0, 0);
    for (i, l) in log.iter().enumerate() {
        let (ms, kind_) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        let at = [n(&l[2]), n(&l[3])];
        match kind_ {
            "pointermove" => drop(it.event(&Event::Move(at), &mut engine)),
            "pointerdown" => drop(it.event(&Event::Down(at), &mut engine)),
            "pointerup" => {
                it.event(&Event::Up(at), &mut engine);
                // News, where the next frame has a toast that was not there.
                let frame = log[i..].iter().take_while(|l| l[1] != "end");
                let new: Vec<&Value> = frame
                    .filter(|l| l[1] == "css" && !said.contains_key(l[2].as_str().unwrap_or("")))
                    .collect();
                if let Some(t) = new
                    .iter()
                    .find(|l| l[2].as_str().is_some_and(|k| k.starts_with("toast#")))
                {
                    shown += 1;
                    let mut of = Theirs {
                        key: t[2].as_str().unwrap_or("").into(),
                        parts: BTreeMap::new(),
                        all: Vec::new(),
                        id: 0,
                    };
                    let mut here = said.clone();
                    for l in &new {
                        let k = l[2].as_str().unwrap_or("");
                        here.insert(k.into(), l[3].clone());
                        of.all.push(k.into());
                        if let Some(name) = k.split('#').next() {
                            of.parts.entry(name.into()).or_insert(k.into());
                        }
                    }
                    of.id = it.show(content(&of, &here, shown));
                    toasts.push(of);
                }
            }
            "keydown" | "keyup" => {
                let name = l[5].as_str().unwrap_or("");
                let down = kind_ == "keydown";
                if name == "F6" && down {
                    it.focus();
                } else if let Some(key) = key(name) {
                    it.event(
                        &Event::Key {
                            key,
                            down,
                            shift: false,
                        },
                        &mut engine,
                    );
                }
            }
            "tick" => {
                // What a promise has come to is there before the frame.
                for l in log[i..]
                    .iter()
                    .take_while(|l| l[1] != "end")
                    .filter(|l| l[1] == "css")
                {
                    let k = l[2].as_str().unwrap_or("");
                    let Some(of) = toasts.iter().find(|t| t.key == k) else {
                        continue;
                    };
                    if said
                        .get(k)
                        .is_some_and(|was| was["@data-type"] != l[3]["@data-type"])
                    {
                        let mut here = said.clone();
                        for l in log[i..]
                            .iter()
                            .take_while(|l| l[1] != "end")
                            .filter(|l| l[1] == "css")
                        {
                            here.insert(l[2].as_str().unwrap_or("").into(), l[3].clone());
                        }
                        it.update(of.id, content(of, &here, of.id));
                    }
                }
                engine.frame_with(ms / 1000.0, &mut [&mut it]);
                frames += 1;
            }
            "copy" => {
                let id = at[0] as u32;
                if id >= others && !views.contains_key(&id) {
                    let wide = n(&l[4][2]) / n(&trace.told["dpr"]);
                    let view = if wide > 200.0 {
                        let have: Vec<Id> = views
                            .values()
                            .copied()
                            .filter(|v| *v >= FIRST + 2)
                            .collect();
                        // (The toasts get their canvases in the order they come.)
                        it.places()
                            .iter()
                            .rev()
                            .map(|(id, _)| it.view_of(*id))
                            .find(|v| !have.contains(v))
                    } else {
                        buttons += 1;
                        Some(FIRST + (buttons - 1) % 2)
                    };
                    if let Some(view) = view {
                        views.insert(id, view);
                    }
                }
            }
            "draw" if l[5]["uGather"].is_array() => {
                leans.draw(ms - start, &l[5], engine.gather.uniforms())
            }
            "css" => {
                said.insert(l[2].as_str().unwrap_or("").into(), l[3].clone());
            }
            "gone" => {
                let k = l[2].as_str().unwrap_or("");
                said.remove(k);
                if let Some(at) = toasts.iter().position(|t| t.key == k) {
                    let of = toasts.remove(at);
                    let view = it.view_of(of.id);
                    views.retain(|_, v| *v != view || view == 0);
                }
            }
            "end" => {
                let mut scene = Scene::default();
                it.paint(&engine, &mut scene);
                compare(&it, &toasts, &said, &flat(&scene), ms - start, &mut styles);
            }
            _ => {}
        }
        if let ("draw", Some(owner)) = (kind_, trace.owner[i]) {
            if owner < others {
                continue;
            }
            // (Its first copy comes after its first draw.)
            let Some(id) = views.get(&owner).copied() else {
                lost += 1;
                continue;
            };
            match engine.uniforms(id) {
                Some(u) => check.draw(ms - start, id, &l[5], &u),
                None => lost += 1,
            }
        }
    }
    println!("{frames} frames, {shown} toasts");
    check.report();
    if lost > 0 {
        println!(
            "{lost} draws of glass that is not known here (the first of each canvas), or has no shape"
        );
    }
    leans.report();
    styles.report();
}

/// Everything that moves, as the browser had it on this frame and as it is painted here.
fn compare(
    it: &Toaster,
    toasts: &[Theirs],
    said: &Said,
    all: &[Flat],
    ms: f64,
    styles: &mut Styles,
) {
    let get = |k: Option<&String>| k.and_then(|k| said.get(k));
    let places = it.places();
    styles.same(
        ms,
        "toasts",
        "how many",
        toasts.len() as f64,
        places.len() as f64,
    );
    if let Some(r) = said
        .iter()
        .find(|(k, v)| k.starts_with("region#") && v["--toast-count"] != "0")
    {
        let (theirs, ours) = (rect(r.1), it.region());
        styles.rect(ms, "region", "region", theirs, ours);
    }
    for of in toasts {
        let Some((_, place)) = places.iter().find(|(id, _)| *id == of.id) else {
            continue;
        };
        let host = &said[&of.key];
        let what = format!("toast {}", of.id);
        let o = n(&host["o"]);
        styles.rect(ms, &what, "toast", rect(host), *place);
        // Everything that is painted inside this host.
        let view = it.view_of(of.id);
        let from = all
            .iter()
            .position(|f| matches!(f.item, Item::Enter(Owner::Host(id)) if id == view));
        let Some(from) = from else { continue };
        let mine = &all[from..all[from..]
            .iter()
            .position(|f| matches!(f.item, Item::Leave))
            .map_or(all.len(), |i| from + i)];
        let glass = mine.iter().find(|f| matches!(f.item, Item::Glass(_)));
        styles.same(
            ms,
            &what,
            "toast fades",
            o,
            glass.map_or(-1.0, |f| f.opacity),
        );
        let inner = get(of.parts.get("inner")).cloned().unwrap_or_default();
        let inside = o * n(&inner["o"]);
        for (i, name) in PARTS.iter().enumerate() {
            let Some(theirs) = get(of.parts.get(*name)) else {
                continue;
            };
            let Some((r, clear, blur)) = ink(mine, of.id * 10 + i as u32) else {
                styles.same(ms, &what, "missing", 0.0, 1.0);
                continue;
            };
            let what = format!("{what} {name}");
            let mut at = rect(theirs);
            if *name == "action" {
                // (Its words are in its middle.)
                let [x, y] = at.middle();
                at = Rect::new(x - r.w / 2.0, y - r.h / 2.0, r.w, r.h);
            }
            styles.rect(ms, &what, name, at, r);
            styles.same(ms, &what, "what it says", inside * n(&theirs["o"]), clear);
            styles.same(ms, &what, "blur", number(&inner["f"], 0.0), blur);
        }
        let fill = |tall: f64| {
            mine.iter().find_map(|f| match &f.item {
                Item::Fill(r, _, liquid_glass::scene::Paint::Flat(c)) if r.h == tall => {
                    Some((f.on(r), f.opacity, *c))
                }
                _ => None,
            })
        };
        if let (Some(theirs), Some((r, _, c))) = (get(of.parts.get("action")), fill(32.0)) {
            styles.rect(ms, &what, "action's box", rect(theirs), r);
            let bg = numbers(&Value::from(
                theirs["bg"]
                    .as_str()
                    .unwrap_or("")
                    .rsplit('/')
                    .next()
                    .unwrap_or(""),
            ));
            styles.same(
                ms,
                &what,
                "action's ground",
                bg.last().copied().unwrap_or(1.0),
                c[3],
            );
        }
        if let Some(theirs) = get(of.parts.get("corner")) {
            let there = theirs["visibility"] != "hidden";
            let clear = if there { n(&theirs["o"]) * o } else { 0.0 };
            match fill(22.0) {
                Some((r, ours, _)) => {
                    styles.same(ms, &what, "corner fades", clear, ours);
                    styles.rect(ms, &what, "corner", rect(theirs), r);
                }
                None => styles.same(ms, &what, "corner fades", clear, 0.0),
            }
        }
    }
    let nth = |name: &str, i: usize| {
        said.iter()
            .filter(|(k, _)| k.split('#').next() == Some(name))
            .map(|(k, v)| (k[name.len() + 1..].parse::<u32>().unwrap_or(0), v))
            .collect::<BTreeMap<_, _>>()
            .values()
            .nth(i)
            .copied()
    };
    let Some(row) = nth("row", 0) else { return };
    let o = n(&row["o"]);
    if let (Some(theirs), Some((r, clear, _))) = (nth("name", 0), ink(all, NAME)) {
        styles.rect(ms, "the list's name", "name", rect(theirs), r);
        styles.same(ms, "the list's name", "header fades", o, clear);
    }
    for (i, word) in [LESS, CLEAR].into_iter().enumerate() {
        let (Some(part), Some((r, clear, _))) = (nth("hpart", 2 * i), ink(all, word)) else {
            continue;
        };
        let what = ["Show less", "Clear"][i];
        styles.rect(ms, what, "button's word", rect(part), r);
        styles.same(ms, what, "word fades", o * n(&part["o"]), clear);
    }
    let hazes: Vec<&Flat> = all
        .iter()
        .filter(|f| matches!(f.item, Item::Backdrop { .. }))
        .collect();
    for i in 0..4 {
        let Some(theirs) = nth("haze", i) else {
            continue;
        };
        let clear = n(&theirs["o"]);
        let Some(Item::Backdrop { at, blur, mask, .. }) = hazes.get(i).map(|f| &f.item) else {
            styles.same(ms, "haze", "haze fades", clear, 0.0);
            continue;
        };
        styles.rect(ms, "haze", "haze", rect(theirs), *at);
        styles.same(
            ms,
            "haze",
            "haze blurs",
            number(&theirs["backdropFilter"], 0.0),
            *blur,
        );
        if let Some(liquid_glass::scene::Paint::Linear(_, stops)) = mask.first() {
            styles.same(ms, "haze", "haze fades", clear, stops[1].1[3]);
        }
    }
}

/// The parameters of the page's lean.
#[derive(Default)]
struct Leans {
    worst: BTreeMap<String, (f64, f64, f64, f64)>,
    draws: usize,
    bad: usize,
    lost: usize,
    show: bool,
}

impl Leans {
    fn draw(
        &mut self,
        ms: f64,
        theirs: &Value,
        ours: Option<&liquid_glass::components::gather::FieldUniforms>,
    ) {
        self.draws += 1;
        let Some(ours) = ours else {
            self.lost += 1;
            return;
        };
        let ours = fields(
            include_str!("../src/components/gather.wgsl"),
            "struct Field {",
            bytemuck::cast_slice(bytemuck::bytes_of(ours)),
        );
        let mut off = String::new();
        for (k, v) in theirs.as_object().into_iter().flatten() {
            let Some(m) = ours.get(k) else {
                self.worst
                    .insert(format!("{k} is not here"), (1.0, ms, 0.0, 0.0));
                continue;
            };
            for (i, x) in v.as_array().into_iter().flatten().enumerate() {
                let (x, y) = (n(x), f64::from(m[i]));
                let d = (x - y).abs() / x.abs().max(y.abs()).max(1.0);
                let w = self.worst.entry(format!("{k}.{i}")).or_default();
                if d > w.0 {
                    *w = (d, ms, x, y);
                }
                if d > SAME {
                    off += &format!(" {k}.{i}:{x:.4}/{y:.4}");
                }
            }
        }
        if !off.is_empty() {
            self.bad += 1;
            if self.show && self.bad < 8 {
                println!("{ms:.0} ms, lean:{off}");
            }
        }
    }
    fn report(&self) {
        println!(
            "{} draws of the page's lean, {} off by more than {SAME}, {} not drawn here",
            self.draws, self.bad, self.lost
        );
        let mut all: Vec<_> = self
            .worst
            .iter()
            .filter(|(_, v)| v.0 > SAME / 10.0)
            .collect();
        all.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
        for (k, v) in all.iter().take(12) {
            println!(
                "  {k:16} off {:.6} at {:.0} ms: theirs {:.5}, ours {:.5}",
                v.0, v.1, v.2, v.3
            );
        }
    }
}
