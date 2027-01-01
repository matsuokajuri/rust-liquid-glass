//! `controls/Checkbox.tsx`: a cap of clear glass over a recessed box. The box fills and the check
//! draws itself in beneath the glass, which bends both, at rest too.

use super::range_slider::{ink, inside, muted, ring};
use super::{Component, Event, Key, Tick};
use crate::engine::Engine;
use crate::knob::{Canvas, Drawn, Motion, Optics, Shape, laid, pressed, tokens};
use crate::path;
use crate::scene::{Group, Item, Paint, Rect, Rgba, Scene, Words, with_alpha};
use crate::spring::{Spring, springs, tune, unit};
use crate::view::Rgb;

// Design units: the box is 100 of them, the glass over it a little larger.
const BOX: f64 = 100.0;
const MARGIN: [f64; 3] = [40.0, 40.0, 120.0];
const CAP: f64 = 1.2;
/// How much of its bend the glass keeps at rest, so that it always reads as glass.
const REST_BEND: f64 = 0.55;
/// The check, about the middle of the box and in shares of its side.
const CHECK: [[f64; 2]; 3] = [[-0.27, 0.02], [-0.08, 0.2], [0.29, -0.2]];
const CHECK_WIDTH: f64 = 0.13;
/// `gap-3`.
const GAP: f64 = 12.0;

/// 18, 22 or 28 px a side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    Sm,
    #[default]
    Md,
    Lg,
}

impl Size {
    pub const fn side(self) -> f64 {
        match self {
            Self::Sm => 18.0,
            Self::Md => 22.0,
            Self::Lg => 28.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shaped {
    #[default]
    Rounded,
    Circle,
}

impl Shaped {
    /// Of the box, in design units.
    const fn radius(self) -> f64 {
        match self {
            Self::Rounded => 30.0,
            Self::Circle => BOX / 2.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Look {
    side: f64,
    radius: f64,
    on: bool,
    color: Rgb,
    well: Rgba,
    swell: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Moving {
    look: Look,
    fill: Spring,
    press: Spring,
    pressed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    pub square: Rect,
    /// The label and the description under it: a press on them counts as one on the box.
    pub text: Option<Rect>,
    /// All of it.
    pub whole: Rect,
}

pub struct Checkbox {
    pub at: [f64; 2],
    /// 13 px medium on lines of 20 px (`leading-5`).
    pub label: Option<Words>,
    /// 12 px, under the label; shown only with one.
    pub description: Option<Words>,
    pub dark: bool,
    pub surface: Option<Rgb>,
    /// The box while it is checked (the kit's blue).
    pub color: Option<Rgb>,
    pub shape: Shaped,
    pub size: Size,
    pub disabled: bool,
    /// How much larger the glass is while it is held.
    pub swell: f64,
    on: bool,
    changed: Option<bool>,
    focused: bool,
    ring: bool,
    /// What is pressed and will flip it when it is let go: the box, the label, Space.
    armed: [bool; 3],
    /// The pointer is over the box.
    over: bool,
    motion: Moving,
    canvas: Canvas,
}

impl Default for Checkbox {
    fn default() -> Self {
        Self::new([0.0; 2], true)
    }
}

impl Checkbox {
    pub fn new(at: [f64; 2], on: bool) -> Self {
        Self {
            at,
            label: None,
            description: None,
            dark: false,
            surface: None,
            color: None,
            shape: Shaped::Rounded,
            size: Size::Md,
            disabled: false,
            swell: 1.18,
            on,
            changed: None,
            focused: false,
            ring: false,
            armed: [false; 3],
            over: false,
            motion: Moving {
                fill: Spring::at(f64::from(u8::from(on))),
                ..Moving::default()
            },
            canvas: Canvas::default(),
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// From outside (the `checked` prop): the check draws itself in, or out.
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
        (self.focused, self.ring, self.armed[2]) = (false, false, false);
        self.canvas.blur();
    }

    /// The press is called off (`pointercancel`).
    pub fn cancel(&mut self) {
        (self.motion.pressed, self.armed) = (false, [false; 3]);
    }

    pub fn places(&self) -> Places {
        let side = self.size.side();
        let [x, y] = self.at;
        let square = Rect::new(x, y, side, side);
        let Some(label) = &self.label else {
            return Places {
                square,
                text: None,
                whole: square,
            };
        };
        let under = self.description.as_ref().map_or([0.0; 2], |d| d.size);
        // (`min-height` of the box: a single line stands in its middle.)
        let text = Rect::new(
            x + side + GAP,
            y,
            label.size[0].max(under[0]),
            (label.size[1] + under[1]).max(side),
        );
        Places {
            square,
            text: Some(text),
            whole: Rect::new(x, y, side + GAP + text.w, text.h),
        }
    }

    fn turn(&mut self) {
        self.on = !self.on;
        self.changed = Some(self.on);
    }

    fn on_box(&self, at: [f64; 2]) -> bool {
        let square = self.places().square;
        inside(&square, self.corner(), at)
    }

    /// The corners of the box that is pressed and outlined, in px.
    fn corner(&self) -> f64 {
        self.shape.radius() / BOX * self.size.side()
    }

    pub fn canvas(&self) -> &Canvas {
        &self.canvas
    }
}

impl Motion for Moving {
    fn step(&mut self, dt: f64, still: bool) -> bool {
        let look = self.look;
        let fill = f64::from(u8::from(look.on));
        let press = f64::from(u8::from(self.pressed));
        if still {
            (self.fill, self.press) = (Spring::at(fill), Spring::at(press));
            return false;
        }
        let a = self.fill.step(fill, tune(18.0, 1.0), dt);
        let b = self.press.step(press, springs::PRESS, dt);
        a || b
    }

    fn draw(&self) -> Drawn {
        let look = &self.look;
        let side = look.side;
        let u = side / BOX;
        let at = Rect::new(MARGIN[0] * u, MARGIN[1] * u, side, side);
        let corner = (look.radius / BOX * side).min(side / 2.0);
        let mut back = vec![Item::Fill(at, [corner; 4], Paint::Flat(look.well))];
        let p = unit(self.fill.x);
        if p > 0.0 {
            back.push(Item::Fill(
                at,
                [corner; 4],
                Paint::Flat(with_alpha(look.color, p)),
            ));
            if p > 0.02 {
                let middle = at.middle();
                let line = CHECK.map(|[x, y]| [middle[0] + x * side, middle[1] + y * side]);
                back.push(Item::Stroke {
                    points: path::beginning(&line, path::length(&line) * p),
                    width: side * CHECK_WIDTH,
                    color: [1.0, 1.0, 1.0, p],
                });
            }
        }
        let scaled = Optics::default().scaled((BOX * CAP * look.swell) / 120.0);
        let optics = Optics {
            rest_refraction: scaled.refraction * REST_BEND,
            corner: look.radius * CAP * look.swell,
            ..scaled
        };
        let rest = [BOX * CAP; 2];
        let lens = pressed(
            self.press.x,
            rest,
            rest.map(|v| v * look.swell),
            0.0,
            &optics,
        );
        let glass = Shape {
            radius: look.radius * (lens.hy / (BOX / 2.0)),
            x: MARGIN[0] + BOX / 2.0,
            y: MARGIN[1] + BOX / 2.0,
            ..lens
        };
        (glass, back)
    }
}

impl Component for Checkbox {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        let was = (self.on, self.ring);
        let mut wanted = !matches!(event, Event::Wheel(..) | Event::Text(_) | Event::Key { .. });
        self.canvas.disabled = self.disabled;
        self.canvas.event(event, self.focused, &mut engine.knobs);
        match event {
            Event::Move(at) => {
                self.over = self.on_box(*at);
                // Left while it is held, it lets go, and coming back does not press it again.
                self.motion.pressed &= self.over;
            }
            Event::Gone => (self.over, self.motion.pressed) = (false, false),
            // (A disabled one still swells under the finger, as the original's does: a button that is disabled gets no
            // clicks, but the pointer's own events it does get.)
            Event::Down(at) if self.disabled => {
                self.over = self.on_box(*at);
                self.motion.pressed = self.over;
            }
            Event::Down(at) => {
                self.over = self.on_box(*at);
                let text = self.places().text.is_some_and(|r| inside(&r, 0.0, *at));
                if self.over || text {
                    self.motion.pressed = self.over;
                    (self.armed[0], self.armed[1]) = (self.over, text);
                    (self.focused, self.ring) = (true, false);
                } else if self.focused {
                    self.blur();
                }
            }
            Event::Up(at) => {
                self.motion.pressed = false;
                let [square, text] = [self.armed[0], self.armed[1]];
                (self.armed[0], self.armed[1]) = (false, false);
                let on_text = self.places().text.is_some_and(|r| inside(&r, 0.0, *at));
                if !self.disabled && (square && self.on_box(*at) || text && on_text) {
                    self.turn();
                }
            }
            // (Enter is the form's: it does not turn a checkbox.)
            Event::Key { key, down, .. } if self.focused && !self.disabled => {
                wanted = matches!(key, Key::Space | Key::Enter);
                self.ring |= *down;
                if *key == Key::Space {
                    if *down {
                        self.armed[2] = true;
                    } else if std::mem::take(&mut self.armed[2]) {
                        self.turn();
                    }
                }
            }
            _ => {}
        }
        wanted || was != (self.on, self.ring)
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let at = self.places().square;
        let u = at.w / BOX;
        let theme = tokens(self.dark);
        let look = Look {
            side: at.w,
            radius: self.shape.radius(),
            on: self.on,
            color: self.color.unwrap_or(theme.accent),
            well: theme.well,
            swell: self.swell,
        };
        self.canvas.place(
            Rect::new(
                at.x - laid(MARGIN[0] * u),
                at.y - laid(MARGIN[1] * u),
                (BOX + MARGIN[0] * 2.0) * u,
                (BOX + MARGIN[1] + MARGIN[2]) * u,
            ),
            u,
        );
        self.canvas.theme(self.dark, self.surface);
        self.canvas.disabled = self.disabled;
        if self.motion.look != look {
            self.motion.look = look;
            self.canvas.invalidate();
        }
        let over = self.over;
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
                    ring(&places.square, self.corner(), 2.0, s);
                }
                s.items.push(self.canvas.small());
            },
        );
        if let (Some(label), Some(text)) = (&self.label, places.text) {
            let under = self.description.as_ref().map_or(0.0, |d| d.size[1]);
            let top = text.y + (text.h - label.size[1] - under) / 2.0;
            label.paint([text.x, top], ink(self.dark), scene);
            if let Some(more) = &self.description {
                more.paint([text.x, top + label.size[1]], muted(), scene);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_counts_where_it_is_let_go() {
        let (mut c, mut e) = (Checkbox::new([0.0; 2], false), Engine::default());
        c.event(&Event::Down([11.0, 11.0]), &mut e);
        assert!(c.motion.pressed);
        c.event(&Event::Move([60.0, 11.0]), &mut e);
        assert!(!c.motion.pressed);
        c.event(&Event::Move([11.0, 11.0]), &mut e);
        assert!(!c.motion.pressed, "back over it, it stays let go");
        c.event(&Event::Up([11.0, 11.0]), &mut e);
        assert!(c.is_on(), "but it is a click all the same");
        c.event(&Event::Down([11.0, 11.0]), &mut e);
        c.event(&Event::Up([60.0, 11.0]), &mut e);
        assert!(c.is_on());
    }

    #[test]
    fn a_disabled_one_swells_and_stays_as_it_is() {
        let (mut c, mut e) = (Checkbox::new([0.0; 2], false), Engine::default());
        c.disabled = true;
        c.event(&Event::Down([11.0, 11.0]), &mut e);
        assert!(c.motion.pressed);
        c.event(&Event::Up([11.0, 11.0]), &mut e);
        assert!(!c.motion.pressed && !c.is_on() && c.take_change().is_none());
    }

    /// The check is not there at once: its stroke grows with the fill, as solid as the fill is.
    #[test]
    fn the_check_draws_itself_in() {
        let look = Look {
            side: 100.0,
            radius: 30.0,
            on: true,
            color: [0.0; 3],
            well: [0.0; 4],
            swell: 1.18,
        };
        let strokes = |p: f64| {
            let m = Moving {
                look,
                fill: Spring::at(p),
                ..Moving::default()
            };
            m.draw().1.into_iter().find_map(|i| match i {
                Item::Stroke { points, color, .. } => Some((path::length(&points), color[3])),
                _ => None,
            })
        };
        assert_eq!(strokes(0.01), None);
        let (half, whole) = (strokes(0.5).unwrap(), strokes(1.0).unwrap());
        assert!((whole.0 / half.0 - 2.0).abs() < 1e-9);
        assert_eq!((half.1, whole.1), (0.5, 1.0));
    }
}
