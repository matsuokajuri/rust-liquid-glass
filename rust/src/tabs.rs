//! The glass that travels between the options of a segmented control: it slides to a new choice, swells on the way and
//! shows the labels through itself, and can be held and dragged. Line by line from liquid-glass's glass-lens.tsx.

use super::popup::Rect;
use super::spring::{Spring, lerp, springs, unit};
use super::surface::{self, Surface};
use super::view::{Droplet, Lens, Refraction, Rgb, Tab, Tuning};

const OPTION_UNITS: f64 = 80.0;
const OPTICS: f64 = (OPTION_UNITS * 1.35) / 120.0;
const TRAVEL_W: f64 = 0.12;
const TRAVEL_H: f64 = 0.35;
/// How long an option that is not the chosen one is held before the glass comes up there, and how long it stays after the release (seconds).
const HOLD: f64 = 0.1;
const GRACE: f64 = 0.08;
/// How long the highlight takes to fade when the glass comes up somewhere else.
const FADE: f64 = 0.14;

/// An option: where its middle is (from the corner of the whole control) and how large it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Slot {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Corner radius; `None` is a pill.
    pub r: Option<f64>,
    pub off: bool,
}

#[derive(Clone, Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Tabs {
    /// Which glass: with [`Surface::Frosted`] the lens is milky too and bends as the Tab Bar's does; with
    /// [`Surface::Hybrid`] it is the kit's own clear lens over a track of glass.
    pub kind: Surface,
    /// It lies on a dark page (`data-glass-tone`).
    pub dark: bool,
    /// Where the whole control is; its size is in whole px (`offsetWidth`), as the canvas takes it.
    pub root: Option<Rect>,
    pub slots: Vec<Slot>,
    pub vertical: bool,
    /// The colour of the highlight.
    pub color: Rgb,
    pub surface: Rgb,
    selected: Option<usize>,
    target: Option<Slot>,
    active: bool,
    pressed: bool,
    drag: [Option<f64>; 2],
    /// The glass came up on another option (it did not travel there from the chosen one).
    apart: bool,
    leaving: bool,
    hold_at: Option<f64>,
    grace_at: Option<f64>,
    fade: Option<Fade>,
    down: [f64; 2],
    moved: bool,
    mx: Spring,
    my: Spring,
    mw: Spring,
    mh: Spring,
    mr: Spring,
    press: Spring,
    bud: Spring,
    was_traveling: bool,
    drawn: bool,
    traveling: bool,
}

/// The highlight fading while the glass is apart from it (`Element.animate`). An animation begins with the first frame
/// after it was asked for, and so does one that is turned round.
#[derive(Clone, Copy, Debug, Default)]
struct Fade {
    /// The frame it began, or turned round, with.
    from: Option<f64>,
    back: bool,
    /// Where it was then, and where it is (seconds into it).
    was: f64,
    at: f64,
}

impl Fade {
    fn step(&mut self, now: f64) {
        let gone = now - *self.from.get_or_insert(now);
        let at = if self.back {
            self.was - gone
        } else {
            self.was + gone
        };
        self.at = at.clamp(0.0, FADE);
    }
    fn turn(&mut self) {
        *self = Self {
            from: None,
            back: true,
            was: self.at,
            at: self.at,
        };
    }
}

/// See [`Tabs::open`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Open {
    pub x: f64,
    pub y: f64,
    pub hx: f64,
    pub hy: f64,
    pub radius: f64,
    pub clear: f64,
}

/// What follows from a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Went {
    pub moving: bool,
    /// Nothing moves, but something is due at a later time: another frame is needed.
    pub waiting: bool,
    /// It has arrived: a short light.
    pub landed: bool,
}

impl Tabs {
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// The option's highlight the lens belongs to, or is on its way to.
    pub fn target(&self) -> Option<Slot> {
        self.target
    }

    /// The lens is open, or opening: it is drawn on this frame and the next.
    pub fn active(&self) -> bool {
        self.active
    }

    /// `data-glass-moving`: the lens has been drawn, and the flat highlight is hidden under it.
    pub fn moving(&self) -> bool {
        self.active && self.drawn
    }

    /// `data-glass-traveling`: what the lens covers reads through it, and the chosen label beside it is as the others are.
    pub fn traveling(&self) -> bool {
        self.moving() && self.traveling
    }

    /// A press is held, or has just ended: something is due though nothing moves.
    pub fn waits(&self) -> bool {
        self.hold_at.is_some() || self.grace_at.is_some()
    }

    /// The opacity of the flat highlight.
    pub fn highlight(&self) -> f64 {
        match &self.fade {
            Some(fade) => 1.0 - ease_out(fade.at / FADE),
            None => f64::from(u8::from(!self.moving())),
        }
    }

    /// Where the glass is, for what is painted under it and over it: its middle (from the corner of the whole
    /// control), its half size, its corners, and how clear it is (0 to 1).
    pub fn open(&self) -> Option<Open> {
        let target = self.target.filter(|_| self.active)?;
        let s = self.bud.x.clamp(0.0, 1.15);
        if s < 0.02 {
            return None;
        }
        let p = self.press.x.clamp(-0.12, 1.15);
        let swell = 1.0 + TRAVEL_H * p;
        let hx = (self.mw.x / 2.0) * (1.0 + TRAVEL_W * p) * s;
        let hy = (self.mh.x / 2.0) * swell * s;
        // The highlight's corners, growing with the glass; a pill stays a pill.
        let radius = target
            .r
            .map_or(999.0, |_| (self.mr.x * swell * s).min(hx).min(hy));
        Some(Open {
            x: self.mx.x,
            y: self.my.x,
            hx,
            hy,
            radius,
            clear: unit(self.press.x),
        })
    }

    fn place(&mut self, b: Slot) {
        self.mx = Spring::at(b.x);
        self.my = Spring::at(b.y);
        self.mw = Spring::at(b.w);
        self.mh = Spring::at(b.h);
        self.mr = Spring::at(b.r.unwrap_or(b.w.min(b.h) / 2.0));
    }

    fn stop(&mut self) {
        (self.active, self.apart, self.leaving) = (false, false, false);
        self.press = Spring::default();
        self.bud = Spring::at(1.0);
        (self.fade, self.drawn, self.traveling) = (None, false, false);
        if let Some(target) = self.target {
            self.place(target);
        }
    }

    fn start(&mut self) {
        if let (false, Some(target)) = (self.active, self.target) {
            self.place(target);
            self.active = true;
            self.bud = Spring::at(1.0);
        }
    }

    /// The option chosen. `slide`: travel there; a choice made by key and the first one shown are simply in place.
    /// Measured again after a change of size, with `slide` false. True: the lens travels.
    pub fn select(&mut self, index: Option<usize>, slide: bool) -> bool {
        self.selected = index;
        let (old, next) = (self.target, index.and_then(|i| self.slots.get(i).copied()));
        if let (Some(a), Some(b)) = (old, next) {
            let near = |a: f64, b: f64| (a - b).abs() < 0.5;
            if near(a.x, b.x) && near(a.y, b.y) && near(a.w, b.w) && near(a.h, b.h) && a.r == b.r {
                return false;
            }
        }
        // Glass that came up under the press is the chosen option's lens from here on: it settles.
        if self.apart {
            (self.apart, self.leaving, self.grace_at) = (false, false, None);
            self.fade = None;
        }
        if !slide || old.is_none() || next.is_none() {
            self.target = next;
            if self.active && !self.pressed {
                self.stop();
            }
            return false;
        }
        self.start();
        self.target = next;
        true
    }

    /// The options stand one under another, and not in rows that wrap.
    fn column(&self) -> bool {
        let all = |of: fn(&Slot) -> f64| {
            let each = self.slots.iter().map(of);
            (
                each.clone().fold(f64::INFINITY, f64::min),
                each.fold(f64::NEG_INFINITY, f64::max),
            )
        };
        let (rows, ends, starts) = (
            all(|o| o.y),
            all(|o| o.x + o.w / 2.0),
            all(|o| o.x - o.w / 2.0),
        );
        self.slots.len() >= 2 && ends.0 > starts.1 && rows.1 - rows.0 > 0.5
    }

    /// The option nearest to a point, along the axis first.
    fn nearest(&self, x: f64, y: f64) -> Option<usize> {
        let column = self.vertical && self.column();
        let far = |o: &Slot| {
            if self.vertical {
                let aside = if column {
                    0.0
                } else {
                    ((o.x - x).abs() - o.w / 2.0).max(0.0)
                };
                (o.y - y).abs() + aside * 4.0
            } else {
                (o.x - x).abs() + (o.y - y).abs() * 4.0
            }
        };
        (0..self.slots.len()).min_by(|a, b| far(&self.slots[*a]).total_cmp(&far(&self.slots[*b])))
    }

    fn clamp_goal(&self, x: f64, y: f64, near: Slot, r: Option<f64>) -> Slot {
        let along = |v: f64, of: fn(&Slot) -> f64| {
            let all = || self.slots.iter().map(of);
            v.max(all().fold(f64::INFINITY, f64::min))
                .min(all().fold(f64::NEG_INFINITY, f64::max))
        };
        if self.vertical {
            let y = along(y, |o| o.y);
            Slot { y, r, ..near }
        } else {
            let x = along(x, |o| o.x);
            Slot { x, r, ..near }
        }
    }

    /// The option under a point. An option is a pill, and its corners are not the option.
    pub fn slot_at(&self, [x, y]: [f64; 2]) -> Option<usize> {
        self.slots.iter().position(|o| {
            let r = o.w.min(o.h) / 2.0;
            let (dx, dy) = (
                (x - o.x).abs() - o.w / 2.0 + r,
                (y - o.y).abs() - o.h / 2.0 + r,
            );
            dx <= r && dy <= r && (dx <= 0.0 || dy <= 0.0 || dx.hypot(dy) <= r)
        })
    }

    /// Pressed on an option, at `at` (from the corner of the whole control).
    pub fn down(&mut self, at: [f64; 2], now: f64) {
        let Some(over) = self.slot_at(at).filter(|_| self.target.is_some()) else {
            return;
        };
        (self.hold_at, self.grace_at) = (None, None);
        // A new press ends glass that was on its way out.
        if self.leaving {
            self.stop();
        }
        (self.pressed, self.moved, self.down) = (true, false, at);
        // On the chosen option the lens opens in place, at once. On another a quick click sends it travelling;
        // held or dragged, the press has glass come up under it.
        if !self.active && self.selected != Some(over) && !self.slots[over].off {
            self.hold_at = Some(now + HOLD);
        } else {
            self.start();
        }
    }

    pub fn drag_to(&mut self, at: [f64; 2]) {
        if !self.pressed {
            return;
        }
        let i = usize::from(self.vertical);
        if !self.moved && (at[i] - self.down[i]).abs() < 4.0 {
            return;
        }
        self.moved = true;
        self.drag[i] = Some(at[i]);
        if self.hold_at.take().is_some() {
            self.appear();
        }
    }

    /// The press was taken away (`pointercancel`): it chooses nothing.
    pub fn cancel(&mut self) {
        if !self.pressed {
            return;
        }
        (self.hold_at, self.pressed, self.drag) = (None, false, [None; 2]);
        self.leave();
    }

    /// The press chose nothing: the glass goes back into the point it grew from, and the highlight returns.
    fn leave(&mut self) {
        self.grace_at = None;
        if !self.apart || self.pressed {
            return;
        }
        self.leaving = true;
        if let Some(fade) = &mut self.fade {
            fade.turn();
        }
    }

    /// Let go. The option it was dragged to, if that is another one; what the press itself chooses (a click) is the caller's.
    pub fn up(&mut self, now: f64) -> Option<usize> {
        if !self.pressed {
            return None;
        }
        (self.hold_at, self.pressed) = (None, false);
        let mut chosen = None;
        if self.moved && self.drag != [None; 2] {
            let [x, y] = self.drag;
            let near = self.nearest(x.unwrap_or(self.mx.x), y.unwrap_or(self.my.x));
            if near == self.selected {
                self.apart = false;
            } else {
                chosen = near;
            }
        }
        if self.apart {
            self.grace_at = Some(now + GRACE);
        }
        self.drag = [None; 2];
        chosen
    }

    fn appear(&mut self) {
        let Some(target) = self.target.filter(|_| self.pressed && !self.active) else {
            return;
        };
        let [x, y] = [0, 1].map(|i| self.drag[i].unwrap_or(self.down[i]));
        let Some(near) = self.nearest(x, y).map(|i| self.slots[i]) else {
            return;
        };
        self.place(self.clamp_goal(x, y, near, target.r));
        self.bud = Spring::at(0.0);
        self.press = Spring::at(1.0);
        (self.apart, self.active, self.fade) = (true, true, Some(Fade::default()));
        self.drag = [Some(x), Some(y)];
    }

    /// One step. `lit`: there is still light on the glass.
    pub fn step(&mut self, dt: f64, still: bool, now: f64, lit: bool) -> Went {
        if self.hold_at.is_some_and(|at| now >= at) {
            self.hold_at = None;
            self.appear();
        }
        if self.grace_at.is_some_and(|at| now >= at) {
            self.leave();
        }
        let waiting = Went {
            waiting: self.hold_at.is_some() || self.grace_at.is_some(),
            ..Went::default()
        };
        let Some(target) = self.target.filter(|_| self.active) else {
            return waiting;
        };
        if still {
            self.stop();
            return waiting;
        }
        if let Some(fade) = &mut self.fade {
            fade.step(now);
        }
        let mut goal = target;
        let dragging = self.drag != [None; 2];
        if dragging {
            let px = self.drag[0].unwrap_or(self.mx.x);
            let py = self.drag[1].unwrap_or(self.my.x);
            if let Some(near) = self.nearest(px, py) {
                goal = self.clamp_goal(px, py, self.slots[near], target.r);
            }
        } else if self.apart {
            goal = Slot {
                x: self.mx.x,
                y: self.my.x,
                w: self.mw.x,
                h: self.mh.x,
                ..target
            };
        }
        let spring = if dragging {
            springs::DRAG
        } else {
            springs::SLIDE
        };
        let mut moving = self.mx.step(goal.x, spring, dt)
            | self.my.step(goal.y, spring, dt)
            | self.mw.step(goal.w, spring, dt)
            | self.mh.step(goal.h, spring, dt);
        if let Some(r) = goal.r {
            moving |= self.mr.step(r, spring, dt);
        }
        let side = if self.vertical { target.h } else { target.w };
        let off = (self.mx.x - goal.x).hypot(self.my.x - goal.y);
        let traveling = !dragging && off > side * 0.06;
        let landed =
            self.was_traveling && !traveling && !self.pressed && !self.apart && !self.leaving;
        self.was_traveling = traveling;
        let open = self.pressed || traveling || self.apart;
        if !open || self.leaving {
            self.traveling = false;
        } else if self.drawn {
            self.traveling = true;
        }
        let to = f64::from(u8::from(open));
        moving |= self.press.step(to, springs::PRESS, dt);
        let to = f64::from(u8::from(!self.leaving));
        moving |= self.bud.step(to, springs::PRESS, dt);
        if self.leaving && self.bud.x < 0.02 {
            self.stop();
            return waiting;
        }
        if !moving && !self.pressed && !self.apart && !lit && !landed {
            self.stop();
        }
        Went {
            moving,
            landed,
            ..waiting
        }
    }

    /// How far the canvas of the lens goes past the control: at its sides, above it and below it.
    pub fn room(&self) -> [f64; 3] {
        // For the larger of the lens and its target: it may travel between sizes.
        let tall = self.target.map_or(0.0, |t| t.h).max(self.mh.x);
        [16.0, (tall * 0.3 + 6.0).round(), (tall * 1.1 + 8.0).round()]
    }

    pub fn lens(&mut self) -> Option<Lens> {
        let (root, target) = (self.root?, self.target?);
        let Open {
            hx,
            hy,
            radius,
            clear: pc,
            ..
        } = self.open()?;
        // (Hides the flat highlight: it waits for the first drawing.)
        if !self.drawn {
            (self.drawn, self.traveling) = (true, true);
        }
        let s = self.bud.x.clamp(0.0, 1.15);
        let p = self.press.x.clamp(-0.12, 1.15);
        let frost = 1.0 - pc;
        let over_glass = self.kind != Surface::Liquid;
        let frosted = self.kind == Surface::Frosted;
        let [pad_x, pad_top, pad_bottom] = self.room();
        let tall = target.h.max(self.mh.x);
        let unit = (self.mh.x / OPTION_UNITS) * s;
        let bevel = lerp(OPTION_UNITS * 0.42, 62.0 * OPTICS, pc);
        Some(Lens {
            left: -pad_x,
            top: -pad_top,
            width: root.w + 2.0 * pad_x,
            height: root.h + pad_top + pad_bottom,
            room: [0.0; 2],
            unit,
            cx: pad_x + self.mx.x,
            cy: pad_top + self.my.x,
            hx,
            hy,
            radius,
            corners: None,
            body_x: 0.0,
            droplet: Droplet::default(),
            droplets: Vec::new(),
            blob: None,
            bevel: target.r.map_or(bevel, |_| bevel.min(radius / unit * 1.2)),
            band: target.r.map_or(0.0, |_| bevel * 0.35),
            shadow: 0.12 * lerp(0.55, 1.0, pc),
            shadow_softness: 34.0 * OPTICS * lerp(0.6, 1.0, pc),
            shadow_offset: 22.0 * OPTICS * lerp(0.5, 1.0, pc),
            shadow_flush: false,
            face: frosted
                .then(|| surface::face(self.kind, [2.0 * hx, 2.0 * hy], self.dark, false, 0.5)),
            frame: None,
            strength: pc,
            color: self.color,
            surface: self.surface,
            edge_clear: 0.0,
            border: None,
            border_alpha: 1.0,
            border_width: 1.0,
            outline: None,
            refraction: Some(Refraction {
                refract: lerp(6.0, 37.0, pc) * OPTICS * lerp(0.06, 1.0, pc),
                magnify: 0.12 * pc,
                dispersion: 0.12 * pc,
                blur_center: if over_glass {
                    0.35 * pc
                } else {
                    lerp(0.35, 4.0, frost)
                },
                blur_edge: if over_glass {
                    2.2 * pc
                } else {
                    lerp(2.2, 4.0, frost)
                },
                frost: if over_glass { 0.0 } else { frost },
                blur: 0.0,
                blur_mix: 1.0,
                radial: 0.0,
                bezel: None,
                // (The bend is measured for a tab bar's lens, 78 px tall.)
                tab: frosted.then(|| Tab {
                    lift: pc.max(1e-4),
                    size: p.max(0.0),
                    zoom: 1.0 + 0.16 * p.max(0.0),
                    dark: self.dark,
                    px: (2.0 * hy) / 78.0,
                }),
            }),
            reflection: Some(tall),
            tune: Tuning::default(),
            cursor_light: true,
            glow: None,
            pointer_light: true,
            screen: [root.x + self.mx.x, root.y + self.my.x],
            scale: 1.0,
            stretched: [1.0; 2],
            aside: [0.0; 2],
        })
    }
}

/// CSS `ease-out`: cubic-bezier(0, 0, .58, 1).
fn ease_out(x: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 1.0);
    let at = |t: f64, b: f64| 3.0 * (1.0 - t) * t * t * b + t * t * t;
    for _ in 0..24 {
        let mid = f64::midpoint(lo, hi);
        if at(mid, 0.58) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(lo, 1.0)
}
