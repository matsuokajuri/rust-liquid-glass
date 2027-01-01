//! `controls/Switch.tsx`: a pill of glass in a track. It swells while it is held and while it
//! crosses; a flick throws it, and letting go short of the middle brings it back.

use super::range_slider::{ink, inside, muted, ring, track};
use super::{Component, Event, Key, Tick};
use crate::engine::Engine;
use crate::knob::{Canvas, Drawn, Motion, Optics, Shape, WHITE_PILL, laid, pressed, tokens};
use crate::scene::{Group, Rect, Scene, Words};
use crate::spring::{Spring, springs, tune, unit};
use crate::view::Rgb;

// Design units: the track, the knob in it, the canvas around it (to either side, above, below).
const TRACK: [f64; 2] = [137.0, 60.0];
const KNOB: [f64; 2] = [81.0, 51.0];
const PAD: f64 = (TRACK[1] - KNOB[1]) / 2.0;
const TRAVEL: f64 = TRACK[0] - KNOB[0] - PAD * 2.0;
const MARGIN: [f64; 3] = [60.0, 50.0, 130.0];
/// Let go at this many px per ms or more, over the last so many ms, it goes the way it was thrown.
const FLICK_SPEED: f64 = 0.11;
const FLICK_WINDOW: f64 = 0.08;
/// `gap-3`.
const GAP: f64 = 12.0;

/// 22, 28 or 36 px tall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    Sm,
    #[default]
    Md,
    Lg,
}

impl Size {
    pub const fn height(self) -> f64 {
        match self {
            Self::Sm => 22.0,
            Self::Md => 28.0,
            Self::Lg => 36.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Look {
    unit: f64,
    on: bool,
    color: Rgb,
    track: Rgb,
    lens_scale: f64,
    refraction: f64,
    bounce: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Moving {
    look: Look,
    at: Spring,
    press: Spring,
    pressed: bool,
    dragged: Option<f64>,
}

#[derive(Clone, Debug)]
struct Drag {
    from: f64,
    start: f64,
    moved: bool,
    /// Where it has been lately, and when (seconds).
    trail: Vec<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    pub track: Rect,
    /// The label and the description under it: a press on them counts as one on the switch.
    pub text: Option<Rect>,
    /// All of it.
    pub whole: Rect,
}

pub struct Switch {
    pub at: [f64; 2],
    /// 13 px medium.
    pub label: Option<Words>,
    /// 12 px, under the label; shown only with one.
    pub description: Option<Words>,
    /// The label stands before the switch.
    pub label_first: bool,
    pub dark: bool,
    pub surface: Option<Rgb>,
    /// The track while it is on (the kit's blue).
    pub color: Option<Rgb>,
    pub size: Size,
    pub disabled: bool,
    /// How much larger the knob is while it is held.
    pub lens_scale: f64,
    pub refraction: f64,
    pub knob_bounce: f64,
    on: bool,
    changed: Option<bool>,
    focused: bool,
    ring: bool,
    /// Space is down on it, or the label is pressed: letting go flips it.
    armed: bool,
    armed_label: bool,
    motion: Moving,
    drag: Option<Drag>,
    canvas: Canvas,
}

impl Default for Switch {
    fn default() -> Self {
        Self::new([0.0; 2], false)
    }
}

impl Switch {
    pub fn new(at: [f64; 2], on: bool) -> Self {
        Self {
            at,
            label: None,
            description: None,
            label_first: false,
            dark: false,
            surface: None,
            color: None,
            size: Size::Md,
            disabled: false,
            lens_scale: 1.55,
            refraction: 26.0,
            knob_bounce: 0.3,
            on,
            changed: None,
            focused: false,
            ring: false,
            armed: false,
            armed_label: false,
            motion: Moving {
                at: Spring::at(f64::from(u8::from(on))),
                ..Moving::default()
            },
            drag: None,
            canvas: Canvas::default(),
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// From outside (the `checked` prop): the knob travels there.
    pub fn set(&mut self, on: bool) {
        self.on = on;
    }

    /// What the user has turned it to since this was last asked (`onChange`).
    pub fn take_change(&mut self) -> Option<bool> {
        self.changed.take()
    }

    pub fn focus(&mut self, ring: bool) {
        if !self.disabled {
            (self.focused, self.ring) = (true, ring);
        }
    }

    pub fn blur(&mut self) {
        (self.focused, self.ring, self.armed) = (false, false, false);
        self.canvas.blur();
    }

    /// The press is called off (`pointercancel`): the knob goes back.
    pub fn cancel(&mut self) {
        (self.drag, self.armed_label) = (None, false);
        (self.motion.pressed, self.motion.dragged) = (false, None);
    }

    pub fn places(&self) -> Places {
        let u = self.size.height() / TRACK[1];
        let [w, h] = TRACK.map(|v| laid(v * u));
        let [x, y] = self.at;
        let Some(label) = &self.label else {
            let track = Rect::new(x, y, w, h);
            return Places {
                track,
                text: None,
                whole: track,
            };
        };
        let under = self.description.as_ref().map_or([0.0; 2], |d| d.size);
        let text = [label.size[0].max(under[0]), label.size[1] + under[1]];
        let tall = h.max(text[1]);
        let (track, words) = if self.label_first {
            (x + text[0] + GAP, x)
        } else {
            (x, x + w + GAP)
        };
        Places {
            track: Rect::new(track, y + (tall - h) / 2.0, w, h),
            text: Some(Rect::new(
                words,
                y + (tall - text[1]) / 2.0,
                text[0],
                text[1],
            )),
            whole: Rect::new(x, y, w + GAP + text[0], tall),
        }
    }

    fn turn(&mut self, on: bool) {
        if on != self.on {
            self.on = on;
            self.changed = Some(on);
        }
    }

    fn down(&mut self, at: [f64; 2], now: f64) {
        let places = self.places();
        if self.disabled || self.drag.is_some() {
            return;
        }
        if inside(&places.track, places.track.h / 2.0, at) {
            self.motion.pressed = true;
            let x = at[0] - places.track.x;
            self.drag = Some(Drag {
                from: x,
                start: f64::from(u8::from(self.on)),
                moved: false,
                trail: vec![(x, now)],
            });
            (self.focused, self.ring) = (true, false);
        } else if places.text.is_some_and(|r| inside(&r, 0.0, at)) {
            self.armed_label = true;
            (self.focused, self.ring) = (true, false);
        } else if self.focused {
            self.blur();
        }
    }

    fn drag_to(&mut self, at: [f64; 2], now: f64) {
        let Places { track, .. } = self.places();
        let unit_px = track.h / TRACK[1];
        let Some(drag) = &mut self.drag else { return };
        let x = at[0] - track.x;
        drag.trail.push((x, now));
        while drag.trail.len() > 2 && now - drag.trail[0].1 > FLICK_WINDOW {
            drag.trail.remove(0);
        }
        let gone = x - drag.from;
        if drag.moved || gone.abs() >= 3.0 {
            drag.moved = true;
            self.motion.dragged = Some(unit(drag.start + gone / (TRAVEL * unit_px)));
        }
    }

    fn up(&mut self, at: [f64; 2], now: f64) {
        let places = self.places();
        if std::mem::take(&mut self.armed_label)
            && places.text.is_some_and(|r| inside(&r, 0.0, at))
            && !self.disabled
        {
            self.turn(!self.on);
        }
        self.motion.pressed = false;
        let dragged = self.motion.dragged.take();
        let Some(drag) = self.drag.take() else { return };
        if self.disabled {
            return;
        }
        let (from, when) = drag.trail[0];
        let span = now - when;
        let speed = if span > 0.0 && span <= FLICK_WINDOW * 2.0 {
            (at[0] - places.track.x - from) / (span * 1000.0)
        } else {
            0.0
        };
        let on = if !drag.moved {
            !self.on
        } else if speed.abs() >= FLICK_SPEED {
            speed > 0.0
        } else {
            dragged.unwrap_or(0.0) > 0.5
        };
        self.turn(on);
    }

    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }
}

impl Motion for Moving {
    fn step(&mut self, dt: f64, still: bool) -> bool {
        let look = self.look;
        let to = self.dragged.unwrap_or(f64::from(u8::from(look.on)));
        if still {
            self.at = Spring::at(to);
            self.press = Spring::at(f64::from(u8::from(self.pressed)));
            return false;
        }
        // It swells while it crosses too, whoever turned it.
        let crossing = self.dragged.is_none() && (self.at.x - to).abs() > 0.08;
        let by = if self.dragged.is_none() {
            tune(15.0, 1.0 - look.bounce)
        } else {
            tune(40.0, 1.0)
        };
        let a = self.at.step(to, by, dt);
        let open = f64::from(u8::from(self.pressed || crossing));
        let b = self.press.step(open, springs::PRESS, dt);
        a || b
    }

    fn draw(&self) -> Drawn {
        let look = &self.look;
        let u = look.unit;
        let back = track(
            Rect::new(MARGIN[0] * u, MARGIN[1] * u, TRACK[0] * u, TRACK[1] * u),
            (MARGIN[0] + TRACK[0]) * u,
            look.track,
            look.color,
            unit(self.at.x),
        );
        let optics = Optics {
            refraction: look.refraction,
            corner: 999.0,
            ..Optics::default().scaled((KNOB[1] * look.lens_scale) / 120.0)
        };
        let held = KNOB.map(|v| v * look.lens_scale);
        let glass = Shape {
            x: MARGIN[0] + PAD + KNOB[0] / 2.0 + self.at.x * TRAVEL,
            y: MARGIN[1] + TRACK[1] / 2.0,
            frosted: Some(WHITE_PILL),
            ..pressed(self.press.x, KNOB, held, 1.0, &optics)
        };
        (glass, back)
    }
}

impl Component for Switch {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        let was = (self.on, self.ring);
        let mut wanted = !matches!(event, Event::Wheel(..) | Event::Text(_) | Event::Key { .. });
        self.canvas.disabled = self.disabled;
        self.canvas.event(event, self.focused, &mut engine.knobs);
        match event {
            Event::Down(at) => self.down(*at, engine.clock),
            Event::Move(at) => self.drag_to(*at, engine.clock),
            Event::Up(at) => self.up(*at, engine.clock),
            // (Enter is the form's: it does not turn a switch.)
            Event::Key { key, down, .. } if self.focused && !self.disabled => {
                wanted = matches!(key, Key::Space | Key::Enter);
                self.ring |= *down;
                if *key == Key::Space {
                    if *down {
                        self.armed = true;
                    } else if std::mem::take(&mut self.armed) {
                        self.turn(!self.on);
                    }
                }
            }
            _ => {}
        }
        wanted || was != (self.on, self.ring)
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let at = self.places().track;
        let u = self.size.height() / TRACK[1];
        let theme = tokens(self.dark);
        let look = Look {
            unit: u,
            on: self.on,
            color: self.color.unwrap_or(theme.accent),
            track: theme.track,
            lens_scale: self.lens_scale,
            refraction: self.refraction,
            bounce: self.knob_bounce,
        };
        self.canvas.place(
            Rect::new(
                at.x - laid(MARGIN[0] * u),
                at.y - laid(MARGIN[1] * u),
                (TRACK[0] + MARGIN[0] * 2.0) * u,
                (TRACK[1] + MARGIN[1] + MARGIN[2]) * u,
            ),
            u,
        );
        self.canvas.theme(self.dark, self.surface);
        self.canvas.disabled = self.disabled;
        if self.motion.look != look {
            self.motion.look = look;
            self.canvas.invalidate();
        }
        let over = self.drag.is_some();
        self.canvas
            .frame(&mut engine.knobs, tick, engine.dpr, over, &mut self.motion)
    }

    fn paint(&self, _engine: &Engine, scene: &mut Scene) {
        let places = self.places();
        let opacity = if self.disabled { 0.4 } else { 1.0 };
        scene.group(
            Group {
                opacity,
                ..Group::default()
            },
            |s| {
                if self.ring {
                    ring(&places.track, places.track.h / 2.0, 2.0, s);
                }
                s.items.push(self.canvas.small());
            },
        );
        if let (Some(label), Some(text)) = (&self.label, places.text) {
            label.paint([text.x, text.y], ink(self.dark), scene);
            if let Some(more) = &self.description {
                more.paint([text.x, text.y + label.size[1]], muted(), scene);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &Switch, x: f64) -> [f64; 2] {
        let t = s.places().track;
        [t.x + x, t.middle()[1]]
    }

    fn drag(from: f64, to: f64, seconds: f64) -> Switch {
        let (mut s, mut e) = (Switch::new([0.0; 2], false), Engine::default());
        s.event(&Event::Down(at(&s, from)), &mut e);
        e.clock = seconds;
        s.event(&Event::Move(at(&s, to)), &mut e);
        s.event(&Event::Up(at(&s, to)), &mut e);
        s
    }

    #[test]
    fn a_press_flips_it() {
        let mut s = drag(20.0, 20.0, 0.05);
        assert!(s.is_on());
        assert_eq!(s.take_change(), Some(true));
        assert_eq!(s.take_change(), None);
    }

    #[test]
    fn a_slow_drag_is_told_by_the_middle_and_a_flick_by_its_speed() {
        // 47 units of 28/60 px: the way across is 21.9 px.
        assert!(!drag(15.0, 23.0, 0.5).is_on(), "not half of the way");
        assert!(drag(15.0, 29.0, 0.5).is_on());
        assert!(drag(15.0, 23.0, 0.05).is_on(), "0.16 px per ms");
    }

    #[test]
    fn space_flips_it_as_it_is_let_go_and_enter_never_does() {
        let (mut s, mut e) = (Switch::new([0.0; 2], false), Engine::default());
        let key = |key, down| Event::Key {
            key,
            down,
            shift: false,
        };
        s.event(&key(Key::Space, true), &mut e);
        s.event(&key(Key::Space, false), &mut e);
        assert!(!s.is_on(), "the focus is not on it");
        s.focus(true);
        s.event(&key(Key::Space, true), &mut e);
        assert!(!s.is_on());
        s.event(&key(Key::Space, false), &mut e);
        assert!(s.is_on());
        s.event(&key(Key::Enter, true), &mut e);
        s.event(&key(Key::Enter, false), &mut e);
        assert!(s.is_on());
    }

    #[test]
    fn a_press_on_the_label_counts_and_a_disabled_one_does_not() {
        let mut e = Engine::default();
        for (disabled, want) in [(false, true), (true, false)] {
            let mut s = Switch {
                label: Some(Words {
                    size: [80.0, 19.5],
                    ..Words::default()
                }),
                disabled,
                ..Switch::new([0.0; 2], false)
            };
            let p = s.places().text.unwrap().middle();
            s.event(&Event::Down(p), &mut e);
            s.event(&Event::Up(p), &mut e);
            assert_eq!(s.is_on(), want);
        }
    }
}
