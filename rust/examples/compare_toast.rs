//! Replays recordings of the original's GlassToaster against [`liquid_glass::components::toast`]: the same pointer,
//! keys and news at the same times, then the shader's parameters of every draw (of the glass and of the page's lean),
//! the boxes, opacities and blurs of everything that moves, and the pictures, side by side.
//!
//! `cargo run --example compare_toast -- recording.json …` (`show` prints the first differences)

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/panes.rs"]
mod panes;
#[path = "common/pixels.rs"]
mod pixels;

use std::collections::BTreeMap;

use common::{SAME, Trace, fields, n};
use liquid_glass::components::Component;
use liquid_glass::components::toast::{Align, Kind, Mark, Side, Toast, ToastId, Toaster};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Item, Rect};
use panes::{Flat, Part, Said, Styles, clearness, fill, ink, news, number, page, rect, words};
use serde_json::Value;

const FIRST: Id = 100;
const LESS: u32 = 1;
const CLEAR: u32 = 2;
const NAME: u32 = 3;
const PARTS: [&str; 5] = ["title", "text", "action", "disc", "cancel"];

/// A toast of the recording, as it comes up: its element, those in it, and what the browser says of them then.
struct Theirs {
    key: String,
    parts: BTreeMap<String, String>,
    first: Said,
    /// Ours.
    id: ToastId,
    /// The same toast once more: it had to make room for others, and is shown again when one of them has gone.
    again: Vec<Theirs>,
}

fn kind(name: &str) -> Kind {
    match name {
        "success" => Kind::Success,
        "info" => Kind::Info,
        "warning" => Kind::Warning,
        "error" => Kind::Error,
        "loading" => Kind::Loading,
        _ => Kind::Plain,
    }
}

/// Every toast of a recording, in the order they come up.
fn toasts(log: &[Value]) -> Vec<Theirs> {
    let (mut all, mut said): (Vec<Theirs>, _) = (Vec::new(), Said::new());
    let asked = |to: usize| {
        let all = log[..to].iter().filter(|l| l[1] == "told");
        all.filter(|l| l[3] == "show").count()
    };
    for (i, _) in log.iter().enumerate().filter(|(_, l)| l[1] == "tick") {
        let new = news(&log[i..], &said);
        if let Some((k, _)) = new.iter().find(|(k, _)| k.starts_with("toast#")) {
            let mut of = Theirs {
                key: (*k).into(),
                parts: BTreeMap::new(),
                first: Said::new(),
                id: 0,
                again: Vec::new(),
            };
            for (k, v) in &new {
                of.first.insert((*k).into(), (*v).clone());
                if let Some(name) = k.split('#').next() {
                    of.parts.entry(name.into()).or_insert((*k).into());
                }
            }
            let title = |t: &Theirs| t.parts.get("title").map(|k| t.first[k]["s"].clone());
            let text = |t: &Theirs| t.parts.get("text").map(|k| t.first[k]["s"].clone());
            let same = |t: &&mut Theirs| (title(t), text(t)) == (title(&of), text(&of));
            if asked(i) > all.len() {
                all.push(of);
            } else if let Some(was) = all.iter_mut().find(same) {
                was.again.push(of);
            }
        }
        for (k, v) in new {
            said.insert(k.into(), v.clone());
        }
    }
    all
}

/// What a toast of theirs says: its elements, each as large as it is laid out.
fn content(of: &Theirs, said: &Said, entry: &[Value], nth: u32) -> Toast {
    let host = &said[&of.key];
    let scale = number(&host["sc"], 1.0);
    let size = |name: &str| {
        let r = rect(said.get(of.parts.get(name)?)?);
        (r.w > 0.0).then_some([r.w / scale, r.h / scale])
    };
    let text = |i: u32, size: [f64; 2]| Some(words(nth * 10 + i, size));
    let button =
        |i: u32, name: &str, pad: f64| size(name).and_then(|[w, _]| text(i, [w - 2.0 * pad, 19.5]));
    let mut toast = Toast {
        kind: kind(entry[4].as_str().unwrap_or("")),
        title: size("title").and_then(|s| text(0, s)),
        description: size("text").and_then(|s| text(1, s)),
        action: button(2, "action", 14.0),
        cancel: button(4, "cancel", 10.0),
        waits: entry[6]["waits"] == true,
        ..Toast::default()
    };
    if let Some(size) = size("disc") {
        let disc = Rect::new(0.0, 0.0, size[0], size[1]);
        let hex = entry[6]["data"]["color"].as_str().unwrap_or("#000000");
        let hex = u32::from_str_radix(&hex[1..], 16).unwrap_or(0);
        let mut mark = vec![Item::Ink(nth * 10 + 3, disc, [1.0; 4])];
        let fill = liquid_glass::scene::Paint::Flat(liquid_glass::scene::hex(hex, 1.0));
        mark.insert(0, Item::Fill(disc, [size[1] / 2.0; 4], fill));
        toast.mark = Mark::Own(size, mark);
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

struct Stage {
    it: Toaster,
    /// Those to come, those that came up and are still there, and how many were asked for.
    coming: Vec<Theirs>,
    here: Vec<Theirs>,
    asked: u32,
    /// The header's buttons, in the order they come.
    buttons: Vec<String>,
    leans: Leans,
}

fn main() {
    panes::all(|trace, _| Box::new(stage(trace)));
}

fn stage(trace: &Trace) -> Stage {
    let log = trace.log();
    let extra = &trace.told["extra"];
    let first = |name: &str, nth: usize| {
        let at = log.iter().filter(|l| {
            l[1] == "css"
                && l[2]
                    .as_str()
                    .is_some_and(|k| k.split('#').next() == Some(name))
        });
        at.map(|l| &l[3]).nth(nth)
    };
    // (Of each of the header's two buttons: its word, then its icon.)
    let word = |nth: usize, or: f64| {
        let wide = first("hpart", nth).map_or(0.0, |v| rect(v).w);
        [if wide > 0.0 { wide } else { or }, 19.5]
    };
    let props = extra["parts"][0]["props"].as_str().unwrap_or("");
    let has = |what: &str| props.contains(what);
    let expanded = has("expanded:true");
    let window = [n(&extra["view"][0]), n(&extra["view"][1])];
    let mut it = Toaster::new(
        FIRST,
        window,
        page(trace),
        words(LESS, word(0, 63.4375)),
        words(CLEAR, word(if expanded { 0 } else { 2 }, 33.5)),
    );
    if let Some(r) = first("name", 0).map(rect) {
        it.title = (r.h > 0.0).then(|| words(NAME, [r.w, r.h]));
    }
    if has("side:'bottom'") {
        it.side = Side::Bottom;
    }
    it.align = match () {
        () if has("align:'center'") => Align::Center,
        () if has("align:'start'") => Align::Start,
        () => Align::End,
    };
    it.expanded = expanded;
    // (Without WebGL2 for it the page does not lean, and toasts come the other way: a browser short of memory does that.)
    let leans = log
        .iter()
        .any(|l| l[1] == "draw" && !l[5]["uGather"].is_null());
    it.gather = !has("gather:false") && leans;
    if let Some((_, ms)) = props.split_once("duration:") {
        let ms: String = ms.chars().take_while(char::is_ascii_digit).collect();
        it.time = ms.parse().unwrap_or(5000.0) / 1000.0;
    }
    let mut buttons: Vec<String> = Vec::new();
    for name in log.iter().filter(|l| l[1] == "css").map(|l| &l[2]) {
        let name = name.as_str().unwrap_or("");
        if name.starts_with("hbtn#") && !buttons.iter().any(|b| b == name) {
            buttons.push(name.to_owned());
        }
    }
    Stage {
        it,
        buttons,
        coming: toasts(log),
        here: Vec::new(),
        asked: 0,
        leans: Leans {
            show: std::env::args().any(|a| a == "show"),
            ..Leans::default()
        },
    }
}

impl Part for Stage {
    fn on(&mut self) -> &mut dyn Component {
        &mut self.it
    }

    fn told(&mut self, entry: &[Value], rest: &[Value], _engine: &mut Engine) {
        match entry[3].as_str().unwrap_or("") {
            "show" if !self.coming.is_empty() => {
                let mut of = self.coming.remove(0);
                self.asked += 1;
                of.id = self.it.show(content(&of, &of.first, entry, self.asked));
                for mut again in std::mem::take(&mut of.again) {
                    again.id = of.id;
                    self.here.push(again);
                }
                self.here.push(of);
            }
            "update" => {
                let Some(of) = self.here.last_mut() else {
                    return;
                };
                // (What it says now is there on the next frame; what was there and is not any more, has gone.)
                let frame = rest.iter().take_while(|l| l[1] != "end");
                let mut now = of.first.clone();
                for l in frame {
                    let k = l[2].as_str().unwrap_or("");
                    if l[1] == "css" {
                        now.insert(k.into(), l[3].clone());
                        let name = k.split('#').next().unwrap_or("").to_owned();
                        if PARTS.contains(&name.as_str()) {
                            of.parts.insert(name, k.into());
                        }
                    }
                }
                let toast = content(of, &now, entry, of.id);
                self.it.update(of.id, toast);
            }
            "dismiss" => self.it.dismiss(None),
            "settle" => {
                if let Some(of) = self.here.last() {
                    self.it.settle(of.id, entry[4] == true);
                }
            }
            what => println!("told {what}?"),
        }
    }

    fn view(&self, name: &str) -> Option<Id> {
        if let Some(of) = self.here.iter().find(|t| t.key == name) {
            return Some(self.it.view_of(of.id)).filter(|v| *v != 0);
        }
        // (The header's: Show less is the first of the two.)
        let nth = self.buttons.iter().position(|b| b == name)?;
        Some(FIRST + if self.it.expanded { 1 } else { nth as Id % 2 })
    }

    fn gone(&mut self, name: &str) {
        self.here.retain(|t| t.key != name);
    }

    fn key(&mut self, name: &str, _engine: &mut Engine) {
        if name == "F6" {
            self.it.focus();
        }
    }

    fn drew(&mut self, ms: f64, uniforms: &Value, engine: &Engine) -> bool {
        if !uniforms["uGather"].is_array() {
            return false;
        }
        self.leans.draw(ms, uniforms, engine.gather.uniforms());
        true
    }

    fn compare(&self, ms: f64, said: &Said, all: &[Flat], styles: &mut Styles) {
        compare(&self.it, &self.here, said, all, ms, styles);
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.leans.report();
    }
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
        toasts.iter().filter(|t| said.contains_key(&t.key)).count() as f64,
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
        let Some(host) = said.get(&of.key) else {
            continue;
        };
        let what = format!("toast {}", of.id);
        let o = n(&host["o"]);
        styles.rect(ms, &what, "toast", rect(host), *place);
        let mine = panes::host(all, it.view_of(of.id));
        if mine.is_empty() {
            continue;
        }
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
            if matches!(*name, "action" | "cancel") {
                // (Its words are in its middle.)
                let [x, y] = at.middle();
                at = Rect::new(x - r.w / 2.0, y - r.h / 2.0, r.w, r.h);
            }
            styles.rect(ms, &what, name, at, r);
            styles.same(ms, &what, "what it says", inside * n(&theirs["o"]), clear);
            styles.same(ms, &what, "blur", number(&inner["f"], 0.0), blur);
        }
        for (i, name) in [(2, "action"), (4, "cancel")] {
            let Some(theirs) = get(of.parts.get(name)) else {
                continue;
            };
            let Some((word, ..)) = ink(mine, of.id * 10 + i) else {
                continue;
            };
            let under = |r: &Rect| r.h == 32.0;
            let on = mine.iter().filter(|f| matches!(f.item, Item::Fill(..)));
            let on: Vec<Flat> = on.map(Flat::clone).collect();
            let own = on.iter().position(|f| {
                fill(std::slice::from_ref(f), under).is_some_and(|(r, ..)| r.has(word.middle()))
            });
            if let Some((r, _, a)) = own.and_then(|i| fill(&on[i..], under)) {
                styles.rect(ms, &what, "button's box", rect(theirs), r);
                styles.same(ms, &what, "button's ground", clearness(&theirs["bg"]), a);
            }
        }
        if let Some(theirs) = get(of.parts.get("corner")) {
            let there = theirs["visibility"] != "hidden";
            let clear = if there { n(&theirs["o"]) * o } else { 0.0 };
            match fill(mine, |r| r.h == 22.0) {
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
        // (Its box is as wide as the buttons leave it room, the name in it as wide as the caller says.)
        let theirs = rect(theirs);
        let r = Rect { w: theirs.w, ..r };
        styles.rect(ms, "the list's name", "name", theirs, r);
        styles.same(ms, "the list's name", "header fades", o, clear);
    }
    for (i, word) in [LESS, CLEAR].into_iter().enumerate() {
        // (What is always a list has no Show less.)
        let at = if it.expanded { 0 } else { 2 * i };
        let (Some(part), Some((r, clear, _))) = (nth("hpart", at), ink(all, word)) else {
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
        let Some((f, Item::Backdrop { at, blur, mask, .. })) = hazes.get(i).map(|f| (f, &f.item))
        else {
            styles.same(ms, "haze", "haze fades", clear, 0.0);
            continue;
        };
        styles.rect(ms, "haze", "haze", rect(theirs), f.on(at));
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
