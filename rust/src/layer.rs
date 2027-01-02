//! The glass of a button, a card or a field: it swells under the pointer, grows and clears when
//! pressed, wobbles back, and lets droplets out and back in. Line by line from glass-layer.tsx of
//! the original.

use super::adapt::{Adapting, Levels, labels_on};
use super::css::read_back;
use super::press::Stretch;
use super::scene::Rect;
use super::spring::{Spring, cohesion, lerp, pull, smooth, springs, unit};
use super::surface::{self, FROST, Surface};
use super::view::{Bezel, DESIGN_HEIGHT, Droplet, Lens, Refraction, Rgb, Tuning};

const PRESS_SCALE: f64 = 1.08;
const HOVER_SCALE: f64 = 1.04;
const HOVER_GROW: f64 = 0.08;
const MAX_GROW_PX: f64 = 6.0;
const DROPLET_GAP: f64 = 0.25;
/// Over text it covers more (OVER_TEXT): tint, blur, and how fast it does and lets go.
const OVER_TEXT: [f64; 4] = [0.85, 3.0, 14.0, 7.0];
/// It lets go this many seconds without a line behind it (OVER_TEXT.after).
const OVER_TEXT_AFTER: f64 = 0.5;
/// A pulse: the glass swells as if hovered and pressed for this long, then lets go (PULSE).
const PULSE: f64 = 0.16;
/// A droplet melting in: the glass nods once it is this far in (NOD_AT, 0 to 1 of the way out).
const NOD_AT: f64 = 0.15;
/// Already hovered, its swell is at rest: a pulse pushes its width and height instead (PULSE_KICK, per second).
const PULSE_KICK: [f64; 2] = [24.0, 20.0];

/// During a pulse the content stretches with the glass, each way by `AMOUNT` of what the pulse adds
/// to the glass's swell that way. It comes in and fades at `IN` and `OUT`; held swollen it evens
/// out at `EVEN`, and follows at `BACK` as the glass lets go (PULSE_BEND, per second).
mod pulse_bend {
    pub const AMOUNT: f64 = 0.5;
    pub const IN: f64 = 30.0;
    pub const OUT: f64 = 5.0;
    pub const EVEN: f64 = 4.0;
    pub const BACK: f64 = 12.0;
}

/// A row of droplets let out one after the other (BUD).
mod bud {
    pub const WAIT: f64 = 0.117;
    pub const LEAD: f64 = 0.05;
    pub const STAGGER: f64 = 0.02;
    pub const FROM: f64 = 0.5;
    pub const SEED: f64 = 0.35;
    pub const GROWN: f64 = 0.55;
    pub const GROWN_STEP: f64 = 0.05;
    pub const OVERSHOOT: f64 = 0.06;
    pub const SOFTNESS: f64 = 0.26;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drops {
    #[default]
    None,
    Merged,
    Apart,
}

/// Where a droplet rests, from the middle of the glass, and its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bud {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bend {
    #[default]
    Edge,
    Radial,
    Bezel,
}

/// `GlassOptics.dark`: what dark glass (on a dark page) takes in place of the rest. What is `None`
/// follows the rest. ([`Optics::dark_color`] is its tint's colour.)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dark {
    pub tint: Option<f64>,
    /// The rim line's colour and opacity; 0 takes the line away.
    pub border: Option<(Rgb, f64)>,
    /// The outline's colour, opacity and width; opacity 0 takes it away.
    pub outline: Option<(Rgb, f64, f64)>,
}

/// `GlassOptics`. What is left out is the glass's own.
#[derive(Clone, Debug, PartialEq)]
pub struct Optics {
    pub tune: Tuning,
    /// The tint's colour on a dark page (white on a light one).
    pub dark_color: Rgb,
    /// The tint's colour, on any page (`tintColor`, or `--glass-tint` on the host). Dark enough, it makes dark glass.
    pub tint_color: Option<Rgb>,
    pub dark: Dark,
    pub border: Option<(Rgb, f64)>,
    pub border_width: f64,
    pub outline: Option<(Rgb, f64, f64)>,
    pub frost_mix: f64,
    pub clear_blur: f64,
    pub clear_blur_edge: f64,
    pub refraction: Option<f64>,
    pub bend: Bend,
    pub bend_depth: Option<f64>,
    pub dispersion: Option<f64>,
    pub magnify: f64,
    pub zoom: f64,
    pub frame: bool,
    pub rim_shine: f64,
    pub light: f64,
    pub bevel: f64,
    pub pointer_light: bool,
    pub cursor_light: bool,
    pub shadow: f64,
    pub shadow_softness: f64,
    pub shadow_offset: f64,
    pub shadow_flush: bool,
}

impl Default for Optics {
    fn default() -> Self {
        Self {
            tune: Tuning::default(),
            dark_color: [0.0; 3],
            tint_color: None,
            dark: Dark::default(),
            border: None,
            border_width: 1.0,
            outline: None,
            frost_mix: 1.0,
            clear_blur: 0.35,
            clear_blur_edge: 2.2,
            refraction: None,
            bend: Bend::Edge,
            bend_depth: None,
            dispersion: None,
            magnify: 0.0,
            zoom: 1.0,
            frame: false,
            rim_shine: 0.0,
            light: 1.0,
            bevel: 1.0,
            pointer_light: true,
            cursor_light: true,
            shadow: 1.0,
            shadow_softness: 1.0,
            shadow_offset: 1.0,
            shadow_flush: false,
        }
    }
}

/// `material="tinted"` as the host's CSS paints it: its fill over the page's colour, and its border over that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Painted {
    pub fill: [f64; 4],
    /// `None` without a solid border (or with one too faint to see).
    pub border: Option<[f64; 4]>,
}

/// What a glass is made of, and whether it moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Make {
    pub surface: Surface,
    pub floating: bool,
    pub amount: f64,
    pub dye: Option<(Rgb, f64)>,
    /// `material="tinted"`: painted in this colour, with no border.
    pub paint: Option<Rgb>,
    /// The same with all the host's CSS says. Read before `paint`. A change of either cross-fades.
    pub painted: Option<Painted>,
    /// The surface it takes where the glass is dark, in place of `surface` (`darkSurface`).
    pub dark_surface: Option<Surface>,
    /// A surface (`swell: false`) that takes this share of the flash of a press all the same (`flash`: a Tab Bar's bar).
    pub flash: f64,
    /// With `looked`: it answers what lies behind it (`look.adaptive`), see [`Layer::read`].
    pub adaptive: bool,
    /// [`Surface::Frosted`] or [`Surface::Clear`] with a `look` (a card): squircle corners.
    pub looked: bool,
    pub tint: f64,
    pub blur: f64,
    /// Whether it covers more over text: its owner gives neither `tint` nor `blur`.
    pub covers: bool,
    pub optics: Optics,
    pub rest_height: Option<f64>,
    /// It swells under the pointer, grows when pressed, and melts into its neighbours.
    pub swell: bool,
    pub slack: [f64; 2],
    /// Its width never changes: no spare columns beside it.
    pub fixed_width: bool,
}

impl Make {
    /// The colour of its tint as the original reads it.
    fn dyed(&self) -> Option<(Rgb, f64)> {
        self.dye.map(|([r, g, b], alpha)| {
            let [r, g, b, a] = read_back([r, g, b, alpha]);
            ([r, g, b], a)
        })
    }

    /// The same of a tinted glass's fill and border.
    fn paints(&self) -> Option<Painted> {
        self.painted.map(|p| Painted {
            fill: read_back(p.fill),
            border: p.border.map(read_back).filter(|b| b[3] > 0.02),
        })
    }
}

impl Default for Make {
    fn default() -> Self {
        Self {
            surface: Surface::Hybrid,
            floating: false,
            amount: 0.5,
            dye: None,
            paint: None,
            painted: None,
            dark_surface: None,
            flash: 0.0,
            adaptive: false,
            looked: false,
            tint: 0.6,
            blur: 0.0,
            covers: false,
            optics: Optics::default(),
            rest_height: None,
            swell: true,
            slack: [0.0; 2],
            fixed_width: false,
        }
    }
}

/// What the glass lies on: where it is in the window at rest, its size and corners, and the colour
/// of the page behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Host {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub corners: [f64; 4],
    pub surface: Rgb,
}

impl Host {
    /// A host laid out at `at`. Glass is as large as its host in whole px (`offsetWidth`), about the same middle:
    /// tell the view how wide the host really is with `View::wide`.
    pub fn of(at: Rect, corners: [f64; 4], surface: Rgb) -> Self {
        let (w, h) = ((at.w + 0.5).floor(), (at.h + 0.5).floor());
        Self {
            x: at.x + (at.w - w) / 2.0,
            y: at.y + (at.h - h) / 2.0,
            w,
            h,
            corners,
            surface,
        }
    }

    pub fn middle(&self) -> [f64; 2] {
        [self.x + self.w / 2.0, self.y + self.h / 2.0]
    }
}

#[derive(Clone, Debug, Default)]
pub struct Layer {
    pub hovered: bool,
    pub pressed: bool,
    /// A pointer holds it and may be pulling it.
    pub held: bool,
    pub over_text: Option<bool>,
    pub drops: Drops,
    pub buds: Vec<Bud>,
    /// A lone droplet stands above or beside the host (no row).
    pub side: Side,
    has_droplet: bool,
    /// How many droplets the last frame had in a row.
    seated: usize,
    /// Something of its own has it measure its host again on this frame (`view.dirty` in `step`).
    pub(crate) poked: bool,
    /// It answered its page on the last frame, or was given something to read since.
    answered: bool,
    cover: f64,
    press: Spring,
    grow_x: Spring,
    grow_y: Spring,
    scale: Option<Spring>,
    drop: Spring,
    bud_clock: f64,
    bud_springs: Vec<Spring>,
    closing: f64,
    size: [f64; 2],
    /// Room the canvas keeps for a stretch its owner makes, as a share of the glass's size (`stretchGlass`'s `most`).
    pub room: f64,
    /// The droplet mode of the last frame: a change makes the glass nod.
    had: Option<Drops>,
    /// Seconds left of a pulse, and of a nod (a hover's swell alone).
    settle: f64,
    nod: f64,
    /// A nod asked for while the droplet is still on its way in: it plays once the two are one body.
    nod_due: bool,
    /// How much the content bends with a pulse (0 to 1), and the swell it is settling at.
    bend: f64,
    bend_from: f64,
    bent: Option<[f64; 2]>,
    /// The cover over text: whether it is on, and when it lets go.
    covering: Option<bool>,
    let_go: Option<f64>,
    now: f64,
    /// Tinted glass: its colour and border, each from and to, and how far between (`None`: never read, or not tinted).
    colors: Option<[Rgb; 2]>,
    lines: Option<[Rgb; 2]>,
    fade: f64,
    adapting: Option<(Adapting, Surface, bool)>,
}

/// Where a droplet's own element is: how far from its place, its size, and how far out it is
/// (`--glass-drop-x`, `--glass-drop-size`, `--glass-drop-out`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ride {
    pub x: f64,
    pub size: f64,
    pub out: f64,
}

/// `v.toFixed(digits)` of the original, as a number: what reaches a style.
pub fn fixed(v: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    (v * k).round() / k
}

fn mix([a, b]: [Rgb; 2], t: f64) -> Rgb {
    [0, 1, 2].map(|i| lerp(a[i], b[i], t))
}

fn over(under: Rgb, color: [f64; 4]) -> Rgb {
    let [r, g, b, a] = surface::resolved(color);
    mix([under, [r, g, b]], a)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Row,
    Above,
    Beside,
}

impl Layer {
    fn scale(&self) -> Spring {
        self.scale.unwrap_or(Spring::at(1.0))
    }

    fn max_scale(&self) -> f64 {
        1.0 + (2.0 * MAX_GROW_PX) / self.size[0].max(1.0)
    }

    /// The host's scale, its label included.
    pub fn grow(&self) -> f64 {
        self.scale().x
    }

    fn row(&self) -> bool {
        !self.buds.is_empty()
    }

    /// Whether the glass is dark: on a dark page, or by the colour of its tint. Labels go by it (`data-glass-tone`),
    /// see [`Layer::tone`].
    pub fn is_dark(make: &Make, surface: Rgb) -> bool {
        let dark_page = surface::luminance(surface) <= 0.5;
        let tint = make
            .optics
            .tint_color
            .or(dark_page.then_some(make.optics.dark_color));
        make.painted.is_none()
            && make.paint.is_none()
            && surface::luminance(tint.unwrap_or([1.0; 3])) <= 0.5
    }

    /// The tone its labels go by (`data-glass-tone`): true for dark glass, whose labels are light.
    pub fn tone(&self, make: &Make, surface: Rgb) -> bool {
        let called = make
            .looked
            .then(|| make.dyed())
            .flatten()
            .and_then(|(c, a)| labels_on(c, a));
        called
            .or_else(|| self.adapting.as_ref().and_then(|(a, ..)| a.tone()))
            .unwrap_or_else(|| Self::is_dark(make, surface))
    }

    /// How the content is stretched each way while a pulse lasts (`--glass-bend`, 1 and 1 at rest).
    pub fn bend(&self) -> [f64; 2] {
        self.bent.unwrap_or([1.0; 2])
    }

    /// The glass swells as under a hover and a press at once for `hold` seconds (0.16), and lets go (`pulse`).
    /// Use [`Engine::pulse`](super::engine::Engine::pulse), which brings the light too.
    pub fn pulse(&mut self, hold: Option<f64>) {
        if self.hovered {
            self.kick();
        }
        self.settle = hold.unwrap_or(PULSE).max(0.0);
        self.poked = true;
    }

    fn kick(&mut self) {
        self.grow_x.v += PULSE_KICK[0];
        self.grow_y.v += PULSE_KICK[1];
    }

    fn play_nod(&mut self) {
        self.nod_due = false;
        // Hovered, the hover's swell is at rest already: its springs are pushed instead.
        if self.hovered {
            self.kick();
        } else {
            self.nod = PULSE;
        }
    }

    /// Where the elements of a row's droplets are, each on its own way.
    pub fn rides(&self) -> Vec<Ride> {
        (0..self.buds.len())
            .map(|i| {
                let (x, size, d) = self.bud_at(i);
                Ride {
                    x: fixed(x - self.buds[i].x, 1),
                    size: fixed(size, 3),
                    out: fixed(unit(d), 3),
                }
            })
            .collect()
    }

    /// How far the droplet is out (0 to 1, and a little past it on its way).
    pub fn out(&self) -> f64 {
        self.drop.x
    }

    /// What lies behind glass that answers its page (`Make::adaptive`), at most every
    /// [`READ_EVERY`](super::adapt::READ_EVERY) seconds: see [`Levels::read`].
    pub fn read(&mut self, levels: Levels) -> bool {
        let told = self.adapting.as_mut().is_some_and(|(a, ..)| a.read(levels));
        self.answered |= told;
        self.poked |= told;
        told
    }

    /// Whether the cover over text waits to let go: frames are wanted until it has.
    pub(crate) fn waits(&self) -> bool {
        self.let_go.is_some()
    }

    /// The time of this frame, for what waits by the clock.
    pub(crate) fn at(&mut self, now: f64) {
        self.now = now;
    }

    /// (`overText`: the first picture of the page sets the cover at once; letting go waits.)
    fn hear_text(&mut self) {
        match (self.over_text, self.covering) {
            (Some(text), None) => {
                self.cover = f64::from(u8::from(text));
                self.covering = Some(text);
                self.poked |= text;
            }
            (Some(true), was) => {
                self.poked |= was == Some(false);
                (self.covering, self.let_go) = (Some(true), None);
            }
            (Some(false), Some(true)) => {
                let at = *self.let_go.get_or_insert(self.now + OVER_TEXT_AFTER);
                if self.now >= at {
                    (self.covering, self.let_go) = (Some(false), None);
                }
            }
            _ => {}
        }
    }

    /// Reads what its host looks like now: a colour that changes cross-fades. Called once a frame, before [`Layer::lens`].
    pub fn look(&mut self, make: &Make, host: &Host) {
        self.size = [host.w, host.h];
        let dark = Self::is_dark(make, host.surface);
        let adaptive = make.looked && make.adaptive;
        if self.adapting.as_ref().map(|&(_, s, d)| (s, d))
            != adaptive.then_some((make.surface, dark))
        {
            self.adapting = adaptive.then(|| {
                (
                    Adapting::new(make.surface == Surface::Clear, dark),
                    make.surface,
                    dark,
                )
            });
        }
        let painted = make.paints().or(make.paint.map(|[r, g, b]| Painted {
            fill: [r, g, b, 1.0],
            border: None,
        }));
        let Some(p) = painted else {
            (self.colors, self.lines, self.fade) = (None, None, 1.0);
            return;
        };
        let next = over(host.surface, p.fill);
        let line = p.border.map(|b| over(next, b));
        let Some(was) = self.colors else {
            (self.colors, self.lines, self.fade) = (Some([next; 2]), line.map(|l| [l; 2]), 1.0);
            return;
        };
        if was[1] == next && self.lines.map(|l| l[1]) == line {
            return;
        }
        let now = mix(was, self.fade);
        let now_line = self.lines.map(|l| mix(l, self.fade)).or(line);
        let changed = (0..3).any(|i| (now[i] - next[i]).abs() > 0.004)
            || self.lines.is_some() != line.is_some();
        self.colors = Some([now, next]);
        self.lines = line.map(|l| [now_line.unwrap_or(l), l]);
        self.fade = if changed { 0.0 } else { 1.0 };
    }

    /// What it has read of the page is still to be answered.
    pub(crate) fn answers(&self) -> bool {
        self.answered
    }

    /// A new colour is still on its way in.
    pub(crate) fn turns(&self) -> bool {
        self.fade < 1.0
    }

    pub fn step(&mut self, make: &Make, host: &Host, dt: f64, still: bool, visible: bool) -> bool {
        // The most it grows is measured on the width it was last drawn with; before that it has no limit.
        let moving = self.walk(make, dt, still, visible);
        self.size = [host.w, host.h];
        // (The springs go on before the droplets are looked for: those that have just gone are still drawn in by one
        // step, and come back from there; those that have just come wait for the next frame.)
        let (has, row) = (self.drops != Drops::None, self.buds.len());
        let found = has != self.has_droplet || row != self.seated;
        (self.has_droplet, self.seated) = (has, row);
        moving || found
    }

    fn walk(&mut self, make: &Make, dt: f64, still: bool, visible: bool) -> bool {
        // The droplet splits off or melts in: the glass swells once, as under a hover.
        let had = self.had.replace(self.drops).unwrap_or(self.drops);
        self.poked |= had != self.drops;
        if make.swell && had != self.drops && had != Drops::None && self.drops != Drops::None {
            if self.has_droplet && self.drops == Drops::Merged && self.drop.x >= NOD_AT {
                self.nod_due = true;
            } else {
                self.play_nod();
            }
        }
        self.hear_text();
        let to = f64::from(u8::from(self.covering == Some(true)));
        let veiling = self.cover != to;
        if veiling {
            let speed = if to > 0.0 { OVER_TEXT[2] } else { OVER_TEXT[3] };
            self.cover += (to - self.cover) * (dt * speed).min(1.0);
            if still || (to - self.cover).abs() < 0.004 {
                self.cover = to;
                self.poked = true;
            }
        }
        let answering = self
            .adapting
            .as_mut()
            .is_some_and(|(a, ..)| a.step(dt, still));
        self.poked |= self.adapting.is_some() && (answering || self.answered);
        self.answered = answering;
        if still {
            let apart = self.has_droplet && self.drops == Drops::Apart;
            (self.press, self.grow_x, self.grow_y) = Default::default();
            self.drop = Spring::at(f64::from(u8::from(apart)));
            self.bud_springs.fill(self.drop);
            self.closing = if apart { 0.0 } else { 1.0 };
            self.scale = None;
            self.bend_from = f64::from(u8::from(self.hovered));
            (self.settle, self.nod, self.bend) = (0.0, 0.0, 0.0);
            self.nod_due = false;
            self.bent = None;
            self.poked |= self.fade != 1.0;
            self.fade = 1.0;
            return false;
        }
        let greeting = self.settle > 0.0;
        self.settle = (self.settle - dt).max(0.0);
        let nodding = self.nod > 0.0;
        self.nod = (self.nod - dt).max(0.0);
        let hov = f64::from(u8::from(self.hovered || greeting || nodding));
        // A pulse swells the glass as a press does, on top of the hover.
        let down = self.pressed || (make.swell && self.held) || greeting;
        let target = if down {
            PRESS_SCALE.min(self.max_scale())
        } else if hov > 0.0 {
            HOVER_SCALE.min(self.max_scale())
        } else {
            1.0
        };
        let a = self
            .press
            .step(f64::from(u8::from(down)), springs::PRESS, dt);
        let b = self.grow_x.step(hov, springs::HOVER_X, dt);
        let c = self.grow_y.step(hov, springs::HOVER_Y, dt);
        let mut scale = self.scale();
        let d = scale.step(target, springs::PRESS, dt);
        self.scale = Some(scale);
        let apart = self.drops == Drops::Apart && visible && !self.pressed;
        let row = self.seated > 0;
        let gone = f64::from(u8::from(apart));
        let mut e = self.has_droplet && {
            let t = match (row, apart) {
                (true, true) => springs::BUD_BODY,
                (true, false) => springs::BUD_IN,
                (false, true) => springs::DROPLET_OUT,
                (false, false) => springs::DROPLET_IN,
            };
            self.drop.step(gone, t, dt)
        };
        self.bud_clock = if row && apart {
            self.bud_clock + dt
        } else {
            0.0
        };
        if self.bud_springs.len() < self.seated {
            self.bud_springs.resize(self.seated, Spring::default());
        }
        for (i, s) in self.bud_springs.iter_mut().take(self.seated).enumerate() {
            let after = if i == 0 {
                0.0
            } else {
                bud::LEAD + (i - 1) as f64 * bud::STAGGER
            };
            let out = apart && self.bud_clock >= bud::WAIT + after;
            let t = if out {
                springs::BUD_OUT
            } else {
                springs::BUD_IN
            };
            e |= s.step(f64::from(u8::from(out)), t, dt) || (apart && !out);
        }
        self.closing = unit(self.closing + (if apart { -1.0 } else { 1.0 }) * dt * 12.0);
        if self.nod_due && (apart || self.drop.x < NOD_AT) {
            self.play_nod();
        }
        // The content follows the glass while the pulse lasts, and lets go as it settles.
        let (to, speed) = if greeting {
            (1.0, pulse_bend::IN)
        } else {
            (0.0, pulse_bend::OUT)
        };
        self.bend = unit(self.bend + (to - self.bend) * (dt * speed).min(1.0));
        if !greeting && self.bend < 0.004 {
            self.bend = 0.0;
        }
        let speed = if hov > self.bend_from {
            pulse_bend::EVEN
        } else {
            pulse_bend::BACK
        };
        self.bend_from = unit(self.bend_from + (hov - self.bend_from) * (dt * speed).min(1.0));
        let by = self.bend * pulse_bend::AMOUNT * 2.0 * HOVER_GROW;
        self.bent = (self.bend > 0.0).then(|| {
            [
                fixed(
                    1.0 + (by * (self.grow_x.x - self.bend_from) * self.size[1])
                        / self.size[0].max(1.0),
                    4,
                ),
                fixed(1.0 + by * (self.grow_y.x - self.bend_from), 4),
            ]
        });
        let fading = 1.0 - self.fade > 0.004;
        self.fade = if fading {
            self.fade + (1.0 - self.fade) * (dt * 14.0).min(1.0)
        } else {
            1.0
        };
        a || b
            || c
            || d
            || e
            || greeting
            || nodding
            || self.nod_due
            || self.bend > 0.0
            || fading
            || veiling
            || answering
    }

    fn bud_at(&self, i: usize) -> (f64, f64, f64) {
        let b = self.buds[i];
        let d = self
            .bud_springs
            .get(i)
            .map_or(0.0, |s| s.x)
            .min(1.0 + bud::OVERSHOOT);
        let grown = (bud::GROWN + i as f64 * bud::GROWN_STEP).min(1.0);
        let size = lerp(bud::SEED, 1.0, smooth(0.0, grown, d));
        let x = lerp(lerp(self.buds[0].x, b.x, unit(bud::FROM)), b.x, d);
        (x, size, d)
    }

    /// The lens of this frame. `stretch`: what a pull makes of it.
    pub fn lens(&self, make: &Make, host: &Host, stretch: Stretch) -> Option<Lens> {
        let (w, h) = (host.w, host.h);
        if w < 2.0 || h < 2.0 {
            return None;
        }
        // (Nothing there to paint it with: the original leaves such a host to its own CSS.)
        if (make.paints()).is_some_and(|p| p.fill[3] < 0.02 && p.border.is_none()) {
            return None;
        }
        let o = &make.optics;
        let dark = Self::is_dark(make, host.surface);
        let painted = make.paint.is_some() || make.painted.is_some();
        let dark_page = surface::luminance(host.surface) <= 0.5;
        let color = match self.colors {
            Some(c) if painted => mix(c, self.fade),
            _ => make
                .paints()
                .map(|p| over(host.surface, p.fill))
                .or(make.paint)
                .or(o.tint_color)
                .unwrap_or(if dark_page { o.dark_color } else { [1.0; 3] }),
        };
        let (border, outline) = match (painted, dark) {
            (true, _) => (self.lines.map(|l| (mix(l, self.fade), 1.0)), None),
            (_, true) => (o.dark.border.or(o.border), o.dark.outline.or(o.outline)),
            _ => (o.border, o.outline),
        };
        let border = border.filter(|b| b.1 > 0.0);
        let shortest = w.min(h);
        let px_corner = host.corners[0];
        let corner = (px_corner < shortest / 2.0 - 0.5).then_some(px_corner);
        let uneven = host.corners.iter().any(|r| (r - px_corner).abs() > 0.01);
        let corners = (corner.is_some() && uneven).then_some(host.corners);

        let p = self.press.x.clamp(-0.12, 1.15);
        let s = self.scale().x.max(0.5);
        let k = lerp(1.0, PRESS_SCALE.min(self.max_scale()), p) / s;
        let grow = (h * HOVER_GROW) / s;
        let row = self.row();
        let t = if self.has_droplet {
            self.drop.x.clamp(0.0, if row { 1.2 } else { 1.06 })
        } else {
            0.0
        };
        let bud_pull = match self.buds[..] {
            [a, b, ..] if self.side == Side::Row => {
                (w / 2.0 - (a.x - a.r - (b.x - b.r - a.x - a.r).max(0.0))).max(0.0)
            }
            _ => 0.0,
        };
        let (mut bud_rise, mut bud_side) = (0.0, 0.0);
        if let Some(b) = self.buds.first() {
            match self.side {
                Side::Row => {}
                Side::Above => bud_rise = (-h / 2.0 - (b.y - b.r)).max(0.0),
                Side::Beside if b.x < 0.0 => bud_side = -(-w / 2.0 - (b.x - b.r)).max(0.0),
                Side::Beside => bud_side = (b.x + b.r - w / 2.0).max(0.0),
            }
        }
        let pulls = if row {
            bud_pull * t
        } else {
            h * (1.0 + DROPLET_GAP) * t
        };
        let rise = bud_rise * (1.0 - t);
        let aside = bud_side.abs() * (1.0 - t);
        let sideways = if bud_side == 0.0 {
            0.0
        } else {
            bud_side.signum()
        };
        let sh = make.rest_height.unwrap_or(h).max(1.0);
        let hy = (h / 2.0) * k + grow * self.grow_y.x;
        let drop_x = (w / 2.0 - h / 2.0) * k
            + grow
                * lerp(
                    self.grow_x.x - self.grow_y.x,
                    self.grow_x.x * 0.5,
                    smooth(0.0, 0.15, t),
                );
        let swing = match self.buds.last() {
            Some(b) => ((b.x - (w / 2.0 - bud_pull)) * bud::OVERSHOOT).ceil() + 2.0,
            None => 0.0,
        };
        let reach = ((w / 2.0) * k + grow * self.grow_x.x).max(if !row && t > 0.001 {
            drop_x + hy
        } else {
            0.0
        });
        let (px, py) = (stretch.sx, stretch.sy);
        let most = if self.room > 0.0 {
            self.room
        } else if px == 1.0 && py == 1.0 {
            0.0
        } else if w.max(h) <= pull::SMALL_UNTIL {
            pull::SMALL_STRETCH_MAX
        } else {
            pull::STRETCH_MAX
        };
        let melt = if make.swell {
            (cohesion::softness(h) / 4.0).ceil() + 3.0
        } else {
            0.0
        };
        let casts = o.shadow > 0.0;
        let softly =
            (if make.swell { 34.0 } else { 34.0 * 0.6 }) * o.shadow_softness.max(0.05) * 1.5;
        let below = ((if make.swell { 22.0 } else { 22.0 * 0.5 }) * o.shadow_offset.max(0.0) * 1.6
            + softly)
            / DESIGN_HEIGHT;
        let beside = if casts && o.shadow_softness > 1.0 {
            ((sh * softly) / DESIGN_HEIGHT).ceil() + 8.0
        } else {
            0.0
        };
        let bezel_width = match (o.bend, o.bend_depth) {
            (Bend::Bezel, None) => (0.3 * shortest).min(36.0),
            (Bend::Bezel, Some(d)) => unit(d) * shortest / 2.0,
            _ => 0.0,
        };
        let bezel = (bezel_width > 0.0).then(|| Bezel {
            depth: bezel_width,
            bend: o.refraction.unwrap_or(2.0) * 0.5 * bezel_width,
            zoom: o.zoom,
            split: 0.2 * o.dispersion.unwrap_or(0.6).max(0.0),
            shine: o.rim_shine,
        });
        let outward = match bezel {
            Some(b) if b.bend < 0.0 => (-b.bend).ceil() + 2.0,
            _ => 0.0,
        };
        let other = make
            .dark_surface
            .filter(|_| dark && make.surface != Surface::Liquid);
        let kind = other.unwrap_or(make.surface);
        let mut face = (kind != Surface::Liquid && !painted)
            .then(|| surface::face(kind, [w, sh], dark, make.floating, make.amount));
        if let Some(face) = &mut face
            && make.looked
        {
            face.squircle = true;
            face.tint = make.dyed();
            if let Some((a, ..)) = &self.adapting {
                a.apply(face, make.dyed().and_then(|(c, a)| labels_on(c, a)));
            }
        }
        let face_room = face.as_ref().map_or(0.0, |x| {
            let far = FROST.max(x.frost.unwrap_or(0.0)).max(x.shadow.sigma);
            (2.5 * far).ceil() + 2.0
        });
        let frame = (face.is_none() && o.frame && !painted).then(|| surface::frame(dark, 1.0));
        let frame_room = match (&frame, make.fixed_width) {
            (None, _) => 0.0,
            (Some(_), true) => 14.0,
            (Some(_), false) => 26.0,
        };
        let beside_for = |stretch: f64| {
            [
                8.0,
                face_room,
                frame_room,
                (reach * (1.0 + stretch) - w / 2.0 + 2.0).ceil(),
                melt,
                swing,
                beside,
                outward,
                if bud_side == 0.0 {
                    0.0
                } else {
                    bud_side.abs().ceil() + 10.0
                },
            ]
            .into_iter()
            .fold(0.0, f64::max)
        };
        let above_for = |stretch: f64| {
            [
                10.0,
                face_room,
                frame_room,
                (hy * (1.0 + stretch) - h / 2.0 + 2.0).ceil(),
                melt,
                (beside / 3.0).ceil(),
                outward,
                if bud_rise == 0.0 {
                    0.0
                } else {
                    bud_rise.ceil() + 10.0
                },
            ]
            .into_iter()
            .fold(0.0, f64::max)
        };
        let pad_x = beside_for(most);
        let above = above_for(most);
        let pad_bottom = match &face {
            Some(x) => face_room + x.shadow.y,
            None if !casts => above,
            None => {
                (sh * (below + 0.08).max(0.8) + 4.0).round() + if beside > 0.0 { 8.0 } else { 0.0 }
            }
        }
        .max(outward);
        let slack = make.slack[0] > 0.0 || make.slack[1] > 0.0;
        let grain = 24.0;
        let pad_top = above
            + if slack {
                (grain - ((h.ceil() + above + pad_bottom) % grain)) % grain
            } else {
                0.0
            };
        let room = if most > 0.0 {
            [pad_x - beside_for(0.0), above - above_for(0.0)]
        } else {
            [0.0; 2]
        };
        let spare = if make.slack[0] > 0.0 && !make.fixed_width {
            (128.0 - ((w.ceil() + 2.0 * pad_x) % 128.0)) % 128.0
        } else {
            0.0
        };
        let pc = unit(self.press.x);
        let to = sh / DESIGN_HEIGHT;
        let bevel = lerp(DESIGN_HEIGHT * 0.42, 62.0, pc);
        let rounder = hy / (h / 2.0);
        let radius = corner.map_or(999.0, |c| c * rounder);
        let over = if make.covers || face.as_ref().is_some_and(|x| x.kit_light.is_some()) {
            self.cover
        } else {
            0.0
        };
        let tint = lerp(make.tint, make.tint.max(OVER_TEXT[0]), over);
        let own = unit(o.dark.tint.filter(|_| dark).unwrap_or(tint));
        let blur = lerp(make.blur, make.blur.max(OVER_TEXT[1]), over);
        if let Some(x) = &mut face
            && x.kit_light.is_some()
        {
            x.kit_light = Some(own);
        }
        let strength = o.light.clamp(0.0, 3.0).max(1e-4);
        let bridge = h * 0.34 * py * smooth(0.0, 0.15, t) * (1.0 - smooth(0.8, 1.0, t));
        let dip = (hy * py).hypot((pulls * k * px) / 2.0) - hy * py;
        let droplets = (0..self.buds.len())
            .filter_map(|i| {
                let (x, size, d) = self.bud_at(i);
                let b = self.buds[i];
                (d > 0.001).then(|| {
                    let soft =
                        sh * bud::SOFTNESS * smooth(0.0, 0.15, d) * (1.0 - smooth(0.8, 1.0, d));
                    Droplet {
                        x,
                        y: b.y + rise / 2.0,
                        r: b.r * size,
                        k: soft * (1.0 - 0.6 * self.closing),
                    }
                })
            })
            .collect();
        let droplet = if !row && t > 0.001 {
            Droplet {
                x: drop_x * px,
                y: 0.0,
                r: hy * py,
                k: lerp(bridge, bridge.min(4.0 * dip), self.closing),
            }
        } else {
            Droplet::default()
        };
        let depth = o.bend_depth.unwrap_or(1.0).max(0.05);
        let has_frost = face.as_ref().map(|x| x.frost.unwrap_or(FROST));
        let middle = host.middle();
        let mut tuned = o.tune;
        tuned.bend_depth = o.bend_depth.unwrap_or(1.0);
        Some(Lens {
            left: -pad_x,
            top: -pad_top,
            width: w + 2.0 * pad_x + spare,
            height: h + pad_top + pad_bottom,
            room,
            unit: to,
            cx: pad_x + w / 2.0,
            cy: pad_top + h / 2.0 - rise / 2.0,
            hx: ((w / 2.0 - pulls / 2.0) * k + grow * self.grow_x.x) * px + aside / 2.0,
            hy: hy * py + rise / 2.0,
            radius,
            corners: corners.map(|c| c.map(|r| r * rounder)),
            body_x: (-pulls / 2.0) * k * px + (sideways * aside) / 2.0,
            droplet,
            droplets,
            blob: None,
            bevel: corner.map_or(bevel, |_| bevel.min((radius / to) * 1.2)) * o.bevel.max(0.05),
            band: if corner.is_none() || self.has_droplet {
                0.0
            } else {
                bevel * 0.35 * depth
            },
            shadow: (0.12 * lerp(0.55, 1.0, pc) * o.shadow.max(0.0)) / strength,
            shadow_softness: 34.0 * lerp(0.6, 1.0, pc) * o.shadow_softness.max(0.05),
            shadow_offset: 22.0 * lerp(0.5, 1.0, pc) * o.shadow_offset.max(0.0),
            shadow_flush: o.shadow_flush,
            strength,
            tune: tuned,
            color,
            border: border.map(|(c, _)| c),
            border_alpha: border.map_or(1.0, |(_, a)| unit(a)),
            border_width: if painted { 1.0 } else { o.border_width },
            outline: outline.filter(|l| l.1 > 0.0),
            surface: host.surface,
            edge_clear: 0.2,
            cursor_light: o.cursor_light,
            pointer_light: o.pointer_light,
            reflection: (!painted).then_some(sh),
            refraction: (!painted).then(|| Refraction {
                refract: lerp(44.0, 37.0, pc) * o.refraction.unwrap_or(1.0).max(0.0),
                magnify: o.magnify.max(0.0),
                dispersion: o.dispersion.unwrap_or(0.12).max(0.0),
                blur_center: o.clear_blur.max(0.0),
                blur_edge: o.clear_blur_edge.max(0.0),
                frost: if has_frost.is_some() { 0.0 } else { own },
                blur: has_frost.unwrap_or(blur),
                blur_mix: o.frost_mix,
                radial: if o.bend == Bend::Radial {
                    0.065 * o.refraction.unwrap_or(1.0).max(0.0)
                } else {
                    0.0
                },
                bezel,
                tab: None,
            }),
            face,
            frame,
            glow: None,
            screen: [middle[0] + stretch.x, middle[1] + stretch.y],
            scale: s,
            stretched: [1.0; 2],
            // (The body that reaches up over a droplet has its middle over the host's; the canvas stays.)
            aside: [0.0, rise / 2.0],
            lifted: rise / 2.0,
        })
    }
}
