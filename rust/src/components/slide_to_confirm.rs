//! `glass-slide-to-confirm.tsx`: a track whose thumb is slid to its end to run one deliberate action.
//! Let go early it springs back. Past the end the track draws into the thumb, a spinner turns while the
//! action runs, and a success turns the glass into the fill's colour with a check.
//!
//! The thumb is glass: the kit's at rest, a clear lens over the label while it is held or travels, white
//! while the action runs. Its picture is not that of the page: it paints what lies beneath it, the track,
//! the label and the fill ([`Scene::backs`]).

use std::fmt::Write as _;
use std::rc::Rc;

use super::range_slider::{inside, ring};
use super::{Component, Event, Key, Tick};
use crate::css::{self, Ease, Transition, played};
use crate::engine::{Alight, Engine, Id, View};
use crate::layer::{Host, Make, fixed};
use crate::path::{Cut, Path};
use crate::scene::{
    Group, Item, Matrix, Outline, Owner, Paint, PictureId, Rect, Rgba, Scene, Words, hex,
    with_alpha,
};
use crate::spring::{Spring, lerp, smooth, springs, unit};
use crate::steps::{Nudge, Steps};
use crate::surface::{FROST, Surface, face, luminance};
use crate::view::{Droplet, Lens, Refraction, Rgb, Tuning};

/// The thumb is designed 80 units tall; the optics are scaled to the slider's 120-unit lens.
const OPTION_UNITS: f64 = 80.0;
const OPTICS: f64 = (OPTION_UNITS * 1.35) / 120.0;

/// A flick confirms too: let go while the thumb still moves forward at least `SPEED` px per ms (over the
/// last `WINDOW` ms of the drag) and is past `FROM` of the way.
mod flick {
    pub const SPEED: f64 = 0.6;
    pub const FROM: f64 = 0.5;
    pub const WINDOW: f64 = 80.0;
}

/// The lens swells evenly while it is held or travels, so the thumb stays round.
const SWELL: f64 = 0.12;
/// Speed stretches the thumb along its travel, like a drop: this much wider and lower at most.
const STRETCH_W: f64 = 0.2;
const STRETCH_H: f64 = 0.12;
/// The bridge between the fill's tail and the thumb pinches in by this share of their distance, up to this
/// share of the thumb's radius.
const NECK_SLOPE: f64 = 0.2;
const NECK_PINCH: f64 = 0.74;
/// The track swells around the held thumb like a membrane: a bell this share of the track's height tall, this
/// many thumb radii wide, growing by up to this share with the thumb's speed.
const BULGE: f64 = 0.043;
const BULGE_REACH: f64 = 1.35;
const BULGE_SPEED: f64 = 0.8;
/// A thumb that lands past the end takes the track's end with it, by this share of its way, but neither end of
/// the track ever reaches further out than `OVERFLOW` px.
const RUBBER_TRACK: f64 = 0.78;
const OVERFLOW: f64 = 16.0;
/// Pushed against the start the thumb leans into the wall: the wall gives this share of its way.
const WALL_GIVE: f64 = 0.75;
/// Landing against the start the thumb squashes: narrower by this share per thumb width it pushes in, at most
/// this share, and taller by this share of that.
const SQUASH_RATE: f64 = 1.15;
const SQUASH: f64 = 0.2;
const SQUASH_TALL: f64 = 0.6;
/// The fill swells with the track, by this share of the track's bell.
const FILL_BULGE: f64 = 0.8;
/// Reaching this far (px) out from under the thumb, the fill is fully shown.
const FILL_SHOWN: f64 = 6.0;
/// The track's and the fill's boxes are this much taller on both sides, to leave the swell room.
const ROOM: f64 = 8.0;
/// Holding Space or Enter glides the thumb to the end in this many seconds.
const HOLD_SECONDS: f64 = 0.9;
/// Seconds between two idle nudges.
const HINT_EVERY: f64 = 4.2;
/// The label's shimmer: how long one pass takes (s), how far the light reaches for each letter (px), and how far
/// past either end of the label its middle goes (a share of the label's width, from the middle).
mod shimmer {
    pub const SECONDS: f64 = 2.0;
    pub const SPREAD: f64 = 2.0;
    pub const REACH: f64 = 0.75;
}
/// The spinner takes the chevron's place when the track is this far drawn in.
const SPIN_AT: f64 = 0.6;
/// A custom mark and the check swap in place: the one that leaves shrinks to this scale and blurs by this much.
const SWAP_SCALE: f64 = 0.25;
const SWAP_BLUR: f64 = 4.0;
/// Opening again, the dissolved disc stays until the track is this far drawn in, and the thumb waits at the end
/// until it is this close to open.
const REFORM: f64 = 0.75;
const REOPEN: f64 = 0.09;
/// As the check appears the thumb swells and settles, by this share of its width at most.
const POP: f64 = 0.12;
const POP_KICK: [f64; 2] = [29.0, 18.7];
/// The track counts as drawn in around the thumb from here on: a success shows only then.
const DRAWN: f64 = 0.99;
/// A thumb that ended in success is lit past its edge: the canvas keeps this much more room.
const SPILL: f64 = 72.0;

mod motion {
    use crate::spring::{Tune, tune};
    /// The fill's tail follows the thumb about 90 ms behind and overshoots it by a hair as it lands.
    pub const TAIL: Tune = tune(17.0, 0.8);
    /// The membrane's edge wobbles once as it settles.
    pub const MEMBRANE: Tune = tune(24.0, 0.32);
    /// Confirmed, the thumb's clear glass turns white, and back again.
    pub const WHITEN: Tune = tune(24.0, 1.0);
    pub const SPIN: Tune = tune(18.0, 1.0);
    /// On a success the white disc dissolves into the fill's colour…
    pub const DISSOLVE: Tune = tune(40.0, 1.0);
    /// …and the chevron's three points travel to the check's.
    pub const MORPH: Tune = tune(20.0, 1.0);
    pub const SWAP: Tune = tune(30.0, 1.0);
    /// The track draws into the thumb, and opens out of it again, in one glide that does not rebound.
    pub const DRAW: Tune = tune(13.4, 1.0);
    /// Once the track is open again the thumb flies home, quicker than an early release springs back.
    pub const HOME: Tune = tune(22.0, 0.75);
}

/// The marks are one stroke of three points on a 24 px grid: a chevron at 0, a check at 1.
const CHEVRON: [f64; 6] = [9.5, 5.5, 16.0, 12.0, 9.5, 18.5];
const CHECK: [f64; 6] = [4.5, 12.75, 10.5, 18.75, 19.5, 5.25];
const SPINNER: &str = "M21 12a9 9 0 1 1-6.22-8.56";

/// How the browser runs Tailwind's `transition-*` classes that name no curve.
const USUAL: Ease = Ease(0.4, 0.0, 0.2, 1.0);

const INK: Rgb = [23.0 / 255.0; 3];
const WHITE: Rgb = [1.0; 3];
/// The kit's blue, and what is written on it.
const ACCENT: Rgb = [50.0 / 255.0, 145.0 / 255.0, 1.0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    Sm,
    #[default]
    Md,
    Lg,
    Xl,
}

impl Size {
    /// The track's height. The thumb stands 4 px inside it.
    pub const fn height(self) -> f64 {
        match self {
            Self::Sm => 40.0,
            Self::Md => 48.0,
            Self::Lg => 56.0,
            Self::Xl => 96.0,
        }
    }
    /// The thumb's mark.
    pub const fn icon(self) -> f64 {
        match self {
            Self::Sm => 16.0,
            Self::Md => 18.0,
            Self::Lg => 20.0,
            Self::Xl => 32.0,
        }
    }
}

const PAD: f64 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    /// The action is running.
    Pending,
    Success,
}

/// The thumb's idle mark, in place of the chevron (`icon`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// A picture's alpha, this wide and tall.
    Ink(PictureId, [f64; 2]),
    /// A filled square with round corners: its side and their radius.
    Square(f64, f64),
}

impl Mark {
    fn size(&self) -> [f64; 2] {
        match *self {
            Self::Ink(_, size) => size,
            Self::Square(side, _) => [side; 2],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Input {
    #[default]
    None,
    Drag,
    /// Space or Enter is held: the thumb glides to the end.
    Hold,
    /// An arrow key has sent it some of the way.
    Keys,
}

/// Every number the original writes to the page on a frame, rounded as it rounds them.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// How far the thumb is moved, and its flat disc's scale and opacity.
    pub thumb: f64,
    pub disc_scale: [f64; 2],
    pub disc: f64,
    /// The track's `left` and `right`.
    pub track: [f64; 2],
    /// The `clip-path` of the track's bed and of the fill, where it is not the pill they are at rest.
    pub bed_path: Option<String>,
    pub fill_path: Option<String>,
    pub bed: f64,
    pub done: f64,
    /// How far the fill is moved, its width and its opacity (0: hidden).
    pub fill: [f64; 2],
    pub veil: f64,
    /// How far the label and the fill's copy of it are moved, and their opacity.
    pub label: f64,
    pub copy: f64,
    pub fade: f64,
    pub status: f64,
    pub mark: f64,
    pub spinner: f64,
    pub check: f64,
    /// The three points of the chevron on its way to the check.
    pub ink: [f64; 6],
    /// A custom mark and the check, swapping: their scale and blur.
    pub leaves: [f64; 2],
    pub comes: [f64; 2],
    /// How far along the thumb is, in per cent.
    pub value: f64,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            thumb: 0.0,
            disc_scale: [1.0; 2],
            disc: 1.0,
            track: [0.0; 2],
            bed_path: None,
            fill_path: None,
            bed: 1.0,
            done: 0.0,
            fill: [0.0; 2],
            veil: 0.0,
            label: 0.0,
            copy: 0.0,
            fade: 1.0,
            status: 0.0,
            mark: 1.0,
            spinner: 0.0,
            check: 0.0,
            ink: CHEVRON,
            leaves: [1.0, 0.0],
            comes: [1.0, 0.0],
            value: 0.0,
        }
    }
}

pub struct SlideToConfirm {
    /// Its glass in the engine.
    pub id: Id,
    /// Its top left on the page, and its width.
    pub at: [f64; 2],
    pub width: f64,
    pub size: Size,
    /// The instruction written in the track.
    pub label: Words,
    pub pending_label: Option<Words>,
    pub success_label: Option<Words>,
    /// Replaces the instruction after a failure, until the next slide.
    pub error_label: Option<Words>,
    /// Share of the track the thumb must pass before letting go confirms. The end itself confirms without letting go.
    pub threshold: f64,
    /// Seconds after a success before the track opens again. 0 stays confirmed.
    pub reset_after: f64,
    /// Nudge the thumb every few seconds until it has been touched, to show that it moves.
    pub hint: bool,
    /// The label is dim and a band of light crosses it again and again.
    pub shimmer: bool,
    /// The thumb's idle mark (a chevron, which bends into the check; any other swaps with it).
    pub mark: Option<Mark>,
    /// The fill's colour, which the glass takes on a success, and the colour of what is written on it.
    pub fill_color: Rgb,
    pub fill_ink: Rgb,
    /// False leaves the track bare: the thumb pulls no fill behind it.
    pub fill: bool,
    /// The held thumb's rim mirrors the page around the track, and its mark glows.
    pub mirror: bool,
    pub disabled: bool,
    /// What the thumb is made of at rest. ([`Surface::Liquid`]: the white glass it is while the action runs.)
    pub surface: Surface,
    /// The page's theme, and the colour it stands on.
    pub dark: bool,
    pub page: Rgb,
    /// Whether any of it is in the window.
    pub visible: bool,

    state: State,
    failed: bool,
    /// What the next frame shows: it is set while one is being worked out, or between two.
    next: Option<(State, bool)>,
    confirm: bool,
    /// The last thing written beside the spinner or the check, and since when. It stays while the track opens again.
    status: Option<(Words, f64)>,
    done_at: f64,
    at_once: bool,
    /// The frame before.
    drawn: f64,
    value: f64,
    focused: bool,
    ring: bool,

    input: Input,
    /// The thumb's home is the end: the action is running or done.
    locked: bool,
    arrived: bool,
    /// Opening again: the track opens first, the thumb waits at the end.
    reopening: bool,
    homing: bool,
    drag_goal: f64,
    grab: f64,
    /// Where the drag has been lately, and when (ms): for a flick.
    trail: Vec<[f64; 2]>,
    hold: f64,
    key_value: f64,
    key_down: bool,
    nudged: bool,
    next_hint: Option<f64>,
    hovered: bool,

    lens_on: bool,
    was_visible: bool,
    /// The glass has been drawn and the flat disc is hidden; the glass is held or on its way.
    moving: bool,
    traveling: bool,

    x: Spring,
    tail: Spring,
    swell: Spring,
    press: Spring,
    white: Spring,
    collapse: Spring,
    spin: Spring,
    dissolve: Spring,
    morph: Spring,
    swap: Spring,
    pop: [Spring; 2],
    greeted: bool,
    stretch: [f64; 2],
    shown: f64,
    travel: f64,

    now: f64,
    still: bool,
    /// The theme, the page's colour and the fill's as the last frame had them.
    colors: Option<(bool, Rgb, Rgb)>,
    again: bool,
    /// Since when the spinner turns, and since when the label shimmers.
    turning: Option<f64>,
    shimmering: Option<f64>,
    /// The mark's colour goes from the first to the second and back, and its glow comes and goes.
    ink: ([Rgb; 2], Transition),
    glow: Transition,
    look: Look,
}

/// Where its parts are on the page at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    pub root: Rect,
    /// The box the label is centred in.
    pub label: Rect,
    pub thumb: Rect,
}

impl SlideToConfirm {
    pub fn new(id: Id, at: [f64; 2], width: f64, label: Words) -> Self {
        Self {
            id,
            at,
            width,
            size: Size::Md,
            label,
            pending_label: None,
            success_label: None,
            error_label: None,
            threshold: 0.9,
            reset_after: 0.0,
            hint: true,
            shimmer: true,
            mark: None,
            fill_color: ACCENT,
            fill_ink: WHITE,
            fill: true,
            mirror: false,
            disabled: false,
            surface: Surface::default(),
            dark: false,
            page: WHITE,
            visible: true,
            state: State::Idle,
            failed: false,
            next: None,
            confirm: false,
            status: None,
            done_at: 0.0,
            at_once: false,
            drawn: 0.0,
            value: 0.0,
            focused: false,
            ring: false,
            input: Input::None,
            locked: false,
            arrived: false,
            reopening: false,
            homing: false,
            drag_goal: 0.0,
            grab: 0.0,
            trail: Vec::new(),
            hold: 0.0,
            key_value: 0.0,
            key_down: false,
            nudged: false,
            next_hint: None,
            hovered: false,
            lens_on: false,
            was_visible: false,
            moving: false,
            traveling: false,
            x: Spring::default(),
            tail: Spring::default(),
            swell: Spring::default(),
            press: Spring::default(),
            white: Spring::default(),
            collapse: Spring::default(),
            spin: Spring::default(),
            dissolve: Spring::default(),
            morph: Spring::default(),
            swap: Spring::default(),
            pop: [Spring::default(); 2],
            greeted: false,
            stretch: [1.0; 2],
            shown: 0.0,
            travel: 0.0,
            now: 0.0,
            still: false,
            colors: None,
            again: false,
            turning: None,
            shimmering: None,
            ink: ([INK; 2], Transition::at(1.0)),
            glow: Transition::at(0.0),
            look: Look::default(),
        }
    }

    /// The action's state, as it was last told.
    pub fn state(&self) -> State {
        self.next.map_or(self.state, |n| n.0)
    }

    /// The last action failed (`onConfirm` threw), and nothing has been slid since.
    pub fn failed(&self) -> bool {
        self.next.map_or(self.failed, |n| n.1)
    }

    /// True once after the thumb has reached the end: run the action, and say how it went with
    /// [`SlideToConfirm::succeed`] or [`SlideToConfirm::fail`].
    pub fn take_confirm(&mut self) -> bool {
        std::mem::take(&mut self.confirm)
    }

    pub fn succeed(&mut self) {
        if self.state() == State::Pending {
            // (Answered at once, it is done on the frame that reached the end.)
            self.at_once = matches!(self.next, Some((State::Pending, _)));
            self.next = Some((State::Success, false));
        }
    }

    /// The thumb springs back to the start, and the label says what went wrong.
    pub fn fail(&mut self) {
        if self.state() == State::Pending {
            self.open(true);
        }
    }

    /// Where the slide was sent, 0 to 100: a step of the keys, the end, or back to the start.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// The focus has come to it. `ring`: from the keyboard, so that it is shown.
    pub fn focus(&mut self, ring: bool) {
        (self.focused, self.ring) = (true, ring);
    }

    pub fn blur(&mut self) {
        (self.focused, self.ring, self.key_down) = (false, false, false);
        self.let_go();
    }

    /// The drag is called off (`pointercancel`): the thumb goes home, however far it was.
    pub fn cancel(&mut self) {
        if self.input == Input::Drag {
            self.input = Input::None;
            self.value = 0.0;
            self.trail.clear();
        }
    }

    /// `cursor: grabbing`.
    pub fn grabbed(&self) -> bool {
        self.input == Input::Drag
    }

    /// What is around it has changed: it is measured again, as the original does then, and a thumb that has arrived
    /// stands at the end at once (`measure`).
    pub fn measure(&mut self) {
        self.again = true;
        if self.lens_on && self.arrived && self.input == Input::None {
            (self.x.x, self.tail.x) = (self.travel, self.travel);
        }
    }

    /// Where the band of light is on its way over the label and the spinner on its turn, in seconds from their
    /// beginning: what was on the page before this has its own.
    pub fn phases(&mut self, shimmer: Option<f64>, spin: Option<f64>) {
        if let Some(t) = shimmer {
            self.shimmering = self.shimmering.map(|_| self.now - t);
        }
        if let Some(t) = spin {
            self.turning = Some(self.now - t);
        }
    }

    /// When the next idle nudge is due, on the clock of the frames.
    pub fn nudge_at(&mut self, when: f64) {
        self.next_hint = Some(when);
    }

    /// What the last frame wrote.
    pub fn look(&self) -> &Look {
        &self.look
    }

    /// The colour of the mark, and how much it glows (0 to 1).
    pub fn mark_color(&self) -> (Rgb, f64) {
        let ([from, to], t) = &self.ink;
        (
            mixed(*from, *to, t.value(self.now)),
            self.glow.value(self.now),
        )
    }

    /// How far the band of light is over, 0 to 1, while it runs.
    pub fn band(&self) -> Option<f64> {
        self.shimmering
            .map(|since| ((self.now - since) / shimmer::SECONDS).rem_euclid(1.0))
    }

    /// How far round the spinner is, 0 to 1.
    pub fn spun(&self) -> f64 {
        self.turning
            .map_or(0.0, |since| ((self.now - since) / 0.8).rem_euclid(1.0))
    }

    /// The words beside the spinner or the check: how far they have come in, 0 to 1.
    pub fn said(&self) -> Option<(&Words, f64)> {
        // (Confirmed on this frame: React has the new word in the page already, not come in yet.)
        if let (Some((State::Pending, _)), Some(words)) = (self.next, &self.pending_label) {
            return Some((words, 0.0));
        }
        let (words, since) = self.status.as_ref()?;
        let (time, ease) = if self.still {
            (0.15, css::EASE_OUT)
        } else {
            (0.38, css::SOFT_OUT)
        };
        Some((words, played(self.now, *since, 0.0, time, ease)))
    }

    fn height(&self) -> f64 {
        self.size.height()
    }

    /// The thumb's diameter.
    fn thumb(&self) -> f64 {
        self.height() - 2.0 * PAD
    }

    /// `offsetWidth`, in whole px.
    fn wide(&self) -> f64 {
        if self.width.is_finite() {
            (self.width + 0.5).floor().max(0.0)
        } else {
            0.0
        }
    }

    pub fn places(&self) -> Places {
        let ([x, y], h, d) = (self.at, self.height(), self.thumb());
        Places {
            root: Rect::new(x, y, self.width, h),
            label: Rect::new(x + h, y, (self.width - h).max(0.0), h),
            thumb: Rect::new(x + PAD, y + PAD, d, d),
        }
    }

    /// Liquid glass rests white.
    fn pale(&self) -> f64 {
        f64::from(u8::from(self.locked || self.surface == Surface::Liquid))
    }

    fn on_dark(&self) -> bool {
        luminance(self.page) <= 0.5
    }

    fn words(&self) -> &Words {
        self.error_label
            .as_ref()
            .filter(|_| self.failed)
            .unwrap_or(&self.label)
    }

    /// Only the instruction shimmers: not an error, nor the label of a disabled slide.
    fn shimmers(&self) -> bool {
        self.shimmer && !self.failed && !self.disabled
    }

    fn usable(&self) -> bool {
        !self.locked && !self.disabled && self.state == State::Idle
    }

    /// Whether it still shows that it moves (`hint`).
    fn hints(&self) -> bool {
        self.hint && !self.nudged && self.usable() && self.visible && !self.still
    }

    fn start_lens(&mut self, still: bool) {
        if !self.lens_on && self.visible && !still {
            self.lens_on = true;
        }
    }

    fn stop_lens(&mut self) {
        if self.lens_on {
            (self.lens_on, self.moving, self.traveling) = (false, false, false);
            self.press = Spring::default();
        }
    }

    fn commit(&mut self) {
        self.locked = true;
        self.input = Input::None;
        self.value = 100.0;
    }

    /// Back to the start (`toIdle`): the track opens first, the thumb waits at the end and then goes home.
    fn open(&mut self, failed: bool) {
        self.next = Some((State::Idle, failed));
        if self.locked {
            (self.arrived, self.reopening) = (false, true);
            self.input = Input::None;
            self.value = 0.0;
        }
    }

    /// The key that sent it on its way is up, or the focus is gone.
    fn let_go(&mut self) {
        if matches!(self.input, Input::Hold | Input::Keys) {
            self.input = Input::None;
            self.value = 0.0;
        }
    }

    /// The state set since the last frame is on the page now.
    fn render(&mut self, now: f64) {
        let Some((state, failed)) = self.next.take() else {
            return;
        };
        if state == State::Success && self.state != State::Success {
            self.done_at = if std::mem::take(&mut self.at_once) {
                self.drawn
            } else {
                now
            };
        }
        (self.state, self.failed) = (state, failed);
        let says = match state {
            State::Idle => None,
            State::Pending => self.pending_label.as_ref(),
            State::Success => self.success_label.as_ref(),
        };
        if let Some(words) = says.filter(|w| !w.says.is_empty())
            && self
                .status
                .as_ref()
                .is_none_or(|(w, _)| w.says != words.says)
        {
            self.status = Some((words.clone(), now));
        }
    }

    fn on_it(&self, at: [f64; 2]) -> bool {
        let p = self.places();
        let thumb = Rect {
            x: p.thumb.x + self.look.thumb,
            ..p.thumb
        };
        inside(&p.root, 0.0, at) || inside(&thumb, 0.0, at)
    }

    /// The pointer has come onto the slide, or left it.
    fn hover(&mut self, at: Option<[f64; 2]>, engine: &mut Engine) {
        // (While it is dragged the pointer is the slide's, wherever it is.)
        let on = self.input == Input::Drag || at.is_some_and(|at| self.on_it(at));
        if on != self.hovered {
            self.hovered = on;
            if on {
                engine.enter(self.id);
            } else {
                engine.leave(self.id);
            }
        }
    }

    fn down(&mut self, at: [f64; 2], engine: &Engine) {
        if self.input == Input::Drag || !self.usable() || !self.on_it(at) {
            return;
        }
        let x = at[0] - self.at[0];
        let left = PAD + self.x.x;
        // Only the thumb starts a slide: a press elsewhere on the track does nothing.
        if x < left - 10.0 || x > left + self.thumb() + 10.0 {
            return;
        }
        self.nudged = true;
        // The press focuses the slide, and the focus does not show.
        (self.focused, self.ring) = (true, false);
        self.input = Input::Drag;
        self.grab = x - self.x.x;
        self.drag_goal = self.x.x;
        self.trail = vec![[self.x.x, engine.clock * 1000.0]];
        self.start_lens(engine.still);
    }

    fn drag_to(&mut self, at: [f64; 2], engine: &Engine) {
        if self.input != Input::Drag {
            return;
        }
        self.drag_goal = at[0] - self.at[0] - self.grab;
        let t = engine.clock * 1000.0;
        self.trail.push([self.drag_goal, t]);
        while self.trail.len() > 2 && t - self.trail[0][1] > flick::WINDOW {
            self.trail.remove(0);
        }
        // The end confirms by itself, without waiting for the finger to lift.
        if self.drag_goal >= self.travel {
            self.commit();
        }
    }

    fn up(&mut self, engine: &Engine) {
        if self.input != Input::Drag {
            return;
        }
        let way = self.drag_goal.clamp(0.0, self.travel) / self.travel;
        let speed = self.trail.first().map_or(0.0, |[x, t]| {
            let took = engine.clock * 1000.0 - t;
            if took > 0.0 && took <= flick::WINDOW * 2.0 {
                (self.drag_goal - x) / took
            } else {
                0.0
            }
        });
        self.trail.clear();
        if way >= self.threshold || (way >= flick::FROM && speed >= flick::SPEED) {
            self.commit();
        } else {
            self.input = Input::None;
            self.value = 0.0;
        }
    }

    /// A key has sent the slide to a value (0 to 100).
    fn send_to(&mut self, to: f64, still: bool) {
        if !self.usable() || self.input == Input::Drag {
            return;
        }
        self.value = to;
        self.nudged = true;
        self.key_value = to / 100.0;
        self.input = if to > 0.0 { Input::Keys } else { Input::None };
        if to >= 100.0 {
            self.commit();
        }
        self.start_lens(still);
    }

    fn key(&mut self, key: Key, down: bool, shift: bool, still: bool) -> bool {
        if matches!(key, Key::Space | Key::Enter) {
            let again = std::mem::replace(&mut self.key_down, down);
            if !down {
                if self.input == Input::Hold {
                    self.let_go();
                }
            } else if self.usable() && self.input != Input::Drag && !again {
                self.nudged = true;
                self.input = Input::Hold;
                self.hold = unit(self.x.x / self.travel);
                self.start_lens(still);
            }
            return true;
        }
        // Running or done, it keeps the focus and takes no keys.
        if !down || self.disabled || self.state != State::Idle {
            return false;
        }
        let way = |to: i8| {
            if shift {
                Nudge::Large(to)
            } else {
                Nudge::Step(to)
            }
        };
        let by = match key {
            Key::Right | Key::Up => way(1),
            Key::Left | Key::Down => way(-1),
            Key::PageUp => Nudge::Large(1),
            Key::PageDown => Nudge::Large(-1),
            Key::Home => Nudge::Min,
            Key::End => Nudge::Max,
            _ => return false,
        };
        let steps = Steps {
            min: 0.0,
            max: 100.0,
            step: 10.0,
            large: 20.0,
        };
        let to = steps.nudged(self.value, by);
        if to != self.value {
            self.send_to(to, still);
        }
        true
    }

    /// One step of every spring (`step`); true while the engine has to go on.
    fn advance(&mut self, dt: f64, still: bool, engine: &mut Engine) -> bool {
        let d = self.thumb();
        let mut goal = if self.locked { self.travel } else { 0.0 };
        match self.input {
            // The finger may pass the start: the thumb follows it there ever less. It never passes the end.
            Input::Drag if self.drag_goal < 0.0 => {
                goal = (PAD * self.drag_goal) / (d / 2.0 - self.drag_goal);
            }
            Input::Drag => goal = self.drag_goal.min(self.travel),
            Input::Keys => goal = self.key_value * self.travel,
            Input::Hold => {
                self.hold = if still {
                    1.0
                } else {
                    (self.hold + dt / HOLD_SECONDS).min(1.0)
                };
                goal = self.hold * self.travel;
                if self.hold >= 1.0 {
                    self.commit();
                }
            }
            Input::None => {}
        }
        let mut moving = false;
        if still {
            self.x = Spring::at(goal);
            self.tail = Spring::at(goal);
            self.swell = Spring::default();
            self.white = Spring::at(self.pale());
            self.stop_lens();
        } else {
            let following = matches!(self.input, Input::Drag | Input::Hold);
            self.homing &= self.input == Input::None;
            let by = if following {
                springs::DRAG
            } else if self.homing {
                motion::HOME
            } else {
                springs::SLIDE
            };
            let a = self.x.step(goal, by, dt);
            self.homing &= a;
            // The lens stays clear until it is within 6 % of the thumb's width from its target.
            let open = self.lens_on && (following || (self.x.x - goal).abs() > d * 0.06);
            let mut b = false;
            if self.lens_on {
                b = self
                    .press
                    .step(f64::from(u8::from(open)), springs::PRESS, dt);
                // On a bare track the clear glass shows the page itself: a thumb that has landed keeps the
                // mark's colour until the lens is half frosted over.
                let landing =
                    self.locked && self.input == Input::None && !self.fill && self.press.x > 0.5;
                if !open && !landing {
                    self.traveling = false;
                } else if self.moving {
                    self.traveling = true;
                }
            }
            let c = self.tail.step(self.x.x, motion::TAIL, dt);
            let held = f64::from(u8::from(following));
            let e = self.swell.step(held, motion::MEMBRANE, dt);
            let f = self.white.step(self.pale(), motion::WHITEN, dt);
            moving = a || b || c || e || f;
        }
        // The thumb reached the end: the action starts and the track draws into the thumb.
        if self.locked
            && !self.arrived
            && !self.reopening
            && (self.x.x - self.travel).abs() <= d * 0.06
        {
            (self.arrived, self.nudged, self.confirm) = (true, true, true);
            self.next = Some((State::Pending, false));
        }
        let target = f64::from(u8::from(self.arrived));
        let mut closing = false;
        if still {
            self.collapse = Spring::at(target);
        } else {
            closing = self.collapse.step(target, motion::DRAW, dt);
        }
        // The track is open again: the thumb goes home.
        let mut freed = false;
        if self.reopening && self.collapse.x <= REOPEN {
            (self.reopening, self.locked) = (false, false);
            (self.homing, freed) = (true, true);
        }
        // A success shows once the track has drawn in around the thumb, however soon it came.
        let confirmed =
            self.state == State::Success && self.input == Input::None && self.collapse.x > DRAWN;
        if confirmed && !self.greeted && !still {
            for (pop, kick) in self.pop.iter_mut().zip(POP_KICK) {
                pop.v += kick;
            }
            // The thumb is lit as it swells, as a button is by a press.
            engine.light(
                self.id,
                Alight {
                    on: Some([d; 2]),
                    press: true,
                    brief: true,
                },
            );
        }
        self.greeted = confirmed;
        let on = |yes: bool| f64::from(u8::from(yes));
        let spin = on(self.state == State::Pending && self.collapse.x > SPIN_AT);
        // Opening again, the disc forms back once the track has let go of the thumb.
        let dissolve = on(confirmed
            || (self.state != State::Success && self.dissolve.x > 0.5 && self.collapse.x > REFORM));
        let morph = on(confirmed);
        let mut marking = false;
        if still {
            self.spin = Spring::at(spin);
            self.dissolve = Spring::at(dissolve);
            self.swap = Spring::at(dissolve);
            self.morph = Spring::at(morph);
            self.pop = [Spring::default(); 2];
        } else {
            let fast = motion::DISSOLVE;
            // The spinner comes in softly and leaves as fast as the disc dissolves.
            let turns = if spin > 0.0 { motion::SPIN } else { fast };
            // The chevron bends into the check as the disc dissolves; a custom mark swaps with it at its own pace.
            let swaps = if self.mark.is_none() {
                fast
            } else {
                motion::SWAP
            };
            marking |= self.spin.step(spin, turns, dt);
            marking |= self.dissolve.step(dissolve, fast, dt);
            marking |= self.morph.step(morph, motion::MORPH, dt);
            marking |= self.swap.step(dissolve, swaps, dt);
            marking |= self.pop[0].step(0.0, springs::HOVER_X, dt);
            marking |= self.pop[1].step(0.0, springs::HOVER_Y, dt);
        }
        self.write();
        self.sync_shimmer();
        // While the glass is clear over a shimmering label the band moves in it.
        let glinting = self.shimmering.is_some() && self.lens_on && self.press.x > 0.05;
        moving || closing || marking || freed || glinting || (self.input == Input::Hold && !still)
    }

    /// The band runs while the label shows: not once the track has drawn in, nor out of view, nor with reduced motion.
    fn sync_shimmer(&mut self) {
        let on = self.shimmers() && self.visible && self.look.fade >= 0.01 && !self.still;
        if on != self.shimmering.is_some() {
            self.shimmering = on.then_some(self.now);
        }
    }

    /// From the springs to what is on the page: the thumb, the fill, both labels, the retreating track.
    fn write(&mut self) {
        let (w, h, d) = (self.wide(), self.height(), self.thumb());
        let (travel, r) = (self.travel, d / 2.0);
        let p = unit(self.x.x / travel);
        let c = unit(self.collapse.x);
        let off = c * travel;
        // Landing against the start the thumb squashes into the wall; a finger only leans it in.
        let push = if self.input == Input::Drag {
            0.0
        } else {
            (-self.x.x).max(0.0)
        };
        let squash = ((SQUASH_RATE * push) / d).min(SQUASH);
        // Past the start it leans in only as far as its squashed edge stays inside the track.
        let at = self.x.x.max(-(PAD + r * squash));
        self.shown = at;
        // The fill starts at the thumb's squashed edge, so its cap stays under the disc.
        let back = (at + r * squash).min(0.0);
        // In the fill's own box: where the tail's cap and the thumb sit.
        let tail_at = (self.tail.x - off - back).max(0.0);
        let head_at = (at - off - back).max(0.0);
        let gap = head_at - tail_at;
        let shift = 12.0 * p;
        let speed = unit(self.x.v.abs() / (22.0 * d));
        // Against the start the wall gives a little; past the end the track stretches after the thumb.
        let lead = (WALL_GIVE * PAD.min((-at).max(0.0))).min(OVERFLOW);
        let past = (RUBBER_TRACK * (at - travel).max(0.0)).min(OVERFLOW);
        self.stretch = [
            (1.0 + STRETCH_W * speed) * (1.0 - squash) * (1.0 + POP * self.pop[0].x),
            (1.0 - STRETCH_H * speed) * (1.0 + SQUASH_TALL * squash) * (1.0 + POP * self.pop[1].x),
        ];
        let stretched = self.stretch.iter().any(|s| (s - 1.0).abs() > 0.004);
        // The membrane: how far the held thumb pushes the track outward, and how wide that bell is.
        let amp = self.swell.x.max(0.0) * BULGE * h * (1.0 + BULGE_SPEED * speed);
        let reach = (BULGE_REACH * d) / 2.0;
        let bell = |by: f64, from: f64| by * (-((from / reach).powi(2))).exp();
        let fade = fixed((1.0 - 0.7 * p) * (1.0 - smooth(0.0, 1.0 / 3.0, c)), 3);
        // Lying only under the thumb the fill would just fringe its edge: it comes out over its first px of reach.
        let out = tail_at.max(head_at) - 0.5;
        let veil = if self.fill {
            let under = if self.lens_on {
                unit(self.press.x)
            } else {
                0.0
            };
            lerp(under, 1.0, unit(out / FILL_SHOWN))
        } else {
            0.0
        };
        let veil = match veil {
            v if v < 0.01 => 0.0,
            v if v > 0.99 => 1.0,
            v => fixed(v, 3),
        };
        let lift = amp * FILL_BULGE;
        let fill_path = (gap > 0.5 || lift > 0.02).then(|| {
            // The tail's pill and the thumb's disc, joined by a bridge that thins as they pull apart.
            let (a, b) = (tail_at + r, head_at + r);
            let rise = |at: f64| bell(lift, at - b);
            let bridge = (gap > 0.5).then(|| {
                let waist = (NECK_SLOPE * gap).min(NECK_PINCH * r);
                let mid = a + gap / 2.0;
                Bridge {
                    to: b,
                    mid,
                    waist,
                    rises: [rise(b), rise(a)],
                }
            });
            pill(r, d, [r, a], 1.0, bridge, &rise)
        });
        // The track's outline: a pill whose long edges rise in a bell around the thumb.
        let width = w - off + lead + past;
        let bed_path = (amp > 0.02 && width - h > 1.0).then(|| {
            let centre = PAD + at + d / 2.0 - off + lead;
            let rise = |at: f64| bell(amp, at - centre);
            pill(h / 2.0, h, [h / 2.0, width - h / 2.0], 2.0, None, &rise)
        });
        let s = fixed(unit(self.spin.x), 3);
        let u = fixed(unit(self.dissolve.x), 3);
        let k = fixed(unit(self.morph.x), 3);
        // How far the check has taken the mark's place.
        let v = fixed(unit(self.swap.x), 3);
        let swapping = v > 0.0 && v < 1.0 && self.mark.is_some();
        let gives = if u > 0.0 { fixed(1.0 - u, 3) } else { 1.0 };
        self.look = Look {
            thumb: fixed(at, 2),
            disc_scale: if stretched {
                self.stretch.map(|s| fixed(s, 3))
            } else {
                [1.0; 2]
            },
            disc: if self.lens_on { 1.0 } else { gives },
            track: [fixed(off - lead, 2), fixed(-past, 2)],
            bed_path,
            fill_path,
            // The grey track gives way under the success, so no grey rim shows around the disc.
            bed: gives,
            // With the glass, the glass itself takes the fill's colour.
            done: if self.lens_on {
                0.0
            } else {
                fixed(u.sqrt(), 3)
            },
            fill: [fixed(off + back, 2), fixed(tail_at.max(head_at) + d, 2)],
            veil,
            label: fixed(shift, 2),
            copy: fixed(shift - off - back, 2),
            fade,
            status: fixed(smooth(0.5, 1.0, c), 3),
            mark: fixed((1.0 - s) * (1.0 - v), 3),
            spinner: s,
            check: fixed((1.0 - s) * v, 3),
            ink: std::array::from_fn(|i| fixed(lerp(CHEVRON[i], CHECK[i], k), 2)),
            leaves: if swapping {
                [fixed(lerp(1.0, SWAP_SCALE, v), 3), fixed(SWAP_BLUR * v, 2)]
            } else {
                [1.0, 0.0]
            },
            comes: if swapping {
                [
                    fixed(lerp(SWAP_SCALE, 1.0, v), 3),
                    fixed(SWAP_BLUR * (1.0 - v), 2),
                ]
            } else {
                [1.0, 0.0]
            },
            value: (p * 100.0 + 0.5).floor(),
        };
    }

    /// How far the canvas reaches past the track: to either side, above it and below it.
    fn margins(&self) -> [f64; 3] {
        let d = self.thumb();
        // (Made as the slide ends, not as the success shows: see the original.)
        let spill = if self.state == State::Idle {
            0.0
        } else {
            SPILL
        };
        let round = |v: f64| (v + 0.5).floor();
        [
            round(d * 0.75 + 12.0) + OVERFLOW + spill,
            round(d * 0.3 + 6.0) + spill,
            round(d * 1.1 + 8.0) + spill,
        ]
    }

    fn lens(&self) -> Option<Lens> {
        if !self.lens_on {
            return None;
        }
        let (w, h, d) = (self.wide(), self.height(), self.thumb());
        let p = self.press.x.clamp(-0.12, 1.15);
        let pc = unit(self.press.x);
        // At rest it is the kit's clear glass, which gives way to the held lens; white only once confirmed.
        let pale = unit(self.white.x);
        let frost = (1.0 - pc) * pale;
        let open = pc.max(1.0 - pale);
        let share = ((1.0 - pc) * (1.0 - pale)).min(0.9999);
        let dark = self.on_dark();
        let mut skin = None;
        if share > 0.002 && self.surface != Surface::Liquid {
            let mut made = face(self.surface, [d; 2], dark, false, 0.5);
            (made.share, made.frost) = (share, Some(FROST));
            skin = Some(made);
        }
        let [side, top, bottom] = self.margins();
        let cx = PAD + self.shown + d / 2.0;
        let gone = unit(self.dissolve.x);
        Some(Lens {
            left: -side,
            top: -top,
            width: w + 2.0 * side,
            height: h + top + bottom,
            room: [0.0; 2],
            unit: d / OPTION_UNITS,
            cx: side + cx,
            cy: top + h / 2.0,
            hx: (d / 2.0) * (1.0 + SWELL * p) * self.stretch[0],
            hy: (d / 2.0) * (1.0 + SWELL * p) * self.stretch[1],
            radius: 999.0,
            corners: None,
            body_x: 0.0,
            aside: [0.0; 2],
            lifted: 0.0,
            droplet: Droplet::default(),
            droplets: Vec::new(),
            blob: None,
            bevel: lerp(OPTION_UNITS * 0.42, 62.0 * OPTICS, pc),
            band: 0.0,
            shadow: 0.12 * lerp(0.55, 1.0, pc),
            shadow_softness: 34.0 * OPTICS * lerp(0.6, 1.0, pc),
            shadow_offset: 22.0 * OPTICS * lerp(0.5, 1.0, pc),
            shadow_flush: false,
            face: skin,
            frame: None,
            strength: 1.0,
            color: std::array::from_fn(|i| lerp(1.0, self.fill_color[i], gone)),
            surface: self.page,
            edge_clear: 0.0,
            border: None,
            border_alpha: 1.0,
            border_width: 1.0,
            outline: None,
            refraction: Some(Refraction {
                refract: lerp(6.0, 37.0, open) * OPTICS * lerp(0.06, 1.0, open),
                magnify: 0.12 * pc,
                dispersion: 0.12 * open,
                blur_center: lerp(0.35, 4.0, frost),
                blur_edge: lerp(2.2, 4.0, frost),
                frost,
                blur: 0.0,
                blur_mix: 1.0,
                radial: 0.0,
                bezel: None,
                tab: None,
            }),
            reflection: self.mirror.then_some(d),
            tune: Tuning::default(),
            cursor_light: true,
            glow: None,
            pointer_light: true,
            screen: [self.at[0] + cx, self.at[1] + h / 2.0],
            scale: 1.0,
            stretched: [1.0; 2],
        })
    }

    /// What the mark's colour is to be: the fill's ink while the glass is clear, white on dark glass at rest.
    fn mark_goal(&self) -> Rgb {
        if self.traveling {
            if self.fill {
                return self.fill_ink;
            }
            return if self.dark { WHITE } else { INK };
        }
        let dark_glass = self.on_dark() && self.surface != Surface::Liquid;
        if self.moving && self.state == State::Idle && dark_glass {
            WHITE
        } else {
            INK
        }
    }
}

/// The bridge from the fill's tail to the thumb.
struct Bridge {
    to: f64,
    mid: f64,
    waist: f64,
    /// How far the edges rise at the thumb and at the tail.
    rises: [f64; 2],
}

/// A pill `tall` px high whose long edges rise by `rise`, as the original writes it: cut into pieces of about 6 px
/// from `from` to `to` (no fewer than `least`), with its caps of radius `r` and, for the fill, its bridge.
fn pill(
    r: f64,
    tall: f64,
    [from, to]: [f64; 2],
    least: f64,
    bridge: Option<Bridge>,
    rise: &dyn Fn(f64) -> f64,
) -> String {
    // (No more than an edge of 24 000 px has: a width somebody got wrong is not to take for ever.)
    let steps = ((to - from) / 6.0 + 0.5).floor().max(least).min(4000.0);
    let (mut upper, mut lower) = (String::new(), String::new());
    for i in 0..=steps as usize {
        let at = from + ((to - from) * i as f64) / steps;
        let up = rise(at);
        let _ = write!(upper, "L{} {}", to1(at), to2(ROOM - up));
        lower = format!("L{} {}{lower}", to1(at), to2(ROOM + tall + up));
    }
    let (mut end, mut over, mut under) = (to, String::new(), String::new());
    if let Some(b) = bridge {
        let (mid, top, low) = (to1(b.mid), to2(ROOM + b.waist), to2(ROOM + tall - b.waist));
        let [there, here] = [ROOM - b.rises[0], ROOM + tall + b.rises[1]].map(to2);
        over = format!("C{mid} {top} {mid} {top} {} {there}", to1(b.to));
        under = format!("C{mid} {low} {mid} {low} {} {here}", to1(to));
        end = b.to;
    }
    let (first, last) = (rise(from), rise(end));
    let cap = |by: f64| format!("A{r} {} 0 0 1 ", to2(r + by));
    format!(
        "M{r} {start}{upper}{over}{}{} {}{under}{lower}{}{r} {start}Z",
        cap(last),
        to1(end),
        to2(ROOM + tall + last),
        cap(first),
        start = to2(ROOM - first),
    )
}

fn to1(v: f64) -> String {
    format!("{:.1}", fixed(v, 1))
}

fn to2(v: f64) -> String {
    format!("{:.2}", fixed(v, 2))
}

fn outline(d: &str, dpr: f64) -> Outline {
    Rc::from(Path::parse_as(d, Cut::Filled(dpr)).runs.concat())
}

/// A transition between two colours, one of which is written in `oklch()`: it runs through Oklab.
fn mixed(from: Rgb, to: Rgb, t: f64) -> Rgb {
    if t <= 0.0 {
        return from;
    }
    if t >= 1.0 || from == to {
        return to;
    }
    let (a, b) = (oklab(from), oklab(to));
    let [l, a, b] = [0, 1, 2].map(|i| lerp(a[i], b[i], t));
    let m = [
        l + 0.396_337_777_4 * a + 0.215_803_757_3 * b,
        l - 0.105_561_345_8 * a - 0.063_854_172_8 * b,
        l - 0.089_484_177_5 * a - 1.291_485_548 * b,
    ]
    .map(|v| v * v * v);
    [
        4.076_741_662_1 * m[0] - 3.307_711_591_3 * m[1] + 0.230_969_929_2 * m[2],
        -1.268_438_004_6 * m[0] + 2.609_757_401_1 * m[1] - 0.341_319_396_5 * m[2],
        -0.004_196_086_3 * m[0] - 0.703_418_614_7 * m[1] + 1.707_614_701 * m[2],
    ]
    .map(|v| {
        let v = unit(v);
        if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    })
}

fn oklab(c: Rgb) -> Rgb {
    let [r, g, b] = c.map(|v| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let [l, m, s] = [
        0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_994_5 * b,
        0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b,
        0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b,
    ]
    .map(f64::cbrt);
    [
        0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    ]
}

/// How the track is painted: on the page, or into the thumb's picture of what lies beneath it, where the
/// original fades each thing by itself and leaves the filters out (dom-snapshot.ts).
#[derive(Clone, Copy, PartialEq)]
enum To {
    Page,
    Picture,
}

/// What `inside` paints, at this opacity. It is given the opacity of each thing it paints.
fn faded(to: To, opacity: f64, scene: &mut Scene, inside: impl FnOnce(f64, &mut Scene)) {
    match to {
        To::Picture if opacity < 0.01 => {}
        To::Picture => inside(opacity, scene),
        To::Page if opacity <= 0.0 => {}
        To::Page => {
            let how = Group {
                opacity,
                ..Group::default()
            };
            scene.group(how, |scene| inside(1.0, scene));
        }
    }
}

impl SlideToConfirm {
    fn text_color(&self) -> Rgba {
        if self.failed {
            return hex(if self.dark { 0xff6467 } else { 0xe7000b }, 1.0);
        }
        // (The dim label is dim only where things may move.)
        let dim = self.shimmers() && !self.still;
        hex(
            match (dim, self.dark) {
                (true, false) => 0xa1a1a1,
                (true, true) => 0x737373,
                (false, false) => 0x525252,
                (false, true) => 0xd4d4d4,
            },
            1.0,
        )
    }

    /// The top left of a label centred in `room`, which has 8 px to either side.
    fn centred(&self, room: &Rect) -> [f64; 2] {
        let [w, h] = self.words().size;
        [room.x + (room.w - w) / 2.0, room.y + (room.h - h) / 2.0]
    }

    /// The track, the label and the fill, with the slide's top left at `x` and `y`. (On the page it is given where it
    /// is and not moved there by a group: the browser puts each box on whole px by where it lies on the page.)
    fn paint_track(&self, to: To, [x, y]: [f64; 2], dpr: f64, scene: &mut Scene) {
        let (w, h, d) = (self.wide(), self.height(), self.thumb());
        let look = &self.look;
        // (The original writes its styles with two decimals, and a layout is in 64ths of a px.)
        let cents = |v: f64| (v * 100.0).round() / 100.0;
        let laid = |v: f64| (cents(v) * 64.0).trunc() / 64.0;
        let [left, right] = look.track.map(laid);
        let long = (w - left - right).max(0.0);
        let shift = |x: f64, y: f64| Group {
            matrix: Matrix::shift(cents(x), y),
            ..Group::default()
        };
        // The corner of the track, whose ends move by themselves.
        let on = [x + left, y];
        let bed = if self.dark {
            with_alpha(WHITE, 0.1)
        } else {
            with_alpha([0.0; 3], 0.06)
        };
        faded(to, look.bed, scene, |a, scene| {
            let all = Rect::new(on[0], on[1] - ROOM, long, h + 2.0 * ROOM);
            let clip = Rect::new(on[0], on[1], long, h);
            cut_by(look.bed_path.as_deref(), &all, clip, dpr, scene, |scene| {
                scene.fill(all, all.w.min(all.h) / 2.0, dimmed(bed, a));
            });
        });
        faded(to, look.done, scene, |a, scene| {
            let all = Rect::new(on[0], on[1], long, h);
            scene.fill(all, long.min(h) / 2.0, with_alpha(self.fill_color, a));
        });
        faded(to, look.status, scene, |a, scene| {
            let Some((words, come)) = self.said() else {
                return;
            };
            let [tw, th] = words.size;
            // `pr-3`, against the track's left edge.
            let at = [on[0] - 12.0 - tw, on[1] + (h - th) / 2.0];
            let ink = with_alpha(if self.dark { WHITE } else { INK }, a);
            let (down, blur) = if self.still { (0.0, 0.0) } else { (4.0, 3.0) };
            let away = 1.0 - come;
            let how = Group {
                matrix: Matrix::shift(0.0, down * away),
                blur: if to == To::Page { blur * away } else { 0.0 },
                ..Group::default()
            };
            faded(to, come, scene, |b, scene| {
                scene.group(how, |scene| words.paint(at, dimmed(ink, b), scene));
            });
        });
        let room = Rect::new(x + h, y, (w - h).max(0.0), h);
        let boxed = |x: f64, y: f64, room: Rect| Group {
            clip: Some((room, [0.0; 4])),
            ..shift(x, y)
        };
        faded(to, look.fade, scene, |a, scene| {
            scene.group(boxed(look.label, 0.0, room), |scene| {
                let at = self.centred(&room);
                self.words().paint(at, dimmed(self.text_color(), a), scene);
                if to == To::Page {
                    self.paint_band(at, scene);
                }
            });
        });
        // The fill the thumb pulls behind it, with its own copy of the label.
        faded(to, look.veil, scene, |a, scene| {
            let (along, wide) = (look.fill[0], laid(look.fill[1]));
            let all = Rect::new(x + PAD, y + PAD - ROOM, wide, d + 2.0 * ROOM);
            let corner = all.w.min(all.h) / 2.0;
            let clip = Rect::new(all.x, y + PAD, wide, d);
            let inside = |scene: &mut Scene| {
                scene.fill(all, corner, with_alpha(self.fill_color, a));
                let rounded = Group {
                    clip: Some((all, [corner; 4])),
                    ..Group::default()
                };
                scene.group(rounded, |scene| {
                    faded(to, look.fade, scene, |b, scene| {
                        let ink = with_alpha(self.fill_ink, a * b);
                        // (Over the label: 4 px less to the left and 4 px further down in a box that is 4 px further up.)
                        let copy = Rect::new(x + h, y, room.w, h);
                        scene.group(boxed(look.copy, 0.0, copy), |scene| {
                            self.words().paint(self.centred(&copy), ink, scene);
                        });
                    });
                });
            };
            scene.group(shift(along, 0.0), |scene| {
                cut_by(look.fill_path.as_deref(), &all, clip, dpr, scene, inside);
            });
        });
    }

    /// The mask (`bandOf`) on a label whose top left is at `x` and `y`, with its middle `lane` label widths past the label's.
    fn light(&self, [x, y]: [f64; 2], lane: f64) -> (Rect, Paint) {
        let [wide, tall] = self.words().size;
        let half = shimmer::SPREAD * self.words().says.encode_utf16().count() as f64;
        let at = Rect::new(x + wide * (0.5 + lane) - half, y, 2.0 * half, tall);
        let stops = vec![
            (0.0, [0.0; 4]),
            (0.5, [0.0, 0.0, 0.0, 1.0]),
            (1.0, [0.0; 4]),
        ];
        (at, Paint::Linear(90.0, stops))
    }

    /// Where the band's middle is, in label widths from the label's.
    fn lane(&self) -> Option<f64> {
        self.band()
            .map(|t| lerp(-shimmer::REACH, shimmer::REACH, t))
    }

    fn lit(&self) -> Rgba {
        with_alpha(if self.dark { WHITE } else { [0.0; 3] }, 1.0)
    }

    /// The band of light: the same label lit, under a mask that goes over it.
    fn paint_band(&self, at: [f64; 2], scene: &mut Scene) {
        let Some(lane) = self.lane() else { return };
        let [wide, tall] = self.words().size;
        let how = Group {
            mask: vec![self.light(at, lane)],
            clip: Some((Rect::new(at[0] + lane * wide, at[1], wide, tall), [0.0; 4])),
            ..Group::default()
        };
        scene.group(how, |scene| self.words().paint(at, self.lit(), scene));
    }

    /// The band in the thumb's picture (`paintBand`): only ahead of the fill, which covers the label behind the thumb.
    fn paint_glint(&self, dpr: f64, scene: &mut Scene) {
        let Some(lane) = self.lane().filter(|_| self.words().size[0] > 0.0) else {
            return;
        };
        let (w, h) = (self.wide(), self.height());
        let room = Rect::new(h, 0.0, (w - h).max(0.0), h);
        let [x, y] = self.centred(&room);
        let at = [x + self.look.label, y];
        // (The original keeps the lit label in a canvas of whole px, and stretches it back by a hair.)
        let dpr = dpr.clamp(0.1, 2.0);
        let whole = |v: f64| {
            let v = (v.ceil() * dpr).max(1.0);
            v / v.ceil()
        };
        let size = self.words().size;
        let how = Group {
            matrix: Matrix::about(at, [whole(size[0]), whole(size[1])], [0.0; 2]),
            mask: vec![self.light(at, lane)],
            ..Group::default()
        };
        let ahead = if self.look.veil > 0.0 {
            PAD + self.look.fill[0] + self.look.fill[1]
        } else {
            -1e4
        };
        let cut = Group {
            clip: Some((Rect::new(ahead, -1e4, 2e4, 2e4), [0.0; 4])),
            opacity: self.look.fade,
            ..Group::default()
        };
        if self.look.fade > 0.0 {
            scene.group(cut, |scene| {
                scene.group(how, |scene| self.words().paint(at, self.lit(), scene));
            });
        }
    }

    /// The thumb's flat disc and what is on it. As a browser does with what has a `translate`, its box is put on whole
    /// px where it is at rest, and then moved by any part of one.
    fn paint_thumb(&self, root: &Rect, scene: &mut Scene) {
        let (d, look) = (self.thumb(), &self.look);
        let rest = Rect::new(root.x + PAD, root.y + PAD, d, d);
        let whole = Group {
            svg: Some(rest),
            ..Group::default()
        };
        let own = Group {
            matrix: Matrix::shift(rest.x, rest.y),
            ..Group::default()
        };
        // (A mark is a layer of its own, and lies straight on the page, not in the thumb's.)
        for (layer, paint) in [
            (Some([0.0; 2]), Self::paint_disc as fn(&Self, &mut Scene)),
            (None, Self::paint_marks),
        ] {
            let moved = Group {
                matrix: Matrix::shift(look.thumb, 0.0),
                layer,
                ..Group::default()
            };
            scene.group(moved, |scene| {
                scene.group(whole.clone(), |scene| {
                    scene.group(own.clone(), |scene| paint(self, scene));
                });
            });
        }
    }

    /// The lit disc, with the thumb's own top left at the origin.
    fn paint_disc(&self, scene: &mut Scene) {
        let (d, look) = (self.thumb(), &self.look);
        let at = Rect::new(0.0, 0.0, d, d);
        if !self.moving && look.disc > 0.0 {
            let how = Group {
                matrix: Matrix::about(at.middle(), look.disc_scale, [0.0; 2]),
                opacity: look.disc,
                ..Group::default()
            };
            scene.group(how, |scene| {
                for (y, blur, alpha) in [(3.0, 8.0, 0.12), (1.0, 2.0, 0.14)] {
                    scene.items.push(Item::Shadow {
                        of: at,
                        corners: [d / 2.0; 4],
                        by: [0.0, y],
                        blur,
                        spread: 0.0,
                        color: [0.0, 0.0, 0.0, alpha],
                        inset: false,
                    });
                }
                scene.fill(at, d / 2.0, with_alpha(WHITE, 1.0));
            });
        }
    }

    /// What is on it: the mark, what turns while it is being sent, and the check; from the same origin.
    fn paint_marks(&self, scene: &mut Scene) {
        let (d, look) = (self.thumb(), &self.look);
        let at = Rect::new(0.0, 0.0, d, d);
        let (color, glow) = self.mark_color();
        let middle = at.middle();
        let icon = self.size.icon();
        let swap = |[scale, blur]: [f64; 2], layer: Option<[f64; 2]>| Group {
            matrix: Matrix::about(middle, [scale; 2], [0.0; 2]),
            blur,
            layer,
            ..Group::default()
        };
        let faint = |opacity: f64| Group {
            opacity,
            ..Group::default()
        };
        if look.mark > 0.0 {
            // (It lies in the thumb's own layer.)
            let how = Group {
                layer: Some([0.0; 2]),
                ..faint(look.mark)
            };
            scene.group(how, |scene| {
                let mark = |color: Rgba, scene: &mut Scene| {
                    scene.group(swap(look.leaves, None), |scene| match self.mark {
                        None => stroke(&points(look.ink), middle, icon, 2.25, color, scene),
                        Some(mark) => {
                            let [w, h] = mark.size();
                            let at = Rect::new(middle[0] - w / 2.0, middle[1] - h / 2.0, w, h);
                            match mark {
                                Mark::Ink(picture, _) => {
                                    scene.items.push(Item::Ink(picture, at, color));
                                }
                                Mark::Square(_, corner) => scene.fill(at, corner, color),
                            }
                        }
                    });
                };
                if glow > 0.0 {
                    // `drop-shadow(0 0 5px rgb(255 255 255 / .35))`, on its way in or out.
                    let soft = Group {
                        blur: 5.0 * glow,
                        ..Group::default()
                    };
                    scene.group(soft, |scene| mark(with_alpha(WHITE, 0.35 * glow), scene));
                }
                mark(with_alpha(color, 1.0), scene);
            });
        }
        if look.spinner > 0.0 {
            let t = self.turning.map_or(0.0, |since| self.now - since);
            let mut how = faint(look.spinner);
            if self.still {
                // It breathes in place of turning.
                let t = (t / 1.6).rem_euclid(1.0) * 2.0;
                let k = css::EASE_IN_OUT.at(if t > 1.0 { t - 1.0 } else { t });
                how.opacity *= lerp(1.0, 0.35, if t > 1.0 { 1.0 - k } else { k });
            } else {
                how.matrix = Matrix::turned(middle, self.spun() * std::f64::consts::TAU);
                how.layer = Some([0.0; 2]);
            }
            let half = icon / 2.0;
            let at = [middle[0] - half, middle[1] - half];
            let svg = Group {
                svg: Some(Rect::new(at[0], at[1], icon, icon)),
                ..Group::default()
            };
            scene.group(how, |scene| {
                scene.group(svg, |scene| {
                    scene.items.push(Item::Drawn {
                        d: SPINNER.into(),
                        at,
                        scale: icon / 24.0,
                        width: 2.5 * icon / 24.0,
                        color: with_alpha(color, 1.0),
                    });
                });
            });
        }
        if look.check > 0.0 {
            scene.group(faint(look.check), |scene| {
                let ink = with_alpha(self.fill_ink, 1.0);
                // (The spinner turns in a layer of the browser's own, so what lies over it has one too. As measured, that
                // begins a px outside the thumb's box.)
                scene.group(swap(look.comes, Some([-1.0; 2])), |scene| match self.mark {
                    None => stroke(&points(look.ink), middle, icon, 2.25, ink, scene),
                    Some(_) => stroke(&points(CHECK), middle, icon, 2.5, ink, scene),
                });
            });
        }
    }
}

/// Paints under a `clip-path`: a path with `all`'s top left at its origin, or a pill where there is none.
fn cut_by(
    path: Option<&str>,
    all: &Rect,
    pill: Rect,
    dpr: f64,
    scene: &mut Scene,
    paint: impl FnOnce(&mut Scene),
) {
    let Some(d) = path else {
        let cut = Group {
            clip: Some((pill, [pill.w.min(pill.h) / 2.0; 4])),
            loose: true,
            ..Group::default()
        };
        return scene.group(cut, paint);
    };
    let cut = Group {
        matrix: Matrix::shift(all.x, all.y),
        path: Some(outline(d, dpr)),
        ..Group::default()
    };
    let back = Group {
        matrix: Matrix::shift(-all.x, -all.y),
        ..Group::default()
    };
    scene.group(cut, |scene| scene.group(back, paint));
}

fn dimmed([r, g, b, a]: Rgba, by: f64) -> Rgba {
    [r, g, b, a * by]
}

fn points(v: [f64; 6]) -> [[f64; 2]; 3] {
    [[v[0], v[1]], [v[2], v[3]], [v[4], v[5]]]
}

/// A stroke on the 24 px grid, about `middle`.
fn stroke(
    points: &[[f64; 2]],
    middle: [f64; 2],
    size: f64,
    width: f64,
    color: Rgba,
    scene: &mut Scene,
) {
    let k = size / 24.0;
    let half = size / 2.0;
    let svg = Group {
        svg: Some(Rect::new(middle[0] - half, middle[1] - half, size, size)),
        ..Group::default()
    };
    scene.group(svg, |scene| {
        scene.items.push(Item::Stroke {
            points: points
                .iter()
                .map(|p| [0, 1].map(|i| middle[i] + (p[i] - 12.0) * k))
                .collect(),
            width: width * k,
            color,
        });
    });
}

impl Component for SlideToConfirm {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        match event {
            Event::Move(at) => {
                engine.pointer(*at);
                self.hover(Some(*at), engine);
                self.drag_to(*at, engine);
            }
            Event::Gone => {
                engine.pointer_gone();
                self.hover(None, engine);
            }
            // (Only a move tells the light where the pointer is, as in engine.ts.)
            Event::Down(at) => {
                self.hover(Some(*at), engine);
                if self.on_it(*at) {
                    engine.down(self.id, *at, None);
                }
                self.down(*at, engine);
            }
            Event::Up(at) => {
                engine.up();
                self.up(engine);
                self.hover(Some(*at), engine);
            }
            Event::Key { key, down, shift } => {
                if !self.focused {
                    return false;
                }
                // The first key brings the outline back that a press had left away.
                self.ring |= *down;
                return self.key(*key, *down, *shift, engine.still) || *down;
            }
            Event::Wheel(..) | Event::Text(_) => return false,
        }
        true
    }

    fn step(&mut self, Tick { now, dt, still }: Tick, engine: &mut Engine) -> bool {
        (self.drawn, self.still) = (self.now, still);
        self.now = now;
        self.render(now);
        if self.state == State::Success
            && self.reset_after > 0.0
            && !self.reopening
            && now >= self.done_at + self.reset_after - 1e-9
        {
            self.open(false);
            self.render(now);
        }
        if self.disabled && !self.arrived && !self.reopening {
            (self.input, self.locked, self.value) = (Input::None, false, 0.0);
        }
        let (w, h) = (self.wide(), self.height());
        let travel = (w - h).max(1.0);
        if travel != self.travel {
            self.travel = travel;
            if self.arrived && self.input == Input::None {
                (self.x.x, self.tail.x) = (travel, travel);
            }
        }
        if self.visible && !self.was_visible {
            self.start_lens(still);
        }
        self.was_visible = self.visible;
        self.turning.get_or_insert(now);
        // The idle nudge: a small push the spring returns, until the thumb has been touched.
        let due = *self.next_hint.get_or_insert(now + HINT_EVERY);
        if now >= due - 1e-9 {
            // (As an interval keeps its beat; one that has slept begins again.)
            let next = due + HINT_EVERY;
            self.next_hint = Some(if next > now { next } else { now + HINT_EVERY });
            if self.hints() && self.input == Input::None {
                self.x.v = 8.0 * self.thumb();
            }
        }
        let view = engine.views.entry(self.id).or_insert_with(|| {
            let mut view = View::new(Make {
                swell: false,
                ..Make::default()
            });
            view.own = false;
            view.blind = true;
            view
        });
        view.host = Some(Host {
            x: self.at[0],
            y: self.at[1],
            w,
            h,
            corners: [h / 2.0; 4],
            surface: self.page,
        });
        (view.visible, view.disabled) = (self.visible, self.disabled);
        self.advance(dt, still, engine)
    }

    fn waits(&self) -> bool {
        let coming = self.said().is_some_and(|(_, come)| come < 1.0);
        coming
            || self.next.is_some()
            || self.shimmering.is_some()
            || self.hints()
            || self.look.spinner > 0.0
            || self.ink.1.moving(self.now)
            || self.glow.moving(self.now)
            || (self.state == State::Success && self.reset_after > 0.0)
    }

    fn shape(&mut self, engine: &mut Engine) {
        let lens = self.lens();
        // The flat disc hides only once the lens has drawn its first frame.
        if lens.is_some() && self.visible && !self.moving {
            self.moving = true;
            self.traveling |= self.input != Input::None || self.press.x > 0.05;
        }
        // Other colours: everything is measured again.
        let colors = (self.dark, self.page, self.fill_color);
        let others = self.colors.replace(colors).is_some_and(|c| c != colors);
        if others {
            self.measure();
        }
        let again = std::mem::take(&mut self.again);
        if let Some(view) = engine.views.get_mut(&self.id) {
            view.lens = lens.filter(|_| self.visible);
            view.read = view.read.wrapping_add(u32::from(again));
        }
        let (goal, now) = (self.mark_goal(), self.now);
        let (ends, t) = &mut self.ink;
        let to = usize::from(t.target() > 0.5);
        if goal != ends[to] {
            if goal != ends[1 - to] {
                *ends = [mixed(ends[0], ends[1], t.value(now)), goal];
                *t = Transition::at(0.0);
            }
            let end = f64::from(u8::from(t.target() < 0.5));
            t.go(end, now, 0.15, USUAL);
        }
        let glow = f64::from(u8::from(self.mirror && self.traveling));
        self.glow.go(glow, now, 0.2, USUAL);
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let root = self.places().root;
        let how = Group {
            opacity: if self.disabled { 0.4 } else { 1.0 },
            ..Group::default()
        };
        if self.lens_on {
            let [side, top, _] = self.margins();
            let mut back = Scene::default();
            let inside = Group {
                matrix: Matrix::shift(side, top),
                ..Group::default()
            };
            back.group(inside, |scene| {
                self.paint_track(To::Picture, [0.0; 2], engine.dpr.min(2.0), scene);
                self.paint_glint(engine.dpr, scene);
            });
            scene.backs.insert(self.id, back.items);
        }
        scene.group(how, |scene| {
            // (The slide stacks by itself: its outline lies under all that is in it, the thumb's light too.)
            if self.ring && self.focused {
                ring(&root, root.h / 2.0, 2.0, scene);
            }
            self.paint_track(To::Page, [root.x, root.y], engine.dpr, scene);
            scene.within(Owner::Host(self.id), |scene| {
                if self.lens_on {
                    scene.glass(self.id);
                }
                self.paint_thumb(&root, scene);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Y: f64 = 148.0;

    struct Page {
        slide: SlideToConfirm,
        engine: Engine,
        now: f64,
    }

    impl Page {
        fn new(change: impl FnOnce(&mut SlideToConfirm)) -> Self {
            let label = Words::whole(1, [80.0, 20.0], "Slide");
            let mut slide = SlideToConfirm::new(1, [100.0, 100.0], 296.0, label);
            slide.size = Size::Xl;
            change(&mut slide);
            let mut page = Self {
                slide,
                engine: Engine::default(),
                now: 0.0,
            };
            page.run(0.2);
            page
        }
        fn run(&mut self, seconds: f64) {
            let end = self.now + seconds;
            while self.now < end {
                self.now += 1.0 / 60.0;
                self.engine.frame_with(self.now, &mut [&mut self.slide]);
                self.slide.paint(&self.engine, &mut Scene::default());
                self.engine.clock = self.now;
            }
        }
        fn tell(&mut self, event: &Event) {
            self.slide.event(event, &mut self.engine);
        }
        fn press(&mut self, key: Key, down: bool) {
            self.tell(&Event::Key {
                key,
                down,
                shift: false,
            });
        }
        /// Drags the thumb this far (the whole way is 200 px) in so many seconds.
        fn drag(&mut self, far: f64, seconds: f64) {
            self.tell(&Event::Down([148.0, Y]));
            for i in 1..=10 {
                self.run(seconds / 10.0);
                self.tell(&Event::Move([148.0 + far * f64::from(i) / 10.0, Y]));
            }
        }
        fn up(&mut self, far: f64) {
            self.tell(&Event::Up([148.0 + far, Y]));
        }
    }

    #[test]
    fn let_go_early_it_goes_home_and_past_the_threshold_it_confirms() {
        let mut p = Page::new(|_| {});
        p.drag(120.0, 1.0);
        p.run(0.5);
        p.up(120.0);
        p.run(1.5);
        assert!(!p.slide.take_confirm());
        assert_eq!((p.slide.look.thumb, p.slide.state()), (0.0, State::Idle));
        p.drag(184.0, 1.0);
        p.run(0.5);
        p.up(184.0);
        p.run(1.0);
        assert!(p.slide.take_confirm() && !p.slide.take_confirm());
        assert_eq!(
            (p.slide.look.thumb, p.slide.state()),
            (200.0, State::Pending)
        );
    }

    #[test]
    fn the_outline_lies_lowest_and_in_no_picture() {
        let mut p = Page::new(|_| {});
        p.run(0.5);
        let lines = |p: &Page| {
            let mut scene = Scene::default();
            p.slide.paint(&p.engine, &mut scene);
            let first = scene
                .items
                .iter()
                .position(|it| !matches!(it, Item::Open(_)));
            let apart = first.is_some_and(|i| matches!(scene.items[i], Item::Enter(Owner::Skip)));
            (
                apart,
                scene
                    .items
                    .iter()
                    .filter(|it| matches!(it, Item::Line(..)))
                    .count(),
            )
        };
        assert_eq!(lines(&p), (false, 0));
        p.slide.focus(true);
        assert_eq!(lines(&p), (true, 1));
        p.slide.blur();
        assert_eq!(lines(&p), (false, 0));
    }

    #[test]
    fn a_flick_confirms_and_the_end_needs_no_letting_go() {
        let mut p = Page::new(|_| {});
        p.drag(130.0, 0.1);
        p.up(130.0);
        p.run(1.0);
        assert!(p.slide.take_confirm(), "1.3 px a ms");
        let mut p = Page::new(|_| {});
        p.drag(210.0, 1.0);
        p.run(1.0);
        assert!(p.slide.take_confirm(), "still held");
    }

    #[test]
    fn done_it_opens_again_by_itself_and_failed_at_once() {
        let mut p = Page::new(|s| {
            s.reset_after = 1.0;
            s.success_label = Some(Words::whole(2, [40.0, 20.0], "Done"));
            s.error_label = Some(Words::whole(3, [60.0, 20.0], "No"));
        });
        p.slide.succeed();
        p.run(0.1);
        assert_eq!(
            p.slide.state(),
            State::Idle,
            "nothing ran that could succeed"
        );
        p.drag(210.0, 0.5);
        p.run(1.0);
        p.slide.succeed();
        p.run(0.8);
        let look = p.slide.look().clone();
        assert_eq!(
            (p.slide.state(), look.bed, look.status),
            (State::Success, 0.0, 1.0)
        );
        assert_eq!(look.ink, CHECK);
        assert_eq!(p.slide.said().map(|(w, _)| w.says.as_str()), Some("Done"));
        p.run(3.0);
        assert_eq!((p.slide.state(), p.slide.look().thumb), (State::Idle, 0.0));
        p.up(0.0);
        p.drag(210.0, 0.5);
        p.run(1.0);
        p.slide.fail();
        p.run(2.0);
        assert!(p.slide.failed() && p.slide.look().thumb == 0.0);
        assert_eq!(p.slide.words().says, "No");
    }

    #[test]
    fn measured_again_on_its_way_it_stands_at_the_end_once_it_has_arrived() {
        let mut p = Page::new(|_| {});
        p.drag(60.0, 1.0);
        let before = p.slide.x.x;
        p.slide.measure();
        assert_eq!(p.slide.x.x, before);
        p.drag(190.0, 0.2);
        p.up(190.0);
        while !p.slide.arrived {
            p.run(0.01);
            assert!(p.now < 10.0);
        }
        p.slide.x.x -= 5.0;
        p.slide.measure();
        assert_eq!(p.slide.x.x, p.slide.travel);
    }

    #[test]
    fn a_key_held_for_its_time_confirms_and_one_let_go_does_not() {
        let mut p = Page::new(|_| {});
        p.press(Key::Enter, true);
        p.run(1.2);
        assert_eq!(p.slide.look().thumb, 0.0, "the focus is elsewhere");
        p.slide.focus(true);
        p.press(Key::Enter, false);
        p.press(Key::Enter, true);
        p.run(0.5);
        assert!(p.slide.look().thumb > 80.0);
        p.press(Key::Enter, false);
        p.run(1.5);
        assert!(!p.slide.take_confirm() && p.slide.look().thumb == 0.0);
        p.press(Key::Space, true);
        p.run(1.6);
        assert!(p.slide.take_confirm());
    }

    #[test]
    fn arrows_send_it_a_tenth_of_the_way() {
        let mut p = Page::new(|s| s.hint = false);
        p.slide.focus(true);
        p.press(Key::Right, true);
        p.press(Key::PageUp, true);
        p.run(1.5);
        assert_eq!((p.slide.value(), p.slide.look().thumb), (30.0, 60.0));
        p.slide.blur();
        p.run(1.5);
        assert_eq!((p.slide.value(), p.slide.look().thumb), (0.0, 0.0));
    }

    #[test]
    fn disabled_it_takes_nothing() {
        let mut p = Page::new(|s| s.disabled = true);
        p.slide.focus(true);
        p.press(Key::End, true);
        p.drag(210.0, 0.5);
        p.run(5.0);
        assert!(!p.slide.take_confirm() && p.slide.look().thumb == 0.0);
    }

    #[test]
    fn it_shows_that_it_moves_until_it_has_been_touched() {
        let far = |p: &mut Page| {
            (0..360).fold(0.0, |most: f64, _| {
                p.run(1.0 / 60.0);
                most.max(p.slide.look().thumb)
            })
        };
        let mut p = Page::new(|_| {});
        assert!(p.slide.waits() && far(&mut p) > 10.0);
        p.tell(&Event::Down([148.0, Y]));
        p.up(0.0);
        p.run(1.0);
        assert!(far(&mut p) < 1.0);
    }

    /// Without motion it is where it is going on the next frame, with no glass.
    #[test]
    fn without_motion() {
        let mut p = Page::new(|_| {});
        p.engine.still = true;
        p.drag(210.0, 0.5);
        p.run(0.1);
        assert!(p.slide.take_confirm());
        p.slide.succeed();
        p.run(0.1);
        assert_eq!((p.slide.look().done, p.slide.look().ink), (1.0, CHECK));
        assert!(p.engine.uniforms(1).is_none() || !p.slide.lens_on);
    }

    #[test]
    fn a_slide_of_nothing_draws() {
        for width in [0.0, -10.0, f64::NAN, f64::INFINITY, 1e9] {
            let mut p = Page::new(|s| {
                (s.width, s.label, s.threshold) = (width, Words::default(), f64::NAN);
                s.success_label = Some(Words::default());
            });
            p.drag(50.0, 0.1);
            p.up(50.0);
            p.run(0.5);
            p.slide.succeed();
            p.run(0.5);
            p.tell(&Event::Gone);
        }
    }
}
