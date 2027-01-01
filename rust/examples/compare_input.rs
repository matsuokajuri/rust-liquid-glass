//! Replays recordings of the original's GlassInput against [`liquid_glass::components::input`]: the same text typed at
//! the same times, the same pointer and keys, then the shader's parameters of every draw, the boxes, opacities and
//! blurs of all that moves, and the pictures, side by side.
//!
//! `cargo run --example compare_input -- recording.json …` (`show` prints the first differences)

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/panes.rs"]
mod panes;
#[path = "common/pixels.rs"]
mod pixels;

use common::{Trace, n};
use liquid_glass::components::button::Colors;
use liquid_glass::components::input::{GlassInput, InputSize, Message, Said as Told, Spot};
use liquid_glass::components::{Component, Event, Key, Tick};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Rect, Scene, Words, hex};
use liquid_glass::surface::Surface;
use panes::{Flat, Part, Said, Styles, ink, number, page, rect, words};
use serde_json::Value;

/// A field, and what the caller keeps of it: the text.
struct One {
    it: GlassInput,
    text: String,
    form: bool,
    /// Its value failed the last check.
    wrong: bool,
}

struct Stage {
    all: Vec<One>,
    /// The recording's names of their glasses, in the page's order.
    glasses: Vec<String>,
    /// What the messages said of coming and going, theirs and ours: which, whether it comes, and when.
    shown: [Vec<(usize, bool, f64)>; 2],
    now: f64,
}

fn main() {
    panes::all(|trace, _| Box::new(stage(trace)));
}

/// Words that fill their text's box. (How wide they really are is the caller's business: the recordings do not say.)
fn typed(text: &str, tall: f64) -> Words {
    words(3, [8.0 * text.chars().count() as f64, tall])
}

fn stage(trace: &Trace) -> Stage {
    let (page, log) = (page(trace), trace.log());
    let first = |name: &str| -> Vec<&Value> {
        let frame = log.iter().take_while(|l| l[1] != "end");
        let of = frame.filter(|l| l[1] == "css" && starts(l[2].as_str(), name));
        of.map(|l| &l[3]).collect()
    };
    let parts = trace.told["extra"]["parts"].as_array();
    let one = |(i, p): (usize, &Value)| {
        let size = match p["size"].as_str() {
            Some("sm") => InputSize::Small,
            Some("lg") => InputSize::Large,
            _ => InputSize::Medium,
        };
        let at = [n(&p["at"][0]), n(&p["at"][1])];
        let id = 100 * (1 + i as Id);
        let mut it = GlassInput::new(id, at, size, page);
        it.width = p["width"].as_f64().unwrap_or(288.0);
        it.glass.surface = match p["surface"].as_str() {
            Some("liquid") => Some(Surface::Liquid),
            Some("frosted") => Some(Surface::Frosted),
            Some("hybrid") => Some(Surface::Hybrid),
            _ => None,
        };
        if p["material"] == "tinted" {
            it.glass.colors = Some(Colors {
                fill: hex(0x32_91ff, 1.0),
                hover: None,
                border: None,
                ink: [1.0; 4],
            });
        }
        (it.glass.tint, it.blur) = (p["tint"].as_f64(), p["blur"].as_f64());
        it.clearable = p["clearable"] != false;
        it.disabled = p["disabled"] == true;
        it.read_only = p["readOnly"] == true;
        let line = size.font()[1];
        it.placeholder = Some(words(4, [80.0, line]));
        // (What is before and after its text, as wide as the browser has it.)
        let beside = first("start");
        let beside: Vec<Rect> = beside.into_iter().map(rect).collect();
        let tall = size.measures()[0];
        let own = |r: &&Rect| {
            r.y >= at[1] && r.y < at[1] + tall && r.x >= at[0] && r.x < at[0] + it.width
        };
        let mut own = beside.iter().filter(own).map(|r| [r.w, r.h]);
        let (start, end) = (!p["start"].is_null(), !p["end"].is_null());
        it.start = start.then(|| own.next()).flatten().map(|s| words(1, s));
        it.end = end.then(|| own.next()).flatten().map(|s| words(2, s));
        let form = p["form"] == true;
        if form {
            let pill = |name: u32, wide: f64| Message::new(words(name, [wide, 20.0]), [0.0; 2]);
            // (As wide as their pills are, less the padding.)
            let wide = |nth: usize| {
                let mut seen: Vec<(&str, f64)> = Vec::new();
                for l in log.iter().filter(|l| l[1] == "css") {
                    let k = l[2].as_str().unwrap_or("");
                    if starts(Some(k), "pill") && !seen.iter().any(|s| s.0 == k) {
                        // (Its height is a whole number of px, so that says how large it is pictured.)
                        let r = rect(&l[3]);
                        let wide = r.w * n(&l[3]["s"][1]) / r.h;
                        seen.push((k, (wide * 64.0).round() / 64.0 - 28.0));
                    }
                }
                // (The first to come says that there is no address, the next other one that it is none.)
                let mut wide: Vec<f64> = seen.into_iter().map(|s| s.1).collect();
                wide.dedup();
                wide.get(nth).copied().unwrap_or(150.0)
            };
            it.messages = vec![pill(5, wide(0)), pill(6, wide(1))];
            let under = it.under();
            for m in &mut it.messages {
                m.at = under;
            }
            if let Some(r) = first("label").first().map(|v| rect(v)) {
                let at = [r.x - at[0], r.y - at[1]];
                it.label = Some((words(7, [r.w, r.h]), at, [1.0; 4]));
            }
        }
        let text = p["defaultValue"].as_str().unwrap_or("").to_owned();
        it.typed.words = typed(&text, line);
        One {
            it,
            text,
            form,
            wrong: false,
        }
    };
    let mut glasses: Vec<String> = Vec::new();
    for name in log.iter().filter(|l| l[1] == "css").map(|l| &l[2]) {
        let name = name.as_str().unwrap_or("");
        if starts(Some(name), "glass") && !glasses.iter().any(|g| g == name) {
            glasses.push(name.to_owned());
        }
    }
    Stage {
        glasses,
        all: parts.into_iter().flatten().enumerate().map(one).collect(),
        shown: Default::default(),
        now: 0.0,
    }
}

fn starts(name: Option<&str>, with: &str) -> bool {
    name.is_some_and(|k| k.split('#').next() == Some(with))
}

impl One {
    fn write(&mut self, text: String) {
        self.text = text;
        self.it.typed.words = typed(&self.text, self.it.size.font()[1]);
    }

    /// The browser's own checks of an email address that is required.
    fn fault(&self) -> Option<usize> {
        match () {
            () if self.text.is_empty() => Some(0),
            () if !self.text.contains('@') => Some(1),
            () => None,
        }
    }

    /// The form is sent.
    fn submit(&mut self) {
        let fault = self.fault();
        self.wrong = fault.is_some();
        if fault.is_some() {
            self.it.fail(fault);
        }
    }
}

impl Stage {
    fn focused(&mut self) -> Option<&mut One> {
        self.all.iter_mut().find(|o| o.it.focused().is_some())
    }

    fn tab(&mut self) {
        let mut stops = Vec::new();
        for (i, one) in self.all.iter().enumerate().filter(|(_, o)| !o.it.disabled) {
            stops.push((i, Spot::Text));
            if one.it.out() {
                stops.push((i, Spot::Droplet));
            }
        }
        let here = |s: &(usize, Spot)| self.all[s.0].it.focused() == Some(s.1);
        let next = stops.iter().position(here).map_or(0, |i| i + 1);
        for one in &mut self.all {
            one.it.focus(None, false);
        }
        if let Some((i, spot)) = stops.get(next) {
            self.all[*i].it.focus(Some(*spot), true);
        }
    }

    fn listen(&mut self) {
        for one in &mut self.all {
            for said in one.it.said() {
                match said {
                    Told::Cleared => one.write(String::new()),
                    Told::Message(i, comes) => self.shown[1].push((i, comes, self.now)),
                    Told::Pressed(_) => {}
                }
            }
        }
    }
}

impl Component for Stage {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        if let Event::Key { key, down, .. } = event {
            let droplet = self
                .focused()
                .is_some_and(|o| o.it.focused() == Some(Spot::Droplet));
            match key {
                Key::Tab if *down => self.tab(),
                Key::Enter if *down && !droplet => {
                    if let Some(one) = self.focused().filter(|o| o.form) {
                        one.submit();
                    }
                }
                Key::Backspace if *down && !droplet => {
                    if let Some(one) = self.focused() {
                        let mut text = one.text.clone();
                        text.pop();
                        one.write(text);
                    }
                }
                _ => {}
            }
        }
        let mut any = false;
        for one in &mut self.all {
            any |= one.it.event(event, engine);
        }
        self.listen();
        any
    }
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.now = tick.now;
        let mut any = false;
        for one in &mut self.all {
            any |= one.it.step(tick, engine);
        }
        self.listen();
        any
    }
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        for one in &self.all {
            one.it.paint(engine, scene);
        }
    }
}

impl Part for Stage {
    fn on(&mut self) -> &mut dyn Component {
        self
    }

    fn told(&mut self, entry: &[Value], _rest: &[Value], _engine: &mut Engine) {
        match entry[3].as_str().unwrap_or("") {
            "type" => {
                if let Some(one) = self.focused() {
                    let text = one.text.clone() + entry[4].as_str().unwrap_or("");
                    one.write(text);
                    if one.wrong {
                        let fault = one.fault();
                        one.wrong = fault.is_some();
                        one.it.check(fault);
                    }
                }
            }
            "shown" => {
                let which = usize::from(entry[4] == "mismatch");
                let at = n(&entry[0]) / 1000.0;
                self.shown[0].push((which, entry[5] == true, at));
            }
            what => println!("told {what}?"),
        }
    }

    fn view(&self, name: &str) -> Option<Id> {
        let i = self.glasses.iter().position(|k| k == name)?;
        self.all.get(i).map(|o| o.it.id)
    }

    fn compare(&self, ms: f64, said: &Said, all: &[Flat], styles: &mut Styles) {
        for one in &self.all {
            let it = &one.it;
            let what = format!("field {}", it.id / 100);
            let (places, shift) = (it.places(), it.shift());
            let by = |r: Rect| Rect::new(r.x + shift, r.y, r.w, r.h);
            let glass = by(places.glass);
            // Those of theirs that lie in this field.
            let own = |name: &str| -> Vec<&Value> {
                let of = said.iter().filter(|(k, _)| starts(Some(k), name));
                let near = glass.grown(6.0);
                of.map(|(_, v)| v)
                    .filter(|v| near.has(rect(v).middle()))
                    .collect()
            };
            let mut same = |kind: &str, theirs: Option<&&Value>, ours: Rect| match theirs {
                Some(v) => styles.rect(ms, &what, kind, rect(v), ours),
                None => styles.same(ms, &what, "missing", 1.0, 0.0),
            };
            same("glass", own("glass").first(), glass);
            same("input", own("input").first(), by(places.input));
            let mut beside = own("start");
            beside.sort_by(|a, b| rect(a).x.total_cmp(&rect(b).x));
            for (i, r) in [places.start, places.end].iter().flatten().enumerate() {
                same("beside it", beside.get(i), by(*r));
            }
            if let Some(r) = places.droplet {
                same("droplet", own("drop").first(), by(r));
            }
            if let Some(v) = own("cross").first() {
                let [clear, size, blur] = it.cross();
                styles.same(ms, &what, "cross fades", n(&v["o"]), clear);
                styles.same(ms, &what, "cross's size", number(&v["sc"], 1.0), size);
                styles.same(ms, &what, "cross's blur", number(&v["f"], 0.0), blur);
            }
            if let Some(v) = own("drop").first() {
                let ring = it.focused() == Some(Spot::Droplet) && v["outlineStyle"] == "solid";
                let theirs = f64::from(u8::from(v["outlineStyle"] == "solid"));
                styles.same(ms, &what, "a ring", theirs, f64::from(u8::from(ring)));
            }
            if !one.form {
                continue;
            }
            let label = said.iter().find(|(k, _)| starts(Some(k), "label"));
            if let (Some((_, v)), Some((r, ..))) = (label, ink(all, 7)) {
                styles.rect(ms, &what, "label", rect(v), r);
            }
            let mut theirs: Vec<(u32, &Value)> = said
                .iter()
                .filter(|(k, v)| starts(Some(k), "pill") && n(&v["o"]) > 0.0)
                .map(|(k, v)| (k[5..].parse().unwrap_or(0), v))
                .collect();
            // (One that has gone stays for as long as the browser takes to tell React so, and cannot be seen.)
            theirs.sort_by_key(|p| p.0);
            let now = self.now;
            let mut ours: Vec<(Rect, [f64; 4])> =
                it.messages.iter().flat_map(|m| m.pills(now)).collect();
            ours.retain(|o| o.1[0] > 0.0);
            styles.same(ms, &what, "pills", theirs.len() as f64, ours.len() as f64);
            for (_, v) in theirs {
                // (Two at once differ in width, or the older one is the clearer: the nearest is its twin.)
                let (r, clear) = (rect(v), n(&v["o"]));
                let far =
                    |o: &(Rect, [f64; 4])| (o.0.w * o.1[2] - r.w).abs() + (o.1[0] - clear).abs();
                let nearest =
                    (0..ours.len()).min_by(|a, b| far(&ours[*a]).total_cmp(&far(&ours[*b])));
                let Some((at, [o, down, size, blur])) = nearest.map(|i| ours.remove(i)) else {
                    break;
                };
                let [x, y] = at.middle();
                let (w, h) = (at.w * size, at.h * size);
                let at = Rect::new(it.at[0] + x - w / 2.0, it.at[1] + y + down - h / 2.0, w, h);
                styles.rect(ms, &what, "pill", r, by(at));
                styles.same(ms, &what, "pill fades", clear, o);
                styles.same(ms, &what, "pill's blur", number(&v["f"], 0.0), blur);
            }
        }
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let [theirs, ours] = &self.shown;
        if theirs.len() != ours.len() {
            println!(
                "the messages came and went {} times, ours {}",
                theirs.len(),
                ours.len()
            );
        }
        for (a, b) in theirs.iter().zip(ours) {
            let same = (a.0, a.1) == (b.0, b.1) && (a.2 - b.2).abs() < 0.03;
            if !same {
                println!("a message: theirs {a:?}, ours {b:?}");
            }
        }
    }
}
