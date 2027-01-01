//! `GlassDialog` (glass-dialog.tsx): a pane of glass that rises over the whole page. The page dims and waits behind it;
//! the pane comes up in the middle, a little past its size, then settled, and bends the page it covers. Closing lets it
//! sink back, faster than it came.
//!
//! Inside, it is laid out as Apple's alerts are: the title and the message lead, further in from the edge than the
//! buttons; the buttons are capsules, side by side and of one width, the main one trailing; three of them, or two that
//! do not fit, stack, the main one on top and the first at the bottom; and the pane's corners are the buttons' corners
//! grown by the space around them, so the two curves run together.
//!
//! What opens it is the caller's ([`GlassDialog::open`]), and so is what it says: runs of text laid out for
//! [`GlassDialog::room`], and a `body` of the caller's own (a form's field) between the message and the answers.

use super::card::shadow;
use super::parts::{grey, ink, inside, ring, scaled};
use super::{Component, Event, Key, Tick};
use crate::css::Ease;
use crate::engine::{Engine, Id, View};
use crate::layer::{Layer, Make, Optics};
use crate::makes;
use crate::moves::{Moves, TAILWIND, Timing, Way};
use crate::scene::{Group, Matrix, Owner, Rect, Rgba, Scene, Words, hex, with_alpha};
use crate::surface::Surface;
use crate::view::Rgb;

/// How dark the page goes behind it.
const DIM: f64 = 0.3;
/// How much the page is frosted, in px like CSS `blur()`.
const BLUR: f64 = 10.25;
/// The pane's layout (PANE_LAYOUT), measured on Apple's alert: the title and the message 22 px in from the edge, the
/// buttons 14 px, 48 px tall capsules 10 px apart, and corners of 14 + 24 = 38 px.
const CORNERS: f64 = 38.0;
const BORDER: f64 = 1.0;
const SIDES: f64 = 22.0;
const TOP: f64 = 23.0;
const BOTTOM: f64 = 14.0;
const GAP: f64 = 16.0;
/// What the footer and a field stand further out than the words (`-mx-2`), and the buttons among themselves.
const OUT: f64 = 8.0;
const TALL: f64 = 48.0;
const APART: f64 = 10.0;
/// A button's space at its ends, and between its icon and its words.
const PAD: f64 = 20.0;
/// The pane stays this far from the sides of the page (2rem in all).
const ROOM: f64 = 32.0;
/// An alert is narrower than a dialog (20rem, a phone's alert), a dialog leaves room for a form (28rem).
const WIDE: [f64; 2] = [448.0, 320.0];

/// CSS's own `ease-out`.
const CSS_OUT: Ease = Ease(0.0, 0.0, 0.58, 1.0);
/// The kit's `ease-out`, of the page's dim and of the way out.
const OUT_EASE: Ease = Ease(0.23, 1.0, 0.32, 1.0);
/// The pane's way in and out (MOTION). It only fades and grows about its own middle, so the page the glass pictured
/// behind it is the page behind it at every size. In: up from 92 % on a spring (omega 16, zeta 0.6, sampled over 0.6 s),
/// so it lands a little past its size and settles, while it fades up. Out: it sinks to 97 % and goes, in a quarter of
/// the time.
const SPRING: [f64; 21] = [
    0.0, 0.094, 0.303, 0.54, 0.752, 0.914, 1.02, 1.076, 1.094, 1.089, 1.07, 1.048, 1.027, 1.011,
    1.0, 0.993, 0.991, 0.991, 0.993, 0.995, 1.0,
];
const FROM: f64 = 0.92;
const TO: f64 = 0.97;
const LEAVE: f64 = 0.15;

/// What kind of answer a button is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variant {
    /// A soft button in the pane's own tone (Cancel, and every other answer).
    #[default]
    Quiet,
    /// The main action, in Apple's blue.
    Solid,
    /// Apple's red, in words on the soft button, for an answer that destroys something the visitor did not set out to
    /// destroy ("Don't Save"). When they did choose it, the answer that confirms it is `Solid`.
    Destructive,
}

/// A button that closes the dialog.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub words: Words,
    /// Before the words, 16 px large.
    pub icon: Option<Words>,
    pub variant: Variant,
    /// Its handler takes its time (an `action` that returns a Promise): the dialog stays open until
    /// [`GlassDialog::settle`]. Or it submits a form, and closes once that is valid.
    pub waits: bool,
    pub disabled: bool,
}

impl Answer {
    pub fn new(words: Words, variant: Variant) -> Self {
        Self {
            words,
            variant,
            ..Self::default()
        }
    }

    /// The least it can be: its words on one line.
    fn least(&self) -> f64 {
        let icon = self.icon.as_ref().map_or(0.0, |_| ICON + 8.0);
        self.words.size[0] + icon + 2.0 * PAD
    }
}

/// `[&_svg]:size-4`.
const ICON: f64 = 16.0;

/// What closed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// This answer: the first is 0.
    Answer(usize),
    Escape,
    /// A press outside the pane.
    Outside,
    /// [`GlassDialog::close`].
    Asked,
}

/// What can have the focus in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// One of the caller's own, in the body.
    Body(usize),
    Answer(usize),
}

/// What was said since it was last asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// An answer was pressed that waits.
    Pressed(usize),
    /// It closes.
    Closed(Why),
    /// It has gone (`onOpenChangeComplete`).
    Gone,
}

struct Button {
    hovered: bool,
    pending: bool,
    /// `background-color`, see [`ground`].
    ground: Moves<4>,
    size: Moves<1>,
}

/// It is on the page.
struct Shown {
    /// `data-starting-style`: there until the frame after its first.
    starting: bool,
    closing: bool,
    /// When it has gone: `None` until the frame that begins it.
    gone: Option<f64>,
    clear: Moves<1>,
    size: Moves<1>,
    dim: Moves<1>,
    buttons: Vec<Button>,
}

pub struct GlassDialog {
    pub id: Id,
    /// What it is in the middle of: the window, or the box around it (`inline`).
    pub window: Rect,
    /// A question that must be answered: narrower, a press outside does not close it, and the focus starts on the
    /// first answer.
    pub alert: bool,
    /// Beside the page (`modal={false}`) nothing is dimmed, and the page goes on.
    pub modal: bool,
    /// Another dialog is open over it: it takes neither the pointer nor the keys.
    pub inert: bool,
    /// A press outside closes it (never an alert).
    pub dismissible: bool,
    pub icon: Option<Words>,
    pub title: Option<Words>,
    pub description: Option<Words>,
    /// How tall the caller's own content is, between the message and the answers, and how many things in it take the focus.
    pub body: Option<f64>,
    pub fields: usize,
    pub answers: Vec<Answer>,
    /// Whether the answers stack; if not said, more than two do.
    pub stack: Option<bool>,
    /// A width of your own.
    pub width: Option<f64>,
    /// How dark the page goes behind it, 0 to 1.
    pub dim: f64,
    /// How much tint covers the page (0.6 of white on a light page; of the controls' grey 0.7 on a dark one).
    pub tint: Option<f64>,
    /// How much the page is frosted, in px like CSS `blur()`.
    pub blur: f64,
    /// The last word on its glass, on a light page (false) or a dark one (true): your `optics`. See [`lined`].
    pub optics: Option<fn(&mut Optics, bool)>,
    /// What the controls around it are made of (GlassSurfaceProvider).
    pub around: Surface,
    /// The colour of the page under it.
    pub page: Rgb,
    shown: Option<Shown>,
    pointer: Option<[f64; 2]>,
    /// Where a press began: on an answer, on the pane (`None`), or outside.
    press: Option<Option<Spot>>,
    outside: bool,
    key: Option<(Key, Spot)>,
    focus: Option<Spot>,
    by_key: bool,
    said: Vec<Said>,
    now: f64,
    still: bool,
    /// It was told something since the last frame: its styles were worked out before this one.
    told: bool,
    waits: bool,
    /// The pointer is on its pane.
    over: bool,
    /// What the pointer is on is looked up again: it has come, or is no longer `inert`.
    laid: bool,
}

/// Where its parts are, as they are laid out (before it is scaled).
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub pane: Rect,
    pub icon: Option<Rect>,
    pub title: Option<Rect>,
    pub description: Option<Rect>,
    /// As wide as the words. A field stands 8 px further out on both sides, as the answers do.
    pub body: Option<Rect>,
    pub answers: Vec<Rect>,
}

/// A line of your own inside the frame, on light glass and on dark (`optics.borderColor`, `borderAlpha`): its colour,
/// with the opacity you give or the pane's.
pub fn lined(optics: &mut Optics, color: Rgb, alpha: Option<f64>, dark: bool) {
    let own = if dark { 0.79 } else { 0.08 };
    optics.border = Some((color, alpha.unwrap_or(own)));
}

impl GlassDialog {
    pub fn new(id: Id, window: [f64; 2], page: Rgb) -> Self {
        Self {
            id,
            window: Rect::new(0.0, 0.0, window[0], window[1]),
            alert: false,
            modal: true,
            inert: false,
            dismissible: true,
            icon: None,
            title: None,
            description: None,
            body: None,
            fields: 0,
            answers: Vec::new(),
            stack: None,
            width: None,
            dim: DIM,
            tint: None,
            blur: BLUR,
            optics: None,
            around: Surface::Hybrid,
            page,
            shown: None,
            pointer: None,
            press: None,
            outside: false,
            key: None,
            focus: None,
            by_key: false,
            said: Vec::new(),
            now: 0.0,
            still: false,
            told: false,
            waits: false,
            over: false,
            laid: false,
        }
    }

    /// An alert dialog (`alert`).
    pub fn alert(id: Id, window: [f64; 2], page: Rgb) -> Self {
        Self {
            alert: true,
            ..Self::new(id, window, page)
        }
    }

    // ---- opening and closing ---------------------------------------------------------------

    /// Opens it. `by_key`: what it was opened with was the keyboard, and the focus shows.
    pub fn open(&mut self, by_key: bool) {
        (self.told, self.laid) = (true, true);
        // (An alert starts on the answer that loses nothing.)
        let fields = if self.alert { 0 } else { self.fields };
        let first = (0..fields)
            .map(Spot::Body)
            .chain(self.free().map(Spot::Answer))
            .next();
        (self.focus, self.by_key) = (first, by_key);
        (self.press, self.key, self.outside) = (None, None, false);
        if let Some(s) = self.shown.as_mut().filter(|s| s.closing) {
            // On its way out it is made anew: it heads for where it begins until the next frame but one.
            (s.closing, s.gone, s.starting) = (false, None, true);
            // (What fades turns to come and at once to go again. That is the way back to where it began, and takes only
            // as long as the part of the way it had come since.)
            for (m, ease) in [(&mut s.clear, CSS_OUT), (&mut s.dim, OUT_EASE)] {
                let way = Way::new(0.2, ease);
                m.go([1.0], self.now, Some(&way));
                m.go([0.0], self.now, Some(&way));
            }
        }
        if self.shown.is_none() {
            // (The pane learns its tone on its second frame: what goes by it first looks as it does on light glass.)
            let dark = Layer::is_dark(&makes::dialog(true), self.page);
            let soft = |a: &Answer| Button {
                hovered: false,
                pending: false,
                ground: Moves::at(ground(
                    a.variant,
                    false,
                    dark && a.variant == Variant::Quiet,
                )),
                size: Moves::at([1.0]),
            };
            self.shown = Some(Shown {
                starting: true,
                closing: false,
                gone: None,
                clear: Moves::at([0.0]),
                size: Moves::at([FROM]),
                dim: Moves::at([0.0]),
                buttons: self.answers.iter().map(soft).collect(),
            });
        }
    }

    pub fn close(&mut self) {
        self.leave(Why::Asked);
    }

    fn leave(&mut self, why: Why) -> bool {
        let Some(s) = self.shown.as_mut().filter(|s| !s.closing) else {
            return false;
        };
        (s.closing, s.gone) = (true, None);
        // (What is hovered stays so until the pointer moves: nothing is laid out anew.)
        for b in &mut s.buttons {
            b.pending = false;
        }
        self.told = true;
        (self.press, self.key) = (None, None);
        self.said.push(Said::Closed(why));
        true
    }

    /// The handler of an answer that waits has finished: the dialog closes; where it failed, it stays.
    pub fn settle(&mut self, worked: bool) {
        let Some(s) = &mut self.shown else { return };
        let Some(i) = s.buttons.iter().position(|b| b.pending) else {
            return;
        };
        s.buttons[i].pending = false;
        if worked {
            self.leave(Why::Answer(i));
        }
    }

    /// Whether it is open (not on its way out).
    pub fn is_open(&self) -> bool {
        self.shown.as_ref().is_some_and(|s| !s.closing)
    }

    /// Whether it is on the page at all.
    pub fn is_shown(&self) -> bool {
        self.shown.is_some()
    }

    /// What has happened since this was last asked.
    pub fn said(&mut self) -> Vec<Said> {
        std::mem::take(&mut self.said)
    }

    /// What has the focus, and whether it shows. (A dialog over this one has it meanwhile, and gives it back.)
    pub fn focused(&self) -> Option<(Spot, bool)> {
        let focus = self.focus.filter(|_| !self.inert)?;
        Some((focus, self.by_key))
    }

    /// Gives the focus to one of its parts.
    pub fn focus(&mut self, spot: Spot, ring: bool) {
        (self.focus, self.by_key) = (Some(spot), ring);
    }

    fn free(&self) -> impl Iterator<Item = usize> + '_ {
        let all = self.answers.iter().enumerate();
        all.filter(|(_, a)| !a.disabled).map(|(i, _)| i)
    }

    // ---- where everything is ---------------------------------------------------------------

    fn wide(&self) -> f64 {
        let own = self.width.unwrap_or(WIDE[usize::from(self.alert)]);
        own.min(self.window.w - ROOM).max(0.0)
    }

    /// How wide the words can be.
    pub fn room(&self) -> f64 {
        (self.wide() - 2.0 * (BORDER + SIDES)).max(0.0)
    }

    /// The answers in lines, from the bottom up, each `(answer, from the left, width)`. A row that wraps backwards: each
    /// button starts at half the row (less half the gap) and never narrower than its words, so the two share it in one
    /// width until either needs more than half; then they wrap, and the first goes to the bottom line. One alone fills
    /// the row.
    fn lines(&self, wide: f64) -> Vec<Vec<(usize, f64, f64)>> {
        let all = self.answers.iter().enumerate();
        if self.stack.unwrap_or(self.answers.len() > 2) {
            return all.map(|(i, _)| vec![(i, 0.0, wide)]).collect();
        }
        let half = wide / 2.0 - APART / 2.0;
        let mut lines: Vec<Vec<(usize, f64, f64)>> = Vec::new();
        let mut used = f64::INFINITY;
        for (i, a) in all {
            let w = a.least().max(half);
            if used + APART + w > wide + 1e-6 {
                lines.push(Vec::new());
                used = -APART;
            }
            used += APART + w;
            if let Some(line) = lines.last_mut() {
                line.push((i, 0.0, w));
            }
        }
        for line in &mut lines {
            let taken: f64 = line.iter().map(|b| b.2 + APART).sum::<f64>() - APART;
            let more = (wide - taken) / line.len().max(1) as f64;
            let mut x = 0.0;
            for b in line {
                (b.1, b.2) = (x, b.2 + more);
                x += b.2 + APART;
            }
        }
        lines
    }

    /// Where its parts are, at their full size.
    pub fn places(&self) -> Places {
        let (wide, room) = (self.wide(), self.room());
        let mut at = Places::default();
        let mut y = BORDER + TOP;
        let mut first = true;
        // Each part below the last: a gap, less what it is drawn up by (`-mb-1`, `-mt-2.5`).
        let mut next = |h: f64, by: f64, after: f64| {
            y += if first { 0.0 } else { GAP } + by;
            first = false;
            let top = y;
            y += h + after;
            top
        };
        let x = BORDER + SIDES;
        if self.icon.is_some() {
            at.icon = Some(Rect::new(x, next(48.0, 0.0, -4.0), 48.0, 48.0));
        }
        let mut words = |w: &Option<Words>, by: f64| {
            let h = w.as_ref()?.size[1];
            Some(Rect::new(x, next(h, by, 0.0), room, h))
        };
        at.title = words(&self.title, 0.0);
        at.description = words(&self.description, -10.0);
        at.body = self.body.map(|h| Rect::new(x, next(h, 0.0, 0.0), room, h));
        if !self.answers.is_empty() {
            let lines = self.lines(room + 2.0 * OUT);
            let tall = lines.len() as f64 * (TALL + APART) - APART;
            let top = next(tall, 10.0, 0.0);
            at.answers = vec![Rect::default(); self.answers.len()];
            for (k, line) in lines.iter().rev().enumerate() {
                for &(i, left, w) in line {
                    let y = top + k as f64 * (TALL + APART);
                    at.answers[i] = Rect::new(x - OUT + left, y, w, TALL);
                }
            }
        }
        let tall = (y + BOTTOM + BORDER).min((self.window.h - ROOM).max(0.0));
        // (`inset: 0; margin: auto`, in sixty-fourths of a px.)
        let middle = |from: f64, long: f64, own: f64| {
            from + ((long - own).max(0.0) / 2.0 * 64.0).floor() / 64.0
        };
        let w = self.window;
        let pane = Rect::new(middle(w.x, w.w, wide), middle(w.y, w.h, tall), wide, tall);
        let on = |r: &mut Rect| (r.x, r.y) = (r.x + pane.x, r.y + pane.y);
        for r in [
            &mut at.icon,
            &mut at.title,
            &mut at.description,
            &mut at.body,
        ] {
            r.iter_mut().for_each(on);
        }
        at.answers.iter_mut().for_each(on);
        at.pane = pane;
        at
    }

    /// How it stands on this frame: its opacity, its scale, and how much of the page's dim there is.
    pub fn now(&self) -> [f64; 3] {
        let Some(s) = &self.shown else {
            return [0.0, FROM, 0.0];
        };
        [&s.clear, &s.size, &s.dim].map(|m| m.value(self.now)[0])
    }

    fn matrix(&self, pane: Rect) -> Matrix {
        Matrix::about(pane.middle(), [self.now()[1]; 2], [0.0; 2])
    }

    /// What is under a point of the page: an answer, the pane (`Some(None)`), or nothing of it.
    fn hit(&self, at: [f64; 2]) -> Option<Option<Spot>> {
        let places = self.places();
        let size = self.now()[1];
        let onto = |r: &Rect| {
            let [x, y] = self.matrix(places.pane).map([r.x, r.y]);
            Rect::new(x, y, r.w * size, r.h * size)
        };
        if !inside(onto(&places.pane), CORNERS * size, at) {
            return None;
        }
        let on = places
            .answers
            .iter()
            .position(|r| inside(onto(r), TALL / 2.0 * size, at));
        Some(on.map(Spot::Answer))
    }

    // ---- what the user does ----------------------------------------------------------------

    fn hover(&mut self, engine: &mut Engine) {
        let at = self.pointer.filter(|_| !self.inert);
        // (A pane on its way out is not there for the pointer.)
        let on = at.filter(|_| self.is_open());
        let on = on.and_then(|at| self.hit(at));
        if std::mem::replace(&mut self.over, on.is_some()) != on.is_some() {
            if on.is_some() {
                engine.enter(self.id);
            } else {
                engine.leave(self.id);
            }
        }
        let on = on.flatten();
        let answers = &self.answers;
        if let Some(s) = &mut self.shown {
            for (i, b) in s.buttons.iter_mut().enumerate() {
                let free = answers.get(i).is_some_and(|a| !a.disabled);
                b.hovered = free && on == Some(Spot::Answer(i));
            }
        }
    }

    fn choose(&mut self, i: usize) {
        let Some(a) = self.answers.get(i).filter(|a| !a.disabled) else {
            return;
        };
        let Some(s) = &mut self.shown else { return };
        if s.closing || s.buttons.iter().any(|b| b.pending) {
            return;
        }
        if !a.waits {
            self.leave(Why::Answer(i));
            return;
        }
        if let Some(b) = s.buttons.get_mut(i) {
            b.pending = true;
        }
        self.said.push(Said::Pressed(i));
    }

    fn keys(&mut self, key: Key, down: bool, shift: bool, engine: &mut Engine) -> bool {
        match key {
            Key::Escape if down => self.leave(Why::Escape),
            Key::Tab if down => {
                let mut stops: Vec<Spot> = (0..self.fields).map(Spot::Body).collect();
                stops.extend(self.free().map(Spot::Answer));
                if stops.is_empty() {
                    return true;
                }
                // (The focus stays in the dialog: past its end it comes in again at the other.)
                let n = stops.len();
                let here = stops.iter().position(|s| Some(*s) == self.focus);
                let next = match here {
                    Some(i) if shift => (i + n - 1) % n,
                    Some(i) => (i + 1) % n,
                    None if shift => n - 1,
                    None => 0,
                };
                (self.focus, self.by_key) = (Some(stops[next]), true);
                true
            }
            Key::Enter | Key::Space => {
                let Some(on @ Spot::Answer(i)) = self.focus else {
                    return false;
                };
                if let Some(r) = self.places().answers.get(i) {
                    engine.key_on(self.id, r.middle(), [r.w, r.h], down);
                }
                // (A button is pressed as Enter goes down, and as Space comes up where it went down.)
                let again = down && self.key == Some((key, on));
                let pressed = match key {
                    Key::Enter => down && !again,
                    _ => !down && self.key == Some((key, on)),
                };
                self.key = down.then_some((key, on));
                if pressed {
                    self.choose(i);
                }
                true
            }
            _ => false,
        }
    }

    // ---- a frame ---------------------------------------------------------------------------

    fn make(&self) -> Make {
        let dark = Layer::is_dark(&makes::dialog(true), self.page);
        let mut m = makes::beside(makes::dialog(dark), self.around, dark);
        m.tint = self.tint.unwrap_or(m.tint);
        m.blur = self.blur;
        if let Some(own) = self.optics {
            own(&mut m.optics, dark);
        }
        m
    }

    /// The styles of this frame, and the transitions they set out on.
    fn styles(&mut self, seen: f64, dark: bool) -> bool {
        let (now, still) = (self.now, self.still);
        let held = self.press.flatten();
        let key = self.key.filter(|k| k.0 == Key::Space).map(|k| k.1);
        let answers = &self.answers;
        let Some(s) = &mut self.shown else {
            return false;
        };
        let (out, starting) = (s.closing, s.starting);
        let there = f64::from(u8::from(!out && !starting));
        let way = |time: f64, ease: Ease| Way::new(time, ease);
        let (fades, grows, dims) = if out {
            let away = way(LEAVE, OUT_EASE);
            (away.clone(), away.clone(), away)
        } else {
            (
                way(0.2, CSS_OUT),
                Way::along(0.6, Timing::stops(&SPRING)),
                way(0.2, OUT_EASE),
            )
        };
        let size = match () {
            () if still => 1.0,
            () if out => TO,
            () if starting => FROM,
            () => 1.0,
        };
        s.clear.go_seen([there], seen, now, Some(&fades));
        if still {
            // (`motion-reduce:scale-100!`: it has never been another size.)
            s.size = Moves::at([1.0]);
        }
        s.size.go_seen([size], seen, now, Some(&grows));
        s.dim.go_seen([there], seen, now, Some(&dims));
        let mut left = [&s.clear, &s.size, &s.dim]
            .map(|m| m.left(now))
            .into_iter()
            .fold(0.0, f64::max);
        for (i, b) in s.buttons.iter_mut().enumerate() {
            let Some(a) = answers.get(i) else { continue };
            let quick = way(0.15, TAILWIND);
            let tone = dark && (!starting || a.variant == Variant::Quiet);
            b.ground
                .go(ground(a.variant, b.hovered, tone), now, Some(&quick));
            let on = Some(Spot::Answer(i));
            let pressed = !still && !a.disabled && (held == on || key == on);
            let size = if pressed { 0.97 } else { 1.0 };
            b.size.go_seen([size], seen, now, Some(&quick));
            left = left.max(b.ground.left(now)).max(b.size.left(now));
        }
        if out && s.gone.is_none() {
            // It has gone when all that moves in it has come to rest.
            s.gone = Some(now + left);
        }
        left > 0.0 || out || starting
    }

    // ---- what it paints --------------------------------------------------------------------

    /// Paints it with the caller's body, which gets its place and the colour of the text. (What is in the pane moves
    /// with it: paint it where [`GlassDialog::places`] has it.)
    pub fn paint_with(
        &self,
        engine: &Engine,
        scene: &mut Scene,
        body: impl FnOnce(&mut Scene, Rect, Rgba),
    ) {
        let Some(shown) = &self.shown else { return };
        let [clear, _, dim] = self.now();
        // (The glass pictures the page as it is, not its dim, nor a dialog under this one.)
        scene.within(Owner::Skip, |s| {
            if self.modal && self.dim > 0.0 {
                // (A layer of one colour: Chromium puts its opacity into the colour, which it cuts off to 8 bits.)
                let black = self.dim.min(1.0) as f32 * dim as f32;
                let black = (black * 255.0).floor() / 255.0;
                s.fill(self.window, 0.0, [0.0, 0.0, 0.0, f64::from(black)]);
            }
            let places = self.places();
            let how = Group {
                matrix: self.matrix(places.pane),
                stands: Some([places.pane.x, places.pane.y]),
                opacity: clear,
                ..Group::default()
            };
            s.within(Owner::Host(self.id), |s| {
                s.group(how, |s| {
                    self.paint_pane(shown, &places, engine, s, body);
                });
            });
        });
    }

    fn paint_pane(
        &self,
        shown: &Shown,
        places: &Places,
        engine: &Engine,
        scene: &mut Scene,
        body: impl FnOnce(&mut Scene, Rect, Rgba),
    ) {
        let view = engine.views.get(&self.id);
        let dark = view.is_some_and(|v| v.layer.tone(&v.make, self.page));
        let color = ink(dark);
        let under = places.pane.grown(-BORDER);
        // A deeper shadow than a card's, under it: the pane stands off the page.
        shadow(under, CORNERS, &[[28.0, 70.0, 0.16]], scene);
        scene.glass(self.id);
        if let (Some(at), Some(w)) = (places.icon, &self.icon) {
            scene.fill(at, at.h / 2.0, with_alpha(color, 0.08));
            let [x, y] = at.middle();
            w.paint(
                [x - w.size[0] / 2.0, y - w.size[1] / 2.0],
                with_alpha(color, 1.0),
                scene,
            );
        }
        for (at, words, clear) in [
            (places.title, &self.title, 1.0),
            (places.description, &self.description, 0.7),
        ] {
            if let (Some(at), Some(w)) = (at, words) {
                w.paint([at.x, at.y], with_alpha(color, clear), scene);
            }
        }
        if let Some(at) = places.body {
            body(scene, at, with_alpha(color, 1.0));
        }
        for (i, a) in self.answers.iter().enumerate() {
            if let (Some(at), Some(b)) = (places.answers.get(i), shown.buttons.get(i)) {
                let focus = self.focused() == Some((Spot::Answer(i), true));
                self.paint_answer(a, b, *at, dark, focus, scene);
            }
        }
    }

    fn paint_answer(
        &self,
        a: &Answer,
        b: &Button,
        at: Rect,
        dark: bool,
        focus: bool,
        scene: &mut Scene,
    ) {
        let (now, r) = (self.now, at.h / 2.0);
        let under = painted(a.variant, b.ground.value(now));
        // (Apple's system colours, each with its value for the dark.)
        let (words, bright) = match a.variant {
            Variant::Quiet => (ink(dark), 1.0),
            Variant::Solid => {
                let bright = match (b.hovered, dark) {
                    (false, _) => 1.0,
                    (_, true) => 1.1,
                    _ => 0.95,
                };
                ([1.0; 3], bright)
            }
            Variant::Destructive => {
                let [r, g, b, _] = hex(if dark { 0xff_4245 } else { 0xff_383c }, 1.0);
                ([r, g, b], 1.0)
            }
        };
        let how = Group {
            matrix: Matrix::about(at.middle(), [b.size.value(now)[0]; 2], [0.0; 2]),
            stands: Some([at.x, at.y]),
            opacity: match () {
                () if b.pending => 0.6,
                () if a.disabled => 0.4,
                () => 1.0,
            },
            brightness: bright,
            ..Group::default()
        };
        scene.group(how, |s| {
            s.fill(at, r, under);
            let color = with_alpha(words, 1.0);
            let [w, h] = a.words.size;
            let icon = a.icon.as_ref().map_or(0.0, |_| ICON + 8.0);
            let x = at.x + (at.w - w - icon) / 2.0;
            if let Some(i) = &a.icon {
                i.paint([x, at.y + (at.h - ICON) / 2.0], color, s);
            }
            a.words.paint([x + icon, at.y + (at.h - h) / 2.0], color, s);
            if focus {
                ring(at, r, s);
            }
        });
    }
}

/// What is under an answer, as CSS moves from one to the other: blue in sRGB, and of a grey (which the original has in
/// Oklab) the lightness with its opacity in it, and the opacity.
fn ground(variant: Variant, hovered: bool, dark: bool) -> [f64; 4] {
    let (strong, light) = (
        if hovered { 0.15 } else { 0.10 },
        if dark { 1.0 } else { 0.205 },
    );
    match variant {
        Variant::Solid => hex(if dark { 0x00_91ff } else { 0x00_88ff }, 1.0),
        _ => [light * strong, 0.0, 0.0, strong],
    }
}

fn painted(variant: Variant, ground: [f64; 4]) -> Rgba {
    match variant {
        Variant::Solid => ground,
        _ => with_alpha(grey(ground[0] / ground[3]), ground[3]),
    }
}

impl Component for GlassDialog {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        if let Event::Move(at) | Event::Down(at) | Event::Up(at) = event {
            self.pointer = Some(*at);
        }
        let open = self.is_open() && !self.inert;
        // (The focus that comes back to it shows if the keyboard was the last to be used.)
        match event {
            Event::Down(_) if self.inert => self.by_key = false,
            Event::Key { down: true, .. } if self.inert => self.by_key = true,
            _ => {}
        }
        match *event {
            Event::Move(at) => engine.pointer(at),
            Event::Gone => {
                self.pointer = None;
                engine.pointer_gone();
            }
            Event::Down(at) if open => {
                engine.pointer(at);
                let on = self.hit(at);
                (self.press, self.outside) = (on, on.is_none());
                if let Some(spot) = on {
                    let answer = spot.and_then(|s| match s {
                        Spot::Answer(i) => self.places().answers.get(i).copied(),
                        Spot::Body(_) => None,
                    });
                    // A press lights the pane where it lands, as a choice in a menu does.
                    engine.down(self.id, at, answer.map(|r| [r.w, r.h]));
                    if spot.is_some() {
                        // (A press on what has the focus changes nothing: the ring stays.)
                        self.by_key &= self.focus == spot;
                        self.focus = spot;
                    }
                }
            }
            Event::Up(at) => {
                engine.pointer(at);
                engine.up();
                let on = self.hit(at);
                let began = self.press.take();
                let outside = std::mem::take(&mut self.outside);
                if let (true, Some(Some(Spot::Answer(i)))) = (began == on && open, on) {
                    self.choose(i);
                }
                if open && outside && on.is_none() && self.dismissible && !self.alert {
                    self.leave(Why::Outside);
                }
                if open && !self.is_open() {
                    // (The pane stays hovered as it was: only the pointer's next move tells that it is no longer there.)
                    return true;
                }
            }
            Event::Key { key, down, shift } if open => {
                return self.keys(key, down, shift, engine);
            }
            _ => return false,
        }
        self.hover(engine);
        self.shown.is_some()
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let last = self.now;
        (self.now, self.still) = (tick.now, tick.still);
        let told = std::mem::take(&mut self.told);
        self.waits = false;
        let Some(s) = &mut self.shown else {
            return false;
        };
        // (It is still there on the frame that shows the end.)
        if s.gone.is_some_and(|t| t <= last) {
            self.shown = None;
            engine.views.remove(&self.id);
            self.said.push(Said::Gone);
            return false;
        }
        s.starting &= told;
        if s.closing && (!told || self.alert) {
            // (The focus goes back to the page once the first frame of the closing was there; from an alert, at once.)
            self.focus = None;
        }
        let dark = match engine.views.get(&self.id) {
            Some(v) => v.layer.tone(&v.make, self.page),
            None => Layer::is_dark(&makes::dialog(true), self.page),
        };
        let moving = self.styles(last, dark);
        if std::mem::replace(&mut self.laid, self.inert) && !self.inert {
            self.hover(engine);
        }
        let (make, places, size) = (self.make(), self.places(), self.now()[1]);
        let v = engine
            .views
            .entry(self.id)
            .or_insert_with(|| View::new(make.clone()));
        if v.make != make {
            v.make = make;
        }
        v.dialog = Some(self.id);
        let pane = places.pane;
        scaled(v, pane, pane.middle(), size, CORNERS, self.page);
        self.waits = moving;
        false
    }

    /// (CSS moves it, with its glass in it: the engine has no part in that.)
    fn waits(&self) -> bool {
        self.waits
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        self.paint_with(engine, scene, |_, _, _| ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w: f64, h: f64) -> Words {
        Words::whole(1, [w, h], "")
    }

    fn dialog(alert: bool, answers: &[f64]) -> GlassDialog {
        let mut d = GlassDialog::new(1, [900.0, 560.0], [1.0; 3]);
        d.alert = alert;
        d.title = Some(words(100.0, 22.0));
        d.description = Some(words(200.0, 20.0));
        let one = |w: &f64| Answer::new(words(*w, 22.5), Variant::Quiet);
        d.answers = answers.iter().map(one).collect();
        d
    }

    #[test]
    fn two_answers_share_the_row_until_one_needs_more_than_half() {
        let places = dialog(false, &[50.0, 40.0]).places();
        // 448 less the border, 14 px on each side, and 10 between.
        let [a, b] = places.answers[..] else {
            unreachable!()
        };
        assert_eq!((a.w, b.w, a.y), (204.0, 204.0, b.y));
        assert_eq!(b.x, a.x + 214.0);
        let places = dialog(true, &[50.0, 140.0]).places();
        let [a, b] = places.answers[..] else {
            unreachable!()
        };
        assert_eq!((a.w, b.w, a.y), (290.0, 290.0, b.y + 58.0));
    }

    #[test]
    fn three_answers_stack_with_the_last_on_top() {
        let places = dialog(true, &[50.0; 3]).places();
        let y: Vec<f64> = places.answers.iter().map(|r| r.y).collect();
        assert!(y[2] < y[1] && y[1] < y[0]);
    }

    fn run(d: &mut GlassDialog, e: &mut Engine, from: u32, to: u32) {
        for i in from..to {
            e.frame_with(f64::from(i) / 100.0, &mut [d]);
        }
    }

    #[test]
    fn it_comes_past_its_size_and_settles_and_goes_faster() {
        let (mut d, mut e) = (dialog(false, &[50.0, 40.0]), Engine::default());
        run(&mut d, &mut e, 0, 5);
        d.open(false);
        run(&mut d, &mut e, 5, 30);
        assert!(d.now()[1] > 1.0 && d.now()[0] == 1.0);
        run(&mut d, &mut e, 30, 90);
        assert_eq!(d.now(), [1.0; 3]);
        d.event(
            &Event::Key {
                key: Key::Escape,
                down: true,
                shift: false,
            },
            &mut e,
        );
        run(&mut d, &mut e, 90, 100);
        assert!(d.is_shown() && !d.is_open());
        run(&mut d, &mut e, 100, 110);
        assert!(!d.is_shown() && !e.views.contains_key(&1));
        assert_eq!(d.said(), [Said::Closed(Why::Escape), Said::Gone]);
    }

    #[test]
    fn on_a_dark_page_the_answers_go_over_from_how_they_look_on_light_glass() {
        let (mut d, mut e) = (dialog(false, &[50.0; 3]), Engine::default());
        d.page = [0.05; 3];
        d.answers[1].variant = Variant::Solid;
        d.answers[2].variant = Variant::Destructive;
        d.open(false);
        run(&mut d, &mut e, 0, 2);
        let look = |d: &GlassDialog, now: f64| -> Vec<Rgba> {
            let all = d.shown.as_ref().map_or(&[][..], |s| &s.buttons);
            let all = all.iter().zip(&d.answers);
            all.map(|(b, a)| painted(a.variant, b.ground.value(now)))
                .collect()
        };
        let same = |all: Vec<Rgba>, want: [Rgba; 3]| {
            let off = all.iter().flatten().zip(want.iter().flatten());
            assert!(off.map(|(a, b)| (a - b).abs()).all(|d| d < 1e-9), "{all:?}");
        };
        let [white, black] = [1.0, 0.205].map(|l| with_alpha(grey(l), 0.1));
        same(look(&d, 0.01), [white, hex(0x00_88ff, 1.0), black]);
        run(&mut d, &mut e, 2, 30);
        same(look(&d, 0.3), [white, hex(0x00_91ff, 1.0), white]);
    }

    #[test]
    fn a_press_outside_closes_a_dialog_and_not_an_alert() {
        for alert in [false, true] {
            let (mut d, mut e) = (dialog(alert, &[50.0]), Engine::default());
            d.open(false);
            run(&mut d, &mut e, 0, 80);
            d.event(&Event::Down([5.0; 2]), &mut e);
            d.event(&Event::Up([5.0; 2]), &mut e);
            assert_eq!(d.is_open(), alert);
        }
    }

    #[test]
    fn the_focus_goes_round_and_an_alert_starts_on_its_first_answer() {
        let mut d = dialog(true, &[50.0, 40.0]);
        (d.fields, d.body) = (1, Some(48.0));
        let mut e = Engine::default();
        d.open(true);
        let mut seen = vec![d.focused()];
        for _ in 0..3 {
            d.keys(Key::Tab, true, false, &mut e);
            seen.push(d.focused());
        }
        let on = |s| Some((s, true));
        assert_eq!(
            seen,
            [
                on(Spot::Answer(0)),
                on(Spot::Answer(1)),
                on(Spot::Body(0)),
                on(Spot::Answer(0))
            ]
        );
    }

    #[test]
    fn under_another_dialog_it_has_no_focus_and_gets_it_back() {
        let mut d = dialog(false, &[50.0]);
        let mut e = Engine::default();
        d.open(true);
        let had = d.focused();
        assert!(had.is_some());
        d.inert = true;
        assert_eq!(d.focused(), None);
        // (Whether a ring comes back with it is for how the one over it was closed.)
        d.event(&Event::Down([5.0; 2]), &mut e);
        d.inert = false;
        assert_eq!(d.focused(), had.map(|(spot, _)| (spot, false)));
    }

    #[test]
    fn an_answer_that_waits_keeps_it_open() {
        let (mut d, mut e) = (dialog(false, &[50.0]), Engine::default());
        d.answers[0].waits = true;
        d.open(false);
        run(&mut d, &mut e, 0, 80);
        let at = d.places().answers[0].middle();
        for event in [Event::Down(at), Event::Up(at)] {
            d.event(&event, &mut e);
        }
        assert_eq!(d.said(), [Said::Pressed(0)]);
        d.settle(false);
        assert!(d.is_open());
        d.choose(0);
        d.settle(true);
        assert!(!d.is_open());
    }
}
