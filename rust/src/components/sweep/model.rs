//! The timeline of the wave that a sweep turns a page behind: where its front, its colour, its edges
//! and its particles are at each moment. A port of glass-wave-model.ts, which is taken whole from
//! Distortion Waves 0.1.0 by Jakub Antalik (libraries.dev/waves),
//! github.com/Jakubantalik/Libraries.dev, packages/distortion-waves/src/model.ts.
//!
//! MIT License. Copyright (c) 2026 Jakub Antalik.
//! Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
//! associated documentation files (the "Software"), to deal in the Software without restriction,
//! including without limitation the rights to use, copy, modify, merge, publish, distribute,
//! sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions: The above copyright notice and this
//! permission notice shall be included in all copies or substantial portions of the Software.
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
//! NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
//! NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
//! DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
//!
//! Everything on the screen is a pure function of one progress number. Lengths are in points (the
//! screen's px over its scale, see [`super`]), times in seconds.

use std::f64::consts::PI;

use crate::scene::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A front that goes up from the bottom.
    Vertical,
    /// A front that goes across from the left.
    Horizontal,
    /// A ring.
    Center,
}

/// 0 to 255 each.
pub type Rgb255 = [f64; 3];

#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    /// Nine at most.
    pub colors: Vec<Rgb255>,
    /// The fringe riding ahead of the front.
    pub ahead: Rgb255,
    /// The fringe trailing behind it.
    pub behind: Rgb255,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaletteName {
    Colorful,
    Green,
    Ocean,
    Sunset,
    Mono,
}

type Told = ([[u8; 3]; 7], [u8; 3], [u8; 3]);

#[rustfmt::skip]
const PALETTES: [Told; 5] = [
    ([[255, 201, 21], [126, 196, 255], [180, 40, 230], [235, 100, 160], [255, 176, 122], [154, 160, 255], [127, 217, 238]], [255, 122, 182], [90, 190, 255]),
    ([[53, 186, 0], [140, 235, 90], [0, 196, 110], [190, 250, 130], [40, 160, 60], [110, 225, 160], [90, 210, 40]], [196, 255, 120], [0, 150, 70]),
    ([[40, 120, 255], [90, 200, 255], [20, 80, 200], [120, 230, 240], [60, 150, 255], [150, 180, 255], [0, 180, 220]], [150, 230, 255], [30, 70, 220]),
    ([[255, 140, 60], [255, 90, 120], [255, 200, 80], [240, 70, 90], [255, 170, 120], [220, 90, 200], [255, 120, 80]], [255, 220, 120], [200, 60, 160]),
    ([[240, 240, 245], [200, 205, 215], [255, 255, 255], [170, 175, 190], [225, 228, 235], [190, 195, 205], [245, 245, 250]], [255, 255, 255], [160, 165, 180]),
];

/// The palettes on a light surface: the same hues less their pale tints. On white the pale greens and
/// blues, and the lighter fringe riding ahead of the front, read as a milky ring rather than as
/// colour, so the fringe ahead is the palette's own mid colour. Mono, near-white for a dark screen,
/// is mid greys, lighter ahead of the front and deeper behind it.
#[rustfmt::skip]
const LIGHT_PALETTES: [Told; 5] = [
    ([[255, 186, 0], [70, 160, 255], [180, 40, 230], [235, 90, 150], [255, 140, 80], [120, 110, 255], [40, 190, 220]], [235, 90, 150], [70, 160, 255]),
    ([[53, 186, 0], [40, 160, 60], [0, 196, 110], [90, 210, 40], [0, 150, 70], [60, 200, 120], [70, 180, 20]], [53, 186, 0], [0, 150, 70]),
    ([[40, 120, 255], [20, 80, 200], [60, 150, 255], [0, 140, 220], [30, 70, 220], [90, 130, 255], [0, 160, 230]], [60, 150, 255], [30, 70, 220]),
    ([[255, 140, 60], [255, 90, 120], [240, 150, 40], [240, 70, 90], [255, 120, 80], [220, 90, 200], [235, 100, 60]], [255, 140, 60], [200, 60, 160]),
    ([[150, 154, 162], [120, 124, 134], [175, 178, 186], [105, 109, 118], [140, 144, 152], [165, 168, 176], [128, 132, 140]], [175, 178, 186], [100, 104, 112]),
];

fn told((colors, ahead, behind): &Told) -> Palette {
    let of = |c: &[u8; 3]| c.map(f64::from);
    Palette {
        colors: colors.iter().map(of).collect(),
        ahead: of(ahead),
        behind: of(behind),
    }
}

impl PaletteName {
    pub fn palette(self) -> Palette {
        told(&PALETTES[self as usize])
    }
    pub fn light(self) -> Palette {
        told(&LIGHT_PALETTES[self as usize])
    }
}

fn mix(a: Rgb255, b: Rgb255, t: f64) -> Rgb255 {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

impl Palette {
    /// One colour, lighter ahead of the front and deeper behind it.
    pub fn single(c: Rgb255) -> Self {
        Self {
            colors: vec![c, mix(c, [255.0; 3], 0.25), c, mix(c, [0.0; 3], 0.15)],
            ahead: mix(c, [255.0; 3], 0.45),
            behind: mix(c, [0.0; 3], 0.3),
        }
    }
    /// One colour for a light surface: no pale tint ahead of the front.
    pub fn light_single(c: Rgb255) -> Self {
        Self {
            colors: vec![c, mix(c, [255.0; 3], 0.1), c, mix(c, [0.0; 3], 0.15)],
            ahead: c,
            behind: mix(c, [0.0; 3], 0.3),
        }
    }
    /// A palette's light-surface version: a built-in palette's own light one; any other palette as it is.
    fn light(&self) -> Self {
        PALETTES
            .iter()
            .position(|p| told(p) == *self)
            .map_or_else(|| self.clone(), |i| told(&LIGHT_PALETTES[i]))
    }
}

/// How the wave changes on a light surface. Its colour is 40% fainter (the front, the edges, the edge
/// line and the glow gathering at the source); the lens's blur is about a third, and its trail behind
/// the front half as long, since blurred dark text on white turns to a grey fog where on a dark screen
/// it hardly shows. Mono has no edge line there. The shaders draw the edge line and the particles
/// near-black instead of white and leave out the near-white core behind the front.
pub struct Light {
    pub colour: f64,
    pub blur: f64,
    pub trail: f64,
}
pub const LIGHT: Light = Light {
    colour: 0.6,
    blur: 0.35,
    trail: 0.5,
};

/// The wave's numbers, and the same again with each of them left out or given.
macro_rules! numbers {
    ($($(#[$told:meta])* $name:ident,)*) => {
        #[derive(Clone, Debug, PartialEq)]
        pub struct Style {
            pub kind: Kind,
            $($(#[$told])* pub $name: f64,)*
            /// The front's travel curve, as CSS `cubic-bezier()`.
            pub easing: [f64; 4],
            pub palette: Palette,
        }

        /// Any of the wave's own numbers, over the defaults of its kind. Lengths are in points: they grow with the screen.
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct Tuned {
            $($(#[$told])* pub $name: Option<f64>,)*
            /// The front's travel curve, as CSS `cubic-bezier()`.
            pub easing: Option<[f64; 4]>,
        }

        impl Tuned {
            /// Nothing of its own: the defaults.
            pub const NONE: Self = Self { $($name: None,)* easing: None };

            pub fn over(&self, style: &mut Style) {
                $(if let Some(v) = self.$name.filter(|v| v.is_finite()) { style.$name = v; })*
                if let Some(v) = self.easing.filter(|v| v.iter().all(|v| v.is_finite())) { style.easing = v; }
            }
        }
    };
}

numbers! {
    // Timing
    anticipation,
    travel,
    launch_gap,
    linger,
    rim_fade,
    return_speed,
    // Gravity
    pull,
    inhale,
    gather_glow,
    gather_dots,
    // Swell
    amplitude,
    lens_width,
    aberration,
    swell,
    // Progressive blur
    blur,
    blur_ahead,
    blur_behind,
    // Colour on the front
    lead,
    tail,
    strength,
    // Colour on the edges
    rim_width,
    rim_unevenness,
    rim_strength,
    rim_softness,
    corner_radius,
    rim_pulse,
    hairline_width,
    hairline_opacity,
    hairline_white,
    hairline_linger,
    hairline_fade,
    // Touch
    orientation,
    // Particles
    particle_count,
    particle_size,
    particle_reach,
    particle_flight,
    particle_gap,
    particle_life,
    particle_spread,
}

impl Style {
    /// The tuned defaults for a kind.
    pub fn of(kind: Kind) -> Self {
        let base = Self {
            kind,
            anticipation: 0.5,
            travel: 2.28,
            launch_gap: 0.0,
            linger: -0.35,
            rim_fade: 3.03,
            return_speed: 1.45,
            pull: 24.0,
            inhale: 56.0,
            gather_glow: 0.33,
            gather_dots: 1.0,
            amplitude: 34.0,
            lens_width: 150.0,
            aberration: 0.78,
            swell: 22.0,
            blur: 18.0,
            blur_ahead: 90.0,
            blur_behind: 240.0,
            lead: 130.0,
            tail: 300.0,
            strength: 0.92,
            rim_width: 14.0,
            rim_unevenness: 1.0,
            rim_strength: 0.82,
            rim_softness: 343.0,
            corner_radius: 62.0,
            rim_pulse: 0.6,
            hairline_width: 1.5,
            hairline_opacity: 0.9,
            hairline_white: 0.95,
            hairline_linger: 0.47,
            hairline_fade: 3.0,
            orientation: 0.5,
            particle_count: 64.0,
            particle_size: 1.8,
            particle_reach: 150.0,
            particle_flight: 30.0,
            particle_gap: 24.0,
            particle_life: 2.19,
            particle_spread: 1.0,
            easing: [0.22, 1.0, 0.36, 1.0],
            palette: PaletteName::Colorful.palette(),
        };
        if kind != Kind::Center {
            return base;
        }
        Self {
            anticipation: 0.25,
            travel: 3.43,
            rim_fade: 2.51,
            hairline_linger: 0.96,
            strength: 0.6,
            rim_strength: 0.6,
            aberration: 0.0,
            gather_glow: 0.0,
            gather_dots: 0.0,
            particle_count: 89.0,
            particle_life: 3.93,
            particle_spread: 0.64,
            palette: PaletteName::Green.palette(),
            corner_radius: 48.0,
            pull: 14.4,
            inhale: 33.6,
            amplitude: 20.4,
            lens_width: 90.0,
            swell: 13.2,
            blur: 10.8,
            blur_ahead: 54.0,
            blur_behind: 144.0,
            lead: 78.0,
            tail: 180.0,
            rim_softness: 205.8,
            particle_reach: 90.0,
            particle_flight: 18.0,
            particle_gap: 11.0,
            ..base
        }
    }

    /// The style for a light surface (see [`LIGHT`]), with its palette's light version. Applied over
    /// everything else, so a style tuned on one surface keeps its proportions on the other.
    pub fn on_light(&self) -> Self {
        let mono = [PaletteName::Mono.palette(), PaletteName::Mono.light()];
        Self {
            strength: self.strength * LIGHT.colour,
            rim_strength: self.rim_strength * LIGHT.colour,
            hairline_opacity: if mono.contains(&self.palette) {
                0.0
            } else {
                self.hairline_opacity * LIGHT.colour
            },
            gather_glow: self.gather_glow * LIGHT.colour,
            blur: self.blur * LIGHT.blur,
            blur_behind: self.blur_behind * LIGHT.trail,
            palette: self.palette.light(),
            ..self.clone()
        }
    }

    /// Seconds for the whole of it, by when the swell has settled, the edges have cleared and the last
    /// dot has faded.
    pub fn duration(&self) -> f64 {
        self.anticipation
            + (self.travel * 0.6)
                .max(self.linger + self.rim_fade)
                .max(self.linger + self.hairline_linger + self.hairline_fade)
                .max(self.particle_life)
    }

    /// The front's travel curve.
    fn travelled(&self, x: f64) -> f64 {
        let [x1, y1, x2, y2] = self.easing;
        bezier([x1.clamp(0.0, 1.0), y1, x2.clamp(0.0, 1.0), y2], x)
    }
}

/// CSS `cubic-bezier()`, solved by halving.
pub fn bezier([x1, y1, x2, y2]: [f64; 4], x: f64) -> f64 {
    let b = |s: f64, a: f64, c: f64| {
        let r = 1.0 - s;
        3.0 * r * r * s * a + 3.0 * r * s * s * c + s * s * s
    };
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let s = (lo + hi) / 2.0;
        if b(s, x1, x2) < x {
            lo = s;
        } else {
            hi = s;
        }
    }
    b((lo + hi) / 2.0, y1, y2)
}

const RIM_EASING: [f64; 4] = [0.42, 0.0, 0.58, 1.0];

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The wave's front at one moment, and what goes with it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Front {
    pub ox: f64,
    pub oy: f64,
    pub tilt: f64,
    pub spine: f64,
    pub radius: f64,
    pub moved: f64,
    pub squash: f64,
    pub time: f64,
    pub energy: f64,
    pub swell: f64,
    pub width: f64,
    pub height: f64,
    pub gravity: f64,
    pub glow: f64,
    pub clear_radius: f64,
    pub hair_clear_radius: f64,
    pub rim: f64,
    pub sparkle: f64,
    pub flying: f64,
    pub launched: bool,
    pub has_cleared: bool,
    pub ring: bool,
    pub sideways: bool,
    pub hold: f64,
}

pub const COVER_ZONE: f64 = 60.0;
const ARC_SQUASH: f64 = 1.4;
const RELEASE: f64 = 0.22;
const GATHERED_GLOW: f64 = 0.5;
const OVERSHOOT: f64 = 100.0;
const MAX_TILT: f64 = 0.45;
const SETTLE_START: f64 = 0.2;
const SETTLE_END: f64 = 0.55;

impl Front {
    /// Where the wave is at `progress`, 0 to 1 of its duration. `focus`: what was touched on its
    /// source, which the front leans towards.
    pub fn at(
        progress: f64,
        source: &Rect,
        width: f64,
        height: f64,
        style: &Style,
        focus: Option<[f64; 2]>,
    ) -> Self {
        let dur = style.duration();
        let t = progress.clamp(0.0, 1.0) * dur;
        let since = t - style.anticipation;
        let gathered = smooth(0.0, style.anticipation.max(0.001), t);
        let x = (since / style.travel).clamp(0.0, 1.0);
        let moved = style.travelled(x);

        let ring = style.kind == Kind::Center;
        let sideways = style.kind == Kind::Horizontal;
        let full_squash = if ring { 1.0 } else { ARC_SQUASH };
        let [mid_x, mid_y] = source.middle();
        let start_radius = source.w.min(source.h) / 2.0;
        let length = if sideways { source.h } else { source.w };
        let start_spine = if ring {
            0.0
        } else {
            (length / 2.0 - start_radius).max(0.0)
        };
        let turned = if sideways { PI / 2.0 } else { 0.0 };
        let (ay, ax) = turned.sin_cos();

        let mut lean = 0.0;
        if let Some([fx, fy]) = focus.filter(|_| !ring) {
            let off = if sideways { fy - mid_y } else { fx - mid_x };
            lean = (off / (length / 2.0).max(1.0)).clamp(-1.0, 1.0);
        }
        let full_shift = lean * length / 2.0 * style.orientation;
        let full_lean = lean * style.orientation * MAX_TILT;
        let opening = smooth(0.0, 0.45, moved);

        let (sn, cs) = (turned + full_lean).sin_cos();
        let mut reach: f64 = 0.0;
        // The four corners of the area.
        for [x, y] in [[0.0, 0.0], [width, 0.0], [0.0, height], [width, height]] {
            let dx = x - mid_x - full_shift * ax;
            let dy = y - mid_y - full_shift * ay;
            reach = reach.max(((cs * dx + sn * dy) * full_squash).hypot(-sn * dx + cs * dy));
        }
        let crossed = reach + (style.swell + COVER_ZONE) * full_squash;
        let settling = 1.0 - smooth(SETTLE_START, SETTLE_END, x);
        let launch_radius = start_radius + style.launch_gap.max(0.0);
        let radius = if since < 0.0 {
            launch_radius + style.inhale * (1.0 - gathered)
        } else {
            launch_radius + (crossed + OVERSHOOT - launch_radius) * moved
        };
        let gathered_glow = (GATHERED_GLOW * style.gather_glow.max(0.0)).min(1.0);
        let clear_start = start_radius - style.rim_softness;
        let clear_end = reach + (style.rim_softness + style.swell) * full_squash;
        let cleared = |since: f64, fade: f64| {
            clear_start + (clear_end - clear_start) * bezier(RIM_EASING, since / fade.max(0.01))
        };
        // The lean toward the press is in place as the front leaves the source: it turns in over the
        // first tenth of the move, not while the front opens.
        let facing = smooth(0.0, 0.1, moved);
        Self {
            ox: mid_x + full_shift * facing * ax,
            oy: mid_y + full_shift * facing * ay,
            tilt: turned + full_lean * facing,
            spine: start_spine * (1.0 - opening),
            radius,
            moved,
            squash: 1.0 + (full_squash - 1.0) * smooth(0.0, 0.5, moved),
            time: t,
            energy: smooth(0.0, 0.05, x) * settling,
            swell: style.swell * smooth(0.0, 0.3, moved),
            width,
            height,
            gravity: style.pull * gathered * (1.0 - smooth(0.0, RELEASE, since)),
            glow: if since < 0.0 {
                gathered_glow * gathered
            } else {
                (gathered_glow + (1.0 - gathered_glow) * smooth(0.0, 0.07, x)) * settling
            },
            clear_radius: cleared(since - style.linger, style.rim_fade),
            hair_clear_radius: cleared(
                since - style.linger - style.hairline_linger,
                style.hairline_fade,
            ),
            rim: style.rim_strength * smooth(0.0, 0.1, x) * (1.0 - smooth(0.9, 1.0, t / dur)),
            sparkle: smooth(0.0, style.anticipation.max(0.001) * 0.35, t),
            flying: since.max(0.0),
            launched: since > 0.0,
            has_cleared: radius > crossed,
            ring,
            sideways,
            hold: if ring { start_radius } else { 0.0 },
        }
    }
}

/// The lumps on the edges: centre, length and depth of each, flattened.
pub const LUMPS: usize = 7;

/// The fraction of the sine of a number, blown up: scattered, and the same every time.
fn scattered(v: f64) -> f64 {
    let v = v.sin() * 43758.5453;
    v - v.floor()
}

pub fn rim_lumps(
    time: f64,
    width: f64,
    height: f64,
    corner_radius: f64,
    pulse: f64,
) -> [[f64; 3]; LUMPS] {
    let ex = (width / 2.0 - corner_radius).max(0.0);
    let ey = (height / 2.0 - corner_radius).max(0.0);
    let perimeter = 4.0 * (ex + ey + 0.5 * PI * corner_radius);
    let n = LUMPS as f64;
    std::array::from_fn(|i| {
        let i = i as f64;
        let a = scattered(i * 12.9898 + 1.3);
        let b = scattered(i * 78.233 + 4.1);
        let c = scattered(i * 39.425 + 2.7);
        let breath =
            (0.25 + 0.3 * pulse) * (time * (1.1 + 1.2 * a) * (1.0 + pulse) + i * 2.4).sin();
        [
            perimeter * (i + 0.35 * a) / n + time * (-22.0 + 44.0 * b) * (1.0 + 2.0 * pulse),
            perimeter / n * (0.2 + 0.25 * c),
            (0.2 + 2.6 * b) * (1.0 + breath),
        ]
    })
}

const FAN: f64 = 0.22;
const BOW: f64 = 0.3;

fn hashed(i: f64, n: f64, salt: f64) -> f64 {
    scattered(i * 12.9898 + n * 78.233 + salt * 37.719)
}

/// One speck of light, and all that is its own: no two alike, and the same ones every time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub index: f64,
    pub column: f64,
    pub heading: f64,
    pub pace: f64,
    pub drift: f64,
    pub sway: f64,
    pub sway_rate: f64,
    pub twinkle_rate: f64,
    pub phase: f64,
    pub life: f64,
    pub size: f64,
    pub brightness: f64,
    pub hop: f64,
    pub hop_offset: f64,
}

/// More than this many would be a mistake.
const MOST_PARTICLES: f64 = 4096.0;

pub fn particles(style: &Style) -> Vec<Particle> {
    // (`Math.round`: halves go up.)
    let count = (style.particle_count + 0.5)
        .floor()
        .clamp(0.0, MOST_PARTICLES) as usize;
    (1..=count)
        .map(|i| {
            let i = i as f64;
            let scatter = |step: f64| (i * step) % 1.0;
            let small = scatter(0.5497004779);
            Particle {
                index: i,
                column: (scatter(0.7548776662) * 2.0 - 1.0) * 0.92,
                heading: scatter(0.7548776662) * 2.0 * PI,
                pace: 0.35 + 0.72 * scatter(0.8191725134).sqrt(),
                drift: 15.0 + 50.0 * scatter(0.6710436067),
                sway: 3.0 + 11.0 * scatter(0.4142135624),
                sway_rate: 2.5 + 3.5 * scatter(0.7320508076),
                twinkle_rate: 8.0 + 12.0 * scatter(0.2360679775),
                phase: scatter(0.6180339887) * 2.0 * PI,
                life: style.particle_life * (0.4 + 0.6 * scatter(0.6457513111)),
                size: style.particle_size * (0.55 + 0.45 * small * small),
                brightness: 0.3 + 0.7 * scatter(0.6055512755),
                hop: 0.16 + 0.14 * scatter(0.1231056256),
                hop_offset: scatter(0.472135955),
            }
        })
        .collect()
}

impl Particle {
    /// Its place and opacity at this point of the wave.
    pub fn at(&self, front: &Front, source: &Rect, style: &Style) -> [f64; 3] {
        let twinkle = 0.5 + 0.5 * (front.time * self.twinkle_rate + self.phase).sin();
        let glint = self.brightness * (0.7 + 0.3 * twinkle);
        let spread = style.particle_spread.clamp(0.0, 1.0);
        let [mid_x, mid_y] = source.middle();
        let corner = source.w.min(source.h) / 2.0;
        if !front.launched {
            let hops = front.time / self.hop + self.hop_offset;
            let count = hops.floor();
            let along = hops - count;
            let hopping = smooth(0.0, 0.25, along) * (1.0 - smooth(0.55, 1.0, along));
            let ending = 1.0 - smooth(style.anticipation * 0.75, style.anticipation, front.time);
            let a = front.sparkle * hopping * ending * glint * style.gather_dots;
            let away = |nearest: f64| {
                nearest + (style.particle_reach - nearest).max(0.0) * hashed(self.index, count, 2.0)
            };
            let travelled = style.particle_flight * along * along;
            if front.ring {
                let angle = hashed(self.index, count, 1.0) * 2.0 * PI;
                let d = away(corner + style.particle_gap + style.particle_flight) - travelled;
                return [mid_x + angle.cos() * d, mid_y + angle.sin() * d, a];
            }
            let (half, face) = if front.sideways {
                (source.h / 2.0, source.w / 2.0)
            } else {
                (source.w / 2.0, source.h / 2.0)
            };
            let x = (hashed(self.index, count, 1.0) * 2.0 - 1.0) * (half + 24.0);
            // From `far` off the source's face to the face itself: `x` along its long side, kept off
            // the rounded ends where it lands.
            let far = face + away(style.particle_gap + style.particle_flight);
            let landing = x.max(-half + corner).min(half - corner);
            let (start, end) = if front.sideways {
                ([mid_x + far, mid_y + x], [mid_x + face, mid_y + landing])
            } else {
                ([mid_x + x, mid_y - far], [mid_x + landing, mid_y - face])
            };
            let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
            let len = dx.hypot(dy).max(1.0);
            return [
                start[0] + dx / len * travelled,
                start[1] + dy / len * travelled,
                a,
            ];
        }
        let a = (1.0 - smooth(self.life * 0.55, self.life, front.flying)) * glint;
        let swaying = self.sway
            * (self.sway_rate * front.flying + self.phase).sin()
            * (front.flying / 0.25).min(1.0);
        if front.ring {
            let d =
                corner + ((front.radius - corner) * self.pace + self.drift * front.flying) * spread;
            let (dy, dx) = self.heading.sin_cos();
            return [
                front.ox + dx * d - dy * swaying,
                front.oy + dy * d + dx * swaying,
                a,
            ];
        }
        let widening = 1.0 + FAN * front.moved * self.pace * spread;
        let long = if front.sideways { source.h } else { source.w };
        let xx = self.column * long / 2.0 * widening + swaying;
        let h = (corner + (front.radius - corner) * self.pace * spread)
            * (1.0 - BOW * self.column * self.column)
            + self.drift * front.flying * spread;
        let (sn, cs) = front.tilt.sin_cos();
        [front.ox + cs * xx + sn * h, front.oy + sn * xx - cs * h, a]
    }
}

pub fn oklab(c: Rgb255) -> [f64; 3] {
    let [r, g, b] = c.map(|v| {
        let x = v / 255.0;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ]
}
