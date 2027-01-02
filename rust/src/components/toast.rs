//! `GlassToaster` and `GlassToast` (glass-toast.tsx): news that arrives on the page. The page leans in
//! towards the place the toast is about to stand, the toast comes up out of it, and a ripple runs out as the page
//! lets go ([`super::gather`]). Toasts pile up behind the newest one. Press the pile and it opens into a list under
//! a header of two glass buttons: one shows less (the list folds back into the pile), one clears it. Each toast is
//! swiped away, closed from its corner, or leaves by itself.
//!
//! The queue and its timers, the measures of the stack and the swipe are UI SDK's in the original
//! (its `toast`); they are worked out here as it does, so that the same input gives the same stack. Those parts are
//! rewritten in Rust from `@ui-sdk/core` 0.1.0-beta.13 (Copyright 2026 Vercel, Inc., Apache-2.0: see `LICENSE-APACHE`).
//!
//! [`Toaster::show`] puts a toast on, [`Toaster::update`] changes one (a promise: show it as [`Kind::Loading`],
//! then update it to what it came to), and [`Toaster::said`] tells what was pressed and what has gone.
//! The window's focus is the caller's to report ([`Toaster::away`]), and F6 ([`Toaster::focus`]).

use super::accordion::laid;
use super::gather::{GATHER, Options, RunId};
use super::parts::{
    DRAW, Icon, Pill, PillLook, arc, beginning, drawn, grey, ink, inside, ring, scaled, spin,
};
use super::{Component, Event, Key, Tick};
use crate::css::{EASE_OUT, Ease, QUICK_OUT};
use crate::engine::{Engine, Id, News, View};
use crate::layer::{Layer, Make, fixed};
use crate::makes;
use crate::moves::{Moves, TAILWIND, Timing, Way, spring};
use crate::scene::{Group, Item, Matrix, Owner, Paint, Rect, Scene, Words, with_alpha};
use crate::surface::Surface;
use crate::swap::{REVEAL, Reveal};
use crate::view::Rgb;

pub type ToastId = u32;

/// The gap between the toasts of an open stack. (Closed, each toast behind the newest shows 10 px past the one
/// before it and is 5% smaller.)
pub const GAP: f64 = 10.0;
/// The header of an open list: how tall its row is, and the room it takes with the gap under it.
const ROW: f64 = 44.0;
const HEAD: f64 = ROW + 10.0;
/// A toast's corners (`rounded-[22px]`), the line its fallback leaves around it, and the room inside: before, after, above and below.
const CORNERS: f64 = 22.0;
const EDGE: f64 = 1.0;
const PAD: [f64; 3] = [16.0, 12.0, 12.0];
const BETWEEN: f64 = 12.0;
/// The icons of the header's buttons: a small GlassButton has its icons 14 px large, whatever their own class says.
const ICON: f64 = 14.0;
/// How long after a toast is shown the page begins to lean in for it: by then a toast that was only
/// passing through has gone.
const LEAD: f64 = 0.048;
/// The header is kept this long once there is no list to head.
const KEPT: f64 = 0.32;
/// A pointer starts a swipe this far from where it was pressed; the swipe dismisses this far out, or thrown this fast
/// (px per ms) (UI SDK's).
const START: f64 = 8.0;
const FAR: f64 = 40.0;
const THROWN: f64 = 0.3;
/// A press that moved further than this does not open the pile.
const PRESS: f64 = 6.0;

/// The frost of the header's row: it reaches `x` px past the row on either side, `top` px above it and `bottom` px below,
/// and grows from nothing at that edge to `peak` of the toasts' own blur `ramp_x` px in from the sides,
/// `ramp_top` px in from the top and `ramp_bottom` px in from the bottom. It is `layers` layers of
/// the page's own backdrop blur, each more blurred than the one before it and begun a step further in, so the blur
/// grows instead of a blurred page fading in over a sharp one (HAZE).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haze {
    pub x: f64,
    pub top: f64,
    pub bottom: f64,
    pub ramp_x: f64,
    pub ramp_top: f64,
    pub ramp_bottom: f64,
    pub layers: f64,
    pub peak: f64,
}

pub const HAZE: Haze = Haze {
    x: 40.0,
    top: 50.0,
    bottom: 40.0,
    ramp_x: 143.0,
    ramp_top: 120.0,
    ramp_bottom: 0.0,
    layers: 4.0,
    peak: 2.0,
};

/// A toast comes up once the page has leant in half way: `wait` is that share of the lean's time. It then grows
/// from `from` of its size on a spring while it fades up; the page lets go under it as it lands. `haze`: the blur of
/// the ring around the place the page leans in towards (ARRIVE).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrive {
    pub wait: f64,
    pub from: f64,
    pub mass: f64,
    pub stiffness: f64,
    pub damping: f64,
    pub haze: f64,
}

pub const ARRIVE: Arrive = Arrive {
    wait: 0.5,
    from: 0.8,
    mass: 1.0,
    stiffness: 256.0,
    damping: 19.2,
    haze: 40.0,
};

/// A toast goes where it stands: within `time` seconds what it says blurs away (to `blur` px, a fifth of that on the
/// very first frame), and the glass fades as it grows to `scale` of its size (LEAVE).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leave {
    pub time: f64,
    pub blur: f64,
    pub scale: f64,
}

pub const LEAVE: Leave = Leave {
    time: 0.15,
    blur: 10.0,
    scale: 1.03,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Plain,
    Success,
    Info,
    Warning,
    Error,
    Loading,
}

/// What stands before the text.
#[derive(Clone, Default)]
pub enum Mark {
    /// The icon of the toast's kind; a plain toast has none.
    #[default]
    Kind,
    Nothing,
    /// Something of yours (an avatar, an app's mark): its size, and what it paints from its top left.
    Own([f64; 2], Vec<Item>),
}

/// What a toast says. A text is laid out by the caller in the width [`Toaster::room`] gives.
#[derive(Clone)]
pub struct Toast {
    pub kind: Kind,
    /// 14 px semibold, 19.25 px a line.
    pub title: Option<Words>,
    /// 14 px, at 70%.
    pub description: Option<Words>,
    /// The soft pill at the end: 13 px semibold.
    pub action: Option<Words>,
    /// A button of plain text before it.
    pub cancel: Option<Words>,
    pub mark: Mark,
    /// Room above the title and under the description (`py-0.5`).
    pub inset: f64,
    /// Seconds it stays. `None`: the toaster's own, and a loading toast stays until it is updated.
    pub time: Option<f64>,
    /// Whether a swipe or Escape sends it away.
    pub dismissible: bool,
    /// The action leaves the toast where it is (`dismiss: false`).
    pub stays: bool,
    /// The handler of the action, and of the cancel, takes its time (a Promise in the original): the button is pending
    /// and the toast stays until [`Toaster::settle`].
    pub waits: bool,
}

impl Default for Toast {
    fn default() -> Self {
        Self {
            kind: Kind::Plain,
            title: None,
            description: None,
            action: None,
            cancel: None,
            mark: Mark::Kind,
            inset: 2.0,
            time: None,
            dismissible: true,
            stays: false,
            waits: false,
        }
    }
}

impl Toast {
    pub fn new(kind: Kind, title: Words) -> Self {
        Self {
            kind,
            title: Some(title),
            ..Self::default()
        }
    }

    fn mark_size(&self) -> Option<[f64; 2]> {
        match &self.mark {
            Mark::Kind if self.kind == Kind::Plain => None,
            Mark::Kind => Some([20.0; 2]),
            Mark::Nothing => None,
            Mark::Own(size, _) => Some(*size),
        }
    }

    /// How tall the title, the gap between the two and the description are.
    fn lines(&self) -> [f64; 3] {
        let tall = |w: &Option<Words>| w.as_ref().map_or(0.0, |w| w.size[1]);
        let both = self.title.is_some() && self.description.is_some();
        [
            tall(&self.title),
            if both { 2.0 } else { 0.0 },
            tall(&self.description),
        ]
    }

    /// How tall the toast is with room for all it says.
    fn height(&self) -> f64 {
        let text = self.lines().iter().sum::<f64>() + 2.0 * self.inset;
        let button = if self.action.is_some() || self.cancel.is_some() {
            32.0
        } else {
            0.0
        };
        let mark = self.mark_size().map_or(0.0, |s| s[1]);
        text.max(button).max(mark) + 2.0 * (PAD[2] + EDGE)
    }
}

/// Why a toast has gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Timeout,
    Swipe,
    Escape,
    /// The cross in its corner, or its cancel.
    Close,
    Action,
    /// [`Toaster::dismiss`], or the list's Clear.
    Dismissed,
}

/// What the user did, and what became of a toast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    Action(ToastId),
    Cancel(ToastId),
    Gone(ToastId, Why),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    #[default]
    End,
}

/// What can be pressed, or have the keyboard's focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Toast(ToastId),
    Cancel(ToastId),
    Action(ToastId),
    /// The cross in its corner.
    Close(ToastId),
    Less,
    Clear,
}

impl Spot {
    fn toast(self) -> Option<ToastId> {
        match self {
            Self::Toast(id) | Self::Cancel(id) | Self::Action(id) | Self::Close(id) => Some(id),
            Self::Less | Self::Clear => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aim {
    Up,
    Down,
    Left,
    Right,
}

impl Aim {
    /// How far a move goes this way.
    fn of(self, [x, y]: [f64; 2]) -> f64 {
        match self {
            Self::Up => -y,
            Self::Down => y,
            Self::Left => -x,
            Self::Right => x,
        }
    }
    fn sideways(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

struct Entry {
    id: ToastId,
    toast: Toast,
    version: u32,
    time: f64,
}

/// What is left of a toast's time.
#[derive(Clone, Copy, Debug)]
struct Clock {
    id: ToastId,
    version: u32,
    left: f64,
    since: Option<f64>,
}

/// Where a toast is in the stack, as the stack's measures have it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    index: f64,
    offset: f64,
    count: f64,
    stack: f64,
}

/// `data-starting-style`: from when it is made until the second frame after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    /// It gets the room of one that leaves, and comes a frame after that has set out (true: from the next frame on).
    /// It is not on the page yet, but the others make room for it already.
    Called(bool),
    Made,
    Framed,
    Done,
}

/// One toast on the page.
struct Pane {
    id: ToastId,
    view: Id,
    toast: Toast,
    index: usize,
    leaving: bool,
    start: Start,
    /// It counts as arriving until then; the page leans in for it then; and it waits that long to come up.
    arriving: Option<f64>,
    lean: Option<f64>,
    wait: f64,
    /// It goes (`data-ending-style`), and when it has gone (`None` before the frame that begins it).
    ending: Option<Option<f64>>,
    swiped: Option<Aim>,
    swipe: [f64; 2],
    /// How far the pointer has taken it on this frame, which is after its glass was drawn: that follows a frame later.
    slid: [f64; 2],
    swiping: bool,
    /// `--toast-index` and `--toast-offset`; the same as of the last frame, with the stack's measures; and what it keeps on its way out.
    place: Place,
    stood: Place,
    kept: Option<Place>,
    tall: f64,
    at: Moves<2>,
    size: Moves<1>,
    height: Moves<1>,
    clear: Moves<1>,
    inner: Moves<1>,
    blur: Moves<1>,
    corner: Moves<1>,
    corner_size: Moves<1>,
    action: Pill,
    cancel: Pill,
    /// Since when its icon is there.
    drawn: Option<f64>,
}

impl Pane {
    fn held(&self) -> Place {
        self.kept.unwrap_or(self.place)
    }
    fn front(&self) -> bool {
        self.index == 0
    }
}

struct Grip {
    id: ToastId,
    from: [f64; 2],
    /// Whether it goes sideways, once it has begun.
    axis: Option<bool>,
    trail: [([f64; 2], f64); 2],
    moved: bool,
    next: Option<[f64; 2]>,
}

/// A press that may become a click.
#[derive(Clone, Copy)]
struct Press {
    at: [f64; 2],
    spot: Option<Spot>,
    region: bool,
}

/// The header of an open list.
struct Header {
    shown: bool,
    clearing: bool,
    at: Moves<1>,
    clear: Moves<1>,
    /// Show less and Clear: what each shows, and the room beside that.
    faces: [Reveal; 2],
    pads: [Moves<1>; 2],
}

/// How many views a toaster may take, from its first id on: two for its header, the rest for its toasts.
pub const VIEWS: Id = 64;

/// The stack of toasts. Place one on the page.
pub struct Toaster {
    first: Id,
    pub window: [f64; 2],
    /// The colour of the page under it; where that is dark, so is the glass.
    pub page: Rgb,
    pub side: Side,
    pub align: Align,
    /// How many show at once.
    pub most: usize,
    /// It is always a list.
    pub expanded: bool,
    /// The page leans in towards a toast as it arrives, and ripples as it lets go.
    pub gather: bool,
    /// How far the stack keeps from the edges of the screen.
    pub offset: f64,
    /// `w-[min(22.5rem,calc(100vw-2rem))]`.
    pub width: f64,
    /// A name for the list, at the start of its header: 15 px semibold.
    pub title: Option<Words>,
    /// The words on the header's buttons: 13 px semibold.
    pub less: Words,
    pub clear: Words,
    /// Seconds a toast stays.
    pub time: f64,
    /// The toasts' glass: how much tint covers the page (`None`: 0.6 of white on a light page, 0.7 of the controls' grey
    /// on a dark one), and how much the page is frosted.
    pub tint: Option<f64>,
    pub blur: f64,
    /// A glass of your own in its place.
    pub glass: Option<Make>,
    /// The glass of the controls around it: beside `liquid` ones the dark panel is black.
    pub around: Surface,
    pub haze: Haze,
    pub arrive: Arrive,
    pub leave: Leave,
    queue: Vec<Entry>,
    clocks: Vec<Clock>,
    panes: Vec<Pane>,
    ids: ToastId,
    run: Option<RunId>,
    arrived: bool,
    /// It has been laid out anew since the last frame.
    laid: bool,
    /// What moves changes its size too, so the page is laid out on every frame.
    sizing: bool,
    /// The last frame did so.
    look: bool,
    /// The last frame: a browser works out what has changed since with its clock still there, and transitions set out from that.
    was: f64,
    seen: Option<News>,
    listed: bool,
    /// `--toast-front-height`, `--toast-stack-height`, `--toast-count`.
    front: f64,
    stack: f64,
    count: f64,
    header: Option<Header>,
    header_goes: Option<f64>,
    /// What the stack measured while it had a header to show (its height and its count): the header of a list at the bottom stays up
    /// there while the list goes.
    held: (f64, f64),
    /// ... as its header knew it when it was last drawn, for these toasts, those of them that stay, and whether it was open.
    stands: (f64, f64),
    drawn: Option<(usize, usize, bool)>,
    pointer: Option<[f64; 2]>,
    over: Option<Spot>,
    hovered: bool,
    away: bool,
    focus: Option<Spot>,
    by_key: bool,
    press: Option<Press>,
    grip: Option<Grip>,
    said: Vec<Said>,
    now: f64,
    still: bool,
    follow: Follow,
    /// The longest that any of its transitions still has to go.
    left: f64,
    /// Something moves that the engine has no part in, or a toast's time runs.
    waits: bool,
}

/// The glass of a toast is moved by CSS, so nothing tells it: while any may be moving, every host is measured on the
/// engine's frame. A quarter of a second after the last of them came to rest, the measuring stops (`useFollow`).
#[derive(Default)]
struct Follow {
    /// Every host in hundredths of a px.
    placed: Vec<(Id, [i64; 4])>,
    /// Seconds since one of them moved.
    still: f64,
    /// How long what moves still has to go.
    left: f64,
}

impl Follow {
    fn step(&mut self, placed: Vec<(Id, [i64; 4])>, left: f64, dt: f64) -> bool {
        // (With more left than before, something has set out: `transitionrun`.)
        if placed != self.placed || left > self.left + 1e-9 {
            self.still = 0.0;
        } else {
            self.still += dt;
        }
        self.left = (left - dt).max(0.0);
        self.placed = placed;
        !self.placed.is_empty() && self.still < 0.25
    }
}

/// How a toast goes to another place in the stack.
const MOVE: Way = Way::new(0.45, Ease(0.22, 1.0, 0.36, 1.0));

impl Toaster {
    /// `first`: the first of [`VIEWS`] ids of views that are this toaster's alone. `less` and `clear`: the
    /// words of its header's buttons (Show less, Clear).
    pub fn new(first: Id, window: [f64; 2], page: Rgb, less: Words, clear: Words) -> Self {
        Self {
            first,
            window,
            page,
            side: Side::Top,
            align: Align::End,
            most: 3,
            expanded: false,
            gather: true,
            offset: 16.0,
            width: 360.0,
            title: None,
            less,
            clear,
            time: 5.0,
            tint: None,
            blur: 10.25,
            glass: None,
            around: Surface::Hybrid,
            haze: HAZE,
            arrive: ARRIVE,
            leave: LEAVE,
            queue: Vec::new(),
            clocks: Vec::new(),
            panes: Vec::new(),
            ids: 0,
            run: None,
            arrived: false,
            laid: false,
            sizing: false,
            look: false,
            was: 0.0,
            seen: None,
            listed: false,
            front: 0.0,
            stack: 0.0,
            count: 0.0,
            header: None,
            header_goes: None,
            held: (0.0, 1.0),
            stands: (0.0, 1.0),
            drawn: None,
            pointer: None,
            over: None,
            hovered: false,
            away: false,
            focus: None,
            by_key: false,
            press: None,
            grip: None,
            said: Vec::new(),
            now: 0.0,
            still: false,
            follow: Follow::default(),
            left: 0.0,
            waits: false,
        }
    }

    // ---- the queue -------------------------------------------------------------------------

    /// How wide a line of a toast's text may be.
    pub fn room(&self, toast: &Toast) -> f64 {
        let mut room = self.wide() - 2.0 * EDGE - PAD[0] - PAD[1];
        if let Some([w, _]) = toast.mark_size() {
            room -= w + BETWEEN;
        }
        if let Some(w) = &toast.action {
            room -= w.size[0] + 28.0 + BETWEEN;
        }
        if let Some(w) = &toast.cancel {
            room -= w.size[0] + 20.0 - 12.0 + BETWEEN;
        }
        room.max(0.0)
    }

    /// A toast arrives.
    pub fn show(&mut self, toast: Toast) -> ToastId {
        self.ids += 1;
        let entry = Entry {
            id: self.ids,
            time: toast.time.unwrap_or(self.time_of(toast.kind)),
            toast,
            version: 1,
        };
        self.queue.insert(0, entry);
        self.arrived = true;
        self.arrange();
        self.ids
    }

    /// A toast says something else from now on, in its place, and its time begins anew. False: it is no longer there.
    pub fn update(&mut self, id: ToastId, toast: Toast) -> bool {
        let usual = self.time_of(toast.kind);
        let Some(e) = self.queue.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        let same = e.toast.kind == toast.kind;
        e.time = toast.time.unwrap_or(if same { e.time } else { usual });
        e.version += 1;
        e.toast = toast;
        self.arrange();
        true
    }

    /// Sends one toast away, or (`None`) all of them.
    pub fn dismiss(&mut self, id: Option<ToastId>) {
        let Some(id) = id else {
            // (All of them at once: none that waits for room gets it on the way.)
            for e in self.queue.drain(..) {
                self.said.push(Said::Gone(e.id, Why::Dismissed));
            }
            return self.arrange();
        };
        self.close(id, Why::Dismissed);
    }

    /// The handler of a pending button has finished, and the toast goes; where it failed, it stays.
    pub fn settle(&mut self, id: ToastId, worked: bool) {
        let Some(p) = self.panes.iter_mut().find(|p| p.id == id) else {
            return;
        };
        let (action, cancel) = (p.action.pending, p.cancel.pending);
        if !action && !cancel {
            return;
        }
        (p.action.pending, p.cancel.pending) = (false, false);
        if worked && !(action && p.toast.stays) {
            self.close(id, if action { Why::Action } else { Why::Close });
        } else {
            self.time_them();
        }
    }

    /// What has been said since this was last asked.
    pub fn said(&mut self) -> Vec<Said> {
        std::mem::take(&mut self.said)
    }

    /// The toasts there are, newest first; also those that wait for room.
    pub fn toasts(&self) -> impl Iterator<Item = ToastId> + '_ {
        self.queue.iter().map(|e| e.id)
    }

    /// Whether the stack is a list now.
    pub fn open(&self) -> bool {
        self.expanded || (self.listed && self.panes.len() > 1)
    }

    /// The window is not the one in front, or nobody sees the page: the toasts wait.
    pub fn away(&mut self, away: bool) {
        self.away = away;
        self.time_them();
    }

    /// The keyboard's focus goes to the newest toast (F6), or back out if it is here. True if it has come.
    pub fn focus(&mut self) -> bool {
        let newest = self.panes.iter().find(|p| !p.leaving).map(|p| p.id);
        let to = newest.filter(|_| self.focus.is_none()).map(Spot::Toast);
        self.look_at(to, true);
        to.is_some()
    }

    /// What has the focus, and whether the keyboard brought it there.
    pub fn focused(&self) -> Option<(Spot, bool)> {
        self.focus.map(|f| (f, self.by_key))
    }

    /// When it wants its next frame though nothing moves: a toast's time is up then.
    pub fn wakes(&self) -> Option<f64> {
        let clocks = self.clocks.iter().filter_map(|c| Some(c.since? + c.left));
        clocks
            .chain(self.panes.iter().filter_map(|p| p.arriving))
            .chain(self.header_goes)
            .filter(|t| t.is_finite())
            .reduce(f64::min)
    }

    fn time_of(&self, kind: Kind) -> f64 {
        if kind == Kind::Loading {
            f64::INFINITY
        } else {
            self.time
        }
    }

    fn close(&mut self, id: ToastId, why: Why) -> bool {
        let Some(i) = self.queue.iter().position(|e| e.id == id) else {
            return false;
        };
        self.queue.remove(i);
        self.said.push(Said::Gone(id, why));
        self.arrange();
        true
    }

    /// Who is on the page: the newest few. One that has lost its place leaves; one that gets room comes.
    fn arrange(&mut self) {
        let shown = self.queue.len().min(self.most);
        for p in &mut self.panes {
            p.leaving = !self.queue[..shown].iter().any(|e| e.id == p.id);
        }
        // (One that was to come and has gone already never comes.)
        self.panes
            .retain(|p| !(p.leaving && matches!(p.start, Start::Called(_))));
        for i in 0..shown {
            let e = &self.queue[i];
            let (id, toast) = (e.id, e.toast.clone());
            if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
                if p.toast.kind != toast.kind {
                    p.drawn = None;
                }
                (p.index, p.tall, p.toast) = (i, toast.height(), toast);
                continue;
            }
            let mut pane = self.pane(id, toast, i);
            if !(self.arrived && id == self.ids) {
                pane.start = Start::Called(false);
            }
            self.panes.push(pane);
        }
        // (Ids grow with time: the newest stands first.)
        self.panes.sort_by_key(|p| std::cmp::Reverse(p.id));
        self.time_them();
        for i in 0..self.panes.len() {
            let p = &mut self.panes[i];
            match (p.leaving, p.ending) {
                (true, None) => {
                    p.ending = Some(None);
                    p.start = Start::Done;
                    // It keeps the place it had: those who stay are laid out without it, and one dismissed along with those in
                    // front of it is handed the front's place as it goes.
                    p.kept = p.kept.or(Some(p.stood));
                    let id = p.id;
                    self.pass_focus(id);
                }
                (false, Some(_)) => p.ending = None,
                _ => {}
            }
        }
        self.measure();
    }

    fn pane(&self, id: ToastId, toast: Toast, index: usize) -> Pane {
        let view = (self.first + 2..self.first.saturating_add(VIEWS))
            .find(|id| self.panes.iter().all(|p| p.view != *id))
            .unwrap_or(self.first + VIEWS - 1);
        // With the page leaning in, the toast waits for it; otherwise it comes at once.
        let met = self.gather && index == 0 && !self.still;
        let wait = if met {
            LEAD + (GATHER.lean_in * self.arrive.wait * 1000.0 + 0.5).floor() / 1000.0
        } else {
            0.0
        };
        let soft = PillLook {
            ground: [0.10, 0.15],
            clear: [1.0; 2],
        };
        let plain = PillLook {
            ground: [0.0; 2],
            clear: [0.7, 1.0],
        };
        Pane {
            id,
            view,
            tall: toast.height(),
            toast,
            index,
            leaving: false,
            start: Start::Made,
            arriving: Some(self.now + wait + self.spring().time + 0.05),
            lean: met.then_some(self.now + LEAD),
            wait,
            ending: None,
            swiped: None,
            swipe: [0.0; 2],
            slid: [0.0; 2],
            swiping: false,
            place: Place::default(),
            stood: Place::default(),
            kept: None,
            at: Moves::at([0.0; 2]),
            size: Moves::at([1.0]),
            height: Moves::at([0.0]),
            clear: Moves::at([0.0]),
            inner: Moves::at([f64::from(u8::from(index == 0 || self.open()))]),
            blur: Moves::at([0.0]),
            corner: Moves::at([0.0]),
            corner_size: Moves::at([1.0]),
            action: Pill::new(soft),
            cancel: Pill::new(plain),
            drawn: None,
        }
    }

    fn spring(&self) -> Way {
        let a = self.arrive;
        spring(a.mass, a.stiffness, a.damping, 24)
    }

    /// The measures of the stack (UI SDK's layout: those that leave are not in it).
    fn measure(&mut self) {
        let (mut sum, mut count) = (0.0, 0.0);
        for p in self.panes.iter_mut().filter(|p| !p.leaving) {
            (p.place.index, p.place.offset) = (p.index as f64, sum);
            if count == 0.0 {
                self.front = p.tall;
            }
            sum += p.tall;
            count += 1.0;
        }
        (self.stack, self.count) = (sum, count);
        self.laid = true;
    }

    // ---- the time they have ----------------------------------------------------------------

    fn paused(&self) -> bool {
        self.hovered
            || self.focus.is_some()
            || self.away
            || self.grip.as_ref().is_some_and(|g| g.axis.is_some())
    }

    fn time_them(&mut self) {
        let (now, paused) = (self.now, self.paused());
        let (queue, panes) = (&self.queue, &self.panes);
        self.clocks.retain(|c| queue.iter().any(|e| e.id == c.id));
        for e in queue {
            let pane = panes.iter().find(|p| p.id == e.id && !p.leaving);
            let fresh = Clock {
                id: e.id,
                version: e.version,
                left: e.time,
                since: None,
            };
            let i = match self.clocks.iter().position(|c| c.id == e.id) {
                Some(i) => i,
                // (One that waits for room has its whole time yet.)
                None if pane.is_none() => continue,
                None => {
                    self.clocks.push(fresh);
                    self.clocks.len() - 1
                }
            };
            let c = &mut self.clocks[i];
            if c.version != e.version && pane.is_some() {
                *c = fresh;
            }
            let runs = pane.is_some_and(|p| !paused && !p.action.pending && !p.cancel.pending);
            match c.since {
                Some(since) if !runs => (c.left, c.since) = (c.left - (now - since), None),
                None if runs && c.left.is_finite() => c.since = Some(now),
                _ => {}
            }
        }
    }

    // ---- where everything is ---------------------------------------------------------------

    fn wide(&self) -> f64 {
        self.width.min(self.window[0] - 32.0).max(0.0)
    }

    /// The region: as tall as the newest toast, or as the whole list with its header.
    pub fn region(&self) -> Rect {
        let w = self.wide();
        let h = if self.open() {
            self.stack + (self.count - 1.0) * GAP + self.head()
        } else {
            self.front
        };
        let edge = self.offset.max(0.0);
        let x = match self.align {
            Align::Start => edge,
            Align::Center => (self.window[0] - w) / 2.0,
            Align::End => self.window[0] - edge - w,
        };
        let y = match self.side {
            Side::Top => edge,
            Side::Bottom => self.window[1] - edge - h,
        };
        Rect::new(x, y, w, h)
    }

    fn head(&self) -> f64 {
        if self.open() && self.panes.len() > 1 {
            HEAD
        } else {
            0.0
        }
    }

    /// `--y`: how far a toast stands from the region's edge (FROM_TOP, FROM_BOTTOM).
    fn down(&self, p: &Pane) -> f64 {
        let open = f64::from(u8::from(self.open()));
        let at = p.held();
        if self.side == Side::Top {
            return open * (at.offset + at.index * GAP + self.head())
                + (1.0 - open) * at.index * 10.0;
        }
        let (count, stack) = p
            .kept
            .map_or((self.count, self.stack), |k| (k.count, k.stack));
        let after = (count - 1.0 - at.index).max(0.0);
        -(open * (stack - at.offset - p.tall + after * GAP) + (1.0 - open) * after * 10.0)
    }

    /// Where a toast is on this frame before its scale, and the scale, about the middle of its lower edge.
    fn box_of(&self, p: &Pane) -> (Rect, f64) {
        let (now, r) = (self.now, self.region());
        let [x, y] = p.at.value(now);
        let h = laid(p.height.value(now)[0]);
        let top = match self.side {
            Side::Top => r.y,
            Side::Bottom => r.y + r.h - h,
        };
        (Rect::new(r.x + x, top + y, r.w, h), p.size.value(now)[0])
    }

    /// Where a toast is laid out, and what its `translate` and `scale` make of that.
    fn lies(&self, p: &Pane) -> (Rect, Matrix) {
        let (r, size) = self.box_of(p);
        let [x, y] = p.at.value(self.now);
        let r = Rect::new(r.x - x, r.y - y, r.w, r.h);
        let foot = [r.x + r.w / 2.0, r.y + r.h];
        (r, Matrix::about(foot, [size; 2], [x, y]))
    }

    /// Everything in a toast, as its scale moves it.
    fn matrix(at: Rect, size: f64) -> Matrix {
        Matrix::about([at.x + at.w / 2.0, at.y + at.h], [size; 2], [0.0; 2])
    }

    /// Where a toast stands on this frame (its host's box, scale included), newest first.
    pub fn places(&self) -> Vec<(ToastId, Rect)> {
        let place = |p: &Pane| {
            let (r, size) = self.box_of(p);
            let w = r.w * size;
            let h = r.h * size;
            (p.id, Rect::new(r.x + (r.w - w) / 2.0, r.y + r.h - h, w, h))
        };
        self.here().map(place).collect()
    }

    /// The toasts that are on the page.
    fn here(&self) -> impl Iterator<Item = &Pane> {
        self.panes
            .iter()
            .filter(|p| !matches!(p.start, Start::Called(_)))
    }

    /// The view of a toast's glass (0: it is not on the page).
    pub fn view_of(&self, id: ToastId) -> Id {
        let p = self.panes.iter().find(|p| p.id == id);
        p.map_or(0, |p| p.view)
    }

    /// What is in a toast: its mark, its text, its cancel and its action, in the toast's own place.
    fn parts(&self, p: &Pane, at: Rect) -> Parts {
        let inner = at.grown(-EDGE);
        // (`items-center` inside `py-3`, and the text with `py-0.5`. Half the room is cut to the browser's 1/64 px towards
        // zero, above as below it: a toast that is still growing has less than none.)
        let centred = |h: f64, over: f64| {
            let room = (inner.h - 24.0 - h - 2.0 * over) / 2.0;
            inner.y + 12.0 + over + (room * 64.0 + room.signum() * 1e-6).trunc() / 64.0
        };
        let (mut left, mut right) = (inner.x + PAD[0], inner.x + inner.w - PAD[1]);
        let across = |x: f64, [w, h]: [f64; 2]| Rect::new(x, centred(h, 0.0), w, h);
        let mark = p.toast.mark_size().map(|size| {
            let r = across(left, size);
            left += size[0] + BETWEEN;
            r
        });
        let action = p.toast.action.as_ref().map(|w| {
            let wide = w.size[0] + 28.0;
            let r = across(right - wide, [wide, 32.0]);
            right -= wide + BETWEEN;
            r
        });
        let cancel = p.toast.cancel.as_ref().map(|w| {
            // (`-mx-1.5`: it reaches 6 px into the gaps beside it.)
            let wide = w.size[0] + 20.0;
            across(right + 6.0 - wide, [wide, 32.0])
        });
        let [a, gap, b] = p.toast.lines();
        let top = centred(a + gap + b, 2.0);
        Parts {
            inner,
            mark,
            title: [left, top],
            description: [left, top + a + gap],
            action,
            cancel,
            corner: Rect::new(inner.x - 6.0, inner.y - 6.0, 22.0, 22.0),
        }
    }

    /// Whether a toast's corner button is there at all: not behind the newest in a pile, and not on the way out.
    fn cornered(&self, p: &Pane) -> bool {
        p.ending.is_none() && (p.front() || self.open())
    }

    /// Whether the list has its header over it: not the last toast of one, nor while they all leave.
    fn headed(&self) -> bool {
        let staying = self.panes.iter().filter(|p| p.ending.is_none()).count();
        self.open() && staying > 1
    }

    /// The header's row, and its two buttons.
    fn row(&self, h: &Header) -> Row {
        let Row { row, less, clear } = self.row_laid(h);
        let moved = |r: Rect| Rect::new(r.x, r.y + h.at.value(self.now)[0], r.w, r.h);
        Row {
            row: moved(row),
            less: less.map(moved),
            clear: moved(clear),
        }
    }

    /// The same as they are laid out, before the row's `translate`.
    fn row_laid(&self, h: &Header) -> Row {
        let r = self.region();
        let top = match self.side {
            Side::Top => r.y,
            Side::Bottom => r.y + r.h - ROW,
        };
        let row = Rect::new(r.x, top, r.w, ROW);
        let y = row.y + (ROW - 32.0) / 2.0;
        let pad = |i: usize| laid(h.pads[i].value(self.now)[0]);
        let wide = |i: usize| laid(h.faces[i].size()[0]) + 2.0 * (pad(i) + EDGE);
        let clear = Rect::new(row.x + row.w - 6.0 - wide(1), y, wide(1), 32.0);
        let less = (!self.expanded).then(|| Rect::new(clear.x - 8.0 - wide(0), y, wide(0), 32.0));
        Row { row, less, clear }
    }

    /// What is at a point, and whether the point is on the stack at all.
    fn hit(&self, at: [f64; 2]) -> (Option<Spot>, bool) {
        // (A toast on its way out takes no presses: `inert`.)
        let mut order: Vec<&Pane> = self.panes.iter().filter(|p| p.ending.is_none()).collect();
        order.sort_by(|a, b| a.held().index.total_cmp(&b.held().index));
        for p in order {
            let (r, size) = self.box_of(p);
            let (ox, oy, k) = (r.x + r.w / 2.0, r.y + r.h, size.max(1e-6));
            let here = [ox + (at[0] - ox) / k, oy + (at[1] - oy) / k];
            let parts = self.parts(p, r);
            if self.cornered(p) && inside(parts.corner, 11.0, here) {
                return (Some(Spot::Close(p.id)), true);
            }
            if !inside(r, CORNERS, here) {
                continue;
            }
            let on = |r: &Option<Rect>| {
                r.is_some_and(|r| inside(r, 16.0, here) && parts.inner.has(here))
            };
            let spot = match () {
                () if on(&parts.action) => Spot::Action(p.id),
                () if on(&parts.cancel) => Spot::Cancel(p.id),
                () => Spot::Toast(p.id),
            };
            return (Some(spot), true);
        }
        // (A list that folds has taken its header away from the pointer before its next frame.)
        if let Some(h) = self.header.as_ref().filter(|h| h.shown && self.headed()) {
            let row = self.row(h);
            if inside(row.clear, 16.0, at) {
                return (Some(Spot::Clear), true);
            }
            if row.less.is_some_and(|r| inside(r, 16.0, at)) {
                return (Some(Spot::Less), true);
            }
            if row.row.has(at) {
                return (None, true);
            }
        }
        (None, !self.panes.is_empty() && self.region().has(at))
    }

    // ---- the pointer and the keys -----------------------------------------------------------

    /// The ways a toast may be swiped off: towards the edges its stack stands at.
    fn aims(&self) -> Vec<Aim> {
        let mut all = vec![match self.side {
            Side::Top => Aim::Up,
            Side::Bottom => Aim::Down,
        }];
        match self.align {
            Align::End => all.push(Aim::Right),
            Align::Start => all.push(Aim::Left),
            Align::Center => {}
        }
        all
    }

    fn view_at(&self, spot: Option<Spot>) -> Option<Id> {
        match spot? {
            Spot::Less => Some(self.first),
            Spot::Clear => Some(self.first + 1),
            other => {
                let id = other.toast();
                let p = self.panes.iter().find(|p| Some(p.id) == id);
                p.map(|p| p.view)
            }
        }
    }

    fn hover(&mut self, engine: &mut Engine) {
        // (A toast that is being swiped has the pointer to itself.)
        let (spot, region) = match (&self.grip, self.pointer) {
            (Some(g), _) if g.axis.is_some() => (Some(Spot::Toast(g.id)), true),
            (_, Some(at)) => self.hit(at),
            _ => (None, false),
        };
        if region != self.hovered {
            self.hovered = region;
            self.time_them();
        }
        if spot == self.over {
            return;
        }
        for p in &mut self.panes {
            p.action.hovered = spot == Some(Spot::Action(p.id));
            p.cancel.hovered = spot == Some(Spot::Cancel(p.id));
        }
        let (was, is) = (self.view_at(self.over), self.view_at(spot));
        if was != is {
            if let Some(id) = was {
                engine.leave(id);
            }
            if let Some(id) = is {
                engine.enter(id);
            }
        }
        if let Some(h) = &mut self.header {
            match (self.over, spot) {
                (_, Some(Spot::Clear)) => h.clearing = true,
                (Some(Spot::Clear), _) => h.clearing = false,
                _ => {}
            }
        }
        self.over = spot;
    }

    fn look_at(&mut self, to: Option<Spot>, by_key: bool) {
        let was = self.focus;
        (self.focus, self.by_key) = (to, by_key && to.is_some());
        if let Some(h) = &mut self.header {
            if to == Some(Spot::Clear) && by_key {
                h.clearing = true;
            } else if was == Some(Spot::Clear) && to != was {
                h.clearing = false;
            }
        }
        // The keyboard comes into the pile: the toasts behind the newest can then be reached.
        if self.by_key && !self.open() && self.panes.len() > 1 {
            self.listed = true;
        }
        self.time_them();
    }

    /// The focus of a toast that leaves goes to the one that takes its place.
    fn pass_focus(&mut self, id: ToastId) {
        if self.focus.and_then(Spot::toast) != Some(id) {
            return;
        }
        let stays = |p: &&Pane| !p.leaving || p.id == id;
        let here: Vec<ToastId> = self.panes.iter().filter(stays).map(|p| p.id).collect();
        let i = here.iter().position(|o| *o == id).unwrap_or(0);
        let rest: Vec<ToastId> = here.into_iter().filter(|o| *o != id).collect();
        let next = rest.get(i.min(rest.len().saturating_sub(1))).copied();
        self.look_at(next.map(Spot::Toast), self.by_key);
    }

    /// Everything the Tab key stops at, in its order.
    fn stops(&self) -> Vec<Spot> {
        let mut all = Vec::new();
        for p in self.panes.iter().filter(|p| p.ending.is_none()) {
            all.push(Spot::Toast(p.id));
            all.extend(p.toast.cancel.as_ref().map(|_| Spot::Cancel(p.id)));
            all.extend(p.toast.action.as_ref().map(|_| Spot::Action(p.id)));
            all.extend(self.cornered(p).then_some(Spot::Close(p.id)));
        }
        if self.header.as_ref().is_some_and(|h| h.shown) {
            all.extend((!self.expanded).then_some(Spot::Less));
            all.push(Spot::Clear);
        }
        all
    }

    /// What a click, Enter or Space does.
    fn act(&mut self, spot: Spot) {
        let Some(id) = spot.toast() else {
            if spot == Spot::Less {
                self.listed = false;
            } else {
                // (The list stays a list while its toasts go: it closes once they have.)
                self.dismiss(None);
            }
            return;
        };
        let Some(p) = self.panes.iter_mut().find(|p| p.id == id) else {
            return;
        };
        let (stays, waits) = (p.toast.stays, p.toast.waits);
        match spot {
            Spot::Action(_) if !p.action.pending => {
                p.action.pending = waits;
                self.said.push(Said::Action(id));
                if !waits && !stays {
                    self.close(id, Why::Action);
                }
            }
            Spot::Cancel(_) if !p.cancel.pending => {
                p.cancel.pending = waits;
                self.said.push(Said::Cancel(id));
                if !waits {
                    self.close(id, Why::Close);
                }
            }
            Spot::Close(_) => {
                self.close(id, Why::Close);
            }
            _ => {}
        }
        self.time_them();
    }

    /// The button of a toast that lights the glass where it is pressed (`data-glass-pick`).
    fn pick(&self, spot: Spot) -> Option<(Id, Rect)> {
        let p = self.panes.iter().find(|p| Some(p.id) == spot.toast())?;
        let parts = self.parts(p, self.box_of(p).0);
        let at = match spot {
            Spot::Action(_) => parts.action,
            Spot::Cancel(_) => parts.cancel,
            _ => None,
        };
        at.map(|at| (p.view, at))
    }

    fn press_down(&mut self, at: [f64; 2], engine: &mut Engine) -> bool {
        let (spot, region) = self.hit(at);
        self.press = Some(Press { at, spot, region });
        // (A press on what has the focus changes nothing: the ring stays.)
        self.look_at(spot, self.by_key && spot == self.focus);
        let (Some(spot), Some(view)) = (spot, self.view_at(spot)) else {
            return region;
        };
        let size = self.pick(spot).map(|(_, r)| [(r.w + 0.5).floor(), r.h]);
        engine.down(view, at, size);
        let now = self.now;
        if let Some(p) = self.panes.iter_mut().find(|p| Some(p.id) == spot.toast()) {
            p.action.active = spot == Spot::Action(p.id);
            p.cancel.active = spot == Spot::Cancel(p.id);
            self.grip = p.toast.dismissible.then_some(Grip {
                id: p.id,
                from: at,
                axis: None,
                trail: [(at, now); 2],
                moved: false,
                next: None,
            });
        }
        true
    }

    fn drag(&mut self, at: [f64; 2]) {
        let aims = self.aims();
        let Some(g) = &mut self.grip else { return };
        if g.axis.is_some() {
            g.next = Some(at);
            return;
        }
        let (dx, dy) = (at[0] - g.from[0], at[1] - g.from[1]);
        if dx.hypot(dy) < START {
            return;
        }
        let sideways = dx.abs() > dy.abs();
        if !aims.iter().any(|a| a.sideways() == sideways) {
            self.grip = None;
            return;
        }
        g.axis = Some(sideways);
        let id = g.id;
        if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
            p.swiping = true;
        }
        self.time_them();
    }

    /// Takes the swipe to where the pointer was last seen, at the time `when`.
    fn pull(&mut self, when: f64) {
        let aims = self.aims();
        let Some(g) = &mut self.grip else { return };
        let (Some(at), Some(sideways)) = (g.next.take(), g.axis) else {
            return;
        };
        g.trail = [g.trail[1], (at, when)];
        g.moved = true;
        // Against the way it may go, it resists.
        let along = |v: f64, back: Aim, forth: Aim| {
            if aims.contains(if v < 0.0 { &back } else { &forth }) {
                v
            } else {
                v.signum() * 4.0 * (v.abs() / 4.0).ln_1p()
            }
        };
        let to = if sideways {
            [along(at[0] - g.from[0], Aim::Left, Aim::Right), 0.0]
        } else {
            [0.0, along(at[1] - g.from[1], Aim::Up, Aim::Down)]
        };
        let id = g.id;
        if let Some(p) = self.panes.iter_mut().find(|p| p.id == id) {
            p.swipe = to;
        }
    }

    /// The pointer lets go: whether that was a swipe (and so no press).
    fn let_go(&mut self, at: [f64; 2]) -> bool {
        // (Between two frames: half a frame after the last, as far as anyone here can tell.)
        self.pull(self.now + 1.0 / 120.0);
        let Some((g, sideways)) = self.grip.take().and_then(|g| g.axis.map(|a| (g, a))) else {
            return false;
        };
        let keep = |v: [f64; 2]| {
            if sideways { [v[0], 0.0] } else { [0.0, v[1]] }
        };
        let by = keep([at[0] - g.from[0], at[1] - g.from[1]]);
        let [(a, t0), (b, t1)] = g.trail;
        let ms = ((t1 - t0) * 1000.0).max(1.0);
        let speed = if g.moved {
            keep([(b[0] - a[0]) / ms, (b[1] - a[1]) / ms])
        } else {
            [0.0; 2]
        };
        let gone = self.aims().into_iter().find(|aim| {
            let far = aim.of(by);
            far >= FAR || (far > START && aim.of(speed) >= THROWN)
        });
        let gone = gone.filter(|_| self.close(g.id, Why::Swipe));
        if let Some(p) = self.panes.iter_mut().find(|p| p.id == g.id) {
            (p.swiping, p.swiped) = (false, gone);
            if gone.is_none() {
                p.swipe = [0.0; 2];
            }
        }
        self.time_them();
        true
    }

    fn press_up(&mut self, at: [f64; 2]) -> bool {
        for p in &mut self.panes {
            (p.action.active, p.cancel.active) = (false, false);
        }
        let swiped = self.let_go(at);
        let Some(press) = self.press.take() else {
            return false;
        };
        let (spot, region) = self.hit(at);
        if swiped || !press.region || !region {
            return press.region;
        }
        let bare = |spot| matches!(spot, None | Some(Spot::Toast(_)));
        if let Some(spot) = spot.filter(|s| !bare(Some(*s)) && Some(*s) == press.spot) {
            self.act(spot);
        } else if bare(spot) && bare(press.spot) && !self.open() && self.panes.len() > 1 {
            // A press on the pile opens it: on a toast, not on one of its buttons, and not at the end of a swipe.
            let moved = (at[0] - press.at[0]).hypot(at[1] - press.at[1]);
            self.listed = moved <= PRESS;
        }
        true
    }

    fn key(&mut self, key: Key, down: bool, shift: bool, engine: &mut Engine) -> bool {
        let Some(on) = self.focus else { return false };
        match key {
            Key::Tab if down => {
                let stops = self.stops();
                let here = stops.iter().position(|s| *s == on);
                let next = match here {
                    Some(i) if shift => i.checked_sub(1),
                    Some(i) => Some(i + 1),
                    None => Some(0),
                };
                // Past either end it leaves the stack: the caller takes it from there.
                let next = next.and_then(|i| stops.get(i)).copied();
                self.look_at(next, true);
                next.is_some()
            }
            Key::Escape if down => on.toast().is_some_and(|id| {
                let of = self.queue.iter().find(|e| e.id == id);
                of.is_some_and(|e| e.toast.dismissible) && self.close(id, Why::Escape)
            }),
            Key::Enter | Key::Space if !matches!(on, Spot::Toast(_)) => {
                if let Some((view, r)) = self.pick(on) {
                    engine.key_on(view, r.middle(), [r.w, r.h], down);
                } else if let (None, Some(view)) = (on.toast(), self.view_at(Some(on))) {
                    engine.key(view, down);
                }
                // (A button is pressed as Enter goes down, and as Space comes up.)
                if down == (key == Key::Enter) {
                    self.act(on);
                }
                true
            }
            _ => false,
        }
    }

    // ---- a frame ---------------------------------------------------------------------------

    /// What is due, in the order a browser has it: before anything of this frame is worked out.
    fn due(&mut self, engine: &mut Engine) {
        let now = self.now;
        loop {
            let over = |c: &Clock| Some((c.since? + c.left, c.id));
            let next = self
                .clocks
                .iter()
                .filter_map(over)
                .filter(|c| c.0 <= now)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            match next {
                Some((_, id)) if self.close(id, Why::Timeout) => {}
                _ => break,
            }
        }
        let region = self.region();
        let (open, behind) = (self.open(), (self.count - 1.0).max(0.0));
        for p in &mut self.panes {
            if p.start == Start::Framed {
                p.start = Start::Done;
            }
            p.arriving = p.arriving.filter(|t| *t > now);
            if p.lean.is_none_or(|t| t > now) {
                continue;
            }
            p.lean = None;
            if p.ending.is_some() {
                continue;
            }
            // The newest toast is met by the page: it leans in towards the middle of where the toast will stand.
            let tall = (p.height.value(now)[0] + 0.5).floor();
            // At the bottom the newest stands on the toasts behind it: under the header of a list, 10 px over each in a pile.
            let y = match self.side {
                Side::Top => region.y + tall / 2.0,
                Side::Bottom if open => region.y + HEAD + tall / 2.0,
                Side::Bottom => region.y + region.h - behind * 10.0 - tall / 2.0,
            };
            let options = Options {
                haze: Some(self.arrive.haze),
                ..Options::default()
            };
            let page = engine.page(now);
            let at = [region.x + region.w / 2.0, y];
            self.run = engine.gather.gather_page(page, at, options).or(self.run);
        }
        self.panes.retain(|p| {
            // (It is still there on the frame that shows the end.)
            let gone = matches!(p.ending, Some(Some(t)) if t <= self.was);
            if gone {
                engine.views.remove(&p.view);
                self.laid = true;
            }
            !gone
        });
        if self.header_goes.is_some_and(|t| t <= now) {
            (self.header, self.header_goes) = (None, None);
            engine.views.remove(&self.first);
            engine.views.remove(&(self.first + 1));
        }
        self.run = self.run.filter(|run| engine.gather.runs(*run));
    }

    /// The header comes with the toasts it is about, and is kept for as long as it takes to fade.
    fn head_up(&mut self) -> bool {
        let (now, still) = (self.now, self.still);
        let count = self.panes.len();
        let staying = self.panes.iter().filter(|p| p.ending.is_none()).count();
        if staying > 1 && self.stack > 0.0 && self.count == staying as f64 {
            self.held = (self.stack, self.count);
        }
        // A list of one is a toast: it closes by itself. Not before the others have gone, though: a list that folded while
        // its toasts were leaving would throw them at the edge as they faded.
        if count < 2 {
            self.listed = false;
        }
        if count > 1 {
            self.header_goes = None;
        } else if self.header.is_some() && self.header_goes.is_none() {
            self.header_goes = Some(now + KEPT);
        }
        let headed = self.headed();
        // (What the list measured last is looked at only when the toaster is drawn anew: when toasts come or go, and when the
        // pile opens or folds, but not when one of them only grows.)
        let drawn = (count, staying, self.open());
        if self.drawn.replace(drawn) != Some(drawn) {
            self.stands = self.held;
        }
        // The header of a list at the bottom stands above the list, a gap over its newest toast.
        let lift = match self.side {
            Side::Top => 0.0,
            Side::Bottom if headed => -(self.stack + (self.count - 1.0) * GAP + HEAD - ROW),
            Side::Bottom => -(self.stands.0 + (self.stands.1 - 1.0) * GAP + HEAD - ROW),
        };
        let to = lift + if headed { 0.0 } else { 8.0 };
        if count > 1 && self.header.is_none() {
            // (The icons are this component's own lines: these runs have a size and no picture.)
            let face = |w: &Words, shown| {
                let icon = Words {
                    size: [ICON; 2],
                    ..Words::default()
                };
                Reveal::new(w.clone(), icon, false, 0.0, shown)
            };
            self.header = Some(Header {
                shown: false,
                clearing: false,
                at: Moves::at([to]),
                // (It fades when the pile opens. Of what has always been a list it is there at once.)
                clear: Moves::at([f64::from(u8::from(headed))]),
                faces: [face(&self.less, true), face(&self.clear, false)],
                pads: [Moves::at([14.0]), Moves::at([10.0])],
            });
        }
        let Some(h) = &mut self.header else {
            return false;
        };
        h.shown = headed;
        h.clearing &= headed;
        let way = Way::new(0.3, QUICK_OUT);
        h.at.go_seen([to], self.was, now, (!still).then_some(&way));
        let there = f64::from(u8::from(headed));
        h.clear.go_seen([there], self.was, now, Some(&way));
        let mut moving = h.at.moving(now) | h.clear.moving(now);
        let pad = Way::new(REVEAL.0, REVEAL.1);
        let tick = Tick {
            now,
            dt: 0.0,
            still,
        };
        for (i, word) in [!h.clearing, h.clearing].into_iter().enumerate() {
            h.faces[i].show(word);
            moving |= h.faces[i].step(tick);
            h.pads[i].go_seen(
                [if word { 14.0 } else { 10.0 }],
                self.was,
                now,
                (!still).then_some(&pad),
            );
            self.sizing |= h.pads[i].moving(now);
            moving |= h.pads[i].moving(now);
        }
        moving
    }

    /// The styles of this frame, and the transitions they set out on.
    fn styles(&mut self) -> bool {
        let (now, still, leave) = (self.now, self.still, self.leave);
        let seen = self.was;
        let open = f64::from(u8::from(self.open()));
        let (wide, spring) = (self.wide(), self.spring());
        let on = |spot: Option<Spot>| spot.and_then(Spot::toast);
        let near = [on(self.over), on(self.focus.filter(|_| self.by_key))];
        let held = self.press.and_then(|p| p.spot);
        let (mut moving, mut most) = (false, 0.0f64);
        for i in 0..self.panes.len() {
            let y = self.down(&self.panes[i]);
            let cornered = self.cornered(&self.panes[i]);
            let p = &mut self.panes[i];
            let (ending, starting) = (p.ending.is_some(), p.start != Start::Done);
            let small = 1.0 - (1.0 - open) * p.held().index * 0.05;
            let size = match () {
                () if starting && p.front() => self.arrive.from,
                () if ending && !still => small * leave.scale,
                () => small,
            };
            let tall = if p.front() {
                p.tall
            } else {
                open * p.tall + (1.0 - open) * self.front
            };
            let out = Way::new(leave.time, EASE_OUT);
            let up = Way::new(0.2, EASE_OUT);
            // Which rule has the transition (of the place, the scale, the height and the opacity): the last of those that hold.
            let [at, scale, height, clear] = match (still, ending, p.arriving.is_some()) {
                _ if starting || p.swiping => [None, None, None, None],
                // (Only the opacity is under transition, on the first of the times and curves, without a delay.)
                (true, true, _) => [None, None, None, Some(out)],
                (true, _, true) => [None, None, None, Some(up)],
                (true, ..) => [None, None, None, Some(MOVE)],
                (_, true, _) => {
                    let aside = Way::new(0.3, Ease(0.32, 0.72, 0.0, 1.0));
                    [Some(aside), Some(out.clone()), None, Some(out)]
                }
                (.., true) => [
                    Some(MOVE),
                    Some(spring.clone().after(p.wait)),
                    Some(MOVE),
                    Some(up.after(p.wait)),
                ],
                _ => [
                    Some(MOVE),
                    Some(MOVE),
                    Some(MOVE),
                    Some(Way::new(0.25, EASE_OUT)),
                ],
            };
            p.height.go_seen([tall], seen, now, height.as_ref());
            let h = p.height.value(now)[0];
            self.sizing |= p.height.moving(now);
            let to = match p.swiped.filter(|_| ending) {
                Some(Aim::Left) => [-1.1 * wide, y],
                Some(Aim::Right) => [1.1 * wide, y],
                Some(Aim::Up) => [0.0, y - h],
                Some(Aim::Down) => [0.0, y + h],
                None => [p.swipe[0], y + p.swipe[1]],
            };
            p.at.go_seen(to, seen, now, at.as_ref());
            p.size.go_seen([size], seen, now, scale.as_ref());
            let there = f64::from(u8::from(!ending && !starting));
            p.clear.go_seen([there], seen, now, clear.as_ref());

            // A toast behind the newest is as tall as it, and says nothing until the pile is opened into a list. (It goes quiet
            // a moment late: by then the newer toast has come up over it.)
            let (says, late) = if p.front() {
                (1.0, 0.0)
            } else {
                (open, (1.0 - open) * 0.3)
            };
            let quiet = Way::new(0.2, TAILWIND).after(late);
            let blurs = ending && !still;
            p.inner
                .go_seen([says], seen, now, (!blurs).then_some(&quiet));
            let away = Way::along(leave.time, Timing::stops(&[0.2, 0.55, 0.8, 0.93, 1.0]));
            let blur = if blurs { leave.blur } else { 0.0 };
            p.blur.go_seen([blur], seen, now, blurs.then_some(&away));

            let way = Way::new(0.15, TAILWIND);
            let shows = f64::from(u8::from(near.contains(&Some(p.id)) && !ending));
            p.corner.go_seen([shows], seen, now, Some(&way));
            let pressed = cornered && !still && held == Some(Spot::Close(p.id));
            let size = if pressed { 0.92 } else { 1.0 };
            p.corner_size.go_seen([size], seen, now, Some(&way));
            let pills = p
                .action
                .step(seen, now, still)
                .max(p.cancel.step(seen, now, still));

            let drawn = *p.drawn.get_or_insert(now);
            let icon = match p.toast.mark {
                Mark::Kind => p.toast.kind,
                _ => Kind::Plain,
            };
            let check = if icon == Kind::Success && !still {
                (drawn + DRAW.0 + DRAW.1 - now).max(0.0)
            } else {
                0.0
            };
            let turns = icon == Kind::Loading;
            let ones = [&p.size, &p.height, &p.clear, &p.inner];
            let left = ones
                .into_iter()
                .chain([&p.blur, &p.corner, &p.corner_size])
                .map(|m| m.left(now))
                .chain([p.at.left(now), pills, check])
                .fold(0.0, f64::max);
            if p.ending == Some(None) {
                // It has gone when all that moves in it has come to rest. What never rests (a spinner) is given the
                // longest time its style names, and 50 ms.
                let named = if still { leave.time } else { 0.3 };
                // (Nor is a swiped one kept until it is all the way off: it goes once it cannot be seen.)
                let end = match p.swiped {
                    Some(_) => p.clear.left(now).max(p.blur.left(now)),
                    None => left,
                };
                let end = if turns { left.max(named) + 0.05 } else { end };
                p.ending = Some(Some(now + end));
            }
            moving |= left > 0.0 || ending || starting || turns || p.lean.is_some();
            most = most.max(left);
        }
        self.left = most;
        moving
    }

    fn tinted(&self) -> Make {
        if let Some(own) = &self.glass {
            return own.clone();
        }
        let dark = Layer::is_dark(&makes::toast(true), self.page);
        let mut m = makes::beside(makes::toast(dark), self.around, dark);
        m.tint = self.tint.unwrap_or(m.tint);
        m.blur = self.blur;
        m
    }

    /// The glass of every toast, and of the header's buttons, where it is now.
    fn place_glass(&self, engine: &mut Engine) {
        let make = self.tinted();
        for p in self.here() {
            let (r, size) = self.box_of(p);
            let [x, y] = Self::matrix(r, size).map(r.middle());
            let middle = [x - p.slid[0], y - p.slid[1]];
            let views = &mut engine.views;
            let v = views
                .entry(p.view)
                .or_insert_with(|| View::new(make.clone()));
            if v.make != make {
                v.make = make.clone();
            }
            scaled(v, r, middle, size, CORNERS, self.page);
            (v.slid, v.coarse) = (p.slid, true);
        }
        let Some(h) = &self.header else { return };
        let row = self.row(h);
        let less = row.less.map(|r| (self.first, r));
        if less.is_none() {
            engine.views.remove(&self.first);
        }
        for (id, r) in less.into_iter().chain([(self.first + 1, row.clear)]) {
            // (A GlassButton, small and solid, so that it reads over whatever the list covers.)
            let v = engine.views.entry(id).or_insert_with(|| {
                let mut v = View::new(Make {
                    surface: Surface::Liquid,
                    tint: 1.0,
                    ..Make::default()
                });
                v.pull = false;
                v
            });
            scaled(v, r, r.middle(), 1.0, 999.0, self.page);
        }
    }

    // ---- what it paints --------------------------------------------------------------------

    /// Whether the glass of a view is dark, and what is written on it light.
    fn dark(&self, view: Id, engine: &Engine) -> bool {
        let v = engine.views.get(&view);
        v.is_some_and(|v| v.layer.tone(&v.make, self.page))
    }

    fn paint_pane(&self, p: &Pane, engine: &Engine, scene: &mut Scene) {
        let now = self.now;
        let (r, matrix) = self.lies(p);
        let parts = self.parts(p, r);
        let dark = self.dark(p.view, engine);
        let color = ink(dark);
        let focus = |spot: Spot| self.by_key && self.focus == Some(spot);
        let whole = Group {
            matrix,
            stands: Some([r.x, r.y]),
            opacity: p.clear.value(now)[0],
            ..Group::default()
        };
        scene.group(whole, |s| {
            // A soft shadow under the glass: the toast stands off the page.
            s.items.push(Item::Shadow {
                of: parts.inner,
                corners: [CORNERS; 4],
                by: [0.0, 10.0],
                blur: 30.0,
                spread: 0.0,
                color: [0.0, 0.0, 0.0, 0.1],
                inset: false,
            });
            s.glass(p.view);
            // What the toast says, cut to the toast's height.
            let inner = Group {
                opacity: p.inner.value(now)[0],
                blur: p.blur.value(now)[0],
                clip: Some((parts.inner, [CORNERS; 4])),
                ..Group::default()
            };
            s.group(inner, |s| {
                self.paint_mark(p, &parts, color, s);
                if let Some(w) = &p.toast.title {
                    w.paint(parts.title, with_alpha(color, 1.0), s);
                }
                if let Some(w) = &p.toast.description {
                    w.paint(parts.description, with_alpha(color, 0.7), s);
                }
                let pills = [
                    (&p.cancel, parts.cancel, &p.toast.cancel, Spot::Cancel(p.id)),
                    (&p.action, parts.action, &p.toast.action, Spot::Action(p.id)),
                ];
                for (pill, at, words, spot) in pills {
                    if let (Some(at), Some(words)) = (at, words) {
                        pill.paint(at, words, color, focus(spot), now, s);
                    }
                }
            });
            if self.cornered(p) {
                self.paint_corner(p, parts.corner, dark, focus(Spot::Close(p.id)), s);
            }
            if focus(Spot::Toast(p.id)) {
                ring(r, CORNERS, s);
            }
        });
    }

    fn paint_corner(&self, p: &Pane, at: Rect, dark: bool, focus: bool, scene: &mut Scene) {
        let size = p.corner_size.value(self.now)[0];
        let how = Group {
            matrix: Matrix::about(at.middle(), [size; 2], [0.0; 2]),
            stands: Some([at.x, at.y]),
            opacity: p.corner.value(self.now)[0],
            ..Group::default()
        };
        if how.opacity <= 0.0 {
            return;
        }
        let over = self.over == Some(Spot::Close(p.id));
        let (ground, sign, line, below) = if dark {
            let sign = if over { [1.0; 3] } else { grey(0.87) };
            (grey(0.269), sign, [1.0, 1.0, 1.0, 0.2], 0.3)
        } else {
            let sign = grey(if over { 0.205 } else { 0.439 });
            ([1.0; 3], sign, [0.0, 0.0, 0.0, 0.12], 0.12)
        };
        let shadow = |by, blur, spread, color| Item::Shadow {
            of: at,
            corners: [11.0; 4],
            by: [0.0, by],
            blur,
            spread,
            color,
            inset: false,
        };
        scene.group(how, |s| {
            s.items.push(shadow(2.0, 6.0, 0.0, [0.0, 0.0, 0.0, below]));
            s.items.push(shadow(0.0, 0.0, 0.5, line));
            s.fill(at, 11.0, with_alpha(ground, 1.0));
            let [x, y] = at.middle();
            Icon::cross(2.75).paint([x - 5.0, y - 5.0], 10.0, with_alpha(sign, 1.0), s);
            if focus {
                ring(at, 11.0, s);
            }
        });
    }

    /// The icon of the toast's kind (`TypeIcon`), or the caller's.
    fn paint_mark(&self, p: &Pane, parts: &Parts, color: Rgb, scene: &mut Scene) {
        let Some(at) = parts.mark else { return };
        if let Mark::Own(_, items) = &p.toast.mark {
            let whole = Group {
                svg: Some(at),
                ..Group::default()
            };
            let how = Group {
                matrix: Matrix::shift(at.x, at.y),
                ..Group::default()
            };
            scene.group(whole, |s| {
                s.group(how, |s| s.items.extend(items.iter().cloned()));
            });
            return;
        }
        let t = self.now - p.drawn.unwrap_or(self.now);
        let circle = |clear| (arc([12.0; 2], 9.0, 0.0, std::f64::consts::TAU), clear);
        let dot = |y: f64| (vec![[12.0, y], [12.0, y + 0.01]], 1.0);
        let (mut turn, mut clear) = (0.0, 1.0);
        let lines = match p.toast.kind {
            Kind::Plain => return,
            Kind::Success => {
                let check = [[8.0, 12.5], [10.75, 15.25], [16.0, 9.5]];
                vec![circle(0.35), (beginning(&check, drawn(t, self.still)), 1.0)]
            }
            Kind::Info => {
                let line = (vec![[12.0, 11.0], [12.0, 16.5]], 1.0);
                vec![circle(0.35), line, dot(7.75)]
            }
            Kind::Warning => {
                let sign = vec![[12.0, 4.5], [20.5, 19.0], [3.5, 19.0], [12.0, 4.5]];
                let line = (vec![[12.0, 10.5], [12.0, 14.25]], 1.0);
                vec![(sign, 0.35), line, dot(16.9)]
            }
            Kind::Error => {
                let a = (vec![[9.0, 9.0], [15.0, 15.0]], 1.0);
                let b = (vec![[15.0, 9.0], [9.0, 15.0]], 1.0);
                vec![circle(0.35), a, b]
            }
            Kind::Loading => {
                (turn, clear) = spin(t, self.still);
                let quarter = arc([12.0; 2], 9.0, 0.0, -std::f64::consts::FRAC_PI_2);
                vec![circle(0.2), (quarter, 1.0)]
            }
        };
        let how = Group {
            matrix: Matrix::turned(at.middle(), turn),
            opacity: clear,
            ..Group::default()
        };
        let icon = Icon { lines, width: 2.0 };
        scene.group(how, |s| {
            icon.paint([at.x, at.y], at.w, with_alpha(color, 1.0), s);
        });
    }

    fn paint_header(&self, h: &Header, engine: &Engine, scene: &mut Scene) {
        let now = self.now;
        let (Row { row, less, clear }, there) = (self.row_laid(h), h.clear.value(now)[0]);
        if there <= 0.0 {
            return;
        }
        let down = h.at.value(now)[0];
        let moved = Group {
            matrix: Matrix::shift(0.0, down),
            stands: Some([row.x, row.y]),
            ..Group::default()
        };
        scene.group(moved, |scene| {
            // The frost is cut where the screen ends, and its masks keep the places they have uncut.
            let haze = self.haze;
            let reach = haze.x.max(0.0);
            let cut = [row.x, self.window[0] - row.x - row.w].map(|v| (reach - v).ceil().max(0.0));
            let at = Rect::new(
                row.x + cut[0] - reach,
                row.y - haze.top,
                row.w + 2.0 * reach - cut[0] - cut[1],
                row.h + haze.top + haze.bottom,
            );
            for (blur, mask) in haze_layers(&haze, self.blur, cut, at, there) {
                scene.items.push(Item::Backdrop {
                    at,
                    corners: [0.0; 4],
                    blur,
                    saturate: 1.0,
                    mask,
                });
            }
            // The name in the tone of the toasts' glass.
            let dark = self.panes.iter().any(|p| self.dark(p.view, engine))
                || (self.panes.is_empty() && crate::surface::luminance(self.page) <= 0.5);
            let fade = Group {
                opacity: there,
                ..Group::default()
            };
            scene.group(fade, |s| {
                if let Some(w) = &self.title {
                    let end = less.map_or(clear.x, |r| r.x);
                    let at = [row.x + 16.0, row.y + (ROW - w.size[1]) / 2.0];
                    let line = Rect::new(at[0], at[1], (end - 8.0 - at[0]).max(0.0), w.size[1]);
                    let cut = Group {
                        clip: (w.size[0] > line.w).then_some((line, [0.0; 4])),
                        ..Group::default()
                    };
                    s.group(cut, |s| w.paint(at, with_alpha(ink(dark), 1.0), s));
                }
                // Towards the pile: the list folds up at the top of the screen, down at the bottom.
                let fold = Icon::fold(self.side == Side::Top, 2.5);
                let both = [
                    (less, fold, Spot::Less),
                    (Some(clear), Icon::cross(2.5), Spot::Clear),
                ];
                for (i, (r, icon, spot)) in both.into_iter().enumerate() {
                    let id = self.first + i as Id;
                    let (Some(r), Some(v)) = (r, engine.views.get(&id)) else {
                        continue;
                    };
                    let color = with_alpha(ink(self.dark(id, engine)), 1.0);
                    let (face, pad) = (&h.faces[i], laid(h.pads[i].value(now)[0]));
                    let [w, tall] = face.size().map(laid);
                    let at = [r.x + EDGE + pad, r.y + (r.h - tall) / 2.0];
                    let how = Group {
                        // (It tells where on the page things go, and the row they are in has its own way there.)
                        matrix: Matrix::shift(0.0, -down)
                            .then(&v.carry())
                            .then(&Matrix::shift(0.0, down)),
                        stands: Some([r.x, r.y]),
                        ..Group::default()
                    };
                    let shut = Group {
                        opacity: 1.0 - face.open(),
                        clip: Some((Rect::new(at[0], at[1], w, tall), [0.0; 4])),
                        ..Group::default()
                    };
                    s.within(Owner::Host(id), |s| {
                        s.group(how, |s| {
                            s.glass(id);
                            face.paint(at, color, s);
                            if shut.opacity > 0.0 {
                                let at = [at[0], at[1] + (tall - ICON) / 2.0];
                                s.group(shut, |s| icon.paint(at, ICON, color, s));
                            }
                            if self.by_key && self.focus == Some(spot) {
                                ring(r, 16.0, s);
                            }
                        });
                    });
                }
            });
        });
    }
}

struct Parts {
    inner: Rect,
    mark: Option<Rect>,
    title: [f64; 2],
    description: [f64; 2],
    action: Option<Rect>,
    cancel: Option<Rect>,
    corner: Rect,
}

struct Row {
    row: Rect,
    less: Option<Rect>,
    clear: Rect,
}

/// The header's layers of frost for the toasts' blur of `blur` px, cut by `cut` px at the sides and `clear` of the
/// way there: how blurred each is, and its masks (`hazeLayers`).
fn haze_layers(
    haze: &Haze,
    blur: f64,
    cut: [f64; 2],
    at: Rect,
    clear: f64,
) -> Vec<(f64, Vec<Paint>)> {
    let n = haze.layers.round().max(1.0);
    // (1² + 2² + … + n²: layer k is k times as blurred as the first.)
    let squares = (n * (n + 1.0) * (2.0 * n + 1.0)) / 6.0;
    let most = (blur * haze.peak).max(0.0);
    // From nothing at the edge to whole a step further in, on each side of an axis.
    let mask = |angle: f64, long: f64, [a, b]: [f64; 2], less: [f64; 2], i: f64, whole: f64| {
        let way = |ramp: f64, step: f64, less: f64| fixed((ramp.max(0.0) * step) / n - less, 1);
        let stops = [
            (way(a, i, less[0]), 0.0),
            (way(a, i + 1.0, less[0]), whole),
            (long - way(b, i + 1.0, less[1]), whole),
            (long - way(b, i, less[1]), 0.0),
        ];
        let stops = stops.map(|(at, a)| (at / long.max(1e-9), [0.0, 0.0, 0.0, a]));
        Paint::Linear(angle, stops.to_vec())
    };
    (0..n as usize)
        .map(|i| {
            let i = i as f64;
            let across = mask(90.0, at.w, [haze.ramp_x; 2], cut, i, clear);
            let down = [haze.ramp_top, haze.ramp_bottom];
            let down = mask(180.0, at.h, down, [0.0; 2], i, 1.0);
            (
                fixed((most * (i + 1.0)) / squares.sqrt(), 2),
                vec![across, down],
            )
        })
        .collect()
}

impl Component for Toaster {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        match event {
            Event::Move(at) => {
                engine.pointer(*at);
                self.pointer = Some(*at);
                self.drag(*at);
                self.hover(engine);
                !self.panes.is_empty()
            }
            Event::Gone => {
                engine.pointer_gone();
                self.pointer = None;
                self.hover(engine);
                !self.panes.is_empty()
            }
            Event::Down(at) => {
                engine.pointer(*at);
                self.pointer = Some(*at);
                self.hover(engine);
                self.press_down(*at, engine)
            }
            Event::Up(at) => {
                engine.pointer(*at);
                engine.up();
                self.pointer = Some(*at);
                let taken = self.press_up(*at);
                self.hover(engine);
                taken
            }
            Event::Key { key, down, shift } => self.key(*key, *down, *shift, engine),
            Event::Wheel(..) | Event::Text(_) => false,
        }
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        // (Once a frame has laid the page out anew, a browser looks again what is under a pointer that rests: that shows on
        // the frame after. What only moves, by a transform, does not count.)
        if std::mem::take(&mut self.look) {
            self.hover(engine);
        }
        self.was = self.now;
        (self.now, self.still) = (tick.now, tick.still);
        // One place on the screen has news at a time.
        let place = self.side as u8 * 3 + self.align as u8;
        if std::mem::take(&mut self.arrived) {
            engine.news = News {
                count: engine.news.count + 1,
                of: self.first,
                place,
            };
            self.seen = Some(engine.news);
        }
        let news = engine.news;
        if self.seen.replace(news) != Some(news) && news.of != self.first && news.place != place {
            self.dismiss(None);
        }
        self.due(engine);
        let laid = std::mem::take(&mut self.laid);
        for p in &mut self.panes {
            p.slid = p.swipe;
        }
        self.pull(tick.now);
        for p in &mut self.panes {
            p.slid = [0, 1].map(|i| p.swipe[i] - p.slid[i]);
        }
        let (count, stack) = (self.count, self.stack);
        let arrives = self.spring().time + 0.05;
        for p in &mut self.panes {
            p.start = match p.start {
                Start::Called(false) => {
                    p.arriving = Some(tick.now + arrives);
                    Start::Called(true)
                }
                Start::Called(true) | Start::Made => Start::Framed,
                start => start,
            };
            if p.ending.is_none() {
                let here = p.place;
                p.stood = Place {
                    count,
                    stack,
                    ..here
                };
            }
        }
        self.sizing = false;
        let head = self.head_up();
        let mut moving = self.styles();
        // (Without motion the toasts stand at once where they go, and the browser sees in the same moment what lies under
        // a pointer that rests now.)
        if self.still {
            let over = self.over;
            self.hover(engine);
            if self.over != over {
                moving |= self.styles();
            }
        }
        self.look = laid || self.sizing;
        self.place_glass(engine);
        let hosts = self.here().zip(self.places());
        let mut hosts: Vec<(Id, Rect)> = hosts.map(|(p, (_, r))| (p.view, r)).collect();
        let mut left = self.left;
        if let Some(h) = &self.header {
            let row = self.row(h);
            hosts.extend(row.less.map(|r| (self.first, r)));
            hosts.push((self.first + 1, row.clear));
            let ones = [&h.at, &h.clear, &h.pads[0], &h.pads[1]];
            left = ones.iter().map(|m| m.left(tick.now)).fold(left, f64::max);
        }
        let hundredths = |v: f64| (v * 100.0).round() as i64;
        let placed = hosts
            .into_iter()
            .map(|(id, r)| (id, [r.x, r.y, r.w, r.h].map(hundredths)))
            .collect();
        self.waits = head | moving | self.clocks.iter().any(|c| c.since.is_some());
        self.follow.step(placed, left, tick.dt)
    }

    fn waits(&self) -> bool {
        self.waits
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        // No glass pictures the toasts, nor the page as it leans: they stand over the page, and they move.
        scene.within(Owner::Skip, |s| {
            if let Some(run) = self.run {
                engine.gather.paint(run, s);
            }
            if let Some(h) = &self.header {
                self.paint_header(h, engine, s);
            }
            // `z-index: 100 - index`; of two with one index the older lies on top, as it comes later in the list.
            let mut order: Vec<&Pane> = self.here().collect();
            order.sort_by(|a, b| {
                let (i, j) = (a.held().index, b.held().index);
                j.total_cmp(&i).then(b.id.cmp(&a.id))
            });
            for p in order {
                s.within(Owner::Host(p.view), |s| self.paint_pane(p, engine, s));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w: f64) -> Words {
        Words::whole(1, [w, 20.0], "")
    }

    /// A toaster, its engine and its clock: a hundred frames a second.
    struct Page(Toaster, Engine, u32);

    impl Page {
        fn new() -> Self {
            let t = Toaster::new(1, [800.0, 600.0], [1.0; 3], words(60.0), words(30.0));
            Self(t, Engine::default(), 0)
        }

        fn run(&mut self, seconds: f64) {
            for _ in 0..(seconds * 100.0).round() as u32 {
                self.2 += 1;
                self.1
                    .frame_with(f64::from(self.2) / 100.0, &mut [&mut self.0]);
            }
        }

        fn says(&mut self, event: Event) {
            self.0.event(&event, &mut self.1);
        }

        fn press(&mut self, on: [f64; 2]) {
            for event in [Event::Move(on), Event::Down(on), Event::Up(on)] {
                self.says(event);
            }
        }

        fn show(&mut self, n: u32) -> Vec<ToastId> {
            let toast = || Toast::new(Kind::Plain, words(100.0));
            (0..n).map(|_| self.0.show(toast())).collect()
        }

        fn at(&self, id: ToastId) -> Rect {
            let places = self.0.places();
            places.iter().find(|p| p.0 == id).unwrap().1
        }
    }

    #[test]
    fn they_pile_up_and_a_press_opens_the_pile() {
        let mut p = Page::new();
        let ids = p.show(3);
        p.run(1.0);
        // Those behind are smaller, and look out from under the newest.
        let [back, middle, front] = [0, 1, 2].map(|i| p.at(ids[i]));
        assert_eq!((front.x, front.y, front.w), (424.0, 16.0, 360.0));
        assert!(middle.w < front.w && back.w < middle.w);
        assert!(middle.y + middle.h > front.y + front.h && back.y + back.h > middle.y + middle.h);
        p.press(front.middle());
        assert!(p.0.open());
        p.run(1.0);
        let [back, middle, front] = [0, 1, 2].map(|i| p.at(ids[i]));
        assert!(front.w == 360.0 && middle.w == 360.0 && back.w == 360.0);
        assert!((middle.y - front.y - front.h - GAP).abs() < 1e-6);
        assert!((back.y - middle.y - middle.h - GAP).abs() < 1e-6);
    }

    #[test]
    fn what_is_always_a_list_has_its_header_at_once() {
        let clear = |p: &Page| p.0.header.as_ref().unwrap().clear.value(p.0.now)[0];
        let mut p = Page::new();
        let front = p.show(2)[1];
        p.run(1.0);
        p.press(p.at(front).middle());
        p.run(0.02);
        assert!(clear(&p) < 0.9);
        let mut p = Page::new();
        p.0.expanded = true;
        p.show(2);
        p.run(0.02);
        assert_eq!(clear(&p), 1.0);
    }

    #[test]
    fn one_that_waited_for_room_comes_a_frame_after_another_sets_out() {
        let mut p = Page::new();
        let ids = p.show(4);
        p.run(2.0);
        let here = |p: &Page| p.0.places().iter().map(|p| p.0).collect::<Vec<_>>();
        assert_eq!(here(&p), [ids[3], ids[2], ids[1]]);
        p.0.dismiss(Some(ids[3]));
        p.run(0.01);
        assert_eq!(here(&p), [ids[3], ids[2], ids[1]]);
        p.run(0.01);
        assert_eq!(here(&p), [ids[3], ids[2], ids[1], ids[0]]);
        p.run(1.0);
        assert_eq!(here(&p), [ids[2], ids[1], ids[0]]);
    }

    #[test]
    fn its_time_stands_still_under_the_pointer() {
        let mut p = Page::new();
        let id = p.show(1)[0];
        p.run(4.0);
        p.says(Event::Move(p.at(id).middle()));
        p.run(4.0);
        assert_eq!(p.0.toasts().collect::<Vec<_>>(), [id]);
        p.says(Event::Move([10.0, 500.0]));
        p.run(0.9);
        assert!(p.0.said().is_empty());
        p.run(0.3);
        assert_eq!(p.0.said(), [Said::Gone(id, Why::Timeout)]);
        p.run(1.0);
        assert!(p.0.places().is_empty());
    }

    #[test]
    fn a_swipe_sends_it_away_and_its_glass_follows_a_frame_later() {
        let mut p = Page::new();
        let id = p.show(1)[0];
        p.run(1.0);
        let on = p.at(id).middle();
        p.says(Event::Move(on));
        p.says(Event::Down(on));
        for by in [10.0, 30.0] {
            p.says(Event::Move([on[0] + by, on[1]]));
            p.run(0.01);
        }
        assert_eq!(p.at(id).x, 424.0 + 30.0);
        let v = &p.1.views[&p.0.view_of(id)];
        let host = v.host.unwrap();
        // (Where the glass takes its picture of the page, and how much further it is painted.)
        assert!((host.x + v.slid[0] - 454.0).abs() < 1e-9 && v.slid[0] > 0.0);
        p.run(0.01);
        assert_eq!(p.1.views[&p.0.view_of(id)].slid, [0.0; 2]);
        p.says(Event::Move([on[0] + 80.0, on[1]]));
        p.says(Event::Up([on[0] + 80.0, on[1]]));
        assert_eq!(p.0.said(), [Said::Gone(id, Why::Swipe)]);
        p.run(1.0);
        assert!(p.0.places().is_empty());
    }

    #[test]
    fn a_loading_toast_waits_until_it_is_told_how_it_went() {
        let mut p = Page::new();
        let id = p.0.show(Toast::new(Kind::Loading, words(100.0)));
        p.run(20.0);
        assert!(p.0.said().is_empty());
        assert!(p.0.update(id, Toast::new(Kind::Success, words(100.0))));
        p.run(5.5);
        assert_eq!(p.0.said(), [Said::Gone(id, Why::Timeout)]);
        assert!(!p.0.update(id, Toast::new(Kind::Error, words(100.0))));
    }

    #[test]
    fn a_handler_that_takes_its_time_keeps_it() {
        let mut p = Page::new();
        let id = p.0.show(Toast {
            action: Some(words(40.0)),
            waits: true,
            ..Toast::new(Kind::Plain, words(100.0))
        });
        p.run(1.0);
        let r = p.at(id);
        p.press([r.x + r.w - 30.0, r.middle()[1]]);
        assert_eq!(p.0.said(), [Said::Action(id)]);
        p.says(Event::Gone);
        p.run(10.0);
        assert!(p.0.said().is_empty());
        p.0.settle(id, true);
        assert_eq!(p.0.said(), [Said::Gone(id, Why::Action)]);
    }
}
