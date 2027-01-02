//! What moves the slides: the scroller that UI SDK's Carousel (`@ui-sdk/core`) is for GlassCarousel.
//!
//! The kit does not hold this code, only what it does: the numbers and the order of things here are read from the
//! package as the website ships it. So this file is a changed copy of its carousel code: rewritten in Rust from
//! `@ui-sdk/core` 0.1.0-beta.13 (Copyright 2026 Vercel, Inc., Apache-2.0: see `LICENSE-APACHE`),
//! and without what GlassCarousel does not use. A row is a scroll offset in whole scroll steps, plus how far its content is
//! pulled past an end. A drag goes through a small state machine (idle, pending, dragging, settling), a release is
//! thrown to a slide on a spring, and every change of page, whoever asks for it, ends in the same [`Rail::aim`].
//!
//! Times in here are in milliseconds and speeds in px per millisecond, as they are there.

use crate::components::sweep::model::bezier;
use std::f64::consts::PI;

/// A spring to a slide: its response in ms, its damping, and that of a fast throw.
const RESPONSE: f64 = 0.34;
const DAMPING: f64 = 1.0;
const DAMPING_THROWN: f64 = 0.88;
/// How a throw slows down (per ms), the slowest one that is a throw (px/ms), and the same for a row that stops anywhere.
const RATE: f64 = 0.99;
const FLING: f64 = 0.5;
const RATE_FREE: f64 = 0.998;
/// How hard a row pulled past its end is to pull.
const RUBBER: f64 = 0.55;
/// A mouse that moves less than this (px) does not drag.
const SLOP: f64 = 4.0;
/// Two slides that come to rest less than this apart (px) are one page.
const SAME_PLACE: f64 = 1.0;

/// Who changed the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Previous,
    Next,
    /// A dot pressed.
    Dot,
    /// An arrow key, Home or End.
    Keys,
    Swipe,
    Scroll,
    /// The program itself, and a tap on a neighbour.
    Call,
    Timeout,
    Resize,
}

impl Reason {
    /// Whoever turns the page by hand stops the carousel turning by itself.
    fn stops(self) -> bool {
        !matches!(self, Self::Call | Self::Timeout | Self::Resize)
    }
}

/// How the row is laid out along the way it goes, in CSS px.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lie {
    pub count: usize,
    /// The room before the first slide and after the last.
    pub room: f64,
    pub size: f64,
    pub gap: f64,
    /// The window, in whole px (`clientWidth`).
    pub view: f64,
}

impl Lie {
    fn step(&self) -> f64 {
        self.size + self.gap
    }
    /// `scrollWidth - clientWidth`, both whole. `past`: how far the last slide's face is shown past the slide's own end,
    /// which makes the row longer where that is more than the room behind it; `pull`: how far all of it is shifted.
    fn most(&self, past: f64, pull: f64) -> f64 {
        if self.count == 0 {
            return 0.0;
        }
        let all = 2.0 * self.room + self.count as f64 * self.step() - self.gap;
        // (What is shifted or scaled reaches as far as the next 64th of a px.)
        let reach = all.max(all - self.room + past) + pull;
        let all = all.max((reach * 64.0 - 1e-3).ceil() / 64.0);
        (all.round() - self.view).max(0.0)
    }
    /// How far a slide in the middle stands from the window's start.
    fn margin(&self) -> f64 {
        (self.view - self.size) / 2.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub loops: bool,
    pub drag: bool,
    pub drag_free: bool,
    pub skip_snaps: bool,
    /// ms a slide is shown while the carousel turns by itself.
    pub interval: f64,
}

/// A spring, by time since it was let go: how far from its end it is, and how fast.
#[derive(Clone, Copy, Debug)]
struct Curve {
    omega: f64,
    zeta: f64,
    from: f64,
    speed: f64,
}

impl Curve {
    fn new(damping: f64, from: f64, speed: f64) -> Self {
        Self {
            omega: 2.0 * PI / (RESPONSE * 1e3),
            zeta: damping,
            from,
            speed,
        }
    }
    fn at(&self, t: f64) -> (f64, f64) {
        let (w, x, v) = (self.omega, self.from, self.speed);
        if (self.zeta - 1.0).abs() < 1e-6 {
            let b = v + w * x;
            let e = (-w * t).exp();
            return (e * (x + b * t), e * (b - w * (x + b * t)));
        }
        let (slow, turn) = (self.zeta * w, w * (1.0 - self.zeta * self.zeta).sqrt());
        let b = (v + slow * x) / turn;
        let e = (-slow * t).exp();
        let (sin, cos) = (turn * t).sin_cos();
        (
            e * (x * cos + b * sin),
            e * ((b * turn - slow * x) * cos - (x * turn + slow * b) * sin),
        )
    }
    /// The first whole ms at which it has as good as arrived.
    fn rest(&self) -> f64 {
        (0..=10_000)
            .map(f64::from)
            .find(|t| {
                let (x, v) = self.at(*t);
                x.abs() <= 0.5 && v.abs() <= 0.02
            })
            .unwrap_or(10_000.0)
    }
}

/// How fast a pointer went as it let go: a parabola through its last 70 ms.
#[derive(Clone, Debug, Default)]
struct Track(Vec<(f64, f64)>);

impl Track {
    const HORIZON: f64 = 70.0;
    const STALE: f64 = 40.0;
    const FASTEST: f64 = 8.0;
    const KEPT: usize = 20;

    fn add(&mut self, time: f64, at: f64) {
        if self.0.last().is_some_and(|(last, _)| time <= *last) {
            return;
        }
        if self.0.len() == Self::KEPT {
            self.0.remove(0);
        }
        self.0.push((time, at));
    }

    fn speed(&self, now: f64) -> f64 {
        let Some(&(last, _)) = self.0.last().filter(|_| self.0.len() > 1) else {
            return 0.0;
        };
        if now - last > Self::STALE {
            return 0.0;
        }
        let near: Vec<_> = self
            .0
            .iter()
            .filter(|(t, _)| last - t <= Self::HORIZON)
            .map(|(t, y)| (t - last, *y))
            .collect();
        Self::slope(&near).clamp(-Self::FASTEST, Self::FASTEST)
    }

    fn slope(all: &[(f64, f64)]) -> f64 {
        if all.len() < 2 {
            return 0.0;
        }
        let n = all.len() as f64;
        if all.len() >= 4 {
            let sum = |f: &dyn Fn(f64, f64) -> f64| all.iter().map(|(t, y)| f(*t, *y)).sum::<f64>();
            let (s, c) = (sum(&|t, _| t), sum(&|t, _| t * t));
            let (l, u) = (sum(&|t, _| t * t * t), sum(&|t, _| (t * t) * (t * t)));
            let (d, f, p) = (sum(&|_, y| y), sum(&|t, y| y * t), sum(&|t, y| y * (t * t)));
            let m = n * (c * u - l * l) - s * (s * u - l * c) + c * (s * l - c * c);
            if m.abs() >= 1e-9 {
                return (n * (f * u - l * p) - d * (s * u - l * c) + c * (s * p - f * c)) / m;
            }
        }
        let (i, a) = all
            .iter()
            .fold((0.0, 0.0), |(i, a), (t, y)| (i + t / n, a + y / n));
        let (s, c) = all.iter().fold((0.0, 0.0), |(s, c), (t, y)| {
            (s + (t - i) * (y - a), c + (t - i) * (t - i))
        });
        if c > 0.0 { s / c } else { 0.0 }
    }
}

/// Turning by itself: a clock that is stopped while anything holds it, and then goes on with what was left.
#[derive(Clone, Debug, Default)]
struct Turning {
    on: bool,
    left: f64,
    since: f64,
    /// When it is due; none while it is held.
    due: Option<f64>,
    holds: Vec<Hold>,
}

/// What holds the turning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Drag,
    Touch,
    Hover,
    Hidden,
    Offscreen,
}

impl Turning {
    fn arm(&mut self, now: f64) {
        self.due = None;
        if self.on && self.holds.is_empty() {
            self.since = now;
            self.due = Some(now + self.left);
        }
    }
    fn run(&mut self, on: bool, interval: f64, now: f64) {
        if on != self.on {
            self.on = on;
            self.left = interval;
            self.arm(now);
        }
    }
    fn restart(&mut self, interval: f64, now: f64) {
        self.left = interval;
        self.arm(now);
    }
    fn hold(&mut self, why: Hold, held: bool, now: f64) {
        if held == self.holds.contains(&why) {
            return;
        }
        if held {
            if self.holds.is_empty() && self.due.is_some() {
                self.left = (self.left - (now - self.since)).max(0.0);
            }
            self.holds.push(why);
            self.due = None;
        } else {
            self.holds.retain(|h| *h != why);
            self.arm(now);
        }
    }
    fn held(&self) -> bool {
        self.on && !self.holds.is_empty()
    }
}

/// Where a drag is. `extent` is where the row is meant to be, past an end too.
#[derive(Clone, Copy, Debug)]
enum Phase {
    Idle,
    Pending {
        from: [f64; 2],
    },
    Dragging {
        /// The pointer, and where the row would be without the rubber band, as the drag began.
        anchor: f64,
        anchored: f64,
        last: f64,
    },
    Settling {
        target: usize,
        from: f64,
        to: f64,
        speed: f64,
        damping: f64,
        start: f64,
    },
}

/// What waits for the next frame, in the order it was asked for (`requestAnimationFrame`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// A move of a drag.
    Move,
    /// The next place of the spring of this number.
    Settle(u32),
    /// The kit's own look at the row.
    Look,
}

/// Where a page comes to rest, and the slide it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Page {
    at: f64,
    slide: usize,
}

/// A row that goes round: its slides are laid out from another one on, and the offset moved by as much.
#[derive(Clone, Debug, Default)]
struct Round {
    on: bool,
    /// The slide that stands first (none: as they are).
    first: Option<usize>,
    /// A row that cannot go round is not asked again.
    blocked: bool,
}

#[derive(Clone, Debug)]
pub struct Rail {
    pub rules: Rules,
    lie: Lie,
    /// 1 for the first.
    pub page: usize,
    pub playing: bool,
    /// Nothing is thrown or sprung (`prefers-reduced-motion`).
    pub still: bool,
    /// `scrollLeft` or `scrollTop`, and the step it goes in (one px of the screen, in CSS px).
    pub scroll: f64,
    pub grain: f64,
    /// The row's `translate`.
    pub pull: f64,
    /// `scroll-snap-type` is on.
    pub snapping: bool,
    pub dragging: bool,
    /// A style of the carousel or of the row has been written (what the kit watches with a MutationObserver).
    pub marked: bool,
    pub queue: Vec<Job>,
    pages: Vec<Page>,
    /// Where every slide starts, in the row.
    starts: Vec<f64>,
    most: f64,
    progress: i64,
    round: Round,
    turning: Turning,
    extent: f64,
    resting: usize,
    phase: Phase,
    /// The spring that runs: its number, where it goes, when it began.
    spring: Option<(u32, f64, f64, Curve, f64)>,
    numbered: u32,
    waiting: Option<f64>,
    /// A button is down on the row, and has dragged it.
    held: bool,
    dragged: bool,
    track: Track,
    /// A finger is on the row; the browser scrolls it.
    touched: bool,
    by_touch: bool,
    rolling: bool,
    rested: bool,
    /// The browser's own way to a slide after a wheel: from, to, when it began, how long it takes.
    coming: Option<[f64; 4]>,
    /// How far the last slide's face is shown past the slide's own end, as it was last drawn.
    pub past: f64,
}

impl Rail {
    pub fn new(rules: Rules, page: usize, playing: bool) -> Self {
        Self {
            rules,
            lie: Lie::default(),
            page: page.max(1),
            playing,
            still: false,
            scroll: 0.0,
            grain: 1.0,
            pull: 0.0,
            snapping: true,
            dragging: false,
            marked: false,
            queue: Vec::new(),
            pages: Vec::new(),
            starts: Vec::new(),
            most: 0.0,
            progress: -1,
            round: Round::default(),
            turning: Turning::default(),
            extent: 0.0,
            resting: 0,
            phase: Phase::Idle,
            spring: None,
            numbered: 0,
            waiting: None,
            held: false,
            dragged: false,
            track: Track::default(),
            touched: false,
            by_touch: false,
            rolling: false,
            rested: false,
            coming: None,
            past: 0.0,
        }
    }

    // ── Layout ──────────────────────────────────────────────────────────────

    /// How many pages there are: none before the row has been laid out.
    pub fn count(&self) -> usize {
        self.pages.len()
    }

    pub fn lie(&self) -> Lie {
        self.lie
    }

    /// How far all of it is shifted, pulled past an end.
    pub fn pulled(&self) -> f64 {
        self.pull
    }

    /// Where slide `i` starts, from the window's start.
    pub fn slide(&self, i: usize) -> f64 {
        self.starts.get(i).copied().unwrap_or(0.0) - self.scroll + self.pull
    }

    /// The order the slides stand in: the first of them.
    pub fn first(&self) -> usize {
        self.round.first.unwrap_or(0)
    }

    /// Lays the row out. The first time, and when it has changed, the page that is shown is put in its place at once.
    pub fn lay(&mut self, lie: Lie, now: f64) {
        if lie == self.lie {
            return;
        }
        let fresh = self.pages.is_empty();
        self.lie = lie;
        self.measure();
        let count = self.pages.len();
        if count > 0 && self.page > count {
            if fresh {
                self.page = count;
            } else {
                self.turn(count, Reason::Resize, None, now);
            }
        }
        if count > 0 {
            self.aim(false, None, now);
            self.note();
        }
        self.recentre();
    }

    fn starts_from(&self, first: usize) -> Vec<f64> {
        let n = self.lie.count;
        let mut all = vec![0.0; n];
        for k in 0..n {
            all[(first + k) % n] = self.lie.room + k as f64 * self.lie.step();
        }
        all
    }

    fn measure(&mut self) {
        let n = self.lie.count;
        self.most = self.lie.most(self.past, self.pull);
        let wants = self.rules.loops && n > 1 && !self.round.blocked;
        // (A row goes round only where two whole steps fit in what there is to scroll.)
        self.round.on = wants && self.most >= 2.0 * self.lie.step() - 1.0;
        if !self.round.on {
            self.round.first = None;
        }
        self.starts = self.starts_from(self.first());
        let margin = self.lie.margin();
        self.pages.clear();
        for (i, start) in self.starts.iter().enumerate() {
            let at = start - margin;
            if self.round.on {
                self.pages.push(Page { at, slide: i });
                continue;
            }
            let at = at.clamp(0.0, self.most);
            if self
                .pages
                .last()
                .is_none_or(|p| (at - p.at).abs() >= SAME_PLACE)
            {
                self.pages.push(Page { at, slide: i });
            }
        }
    }

    /// The pages in the order they stand in.
    fn seen(&self) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.pages.len()).collect();
        all.sort_by(|a, b| self.pages[*a].at.total_cmp(&self.pages[*b].at));
        all
    }

    /// Where they come to rest, in the order they stand in.
    fn places(&self) -> Vec<f64> {
        self.seen()
            .into_iter()
            .map(|i| self.pages[i].at.clamp(0.0, self.most))
            .collect()
    }

    fn nearest(all: &[f64], to: f64) -> usize {
        let mut best = 0;
        for (i, x) in all.iter().enumerate() {
            if (x - to).abs() < (all[best] - to).abs() {
                best = i;
            }
        }
        best
    }

    // ── Going round ─────────────────────────────────────────────────────────

    /// Which slide should stand first so that there is the most room on both sides, or the most on the way to `to`
    /// (a page, and the way there). `lazy`: none else, if the one that does will do.
    fn room_for(&self, to: Option<(usize, f64)>, lazy: bool) -> Option<(usize, f64)> {
        let first = self.first();
        let now = self.starts_from(first);
        let at = self.scroll;
        let mut lead = first;
        for (i, x) in now.iter().enumerate() {
            if *x <= at + 0.5 && *x > now[lead] {
                lead = i;
            }
        }
        let mut best: Option<(usize, f64, f64)> = None;
        for s in std::iter::once(first).chain(0..self.lie.count) {
            let then = self.starts_from(s);
            let by = then[lead] - now[lead];
            let there = at + by;
            let mut room = there.min(self.most - there);
            if let Some((page, heading)) = to {
                let end = then.get(page).copied().unwrap_or(0.0) - self.lie.margin();
                if (end - there) * heading < -0.5 {
                    continue;
                }
                room = room.min(end).min(self.most - end);
            }
            if room >= -0.5 {
                if best.is_none_or(|b| room > b.2 + 0.5) {
                    best = Some((s, by, room));
                }
                if lazy && s == first {
                    break;
                }
            }
        }
        best.map(|(s, by, _)| (s, by))
    }

    fn rotate(&mut self, to: Option<(usize, f64)>, lazy: bool) {
        if !self.round.on || self.is_held() {
            return;
        }
        let Some((first, by)) = self.room_for(to, lazy).filter(|f| f.0 != self.first()) else {
            return;
        };
        let (at, was) = (self.scroll, self.seen());
        self.round.first = Some(first);
        self.measure();
        let is = self.seen();
        let moved = |i: usize| {
            was.get(i)
                .and_then(|p| is.iter().position(|q| q == p))
                .unwrap_or(0)
        };
        if let Some(s) = &mut self.spring {
            s.1 += by;
        }
        if let Phase::Settling {
            target, from, to, ..
        } = &mut self.phase
        {
            (*from, *to, *target) = (*from + by, *to + by, moved(*target));
            self.extent += by;
            self.resting = moved(self.resting);
        }
        self.put(at + by);
        if matches!(self.phase, Phase::Idle) {
            self.sync();
        }
    }

    fn rotate_toward(&mut self, page: usize, heading: Option<f64>) {
        if !self.round.on || self.pages.is_empty() {
            return;
        }
        let at = self.scroll;
        let all: Vec<f64> = self.pages.iter().map(|p| p.at).collect();
        let n = all.len();
        let ahead = (page + n - Self::nearest(&all, at)) % n;
        let way = if ahead == 0 {
            sign(all[page] - at)
        } else {
            heading.unwrap_or(if ahead as f64 <= n as f64 / 2.0 {
                1.0
            } else {
                -1.0
            })
        };
        self.rotate(Some((page, if way < 0.0 { -1.0 } else { 1.0 })), true);
    }

    fn recentre(&mut self) {
        if self.round.on && !self.is_moving() {
            let first = self.first();
            self.rotate(None, false);
            // (A row that rests at a slide is kept there by the browser when its slides take turns.)
            if first != self.first() && self.snapping && !self.rules.drag_free {
                let at = self.pages.get(self.page - 1).map_or(self.scroll, |p| p.at);
                self.scroll = (at.clamp(0.0, self.most) / self.grain).round() * self.grain;
                self.note();
            }
        }
    }

    // ── Motion ──────────────────────────────────────────────────────────────

    /// Something else moves the row: the page's choice waits until it is done.
    fn is_held(&self) -> bool {
        self.touched || self.dragging || self.rolling || self.held
    }

    fn is_moving(&self) -> bool {
        self.is_held() || self.spring.is_some()
    }

    /// Anything of it still waits for a frame.
    pub fn busy(&self) -> bool {
        !self.queue.is_empty() || self.turning.due.is_some()
    }

    fn ask(&mut self, job: Job) {
        if !self.queue.contains(&job) {
            self.queue.push(job);
        }
    }

    /// Writes where the row is: the browser takes whole steps, and what is past an end is a shift of the content.
    fn put(&mut self, to: f64) {
        let within = to.clamp(0.0, self.most);
        self.scroll = (within / self.grain).round() * self.grain;
        let pull = ((within - to) * 100.0 + 0.5).floor() / 100.0;
        if pull != self.pull {
            // (No -0.)
            self.pull = pull + 0.0;
            self.marked = true;
        }
        self.note();
    }

    /// `--carousel-progress` on the carousel, to four places: the kit looks at the slides when it changes.
    fn note(&mut self) {
        let x = (self.progress() * 1e4).round() as i64;
        if x != self.progress {
            self.progress = x;
            self.marked = true;
        }
    }

    /// How far along the row is, 0 to 1.
    pub fn progress(&self) -> f64 {
        if self.pages.is_empty() {
            return 0.0;
        }
        if !self.round.on {
            return if self.most > 0.0 {
                (self.scroll / self.most).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        let seen = self.seen();
        let at = |i: usize| self.pages[seen[i]].at;
        let mut i = 0;
        while i + 1 < seen.len() && at(i + 1) <= self.scroll + 0.5 {
            i += 1;
        }
        let (here, next) = (at(i), if i + 1 < seen.len() { at(i + 1) } else { at(i) });
        let part = if next > here {
            ((self.scroll - here) / (next - here)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        ((seen[i] as f64 + part) / self.pages.len() as f64) % 1.0
    }

    fn sync(&mut self) {
        self.extent = self.scroll;
        self.resting = Self::nearest(&self.places(), self.scroll);
        self.phase = Phase::Idle;
    }

    fn drag_changes(&mut self, on: bool, now: f64) {
        if self.dragging != on {
            self.dragging = on;
            self.turning.hold(Hold::Drag, on, now);
        }
    }

    fn band(&self) -> (f64, f64, f64) {
        let all = self.places();
        let first = all.first().copied().unwrap_or(0.0);
        let last = all.last().copied().unwrap_or(0.0);
        (first, last, self.lie.view.max(1.0))
    }

    /// A row pulled past an end follows less and less.
    fn banded(&self, x: f64) -> f64 {
        let (first, last, view) = self.band();
        let soft = |over: f64| (1.0 - 1.0 / (over * RUBBER / view + 1.0)) * view;
        if x > last {
            last + soft(x - last)
        } else if x < first {
            first - soft(first - x)
        } else {
            x
        }
    }

    fn unbanded(&self, x: f64) -> f64 {
        let (first, last, view) = self.band();
        if x > last {
            last + hard(x - last, view)
        } else if x < first {
            first - hard(first - x, view)
        } else {
            x
        }
    }

    /// How much of the pointer's speed the row has past an end.
    fn give(&self, x: f64) -> f64 {
        let (first, last, view) = self.band();
        let over = if x > last {
            x - last
        } else if x < first {
            first - x
        } else {
            0.0
        };
        if over <= 0.0 {
            return 1.0;
        }
        let r = hard(over, view) * RUBBER / view + 1.0;
        RUBBER / (r * r)
    }

    /// Where the spring is, and how fast, or where the row is at rest.
    fn motion(&self, now: f64) -> (f64, f64) {
        let Phase::Settling {
            from,
            to,
            speed,
            damping,
            start,
            ..
        } = self.phase
        else {
            return (self.extent, 0.0);
        };
        let (x, v) = Curve::new(damping, from - to, speed).at((now - start).max(0.0));
        (to + x, v)
    }

    /// Off to a slide (its number in the order they stand in). True: that is another one.
    fn settle(&mut self, target: usize, (x, v): (f64, f64), now: f64) -> bool {
        let to = self.places().get(target).copied().unwrap_or(0.0);
        let damping = if v.abs() >= FLING {
            DAMPING_THROWN
        } else {
            DAMPING
        };
        self.extent = x;
        self.phase = Phase::Settling {
            target,
            from: x,
            to,
            speed: v,
            damping,
            start: now,
        };
        let other = target != self.resting;
        self.drag_changes(false, now);
        self.throw(x, to, v, damping, now);
        other
    }

    fn throw(&mut self, from: f64, to: f64, v: f64, damping: f64, now: f64) {
        self.waiting = None;
        self.stop();
        if ((to - from).abs() < 0.5 && v.abs() < 0.01) || self.still {
            self.put(to);
            return self.arrived(now);
        }
        self.snapping = false;
        let curve = Curve::new(damping, from - to, v);
        self.numbered = self.numbered.wrapping_add(1);
        self.spring = Some((self.numbered, to, now, curve, curve.rest()));
        self.ask(Job::Settle(self.numbered));
    }

    fn stop(&mut self) {
        if let Some((n, ..)) = self.spring.take() {
            self.queue.retain(|j| *j != Job::Settle(n));
        }
    }

    fn arrived(&mut self, now: f64) {
        self.spring = None;
        if let Phase::Settling { to, target, .. } = self.phase {
            (self.extent, self.resting, self.phase) = (to, target, Phase::Idle);
        }
        if !matches!(self.phase, Phase::Idle) {
            return;
        }
        let at_rest = self
            .places()
            .iter()
            .any(|p| (p - self.scroll).abs() < SAME_PLACE);
        if !self.rules.drag_free || at_rest {
            self.snapping = true;
        }
        if !self.rules.drag_free {
            self.aim(true, None, now);
        }
        self.recentre();
    }

    /// Brings the page that is chosen to the middle, if it is not there.
    fn aim(&mut self, animate: bool, heading: Option<f64>, now: f64) {
        if self.pages.is_empty() || self.is_held() || (!animate && self.is_moving()) {
            return;
        }
        let page = self.page - 1;
        if page >= self.pages.len() {
            return;
        }
        if animate {
            self.rotate_toward(page, heading);
        }
        let to = self.pages[page].at.clamp(0.0, self.most);
        if (self.scroll - to).abs() < SAME_PLACE && self.snapping {
            return;
        }
        let target = self.seen().iter().position(|p| *p == page).unwrap_or(0);
        if !animate {
            self.stop();
            self.put(to);
            (self.extent, self.resting, self.phase) = (to, target, Phase::Idle);
            self.snapping = true;
            return;
        }
        if matches!(self.phase, Phase::Idle) {
            self.sync();
        }
        if !matches!(self.phase, Phase::Dragging { .. }) {
            let from = self.motion(now);
            self.settle(target, from, now);
        }
    }

    /// Runs one thing that waited for this frame. (`Look` is the caller's.)
    pub fn run(&mut self, job: Job, now: f64) {
        match job {
            Job::Move => {
                if let Some(to) = self.waiting.take() {
                    self.put(to);
                }
            }
            Job::Settle(n) => {
                let Some((number, to, start, curve, rest)) = self.spring else {
                    return;
                };
                if number != n {
                    return;
                }
                let t = now - start;
                if t >= rest {
                    self.put(to);
                    return self.arrived(now);
                }
                self.put(to + curve.at(t.max(0.0)).0);
                self.ask(job);
            }
            Job::Look => {}
        }
    }

    // ── The pointer ─────────────────────────────────────────────────────────

    /// The mouse goes down on the row: `along` the way the slides go, and across it.
    pub fn press(&mut self, [along, across]: [f64; 2], now: f64) {
        if self.held || !self.rules.drag || self.pages.is_empty() {
            return;
        }
        if matches!(self.phase, Phase::Idle) {
            self.sync();
        }
        (self.held, self.dragged) = (true, false);
        self.track = Track::default();
        self.track.add(now, along);
        match self.phase {
            Phase::Idle => {
                self.phase = Phase::Pending {
                    from: [along, across],
                }
            }
            // A row on its way is caught where it is.
            Phase::Settling { .. } => {
                let (x, _) = self.motion(now);
                self.extent = x;
                self.phase = Phase::Dragging {
                    anchor: along,
                    anchored: self.unbanded(x),
                    last: along,
                };
                self.drag_changes(true, now);
                self.moved(x);
            }
            _ => {}
        }
    }

    fn moved(&mut self, to: f64) {
        if self.spring.is_some() {
            self.stop();
            return self.put(to);
        }
        self.snapping = false;
        self.waiting = Some(to);
        self.ask(Job::Move);
    }

    pub fn drag(&mut self, [along, across]: [f64; 2], now: f64) {
        if !self.held {
            return;
        }
        self.track.add(now, along);
        match self.phase {
            Phase::Pending { from } => {
                let (by, aside) = (along - from[0], across - from[1]);
                if by.abs().max(aside.abs()) < SLOP {
                    return;
                }
                if aside.abs() > by.abs() {
                    self.phase = Phase::Idle;
                    return;
                }
                let anchor = from[0] + sign(by) * SLOP;
                let anchored = self.extent;
                self.extent = self.banded(anchored + (anchor - along));
                self.phase = Phase::Dragging {
                    anchor,
                    anchored,
                    last: along,
                };
                self.drag_changes(true, now);
                self.moved(self.extent);
            }
            Phase::Dragging {
                anchor, anchored, ..
            } => {
                self.extent = self.banded(anchored + (anchor - along));
                self.phase = Phase::Dragging {
                    anchor,
                    anchored,
                    last: along,
                };
                self.moved(self.extent);
            }
            _ => {}
        }
        if matches!(self.phase, Phase::Dragging { .. }) {
            self.dragged = true;
        }
    }

    /// The mouse lets go (`lost`: it was taken away). True: it was a drag, so no click follows.
    pub fn release(&mut self, lost: bool, now: f64) -> bool {
        if !self.held {
            return false;
        }
        self.held = false;
        let speed = if lost { 0.0 } else { self.track.speed(now) };
        match self.phase {
            Phase::Pending { .. } => self.phase = Phase::Idle,
            Phase::Dragging { .. } if self.rules.drag_free => {
                let to = (self.extent + coast(-speed, RATE_FREE)).clamp(0.0, self.most);
                let target = Self::nearest(&self.places(), to);
                let from = self.extent;
                self.phase = Phase::Settling {
                    target,
                    from,
                    to,
                    speed: -speed,
                    damping: DAMPING,
                    start: now,
                };
                self.drag_changes(false, now);
                self.throw(from, to, -speed, DAMPING, now);
                self.released(target, now);
            }
            Phase::Dragging {
                anchor,
                anchored,
                last,
            } => {
                let v = -speed * self.give(self.extent);
                let mut all = vec![0.0];
                all.extend(self.places());
                let skip = self.rules.skip_snaps;
                let to = aimed(&all, self.extent, v, skip);
                // (Thrown from where the pointer is, without the rubber band, to nothing: the first one.)
                let none = aimed(&all, anchored + (anchor - last), -speed, skip) == 0;
                let target = if none { 0 } else { to.max(1) - 1 };
                if self.settle(target, (self.extent, v), now) {
                    self.released(target, now);
                }
            }
            _ => {}
        }
        std::mem::take(&mut self.dragged)
    }

    fn released(&mut self, target: usize, now: f64) {
        if let Some(page) = self.seen().get(target) {
            self.turn(page + 1, Reason::Swipe, None, now);
        }
    }

    // ── Pages ───────────────────────────────────────────────────────────────

    /// The page `by` from here, round the ends where that is allowed.
    fn beside(&self, by: f64, round: bool) -> usize {
        let (n, page) = (self.pages.len() as f64, self.page as f64);
        let to = page + by;
        if (to >= 1.0 && to <= n) || !round || n < 2.0 {
            return to.max(0.0) as usize;
        }
        if to < 1.0 { n as usize } else { 1 }
    }

    /// Whether there is a page before (-1) or after (1).
    pub fn can(&self, by: f64) -> bool {
        if self.pages.is_empty() {
            return by > 0.0 || self.page > 1;
        }
        let to = self.beside(by, self.rules.loops);
        to != self.page && to >= 1 && to <= self.pages.len()
    }

    pub fn walk(&mut self, by: f64, reason: Reason, now: f64) -> bool {
        let to = self.beside(by, self.rules.loops);
        to != self.page && to >= 1 && self.turn(to, reason, Some(by), now)
    }

    /// Goes to a page. `heading`: the way it goes there, on a row that goes round.
    pub fn turn(&mut self, to: usize, reason: Reason, heading: Option<f64>, now: f64) -> bool {
        let to = if self.pages.is_empty() {
            to.max(1)
        } else {
            to.clamp(1, self.pages.len())
        };
        if reason.stops() && self.playing {
            self.play(false, now);
        }
        if to == self.page {
            return false;
        }
        self.page = to;
        self.turning.restart(self.rules.interval, now);
        self.aim(true, heading, now);
        true
    }

    pub fn play(&mut self, on: bool, now: f64) {
        self.playing = on;
        self.turning.run(on, self.rules.interval, now);
    }

    /// Starts to turn, or stops, as it was made.
    pub fn begin(&mut self, now: f64) {
        if self.still {
            self.playing = false;
        }
        self.turning.run(self.playing, self.rules.interval, now);
    }

    pub fn hold(&mut self, why: Hold, held: bool, now: f64) {
        self.turning.hold(why, held, now);
    }

    /// Turning by itself, but held for now.
    pub fn paused(&self) -> bool {
        self.turning.held()
    }

    /// The clock of the turning.
    pub fn tick(&mut self, now: f64) {
        if self.turning.due.is_some_and(|due| due <= now) {
            self.turning.left = self.rules.interval;
            if !self.pages.is_empty() {
                let to = self.beside(1.0, true);
                self.turn(to, Reason::Timeout, Some(1.0), now);
            }
            self.turning.arm(now);
        }
    }

    // ── The browser's own scrolling ─────────────────────────────────────────

    /// Something else scrolls the row to `to` (a wheel, a finger, the platform's own scroller).
    pub fn rolled(&mut self, to: f64) {
        if self.spring.is_some() || self.dragging {
            return;
        }
        self.rolling = true;
        self.scroll = (to.clamp(0.0, self.most) / self.grain).round() * self.grain;
        self.note();
    }

    /// A wheel turns over the row: it is there at once, and what snaps goes on from there to the nearest slide. (Measured:
    /// a browser without smooth scrolling. One that has it also takes some time over the first part.)
    pub fn wheeled(&mut self, by: f64, now: f64) {
        self.rolled(self.scroll + by);
        if !self.rolling {
            return;
        }
        let all: Vec<f64> = self.pages.iter().map(|p| p.at).collect();
        let to = match all.get(Self::nearest(&all, self.scroll)) {
            Some(to) if self.snapping && !self.rules.drag_free => to.clamp(0.0, self.most),
            _ => self.scroll,
        };
        // (Chromium's `ScrollOffsetAnimationCurve`, its inverse delta: 200 ms up to 120 px, 100 from 480 on.)
        let takes = (14.0 - (to - self.scroll).abs() / 60.0).clamp(6.0, 12.0) * 1e3 / 60.0;
        let takes = if to == self.scroll { 0.0 } else { takes };
        self.coming = Some([self.scroll, to, now, takes]);
    }

    /// Where the browser has it by now.
    pub fn come(&mut self, now: f64) {
        let Some([from, to, start, takes]) = self.coming else {
            return;
        };
        if self.spring.is_some() || self.dragging || !self.rolling {
            self.coming = None;
            return;
        }
        let over = now - start >= takes;
        let t = if over {
            1.0
        } else {
            bezier([0.42, 0.0, 0.58, 1.0], (now - start) / takes)
        };
        self.rolled(from + (to - from) * t);
        if over {
            self.coming = None;
            self.rolled_out(now);
        }
    }

    /// Whether the browser still moves it.
    pub fn is_coming(&self) -> bool {
        self.coming.is_some()
    }

    /// That scrolling has come to rest.
    pub fn rolled_out(&mut self, now: f64) {
        if self.spring.is_some() || self.dragging || !self.rolling {
            return;
        }
        if self.touched {
            self.rested = true;
            return;
        }
        self.rolling = false;
        let touch = std::mem::take(&mut self.by_touch);
        self.sync();
        self.note();
        let all: Vec<f64> = self.pages.iter().map(|p| p.at).collect();
        if all.is_empty() {
            return;
        }
        let page = Self::nearest(&all, self.scroll) + 1;
        if page != self.page {
            let why = if touch { Reason::Swipe } else { Reason::Scroll };
            self.turn(page, why, None, now);
        }
        if !self.rules.drag_free {
            self.aim(true, None, now);
        }
        if !self.is_moving() {
            self.recentre();
        }
    }

    /// A finger comes down on the row, and the browser scrolls it from then on.
    pub fn touch(&mut self, now: f64) {
        (self.touched, self.by_touch, self.rested) = (true, true, false);
        self.turning.hold(Hold::Touch, true, now);
        if self.spring.is_some() {
            self.stop();
            self.sync();
            self.rolling = true;
        }
    }

    pub fn untouch(&mut self, now: f64) {
        self.touched = false;
        self.turning.hold(Hold::Touch, false, now);
        if std::mem::take(&mut self.rested) {
            self.rolled_out(now);
        }
    }

    /// The most it scrolls.
    pub fn most(&self) -> f64 {
        self.lie.most(self.past, self.pull)
    }
}

/// `Math.sign`: nothing has no sign.
fn sign(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x.signum() }
}

/// How far the pointer is past an end, from how far the row is.
fn hard(over: f64, view: f64) -> f64 {
    (1.0 / (1.0 - (over / view).min(0.999_999)) - 1.0) * view / RUBBER
}

/// How far a throw goes, slowing down by `rate` every ms.
fn coast(speed: f64, rate: f64) -> f64 {
    speed * rate / (1.0 - rate)
}

/// Which of these places a row let go at `x` comes to rest at.
fn aimed(all: &[f64], x: f64, v: f64, skip: bool) -> usize {
    if v.abs() < FLING {
        return Rail::nearest(all, x);
    }
    let next = if v > 0.0 {
        all.iter().position(|p| *p > x + 0.5)
    } else {
        all.iter().rposition(|p| *p < x - 0.5)
    };
    let mut to = Rail::nearest(all, x + coast(v, RATE));
    let short = if v > 0.0 {
        all[to] <= x + 0.5
    } else {
        all[to] >= x - 0.5
    };
    if let Some(next) = next {
        if short {
            to = next;
        }
        if !skip {
            to = if v > 0.0 { to.min(next) } else { to.max(next) };
        }
    }
    to
}
