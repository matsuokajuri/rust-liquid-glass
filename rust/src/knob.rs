//! The glass of the slider, the switch and the checkbox: frosted or clear at rest, and while it is
//! held it swells into a clear lens over the track beneath it.
//!
//! In the original these three keep a renderer of their own, beside the kit's engine
//! (`controls/glass`: `physics.ts`, `tokens.ts`, `draw.ts`, `runtime.ts`), and so they do here: a
//! loop, a pointer and a light of their own ([`Runtime`], [`Canvas`]), parameters of their own
//! ([`KnobUniforms`]) and a shader of their own (`knob.wgsl`). The components are
//! [`crate::components::range_slider`], [`crate::components::switch`] and
//! [`crate::components::checkbox`].
//!
//! Lengths are in the original's design units unless they say otherwise; [`Canvas::unit`] is how
//! many CSS px one of them is.

use std::f64::consts::{PI, TAU};

use bytemuck::{Pod, Zeroable};

use crate::components::{Event, Key, Tick};
use crate::scene::{Item, Rect, Small};
use crate::spring::{Spring, lerp, light, tune, unit};
use crate::view::Rgb;

/// How the glass bends, blurs and shades (`GlassOptics`). The numbers of `default` are the slider's (`sliderOptics`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Optics {
    pub refraction: f64,
    pub rest_refraction: f64,
    pub bevel: f64,
    pub corner: f64,
    pub magnification: f64,
    pub dispersion: f64,
    pub blur_center: f64,
    pub blur_edge: f64,
    pub frost_blur: f64,
    pub rim: f64,
    pub top_reflection: f64,
    pub inner: f64,
    pub caustic: f64,
    pub shadow: f64,
    pub shadow_softness: f64,
    pub shadow_offset: f64,
}

impl Default for Optics {
    fn default() -> Self {
        Self {
            refraction: 37.0,
            rest_refraction: 6.0,
            bevel: 62.0,
            corner: 126.0,
            magnification: 0.0,
            dispersion: 0.12,
            blur_center: 0.35,
            blur_edge: 2.2,
            frost_blur: 4.0,
            rim: 0.55,
            top_reflection: 0.3,
            inner: 0.1,
            caustic: 0.08,
            shadow: 0.12,
            shadow_softness: 34.0,
            shadow_offset: 22.0,
        }
    }
}

impl Optics {
    /// For a lens of another height: the numbers that are lengths, and only those (`scaleOptics`).
    #[must_use]
    pub fn scaled(self, k: f64) -> Self {
        Self {
            refraction: self.refraction * k,
            rest_refraction: self.rest_refraction * k,
            bevel: self.bevel * k,
            shadow_softness: self.shadow_softness * k,
            shadow_offset: self.shadow_offset * k,
            ..self
        }
    }
}

/// The glass of one frame (`LensState`): where it is on its canvas, its half sizes, and what it does to what is beneath.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    pub x: f64,
    pub y: f64,
    pub hx: f64,
    pub hy: f64,
    pub radius: f64,
    pub bevel: f64,
    pub refract: f64,
    pub mag: f64,
    pub disp: f64,
    pub blur_center: f64,
    pub blur_edge: f64,
    pub frost: f64,
    pub rim: f64,
    pub caustic: f64,
    pub inner: f64,
    pub top_refl: f64,
    pub shadow: f64,
    pub shadow_softness: f64,
    pub shadow_offset: f64,
    pub stretch: [f64; 2],
    pub shift: f64,
    /// Its colour where it is frosted, in the middle and at the edge. `None`: the theme's.
    pub frosted: Option<[Rgb; 2]>,
}

/// The white of a pill at rest: the slider's and the switch's.
pub const WHITE_PILL: [Rgb; 2] = [[1.0; 3], rgb(0xe9_eb_ef)];

/// From the small shape at rest to the large one held (`pressedLens`). `press` may pass 0 and 1, as
/// its spring does; `frost_at_rest` is how frosted it is when nobody holds it.
pub fn pressed(
    press: f64,
    rest: [f64; 2],
    held: [f64; 2],
    frost_at_rest: f64,
    o: &Optics,
) -> Shape {
    let p = press.clamp(-0.12, 1.15);
    let pc = unit(press);
    let hx = lerp(rest[0] / 2.0, held[0] / 2.0, p);
    let hy = lerp(rest[1] / 2.0, held[1] / 2.0, p);
    let frost = frost_at_rest * (1.0 - pc);
    let clear = 1.0 - frost;
    Shape {
        hx,
        hy,
        radius: lerp(rest[1] / 2.0, o.corner, pc).min(hx.min(hy) - 1.0),
        bevel: lerp(rest[1] * 0.42, o.bevel, pc).max(2.0),
        refract: lerp(o.rest_refraction, o.refraction, pc) * lerp(0.06, 1.0, clear),
        mag: o.magnification * pc,
        disp: o.dispersion * clear,
        blur_center: lerp(o.blur_center, o.frost_blur, frost),
        blur_edge: lerp(o.blur_edge, o.frost_blur, frost),
        frost,
        rim: o.rim * lerp(0.04, 1.0, clear),
        caustic: o.caustic * clear,
        // A white pill is flat: no bands of shade in it and no dimmed top.
        inner: o.inner * clear,
        top_refl: o.top_reflection * clear,
        // Only clear glass casts a shadow.
        shadow: o.shadow * lerp(0.55, 1.0, pc) * clear,
        shadow_softness: o.shadow_softness * lerp(0.6, 1.0, pc),
        shadow_offset: o.shadow_offset * lerp(0.5, 1.0, pc),
        stretch: [1.0, 1.0],
        ..Shape::default()
    }
}

/// The colours of a theme (`tokens.ts`).
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    /// What the glass sits on, where nothing is painted beneath it.
    pub surface: Rgb,
    pub track: Rgb,
    pub accent: Rgb,
    pub frosted: [Rgb; 2],
    /// The box of a checkbox, and its alpha.
    pub well: [f64; 4],
}

/// `#rrggbb`.
pub const fn rgb(c: u32) -> Rgb {
    [
        ((c >> 16) & 255) as f64 / 255.0,
        ((c >> 8) & 255) as f64 / 255.0,
        (c & 255) as f64 / 255.0,
    ]
}

pub const fn tokens(dark: bool) -> Tokens {
    if dark {
        Tokens {
            surface: rgb(0x17_18_1c),
            track: rgb(0x34_35_3b),
            accent: rgb(0x32_91_ff),
            frosted: [rgb(0x2a_2c_31), rgb(0x1c_1d_21)],
            well: [1.0, 1.0, 1.0, 0.06],
        }
    } else {
        Tokens {
            surface: rgb(0xde_df_e2),
            track: rgb(0xc6_c5_c9),
            accent: rgb(0x32_91_ff),
            frosted: [rgb(0xf9_fa_fc), rgb(0xe2_e4_e9)],
            well: [0.0, 0.0, 0.0, 0.055],
        }
    }
}

/// What all controls of a page share (`createRuntime`): the time of their loop, the pointer their
/// rims lean towards, and the finger that is down. It is [`crate::engine::Engine::knobs`].
///
/// It is not the engine's: that one's lean stays away under reduced motion and this one's is there at
/// once, and the loop of the controls rests by itself, whatever else on the page still moves.
#[derive(Clone, Debug, Default)]
pub struct Runtime {
    /// The frame it has been moved on to, and the seconds since the one before.
    at: Option<f64>,
    dt: f64,
    running: bool,
    /// Something has happened since the last frame (`wake`), and whether this frame is one of the original's: its loop
    /// has none while nothing moves and nothing happens.
    woken: bool,
    awake: bool,
    pointer: [f64; 2],
    active: bool,
    moved: bool,
    relight: bool,
    mix: f64,
    /// Where the pointer is while it is down.
    beam: Option<[f64; 2]>,
}

impl Runtime {
    /// The same event may come from every control of the page.
    fn hear(&mut self, event: &Event) {
        self.woken = true;
        match event {
            Event::Move(at) => {
                (self.pointer, self.active, self.moved) = (*at, true, true);
                if let Some(beam) = &mut self.beam {
                    *beam = *at;
                }
            }
            Event::Gone => (self.active, self.moved) = (false, true),
            Event::Down(at) => self.beam = Some(*at),
            Event::Up(_) => self.beam = None,
            _ => {}
        }
    }

    /// The first control of a frame moves it on; the others find it moved. Returns the seconds of this frame.
    fn begin(&mut self, tick: Tick) -> f64 {
        if self.at == Some(tick.now) {
            return self.dt;
        }
        // The first frame after a rest counts as one of 60 in a second.
        self.dt = match self.at {
            Some(at) if self.running => (tick.now - at).clamp(0.0, 1.0 / 30.0),
            _ => 1.0 / 60.0,
        };
        self.awake = self.at.is_none() || self.running || std::mem::take(&mut self.woken);
        self.at = Some(tick.now);
        let (to, before) = (f64::from(u8::from(self.active)), self.mix);
        self.mix = if tick.still {
            to
        } else {
            self.mix + (to - self.mix) * (self.dt * 6.0).min(1.0)
        };
        if (self.mix - to).abs() < 0.002 {
            self.mix = to;
        }
        self.relight = self.moved || self.mix != before;
        self.moved = false;
        self.running = self.mix != to;
        self.dt
    }
}

/// The glass and the layer beneath it, as a control gives them for a frame.
pub type Drawn = (Shape, Vec<Item>);

/// What a control brings of its own (`GlassViewSpec`): its springs, and what it looks like with them.
pub trait Motion {
    /// Moves on by so many seconds; true while anything still moves. `still`: to where it is going, at once.
    fn step(&mut self, dt: f64, still: bool) -> bool;
    fn draw(&self) -> Drawn;
}

/// A length as a browser lays it out: in 64ths of a px, the rest cut off. (A canvas is measured where it lies, and
/// the light comes from there.)
pub fn laid(v: f64) -> f64 {
    (v * 64.0).trunc() / 64.0
}

/// One control's canvas: what it shows, its light, and what of it has to be worked out again (`View`).
#[derive(Clone)]
pub struct Canvas {
    /// The canvas on the page, in CSS px.
    pub at: Rect,
    /// CSS px to a design unit.
    pub unit: f64,
    pub dark: bool,
    /// `--glass-surface`: what the glass sits on. `None`: the theme's.
    pub surface: Option<Rgb>,
    /// A press does not light it.
    pub disabled: bool,
    dirty: bool,
    /// It stands elsewhere than it did (the page was scrolled): its light is aimed again, and nothing else.
    carried: bool,
    dpr: f64,
    back: Vec<Item>,
    uniforms: KnobUniforms,
    /// The glass it was last drawn with: its middle and half sizes as they show.
    lens: [f64; 4],
    /// Where the pointer's light last came from, in half degrees.
    aim: Option<i32>,
    mix: f64,
    glow: Spring,
    /// Where the press landed, from the middle of the glass, in CSS px.
    glow_at: [f64; 2],
    press: bool,
    key: bool,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            at: Rect::default(),
            unit: 1.0,
            dark: false,
            surface: None,
            disabled: false,
            dirty: true,
            carried: false,
            dpr: 0.0,
            back: Vec::new(),
            uniforms: KnobUniforms::zeroed(),
            lens: [0.0; 4],
            aim: None,
            mix: 0.0,
            glow: Spring::default(),
            glow_at: [0.0; 2],
            press: false,
            key: false,
        }
    }
}

impl Canvas {
    /// Something its picture is made of has changed: it is drawn again on the next frame, moving or not.
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// Where it stands and how large its unit is. (A control that has moved under a still pointer is lit from another side.)
    pub fn place(&mut self, at: Rect, unit: f64) {
        let size = |r: Rect, unit: f64| (r.w, r.h, unit);
        self.dirty |= size(at, unit) != size(self.at, self.unit);
        self.carried |= (at.x, at.y) != (self.at.x, self.at.y);
        (self.at, self.unit) = (at, unit);
    }

    pub fn theme(&mut self, dark: bool, surface: Option<Rgb>) {
        if (dark, surface) != (self.dark, self.surface) {
            (self.dark, self.surface, self.dirty) = (dark, surface, true);
        }
    }

    /// Every event of the page. `focused`: it came to this control, if it is a key.
    pub fn event(&mut self, event: &Event, focused: bool, runtime: &mut Runtime) {
        runtime.hear(event);
        match event {
            Event::Up(_) => self.press = false,
            Event::Key {
                key: Key::Space | Key::Enter,
                down,
                ..
            } => {
                let held = *down && focused;
                // (A key that repeats is the same press.)
                if held && !self.key && !self.press {
                    self.glow_at = [0.0; 2];
                }
                self.key = held;
            }
            _ => {}
        }
    }

    /// The focus has gone elsewhere.
    pub fn blur(&mut self) {
        self.key = false;
    }

    /// One frame. `over`: what is under the pressed pointer is this control. True while anything moves.
    pub fn frame(
        &mut self,
        runtime: &mut Runtime,
        tick: Tick,
        dpr: f64,
        over: bool,
        control: &mut impl Motion,
    ) -> bool {
        let dt = runtime.begin(tick);
        // `pixelRatio`: a canvas of these has 2 px to a CSS px at most.
        let dpr = if dpr > 0.0 { dpr.min(2.0) } else { 1.0 };
        if dpr != self.dpr {
            (self.dpr, self.dirty) = (dpr, true);
        }
        let moving = control.step(dt, tick.still);
        let awake = runtime.awake || moving || self.dirty || self.carried;
        let shining = awake && self.shine(dt, tick.still, runtime.beam.filter(|_| over));
        // What came to rest on this very frame is not drawn again: it is less than can be seen from where it was.
        if moving || self.dirty {
            self.dirty = false;
            let (shape, back) = control.draw();
            self.back = back;
            self.set(&shape);
            self.turn(runtime);
        } else if runtime.relight || self.carried {
            self.turn(runtime);
        }
        self.carried = false;
        runtime.running |= moving | shining;
        runtime.running
    }

    /// The light of a press (`pointerLight`): it comes up where the pointer went down on the glass, or where
    /// the glass came under it, and stays at that point of the glass until it is let go.
    fn shine(&mut self, dt: f64, still: bool, beam: Option<[f64; 2]>) -> bool {
        let [x, y, hx, hy] = self.lens;
        let u = self.unit;
        if let Some(at) = beam
            && hx > 0.0
            && !self.press
            && !self.disabled
        {
            let off = [at[0] - (self.at.x + x * u), at[1] - (self.at.y + y * u)];
            if off[0].abs() <= hx * u && off[1].abs() <= hy * u {
                (self.press, self.glow_at) = (true, off);
            }
        }
        let held = self.press || self.key;
        let target = if held { light::PRESS } else { 0.0 };
        let moving = if still {
            self.glow = Spring::at(target);
            false
        } else {
            let t = if held {
                tune(TAU / light::RISE, 1.0 - light::RISE_BOUNCE)
            } else {
                tune(TAU / light::FADE, 1.0)
            };
            self.glow.step(target, t, dt)
        };
        let shine = unit(self.glow.x);
        let strength = if self.dark {
            light::STRENGTH_DARK
        } else {
            light::STRENGTH
        };
        let span = (light::SIZE * 2.0 * hx.max(hy) * u).clamp(light::SIZE_MIN, light::SIZE_MAX);
        self.uniforms.uLight = if shine > 0.0 && u > 0.0 {
            [
                self.glow_at[0] / u,
                self.glow_at[1] / u,
                span / u,
                shine * strength,
            ]
            .map(|v| v as f32)
        } else {
            [0.0, 0.0, 1.0, 0.0]
        };
        moving
    }

    /// Where the light on the rim comes from (`aimLight`). It turns in steps of half a degree, each less than a level of light.
    fn turn(&mut self, runtime: &Runtime) {
        let [x, y, ..] = self.lens;
        let dx = runtime.pointer[0] - (self.at.x + x * self.unit);
        let dy = runtime.pointer[1] - (self.at.y + y * self.unit);
        if dx.hypot(dy) > 0.5 {
            // (A half goes up, as `Math.round` has it.)
            let aim = (dy.atan2(dx) * (360.0 / PI) + 0.5).floor();
            if self.aim != Some(aim as i32) {
                self.aim = Some(aim as i32);
                let a = aim * PI / 360.0;
                self.uniforms.uLightDir = [a.cos() as f32, a.sin() as f32];
            }
        }
        self.mix = runtime.mix;
        self.uniforms.uLightMix = self.mix as f32;
    }

    /// The glass of this frame (`render`).
    fn set(&mut self, s: &Shape) {
        self.lens = [s.x, s.y, s.hx * s.stretch[0], s.hy * s.stretch[1]];
        let to = self.unit * self.dpr;
        let theme = tokens(self.dark);
        let [center, edge] = s.frosted.unwrap_or(theme.frosted);
        let f = |v: f64| v as f32;
        let size = |v: f64| f((v * self.dpr).round().max(2.0));
        self.uniforms = KnobUniforms {
            uFrostCenter: center.map(f),
            uFrost: f(s.frost),
            uFrostEdge: edge.map(f),
            uInner: f(s.inner),
            uSurface: self.surface.unwrap_or(theme.surface).map(f),
            uTopRefl: f(s.top_refl),
            uLight: self.uniforms.uLight,
            uPage: [0.0, 0.0, 1.0, 1.0],
            uGrow: [1.0, 1.0, 1.0, 0.0],
            uSize: [size(self.at.w), size(self.at.h)],
            uCenter: [f(s.x), f(s.y)],
            uStretch: s.stretch.map(f),
            uHalf: [f(s.hx.max(0.5)), f(s.hy.max(0.5))],
            uShift: [f(s.shift), 0.0],
            uLightDir: if self.aim.is_some() {
                self.uniforms.uLightDir
            } else {
                [0.0, -1.0]
            },
            uAt: [0.0; 2],
            uUnit: f(to),
            uDevicePx: f(1.0 / to),
            uRadius: f(s.radius.min(s.hx.min(s.hy) - 0.5).max(0.0)),
            uBevel: f(s.bevel.max(1.0)),
            uRefract: f(s.refract),
            uMag: f(s.mag),
            uDisp: f(s.disp),
            uBlurC: f(s.blur_center),
            uBlurE: f(s.blur_edge),
            // The blur was tuned where a design unit of the slider was 2.27 device px.
            uBlurShift: f((to / 2.27).max(1e-3).log2()),
            uLightMix: self.uniforms.uLightMix,
            uRim: f(s.rim),
            uCaustic: f(s.caustic),
            uLensOn: 1.0,
            uShSoft: f(s.shadow_softness),
            uShOff: f(s.shadow_offset),
            uShOp: f(s.shadow),
            uFgHide: 0.0,
        };
    }

    /// The parameters it was last drawn with.
    pub fn uniforms(&self) -> &KnobUniforms {
        &self.uniforms
    }

    /// What it puts on the page.
    pub fn small(&self) -> Item {
        Item::Small(Box::new(Small {
            at: Rect {
                w: laid(self.at.w),
                h: laid(self.at.h),
                ..self.at
            },
            origin: [0.0; 2],
            scale: [1.0; 2],
            uniforms: self.uniforms,
            back: self.back.clone(),
            front: Vec::new(),
        }))
    }
}

/// In the order of `struct Lens` in `knob.wgsl`.
///
/// `uPage`, `uGrow` and `uAt` say where the canvas lies on what is drawn to, and are the painter's:
/// `uPage` which part of the backdrop's texture is this control's, `uGrow` how much larger it is drawn
/// each way, its opacity, and the height to turn it over in (0: as it is), `uAt` its top left in device px.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[allow(non_snake_case)]
pub struct KnobUniforms {
    pub uFrostCenter: [f32; 3],
    pub uFrost: f32,
    pub uFrostEdge: [f32; 3],
    pub uInner: f32,
    pub uSurface: [f32; 3],
    pub uTopRefl: f32,
    pub uLight: [f32; 4],
    pub uPage: [f32; 4],
    pub uGrow: [f32; 4],
    pub uSize: [f32; 2],
    pub uCenter: [f32; 2],
    pub uStretch: [f32; 2],
    pub uHalf: [f32; 2],
    pub uShift: [f32; 2],
    pub uLightDir: [f32; 2],
    pub uAt: [f32; 2],
    pub uUnit: f32,
    pub uDevicePx: f32,
    pub uRadius: f32,
    pub uBevel: f32,
    pub uRefract: f32,
    pub uMag: f32,
    pub uDisp: f32,
    pub uBlurC: f32,
    pub uBlurE: f32,
    pub uBlurShift: f32,
    pub uLightMix: f32,
    pub uRim: f32,
    pub uCaustic: f32,
    pub uLensOn: f32,
    pub uShSoft: f32,
    pub uShOff: f32,
    pub uShOp: f32,
    pub uFgHide: f32,
}
