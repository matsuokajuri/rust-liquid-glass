//! Surfaces that open out of a control: menus, lists, popovers. The control's glass and the surface are one body.
//! Ported line by line from `glass-popup.tsx`, with its three openings: `stretch`, `morph` and `grow`.
// MIT, https://github.com/bilalgursen/liquid-glass

use std::f64::consts::TAU;

use super::css::{EASE_OUT, QUICK_OUT};
use super::engine::Borne;
use super::layer::{Host, fixed};
use super::place::{Side, Spot};
use super::press::Stretch;
pub use super::scene::Rect;
use super::spring::{
    GLOW, GLOW_SMALL, Glow, MORPH_GLOW, MORPH_GLOW_SMALL, Spring, Tune, lerp, smooth, springs,
    tune, unit,
};
use super::surface::{self, FROST, PANEL_DARK, Surface};
use super::view::{
    Blob, DESIGN_HEIGHT, Droplet, Glowing, Halo, Lens, Material, Refraction, Rgb, Tuning,
};

const TINT: f64 = 0.6;
/// CARD: the glass of everything that opens over the page.
mod card {
    pub const TINT: f64 = 0.6;
    pub const BLUR: f64 = 10.25;
    pub const FROST_MIX: f64 = 0.89;
    pub const FROST_EDGE: f64 = 1.15;
    pub const SATURATION: f64 = 1.5;
    pub const BEND_CURVE: f64 = 12.0;
    pub const BEND_DEPTH: f64 = 0.7;
}
/// `PANEL_DARK.liquid` in glass-surface.tsx: the dark tint of a surface out of a control of `liquid` glass.
pub const PANEL_DARK_LIQUID: (Rgb, f64) = ([0.0; 3], 0.6);
/// Under a control painted in its own colour, the surface's tint covers this much.
const FILLED: f64 = 0.92;
const FACE_SPREAD: f64 = 56.0;
const TRIGGER_PAD: f64 = 16.0;
/// How far the control's canvas reaches past the seam, under the surface's, so no line shows where they meet.
const SEAM_OVERLAP: f64 = 1.0;
const PAD: f64 = 28.0;
const PAD_BOTTOM: f64 = 56.0;
const LAST_STAGGERED_PLACE: f64 = 7.0;
const LIST_OUT: f64 = 0.07;
const ATTACH: Tune = tune(28.0, 1.0);
const LET_GO: Tune = tune(16.0, 1.0);
const NEAR_EDGE: f64 = 0.3;
const PRESS_SCALE: f64 = 1.08;
const HOVER_SCALE: f64 = 1.04;
const HOVER_GROW: f64 = 0.08;
const MAX_GROW_PX: f64 = 6.0;
const SETTLE: f64 = 0.16;
const MAX_STRETCH: f64 = 1.06;

/// GOOEY in engine.ts: the stretch.
mod gooey {
    pub const WEIGHT: f64 = 6.0;
    pub const OPEN_SPEED: f64 = 11.0;
    pub const OPEN_DAMPING: f64 = 1.0;
    pub const CLOSE_SPEED: f64 = 26.0;
    pub const DETACH_AT: f64 = 0.1;
    pub const SNAP_SPEED: f64 = 5.6;
    pub const NECK_SOFTNESS: f64 = 50.0;
    pub const NECK_PULL: f64 = 11.0;
    pub const KICK: f64 = 6.0;
    pub const RECOIL_SPEED: f64 = 4.0;
    pub const RECOIL_DAMPING: f64 = 1.0;
    pub const TRIGGER_JOLT: f64 = 0.0;
    pub const PANEL_JOLT: f64 = 0.0;
    pub const TRIGGER_SAG: f64 = 6.0;
    pub const ITEMS_AT: f64 = 0.85;
    pub const ITEMS_GAP: f64 = 0.06;
    pub const ITEMS_FADE: f64 = 0.22;
    pub const SMALL_NECK_SOFTNESS: f64 = 14.0;
    pub const SMALL_EDGE_FADE: f64 = 1.0;
    pub const SMALL_EDGE_REACH: f64 = 0.5;
    pub const SMALL_NECK: f64 = 0.6;
    pub const SMALL_NECK_WIDE: f64 = 1.2;
}

/// MORPH in engine.ts: the control becomes the surface.
mod morph {
    pub const OPEN_SPEED: f64 = 30.0;
    pub const OPEN_DAMPING: f64 = 1.0;
    pub const CROSS_SPEED: f64 = 16.0;
    pub const CROSS_DAMPING: f64 = 0.58;
    pub const CALM_SPEED: f64 = 12.0;
    pub const LABEL_OUT: f64 = 0.02;
    pub const CONTENT_FADE: f64 = 0.75;
    pub const CONTENT_BLUR: f64 = 5.5;
    pub const ZOOM: f64 = 1.0;
    pub const SEED: f64 = 1.0;
    pub const CORNERS_FROM: f64 = 0.3;
    pub const WEIGHT: f64 = 8.0;
    pub const KICK: f64 = 8.0;
    pub const SWING_SPEED: f64 = 17.5;
    pub const SWING_DAMPING: f64 = 0.6;
    pub const THROW: f64 = 80.0;
    pub const OPEN_DELAY: f64 = 0.1;
    pub const DROP: f64 = 60.0;
    pub const DROP_DELAY: f64 = 0.2;
    pub const DROP_SPEED: f64 = 9.0;
    pub const DROP_DAMPING: f64 = 1.0;
    pub const CLOSE_SPEED: f64 = 14.0;
    pub const CLOSE_FADE: f64 = 0.12;
    pub const CLOSE_GLOW_REACH: f64 = 1.0;
    pub const FROST_FROM: f64 = 0.0;
    pub const FROST_TO: f64 = 0.05;
}

/// MENU in engine.ts: the control's outline grows into the surface's.
mod menu {
    pub const OPEN: [f64; 2] = [0.94, 0.18];
    pub const CLOSE: [f64; 2] = [0.56, 0.1];
    pub const REACH: [f64; 2] = [0.43, 0.47];
    pub const SIZE: [f64; 2] = [0.33, 0.0];
    pub const REACH_ACROSS: [f64; 2] = [0.54, 0.28];
    pub const SIZE_ACROSS: [f64; 2] = [0.58, 0.2];
    pub const ROUND: f64 = 0.5;
    pub const ROUND_FROM: f64 = 0.55;
    pub const ROUND_UNTIL: f64 = 0.85;
    pub const LABEL_FROM: f64 = 0.01;
    pub const LABEL_TO: f64 = 0.12;
    pub const LABEL_BLUR: f64 = 3.0;
    pub const CONTENT_FROM: f64 = 0.3;
    pub const CONTENT_TO: f64 = 0.7;
    pub const CLOSE_FADE: f64 = 0.12;
    pub const CONTENT_BLUR: f64 = 8.0;
    pub const CONTENT_ZOOM: f64 = 0.22;
    pub const CONTENT_ZOOM_FROM: f64 = 0.45;
    pub const FROST_FROM: f64 = 0.0;
    pub const FROST_TO: f64 = 0.3;
}

/// QUICK in engine.ts: how much faster each motion plays, opening and closing (for the growing one: its two periods).
const QUICK_STRETCH: [f64; 2] = [2.12, 1.12];
const QUICK_MORPH: [f64; 2] = [3.4, 2.08];
const QUICK_MENU: [f64; 2] = [0.4, 0.27];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Opening {
    Stretch,
    Morph,
    #[default]
    Grow,
}

/// The surface that is open: where it lies, its corners, where its list lies, and how many items that holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub at: Rect,
    pub radius: f64,
    pub list: Rect,
    pub items: usize,
    /// Where it is placed against its control, on every frame. `None`: `at` and `list` are set by hand.
    pub spot: Option<Spot>,
}

impl Panel {
    /// A surface of this size, whose list lies at `list` in it. (The list's box is read as the browser gives it, in whole px.)
    pub fn new(size: [f64; 2], radius: f64, list: Rect, items: usize, spot: Spot) -> Self {
        Self {
            at: Rect::new(0.0, 0.0, size[0], size[1]),
            radius,
            list: Rect::new(whole(list.x), whole(list.y), whole(list.w), whole(list.h)),
            items,
            spot: Some(spot),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Moment {
    t: f64,
    open: f64,
    bridge: f64,
    rc: f64,
    reveal: f64,
    snapped: bool,
}

#[derive(Clone, Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Popup {
    pub opening: Opening,
    /// `from: 'bottom'`: which way a morphing surface comes into place.
    pub from_bottom: bool,
    pub quick: bool,
    /// What the control is made of. (The surface is frosted on every one of them.)
    pub kind: Surface,
    /// `data-glass-fill`: the control is painted in this colour, and the surface follows it.
    pub fill: Option<Rgb>,
    pub host: Option<Host>,
    /// How far down the control lies in an element of its component's own (a field under its label).
    pub down: f64,
    /// The part of the control the surface is placed against, at rest: in a button group the item that opens it.
    pub item: Option<Rect>,
    pub panel: Option<Panel>,
    /// `data-open`: it is open, or on its way.
    pub wanted: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub held: bool,
    /// Turned by a key: there or gone at once, with no motion.
    pub by_key: bool,
    /// The surface came a frame late: the next frame takes one step more.
    pub late: bool,

    open: Spring,
    bridge: Spring,
    recoil: Spring,
    cross: Spring,
    calm: Spring,
    edge_a: Spring,
    size_a: Spring,
    edge_x: Spring,
    size_x: Spring,
    waited: f64,
    drop: Spring,
    landed: bool,
    sw_press: Spring,
    sw_x: Spring,
    sw_y: Spring,
    sw_scale: Option<Spring>,
    glow: Spring,
    glow_spread: Spring,
    glow_at: [f64; 2],
    glow_hold: f64,
    glow_wide: bool,
    glow_list: bool,
    glow_level: f64,
    glow_small: f64,
    was_open: bool,
    settle: f64,
    not_shut: bool,
    pub moving: bool,
    joined: bool,
    was_joined: bool,
    pushed: bool,
    snapped: bool,
    rec: Vec<Moment>,
    rec_t: f64,
    rewind: Option<f64>,
    panel_drawn: bool,
    dir: f64,
    reveal: f64,
    out: f64,
    /// Back in the control: the surface may leave the page.
    pub gone: bool,
    /// For how many frames a surface that shut at once has been on its way out ([`LEAVING`]), and until when something in
    /// it still changes, for which it waits (seconds).
    leaving: u32,
    pub busy: f64,
    /// The shadow under the surface as it was last drawn ([`Carry::shadow`]).
    cast: Option<(Rect, f64, f64)>,
    /// The control's box as it is now, and the height it had on the frame before: UI SDK writes that one on the
    /// surface (`--anchor-height`) after the glass has been drawn.
    anchor: Option<Rect>,
    tall: f64,
    /// The side the surface landed on.
    pub side: Side,
    /// How far the surface on the page is from where its glass was worked out (the lag of `--anchor-height`).
    pub slip: [f64; 2],
    /// `--glass-sway-…` as they were last written ([`nod_styles`]).
    nodded: Option<[f64; 3]>,
    /// `data-glass-label=in`: when the letters of a morphing control's label began to come back, and what time it is.
    spelt: Option<f64>,
    pub now: f64,
    /// It has come to rest on this frame, and the content is still where the last one has carried it.
    pub left: bool,
    /// The surface itself is on its way: its glass is drawn on every frame.
    pub moves: bool,
    /// Its control stood elsewhere on the last frame than on the one before it. That changes the style of the surface
    /// (`--anchor-height` and so on), for which its glass is drawn once more; and the same of this frame.
    pub again: bool,
    shifted: bool,
    /// How often that had been read again when it was last drawn (`View::read`).
    pub read: u32,
    still: bool,
    /// How many choices were made in the list.
    picks: u32,
    told: Told,
}

/// What has the original read its two glasses again (`dirty`) as it changes: a press or a hover begins or ends, the
/// surface opens, shuts, lands, comes, goes, is another size or on another side, a choice is made in it, the control is
/// made of something else.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Told([bool; 5], Option<[f64; 2]>, Side, Surface, u32);

/// How the control's label and the surface's list move with the glass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carry {
    /// The label: how far it sways down, its squash across and down, its opacity and its blur.
    pub sway: [f64; 3],
    pub label: f64,
    pub label_blur: f64,
    /// The light on the label, and on the list ([`lit`]).
    pub label_lit: f64,
    pub list_lit: f64,
    /// Seconds since the label's letters began to come back in ([`letter`]).
    pub spelt: Option<f64>,
    /// The list: how far it is moved, its zoom, its cut (`inset()` top, right, bottom, left, and its corners, in the list's own px), its blur and its opacity.
    pub ride: [f64; 2],
    pub zoom: [f64; 2],
    pub clip: Option<[f64; 6]>,
    pub soft: f64,
    pub out: f64,
    /// Seconds since the first item started to come in.
    pub items: f64,
    /// `data-glass-arriving`: the items still rise into place, and the list shows nothing past its own box.
    pub arriving: bool,
    /// `data-glass-morphing`: the label is on its way out or gone, its letters and icons at once.
    pub morphing: bool,
    /// Reduced motion: the letters and icons of a control are never hidden, and its icons are fully opaque
    /// (`opacity:1!important`).
    pub still: bool,
    /// The shadow under the surface: its box, its corners, its opacity.
    pub shadow: Option<(Rect, f64, f64)>,
}

impl Default for Carry {
    fn default() -> Self {
        Self {
            sway: [0.0, 1.0, 1.0],
            label: 1.0,
            label_blur: 0.0,
            label_lit: 0.0,
            list_lit: 0.0,
            spelt: None,
            ride: [0.0; 2],
            zoom: [1.0; 2],
            clip: None,
            soft: 0.0,
            out: 0.0,
            items: 0.0,
            arriving: false,
            morphing: false,
            still: false,
            shadow: None,
        }
    }
}

impl Carry {
    /// Whether the label goes through a `filter`. (A browser makes the canvas below it a layer by itself then.)
    pub(crate) fn filters(&self) -> bool {
        self.morphing || lit(self.label_lit).is_some()
    }
}

/// SOFT_MIN: the blur ends at this many device px instead of thinning to nothing.
const SOFT_MIN: f64 = 2.0;

/// `litAt`: what the light does to the content it reaches, for its strength there ([`Carry::label_lit`]):
/// its `brightness()`, and the white bloom around it, `drop-shadow(0 0 … rgb(255 255 255 / …))`: its
/// deviation and its alpha. `None`: too weak to show.
pub fn lit(a: f64) -> Option<(f64, [f64; 2])> {
    (a >= 0.02).then(|| {
        let k = a.min(1.0);
        (1.0 + a * 0.55, [7.0 * k, 0.65 * (a / 2.0).min(1.0)])
    })
}

/// With reduced motion a surface that shuts leaves the page this many frames later: UI SDK first has a look at whether
/// anything in it still moves. (Else that waits for an animation of the kit's own, which ends as the glass has landed.)
const LEAVING: u32 = 3;

/// Sixty letters have come back by then.
const SPELLING: f64 = 1.0;

/// `glass-char`: the opacity, the blur and the brightness of the letter at this place of a label that
/// has been coming back for `t` seconds. `delay`: its `--glass-at`.
pub fn letter(t: f64, place: usize, delay: f64, quick: bool) -> [f64; 3] {
    let t = t - delay;
    let (long, curve) = if quick {
        (0.25, QUICK_OUT)
    } else {
        (0.4, EASE_OUT)
    };
    let k = curve.at((t - place as f64 * 0.01) / long);
    [k, 10.0 * (1.0 - k), k]
}

/// `--glass-in` of an item of a stretching list: how far it has come in, by its place in the queue
/// and the seconds since the first one started ([`Carry::items`]). It is that opaque, and
/// `6 × (1 − it)` px below its place.
pub fn arrived(items: f64, place: usize) -> f64 {
    unit((items - (place as f64).min(LAST_STAGGERED_PLACE) * gooey::ITEMS_GAP) / gooey::ITEMS_FADE)
}

fn reveal_end(place: f64) -> f64 {
    place.min(LAST_STAGGERED_PLACE) * gooey::ITEMS_GAP + gooey::ITEMS_FADE
}

struct Body {
    cx: f64,
    cy: f64,
    hx: f64,
    hy: f64,
}

#[derive(Clone, Copy)]
struct Shaped {
    cx: f64,
    cy: f64,
    hx: f64,
    hy: f64,
    r: f64,
}

struct Lighting {
    x: f64,
    y: f64,
    r: f64,
    amount: f64,
    on_blob: bool,
    spill: f64,
}

/// What one frame measures.
pub struct Shape {
    a: Rect,
    c: Option<Rect>,
    sc: f64,
    stretch: Stretch,
    body: Body,
    blob: Option<Blob>,
    t: f64,
    card: f64,
    out: f64,
    sway: [f64; 3],
    ride: f64,
    lit: Option<Lighting>,
    morph: Option<(Shaped, [f64; 2])>,
    grown: Option<(Shaped, bool, f64)>,
    parted: bool,
}

impl Shape {
    /// The two canvases still draw one shape.
    pub fn together(&self) -> bool {
        !self.parted && self.morph.is_none()
    }
}

impl Popup {
    fn way(&self) -> f64 {
        if self.from_bottom { -1.0 } else { 1.0 }
    }

    fn sw_scale(&self) -> Spring {
        self.sw_scale.unwrap_or(Spring::at(1.0))
    }

    /// How much the control is scaled.
    pub fn grow(&self) -> f64 {
        self.sw_scale().x
    }

    /// Shut, the control is a button: it can be pulled.
    pub fn shut(&self) -> bool {
        !self.wanted && self.open.x < 0.004
    }

    fn max_scale(&self) -> f64 {
        1.0 + (2.0 * MAX_GROW_PX) / self.host.map_or(1.0, |h| whole(h.w)).max(1.0)
    }

    fn morphs(&self) -> bool {
        self.opening == Opening::Morph
    }

    pub fn grows(&self) -> bool {
        self.opening == Opening::Grow
    }

    fn glow_tune(&self) -> Glow {
        if self.morphs() {
            Glow::between(MORPH_GLOW, MORPH_GLOW_SMALL, self.glow_small)
        } else {
            Glow::between(GLOW, GLOW_SMALL, self.glow_small)
        }
    }

    /// Light at `at`, measured from the control's middle as it is now.
    fn light(&mut self, at: [f64; 2], gain: f64, in_list: bool, wide: bool) {
        let Some(host) = self.host else { return };
        if self.grows() && in_list {
            return;
        }
        if self.glow.x < 0.08 {
            self.glow_spread = Spring::at(0.0);
        }
        self.glow_at = at;
        self.glow_small = smallness(whole(host.w), whole(host.h));
        let t = self.glow_tune();
        let more = gain * if in_list { t.select } else { 1.0 };
        self.glow_level = (self.glow.x.max(0.0) + more).min(t.stack);
        self.glow_wide = wide && !self.grows();
        self.glow_list = in_list;
        self.glow_hold = t.hold;
    }

    /// A press on the control: `at` from its middle as it is now, `shown` its size as it is now.
    pub fn press(&mut self, at: [f64; 2], shown: [f64; 2]) {
        self.pressed = true;
        let at = [0, 1].map(|i| at[i].clamp(-shown[i] / 2.0, shown[i] / 2.0));
        let wide = !self.wanted;
        self.light(at, 1.0, false, wide);
    }

    /// A press on an item in the list, at this place on the page.
    pub fn pick_at(&mut self, at: [f64; 2]) {
        self.picks = self.picks.wrapping_add(1);
        let Some([x, y]) = self.host.map(|h| h.middle()) else {
            return;
        };
        self.light([at[0] - x, at[1] - y], 1.0, true, false);
    }

    fn step_glow(&mut self, dt: f64) -> bool {
        let opening = self.glow_wide && self.wanted;
        let t = self.glow_tune();
        let on = if opening {
            self.open.x < t.cover_until
        } else {
            self.pressed || self.held || self.glow_hold > 0.0
        };
        self.glow_hold -= dt;
        // (Steps that add up to the hold exactly end it, whatever their sum is off by.)
        if self.glow_hold < 1e-9 {
            self.glow_hold = 0.0;
        }
        let speed = match (on, opening) {
            (true, _) => t.rise_speed,
            (_, true) => t.cover_fade_speed,
            _ => t.fade_speed,
        };
        let to = if on { self.glow_level } else { 0.0 };
        let a = self.glow.step(to, tune(speed, 1.0), dt);
        let wide = f64::from(u8::from(on || self.glow.x > 0.004));
        let b = self.glow_spread.step(wide, tune(t.spread_speed, 1.0), dt);
        self.glow_hold > 0.0 || a || (b && self.glow.x > 0.004)
    }

    fn step_swell(&mut self, dt: f64, still: bool) -> bool {
        let shut = self.shut();
        if still {
            (self.sw_press, self.sw_x, self.sw_y) = Default::default();
            self.sw_scale = None;
            (self.glow, self.glow_spread) = Default::default();
            (self.glow_hold, self.settle) = (0.0, 0.0);
            self.not_shut = !shut;
            self.spelt = None;
            return false;
        }
        if shut && self.not_shut {
            if self.morphs() {
                self.spelt = Some(self.now);
            } else {
                self.settle = SETTLE;
            }
        }
        if !shut {
            self.spelt = None;
        }
        self.not_shut = !shut;
        let greeting = self.settle > 0.0;
        self.settle = (self.settle - dt).max(0.0);
        let hov = f64::from(u8::from((self.hovered || greeting) && shut));
        let down = (self.pressed || self.held) && shut;
        let target = if down {
            PRESS_SCALE.min(self.max_scale())
        } else if hov > 0.0 {
            HOVER_SCALE.min(self.max_scale())
        } else {
            1.0
        };
        let a = self
            .sw_press
            .step(f64::from(u8::from(down)), springs::PRESS, dt);
        let b = self.sw_x.step(hov, springs::HOVER_X, dt);
        let c = self.sw_y.step(hov, springs::HOVER_Y, dt);
        let mut scale = self.sw_scale();
        let d = scale.step(target, springs::PRESS, dt);
        self.sw_scale = Some(scale);
        let e = self.step_glow(dt);
        a || b || c || d || e || greeting
    }

    fn step_items(&mut self, goal: bool, dt: f64, still: bool, fixed: Option<f64>) -> bool {
        let Some(panel) = self.panel else {
            return false;
        };
        let to = f64::from(u8::from(goal));
        if self.grows() || self.morphs() {
            let (from, until, x, fade) = if self.grows() {
                (
                    menu::CONTENT_FROM,
                    menu::CONTENT_TO,
                    self.open.x,
                    menu::CLOSE_FADE,
                )
            } else {
                (0.0, morph::CONTENT_FADE, self.calm.x, morph::CLOSE_FADE)
            };
            let follows = if still {
                to
            } else {
                smooth(from, until, unit(x))
            };
            self.out = if !still && !goal {
                follows.min((self.out - dt / fade).max(0.0))
            } else {
                follows
            };
            self.reveal = if self.out > 0.0 { 99.0 } else { 0.0 };
            return false;
        }
        if let Some(reveal) = fixed {
            self.reveal = reveal;
            self.out = (self.out - dt / LIST_OUT).max(0.0);
        } else if still {
            self.reveal = if goal { 99.0 } else { 0.0 };
            self.out = to;
        } else if goal {
            self.out = 1.0;
            if self.open.x > gooey::ITEMS_AT {
                self.reveal = (self.reveal + dt).min(99.0);
            }
        } else {
            self.out = (self.out - dt / LIST_OUT).max(0.0);
            if self.out == 0.0 {
                self.reveal = 0.0;
            }
        }
        if goal {
            self.reveal < reveal_end(panel.items as f64)
        } else {
            self.out > 0.0
        }
    }

    fn advance(&mut self, mut dt: f64, still: bool) -> bool {
        let goal = self.wanted;
        let to = f64::from(u8::from(goal));
        let live = self.panel.is_some();
        if still {
            for s in [
                &mut self.open,
                &mut self.cross,
                &mut self.calm,
                &mut self.drop,
                &mut self.edge_a,
                &mut self.size_a,
                &mut self.edge_x,
                &mut self.size_x,
            ] {
                *s = Spring::at(to);
            }
            (self.bridge, self.recoil) = Default::default();
            self.step_items(goal, dt, true, None);
            self.rec.clear();
            self.rewind = None;
            self.leaving = if goal { 0 } else { self.leaving + 1 };
            let rested = self.leaving >= LEAVING && self.now >= self.busy;
            self.gone = !goal && (rested || !self.still);
            self.moving = false;
            return false;
        }
        if goal {
            (self.gone, self.leaving) = (false, 0);
        }
        if goal && self.open.x == 0.0 && !self.pushed {
            if !self.pressed && self.glow_hold == 0.0 && self.glow.x < 0.08 {
                self.light([0.0; 2], 1.0, false, true);
            }
            self.rec.clear();
            self.rec_t = 0.0;
        }
        match self.opening {
            Opening::Grow => self.advance_grow(dt, goal, live),
            Opening::Morph => {
                if self.quick {
                    dt *= QUICK_MORPH[usize::from(!goal)];
                }
                self.advance_morph(dt, goal)
            }
            Opening::Stretch => {
                if self.quick {
                    dt *= QUICK_STRETCH[usize::from(!goal)];
                }
                self.advance_stretch(dt, goal, live)
            }
        }
    }

    fn advance_grow(&mut self, dt: f64, goal: bool, live: bool) -> bool {
        self.pushed = goal;
        let to = f64::from(u8::from(goal));
        if goal && !live {
            self.moving = true;
            return true;
        }
        let of = |period: f64, bounce: f64| tune(TAU / period.max(0.05), 1.0 - bounce);
        let spring = match (goal, self.quick) {
            (true, false) => of(menu::OPEN[0], menu::OPEN[1]),
            (true, true) => of(QUICK_MENU[0], menu::OPEN[1]),
            (false, false) => of(menu::CLOSE[0], menu::CLOSE[1]),
            (false, true) => of(QUICK_MENU[1], menu::CLOSE[1]),
        };
        let pace = if self.quick {
            QUICK_MENU[0] / menu::OPEN[0]
        } else {
            1.0
        };
        let own = |[period, bounce]: [f64; 2]| {
            if goal {
                of(period * pace, bounce)
            } else {
                spring
            }
        };
        self.moving = self.open.step(to, spring, dt)
            | self.edge_a.step(to, own(menu::REACH), dt)
            | self.size_a.step(to, own(menu::SIZE), dt)
            | self.edge_x.step(to, own(menu::REACH_ACROSS), dt)
            | self.size_x.step(to, own(menu::SIZE_ACROSS), dt);
        self.step_items(goal, dt, false, None);
        if !goal && self.open.x <= 0.012 && self.open.v.abs() <= 0.15 {
            (self.open, self.edge_a, self.size_a) = Default::default();
            (self.edge_x, self.size_x) = Default::default();
            if !self.landed {
                self.landed = true;
                self.step_items(false, dt, true, None);
                self.gone = true;
            }
            self.moving = false;
        } else {
            self.landed = false;
        }
        self.moving
    }

    fn advance_morph(&mut self, dt: f64, goal: bool) -> bool {
        let to = f64::from(u8::from(goal));
        let back = tune(morph::CLOSE_SPEED, 1.0);
        if goal && !self.pushed {
            self.pushed = true;
            if self.open.x > 0.02 {
                self.waited = morph::OPEN_DELAY.max(morph::DROP_DELAY);
            } else {
                self.waited = 0.0;
                self.recoil.v += morph::KICK / morph::WEIGHT;
            }
        }
        if !goal {
            self.pushed = false;
        }
        let held = goal && self.waited < morph::OPEN_DELAY;
        if goal {
            self.waited += dt;
        }
        let of = |omega: f64, zeta: f64| if goal { tune(omega, zeta) } else { back };
        let m1 = held
            || self
                .open
                .step(to, of(morph::OPEN_SPEED, morph::OPEN_DAMPING), dt);
        let m2 = held
            || self
                .cross
                .step(to, of(morph::CROSS_SPEED, morph::CROSS_DAMPING), dt);
        let m3 = held || self.calm.step(to, of(morph::CALM_SPEED, 1.0), dt);
        let falls = goal && self.waited >= morph::DROP_DELAY;
        let m5 = (goal && !falls)
            || self
                .drop
                .step(to, of(morph::DROP_SPEED, morph::DROP_DAMPING), dt);
        let swing = of(
            morph::SWING_SPEED / morph::WEIGHT.sqrt(),
            morph::SWING_DAMPING,
        );
        let mut m4 = self.recoil.step(0.0, swing, dt);
        if m4 && self.recoil.x.abs() < 0.006 && self.recoil.v.abs() < 0.02 {
            self.recoil = Spring::default();
            m4 = false;
        }
        self.step_items(goal, dt, false, None);
        if !goal && self.open.x.max(self.cross.x).max(self.calm.x) < 0.004 {
            (self.open, self.cross, self.calm, self.drop) = Default::default();
            if !m4 {
                self.recoil = Spring::default();
            }
            self.gone |= !self.landed;
            self.landed = true;
            self.moving = false;
            return false;
        }
        self.landed = false;
        self.moving = m1 || m2 || m3 || m4 || m5;
        self.moving
    }

    fn advance_stretch(&mut self, dt: f64, goal: bool, live: bool) -> bool {
        let to = f64::from(u8::from(goal));
        if !goal && self.rewind.is_none() && self.rec.len() > 1 && self.open.x > 0.004 {
            let shown = reveal_end(self.panel.map_or(0.0, |p| p.items as f64));
            let rested = |f: &Moment| f.open >= 0.995 && f.bridge <= 0.02 && f.reveal >= shown;
            let mut i = self.rec.len() - 1;
            while i > 0 && rested(&self.rec[i]) {
                i -= 1;
            }
            self.rewind = Some(self.rec[(i + 1).min(self.rec.len() - 1)].t);
        }
        if goal && let Some(at) = self.rewind.take() {
            self.rec.retain(|f| f.t <= at);
            self.rec_t = at;
            for s in [&mut self.open, &mut self.bridge, &mut self.recoil] {
                s.v = 0.0;
            }
            self.pushed = self.open.x > 0.02;
        }
        if let Some(at) = self.rewind {
            let at = at - dt * (gooey::CLOSE_SPEED / gooey::OPEN_SPEED);
            self.rewind = Some(at);
            if at <= 0.0 {
                self.rewind = None;
                self.rec.clear();
                (self.open, self.bridge, self.recoil) = Default::default();
                (self.pushed, self.snapped, self.was_joined) = (false, false, false);
                self.step_items(false, dt, true, None);
                self.gone = true;
                self.moving = false;
                return false;
            }
            let mut j = self.rec.len() - 2;
            while j > 0 && self.rec[j].t > at {
                j -= 1;
            }
            let (f0, f1) = (self.rec[j], self.rec[j + 1]);
            let u = unit((at - f0.t) / (f1.t - f0.t).max(1e-4));
            self.open = Spring::at(lerp(f0.open, f1.open, u));
            self.bridge = Spring::at(lerp(f0.bridge, f1.bridge, u));
            self.recoil = Spring::at(lerp(f0.rc, f1.rc, u));
            self.snapped = f0.snapped;
            self.was_joined = self.joined;
            self.step_items(false, dt, false, Some(lerp(f0.reveal, f1.reveal, u)));
            self.moving = true;
            return true;
        }
        let weight = gooey::WEIGHT;
        let kick = gooey::KICK / weight;
        let t = if goal {
            tune(gooey::OPEN_SPEED, gooey::OPEN_DAMPING)
        } else {
            tune(gooey::CLOSE_SPEED, 0.7)
        };
        let m1 = self.open.step(to, t, dt);
        let attached = live && (!goal || self.open.x < gooey::DETACH_AT);
        let t = if attached || !goal {
            ATTACH
        } else if self.snapped {
            LET_GO
        } else {
            tune(gooey::SNAP_SPEED, 1.0)
        };
        let m2 = self.bridge.step(f64::from(u8::from(attached)), t, dt);
        if goal && !self.pushed && self.open.x > 0.02 {
            self.pushed = true;
            self.recoil.v += kick * 0.5;
        }
        if !goal {
            (self.pushed, self.snapped) = (false, false);
        }
        if self.was_joined && !self.joined && goal && !self.snapped {
            self.snapped = true;
            self.recoil.v += kick;
        }
        if !self.was_joined && self.joined && !goal {
            self.recoil.v += kick * 0.5;
        }
        self.was_joined = self.joined;
        let t = tune(
            gooey::RECOIL_SPEED / weight.sqrt(),
            gooey::RECOIL_DAMPING.min(0.999),
        );
        let mut m3 = self.recoil.step(0.0, t, dt);
        if m3 && self.recoil.x.abs() < 0.006 && self.recoil.v.abs() < 0.02 {
            self.recoil = Spring::default();
            m3 = false;
        }
        let m4 = self.step_items(goal, dt, false, None);
        if !goal && self.open.x < 0.004 {
            self.gone = true;
        }
        self.moving = m1 || m2 || m3 || m4;
        if goal && self.moving && self.rec.len() < 1500 {
            self.rec_t += dt;
            self.rec.push(Moment {
                t: self.rec_t,
                open: self.open.x,
                bridge: self.bridge.x,
                rc: self.recoil.x,
                reveal: self.reveal,
                snapped: self.snapped,
            });
        }
        self.moving
    }

    /// One step; true while anything still moves.
    /// `calm`: nothing at all has moved on the last one.
    pub fn step(&mut self, dt: f64, still: bool, calm: bool) -> bool {
        self.still = still;
        self.tall = self.anchor.map_or(self.tall, |a| a.h);
        let snap = still || (self.wanted != self.was_open && self.by_key);
        self.was_open = self.wanted;
        if std::mem::take(&mut self.late) {
            self.advance(1.0 / 60.0, snap);
        }
        let moved = std::mem::replace(&mut self.moves, false);
        self.moves = self.advance(dt, snap);
        self.again = std::mem::take(&mut self.shifted);
        let swells = self.step_swell(dt, snap);
        // (The control's glass is what carries the content, and it is drawn no more once nothing moves. The pictures of
        // the surroundings that are taken then have it drawn again on the next frame.)
        self.left = self.wanted && !snap && !swells && !self.moves && (moved || self.left && !calm);
        swells || self.moves
    }

    /// How far down a surface over its control is moved by a `transform`, by any part of a px. It is laid out at the
    /// control's edge, on a whole one.
    pub fn transform(&self, sheet: &Rect) -> f64 {
        let over = self.panel.and_then(|p| p.spot).and_then(|s| s.over);
        match (self.anchor, over) {
            (Some(at), Some(_)) if self.side == Side::Top => sheet.bottom() - at.y.round(),
            (Some(at), Some(_)) => sheet.y - at.bottom().round(),
            _ => 0.0,
        }
    }

    /// Only what still changed in the surface held it on the page, and that has ended since the last frame: a browser says
    /// so before this one is drawn.
    pub(crate) fn let_go(&self, now: f64) -> bool {
        !self.gone && !self.wanted && self.leaving >= LEAVING && self.busy <= now
    }

    /// The letters of its label are on their way back, or the surface is still to leave, which needs frames though nothing
    /// of the glass moves any more.
    pub fn waits(&self) -> bool {
        self.left
            || self.spelt.is_some_and(|since| self.now < since + SPELLING)
            || self.panel.is_some() && !self.wanted
    }

    /// Whether the two glasses are to be read again on this frame ([`Told`]).
    pub fn rereads(&mut self) -> bool {
        let states = [
            self.wanted,
            self.gone,
            self.hovered,
            self.pressed,
            self.panel_drawn,
        ];
        let size = self.panel.map(|p| [p.at.w, p.at.h]);
        let now = Told(states, size, self.side, self.kind, self.picks);
        std::mem::replace(&mut self.told, now) != now
    }

    /// The control as it stands on the page: swollen, pulled.
    pub fn anchor(&self, stretch: Stretch) -> Option<Rect> {
        let h = self.host?;
        let [x, y] = h.middle();
        let [kx, ky] = self.zoomed(stretch);
        let (w, t) = (h.w * kx, h.h * ky);
        Some(Rect::new(
            x + fixed(stretch.x, 3) - w / 2.0,
            y + fixed(stretch.y, 3) - t / 2.0,
            w,
            t,
        ))
    }

    /// The control as its style moves and scales it, if it does.
    pub fn borne(&self, stretch: Stretch) -> Option<Borne> {
        let to = [fixed(stretch.x, 3), fixed(stretch.y, 3)];
        let by = self.zoomed(stretch);
        let at = self.anchor(stretch)?;
        (to != [0.0; 2] || by != [1.0; 2]).then_some(Borne {
            to,
            by,
            at: [at.x, at.y],
        })
    }

    /// Its `scale`: how far it is swollen, times the stretch of a pull.
    fn zoomed(&self, stretch: Stretch) -> [f64; 2] {
        let g = self.grow();
        if stretch.sx == 1.0 && stretch.sy == 1.0 {
            [fixed(g, 4); 2]
        } else {
            [stretch.sx, stretch.sy].map(|k| fixed(g * k, 5))
        }
    }

    /// Puts the surface where its control is now.
    pub fn settle(&mut self, stretch: Stretch, window: [f64; 2], dpr: f64) {
        let Some(mut anchor) = self.anchor(stretch) else {
            return;
        };
        if let Some(item) = self.item_in(anchor) {
            anchor = item;
        }
        match self.anchor.replace(anchor) {
            None => self.tall = anchor.h,
            Some(was) => self.shifted |= was != anchor,
        }
        let tall = self.tall;
        let Some((p, spot)) = self
            .panel
            .as_mut()
            .and_then(|p| Some((p.spot?, p)))
            .map(|(s, p)| (p, s))
        else {
            return;
        };
        let size = [p.at.w, p.at.h];
        let (at, side) = spot.place(anchor, tall, size, window, dpr);
        p.list.x += at.x - p.at.x;
        p.list.y += at.y - p.at.y;
        (p.at, self.side) = (at, side);
        self.slip = [
            0.0,
            spot.shift(side, anchor.h, size[1]) - spot.shift(side, tall, size[1]),
        ];
    }

    /// The item the surface is placed against, in a control that stands like this. It sways with the glass, as a label
    /// does.
    fn item_in(&self, control: Rect) -> Option<Rect> {
        let (r, h) = (self.item?, self.host?);
        let [down, sx, sy] = self.nodded.unwrap_or([0.0, 1.0, 1.0]);
        let (w, t) = (r.w * sx, r.h * sy);
        let [cx, cy] = r.middle();
        let (left, top) = (cx - w / 2.0, cy + down - t / 2.0);
        let [x, y] = [control.w / h.w.max(1e-6), control.h / h.h.max(1e-6)];
        Some(Rect::new(
            control.x + (left - h.x) * x,
            control.y + (top - h.y) * y,
            w * x,
            t * y,
        ))
    }

    /// After the glass is measured: what it does to the labels moves the item, and the surface goes along before the
    /// frame is painted.
    pub fn follow(&mut self, s: &Shape, window: [f64; 2], dpr: f64) {
        let now = Some(nod_styles(s.sway));
        if self.item.is_none() || std::mem::replace(&mut self.nodded, now) == now {
            return;
        }
        let Some(((p, spot), anchor)) = self
            .panel
            .and_then(|p| Some((p, p.spot?)))
            .zip(self.anchor(s.stretch).and_then(|a| self.item_in(a)))
        else {
            return;
        };
        let (at, _) = spot.place(anchor, anchor.h, [p.at.w, p.at.h], window, dpr);
        self.slip = [at.x - p.at.x, at.y - p.at.y];
    }

    /// `readColours`: what covers the control and the surface, and whether they read as dark.
    fn colours(&self, behind: Rgb) -> Colours {
        if let Some(fill) = self.fill {
            return Colours {
                dark: surface::luminance(fill) <= 0.5,
                tint: fill,
                cover: 1.0,
                card: (fill, FILLED),
            };
        }
        let dark = surface::luminance(behind) <= 0.5;
        Colours {
            dark,
            tint: if dark { [0.0; 3] } else { [1.0; 3] },
            cover: TINT,
            card: match (dark, self.kind) {
                (false, _) => ([1.0; 3], card::TINT),
                (true, Surface::Liquid) => PANEL_DARK_LIQUID,
                (true, _) => PANEL_DARK,
            },
        }
    }

    /// The glass reads as dark (`data-glass-tone`): light text on it, and the deeper shadow.
    pub fn dark(&self) -> bool {
        self.host.is_some_and(|h| self.colours(h.surface).dark)
    }

    fn material(&self, (color, frost): (Rgb, f64)) -> Material {
        Material {
            frost,
            blur: card::BLUR,
            bend_curve: card::BEND_CURVE,
            bend_depth: card::BEND_DEPTH,
            border_alpha: 0.0,
            border_width: 0.0,
            color: Some(color),
            saturation: Some(card::SATURATION),
            border_shade: 1.0,
        }
    }

    /// What both canvases need, this frame.
    pub fn measure(&mut self, stretch: Stretch) -> Option<Shape> {
        let host = self.host?;
        let sc = ((self.sw_scale().x * 1e4).round() / 1e4).max(0.5);
        // At rest the glass is as large as its control measures; swollen or pulled it is drawn at the control's
        // size without that, which the browser gives in whole px (`offsetWidth`).
        let rests = sc == 1.0 && stretch.sx == 1.0 && stretch.sy == 1.0;
        let [w, h] = if rests {
            [host.w, host.h]
        } else {
            [whole(host.w), whole(host.h)]
        };
        let off = |w: f64, o: f64, down: f64, k: f64| {
            if rests {
                0.0
            } else {
                noise(w, o, down, sc * k)
            }
        };
        let a = Rect {
            x: host.x
                + fixed(stretch.x, 3)
                + (host.w - w) / 2.0
                + off(host.w, host.x, 0.0, stretch.sx),
            y: host.y
                + fixed(stretch.y, 3)
                + (host.h - h) / 2.0
                + off(host.h, host.y, self.down, stretch.sy),
            w,
            h,
        };
        if a.w < 2.0 || a.h < 2.0 {
            return None;
        }
        let colours = self.colours(host.surface);
        self.glow_small = smallness(a.w, a.h);
        let (morphs, grows) = (self.morphs(), self.grows());
        let sk = lerp(
            1.0,
            PRESS_SCALE.min(self.max_scale()),
            self.sw_press.x.clamp(-0.12, 1.15),
        );
        let grow = a.h * HOVER_GROW;
        let panel = self.panel.filter(|p| p.at.w > 2.0 && p.at.h > 2.0);
        let c = panel.map(|p| p.at);
        let b = self.bridge.x.clamp(0.0, 1.1);
        let thrown = (self.recoil.x * 128.0).round() / 128.0;
        let rc = if morphs { 0.0 } else { thrown };
        if self.dir == 0.0 {
            self.dir = 1.0;
        }
        if let Some(c) = c {
            self.dir = if c.y < a.y { -1.0 } else { 1.0 };
        }
        let dir = self.dir;
        let hold = if c.is_some() {
            b * smooth(0.0, 0.6, unit(self.open.x))
        } else {
            0.0
        };
        let way = self.way();
        let body = Body {
            cx: a.x + a.w / 2.0,
            cy: a.y
                + a.h / 2.0
                + dir * (gooey::TRIGGER_SAG * hold - gooey::TRIGGER_JOLT * rc)
                + if morphs {
                    way * morph::THROW * thrown
                } else {
                    0.0
                },
            hx: ((a.w / 2.0) * sk + grow * self.sw_x.x) * stretch.sx - 1.5 * hold + 3.2 * rc,
            hy: ((a.h / 2.0) * sk + grow * self.sw_y.x) * stretch.sy + hold - 2.0 * rc,
        };
        let mut s = Shape {
            a,
            c,
            sc,
            stretch,
            blob: None,
            t: unit(self.open.x),
            card: 0.0,
            out: 0.0,
            sway: [
                body.cy - (a.y + a.h / 2.0),
                1.0 + (3.2 * rc - 1.5 * hold) / (a.w / 2.0),
                1.0 + (hold - 2.0 * rc) / (a.h / 2.0),
            ],
            ride: if c.is_some() {
                0.75 * dir * gooey::PANEL_JOLT * rc * smooth(0.0, 0.35, unit(self.open.x))
            } else {
                0.0
            },
            lit: None,
            morph: None,
            grown: None,
            parted: false,
            body,
        };
        self.joined = false;
        if let (Some(c), Some(panel)) = (c, panel) {
            let material = Some(self.material(colours.card));
            match self.opening {
                Opening::Stretch => self.measure_stretch(&mut s, c, panel, b, rc, dir, material),
                Opening::Morph => self.measure_morph(&mut s, c, panel, material),
                Opening::Grow => self.measure_grow(&mut s, c, panel, material),
            }
            s.card = if grows {
                smooth(menu::FROST_FROM, menu::FROST_TO, s.t)
            } else if morphs {
                smooth(morph::FROST_FROM, morph::FROST_TO, unit(self.calm.x))
            } else {
                (1.0 - smooth(0.0, 0.35, unit(b))) * smooth(0.35, 0.8, s.t)
            };
        }
        s.parted = match self.opening {
            Opening::Grow => s.grown.is_some() && s.card >= 0.999 && s.t >= menu::LABEL_TO,
            Opening::Morph => s.blob.is_some() && s.card >= 0.999,
            Opening::Stretch => s.card > 0.0 && !self.joined,
        };
        s.lit = self.lighting(&s);
        Some(s)
    }

    #[allow(clippy::too_many_arguments)]
    fn measure_stretch(
        &mut self,
        s: &mut Shape,
        c: Rect,
        panel: Panel,
        b: f64,
        rc: f64,
        dir: f64,
        material: Option<Material>,
    ) {
        let (a, body) = (s.a, &s.body);
        let y = self.open.x.clamp(-0.04, 1.08);
        let t = unit(y);
        let up = dir < 0.0;
        let edge = if up { a.y } else { a.bottom() };
        let (panel_near, panel_far) = if up {
            (c.bottom(), c.y)
        } else {
            (c.y, c.bottom())
        };
        let jolt = dir * gooey::PANEL_JOLT * rc * smooth(0.0, 0.35, t);
        let near = lerp(
            edge - dir * 6.0,
            panel_near - dir * gooey::NECK_PULL * b,
            smooth(0.0, NEAR_EDGE, t),
        ) + jolt;
        let far = lerp(edge - dir, panel_far, y) + jolt * 0.5;
        let hx = lerp(a.w * 0.3, c.w / 2.0, y) * (1.0 - 0.012 * rc);
        let hy = ((far - near).abs() / 2.0).max(0.5);
        s.out = smooth(0.0, 48.0, dir * (far - edge));
        let small = 1.0 - smooth(2.0, 2.4, a.w / a.h);
        let k = (lerp(gooey::NECK_SOFTNESS, gooey::SMALL_NECK_SOFTNESS, small)
            * b
            * smooth(0.0, 90.0, dir * (far - edge)))
        .max(0.05);
        self.joined = k > 2.0 * (dir * (near - (body.cy + dir * body.hy))).max(0.0);
        let wide = (a.w * lerp(0.2, 0.6, unit(b)))
            .max(small * a.h * lerp(gooey::SMALL_NECK, gooey::SMALL_NECK_WIDE, unit(b)));
        s.blob = Some(Blob {
            x: lerp(body.cx, c.x + c.w / 2.0, t) - body.cx,
            y: (near + far) / 2.0 - body.cy,
            hx,
            hy,
            r: lerp(panel.radius, panel.radius * 1.8, b).min(hx).min(hy),
            k,
            neck: Some([0.0, wide]),
            fade: Some([gooey::SMALL_EDGE_FADE * small, gooey::SMALL_EDGE_REACH]),
            material,
        });
    }

    fn measure_morph(&self, s: &mut Shape, c: Rect, panel: Panel, material: Option<Material>) {
        let (a, body) = (s.a, &s.body);
        let tall = (c.h - a.h).abs() >= (c.w - a.w).abs();
        let (lead, follow) = (self.open.x, self.cross.x);
        let (across, down) = if tall { (follow, lead) } else { (lead, follow) };
        let seed = lerp(body.hx.min(body.hy), body.hx, morph::SEED);
        let hx = lerp(seed, c.w / 2.0, across).max(1.0);
        let hy = lerp(body.hy, c.h / 2.0, down).max(1.0);
        let cx = lerp(body.cx, c.x + c.w / 2.0, across);
        let cy = lerp(body.cy, c.y + c.h / 2.0, down)
            - self.way() * morph::DROP * (unit(lead) - self.drop.x.min(unit(lead)));
        let corners = smooth(morph::CORNERS_FROM, 1.0, unit(self.calm.x));
        let r = lerp(hx.min(hy), panel.radius, corners).min(hx).min(hy);
        s.out = smooth(0.0, 48.0, 2.0 * (hx - body.hx).max(hy - body.hy));
        s.blob = Some(Blob {
            x: cx - body.cx,
            y: cy - body.cy,
            hx,
            hy,
            r,
            k: 0.05,
            neck: None,
            fade: None,
            material,
        });
        let (fx, fy) = (hx / (c.w / 2.0), hy / (c.h / 2.0));
        let even = (fx * fy).sqrt();
        let zoom = [fx, fy].map(|f| {
            let own = even * (f / even).clamp(1.0 / MAX_STRETCH, MAX_STRETCH);
            lerp(1.0, own.clamp(0.1, 1.5), morph::ZOOM)
        });
        s.morph = Some((Shaped { cx, cy, hx, hy, r }, zoom));
    }

    fn measure_grow(&self, s: &mut Shape, c: Rect, panel: Panel, material: Option<Material>) {
        let (a, body) = (s.a, &s.body);
        let apart_y = c.y >= a.bottom() - 0.5 || c.bottom() <= a.y + 0.5;
        let apart_x = c.x >= a.right() - 0.5 || c.right() <= a.x + 0.5;
        let [mx, my] = c.middle();
        let off_x = (mx - body.cx).abs() / c.w.max(1.0);
        let off_y = (my - body.cy).abs() / c.h.max(1.0);
        let along_y = if apart_y == apart_x {
            off_y >= off_x
        } else {
            apart_y
        };
        let axis = |c0: f64, h0: f64, c1: f64, h1: f64, e: f64, s: f64| {
            let dh = h1 - h0;
            let w = unit((c1 - c0).abs() / dh.abs().max(1.0));
            let q = lerp(e, s, w);
            let way = if c1 == c0 { 0.0 } else { (c1 - c0).signum() };
            (
                (h0 + dh * q).max(0.5),
                c0 + (c1 - c0) * e + w * way * dh * (e - q),
            )
        };
        let (along, across) = (
            (self.edge_a.x, self.size_a.x),
            (self.edge_x.x, self.size_x.x),
        );
        let (x, y) = if along_y {
            (across, along)
        } else {
            (along, across)
        };
        let (hx, cx) = axis(body.cx, body.hx, mx, c.w / 2.0, x.0, x.1);
        let (hy, cy) = axis(body.cy, body.hy, my, c.h / 2.0, y.0, y.1);
        let half = hx.min(hy);
        let far = unit(self.open.x);
        let own = lerp(body.hx.min(body.hy), panel.radius.min(half), far);
        let round = half.min(own.max(2.0 * menu::ROUND * half));
        let settled = 1.0 - smooth(menu::ROUND_FROM, menu::ROUND_UNTIL, far);
        let r = half.min(lerp(own, round, settled));
        s.out = smooth(0.0, 48.0, 2.0 * (hx - body.hx).max(hy - body.hy));
        s.blob = Some(Blob {
            x: cx - body.cx,
            y: cy - body.cy,
            hx,
            hy,
            r,
            k: 0.05,
            neck: None,
            fade: None,
            material,
        });
        let off = if along_y { my - body.cy } else { mx - body.cx };
        let dir = if off < 0.0 { -1.0 } else { 1.0 };
        s.grown = Some((Shaped { cx, cy, hx, hy, r }, along_y, dir));
    }

    fn lighting(&self, s: &Shape) -> Option<Lighting> {
        if self.glow.x <= 0.004 {
            return None;
        }
        let t = self.glow_tune();
        let blob = s.blob.as_ref();
        let (bx, by) = blob.map_or((0.0, 0.0), |b| (b.x, b.y));
        let wide = if self.glow_wide && blob.is_some() && t.cover > 0.0 {
            smooth(0.0, 1.0, s.t)
        } else {
            0.0
        };
        let spreading = unit(self.glow_spread.x);
        let carried = self.morphs() && self.glow_list && !self.wanted;
        let home = if carried {
            1.0 - smooth(0.0, 1.0, s.t)
        } else {
            0.0
        };
        let tall = s.a.h * s.sc;
        let reach = tall
            * if self.glow_list {
                t.select_reach + t.select_spread * spreading
            } else {
                t.reach + t.spread * spreading
            };
        let span = blob.map_or(0.0, |b| b.hx.hypot(b.hy));
        Some(Lighting {
            x: lerp(lerp(self.glow_at[0], 0.0, home), bx, wide),
            y: lerp(lerp(self.glow_at[1] - s.sway[0], 0.0, home), by, wide),
            r: lerp(
                lerp(reach, reach.min(tall * morph::CLOSE_GLOW_REACH), home),
                reach.max(2.0 * t.cover * span),
                wide,
            ),
            amount: self.glow.x.max(0.0)
                * t.amount
                * if self.glow_list && !carried {
                    smooth(t.select_leave.min(0.99), 1.0, s.t)
                } else {
                    1.0
                },
            on_blob: self.glow_wide || self.glow_list,
            spill: t.halo,
        })
    }

    /// The glass of a shape on the canvas at `at`, which is laid out in the box `host_at`: what its rim mirrors rides along
    /// with that.
    fn lens_for(&self, at: Rect, host_at: Rect, s: &Shape, card: f64) -> Lens {
        let host = self.host.expect("measured");
        let Colours {
            dark,
            tint,
            cover,
            card: (card_tint, card_cover),
        } = self.colours(host.surface);
        let faced = self.kind != Surface::Liquid && self.fill.is_none() && card < 1.0;
        let face = faced.then(|| {
            let mut face = surface::face(self.kind, [s.a.w, s.a.h], dark, false, 0.5);
            face.share = (1.0 - card).min(0.9999);
            face.frost = Some(FROST);
            face.spread = lerp(FACE_SPREAD, 3.0, smooth(0.55, 0.95, s.t));
            if face.kit_light.is_some() {
                face.kit_light = Some(cover);
            }
            face
        });
        let glow = s.lit.as_ref().map(|l| Glowing {
            x: l.x,
            y: l.y,
            r: l.r,
            amount: l.amount,
            blob: f64::from(u8::from(l.on_blob)),
            halo: (s.blob.is_some() && !s.parted && l.on_blob)
                .then_some(Halo::Blob(s.out * l.spill)),
        });
        Lens {
            left: at.x - host_at.x,
            top: at.y - host_at.y,
            width: at.w,
            height: at.h,
            room: [0.0; 2],
            unit: (s.a.h * s.sc) / DESIGN_HEIGHT,
            cx: s.body.cx - at.x,
            cy: s.body.cy - at.y,
            hx: s.body.hx,
            hy: s.body.hy,
            radius: 999.0,
            corners: None,
            body_x: 0.0,
            droplet: Droplet::default(),
            droplets: Vec::new(),
            blob: s.blob.clone(),
            bevel: DESIGN_HEIGHT * 0.42,
            band: 0.0,
            shadow: 0.12 * lerp(0.55, 1.0, s.t),
            shadow_softness: 34.0 * lerp(0.6, 1.0, s.t),
            shadow_offset: 22.0 * lerp(0.5, 1.0, s.t),
            shadow_flush: false,
            frame: (s.blob.is_some() || card > 0.0).then(|| surface::frame(dark, card)),
            strength: 1.0 - card,
            color: if card > 0.0 {
                [0, 1, 2].map(|i| lerp(tint[i], card_tint[i], card))
            } else {
                tint
            },
            surface: host.surface,
            edge_clear: 0.2,
            border: None,
            border_alpha: 1.0,
            border_width: 1.0,
            outline: None,
            refraction: Some(Refraction {
                refract: 44.0,
                magnify: 0.0,
                dispersion: lerp(0.12, 0.0, card),
                blur_center: 0.35,
                blur_edge: 2.2,
                frost: lerp(cover, card_cover, card),
                blur: card::BLUR * card,
                blur_mix: card::FROST_MIX,
                radial: 0.0,
                bezel: None,
                tab: None,
            }),
            reflection: None,
            tune: Tuning {
                bend_curve: lerp(1.6, card::BEND_CURVE, card),
                bend_depth: lerp(1.0, card::BEND_DEPTH, card),
                saturation: lerp(1.0, card::SATURATION, card),
                frost_edge: card::FROST_EDGE,
                fresnel: 1.0 - card,
                ..Tuning::default()
            },
            cursor_light: card < 0.5,
            glow,
            pointer_light: true,
            screen: [s.body.cx, s.body.cy],
            scale: 1.0,
            stretched: [1.0; 2],
            aside: [0.0; 2],
            lifted: 0.0,
            face,
        }
    }

    /// A growing shape is the whole lens, on either canvas: no control beside it.
    fn single(&self, m: &mut Lens, at: Rect, s: &Shape) {
        let (Some((g, ..)), Some(b)) = (s.grown, &s.blob) else {
            return;
        };
        (m.cx, m.cy) = (g.cx - at.x, g.cy - at.y);
        (m.hx, m.hy, m.radius) = (g.hx, g.hy, g.r);
        m.blob = None;
        m.glow = m.glow.map(|l| Glowing {
            x: l.x - b.x,
            y: l.y - b.y,
            halo: None,
            ..l
        });
        m.screen = [g.cx, g.cy];
    }

    /// The control's lens, or `None` once the surface's canvas draws it too; and the only box it shows in, where the two meet.
    pub fn trigger(&self, s: &Shape, dpr: f64) -> Option<(Lens, Option<Rect>)> {
        let on_panel = s.morph.is_some() && self.panel_drawn && (s.t >= 0.004 || self.wanted);
        if on_panel || (s.grown.is_some() && s.parted && self.panel_drawn) {
            return None;
        }
        let a = s.a;
        let thrown = if self.morphs() {
            ((morph::THROW * morph::KICK) / (morph::WEIGHT.sqrt() * morph::SWING_SPEED)).ceil()
        } else {
            0.0
        };
        let long_x = ((s.stretch.sx - 1.0).max(0.0) * a.w * 0.5).ceil();
        let long_y = ((s.stretch.sy - 1.0).max(0.0) * a.h * 0.5).ceil();
        let at = Rect {
            x: (a.x - TRIGGER_PAD - long_x).floor(),
            y: (a.y - TRIGGER_PAD - thrown - long_y).floor(),
            w: (a.w + 2.0 * (TRIGGER_PAD + long_x)).ceil() + 1.0,
            h: (a.h * 1.8 + 2.0 * (TRIGGER_PAD + long_y) + thrown).ceil() + 1.0,
        };
        let mut m = self.lens_for(at, a, s, if s.grown.is_some() { s.card } else { 0.0 });
        m.reflection = Some(a.h);
        if s.parted {
            m.blob = None;
        }
        self.single(&mut m, at, s);
        let cut = (s.c.is_some() && self.panel_drawn && !s.parted)
            .then(|| self.seam(s, dpr).grown(SEAM_OVERLAP));
        Some((m, cut))
    }

    /// Where the two canvases meet: the control's box, on whole device pixels.
    pub fn seam(&self, s: &Shape, dpr: f64) -> Rect {
        let snap = |v: f64| (v * dpr).round() / dpr;
        let (x, y) = (snap(s.a.x), snap(s.a.y));
        Rect {
            x,
            y,
            w: snap(s.a.right()) - x,
            h: snap(s.a.bottom()) - y,
        }
    }

    /// The surface's lens, and the box it leaves out (the control's canvas draws that).
    pub fn panel(&mut self, s: &Shape, dpr: f64) -> Option<(Lens, Option<Rect>)> {
        let Some(c) = s.c.filter(|_| s.t >= 0.004 || self.wanted) else {
            self.panel_drawn = false;
            return None;
        };
        let a = s.a;
        let carried = if self.morphs() {
            self.way() * morph::DROP
        } else {
            0.0
        };
        let x = (a.x.min(c.x) - PAD).floor();
        let y = (a.y.min(c.y) - PAD - carried.max(0.0)).floor();
        let at = Rect {
            x,
            y,
            w: (a.right().max(c.right()) + PAD - x).ceil(),
            h: (a.bottom().max(c.bottom()) + PAD_BOTTOM + (-carried).max(0.0) - y).ceil(),
        };
        self.panel_drawn = true;
        self.cast = under(s);
        if s.grown.is_some() {
            let mut m = self.lens_for(at, c, s, s.card);
            self.single(&mut m, at, s);
            m.reflection = (!s.parted).then_some(a.h);
            let cut = (!s.parted).then(|| self.seam(s, dpr));
            return Some((m, cut));
        }
        let card = if s.parted {
            1.0
        } else if s.morph.is_some() {
            s.card
        } else {
            0.0
        };
        let mut m = self.lens_for(at, c, s, card);
        if let (true, Some(b)) = (s.parted, &s.blob) {
            m.screen = [s.body.cx + b.x, s.body.cy + b.y];
            (m.cx, m.cy) = (m.screen[0] - at.x, m.screen[1] - at.y);
            (m.hx, m.hy, m.radius) = (b.hx, b.hy, b.r);
            m.blob = None;
            m.glow = s.lit.as_ref().filter(|l| l.on_blob).map(|l| Glowing {
                x: l.x - b.x,
                y: l.y - b.y,
                r: l.r,
                amount: l.amount,
                blob: 1.0,
                halo: Some(Halo::Body(s.out * l.spill)),
            });
        }
        let cut = (!s.parted && s.morph.is_none()).then(|| self.seam(s, dpr));
        Some((m, cut))
    }

    /// How the label and the list move with the glass.
    pub fn carry(&self, s: &Shape, dpr: f64) -> Carry {
        // (A blur this small is not seen, and would cost a pass.)
        let soft = |v: f64| if v * dpr >= SOFT_MIN { v } else { 0.0 };
        let shown = reveal_end(self.panel.map_or(0.0, |p| p.items as f64));
        let mut k = Carry {
            sway: s.sway,
            out: self.out,
            items: fixed(self.reveal.min(shown), 3),
            arriving: self.opening == Opening::Stretch
                && self.panel.is_some()
                && (self.wanted || self.rewind.is_some())
                && self.reveal < shown,
            spelt: self.spelt.map(|since| self.now - since),
            still: self.still,
            ..Carry::default()
        };
        // (A surface that is not drawn any more keeps the one it had until it leaves.)
        k.shadow = match s.c {
            Some(_) if s.t >= 0.004 || self.wanted => under(s),
            Some(_) => self.cast,
            None => None,
        };
        let list = self.panel.map(|p| p.list);
        match self.opening {
            Opening::Stretch => k.ride[1] = s.ride,
            Opening::Grow => {
                let away = if s.grown.is_some() {
                    smooth(menu::LABEL_FROM, menu::LABEL_TO, s.t)
                } else {
                    0.0
                };
                (k.label, k.morphing) = (1.0 - away, away > 0.0);
                k.label_blur = menu::LABEL_BLUR * away;
                let (Some((g, along_y, dir)), Some(l)) = (s.grown, list) else {
                    return k;
                };
                if self.out <= 0.0 {
                    return k;
                }
                let far = unit((s.t - menu::CONTENT_ZOOM_FROM) / (1.0 - menu::CONTENT_ZOOM_FROM));
                let z = 1.0 + menu::CONTENT_ZOOM * (1.0 - far).powf(1.5);
                let zoomed = (z - 1.0).abs() > 5e-4;
                let push = |length: f64| dir * (z - 1.0) * length / 2.0;
                if zoomed {
                    k.zoom = [z; 2];
                    if along_y {
                        k.ride[1] = push(l.h);
                    } else {
                        k.ride[0] = push(l.w);
                    }
                }
                let middle = [l.middle()[0] + k.ride[0], l.middle()[1] + k.ride[1]];
                // Cut only while the glass is still smaller than the list on some side.
                k.clip =
                    Some(clip(g, l, middle, [z; 2])).filter(|c| c[..4].iter().any(|v| *v > 0.5));
                if self.out < 1.0 {
                    k.soft = fixed(soft(menu::CONTENT_BLUR * (1.0 - self.out)), 1);
                }
            }
            Opening::Morph => {
                k.label = 1.0 - smooth(0.0, morph::LABEL_OUT, s.t);
                k.morphing = k.label < 1.0;
                // The light reaches what lies on the glass too, as strong as it is there.
                let lit_at = |x: f64, y: f64| {
                    s.lit.as_ref().map_or(0.0, |l| {
                        let d = (x - l.x).hypot(y - l.y) / l.r.max(1.0);
                        l.amount * (-d * d).exp()
                    })
                };
                k.label_lit = lit_at(0.0, 0.0);
                // (A light kept to the control never reaches the surface's content.)
                if let Some((g, _)) = s
                    .morph
                    .filter(|_| s.lit.as_ref().is_some_and(|l| l.on_blob))
                {
                    k.list_lit = lit_at(g.cx - s.body.cx, g.cy - s.body.cy);
                }
                let done = (self.open.x - 1.0).abs() < 1e-3
                    && (self.cross.x - 1.0).abs() < 1e-3
                    && self.calm.x > 0.999
                    && self.drop.x > 0.9995;
                let (Some((g, zoom)), Some(l), Some(c)) = (s.morph, list, s.c) else {
                    return k;
                };
                if done {
                    return k;
                }
                let ([lx, ly], [mx, my]) = (l.middle(), c.middle());
                let fit = fit_in(
                    g,
                    [(lx - mx) * zoom[0], (ly - my) * zoom[1]],
                    [l.w / 2.0 * zoom[0], l.h / 2.0 * zoom[1]],
                );
                k.zoom = zoom.map(|z| z * fit);
                let middle = [g.cx + (lx - mx) * k.zoom[0], g.cy + (ly - my) * k.zoom[1]];
                k.ride = [middle[0] - lx, middle[1] - ly];
                k.clip = Some(clip(g, l, middle, k.zoom));
                k.soft = soft(morph::CONTENT_BLUR * (1.0 - smooth(0.0, 1.0, unit(self.calm.x))));
            }
        }
        k
    }
}

/// The CSS shadow under a surface: its box, its corners, and how opaque it is.
fn under(s: &Shape) -> Option<(Rect, f64, f64)> {
    let b = s.c.and(s.blob.as_ref())?;
    let (cx, cy) = (s.body.cx + b.x, s.body.cy + b.y);
    let at = Rect {
        x: cx - b.hx,
        y: cy - b.hy,
        w: 2.0 * b.hx,
        h: 2.0 * b.hy,
    };
    Some((at, b.r, s.out))
}

/// The glass's box in the list's own space: `inset()` top, right, bottom, left, and the corners' two radii.
fn clip(g: Shaped, l: Rect, [x, y]: [f64; 2], [kx, ky]: [f64; 2]) -> [f64; 6] {
    [
        l.h / 2.0 + (g.cy - g.hy - y) / ky,
        l.w / 2.0 - (g.cx + g.hx - x) / kx,
        l.h / 2.0 - (g.cy + g.hy - y) / ky,
        l.w / 2.0 + (g.cx - g.hx - x) / kx,
        g.r / kx,
        g.r / ky,
    ]
}

/// `fitIn`: how much a box must shrink to lie inside the rounded glass.
fn fit_in(g: Shaped, [ox, oy]: [f64; 2], [w, h]: [f64; 2]) -> f64 {
    let r = g.r.min(g.hx).min(g.hy);
    let inside = |k: f64| {
        let (dx, dy) = ((ox * k).abs() + w * k, (oy * k).abs() + h * k);
        if dx > g.hx + 0.5 || dy > g.hy + 0.5 {
            return false;
        }
        let (qx, qy) = (dx - (g.hx - r), dy - (g.hy - r));
        qx <= 0.0 || qy <= 0.0 || qx * qx + qy * qy <= (r + 0.5) * (r + 0.5)
    };
    if inside(1.0) {
        return 1.0;
    }
    let (mut lo, mut hi) = (0.2, 1.0);
    for _ in 0..12 {
        let mid = f64::midpoint(lo, hi);
        if inside(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// Whole px, as `offsetWidth` gives a length.
fn whole(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// How far off a browser measures the near side of a length `w` at `o` that is scaled around its middle
/// (`getBoundingClientRect`, in single precision), once the length is taken back to its own size. A hair; but it
/// decides on which px the control's canvas begins. `inner`: the part of `o` inside an element of its own, which is
/// added by itself.
fn noise(w: f64, o: f64, inner: f64, scale: f64) -> f64 {
    let outer = (o - inner) as f32;
    let (w, inner, scale) = (w as f32, inner as f32, scale as f32);
    let t = w / 2.0 - w / 2.0 * scale + inner;
    let near = t + outer;
    let far = w * scale + t + outer;
    f64::from(near) + (f64::from(far - near) - f64::from(w)) / 2.0 - o
}

/// `--glass-sway-y`, `-sx` and `-sy` as they are written.
pub fn nod_styles([y, sx, sy]: [f64; 3]) -> [f64; 3] {
    [fixed(y, 2), fixed(sx, 4), fixed(sy, 4)]
}

fn smallness(w: f64, h: f64) -> f64 {
    1.0 - smooth(2.0, 2.4, w / h.max(1.0))
}

/// What [`Popup::colours`] reads.
struct Colours {
    dark: bool,
    tint: Rgb,
    cover: f64,
    card: (Rgb, f64),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_come_out_of_a_blur_one_after_another() {
        assert_eq!(letter(0.0, 0, 0.0, false), [0.0, 10.0, 0.0]);
        assert_eq!(letter(0.05, 5, 0.0, false)[0], 0.0);
        assert!(letter(0.06, 5, 0.0, false)[0] > 0.0);
        assert!(letter(0.25, 0, 0.0, false)[0] < 1.0);
        assert_eq!(letter(0.25, 0, 0.0, true), [1.0, 0.0, 1.0]);
        // One that waits is hidden until its turn.
        assert_eq!(letter(0.1, 0, 0.2, true)[0], 0.0);
    }

    #[test]
    fn items_arrive_in_turn_and_the_last_ones_together() {
        let at = gooey::ITEMS_GAP * 2.0 + gooey::ITEMS_FADE / 2.0;
        assert!(arrived(at, 0) > arrived(at, 1) && arrived(at, 1) > arrived(at, 2));
        assert!((arrived(at, 2) - 0.5).abs() < 1e-9);
        let last = LAST_STAGGERED_PLACE as usize;
        assert_eq!(arrived(9.0, last + 7), 1.0);
        let at = gooey::ITEMS_GAP * LAST_STAGGERED_PLACE + 0.01;
        assert_eq!(arrived(at, last), arrived(at, last + 7));
    }

    #[test]
    fn a_weak_light_is_not_shown_and_a_strong_one_blooms() {
        assert_eq!(lit(0.019), None);
        let (brightness, [blur, alpha]) = lit(1.0).unwrap();
        assert!((brightness - 1.55).abs() < 1e-9);
        assert_eq!((blur, alpha), (7.0, 0.325));
        assert_eq!(lit(4.0).unwrap().1, [7.0, 0.65]);
    }

    #[test]
    fn a_surface_that_shuts_at_once_waits_for_what_moves_in_it() {
        let spot = Spot {
            side: Side::Bottom,
            align: crate::place::Align::Start,
            off: 8.0,
            along: 0.0,
            over: None,
            by_script: false,
        };
        let list = Rect::new(6.0, 6.0, 164.0, 40.0);
        let mut p = Popup {
            panel: Some(Panel::new([176.0, 52.0], 24.0, list, 1, spot)),
            wanted: true,
            ..Popup::default()
        };
        p.step(0.01, true, false);
        assert!(!p.gone && !p.waits());
        (p.wanted, p.busy) = (false, 0.055);
        let frames = (1..20).take_while(|i| {
            p.now = f64::from(*i) * 0.01;
            p.step(0.01, true, false);
            !p.gone
        });
        assert_eq!(frames.count(), 5);
        // Its component sees to it on the very frame on which that has ended.
        p.gone = false;
        assert!(!p.let_go(0.05) && p.let_go(0.06));
        // By key, without reduced motion, it does not wait.
        (p.wanted, p.by_key) = (true, true);
        p.step(0.01, false, false);
        assert!(!p.gone);
        p.wanted = false;
        p.step(0.01, false, false);
        assert!(p.gone);
    }

    #[test]
    fn what_a_surface_holds_gets_to_its_place_a_frame_after_it_has_landed() {
        let mut p = Popup {
            opening: Opening::Morph,
            wanted: true,
            ..Popup::default()
        };
        let landed = (0..1000).position(|_| !p.step(0.011, false, false));
        assert!(landed.is_some_and(|n| n > 50) && p.left && p.waits());
        // (Elsewhere on the page something still moves.)
        p.step(0.011, false, false);
        assert!(p.left);
        p.step(0.011, false, true);
        assert!(!p.left);
    }
}
