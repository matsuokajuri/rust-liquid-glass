//! Date Reel (glass-date-reel.tsx): a date and time picker of wheels that turn through one band across them.
//!
//! The band is not glass: a flat fill, no engine, no picture of the page. Above it a sharp copy of the reels
//! shows what the band holds. Every reel is a segment of UI SDK's Date Input (Time Input with [`Mode::Time`]): the
//! arrow keys, typed digits, AM and PM, min and max and what cannot be chosen are that input's, and the reels turn
//! to whatever value it has. The value is an ISO string (`2026-12-10T09:00`, `2026-12-10` or `09:00`). That part is
//! rewritten in Rust from `@ui-sdk/core` 0.1.0-beta.13 (Copyright 2026 Vercel, Inc., Apache-2.0: see `LICENSE-APACHE`).
//!
//! The motion was measured by the original frame by frame on Arc UI's Date reel: its drum (20° a row, a radius of
//! 3.36 rows, a perspective four radii away, opacity cos^1.5), its drag, its flick (friction of e^-3t that lands on
//! an entry), its settle, its stretch and its way in. None of it is to be tuned.

use std::f64::consts::FRAC_PI_2;
use std::rc::Rc;

use crate::components::{Component, Event, Key, Tick};
use crate::css::{Ease, Transition};
use crate::engine::Engine;
use crate::layer::fixed;
use crate::scene::{Group, Matrix, Owner, Rect, Rgba, Scene, Words, hex};
use crate::spring::{Spring, Tune, rubber_band, tune};

// ── DATE_REEL ──

/// The height of a row, in px. All the other lengths are in rows.
pub const ROW: f64 = 36.0;
/// A row turns the drum this far.
const ANGLE: f64 = 20.0 * std::f64::consts::PI / 180.0;
/// The drum's radius, and how far the eye is, in radii.
const RADIUS: f64 = 3.36;
const DEPTH: f64 = 4.0;
/// A row's opacity is cos(angle) to this power.
const FADE: f64 = 1.5;
/// The finger moves this many px for one row.
const DRAG: f64 = 42.0;
const FRICTION: f64 = 3.0;
/// A reel that is let go or stepped by a key, one that a value from outside turns, and one under the wheel.
const SETTLE: Tune = tune(17.5, 1.04);
const SET: Tune = tune(12.75, 1.04);
const WHEEL: Tune = tune(52.5, 1.18);
/// Past its ends: the limit in rows, and the resistance.
const STRETCH: [f64; 2] = [3.0, 0.5];
/// A wheel turns one row in this many px, and has stopped after this many seconds.
const WHEEL_ROW: f64 = 60.0;
const WHEEL_IDLE: f64 = 0.15;
/// Seconds between two reels that set off together.
const STAGGER: f64 = 0.07;
/// The way in: rows (one more for each reel after the first), the fade, and how long after it the reel turns.
const INTRO: f64 = 6.0;
const REVEAL: (f64, Ease) = (0.36, Ease(0.22, 1.0, 0.36, 1.0));
const REVEAL_TURN: f64 = 0.12;
/// Rows drawn on each side of the band: past 4 a row has turned away.
const SIDE: i64 = 5;
/// The rows of one reel. A row keeps its place among them while it turns.
pub const ROWS: usize = SIDE as usize * 2 + 1;

/// The picker's height, and where the band is in it, on the grid of Chrome's layout: 1/64 px, cut off.
pub const HEIGHT: f64 = laid(2.0 * RADIUS * ROW);
const BAND: f64 = laid(RADIUS * ROW - ROW / 2.0);
const fn laid(v: f64) -> f64 {
    (v * 64.0) as i32 as f64 / 64.0
}
/// Beside the entries of each reel (`px-2`), and the band's corners (`rounded-xl`).
const PAD: f64 = 8.0;
const ROUND: f64 = 12.0;
/// `ring-2` of a reel that has the focus.
const RING: Rgba = hex(0x3291ff, 1.0);
/// A key counts for a change of the value that comes this soon after it.
const KEYED: f64 = 0.25;

// ── The calendar ──

/// A day of the Gregorian calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: i32,
    pub day: i32,
}

/// How many days a month has. Month 13 or 0 has none.
pub fn days_in(year: i32, month: i32) -> i32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    }
}

impl Date {
    /// A day there is, from year 1 to 9999.
    pub fn new(year: i32, month: i32, day: i32) -> Option<Self> {
        let there = (1..=9999).contains(&year) && (1..=days_in(year, month)).contains(&day);
        there.then_some(Self { year, month, day })
    }

    /// Days since the first of January 1970. (Counted in years that begin in March, so that the odd day is the last.)
    pub fn number(&self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let (era, month) = (y.div_euclid(400), i64::from((self.month + 9) % 12));
        let of_era = y.rem_euclid(400);
        let of_year = (153 * month + 2) / 5 + i64::from(self.day) - 1;
        era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
    }

    /// The day with this number.
    pub fn of_number(number: i64) -> Self {
        let z = number + 719_468;
        let (era, day) = (z.div_euclid(146_097), z.rem_euclid(146_097));
        let of_era = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
        let of_year = day - (365 * of_era + of_era / 4 - of_era / 100);
        let m = (5 * of_year + 2) / 153;
        let month = (m + 2) % 12 + 1;
        Self {
            year: (of_era + era * 400 + i64::from(month <= 2)) as i32,
            month: month as i32,
            day: (of_year - (153 * m + 2) / 5 + 1) as i32,
        }
    }

    /// 0 is Sunday.
    pub fn weekday(&self) -> i32 {
        (self.number() + 4).rem_euclid(7) as i32
    }

    fn parse(s: &str) -> Option<Self> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        Self::new(digits(&b[..4])?, digits(&b[5..7])?, digits(&b[8..])?)
    }

    fn iso(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

fn digits(b: &[u8]) -> Option<i32> {
    b.iter().try_fold(0, |n, c| {
        c.is_ascii_digit().then(|| n * 10 + i32::from(c - b'0'))
    })
}

/// A date, a time of day (hour, minute, second) or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Moment {
    date: Option<Date>,
    time: Option<[i32; 3]>,
}

impl Moment {
    fn parse(s: &str) -> Option<Self> {
        let (date, time) = match s.split_once('T') {
            Some((d, t)) => (d, t),
            None if s.as_bytes().get(2) == Some(&b':') => ("", s),
            None => (s, ""),
        };
        let mut it = Self::default();
        if !date.is_empty() {
            it.date = Some(Date::parse(date)?);
        }
        if !time.is_empty() {
            it.time = Some(Self::time(time)?);
        }
        (it.date.is_some() || it.time.is_some()).then_some(it)
    }

    /// `hh:mm`, `hh:mm:ss` or `hh:mm:ss.…`.
    fn time(s: &str) -> Option<[i32; 3]> {
        let (s, rest) = s.split_once('.').unwrap_or((s, "0"));
        let b = s.as_bytes();
        let fits = matches!(b.len(), 5 | 8) && b[2] == b':' && b.get(5).is_none_or(|c| *c == b':');
        if !fits || digits(rest.as_bytes()).is_none() && rest.len() < 9 || rest.is_empty() {
            return None;
        }
        let second = b.get(6..).map_or(Some(0), digits)?;
        let time = [digits(&b[..2])?, digits(&b[3..5])?, second];
        (time[0] < 24 && time[1] < 60 && time[2] < 60).then_some(time)
    }

    /// Which comes first. Where one of two dates has no time the days alone are compared.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let day = self.date.cmp(&other.date);
        let whole = self.time.is_none() || other.time.is_none();
        if self.date.is_some() && other.date.is_some() && whole {
            return day;
        }
        day.then(self.time.cmp(&other.time))
    }
}

// ── What the picker is ──

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    DateTime,
    Date,
    Time,
}

/// What a reel turns (a segment of the input).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Year,
    Month,
    Day,
    Hour,
    Minute,
    /// 0 is AM, 1 is PM.
    Period,
}

use Field::{Day, Hour, Minute, Month, Period, Year};

/// What a language says of dates: in which order, on which clock, and how the halves of the day are called.
#[derive(Clone, Debug, PartialEq)]
pub struct Locale {
    /// All six, in the order they are written in. A 24 hour clock leaves [`Field::Period`] out.
    pub order: [Field; 6],
    /// The clock runs to 12.
    pub twelve: bool,
    /// What may be typed for AM and PM. (`am` and `pm` always may.)
    pub periods: [String; 2],
    /// The months' names, for a date that is pasted in words. May be empty.
    pub months: Vec<String>,
}

impl Default for Locale {
    fn default() -> Self {
        Self::of("en-US")
    }
}

impl Locale {
    /// The order and the clock of a language, by its tag (`tr`, `en-GB`), from Unicode's CLDR 48: what
    /// `Intl.DateTimeFormat` has for it. One that is not in the list has the commonest: day, month, year, 24 hours.
    pub fn of(tag: &str) -> Self {
        let tag = tag.replace('_', "-");
        let lang = tag.split('-').next().unwrap_or("").to_ascii_lowercase();
        let region = tag
            .split('-')
            .skip(1)
            .find(|p| p.len() == 2)
            .unwrap_or("")
            .to_ascii_uppercase();
        let hant = tag.split('-').any(|p| p.eq_ignore_ascii_case("hant"));
        let ymd = [Year, Month, Day, Hour, Minute, Period];
        let dmy = [Day, Month, Year, Hour, Minute, Period];
        let mdy = [Month, Day, Year, Hour, Minute, Period];
        // (The half of the day before the hour.)
        let first = |[a, b, c, ..]: [Field; 6]| [a, b, c, Period, Hour, Minute];
        let (order, twelve) = match (lang.as_str(), region.as_str()) {
            ("en", "ZA") | ("fr", "CA") => (ymd, false),
            ("en", "CA") => (ymd, true),
            ("en", "GB" | "IE") => (dmy, false),
            ("en", "AU" | "IN" | "NZ") => (dmy, true),
            ("en" | "fil", _) | ("or", _) => (mdy, true),
            ("es", "MX" | "US" | "419") => (dmy, true),
            ("es", _) if tag.ends_with("-419") => (dmy, true),
            ("zh", "HK") => (first(dmy), true),
            ("zh", "TW") => (first(ymd), true),
            ("zh", _) if hant => (first(ymd), true),
            ("ko", _) => (first(ymd), true),
            ("zh" | "ja" | "hu" | "si", _) => (first(ymd), false),
            ("my" | "tr", _) => (first(dmy), false),
            ("af" | "eu" | "fa" | "lt" | "mn" | "ne" | "sv" | "zu", _) => (ymd, false),
            (
                "am" | "ar" | "bn" | "el" | "gu" | "hi" | "km" | "kn" | "ml" | "mr" | "ms" | "pa"
                | "sq" | "ta" | "te" | "ur",
                _,
            ) => (dmy, true),
            ("ky", _) => ([Year, Day, Month, Hour, Minute, Period], false),
            ("vi", _) => ([Hour, Minute, Period, Day, Month, Year], false),
            _ => (dmy, false),
        };
        Self {
            order,
            twelve,
            periods: ["AM".into(), "PM".into()],
            months: Vec::new(),
        }
    }
}

/// Days that cannot be chosen (UI SDK's matchers).
#[derive(Clone, Debug)]
pub enum Away {
    On(Date),
    /// Both ends count.
    Between(Date, Date),
    /// 0 is Sunday.
    Weekdays(Vec<i32>),
    Before(Date),
    After(Date),
    If(fn(Date) -> bool),
}

impl Away {
    fn has(&self, day: Date) -> bool {
        match self {
            Self::On(d) => day == *d,
            Self::Between(a, b) => day >= *a && day <= *b,
            Self::Weekdays(days) => days.contains(&day.weekday()),
            Self::Before(d) => day < *d,
            Self::After(d) => day > *d,
            Self::If(is) => is(day),
        }
    }
}

/// The name of an entry, as the caller draws it: of `Field`, with this value, and whether it is the sharp one in the
/// band (`font-medium`) or the faint one on the drum. 18 px, figures all as wide as each other, and its size is that of
/// its line: the middle of it comes to the middle of the row. [`name`] says what the original writes.
pub type Say = Rc<dyn Fn(Field, i32, bool) -> Words>;

#[derive(Clone)]
pub struct Setup {
    pub mode: Mode,
    /// The earliest and the latest value (ISO). Outside them the value is invalid. Also where the year's reel begins and
    /// ends; left out, 100 years back and 20 ahead.
    pub min: Option<String>,
    pub max: Option<String>,
    /// A clock of 12 hours or of 24. `None`: the locale's.
    pub twelve: Option<bool>,
    pub locale: Locale,
    pub unavailable: Vec<Away>,
    /// Minutes between two entries of the minute's reel.
    pub minute_step: i32,
    /// The reels turn in, one after another, the first time the picker is seen.
    pub intro: bool,
    pub disabled: bool,
    pub read_only: bool,
    /// The page runs from right to left: so do the reels, and the left and right keys.
    pub rtl: bool,
    pub dark: bool,
    /// The local time. Parts of a value that are missing are taken from it, and the year's reel lies around it.
    pub now: (Date, [i32; 2]),
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            mode: Mode::DateTime,
            min: None,
            max: None,
            twelve: None,
            locale: Locale::default(),
            unavailable: Vec::new(),
            minute_step: 1,
            intro: true,
            disabled: false,
            read_only: false,
            rtl: false,
            dark: false,
            now: (Date::of_number(0), [0, 0]),
        }
    }
}

// ── The input (UI SDK's Date Input and Time Input) ──

/// The value of each part that has one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Fields([Option<i32>; 6]);

impl Fields {
    fn get(&self, f: Field) -> Option<i32> {
        self.0[f as usize]
    }
    fn with(mut self, f: Field, v: Option<i32>) -> Self {
        self.0[f as usize] = v;
        self
    }
    /// The day held to the length of its month. (In no year yet, a leap year's.)
    fn whole_day(self) -> Self {
        match (self.get(Day), self.get(Month)) {
            (Some(d), Some(m)) => {
                self.with(Day, Some(d.min(days_in(self.get(Year).unwrap_or(2000), m))))
            }
            _ => self,
        }
    }
}

/// What was typed into a part that is not finished.
#[derive(Clone, Debug, PartialEq)]
struct Typed {
    field: Field,
    text: String,
}

/// The digits a part takes.
fn long(f: Field) -> usize {
    if f == Year { 4 } else { 2 }
}

/// Page Up and Page Down step by this.
fn page(f: Field) -> i32 {
    match f {
        Year => 5,
        Month | Hour => 3,
        Day => 7,
        Minute => 15,
        Period => 1,
    }
}

/// What the original writes for an entry: figures, the month's short name, AM or PM.
pub fn name(field: Field, value: i32, twelve: bool, locale: &Locale) -> String {
    match field {
        Minute => format!("{value:02}"),
        Hour if !twelve => format!("{value:02}"),
        Month | Period => {
            let names: &[String] = if field == Month {
                &locale.months
            } else {
                &locale.periods
            };
            let i = value - i32::from(field == Month);
            let named = usize::try_from(i).ok().and_then(|i| names.get(i));
            named.cloned().unwrap_or_else(|| value.to_string())
        }
        _ => value.to_string(),
    }
}

// ── A reel ──

/// Its entries: `min + i × step`, `count` of them, and whether it goes round.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spec {
    min: i32,
    count: i64,
    step: i32,
    cyclic: bool,
}

impl Spec {
    fn index(&self, value: i32) -> i64 {
        let at = f64::from(value - self.min) / f64::from(self.step);
        (at + 0.5).floor() as i64
    }
    fn held(&self, i: i64) -> i64 {
        i.min(self.count - 1).max(0)
    }
    /// The same, where the reel ends.
    fn inside(&self, i: i64) -> i64 {
        if self.cyclic { i } else { self.held(i) }
    }
    fn value(&self, i: i64) -> i32 {
        let i = if self.cyclic {
            i.rem_euclid(self.count)
        } else {
            self.held(i)
        };
        self.min + i as i32 * self.step
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Motion {
    Rest,
    Drag,
    Glide,
    Spring,
    Wheel,
}

#[derive(Clone, Debug)]
struct Drag {
    y0: f64,
    pos0: f64,
    /// When and where the finger was, the last eight times.
    samples: Vec<[f64; 2]>,
    moved: f64,
}

#[derive(Clone, Debug)]
struct Reel {
    field: Field,
    spec: Spec,
    /// Where it stands, in entries. A cyclic one's may leave 0…count: its names go round.
    pos: f64,
    /// The entry it was last sent to, and the value the input holds for it.
    target: i64,
    value: Option<i32>,
    motion: Motion,
    spring: Spring,
    pace: Tune,
    /// Glide: what the remaining way falls at, per second.
    rate: f64,
    /// Seconds before it sets off.
    wait: f64,
    /// The user turns it: the entry it lands on becomes the value.
    commit: bool,
    wheel_target: f64,
    wheel_idle: f64,
    drag: Option<Drag>,
    /// The way in: the opacity of the drum and of what the band holds.
    shown: Transition,
    /// The widest of its entries, and how many of them were looked at.
    wide: f64,
}

/// A row of a reel on this frame. It is laid out about the middle of the band and then moved, narrowed and flattened.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Row {
    /// What it says: the value of an entry, or nothing past the ends.
    pub value: Option<i32>,
    pub y: f64,
    pub scale: [f64; 2],
    /// On the drum. In the band it is all there or not at all.
    pub opacity: f64,
    /// It is on the side of the drum that is seen.
    pub seen: bool,
}

/// A reel on this frame.
#[derive(Clone, Debug)]
pub struct Look {
    pub field: Field,
    /// The reel, with the space beside it.
    pub at: Rect,
    pub opacity: f64,
    /// The rows, each in the place it keeps while it turns.
    pub rows: [Row; ROWS],
}

impl Reel {
    /// Lays its rows on the drum: up and down a circle, narrowed by the perspective, faded as they turn away.
    fn rows(&self) -> [Row; ROWS] {
        let mut rows = [Row::default(); ROWS];
        let (r, d) = (RADIUS * ROW, DEPTH * RADIUS * ROW);
        let base = (self.pos + 0.5).floor() as i64;
        for i in base - SIDE..=base + SIDE {
            let theta = (i as f64 - self.pos) * ANGLE;
            let there = self.spec.cyclic || (0..self.spec.count).contains(&i);
            let row = &mut rows[i.rem_euclid(ROWS as i64) as usize];
            row.value = there.then(|| self.spec.value(i));
            if theta.abs() < FRAC_PI_2 - 1e-3 {
                let cos = theta.cos();
                let p = d / (d + r * (1.0 - cos));
                row.y = fixed(r * theta.sin(), 2);
                row.scale = [fixed(p, 4), fixed(p * cos, 4)];
                row.opacity = fixed(cos.powf(FADE), 3);
                row.seen = true;
            }
        }
        rows
    }

    /// Sends it to an entry on a spring, from where it is and as fast as it goes.
    fn settle(&mut self, target: i64, commit: bool, wait: f64, pace: Tune) {
        self.target = target;
        self.pace = pace;
        self.commit = commit;
        self.wait = wait;
        self.motion = Motion::Spring;
        self.spring.x = self.pos;
    }

    fn land(&self, at: f64) -> i64 {
        self.spec.inside((at + 0.5).floor() as i64)
    }

    /// One frame. Whether it still moves, and the value it has come to rest on if that is news.
    fn step(&mut self, dt: f64, still: bool) -> (bool, Option<i32>) {
        if matches!(self.motion, Motion::Rest | Motion::Drag) {
            return (false, None);
        }
        if self.wait > 0.0 {
            self.wait -= dt;
            return (true, None);
        }
        if still && self.motion != Motion::Wheel {
            self.pos = self.target as f64;
            return (false, self.rest());
        }
        match self.motion {
            Motion::Glide => {
                let left = (self.target as f64 - self.pos) * (-self.rate * dt).exp();
                self.pos = self.target as f64 - left;
                self.spring.v = self.rate * left;
                if left.abs() < 0.002 {
                    self.pos = self.target as f64;
                    return (false, self.rest());
                }
                (true, None)
            }
            Motion::Wheel => {
                self.wheel_idle += dt;
                let idle = self.wheel_idle > WHEEL_IDLE;
                if idle {
                    self.wheel_target = self.land(self.wheel_target) as f64;
                }
                let moving = !still && self.spring.step(self.wheel_target, WHEEL, dt);
                self.pos = if still {
                    self.land(self.wheel_target) as f64
                } else {
                    self.spring.x
                };
                if !moving && idle {
                    self.target = self.wheel_target as i64;
                    return (false, self.rest());
                }
                (true, None)
            }
            _ => {
                let moving = self.spring.step(self.target as f64, self.pace, dt);
                self.pos = self.spring.x;
                if moving {
                    (true, None)
                } else {
                    // (One more frame, as the original asks for.)
                    (true, self.rest())
                }
            }
        }
    }

    /// It has landed: its place is kept small, and the input gets the entry if the user turned it there.
    fn rest(&mut self) -> Option<i32> {
        self.motion = Motion::Rest;
        if self.spec.cyclic {
            let wrapped = self.target.rem_euclid(self.spec.count);
            self.pos += (wrapped - self.target) as f64;
            self.target = wrapped;
        }
        self.spring = Spring::at(self.pos);
        if !std::mem::take(&mut self.commit) {
            return None;
        }
        let value = self.spec.value(self.target);
        if self.value == Some(value) {
            return None;
        }
        self.value = Some(value);
        self.value
    }
}

// ── The picker ──

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Intro {
    Wait,
    /// The reels have set off. They begin to fade in on the next frame, once the page is laid out again.
    Play,
    Done,
}

pub struct DateReel {
    setup: Setup,
    say: Say,
    /// Its top left.
    at: [f64; 2],
    value: Option<String>,
    /// The parts as they were typed, while they say no more than the value they were typed for.
    fields: Option<(Fields, Option<String>)>,
    typed: Option<Typed>,
    changed: bool,
    reels: Vec<Reel>,
    intro: Intro,
    focus: Option<Field>,
    /// The part that the one before, full, has just handed the focus to: a separator typed now does not go on once more.
    went: Option<Field>,
    /// While text is taken in: the minute, and what the reels held, before any of it. See [`DateReel::blur`].
    drawn: Option<(Option<i32>, Fields)>,
    /// The focus came from a press (`data-pressed`): its ring waits for a key.
    pressed: bool,
    /// The reel a pointer holds.
    held: Option<Field>,
    key_at: f64,
    /// The time of the reels' own last frame, and whether they have set off since then.
    last: f64,
    woke: bool,
    now: f64,
    still: bool,
}

impl DateReel {
    /// Starts at now: see [`DateReel::with_value`]. `at`: its top left on the page.
    pub fn new(setup: Setup, at: [f64; 2], say: Say) -> Self {
        let intro = if setup.intro {
            Intro::Wait
        } else {
            Intro::Done
        };
        let mut made = Self {
            value: None,
            setup,
            say,
            at,
            fields: None,
            typed: None,
            changed: false,
            reels: Vec::new(),
            intro,
            focus: None,
            went: None,
            drawn: None,
            pressed: false,
            held: None,
            key_at: f64::NEG_INFINITY,
            last: 0.0,
            woke: false,
            now: 0.0,
            still: false,
        };
        made.value = made.iso(&made.at_now());
        made.build();
        made
    }

    /// Starts at this value (`defaultValue`), or empty: nothing turns.
    pub fn with_value(mut self, value: Option<&str>) -> Self {
        self.value = value.and_then(|v| self.iso(&self.parts(v)));
        self.reels.clear();
        self.build();
        self
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Another setup. A reel whose entries change stays where it is while it turns.
    pub fn set_up(&mut self, setup: Setup) {
        let same = (self.setup.mode, self.twelve(), self.setup.locale.order);
        self.setup = setup;
        if same != (self.setup.mode, self.twelve(), self.setup.locale.order) {
            let fits = self.value.as_deref().and_then(|v| self.iso(&self.parts(v)));
            self.value = fits;
            (self.fields, self.typed, self.focus) = (None, None, None);
            self.reels.clear();
        }
        self.build();
    }

    /// Goes on with the clock: see [`Setup::now`].
    pub fn set_now(&mut self, now: (Date, [i32; 2])) {
        self.setup.now = now;
    }

    pub fn place(&mut self, at: [f64; 2]) {
        self.at = at;
    }

    /// Where it stands.
    pub fn rect(&self) -> Rect {
        let [w, h] = self.size();
        Rect::new(self.at[0], self.at[1], w, h)
    }

    /// As wide as its reels.
    pub fn size(&self) -> [f64; 2] {
        [self.reels.iter().map(|r| r.wide + 2.0 * PAD).sum(), HEIGHT]
    }

    /// The value: an ISO string of the mode, or nothing while a part is missing.
    pub fn value(&self) -> Option<&str> {
        self.value.as_deref()
    }

    /// Whether the user has changed it since it was last asked (`onValueChange`): once a reel has come to rest, and
    /// on every change from the keyboard.
    pub fn changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// Sets it from elsewhere, and the reels turn to it (`controller.setValue`). False: it is no such value.
    pub fn set_value(&mut self, value: Option<&str>, engine: &Engine) -> bool {
        self.wake(engine);
        let Some(text) = value else {
            self.put(None);
            return true;
        };
        let to = self.iso(&self.parts(text));
        if to.is_none() {
            return false;
        }
        self.put(to);
        true
    }

    /// Whether the value may not be: before the earliest, after the latest, or on a day that cannot be chosen.
    pub fn invalid(&self) -> bool {
        let Some(v) = self.value.as_deref().and_then(Moment::parse) else {
            return false;
        };
        let end = |s: &Option<String>| s.as_deref().and_then(|s| self.bound(s));
        let under = end(&self.setup.min).is_some_and(|m| v.cmp(&m).is_lt());
        let over = end(&self.setup.max).is_some_and(|m| v.cmp(&m).is_gt());
        let away = |d| self.setup.unavailable.iter().any(|a| a.has(d));
        under || over || v.date.is_some_and(away)
    }

    /// The reel that has the focus.
    pub fn focus(&self) -> Option<Field> {
        self.focus
    }

    /// Whether the focus shows: it does for the keyboard, and not after a press.
    pub fn ringed(&self) -> bool {
        self.focus.is_some() && !self.pressed
    }

    /// Gives a reel the focus, or takes it away.
    pub fn set_focus(&mut self, to: Option<Field>) {
        let to = to.filter(|f| !self.setup.disabled && self.reels.iter().any(|r| r.field == *f));
        if to != self.focus {
            self.blur();
            (self.focus, self.pressed) = (to, false);
        }
    }

    /// Something of it is held by the pointer.
    pub fn held(&self) -> bool {
        self.held.is_some()
    }

    /// The first time half of it is on the screen each reel turns in from six rows back (one that ends may come from
    /// its other end), one after another, as it fades in. [`Component::step`] sees to it, by `Engine::window`.
    pub fn seen(&mut self, engine: &Engine) {
        if self.intro != Intro::Wait {
            return;
        }
        self.wake(engine);
        self.intro = Intro::Play;
        for (order, reel) in self.reels.iter_mut().enumerate() {
            let (order, count) = (order as f64, reel.spec.count as f64);
            let (to, way) = (reel.target as f64, INTRO + order);
            let mut from = to - way;
            if !reel.spec.cyclic && from < 0.0 {
                from = if to + way < count {
                    to + way
                } else if to == 0.0 {
                    (count - 1.0).min(1.0)
                } else {
                    0.0
                };
            }
            reel.pos = from;
            reel.motion = Motion::Glide;
            reel.rate = FRICTION;
            reel.wait = order * STAGGER + REVEAL_TURN;
            reel.commit = false;
        }
    }

    // ── The value ──

    fn twelve(&self) -> bool {
        self.setup.twelve.unwrap_or(self.setup.locale.twelve)
    }

    fn has(&self, f: Field) -> bool {
        let (date, time) = (self.setup.mode != Mode::Time, self.setup.mode != Mode::Date);
        match f {
            Year | Month | Day => date,
            Hour | Minute => time,
            Period => time && self.twelve(),
        }
    }

    /// The parts of a value of this mode, or none at all.
    fn parts(&self, value: &str) -> Fields {
        let mut f = Fields::default();
        let Some(it) = Moment::parse(value) else {
            return f;
        };
        if self.setup.mode != Mode::Time {
            let Some(d) = it.date else { return f };
            f = f
                .with(Year, Some(d.year))
                .with(Month, Some(d.month))
                .with(Day, Some(d.day));
        }
        if self.has(Hour) {
            let time = match it.time {
                None if self.setup.mode == Mode::Time => return f,
                time => time.unwrap_or_default(),
            };
            f = f.with(Minute, Some(time[1])).with(Hour, Some(time[0]));
            if self.twelve() {
                f = f
                    .with(Hour, Some((time[0] + 11) % 12 + 1))
                    .with(Period, Some(time[0] / 12));
            }
        }
        f
    }

    /// The value these parts make, if none is missing.
    fn iso(&self, f: &Fields) -> Option<String> {
        let mut out = String::new();
        if self.setup.mode != Mode::Time {
            out = Date::new(f.get(Year)?, f.get(Month)?, f.get(Day)?)?.iso();
        }
        if self.has(Hour) {
            let mut hour = f.get(Hour)?;
            if self.twelve() {
                hour = hour % 12 + 12 * f.get(Period)?;
            }
            if !out.is_empty() {
                out.push('T');
            }
            out += &format!("{hour:02}:{:02}", f.get(Minute)?);
        }
        Some(out)
    }

    /// The earliest or the latest, as far as this mode asks.
    fn bound(&self, s: &str) -> Option<Moment> {
        let it = Moment::parse(s)?;
        if self.setup.mode == Mode::Time {
            return it.time.is_some().then_some(Moment { date: None, ..it });
        }
        it.date.map(|_| it)
    }

    /// Now, on the minute step.
    fn at_now(&self) -> Fields {
        let (date, [hour, minute]) = self.setup.now;
        let step = f64::from(self.setup.minute_step.max(1));
        let minutes = ((f64::from(minute) / step + 0.5).floor() * step) as i32 + hour * 60;
        let day = Date::of_number(date.number() + i64::from(minutes.div_euclid(1440)));
        let minutes = minutes.rem_euclid(1440);
        let (date, time) = (
            day.iso(),
            format!("{:02}:{:02}", minutes / 60, minutes % 60),
        );
        self.parts(&match self.setup.mode {
            Mode::Time => time,
            _ => format!("{date}T{time}"),
        })
    }

    /// The parts as they are: as typed, or else the value's.
    fn now_fields(&self) -> Fields {
        match &self.fields {
            Some((f, of)) if *of == self.value => *f,
            _ => self
                .value
                .as_deref()
                .map_or(Fields::default(), |v| self.parts(v)),
        }
    }

    fn typing(&self) -> Option<&Typed> {
        let fresh = self
            .fields
            .as_ref()
            .is_some_and(|(_, of)| *of == self.value);
        self.typed.as_ref().filter(|_| fresh)
    }

    /// A value from outside the input's own keys.
    fn put(&mut self, to: Option<String>) {
        if to != self.value {
            self.value = to;
            self.changed = true;
        }
        (self.fields, self.typed) = (None, None);
        self.build();
    }

    /// Parts that were typed or stepped. While more may be typed into one the reels show it already, and the value waits.
    fn take(&mut self, fields: Fields, typed: Option<Typed>) {
        if typed.is_some() {
            (self.fields, self.typed) = (Some((fields, self.value.clone())), typed);
            return self.build();
        }
        let to = self.iso(&fields);
        if to != self.value {
            self.value.clone_from(&to);
            self.changed = true;
        }
        (self.fields, self.typed) = (Some((fields, to)), typed);
        self.build();
    }

    /// What was typed is finished.
    fn finish(&mut self) {
        if self.typed.is_none() {
            return;
        }
        if self.typing().is_none() {
            self.typed = None;
            return;
        }
        self.take(self.now_fields().whole_day(), None);
    }

    /// From where to where a part runs.
    fn range(&self, f: Field, of: &Fields) -> [i32; 2] {
        match f {
            Year => [1, 9999],
            Month => [1, 12],
            Day => [
                1,
                of.get(Month)
                    .map_or(31, |m| days_in(of.get(Year).unwrap_or(2000), m)),
            ],
            Hour if self.twelve() => [1, 12],
            Hour => [0, 23],
            Minute => [0, 59],
            Period => [0, 1],
        }
    }

    /// The value with one part changed. Those that are missing are now's.
    fn compose(&self, fields: &Fields, change: Field, to: i32) -> Option<String> {
        let (today, [hour, _]) = self.setup.now;
        let f = fields.with(change, Some(to));
        let year = f.get(Year).unwrap_or(today.year);
        let month = f.get(Month).unwrap_or(today.month);
        let day = f.get(Day).unwrap_or(today.day).min(days_in(year, month));
        let twelve = self.twelve();
        let hours = f
            .get(Hour)
            .unwrap_or(if twelve { (hour + 11) % 12 + 1 } else { hour });
        // (A minute that is missing is the full hour.)
        self.iso(
            &Fields::default()
                .with(Year, Some(year))
                .with(Month, Some(month))
                .with(Day, Some(day))
                .with(Hour, Some(hours))
                .with(Minute, Some(f.get(Minute).unwrap_or(0)))
                .with(Period, Some(f.get(Period).unwrap_or(hour / 12))),
        )
    }

    // ── The reels ──

    fn specs(&self, f: Field, of: &Fields) -> Spec {
        let step = if f == Minute {
            self.setup.minute_step.max(1)
        } else {
            1
        };
        let [mut min, mut max] = self.range(f, of);
        if f == Year {
            let this = self.setup.now.0.year;
            let of = |s: &Option<String>| {
                let year = s.as_deref().and_then(|s| s.get(..4)?.parse::<i32>().ok());
                year.filter(|y| *y != 0)
            };
            min = of(&self.setup.min).unwrap_or(this - 100);
            max = of(&self.setup.max).unwrap_or(this + 20);
        }
        Spec {
            min,
            count: i64::from((max - min) / step + 1).max(1),
            step,
            cyclic: !matches!(f, Year | Period),
        }
    }

    /// The reels as the value has them now: their entries kept up to date (a month changes the days), and each sent
    /// to its entry if it is not on its way there.
    fn build(&mut self) {
        let fields = self.now_fields();
        let order = self.setup.locale.order;
        let shown = f64::from(u8::from(self.intro == Intro::Done));
        let order: Vec<Field> = order.into_iter().filter(|f| self.has(*f)).collect();
        for (i, f) in order.into_iter().enumerate() {
            let spec = self.specs(f, &fields);
            let value = fields.get(f);
            let at = spec.inside(value.map_or(0, |v| spec.index(v)));
            match self.reels.get_mut(i) {
                Some(reel) if reel.spec == spec => {}
                Some(reel) => {
                    reel.spec = spec;
                    if reel.motion == Motion::Rest {
                        (reel.target, reel.pos) = (at, at as f64);
                        reel.spring.x = reel.pos;
                    }
                    reel.wide = widest(&self.say, f, &spec);
                }
                None => self.reels.push(Reel {
                    field: f,
                    spec,
                    pos: at as f64,
                    target: at,
                    value,
                    motion: Motion::Rest,
                    spring: Spring::at(at as f64),
                    pace: SETTLE,
                    rate: FRICTION,
                    wait: 0.0,
                    commit: false,
                    wheel_target: at as f64,
                    wheel_idle: 0.0,
                    drag: None,
                    shown: Transition::at(shown),
                    wide: widest(&self.say, f, &spec),
                }),
            }
        }
        // A key turns them on the spring a release lands on, anything else on a softer one. The shorter way round.
        let pace = if self.now - self.key_at < KEYED {
            SETTLE
        } else {
            SET
        };
        let mut order = 0.0;
        for reel in &mut self.reels {
            let Some(value) = fields.get(reel.field) else {
                continue;
            };
            let (spec, count) = (reel.spec, reel.spec.count);
            let want = spec.inside(spec.index(value));
            let current = if spec.cyclic {
                reel.target.rem_euclid(count)
            } else {
                reel.target
            };
            reel.value = Some(value);
            if want == current || reel.motion == Motion::Drag {
                continue;
            }
            let mut to = want;
            if spec.cyclic {
                let d = (want - current).rem_euclid(count);
                to = reel.target + if 2 * d > count { d - count } else { d };
            }
            reel.settle(
                to,
                false,
                if self.still { 0.0 } else { order * STAGGER },
                pace,
            );
            order += 1.0;
        }
    }

    /// The reels' own clock starts where they set off.
    fn wake(&mut self, engine: &Engine) {
        self.now = self.now.max(engine.clock);
        self.still = engine.still;
        if !self.turning() {
            (self.last, self.woke) = (self.now, true);
        }
    }

    fn turning(&self) -> bool {
        let rests = |r: &Reel| matches!(r.motion, Motion::Rest | Motion::Drag);
        !self.reels.iter().all(rests)
    }

    fn column(&self, i: usize) -> Rect {
        let wide = |r: &Reel| r.wide + 2.0 * PAD;
        let before = if self.setup.rtl {
            &self.reels[i + 1..]
        } else {
            &self.reels[..i]
        };
        let x: f64 = before.iter().map(wide).sum();
        Rect::new(self.at[0] + x, self.at[1], wide(&self.reels[i]), HEIGHT)
    }

    /// Every reel as it is on this frame.
    pub fn looks(&self) -> Vec<Look> {
        let all = self.reels.iter().enumerate();
        all.map(|(i, r)| Look {
            field: r.field,
            at: self.column(i),
            opacity: r.shown.value(self.now),
            rows: r.rows(),
        })
        .collect()
    }

    fn reel(&mut self, f: Field) -> Option<&mut Reel> {
        self.reels.iter_mut().find(|r| r.field == f)
    }

    fn hit(&self, at: [f64; 2]) -> Option<Field> {
        let i = (0..self.reels.len()).find(|i| self.column(*i).has(at))?;
        Some(self.reels[i].field)
    }

    // ── The finger ──

    fn down(&mut self, [x, y]: [f64; 2]) -> bool {
        let Some(f) = self.hit([x, y]).filter(|_| !self.setup.disabled) else {
            self.set_focus(None);
            return false;
        };
        self.set_focus(Some(f));
        self.pressed = true;
        if self.setup.read_only {
            return true;
        }
        let now = self.now;
        self.held = Some(f);
        if let Some(reel) = self.reel(f) {
            // One that is caught while it turns stops where it is.
            reel.motion = Motion::Drag;
            reel.wait = 0.0;
            reel.drag = Some(Drag {
                y0: y,
                pos0: reel.pos,
                samples: vec![[now, y]],
                moved: 0.0,
            });
        }
        true
    }

    fn drag(&mut self, y: f64) -> bool {
        let now = self.now;
        let Some(reel) = self.held.and_then(|f| self.reel(f)) else {
            return false;
        };
        let Some(drag) = &mut reel.drag else {
            return false;
        };
        drag.moved = drag.moved.max((y - drag.y0).abs());
        drag.samples.push([now, y]);
        if drag.samples.len() > 8 {
            drag.samples.remove(0);
        }
        // One row per row of arc at the band: the drum's face moves with the finger.
        let raw = drag.pos0 - (y - drag.y0) / DRAG;
        let (last, [limit, resistance]) = ((reel.spec.count - 1) as f64, STRETCH);
        reel.pos = if reel.spec.cyclic || (0.0..=last).contains(&raw) {
            raw
        } else if raw < 0.0 {
            -rubber_band(-raw, limit, resistance)
        } else {
            last + rubber_band(raw - last, limit, resistance)
        };
        true
    }

    fn up(&mut self, y: f64) -> bool {
        let (now, middle) = (self.now, self.at[1] + HEIGHT / 2.0);
        let Some(reel) = self.held.take().and_then(|f| self.reel(f)) else {
            return false;
        };
        let Some(drag) = reel.drag.take() else {
            return false;
        };
        // A tap off the band turns the entry that was tapped in.
        if drag.moved < 4.0 {
            let rows = ((y - middle) / (RADIUS * ROW)).clamp(-1.0, 1.0).asin() / ANGLE;
            reel.settle(reel.land(reel.pos + rows), true, 0.0, SETTLE);
            return true;
        }
        // The finger's speed over its last moves (60 ms), in entries a second: none if it had stopped.
        let recent = |s: &&[f64; 2]| (now - s[0]) * 1000.0 < 60.0 - 1e-6;
        let ends = [
            drag.samples.iter().find(recent),
            drag.samples.iter().rev().find(recent),
        ];
        let v = match ends {
            [Some(a), Some(b)] if b[0] - a[0] > 0.004 => -((b[1] - a[1]) / DRAG) / (b[0] - a[0]),
            _ => 0.0,
        };
        reel.spring.v = v;
        let last = (reel.spec.count - 1) as f64;
        let past = !reel.spec.cyclic && !(0.0..=last).contains(&reel.pos);
        if past || v.abs() <= 0.5 {
            reel.settle(reel.land(reel.pos), true, 0.0, SETTLE);
            return true;
        }
        // A flick glides on and slows by friction. It lands on the entry it reaches, and the glide is
        // reshaped a little so that it ends there exactly.
        let target = reel.land(reel.pos + v / FRICTION);
        let rate = v / (target as f64 - reel.pos);
        if rate > 1.0 && rate < 8.0 {
            (reel.target, reel.rate) = (target, rate);
            (reel.motion, reel.commit, reel.wait) = (Motion::Glide, true, 0.0);
        } else {
            reel.settle(target, true, 0.0, SETTLE);
        }
        true
    }

    fn wheel(&mut self, f: Field, dy: f64) {
        let Some(reel) = self.reel(f) else { return };
        if reel.motion != Motion::Wheel {
            reel.wheel_target = if reel.motion == Motion::Rest {
                reel.target as f64
            } else {
                reel.pos
            };
            reel.spring.x = reel.pos;
        }
        (reel.motion, reel.commit) = (Motion::Wheel, true);
        (reel.wait, reel.wheel_idle) = (0.0, 0.0);
        reel.wheel_target += dy / WHEEL_ROW;
        if !reel.spec.cyclic {
            reel.wheel_target = reel.wheel_target.min((reel.spec.count - 1) as f64).max(0.0);
        }
    }

    // ── The keyboard ──

    fn free(&self) -> bool {
        !self.setup.disabled && !self.setup.read_only
    }

    /// The reel before or after the one with the focus takes it.
    fn beside(&mut self, by: isize) -> bool {
        let at = self.reels.iter().position(|r| Some(r.field) == self.focus);
        let to = at
            .and_then(|i| i.checked_add_signed(by))
            .and_then(|i| self.reels.get(i));
        let Some(to) = to.map(|r| r.field) else {
            return false;
        };
        self.set_focus(Some(to));
        true
    }

    /// The focus leaves a reel: what was typed is finished, and a minute between two entries goes to the nearer one.
    ///
    /// A digit that fills the minute hands the focus on at once, before the original has been drawn again: there it is
    /// the minute from before that digit that is looked at. So 4 and 5, with a step of five, come to 5, not to 45.
    fn blur(&mut self) {
        let Some(f) = self.focus else { return };
        (self.pressed, self.went) = (false, None);
        self.finish();
        let fields = self.now_fields();
        let (value, held) = (self.drawn).unwrap_or_else(|| (fields.get(Minute), self.on_reels()));
        if let (Minute, Some(v)) = (f, value)
            && v % self.setup.minute_step.max(1) != 0
        {
            let spec = self.specs(Minute, &fields);
            self.turn(Minute, spec.value(spec.index(v)), held);
        }
    }

    /// The parts as the reels have them: one that has been emptied is still on its reel.
    fn on_reels(&self) -> Fields {
        let all = self.reels.iter();
        all.fold(Fields::default(), |all, r| all.with(r.field, r.value))
    }

    /// Sets one part, the others as they are `held`.
    fn turn(&mut self, f: Field, to: i32, held: Fields) {
        let to = self.compose(&held, f, to);
        if to.is_some() {
            self.put(to);
        }
    }

    fn key(&mut self, key: Key, shift: bool) -> bool {
        let Some(f) = self.focus else { return false };
        self.key_at = self.now;
        self.pressed = false;
        let fields = self.now_fields();
        let own = fields.get(f).filter(|_| self.free());
        if let Some(to) = own.and_then(|v| self.own_key(key, f, v, &fields)) {
            self.turn(f, to, self.on_reels());
            return true;
        }
        match key {
            Key::Left | Key::Right => {
                let on = (key == Key::Right) != self.setup.rtl;
                self.beside(if on { 1 } else { -1 });
            }
            Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End => {
                if self.free() {
                    self.take(self.stepped(key, f, fields), None);
                }
            }
            Key::Backspace | Key::Delete => {
                if self.free() {
                    self.clear(f, fields, key == Key::Backspace);
                }
            }
            Key::Enter => {
                self.finish();
                return false;
            }
            Key::Tab => {
                let moved = self.beside(if shift { -1 } else { 1 });
                if !moved {
                    self.set_focus(None);
                }
                return moved;
            }
            _ => return false,
        }
        true
    }

    /// Keys a reel takes over from the input. With a minute step the arrows go from entry to entry (the input's go by
    /// one minute). The year ends where its reel ends (the input's runs from 1 to 9999 and goes round).
    fn own_key(&self, key: Key, f: Field, value: i32, fields: &Fields) -> Option<i32> {
        let spec = self.specs(f, fields);
        let at = spec.index(value);
        let far = if f == Year { 5 } else { 3 };
        let to = match key {
            Key::Home if f == Year => 0,
            Key::End if f == Year => spec.count - 1,
            Key::Up => at + 1,
            Key::Down => at - 1,
            Key::PageUp => at + far,
            Key::PageDown => at - far,
            _ => return None,
        };
        (f == Year || spec.step > 1).then(|| spec.value(to))
    }

    /// A part one step on, or at its first or last value. An empty one starts from now.
    fn stepped(&self, key: Key, f: Field, fields: Fields) -> Fields {
        let [min, max] = self.range(f, &fields);
        let up = matches!(key, Key::Up | Key::PageUp);
        let by = match key {
            Key::PageUp | Key::PageDown => page(f),
            _ => 1,
        };
        let today = self.setup.now.0;
        let to = match (key, fields.get(f)) {
            (Key::Home, _) => min,
            (Key::End, _) => max,
            (_, Some(v)) => min + (v - min + if up { by } else { -by }).rem_euclid(max - min + 1),
            _ => match f {
                Year => today.year,
                Month => today.month,
                Day => today.day.min(max),
                _ if up => min,
                _ => max,
            },
        };
        fields.with(f, Some(to)).whole_day()
    }

    /// Backspace takes the last digit that was typed, or empties the part, or goes back to the one before.
    fn clear(&mut self, f: Field, fields: Fields, back: bool) {
        let typed = self.typing().filter(|t| t.field == f).cloned();
        if let Some(t) = typed.as_ref().filter(|t| back && t.text.len() > 1) {
            let text = t.text[..t.text.len() - 1].to_string();
            let (fields, _) = self.digit(fields.with(f, None), None, f, &text);
            self.take(fields, Some(Typed { field: f, text }));
        } else if fields.get(f).is_some() || typed.is_some() {
            self.take(fields.with(f, None), None);
        } else if back {
            self.beside(-1);
        }
    }

    /// A digit more in a part: what it is now, and what may still be added to. Nothing may once it is as long as it
    /// gets, or another digit would take it past its end.
    fn digit(
        &self,
        fields: Fields,
        typed: Option<&Typed>,
        f: Field,
        more: &str,
    ) -> (Fields, Option<Typed>) {
        let [min, max] = self.range(f, &fields);
        let before = typed.filter(|t| t.field == f).map_or("", |t| &t.text);
        let number = |s: &str| s.parse::<i32>().unwrap_or(i32::MAX / 10);
        let mut text = format!("{before}{more}");
        if text.len() > long(f) || number(&text) > max {
            text = more.to_string();
        }
        let n = number(&text);
        let done = text.len() >= long(f) || n * 10 > max;
        let to = fields.with(f, (min..=max).contains(&n).then_some(n));
        let to = if f == Year && !done {
            to
        } else {
            to.whole_day()
        };
        (to, (!done).then_some(Typed { field: f, text }))
    }

    /// What is typed: digits fill the part and go on to the next, a separator goes on too, a letter says AM or PM.
    fn letters(&mut self, text: &str) {
        self.drawn = Some((self.now_fields().get(Minute), self.on_reels()));
        self.type_in(text);
        self.drawn = None;
    }

    fn type_in(&mut self, text: &str) {
        for c in text.chars() {
            let Some(f) = self.focus else { return };
            let fields = self.now_fields();
            let typed = self.typing().cloned();
            let went = self.went.take() == Some(f);
            let digit = c.to_digit(10).filter(|_| f != Period);
            if let Some(d) = digit {
                let (to, left) = self.digit(fields, typed.as_ref(), f, &d.to_string());
                let done = left.is_none();
                self.take(to, left);
                if done {
                    if !self.on() {
                        return;
                    }
                    self.went = self.focus;
                }
            } else if c.is_whitespace() || "/.,:-–".contains(c) {
                let untouched = typed.is_none_or(|t| t.field != f) && fields.get(f).is_none();
                if went || untouched {
                    continue;
                }
                self.finish();
                if !self.on() {
                    return;
                }
            } else if c.is_alphabetic() && self.twelve() {
                let c: String = c.to_lowercase().collect();
                let names = self.setup.locale.periods.iter().zip(["am", "pm"]);
                let which = names
                    .map(|(own, short)| own.to_lowercase().starts_with(&c) || short.starts_with(&c))
                    .position(|is| is);
                if let Some(i) = which {
                    self.take(fields.with(Period, Some(i as i32)), None);
                    if f == Period && !self.on() {
                        return;
                    }
                }
            }
        }
    }

    /// On to the next part, if there is one.
    fn on(&mut self) -> bool {
        if self.beside(1) {
            return true;
        }
        self.finish();
        false
    }

    /// Text from the clipboard: an ISO value, or a date in figures (or with a month's name) in the language's order.
    pub fn paste(&mut self, text: &str, engine: &Engine) -> bool {
        self.wake(engine);
        if !self.free() {
            return false;
        }
        let text = text.trim();
        let mut to = self.iso(&self.parts(text));
        if to.is_none() && self.setup.mode != Mode::Time {
            to = self
                .written(text)
                .and_then(|d| self.iso(&self.parts(&d.iso())));
        }
        let found = to.is_some();
        if found {
            self.put(to);
        }
        found
    }

    /// A date as people write it.
    fn written(&self, text: &str) -> Option<Date> {
        let lower = text.to_lowercase();
        let named = self
            .setup
            .locale
            .months
            .iter()
            .enumerate()
            .find_map(|(i, m)| {
                let m = m.to_lowercase();
                let m = m.trim_end_matches('.');
                let word = lower.split(|c: char| !c.is_alphabetic());
                let said = !m.is_empty()
                    && word
                        .into_iter()
                        .any(|w| w.chars().count() > 2 && w.starts_with(m));
                said.then_some(i as i32 + 1)
            });
        let words = lower.split(|c: char| !c.is_ascii_digit());
        let mut parts: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
        let order = self.setup.locale.order.into_iter();
        let mut order: Vec<Field> = order.filter(|f| matches!(f, Year | Month | Day)).collect();
        if let [one] = parts[..]
            && named.is_none()
        {
            // Eight figures, or six: cut up.
            if !matches!(one.len(), 6 | 8) {
                return None;
            }
            let mut rest = one;
            parts.clear();
            for f in &order {
                let (a, b) = rest.split_at(if *f == Year { one.len() - 4 } else { 2 });
                parts.push(a);
                rest = b;
            }
        } else if named.is_none() && lower.chars().any(char::is_alphabetic) {
            return None;
        }
        if named.is_some() {
            order.retain(|f| *f != Month);
        }
        if parts.len() + 1 == order.len() {
            order.retain(|f| *f != Year);
        }
        if parts.len() != order.len() {
            return None;
        }
        let this = self.setup.now.0.year;
        let (mut year, mut month, mut day) = (this, named.unwrap_or(0), 0);
        for (f, part) in order.iter().zip(&parts) {
            let n: i32 = part.parse().ok()?;
            match f {
                Year if part.len() <= 2 => {
                    // Up to twenty years ahead, or else in the hundred years before that.
                    let century = (this + 20).div_euclid(100) * 100;
                    year = century + n - if century + n > this + 20 { 100 } else { 0 };
                }
                Year => year = n,
                Month => month = n,
                _ => day = n,
            }
        }
        Date::new(year, month, day)
    }
}

/// As wide as its widest entry. (The years are looked at up to the four hundredth.)
fn widest(say: &Say, f: Field, spec: &Spec) -> f64 {
    let all = (0..spec.count.min(400)).map(|i| say(f, spec.value(i), true).size[0]);
    all.fold(0.0, f64::max)
}

impl Component for DateReel {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        self.wake(engine);
        match event {
            Event::Down(at) => self.down(*at),
            Event::Move(at) => self.drag(at[1]),
            Event::Up(at) => self.up(at[1]),
            Event::Wheel(at, by) => {
                let on = self.hit(*at).filter(|_| self.free());
                if let Some(f) = on {
                    self.wheel(f, by[1]);
                }
                on.is_some()
            }
            Event::Key { key, down, shift } => *down && self.key(*key, *shift),
            Event::Text(text) => {
                if self.focus.is_none() {
                    return false;
                }
                (self.key_at, self.pressed) = (self.now, false);
                let many = text.chars().nth(1).is_some();
                if self.free() && !(many && self.paste(text, engine)) {
                    self.letters(text);
                }
                true
            }
            Event::Gone => false,
        }
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        (self.now, self.still) = (tick.now, tick.still);
        if self.intro == Intro::Play {
            self.intro = Intro::Done;
            let (time, ease) = REVEAL;
            for (order, reel) in self.reels.iter_mut().enumerate() {
                let wait = order as f64 * STAGGER;
                reel.shown.go_after(1.0, tick.now, wait, time, ease);
            }
        }
        if self.intro == Intro::Wait && self.in_sight(engine.window) {
            self.seen(engine);
            self.last = tick.now;
        }
        // (To a tenth of a microsecond: the original counts in ms, and a difference of times in seconds is a hair off.)
        let mut dt = fixed(tick.now - self.last, 7).clamp(0.0, 0.05);
        if std::mem::take(&mut self.woke) {
            // (Nobody may have said when it was woken.)
            dt = dt.min(tick.dt);
        }
        self.last = tick.now;
        let (mut moving, mut landed) = (false, Vec::new());
        for reel in &mut self.reels {
            let (on, value) = reel.step(dt, tick.still);
            moving |= on;
            landed.extend(value.map(|v| (reel.field, v)));
        }
        for (f, v) in landed {
            let to = self.compose(&self.now_fields(), f, v);
            self.put(to);
        }
        moving || self.turning()
    }

    fn waits(&self) -> bool {
        self.intro != Intro::Done || self.reels.iter().any(|r| r.shown.moving(self.now))
    }

    fn paint(&self, _: &Engine, scene: &mut Scene) {
        let looks = self.looks();
        let middle = self.at[1] + HEIGHT / 2.0;
        let (dim, dark) = (self.setup.disabled, self.setup.dark);
        let faint = hex(if dark { 0xa1a1a1 } else { 0x737373 }, 1.0);
        let sharp = match (self.invalid(), dark) {
            (true, false) => hex(0xff3b30, 1.0),
            (true, true) => hex(0xff453a, 1.0),
            (false, false) => hex(0x171717, 1.0),
            (false, true) => hex(0xffffff, 1.0),
        };
        let rows = |look: &Look, band: bool, ink: Rgba, scene: &mut Scene| {
            let x = look.at.middle()[0];
            for row in look.rows.iter().filter(|r| r.seen) {
                let Some(value) = row.value else { continue };
                let words = (self.say)(look.field, value, band);
                let how = Group {
                    matrix: Matrix::about([x, middle], row.scale, [0.0, row.y]),
                    opacity: if band { 1.0 } else { row.opacity },
                    // (`will-change-transform`.)
                    corner: Some([look.at.x + PAD, middle - ROW / 2.0]),
                    ..Group::default()
                };
                scene.group(how, |scene| {
                    let [w, h] = words.size;
                    words.paint([x - w / 2.0, middle - h / 2.0], ink, scene);
                });
            }
        };
        let drum = |look: &Look, scene: &mut Scene| {
            let how = Group {
                opacity: look.opacity,
                ..Group::default()
            };
            scene.group(how, |scene| rows(look, false, faint, scene));
        };
        let lens = |look: &Look, scene: &mut Scene| {
            let window = Rect::new(
                look.at.x + PAD,
                self.at[1] + BAND,
                look.at.w - 2.0 * PAD,
                ROW,
            );
            let how = Group {
                opacity: look.opacity,
                clip: Some((window, [0.0; 4])),
                ..Group::default()
            };
            scene.group(how, |scene| rows(look, true, sharp, scene));
            if self.focus == Some(look.field) && !self.pressed {
                scene.within(Owner::Skip, |s| s.ring(look.at, ROUND, 2.0, RING));
            }
        };
        let [w, _] = self.size();
        let at = Rect::new(self.at[0], self.at[1] + BAND, w, ROW);
        let band = if dark {
            hex(0xffffff, 0.1)
        } else {
            hex(0, 0.05)
        };
        if dim {
            // (Half seen through, a reel is a layer of its own, and the band lies over all of it.)
            for look in &looks {
                let half = Group {
                    opacity: 0.5,
                    ..Group::default()
                };
                scene.group(half, |scene| {
                    drum(look, scene);
                    lens(look, scene);
                });
            }
            return scene.fill(at, ROUND, band);
        }
        looks.iter().for_each(|look| drum(look, scene));
        scene.fill(at, ROUND, band);
        looks.iter().for_each(|look| lens(look, scene));
    }
}

impl DateReel {
    /// Half of it is in the window.
    fn in_sight(&self, [w, h]: [f64; 2]) -> bool {
        let [wide, tall] = self.size();
        let part = |at: f64, long: f64, all: f64| {
            ((at + long).min(all) - at.max(0.0)).max(0.0) / long.max(1e-9)
        };
        w * h <= 0.0 || part(self.at[0], wide, w) * part(self.at[1], tall, h) >= 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(with: impl FnOnce(&mut Setup)) -> (DateReel, Engine) {
        let mut setup = Setup {
            intro: false,
            now: (Date::new(2026, 3, 14).unwrap(), [9, 30]),
            ..Setup::default()
        };
        with(&mut setup);
        let say: Say = Rc::new(|_, v, _| Words::whole(0, [30.0, 28.0], &v.to_string()));
        let it = DateReel::new(setup, [100.0, 100.0], say);
        (it, Engine::default())
    }

    /// Runs it until nothing moves, ten seconds at most.
    fn rest(it: &mut DateReel, engine: &mut Engine) {
        for _ in 0..900 {
            let now = engine.clock + 1.0 / 90.0;
            if !engine.frame_with(now, &mut [it]) {
                return;
            }
        }
        panic!("it never comes to rest");
    }

    fn write(it: &mut DateReel, engine: &mut Engine, text: &str) {
        for c in text.chars() {
            it.event(&Event::Text(c.to_string()), engine);
        }
    }

    fn press(it: &mut DateReel, engine: &mut Engine, key: Key) -> bool {
        let (down, shift) = (true, false);
        it.event(&Event::Key { key, down, shift }, engine)
    }

    /// The middle of a reel, `rows` off the band.
    fn on(it: &DateReel, f: Field, rows: f64) -> [f64; 2] {
        let looks = it.looks();
        let look = looks.iter().find(|l| l.field == f).unwrap();
        let [x, y] = look.at.middle();
        [x, y + rows * ROW]
    }

    /// The row of each reel that stands in the band. (They are in the order of the page's elements, which are used in turn.)
    fn middle(it: &DateReel) -> Vec<Row> {
        let near = |l: &Look| {
            let seen = l.rows.iter().filter(|r| r.seen);
            *seen.min_by(|a, b| a.y.abs().total_cmp(&b.y.abs())).unwrap()
        };
        it.looks().iter().map(near).collect()
    }

    fn says(it: &DateReel) -> Vec<i32> {
        middle(it).iter().filter_map(|r| r.value).collect()
    }

    #[test]
    fn days_are_numbered_without_a_gap() {
        let first = Date::new(1, 1, 1).unwrap();
        let mut last = first;
        for n in first.number() + 1..=Date::new(9999, 12, 31).unwrap().number() {
            let d = Date::of_number(n);
            let follows = if d.day > 1 {
                (d.year, d.month, d.day) == (last.year, last.month, last.day + 1)
            } else {
                let turned = last.day == days_in(last.year, last.month);
                let month = last.month % 12 + 1;
                turned && d.month == month && d.year == last.year + i32::from(month == 1)
            };
            assert!(follows && d.number() == n, "{last:?} {d:?}");
            last = d;
        }
        assert_eq!(Date::new(1970, 1, 1).unwrap().number(), 0);
        assert_eq!(Date::new(2000, 2, 29).unwrap().number(), 11_016);
        // (A Saturday, and the Thursday the count begins with.)
        assert_eq!(Date::new(2026, 3, 14).unwrap().weekday(), 6);
        assert_eq!(Date::of_number(0).weekday(), 4);
    }

    #[test]
    fn months_have_their_days() {
        let all: Vec<i32> = (0..=13).map(|m| days_in(2026, m)).collect();
        assert_eq!(all, [0, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31, 0]);
        let february = [1900, 2000, 2024, 2100].map(|y| days_in(y, 2));
        assert_eq!(february, [28, 29, 29, 28]);
        assert_eq!(Date::new(2026, 2, 29), None);
        assert_eq!(Date::new(0, 1, 1), None);
    }

    #[test]
    fn only_values_that_are_one_are_read() {
        let time = |s: &str| Moment::parse(s).and_then(|m| m.time);
        assert_eq!(time("2026-03-14T09:30"), Some([9, 30, 0]));
        assert_eq!(time("09:30:15.250"), Some([9, 30, 15]));
        for no in [
            "",
            "T",
            "24:00",
            "9:30",
            "09:60",
            "09:30:",
            "2026-3-4",
            "2026-02-30",
            "2026-03-14T",
            "x",
        ] {
            let whole = Moment::parse(no).is_none_or(|m| m.date.is_some() && no.ends_with('T'));
            assert!(whole, "{no}");
        }
        let cmp = |a: &str, b: &str| Moment::parse(a).unwrap().cmp(&Moment::parse(b).unwrap());
        assert!(cmp("2026-03-14T09:30", "2026-03-14").is_eq());
        assert!(cmp("2026-03-14T09:30", "2026-03-14T09:31").is_lt());
        assert!(cmp("2027-01-01", "2026-12-31T23:59").is_gt());
    }

    #[test]
    fn languages_have_their_order_and_clock() {
        let of = |tag: &str| {
            let (it, _) = made(|s| s.locale = Locale::of(tag));
            it.looks().iter().map(|l| l.field).collect::<Vec<_>>()
        };
        assert_eq!(of("en-US"), [Month, Day, Year, Hour, Minute, Period]);
        assert_eq!(of("en-GB"), [Day, Month, Year, Hour, Minute]);
        assert_eq!(of("tr"), [Day, Month, Year, Hour, Minute]);
        assert_eq!(of("ja"), [Year, Month, Day, Hour, Minute]);
        assert_eq!(of("ko-KR"), [Year, Month, Day, Period, Hour, Minute]);
        assert_eq!(of("nothing at all"), [Day, Month, Year, Hour, Minute]);
    }

    /// Digits fill a part and go on by themselves once no other digit fits; a separator typed out of habit then does
    /// not go on once more.
    #[test]
    fn a_date_is_typed_in_one_go() {
        for typed in ["123120250845p", "12/31/2025 8:45 p", "12-31-2025 08:45 PM"] {
            let (mut it, mut engine) = made(|_| {});
            it.set_focus(Some(Month));
            write(&mut it, &mut engine, typed);
            assert_eq!(it.value(), Some("2025-12-31T20:45"), "{typed}");
            assert!(it.changed() && !it.changed());
            rest(&mut it, &mut engine);
            assert_eq!(says(&it), [12, 31, 2025, 8, 45, 1]);
        }
    }

    #[test]
    fn a_short_month_holds_the_day() {
        let (mut it, mut engine) = made(|_| {});
        it.set_value(Some("2024-01-31T09:30"), &engine);
        it.set_focus(Some(Month));
        press(&mut it, &mut engine, Key::Up);
        assert_eq!(it.value(), Some("2024-02-29T09:30"));
        it.set_focus(Some(Year));
        press(&mut it, &mut engine, Key::Up);
        assert_eq!(it.value(), Some("2025-02-28T09:30"));
        // A day is there once more with the month that has it, but only what was chosen.
        it.set_focus(Some(Month));
        press(&mut it, &mut engine, Key::Down);
        assert_eq!(it.value(), Some("2025-01-28T09:30"));
    }

    #[test]
    fn backspace_empties_a_part_and_then_goes_back() {
        let (mut it, mut engine) = made(|s| s.mode = Mode::Date);
        it.set_focus(Some(Year));
        press(&mut it, &mut engine, Key::Backspace);
        assert_eq!((it.value(), it.focus()), (None, Some(Year)));
        press(&mut it, &mut engine, Key::Backspace);
        assert_eq!(it.focus(), Some(Day));
        // An empty part starts from today.
        it.set_focus(Some(Year));
        press(&mut it, &mut engine, Key::Up);
        assert_eq!(it.value(), Some("2026-03-14"));
    }

    /// With a step of five the arrows go from entry to entry, a typed minute stays until the focus leaves it.
    #[test]
    fn a_minute_between_two_entries_goes_to_the_nearer_one() {
        let (mut it, mut engine) = made(|s| s.minute_step = 5);
        it.set_focus(Some(Minute));
        // (A second digit may come: the reels turn, the value waits.)
        write(&mut it, &mut engine, "4");
        assert_eq!(it.value(), Some("2026-03-14T09:30"));
        assert!(!it.changed());
        rest(&mut it, &mut engine);
        assert_eq!(says(&it)[4], 5);
        // Full, the focus goes on, and it is the 4 that is taken to the nearer one.
        write(&mut it, &mut engine, "3");
        assert_eq!(it.focus(), Some(Period));
        assert_eq!(it.value(), Some("2026-03-14T09:05"));
        let (mut it, mut engine) = made(|s| (s.minute_step, s.twelve) = (5, Some(false)));
        it.set_focus(Some(Minute));
        write(&mut it, &mut engine, "43");
        assert_eq!(it.value(), Some("2026-03-14T09:43"));
        it.set_focus(None);
        assert_eq!(it.value(), Some("2026-03-14T09:45"));
        it.set_focus(Some(Minute));
        press(&mut it, &mut engine, Key::Up);
        assert_eq!(it.value(), Some("2026-03-14T09:50"));
    }

    #[test]
    fn a_value_may_be_out_of_bounds() {
        let (mut it, engine) = made(|s| {
            s.mode = Mode::Date;
            (s.min, s.max) = (Some("2026-03-10".into()), Some("2026-04-20".into()));
            s.unavailable = vec![
                Away::Weekdays(vec![0]),
                Away::On(Date::new(2026, 3, 20).unwrap()),
                Away::Between(
                    Date::new(2026, 4, 1).unwrap(),
                    Date::new(2026, 4, 3).unwrap(),
                ),
            ];
        });
        let mut may = |day: &str| {
            it.set_value(Some(day), &engine);
            !it.invalid()
        };
        assert!(may("2026-03-10") && may("2026-03-14") && may("2026-04-20") && may("2026-04-04"));
        for no in [
            "2026-03-09",
            "2026-04-21",
            "2026-03-15",
            "2026-03-20",
            "2026-04-01",
            "2026-04-03",
        ] {
            assert!(!may(no), "{no}");
        }
        assert!(!it.set_value(Some("2026-02-30"), &engine));
    }

    #[test]
    fn dates_are_pasted_as_people_write_them() {
        let (mut it, engine) = made(|s| {
            s.mode = Mode::Date;
            s.locale = Locale::of("en-GB");
            s.locale.months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"]
                .map(Into::into)
                .to_vec();
        });
        for (text, date) in [
            ("2025-12-31", "2025-12-31"),
            (" 3/4/2027 ", "2027-04-03"),
            ("03042027", "2027-04-03"),
            ("030427", "2027-04-03"),
            ("3.4.47", "1947-04-03"),
            ("5 June 2024", "2024-06-05"),
            ("June 5", "2026-06-05"),
        ] {
            assert!(it.paste(text, &engine), "{text}");
            assert_eq!(it.value(), Some(date), "{text}");
        }
        for no in [
            "",
            "31/2/2026",
            "1/2/3/4",
            "five",
            "123",
            "99999999999999999999",
        ] {
            assert!(!it.paste(no, &engine), "{no}");
        }
        assert_eq!(it.value(), Some("2026-06-05"));
    }

    /// A reel that ends stretches past its end under the finger, and comes back to it.
    #[test]
    fn a_reel_is_dragged_flicked_and_ends() {
        let (mut it, mut engine) = made(|_| {});
        let [x, y] = on(&it, Period, 0.0);
        it.event(&Event::Down([x, y]), &mut engine);
        assert!(it.held());
        for i in 1..=10 {
            engine.clock += 0.011;
            it.event(&Event::Move([x, y + 20.0 * f64::from(i)]), &mut engine);
        }
        // (Most of a row, for the more than five it was pulled.)
        let past = it.reels.last().unwrap().pos;
        assert!((-2.0..-0.5).contains(&past), "{past}");
        it.event(&Event::Up([x, y + 200.0]), &mut engine);
        rest(&mut it, &mut engine);
        assert_eq!(it.value(), Some("2026-03-14T09:30"));
        // A tap two rows under the band brings that entry.
        let at = on(&it, Day, 1.9);
        it.event(&Event::Down(at), &mut engine);
        it.event(&Event::Up(at), &mut engine);
        rest(&mut it, &mut engine);
        assert_eq!(it.value(), Some("2026-03-16T09:30"));
    }

    #[test]
    fn nothing_turns_what_is_disabled_or_only_read() {
        for read in [false, true] {
            let (mut it, mut engine) = made(|s| (s.disabled, s.read_only) = (!read, read));
            let at = on(&it, Day, 2.0);
            it.event(&Event::Down(at), &mut engine);
            it.event(&Event::Up(at), &mut engine);
            it.event(&Event::Wheel(at, [0.0, 300.0]), &mut engine);
            it.set_focus(Some(Day));
            assert_eq!(it.focus().is_some(), read);
            write(&mut it, &mut engine, "9");
            press(&mut it, &mut engine, Key::Up);
            press(&mut it, &mut engine, Key::Backspace);
            assert!(!it.paste("2020-01-01", &engine));
            rest(&mut it, &mut engine);
            assert_eq!(it.value(), Some("2026-03-14T09:30"));
            assert!(!it.changed());
            // What is only read can still be gone through.
            press(&mut it, &mut engine, Key::Right);
            assert_eq!(it.focus(), read.then_some(Year));
        }
    }

    #[test]
    fn with_reduced_motion_it_is_there_at_once() {
        let (mut it, mut engine) = made(|_| {});
        engine.still = true;
        it.set_value(Some("2031-11-02T18:05"), &engine);
        engine.frame_with(0.011, &mut [&mut it]);
        assert_eq!(says(&it), [11, 2, 2031, 6, 5, 1]);
        assert!(
            middle(&it)
                .iter()
                .all(|r| r.y == 0.0 && r.scale == [1.0; 2])
        );
    }

    #[test]
    fn nothing_odd_breaks_it() {
        for step in [0, -3, 7, 1000] {
            let (mut it, mut engine) = made(|s| {
                s.minute_step = step;
                (s.min, s.max) = (Some("2030-01-01".into()), Some("nonsense".into()));
            });
            (it.setup.min, it.setup.max) = (Some("9999-01-01".into()), Some("0001".into()));
            it.set_up(it.setup.clone());
            for at in [[f64::NAN; 2], [1e300, -1e300], [110.0, 220.0], [0.0; 2]] {
                it.event(&Event::Down(at), &mut engine);
                it.event(&Event::Move([at[1], at[0]]), &mut engine);
                it.event(&Event::Wheel(at, [f64::NAN, 1e9]), &mut engine);
                it.event(&Event::Up(at), &mut engine);
            }
            for f in [Year, Month, Day, Hour, Minute, Period] {
                it.set_focus(Some(f));
                write(&mut it, &mut engine, "0٣é🙂99999—p");
                for key in [
                    Key::Up,
                    Key::PageDown,
                    Key::Home,
                    Key::End,
                    Key::Backspace,
                    Key::Delete,
                ] {
                    press(&mut it, &mut engine, key);
                }
            }
            for i in 0..200 {
                engine.frame_with(f64::from(i) * 0.05, &mut [&mut it]);
            }
            it.looks();
            it.paint(&engine, &mut Scene::default());
        }
    }
}
