//! Replays recordings of the website's Date Reel page against [`liquid_glass::components::date_reel`]: the same
//! pointer, wheel and keys at the same times, then every row of every reel (what it says, where it stands, its scale and
//! opacity), the widths of the reels, the value and the focus, side by side.
//!
//! `cargo run --example compare_date_reel -- recording.json …` (`show` prints the first differences)

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;

use std::collections::BTreeMap;
use std::rc::Rc;

use common::{Trace, n};
use liquid_glass::components::date_reel::{
    Away, Date, DateReel, Field, HEIGHT, Locale, Mode, ROW, ROWS, Setup, name,
};
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::Engine;
use liquid_glass::scene::{Item, Rect, Scene, Words};
use pixels::Shots;
use serde_json::Value;

type Said = BTreeMap<String, Value>;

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
        let d = if d.is_nan() { f64::INFINITY } else { d };
        let w = self.worst.entry(kind.to_string()).or_default();
        if d > w.0 {
            *w = (
                d,
                format!("{what} at {ms:.0} ms: theirs {theirs:.5}, ours {ours:.5}"),
            );
        }
        if self.show && d > 2e-4 && self.shown < 50 {
            self.shown += 1;
            println!("  {ms:.1} ms {what} {kind}: theirs {theirs:.5}, ours {ours:.5}");
        }
    }
    fn report(&self) {
        println!("{} numbers; the worst difference of each kind:", self.count);
        for (kind, (d, at)) in &self.worst {
            println!("  {kind:14} {d:.6}  {at}");
        }
    }
}

/// All the numbers of a CSS value, in order.
fn numbers(v: &Value) -> Vec<f64> {
    let s = v.as_str().unwrap_or("").replace("translate3d", "");
    let parts = s.split(|c: char| !(c.is_ascii_digit() || "+-.".contains(c)));
    parts.filter_map(|p| p.parse().ok()).collect()
}

fn key(name: &str) -> Option<Key> {
    Some(match name {
        "Enter" => Key::Enter,
        "Escape" => Key::Escape,
        "Tab" => Key::Tab,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        _ => return None,
    })
}

fn field(name: &str) -> Field {
    match name {
        "year" => Field::Year,
        "month" => Field::Month,
        "day" => Field::Day,
        "hour" => Field::Hour,
        "minute" => Field::Minute,
        _ => Field::Period,
    }
}

fn main() {
    let show = std::env::args().any(|a| a == "show");
    for path in std::env::args().skip(1).filter(|a| a != "show") {
        println!("── {path}");
        replay(&Trace::load(&path), &path, show);
    }
}

fn two(v: &str, at: usize) -> i32 {
    v.get(at..at + 2).and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// The value that the website's inputs hold, as ISO.
fn value(said: &Said, fields: &[Field], mode: Mode) -> Option<String> {
    let part = |f: Field| {
        let i = fields.iter().position(|x| *x == f)?;
        let now = &said.get(&format!("input.{i}"))?["@aria-valuenow"];
        now.as_str()?.parse::<i32>().ok()
    };
    let date = || {
        let (y, m, d) = (part(Field::Year)?, part(Field::Month)?, part(Field::Day)?);
        Some(format!("{y:04}-{m:02}-{d:02}"))
    };
    let time = || {
        let (h, m) = (part(Field::Hour)?, part(Field::Minute)?);
        let h = match fields.contains(&Field::Period) {
            true => h % 12 + 12 * part(Field::Period)?,
            false => h,
        };
        Some(format!("{h:02}:{m:02}"))
    };
    Some(match mode {
        Mode::Date => date()?,
        Mode::Time => time()?,
        Mode::DateTime => format!("{}T{}", date()?, time()?),
    })
}

/// The names a page in this language has: as recorded, or those of the two languages the website speaks.
fn locale(lang: &str, extra: &Value) -> Locale {
    let given = |k: &str| -> Option<Vec<String>> {
        let all = extra[k].as_array()?.iter();
        Some(all.map(|v| v.as_str().unwrap_or("").into()).collect())
    };
    let english = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec";
    let turkish = "Oca Şub Mar Nis May Haz Tem Ağu Eyl Eki Kas Ara";
    let months = if lang.starts_with("tr") {
        turkish
    } else {
        english
    };
    let mut it = Locale::of(lang);
    it.months = given("months").unwrap_or_else(|| months.split(' ').map(Into::into).collect());
    if let Some([am, pm]) = given("periods").as_deref() {
        it.periods = [am.clone(), pm.clone()];
    }
    it
}

fn day(v: &Value) -> Option<Date> {
    let s = v.as_str()?;
    Date::new(s.get(..4)?.parse().ok()?, two(s, 5), two(s, 8))
}

/// The days that cannot be chosen, as the page was given them.
fn away(v: &Value) -> Vec<Away> {
    let one = |v: &Value| {
        if let Some(d) = day(v) {
            return Some(Away::On(d));
        }
        if let Some(days) = v["dayOfWeek"].as_array() {
            return Some(Away::Weekdays(days.iter().map(|d| n(d) as i32).collect()));
        }
        Some(Away::Between(day(&v["from"])?, day(&v["to"])?))
    };
    v.as_array().into_iter().flatten().filter_map(one).collect()
}

fn painted(it: &DateReel, engine: &Engine) -> Scene {
    let mut scene = Scene::default();
    it.paint(engine, &mut scene);
    scene
}

/// The blocks as the browser draws them: the recording has them 2 px inside their rows, as the edge of a row is that of
/// a layer of its own, whose box lies on whole px.
fn blocks(scene: &mut Scene) {
    for i in &mut scene.items {
        if let Item::Ink(_, r, _) = i {
            *r = Rect::new(r.x + 2.0, r.y + 2.0, r.w.round() - 4.0, r.h - 4.0);
        }
    }
}

fn replay(trace: &Trace, path: &str, show: bool) {
    let log = trace.log();
    let start = n(&log[0][0]);
    let css = |l: &Value| Some((l[2].as_str()?.to_string(), l[3].clone()));
    let first: Said = log
        .iter()
        .take_while(|l| n(&l[0]) == start)
        .filter(|l| l[1] == "css")
        .filter_map(css)
        .collect();
    let cols: Vec<&Value> = (0..)
        .map_while(|i| first.get(&format!("col.{i}")))
        .collect();
    let fields: Vec<Field> = cols
        .iter()
        .map(|c| field(c["@data-reel"].as_str().unwrap_or("")))
        .collect();
    let has = |f: Field| fields.contains(&f);
    let mode = match (has(Field::Year), has(Field::Hour)) {
        (true, true) => Mode::DateTime,
        (true, false) => Mode::Date,
        _ => Mode::Time,
    };
    let extra = &trace.told["extra"];
    let (opts, lang) = (
        &extra["opts"],
        extra["lang"].as_str().unwrap_or("en").to_string(),
    );
    let lang = opts["locale"].as_str().map_or(lang, str::to_string);
    let now = extra["now"]
        .as_str()
        .unwrap_or("2027-01-01T00:00")
        .to_string();
    let year = now.get(..4).and_then(|y| y.parse().ok()).unwrap_or(2027);
    let today = Date::new(year, two(&now, 5), two(&now, 8)).unwrap_or(Date::of_number(0));
    let twelve = has(Field::Period);
    let text = |k: &str| opts[k].as_str().map(str::to_string);
    let intro = !first["root.0"]["@data-reel-intro"].is_null();
    let names = locale(&lang, extra);
    let order: Vec<Field> = names.order.into_iter().filter(|f| has(*f)).collect();
    if order != fields {
        println!("  the order: theirs {fields:?}, ours {order:?}");
    }
    let setup = Setup {
        mode,
        twelve: has(Field::Hour).then_some(twelve),
        locale: names.clone(),
        unavailable: away(&opts["unavailable"]),
        dark: trace.dark(),
        min: text("min"),
        max: text("max"),
        minute_step: opts["minuteStep"]
            .as_i64()
            .unwrap_or(if opts["locale"].is_null() { 5 } else { 1 }) as i32,
        disabled: opts["disabled"] == true,
        read_only: opts["readOnly"] == true,
        intro,
        now: (today, [two(&now, 11), two(&now, 14)]),
        ..Setup::default()
    };
    let wide: Vec<(Field, f64)> = fields
        .iter()
        .copied()
        .zip(cols.iter().map(|c| n(&c["at"][2]) - 16.0))
        .collect();
    let dpr = extra["dpr"].as_f64().unwrap_or(1.5);
    let mut shots = Shots::beside(path, dpr);
    // (On the pictures each entry is a block in its colour, as large as its line.)
    let block = shots.as_mut().map_or(0, |s| {
        s.bare = false;
        s.plain([255; 4])
    });
    let tongue = names.clone();
    let say = move |f: Field, v: i32, _: bool| {
        let w = wide.iter().find(|(x, _)| *x == f).map_or(0.0, |(_, w)| *w);
        Words::whole(block, [w, ROW], &name(f, v, twelve, &tongue))
    };
    let at = [n(&cols[0]["at"][0]), n(&cols[0]["at"][1])];
    let away = if intro { [0.0, 5000.0] } else { at };
    let mut engine = Engine::default();
    engine.window = match &extra["view"] {
        Value::Null => [1440.0, 900.0],
        v => [n(&v[0]), n(&v[1])],
    };
    engine.dpr = dpr;
    engine.clock = start / 1000.0;
    let mut it = DateReel::new(setup, away, Rc::new(say))
        .with_value(value(&first, &fields, mode).as_deref());
    // (A recording that goes on where another ended has the focus from there.)
    for (i, f) in fields.iter().enumerate() {
        if ringed(&first[&format!("input.{i}")]) {
            it.set_focus(Some(*f));
        }
    }
    let mut styles = Styles {
        show,
        ..Styles::default()
    };
    let (mut theirs, mut frame) = (first.clone(), -1.0);
    for (i, l) in log.iter().enumerate() {
        let (ms, kind) = (n(&l[0]), l[1].as_str().unwrap_or(""));
        if kind == "tick" && ms != frame {
            let here = log[i..].iter().take_while(|l| n(&l[0]) == ms);
            let root = here.filter(|l| l[1] == "css" && l[2] == "root.0");
            if intro
                && root
                    .last()
                    .is_some_and(|l| l[3]["@data-reel-intro"].is_null())
            {
                // It came into sight after the last frame, and the page shows it on this one.
                let at = log[i..].iter().find(|l| l[1] == "css" && l[2] == "col.0");
                let at = at.map_or(&theirs["col.0"]["at"], |l| &l[3]["at"]);
                it.place([n(&at[0]), n(&at[1])]);
                engine.clock = frame / 1000.0;
                it.seen(&engine);
            }
            frame = ms;
            let moving = engine.frame_with(ms / 1000.0, &mut [&mut it]);
            if let Some(shots) = &mut shots {
                let here = log[i..].iter().take_while(|l| n(&l[0]) == ms);
                let shot = here.filter(|l| l[1] == "shot").find_map(|l| l[2].as_str());
                let [w, h] = it.size();
                shots.around = vec![Rect::new(at[0], at[1], w, h).grown(6.0)];
                let mut scene = painted(&it, &engine);
                blocks(&mut scene);
                shots.frame(scene, &engine, ms / 1000.0, moving, shot);
            }
        }
        engine.clock = ms / 1000.0;
        let at = [n(&l[2]), n(&l[3])];
        let event = match kind {
            "pointermove" => Some(Event::Move(at)),
            "pointerdown" => Some(Event::Down(at)),
            "pointerup" => Some(Event::Up(at)),
            "wheel" => Some(Event::Wheel(at, [0.0, n(&l[5])])),
            "keydown" => match (
                l[5].as_str().unwrap_or(""),
                key(l[5].as_str().unwrap_or("")),
            ) {
                (_, Some(key)) => Some(Event::Key {
                    key,
                    down: true,
                    shift: false,
                }),
                (c, None) => Some(Event::Text(c.to_string())),
            },
            _ => None,
        };
        if let Some(event) = event {
            it.event(&event, &mut engine);
        }
        match kind {
            "pointerup" if it.focus().is_none() => {
                // A button of the page sets the value: the next frame shows which.
                let mut next = theirs.clone();
                let after = log[i..].iter().take_while(|l| n(&l[0]) < ms + 12.0);
                next.extend(after.filter(|l| l[1] == "css").filter_map(css));
                let to = value(&next, &fields, mode);
                if to != value(&theirs, &fields, mode) {
                    it.set_value(to.as_deref(), &engine);
                }
            }
            "css" => {
                let (what, now) = css(l).unwrap_or_default();
                theirs.insert(what, now);
            }
            "shown" => compare(&it, &theirs, ms - start, &mut styles, (twelve, &names)),
            _ => {}
        }
    }
    println!("ends at {:?}", it.value());
    styles.report();
    if let Some(shots) = shots {
        shots.report();
    }
}

/// Whether the ring of the focus shows on an input.
fn ringed(input: &Value) -> bool {
    let ring = input["box-shadow"]
        .as_str()
        .is_some_and(|s| s.contains(" 2px"));
    input["@data-pressed"].is_null() && ring
}

fn compare(
    it: &DateReel,
    theirs: &Said,
    ms: f64,
    styles: &mut Styles,
    (twelve, names): (bool, &Locale),
) {
    let looks = it.looks();
    let place = &theirs["col.0"]["at"];
    let invalid = !theirs["field.0"]["@data-invalid"].is_null();
    styles.same(
        ms,
        "picker",
        "invalid",
        f64::from(u8::from(invalid)),
        f64::from(u8::from(it.invalid())),
    );
    for (i, look) in looks.iter().enumerate() {
        let what = format!("{:?}", look.field);
        let col = &theirs[&format!("col.{i}")];
        // (Its place may be another: an intro waits out of sight.)
        styles.same(
            ms,
            &what,
            "reel x",
            n(&col["at"][0]) - n(&place[0]),
            look.at.x - looks[0].at.x,
        );
        styles.same(ms, &what, "reel width", n(&col["at"][2]), look.at.w);
        styles.same(ms, &what, "reel height", n(&col["at"][3]), HEIGHT);
        for side in ["drum", "lens"] {
            let fade = numbers(&theirs[&format!("{side}.{i}")]["opacity"])[0];
            styles.same(
                ms,
                &format!("{what} {side}"),
                "fades in",
                fade,
                look.opacity,
            );
        }
        let input = &theirs[&format!("input.{i}")];
        let ring = ringed(input);
        let ours = it.focus() == Some(look.field) && it.ringed();
        styles.same(
            ms,
            &what,
            "ring",
            f64::from(u8::from(ring)),
            f64::from(u8::from(ours)),
        );
        for (k, row) in look.rows.iter().enumerate() {
            let says = row
                .value
                .map_or(String::new(), |v| name(look.field, v, twelve, names));
            for (side, band) in [("faint", false), ("sharp", true)] {
                let v = &theirs[&format!("{side}.{}", i * ROWS + k)];
                let what = format!("{what} {side} {k}");
                let same = v["text"] == says.as_str();
                let note = format!("{what} ({} / {says})", v["text"]);
                styles.same(ms, &note, "says", 1.0, f64::from(u8::from(same)));
                let at = numbers(&v["~transform"]);
                let opacity = numbers(&v["~opacity"])[0];
                let at = if at.len() == 5 {
                    [at[1], at[3], at[4]]
                } else {
                    [0.0; 3]
                };
                styles.same(ms, &what, "row y", at[0], row.y);
                styles.same(ms, &what, "row width", at[1], row.scale[0]);
                styles.same(ms, &what, "row height", at[2], row.scale[1]);
                // Where it ends up on the page.
                if row.seen {
                    let [_, y, w, h] = [0, 1, 2, 3].map(|i| n(&v["at"][i]));
                    let middle = n(&col["at"][1]) + look.at.h / 2.0 + row.y;
                    styles.same(ms, &what, "row place", y + h / 2.0, middle);
                    styles.same(ms, &what, "row size", w, (look.at.w - 16.0) * row.scale[0]);
                }
                let ours = if band {
                    f64::from(u8::from(row.seen))
                } else {
                    row.opacity
                };
                styles.same(ms, &what, "row opacity", opacity, ours);
            }
        }
    }
}
