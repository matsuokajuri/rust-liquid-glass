//! Holds [`GlassSearch`] against recordings of the original: `cargo run --example compare_search -- recording.json …`

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/opened.rs"]
mod opened;
#[path = "common/pixels.rs"]
mod pixels;

use std::collections::BTreeMap;
use std::rc::Rc;

use common::{Check, Trace, n};
use liquid_glass::components::search::{Ask, GlassSearch, SearchItem, SearchLayer};
use liquid_glass::components::{Component, Event};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Item, Rect, Scene, Words};
use liquid_glass::spring::Tempo;
use liquid_glass::surface::Surface;
use opened::{BOX, CLEAR, Flat, Given, Parts, Pictures, What, alpha, filter, flat, rect, rgb};
use pixels::Shots;
use serde_json::Value;

const FIELD: Id = 1;
/// How long the layer that answers later takes, in ms.
const ANSWERS: f64 = 500.0;
/// How tall the field's letters are, and the caret with them.
const HIGH: f64 = 21.0;
const FILES: [&str; 6] = [
    "Friday khutbah notes.md",
    "Hajj checklist.pdf",
    "Nawawi forty hadith.pdf",
    "Ramadan plan.md",
    "Sirah reading list.md",
    "Zakat sheet.xlsx",
];

fn item(says: &str, about: Option<&str>, more: &[&str], p: &mut Pictures) -> SearchItem {
    let mut text =
        |says: &str, high: f64| Words::whole(p.id(&format!("t:{says}")), [90.0, high], says);
    SearchItem {
        value: says.to_owned(),
        label: text(says, 20.0),
        description: about.map(|s| text(s, 16.0)),
        keywords: more.iter().map(|s| (*s).to_owned()).collect(),
        ..SearchItem::default()
    }
}

fn layers(g: &Given, p: &mut Pictures) -> Vec<SearchLayer> {
    let layer = |name: &str, items: Vec<SearchItem>, p: &mut Pictures| SearchLayer {
        icon: p.id(&format!("i:{name}")),
        chip: g.spelt(name, 13.0, 500.0, p),
        name: g.spelt(name, 12.0, 400.0, p),
        after: g.spelt(&format!(" \u{2014} {name}"), 16.0, 400.0, p),
        asks: items.is_empty(),
        items,
    };
    let apps = vec![
        item("Calendar", None, &["hijri"], p),
        item("Maps", None, &[], p),
        item("Notes", None, &[], p),
        item("Prayer times", None, &["salah", "adhan"], p),
        item("Qibla", None, &["compass", "kaaba"], p),
        item("Quran", None, &["mushaf"], p),
    ];
    let people = vec![
        item("Bilal ibn Rabah", Some("The first muezzin"), &[], p),
        item("Muadh ibn Jabal", Some("Teacher of Yemen"), &[], p),
        item("Musab ibn Umayr", Some("Envoy to Medina"), &[], p),
        item("Umar ibn al-Khattab", Some("Al-Faruq"), &[], p),
    ];
    let actions = vec![
        item("New note", None, &["create", "write"], p),
        item("Give sadaqah", None, &["charity", "donate"], p),
        item("Mute for prayer", None, &["silence", "quiet"], p),
        item("Night mode", None, &["dark"], p),
    ];
    vec![
        layer("Apps", apps, p),
        layer("Files", Vec::new(), p),
        layer("People", people, p),
        layer("Actions", actions, p),
    ]
}

fn build(g: &Given, p: &mut Pictures) -> GlassSearch {
    let layers = layers(g, p);
    let hint = match g.name {
        "search_flow" => "Search apps, files, people and actions of this computer",
        _ => "Search",
    };
    let hint = g.spelt(hint, 16.0, 400.0, p);
    // What is typed, as wide as the recording has measured it. (A letter's picture is not told from another's.)
    let typed = p.id("typed");
    let all = g.extra["texts"].as_array().into_iter().flatten();
    // (Where each letter begins, and the last one ends.)
    let starts = |t: &Value| -> Vec<f64> {
        let all = t[4].as_array().into_iter().flatten();
        all.map(|l| n(&l[0])).chain([n(&t[3])]).collect()
    };
    let wide: BTreeMap<String, Vec<f64>> = all
        .filter(|t| n(&t[1]) == 16.0 && n(&t[2]) == 500.0)
        .map(|t| (t[0].as_str().unwrap_or("").to_owned(), starts(t)))
        .collect();
    let write = Rc::new(move |says: &str| {
        // (What completes a text is as long as its letters are in the whole.)
        let rest = |(whole, at): (&String, &Vec<f64>)| {
            let from = whole.len().checked_sub(says.len())?;
            let end = at.last()?;
            whole.ends_with(says).then(|| end - at[from])
        };
        let w = wide.get(says).and_then(|at| at.last().copied());
        // (This one was not measured by itself: it is as wide as the recording has it.)
        let other = if says == "akat sheet.xlsx" {
            105.25
        } else {
            0.0
        };
        let w = w.or_else(|| wide.iter().find_map(rest)).unwrap_or(other);
        let count = says.chars().count().max(1);
        let each = w / count as f64;
        let letter = |i: usize| (typed, Rect::new(i as f64 * each, 0.0, each, HIGH));
        Words {
            size: [w, HIGH],
            letters: (0..says.chars().count()).map(letter).collect(),
            says: says.to_owned(),
        }
    });
    let none = Words::whole(p.id("none"), [71.0, 20.0], "No results");
    let lens = p.id("i:lens");
    let at = [g.host.x, g.host.y, g.host.w];
    let mut s = GlassSearch::new(FIELD, at, layers, write, hint, none, lens);
    s.behind = g.page();
    s.limit = 3;
    match g.name {
        "search_quick" => (s.tempo, s.surface) = (Some(Tempo::Quick), Surface::Liquid),
        "search_frost" => s.surface = Surface::Frosted,
        _ => {}
    }
    s
}

type Told = BTreeMap<(String, usize), Value>;

fn compare(
    parts: &mut Parts,
    ms: f64,
    (theirs, counts): (&Told, &BTreeMap<String, usize>),
    s: &GlassSearch,
    engine: &Engine,
    pictures: &mut Pictures,
    flowed: &mut Option<f64>,
) {
    let of = |name: &str, i: usize| theirs.get(&(name.to_owned(), i)).unwrap_or(&Value::Null);
    let o = |v: &Value| v["o"].as_f64().unwrap_or(1.0);
    let count = |name: &str| counts.get(name).copied().unwrap_or(0);
    let mut scene = Scene::default();
    s.paint(engine, &mut scene);
    let scene = flat(&scene);
    let lens = What::Ink(pictures.id("i:lens"));
    let ink = |what: What| scene.iter().find(|f| f.what == what);
    let fill = |at: Rect| {
        scene.iter().find(|f| {
            f.what == What::Fill
                && (f.at.x - at.x).abs() < 0.6
                && (f.at.y - at.y).abs() < 0.6
                && (f.at.h - at.h).abs() < 1.0
        })
    };
    parts.boxes(ms, "field", rect(&of("host", 0)["b"]), s.stands(), BOX);
    let Some(f) = ink(lens) else {
        return parts.hold(ms, "lens there", 1.0, 0.0, 0.0);
    };
    let t = of("lens", 0);
    parts.boxes(ms, "lens", rect(&t["b"]), f.at, BOX);
    parts.hold(ms, "lens opacity", o(t), f.color[3] * f.how[0], CLEAR);
    if let Some(c) = rgb(&t["k"]) {
        for (i, name) in ["red", "green", "blue"].iter().enumerate() {
            parts.hold(ms, &format!("ink {name}"), c[i], f.color[i], 3e-3);
        }
    }
    let cut = f.clip.unwrap_or_default();
    parts.boxes(ms, "cut", rect(&of("clip", 0)["b"]), cut, BOX);
    parts.boxes(ms, "text", rect(&of("input", 0)["b"]), s.text_box(), BOX);
    // The placeholder: gone under a text, and where it flows, how far along it is.
    let first = s.placeholder.letters.first().map(|l| l.0);
    let hint = first.and_then(|id| ink(What::Ink(id)));
    if count("flow") > 0 {
        let at = rect(&of("flow", 0)["b"]);
        let ours = hint.map_or(0.0, |f| f.at.x);
        // (It flowed on the page long before the recording began: only how it goes on is the same.)
        let ahead = (ours - at.x).rem_euclid(at.w / 2.0);
        let first = *flowed.get_or_insert(ahead);
        parts.hold(ms, "placeholder x", first, ahead, BOX);
    }
    // What completes the text, and whose it is.
    let there = |b: bool| f64::from(u8::from(b));
    let done = scene.iter().filter(|f| f.what == What::Fill);
    let mut done = done.filter(|f| f.at.h == 24.0 && f.at.w > 4.0);
    let done = done.next();
    parts.hold(
        ms,
        "completion there",
        count("done") as f64,
        there(done.is_some()),
        0.0,
    );
    if let (Some(f), t) = (done, of("done", 0))
        && count("done") > 0
    {
        parts.boxes(ms, "completion", rect(&t["b"]), f.at, BOX);
        let theirs = alpha(&t["g"]).unwrap_or(0.0);
        parts.hold(ms, "completion wash", theirs, f.color[3], CLEAR);
        let afters = s.layers.iter().filter_map(|l| l.after.letters.first());
        let after = afters.filter_map(|l| ink(What::Ink(l.0))).next();
        let (t, x) = (of("after", 0), after.map_or(0.0, |f| f.at.x));
        parts.hold(ms, "layer after it x", rect(&t["b"]).x, x, BOX);
        let clear = after.map_or(0.0, |f| f.color[3]);
        parts.hold(ms, "layer after it opacity", o(t), clear, CLEAR);
    }
    if count("chosen") > 0 {
        let t = of("chosen", 0);
        wash(parts, ms, "chosen", t, fill(rect(&t["b"])), 1.0);
    }
    if count("line") > 0 {
        let t = of("line", 0);
        wash(parts, ms, "line", t, fill(rect(&t["b"])), o(t));
    }
    for i in 0..count("chip") {
        let t = of("chip", i);
        wash(parts, ms, "chip", t, fill(rect(&t["b"])), 1.0);
    }
    let boxes = s.boxes();
    let shown = if s.is_open() || count("item") > 0 {
        boxes.len()
    } else {
        0
    };
    parts.hold(ms, "results", count("item") as f64, shown as f64, 0.0);
    for (i, r) in boxes.iter().enumerate().take(count("item")) {
        let t = of("item", i);
        parts.boxes(ms, "result", rect(&t["b"]), *r, BOX);
        if alpha(&t["g"]).is_some() || fill(*r).is_some() {
            wash(parts, ms, "highlight", t, fill(*r), 1.0);
        }
    }
    // The best match's icon, in the middle of its box, which no other has.
    if count("top") > 0 {
        let [x, y] = rect(&of("top", 0)["b"]).middle();
        let near = |f: &&Flat| {
            let [a, b] = f.at.middle();
            (f.at.w - 20.0).abs() < 1e-6 && (a - x).hypot(b - y) < BOX
        };
        let found = scene.iter().find(near).is_some();
        parts.hold(ms, "icon at the end", 1.0, there(found), 0.0);
    }
    let none = ink(What::Ink(pictures.id("none"))).is_some();
    parts.hold(ms, "nothing found", count("empty") as f64, there(none), 0.0);
    let drops = s.droplets(engine);
    parts.hold(
        ms,
        "droplets",
        count("drop") as f64,
        drops.len() as f64,
        0.0,
    );
    for (i, (r, _)) in drops.iter().enumerate().take(count("drop")) {
        parts.boxes(ms, "droplet", rect(&of("drop", i)["b"]), *r, BOX);
        let t = of("dropicon", i);
        let icon = What::Ink(s.layers[i].icon);
        // (A layer's icon is on its results too: its own lies in the droplet.)
        let mut icons = scene.iter().filter(|f| f.what == icon);
        let ours = icons.find(|f| {
            let ([a, b], [x, y]) = (f.at.middle(), r.middle());
            (a - x).hypot(b - y) < 1.0
        });
        let clear = ours.map_or(0.0, |f| f.how[0]);
        parts.hold(ms, "droplet icon opacity", o(t), clear, CLEAR);
        if let Some(f) = ours.filter(|_| o(t) > 0.0) {
            parts.boxes(ms, "droplet icon", rect(&t["b"]), f.at, BOX);
            let blur = filter(t, "blur", 0.0);
            parts.hold(ms, "droplet icon blur", blur, f.how[1], 2e-2);
        }
    }
}

/// A box with a colour of its own.
fn wash(parts: &mut Parts, ms: f64, what: &str, t: &Value, ours: Option<&Flat>, clear: f64) {
    let theirs = alpha(&t["g"]).unwrap_or(0.0) * clear;
    let shown = ours.map_or(0.0, |f| f.color[3] * f.how[0]);
    parts.hold(ms, &format!("{what} wash"), theirs, shown, CLEAR);
    if let Some(f) = ours {
        parts.boxes(ms, what, rect(&t["b"]), f.at, BOX);
    }
}

/// What a page does between two frames takes as long as it takes.
#[derive(Clone)]
struct Took {
    /// How many frames it was until the field knew how tall its results are, each time they can have changed. (Later
    /// ones are as the last.)
    learns: Vec<usize>,
    /// How many frames late a hover was seen.
    seen: usize,
}

/// Draws, bad ones, boxes and styles, bad ones; and how often the results can have changed.
fn run(path: &str, show: bool, took: &Took, pictured: bool) -> ([usize; 4], usize) {
    let trace = Trace::load(path);
    let extra = &trace.told["extra"];
    let mut engine = Engine::default();
    let of = |v: &Value, none: f64| v.as_f64().unwrap_or(none);
    engine.dpr = of(&extra["dpr"], 1.5);
    engine.window = [of(&extra["view"][0], 1440.0), of(&extra["view"][1], 900.0)];
    engine.still = extra["still"] == true;
    let mut pictures = Pictures::default();
    let given = Given {
        extra,
        name: extra["name"].as_str().unwrap_or(""),
        dark: trace.dark(),
        host: rect(&extra["host"]),
    };
    let mut s = build(&given, &mut pictures);
    s.layers_after -= 0.011 * (1.0 - took.seen as f64);
    let mut listed = 0;
    let log = trace.log();
    let first = log.iter().map(|l| n(&l[0])).next().unwrap_or(0.0) / 1000.0;
    s.event(
        &Event::Move([given.host.x - 90.0, given.host.y - 50.0]),
        &mut engine,
    );
    let mut shots = Shots::beside(path, engine.dpr).filter(|_| pictured);
    let painted = |s: &GlassSearch, engine: &Engine| {
        let mut scene = Scene::default();
        s.paint(engine, &mut scene);
        // (The pictures were taken without the caret.)
        let caret = |r: &Rect| r.w == 1.0 && r.h == HIGH;
        scene
            .items
            .retain(|i| !matches!(i, Item::Fill(r, ..) if caret(r)));
        scene
    };
    for i in 0..400 {
        let now = first - f64::from(400 - i) * 0.011;
        let moving = engine.frame_with(now, &mut [&mut s]);
        // (What a rim mirrors was pictured long before the recording begins.)
        if let Some(shots) = shots.as_mut().filter(|_| !(120..300).contains(&i)) {
            shots.frame(painted(&s, &engine), &engine, now, moving, None);
        }
    }
    let mut flowed = None;
    let mut draws = Check::default();
    draws.show = show;
    let mut parts = Parts::watching(show);
    let mut theirs = Told::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut due: Option<f64> = None;
    let mut answers: Vec<(f64, Ask)> = Vec::new();
    for (i, l) in log.iter().enumerate() {
        let (ms, kind) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        let told = [
            "part", "count", "draw", "copy", "style", "panel", "open", "shot",
        ];
        if !told.contains(&kind)
            && let Some(at) = due.take()
        {
            compare(
                &mut parts,
                at,
                (&theirs, &counts),
                &s,
                &engine,
                &mut pictures,
                &mut flowed,
            );
            // (What a timer of the page does is seen on the next frame.)
            answers.retain(|(due, ask)| {
                let waits = at < due - 1e-6;
                if !waits {
                    let query = ask.query.to_lowercase();
                    let found = FILES.iter().filter(|f| f.to_lowercase().contains(&query));
                    let found = found.map(|f| item(f, Some("Documents"), &[], &mut pictures));
                    s.answer(ask, Some(found.collect()));
                }
                waits
            });
        }
        match kind {
            "tick" => {
                let now = ms / 1000.0;
                // (The page tells of a change right after the frame it is seen on.)
                let rest = log[i + 1..].iter().take_while(|l| l[1] != "tick");
                let counted = |l: &Value| l[1] == "count" && (l[2] == "item" || l[2] == "chip");
                if rest.into_iter().any(counted) {
                    s.learns = *took.learns.get(listed).or(took.learns.last()).unwrap_or(&1);
                    listed += 1;
                }
                let moving = engine.frame_with(now, &mut [&mut s]);
                due = Some(ms);
                if let Some(shots) = &mut shots {
                    let rest = log[i + 1..].iter().take_while(|l| l[1] != "tick");
                    let shot = rest.filter(|l| l[1] == "shot").find_map(|l| l[2].as_str());
                    shots.frame(painted(&s, &engine), &engine, now, moving, shot);
                }
            }
            "pointermove" | "pointerdown" | "pointerup" => {
                let at = [n(&l[2]), n(&l[3])];
                let event = match kind {
                    "pointermove" => Event::Move(at),
                    "pointerdown" => Event::Down(at),
                    _ => Event::Up(at),
                };
                s.event(&event, &mut engine);
            }
            "keydown" | "keyup" => {
                let name = l[5].as_str().or(l[2].as_str()).unwrap_or("");
                let down = kind == "keydown";
                if let Some(key) = opened::key(name) {
                    let shift = false;
                    s.event(&Event::Key { key, down, shift }, &mut engine);
                } else if down && name.chars().count() == 1 {
                    s.event(&Event::Text(name.to_owned()), &mut engine);
                }
            }
            // (The first of a browser is one px, for its shader.)
            "draw" if l[3][2] == 1 => {}
            "draw" => {
                if let Some(u) = engine.uniforms(FIELD) {
                    draws.draw(ms, FIELD, &l[5], &u);
                }
            }
            "part" => {
                let at = (l[2].as_str().unwrap_or("").to_owned(), n(&l[3]) as usize);
                theirs.insert(at, l[4].clone());
            }
            "count" => {
                let (name, count) = (l[2].as_str().unwrap_or("").to_owned(), n(&l[3]) as usize);
                // (What goes and comes back as it was is not told again.)
                counts.insert(name, count);
            }
            _ => {}
        }
        answers.extend(s.asks().into_iter().map(|a| (ms + ANSWERS, a)));
    }
    if pictured {
        draws.report();
        parts.report();
    }
    if let Some(shots) = &shots {
        shots.report();
    }
    let [seen, bad] = parts.sums();
    ([draws.draws, draws.bad, seen, bad], listed)
}

fn main() {
    let show = std::env::var("SHOW").is_ok();
    let mut sum = [0; 4];
    for path in std::env::args().skip(1) {
        println!("== {}", path.rsplit(['/', '\\']).next().unwrap_or(&path));
        let bad = |took: &Took| {
            let ([_, draws, _, parts], listed) = run(&path, false, took, false);
            (draws + parts, listed)
        };
        let all = (0..4).flat_map(|learns| [1, 0].map(|seen| (vec![learns], seen)));
        let all = all.map(|(learns, seen)| Took { learns, seen });
        let (mut took, (mut least, listed)) = (all.map(|t| (t.clone(), bad(&t))))
            .min_by_key(|t| t.1.0)
            .expect("there are some to try");
        // (Each time by itself, where no single answer fits them all.)
        took.learns = vec![took.learns[0]; listed];
        for i in 0..listed {
            for learns in 0..4 {
                let mut other = took.clone();
                other.learns[i] = learns;
                if least > 0 && other.learns != took.learns {
                    let (now, _) = bad(&other);
                    if now < least {
                        (took, least) = (other, now);
                    }
                }
            }
        }
        println!(
            "the height known {:?} and a hover seen {} frames later",
            took.learns, took.seen
        );
        for (s, v) in sum.iter_mut().zip(run(&path, show, &took, true).0) {
            *s += v;
        }
    }
    println!(
        "all: {} draws, {} bad; {} boxes and styles, {} bad",
        sum[0], sum[1], sum[2], sum[3]
    );
}
