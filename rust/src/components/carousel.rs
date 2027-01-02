//! `GlassCarousel` (glass-carousel.tsx): a row of slides, or a column of them, one in the middle, whole, and its
//! neighbours at the sides, smaller and dimmer. Dragged, flicked, scrolled, stepped with the arrow keys or turned by
//! itself. At the ends the slides are cut off, go out of focus and fade (`fade`), or pass under thick glass (`bend`).
//! Under it, in the kit's glass: a play button, a pill of dots whose current one is a bar that fills, previous and next.
//!
//! The look is Arc UI's Carousel (MIT), the dots are Chánh Đại's Apple Carousel (MIT), the law of the bend is that of
//! HorizonX's Glass Edge Slider; what moves the slides is in [`rail`], what bends them in [`bend`].

mod bend;
mod paint;
mod rail;

use std::rc::Rc;
use std::time::Instant;

pub use super::button::{Colors, Glass};
use super::{Component, Event, Key, Tick};
use crate::css::{EASE, Ease, Transition, played};
use crate::engine::{Engine, Id, View};
use crate::layer::{Bud, Drops, Host, Make, Side, fixed};
use crate::scene::{Group, Matrix, Rect, Rgba, Scene, Sheet, Words, hex};
use crate::spring::{Spring, Tune, springs, tune, unit};
use crate::surface::Surface;
use crate::swap::piece;
use crate::view::Rgb;

pub use bend::{Bend, Bent, End, Uniforms as BendUniforms};
use bend::{Cut, Made, Soft, cut};
use paint::rides;
pub use rail::Reason;
use rail::{Hold, Job, Lie, Rail, Rules};

/// A slide one whole step from the middle: its scale and its opacity. Further ones stay there.
const SCALE: f64 = 0.9;
const DIM: f64 = 0.5;
/// How many frames ahead the glass on the ends draws the slides under a finger, whose scroll shows before a frame can.
const LEAD: f64 = 1.0;
/// How a dot becomes the bar and back, and how its colour changes.
const MORPH: (f64, Ease) = (0.4, Ease(0.645, 0.045, 0.355, 1.0));
const TONE: (f64, Ease) = (0.15, EASE);
/// How opaque a dot is, and with the pointer on it.
const TONES: [f64; 2] = [0.35, 0.6];
/// A press that moves less than this (px) is a tap: on a neighbour, it brings that slide to the middle.
const SLOP: f64 = 6.0;
/// How long the slides go on being read after they were last seen to move (ms).
const WATCH: f64 = 240.0;
/// How softly the row comes to a slide it was sent to: a critically damped spring of this many rad/s.
const GLIDE: f64 = 5.0;
/// How the controls arrive the first time they are seen: from this far below, on this spring; with this much of the
/// way left the play button buds off the pill's end, and its icon comes with the droplet.
const RISE: f64 = 40.0;
const COMING: Tune = tune(10.0, 0.8);
const PART: f64 = 0.15;
/// The icon: from and to how far out the droplet is, the scale it begins at, its blur.
const ICON: [f64; 4] = [0.7, 0.99, 0.4, 7.0];
/// How long after the body's end goes back a droplet comes out (`BUD.wait`).
const BUD_WAIT: f64 = 0.117;
/// Once they have arrived their glass is told to read the page again, twice, this far apart (ms): each pictured it while
/// the other was unseen or on its way.
const TELLS: (f64, u8) = (240.0, 2);
/// The most of the controls that must be on the screen for them to arrive.
const SEEN: f64 = 0.6;
/// With reduced motion they only fade in, over the first of these, and are there after the second.
const FADE_IN: [f64; 2] = [0.3, 0.32];
/// The page blurs the ends by itself from this width of the window on (`sm`).
const WIDE: f64 = 640.0;
/// The space between the slides' window and the controls.
const APART: f64 = 16.0;
/// An icon's box.
const GLYPH: f64 = 18.0;
/// The kit's focus ring, and what is disabled is this clear.
const RING: Rgba = hex(0x32_91_ff, 1.0);
const DISABLED: f64 = 0.4;
const PILL: f64 = 1e9;

/// A length that depends on the carousel's own size (`cqw`, `cqh`): from its width and height to px.
pub type Length = Rc<dyn Fn([f64; 2]) -> f64>;

/// Paints something at this size.
pub type Painted = Rc<dyn Fn([f64; 2], &mut Scene)>;

/// One slide. What it shows is held in the one face that shrinks and dims.
#[derive(Clone)]
pub struct Slide {
    /// Paints it at this size, in its own px from its top left.
    pub paint: Painted,
    /// How tall it is at this width. (A slide of a vertical carousel is as wide as the window.)
    pub tall: Rc<dyn Fn(f64) -> f64>,
}

/// The ends where the slides go out of focus and fade: how wide an end is, and how blurred at the very edge (px; 0:
/// it only fades).
#[derive(Clone)]
pub struct Fade {
    pub edge: Length,
    pub blur: f64,
}

/// A control, and where the keyboard's focus can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The slides' window.
    Row,
    Play,
    Dot(usize),
    /// The pill, between its dots.
    Pill,
    Previous,
    Next,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Controls {
    None,
    /// What the kit fills in: play (when the carousel turns by itself), the dots, previous and next. Beside a vertical
    /// carousel they stand on its two sides.
    #[default]
    Kit,
    /// These, in this order ([`Part::Play`], [`Part::Pill`], [`Part::Previous`], [`Part::Next`]), from the row's start or
    /// in its middle. Beside a vertical carousel they are a column, before the slides or after them.
    Written {
        parts: Vec<Part>,
        middle: bool,
        before: bool,
    },
}

#[derive(Clone)]
pub struct Options {
    pub vertical: bool,
    /// A slide's width, or its height in a vertical carousel.
    pub slide: Length,
    /// How tall a vertical carousel is. A horizontal one is as tall as its slides.
    pub height: f64,
    pub gap: f64,
    /// The corners of the window onto the slides.
    pub corners: f64,
    /// The page it begins with, 1 for the first.
    pub page: usize,
    /// Past the last slide comes the first. (Only where the slides are enough to go round.)
    pub loops: bool,
    /// A mouse can drag the slides.
    pub drag: bool,
    /// A throw stops anywhere, not at a slide.
    pub drag_free: bool,
    /// A throw may pass more than one slide.
    pub skip_snaps: bool,
    /// Seconds a slide is shown while the carousel turns by itself. None: it has no play button.
    pub interval: Option<f64>,
    /// It turns by itself from the start.
    pub playing: bool,
    pub fade: Option<Fade>,
    /// Thick glass on the two ends, which bends the slides that pass under it; the blur and the fade lie over it.
    pub bend: Option<Bend>,
    /// Where the window is too narrow for the page to blur the ends (under 640 px), the glass draws that blur
    /// itself. (`SOFT.on`, off in the original too.)
    pub soft: bool,
    pub controls: Controls,
    /// The glass of each control.
    pub play: Glass,
    pub dots: Glass,
    pub previous: Glass,
    pub next: Glass,
    /// What all around it is made of (`GlassSurfaceProvider`). None: the buttons are `hybrid`, the pill is `liquid`.
    pub surface: Option<Surface>,
    /// What previous and next show in place of their arrows.
    pub icons: [Option<Words>; 2],
    /// The ring round the slides' window while the keyboard is on it: the page's own (`:focus-visible`), not the kit's.
    pub ring: Rgba,
}

impl Options {
    fn new(vertical: bool, slide: Length) -> Self {
        Self {
            vertical,
            slide,
            height: 512.0,
            gap: 16.0,
            corners: 20.0,
            page: 1,
            loops: false,
            drag: true,
            drag_free: false,
            skip_snaps: false,
            interval: None,
            playing: false,
            fade: None,
            bend: None,
            soft: false,
            controls: Controls::default(),
            play: Glass::default(),
            dots: Glass::default(),
            previous: Glass::default(),
            next: Glass::default(),
            surface: None,
            icons: [None, None],
            ring: RING,
        }
    }

    /// A row: a slide is `min(72cqw, 308px)` wide.
    pub fn row() -> Self {
        Self::new(false, Rc::new(|[w, _]| (0.72 * w).min(308.0)))
    }

    /// A column, 32rem tall: a slide is `min(60cqh, 308px)` tall.
    pub fn column() -> Self {
        Self::new(true, Rc::new(|[_, h]| (0.6 * h).min(308.0)))
    }

    /// The kit's ends: `min(20cqw, 240px)` wide (`cqh` in a column), 16 px of blur at the very edge.
    pub fn fading(mut self) -> Self {
        let vertical = self.vertical;
        self.fade = Some(Fade {
            edge: Rc::new(move |[w, h]| (0.2 * if vertical { h } else { w }).min(240.0)),
            blur: 16.0,
        });
        self
    }

    fn rotates(&self) -> bool {
        self.interval.is_some() || self.playing
    }

    fn rules(&self) -> Rules {
        Rules {
            loops: self.loops,
            drag: self.drag,
            drag_free: self.drag_free,
            skip_snaps: self.skip_snaps,
            interval: self.interval.unwrap_or(5.0) * 1e3,
        }
    }
}

/// CSS lays out in 64ths of a px.
fn laid(x: f64) -> f64 {
    (x * 64.0).floor() / 64.0
}

/// Where everything stands on a frame, the arrival's shift left out.
#[derive(Clone, Debug, Default)]
struct Places {
    root: Rect,
    window: Rect,
    /// A slide, along the way the slides go.
    slide: f64,
    /// The 32 px controls.
    small: bool,
    play: Option<Rect>,
    previous: Option<Rect>,
    next: Option<Rect>,
    pill: Option<Rect>,
    /// Each dot's button, and the dot itself.
    dots: Vec<[Rect; 2]>,
    /// The two parts of the controls that arrive by themselves.
    groups: [Option<Rect>; 2],
}

/// The controls' sizes.
struct Sizes {
    disc: f64,
    gap: f64,
    pill: f64,
    dot: f64,
    /// Round the pill.
    border: f64,
    small: bool,
}

impl Sizes {
    /// `small`: at 32 px. `short`: little room. (Where a row is both, the styles of the small size stand later in the
    /// sheet and win; in a column those of the little room do.)
    fn of(small: bool, short: bool, vertical: bool, border: f64) -> Self {
        let close = short && (vertical || !small);
        Self {
            disc: if small { 32.0 } else { 48.0 },
            gap: if short { 4.0 } else { 8.0 },
            pill: match (close, small) {
                (true, _) => 6.0,
                (_, true) => 8.0,
                _ => 12.0,
            },
            dot: match (close, small) {
                (true, _) => 4.0,
                (_, true) => 6.0,
                _ => 8.0,
            },
            border,
            small,
        }
    }
    /// A dot and the current one's bar, along the way the slides go.
    const fn bar(small: bool) -> [f64; 2] {
        if small { [6.0, 18.0] } else { [8.0, 24.0] }
    }
    fn across(&self) -> f64 {
        Self::bar(self.small)[0]
    }
    /// The pill's length, with dots this long.
    fn long(&self, dots: &[f64]) -> f64 {
        2.0 * (self.border + self.pill) + dots.iter().map(|d| d + 2.0 * self.dot).sum::<f64>()
    }
}

/// How the row is shown coming to a slide it was sent to: softer than it really moves.
#[derive(Clone, Debug, Default)]
struct Glide {
    /// How far every face is shown from where its slide is, and how fast that changes (px/s).
    shift: f64,
    speed: f64,
    /// How far the slide it was sent to is shown from the middle.
    gap: f64,
    gap_speed: f64,
    gliding: bool,
    aim: Option<usize>,
    before: Vec<f64>,
    was: Mode,
    pressed: bool,
    dragged: bool,
    last: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Mode {
    #[default]
    Rest,
    Held,
    Spring,
}

impl Glide {
    /// A critically damped spring to nothing, `dt` seconds on.
    fn ease((x, v): (f64, f64), dt: f64) -> (f64, f64) {
        let c = v + GLIDE * x;
        let fall = (-GLIDE * dt).exp();
        ((x + c * dt) * fall, (v - GLIDE * c * dt) * fall)
    }

    /// This frame's shift, from how far each slide is from the middle.
    fn go(&mut self, offs: Vec<f64>, page: usize, dragging: bool, sprung: bool, now: f64) -> f64 {
        let dt = self
            .last
            .map_or(0.0, |last| ((now - last) / 1e3).clamp(0.0, 0.1));
        self.last = Some(now);
        self.dragged |= dragging;
        let mode = if self.pressed || dragging {
            Mode::Held
        } else if sprung {
            Mode::Spring
        } else {
            Mode::Rest
        };
        let off = offs.get(page).copied().unwrap_or(0.0);
        if mode == Mode::Spring && (self.was != Mode::Spring || self.aim != Some(page)) {
            // Sent to a slide from rest, or tapped: glide. Let go of after a drag: the row's own spring.
            if self.was != Mode::Spring {
                self.gliding = self.was == Mode::Rest || !self.dragged;
            }
            self.gap = self.before.get(page).copied().unwrap_or(off) + self.shift;
            self.gap_speed = self.speed;
            self.aim = Some(page);
        }
        self.before = offs;
        if mode == Mode::Held && self.was != Mode::Held {
            self.dragged = false;
        }
        match mode {
            Mode::Held => self.speed = 0.0,
            Mode::Spring if self.gliding => {
                (self.gap, self.gap_speed) = Self::ease((self.gap, self.gap_speed), dt);
                (self.shift, self.speed) = (self.gap - off, self.gap_speed);
            }
            _ => {
                (self.shift, self.speed) = Self::ease((self.shift, self.speed), dt);
                if self.shift.abs() < 0.05 && self.speed.abs() < 1.0 {
                    (self.shift, self.speed) = (0.0, 0.0);
                }
            }
        }
        // (Nothing to move: the clock stops, so the first frame of the next move is not a long one.)
        if mode == Mode::Rest && self.shift == 0.0 {
            self.last = None;
        }
        self.was = mode;
        self.shift
    }

    fn goes(&self) -> bool {
        self.shift != 0.0 || self.speed != 0.0
    }
}

/// A slide as it shows: its box in the window without its scale, and what its face wears.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shown {
    bent: Bent,
    /// `scale`, `opacity` and `translate`, as far as they are written.
    scale: f64,
    opacity: f64,
    slid: f64,
}

/// One dot, and the bar it is while its slide is the current one.
#[derive(Clone, Copy, Debug)]
struct Dot {
    long: Transition,
    tone: Transition,
}

/// The current dot's fill while the carousel turns by itself: a CSS animation over the time a slide is shown.
#[derive(Clone, Copy, Debug, Default)]
struct Fill {
    /// Which dot it runs in.
    of: Option<usize>,
    time: f64,
    runs: bool,
    /// Until when that is counted.
    until: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    /// Not seen yet.
    #[default]
    Waiting,
    Coming,
    /// Only fading in, since then.
    Fading(f64),
    Done,
}

/// Controls that arrive: play and the pill, or previous and next, as one body of glass that the first of the two
/// buds off.
#[derive(Clone, Debug)]
struct Arrival {
    stage: Stage,
    up: Spring,
    /// These two follow the glass's own bud, to know when it has come to rest.
    body: Spring,
    out: Spring,
    parted: bool,
    /// The glass was told.
    told: bool,
    clock: f64,
    rested: f64,
    /// Where the glass of the steps and the stand-in for the first of the two were put: as they are laid out, and again
    /// as the droplet parts.
    stand: Option<Stand>,
}

/// The boxes that are written once and then stay: the steps' own glass from its group's top left, and the
/// droplet's element from the top left of the body whose glass draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stand {
    body: Rect,
    drop: Rect,
}

impl Stand {
    /// As written, and as CSS then lays it out: cut to 64ths of a px.
    fn of(from: [f64; 2], body: Rect, drop: Rect) -> Self {
        let cut = |x: f64| (x * 64.0).trunc() / 64.0;
        let near =
            |r: Rect, [x, y]: [f64; 2]| Rect::new(cut(r.x - x), cut(r.y - y), cut(r.w), cut(r.h));
        let body = near(body, from);
        let at = [from[0] + body.x, from[1] + body.y];
        Self {
            body,
            drop: near(drop, at),
        }
    }

    /// The droplet, from the middle of a body this large: read in whole px (`offsetLeft`, `offsetWidth`).
    fn bud(&self, w: f64, h: f64, border: f64) -> Bud {
        let whole = |x: f64| (x + 0.5).floor();
        let d = self.drop;
        let size = [d.w, d.h].map(whole);
        Bud {
            x: whole(d.x - border) + border + size[0] / 2.0 - w / 2.0,
            y: whole(d.y - border) + border + size[1] / 2.0 - h / 2.0,
            r: size[0] / 2.0,
        }
    }
}

impl Arrival {
    const fn new() -> Self {
        Self {
            stage: Stage::Waiting,
            up: Spring { x: 1.0, v: 0.0 },
            body: Spring { x: 0.0, v: 0.0 },
            out: Spring { x: 0.0, v: 0.0 },
            parted: false,
            told: false,
            clock: 0.0,
            rested: 0.0,
            stand: None,
        }
    }

    /// How far down it is, and how clear.
    fn shown(&self, now: f64) -> [f64; 2] {
        match self.stage {
            Stage::Waiting => [0.0, 0.0],
            Stage::Coming => [
                fixed(self.up.x * RISE, 2),
                fixed(unit((1.0 - self.up.x) / 0.6), 3),
            ],
            Stage::Fading(since) => [0.0, played(now, since, 0.0, FADE_IN[0], EASE)],
            Stage::Done => [0.0, 1.0],
        }
    }

    /// One frame of the glass's own clock. True: it is still on its way.
    fn step(&mut self, tick: Tick, buds: bool) -> bool {
        match self.stage {
            Stage::Waiting | Stage::Done => false,
            Stage::Fading(since) => {
                if tick.now - since >= FADE_IN[1] {
                    self.stage = Stage::Done;
                }
                self.stage != Stage::Done
            }
            Stage::Coming => {
                let dt = tick.dt;

                self.up.step(0.0, COMING, dt);
                if !self.parted && self.up.x.abs() < PART {
                    self.parted = true;
                }
                if self.parted && buds {
                    self.clock += dt;
                    self.body.step(1.0, springs::BUD_BODY, dt);
                    if self.clock >= BUD_WAIT {
                        self.out.step(1.0, springs::BUD_OUT, dt);
                    }
                }
                let still = |s: Spring, to: f64| (s.x - to).abs() < 0.002 && s.v.abs() < 0.02;
                let all = still(self.up, 0.0)
                    && self.parted
                    && (!buds || (still(self.body, 1.0) && still(self.out, 1.0)));
                // (A moment more: the glass began its own bud a frame or two after it was told to.)
                self.rested = if all { self.rested + dt } else { 0.0 };
                if self.rested >= 0.1 {
                    self.stage = Stage::Done;
                }
                self.stage != Stage::Done
            }
        }
    }
}

impl Dot {
    /// How long it is laid out.
    fn now(&self, now: f64) -> f64 {
        laid(self.long.value(now))
    }
}

/// What the pointer shows as over the carousel (`cursor`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Default,
    Pointer,
    Grab,
    Grabbing,
}

pub struct GlassCarousel {
    pub options: Options,
    slides: Vec<Slide>,
    /// The first of the five views it uses: play, the pill, previous, next, and the glass of the last two as they arrive.
    id: Id,
    /// Its top left on the page, and its width.
    pub at: [f64; 2],
    pub width: f64,
    /// The colour of the page under it.
    pub page: Rgb,
    /// Holds the controls back: they do not arrive before this is false.
    pub held_back: bool,
    rail: Rail,
    glide: Glide,
    places: Places,
    shown: Vec<Shown>,
    /// Where the slides stood, and as what, before this frame moved them, and since when that loop runs (`looks`): glass
    /// whose loop runs first pictures them so.
    stood: Option<(f64, Vec<(Rect, Shown)>)>,
    /// On which frame the slides began to be read after a rest (s), while they are.
    looks: Option<f64>,
    /// The pointer has done something since the last frame.
    handed: bool,
    /// How far ahead the glass draws them, under a finger.
    lead: f64,
    begun: bool,
    /// Until when the slides are read on every frame.
    until: f64,
    /// The offset at the last frame.
    scrolled: f64,
    fingered: bool,
    was: f64,
    seen: Option<f64>,
    /// Where the button went down on the row.
    down: Option<[f64; 2]>,
    /// What the button went down on, and what the pointer is over.
    pressed: Option<Part>,
    over: Option<Part>,
    hovered: bool,
    /// Where the pointer was last heard of.
    pointer: Option<[f64; 2]>,
    focus: Option<Part>,
    ring: bool,
    key: Option<Key>,
    dots: Vec<Dot>,
    fill: Fill,
    /// Since when the play button's icon comes in: none, not shown yet, or then.
    swap: Option<f64>,
    swapped: bool,
    /// How often that has changed: each time another `<svg>` takes the place of the last.
    swaps: u32,
    /// The row of controls does not fit in at 48 px: they are 32 px.
    tight: bool,
    /// Something has been put into that row or taken out of it since it was last looked at, at this width.
    unfit: bool,
    fitted: f64,
    /// It is to be as it comes to rest, from the first frame on.
    settled: bool,
    arrivals: [Arrival; 2],
    /// When their glass is told to read the page again, and how often yet.
    tells: [(f64, u8); 2],
    /// The time events are at, in ms: what was told, or the last frame's and what has passed since.
    told: Option<f64>,
    ticked: (f64, Option<Instant>),
    /// The last frame's time, in seconds.
    now: f64,
    /// The window the slides show in when it was last looked at, and the pictures of the slides.
    sheet: Option<Rc<Sheet>>,
    taken: Option<([f64; 2], f64, usize)>,
    version: u64,
    made: Made,
    /// The size of the browser's window and its px, as of the last frame.
    screen: [f64; 2],
    dpr: f64,
    /// Something of it still moves that is no glass.
    moves: bool,
}

/// The glass of one end as a recorded draw has it, to compare its pixels: see `examples/carousel_shader.rs`.
#[doc(hidden)]
pub fn ends_from(uniforms: BendUniforms, size: [f64; 2], soft: bool) -> impl crate::scene::Own {
    let none = Sheet {
        size: [1; 2],
        scale: 1.0,
        version: 0,
        items: Vec::new(),
    };
    bend::Ends {
        sheet: Rc::new(none),
        made: Made::default(),
        sides: vec![End {
            at: [0.0; 2],
            size,
            uniforms,
        }],
        soft,
    }
}

/// The views' places after the first.
const PLAY: Id = 0;
const DOTS: Id = 1;
const PREVIOUS: Id = 2;
const NEXT: Id = 3;
const TWIN: Id = 4;

impl GlassCarousel {
    /// How many views of the engine it uses, from the first on.
    pub const VIEWS: Id = 5;

    pub fn new(id: Id, options: Options, slides: Vec<Slide>) -> Self {
        let rail = Rail::new(options.rules(), options.page, options.playing);
        Self {
            slides,
            id,
            at: [0.0; 2],
            width: 0.0,
            page: [1.0; 3],
            held_back: false,
            rail,
            glide: Glide::default(),
            places: Places::default(),
            shown: Vec::new(),
            stood: None,
            looks: None,
            handed: false,
            lead: 0.0,
            begun: false,
            until: 0.0,
            scrolled: 0.0,
            fingered: false,
            was: 0.0,
            seen: None,
            down: None,
            pressed: None,
            over: None,
            hovered: false,
            pointer: None,
            focus: None,
            ring: false,
            key: None,
            dots: Vec::new(),
            fill: Fill::default(),
            swap: None,
            swapped: options.playing,
            swaps: 0,
            tight: false,
            unfit: false,
            settled: false,
            fitted: -1.0,
            arrivals: [Arrival::new(), Arrival::new()],
            tells: [(0.0, 0); 2],
            told: None,
            ticked: (0.0, None),
            now: 0.0,
            sheet: None,
            taken: None,
            version: 0,
            made: Made::default(),
            screen: [0.0; 2],
            dpr: 1.0,
            moves: false,
            options,
        }
    }

    // ── What a program asks and tells ───────────────────────────────────────

    /// The page that is shown or on its way, 1 for the first, and how many there are.
    pub fn page(&self) -> usize {
        self.rail.page
    }
    pub fn pages(&self) -> usize {
        self.rail.count()
    }
    /// How far along the slides are, 0 to 1.
    pub fn progress(&self) -> f64 {
        self.rail.progress()
    }
    pub fn playing(&self) -> bool {
        self.rail.playing
    }
    /// It turns by itself, but something holds it: the pointer over it, a drag, a window out of sight.
    pub fn paused(&self) -> bool {
        self.rail.paused()
    }
    pub fn set_page(&mut self, page: usize) -> bool {
        let now = self.time();
        let moved = self.rail.turn(page, Reason::Call, None, now);
        self.heard(now);
        moved
    }
    /// The page before (-1) or after (1).
    pub fn step_by(&mut self, by: i32) -> bool {
        let now = self.time();
        let moved = self.rail.walk(f64::from(by.signum()), Reason::Call, now);
        self.heard(now);
        moved
    }
    pub fn play(&mut self, on: bool) {
        let now = self.time();
        self.rail.play(on, now);
    }
    /// The window is out of sight (`visibilitychange`): it does not turn by itself meanwhile.
    pub fn hide(&mut self, hidden: bool) {
        let now = self.time();
        self.rail.hold(Hold::Hidden, hidden, now);
    }

    /// What the slides show has changed: they are pictured again for the glass on the ends.
    pub fn retake(&mut self) {
        self.taken = None;
        let now = self.time();
        self.touch(now);
    }
    pub fn set_slides(&mut self, slides: Vec<Slide>) {
        self.slides = slides;
        self.retake();
    }

    /// The controls are there at once: they have been seen before.
    pub fn arrived(&mut self) {
        for a in &mut self.arrivals {
            a.stage = Stage::Done;
        }
        (self.settled, self.unfit) = (true, true);
    }

    /// The time of the events that follow, in the seconds of [`Tick::now`]. Left out, it is read from the clock.
    pub fn at_time(&mut self, now: f64) {
        self.told = Some(now * 1e3);
    }

    /// The platform's own scroller has the row at this offset (`scrollLeft`), and a finger moves it or not.
    /// [`Self::rolled_out`] once it has come to rest.
    pub fn rolled(&mut self, to: f64, finger: bool) {
        let now = self.time();
        if finger && !self.fingered {
            self.finger(true);
        }
        self.rail.rolled(to);
        self.touch(now);
        self.heard(now);
    }
    pub fn rolled_out(&mut self) {
        let now = self.time();
        self.rail.rolled_out(now);
        self.heard(now);
    }
    /// A finger comes down on the row, or leaves it.
    pub fn finger(&mut self, down: bool) {
        let now = self.time();
        if down {
            (self.fingered, self.seen) = (true, None);
            self.rail.touch(now);
        } else {
            self.rail.untouch(now);
        }
        self.heard(now);
    }
    /// How far the row is scrolled, and the most it can be.
    pub fn scroll(&self) -> [f64; 2] {
        [self.rail.scroll, self.rail.most()]
    }

    /// Its box on the page.
    pub fn rect(&self) -> Rect {
        self.places.root
    }
    pub fn window(&self) -> Rect {
        self.places.window
    }
    /// Where a control stands on this frame.
    pub fn part(&self, part: Part) -> Option<Rect> {
        let p = &self.places;
        let (at, group) = match part {
            Part::Row => return Some(p.window),
            Part::Play => (p.play?, 0),
            Part::Pill => (p.pill?, 0),
            Part::Dot(i) => (p.dots.get(i)?[0], 0),
            Part::Previous => (p.previous?, 1),
            Part::Next => (p.next?, 1),
        };
        let [x, y] = self.risen(group);
        Some(Rect::new(at.x + x, at.y + y, at.w, at.h))
    }
    /// The bar of a dot, its colour's strength, and how far it is filled.
    pub fn bar(&self, i: usize) -> Option<(Rect, f64, f64)> {
        let (at, dot) = (self.places.dots.get(i)?[1], self.dots.get(i)?);
        let [x, y] = self.risen(0);
        let bar = Rect::new(at.x + x, at.y + y, at.w, at.h);
        Some((bar, dot.tone.value(self.now), self.filled(i)))
    }
    /// A slide as it shows: its box without its scale, its scale, its opacity and how far its face is moved along.
    pub fn slide(&self, i: usize) -> Option<(Rect, f64, f64, f64)> {
        let s = self.shown.get(i)?;
        Some((self.home(i), s.scale, s.opacity, s.slid))
    }
    /// How clear the controls are as they arrive: play and the dots, or previous and next.
    pub fn clear(&self, steps: bool) -> f64 {
        self.arrivals[usize::from(steps)].shown(self.now)[1]
    }

    /// How clear a control is as it arrives (or as it is disabled); `twin`: the glass of the steps while they come.
    pub fn opacity(&self, part: Part, twin: bool, engine: &Engine) -> f64 {
        let group = self.group_of(part);
        let clear = self.arrivals[group].shown(self.now)[1];
        let budding = self.budding(group);
        let waits = !twin && budding && (group == 1 || part == Part::Play);
        let dim = self
            .view_of(part)
            .and_then(|id| engine.views.get(&id))
            .is_some_and(|v| v.disabled && !twin);
        match (waits, dim) {
            (true, _) => 0.0,
            (_, true) => clear * DISABLED,
            _ => clear,
        }
    }

    /// The first of a group buds off the second, whose glass draws both.
    fn budding(&self, group: usize) -> bool {
        let stage = self.arrivals[group].stage;
        self.written()[group].1 && matches!(stage, Stage::Waiting | Stage::Coming)
    }

    /// The droplet's element as it arrives, and the opacity, the scale and the blur of the icon in it: play's, or the
    /// first step's.
    pub fn rider(&self, steps: bool, engine: &Engine) -> Option<(Rect, [f64; 3])> {
        let group = usize::from(steps);
        if !self.budding(group) {
            return None;
        }
        let view = engine
            .views
            .get(&(self.id + if steps { TWIN } else { DOTS }))?;
        let ride = view.layer.rides().first().copied()?;
        let [_, at] = self.stands(group)?;
        let ([x, y], k) = (at.middle(), ride.size);
        let at = Rect::new(x - at.w * k / 2.0, y - at.h * k / 2.0, at.w * k, at.h * k);
        Some((at, rides(ride.out)))
    }

    /// How the play button's icon is changing (GlassSwap).
    pub fn swapping(&self, engine: &Engine) -> Group {
        let tempo = engine.tempo_of(None);
        self.swap.map_or(Group::default(), |since| {
            piece(self.now - since, tempo, engine.still).group()
        })
    }

    pub fn cursor(&self) -> Cursor {
        match (self.rail.dragging, self.over) {
            (true, _) => Cursor::Grabbing,
            (_, Some(Part::Row)) => Cursor::Grab,
            (_, Some(Part::Pill) | None) => Cursor::Default,
            _ => Cursor::Pointer,
        }
    }

    /// What the keyboard can be on, in turn.
    pub fn stops(&self) -> Vec<Part> {
        let p = &self.places;
        let dot = self.rail.page.saturating_sub(1);
        let mut all = vec![Part::Row];
        let mut add = |part, there: bool| {
            if there {
                all.push(part);
            }
        };
        match &self.options.controls {
            Controls::Written { parts, .. } => {
                for part in parts {
                    match part {
                        Part::Pill => add(Part::Dot(dot), !p.dots.is_empty()),
                        other => add(*other, true),
                    }
                }
            }
            _ => {
                add(Part::Play, p.play.is_some());
                add(Part::Dot(dot), !p.dots.is_empty());
                add(Part::Previous, p.previous.is_some());
                add(Part::Next, p.next.is_some());
            }
        }
        all
    }

    /// The keyboard's focus comes to one of them, or leaves the carousel. `ring`: it came by the keyboard, and shows.
    pub fn focus(&mut self, on: Option<Part>, ring: bool, engine: &mut Engine) {
        let now = self.time();
        if self.focus.is_none() && on.is_some() && ring && self.rail.playing {
            self.rail.play(false, now);
        }
        if on != self.focus {
            engine.blur();
            self.key = None;
        }
        (self.focus, self.ring) = (on, on.is_some() && ring);
    }
    pub fn focused(&self) -> Option<Part> {
        self.focus
    }

    // ── Time ────────────────────────────────────────────────────────────────

    fn time(&self) -> f64 {
        self.told.unwrap_or_else(|| {
            self.ticked.0
                + self
                    .ticked
                    .1
                    .map_or(0.0, |t| t.elapsed().as_secs_f64() * 1e3)
        })
    }

    /// The slides moved, or may be about to: they are read for a while.
    fn touch(&mut self, now: f64) {
        self.until = now + WATCH;
        if !self.rail.queue.contains(&Job::Look) {
            self.rail.queue.push(Job::Look);
        }
    }

    /// The row has written where it is: the slides are read at once, in the same frame.
    fn heard(&mut self, now: f64) {
        if std::mem::take(&mut self.rail.marked) {
            self.place(now);
            self.touch(now);
        }
    }

    // ── The slides ──────────────────────────────────────────────────────────

    /// Along the way the slides go, and across it.
    fn ways(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        if self.options.vertical {
            [y, x]
        } else {
            [x, y]
        }
    }

    /// Slide `i`'s box on the page.
    fn home(&self, i: usize) -> Rect {
        let (w, size) = (self.places.window, self.places.slide);
        let along = self.rail.slide(i);
        if self.options.vertical {
            Rect::new(w.x, w.y + along, w.w, size)
        } else {
            Rect::new(w.x + along, w.y, size, w.h)
        }
    }

    /// Where every slide is, in steps from the middle of the window (0: in the middle, 1: one slide on), and the scale
    /// and the dimness that gives.
    fn place(&mut self, now: f64) {
        let count = self.rail.lie().count;
        let window = self.places.window;
        let [long, _] = self.ways([window.w, window.h]);
        if count == 0 || long <= 0.0 {
            return;
        }
        let (size, middle) = (self.places.slide, long / 2.0);
        let offs: Vec<f64> = (0..count)
            .map(|i| self.rail.slide(i) + size / 2.0 - middle)
            .collect();
        let sprung = !self.options.drag_free && !self.rail.snapping;
        let by = self.glide.go(
            offs.clone(),
            self.rail.page - 1,
            self.rail.dragging,
            sprung,
            now,
        );
        let step = size + self.options.gap;
        let last = (self.rail.first() + count - 1) % count;
        self.shown = offs
            .iter()
            .enumerate()
            .map(|(i, off)| {
                let far = ((off + by) / if step == 0.0 { 1.0 } else { step })
                    .abs()
                    .min(1.0);
                let (scale, opacity) = (1.0 - (1.0 - SCALE) * far, 1.0 - (1.0 - DIM) * far);
                let mut at = self.home(i);
                (at.x, at.y) = (at.x - window.x, at.y - window.y);
                if self.options.vertical {
                    at.y += by;
                } else {
                    at.x += by;
                }
                Shown {
                    bent: Bent { at, scale, opacity },
                    scale: fixed(scale, 4),
                    opacity: fixed(opacity, 4),
                    slid: fixed(by, 2),
                }
            })
            .collect();
        let face = self.shown[last];
        self.rail.past = face.slid - size * (1.0 - face.scale) / 2.0;
        // Under a finger the browser scrolls first, and what is read here is a frame old when the glass shows it: the
        // glass draws the slides where they will be by then. (Not a jump: a loop's slides taking turns.)
        let at = self.rail.scroll;
        let (went, span) = match self.seen {
            Some(seen) if self.fingered => (at - self.was, now - seen),
            _ => (0.0, 0.0),
        };
        self.lead = if went != 0.0 && span > 0.0 && span < 100.0 && went.abs() < 160.0 {
            -(went / span) * span.min(1000.0 / 60.0) * LEAD
        } else {
            0.0
        };
        (self.was, self.seen) = (at, Some(now));
    }

    /// Every slide's box on the page, and what its face wears.
    fn stand_now(&self) -> Vec<(Rect, Shown)> {
        let all = self.shown.iter().enumerate();
        all.map(|(i, shown)| (self.home(i), *shown)).collect()
    }

    /// The kit's own frame.
    fn look(&mut self, now: f64) {
        self.place(now);
        if now < self.until || self.glide.goes() {
            self.rail.queue.push(Job::Look);
        } else {
            self.fingered = false;
        }
    }

    // ── The glass on the ends ───────────────────────────────────────────────

    /// The page blurs the ends itself.
    fn blurs(&self) -> bool {
        self.screen[0] >= WIDE
    }

    fn root_size(&self) -> [f64; 2] {
        [self.places.root.w, self.places.root.h]
    }

    /// The box that the ends' blur, their glass and their fade lie in: the window and a little room at its sides.
    pub fn frame(&self) -> Rect {
        let w = self.places.window;
        let room = self.room(self.cut().as_ref());
        if self.options.vertical {
            Rect::new(w.x - room, w.y, w.w + 2.0 * room, w.h)
        } else {
            Rect::new(w.x, w.y - room, w.w, w.h + 2.0 * room)
        }
    }

    /// How the glass lies on the window, if there is any.
    fn cut(&self) -> Option<Cut> {
        let o = &self.options;
        let soft = o
            .fade
            .as_ref()
            .filter(|f| o.soft && f.blur > 0.0 && !self.blurs())
            .map(|f| Soft {
                blur: f.blur,
                edge: (f.edge)(self.root_size()),
            });
        if (o.bend.is_none() && soft.is_none()) || self.shown.is_empty() {
            return None;
        }
        let w = self.places.window;
        // (The first slide's length is measured where it is on the screen, in numbers of 24 binary digits. While the row
        // is pulled past its end that may be a hair more than it is, and there is a px less room for the glass.)
        let [base, _] = self.ways([w.x, w.y]);
        let (base, pull) = (base as f32, self.rail.pulled());
        let from = self.rail.slide(0) - pull + f64::from(pull as f32);
        let to = base + (from + self.places.slide) as f32;
        let long = f64::from(to - (base + from as f32));
        cut(self.ways([w.w, w.h]), long, o.bend, soft, self.dpr)
    }

    /// The room the frame keeps above and below the window for the glass and the blur (beside it in a column).
    fn room(&self, cut: Option<&Cut>) -> f64 {
        let pad = match (self.options.bend, cut) {
            (None, _) if self.options.fade.is_none() => return 0.0,
            (Some(_), Some(c)) => c.tall,
            _ => 16.0,
        };
        match &self.options.fade {
            Some(f) if f.blur > 0.0 => pad.max((f.blur * 2.5).ceil()),
            _ => pad,
        }
    }

    /// The parameters of the glass on both ends as this frame draws it: for each the top left of its canvas on the page,
    /// its size in px of its own, and what its shader is handed.
    pub fn ends(&self) -> Option<[End; 2]> {
        let cut = self.cut()?;
        let (w, upright) = (self.places.window, self.options.vertical);
        let atlas = cut.atlas(self.face(), self.shown.len());
        let slides: Vec<Bent> = self
            .shown
            .iter()
            .map(|s| {
                let mut b = s.bent;
                if upright {
                    b.at.y += self.lead;
                } else {
                    b.at.x += self.lead;
                }
                b
            })
            .collect();
        let inside = Rect::new(0.0, 0.0, w.w, w.h);
        Some([false, true].map(|second| {
            let (size, at) = cut.canvas(second, upright);
            End {
                at: [w.x + at[0], w.y + at[1]],
                size,
                uniforms: cut.uniforms(second, upright, inside, &atlas, &slides),
            }
        }))
    }

    /// A slide's size.
    fn face(&self) -> [f64; 2] {
        let (w, size) = (self.places.window, self.places.slide);
        if self.options.vertical {
            [w.w, size]
        } else {
            [size, w.h]
        }
    }

    /// Pictures the slides for the glass, if they are not as they were.
    fn picture(&mut self) {
        let Some(cut) = self.cut() else {
            (self.sheet, self.taken) = (None, None);
            return;
        };
        let (face, count) = (self.face(), self.shown.len());
        let now = (face, self.dpr, count);
        if self.taken == Some(now) && self.sheet.is_some() {
            return;
        }
        self.version += 1;
        let atlas = cut.atlas(face, count);
        let sheet = cut.sheet(&atlas, count, self.version, |i, scene| {
            if let Some(slide) = self.slides.get(i) {
                (slide.paint)(face, scene);
            }
        });
        (self.sheet, self.taken) = (Some(Rc::new(sheet)), Some(now));
    }

    // ── Layout ──────────────────────────────────────────────────────────────

    /// What the kit or the program puts into the controls, in their two groups, and whether each of them buds.
    fn written(&self) -> [(Vec<Part>, bool); 2] {
        match &self.options.controls {
            Controls::None => [(vec![], false), (vec![], false)],
            Controls::Kit => {
                let mut first = vec![Part::Pill];
                if self.options.rotates() {
                    first.insert(0, Part::Play);
                }
                let buds = first.len() == 2;
                [(first, buds), (vec![Part::Previous, Part::Next], true)]
            }
            Controls::Written { parts, .. } => {
                let buds = parts.windows(2).any(|w| w == [Part::Play, Part::Pill]);
                [(parts.clone(), buds), (vec![], false)]
            }
        }
    }

    /// The controls' own group of this part.
    fn group_of(&self, part: Part) -> usize {
        match (&self.options.controls, part) {
            (Controls::Kit, Part::Previous | Part::Next) => 1,
            _ => 0,
        }
    }

    /// So little room that the controls stand closer (`@max-[340px]`, which is under it, and `max-height: 340px`).
    fn short(&self) -> bool {
        if self.options.vertical {
            self.options.height <= 340.0
        } else {
            self.width < 340.0
        }
    }

    /// Lays out what does not hang on the dots: the window and the slides.
    fn lay_slides(&mut self, now: f64) {
        let o = &self.options;
        let mut p = Places::default();
        let has = o.controls != Controls::None;
        // (The room at the ends comes of the size that is asked for, not of the one that is laid out.)
        let asked;
        if o.vertical {
            p.root = Rect::new(self.at[0], self.at[1], self.width, o.height);
            p.small = self.small();
            let column = if p.small { 32.0 } else { 48.0 } + APART;
            let (left, right) = match &o.controls {
                Controls::None => (0.0, 0.0),
                Controls::Kit => (column, column),
                Controls::Written { before, .. } => {
                    if *before {
                        (column, 0.0)
                    } else {
                        (0.0, column)
                    }
                }
            };
            p.window = Rect::new(
                p.root.x + left,
                p.root.y,
                (self.width - left - right).max(0.0),
                o.height,
            );
            asked = (o.slide)([self.width, o.height]);
        } else {
            asked = (o.slide)([self.width, self.screen[1]]);
            p.slide = laid(asked).max(0.0);
            let tall = self
                .slides
                .iter()
                .map(|s| (s.tall)(p.slide))
                .fold(0.0, f64::max);
            p.window = Rect::new(self.at[0], self.at[1], self.width, tall);
            p.small = self.small();
            let below = if has {
                APART + if p.small { 32.0 } else { 48.0 }
            } else {
                0.0
            };
            p.root = Rect::new(self.at[0], self.at[1], self.width, tall + below);
        }
        p.slide = laid(asked).max(0.0);
        let [long, _] = self.ways([p.window.w, p.window.h]);
        let [whole, _] = self.ways([p.root.w, p.root.h]);
        let resized = [p.window.w, p.window.h] != [self.places.window.w, self.places.window.h];
        let moved = [p.window.x, p.window.y] != [self.places.window.x, self.places.window.y];
        let lie = Lie {
            count: self.slides.len(),
            room: laid((whole - asked) / 2.0).max(0.0),
            size: p.slide,
            gap: self.options.gap,
            view: long.round(),
        };
        self.places = Places {
            dots: std::mem::take(&mut self.places.dots),
            ..p
        };
        self.rail.lay(lie, now);
        if (resized || moved) && self.begun {
            self.touch(now);
        }
    }

    /// Whether the row of controls fits in at 48 px (`Fit`). The page asks as the row is laid out, when the carousel's
    /// width changes, and when anything is put into the row or taken out: the two that arrive, a dot, the icon of the
    /// play button. It reads the row with its dots as long as they are at that moment, on their way to the length they
    /// have at 48 px: so a row that is a little too long for 48 px may be found to fit once its dots are small.
    fn fit(&mut self, now: f64, still: bool) {
        (self.unfit, self.fitted) = (false, self.width.round());
        self.tight = false;
        if self.options.vertical || self.options.controls == Controls::None {
            return;
        }
        self.size_dots(now, still);
        let short = self.short();
        let sizes = Sizes::of(false, short, false, self.options.dots.border());
        let dots: Vec<f64> = self.dots.iter().map(|d| d.now(now)).collect();
        let needs = self.content(&sizes, &dots);
        let slide = laid((self.options.slide)([self.width, self.screen[1]])).max(0.0);
        let least = Self::least(slide, self.width, short);
        self.tight = needs.max(least).round() > self.fitted + 0.5;
    }

    /// Whether the controls are 32 px.
    fn small(&self) -> bool {
        if self.options.vertical {
            self.options.height <= 420.0 || self.width <= 340.0
        } else {
            self.tight
        }
    }
    /// The row is no narrower than the slide in the middle (a little more in a narrow carousel).
    fn least(slide: f64, width: f64, short: bool) -> f64 {
        if short {
            (slide + 16.0).min(width)
        } else {
            slide
        }
    }

    /// How long a control is.
    fn long(part: Part, sizes: &Sizes, dots: &[f64]) -> f64 {
        match part {
            Part::Pill => sizes.long(dots),
            _ => sizes.disc,
        }
    }

    /// The controls side by side, with the space between two.
    fn content(&self, sizes: &Sizes, dots: &[f64]) -> f64 {
        let all = self.written();
        let parts = all.iter().flat_map(|(parts, _)| parts);
        let long: f64 = parts.map(|p| Self::long(*p, sizes, dots) + sizes.gap).sum();
        (long - sizes.gap).max(0.0)
    }

    /// Lays out the controls, their dots as long as they are on this frame.
    fn lay_controls(&mut self) {
        let dots: Vec<f64> = self.dots.iter().map(|d| d.now(self.now)).collect();
        let vertical = self.options.vertical;
        let (root, window) = (self.places.root, self.places.window);
        let short = self.short();
        let sizes = Sizes::of(
            self.places.small,
            short,
            vertical,
            self.options.dots.border(),
        );
        let groups = self.written().map(|(parts, _)| parts);
        let whole = |parts: &[Part]| {
            parts
                .iter()
                .map(|p| Self::long(*p, &sizes, &dots) + sizes.gap)
                .sum::<f64>()
                - sizes.gap
        };
        let p = &mut self.places;
        (p.play, p.previous, p.next, p.pill, p.groups) = (None, None, None, None, [None; 2]);
        p.dots.clear();
        // Where each group begins along the way its parts stand in, and across it.
        let starts: [[f64; 2]; 2] = if vertical {
            let aside = |i: usize| match &self.options.controls {
                Controls::Written { before: false, .. } => window.x + window.w + APART,
                _ if i == 1 => window.x + window.w + APART,
                _ => root.x,
            };
            [0, 1].map(|i| [laid(root.y + (root.h - whole(&groups[i])) / 2.0), aside(i)])
        } else {
            let y = window.y + window.h + APART;
            let content = groups
                .iter()
                .filter(|g| !g.is_empty())
                .map(|g| whole(g) + sizes.gap)
                .sum::<f64>()
                - sizes.gap;
            let least = Self::least(p.slide, root.w, short);
            let row = content.max(least).min(root.w);
            let x = laid(root.x + (root.w - row) / 2.0);
            let middle = matches!(
                self.options.controls,
                Controls::Written { middle: true, .. }
            );
            let first = if middle {
                laid(x + (row - content) / 2.0)
            } else {
                x
            };
            let second = (x + row - whole(&groups[1])).max(first + whole(&groups[0]) + sizes.gap);
            [[first, y], [second, y]]
        };
        let turned = |long: f64, across: f64, l: f64, a: f64| {
            if vertical {
                Rect::new(across, long, a, l)
            } else {
                Rect::new(long, across, l, a)
            }
        };
        for (i, parts) in groups.iter().enumerate() {
            if parts.is_empty() {
                continue;
            }
            let [mut at, across] = starts[i];
            p.groups[i] = Some(turned(at, across, whole(parts), sizes.disc));
            for part in parts {
                let long = Self::long(*part, &sizes, &dots);
                let here = Some(turned(at, across, long, sizes.disc));
                match part {
                    Part::Play => p.play = here,
                    Part::Previous => p.previous = here,
                    Part::Next => p.next = here,
                    _ => {
                        p.pill = here;
                        let mut x = at + sizes.border + sizes.pill;
                        for dot in &dots {
                            let button = dot + 2.0 * sizes.dot;
                            let thick = sizes.across();
                            p.dots.push([
                                turned(x, across, button, sizes.disc),
                                turned(
                                    x + sizes.dot,
                                    across + (sizes.disc - thick) / 2.0,
                                    *dot,
                                    thick,
                                ),
                            ]);
                            x += button;
                        }
                    }
                }
                at += long + sizes.gap;
            }
        }
    }

    /// How far a group of the controls is from its place as it arrives.
    fn risen(&self, group: usize) -> [f64; 2] {
        [0.0, self.arrivals[group].shown(self.now)[0]]
    }

    // ── The dots ────────────────────────────────────────────────────────────

    fn current(&self, i: usize) -> bool {
        i + 1 == self.rail.page
    }

    /// How far a dot is filled.
    fn filled(&self, i: usize) -> f64 {
        if !self.current(i) {
            0.0
        } else if self.fill.of == Some(i) {
            unit(self.fill.time / (self.rail.rules.interval / 1e3).max(1e-6))
        } else {
            1.0
        }
    }

    /// What the dots' styles ask for, from `now` (seconds) on. The page works its styles out once a frame; a script that
    /// reads them between two frames has it done at once, and a transition then begins there: a recorder does that.
    #[doc(hidden)]
    pub fn restyle(&mut self, now: f64, still: bool) {
        // (The icon of the play button changes as every glass button's does.)
        if self.swapped != self.rail.playing {
            (self.swapped, self.swap) = (self.rail.playing, Some(now));
            self.swaps = self.swaps.wrapping_add(1);
            self.unfit = true;
        }
        let count = self.rail.count();
        if count != self.dots.len() {
            self.unfit = true;
            self.dots.truncate(count);
            let [dot, bar] = Sizes::bar(self.options.vertical && self.small());
            for i in self.dots.len()..count {
                let long = if i + 1 == self.rail.page { bar } else { dot };
                self.dots.push(Dot {
                    long: Transition::at(long),
                    tone: Transition::at(TONES[0]),
                });
            }
        }
        if self.unfit || self.fitted != self.width.round() {
            self.fit(now, still);
            if std::mem::take(&mut self.settled) && self.tight {
                // (As after the two that arrive have gone.)
                let page = self.rail.page;
                let [dot, bar] = Sizes::bar(true);
                for (i, d) in self.dots.iter_mut().enumerate() {
                    d.long = Transition::at(if i + 1 == page { bar } else { dot });
                }
                self.fit(now, still);
            }
        }
        self.size_dots(now, still);
        let over = match self.over {
            Some(Part::Dot(i)) => Some(i),
            _ => None,
        };
        for (i, d) in self.dots.iter_mut().enumerate() {
            let tone = TONES[usize::from(over == Some(i))];
            d.tone.go(tone, now, TONE.0, TONE.1);
        }
        let of = (self.rail.playing && !still).then(|| self.rail.page.saturating_sub(1));
        if of != self.fill.of {
            self.fill = Fill {
                of,
                ..Fill::default()
            };
        } else if self.fill.runs {
            self.fill.time += now - self.fill.until;
        }
        self.fill.until = now;
        self.fill.runs = of.is_some() && !self.rail.paused();
    }

    /// Every dot on its way to the length its style says.
    fn size_dots(&mut self, now: f64, still: bool) {
        let ([dot, bar], page) = (Sizes::bar(self.small()), self.rail.page);
        for (i, d) in self.dots.iter_mut().enumerate() {
            let time = if still { 0.0 } else { MORPH.0 };
            let long = if i + 1 == page { bar } else { dot };
            d.long.go(long, now, time, MORPH.1);
        }
    }
    /// The dots on this frame. True while one changes.
    fn step_dots(&mut self, tick: Tick) -> bool {
        self.restyle(tick.now, tick.still);
        let now = tick.now;
        let mut moving = self.dots.iter();
        let moving = moving.any(|d| d.long.moving(now) || d.tone.moving(now));
        moving || self.fill.runs
    }

    // ── The glass of the controls ───────────────────────────────────────────

    fn make(&self, glass: &Glass, part: Option<Part>) -> Make {
        // (A button is `hybrid` unless it has a tint of its own; the pill, and what the steps arrive in, are bare glass:
        // `liquid`.)
        let bare = part.is_none();
        let surface = glass.surface.or(self.options.surface);
        let made = Glass {
            surface: surface.or(bare.then_some(Surface::Liquid)),
            ..*glass
        };
        Make {
            swell: !bare,
            ..made.make(!bare && self.over == part)
        }
    }
    /// Hands the glass of every control its place.
    fn dress(&mut self, engine: &mut Engine) {
        let p = &self.places;
        let o = &self.options;
        let second = self.group_of(Part::Next);
        let side = if o.vertical {
            Side::Above
        } else {
            Side::Beside
        };
        let drops = |group: usize| {
            let a = &self.arrivals[group];
            if !self.budding(group) {
                Drops::None
            } else if a.told {
                Drops::Apart
            } else {
                Drops::Merged
            }
        };
        let steps = drops(1);
        let stands = [0, 1].map(|i| self.arrivals[i].stand);
        let twin = p.groups[1]
            .zip(stands[1])
            .filter(|_| steps != Drops::None)
            .map(|(g, s)| Rect::new(g.x + s.body.x, g.y + s.body.y, s.body.w, s.body.h));
        let parts = [
            (PLAY, p.play, 0, self.make(&o.play, Some(Part::Play))),
            (DOTS, p.pill, 0, self.make(&o.dots, None)),
            (
                PREVIOUS,
                p.previous,
                second,
                self.make(&o.previous, Some(Part::Previous)),
            ),
            (NEXT, p.next, second, self.make(&o.next, Some(Part::Next))),
            (TWIN, twin, 1, self.make(&Glass::default(), None)),
        ];
        for (k, at, group, mut make) in parts {
            let id = self.id + k;
            let Some(at) = at else {
                engine.views.remove(&id);
                continue;
            };
            // (A pill that stands up is shaded as the 48 px buttons beside it are.)
            if k == DOTS && o.vertical {
                make.rest_height = Some(at.w);
            }
            let [x, y] = self.risen(group);
            let host = Rect::new(at.x + x, at.y + y, at.w, at.h);
            let view = engine
                .views
                .entry(id)
                .or_insert_with(|| View::new(make.clone()));
            view.pull = make.swell;
            view.make = make;
            view.visible = true;
            view.through = k == TWIN;
            view.blind = true;
            view.disabled = match k {
                PREVIOUS => !self.rail.can(-1.0),
                NEXT => !self.rail.can(1.0),
                _ => false,
            };
            // (Beside a column the upper of two lies over the lower one's shadow: `z-[1]`.)
            view.stack = i32::from(o.vertical && matches!(k, PLAY | PREVIOUS));
            let whole = Host::of(host, [PILL; 4], self.page);
            view.host = Some(whole);
            // (The pill grows and shrinks with its dots, by their transitions. Controls that become small are another class of
            // theirs, which their glass is told at once.)
            let thick = |w: Option<f64>, h: Option<f64>| w.zip(h).map(|(w, h)| w.min(h));
            let size = (Some(at.w), Some(at.h));
            if thick(view.wide, view.tall) != thick(size.0, size.1) {
                view.again();
            }
            (view.wide, view.tall) = size;
            view.late = true;
            let layer = &mut view.layer;
            layer.side = side;
            let (is, stand, border) = match k {
                DOTS => (drops(0), stands[0], o.dots.border()),
                TWIN => (steps, stands[1], 0.0),
                _ => (Drops::None, None, 0.0),
            };
            layer.drops = is;
            layer.buds = stand
                .filter(|_| is != Drops::None)
                .map(|s| s.bud(whole.w, whole.h, border))
                .into_iter()
                .collect();
        }
    }

    /// The glass of these controls reads the page again.
    fn reread(&self, group: usize, engine: &mut Engine) {
        let parts = [
            (PLAY, Part::Play),
            (DOTS, Part::Pill),
            (PREVIOUS, Part::Previous),
            (NEXT, Part::Next),
            (TWIN, Part::Next),
        ];
        for (k, part) in parts {
            if self.group_of(part) != group {
                continue;
            }
            if let Some(v) = engine.views.get_mut(&(self.id + k)) {
                v.read = v.read.wrapping_add(1);
            }
        }
    }

    /// What is written as the page is laid out anew, at the end of the frame on which the droplet begins to part. The
    /// buttons are read where that frame has put them, swollen if the pointer is on them.
    fn part_ways(&mut self, engine: &mut Engine) {
        for i in 0..2 {
            let a = &self.arrivals[i];
            if a.stage != Stage::Coming || a.told || !a.parted {
                continue;
            }
            self.arrivals[i].told = true;
            let p = &self.places;
            let (body, drop) = if i == 0 {
                (p.pill.map(|r| (r, None)), p.play.map(|r| (r, PLAY)))
            } else {
                (
                    p.next.map(|r| (r, Some(NEXT))),
                    p.previous.map(|r| (r, PREVIOUS)),
                )
            };
            let (Some((body, its)), Some((drop, k)), Some(group)) = (body, drop, p.groups[i])
            else {
                continue;
            };
            let now = |r: Rect, k: Id| match engine.views.get(&(self.id + k)) {
                Some(view) => {
                    let (c, [x, y]) = (view.carried(), r.middle());
                    let (w, h) = (r.w * c.sx, r.h * c.sy);
                    Rect::new(x + c.x - w / 2.0, y + c.y - h / 2.0, w, h)
                }
                None => r,
            };
            let body = its.map_or(body, |k| now(body, k));
            let stand = Stand::of([group.x, group.y], body, now(drop, k));
            let was = self.stands(i);
            self.arrivals[i].stand = Some(stand);
            if let Some(v) = engine.views.get_mut(&(self.id + [DOTS, TWIN][i])) {
                v.read = v.read.wrapping_add(1);
            }
            // (The glass of this frame was drawn for the old box, and lies in the new one as it lay in that.)
            let view = engine.views.get_mut(&(self.id + TWIN)).filter(|_| i == 1);
            if let (Some([a, _]), Some([b, _]), Some(m)) =
                (was, self.stands(i), view.and_then(|v| v.lens.as_mut()))
            {
                m.aside = [m.aside[0] + b.x - a.x, m.aside[1] + b.y - a.y];
            }
        }
    }

    /// The boxes as the controls are first laid out: at 48 px, as a row only then is measured for a smaller size (`Fit`).
    fn stand(&mut self) {
        let vertical = self.options.vertical;
        let sizes = Sizes::of(
            vertical && self.places.small,
            self.short(),
            vertical,
            self.options.dots.border(),
        );
        let (d, next) = (sizes.disc, sizes.disc + sizes.gap);
        let to = |k: f64| if vertical { [0.0, k] } else { [k, 0.0] };
        for a in self.arrivals.iter_mut().filter(|a| a.stand.is_none()) {
            let [x, y] = to(next);
            let [bx, by] = to(-next);
            a.stand = Some(Stand {
                body: Rect::new(x, y, d, d),
                drop: Rect::new(bx, by, d, d),
            });
        }
    }

    /// Where the body of a group's glass and its droplet's element are on the page while the group arrives.
    fn stands(&self, group: usize) -> Option<[Rect; 2]> {
        let (p, s) = (&self.places, self.arrivals[group].stand?);
        let [x, y] = self.risen(group);
        let body = if group == 0 {
            p.pill?
        } else {
            let g = p.groups[1]?;
            Rect::new(g.x + s.body.x, g.y + s.body.y, s.body.w, s.body.h)
        };
        let body = Rect::new(body.x + x, body.y + y, body.w, body.h);
        let d = s.drop;
        Some([body, Rect::new(body.x + d.x, body.y + d.y, d.w, d.h)])
    }

    /// The box of the glass that the last two arrive in.
    #[doc(hidden)]
    pub fn twin(&self) -> Option<Rect> {
        self.stands(1).map(|[body, _]| body)
    }

    // ── The pointer and the keys ────────────────────────────────────────────

    /// What is at this point of the page, the upper first.
    fn part_at(&self, at: [f64; 2], engine: &Engine) -> Option<Part> {
        let on = |part: Part, k: Id| {
            let view = engine.views.get(&(self.id + k))?;
            view.hit(at).then_some(part)
        };
        let dots = (0..self.places.dots.len()).map(Part::Dot).find(|d| {
            self.part(*d)
                .is_some_and(|r| r.hit(&[PILL; 4], &Matrix::default(), at))
        });
        on(Part::Play, PLAY)
            .or_else(|| on(Part::Previous, PREVIOUS))
            .or_else(|| on(Part::Next, NEXT))
            .or(dots)
            .or_else(|| on(Part::Pill, DOTS))
            .or_else(|| self.in_window(at).then_some(Part::Row))
    }

    fn in_window(&self, at: [f64; 2]) -> bool {
        let corners = [self.options.corners; 4];
        self.places.window.hit(&corners, &Matrix::default(), at)
    }

    fn view_of(&self, part: Part) -> Option<Id> {
        Some(
            self.id
                + match part {
                    Part::Row => return None,
                    Part::Play => PLAY,
                    Part::Dot(_) | Part::Pill => DOTS,
                    Part::Previous => PREVIOUS,
                    Part::Next => NEXT,
                },
        )
    }

    fn hover(&mut self, at: Option<[f64; 2]>, engine: &mut Engine, now: f64) -> bool {
        self.pointer = at;
        // (Dragged, the row has the pointer wherever it is.)
        let over = match at {
            _ if self.rail.dragging => Some(Part::Row),
            Some(at) => self.part_at(at, engine),
            None => None,
        };
        let inside = self.rail.dragging || at.is_some_and(|at| self.places.root.has(at));
        if inside != self.hovered {
            self.hovered = inside;
            self.rail.hold(Hold::Hover, inside, now);
        }
        if over == self.over {
            return false;
        }
        let (was, is) = (
            self.over.and_then(|p| self.view_of(p)),
            over.and_then(|p| self.view_of(p)),
        );
        self.over = over;
        if was != is {
            if let Some(id) = was {
                engine.leave(id);
            }
            if let Some(id) = is {
                engine.enter(id);
            }
        }
        true
    }

    fn click(&mut self, part: Part, now: f64) {
        match part {
            Part::Play => {
                let on = !self.rail.playing;
                self.rail.play(on, now);
            }
            Part::Dot(i) => {
                self.rail.turn(i + 1, Reason::Dot, None, now);
            }
            Part::Previous => {
                self.rail.walk(-1.0, Reason::Previous, now);
            }
            Part::Next => {
                self.rail.walk(1.0, Reason::Next, now);
            }
            Part::Row | Part::Pill => {}
        }
    }

    /// A tap on a neighbour brings it to the middle.
    fn tap(&mut self, at: [f64; 2], now: f64) {
        let Some(from) = self.down.take() else {
            return;
        };
        if (at[0] - from[0]).hypot(at[1] - from[1]) > SLOP {
            return;
        }
        let ([along, _], shift) = (self.ways(at), self.glide.shift);
        let hit = (0..self.rail.lie().count).find(|i| {
            let r = self.home(*i);
            let [start, _] = self.ways([r.x, r.y]);
            (start + shift..=start + shift + self.places.slide).contains(&along)
        });
        if let Some(i) = hit.filter(|i| i + 1 != self.rail.page) {
            self.rail.turn(i + 1, Reason::Call, None, now);
        }
    }

    /// A key that goes through the pages: forward or back by one, or to an end.
    fn way(&self, key: Key, any: bool) -> Option<Result<f64, bool>> {
        let (v, h) = (self.options.vertical || any, !self.options.vertical || any);
        Some(match key {
            Key::Down if v => Ok(1.0),
            Key::Up if v => Ok(-1.0),
            Key::Right if h => Ok(1.0),
            Key::Left if h => Ok(-1.0),
            Key::Home => Err(false),
            Key::End => Err(true),
            _ => return None,
        })
    }

    fn keyed(&mut self, key: Key, down: bool, shift: bool, engine: &mut Engine, now: f64) -> bool {
        let Some(on) = self.focus else {
            return false;
        };
        if down && !shift {
            let way = match on {
                Part::Row => self.way(key, false),
                Part::Dot(_) => self.way(key, true),
                _ => None,
            };
            if let Some(way) = way {
                self.ring = true;
                let count = self.rail.count();
                match (on, way) {
                    (_, _) if count == 0 => {}
                    // The dots are one stop: the arrows go from one to the next, round the ends, and choose it.
                    (Part::Dot(i), way) => {
                        let to = match way {
                            Ok(by) => (i as i64 + by as i64).rem_euclid(count as i64) as usize,
                            Err(end) => {
                                if end {
                                    count - 1
                                } else {
                                    0
                                }
                            }
                        };
                        if to != i {
                            self.focus = Some(Part::Dot(to));
                            self.rail.turn(to + 1, Reason::Keys, None, now);
                        }
                    }
                    (_, Ok(by)) => {
                        if !self.rail.walk(by, Reason::Keys, now) {
                            // (At an end: nothing to go to, but the carousel stops turning by itself.)
                            self.rail.turn(self.rail.page, Reason::Keys, None, now);
                        }
                    }
                    (_, Err(end)) => {
                        let to = if end { count } else { 1 };
                        self.rail.turn(to, Reason::Keys, None, now);
                    }
                }
                return true;
            }
        }
        if !matches!(key, Key::Enter | Key::Space) {
            return false;
        }
        let Some(id) = self.view_of(on) else {
            return false;
        };
        let again = down && self.key == Some(key);
        if !again {
            match (on, self.part(on)) {
                (Part::Dot(_), Some(r)) => engine.key_on(id, r.middle(), [r.w, r.h], down),
                _ => engine.key(id, down),
            }
        }
        let click = match key {
            Key::Enter => down,
            _ => !down && self.key == Some(key),
        };
        self.key = down.then_some(key);
        if click {
            self.click(on, now);
        }
        true
    }

    /// A wheel over the row scrolls it, along its way only. From there it comes to rest at a slide.
    fn wheeled(&mut self, [x, y]: [f64; 2], now: f64) -> bool {
        let by = if self.options.vertical { y } else { x };
        if by == 0.0 || self.rail.dragging || !self.options.drag {
            return false;
        }
        self.rail.wheeled(by, now);
        self.touch(now);
        true
    }
}

impl Component for GlassCarousel {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        let now = self.time();
        self.handed |= !matches!(event, Event::Key { .. });
        let wanted = match *event {
            Event::Move(at) => {
                engine.pointer(at);
                let along = self.ways(at);
                self.rail.drag(along, now);
                self.heard(now);
                self.hover(Some(at), engine, now);
                if self.pressed == Some(Part::Row) {
                    self.touch(now);
                }
                true
            }
            Event::Gone => {
                engine.pointer_gone();
                self.hover(None, engine, now);
                true
            }
            Event::Down(at) => {
                engine.pointer(at);
                self.hover(Some(at), engine, now);
                let on = self.over;
                self.pressed = on;
                match on {
                    Some(Part::Row) => {
                        self.down = Some(at);
                        self.glide.pressed = true;
                        self.touch(now);
                        let ways = self.ways(at);
                        self.rail.press(ways, now);
                    }
                    Some(part) => {
                        let size = match part {
                            Part::Dot(_) => self.part(part).map(|r| [r.w, r.h]),
                            _ => None,
                        };
                        if let Some(id) = self.view_of(part) {
                            engine.down(id, at, size);
                        }
                    }
                    None => engine.miss(at),
                }
                // (A press puts the focus where it lands, without its ring.)
                let on = on.filter(|p| *p != Part::Pill);
                if on != self.focus && (on.is_some() || self.focus.is_some()) {
                    engine.blur();
                    (self.focus, self.key) = (on, None);
                }
                self.ring = false;
                self.pressed.is_some()
            }
            Event::Up(at) => {
                let dragged = self.rail.release(false, now);
                self.heard(now);
                self.glide.pressed = false;
                self.touch(now);
                engine.up();
                let pressed = self.pressed.take();
                let over = self.part_at(at, engine);
                match pressed {
                    Some(Part::Row) if dragged => self.down = None,
                    Some(Part::Row) if over == Some(Part::Row) => self.tap(at, now),
                    Some(part) if over == pressed => self.click(part, now),
                    _ => self.down = None,
                }
                self.hover(Some(at), engine, now);
                true
            }
            Event::Wheel(at, by) => {
                let on = self.in_window(at);
                on && self.wheeled(by, now)
            }
            Event::Key { key, down, shift } => self.keyed(key, down, shift, engine, now),
            Event::Text(_) => false,
        };
        self.heard(now);
        wanted
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let now = tick.now * 1e3;
        self.now = tick.now;
        self.ticked = (
            now,
            self.ticked
                .1
                .map(|_| Instant::now())
                .or(Some(Instant::now())),
        );
        self.told = None;
        (self.screen, self.dpr) = (engine.window, engine.dpr);
        self.rail.still = tick.still;
        self.rail.rules = self.options.rules();
        let small = self.places.small;
        self.lay_slides(now);
        if !self.begun {
            self.begun = true;
            self.rail.begin(now);
            self.scrolled = self.rail.scroll;
            self.place(now);
            self.touch(now);
        }
        // What waited for its time, what scrolled, then what waited for this frame, in the order it was asked for.
        let seen = {
            let (r, [w, h]) = (self.places.root, self.screen);
            r.x < w && r.y < h && r.x + r.w > 0.0 && r.y + r.h > 0.0
        };
        self.rail.hold(Hold::Offscreen, !seen, now);
        self.rail.tick(now);
        self.heard(now);
        self.rail.come(now);
        self.heard(now);
        if self.scrolled != self.rail.scroll {
            self.scrolled = self.rail.scroll;
            self.touch(now);
            engine.scrolled(self.id, self.places.window);
        }
        let looks = |c: &Self| c.rail.queue.contains(&Job::Look);
        // (The pointer wakes the glass first. Turning by itself and by key, the row is the first to move, and the glass only
        // hears of it.)
        let first = if std::mem::take(&mut self.handed) {
            tick.now
        } else {
            tick.now - 1e-6
        };
        self.looks = self.looks.or(Some(first)).filter(|_| looks(self));
        let stood = self.looks.map(|since| (since, self.stand_now()));
        for job in std::mem::take(&mut self.rail.queue) {
            match job {
                Job::Look => self.look(now),
                other => self.rail.run(other, now),
            }
            self.heard(now);
        }
        self.looks = self.looks.filter(|_| looks(self));
        self.stood = stood.filter(|(_, all)| *all != self.stand_now());
        self.picture();
        let dots = self.step_dots(tick);
        if self.places.small != self.small() {
            self.lay_slides(now);
        }
        self.lay_controls();
        self.stand();
        let swaps = self.swap.is_some_and(|at| tick.now - at < 0.38);
        // Who is there to be seen for the first time.
        let (screen, still) = (self.screen, tick.still);
        let buds = self.written().map(|(_, buds)| buds);
        let (mut glass, mut begins) = (false, false);
        for (i, buds) in buds.into_iter().enumerate() {
            let done = self.arrivals[i].stage == Stage::Done;
            glass |= self.arrivals[i].step(tick, buds);
            if !done && self.arrivals[i].stage == Stage::Done {
                self.unfit = true;
                self.tells[i] = (now + TELLS.0, TELLS.1);
                self.reread(i, engine);
            }
            let (at, left) = self.tells[i];
            if left > 0 && now >= at {
                self.tells[i] = (now + TELLS.0, left - 1);
                self.reread(i, engine);
            }
            // (Seen on this frame: it moves from the next one on.)
            if self.arrivals[i].stage == Stage::Waiting
                && !self.held_back
                && self.places.groups[i].is_some_and(|r| share(r, screen) >= SEEN)
            {
                self.arrivals[i].stage = if still {
                    Stage::Fading(tick.now)
                } else {
                    Stage::Coming
                };
                self.arrivals[i].parted = !buds;
                begins = true;
            }
        }
        self.dress(engine);
        if small != self.places.small && self.pointer.is_some() {
            // (A browser looks again at what is under a pointer that rests once the page has been laid out anew.)
            self.hover(self.pointer, engine, now);
        }
        let mut dots = dots;
        if self.unfit && !self.options.vertical {
            // (Found out after the glass was drawn: on this frame everything still lies where it was.)
            self.restyle(tick.now, tick.still);
            dots = true;
        }
        let waits = self.arrivals.iter().zip(&self.places.groups);
        let unseen = waits.fold(false, |a, (b, g)| {
            a || (g.is_some() && b.stage == Stage::Waiting && self.held_back)
        });
        let telling = self.tells.iter().any(|t| t.1 > 0);
        self.moves = begins
            || telling
            || dots
            || swaps
            || self.rail.busy()
            || unseen
            || self.rail.is_coming();
        glass
    }

    fn waits(&self) -> bool {
        self.moves
    }

    fn shape(&mut self, engine: &mut Engine) {
        self.part_ways(engine);
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        self.paint_slides(scene);
        self.paint_controls(engine, scene);
    }
}

/// How much of a box is on the screen.
fn share(r: Rect, [w, h]: [f64; 2]) -> f64 {
    let x = (r.x + r.w).min(w) - r.x.max(0.0);
    let y = (r.y + r.h).min(h) - r.y.max(0.0);
    if x <= 0.0 || y <= 0.0 {
        return 0.0;
    }
    (x * y) / (r.w * r.h).max(1e-9)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slides(count: usize) -> Vec<Slide> {
        let one = || Slide {
            paint: Rc::new(|_, _: &mut Scene| {}),
            tall: Rc::new(|w| w + 44.09375),
        };
        (0..count).map(|_| one()).collect()
    }

    fn carousel(change: impl FnOnce(&mut Options), width: f64) -> (GlassCarousel, Engine) {
        let mut o = Options::row();
        (o.page, o.interval) = (2, Some(3.0));
        change(&mut o);
        let mut c = GlassCarousel::new(1, o, slides(7));
        (c.at, c.width) = ([200.0, 64.0], width);
        let mut e = Engine::default();
        (e.dpr, e.window) = (1.5, [1200.0, 900.0]);
        (c, e)
    }

    /// At rest, its controls there from the start.
    fn ready(change: impl FnOnce(&mut Options)) -> (GlassCarousel, Engine, f64) {
        let (mut c, mut e) = carousel(change, 736.0);
        c.arrived();
        let t = run(&mut c, &mut e, 0.0, 0.3);
        (c, e, t)
    }

    fn run(c: &mut GlassCarousel, e: &mut Engine, from: f64, seconds: f64) -> f64 {
        let frames = (seconds / 0.01).round() as usize;
        for i in 1..=frames {
            let now = from + i as f64 * 0.01;
            e.frame_with(now, &mut [c]);
            c.at_time(now);
        }
        from + seconds
    }

    fn press(c: &mut GlassCarousel, e: &mut Engine, at: [f64; 2]) {
        for event in [Event::Move(at), Event::Down(at), Event::Up(at)] {
            c.event(&event, e);
        }
    }

    fn middle(c: &GlassCarousel, part: Part) -> [f64; 2] {
        c.part(part).expect("a control").middle()
    }

    /// Drags the row by `by` px in steps of 10 ms, waits for `hold` seconds and lets it go.
    fn drag(c: &mut GlassCarousel, e: &mut Engine, mut t: f64, by: f64, hold: f64) -> f64 {
        let [x, y] = c.window().middle();
        c.event(&Event::Move([x, y]), e);
        c.event(&Event::Down([x, y]), e);
        for i in 1..=10 {
            t = run(c, e, t, 0.01);
            c.event(&Event::Move([x + by * f64::from(i) / 10.0, y]), e);
        }
        t = run(c, e, t, hold);
        c.event(&Event::Up([x + by, y]), e);
        t
    }

    fn stands(c: &GlassCarousel, part: Part) -> [f64; 4] {
        let r = c.part(part).expect("a control");
        [r.x, r.y, r.w, r.h]
    }

    #[test]
    fn it_lies_where_the_page_lays_it() {
        // (Numbers of the original, measured in a browser.)
        let (c, ..) = ready(|_| {});
        assert_eq!(c.window(), Rect::new(200.0, 64.0, 736.0, 352.09375));
        assert_eq!(c.scroll(), [324.0, 1944.0]);
        assert_eq!(
            c.slide(1).expect("a slide").0,
            Rect::new(414.0, 64.0, 308.0, 352.09375)
        );
        assert_eq!(stands(&c, Part::Play), [379.0, 432.09375, 48.0, 48.0]);
        assert_eq!(stands(&c, Part::Pill), [435.0, 432.09375, 210.0, 48.0]);
        assert_eq!(stands(&c, Part::Next), [709.0, 432.09375, 48.0, 48.0]);
        assert_eq!(stands(&c, Part::Dot(1)), [472.0, 432.09375, 40.0, 48.0]);
        assert_eq!(
            c.bar(1).expect("a dot").0,
            Rect::new(480.0, 452.09375, 24.0, 8.0)
        );
    }

    #[test]
    fn a_narrow_one_has_small_controls() {
        let (mut c, mut e) = carousel(|_| {}, 360.0);
        c.held_back = true;
        run(&mut c, &mut e, 0.0, 0.5);
        assert_eq!(c.scroll(), [275.0, 1651.0]);
        let part = |p| c.part(p).expect("a control");
        assert_eq!((part(Part::Play).x, part(Part::Play).w), (242.0, 32.0));
        assert_eq!((part(Part::Pill).x, part(Part::Pill).w), (282.0, 156.0));
        assert_eq!((part(Part::Next).x, part(Part::Next).w), (486.0, 32.0));
    }

    #[test]
    fn next_goes_on_by_one_and_stops_at_the_end() {
        let (mut c, mut e, mut t) = ready(|_| {});
        let next = middle(&c, Part::Next);
        for page in 3..=7 {
            press(&mut c, &mut e, next);
            assert_eq!(c.page(), page);
            t = run(&mut c, &mut e, t, 2.5);
            let (r, scale, opacity, _) = c.slide(page - 1).expect("a slide");
            assert!((r.x - 414.0).abs() <= 0.5, "{page}: {}", r.x);
            assert!(
                scale > 0.999 && opacity > 0.999,
                "{page}: {scale} {opacity}"
            );
        }
        press(&mut c, &mut e, next);
        assert_eq!((c.page(), c.progress()), (7, 1.0));
    }

    #[test]
    fn a_throw_takes_one_slide_and_a_slow_drag_what_is_nearest() {
        let (mut c, mut e, t) = ready(|_| {});
        let t = drag(&mut c, &mut e, t, -120.0, 0.0);
        let t = run(&mut c, &mut e, t, 1.5);
        assert_eq!(c.page(), 3);
        // Held still first, it has no speed: what is nearest comes to the middle.
        let t = drag(&mut c, &mut e, t, -120.0, 0.3);
        let t = run(&mut c, &mut e, t, 1.5);
        assert_eq!(c.page(), 3);
        drag(&mut c, &mut e, t, 260.0, 0.3);
        run(&mut c, &mut e, t, 1.5);
        assert_eq!(c.page(), 2);
    }

    #[test]
    fn pulled_past_its_end_it_gives_way_and_comes_back() {
        let (mut c, mut e, t) = ready(|o| o.page = 1);
        assert_eq!(c.slide(0).expect("a slide").0.x, 414.0);
        let [x, y] = c.window().middle();
        c.event(&Event::Down([x, y]), &mut e);
        c.event(&Event::Move([x + 20.0, y]), &mut e);
        c.event(&Event::Move([x + 300.0, y]), &mut e);
        let t = run(&mut c, &mut e, t, 0.05);
        let pulled = c.slide(0).expect("a slide").0.x - 414.0;
        assert!(pulled > 20.0 && pulled < 300.0, "{pulled}");
        c.event(&Event::Up([x + 300.0, y]), &mut e);
        run(&mut c, &mut e, t, 2.0);
        assert_eq!((c.page(), c.slide(0).expect("a slide").0.x), (1, 414.0));
    }

    #[test]
    fn a_loop_goes_on_from_the_last_to_the_first() {
        let (mut c, mut e, t) = ready(|o| (o.loops, o.page) = (true, 7));
        assert!(c.step_by(1));
        assert_eq!(c.page(), 1);
        let before = c.slide(0).expect("a slide").0.x;
        let t = run(&mut c, &mut e, t, 0.05);
        // (It comes from the right, where the slides after it stand.)
        assert!(c.slide(0).expect("a slide").0.x < before.max(900.0));
        run(&mut c, &mut e, t, 1.5);
        assert!((c.slide(0).expect("a slide").0.x - 414.0).abs() <= 0.5);
    }

    #[test]
    fn it_turns_by_itself_unless_the_pointer_is_over_it() {
        let (mut c, mut e, t) = ready(|o| o.playing = true);
        let t = run(&mut c, &mut e, t, 2.5);
        assert_eq!(c.page(), 2);
        let t = run(&mut c, &mut e, t, 0.5);
        assert_eq!(c.page(), 3);
        let over = c.window().middle();
        c.event(&Event::Move(over), &mut e);
        assert!(c.paused() && c.playing());
        let t = run(&mut c, &mut e, t, 5.0);
        assert_eq!(c.page(), 3);
        c.event(&Event::Gone, &mut e);
        let t = run(&mut c, &mut e, t, 3.2);
        assert_eq!(c.page(), 4);
        // Previous stops it for good.
        let at = middle(&c, Part::Previous);
        press(&mut c, &mut e, at);
        assert!(!c.playing());
        run(&mut c, &mut e, t, 0.1);
        assert_eq!(c.page(), 3);
    }

    #[test]
    fn glass_pictures_the_slides_where_they_stood_before_its_own_loop_ran() {
        let (mut c, mut e, t) = ready(|_| ());
        assert!(c.stood.is_none());
        let at = middle(&c, Part::Next);
        press(&mut c, &mut e, at);
        // (The press has the glass run first: it then goes first as long as both go on.)
        let t = run(&mut c, &mut e, t, 0.1);
        let before = c.stand_now();
        let t = run(&mut c, &mut e, t, 0.01);
        assert!(before != c.stand_now());
        assert_eq!(c.stood.as_ref().map(|s| &s.1), Some(&before));
        // Once nothing moves any more there is nothing to tell apart.
        run(&mut c, &mut e, t, 4.0);
        assert!(c.stood.is_none() && c.looks.is_none());
    }

    #[test]
    fn each_press_of_play_puts_another_icon_in_its_place() {
        let (mut c, mut e, mut t) = ready(|o| o.playing = false);
        for swaps in 1..=3 {
            let at = middle(&c, Part::Play);
            press(&mut c, &mut e, at);
            t = run(&mut c, &mut e, t, 0.1);
            assert_eq!((c.swaps, c.rail.playing), (swaps, swaps % 2 == 1));
        }
    }

    #[test]
    fn a_wheel_moves_it_at_once_and_then_it_comes_to_a_slide() {
        // (Numbers of the original, measured in a browser.)
        let (mut c, mut e, t) = ready(|_| {});
        let at = c.window().middle();
        assert!(!c.event(&Event::Wheel(at, [0.0, 100.0]), &mut e));
        assert!(c.event(&Event::Wheel(at, [100.0, 0.0]), &mut e));
        assert_eq!(c.scroll()[0], 424.0);
        let t = run(&mut c, &mut e, t, 0.1);
        assert!((c.scroll()[0] - 374.0).abs() <= 1.0);
        let t = run(&mut c, &mut e, t, 0.15);
        assert_eq!((c.scroll()[0], c.page()), (324.0, 2));
        c.event(&Event::Wheel(at, [200.0, 0.0]), &mut e);
        let t = run(&mut c, &mut e, t, 0.25);
        assert_eq!((c.scroll()[0], c.page()), (648.0, 3));
        c.event(&Event::Wheel(at, [3000.0, 0.0]), &mut e);
        run(&mut c, &mut e, t, 0.02);
        assert_eq!((c.scroll()[0], c.page()), (1944.0, 7));
    }

    #[test]
    fn the_keys_go_through_the_slides_and_the_dots() {
        let (mut c, mut e, t) = ready(|_| {});
        let key = |c: &mut GlassCarousel, e: &mut Engine, key| {
            for down in [true, false] {
                let shift = false;
                c.event(&Event::Key { key, down, shift }, e);
            }
        };
        c.focus(Some(Part::Row), true, &mut e);
        key(&mut c, &mut e, Key::Right);
        assert_eq!(c.page(), 3);
        key(&mut c, &mut e, Key::End);
        assert_eq!(c.page(), 7);
        // The dots take every arrow, and go round.
        c.focus(Some(Part::Dot(6)), true, &mut e);
        key(&mut c, &mut e, Key::Down);
        assert_eq!((c.page(), c.focused()), (1, Some(Part::Dot(0))));
        key(&mut c, &mut e, Key::Left);
        assert_eq!((c.page(), c.focused()), (7, Some(Part::Dot(6))));
        c.focus(Some(Part::Play), true, &mut e);
        key(&mut c, &mut e, Key::Space);
        assert!(c.playing());
        run(&mut c, &mut e, t, 0.1);
    }

    #[test]
    fn a_tap_on_a_neighbour_brings_it_to_the_middle() {
        let (mut c, mut e, t) = ready(|_| {});
        let [x, y] = c.window().middle();
        press(&mut c, &mut e, [x + 300.0, y]);
        assert_eq!(c.page(), 3);
        run(&mut c, &mut e, t, 0.1);
    }

    #[test]
    fn the_controls_come_up_once_they_are_seen() {
        let (mut c, mut e) = carousel(|_| {}, 736.0);
        let t = run(&mut c, &mut e, 0.0, 0.02);
        assert!(c.clear(false) < 0.1);
        let t = run(&mut c, &mut e, t, 0.1);
        let low = c.part(Part::Pill).expect("the pill").y;
        assert!(low > 432.09375 + 10.0);
        // Play comes as one body with the pill, and buds off it.
        assert!(c.rider(false, &e).is_some());
        assert_eq!(c.opacity(Part::Play, false, &e), 0.0);
        run(&mut c, &mut e, t, 2.0);
        assert_eq!(c.part(Part::Pill).expect("the pill").y, 432.09375);
        assert!(c.rider(false, &e).is_none());
        assert_eq!(c.opacity(Part::Play, false, &e), 1.0);
    }

    #[test]
    fn with_reduced_motion_nothing_glides() {
        let (mut c, mut e) = carousel(|_| {}, 736.0);
        e.still = true;
        let t = run(&mut c, &mut e, 0.0, 0.1);
        assert_eq!(c.part(Part::Pill).expect("the pill").y, 432.09375);
        assert!(c.clear(false) < 1.0);
        let t = run(&mut c, &mut e, t, 0.4);
        assert_eq!(c.clear(false), 1.0);
        assert!(c.step_by(1));
        run(&mut c, &mut e, t, 0.03);
        assert_eq!(c.slide(2).expect("a slide").0.x, 414.0);
    }

    #[test]
    fn it_takes_any_number_of_slides_and_any_size() {
        for count in 0..4 {
            for width in [0.0, 1.0, 120.0, 4000.0] {
                for (loops, vertical) in [(false, false), (true, false), (true, true)] {
                    let o = if vertical {
                        Options::column()
                    } else {
                        Options::row()
                    };
                    let o = Options {
                        loops,
                        interval: Some(0.2),
                        playing: true,
                        bend: Some(Bend::default()),
                        ..o.fading()
                    };
                    let mut c = GlassCarousel::new(1, o, slides(count));
                    c.width = width;
                    let mut e = Engine::default();
                    (e.dpr, e.window) = (1.0, [600.0, 600.0]);
                    let t = run(&mut c, &mut e, 0.0, 0.5);
                    let _ = (c.step_by(1), c.step_by(-1), c.set_page(9));
                    let t = drag(&mut c, &mut e, t, -500.0, 0.0);
                    run(&mut c, &mut e, t, 0.5);
                    let mut scene = Scene::default();
                    c.paint(&e, &mut scene);
                    let _ = (c.ends(), c.stops(), c.cursor());
                }
            }
        }
    }
}
