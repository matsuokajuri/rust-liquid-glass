//! `GlassActionButton` (glass-action-button.tsx): a button whose arrow is a drop of its own. Pressed, the drop melts
//! into the button while the action runs; done, the glass swells once; and it splits off again on a reset.
//!
//! The action is the caller's: [`GlassActionButton::started`] says when to run it, [`GlassActionButton::finish`] says
//! how it went. With [`GlassActionButton::sweep`] the success is the turn of a page: on a press the caller plays
//! [`GlassActionButton::turning`] with a [`Sweep`](super::sweep::Sweep), tells it when the action is done, and finishes
//! the button where the sweep asks for the new page (so that it lands behind the band and not ahead of it). After a
//! failure the sweep lets the page go by itself, and the button is told here as always. Where no sweep can play
//! (reduced motion) the button goes as it does without one.

use super::button::{DISABLED, Glass, PILL, Placed, Pressing, ring_on};
use super::sweep::{Call, Control, Place, Side, sweep_from};
use super::{Component, Event, Tick};
use crate::css::{Ease, LINEAR, SOFT_OUT, Transition, laid, played};
use crate::engine::{Engine, Id};
use crate::layer::Drops;
use crate::scene::{Group, Item, Matrix, Owner, Paint, Rect, Rgba, Scene, Words};
use crate::spring::Tempo;
use crate::swap::{Shown, letter, piece};
use crate::view::Rgb;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActionState {
    #[default]
    Idle,
    Pending,
    Success,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActionSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// The sizes, in px: the button's height (the drop's too), the space before the label, an icon's size, the free space
/// at the end with the drop apart (1.625 times the drop: the drop and the gap) and with it merged (the icon's slot).
struct Measures {
    tall: f64,
    lead: f64,
    icon: f64,
    apart: f64,
    merged: f64,
}

impl ActionSize {
    const fn measures(self) -> Measures {
        let [tall, lead, icon, apart, merged] = match self {
            Self::Small => [32.0, 16.0, 14.0, 52.0, 30.0],
            Self::Medium => [40.0, 20.0, 16.0, 65.0, 36.0],
            Self::Large => [48.0, 24.0, 18.0, 78.0, 42.0],
        };
        Measures {
            tall,
            lead,
            icon,
            apart,
            merged,
        }
    }
    pub const fn icon(self) -> f64 {
        self.measures().icon
    }
    /// The type its label is set in: font size and line height. Weight 600.
    pub const fn font(self) -> [f64; 2] {
        match self {
            Self::Small => [13.0, 19.5],
            Self::Medium => [14.0, 20.0],
            Self::Large => [15.0, 22.5],
        }
    }
}

/// Merged, the icon moves this far in from the drop's middle, to sit by the label as an icon in a button does.
const MERGED_SHIFT: f64 = 3.0;
/// The label's own way in: a letter's time and the next one's wait; a piece's time; the check has drawn itself by `CHECK`.
const LETTER: [f64; 2] = [0.25, 0.01];
const RISE: f64 = 0.25;
const CHECK: f64 = 0.54;
/// On a success the glass stays swollen until the label and the check are in, and this much longer.
const SUCCESS_WAIT: f64 = 0.6;
/// What changes its width or place takes this long.
const CHANGE: f64 = 0.3;
/// The label's box is this much larger than the text on every side, and fades out over its outer `FADE` px.
const ROOM: f64 = 16.0;
const FADE: f64 = 8.0;
/// One turn of the spinner; reduced motion: one breath.
const TURN: f64 = 0.8;
const BREATH: f64 = 1.6;

pub struct GlassActionButton {
    pub id: Id,
    /// Where its top left corner is at rest.
    pub at: [f64; 2],
    pub size: ActionSize,
    pub glass: Glass,
    /// The colour of the page under it.
    pub page: Rgb,
    pub disabled: bool,
    /// What it says: idle, while the action runs, after it succeeded, and after it failed. The last three are the
    /// first one where they are not given.
    pub label: Shown,
    pub pending_label: Option<Shown>,
    pub success_label: Option<Shown>,
    pub error_label: Option<Shown>,
    /// The drop's icon at rest. `None`: an arrow.
    pub icon: Option<Words>,
    /// Seconds after a success before the drop splits off again; 0 stays merged.
    pub reset_after: f64,
    /// The success is the turn of a page: see [`turning`](Self::turning). The caller reads it, and plays the sweep.
    pub sweep: bool,
    state: ActionState,
    failed: bool,
    /// Labels change out of a blur only after the first press.
    touched: bool,
    pressing: Pressing,
    started: bool,
    /// It has gone over to another state since the last frame.
    turned: bool,
    run: u32,
    /// When this state's label and icon began to come in (`None`: on the next frame), and now.
    since: Option<f64>,
    /// When each letter of the label came. (A label that changes while the state stays keeps the letters it has:
    /// only those it has more of come in.)
    born: Vec<f64>,
    now: f64,
    still: bool,
    /// When the success landed, for the reset.
    landed: Option<f64>,
    /// The label's width as its box has it (`None`: not measured yet, it is as wide as the text is).
    wide: Option<Transition>,
    /// A width measured on the last frame, which the box takes from the next one on.
    measured: Option<f64>,
    spacer: Transition,
    shift: Transition,
}

impl GlassActionButton {
    pub fn new(id: Id, size: ActionSize, label: Shown) -> Self {
        let m = size.measures();
        Self {
            id,
            at: [0.0; 2],
            size,
            glass: Glass::default(),
            page: [1.0; 3],
            disabled: false,
            label,
            pending_label: None,
            success_label: None,
            error_label: None,
            icon: None,
            reset_after: 0.0,
            sweep: false,
            state: ActionState::Idle,
            failed: false,
            touched: false,
            pressing: Pressing::default(),
            started: false,
            turned: false,
            run: 0,
            since: None,
            born: Vec::new(),
            now: 0.0,
            still: false,
            landed: None,
            wide: None,
            measured: None,
            spacer: Transition::at(m.apart - m.merged),
            shift: Transition::at(0.0),
        }
    }

    pub fn state(&self) -> ActionState {
        self.state
    }

    /// The last action failed, and nothing has been pressed since.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// True once after every press that starts the action.
    pub fn started(&mut self) -> bool {
        std::mem::take(&mut self.started)
    }

    /// Which run of the action this is, counted from 1: every press that starts one and every reset begins another.
    pub fn run(&self) -> u32 {
        self.run
    }

    /// [`finish`](Self::finish), for an action that may end after a reset has dropped it and another has begun: `run` is
    /// what [`run`](Self::run) said as it started, and a run that is no longer this one changes nothing.
    pub fn finish_run(&mut self, run: u32, well: bool, engine: &mut Engine) {
        if run == self.run {
            self.finish(well, engine);
        }
    }

    /// The action has ended, well or not. Nothing where none is running.
    pub fn finish(&mut self, well: bool, engine: &mut Engine) {
        if self.state != ActionState::Pending {
            return;
        }
        self.turn(if well {
            ActionState::Success
        } else {
            ActionState::Idle
        });
        self.failed = !well;
        if well {
            engine.pulse(self.id, Some(self.swollen()));
        }
    }

    /// Back to idle from wherever it is: the drop splits off again (`resetKey`).
    pub fn reset(&mut self) {
        self.run += 1;
        self.turn(ActionState::Idle);
        self.failed = false;
    }

    /// What the page is turned with, as the button stands on the press (`sweepFrom`). `above` is the bottom of what runs by
    /// itself at the top of the page (0: nothing does). Clear glass shows the page, so the ring crosses it as it crosses the
    /// page: kept clear of the ring, as a filled button is, it would be a hole of the page's colour in the band.
    pub fn turning(&self, from: Side, above: f64, engine: &Engine) -> Call {
        let rest = self.rect();
        let at = engine.views.get(&self.id).map_or(rest, |view| {
            let to = view.carry();
            let [x, y] = to.map([rest.x, rest.y]);
            let [right, bottom] = to.map([rest.right(), rest.bottom()]);
            Rect::new(x, y, right - x, bottom - y)
        });
        let place = Place {
            at,
            radius: at.h / 2.0,
        };
        let control = Control {
            place,
            ..Control::default()
        };
        let mut call = sweep_from(&control, from, engine.window, above);
        if self.glass.colors.is_none() {
            call.under = None;
        }
        call
    }

    pub fn focus(&mut self, on: bool, ring: bool, engine: &mut Engine) {
        self.pressing.focus(on, ring, engine);
    }

    fn turn(&mut self, state: ActionState) {
        if self.state != state {
            (self.state, self.since, self.landed) = (state, None, None);
            self.born.clear();
            self.turned = true;
        }
    }

    /// It takes no presses while it is not idle, from the moment it is not: no frame has to show it first.
    fn refuse(&self, engine: &mut Engine) {
        if let Some(view) = engine.views.get_mut(&self.id) {
            view.disabled = self.disabled || self.state != ActionState::Idle;
        }
    }

    fn shown(&self) -> &Shown {
        match self.state {
            ActionState::Pending => self.pending_label.as_ref(),
            ActionState::Success => self.success_label.as_ref(),
            ActionState::Idle if self.failed => self.error_label.as_ref(),
            ActionState::Idle => None,
        }
        .unwrap_or(&self.label)
    }

    /// How long the success holds the glass swollen: the label's own way in (the check's, if longer), then the wait.
    fn swollen(&self) -> f64 {
        let entrance = match self.shown() {
            _ if !self.touched => 0.0,
            Shown::Text(w) => LETTER[0] + LETTER[1] * w.letters.len().saturating_sub(1) as f64,
            _ => RISE,
        };
        entrance.max(if self.touched { CHECK } else { 0.0 }) + SUCCESS_WAIT
    }

    fn label_width(&self) -> f64 {
        self.wide
            .map_or(self.shown().size()[0], |w| laid(w.value(self.now)))
    }

    /// Its box at rest, in page px.
    pub fn rect(&self) -> Rect {
        let m = self.size.measures();
        let wide = 2.0 * self.glass.border()
            + m.lead
            + self.label_width()
            + laid(self.spacer.value(self.now))
            + m.merged;
        Rect::new(self.at[0], self.at[1], wide, m.tall)
    }

    /// The label's box: larger than the text on every side, and so than the button above and below.
    fn label_box(&self) -> Rect {
        let (at, tall) = (self.rect(), self.shown().size()[1]);
        Rect::new(
            at.x + self.glass.border() + self.size.measures().lead - ROOM,
            at.y + (at.h - tall) / 2.0 - ROOM,
            self.label_width() + 2.0 * ROOM,
            tall + 2.0 * ROOM,
        )
    }

    fn paint_label(&self, at: [f64; 2], color: Rgba, scene: &mut Scene) {
        let for_ = self.now - self.since.unwrap_or(self.now);
        match self.shown() {
            Shown::Nothing => {}
            Shown::Text(w) => {
                for (i, one) in w.letters.iter().enumerate() {
                    let how = if self.touched {
                        let for_ = self.now - self.born.get(i).copied().unwrap_or(self.now);
                        letter(i, for_, Tempo::Quick, self.still).group()
                    } else {
                        Group::default()
                    };
                    let one = Words {
                        letters: vec![*one],
                        ..Words::default()
                    };
                    scene.group(how, |s| one.paint(at, color, s));
                }
            }
            Shown::Piece(w) => scene.group(self.rising(for_), |s| w.paint(at, color, s)),
        }
    }

    fn rising(&self, for_: f64) -> Group {
        if self.touched {
            piece(for_, Tempo::Quick, self.still).group()
        } else {
            Group::default()
        }
    }

    /// The drop's icon, in the middle of its box.
    fn paint_icon(&self, middle: [f64; 2], color: Rgba, scene: &mut Scene) {
        let for_ = self.now - self.since.unwrap_or(self.now);
        let size = self.size.icon();
        // (What has come in is a layer of the browser's own. There is no text in it, so its px are not put on the screen's.
        // The ring has one for its turning, and this one only for as long as it comes in.)
        let coming = self.rising(for_);
        let turning = self.state == ActionState::Pending && !self.still;
        let how = Group {
            layer: (self.touched && !turning).then(|| middle.map(|v| v - size / 2.0)),
            ..coming
        };
        scene.group(how, |s| match (self.state, &self.icon) {
            (ActionState::Idle, Some(icon)) => {
                let [w, h] = icon.size;
                icon.paint([middle[0] - w / 2.0, middle[1] - h / 2.0], color, s);
            }
            (ActionState::Idle, None) => arrow(middle, size, color, s),
            (ActionState::Pending, _) => spinner(middle, size, for_, self.still, color, s),
            (ActionState::Success, _) => {
                let drawn = if self.still {
                    1.0
                } else {
                    played(for_, 0.0, 0.12, 0.42, Ease(0.65, 0.0, 0.35, 1.0))
                };
                check(middle, size, drawn, color, s);
            }
        });
    }
}

impl Component for GlassActionButton {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        self.refuse(engine);
        let [wanted, click] = self.pressing.event(event, engine, self.id, false);
        if click && self.state == ActionState::Idle {
            (self.touched, self.failed, self.started) = (true, false, true);
            self.run += 1;
            self.turn(ActionState::Pending);
            self.refuse(engine);
        }
        wanted
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.pressing.look(engine, self.id);
        let m = self.size.measures();
        (self.now, self.still) = (tick.now, tick.still);
        if let Some(landed) = self.landed
            && self.reset_after > 0.0
            && tick.now >= landed + self.reset_after
        {
            self.turn(ActionState::Idle);
        }
        let since = *self.since.get_or_insert(tick.now);
        let letters = self.shown().words().map_or(0, |w| w.letters.len());
        self.born.resize(letters, tick.now);
        if self.state == ActionState::Success {
            self.landed.get_or_insert(since);
        }
        let time = if tick.still { 0.0 } else { CHANGE };
        let idle = self.state == ActionState::Idle;
        self.spacer.go(
            if idle { m.apart - m.merged } else { 0.0 },
            tick.now,
            time,
            SOFT_OUT,
        );
        self.shift.go(
            if idle { 0.0 } else { -MERGED_SHIFT },
            tick.now,
            time,
            SOFT_OUT,
        );
        // The box is told how wide its text is, in whole px, once the frame that shows the text has been laid out.
        let mut waiting = false;
        if let Some(to) = self.measured.take() {
            match &mut self.wide {
                Some(w) => w.go(to, tick.now, time, SOFT_OUT),
                None => self.wide = Some(Transition::at(to)),
            }
        }
        let wide = (self.shown().size()[0] + 0.5).floor();
        if self.wide.is_none_or(|w| w.target() != wide) {
            self.measured = Some(wide);
            waiting = true;
        }
        let make = self.glass.make(self.pressing.over);
        let refuses = self.disabled || !idle;
        let placed = Placed {
            make,
            at: self.rect(),
            corners: PILL,
            page: self.page,
            pull: true,
            disabled: refuses,
            over_text: self.glass.over_text,
            late: true,
        };
        waiting |= self.pressing.put(placed, self.id, engine);
        if let Some(view) = engine.views.get_mut(&self.id) {
            view.layer.drops = if idle { Drops::Apart } else { Drops::Merged };
            // The box sticks out of the button, and the pointer on it is on the button.
            let (label, [bx, by]) = (self.label_box(), view.layer.bend());
            let (mid, w, h) = (label.middle(), label.w * bx, label.h * by);
            view.reach = Some(Rect::new(mid[0] - w / 2.0, mid[1] - h / 2.0, w, h));
            if std::mem::take(&mut self.turned) {
                view.again();
            }
        }
        let for_ = tick.now - self.born.last().copied().unwrap_or(since);
        let coming = self.touched && for_ < self.swollen() - SUCCESS_WAIT;
        let counting = self.landed.is_some() && self.reset_after > 0.0;
        waiting
            || coming
            || counting
            || self.state == ActionState::Pending
            || self.spacer.moving(tick.now)
            || self.shift.moving(tick.now)
            || self.wide.is_some_and(|w| w.moving(tick.now))
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let Some(view) = engine.views.get(&self.id) else {
            return;
        };
        let (m, at, ink, border) = (
            self.size.measures(),
            self.rect(),
            self.glass.ink(view),
            self.glass.border(),
        );
        let clear = Group {
            opacity: if self.disabled { DISABLED } else { 1.0 },
            ..Group::default()
        };
        let carried = Group {
            matrix: view.carry(),
            ..Group::default()
        };
        // When the glass swells by itself the label and the icon stretch with it.
        let bend = view.layer.bend();
        scene.within(Owner::Host(self.id), |s| {
            s.group(clear, |s| {
                s.glass(self.id);
                s.group(carried, |s| {
                    let label = self.label_box();
                    let faded = Group {
                        matrix: Matrix::about(label.middle(), bend, [0.0; 2]),
                        clip: Some((label, [0.0; 4])),
                        mask: vec![(label, fade(90.0, label.w)), (label, fade(180.0, label.h))],
                        ..Group::default()
                    };
                    s.group(faded, |s| {
                        self.paint_label([label.x + ROOM, label.y + ROOM], ink, s)
                    });
                    // (The drop's box hangs on the host's padding box: a border moves it in.)
                    let middle = [
                        at.x + at.w - border - m.tall / 2.0,
                        at.y + border + m.tall / 2.0,
                    ];
                    let drop = Group {
                        matrix: Matrix::about(middle, bend, [self.shift.value(self.now), 0.0]),
                        ..Group::default()
                    };
                    s.group(drop, |s| self.paint_icon(middle, ink, s));
                });
                if self.pressing.ring {
                    ring_on(at, PILL, view.carry(), s);
                }
            });
        });
    }
}

/// The label's box fades out at its edges instead of cutting what is in it (a letter's blur).
fn fade(angle: f64, long: f64) -> Paint {
    let edge = (FADE / long.max(1.0)).min(0.5);
    let (none, all) = ([0.0; 4], [0.0, 0.0, 0.0, 1.0]);
    Paint::Linear(
        angle,
        vec![(0.0, none), (edge, all), (1.0 - edge, all), (1.0, none)],
    )
}

/// An `<svg>` in a box of `size` about `middle`.
fn svg(middle: [f64; 2], size: f64) -> Group {
    let at = middle.map(|v| v - size / 2.0);
    Group {
        svg: Some(Rect::new(at[0], at[1], size, size)),
        ..Group::default()
    }
}

/// Lines with round caps and joins, drawn on 24 by 24 and `width` wide there, in that `<svg>`.
fn strokes(paths: &[&'static str], width: f64, svg: Group, color: Rgba, scene: &mut Scene) {
    let (at, scale) = (svg.svg).map_or(([0.0; 2], 0.0), |r| ([r.x, r.y], r.w / 24.0));
    scene.group(svg, |s| {
        for &d in paths {
            s.items.push(Item::Drawn {
                d: d.into(),
                at,
                scale,
                width: width * scale,
                color,
            });
        }
    });
}

/// Optically centred: the head carries the weight, so the arrow sits one unit left of the box's middle.
fn arrow(middle: [f64; 2], size: f64, color: Rgba, scene: &mut Scene) {
    let paths = ["M4 12h14", "m11 5 7 7-7 7"];
    strokes(&paths, 2.0, svg(middle, size), color, scene);
}

/// Most of a circle that turns, or under reduced motion breathes.
fn spinner(middle: [f64; 2], size: f64, for_: f64, still: bool, color: Rgba, scene: &mut Scene) {
    let t = for_.max(0.0);
    let mut how = svg(middle, size);
    if still {
        let ease = crate::css::EASE_IN_OUT;
        let half = (t / BREATH).fract() * 2.0;
        // (Each half of the breath is eased by itself, as between two keyframes.)
        how.opacity = if half < 1.0 {
            1.0 - 0.65 * ease.at(half)
        } else {
            0.35 + 0.65 * ease.at(half - 1.0)
        };
    } else {
        how.matrix = Matrix::turned(
            middle,
            std::f64::consts::TAU * LINEAR.at((t / TURN).fract()),
        );
        how.layer = how.svg.map(|r| [r.x, r.y]);
    }
    strokes(&["M21 12a9 9 0 1 1-6.22-8.56"], 2.5, how, color, scene);
}

/// The check, drawn this far (`stroke-dashoffset` from 25 to 0 on dashes of 25).
fn check(middle: [f64; 2], size: f64, drawn: f64, color: Rgba, scene: &mut Scene) {
    let path: [[f64; 2]; 3] = [[4.5, 12.75], [10.5, 18.75], [19.5, 5.25]];
    let mut left = 25.0 * drawn;
    if left <= 0.0 {
        return;
    }
    let mut points = vec![path[0]];
    for pair in path.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let long = (b[0] - a[0]).hypot(b[1] - a[1]);
        let t = (left / long).min(1.0);
        points.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        left -= long;
        if left <= 0.0 {
            break;
        }
    }
    let (how, k) = (svg(middle, size), size / 24.0);
    let at = how.svg.map_or([0.0; 2], |r| [r.x, r.y]);
    scene.group(how, |s| {
        s.items.push(Item::Stroke {
            points: points
                .iter()
                .map(|p| [0, 1].map(|i| at[i] + p[i] * k))
                .collect(),
            width: 2.5 * k,
            color,
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::PictureId;

    fn text(says: &str) -> Shown {
        let letters = says.chars().enumerate();
        Shown::Text(Words {
            size: [says.len() as f64 * 8.0, 20.0],
            letters: letters
                .map(|(i, _)| (i as PictureId, Rect::new(i as f64 * 8.0, 0.0, 8.0, 20.0)))
                .collect(),
            says: says.to_owned(),
        })
    }

    struct Stage {
        engine: Engine,
        button: GlassActionButton,
        now: f64,
    }

    impl Stage {
        fn new() -> Self {
            let mut button = GlassActionButton::new(1, ActionSize::Medium, text("Save"));
            button.success_label = Some(text("Saved"));
            button.error_label = Some(text("Retry"));
            let mut s = Self {
                engine: Engine::default(),
                button,
                now: 0.0,
            };
            s.run(0.05);
            s
        }
        fn run(&mut self, time: f64) {
            let end = self.now + time;
            while self.now < end {
                self.now += 0.01;
                self.engine.frame_with(self.now, &mut [&mut self.button]);
            }
        }
        fn press(&mut self) -> bool {
            for e in [Event::Down([40.0, 20.0]), Event::Up([40.0, 20.0])] {
                self.button.event(&e, &mut self.engine);
            }
            self.button.started()
        }
    }

    #[test]
    fn the_drop_goes_in_and_comes_out_again() {
        let mut s = Stage::new();
        // Label, both ends, the droplet's own room and the border.
        assert_eq!(s.button.rect().w, 2.0 + 20.0 + 32.0 + 65.0);
        assert!(
            s.press() && !s.press(),
            "one press starts it, and no other while it runs"
        );
        s.run(0.5);
        assert_eq!(s.button.rect().w, 2.0 + 20.0 + 32.0 + 36.0);
        s.button.reset_after = 1.0;
        s.button.finish(true, &mut s.engine);
        s.run(0.5);
        assert_eq!(
            (s.button.state(), s.button.rect().w),
            (ActionState::Success, 2.0 + 20.0 + 40.0 + 36.0)
        );
        s.run(0.6);
        assert_eq!(s.button.state(), ActionState::Idle);
    }

    #[test]
    fn a_failure_is_said_until_the_next_press() {
        let mut s = Stage::new();
        s.press();
        s.button.finish(false, &mut s.engine);
        assert!(s.button.failed() && s.button.shown() == &text("Retry"));
        assert!(s.press() && !s.button.failed());
        // What was running when it was reset says nothing any more, not even to the next run.
        let old = s.button.run();
        s.button.reset();
        s.button.finish(true, &mut s.engine);
        assert_eq!(s.button.state(), ActionState::Idle);
        assert!(s.press());
        s.button.finish_run(old, true, &mut s.engine);
        assert_eq!(s.button.state(), ActionState::Pending);
        s.button.finish_run(s.button.run(), true, &mut s.engine);
        assert_eq!(s.button.state(), ActionState::Success);
    }

    #[test]
    fn the_page_turns_around_the_button_as_it_stands() {
        let mut s = Stage::new();
        s.press();
        s.run(0.1);
        let rest = s.button.rect();
        let call = s.button.turning(Side::Center, 0.0, &s.engine);
        let keep = call.keep.unwrap();
        assert!(
            keep.at.w > rest.w && keep.at.h > rest.h,
            "it is still swollen"
        );
        assert!((call.at[0] - (rest.x + rest.w / 2.0)).abs() < 1.0);
        // Only what the page does not show through is left in front of the ring.
        assert!(call.under.is_none());
        s.button.glass = Glass::tinted(crate::components::button::Colors::new(
            [0.0, 0.0, 0.0, 1.0],
            [1.0; 4],
        ));
        let call = s.button.turning(Side::Center, 0.0, &s.engine);
        assert_eq!(call.under, call.keep);
    }
}
