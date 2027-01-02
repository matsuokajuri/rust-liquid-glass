//! A list of glass that opens, of two kinds (glass-accordion.tsx, MIT, Bilal Abdullah Gürşen).
//!
//! * [`Variant::Pills`]: pills that each grow, in width and height together, into a card, while the others
//!   make room. Up and down buttons step from card to card without closing one; a close button, or Escape,
//!   hands the card back to its pill. The motion is Chánh Đại's Apple Accordion (MIT).
//! * [`Variant::Tiles`]: a block of tiles that lie against each other and part to let one open. Height,
//!   space and corners run on one spring, measured on Skiper UI's Bouncy accordion.
//!
//! Every item is glass of its own, with its own corners: there is no seam to share, the tiles only lie
//! 1 px over each other. What the browser lays out in the original (a column, centred or not in its box,
//! on the 1/64 px grid of Chrome's layout) is laid out here; text is measured by the caller.

use crate::css::{Ease, LINEAR, QUICK_OUT, Transition};
use crate::engine::{Engine, Id, View};
use crate::layer::{Bend, Host, Make, Optics};
use crate::scene::{Corners, Group, Item, Matrix, Owner, PictureId, Rect, Rgba, Scene, Words};
use crate::scene::{hex, with_alpha};
use crate::surface::{PANEL_DARK, Surface};
use crate::view::{Rgb, Tuning};

use super::button::{RING, ring, ring_on};
use super::{Component, Event, Key, Tick};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variant {
    #[default]
    Pills,
    Tiles,
}

/// Where the column of items stands in its box (`align-items` / `justify-content` of what holds it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// The pictures of the icons, in `currentColor`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Icons {
    /// A pill's plus in its circle, 28 px.
    pub plus: PictureId,
    /// A tile's arrow, pointing down, 16 px.
    pub arrow: PictureId,
    /// Up, down and close, 20 px.
    pub controls: [PictureId; 3],
}

/// What may be said of an accordion: the original's props.
#[derive(Clone, Debug)]
pub struct Setup {
    pub variant: Variant,
    /// Several may be open at a time.
    pub multiple: bool,
    /// The open one may be closed again (default). `false`: one stays open.
    pub collapsible: bool,
    pub disabled: bool,
    /// Tiles: the height goes a little past its size before it settles (default).
    pub bounce: bool,
    /// The quick tempo.
    pub quick: bool,
    /// How much tint covers the page; `None` is the accordion's own.
    pub tint: Option<f64>,
    /// How much the page is frosted, in px.
    pub blur: f64,
    /// Glass of your own in place of the accordion's ([`glass`]); `tint` and `blur` are then yours to set in it.
    pub glass: Option<Make>,
    /// Which glass it is all made of (GlassSurfaceProvider). `None`, nobody says: the items are clear glass of their own,
    /// and the controls the buttons' [`Surface::Hybrid`].
    pub surface: Option<Surface>,
    pub dark: bool,
    /// The colour of the page under it.
    pub behind: Rgb,
    pub icons: Icons,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            variant: Variant::Pills,
            multiple: false,
            collapsible: true,
            disabled: false,
            bounce: true,
            quick: false,
            tint: None,
            blur: BLUR,
            glass: None,
            surface: None,
            dark: false,
            behind: [1.0; 3],
            icons: Icons::default(),
        }
    }
}

/// One item: a label and what it opens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// Names it in the accordion's value, and is its glass in the engine.
    pub id: Id,
    /// 16 px text in lines of 24: medium on a pill, semibold on a tile (there without its arrow).
    pub label: Words,
    /// Tiles: the label underlined, for a pointer over it.
    pub underlined: Option<Words>,
    /// The content's text, without its padding. On a card: 344 px wide at most, and never wider than the accordion
    /// less 136. On a tile: its width less 50, in lines of 26.
    pub content: Words,
    pub disabled: bool,
}

/// What the up, down and close buttons are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Previous,
    Next,
    Close,
}

const CONTROLS: [Control; 3] = [Control::Previous, Control::Next, Control::Close];

// ── The numbers ──

/// A pill becomes a card and back: seconds, and the curve of both sides.
const MORPH: [f64; 2] = [0.45, 0.45];
const MORPH_QUICK: [f64; 2] = [0.3, 0.25];
const MORPH_EASE: [f64; 4] = [0.645, 0.045, 0.355, 1.0];

/// The tiles' spring on a mass of 1: stiffness, damping with the bounce and without.
const TILES: [f64; 3] = [300.0, 20.0, 35.0];
const TILES_QUICK: [f64; 3] = [545.0, 35.0, 47.0];
/// How far the open tile steps away from its neighbours, and how round a tile's free corners are.
const GAP: f64 = 10.0;
const CORNER: f64 = 18.0;

const TINT: f64 = 0.6;
const BLUR: f64 = 10.25;

/// A pill: its height, its corners (the card's too), the space between two, and inside it.
const PILL: f64 = 56.0;
const ROUND: f64 = 28.0;
const APART: f64 = 12.0;
const PLUS: Rect = Rect::new(14.0, 14.0, 28.0, 28.0);
const LABEL_AT: f64 = 54.0;
const LABEL_END: f64 = 32.0;
const CARD_PAD: f64 = 28.0;
/// The content rises this far as it comes.
const RISE: f64 = 16.0;
/// A tile: its line, the room at its sides, over and under its label, under its content, and the least its label is tall.
const LINE: f64 = 1.0;
const SIDE: f64 = 24.0;
const OVER: f64 = 10.0;
const LINES: f64 = 24.0;
const ARROW: f64 = 16.0;
/// The content comes out of a blur of this many px.
const HAZE: f64 = 2.0;
/// A control: its size, and how far past it a press still counts.
const DISC: f64 = 36.0;
const REACH: f64 = 4.0;
/// What is disabled is this clear.
const OFF: f64 = 0.4;
const ICON: f64 = 20.0;

/// How a property goes to its new value: `transition-duration`, `-delay` and `-timing-function`.
#[derive(Clone, Copy)]
struct Way {
    time: f64,
    delay: f64,
    ease: Ease,
}

impl Way {
    const fn new(time: f64, delay: f64, ease: Ease) -> Self {
        Self { time, delay, ease }
    }

    /// `still`: at once.
    fn take(self, t: &mut Transition, to: f64, now: f64, still: bool) {
        if still {
            t.set(to);
        } else {
            t.go_after(to, now, self.delay, self.time, self.ease);
        }
    }
}

/// What a `transition-*` class of Tailwind runs on when nothing else is said.
const TAILWIND: Ease = Ease(0.4, 0.0, 0.2, 1.0);

/// `cubic-bezier(0.22, 1, 0.36, 1)`, 0.3 s: how an answer clears.
const ANSWER: Way = Way::new(0.3, 0.0, Ease(0.22, 1.0, 0.36, 1.0));
const ARROW_TURN: Way = Way::new(0.2, 0.0, TAILWIND);

/// The classes LABEL and LABEL_QUICK: how a pill's label goes, and how it comes back.
const fn label_way(shown: bool, quick: bool) -> Way {
    match (shown, quick) {
        (false, _) => Way::new(0.15, 0.0, QUICK_OUT),
        (true, false) => Way::new(0.3, 0.2, QUICK_OUT),
        (true, true) => Way::new(0.15, 0.15, QUICK_OUT),
    }
}

/// CONTENT and CONTENT_QUICK.
const fn card_way(shown: bool, quick: bool) -> Way {
    match (shown, quick) {
        (false, false) => Way::new(0.15, 0.0, QUICK_OUT),
        (false, true) => Way::new(0.12, 0.0, QUICK_OUT),
        (true, false) => Way::new(0.4, 0.15, QUICK_OUT),
        (true, true) => Way::new(0.2, 0.1, QUICK_OUT),
    }
}

/// CONTROL: a control fades in over 250 ms while it grows in 150, and goes in 150.
const fn control_way(shown: bool) -> [Way; 2] {
    let fade = if shown { 0.25 } else { 0.15 };
    [
        Way::new(fade, 0.0, QUICK_OUT),
        Way::new(0.15, 0.0, QUICK_OUT),
    ]
}

/// The accordion's own glass: that of everything that opens over the page (Dialog's pane), with a hairline.
/// `around`: see [`Setup::surface`]. Clear controls lend it their dark tint, and a face is drawn in place of its own.
pub fn glass(
    variant: Variant,
    dark: bool,
    around: Option<Surface>,
    tint: Option<f64>,
    blur: f64,
) -> Make {
    let liquid = around == Some(Surface::Liquid);
    let (grey, full) = if liquid { ([0.0; 3], TINT) } else { PANEL_DARK };
    Make {
        surface: around.unwrap_or(Surface::Liquid),
        tint: tint.unwrap_or(if dark { full } else { TINT }),
        blur,
        swell: false,
        // A tile only goes up and down; a pill grows sideways into its card as well.
        slack: match variant {
            Variant::Pills => [320.0, 256.0],
            Variant::Tiles => [0.0, 256.0],
        },
        optics: Optics {
            tune: Tuning {
                bend_curve: 12.0,
                saturation: 1.5,
                frost_edge: 1.15,
                ..Tuning::default()
            },
            dark_color: grey,
            border: Some(if dark {
                ([1.0; 3], 0.79)
            } else {
                ([0.0; 3], 0.08)
            }),
            border_width: 0.3,
            frost_mix: 0.89,
            refraction: Some(1.0),
            bend: Bend::Radial,
            bend_depth: Some(0.7),
            dispersion: Some(0.0),
            light: 0.0,
            cursor_light: false,
            shadow: 0.0,
            ..Optics::default()
        },
        ..Make::default()
    }
}

// ── What the browser does to a length ──

/// As `toFixed(2)` writes it into a style.
fn fixed(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// A length on the grid of Chrome's layout, 1/64 px, cut off and not rounded.
pub(crate) fn laid(v: f64) -> f64 {
    (v * 64.0 + if v < 0.0 { -1e-9 } else { 1e-9 }).trunc() / 64.0
}

fn written(v: f64) -> f64 {
    laid(fixed(v))
}

/// `offsetWidth`, `offsetHeight`.
fn whole(v: f64) -> f64 {
    (v + 0.5).floor()
}

// ── The pills ──

/// The curve, solved as the original solves it: eight steps of Newton's method.
fn morph(x: f64) -> f64 {
    let [x1, y1, x2, y2] = MORPH_EASE;
    let on = |a: f64, b: f64, t: f64| {
        3.0 * a * t * (1.0 - t).powi(2) + 3.0 * b * t * t * (1.0 - t) + t.powi(3)
    };
    let slope = |a: f64, b: f64, t: f64| {
        3.0 * a * (1.0 - t).powi(2) + 6.0 * (b - a) * t * (1.0 - t) + 3.0 * (1.0 - b) * t * t
    };
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let mut t = x;
    for _ in 0..8 {
        let d = slope(x1, x2, t);
        if d.abs() < 1e-6 {
            break;
        }
        t = (t - (on(x1, x2, t) - x) / d).clamp(0.0, 1.0);
    }
    on(y1, y2, t)
}

/// One side of a pill on its way from one size to another: where it is, `t` seconds into `d`.
/// `k`: how much shorter than the whole this way is.
#[derive(Clone, Copy, Debug)]
struct Tween {
    from: f64,
    to: f64,
    x: f64,
    t: f64,
    d: f64,
    k: f64,
}

impl Default for Tween {
    fn default() -> Self {
        Self {
            from: 0.0,
            to: 0.0,
            x: 0.0,
            t: 0.0,
            d: 0.0,
            k: 1.0,
        }
    }
}

impl Tween {
    /// Heads for a new size from where it is. Turned back before it arrived, the way back is as much shorter as
    /// the way it had come was short of the whole, as a CSS transition's is.
    fn head(&mut self, from: f64, to: f64, [grow, shrink]: [f64; 2]) {
        let back = self.t < self.d && (to - self.from).abs() < 0.5;
        let come = if self.d > 0.0 {
            morph((self.t / self.d).min(1.0))
        } else {
            1.0
        };
        self.k = if back {
            (come * self.k + (1.0 - self.k)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (self.from, self.x, self.to, self.t) = (from, from, to, 0.0);
        self.d = if to >= from { grow } else { shrink } * self.k;
    }

    /// `dt` seconds on; true while it still moves.
    fn walk(&mut self, dt: f64) -> bool {
        self.t += dt;
        if self.t >= self.d {
            self.x = self.to;
            return false;
        }
        self.x = self.from + (self.to - self.from) * morph(self.t / self.d);
        true
    }
}

// ── The tiles ──

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spring {
    x: f64,
    v: f64,
    to: f64,
}

impl Spring {
    const fn at(x: f64) -> Self {
        Self { x, v: 0.0, to: x }
    }

    fn rests(&self) -> bool {
        self.x == self.to && self.v == 0.0
    }

    /// A step in slices of a quarter of a millisecond at most: coarser ones lose some of the bounce.
    /// (Not [`crate::spring::Spring`], which is solved and not summed: the two end a hair apart.)
    fn step(&mut self, [stiffness, damping]: [f64; 2], dt: f64) -> bool {
        if self.rests() {
            return false;
        }
        // (Less a little: the original counts in ms, and a difference of times in seconds is a hair off.)
        let slices = (dt / 0.000_25 - 1e-6).ceil().clamp(1.0, 4000.0);
        let h = dt / slices;
        for _ in 0..slices as u32 {
            self.v += (-stiffness * (self.x - self.to) - damping * self.v) * h;
            self.x += self.v * h;
        }
        if (self.x - self.to).abs() < 0.05 && self.v.abs() < 0.5 {
            *self = Self::at(self.to);
            return false;
        }
        true
    }
}

/// What a tile's springs carry, beside its height: the space over and under it, its top and bottom corners.
type Edges = [Spring; 4];

/// How an item is: its size on its way, and what of it is seen.
#[derive(Clone, Copy, Debug)]
struct State {
    open: bool,
    /// A pill on its way has its size written on it; at rest it is as large as what it shows.
    moving: bool,
    width: Tween,
    tall: Tween,
    /// The panel's height: under 0 it is the space the tile gives up below.
    height: Spring,
    /// Open and at rest: the height is the content's own.
    settled: bool,
    edges: Edges,
    /// The panel is on the page: open, or on its way out.
    there: bool,
    /// The panel's `visibility`: a closing one is there until this has gone.
    seen: Transition,
    /// 1: the label is there (pills), or the arrow is turned over (tiles).
    label: Transition,
    /// 1: the content is there.
    content: Transition,
    /// The panel has just come in: its content sets out on the frame after (UI SDK's `data-starting-style`).
    starting: bool,
    /// Its own motion has changed it, and its glass is to be told though it may end up in the same place.
    stirred: bool,
    /// Where it was when its glass was last told, in hundredths of a px (`placed`).
    placed: Option<[f64; 4]>,
}

impl State {
    fn rest(open: bool, variant: Variant) -> Self {
        let on = f64::from(u8::from(open));
        Self {
            open,
            moving: false,
            width: Tween::default(),
            tall: Tween::default(),
            height: Spring::default(),
            settled: open,
            edges: Edges::default(),
            there: open,
            seen: Transition::at(on),
            label: Transition::at(if variant == Variant::Tiles {
                on
            } else {
                1.0 - on
            }),
            content: Transition::at(on),
            starting: false,
            stirred: false,
            placed: None,
        }
    }
}

/// What of the accordion has the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Label(Id),
    Card(Id),
    Control(Control),
}

/// A button to step or to close with.
#[derive(Clone, Copy, Debug)]
struct Knob {
    what: Control,
    id: Id,
    /// Its top left.
    at: [f64; 2],
    /// 1: shown. Its opacity, and what its scale grows with.
    shown: [Transition; 2],
    /// As of an item.
    placed: Option<[f64; 4]>,
}

impl Knob {
    fn place(&self) -> Rect {
        Rect::new(self.at[0], self.at[1], DISC, DISC)
    }
}

/// Where an item is and how it looks on this frame: what the browser would say of its elements.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub at: Rect,
    pub corners: Corners,
    /// The label's own box, before its scale.
    pub label: Rect,
    /// Its opacity and, on a pill, its scale, from the middle of its left side.
    pub label_opacity: f64,
    pub label_scale: f64,
    /// Tiles: how far the arrow is turned, in degrees.
    pub turned: f64,
    /// The box that holds the content: a card's whole size, or what a tile shows of it.
    pub panel: Rect,
    /// Whether the panel is on the page at all.
    pub there: bool,
    pub opacity: f64,
    /// Cards: how far under its place the content still is.
    pub down: f64,
    /// Tiles: how blurred it still is.
    pub blur: f64,
}

pub struct Accordion {
    setup: Setup,
    entries: Vec<Entry>,
    states: Vec<State>,
    /// The box the column of items stands in.
    room: Rect,
    align: Align,
    knobs: Vec<Knob>,
    open: Vec<Id>,
    changed: bool,
    /// Whether the pills or the tiles are on their way.
    running: bool,
    pointer: Option<[f64; 2]>,
    over: Option<Id>,
    pressed: Option<Focus>,
    focus: Option<Focus>,
    /// The focus came by the keyboard, and shows.
    ring: bool,
    /// Reduced motion: things fade, and do not move.
    calm: bool,
    /// The time of the last frame.
    now: f64,
}

impl Accordion {
    /// `room`: the box the items stand in. Its width is the tiles' width; its height counts for `align` only.
    pub fn new(
        setup: Setup,
        entries: Vec<Entry>,
        room: Rect,
        align: Align,
        engine: &mut Engine,
    ) -> Self {
        let mut made = Self {
            setup,
            entries: Vec::new(),
            states: Vec::new(),
            room,
            align,
            knobs: Vec::new(),
            open: Vec::new(),
            changed: false,
            running: false,
            pointer: None,
            over: None,
            pressed: None,
            focus: None,
            ring: false,
            calm: engine.still,
            now: 0.0,
        };
        made.set_entries(entries, engine);
        made
    }

    /// Open from the start (`defaultValue`): nothing plays.
    pub fn opened(mut self, ids: &[Id], engine: &mut Engine) -> Self {
        self.open = self.allowed(ids);
        self.states.clear();
        let on = f64::from(u8::from(!self.open.is_empty()));
        for k in &mut self.knobs {
            k.shown = [Transition::at(on); 2];
        }
        self.settle(engine);
        self
    }

    /// Puts a control on the page, 36 px wide and tall, its top left at `at`. It shows only while a card is open.
    pub fn with_control(
        mut self,
        what: Control,
        id: Id,
        at: [f64; 2],
        engine: &mut Engine,
    ) -> Self {
        let on = f64::from(u8::from(!self.open.is_empty()));
        let knob = Knob {
            what,
            id,
            at,
            shown: [Transition::at(on); 2],
            placed: None,
        };
        self.knobs.retain(|k| k.what != what);
        self.knobs.push(knob);
        self.knobs
            .sort_by_key(|k| CONTROLS.iter().position(|c| *c == k.what));
        let mut view = View::new(self.knob_make());
        view.pull = false;
        view.visible = true;
        engine.views.insert(id, view);
        self.follow(engine, true);
        self
    }

    /// The glass of a control: a button's.
    fn knob_make(&self) -> Make {
        let surface = self.setup.surface.unwrap_or(Surface::Hybrid);
        Make {
            surface,
            covers: surface == Surface::Liquid,
            ..Make::default()
        }
    }

    fn make(&self) -> Make {
        let s = &self.setup;
        s.glass
            .clone()
            .unwrap_or_else(|| glass(s.variant, s.dark, s.surface, s.tint, s.blur.max(0.0)))
    }

    /// The items, in order. One that was there before goes on as it is; a new one is where it rests.
    pub fn set_entries(&mut self, entries: Vec<Entry>, engine: &mut Engine) {
        for gone in &self.entries {
            if !entries.iter().any(|e| e.id == gone.id) {
                engine.views.remove(&gone.id);
            }
        }
        let was: Vec<(Id, State)> = self
            .entries
            .iter()
            .map(|e| e.id)
            .zip(self.states.iter().copied())
            .collect();
        self.states = entries
            .iter()
            .map(|e| match was.iter().find(|(id, _)| *id == e.id) {
                Some((_, state)) => *state,
                None => State::rest(self.open.contains(&e.id), self.setup.variant),
            })
            .collect();
        self.entries = entries;
        self.settle(engine);
    }

    /// Another theme, tempo or glass. What is on its way goes on.
    pub fn set_up(&mut self, setup: Setup, engine: &mut Engine) {
        let kind = setup.variant != self.setup.variant;
        self.setup = setup;
        if kind {
            self.states.clear();
        }
        self.settle(engine);
        for knob in &self.knobs {
            if let Some(v) = engine.views.get_mut(&knob.id) {
                v.make = self.knob_make();
            }
        }
    }

    /// Where it stands now.
    pub fn set_room(&mut self, room: Rect, engine: &mut Engine) {
        self.room = room;
        self.follow(engine, true);
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// What is open, in the order it was opened.
    pub fn open(&self) -> &[Id] {
        &self.open
    }

    /// Whether that has changed by the user's hand since it was last asked (`onValueChange`).
    pub fn changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    pub fn focus(&self) -> Option<Focus> {
        self.focus
    }

    /// Gives a part the focus, or takes it away. `ring`: it shows, as it does for the keyboard.
    pub fn set_focus(&mut self, focus: Option<Focus>, ring: bool) {
        (self.focus, self.ring) = (focus, ring);
    }

    fn index(&self, id: Id) -> Option<usize> {
        self.entries.iter().position(|e| e.id == id)
    }

    fn off(&self, i: usize) -> bool {
        self.setup.disabled || self.entries[i].disabled
    }

    fn allowed(&self, ids: &[Id]) -> Vec<Id> {
        let most = if self.setup.multiple { ids.len() } else { 1 };
        ids.iter().copied().take(most).collect()
    }

    /// Opens these and closes the others, as the user would (`controller.setValue`).
    pub fn set_open(&mut self, ids: &[Id], engine: &mut Engine) {
        let open = self.allowed(ids);
        if open != self.open {
            self.open = open;
            self.aim(engine);
        }
    }

    fn turn(&mut self, open: Vec<Id>, engine: &mut Engine) -> bool {
        if open == self.open {
            return false;
        }
        self.changed = true;
        self.open = open;
        self.aim(engine);
        true
    }

    /// The last open one of an accordion that cannot be closed.
    fn stays(&self, id: Id) -> bool {
        !self.setup.multiple && !self.setup.collapsible && self.open.contains(&id)
    }

    pub fn toggle(&mut self, id: Id, engine: &mut Engine) -> bool {
        let Some(i) = self.index(id) else {
            return false;
        };
        if self.off(i) || self.stays(id) {
            return false;
        }
        let mut open = self.open.clone();
        if open.contains(&id) {
            open.retain(|o| *o != id);
        } else if self.setup.multiple {
            open.push(id);
        } else {
            open = vec![id];
        }
        self.turn(open, engine)
    }

    /// Closes all that may be closed (`controller.closeAll`).
    pub fn close(&mut self, engine: &mut Engine) -> bool {
        let kept = self
            .open
            .iter()
            .copied()
            .filter(|id| self.stays(*id) || self.index(*id).is_none_or(|i| self.off(i)))
            .collect();
        self.turn(kept, engine)
    }

    /// The item a step away from the open one that can open, if there is one.
    fn next(&self, back: bool) -> Option<Id> {
        let from = self
            .entries
            .iter()
            .position(|e| self.open.contains(&e.id))?;
        let mut on = self.entries.iter().enumerate();
        let found = if back {
            on.rfind(|(i, _)| *i < from && !self.off(*i))
        } else {
            on.find(|(i, _)| *i > from && !self.off(*i))
        };
        found.map(|(_, e)| e.id)
    }

    fn usable(&self, what: Control) -> bool {
        match what {
            Control::Previous => self.next(true).is_some(),
            Control::Next => self.next(false).is_some(),
            Control::Close => true,
        }
    }

    /// Presses a control.
    pub fn control(&mut self, what: Control, engine: &mut Engine) -> bool {
        let to = match what {
            Control::Close => {
                self.look_at(Focus::Control(what), engine);
                return self.close(engine);
            }
            _ => self.next(what == Control::Previous),
        };
        to.is_some_and(|id| self.turn(vec![id], engine))
    }

    // ── Layout ──

    /// A pill's label as the browser lays it out: its width.
    fn label_width(&self, i: usize) -> f64 {
        LABEL_AT + self.entries[i].label.size[0] + LABEL_END
    }

    /// A card, or a tile's content: its whole size.
    fn content_size(&self, i: usize) -> [f64; 2] {
        let [w, h] = self.entries[i].content.size;
        match self.setup.variant {
            Variant::Pills => [w + 2.0 * CARD_PAD, h + 2.0 * CARD_PAD],
            Variant::Tiles => [self.room.w - 2.0 * (LINE + SIDE), h + OVER],
        }
    }

    fn trigger_height(&self, i: usize) -> f64 {
        self.entries[i].label.size[1].max(LINES) + 2.0 * OVER
    }

    /// The panel's height, and the space it takes back under it.
    fn panel_height(&self, i: usize) -> [f64; 2] {
        let s = &self.states[i];
        if !s.there {
            [0.0; 2]
        } else if s.settled {
            [self.content_size(i)[1], 0.0]
        } else {
            [written(s.height.x.max(0.0)), written(s.height.x.min(0.0))]
        }
    }

    fn size(&self, i: usize) -> [f64; 2] {
        let s = &self.states[i];
        match self.setup.variant {
            Variant::Pills if s.moving => [written(s.width.x), written(s.tall.x)],
            Variant::Pills if s.open => self.content_size(i),
            Variant::Pills => [self.label_width(i), PILL],
            Variant::Tiles => {
                let [tall, back] = self.panel_height(i);
                let h = 2.0 * LINE + self.trigger_height(i) + tall + back;
                [self.room.w, h.max(2.0 * LINE)]
            }
        }
    }

    /// The space over and under a tile, its top and its bottom corners, where it rests.
    fn rest(&self, i: usize) -> [f64; 4] {
        let open = |i: usize| self.states[i].open;
        let last = self.states.len() - 1;
        let (above, below) = (i > 0 && open(i - 1), i < last && open(i + 1));
        let round = |yes: bool| if yes { CORNER } else { 0.0 };
        [
            match (open(i), i == 0 || above) {
                (true, _) => GAP,
                (false, true) => 0.0,
                (false, false) => -LINE,
            },
            if open(i) { GAP } else { 0.0 },
            round(open(i) || i == 0 || above),
            round(open(i) || i == last || below),
        ]
    }

    /// What is written on a tile while any of it moves, and what its classes say once it rests.
    fn edges(&self, i: usize) -> [f64; 4] {
        let edges = &self.states[i].edges;
        if edges.iter().all(|s| s.x == s.to) {
            return self.rest(i);
        }
        let [over, under, top, bottom] = edges.map(|s| s.x);
        [
            written(over),
            written(under),
            fixed(top.max(0.0)),
            fixed(bottom.max(0.0)),
        ]
    }

    /// Where every item is.
    fn places(&self) -> Vec<(Rect, Corners)> {
        let tiles = self.setup.variant == Variant::Tiles;
        let n = self.entries.len();
        let spaces: Vec<[f64; 4]> = (0..n)
            .map(|i| match tiles {
                true => self.edges(i),
                false => [if i > 0 { APART } else { 0.0 }, 0.0, ROUND, ROUND],
            })
            .collect();
        let sizes: Vec<[f64; 2]> = (0..n).map(|i| self.size(i)).collect();
        let all: f64 = spaces
            .iter()
            .zip(&sizes)
            .map(|(s, z)| s[0] + z[1] + s[1])
            .sum();
        let free = self.room.h - all;
        let mut y = self.room.y
            + match self.align {
                Align::Start => 0.0,
                Align::Center => laid(free / 2.0),
                Align::End => free,
            };
        spaces
            .iter()
            .zip(&sizes)
            .map(|([over, under, top, bottom], [w, h])| {
                y += over;
                let at = Rect::new(self.room.x, y, *w, *h);
                y += h + under;
                (at, [*top, *top, *bottom, *bottom])
            })
            .collect()
    }

    /// Every item as it is on this frame.
    pub fn looks(&self) -> Vec<Look> {
        let pills = self.setup.variant == Variant::Pills;
        let still = self.states.iter().zip(self.places()).enumerate();
        still
            .map(|(i, (s, (at, corners)))| {
                let [label, content] = [&s.label, &s.content].map(|t| t.value(self.now));
                let [w, h] = self.content_size(i);
                if pills {
                    return Look {
                        at,
                        corners,
                        label: Rect::new(at.x, at.y, self.label_width(i), PILL),
                        // (Disabled, it is not faded but only hidden, once it would have been.)
                        label_opacity: match self.off(i) {
                            true if s.open && !s.label.moving(self.now) => 0.0,
                            true => OFF,
                            false => label,
                        },
                        label_scale: if self.calm { 1.0 } else { 0.9 + 0.1 * label },
                        panel: Rect::new(at.x, at.y, w, h),
                        there: s.there,
                        opacity: content,
                        down: if self.calm {
                            0.0
                        } else {
                            RISE * (1.0 - content)
                        },
                        ..Look::default()
                    };
                }
                let inside = Rect::new(at.x + LINE + SIDE, at.y + LINE, w, self.trigger_height(i));
                Look {
                    at,
                    corners,
                    label: inside,
                    label_opacity: if self.off(i) { OFF } else { 1.0 },
                    label_scale: 1.0,
                    turned: 180.0 * label,
                    panel: Rect::new(inside.x, inside.y + inside.h, w, self.panel_height(i)[0]),
                    there: s.there,
                    opacity: content,
                    blur: HAZE * (1.0 - content),
                    ..Look::default()
                }
            })
            .collect()
    }

    /// A control: its opacity and its scale.
    pub fn control_look(&self, what: Control) -> Option<[f64; 2]> {
        let k = self.knobs.iter().find(|k| k.what == what)?;
        let [fade, grow] = k.shown.map(|t| t.value(self.now));
        Some([fade, if self.calm { 1.0 } else { 0.9 + 0.1 * grow }])
    }

    // ── Motion ──

    /// Puts every item where it rests, and its glass with it.
    fn settle(&mut self, engine: &mut Engine) {
        let variant = self.setup.variant;
        if self.states.len() != self.entries.len() {
            self.states = self
                .entries
                .iter()
                .map(|e| State::rest(self.open.contains(&e.id), variant))
                .collect();
        }
        for i in 0..self.states.len() {
            let rest = self.rest(i);
            let s = &mut self.states[i];
            if s.edges.iter().all(Spring::rests) {
                s.edges = rest.map(Spring::at);
            }
        }
        let make = self.make();
        for e in &self.entries {
            let v = engine
                .views
                .entry(e.id)
                .or_insert_with(|| View::new(make.clone()));
            v.make = make.clone();
            (v.pull, v.visible) = (false, true);
        }
        self.follow(engine, true);
    }

    /// The glass follows its host: where it is, its whole px, its corners. `tell`: a pill or a tile moves, and every
    /// glass whose host is elsewhere than when it was last told reads it again (`follow`): a control too, as the span
    /// around it grows.
    fn follow(&mut self, engine: &mut Engine, tell: bool) {
        let surface = self.setup.behind;
        let near = |v: f64| (v * 100.0).round();
        for (i, (at, corners)) in self.places().into_iter().enumerate() {
            let stirred = std::mem::take(&mut self.states[i].stirred);
            if let Some(v) = engine.views.get_mut(&self.entries[i].id) {
                // (Glass whose host has changed or has been pushed along reads its surroundings again, and no other does.)
                let told = Some([at.x, at.y, at.w, at.h].map(near));
                if tell && (stirred || self.states[i].placed != told) {
                    self.states[i].placed = told;
                    v.again();
                }
                v.host = Some(Host::of(at, corners, surface));
                (v.wide, v.tall) = (Some(at.w), Some(at.h));
                v.disabled = self.off(i);
            }
        }
        for i in 0..self.knobs.len() {
            let what = self.knobs[i].what;
            let scale = self.control_look(what).map_or(1.0, |look| look[1]);
            let off = !self.usable(what);
            let k = &mut self.knobs[i];
            if let Some(v) = engine.views.get_mut(&k.id) {
                let (at, side) = (k.place(), DISC * scale);
                let corner = |v: f64| near(v + (DISC - side) / 2.0);
                let told = Some([corner(at.x), corner(at.y), near(side), near(side)]);
                if tell && k.placed != told {
                    k.placed = told;
                    v.again();
                }
                v.host = Some(Host::of(k.place(), [DISC; 4], surface));
                // (The span around it grows: see CONTROL.)
                v.size = scale;
                v.read = v.read.wrapping_add(u32::from(v.disabled != off));
                v.disabled = off;
            }
        }
    }

    /// What is open has changed: every item heads for its new rest.
    fn aim(&mut self, engine: &mut Engine) {
        let (now, still) = (self.now, engine.still);
        let tiles = self.setup.variant == Variant::Tiles;
        let (mut came, mut went) = (None, None);
        for i in 0..self.entries.len() {
            let (id, open) = (self.entries[i].id, self.open.contains(&self.entries[i].id));
            let was = self.states[i];
            if open != was.open {
                self.states[i].stirred = true;
                *if open { &mut came } else { &mut went } = Some(id);
                self.show(i, open, still);
                // What opens is lit softly, all of it, at the size it has before the first frame (`lightGlass`).
                let mut size = self.size(i);
                if tiles && !was.there {
                    size[1] += self.content_size(i)[1];
                }
                if open
                    && !(tiles && still)
                    && let Some(v) = engine.views.get_mut(&id)
                {
                    v.strike(None, Some(size.map(whole)), false, false);
                }
                if !tiles {
                    self.head(i, still);
                }
            }
        }
        if tiles {
            self.part(still);
        }
        let shown = !self.open.is_empty();
        for k in &mut self.knobs {
            let to = f64::from(u8::from(shown));
            let [fade, grow] = control_way(shown);
            fade.take(&mut k.shown[0], to, now, false);
            grow.take(&mut k.shown[1], to, now, still);
        }
        self.follow(engine, true);
        self.hand_on(came, went, engine);
    }

    /// An item's label and content come and go, all in CSS.
    fn show(&mut self, i: usize, open: bool, still: bool) {
        let (now, quick) = (self.now, self.setup.quick);
        let pills = self.setup.variant == Variant::Pills;
        let s = &mut self.states[i];
        s.open = open;
        let to = f64::from(u8::from(open));
        let long = match (pills, quick) {
            (true, false) => 0.45,
            (true, true) => 0.25,
            (false, false) => 0.7,
            (false, true) => 0.4,
        };
        let seen = Way::new(long, 0.0, LINEAR);
        if pills {
            label_way(!open, quick).take(&mut s.label, 1.0 - to, now, false);
        } else {
            ARROW_TURN.take(&mut s.label, to, now, still);
        }
        if open {
            if !s.there {
                (s.seen, s.content) = (Transition::at(1.0), Transition::at(0.0));
            }
            seen.take(&mut s.seen, 1.0, now, still);
            (s.there, s.starting) = (true, true);
        } else {
            let way = if pills {
                card_way(false, quick)
            } else {
                ANSWER
            };
            way.take(&mut s.content, 0.0, now, still && !pills);
            seen.take(&mut s.seen, 0.0, now, still);
            s.starting = false;
        }
    }

    /// A pill sets out for its new size, from the size of what it showed to that of what it shows now.
    fn head(&mut self, i: usize, still: bool) {
        let card = self.content_size(i).map(whole);
        let pill = [whole(self.label_width(i)), PILL];
        let time = if self.setup.quick { MORPH_QUICK } else { MORPH };
        let s = &mut self.states[i];
        if !still {
            let (mut to, was) = if s.open { (card, pill) } else { (pill, card) };
            let from = if s.moving {
                // The label of a closed pill is a block in it: caught half way it is as wide as the pill still is,
                // so the pill heads for that width, and takes its own once it has arrived.
                if !s.open {
                    to[0] = whole(written(s.width.x));
                }
                [s.width.x, s.tall.x]
            } else {
                was
            };
            s.width.head(from[0], to[0], time);
            s.tall.head(from[1], to[1], time);
        }
        s.moving = !still;
        self.running |= s.moving;
    }

    /// The tiles part, or close up again.
    fn part(&mut self, still: bool) {
        for i in 0..self.states.len() {
            let rest = self.rest(i);
            let full = whole(self.content_size(i)[1]);
            let s = &mut self.states[i];
            for (spring, to) in s.edges.iter_mut().zip(rest) {
                spring.to = to;
            }
            if s.open {
                // From wherever the panel is. (An open tile at rest keeps its own height.)
                if !s.settled {
                    s.height.to = full;
                }
            } else {
                // One at rest comes down from the height it has; one caught half way turns where it is.
                if s.settled {
                    s.height = Spring::at(full);
                    s.settled = false;
                }
                s.height.to = 0.0;
            }
            if still {
                s.height = Spring::at(s.height.to);
                s.edges = s.edges.map(|e| Spring::at(e.to));
                s.settled = s.open;
            }
            self.running |= !(s.height.rests() && s.edges.iter().all(Spring::rests));
        }
    }

    /// Focus follows the card: into the one a pill has just opened, and back to the pill when its card closes
    /// and no other opens. The up and down buttons keep it. A tile's label keeps it too.
    fn hand_on(&mut self, came: Option<Id>, went: Option<Id>, engine: &mut Engine) {
        let Some(focus) = self.focus else { return };
        let to = match (self.setup.variant, focus, came, went) {
            (Variant::Pills, Focus::Label(_), Some(id), _) => Focus::Card(id),
            (_, Focus::Card(id), _, Some(gone)) if id == gone => Focus::Label(id),
            (Variant::Pills, Focus::Control(_), _, Some(id)) if self.open.is_empty() => {
                Focus::Label(id)
            }
            _ => return,
        };
        self.look_at(to, engine);
    }

    fn look_at(&mut self, to: Focus, engine: &mut Engine) {
        if self.focus != Some(to) {
            engine.blur();
        }
        self.focus = Some(to);
    }

    /// All that runs in CSS.
    fn transitions(&mut self) -> impl Iterator<Item = &mut Transition> {
        let items = self.states.iter_mut();
        let knobs = self.knobs.iter_mut().flat_map(|k| k.shown.iter_mut());
        items
            .flat_map(|s| [&mut s.seen, &mut s.label, &mut s.content])
            .chain(knobs)
    }

    // ── Where the pointer is ──

    fn shown(&self) -> bool {
        !self.open.is_empty()
    }

    fn hit(&self, at: [f64; 2]) -> Option<Focus> {
        let knob = self
            .knobs
            .iter()
            .find(|k| self.shown() && k.place().grown(REACH).hit(&[0.0; 4], &Matrix::ONE, at));
        if let Some(k) = knob {
            return Some(Focus::Control(k.what));
        }
        let looks = self.looks();
        let on = looks.iter().zip(&self.entries).zip(&self.states);
        on.rev().find_map(|((l, e), s)| {
            if !l.at.hit(&l.corners, &Matrix::ONE, at) {
                return None;
            }
            // An open card lies over its pill's label, and one on its way out lets the pointer through.
            match (self.setup.variant, s.open) {
                (Variant::Pills, true) => Some(Focus::Card(e.id)),
                (Variant::Pills, false) => {
                    let label = l.label.hit(&[ROUND; 4], &Matrix::ONE, at);
                    label.then_some(Focus::Label(e.id))
                }
                _ if l.label.hit(&[0.0; 4], &Matrix::ONE, at) => Some(Focus::Label(e.id)),
                _ => Some(Focus::Card(e.id)),
            }
        })
    }

    /// The glass of a part, unless it takes no press.
    fn lit(&self, what: Focus) -> Option<Id> {
        match what {
            Focus::Label(id) | Focus::Card(id) => {
                self.index(id).filter(|i| !self.off(*i)).map(|_| id)
            }
            Focus::Control(c) => self
                .knobs
                .iter()
                .find(|k| k.what == c && self.usable(c))
                .map(|k| k.id),
        }
    }

    /// The pointer is over another control than before.
    fn hover(&mut self, engine: &mut Engine) {
        let over = self.pointer.and_then(|at| self.hit(at));
        let over = match over {
            Some(Focus::Control(c)) => self.knobs.iter().find(|k| k.what == c).map(|k| k.id),
            _ => None,
        };
        if over != self.over {
            if let Some(id) = self.over {
                engine.leave(id);
            }
            if let Some(id) = over {
                engine.enter(id);
            }
            self.over = over;
        }
    }

    fn act(&mut self, what: Focus, engine: &mut Engine) -> bool {
        match what {
            Focus::Label(id) => self.toggle(id, engine),
            Focus::Card(_) => false,
            Focus::Control(c) => self.control(c, engine),
        }
    }

    fn key(&mut self, key: Key, down: bool, shift: bool, engine: &mut Engine) -> bool {
        let Some(focus) = self.focus else {
            return false;
        };
        match (key, down) {
            (Key::Enter | Key::Space, _) => {
                if down {
                    self.ring = true;
                }
                // The light of a key is a button's alone: a label is in its glass, and not around it.
                if let Focus::Control(_) = focus
                    && let Some(id) = self.lit(focus)
                {
                    engine.key(id, down);
                }
                // Enter presses a button as it goes down, Space as it comes up.
                if (key == Key::Enter) == down {
                    self.act(focus, engine);
                }
                true
            }
            (Key::Escape, true) if self.setup.variant == Variant::Pills => {
                self.ring = true;
                self.close(engine)
            }
            (Key::Tab, true) => {
                self.ring = true;
                let to = self.beside(focus, shift);
                match to {
                    Some(to) => self.look_at(to, engine),
                    None => self.focus = None,
                }
                to.is_some()
            }
            _ => false,
        }
    }

    /// The part Tab goes to next, in the page's order: the up and down buttons, the labels, the close button.
    pub fn beside(&self, from: Focus, back: bool) -> Option<Focus> {
        let knob = |what: Control| {
            let there = self.shown() && self.knobs.iter().any(|k| k.what == what);
            (Focus::Control(what), there)
        };
        let mut order = vec![knob(Control::Previous), knob(Control::Next)];
        for (e, s) in self.entries.iter().zip(&self.states) {
            let hidden = self.setup.variant == Variant::Pills && s.open;
            order.push((Focus::Label(e.id), !hidden));
            // (It takes the focus, but not from Tab.)
            order.push((Focus::Card(e.id), false));
        }
        order.push(knob(Control::Close));
        let at = order.iter().position(|(f, _)| *f == from)?;
        let free = |(f, free): &(Focus, bool)| free.then_some(*f);
        if back {
            order[..at].iter().rev().find_map(free)
        } else {
            order[at + 1..].iter().find_map(free)
        }
    }
}

impl Component for Accordion {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        match event {
            Event::Move(at) => {
                engine.pointer(*at);
                self.pointer = Some(*at);
                self.hover(engine);
                true
            }
            Event::Gone => {
                engine.pointer_gone();
                self.pointer = None;
                self.hover(engine);
                true
            }
            Event::Down(at) => {
                engine.pointer(*at);
                self.pointer = Some(*at);
                self.hover(engine);
                let hit = self.hit(*at);
                self.pressed = hit;
                self.ring = false;
                match hit {
                    // A tile's answer takes no focus; a card does.
                    Some(Focus::Card(_)) if self.setup.variant == Variant::Tiles => {
                        self.focus = None;
                    }
                    Some(to) => self.look_at(to, engine),
                    None => self.focus = None,
                }
                let lit = hit.and_then(|hit| self.lit(hit));
                if let Some(id) = lit {
                    engine.down(id, *at, None);
                }
                hit.is_some()
            }
            Event::Up(at) => {
                engine.pointer(*at);
                engine.up();
                self.pointer = Some(*at);
                self.hover(engine);
                let Some(pressed) = self.pressed.take() else {
                    return false;
                };
                if self.hit(*at) == Some(pressed) {
                    self.act(pressed, engine);
                }
                true
            }
            Event::Key { key, down, shift } => self.key(*key, *down, *shift, engine),
            Event::Wheel(..) | Event::Text(_) => false,
        }
    }

    fn step(&mut self, Tick { now, dt, still }: Tick, engine: &mut Engine) -> bool {
        // What was changed after the last frame sets out with this one, not back when nothing was drawn.
        let (last, late) = (self.now, (now - self.now - dt).max(0.0));
        self.transitions().for_each(|t| t.hold_back(last, late));
        let (pills, quick) = (self.setup.variant == Variant::Pills, self.setup.quick);
        for s in &mut self.states {
            if std::mem::take(&mut s.starting) {
                let way = if pills { card_way(true, quick) } else { ANSWER };
                way.take(&mut s.content, 1.0, now, still && !pills);
            }
        }
        let ran = self.running;
        if ran {
            let feel = {
                let [stiffness, bouncy, flat] = if quick { TILES_QUICK } else { TILES };
                [stiffness, if self.setup.bounce { bouncy } else { flat }]
            };
            self.running = false;
            for s in &mut self.states {
                if pills {
                    if s.moving {
                        // (Both sides are stepped.)
                        let (wide, tall) = (s.width.walk(dt), s.tall.walk(dt));
                        (s.moving, s.stirred) = (wide || tall, true);
                    }
                    self.running |= s.moving;
                } else {
                    s.stirred = !s.height.rests() || !s.edges.iter().all(Spring::rests);
                    let height = s.height.step(feel, dt);
                    let mut edges = false;
                    for e in &mut s.edges {
                        edges |= e.step(feel, dt);
                    }
                    if !height && s.height.to > 0.0 {
                        // From here the content keeps its own height.
                        s.settled = true;
                    }
                    self.running |= height || edges;
                }
            }
        }
        (self.now, self.calm) = (now, still);
        self.follow(engine, ran);
        for s in &mut self.states {
            if s.there && !s.open && !s.seen.moving(now) && !s.content.moving(now) {
                s.there = false;
            }
        }
        self.running
    }

    fn waits(&self) -> bool {
        let moving = |t: &Transition| t.moving(self.now);
        let items = |s: &State| s.starting || [s.seen, s.label, s.content].iter().any(moving);
        self.states.iter().any(items) || self.knobs.iter().any(|k| k.shown.iter().any(moving))
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let looks = self.looks();
        // (TILES and PILLS: the items are left out of each other's pictures, and the buttons out of the pills'.)
        let pills = self.setup.variant == Variant::Pills;
        let items = self.entries.iter().map(|e| e.id);
        let knobs = self.knobs.iter().map(|k| k.id).filter(|_| pills);
        let all: Vec<Id> = items.chain(knobs).collect();
        for e in &self.entries {
            scene.excepts.insert(e.id, all.clone());
        }
        for k in self.knobs.iter().filter(|k| k.what != Control::Close) {
            self.paint_control(k, engine, scene);
        }
        for (i, look) in looks.iter().enumerate() {
            let id = self.entries[i].id;
            // (`inset-0` is measured from inside the border, which a tile has and a pill, with its ring, has not. The corners are
            // inherited as they are.)
            let border = if pills { 0.0 } else { 1.0 };
            scene.within(Owner::Host(id), |scene| {
                scene.items.push(Item::Shadow {
                    of: look.at.grown(-border),
                    corners: look.corners,
                    by: [0.0, 1.0],
                    blur: 2.0,
                    spread: 0.0,
                    color: with_alpha([0.0; 3], 0.05),
                    inset: false,
                });
                scene.glass(id);
                match self.setup.variant {
                    Variant::Pills => self.paint_pill(i, look, scene),
                    Variant::Tiles => self.paint_tile(i, look, scene),
                }
            });
        }
        for k in self.knobs.iter().filter(|k| k.what == Control::Close) {
            self.paint_control(k, engine, scene);
        }
    }
}

/// One of the `<svg>` icons, in one colour. `matrix` is its own transform.
fn icon(picture: PictureId, at: Rect, color: Rgba, matrix: Matrix, scene: &mut Scene) {
    let svg = Group {
        svg: Some(at),
        matrix,
        ..Group::default()
    };
    scene.group(svg, |s| s.items.push(Item::Ink(picture, at, color)));
}

impl Accordion {
    fn ink(&self, a: f64) -> Rgba {
        if self.setup.dark {
            hex(0xffffff, a)
        } else {
            hex(0x171717, a)
        }
    }

    /// The focus shows on this part.
    fn ringed(&self, what: Focus) -> bool {
        self.ring && self.focus == Some(what)
    }

    /// What a pill shows is cut to its shape while it grows: its label, and the card's content.
    fn paint_pill(&self, i: usize, look: &Look, scene: &mut Scene) {
        let (e, s) = (&self.entries[i], &self.states[i]);
        let ink = self.ink(1.0);
        let clip = Group {
            clip: Some((look.at, look.corners)),
            ..Group::default()
        };
        scene.group(clip, |scene| {
            let l = look.label;
            if look.label_opacity > 0.0 {
                let how = Group {
                    matrix: Matrix::about([l.x, l.y + l.h / 2.0], [look.label_scale; 2], [0.0; 2]),
                    opacity: look.label_opacity,
                    ..Group::default()
                };
                scene.group(how, |scene| {
                    let plus = Rect::new(l.x + PLUS.x, l.y + PLUS.y, PLUS.w, PLUS.h);
                    icon(self.setup.icons.plus, plus, ink, Matrix::ONE, scene);
                    let at = [l.x + LABEL_AT, l.y + (l.h - e.label.size[1]) / 2.0];
                    e.label.paint(at, ink, scene);
                    if self.ringed(Focus::Label(e.id)) {
                        scene.within(Owner::Skip, |s| s.line(l, ROUND, 2.0, RING));
                    }
                });
            }
            if look.there {
                let p = look.panel;
                let how = Group {
                    matrix: Matrix::shift(0.0, look.down),
                    opacity: look.opacity,
                    ..Group::default()
                };
                if look.opacity > 0.0 {
                    scene.group(how, |scene| {
                        e.content
                            .paint([p.x + CARD_PAD, p.y + CARD_PAD], ink, scene);
                    });
                }
                if s.open && self.ringed(Focus::Card(e.id)) {
                    scene.within(Owner::Skip, |s| s.line(p, ROUND, 2.0, RING));
                }
            }
        });
    }

    fn paint_tile(&self, i: usize, look: &Look, scene: &mut Scene) {
        let e = &self.entries[i];
        let l = look.label;
        let over = self
            .pointer
            .is_some_and(|at| self.hit(at) == Some(Focus::Label(e.id)));
        let how = Group {
            opacity: look.label_opacity,
            ..Group::default()
        };
        scene.group(how, |scene| {
            let words = match &e.underlined {
                Some(words) if over && !self.off(i) => words,
                _ => &e.label,
            };
            words.paint([l.x, l.y + OVER], self.ink(1.0), scene);
            let arrow = Rect::new(l.x + l.w - ARROW, l.y + OVER + 4.0, ARROW, ARROW);
            let clear = Group {
                opacity: 0.6,
                ..Group::default()
            };
            scene.group(clear, |scene| {
                let turned = Matrix::turned(arrow.middle(), look.turned.to_radians());
                icon(self.setup.icons.arrow, arrow, self.ink(1.0), turned, scene);
            });
            if self.ringed(Focus::Label(e.id)) {
                // (`rounded-lg`.)
                ring(l, 8.0, scene);
            }
        });
        if look.there && look.panel.h > 0.0 && look.opacity > 0.0 {
            let clip = Group {
                clip: Some((look.panel, [0.0; 4])),
                ..Group::default()
            };
            scene.group(clip, |scene| {
                let how = Group {
                    opacity: look.opacity,
                    blur: look.blur,
                    ..Group::default()
                };
                scene.group(how, |scene| {
                    let at = [look.panel.x, look.panel.y];
                    e.content.paint(at, self.ink(0.7), scene);
                });
            });
        }
    }

    fn paint_control(&self, k: &Knob, engine: &Engine, scene: &mut Scene) {
        let [fade, scale] = self.control_look(k.what).unwrap_or_default();
        if fade <= 0.0 {
            return;
        }
        let at = k.place();
        let on = self.usable(k.what);
        let how = Group {
            matrix: Matrix::about(at.middle(), [scale; 2], [0.0; 2]),
            opacity: fade * if on { 1.0 } else { OFF },
            ..Group::default()
        };
        scene.group(how, |scene| {
            scene.within(Owner::Host(k.id), |scene| {
                scene.glass(k.id);
                let matrix = engine.views.get(&k.id).map_or(Matrix::ONE, View::carry);
                let how = Group {
                    matrix,
                    ..Group::default()
                };
                scene.group(how, |scene| {
                    let arrow = at.grown((ICON - DISC) / 2.0);
                    let which = CONTROLS.iter().position(|c| *c == k.what).unwrap_or(0);
                    let picture = self.setup.icons.controls[which];
                    icon(picture, arrow, self.ink(1.0), Matrix::ONE, scene);
                });
                if self.ringed(Focus::Control(k.what)) {
                    ring_on(at, DISC / 2.0, matrix, scene);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: Id, tall: f64) -> Entry {
        Entry {
            id,
            label: Words::whole(0, [60.0, 24.0], ""),
            content: Words::whole(0, [344.0, tall], ""),
            ..Entry::default()
        }
    }

    fn made(
        variant: Variant,
        change: impl FnOnce(&mut Setup, &mut Vec<Entry>),
    ) -> (Accordion, Engine) {
        let mut engine = Engine::default();
        let mut setup = Setup {
            variant,
            ..Setup::default()
        };
        let mut entries: Vec<Entry> = (0..4).map(|id| entry(id, 48.0)).collect();
        change(&mut setup, &mut entries);
        let room = Rect::new(0.0, 0.0, 448.0, 480.0);
        let it = Accordion::new(setup, entries, room, Align::Center, &mut engine);
        (it, engine)
    }

    fn run(it: &mut Accordion, engine: &mut Engine, from: f64, seconds: f64) -> f64 {
        let frames = (seconds * 100.0) as usize;
        for i in 1..=frames {
            engine.frame_with(from + i as f64 / 100.0, &mut [&mut *it]);
        }
        from + seconds
    }

    fn press(it: &mut Accordion, engine: &mut Engine, key: Key) {
        for down in [true, false] {
            let event = Event::Key {
                key,
                down,
                shift: false,
            };
            it.event(&event, engine);
        }
    }

    #[test]
    fn one_is_open_or_several() {
        let (mut it, mut engine) = made(Variant::Tiles, |_, _| {});
        assert!(it.toggle(1, &mut engine) && it.toggle(2, &mut engine));
        assert_eq!(it.open(), [2]);
        assert!(it.toggle(2, &mut engine) && it.open().is_empty() && it.changed() && !it.changed());
        let (mut it, mut engine) = made(Variant::Tiles, |s, _| s.multiple = true);
        assert!(it.toggle(1, &mut engine) && it.toggle(0, &mut engine));
        assert_eq!(it.open(), [1, 0]);
        let (mut it, mut engine) = made(Variant::Tiles, |s, _| s.collapsible = false);
        assert!(it.toggle(1, &mut engine));
        assert!(!it.toggle(1, &mut engine) && !it.close(&mut engine));
        assert_eq!(it.open(), [1]);
    }

    #[test]
    fn a_step_passes_over_what_is_disabled() {
        let (mut it, mut engine) = made(Variant::Pills, |_, e| e[1].disabled = true);
        assert!(!it.toggle(1, &mut engine));
        assert!(it.toggle(0, &mut engine));
        assert!(!it.usable(Control::Previous));
        assert!(it.control(Control::Next, &mut engine));
        assert_eq!(it.open(), [2]);
        assert!(it.control(Control::Previous, &mut engine));
        assert_eq!(it.open(), [0]);
    }

    /// Glass is told of its host while something moves and the host with it, and then no more: told again, it would
    /// put off the picture that it takes where it rests. A control is told too, as the span around it grows.
    #[test]
    fn glass_at_rest_is_left_alone() {
        let (it, mut engine) = made(Variant::Pills, |_, e| e[2].label.size[0] = 60.3);
        let mut it = it.with_control(Control::Close, 9, [0.0; 2], &mut engine);
        let read = |engine: &Engine| [1, 2, 9].map(|id| engine.views[&id].read);
        let rests = read(&engine);
        let now = run(&mut it, &mut engine, 0.0, 0.3);
        assert_eq!(read(&engine), rests);
        assert!(it.toggle(1, &mut engine));
        let now = run(&mut it, &mut engine, now, 1.5);
        let moved = read(&engine);
        assert!(moved.iter().zip(rests).all(|(a, b)| a - b > 5), "{moved:?}");
        run(&mut it, &mut engine, now, 0.3);
        assert_eq!(read(&engine), moved);
    }

    /// The open tile goes past its height before it rests, and keeps the distance of its neighbours.
    #[test]
    fn tiles_part_with_a_bounce() {
        let (mut it, mut engine) = made(Variant::Tiles, |_, _| {});
        let now = run(&mut it, &mut engine, 0.0, 0.1);
        let shut = it.looks()[0].at.h;
        it.toggle(1, &mut engine);
        let mut most: f64 = 0.0;
        for i in 1..200 {
            engine.frame_with(now + f64::from(i) / 100.0, &mut [&mut it]);
            most = most.max(it.looks()[1].at.h);
        }
        let looks = it.looks();
        let rest = shut + 48.0 + OVER;
        assert!(most > rest + 1.0, "{most}");
        assert_eq!(looks[1].at.h, rest);
        let gap = looks[1].at.y - looks[0].at.y - looks[0].at.h;
        assert_eq!(gap, GAP);
        assert_eq!(looks[0].corners, [CORNER; 4]);
        assert_eq!(looks[2].corners, [CORNER, CORNER, 0.0, 0.0]);
        assert!(!it.running && !it.waits());
    }

    /// Without motion everything is at its rest on the next frame.
    #[test]
    fn reduced_motion_jumps() {
        let (mut it, mut engine) = made(Variant::Tiles, |_, _| {});
        engine.still = true;
        let now = run(&mut it, &mut engine, 0.0, 0.05);
        it.toggle(3, &mut engine);
        run(&mut it, &mut engine, now, 0.02);
        let look = it.looks()[3];
        assert_eq!((look.turned, look.opacity, look.blur), (180.0, 1.0, 0.0));
        assert!(look.panel.h > 48.0 && !it.waits());
    }

    #[test]
    fn keys_go_through_it() {
        let (mut it, mut engine) = made(Variant::Pills, |_, _| {});
        let controls = [Control::Previous, Control::Next, Control::Close];
        for (i, c) in controls.into_iter().enumerate() {
            it = it.with_control(c, 10 + i as Id, [600.0, 50.0 * i as f64], &mut engine);
        }
        it.set_focus(Some(Focus::Label(0)), true);
        press(&mut it, &mut engine, Key::Tab);
        assert_eq!(it.focus(), Some(Focus::Label(1)));
        press(&mut it, &mut engine, Key::Space);
        assert_eq!(it.open(), [1]);
        run(&mut it, &mut engine, 0.0, 1.0);
        // The card takes the focus. Tab goes past its own label, which is away.
        assert_eq!(it.focus(), Some(Focus::Card(1)));
        assert_eq!(it.beside(Focus::Card(1), true), Some(Focus::Label(0)));
        assert_eq!(
            it.beside(Focus::Label(3), false),
            Some(Focus::Control(Control::Close))
        );
        assert_eq!(
            it.beside(Focus::Label(0), true),
            Some(Focus::Control(Control::Next))
        );
        press(&mut it, &mut engine, Key::Escape);
        assert!(it.open().is_empty());
        assert_eq!(it.focus(), Some(Focus::Label(1)));
        assert_eq!(it.beside(Focus::Label(3), false), None);
    }

    #[test]
    fn a_press_lands_inside_the_round_corners() {
        let (mut it, mut engine) = made(Variant::Pills, |_, _| {});
        run(&mut it, &mut engine, 0.0, 0.05);
        let at = it.looks()[2].at;
        assert_eq!(it.hit([at.x + 1.0, at.y + 1.0]), None);
        assert_eq!(it.hit(at.middle()), Some(Focus::Label(2)));
        it.event(&Event::Down(at.middle()), &mut engine);
        it.event(&Event::Up([at.x, at.y - 30.0]), &mut engine);
        assert!(it.open().is_empty(), "let go outside");
        it.event(&Event::Down(at.middle()), &mut engine);
        it.event(&Event::Up(at.middle()), &mut engine);
        assert_eq!(it.open(), [2]);
    }

    #[test]
    fn odd_input_is_survived() {
        for variant in [Variant::Pills, Variant::Tiles] {
            let (mut it, mut engine) = made(variant, |_, e| e.clear());
            it.set_open(&[7], &mut engine);
            it.close(&mut engine);
            press(&mut it, &mut engine, Key::Escape);
            it.event(&Event::Down([f64::NAN; 2]), &mut engine);
            run(&mut it, &mut engine, 0.0, 0.1);
            it.paint(&engine, &mut Scene::default());
            it.set_entries(vec![entry(7, f64::NAN), entry(8, -5.0)], &mut engine);
            it.toggle(8, &mut engine);
            run(&mut it, &mut engine, 1.0, 1.0);
            it.paint(&engine, &mut Scene::default());
        }
    }
}
