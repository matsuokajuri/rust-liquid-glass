//! `controls/RangeSlider.tsx`: a track with a pill on it. Held, the pill swells into a clear lens
//! over the track, a little ahead of the finger, and its speed stretches it.

use super::{Component, Event, Key, Tick};
use crate::components::counter::GlassCounter;
use crate::engine::Engine;
use crate::icon::Icon;
use crate::knob::{Canvas, Drawn, Motion, Optics, Shape, WHITE_PILL, laid, pressed, rgb, tokens};
use crate::scene::{Item, Owner, Paint, Rect, Scene, Words, with_alpha};
use crate::spring::{Spring, springs, tune, unit};
use crate::steps::{Nudge, Steps};
use crate::view::Rgb;

// The design units of the kit's first slider, in which its lens was drawn.
const TRACK: f64 = 32.0;
const LENS: [f64; 2] = [245.0, 120.0];
const REST: [f64; 2] = [132.0, 68.0];
const PRESS_LEAD: f64 = 22.0;
/// The smallest `lens_scale`: a held lens as tall as the thumb at rest. Above 1 it would leave the canvas.
const MIN_LENS: f64 = REST[1] / LENS[1];
/// What the canvas has beyond the track: to either side, above its middle and below it.
const MARGIN: [f64; 3] = [80.0, 80.0, 220.0];
/// `gap-4` between an icon and the track, `gap-2` under the label, `px-1` at the ends of its line.
const ICON_GAP: f64 = 16.0;
const LABEL_GAP: f64 = 8.0;
const LABEL_PAD: f64 = 4.0;
/// A line of the label's 13 px text, where no label says otherwise.
const LINE: f64 = 19.5;
/// `max-w-md`.
pub const MAX_WIDTH: f64 = 448.0;

const INK: [Rgb; 2] = [rgb(0x17_17_17), [1.0; 3]];
const MUTED: Rgb = rgb(0x73_73_73);
pub(super) const RING: Rgb = rgb(0x32_91_ff);

/// The track is 8, 12, 18 or 26 px tall, and everything with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    Sm,
    #[default]
    Md,
    Lg,
    Xl,
}

impl Size {
    pub const fn track(self) -> f64 {
        match self {
            Self::Sm => 8.0,
            Self::Md => 12.0,
            Self::Lg => 18.0,
            Self::Xl => 26.0,
        }
    }
}

/// How the glass is made and how it moves (the props of those names).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    /// At rest: 1 is a flat white pill, 0 clear glass. Held, it is always clear glass.
    pub rest_frost: f64,
    /// The size of the held lens: 1 is the full one, 0.57 no taller than the thumb at rest. Its optics shrink with it.
    pub lens_scale: f64,
    pub refraction: f64,
    pub dispersion: f64,
    pub rim: f64,
    pub magnification: f64,
    pub motion_stretch: f64,
    pub motion_smoothing: f64,
    pub press_speed: f64,
    pub press_bounce: f64,
}

impl Default for Feel {
    fn default() -> Self {
        Self {
            rest_frost: 1.0,
            lens_scale: 1.0,
            refraction: 37.0,
            dispersion: 0.12,
            rim: 0.55,
            magnification: 0.0,
            motion_stretch: 3.0,
            motion_smoothing: 30.0,
            press_speed: springs::PRESS.omega,
            press_bounce: 1.0 - springs::PRESS.zeta,
        }
    }
}

impl Feel {
    fn scale(&self) -> f64 {
        if self.lens_scale.is_finite() {
            self.lens_scale.clamp(MIN_LENS, 1.0)
        } else {
            1.0
        }
    }
}

/// What its picture is made of besides its springs: when any of it changes it is drawn again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Look {
    unit: f64,
    /// The track, in px and in design units.
    wide: f64,
    length: f64,
    fraction: f64,
    color: Rgb,
    track: Rgb,
    feel: Feel,
}

#[derive(Clone, Copy, Debug, Default)]
struct Moving {
    look: Look,
    value: Spring,
    press: Spring,
    stretch: f64,
    pressed: bool,
}

/// One pointer at a time. `before`: the value the press found, put back when the press is called off
/// before it has moved the thumb.
#[derive(Clone, Copy, Debug)]
struct Drag {
    from: f64,
    fraction: f64,
    before: f64,
    moved: bool,
}

/// Where its parts are on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    /// The line of the label and the value, without its padding.
    pub line: Option<Rect>,
    pub start_icon: Option<Rect>,
    /// What takes the pointer: as wide as the track, and as tall as the thumb at rest and 8 px more.
    pub track: Rect,
    pub end_icon: Option<Rect>,
}

pub struct RangeSlider {
    /// Its top left on the page, and the width it is given (no more than [`MAX_WIDTH`] is used).
    pub at: [f64; 2],
    pub width: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// Above the track, at its start, in 13 px medium.
    pub label: Option<Words>,
    /// Whether the line has the value at its end. It is [`RangeSlider::counter`] that shows it; without one only its
    /// place is kept.
    pub show_value: bool,
    /// The value in rolling digits, in 13 px medium: `GlassCounter::new(glyphs, value, &spelled(value), true)`.
    pub counter: Option<GlassCounter>,
    pub dark: bool,
    /// `--glass-surface`: what it stands on, where that is not the page.
    pub surface: Option<Rgb>,
    /// The filled part of the track (the kit's blue).
    pub color: Option<Rgb>,
    pub size: Size,
    pub start_icon: Option<Icon>,
    pub end_icon: Option<Icon>,
    pub feel: Feel,
    value: f64,
    changed: Option<f64>,
    focused: bool,
    ring: bool,
    motion: Moving,
    drag: Option<Drag>,
    canvas: Canvas,
}

impl Default for RangeSlider {
    fn default() -> Self {
        Self::new([0.0; 2], MAX_WIDTH, 50.0)
    }
}

impl RangeSlider {
    pub fn new(at: [f64; 2], width: f64, value: f64) -> Self {
        let mut slider = Self {
            at,
            width,
            min: 0.0,
            max: 100.0,
            step: 1.0,
            label: None,
            show_value: true,
            counter: None,
            dark: false,
            surface: None,
            color: None,
            size: Size::Md,
            start_icon: None,
            end_icon: None,
            feel: Feel::default(),
            value,
            changed: None,
            focused: false,
            ring: false,
            motion: Moving::default(),
            drag: None,
            canvas: Canvas::default(),
        };
        slider.motion.value = Spring::at(slider.fraction());
        slider
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    /// Where the top left of the rolling value is.
    pub fn counter_at(&self) -> Option<[f64; 2]> {
        let line = self.places().line?;
        let [w, h] = self.counter.as_ref().filter(|_| self.show_value)?.size();
        Some([line.x + line.w - w, line.y + (line.h - h) / 2.0])
    }

    /// The counter is told of a value it does not show yet.
    fn count(&mut self, now: f64) {
        if let Some(counter) = &mut self.counter {
            counter.set(self.value, &spelled(self.value), now);
        }
    }

    /// The value from outside (the `value` prop): the thumb travels there.
    pub fn set_value(&mut self, value: f64) {
        self.value = value;
    }

    /// The same, already there: for a slider nobody has seen yet.
    pub fn start_at(&mut self, value: f64) {
        self.value = value;
        self.motion.value = Spring::at(self.fraction());
    }

    /// The value the user has set since this was last asked (`onChange`).
    pub fn take_change(&mut self) -> Option<f64> {
        self.changed.take()
    }

    /// The focus has come to it. `ring`: from the keyboard, so that it is shown.
    pub fn focus(&mut self, ring: bool) {
        (self.focused, self.ring) = (true, ring);
    }

    pub fn blur(&mut self) {
        (self.focused, self.ring) = (false, false);
        self.canvas.blur();
    }

    /// The press is called off (`pointercancel`): the value goes back if the thumb has not been moved yet.
    pub fn cancel(&mut self) {
        if let Some(drag) = self.drag.take()
            && !drag.moved
        {
            self.change(drag.before);
        }
        self.motion.pressed = false;
    }

    fn steps(&self) -> Steps {
        Steps {
            min: self.min,
            max: self.max,
            step: self.step,
            large: (self.max - self.min) / 10.0,
        }
    }

    fn fraction(&self) -> f64 {
        if self.max > self.min {
            unit((self.value - self.min) / (self.max - self.min))
        } else {
            0.0
        }
    }

    fn change(&mut self, to: f64) {
        if to != self.value {
            self.value = to;
            self.changed = Some(to);
        }
    }

    pub fn places(&self) -> Places {
        let u = self.size.track() / TRACK;
        let [x, y] = self.at;
        let width = self.width.clamp(0.0, MAX_WIDTH);
        let line = (self.label.is_some() || self.show_value).then(|| {
            let tall = self.label.as_ref().map_or(LINE, |l| l.size[1]);
            Rect::new(x + LABEL_PAD, y, (width - 2.0 * LABEL_PAD).max(0.0), tall)
        });
        let top = line.map_or(y, |l| l.y + l.h + LABEL_GAP);
        let tall = laid(REST[1] * u + 8.0);
        let side = (self.size.track() + 4.0).max(14.0);
        let icon = |x: f64| Rect::new(x, top + (tall - side) / 2.0, side, side);
        let before = self.start_icon.map_or(0.0, |_| side + ICON_GAP);
        let after = self.end_icon.map_or(0.0, |_| side + ICON_GAP);
        Places {
            line,
            start_icon: self.start_icon.map(|_| icon(x)),
            track: Rect::new(x + before, top, (width - before - after).max(0.0), tall),
            end_icon: self.end_icon.map(|_| icon(x + width - side)),
        }
    }

    fn look(&self, track: &Rect) -> Look {
        let unit = self.size.track() / TRACK;
        // `offsetWidth`, in whole px.
        let wide = track.w.round();
        let theme = tokens(self.dark);
        Look {
            unit,
            wide,
            length: (wide / unit).max(1.0),
            fraction: self.fraction(),
            color: self.color.unwrap_or(theme.accent),
            track: theme.track,
            feel: self.feel,
        }
    }

    fn scrub(&mut self, fraction: f64) {
        let to = self.min + unit(fraction) * (self.max - self.min);
        self.change(self.steps().nearest(to));
    }

    fn down(&mut self, at: [f64; 2]) {
        let track = self.places().track;
        if self.drag.is_some() || !inside(&track, track.h / 2.0, at) {
            return;
        }
        self.motion.pressed = true;
        let look = self.look(&track);
        let x = at[0] - track.x;
        let glass = self.motion.glass(&look);
        let before = self.value;
        // A press on the glass holds it where it is; one beside it brings the thumb there.
        let mut fraction = look.fraction;
        if (x / look.unit - (glass.x - MARGIN[0])).abs() > glass.hx + 8.0 {
            fraction = x / look.wide;
            self.scrub(fraction);
        }
        self.drag = Some(Drag {
            from: x,
            fraction,
            before,
            moved: false,
        });
    }

    fn drag_to(&mut self, at: [f64; 2]) {
        let track = self.places().track;
        let Some(drag) = &mut self.drag else { return };
        let gone = at[0] - track.x - drag.from;
        drag.moved |= gone.abs() > 3.0;
        let to = drag.fraction + gone / track.w.round();
        self.scrub(to);
    }

    fn key(&mut self, key: Key, shift: bool) -> bool {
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
        self.change(self.steps().nudged(self.value, by));
        true
    }

    /// The glass of the last frame ([`Canvas::uniforms`]).
    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }
}

impl Moving {
    fn glass(&self, look: &Look) -> Shape {
        let feel = &look.feel;
        let k = feel.scale();
        let full = Optics {
            refraction: feel.refraction,
            dispersion: feel.dispersion,
            rim: feel.rim,
            magnification: feel.magnification,
            ..Optics::default()
        };
        // (At 1 nothing is scaled: the numbers stay the ones they are to the last bit.)
        let (held, optics) = if k == 1.0 {
            (LENS, full)
        } else {
            (LENS.map(|v| v * k), full.scaled(k))
        };
        let lens = pressed(self.press.x, REST, held, feel.rest_frost, &optics);
        let pc = unit(self.press.x);
        let inset = lens.hx * (1.0 - 0.44 * pc);
        let x = (self.value.x * look.length - PRESS_LEAD * k * pc)
            .max(inset)
            .min(look.length - inset);
        Shape {
            x: MARGIN[0] + x,
            y: MARGIN[1],
            stretch: [1.0 + self.stretch.abs(), 1.0 - self.stretch.abs() * 0.45],
            shift: self.stretch * -60.0,
            frosted: Some(WHITE_PILL),
            ..lens
        }
    }
}

impl Motion for Moving {
    fn step(&mut self, dt: f64, still: bool) -> bool {
        let look = self.look;
        let down = f64::from(u8::from(self.pressed));
        if still {
            *self = Self {
                value: Spring::at(look.fraction),
                press: Spring::at(down),
                stretch: 0.0,
                ..*self
            };
            return false;
        }
        let feel = &look.feel;
        let a = self.value.step(
            look.fraction,
            tune(feel.motion_smoothing.max(0.01), 1.0),
            dt,
        );
        // Squash and stretch with its speed along the track.
        let speed = self.value.v * look.length;
        let to = (speed * 3e-5 * feel.motion_stretch).clamp(-0.04, 0.04);
        self.stretch += (to - self.stretch) * (dt * 18.0).min(1.0);
        let zeta = (1.0 - feel.press_bounce).clamp(0.05, 1.0);
        let b = self
            .press
            .step(down, tune(feel.press_speed.max(0.01), zeta), dt);
        a || b || self.stretch.abs() > 1e-4
    }

    fn draw(&self) -> Drawn {
        let look = &self.look;
        let u = look.unit;
        let back = track(
            Rect::new(
                MARGIN[0] * u,
                (MARGIN[1] - TRACK / 2.0) * u,
                look.wide,
                TRACK * u,
            ),
            (MARGIN[0] + self.value.x * look.length) * u,
            look.track,
            look.color,
            1.0,
        );
        (self.glass(look), back)
    }
}

/// A value as the slider writes it: `Intl.NumberFormat("en", { maximumFractionDigits: 20 })`.
pub fn spelled(value: f64) -> String {
    let text = format!("{}", value.abs());
    let (whole, rest) = text.split_at(text.find('.').unwrap_or(text.len()));
    let mut out = String::from(if value < 0.0 { "-" } else { "" });
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) && value.is_finite() {
            out.push(',');
        }
        out.push(c);
    }
    out + rest
}

/// The track and its fill, which ends at `end` but is never shorter than it is tall (`drawTrack`).
pub(super) fn track(at: Rect, end: f64, color: Rgb, fill: Rgb, opacity: f64) -> Vec<Item> {
    let round = |r: &Rect| [(r.h / 2.0).min(r.w / 2.0).max(0.0); 4];
    let mut out = vec![Item::Fill(
        at,
        round(&at),
        Paint::Flat(with_alpha(color, 1.0)),
    )];
    if end > at.x && opacity > 0.0 {
        let filled = Rect {
            w: (at.x + at.h).max(end) - at.x,
            ..at
        };
        out.push(Item::Fill(
            filled,
            round(&filled),
            Paint::Flat(with_alpha(fill, opacity)),
        ));
    }
    out
}

/// Whether a place is in a box with round corners: the browser gives the corners' outside to what is behind.
pub(super) fn inside(at: &Rect, radius: f64, p: [f64; 2]) -> bool {
    if !at.has(p) {
        return false;
    }
    let r = radius.min(at.w / 2.0).min(at.h / 2.0);
    let past = |v: f64, from: f64, long: f64| (from + r - v).max(v - (from + long - r)).max(0.0);
    past(p[0], at.x, at.w).hypot(past(p[1], at.y, at.h)) <= r || r <= 0.0
}

/// `:focus-visible`: an outline of 2 px, this far from the box.
pub(super) fn ring(at: &Rect, radius: f64, off: f64, scene: &mut Scene) {
    let around = at.grown(off + 2.0);
    // (That of a pill is one too, also where the box put on whole px is a little taller.)
    let radius = if radius < at.w.min(at.h) / 2.0 {
        radius + off + 2.0
    } else {
        around.w.min(around.h)
    };
    // (dom-snapshot.ts paints no outlines: no glass has one in its picture of the page.)
    scene.within(Owner::Skip, |scene| {
        scene.line(around, radius, 2.0, with_alpha(RING, 1.0));
    });
}

pub(super) const fn ink(dark: bool) -> [f64; 4] {
    with_alpha(INK[dark as usize], 1.0)
}

pub(super) const fn muted() -> [f64; 4] {
    with_alpha(MUTED, 1.0)
}

impl Component for RangeSlider {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        let was = (self.value, self.ring);
        let mut wanted = !matches!(event, Event::Wheel(..) | Event::Text(_) | Event::Key { .. });
        self.canvas.event(event, self.focused, &mut engine.knobs);
        match event {
            Event::Down(at) => self.down(*at),
            Event::Move(at) => self.drag_to(*at),
            Event::Up(_) => (self.drag, self.motion.pressed) = (None, false),
            Event::Key { key, down, shift } if self.focused => {
                wanted = matches!(key, Key::Space | Key::Enter);
                if *down {
                    // A key shows the focus that a press had left unsaid.
                    self.ring = true;
                    wanted |= self.key(*key, *shift);
                }
            }
            _ => {}
        }
        self.count(engine.clock);
        wanted || was != (self.value, self.ring)
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let area = self.places().track;
        let look = self.look(&area);
        let u = look.unit;
        self.canvas.place(
            Rect::new(
                area.x - laid(MARGIN[0] * u),
                area.y + laid(area.h / 2.0 - MARGIN[1] * u),
                look.wide + MARGIN[0] * 2.0 * u,
                (MARGIN[1] + MARGIN[2]) * u,
            ),
            u,
        );
        self.canvas.theme(self.dark, self.surface);
        if self.motion.look != look {
            self.motion.look = look;
            self.canvas.invalidate();
        }
        // (A value from outside: it was there when the last frame had been shown.)
        self.count(tick.now - tick.dt);
        let rolling = self.counter.as_mut().is_some_and(|c| c.step(tick));
        let over = self.drag.is_some();
        rolling
            | self
                .canvas
                .frame(&mut engine.knobs, tick, engine.dpr, over, &mut self.motion)
    }

    fn paint(&self, _engine: &Engine, scene: &mut Scene) {
        let places = self.places();
        if let (Some(label), Some(line)) = (&self.label, places.line) {
            label.paint(
                [line.x, line.y + (line.h - label.size[1]) / 2.0],
                ink(self.dark),
                scene,
            );
        }
        if let (Some(counter), Some(at)) = (&self.counter, self.counter_at()) {
            counter.paint(at, muted(), scene);
        }
        if self.ring {
            ring(&places.track, places.track.h / 2.0, 4.0, scene);
        }
        scene.items.push(self.canvas.small());
        // (`z-10`: over the shadow of the lens.)
        for (icon, at) in [
            (self.start_icon, places.start_icon),
            (self.end_icon, places.end_icon),
        ] {
            if let (Some(icon), Some(at)) = (icon, at) {
                icon.paint([at.x, at.y], at.w, 2.0, muted(), scene);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(slider: &mut RangeSlider, engine: &mut Engine, from: f64, frames: usize) -> f64 {
        let mut now = from;
        for _ in 0..frames {
            now += 1.0 / 60.0;
            engine.frame_with(now, &mut [&mut *slider]);
        }
        now
    }

    fn slider() -> (RangeSlider, Engine) {
        let mut s = RangeSlider::new([100.0, 100.0], 400.0, 50.0);
        let mut e = Engine::default();
        e.dpr = 2.0;
        run(&mut s, &mut e, 0.0, 2);
        (s, e)
    }

    #[test]
    fn a_press_on_the_glass_leaves_the_value_and_one_beside_it_does_not() {
        let (mut s, mut e) = slider();
        let y = s.places().track.middle()[1];
        s.event(&Event::Down([310.0, y]), &mut e);
        assert_eq!(
            s.take_change(),
            None,
            "10 px from the middle is still on the thumb"
        );
        s.event(&Event::Move([350.0, y]), &mut e);
        assert_eq!(
            s.take_change(),
            Some(60.0),
            "it is dragged by as much as the finger went"
        );
        s.event(&Event::Up([350.0, y]), &mut e);
        run(&mut s, &mut e, 1.0, 90);
        s.event(&Event::Down([140.0, y]), &mut e);
        assert_eq!(s.take_change(), Some(10.0));
        s.cancel();
        assert_eq!(
            s.take_change(),
            Some(60.0),
            "a press called off before it moved"
        );
    }

    #[test]
    fn a_second_press_changes_nothing() {
        let (mut s, mut e) = slider();
        let y = s.places().track.middle()[1];
        s.event(&Event::Down([300.0, y]), &mut e);
        s.event(&Event::Down([140.0, y]), &mut e);
        assert_eq!(s.value(), 50.0);
    }

    #[test]
    fn keys_need_the_focus() {
        let (mut s, mut e) = slider();
        let press = |key, shift| Event::Key {
            key,
            down: true,
            shift,
        };
        s.event(&press(Key::Right, false), &mut e);
        assert_eq!(s.value(), 50.0);
        s.focus(true);
        for (key, shift, want) in [
            (Key::Right, false, 51.0),
            (Key::Down, false, 50.0),
            (Key::Right, true, 60.0),
            (Key::PageDown, false, 50.0),
            (Key::End, false, 100.0),
            (Key::Home, false, 0.0),
        ] {
            s.event(&press(key, shift), &mut e);
            assert_eq!(s.value(), want, "{key:?}");
        }
    }

    /// Under reduced motion the lens does not open for a press, but the thumb is at its value at once.
    #[test]
    fn without_motion_the_thumb_is_where_the_value_is() {
        let (mut s, mut e) = slider();
        e.still = true;
        s.set_value(80.0);
        run(&mut s, &mut e, 1.0, 1);
        assert_eq!(s.motion.value, Spring::at(0.8));
    }

    #[test]
    fn a_slider_of_nothing_draws() {
        let mut e = Engine::default();
        for (width, min, max, step) in [
            (0.0, 0.0, 0.0, 0.0),
            (-5.0, 10.0, 0.0, -1.0),
            (300.0, f64::NAN, 1.0, 1.0),
        ] {
            let mut s = RangeSlider {
                min,
                max,
                step,
                ..RangeSlider::new([0.0; 2], width, 5.0)
            };
            s.event(&Event::Down([0.0, 30.0]), &mut e);
            s.event(&Event::Move([20.0, 30.0]), &mut e);
            run(&mut s, &mut e, 0.0, 3);
            s.paint(&e, &mut Scene::default());
        }
    }

    #[test]
    fn values_are_written_in_groups_of_three() {
        let all = [0.0, 40.0, -7.5, 1234.0, 1_234_567.25, 0.30000000000000004];
        let want = [
            "0",
            "40",
            "-7.5",
            "1,234",
            "1,234,567.25",
            "0.30000000000000004",
        ];
        assert_eq!(all.map(spelled), want);
    }

    #[test]
    fn the_counter_follows_the_value() {
        use crate::components::counter::Glyphs;
        let (mut s, mut e) = slider();
        let glyphs = Glyphs {
            em: 13.0,
            column: 8.0,
            ..Glyphs::default()
        };
        s.counter = Some(GlassCounter::new(glyphs, 50.0, "50", true));
        s.set_value(61.0);
        assert!(e.frame_with(1.0, &mut [&mut s]));
        assert_eq!(s.counter.as_ref().map(GlassCounter::text), Some("61"));
        let line = s.places().line.unwrap_or_default();
        assert_eq!(s.counter_at().map(|[x, _]| x), Some(line.x + line.w - 16.0));
    }

    #[test]
    fn corners_are_outside() {
        let r = Rect::new(0.0, 0.0, 100.0, 20.0);
        assert!(inside(&r, 10.0, [50.0, 1.0]) && inside(&r, 10.0, [1.0, 10.0]));
        assert!(!inside(&r, 10.0, [1.0, 1.0]) && !inside(&r, 10.0, [99.0, 19.0]));
    }
}
