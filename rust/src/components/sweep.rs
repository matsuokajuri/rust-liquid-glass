//! A page turns behind a wave of colour: glass-sweep.ts (`sweepPage`, `sweepFrom`, `pullPage`).
//!
//! For the one moment a page is asked for something and becomes another (a slide that opens the next step, a
//! button that signs in): when the work is done a wave of colour gathers where it will leave from, drawing the
//! page a little towards it, and crosses the screen, bending and blurring the page as it passes, and the new
//! page is there behind it.
//!
//! What crosses the screen is Jakub Antalik's Distortion Waves (libraries.dev/waves, MIT: [`model`] and
//! wave.wgsl carry the notice). [`Look::Band`] is glimm's band, which came before it (glimm.dev, MIT, Noman
//! Ijaz): in the original it plays where there is no WebGL2 and for a turn drawn as glimm's own, such as a theme
//! switch ([`Numbers::theme`]). The page leans in first under a band, and under a ring that a slide has pulled
//! the page in for ([`Sweep::drag`]).
//!
//! A turn goes like this:
//!
//! 1. [`Sweep::play`], with [`sweep_from`] of what was pressed. False: nothing plays, turn the page yourself.
//! 2. [`Sweep::done`] once what the page waits on is there, [`Sweep::failed`] if it will not be.
//! 3. After a frame has been painted, [`Sweep::asks`] says once that the page is to change now. Change it, and
//!    call [`Sweep::turned`] when the new one is there.
//! 4. From then on paint the new page, and the sweep ([`Component::paint`]) over it: it lays its picture of the old
//!    page over the new one and cuts it a little behind the front, as the original does with the browser's own
//!    picture of it in a view transition. What was pressed is drawn over the sweep while [`Sweep::holds`].
//!
//! A press, the wheel or a key while the wave crosses lets the new page through at once; hand the event on to it too.
//!
//! MIT — <https://github.com/bilalgursen/liquid-glass>
//!
//! Not here, because it only spares a browser time and changes no pixel: compiling and picturing ahead in idle
//! moments (`warmSweep`). [`Sweep::prepare`] compiles ahead.

pub mod model;
mod paint;

use std::f64::consts::PI;
use std::rc::Rc;
use std::sync::{Arc, PoisonError};

use bytemuck::Zeroable as _;

use self::model::{
    COVER_ZONE, Front, Kind, Palette, Particle, Rgb255, Style, Tuned, particles, rim_lumps,
};
use self::paint::{Asked, Canvas, Cut, Drawn, Kit, Screen, Shared, Shown, Source, Veil};
pub use self::paint::{BandUniforms, DotUniforms, WaveUniforms};
use super::gather::{self, GATHER, REST, RunId};
use super::{Component, Event, Tick};
use crate::engine::Engine;
use crate::scene::{Item, Matrix, Own, Owner, Rect, Scene, Sheet};
use crate::spring::unit;
use crate::view::Rgb;

/// Where the wave comes from: a side of the screen, or `Center`, a ring that opens from the place that was pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Wave,
    Band,
}

/// A colour for each place: a + b × cos(2π(c × t + d)), a triplet each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cosine {
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub c: [f64; 3],
    pub d: [f64; 3],
}

/// The turn (`SWEEP`), as its docs page tells it: times in ms, lengths in CSS px.
///
/// `gather` is how long the page takes to lean in while the work runs (and the least the work is given), `snap`
/// how long the rest of the way takes once it is done (the whole way: less from where the lean already is),
/// `release` how long the page takes to let go, `run` how long the band travels, `ramp` how long it takes to come
/// up to strength. `hold` is how far in the page leans while it waits and `strike` how far in the blow takes it
/// once the work is done (1 is as far as a slide pulls the page at most; up to 2 is further in), `sink` how far
/// what was pressed goes in with the page once its sweep has begun (0: it is left as it is; 1: it shrinks towards
/// the point as the page beside it does), `beat` how long the blow waits once the work is done (0: it lands at
/// once), and `peek` how far along its travel the band waits. The blow lands as the band leaves: a crest runs out
/// through the old page, `ripple` strong (0: none; 1: a toast's own) and `ripple_run` long.
///
/// The band: `tight` is how narrow it is (higher is narrower), `curve` how far its ends trail its middle (a share
/// of the screen's height), `alpha` its strength at the crest, `brightness` its colour on a light page and `dim`
/// on a dark one, `swell` the highlights on the crest. A band given `colors` is a front with a wake. `edge` is how
/// far in from the edges of the screen the band leaves its colour where it has passed (0: it leaves none), `tones`
/// how far the colours run across the band's own width and along it, `soft` how wide the old page runs into the new
/// one under a band from a side, in half-widths of the band either side of its crest (0: it is cut along the crest),
/// `dusk` how much the rest of the page darkens while it leans in (0 to 1), `wake` how long the wake of a band with
/// colours is (0: that band is a crest too), `line` how thick the pale line at its front is, `dots` how many specks
/// of light the wake carries (0 to 1), and `linger` how long the colour stays on an edge: until the front is that
/// many screens past it.
///
/// While a slide is pulled ([`Sweep::drag`]): `drag` is how far in the page has leaned by the end of the track,
/// `drag_curve` how the lean follows the thumb (1: with it, higher: late, lower: early) and `drag_haze` how soft
/// the ring around the point is by then.
///
/// `wave` is the wave's own numbers, over the defaults of its kind (a ring for `Center`, a front for a side: see
/// [`model`]), and `let_go` how long the page takes to let go of its lean as the wave leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct Numbers {
    pub look: Look,
    pub wave: Tuned,
    pub let_go: f64,
    pub from: Side,
    /// Four colours of your own, from the back of the wake to its front (deep, vivid, light, pale). None: `palette`.
    pub colors: Vec<Rgb>,
    pub edge: f64,
    pub tones: f64,
    pub soft: f64,
    pub dusk: f64,
    pub wake: f64,
    pub line: f64,
    pub dots: f64,
    pub linger: f64,
    pub drag: f64,
    pub drag_curve: f64,
    pub drag_haze: f64,
    pub gather: f64,
    pub hold: f64,
    pub strike: f64,
    pub sink: f64,
    pub beat: f64,
    pub snap: f64,
    pub ripple: f64,
    pub ripple_run: f64,
    pub release: f64,
    pub run: f64,
    pub ramp: f64,
    pub peek: f64,
    pub tight: f64,
    pub curve: f64,
    pub alpha: f64,
    pub brightness: f64,
    pub dim: f64,
    pub swell: f64,
    pub palette: Cosine,
}

impl Default for Numbers {
    fn default() -> Self {
        Self {
            look: Look::Wave,
            wave: Tuned::default(),
            let_go: 240.0,
            from: Side::Top,
            colors: Vec::new(),
            edge: 0.0,
            tones: 1.0,
            soft: 0.0,
            dusk: 0.0,
            wake: 600.0,
            line: 30.0,
            dots: 0.5,
            linger: 0.5,
            drag: 0.2,
            drag_curve: 3.0,
            drag_haze: 1.0,
            gather: 1500.0,
            hold: 1.35,
            strike: 1.8,
            sink: 0.0,
            beat: 0.0,
            snap: 700.0,
            ripple: 1.0,
            ripple_run: 900.0,
            release: 1200.0,
            run: 1700.0,
            ramp: 140.0,
            peek: 0.08,
            tight: 15.0,
            curve: 0.4,
            alpha: 1.1,
            brightness: 1.8,
            dim: 1.8,
            swell: 0.3,
            palette: Cosine {
                a: [0.3868, 0.4775, 0.9051],
                b: [0.3987, 0.2431, 0.0931],
                c: [0.5; 3],
                d: [0.4333, 0.0268, 0.7671],
            },
        }
    }
}

impl Numbers {
    /// What the original's landing page turns with (`LANDING_TURN` of its landing-turn.ts): a ring out of its slide.
    pub fn landing() -> Self {
        Self {
            from: Side::Center,
            edge: 30.0,
            tones: 0.15,
            linger: 0.3,
            sink: 1.0,
            beat: 380.0,
            ..Self::default()
        }
    }

    /// What its theme switch turns with (`TURN` and `PALETTE` of its theme.ts): glimm's "Toggle the theme" demo,
    /// from the top, towards the switch. `dark`: the theme that comes.
    pub fn theme(dark: bool) -> Self {
        Self {
            look: Look::Band,
            gather: 620.0,
            hold: 1.0,
            strike: 1.0,
            snap: 440.0,
            release: 220.0,
            run: 2700.0,
            tight: 28.0,
            curve: 0.12,
            brightness: 1.15,
            dim: 1.15,
            swell: 0.15,
            tones: 0.0,
            soft: 1.2,
            dusk: 0.09,
            palette: if dark {
                Cosine {
                    a: [0.6845, 0.4668, 0.5485],
                    b: [0.3523, 0.3275, 0.4449],
                    c: [0.5; 3],
                    d: [0.8777, 0.2144, 0.525],
                }
            } else {
                Cosine {
                    a: [0.2145, 0.5587, 0.8347],
                    b: [0.258, 0.2285, 0.173],
                    c: [0.5; 3],
                    d: [0.3511, 0.9302, 0.6401],
                }
            },
            ..Self::default()
        }
    }
}

/// How long the new page may take to be there (ms): the old one stands still over everything while it is waited for.
const FREEZE: f64 = 200.0;
/// The screen the wave was tuned on: a point is as many CSS px as this screen is larger.
const PHONE: f64 = 393.0 * 852.0;
/// The most pixels a picture of the page is taken at.
const MOST: f64 = 9_000_000.0;

/// The wave gathers first, as his does (`anticipation`): the page is drawn towards where it will leave from, and
/// then it leaves. Only a ring that a slide has pulled the page in for leaves at once: that page has leaned in and
/// been struck already.
const AT_ONCE: Tuned = Tuned {
    anticipation: Some(0.0),
    pull: Some(0.0),
    inhale: Some(0.0),
    gather_glow: Some(0.0),
    gather_dots: Some(0.0),
    ..Tuned::NONE
};

/// Something on the page: its box as it is drawn now, and its corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub at: Rect,
    pub radius: f64,
}

/// A picture of a page for the wave to bend.
#[derive(Clone, Default)]
pub enum Picture {
    /// The page as the painter pictures it for glass (dom-snapshot.ts), over its own colour, on the frame it is taken in. The
    /// original leaves what was pressed out of it too: to do so, paint that within [`Owner::Skip`] while the sweep plays.
    #[default]
    Painted,
    /// Drawn by the painter for it: as large as the page.
    Sheet(Rc<Sheet>),
    /// A texture of the caller's: the whole page.
    View(wgpu::TextureView),
}

/// What was pressed, for [`sweep_from`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Control {
    pub place: Place,
    /// It is a slide: a ring opens from the far end of its track, where it ended...
    pub slide: bool,
    /// ...out from under its thumb.
    pub thumb: Option<Place>,
    /// The box around it that is left as it is in its place (`data-sweep-keep`), and its narrowest padding: the
    /// leaning page fades out over that room, so that the light the glass casts past its edge is not cut off on a line.
    pub room: Option<(Place, f64)>,
}

/// What a page is turned with.
#[derive(Clone, Default)]
pub struct Call {
    /// What the page leans in towards, in CSS px of the page.
    pub at: [f64; 2],
    /// What was pressed: it is left as it is while the page leans in around it.
    pub keep: Option<Place>,
    /// How much of the edge of `keep` is empty room around the control.
    pub room: f64,
    /// What a ring comes out from under: it stays in front until the ring has left it behind. `None`: the ring
    /// crosses what was pressed as it crosses the page. That is for glass the page shows through.
    pub under: Option<Place>,
    /// How far the lean reaches (`None`: the shorter side of the page).
    pub span: Option<f64>,
    /// A line the lean does not reach above, from the page's top.
    pub above: f64,
    /// `None`: that of the numbers, and the same for `colors`.
    pub from: Option<Side>,
    /// None in it: the palette.
    pub colors: Option<Vec<Rgb>>,
    /// The page's own colour: on a light one the wave takes its look for a light surface.
    pub ground: Rgb,
    /// The page is in its dark theme: how bright the band is.
    pub dark: bool,
    /// The old page, for the wave.
    pub before: Picture,
}

/// What a sweep from a control is given. The page leans in towards where the wave comes from, so that the bend and
/// the light are one thing: for a front from a side, the place on that side of the page in line with the control; for a
/// ring, the control's middle, or the far end of a slide's track. `above`: the bottom of what runs by itself at the top
/// of the page (`data-sweep-above`; 0: nothing does). The lean stays under it. The page's colour, its theme and its
/// picture are still to be told.
pub fn sweep_from(control: &Control, from: Side, window: [f64; 2], above: f64) -> Call {
    let r = control.place.at;
    let ended = from == Side::Center && control.slide;
    let x = if ended {
        r.x + r.w - r.h / 2.0
    } else {
        r.x + r.w / 2.0
    };
    let y = r.y + r.h / 2.0;
    let over = if above < y { above } else { 0.0 };
    // (A ring's lean ends short of that line. A side's is as wide as the page is short, and is cut at the line.)
    let reach = if from == Side::Center && above < y {
        (y - above) / GATHER.reach
    } else {
        f64::INFINITY
    };
    let (keep, room) = control.room.unwrap_or((control.place, 0.0));
    Call {
        at: match from {
            Side::Top => [x, over],
            Side::Bottom => [x, window[1]],
            Side::Left => [0.0, y],
            Side::Right => [window[0], y],
            Side::Center => [x, y],
        },
        keep: Some(keep),
        room,
        under: Some(control.thumb.filter(|_| ended).unwrap_or(control.place)),
        span: Some(window[0].min(window[1]).min(reach)),
        above: over,
        from: Some(from),
        ..Call::default()
    }
}

/// Seconds as the milliseconds a page counts in: their last digits are not to keep a frame from being on the very time.
fn millis(seconds: f64) -> f64 {
    (seconds * 1e9).round() / 1e6
}

fn ease(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}
/// A blow: fastest as it starts, slowing as it lands.
fn land(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}
/// JavaScript's `toFixed`: what the original writes into a style.
fn fixed(v: f64, unit: f64) -> f64 {
    (v * unit + 0.5).floor() / unit
}
fn distance([ax, ay]: [f64; 2], [bx, by]: [f64; 2]) -> f64 {
    (ax - bx).hypot(ay - by)
}
fn corners(r: Rect) -> [[f64; 2]; 4] {
    [
        [r.x, r.y],
        [r.x, r.y + r.h],
        [r.x + r.w, r.y],
        [r.x + r.w, r.y + r.h],
    ]
}
/// The screen's own corners and a little more, as the outline that a ring cuts a hole in.
const SCREEN: [[f64; 2]; 5] = [
    [-0.02, -0.02],
    [1.02, -0.02],
    [1.02, 1.02],
    [-0.02, 1.02],
    [-0.02, -0.02],
];

/// Whether a colour is a light surface: Distortion Waves' own rule (`onLightSurface` in its capture.ts).
fn on_light(color: Rgb) -> bool {
    // (Read off a canvas there, so in whole steps.)
    let [r, g, b] = color.map(|v| {
        let x = (v.clamp(0.0, 1.0) * 255.0).round() / 255.0;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b > 0.3
}

fn blend(a: Rgb255, b: Rgb255, t: f64) -> Rgb255 {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// The wave's colours. Four of your own are read as the band reads them (deep, vivid, light, pale): the wave runs
/// through them, the pale one rides ahead of the front and the deep one trails it. Without them, the kit's palette,
/// read at seven places.
fn palette_of(colors: &[Rgb], palette: &Cosine) -> Palette {
    if !colors.is_empty() {
        let [deep, vivid, light, pale] =
            std::array::from_fn(|i| colors[i % colors.len()].map(|v| v * 255.0));
        return Palette {
            colors: vec![
                vivid,
                light,
                deep,
                pale,
                vivid,
                blend(light, pale, 0.5),
                blend(vivid, deep, 0.5),
            ],
            ahead: pale,
            behind: deep,
        };
    }
    let Cosine { a, b, c, d } = palette;
    let at = |t: f64| -> Rgb255 {
        std::array::from_fn(|i| unit(a[i] + b[i] * (2.0 * PI * (c[i] * t + d[i])).cos()) * 255.0)
    };
    Palette {
        colors: (0..7).map(|i| at(f64::from(i) / 7.0)).collect(),
        ahead: blend(at(0.2), [255.0; 3], 0.45),
        behind: blend(at(0.7), [0.0; 3], 0.3),
    }
}

/// A turn, once it has begun.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// The work runs.
    Waiting,
    /// It is done, and the lean goes all the way in.
    Snap { at: f64, from: f64 },
    /// The page is being changed, since then. `late`: it is there, and the wave leaves on the next frame.
    Turn { since: f64, late: bool },
    /// The wave crosses, since then. How far in the page was, and how strong the band.
    Run { at: f64, gather: f64, strength: f64 },
}

/// Where the page and the band are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pose {
    gather: f64,
    haze: f64,
    progress: f64,
    strength: f64,
}

/// A lean a slide has the page in before its sweep: how far in, and how soft.
#[derive(Clone, Copy, Debug)]
struct Pulled {
    lean: RunId,
    gather: f64,
    haze: f64,
}

/// What the lean is given on a frame: how far in, how soft, its ripple, and what it leaves alone.
struct Leaned {
    pose: Pose,
    crest: [f64; 2],
    keep: Option<gather::Keep>,
}

struct Turn {
    n: Numbers,
    /// Of [`GATHER`], as it is when the turn begins.
    pull: f64,
    peek: f64,
    at: [f64; 2],
    window: [f64; 2],
    keep: Option<Place>,
    /// What a ring comes out from under, and where it is now if the caller has said.
    under: Option<Place>,
    moved: Option<Option<Place>>,
    /// The farthest corner of it from the ring's middle.
    farthest: f64,
    lean: Option<RunId>,
    lean_from: f64,
    haze_from: f64,
    began: f64,
    /// When the work was done.
    done: Option<f64>,
    phase: Phase,
    pose: Pose,
    /// For the next frame: the lean was in the engine's loop before the sweep, so it is drawn with what the sweep's last
    /// step gave it.
    leaned: Option<Leaned>,
    /// The old page's picture lies over the new one (a view transition is on the screen).
    up: bool,
    /// What was pressed is over the wave, and takes no press.
    held: bool,
    inert: bool,
    /// The picture of the old page, and those the wave reads.
    old: u64,
    before: Picture,
    after: Option<(u64, Picture)>,
    /// Those of them the painter makes ([`Picture::Painted`]), and the page's own colour under them.
    made: [Option<Rc<Sheet>>; 2],
    ground: Rgb,
    /// This frame's.
    cut: Cut,
    fading: f64,
    kind: Crossing,
}

enum Crossing {
    Wave(Box<Wave>),
    Band(Box<Band>),
}

struct Wave {
    /// Leaves from under a lean (false), or brings its own way in.
    plain: bool,
    light: bool,
    /// CSS px to a point, and texels of its pictures to a CSS px.
    k: f64,
    texels: f64,
    style: Style,
    total: f64,
    particles: Vec<Particle>,
    source: Rect,
    canvas: Canvas,
    /// How many points high the screen is.
    high: f64,
    front: Front,
    /// Both pages are in the wave: the old one ahead of the front, the new one behind it. Not so: it bends the page that is there.
    two: bool,
    drawn: Option<(WaveUniforms, DotUniforms, Vec<[f32; 3]>)>,
}

struct Band {
    dpr: f64,
    /// Since when its own clock runs (ms).
    born: f64,
    /// A front with a wake.
    waked: bool,
    /// From here on along the travel the front has left the screen, and nothing of the old page is left.
    gone: f64,
    /// From the first to the second of the travel, what the ring came out from under goes.
    passed: [f64; 2],
    /// What it cuts, at the start and at the end of its travel.
    ends: [Vec<[f64; 2]>; 2],
    veil: Option<(Rc<Veil>, [Rect; 2])>,
    uniforms: BandUniforms,
}

/// The sweep of the page: one for the whole of it.
pub struct Sweep {
    /// The numbers of every turn that brings none of its own.
    pub numbers: Numbers,
    /// Where along its colours the band starts: `Math.random() * 0.4` in the original, once for a page.
    pub hue: f64,
    /// Since when the band's own clock runs (seconds); its first turn, if nobody says.
    pub born: Option<f64>,
    turn: Option<Box<Turn>>,
    asks: bool,
    pulled: Option<Pulled>,
    slide: Slide,
    pictures: u64,
    ended: Option<f64>,
    kit: Shared,
}

/// A slide that is being pulled.
#[derive(Clone, Copy, Debug, Default)]
struct Slide {
    was: bool,
    down: bool,
    watching: bool,
    mine: bool,
}

impl Default for Sweep {
    fn default() -> Self {
        Self {
            numbers: Numbers::default(),
            hue: 0.0,
            born: None,
            turn: None,
            asks: false,
            pulled: None,
            slide: Slide::default(),
            pictures: 0,
            ended: None,
            kit: Shared::default(),
        }
    }
}

impl Sweep {
    /// Turns the page. `false` when nothing plays (reduced motion, or a sweep already on the screen): the page is
    /// then the caller's to turn. `now` in seconds. `tune`: numbers for this turn alone.
    pub fn play(
        &mut self,
        engine: &mut Engine,
        now: f64,
        call: Call,
        tune: Option<Numbers>,
    ) -> bool {
        let n = tune.unwrap_or_else(|| self.numbers.clone());
        let from = call.from.unwrap_or(n.from);
        let colors = call.colors.clone().unwrap_or_else(|| n.colors.clone());
        // A slide may have the page leaning already: that lean is this sweep's from here on.
        let taken = self.pulled.take();
        let [w, h] = engine.window;
        let room = (1.0..1e6).contains(&w) && (1.0..1e6).contains(&h);
        let sound = room && call.at.iter().all(|v| v.is_finite()) && engine.dpr > 0.0;
        if engine.still || self.turn.is_some() || !sound {
            if let Some(pulled) = taken {
                engine.gather.end(pulled.lean);
            }
            return false;
        }
        // (A lean that a scroll ended on the way has left the page: the sweep starts one of its own, flat.)
        let held = taken.filter(|pulled| engine.gather.runs(pulled.lean));
        let ring = from == Side::Center;
        let over = call.under.filter(|_| ring);
        let wave = n.look == Look::Wave;
        // The wave brings its own way in (it gathers), a ring as a front from an edge: the page is not leaned in or
        // struck first, and nothing waits for a lean. Only a page a slide has already pulled in keeps its lean, and is
        // struck from there.
        let lean = match held {
            Some(pulled) => Some(pulled.lean),
            None if wave => None,
            None => lean_around(engine, now, &call),
        };
        let kind = if wave {
            Crossing::Wave(Box::new(Wave::new(
                &n,
                &call,
                from,
                &colors,
                held.is_none(),
                engine,
            )))
        } else {
            let born = *self.born.get_or_insert(now);
            let band = Band::new(
                &n,
                &call,
                from,
                &colors,
                engine,
                self.hue,
                born,
                &mut self.pictures,
            );
            Crossing::Band(Box::new(band))
        };
        let farthest = over.map_or(0.0, |it| {
            let middle = if wave { it.at.middle() } else { call.at };
            corners(it.at)
                .into_iter()
                .map(|c| distance(c, middle))
                .fold(0.0, f64::max)
        });
        let pose = Pose {
            gather: held.map_or(0.0, |it| it.gather),
            haze: held.map_or(0.0, |it| it.haze),
            ..Pose::default()
        };
        self.ended = None;
        self.turn = Some(Box::new(Turn {
            pull: engine.gather.numbers.pull,
            peek: engine.gather.numbers.peek,
            at: call.at,
            window: engine.window,
            keep: call.keep,
            under: over,
            moved: None,
            farthest,
            lean,
            lean_from: pose.gather,
            haze_from: pose.haze,
            began: millis(now),
            done: None,
            phase: Phase::Waiting,
            pose,
            leaned: None,
            up: false,
            held: false,
            inert: call.keep.is_some(),
            old: 0,
            before: call.before,
            after: None,
            made: [None, None],
            ground: call.ground,
            cut: Cut::Whole,
            fading: 1.0,
            kind,
            n,
        }));
        true
    }

    /// What the page waited on is there.
    pub fn done(&mut self, now: f64) {
        if let Some(turn) = &mut self.turn {
            turn.done.get_or_insert(millis(now));
        }
    }

    /// The work failed: the page is let go and nothing turns.
    pub fn failed(&mut self, engine: &mut Engine) {
        if self
            .turn
            .as_ref()
            .is_some_and(|it| matches!(it.phase, Phase::Waiting))
        {
            self.finish(engine);
        }
    }

    /// The page is to change now. True once in a turn: ask after the frame has been painted, since the sweep pictures
    /// the old page in it; then change the page, and say so with [`Sweep::turned`].
    pub fn asks(&mut self) -> bool {
        std::mem::take(&mut self.asks)
    }

    /// The page has changed: `after` is the new one, for the wave. A page that took longer than 200 ms is not waited for
    /// under a still picture: the old one goes, and the wave crosses the new one alone.
    pub fn turned(&mut self, engine: &mut Engine, now: f64, after: Picture) {
        let Some(turn) = &mut self.turn else { return };
        let Phase::Turn { since, late: false } = turn.phase else {
            return;
        };
        let now = millis(now);
        self.pictures += 1;
        turn.after = Some((self.pictures, after));
        turn.make(1);
        if now - since > FREEZE + 1e-6 {
            turn.leave(engine, &mut self.pictures);
            if let Crossing::Wave(wave) = &mut turn.kind {
                wave.two = false;
            }
            turn.phase = Phase::Turn { since, late: true };
            return;
        }
        if let Crossing::Wave(wave) = &mut turn.kind {
            wave.two = true;
        }
        // (A band's cuts are there with the page, and stand at their beginning until it moves.)
        if let Crossing::Band(band) = &turn.kind {
            turn.cut = band.ahead(0.0);
        }
        turn.run(now);
    }

    /// Where what the ring comes out from under is on the page now, if it has gone somewhere else than in with the page
    /// ([`Sweep::sunk`]): the page that comes may have it at another size. `None`: it is gone, and is kept clear where it was.
    pub fn place(&mut self, under: Option<Place>) {
        if let Some(turn) = &mut self.turn {
            let was = turn.under_now();
            turn.moved = Some(under);
            if under.is_none() {
                turn.under = was;
            }
        }
    }

    /// A turn is on the screen.
    pub fn playing(&self) -> bool {
        self.turn.is_some()
    }

    /// What was pressed takes no press: until the page has turned.
    pub fn busy(&self) -> bool {
        self.turn.as_ref().is_some_and(|it| it.inert)
    }

    /// What was pressed (`keep`) is drawn over the sweep and not in the page: a ring comes out from under it. As it is on the
    /// new page, where it is still there; as it was on the old one, at the opacity of [`Sweep::fading`], where it is not.
    pub fn holds(&self) -> bool {
        self.turn.as_ref().is_some_and(|it| it.held)
    }

    /// How much of what was pressed is still seen, if the new page no longer has it.
    pub fn fading(&self) -> f64 {
        self.turn.as_ref().map_or(1.0, |it| it.fading)
    }

    /// How what was pressed goes in with the page ([`Numbers::sink`]): for its `transform`.
    pub fn sunk(&self) -> Matrix {
        self.turn.as_ref().map_or(Matrix::ONE, |it| it.sunk().0)
    }

    /// The polygon of the page that shows the old one on this frame. `None`: all of it, or none, or a veil shows it.
    pub fn cut(&self) -> Option<&[[f64; 2]]> {
        match self.turn.as_ref().map(|it| (&it.cut, it.up)) {
            Some((Cut::To(points), true)) => Some(points),
            _ => None,
        }
    }

    /// The old page is still there over the new one, somewhere.
    pub fn over(&self) -> bool {
        self.turn.as_ref().is_some_and(|it| it.up)
    }

    /// Where the veil lies that shows the old page, on this frame ([`Numbers::soft`]).
    pub fn veil(&self) -> Option<Rect> {
        match self.turn.as_ref().map(|it| (&it.cut, it.up)) {
            Some((Cut::Veiled(_, at), true)) => Some(*at),
            _ => None,
        }
    }

    /// The parameters of this frame's wave, and its particles: x and y in points, and the size's tenths with the opacity.
    pub fn wave(&self) -> Option<(&WaveUniforms, &DotUniforms, &[[f32; 3]])> {
        match &self.turn.as_ref()?.kind {
            Crossing::Wave(wave) => wave.drawn.as_ref().map(|(u, d, dots)| (u, d, &dots[..])),
            Crossing::Band(_) => None,
        }
    }

    /// The parameters of this frame's band.
    pub fn band(&self) -> Option<&BandUniforms> {
        match &self.turn.as_ref()?.kind {
            Crossing::Band(band) => Some(&band.uniforms),
            Crossing::Wave(_) => None,
        }
    }

    /// The page leans in as a slide is pulled, before its sweep (`pullPage`): [`Numbers::drag`] of the way by the end of the
    /// track, back with the thumb when it is let go early. [`Sweep::play`] takes the lean from where the slide left it. To be
    /// called on every frame, before the sweep's own step, while such a slide is on the page: `along` is how far along it is, 0
    /// to 1, and `down` whether a finger or a key is down on it. True while the page leans.
    #[allow(clippy::too_many_arguments)]
    pub fn drag(
        &mut self,
        engine: &mut Engine,
        now: f64,
        slide: &Control,
        from: Side,
        above: f64,
        along: f64,
        down: bool,
    ) -> bool {
        let n = &self.numbers;
        let pressed = down && !self.slide.was;
        if pressed || !down {
            self.slide.down = down;
        }
        self.slide.was = down;
        if pressed && !self.slide.watching && !engine.still && self.turn.is_none() {
            self.slide.watching = true;
        }
        if !self.slide.watching {
            return false;
        }
        // The sweep has taken the lean: it is no longer this one's to move.
        if self.slide.mine && self.pulled.is_none() {
            (self.slide.mine, self.slide.watching) = (false, false);
            return false;
        }
        let along = unit(along);
        // The picture of the page is taken as the thumb first moves, not on the press.
        if !self.slide.mine && along > 0.0 && n.drag > 0.0 {
            let call = sweep_from(slide, from, engine.window, above);
            match lean_around(engine, now, &call) {
                Some(lean) => {
                    self.slide.mine = true;
                    self.pulled = Some(Pulled {
                        lean,
                        gather: 0.0,
                        haze: 0.0,
                    });
                }
                None => self.slide.down = false,
            }
        }
        if let Some(pulled) = self.pulled.as_mut().filter(|_| self.slide.mine) {
            // Let go and back at the start, or ended on the way by a scroll: the page is the page again.
            if (along > 0.0 || self.slide.down) && engine.gather.runs(pulled.lean) {
                let k = along.powf(n.drag_curve.max(0.05));
                (pulled.gather, pulled.haze) = (n.drag * k, n.drag_haze * k);
                engine.gather.lean(pulled.lean, pulled.gather, pulled.haze);
                return true;
            }
            engine.gather.end(pulled.lean);
            self.pulled = None;
            (self.slide.mine, self.slide.down) = (false, false);
        }
        self.slide.watching = self.slide.down;
        self.slide.down
    }

    /// The slide has left the page, or is not to lean it any more.
    pub fn drop_slide(&mut self, engine: &mut Engine) {
        if let Some(pulled) = self.pulled.take_if(|_| self.slide.mine) {
            engine.gather.end(pulled.lean);
        }
        self.slide = Slide::default();
    }

    /// Compiles what the first turn needs, ahead of it. `format`: the page's.
    pub fn prepare(&self, gpu: &wgpu::Device, format: wgpu::TextureFormat) {
        let mut kit = self.kit.lock().unwrap_or_else(PoisonError::into_inner);
        if !kit.as_ref().is_some_and(|it| it.fits(gpu, format)) {
            *kit = Some(Kit::new(gpu, format));
        }
    }

    /// The canvas of the wave or the band as it was last drawn (premultiplied, `Rgba8Unorm`), and the pictures it read, each
    /// sharp, and its near and far blurred copies. To be looked at, for a comparison.
    pub fn seen(&self) -> (Option<wgpu::Texture>, Vec<[wgpu::Texture; 3]>) {
        let kit = self.kit.lock().unwrap_or_else(PoisonError::into_inner);
        kit.as_ref().map(Kit::seen).unwrap_or_default()
    }

    fn finish(&mut self, engine: &mut Engine) {
        if let Some(turn) = self.turn.take()
            && let Some(lean) = turn.lean
        {
            engine.gather.end(lean);
        }
        self.asks = false;
    }
}

/// The page's lean towards a point, around what was pressed. That one is left as it is, live.
fn lean_around(engine: &mut Engine, now: f64, call: &Call) -> Option<RunId> {
    let page = engine.page(now);
    let options = gather::Options {
        span: Some(call.span.unwrap_or(engine.window[0].min(engine.window[1]))),
        keep: call.keep.map(|it| gather::Keep::new(it.at, it.radius)),
        soft: call.room,
        above: call.above,
        haze: None,
    };
    engine.gather.lean_page(page, call.at, options)
}

impl Turn {
    /// How what was pressed goes in with the page: it is left out of the page's picture, so the lean cannot draw it in, and it
    /// is scaled towards the point instead, by as much as the page at the point is. Only what the sweep adds to the lean
    /// counts: where a slide's pull left the page it is as it was.
    fn sunk(&self) -> (Matrix, f64) {
        if self.n.sink <= 0.0 || self.keep.is_none() {
            return (Matrix::ONE, 1.0);
        }
        let more = (self.pose.gather - self.lean_from).max(0.0);
        let to = fixed(1.0 / (1.0 + self.n.sink * self.pull * more), 1e4);
        (Matrix::about(self.at, [to, to], [0.0, 0.0]), to)
    }

    /// Something that goes in with what was pressed, as it is drawn now.
    fn drawn_in(&self, it: Place) -> Place {
        let (matrix, scale) = self.sunk();
        let [x, y] = matrix.map([it.at.x, it.at.y]);
        Place {
            at: Rect::new(x, y, it.at.w * scale, it.at.h * scale),
            ..it
        }
    }

    fn under_now(&self) -> Option<Place> {
        match self.moved {
            None => self.under.map(|it| self.drawn_in(it)),
            Some(Some(place)) => Some(place),
            Some(None) => self.under,
        }
    }

    /// Something has been done in the run of the turn: the page is about to change.
    fn turn(&mut self, engine: &mut Engine, now: f64, pictures: &mut u64) {
        self.phase = Phase::Turn {
            since: now,
            late: false,
        };
        // The page under the lean is about to be another page: its picture stays as it is.
        if let Some(lean) = self.lean {
            engine.gather.hold_still(lean);
        }
        *pictures += 1;
        (self.up, self.old, self.cut) = (true, *pictures, Cut::Whole);
        self.make(0);
        self.held = self.under.is_some() && self.keep.is_some();
    }

    /// Has the painter picture the page that is there on the next frame it draws: the old one (0) or the new one (1).
    fn make(&mut self, which: usize) {
        let Crossing::Wave(wave) = &self.kind else {
            return;
        };
        let [w, h] = self.window;
        let [r, g, b] = self.ground;
        let mut scene = Scene::default();
        scene.fill(Rect::new(0.0, 0.0, w, h), 0.0, [r, g, b, 1.0]);
        scene.items.push(Item::Page(1.0));
        self.made[which] = Some(Rc::new(Sheet {
            size: wave.canvas.pixels,
            scale: wave.texels,
            version: 0,
            items: scene.items,
        }));
    }

    fn run(&mut self, at: f64) {
        self.phase = Phase::Run {
            at,
            gather: self.pose.gather,
            strength: self.pose.strength,
        };
    }

    /// The old page goes, and the lean with it: only the cut keeps the new page clear of them. From here on the wave bends
    /// the new page alone.
    fn leave(&mut self, engine: &mut Engine, pictures: &mut u64) {
        let up = std::mem::take(&mut self.up);
        self.held = false;
        if let Some(lean) = self.lean.take() {
            engine.gather.end(lean);
        }
        if let Crossing::Wave(wave) = &mut self.kind {
            self.inert = false;
            if up && !wave.front.has_cleared && wave.two {
                wave.two = false;
                // (Pictured again, as it is now: what is given stays what it is.)
                if let Some((id, Picture::Painted)) = &mut self.after {
                    *pictures += 1;
                    *id = *pictures;
                    self.make(1);
                }
            }
        }
    }

    /// Whether the work is done and what goes with it has passed, and when that was: the page is given the time it takes to
    /// lean in, however soon the work is done, and the blow waits a beat for the success to show on what was pressed. (A wait
    /// ends a hair after its time, as a timer does.)
    fn ready(&self, now: f64) -> Option<f64> {
        let mut at = self.done?;
        let mut passed = now >= at - 1e-6;
        if !self.plain() && self.began + self.n.gather >= at {
            at = self.began + self.n.gather;
            passed = now > at + 1e-6;
        }
        if self.n.beat > 0.0 {
            at += self.n.beat;
            passed = now > at + 1e-6;
        }
        passed.then_some(at)
    }

    fn plain(&self) -> bool {
        matches!(&self.kind, Crossing::Wave(wave) if wave.plain)
    }

    /// One frame. `false`: the turn is over.
    fn step(&mut self, engine: &mut Engine, now: f64, asks: &mut bool, pictures: &mut u64) -> bool {
        let n = self.n.clone();
        let running = matches!(self.phase, Phase::Run { .. });
        if let Crossing::Wave(wave) = &mut self.kind {
            wave.drawn = None;
        }
        if self.phase == Phase::Waiting
            && let Some(at) = self.ready(now)
        {
            self.phase = Phase::Snap {
                at,
                from: self.pose.gather,
            };
        }
        let band = matches!(self.kind, Crossing::Band(_));
        if let (Some(lean), Some(it)) = (self.lean, self.leaned.take()) {
            engine.gather.lean(lean, it.pose.gather, it.pose.haze);
            if band {
                engine.gather.ripple(lean, it.crest[0], it.crest[1]);
            }
            if let Some(keep) = it.keep {
                engine.gather.keep(lean, keep);
            }
        }
        // The page goes all the way in while it waits (`hold` is no less than `strike`: glimm's `anticipate`). Nothing is left
        // for a blow, so the ring softens and the band comes up to its strength with the lean itself, not with the blow.
        let whole = band && n.hold >= n.strike;
        let mut pose = self.pose;
        // The crest that leaves the slide: how far out it is, as a share of the lean's field, and how strong.
        let mut crest = [0.0; 2];
        match self.phase {
            Phase::Waiting if self.plain() => return true,
            Phase::Snap { .. } if self.plain() => {
                self.turn(engine, now, pictures);
                *asks = true;
                return true;
            }
            Phase::Waiting | Phase::Snap { .. } => {
                // (Over the beat as well: the page must not stand still while the blow waits.)
                let pull = unit((now - self.began) / (n.gather + n.beat));
                // The page goes on leaning in after the slide has ended, from where the slide left it on to `hold`, faster as it
                // goes; a slide that took it further keeps it there.
                pose.gather =
                    self.lean_from + (n.hold - self.lean_from).max(0.0) * ease(pull) * pull;
                pose.haze = if whole {
                    self.haze_from.max(pose.gather.min(1.0))
                } else {
                    self.haze_from
                };
                pose.strength = if whole { 1.0 } else { 0.55 } * ease(pull);
                pose.progress = n.peek * ease(pull);
                if let Phase::Snap { at, from } = self.phase {
                    // The blow: the rest of the way in to `strike`, in a share of `snap` (less from where the lean already is).
                    let top = n.strike.max(from);
                    let length = if top > 0.0 {
                        n.snap * (1.0 - from / top)
                    } else {
                        0.0
                    };
                    // (A frame on the very time is there, whatever the last digits of the clock say.)
                    let blow = if length > now - at + 1e-6 {
                        unit((now - at) / length)
                    } else {
                        1.0
                    };
                    pose.gather = from + (top - from) * land(blow);
                    pose.haze = self.haze_from + (1.0 - self.haze_from) * ease(blow);
                    pose.strength = pose.strength.max(ease(blow));
                    if blow >= 1.0 {
                        self.turn(engine, now, pictures);
                        *asks = true;
                    }
                }
            }
            Phase::Turn { since, late } => {
                // The page took too long: it is no longer waited for under a still picture.
                if now - since > FREEZE + 1e-6 {
                    (self.up, self.held) = (false, false);
                }
                if late {
                    self.run(now);
                }
            }
            Phase::Run {
                at,
                gather,
                strength,
            } => {
                let since = now - at;
                match &mut self.kind {
                    Crossing::Wave(wave) => {
                        let p = unit(since / (wave.total * 1000.0));
                        // The wave leaves and the page is let go: what the blow drew in springs back as the front opens.
                        let go =
                            (since - wave.style.anticipation * 1000.0).max(0.0) / n.let_go.max(1.0);
                        let go = (1.0 - go).max(0.0).powi(2);
                        (pose.gather, pose.haze) = (gather * go, gather.min(1.0) * go);
                        if p >= 1.0 {
                            return false;
                        }
                        wave.front = wave.front_at(p);
                        if self.up {
                            // Nothing of the old page is left on the screen: it goes, and the lean with it.
                            if wave.front.has_cleared {
                                self.leave(engine, pictures);
                            } else {
                                self.cut = wave.ahead(self.window);
                                let past = wave.front.radius * wave.k - self.farthest - 24.0;
                                self.fading = 1.0 - ease(unit(past / (0.3 * self.window[1])));
                            }
                        }
                        if let Crossing::Wave(wave) = &mut self.kind {
                            wave.draw(p);
                        }
                    }
                    Crossing::Band(band) => {
                        let k = unit(since / n.run);
                        let go = (1.0 - since / n.release).max(0.0).powi(2);
                        (pose.gather, pose.haze) = (gather * go, gather.min(1.0) * go);
                        // The blow lands: a crest leaves the slide as the page is let go, on a gather's own curves.
                        let r = if n.ripple_run > 0.0 {
                            unit(since / n.ripple_run)
                        } else {
                            1.0
                        };
                        let ramp = ease(unit(since / n.ramp));
                        crest = [
                            self.peek + (1.0 - self.peek) * (1.0 - (1.0 - r).powf(2.4)),
                            n.ripple * (1.0 - r).powf(1.2) * ramp,
                        ];
                        pose.progress = n.peek + (1.0 - n.peek) * (1.0 - (1.0 - k).powf(2.4));
                        // A crest fades all the way along; a front with a wake stays whole while it crosses, and goes at the end.
                        let fades = if band.waked {
                            1.0 - ease(unit((k - 0.7) / 0.3))
                        } else {
                            (1.0 - k).powf(1.2)
                        };
                        pose.strength = fades * (strength + (1.0 - strength) * ramp);
                        if self.up {
                            let progress = unit(pose.progress);
                            self.cut = band.ahead(progress);
                            self.fading = 1.0
                                - unit(
                                    (progress - band.passed[0])
                                        / (band.passed[1] - band.passed[0]).max(1e-9),
                                );
                            if pose.progress >= band.gone {
                                self.leave(engine, pictures);
                            }
                        }
                        if k >= 1.0 {
                            return false;
                        }
                    }
                }
            }
        }
        self.pose = pose;
        let keep = self.keep.map(|keep| {
            let at = self.drawn_in(keep);
            gather::Keep {
                at: at.at,
                radius: at.radius,
                drawn: self.sunk().1,
            }
        });
        self.leaned = Some(Leaned { pose, crest, keep });
        let under = self.under_now();
        if let Crossing::Band(band) = &mut self.kind {
            band.draw(&n, now, &pose, under, running);
        }
        true
    }

    /// The pictures the wave reads on this frame.
    fn screens(&self, sheets: &mut Vec<Rc<Sheet>>) -> [Option<Screen>; 2] {
        let Crossing::Wave(wave) = &self.kind else {
            return [None, None];
        };
        let mut screen = |id, picture: &Picture, made: &Option<Rc<Sheet>>| {
            let sheet = match picture {
                Picture::View(view) => {
                    return Some(Screen {
                        id,
                        from: Source::View(view.clone()),
                    });
                }
                Picture::Sheet(sheet) => sheet,
                Picture::Painted => made.as_ref()?,
            };
            sheets.push(Rc::clone(sheet));
            Some(Screen {
                id,
                from: Source::Sheet(sheets.len() - 1),
            })
        };
        let (before, after) = match self.phase {
            Phase::Waiting | Phase::Snap { .. } => (false, false),
            Phase::Turn { late: false, .. } => (true, false),
            _ => (wave.two, true),
        };
        // (The old one under the same number as its own picture: they are taken together.)
        let before = before
            .then(|| screen(self.old, &self.before, &self.made[0]))
            .flatten();
        let after = self.after.as_ref().filter(|_| after);
        let after = after.and_then(|(id, picture)| screen(*id, picture, &self.made[1]));
        if before.is_none() {
            [after, None]
        } else {
            [before, after]
        }
    }
}

impl Wave {
    fn new(
        n: &Numbers,
        call: &Call,
        from: Side,
        colors: &[Rgb],
        plain: bool,
        engine: &Engine,
    ) -> Self {
        let [w, h] = engine.window;
        let ring = from == Side::Center;
        // His goes up from the bottom or across from the left: from the top or the right it is that one in a mirror.
        let mirror = [from == Side::Right, from == Side::Top];
        let k = (w * h / PHONE).sqrt().clamp(0.6, 2.2);
        let mut base = Style::of(match from {
            Side::Center => Kind::Center,
            Side::Left | Side::Right => Kind::Horizontal,
            Side::Top | Side::Bottom => Kind::Vertical,
        });
        if ring && !plain {
            AT_ONCE.over(&mut base);
        }
        n.wave.over(&mut base);
        base.palette = palette_of(colors, &n.palette);
        base.corner_radius = 0.0;
        // The hairline and the particles grow with the square root of the scale: a screen twice the size wants a firmer line,
        // not one twice as thick.
        base.hairline_width /= k.sqrt();
        base.particle_size /= k.sqrt();
        let light = on_light(call.ground);
        let style = if light { base.on_light() } else { base };
        // Where it leaves from, in the wave's own (mirrored) screen: a ring from under what was pressed, a front from the
        // whole of the edge of the screen.
        let px = if mirror[0] {
            w - call.at[0]
        } else {
            call.at[0]
        };
        let py = if mirror[1] {
            h - call.at[1]
        } else {
            call.at[1]
        };
        let css = match style.kind {
            Kind::Center => call
                .under
                .map(|it| it.at)
                .filter(|at| at.w > 0.0)
                .unwrap_or(Rect::new(px - 29.0 * k, py - 29.0 * k, 58.0 * k, 58.0 * k)),
            Kind::Horizontal => {
                let long = h - 48.0 * k;
                Rect::new(-20.0 * k, (h - long) / 2.0, 40.0 * k, long)
            }
            Kind::Vertical => {
                let long = w - 48.0 * k;
                Rect::new((w - long) / 2.0, h - 20.0 * k, long, 40.0 * k)
            }
        };
        let scale = 2.0_f64.min(engine.dpr).min((MOST / (w * h)).sqrt());
        Self {
            plain,
            light,
            k,
            texels: scale,
            total: style.duration(),
            particles: particles(&style),
            source: Rect::new(css.x / k, css.y / k, css.w / k, css.h / k),
            canvas: Canvas {
                pixels: [w, h].map(|v| (v * scale).round().max(1.0) as u32),
                wide: w / k,
                blur: style.blur,
                mirror,
            },
            high: h / k,
            front: Front::default(),
            two: false,
            drawn: None,
            style,
        }
    }

    fn front_at(&self, p: f64) -> Front {
        Front::at(
            p,
            &self.source,
            self.canvas.wide,
            self.high,
            &self.style,
            None,
        )
    }

    /// What is still ahead of the wave, as a polygon of the page: the page, with a hole a little behind the front.
    fn ahead(&self, [w, h]: [f64; 2]) -> Cut {
        let front = &self.front;
        let l = front.radius - COVER_ZONE;
        if l <= 0.0 {
            return Cut::Whole;
        }
        let (sn, cs) = front.tilt.sin_cos();
        let mut points: Vec<_> = SCREEN.iter().map(|[x, y]| [x * w, y * h]).collect();
        points.extend((0..=56).map(|i| {
            let turn = f64::from(i) / 56.0 * PI * 2.0;
            // The front's own shape: a circle, or one drawn out along the edge it left (its spine) and squashed.
            let spine = if turn.cos() >= 0.0 {
                front.spine
            } else {
                -front.spine
            };
            let qx = (spine + l * turn.cos()) / front.squash;
            let qy = l * turn.sin();
            let x = (front.ox + cs * qx - sn * qy) * self.k;
            let y = (front.oy + sn * qx + cs * qy) * self.k;
            let [flip_x, flip_y] = self.canvas.mirror;
            [
                if flip_x { w - x } else { x },
                if flip_y { h - y } else { y },
            ]
        }));
        Cut::To(
            points
                .into_iter()
                .map(|p| p.map(|v| fixed(v, 10.0)))
                .collect(),
        )
    }

    fn draw(&mut self, p: f64) {
        let asked = Asked {
            points: [self.canvas.wide, self.high],
            pixels: self.canvas.pixels,
            same: !self.two,
            light: self.light,
            // How far behind the front the canvas keeps the new page's picture: past where the old page is cut, however the
            // front is bent.
            release: if self.two {
                COVER_ZONE + self.style.swell + 12.0
            } else {
                0.0
            },
        };
        let dots = self
            .particles
            .iter()
            .filter_map(|it| {
                let [x, y, a] = it.at(&self.front, &self.source, &self.style);
                (a > 0.002)
                    .then(|| [x, y, (it.size * 10.0).floor() + a.min(0.999)].map(|v| v as f32))
            })
            .collect();
        let lumps = rim_lumps(
            p * self.total,
            asked.points[0],
            asked.points[1],
            0.0,
            self.style.rim_pulse,
        );
        self.drawn = Some((
            WaveUniforms::of(&self.front, &self.style, lumps, &asked),
            DotUniforms::of(&self.style, &asked),
            dots,
        ));
    }
}

/// A veil for the old page: clear behind the band's crest, whole ahead of it, and running from one to the other over `zone`
/// either side of the crest, along the band's own curve (its ends trail its middle by `lag`). It is laid over the old page's
/// picture as its mask and moved with the band. It is as wide as the page; drawn small, and stretched: nothing in it is sharp.
/// With its length along the travel, and where the middle of the band's crest is in it.
fn veil_of(
    id: u64,
    zone: f64,
    along: f64,
    lag: f64,
    center: f64,
    sideways: bool,
    far: bool,
) -> (Veil, [f64; 2]) {
    /// CSS px to one of its own, along the travel, and how many it has across.
    const COARSE: f64 = 4.0;
    const ACROSS: usize = 96;
    let crest = lag + zone;
    // (Past the ramp it is whole for a screen and a half: wherever the band is, it reaches the far side.)
    let rows = ((crest + zone + 1.5 * along) / COARSE)
        .ceil()
        .clamp(1.0, 8192.0) as usize;
    let size = if sideways {
        [rows, ACROSS]
    } else {
        [ACROSS, rows]
    };
    let mut texels = vec![0; rows * ACROSS];
    for i in 0..ACROSS {
        let cc = (((i as f64 + 0.5) / ACROSS as f64 - center) / 0.5).clamp(-1.0, 1.0);
        let front = crest - lag * cc * cc;
        for j in 0..rows {
            let t = unit(((j as f64 + 0.5) * COARSE - front + zone) / (2.0 * zone));
            let row = if far { rows - 1 - j } else { j };
            let at = if sideways {
                i * rows + row
            } else {
                row * ACROSS + i
            };
            texels[at] = (255.0 * ease(t)).round() as u8;
        }
    }
    let veil = Veil {
        id,
        size: size.map(|v| v as u32),
        texels,
    };
    (veil, [rows as f64 * COARSE, crest])
}

impl Band {
    #[allow(clippy::too_many_arguments)]
    fn new(
        n: &Numbers,
        call: &Call,
        from: Side,
        colors: &[Rgb],
        engine: &Engine,
        hue: f64,
        born: f64,
        pictures: &mut u64,
    ) -> Self {
        let [w, h] = engine.window;
        let point = call.at;
        let dpr = engine.dpr.min(2.0);
        // Where the band comes from. A band is measured along the side it crosses (top and bottom: the screen's height, left and
        // right: its width), a ring in screen heights out from the point.
        let ring = from == Side::Center;
        let sideways = matches!(from, Side::Left | Side::Right);
        let far = matches!(from, Side::Bottom | Side::Right);
        let waked = n.wake > 0.0 && !colors.is_empty();
        // How long the band is still seen behind its crest: until its edge is under a hundredth. (With a wake it goes on until
        // the colour on the last edge has gone: that colour ages by how far behind the front it is.)
        let linger = n.linger.max(0.2);
        let tail = if waked {
            linger
        } else {
            (4.6 / n.tight.max(1e-3)).sqrt().max(0.2)
        };
        // The farthest corner of the screen from the point, in screen heights.
        let reach = point[0].max(w - point[0]).hypot(point[1].max(h - point[1])) / h;
        // The crest's travel: a band starts off the screen and goes on past the other side, its trailing ends with it; a ring
        // opens from nothing and goes on past the farthest corner.
        let travel = if ring {
            [0.0, reach + tail]
        } else {
            [-0.2, 1.0 + tail + n.curve]
        };
        let center = unit(if sideways { point[1] / h } else { point[0] / w });
        let along = if sideways { w } else { h };
        // The old page runs into the new one under the band: this far either side of the crest. A band from a side only: a ring cuts.
        let zone = if ring {
            0.0
        } else {
            n.soft.max(0.0) * 0.5 * along / n.tight.max(1e-3).sqrt()
        };

        let shape = |k: f64| -> Vec<[f64; 2]> {
            let pos = travel[0] + (travel[1] - travel[0]) * k;
            let points: Vec<[f64; 2]> = if ring {
                // The screen with a hole in it: its corners, then round the ring.
                let hole = (0..=48).map(|i| {
                    let (y, x) = (f64::from(i) / 48.0 * PI * 2.0).sin_cos();
                    [point[0] + x * pos * h, point[1] + y * pos * h]
                });
                SCREEN
                    .iter()
                    .map(|[x, y]| [x * w, y * h])
                    .chain(hole)
                    .collect()
            } else {
                // A place of the screen, from how far across the band it is and how far along its travel.
                let place = |across: f64, along: f64| {
                    let a = if far { 1.0 - along } else { along };
                    if sideways {
                        [a * w, across * h]
                    } else {
                        [across * w, a * h]
                    }
                };
                (0..=32)
                    .map(|i| {
                        let u = -0.02 + 1.04 * f64::from(i) / 32.0;
                        let cc = ((u - center) / 0.5).clamp(-1.0, 1.0);
                        place(u, pos - n.curve * cc * cc)
                    })
                    .chain([place(1.02, pos + 3.0), place(-0.02, pos + 3.0)])
                    .collect()
            };
            points
                .into_iter()
                .map(|p| p.map(|v| fixed(v, 10.0)))
                .collect()
        };
        let veil = (zone > 0.0).then(|| {
            *pictures += 1;
            let (veil, [length, crest]) = veil_of(
                *pictures,
                zone,
                along,
                n.curve * along,
                center,
                sideways,
                far,
            );
            // Where the veil's first row is along the travel, and from that, where its corner is.
            let corner = |k: f64| {
                let first = (travel[0] + (travel[1] - travel[0]) * k) * along - crest;
                let from = fixed(if far { along - first - length } else { first }, 10.0);
                if sideways {
                    Rect::new(from, 0.0, length, h)
                } else {
                    Rect::new(0.0, from, w, length)
                }
            };
            (Rc::new(veil), [corner(0.0), corner(1.0)])
        });
        let farthest = call.under.map_or(0.0, |it| {
            corners(it.at)
                .into_iter()
                .map(|c| distance(c, point))
                .fold(0.0, f64::max)
        });
        let passed = (farthest + 24.0) / (travel[1] * h);

        let px = |v: f64| (v * dpr) as f32;
        let three = |v: [f64; 3]| [v[0] as f32, v[1] as f32, v[2] as f32, 0.0];
        let mut uniforms = BandUniforms {
            uRes: [w, h].map(|v| (v * dpr).round().max(1.0) as f32),
            uTight: n.tight as f32,
            uTravel: travel.map(|v| v as f32),
            uHue: hue as f32,
            uBrightness: if call.dark { n.dim } else { n.brightness } as f32,
            uSwell: n.swell as f32,
            uCurve: n.curve as f32,
            uCenter: center as f32,
            uFrom: f32::from(from as u8),
            uOrigin: point.map(px),
            uEdge: px(n.edge),
            uTones: n.tones as f32,
            uWake: px(n.wake),
            uLine: px(n.line.max(0.5)),
            uDots: n.dots as f32,
            uDpr: dpr as f32,
            uLinger: linger as f32,
            uPalA: three(n.palette.a),
            uPalB: three(n.palette.b),
            uPalC: three(n.palette.c),
            uPalD: three(n.palette.d),
            uUnderA: 1.0,
            ..BandUniforms::zeroed()
        };
        if !colors.is_empty() {
            uniforms.uStops = 1.0;
            uniforms.uC = std::array::from_fn(|i| three(colors[i % colors.len()]));
        }
        Self {
            dpr,
            born: millis(born),
            waked,
            gone: ((if ring {
                reach
            } else {
                1.0 + n.curve + zone / along
            }) - travel[0])
                / (travel[1] - travel[0]),
            passed: [passed, passed + 0.3 / travel[1]].map(|v| v.clamp(0.0, 0.98)),
            ends: [shape(0.0), shape(1.0)],
            veil,
            uniforms,
        }
    }

    /// What is still ahead of the band at this share of its travel. (The original has the browser go from the one end to the
    /// other, so what is rounded is the ends.)
    fn ahead(&self, k: f64) -> Cut {
        let between = |a: f64, b: f64| a + (b - a) * k;
        if let Some((veil, [a, b])) = &self.veil {
            let at = Rect::new(between(a.x, b.x), between(a.y, b.y), a.w, a.h);
            return Cut::Veiled(Rc::clone(veil), at);
        }
        let [from, to] = &self.ends;
        Cut::To(
            from.iter()
                .zip(to)
                .map(|(a, b)| [between(a[0], b[0]), between(a[1], b[1])])
                .collect(),
        )
    }

    fn draw(&mut self, n: &Numbers, now: f64, pose: &Pose, under: Option<Place>, running: bool) {
        let u = &mut self.uniforms;
        u.uTime = ((now - self.born) / 1000.0) as f32;
        u.uProgress = pose.progress as f32;
        u.uAlpha = (pose.strength * n.alpha).clamp(0.0, 1.5) as f32;
        let [from, to] = self.passed;
        u.uUnderA = if running {
            1.0 - ease(unit((pose.progress - from) / (to - from).max(0.001)))
        } else {
            1.0
        } as f32;
        u.uDusk = (unit(n.dusk) * unit(pose.gather)) as f32;
        if let Some(Place { at, radius }) = under.filter(|it| it.at.w > 0.0) {
            let [x, y] = at.middle();
            u.uUnder = [x, y, at.w / 2.0, at.h / 2.0].map(|v| (v * self.dpr) as f32);
            u.uUnderR = ((at.w / 2.0).min(at.h / 2.0).min(radius) * self.dpr) as f32;
        }
    }
}

impl Component for Sweep {
    /// A press, the wheel or a key ends the turn's hold on the page at once: the page under it is wanted.
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        let wants = matches!(
            event,
            Event::Down(_) | Event::Wheel(..) | Event::Key { down: true, .. }
        );
        let Some(turn) = self
            .turn
            .as_mut()
            .filter(|it| wants && it.up && matches!(it.phase, Phase::Run { .. }))
        else {
            return false;
        };
        turn.leave(engine, &mut self.pictures);
        true
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let now = millis(tick.now);
        if let Some(turn) = &mut self.turn {
            // (A page of another size ends the browser's transition. The wave goes on over it as it was.)
            if turn.window != engine.window && turn.up && matches!(turn.phase, Phase::Run { .. }) {
                turn.leave(engine, &mut self.pictures);
            }
            if !turn.step(engine, now, &mut self.asks, &mut self.pictures) {
                self.finish(engine);
            }
        }
        // What a turn is drawn with is let go of when no other turn has come for a while, and no slide is being pulled.
        if self.turn.is_some() || self.pulled.is_some() {
            self.ended = None;
        } else if tick.now - *self.ended.get_or_insert(tick.now) >= REST
            && let Some(kit) = &mut *self.kit.lock().unwrap_or_else(PoisonError::into_inner)
        {
            kit.let_go();
        }
        self.turn.is_some()
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let lean = self
            .turn
            .as_ref()
            .map_or(self.pulled.map(|it| it.lean), |it| it.lean);
        let Some(turn) = &self.turn else {
            if let Some(lean) = lean {
                scene.within(Owner::Skip, |s| engine.gather.paint(lean, s));
            }
            return;
        };
        let mut leaning = Scene::default();
        if let Some(lean) = lean {
            engine.gather.paint(lean, &mut leaning);
        }
        let lean: Option<Rc<dyn Own>> = leaning.items.into_iter().find_map(|item| match item {
            Item::Own(own) => Some(own),
            _ => None,
        });
        let mut sheets = Vec::new();
        let (canvas, drawn) = match &turn.kind {
            Crossing::Wave(wave) => (
                wave.canvas,
                wave.drawn.as_ref().map_or(Drawn::Nothing, |(u, d, dots)| {
                    Drawn::Wave(Box::new(*u), *d, dots.clone())
                }),
            ),
            Crossing::Band(band) => (
                Canvas {
                    pixels: band.uniforms.uRes.map(|v| v as u32),
                    wide: 1.0,
                    blur: 0.0,
                    mirror: [false; 2],
                },
                Drawn::Band(Box::new(band.uniforms)),
            ),
        };
        let shown = Shown {
            kit: Arc::clone(&self.kit),
            window: turn.window,
            old: turn.up.then(|| (turn.old, turn.cut.clone())),
            lean,
            canvas,
            screens: turn.screens(&mut sheets),
            drawn,
            sheets,
        };
        scene.within(Owner::Skip, |s| s.items.push(Item::Own(Rc::new(shown))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Key;

    const BUTTON: Control = Control {
        place: Place {
            at: Rect::new(660.0, 420.0, 120.0, 48.0),
            radius: 24.0,
        },
        slide: false,
        thumb: None,
        room: None,
    };

    fn page() -> (Engine, Sweep) {
        let mut engine = Engine::default();
        (engine.window, engine.dpr) = ([1440.0, 900.0], 1.5);
        (engine, Sweep::default())
    }

    fn step(engine: &mut Engine, sweep: &mut Sweep, now: f64) -> bool {
        let going = sweep.step(
            Tick {
                now,
                dt: 0.01,
                still: false,
            },
            engine,
        );
        engine.gather.step(now, engine.window);
        going
    }

    /// Runs on until the page is asked for, and says when.
    fn asked(engine: &mut Engine, sweep: &mut Sweep, mut now: f64) -> f64 {
        for _ in 0..1000 {
            now += 0.01;
            step(engine, sweep, now);
            if sweep.asks() {
                return now;
            }
        }
        panic!("the page was never asked for");
    }

    fn begun(from: Side, tune: Option<Numbers>) -> (Engine, Sweep, f64) {
        let (mut engine, mut sweep) = page();
        let call = sweep_from(&BUTTON, from, engine.window, 0.0);
        assert!(sweep.play(&mut engine, 0.0, call, tune));
        sweep.done(0.0);
        let now = asked(&mut engine, &mut sweep, 0.0);
        (engine, sweep, now)
    }

    #[test]
    fn a_turn_asks_for_the_page_once_cuts_the_old_one_and_ends() {
        for from in [
            Side::Top,
            Side::Bottom,
            Side::Left,
            Side::Right,
            Side::Center,
        ] {
            for look in [Look::Wave, Look::Band] {
                let tune = Numbers {
                    look,
                    ..Numbers::default()
                };
                let (mut engine, mut sweep, mut now) = begun(from, Some(tune));
                assert!(!sweep.asks() && sweep.over() && sweep.busy());
                assert_eq!(sweep.holds(), from == Side::Center);
                sweep.turned(&mut engine, now, Picture::Painted);
                let (mut cut, mut alone) = (0, 0);
                loop {
                    now += 0.01;
                    if !step(&mut engine, &mut sweep, now) {
                        break;
                    }
                    assert!(now < 20.0, "{from:?} {look:?} never ends");
                    cut += usize::from(sweep.cut().is_some());
                    alone += usize::from(!sweep.over());
                }
                assert!(cut > 10 && alone > 10, "{from:?} {look:?}: {cut} {alone}");
                assert!(!sweep.playing() && !sweep.busy() && engine.gather.field().is_none());
            }
        }
    }

    #[test]
    fn nothing_plays_without_motion_or_room_or_over_another() {
        let (mut engine, mut sweep) = page();
        let call = sweep_from(&BUTTON, Side::Top, engine.window, 0.0);
        let lost = Call {
            at: [f64::NAN, 0.0],
            ..call.clone()
        };
        assert!(!sweep.play(&mut engine, 0.0, lost, None));
        engine.still = true;
        assert!(!sweep.play(&mut engine, 0.0, call.clone(), None));
        engine.still = false;
        engine.window = [0.0, 900.0];
        assert!(!sweep.play(&mut engine, 0.0, call.clone(), None));

        // Called again midway: the first goes on as it was, and is not asked for the page twice.
        let (mut engine, mut sweep, mut now) = begun(Side::Top, None);
        sweep.turned(&mut engine, now, Picture::Painted);
        for _ in 0..90 {
            now += 0.01;
            step(&mut engine, &mut sweep, now);
        }
        let was = *sweep.wave().unwrap().0;
        assert!(!sweep.play(&mut engine, now, call, None));
        step(&mut engine, &mut sweep, now);
        assert_eq!(was, *sweep.wave().unwrap().0);
        assert!(sweep.over() && !sweep.asks());
    }

    #[test]
    fn a_press_lets_the_new_page_through_and_the_wave_goes_on() {
        let (mut engine, mut sweep, mut now) = begun(Side::Left, None);
        let press = Event::Down([10.0, 10.0]);
        assert!(
            !sweep.event(&press, &mut engine),
            "the page has not turned yet"
        );
        sweep.turned(&mut engine, now, Picture::Painted);
        now += 0.3;
        step(&mut engine, &mut sweep, now);
        assert!(!sweep.event(&Event::Move([10.0, 10.0]), &mut engine));
        let lifted = Event::Key {
            key: Key::Enter,
            down: false,
            shift: false,
        };
        assert!(!sweep.event(&lifted, &mut engine) && sweep.over());
        assert!(sweep.event(&press, &mut engine));
        assert!(!sweep.over() && !sweep.busy());
        now += 0.01;
        assert!(step(&mut engine, &mut sweep, now));
        let (wave, ..) = sweep.wave().unwrap();
        assert_eq!((wave.uSame, wave.uRelease), (1.0, 0.0));
    }

    #[test]
    fn a_page_that_comes_late_is_crossed_alone() {
        let (mut engine, mut sweep, mut now) = begun(Side::Bottom, None);
        now += 0.19;
        step(&mut engine, &mut sweep, now);
        assert!(
            sweep.over(),
            "it is waited for, under the old one's picture"
        );
        now += 0.02;
        step(&mut engine, &mut sweep, now);
        assert!(!sweep.over());
        sweep.turned(&mut engine, now, Picture::Painted);
        now += 0.01;
        step(&mut engine, &mut sweep, now);
        assert!(sweep.wave().is_none());
        now += 0.01;
        step(&mut engine, &mut sweep, now);
        assert_eq!(sweep.wave().unwrap().0.uSame, 1.0);
    }

    #[test]
    fn work_that_fails_turns_nothing() {
        let (mut engine, mut sweep) = page();
        let call = sweep_from(&BUTTON, Side::Center, engine.window, 0.0);
        let tune = Numbers {
            look: Look::Band,
            ..Numbers::default()
        };
        assert!(sweep.play(&mut engine, 0.0, call, Some(tune)));
        step(&mut engine, &mut sweep, 0.5);
        assert!(
            engine.gather.field().is_some(),
            "the page leans in while it waits"
        );
        sweep.failed(&mut engine);
        assert!(!sweep.playing() && !sweep.asks() && engine.gather.field().is_none());
        // None of this is for anyone.
        sweep.done(1.0);
        sweep.turned(&mut engine, 1.0, Picture::Painted);
        sweep.place(None);
        assert!(!step(&mut engine, &mut sweep, 1.0));
    }

    #[test]
    fn a_slide_leans_the_page_and_hands_it_over() {
        let (mut engine, mut sweep) = page();
        let slide = Control {
            slide: true,
            ..BUTTON
        };
        let mut now = 0.0;
        let mut pull = |sweep: &mut Sweep, engine: &mut Engine, along, down| {
            now += 0.01;
            let leans = sweep.drag(engine, now, &slide, Side::Center, 0.0, along, down);
            engine.gather.step(now, engine.window);
            leans
        };
        assert!(!pull(&mut sweep, &mut engine, 0.0, false));
        assert!(
            pull(&mut sweep, &mut engine, 0.0, true),
            "held: it is watched"
        );
        assert!(engine.gather.field().is_none(), "the thumb has not moved");
        assert!(pull(&mut sweep, &mut engine, 0.9, true));
        let gather = engine.gather.uniforms().unwrap().uGather;
        assert!((f64::from(gather) - 0.2 * 0.9_f64.powi(3)).abs() < 1e-6);
        // Let go early: back with the thumb, and then the page is the page again.
        assert!(pull(&mut sweep, &mut engine, 0.4, false));
        assert!(!pull(&mut sweep, &mut engine, 0.0, false));
        assert!(engine.gather.field().is_none());
        // To the end: the sweep goes on from there, and is struck at once.
        pull(&mut sweep, &mut engine, 0.5, true);
        pull(&mut sweep, &mut engine, 1.0, true);
        let call = sweep_from(&slide, Side::Center, engine.window, 0.0);
        assert_eq!(call.at, [780.0 - 24.0, 444.0]);
        assert!(sweep.play(&mut engine, now, call, None));
        assert!(!sweep.drag(&mut engine, now, &slide, Side::Center, 0.0, 1.0, false));
        step(&mut engine, &mut sweep, now + 0.01);
        assert!(engine.gather.uniforms().unwrap().uGather >= 0.2);
    }

    #[test]
    fn what_was_pressed_goes_in_with_the_page() {
        let (mut engine, mut sweep) = page();
        let call = sweep_from(&BUTTON, Side::Center, engine.window, 0.0);
        let tune = Numbers {
            look: Look::Band,
            sink: 1.0,
            ..Numbers::default()
        };
        assert!(sweep.play(&mut engine, 0.0, call, Some(tune)));
        assert_eq!(sweep.sunk().0[0], 1.0);
        step(&mut engine, &mut sweep, 1.5);
        let Matrix([small, ..]) = sweep.sunk();
        assert_eq!(small, fixed(1.0 / (1.0 + 0.16 * 1.35), 1e4));
        assert_eq!(
            sweep.sunk().map([720.0, 444.0]).map(f64::round),
            [720.0, 444.0]
        );
        // The ring is drawn around it as it is now.
        let around = sweep.band().unwrap().uUnder;
        assert!((around[2] - (60.0 * 1.5 * small) as f32).abs() < 1e-3);
    }

    #[test]
    fn a_light_page_has_a_fainter_wave() {
        assert!(on_light([1.0; 3]) && !on_light([0.5; 3]) && !on_light([0.03, 0.04, 0.05]));
        let (mut engine, mut sweep) = page();
        let call = Call {
            ground: [1.0; 3],
            ..sweep_from(&BUTTON, Side::Top, engine.window, 0.0)
        };
        assert!(sweep.play(&mut engine, 0.0, call, None));
        sweep.done(0.0);
        let now = asked(&mut engine, &mut sweep, 0.0);
        sweep.turned(&mut engine, now, Picture::Painted);
        step(&mut engine, &mut sweep, now + 0.5);
        let (u, ..) = sweep.wave().unwrap();
        assert_eq!((u.uLight, u.uStrength), (1.0, (0.92 * 0.6) as f32));
    }

    #[test]
    fn a_veil_runs_from_nothing_to_whole_along_the_bands_curve() {
        let (veil, [length, crest]) = veil_of(1, 50.0, 900.0, 100.0, 0.5, false, false);
        assert_eq!(veil.texels.len(), (veil.size[0] * veil.size[1]) as usize);
        assert_eq!((length, crest), (f64::from(veil.size[1]) * 4.0, 150.0));
        let at = |x: usize, y: usize| veil.texels[y * 96 + x];
        assert_eq!(
            (at(48, 0), at(48, 62)),
            (0, 255),
            "in the middle, the crest is furthest on"
        );
        assert!(at(48, 30) < at(0, 30), "its ends trail it");
    }
}
