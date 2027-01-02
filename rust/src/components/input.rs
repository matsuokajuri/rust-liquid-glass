//! `GlassInput` (glass-input.tsx): a text field of liquid glass whose clear button is a droplet of it. While there is
//! text the droplet pinches off the field's end; as the text goes it melts back in. A value that fails its check shakes
//! the field from side to side, its label and its message with it, and the message ([`Message`]) is a pill that rises in
//! under the field and goes up and out of a blur two seconds later. Both motions are those of Lué Studio's contact form
//! (lue.studio/contact).
//!
//! The text is the caller's: it edits and lays it out, and says here what there is to see of it ([`Typed`]), with the
//! caret and the selection as boxes. What the field takes from the pointer it says in turn ([`Said`]).

use super::accordion::laid;
use super::button::{Colors, DISABLED, Glass, RING};
use super::parts::{Icon, ink, inside};
use super::{Component, Event, Key, Tick};
use crate::css::Ease;
use crate::engine::{Engine, Id, View};
use crate::layer::{Drops, Host, Make, Optics};
use crate::makes;
use crate::moves::{Moves, Timing, Way};
use crate::scene::{Group, Matrix, Owner, Rect, Rgba, Scene, Words, hex};
use crate::surface::{Surface, luminance};
use crate::view::Rgb;

/// Apart, the body ends this far from the host's end (× its height): the droplet, as tall as the field, and the
/// engine's gap. The text's room closes by it.
const APART: f64 = 1.25;
const GAP: f64 = 8.0;
/// `ease` of the original, of everything that changes in the field.
const EASE: Ease = Ease(0.2, 0.8, 0.2, 1.0);
/// The room closes in this long; the cross goes in the first, and comes in the second after the third.
const ROOM: f64 = 0.3;
const CROSS: [f64; 3] = [0.15, 0.3, 0.15];
/// How small, and how blurred, the cross is before it comes.
const SMALL: f64 = 0.4;
const SOFT: f64 = 6.0;

/// The shake of a value that fails its check (INPUT_SHAKE): these steps to the side (px) in this long, each step on this
/// curve (motion's easeIn). Lué Studio's numbers.
const SHAKE: [f64; 6] = [0.0, -2.0, 2.0, -2.0, 2.0, 0.0];
const SHAKE_TIME: f64 = 0.2;
const SHAKE_EASE: Ease = Ease(0.42, 0.0, 1.0, 1.0);

/// A message's pill (INPUT_ERROR). It comes in from `FROM` (px under its place, scale, blur) on a spring (motion's
/// `bounce` and `visualDuration`), stays `HIDE_AFTER`, and goes to `LEAVE` in `LEAVE_TIME` on motion's easeOut. Lué
/// Studio's numbers.
const FROM: [f64; 3] = [20.0, 0.9, 4.0];
const LEAVE: [f64; 3] = [-20.0, 1.4, 12.0];
const SPRING: [f64; 2] = [0.2, 0.2];
pub const HIDE_AFTER: f64 = 2.0;
const LEAVE_TIME: f64 = 0.3;
const CSS_OUT: Ease = Ease(0.0, 0.0, 0.58, 1.0);
/// Reduced motion: it only fades.
const FADE: f64 = 0.15;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl InputSize {
    /// Height, the space at each end, and how large an icon is.
    pub const fn measures(self) -> [f64; 3] {
        match self {
            Self::Small => [32.0, 12.0, 14.0],
            Self::Medium => [40.0, 16.0, 16.0],
            Self::Large => [48.0, 18.0, 18.0],
        }
    }

    /// The type its text is set in: font size and line height. Weight 500 for what is typed, 400 for the placeholder.
    /// (On a phone it is 16 px at every size.)
    pub const fn font(self) -> [f64; 2] {
        match self {
            Self::Small => [13.0, 19.5],
            Self::Medium => [14.0, 20.0],
            Self::Large => [16.0, 24.0],
        }
    }
}

/// What there is to see of the text, in the px of the input's own box: see [`GlassInput::places`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typed {
    pub words: Words,
    /// How far it is scrolled to the left.
    pub scrolled: f64,
    /// Where the caret is, while it shows.
    pub caret: Option<Rect>,
    /// What is selected, and its colour.
    pub selection: Vec<(Rect, Rgba)>,
}

/// What the user did with it since it was last asked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    /// A press on the field, this far from the left of the input's box: the focus and the caret go there.
    Pressed(f64),
    /// The droplet was pressed: the text goes, and the caret comes back to the field.
    Cleared,
    /// The pill of this message comes in (true) or starts to go: what is below makes room as it does (`onShownChange`).
    Message(usize, bool),
}

/// What of it has the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Text,
    Droplet,
}

/// Where its parts are, at rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub glass: Rect,
    pub start: Option<Rect>,
    /// The box of the text, as tall as the field inside its border.
    pub input: Rect,
    pub end: Option<Rect>,
    pub droplet: Option<Rect>,
}

/// One pill of a message.
struct Pill {
    born: f64,
    leaving: bool,
    /// How far along its way in, or out, and from where: its opacity, its place, its scale and its blur.
    way: Moves<1>,
    /// What has yet to set out: a fade (`reduced()`) does so on the frame after the browser was told of it, where the
    /// others are started at once (`now()`).
    due: Option<Way>,
    from: [f64; 4],
    to: [f64; 4],
}

/// The message of a value that failed its check (GlassInputError), as a pill under the field.
pub struct Message {
    pub words: Words,
    /// Where its middle and its top are, from the left top of the glass. ([`GlassInput::under`] has the original's.)
    pub at: [f64; 2],
    /// How long it stays (seconds); `None` keeps it while the value is wrong.
    pub hide_after: Option<f64>,
    /// Its fill and its text, if not the kit's red.
    pub colors: Option<[Rgba; 2]>,
    /// The value is wrong in this way.
    wrong: bool,
    pills: Vec<Pill>,
    shown: bool,
}

pub struct GlassInput {
    pub id: Id,
    pub at: [f64; 2],
    pub size: InputSize,
    /// `w-72`, unless you bring your own.
    pub width: f64,
    pub glass: Glass,
    /// How much the page is frosted, in px like CSS `blur()`, where it is not the field's own.
    pub blur: Option<f64>,
    /// The last word on its glass: your `optics`.
    pub optics: Option<fn(&mut Optics)>,
    /// The colour of the page under it.
    pub page: Rgb,
    /// Inside the glass, before and after the text: an icon, or text such as `https://`. Not part of the value.
    pub start: Option<Words>,
    pub end: Option<Words>,
    pub placeholder: Option<Words>,
    /// A clear button that pinches off the field's end as a droplet while there is text.
    pub clearable: bool,
    /// It shakes when the value fails its check.
    pub shakes: bool,
    pub disabled: bool,
    pub read_only: bool,
    pub typed: Typed,
    /// Its label, and where that stands from the left top of the glass: it shakes with the field.
    pub label: Option<(Words, [f64; 2], Rgba)>,
    pub messages: Vec<Message>,
    /// What has the focus; and whether the droplet's shows, as it came by the keyboard.
    focus: Option<Spot>,
    ring: bool,
    pointer: Option<[f64; 2]>,
    /// Where a press began: on the droplet or not.
    press: Option<bool>,
    over: bool,
    key: bool,
    room: Moves<1>,
    cross: Moves<3>,
    shake: Option<f64>,
    /// When it last came to rest from that.
    shook: f64,
    said: Vec<Said>,
    now: f64,
    still: bool,
    /// Frames before this one.
    begun: bool,
    waits: bool,
}

impl Message {
    pub fn new(words: Words, at: [f64; 2]) -> Self {
        Self {
            words,
            at,
            hide_after: Some(HIDE_AFTER),
            colors: None,
            wrong: false,
            pills: Vec::new(),
            shown: false,
        }
    }

    /// Every pill that shows goes, and with `next` a new one comes in its place.
    fn replace(&mut self, next: bool, now: f64, still: bool) {
        for p in self.pills.iter_mut().filter(|p| !p.leaving) {
            p.leave(now, still);
        }
        if next {
            self.pills.push(Pill::new(now, still));
        }
    }

    /// Whether a pill shows that is not on its way out.
    pub fn shows(&self) -> bool {
        self.pills.iter().any(|p| !p.leaving)
    }

    /// Goes on to this frame; true while it moves, or waits to go.
    fn step(&mut self, last: f64, now: f64, still: bool) -> bool {
        for p in &mut self.pills {
            if let Some(way) = p.due.take() {
                p.way.go([1.0], now, Some(&way));
            }
        }
        // (The frame that shows the end of its way out still has it.)
        self.pills.retain(|p| !p.leaving || p.way.moving(last));
        if let (Some(stay), Some(p)) = (
            self.hide_after,
            self.pills.iter_mut().rev().find(|p| !p.leaving),
        ) && now >= p.born + stay
        {
            p.leave(now, still);
        }
        !self.pills.is_empty()
    }

    /// Its pills as they are on this frame: where each is laid out, how clear it is, how far down it has moved, its
    /// scale (about its middle) and its blur, older ones first.
    pub fn pills(&self, now: f64) -> Vec<(Rect, [f64; 4])> {
        let [w, h] = self.words.size;
        let (w, h) = (w + 28.0, h + 12.0);
        let at = |p: &Pill| {
            let [clear, y, size, blur] = p.now(now);
            (
                Rect::new(laid(self.at[0] - w / 2.0), self.at[1], w, h),
                [clear.clamp(0.0, 1.0), y, size, blur.max(0.0)],
            )
        };
        self.pills.iter().map(at).collect()
    }
}

impl Pill {
    const REST: [f64; 4] = [1.0, 0.0, 1.0, 0.0];

    fn new(now: f64, still: bool) -> Self {
        let [y, size, blur] = if still { [0.0, 1.0, 0.0] } else { FROM };
        let mut along = Moves::at([0.0]);
        let fade = still.then(|| Way::new(FADE, CSS_OUT));
        if fade.is_none() {
            along.go([1.0], now, Some(&spring_curve(SPRING)));
        }
        Self {
            born: now,
            leaving: false,
            way: along,
            due: fade,
            from: [0.0, y, size, blur],
            to: Self::REST,
        }
    }

    /// Out: up, larger and into a blur, from wherever it is (also halfway in).
    fn leave(&mut self, now: f64, still: bool) {
        self.leaving = true;
        self.from = self.now(now);
        // (Opacity is set down as it shows.)
        self.from[0] = self.from[0].clamp(0.0, 1.0);
        self.from[3] = self.from[3].max(0.0);
        let [y, size, blur] = LEAVE;
        self.to = if still {
            [0.0, self.from[1], self.from[2], self.from[3]]
        } else {
            [0.0, y, size, blur]
        };
        self.way = Moves::at([0.0]);
        self.due = still.then(|| Way::new(FADE, CSS_OUT));
        if !still {
            self.way
                .go([1.0], now, Some(&Way::new(LEAVE_TIME, CSS_OUT)));
        }
    }

    fn now(&self, now: f64) -> [f64; 4] {
        let k = self.way.value(now)[0];
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k)
    }
}

/// motion's spring for `bounce` and `visualDuration`, as a CSS `linear()` curve and the time it takes to settle
/// (`springCurve`): stiffness (2π / (1.2 × visualDuration))², damping 2 × (1 − bounce) × √stiffness, mass 1. It
/// overshoots, as motion's does.
fn spring_curve([bounce, time]: [f64; 2]) -> Way {
    let omega = (2.0 * std::f64::consts::PI) / (time * 1.2);
    let zeta = (1.0 - bounce).clamp(0.05, 1.0);
    let damped = omega * (1.0 - zeta * zeta).max(1e-6).sqrt();
    let sway = (zeta * omega) / damped;
    let left =
        |t: f64| (-zeta * omega * t).exp() * ((damped * t).cos() + sway * (damped * t).sin());
    // Settled once what is left of the way is under a thousandth, for good.
    let seconds = (1000.0 * 1f64.hypot(sway)).ln() / (zeta * omega);
    const STEPS: u32 = 48;
    let stops: Vec<f64> = (0..=STEPS)
        .map(|i| match i {
            STEPS => 1.0,
            i => crate::layer::fixed(1.0 - left(seconds * f64::from(i) / f64::from(STEPS)), 4),
        })
        .collect();
    Way::along(
        (seconds * 1000.0 + 0.5).floor() / 1000.0,
        Timing::stops(&stops),
    )
}

impl GlassInput {
    pub fn new(id: Id, at: [f64; 2], size: InputSize, page: Rgb) -> Self {
        Self {
            id,
            at,
            size,
            width: 288.0,
            glass: Glass::default(),
            blur: None,
            optics: None,
            page,
            start: None,
            end: None,
            placeholder: None,
            clearable: true,
            shakes: true,
            disabled: false,
            read_only: false,
            typed: Typed::default(),
            label: None,
            messages: Vec::new(),
            focus: None,
            ring: false,
            pointer: None,
            press: None,
            over: false,
            key: false,
            room: Moves::at([0.0]),
            cross: Moves::at([0.0, SMALL, SOFT]),
            shake: None,
            shook: f64::NEG_INFINITY,
            said: Vec::new(),
            now: 0.0,
            still: false,
            begun: false,
            waits: false,
        }
    }

    /// Glass painted in a colour of its own (`material="tinted"` and a `bg-*` class).
    pub fn tinted(mut self, colors: Colors) -> Self {
        self.glass = Glass::tinted(colors);
        self
    }

    /// Where a message stands in the original's demo: 8 px under the field and 4 px more, in the middle of it.
    pub fn under(&self) -> [f64; 2] {
        [self.width / 2.0, self.size.measures()[0] + 12.0]
    }

    /// Whether there is text in it.
    pub fn filled(&self) -> bool {
        self.typed.words.size[0] > 0.0
    }

    /// Whether the droplet is out.
    pub fn out(&self) -> bool {
        self.clearable && self.filled() && !self.disabled && !self.read_only
    }

    // ---- what happens to the value ---------------------------------------------------------

    /// The value fails its check (a submit, or your own code marks it invalid): the field shakes, and the message
    /// `which` comes in, also where it showed already.
    pub fn fail(&mut self, which: Option<usize>) {
        let (now, still) = (self.now, self.still);
        // (One submit can say it twice: what has only just begun is not begun again.)
        let fresh = self.shake.is_some_and(|t| now - t < 0.06);
        if self.shakes && !still && !fresh {
            self.shake = Some(now);
        }
        for (i, m) in self.messages.iter_mut().enumerate() {
            let wrong = which == Some(i);
            let fresh = m.pills.last().is_some_and(|p| now - p.born <= 0.1);
            if wrong != m.wrong || wrong && !fresh {
                m.replace(wrong, now, still);
            }
            m.wrong = wrong;
        }
    }

    /// What is wrong with the value as it stands, where it is checked again while it is typed (the Field does once a
    /// submit has failed): the message of another fault comes in without a shake, and what was said goes with `None`.
    pub fn check(&mut self, which: Option<usize>) {
        let (now, still) = (self.now, self.still);
        for (i, m) in self.messages.iter_mut().enumerate() {
            let wrong = which == Some(i);
            if std::mem::replace(&mut m.wrong, wrong) != wrong {
                m.replace(wrong, now, still);
            }
        }
    }

    /// What the user did since this was last asked.
    pub fn said(&mut self) -> Vec<Said> {
        std::mem::take(&mut self.said)
    }

    /// The focus comes, or goes. `by_key`: it came by the keyboard, and the droplet's ring shows.
    pub fn focus(&mut self, on: Option<Spot>, by_key: bool) {
        (self.focus, self.ring) = (on, by_key && on.is_some());
        self.key &= on == Some(Spot::Droplet);
    }

    pub fn focused(&self) -> Option<Spot> {
        self.focus
    }

    // ---- where everything is ---------------------------------------------------------------

    /// How far to the side the shake has it, with all that belongs to it.
    pub fn shift(&self) -> f64 {
        let Some(since) = self.shake else { return 0.0 };
        let steps = (SHAKE.len() - 1) as f64;
        let t = ((self.now - since) / SHAKE_TIME).clamp(0.0, 1.0) * steps;
        let i = (t.floor() as usize).min(SHAKE.len() - 2);
        let k = SHAKE_EASE.at(t - i as f64);
        SHAKE[i] + (SHAKE[i + 1] - SHAKE[i]) * k
    }

    fn border(&self) -> f64 {
        self.glass.border()
    }

    pub fn places(&self) -> Places {
        let [tall, pad, _] = self.size.measures();
        let (border, [x, y]) = (self.border(), self.at);
        let glass = Rect::new(x, y, self.width, tall);
        let middle = |x: f64, [w, h]: [f64; 2]| Rect::new(x, y + (tall - h) / 2.0, w, h);
        let (mut left, mut right) = (x + border + pad, x + self.width - border - pad);
        let start = self.start.as_ref().map(|w| {
            let at = middle(left, w.size);
            left += w.size[0] + GAP;
            at
        });
        right -= laid(self.room.value(self.now)[0]);
        let end = self.end.as_ref().map(|w| {
            right -= w.size[0];
            let at = middle(right, w.size);
            right -= GAP;
            at
        });
        // (The droplet stands at the host's outer end: the button is moved out by the border.)
        let droplet = self
            .clearable
            .then(|| Rect::new(x + self.width - tall, y, tall, tall));
        Places {
            glass,
            start,
            input: Rect::new(
                left,
                y + border,
                (right - left).max(0.0),
                tall - 2.0 * border,
            ),
            end,
            droplet,
        }
    }

    /// The cross in the droplet: its opacity, its scale and its blur.
    pub fn cross(&self) -> [f64; 3] {
        self.cross.value(self.now)
    }

    fn make(&self) -> Make {
        let own = self.glass.tint.is_some()
            || self.glass.tint_color.is_some()
            || self.blur.is_some()
            || self.optics.is_some();
        let base = makes::field();
        let mut make = Make {
            surface: self.glass.surface.unwrap_or(if own {
                Surface::Liquid
            } else {
                Surface::Hybrid
            }),
            painted: self.glass.colors.map(|c| c.painted(self.over)),
            tint: self.glass.tint.unwrap_or(base.tint),
            blur: self.blur.unwrap_or(base.blur),
            ..base
        };
        make.optics.tint_color = self.glass.tint_color;
        if let Some(own) = self.optics {
            own(&mut make.optics);
        }
        make
    }

    fn on_droplet(&self, at: [f64; 2]) -> bool {
        let droplet = self.places().droplet.filter(|_| self.out());
        droplet.is_some_and(|r| inside(moved(r, self.shift(), 0.0), r.h / 2.0, at))
    }

    fn on_glass(&self, at: [f64; 2]) -> bool {
        let r = self.places().glass;
        inside(moved(r, self.shift(), 0.0), r.h / 2.0, at)
    }

    fn clear(&mut self) {
        self.said.push(Said::Cleared);
        self.focus(Some(Spot::Text), false);
    }

    // ---- what it paints --------------------------------------------------------------------

    fn paint_field(&self, engine: &Engine, scene: &mut Scene) {
        let Some(view) = engine.views.get(&self.id) else {
            return;
        };
        let places = self.places();
        let color = match self.glass.colors {
            Some(c) => c.ink,
            None => {
                let [r, g, b] = ink(view.layer.tone(&view.make, self.page));
                [r, g, b, 1.0]
            }
        };
        let faint = |a: f64| [color[0], color[1], color[2], color[3] * a];
        scene.glass(self.id);
        for (at, words) in [(places.start, &self.start), (places.end, &self.end)] {
            if let (Some(at), Some(w)) = (at, words) {
                w.paint([at.x, at.y], faint(0.6), scene);
            }
        }
        let input = places.input;
        let clip = Group {
            clip: Some((input, [0.0; 4])),
            ..Group::default()
        };
        let line = |w: &Words| input.y + (input.h - w.size[1]) / 2.0;
        scene.group(clip, |s| {
            let here = |r: &Rect| Rect::new(input.x + r.x, input.y + r.y, r.w, r.h);
            for (r, color) in &self.typed.selection {
                s.fill(here(r), 0.0, *color);
            }
            if self.filled() {
                let w = &self.typed.words;
                w.paint([input.x - self.typed.scrolled, line(w)], color, s);
            } else if let Some(w) = &self.placeholder {
                w.paint([input.x, line(w)], faint(0.5), s);
            }
            if let Some(r) = &self.typed.caret {
                s.fill(here(r), 0.0, color);
            }
        });
        let Some(at) = places.droplet else { return };
        let [clear, size, blur] = self.cross();
        if clear > 0.0 {
            let icon = self.size.measures()[2];
            let how = Group {
                matrix: Matrix::about(at.middle(), [size; 2], [0.0; 2]),
                stands: Some([at.x, at.y]),
                opacity: clear.min(1.0),
                blur,
                ..Group::default()
            };
            let [x, y] = at.middle();
            scene.group(how, |s| {
                cross_icon().paint([x - icon / 2.0, y - icon / 2.0], icon, color, s);
            });
        }
        if self.ring && self.focus == Some(Spot::Droplet) {
            // (No glass pictures an outline.)
            scene.within(Owner::Skip, |s| {
                s.line(at.grown(4.0), at.h / 2.0 + 4.0, 2.0, RING);
            });
        }
    }

    fn paint_message(&self, m: &Message, scene: &mut Scene) {
        let dark = luminance(self.page) <= 0.5;
        let [fill, color] = m.colors.unwrap_or(if dark {
            [hex(0xff_5c6c, 41.0 / 255.0), hex(0xff_a3ac, 1.0)]
        } else {
            [hex(0xce_2c3c, 31.0 / 255.0), hex(0xa1_2d39, 1.0)]
        });
        for (r, [clear, y, size, blur]) in m.pills(self.now) {
            let r = moved(r, self.at[0], self.at[1]);
            let how = Group {
                matrix: Matrix::about(r.middle(), [size; 2], [0.0, y]),
                stands: Some([r.x, r.y]),
                backdrop: Some((r, [r.h / 2.0; 4], 3.0)),
                opacity: clear,
                blur,
                ..Group::default()
            };
            // (No glass sees it: it hangs from a line without height, and the original's walk of the page does not go
            // into a box that is empty.)
            scene.within(Owner::Skip, |s| {
                s.group(how, |s| {
                    s.fill(r, r.h / 2.0, fill);
                    m.words.paint([r.x + 14.0, r.y + 6.0], color, s);
                });
            });
        }
    }
}

/// The droplet's sign (`M7 7l10 10M17 7 7 17`, 2.25 wide on 24 px).
fn cross_icon() -> Icon {
    let line = |a: [f64; 2], b: [f64; 2]| (vec![a, b], 1.0);
    Icon {
        lines: vec![
            line([7.0, 7.0], [17.0, 17.0]),
            line([17.0, 7.0], [7.0, 17.0]),
        ],
        width: 2.25,
    }
}

/// `r`, moved.
fn moved(r: Rect, x: f64, y: f64) -> Rect {
    Rect::new(r.x + x, r.y + y, r.w, r.h)
}

impl Component for GlassInput {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        if let Event::Move(at) | Event::Down(at) | Event::Up(at) = event {
            self.pointer = Some(*at);
        }
        match *event {
            Event::Move(at) => {
                engine.pointer(at);
                let over = self.on_glass(at) || self.on_droplet(at);
                if over != self.over {
                    self.over = over;
                    if over {
                        engine.enter(self.id)
                    } else {
                        engine.leave(self.id)
                    }
                }
            }
            Event::Gone => {
                self.pointer = None;
                engine.pointer_gone();
                if std::mem::take(&mut self.over) {
                    engine.leave(self.id);
                }
            }
            Event::Down(at) => {
                let droplet = self.on_droplet(at);
                if !(droplet || self.on_glass(at)) || self.disabled {
                    if self.focus.is_some() {
                        self.focus(None, false);
                    }
                    return false;
                }
                engine.down(self.id, at, None);
                self.press = Some(droplet);
                if droplet {
                    // (A press on what has the focus changes nothing: the ring stays.)
                    let on = Some(Spot::Droplet);
                    self.focus(on, self.ring && self.focus == on);
                } else {
                    // A press anywhere on the glass is one on the text.
                    self.focus(Some(Spot::Text), false);
                    let from = self.places().input.x + self.shift();
                    self.said.push(Said::Pressed(at[0] - from));
                }
            }
            Event::Up(at) => {
                engine.up();
                if self.press.take() == Some(true) && self.on_droplet(at) {
                    self.clear();
                }
            }
            Event::Key { key, down, .. } if self.focus == Some(Spot::Droplet) => {
                if !matches!(key, Key::Enter | Key::Space) {
                    return false;
                }
                let held = std::mem::replace(&mut self.key, down);
                if self.out() && (key == Key::Enter && down && !held)
                    || (key == Key::Space && !down && held)
                {
                    self.clear();
                }
            }
            _ => return false,
        }
        true
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let last = if self.begun { self.now } else { tick.now };
        (self.now, self.still) = (tick.now, tick.still);
        let now = self.now;
        let out = self.out();
        let [tall, pad, _] = self.size.measures();
        let room = if out { tall * APART - pad / 2.0 } else { 0.0 };
        let (small, soft) = if self.still {
            (1.0, 0.0)
        } else {
            (SMALL, SOFT)
        };
        let (cross, way) = if out {
            ([0.7, 1.0, 0.0], Way::new(CROSS[1], EASE).after(CROSS[2]))
        } else {
            ([0.0, small, soft], Way::new(CROSS[0], EASE))
        };
        // (Nothing moves into the first frame, nor under reduced motion.)
        let moves = self.begun && !self.still;
        let closes = Way::new(ROOM, EASE);
        self.room
            .go_seen([room], last, now, moves.then_some(&closes));
        self.cross.go_seen(cross, last, now, moves.then_some(&way));
        self.begun = true;

        if self.shake.is_some_and(|t| now - t >= SHAKE_TIME) {
            (self.shake, self.shook) = (None, now);
        }
        let mut moving = self.shake.is_some() | self.room.moving(now) | self.cross.moving(now);
        for (i, m) in self.messages.iter_mut().enumerate() {
            moving |= m.step(last, now, self.still);
            let shows = m.shows();
            if std::mem::replace(&mut m.shown, shows) != shows {
                self.said.push(Said::Message(i, shows));
            }
        }

        let make = self.make();
        let at = moved(self.places().glass, self.shift(), 0.0);
        let view = engine
            .views
            .entry(self.id)
            .or_insert_with(|| View::new(make.clone()));
        if view.make != make {
            view.make = make;
        }
        (view.pull, view.visible, view.disabled) = (false, true, self.disabled);
        // (A message that comes up under it is not in its rim: nothing tells the original's.)
        view.blind = true;
        // (Nor is it told that it stands still again: it sees so when it is next drawn.)
        view.untold = self.shake.is_some() || now - self.shook < 0.25;
        let drops = match (self.clearable, out) {
            (false, _) => Drops::None,
            (_, true) => Drops::Apart,
            _ => Drops::Merged,
        };
        if std::mem::replace(&mut view.layer.drops, drops) != drops {
            // (Its glass is read again as the droplet is told to go or to come back.)
            view.read = view.read.wrapping_add(1);
        }
        view.host = Some(Host::of(at, [super::button::PILL; 4], self.page));
        (view.wide, view.tall) = (Some(at.w), Some(at.h));
        self.waits = moving;
        false
    }

    /// (CSS moves it, with its glass in it: the engine has no part in that.)
    fn waits(&self) -> bool {
        self.waits
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let carried = Group {
            matrix: Matrix::shift(self.shift(), 0.0),
            stands: Some(self.at),
            ..Group::default()
        };
        scene.group(carried, |s| {
            if let Some((words, [x, y], color)) = &self.label {
                words.paint([self.at[0] + x, self.at[1] + y], *color, s);
            }
            s.within(Owner::Host(self.id), |s| {
                let clear = Group {
                    opacity: if self.disabled { DISABLED } else { 1.0 },
                    ..Group::default()
                };
                s.group(clear, |s| self.paint_field(engine, s));
            });
            for m in &self.messages {
                self.paint_message(m, s);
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

    fn input() -> (GlassInput, Engine) {
        let mut i = GlassInput::new(1, [10.0, 10.0], InputSize::Medium, [1.0; 3]);
        i.messages = vec![Message::new(words(100.0), i.under())];
        (i, Engine::default())
    }

    fn run(i: &mut GlassInput, e: &mut Engine, from: u32, to: u32) {
        for n in from..to {
            e.frame_with(f64::from(n) / 100.0, &mut [i]);
        }
    }

    /// The numbers of the original, worked out by its `springCurve`.
    #[test]
    fn the_spring_of_a_message() {
        let way = spring_curve(SPRING);
        assert!((way.time - 0.354).abs() < 1e-9, "{}", way.time);
        assert!(way.timing.at(0.5) > 1.0 && way.timing.at(1.0) == 1.0);
    }

    #[test]
    fn the_room_closes_as_the_droplet_leaves() {
        let (mut i, mut e) = input();
        run(&mut i, &mut e, 0, 5);
        let wide = i.places().input.w;
        assert_eq!(wide, 288.0 - 2.0 * 17.0);
        i.typed.words = words(30.0);
        run(&mut i, &mut e, 5, 60);
        assert_eq!(wide - i.places().input.w, 40.0 * 1.25 - 8.0);
        assert!((i.cross()[0] - 0.7).abs() < 1e-9);
        assert_eq!(e.views[&1].layer.drops, Drops::Apart);
    }

    #[test]
    fn a_way_turned_back_sets_out_from_what_was_last_seen() {
        let (mut i, mut e) = input();
        i.typed.words = words(30.0);
        run(&mut i, &mut e, 0, 60);
        i.typed.words = words(0.0);
        run(&mut i, &mut e, 60, 65);
        let seen = i.places().input.w;
        // (Whole 64ths of a px, as browsers lay out.)
        assert_eq!((seen * 64.0).fract(), 0.0);
        i.typed.words = words(30.0);
        run(&mut i, &mut e, 65, 66);
        assert_eq!(i.places().input.w, seen);
        run(&mut i, &mut e, 66, 67);
        assert!(i.places().input.w < seen);
    }

    #[test]
    fn the_droplet_clears() {
        let (mut i, mut e) = input();
        i.typed.words = words(30.0);
        run(&mut i, &mut e, 0, 60);
        for event in [Event::Down([278.0, 30.0]), Event::Up([278.0, 30.0])] {
            i.event(&event, &mut e);
        }
        assert_eq!(i.said(), [Said::Cleared]);
        for event in [Event::Down([50.0, 30.0]), Event::Up([50.0, 30.0])] {
            i.event(&event, &mut e);
        }
        assert_eq!(i.said(), [Said::Pressed(23.0)]);
    }

    #[test]
    fn a_value_that_fails_shakes_it_and_says_why_for_two_seconds() {
        let (mut i, mut e) = input();
        run(&mut i, &mut e, 0, 5);
        i.fail(Some(0));
        i.fail(Some(0));
        run(&mut i, &mut e, 5, 12);
        assert!(i.shift() != 0.0 && i.messages[0].pills.len() == 1);
        run(&mut i, &mut e, 12, 60);
        assert!(i.shift() == 0.0 && i.messages[0].shows());
        assert_eq!(i.messages[0].pills(0.6)[0].1, [1.0, 0.0, 1.0, 0.0]);
        run(&mut i, &mut e, 60, 206);
        assert_eq!(i.said(), [Said::Message(0, true), Said::Message(0, false)]);
        run(&mut i, &mut e, 206, 240);
        assert!(i.messages[0].pills.is_empty());
        // It comes again on the next submit.
        i.fail(Some(0));
        assert!(i.messages[0].shows());
        i.check(None);
        assert!(!i.messages[0].shows());
    }
    #[test]
    fn without_motion_a_message_only_fades_and_from_the_frame_after() {
        let (mut i, mut e) = input();
        e.still = true;
        run(&mut i, &mut e, 0, 5);
        i.fail(Some(0));
        run(&mut i, &mut e, 5, 6);
        assert_eq!(i.messages[0].pills(0.05)[0].1, [0.0, 0.0, 1.0, 0.0]);
        run(&mut i, &mut e, 6, 21);
        assert_eq!(i.messages[0].pills(0.2)[0].1, [1.0, 0.0, 1.0, 0.0]);
        assert_eq!(i.shift(), 0.0);
        i.check(None);
        run(&mut i, &mut e, 21, 22);
        assert_eq!(i.messages[0].pills(0.21)[0].1[0], 1.0);
        run(&mut i, &mut e, 22, 23);
        assert!(i.messages[0].pills(0.22)[0].1[0] < 1.0);
    }
}
