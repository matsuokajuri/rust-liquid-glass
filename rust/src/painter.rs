//! Draws a [`Scene`] with wgpu.
//!
//! As on the original page, every glass has a canvas of its own. What it bends is a picture of the
//! page (dom-snapshot.ts): the same list painted again without the glass's own host, its shadows and
//! its filters. What its rim mirrors is such a picture of what surrounds it, at half the size. Both are
//! taken when engine.ts takes them (`draw`), and the canvases are then laid on the page as a browser does.
//!
//! A frame is first written down ([`Book`]) and then handed to the GPU in one go.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;

use wgpu::{TextureFormat, TextureView};

use crate::engine::{Borne, Engine, Id};
use crate::path::{Cut, Path, per_radian};
use crate::popup::Carry;
use crate::scene::{
    Group, Item, Matrix, Own, Owner, Paint, PictureId, Rect, Rgba, Scene, Sheet, Small,
};
use crate::slack::{Spot, Taken, Turns};
use crate::view::{AROUND_SCALE, Lens, Parts, Uniforms};

/// Colours are mixed as they are written, as browsers do: nothing is decoded on the way.
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// The page behind glass is read again this often while the glass is drawn, in seconds (glass-layer.tsx)…
const PAGE_EVERY: f64 = 0.12;
/// What a glass at rest may differ by from how it was drawn last, in what is asked of its shader; and how far the last
/// step of its springs may take it, onto the spot they were going to: the original does not draw that step.
const HAIR: [f32; 2] = [0.01, 0.2];
/// A pointer this close to a glass (px) may change what lies behind it, and for so long after (seconds).
const NEAR_REACH: f64 = 48.0;
const NEAR_AFTER: f64 = 0.6;
/// …and behind glass over what moves by itself ([`Scene::live`]).
const PAGE_LIVE: f64 = 0.012;
/// What surrounds it is taken again this often at most (AROUND_EVERY), and kept this long while something moves (AROUND_WAIT).
const AROUND_EVERY: f64 = 0.4;
const AROUND_WAIT: f64 = 2.0;
/// How long after its last scroll a box beside glass has come to rest (AROUND_REST).
const AROUND_REST: f64 = 0.12;
/// A new picture of the surroundings takes the old one's place in this long (MIRROR.fade).
const FADE: f64 = 0.6;
/// The canvas of a host that holds pictures and no text, and is scaled as much each way, is first drawn on the px its box
/// has at rest, and that picture on the page, as measured. Swollen, that picture has so many px to each of those.
const FINER: f32 = 1.5;
/// Nothing is kept of a texture that no frame has asked for in this many.
const IDLE: u64 = 90;

/// A frame: what to draw, and when.
pub struct Frame<'a> {
    pub scene: &'a Scene,
    pub engine: &'a Engine,
    /// The time given to [`Engine::frame`], in seconds.
    pub now: f64,
    /// Whether something still moves: what [`Engine::frame`] returned.
    pub moving: bool,
    /// In device px, and how many of them a CSS px is.
    pub size: [u32; 2],
    pub dpr: f64,
    /// Boxes stand on this grid, so many steps to a CSS px: `dpr` on a screen. In a browser that only emulates
    /// its `dpr`, as one does that is recorded, 1.
    pub grid: f64,
}

/// A texture and a view of all of it.
#[derive(Clone)]
struct Tex {
    texture: wgpu::Texture,
    view: TextureView,
    size: [u32; 2],
}

// ── What a frame is written down in ──────────────────────────────────────────

/// A quad of `shapes.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Shape {
    /// From device px to its own: a matrix, then a shift, the kind of shape and the clip it is in.
    turn: [f32; 4],
    shift: [f32; 2],
    kind: f32,
    clip: f32,
    at: [f32; 4],
    round: [f32; 4],
    color: [f32; 4],
    more: [f32; 4],
    /// The quad itself, in clip space.
    quad: [f32; 4],
    extra: [f32; 2],
    /// The device px at the first texel of what it is drawn into.
    origin: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tool {
    Halved,
    Mixed,
    Padded,
    Lessened,
    Softened,
    Handed,
}

impl Tool {
    const fn entry(self) -> &'static str {
        match self {
            Self::Halved => "halved",
            Self::Mixed => "mixed",
            Self::Padded => "padded",
            Self::Lessened => "lessened",
            Self::Softened => "softened",
            Self::Handed => "handed",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pipe {
    Shapes,
    /// The same into something of four samples a px.
    Four,
    Lens(Parts),
    Knob,
    Tool(Tool, TextureFormat),
}

/// (Few of them live at a time: a box for the larger one would cost more than it saves.)
#[allow(clippy::large_enum_variant)]
enum Draw {
    Shapes(TextureView, Range<u32>),
    /// With its numbers in the slots, the pictures it reads, and where it is let draw (only the
    /// lens knows how to keep to that).
    Full(Pipe, u32, [TextureView; 4], Option<[u32; 4]>),
}

enum Op {
    /// The last: the four samples of each px, where the picture is made of those.
    Pass(TextureView, bool, Vec<Draw>, Option<TextureView>),
    Copy(wgpu::Texture, wgpu::Texture, [u32; 2]),
    Own(
        Rc<dyn Own>,
        TextureView,
        TextureView,
        Matrix,
        [u32; 2],
        Vec<TextureView>,
    ),
}

/// Everything a frame has to draw, in order.
#[derive(Default)]
struct Book {
    shapes: Vec<Shape>,
    /// Clips, stops and points.
    numbers: Vec<[f32; 4]>,
    /// The shaders' parameters, each at a multiple of [`SLOT`].
    slots: Vec<u8>,
    ops: Vec<Op>,
}

/// A dynamic offset is a multiple of this.
const SLOT: usize = 256;

impl Book {
    fn slot(&mut self, bytes: &[u8]) -> u32 {
        let at = self.slots.len();
        self.slots.extend_from_slice(bytes);
        let end = self.slots.len().next_multiple_of(SLOT);
        self.slots.resize(end, 0);
        at as u32
    }
    /// What has been written since is taken back.
    fn back_to(&mut self, mark: [usize; 4]) {
        self.shapes.truncate(mark[0]);
        self.numbers.truncate(mark[1]);
        self.slots.truncate(mark[2]);
        self.ops.truncate(mark[3]);
    }
    fn mark(&self) -> [usize; 4] {
        [
            self.shapes.len(),
            self.numbers.len(),
            self.slots.len(),
            self.ops.len(),
        ]
    }
}

// ── What is kept from frame to frame ─────────────────────────────────────────

/// What surrounds a glass (`Mirrored` in engine.ts).
struct Around {
    pic: Tex,
    was: Tex,
    next: Tex,
    /// When the fade to `next` began, and where `was` lies from it.
    since: Option<f64>,
    from: [f64; 2],
    size: [u32; 2],
    reach: f64,
    at: f64,
    /// The canvas's place on its host when it was taken.
    place: [f64; 2],
    seen: u64,
    lacks: bool,
    /// How often the glass had been read again when it was asked for ([`crate::engine::View::read`]), and the colour of
    /// the page under it: all glass is read again when the theme changes.
    read: u32,
    fill: crate::view::Rgb,
    looked: f64,
    due: bool,
    busy: bool,
}

/// The boxes that scroll beside glass that mirrors them (`scrolling` in engine.ts).
#[derive(Default)]
struct Scrolling {
    /// The last frame's time, and the last one that scrolled one of them (it is heard of on the next).
    last: f64,
    at: f64,
    /// When it is looked whether all of them have come to rest.
    due: Option<f64>,
    boxes: Vec<Id>,
    /// The glass beside them, which takes no picture meanwhile, and that which is to take one now: one a frame.
    beside: Vec<Id>,
    told: Vec<Id>,
}

/// The canvas of one glass, and the pictures it reads.
struct Canvas {
    out: Tex,
    back: Tex,
    front: Option<Tex>,
    around: Option<Around>,
    /// The parameters it was last drawn with.
    sent: Vec<u8>,
    /// How far from that it may be without being drawn again ([`HAIR`]; none while it moves).
    hair: f32,
    cut: Vec<[u32; 4]>,
    /// The pictures it has: what they show, all of it and without other glass, and when and where the page's was taken.
    shows: [u64; 2],
    rides: u64,
    at: f64,
    key: [i64; 2],
    near: Vec<Id>,
    /// The [`View::read`] of the last frame.
    told: u32,
    /// When the pointer was last near it.
    pointed: f64,
    /// Some glass that is in the picture had not been drawn yet when it was taken.
    lacks: bool,
    /// An icon was not in it yet: see [`Painter::arrives`].
    late: bool,
    /// With room to spare: where the page's picture was taken.
    taken: Option<Taken>,
    /// Goes up with every drawing.
    times: u64,
    /// How it lay at the last one.
    laid: Laid,
}

/// How large a canvas is, and where it begins as seen from its host's corner, in the page's CSS px.
#[derive(Clone, Copy, Default)]
struct Laid {
    size: [f64; 2],
    from: [f64; 2],
}

impl Laid {
    fn of(m: &Lens) -> Self {
        Self {
            size: [m.width, m.height],
            from: [m.left, m.top],
        }
    }
    /// Where in it the middle of the host is that `m` has now. (One that is still as it was, while its host has another
    /// size already, has gone with the host's corner.)
    fn middle(&self, m: &Lens) -> [f64; 2] {
        [
            m.cx + m.aside[0] + m.left - self.from[0],
            m.cy + m.aside[1] + m.top - self.from[1],
        ]
    }
}

struct Given {
    tex: Tex,
    levels: u32,
}

struct Spare {
    tex: Tex,
    used: u64,
}

struct Kept {
    sheet: Rc<Sheet>,
    version: u64,
    tex: Tex,
    used: u64,
}

/// Draws scenes. It keeps the canvases of the glass it has drawn, and the pictures it was given.
pub struct Painter {
    gpu: wgpu::Device,
    queue: wgpu::Queue,
    tools: Tools,
    blank: Tex,
    given: Vec<Option<Given>>,
    /// Pictures whose smaller levels are still to be made.
    fresh: Vec<PictureId>,
    glass: BTreeMap<Id, Canvas>,
    /// What the rims mirror of the glasses that are not drawn just now: a lens that opens again begins with it.
    shut: BTreeMap<Id, Around>,
    small: Vec<(Tex, Vec<u8>, u64)>,
    sheets: HashMap<usize, Kept>,
    spare: HashMap<([u32; 2], u32), Vec<Spare>>,
    /// Textures in use until the frame has been handed over.
    lent: Vec<(Tex, u32)>,
    page: Option<Tex>,
    book: Book,
    buffers: [Option<wgpu::Buffer>; 3],
    count: u64,
    moved: bool,
    /// The glass asks for the next frame: something moves, a rim goes over to what it mirrors now, or glass waits for its turn.
    goes: bool,
    /// The frame on which it began to, after a rest (s).
    began: f64,
    /// Glass with room in its picture of the page takes one of its own in its turn.
    turns: Turns,
    scrolling: Scrolling,
    /// What a walk has painted, as one number, and the same without other glass.
    seen: [Sum; 2],
    /// A walk has come to glass that is still to be drawn for the first time.
    lacks: bool,
    /// The icons that pictures of the page have shown, by their host and place in it.
    icons: HashMap<(Id, u32), Icon>,
    /// Whose icons a walk has come to, and how many of them it has passed.
    owner: (Id, u32),
    /// A walk has come to an icon that arrives with the next frame.
    late: bool,
    /// A walk that only looks whether anything has changed: the original does not take a picture there.
    looks: bool,
    /// A straight line of an icon and how wide it is, which waits for the next path to be drawn with it.
    shaft: Option<(Rect, f64)>,
    /// The page has something that is smoothed by samples ([`sampled`]).
    sampled: bool,
}

/// How far apart two frames of a glass are, in what is asked of its shader.
fn apart(sent: &[u8], now: &Uniforms) -> f32 {
    bytemuck::try_from_bytes::<Uniforms>(sent).map_or(f32::MAX, |sent| {
        let all = |u| bytemuck::cast_slice::<u8, f32>(bytemuck::bytes_of(u)).iter();
        let most = |most: f32, (a, b): (&f32, &f32)| most.max((a - b).abs());
        all(sent).zip(all(now)).fold(0.0, most)
    })
}

/// An icon as a picture of the page shows it: which one, how large, in what colour, and since when.
struct Icon {
    which: u32,
    size: [i64; 2],
    color: [u8; 4],
    since: f64,
}

/// Numbers hashed as they come (FxHash).
#[derive(Clone, Copy, Default)]
struct Sum(u64);

impl Sum {
    fn add(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn take(&mut self, all: &[f32]) {
        for pair in all.chunks(2) {
            let low = u64::from(pair.first().map_or(0, |v| v.to_bits()));
            self.add(low | u64::from(pair.get(1).map_or(0, |v| v.to_bits())) << 32);
        }
    }
}

// ── The walk ─────────────────────────────────────────────────────────────────

/// Left, top, right, bottom, in device px.
type Room = [f64; 4];

const fn meet(a: Room, b: Room) -> Room {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}
fn empty(r: Room) -> bool {
    !(r[2] > r[0] && r[3] > r[1])
}
const fn join(a: Room, b: Room) -> Room {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}
const NOWHERE: Room = [
    f64::INFINITY,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NEG_INFINITY,
];

/// The box around a box once it is on the page.
fn around(m: &Matrix, r: &Rect) -> Room {
    let [a, b, c, d] = [
        [r.x, r.y],
        [r.x + r.w, r.y],
        [r.x, r.y + r.h],
        [r.x + r.w, r.y + r.h],
    ]
    .map(|p| m.map(p));
    [a, b, c, d]
        .into_iter()
        .fold(NOWHERE, |r, p| join(r, [p[0], p[1], p[0], p[1]]))
}

/// What undoes a matrix. `None`: it leaves nothing to see.
fn undone(m: &Matrix) -> Option<Matrix> {
    let [a, b, c, d, e, f] = m.0;
    let det = a * d - b * c;
    if det.abs() < 1e-9 || !det.is_finite() {
        return None;
    }
    Some(Matrix([
        d / det,
        -b / det,
        -c / det,
        a / det,
        (c * f - d * e) / det,
        (b * e - a * f) / det,
    ]))
}

/// How much larger a matrix makes things.
fn grown(m: &Matrix) -> f64 {
    let [a, b, c, d, ..] = m.0;
    (a * d - b * c).abs().sqrt()
}

/// Chromium lays what a box blurs behind it on whole px: where the box is moved by a part of one, the part is cut off, for
/// what the box is masked with too. (A box that is scaled has soft edges.)
fn cut_to_grid(m: &Matrix, r: &Rect, dpr: f64) -> Matrix {
    let [a, b, c, d, e, f] = m.0;
    if [a, b, c, d] != [dpr, 0.0, 0.0, dpr] {
        return *m;
    }
    let less = |v: f64| (v + 1e-3).floor() - v;
    let [x, y] = m.map([r.x, r.y]);
    Matrix([a, b, c, d, e + less(x), f + less(y)])
}

/// Whether the one box lies in the other.
fn holds(of: &Rect, on: &Rect) -> bool {
    on.x >= of.x - 1e-6
        && on.y >= of.y - 1e-6
        && on.right() <= of.right() + 1e-6
        && on.bottom() <= of.bottom() + 1e-6
}

/// The box, every side that is one of `clip` or lies past it `by` further out.
fn past(r: &Rect, clip: &Rect, by: f64) -> Rect {
    let out = |reaches: bool| if reaches { by } else { 0.0 };
    let (left, top) = (out(r.x <= clip.x + 1e-6), out(r.y <= clip.y + 1e-6));
    let right = out(r.right() >= clip.right() - 1e-6);
    let bottom = out(r.bottom() >= clip.bottom() - 1e-6);
    Rect::new(
        r.x - left,
        r.y - top,
        r.w + left + right,
        r.h + top + bottom,
    )
}

/// Into how many chords Skia cuts each round corner of a box on a canvas: Wang's formula for the conic that a quarter
/// of a circle is, to a quarter of a px, and then the next power of two. 0: it has none.
fn canvas_chords(corners: [f64; 4], m: &Matrix) -> f32 {
    let [a, b, c, d, ..] = m.0;
    let grown = ((a * a + b * b + c * c + d * d) / 2.0).sqrt();
    let radius = corners.into_iter().fold(0.0, f64::max) * grown;
    if radius <= 0.0 {
        return 0.0;
    }
    let apart = std::f64::consts::SQRT_2;
    let far = (4.0 * radius / apart - 1.0).max(0.0) * (2.0 - apart);
    let n = ((4.0 * radius + far) / (2.0 * apart)).sqrt();
    n.log2().ceil().clamp(0.0, 5.0).exp2() as f32
}

/// Into how many straight edges it cuts a radian of the round ends and corners of a line, for the same quarter
/// (`CalcNumRadialSegmentsPerRadian`).
fn turns(width: f64, m: &Matrix) -> f32 {
    per_radian(width / 2.0 * grown(m)) as f32
}

/// The points of straight lines, and the ways between them (see [`Path::bends`]).
fn straight(points: &[[f64; 2]]) -> Vec<[f64; 4]> {
    let mut all: Vec<[f64; 4]> = Vec::with_capacity(points.len());
    for p in points {
        let Some(last) = all.last_mut() else {
            all.push([p[0], p[1], 0.0, 0.0]);
            continue;
        };
        let (x, y) = (p[0] - last[0], p[1] - last[1]);
        if x.hypot(y) < 1e-9 {
            continue;
        }
        let way = y.atan2(x);
        last[3] = way;
        all.push([p[0], p[1], way, way]);
    }
    all
}

/// Nothing but a line from one point to another.
fn one_line(runs: &[Vec<[f64; 4]>]) -> bool {
    matches!(runs, [only] if only.len() == 2)
}

/// The box that a single straight line along an axis is.
fn boxed(runs: &[Vec<[f64; 4]>], width: f64) -> Option<Rect> {
    let [a, b] = runs.first().filter(|_| one_line(runs))?[..] else {
        return None;
    };
    let r = Rect::new(
        a[0].min(b[0]),
        a[1].min(b[1]),
        (a[0] - b[0]).abs(),
        (a[1] - b[1]).abs(),
    );
    (r.w == 0.0 || r.h == 0.0).then(|| r.grown(width / 2.0))
}

/// An icon of whole circles and single straight lines: Skia smooths both by the distance, and then the circles are what
/// they are without samples beside them.
fn smooth(icon: &[Item]) -> bool {
    let circle =
        |it: &Item| matches!(it, Item::Stroke { points, .. } if circular(&straight(points)));
    icon.iter().any(circle)
        && icon.iter().all(|it| match it {
            Item::Drawn { d, .. } => matches!(&Path::parse(d).runs[..], [only] if only.len() == 2),
            _ => circle(it),
        })
}

/// An icon with a path that Skia smooths by samples: anything but a whole circle or a single straight line.
fn mixed(icon: &[Item]) -> bool {
    icon.iter().any(|it| match it {
        Item::Drawn { d, .. } => !matches!(&Path::parse(d).runs[..], [only] if only.len() == 2),
        Item::Stroke { points, .. } => points.len() != 2 && !circular(&straight(points)),
        _ => false,
    })
}

/// Whether the browser has to smooth anything on the page by samples: a path, as a line or cut out. It then draws all
/// that lies near it so, and what is smoothed by the distance shows the skirts that Skia puts around it.
fn sampled(page: &[Item]) -> bool {
    page.iter().any(|it| match it {
        Item::Drawn { .. } => true,
        Item::Stroke { points, .. } => !circular(&straight(points)),
        Item::Open(g) => g.path.is_some() || g.loose && g.clip.is_some(),
        _ => false,
    })
}

/// A whole circle: Skia knows it for one and smooths its line by the distance, not by samples.
fn circular(points: &[[f64; 4]]) -> bool {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return false;
    };
    let n = points.len() as f64 - 1.0;
    if n < 16.0 || (first[0] - last[0]).hypot(first[1] - last[1]) > 1e-9 {
        return false;
    }
    let sum = points[1..]
        .iter()
        .fold([0.0; 2], |s, p| [s[0] + p[0], s[1] + p[1]]);
    let far = |p: &[f64; 4]| (p[0] - sum[0] / n).hypot(p[1] - sum[1] / n);
    let radius = far(first);
    radius > 0.0 && points.iter().all(|p| (far(p) / radius - 1.0).abs() < 1e-6)
}

/// What a list is being painted for.
#[derive(Clone, Copy)]
struct Walk<'a> {
    f: &'a Frame<'a>,
    /// As the browser paints it, and not as dom-snapshot.ts does for a picture of it.
    page: bool,
    /// The hosts that are left out.
    skip: &'a [Id],
    /// From the page's CSS px to device px, where that is not the list's own matrix (a glass's back layer).
    page_to: Option<Matrix>,
    /// Glass goes where its lens stands, in the page's CSS px.
    glass_to: Matrix,
    /// How far a box that is only moved (`Group::stands`) has moved the glass in it.
    along: [f64; 2],
    /// In an `<svg>` (`Group::svg`): it lies on whole px as a whole, and what is in it where it is.
    svg: bool,
    /// By how much the host or the scaled box that the items are in stands beside where it is laid out, in the page's
    /// CSS px ([`View::beside`], [`Group::stands`]).
    beside: [f64; 2],
    /// By how much the groups that the items are in have been carried ([`Group::moved`]).
    moved: [f64; 2],
}

impl Walk<'_> {
    /// A box on whole px of the page, where the browser puts it there: seen from where the host stands that it is in.
    fn snapped(&self, r: &Rect) -> Rect {
        if !self.page || self.svg {
            return *r;
        }
        let [x, y] = self.beside;
        snapped(&r.moved(x, y), self.f.grid).moved(-x, -y)
    }

    /// By how much a group is moved for its corner to lie on whole px of the page ([`Group::corner`]).
    fn put(&self, g: &Group) -> Matrix {
        let Some([x, y]) = g.corner.filter(|_| self.page) else {
            return Matrix::ONE;
        };
        let to = self.snapped(&Rect::new(x, y, 0.0, 0.0));
        Matrix::shift(to.x - x, to.y - y)
    }

    /// Where glass lies. A layer of one's own takes other glass from where its canvas is laid out (`style.left` and so
    /// on, as glass-tab-bar.tsx does): how its owner has stretched it is not known there.
    fn stands(&self, id: Id, m: &Lens, laid: Laid) -> Rect {
        if self.page_to.is_none() {
            let [x, y] = self.f.engine.views.get(&id).map_or([0.0; 2], |v| v.slip);
            return stands(m, laid).moved(x, y);
        }
        let ([w, h], [x, y]) = (laid.size, laid.middle(m).map(|v| v * m.scale));
        Rect::new(m.screen[0] - x, m.screen[1] - y, w * m.scale, h * m.scale)
    }
}

/// A picture that is being painted.
struct Layer {
    to: Tex,
    /// The device px at its first texel.
    origin: [f64; 2],
    fresh: bool,
    draws: Vec<Draw>,
    /// The four samples of each of its px ([`Painter::sheet`]).
    four: Option<TextureView>,
}

impl Layer {
    fn new(to: Tex, origin: [f64; 2]) -> Self {
        Self {
            to,
            origin,
            fresh: true,
            draws: Vec::new(),
            four: None,
        }
    }
    fn room(&self) -> Room {
        let [x, y] = self.origin;
        [
            x,
            y,
            x + f64::from(self.to.size[0]),
            y + f64::from(self.to.size[1]),
        ]
    }
}

/// Where in the list the walk is.
#[derive(Clone, Copy)]
struct Place {
    /// From CSS px to device px.
    matrix: Matrix,
    clip: f32,
    opacity: f64,
    room: Room,
    /// On an icon that has nothing smoothed by samples.
    smooth: bool,
    /// On an icon that has something smoothed by samples: see [`mixed`].
    mixed: bool,
    /// What the last clip has left, in the px of `matrix`.
    left: Option<Rect>,
}

/// Where the `Close` of the `Open` before `i` is, or the `Leave` of an `Enter`.
fn end_of(items: &[Item], i: usize, group: bool) -> usize {
    let mut deep = 0;
    for (at, it) in items.iter().enumerate().skip(i) {
        match (it, group) {
            (Item::Open(_), true) | (Item::Enter(_), false) => deep += 1,
            (Item::Close, true) | (Item::Leave, false) => {
                if deep == 0 {
                    return at;
                }
                deep -= 1;
            }
            _ => {}
        }
    }
    items.len()
}

/// Whether the engine runs, as the original's does: a frame that is only waited for does not count.
fn moves(f: &Frame<'_>) -> bool {
    f.moving && !f.engine.waits
}

/// What is inside [`Owner::Part`], and the matrix of the groups it is in. All of it, where no part is asked for.
fn part_of(items: &[Item], part: Option<Id>) -> Option<(&[Item], Matrix)> {
    let Some(id) = part else {
        return Some((items, Matrix::ONE));
    };
    let mut lies = vec![Matrix::ONE];
    for (i, it) in items.iter().enumerate() {
        let last = lies.last().copied().unwrap_or_default();
        match it {
            Item::Open(g) => lies.push(last.then(&g.matrix)),
            Item::Close => {
                lies.pop();
            }
            Item::Enter(Owner::Part(of)) if *of == id => {
                return Some((&items[i + 1..end_of(items, i + 1, false)], last));
            }
            _ => {}
        }
    }
    None
}

fn premultiplied([r, g, b, a]: Rgba, by: f64) -> [f32; 4] {
    let a = a * by;
    [r * a, g * a, b * a, a].map(|v| v as f32)
}

fn small([x, y, z, w]: [f64; 4]) -> [f32; 4] {
    [x as f32, y as f32, z as f32, w as f32]
}

/// Radii that fit their box, as CSS makes them.
fn fitted(r: &Rect, corners: [f64; 4]) -> [f64; 4] {
    let [a, b, c, d] = corners.map(|v| v.max(0.0));
    let fit = [(r.w, a + b), (r.w, c + d), (r.h, a + d), (r.h, b + c)]
        .into_iter()
        .fold(1.0f64, |f, (side, sum)| {
            if sum > side && sum > 0.0 {
                f.min(side / sum)
            } else {
                f
            }
        });
    [a, b, c, d].map(|v| v * fit)
}

/// A group that is painted by itself first, and then put on the page.
fn stands_alone(g: &Group, page: bool) -> bool {
    !g.mask.is_empty()
        || page
            && (g.alone
                || g.backdrop.is_some()
                || g.opacity < 1.0
                || g.blur > 0.0
                || g.brightness != 1.0
                || g.saturate != 1.0
                || g.bloom.is_some())
}

/// Where a glass's canvas is on the page, in the page's CSS px.
fn stands(m: &Lens, laid: Laid) -> Rect {
    let [x, y] = [m.scale * m.stretched[0], m.scale * m.stretched[1]];
    let middle = laid.middle(m);
    Rect::new(
        m.screen[0] - middle[0] * x,
        m.screen[1] - middle[1] * y,
        laid.size[0] * x,
        laid.size[1] * y,
    )
}

fn device_size(m: &Lens, dpr: f64) -> [u32; 2] {
    [m.width, m.height].map(|v| (v * dpr).round().max(2.0) as u32)
}

impl Painter {
    pub fn new(gpu: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let blank = texture(gpu, [1, 1], 1);
        Self {
            gpu: gpu.clone(),
            queue: queue.clone(),
            tools: Tools::new(gpu),
            blank,
            given: Vec::new(),
            fresh: Vec::new(),
            glass: BTreeMap::new(),
            shut: BTreeMap::new(),
            small: Vec::new(),
            sheets: HashMap::new(),
            spare: HashMap::new(),
            lent: Vec::new(),
            page: None,
            book: Book::default(),
            buffers: [None, None, None],
            count: 0,
            moved: false,
            goes: false,
            began: f64::NEG_INFINITY,
            turns: Turns::default(),
            scrolling: Scrolling::default(),
            seen: Default::default(),
            lacks: false,
            icons: HashMap::new(),
            owner: (0, 0),
            late: false,
            looks: false,
            shaft: None,
            sampled: false,
        }
    }

    /// Gives the painter a picture: its size, and red, green, blue and alpha of every pixel (not premultiplied).
    pub fn picture(&mut self, size: [u32; 2], rgba: &[u8]) -> PictureId {
        let ready: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                let a = u32::from(p[3]);
                let by = |v: u8| ((u32::from(v) * a + 127) / 255) as u8;
                [by(p[0]), by(p[1]), by(p[2]), p[3]]
            })
            .collect();
        let levels = size[0].max(size[1]).max(1).ilog2() + 1;
        let tex = texture(&self.gpu, size, levels);
        self.queue.write_texture(
            tex.texture.as_image_copy(),
            &ready,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size[0] * 4),
                rows_per_image: None,
            },
            tex.texture.size(),
        );
        let free = self
            .given
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.given.len());
        if free == self.given.len() {
            self.given.push(None);
        }
        self.given[free] = Some(Given { tex, levels });
        self.fresh.push(free as PictureId);
        free as PictureId
    }

    /// Takes a picture back. Its number may be given to another one.
    pub fn forget(&mut self, picture: PictureId) {
        if let Some(at) = self.given.get_mut(picture as usize) {
            *at = None;
        }
        self.fresh.retain(|p| *p != picture);
    }

    /// The canvas of a glass as it was last drawn: premultiplied, `Rgba8Unorm`.
    pub fn canvas(&self, id: Id) -> Option<&wgpu::Texture> {
        self.glass.get(&id).map(|c| &c.out.texture)
    }

    /// The page as it was last drawn.
    pub fn page(&self) -> Option<&wgpu::Texture> {
        self.page.as_ref().map(|t| &t.texture)
    }

    /// What the rim of a view's glass mirrors, as it was last pictured.
    pub fn around(&self, id: Id) -> Option<&wgpu::Texture> {
        let a = self.glass.get(&id)?.around.as_ref()?;
        Some(&a.pic.texture)
    }

    /// What the glass of a view bends, as it was last pictured.
    pub fn behind(&self, id: Id) -> Option<&wgpu::Texture> {
        self.glass.get(&id).map(|c| &c.back.texture)
    }

    /// The sheets of pictures that things of their own kind draw with ([`Own`]), as they were last painted.
    pub fn sheets(&self) -> impl Iterator<Item = &wgpu::Texture> {
        self.sheets.values().map(|k| &k.tex.texture)
    }

    /// Draws a frame into `to`, a view of `format` as large as the frame. True: something of it goes on by itself
    /// (a rim that goes over to new surroundings), and the next frame is to be drawn too.
    pub fn paint(&mut self, f: &Frame<'_>, to: &TextureView, format: TextureFormat) -> bool {
        let again = self.draw(f);
        if let Some(page) = self.page.clone() {
            let told = [
                [f32::from(u8::from(format.is_srgb())), 0.0, 0.0, 0.0],
                [0.0; 4],
            ];
            self.step(
                Tool::Handed,
                format,
                to.clone(),
                [&page.view, &self.blank.view.clone()],
                told,
            );
        }
        self.hand_over();
        again
    }

    /// Draws a frame and keeps it: [`Painter::page`] has it.
    pub fn paint_page(&mut self, f: &Frame<'_>) -> bool {
        let again = self.draw(f);
        self.hand_over();
        again
    }

    fn draw(&mut self, f: &Frame<'_>) -> bool {
        self.count += 1;
        self.book.back_to([0; 4]);
        self.book.numbers.push([0.0; 4]);
        for id in std::mem::take(&mut self.fresh) {
            if let Some(Some(g)) = self.given.get(id as usize) {
                let (tex, levels) = (g.tex.clone(), g.levels);
                self.levels(&tex, levels);
            }
        }
        if self.page.as_ref().is_none_or(|p| p.size != f.size) {
            self.page = Some(texture(&self.gpu, f.size, 1));
        }
        let mut again = self.smalls(f);
        again |= self.glasses(f);
        let Some(page) = self.page.clone() else {
            return false;
        };
        let on_page = Matrix([f.dpr, 0.0, 0.0, f.dpr, 0.0, 0.0]);
        let walk = Walk {
            f,
            page: true,
            skip: &[],
            page_to: None,
            glass_to: on_page,
            along: [0.0; 2],
            svg: false,
            beside: [0.0; 2],
            moved: [0.0; 2],
        };
        self.sampled = sampled(&f.scene.items);
        let mut layer = Layer::new(page, [0.0; 2]);
        let place = Place {
            matrix: on_page,
            clip: 0.0,
            opacity: 1.0,
            room: layer.room(),
            smooth: false,
            mixed: false,
            left: None,
        };
        self.walk(&f.scene.items, &walk, place, &mut layer);
        self.flush(&mut layer, true);
        again
    }

    // ── The canvases ─────────────────────────────────────────────────────────

    /// Every glass in its turn: buttons come last, as they are measured against each other first.
    fn glasses(&mut self, f: &Frame<'_>) -> bool {
        let busy = moves(f) || self.moved;
        self.moved = moves(f);
        if !std::mem::replace(&mut self.goes, moves(f)) {
            self.began = f.now;
        }
        self.shut.retain(|id, _| f.engine.views.contains_key(id));
        self.glass.retain(|id, c| {
            let view = f.engine.views.get(id);
            if view.is_some_and(|v| v.lens.is_none() && !v.anew) {
                self.shut.extend(c.around.take().map(|a| (*id, a)));
            }
            view.is_some_and(|v| v.lens.is_some())
        });
        let taken = self.glass.values_mut().filter_map(|c| c.taken.as_mut());
        self.turns.settle(taken, f.now);
        // (Of those, the ones that move by themselves before the ones that are only drawn again for their neighbours.)
        let mut order: Vec<(u8, Id)> = f
            .engine
            .views
            .iter()
            .map(|(id, v)| {
                let turn = match v.make.swell {
                    false => 0,
                    true if v.stirs || f.engine.relit() => 1,
                    true => 2,
                };
                (turn, *id)
            })
            .collect();
        order.sort_by_key(|(turn, _)| *turn);
        let (told, swept, mut again) = self.scrolls(f);
        for (_, id) in order {
            again |= self.one(id, f, busy, [told == Some(id), swept.contains(&id)]);
        }
        // Pictures that waited while something moved (or were taken then) are taken once all is still.
        let drawn = self
            .glass
            .values_mut()
            .filter_map(|c| c.around.as_mut())
            .map(|a| (a, true));
        for (a, drawn) in drawn.chain(self.shut.values_mut().map(|a| (a, false))) {
            if !a.busy || moves(f) {
                continue;
            }
            (a.busy, a.due, a.at) = (false, true, f64::NEG_INFINITY);
            again |= drawn;
            self.goes |= drawn;
        }
        self.goes |= !self.scrolling.told.is_empty();
        again
    }

    /// What has scrolled beside which glass: whose turn it is to picture that anew, and under which it went on this frame:
    /// that glass is drawn, and looks at the page behind it (`onScroll` in glass-layer.tsx). Whether a later frame has to look.
    fn scrolls(&mut self, f: &Frame<'_>) -> (Option<Id>, Vec<Id>, bool) {
        let s = &mut self.scrolling;
        let meets = |m: &Lens, by: f64, window: &Rect| {
            let (x, y) = (m.screen[0] - m.cx - by, m.screen[1] - m.cy - by);
            x < window.x + window.w
                && y < window.y + window.h
                && x + m.width + 2.0 * by > window.x
                && y + m.height + 2.0 * by > window.y
        };
        let mut swept = Vec::new();
        if s.due.is_some_and(|due| due <= f.now + 1e-9) {
            let left = AROUND_REST - (f.now - s.at);
            s.due = (left > 1e-3).then_some(f.now + left);
            if s.due.is_none() {
                s.boxes.clear();
                s.told.append(&mut s.beside);
            }
        }
        for (who, window) in &f.engine.scrolls {
            swept.extend(f.engine.views.iter().filter_map(|(id, v)| {
                let m = v.lens.as_ref().filter(|_| v.visible)?;
                meets(m, 0.0, window).then_some(*id)
            }));
            if !s.boxes.contains(who) {
                s.boxes.push(*who);
                for (id, c) in &self.glass {
                    let lens = f.engine.views.get(id).filter(|v| v.visible);
                    let (Some(a), Some(m)) = (&c.around, lens.and_then(|v| v.lens.as_ref())) else {
                        continue;
                    };
                    if !meets(m, a.reach, window) {
                        continue;
                    }
                    if a.size[0] > 0 && !s.beside.contains(id) {
                        s.beside.push(*id);
                        s.told.retain(|o| o != id);
                    }
                }
            }
            s.at = s.last;
            s.due = s.due.or(Some(s.at + AROUND_REST));
        }
        s.last = f.now;
        let (glass, views) = (&self.glass, &f.engine.views);
        s.told.retain(|id| {
            glass.get(id).is_some_and(|c| c.around.is_some())
                && views.get(id).is_some_and(|v| v.visible)
        });
        let turn = (!s.told.is_empty()).then(|| s.told.remove(0));
        let later = s.due.is_some() || !s.told.is_empty();
        (turn, swept, later)
    }

    /// `told`: what surrounds it has changed. `swept`: something has scrolled under it.
    fn one(&mut self, id: Id, f: &Frame<'_>, busy: bool, [told, swept]: [bool; 2]) -> bool {
        let Some(v) = f.engine.views.get(&id) else {
            return false;
        };
        let (Some(m), Some(mut u)) = (&v.lens, f.engine.uniforms(id)) else {
            return false;
        };
        if m.width < 2.0 || m.height < 2.0 {
            self.glass.remove(&id);
            return false;
        }
        let dpr = f.engine.dpr;
        let size = device_size(m, dpr);
        let mut c = match self.glass.remove(&id) {
            Some(c) => c,
            None => Canvas {
                out: self.blank.clone(),
                back: self.blank.clone(),
                front: None,
                around: self.shut.remove(&id),
                sent: Vec::new(),
                hair: 0.0,
                cut: Vec::new(),
                shows: [0; 2],
                rides: 0,
                at: f64::NEG_INFINITY,
                key: [0; 2],
                near: Vec::new(),
                told: v.read,
                pointed: f64::NEG_INFINITY,
                lacks: false,
                taken: None,
                late: false,
                times: 0,
                laid: Laid::default(),
            },
        };
        // Whether a later frame has something to do though nothing moves.
        let mut again = false;
        // (An icon has arrived that the last pictures had to do without: both are taken again.)
        let late = std::mem::take(&mut c.late);
        // Glass is drawn when it moves, its host changes or the light does, and only then looks whether a picture is due.
        let mut was = u;
        if let Ok(sent) = bytemuck::try_from_bytes::<Uniforms>(&c.sent) {
            // (Where its picture of the surroundings was taken says nothing of the glass.)
            was.uAroundBox = sent.uAroundBox;
            (was.uAroundScale, was.uReach) = (sent.uAroundScale, sent.uReach);
        }
        let off = apart(&c.sent, &was);
        c.hair = match (v.stirs, c.hair == 0.0) {
            (true, _) => 0.0,
            (_, true) if off <= HAIR[1] => off.max(HAIR[0]),
            (_, true) => HAIR[0],
            _ => c.hair,
        };
        let other = off > c.hair;
        // (While only what its rim mirrors fades, it is drawn with the picture of the page it has.)
        let looks = swept
            || f.engine.relit()
            || v.stirs
            || other
            || (c.around.as_mut()).is_some_and(|a| {
                a.due |= late;
                late || a.lacks || a.read != v.read
            });
        let asked = looks || told || (c.around.as_ref()).is_some_and(|a| a.since.is_some());
        // (Once that rests each waits for its turn to be told, unless it is drawn for something else before.)
        let turn = !asked && self.scrolling.told.contains(&id);
        let hushed = (turn || self.scrolling.beside.contains(&id)) && !f.scene.live.contains(&id);
        if let Some(a) = c.around.as_mut() {
            a.due |= told;
        }
        let mut stale = false;
        if c.out.size != size {
            c.out = texture(&self.gpu, size, 1);
            stale = true;
        }

        // What it bends.
        // (Pictured as if its box were as large as it is laid out, in whole px, about its middle: not quite where the canvas stands.)
        if m.refraction.is_some() {
            let halved = 1 << m.back_skip(dpr) as u32;
            let sides = size.map(|v| {
                if halved > 1 {
                    v.div_ceil(halved).max(2)
                } else {
                    v
                }
            });
            // (In full size a px of the page is a px of the screen; only the smaller one is fitted to its canvas.)
            let [fx, fy] = if halved > 1 {
                [
                    f64::from(sides[0]) / m.width,
                    f64::from(sides[1]) / m.height,
                ]
            } else {
                [dpr; 2]
            };
            let fits = Matrix([fx, 0.0, 0.0, fy, 0.0, 0.0]);
            let sized = c.back.size != sides || c.times == 0;
            let mut origin = [m.screen[0] - m.cx, m.screen[1] - m.cy];
            let near = v.near_of.clone();
            let own = f.scene.backs.get(&id);
            // (The picture of what surrounds it has waited and is taken on this frame: this one is taken again with it.)
            let due = c.around.as_ref().is_some_and(|a| {
                a.due
                    && !hushed
                    && !(busy && (f.now - a.at < AROUND_WAIT || !asked))
                    && f.now - a.at >= AROUND_EVERY - 1e-9
            });
            // Where only the pointer's light has moved, the page is read again near the pointer alone: there it may
            // have changed something (POINTER_NEAR).
            let at = f.engine.pointing();
            let reach =
                |i: usize, side: f64| (at[i] - m.screen[i]).abs() <= side / 2.0 + NEAR_REACH;
            if f.engine.points() && reach(0, m.width) && reach(1, m.height) {
                c.pointed = f.now;
            }
            if let Ok(sent) = bytemuck::try_from_bytes::<Uniforms>(&c.sent) {
                was.uLightDir = sent.uLightDir;
            }
            let light = f.engine.relit() && !v.stirs;
            let drawn = due
                || swept
                || if light && c.sent == bytemuck::bytes_of(&was) {
                    f.now - c.pointed <= NEAR_AFTER
                } else {
                    other
                };
            let slack = v.make.slack;
            let roomy = slack != [0.0; 2] && own.is_none() && !f.scene.live.contains(&id);
            if roomy {
                let here = Spot {
                    at: origin,
                    // (Without the px to spare on the right, which the glass does not reach.)
                    size: [2.0 * m.cx, m.height],
                    canvas: size,
                    fits: [fx, fy],
                    fill: m.surface,
                };
                let here = Taken::told(&c.taken, here, v.coarse && !drawn);
                let told = v.moves || v.read != c.told;
                let why = [near != c.near, told, drawn];
                origin = Taken::read(&mut c.taken, here, slack, why, f.now, &mut self.turns);
                again = c.taken.is_some_and(|t| t.waits());
            } else {
                c.taken = None;
            }
            c.told = v.read;
            // (By whole px of its picture where that is moved, and not by halves of the page's.)
            let grain = if roomy { 64.0 } else { 2.0 };
            let key = origin.map(|v| (v * grain).round() as i64);
            let live = f.scene.live.contains(&id);
            let every = if live { PAGE_LIVE } else { PAGE_EVERY };
            // (While only its light moves, the original has its page painted every so often.)
            let told =
                !v.untold || v.moves || (drawn || v.stirs) && f.now - c.at >= PAGE_EVERY - 1e-9;
            let moved = sized || key != c.key && told || near != c.near || c.lacks || late;
            let aged = (looks || due || live) && told && f.now - c.at >= every - 1e-9;
            if moved || own.is_some() || aged {
                let skip: Vec<Id> = self
                    .left_out(f, id)
                    .into_iter()
                    .chain(near.iter().copied())
                    // (A lens over a track lies in the track's host, and its own back layer puts the track's glass in by itself.)
                    .chain(v.inside.filter(|_| own.is_some()))
                    .collect();
                let mark = self.book.mark();
                let levels = sides[0].max(sides[1]).ilog2() + 1;
                if sized {
                    c.back = texture(&self.gpu, sides, levels);
                }
                self.seen = Default::default();
                self.lacks = false;
                self.looks = !(drawn || moved || own.is_some());
                // A point of the canvas, seen from the page: where the glass really is for a layer of its own, and as if it
                // were not scaled for the page's picture (glass-layer.tsx measures it at its own size, about its middle).
                let to = fits.then(&if own.is_some() {
                    let [sx, sy] = [m.scale * m.stretched[0], m.scale * m.stretched[1]];
                    let (x, y) = (m.cx - m.screen[0] / sx, m.cy - m.screen[1] / sy);
                    Matrix([1.0 / sx, 0.0, 0.0, 1.0 / sy, x, y])
                } else {
                    Matrix([1.0, 0.0, 0.0, 1.0, -origin[0], -origin[1]])
                });
                let mut layer = Layer::new(c.back.clone(), [0.0; 2]);
                let walk = Walk {
                    f,
                    page: false,
                    skip: &skip,
                    page_to: own.map(|_| to),
                    glass_to: to,
                    along: [0.0; 2],
                    svg: false,
                    beside: [0.0; 2],
                    moved: [0.0; 2],
                };
                let place = Place {
                    matrix: if own.is_some() { fits } else { to },
                    clip: 0.0,
                    opacity: 1.0,
                    room: layer.room(),
                    smooth: false,
                    mixed: false,
                    left: None,
                };
                self.walk(
                    own.map_or(&f.scene.items, |own| own),
                    &walk,
                    place,
                    &mut layer,
                );
                let shows = self.seen.map(|s| s.0);
                // At rest only what the page itself shows counts: glass beside it that goes on moving is no reason to draw this one.
                let new = sized
                    || if drawn || moved || own.is_some() {
                        shows[0] != c.shows[0]
                    } else {
                        shows[1] != c.shows[1]
                    };
                if new {
                    self.flush(&mut layer, true);
                    self.levels(&c.back, levels);
                    c.shows = shows;
                    stale = true;
                } else {
                    self.book.back_to(mark);
                }
                self.looks = false;
                c.late = std::mem::take(&mut self.late);
                // (Glass that answers its page goes on reading it at the same pace, though it may look the same.)
                if new || drawn || moved || v.stirs {
                    (c.at, c.key, c.near, c.lacks) = (f.now, key, near, self.lacks);
                }
            }
        }
        // What rides in it.
        if let Some(items) = f.scene.fronts.get(&id) {
            let sized = c.front.as_ref().is_none_or(|t| t.size != size);
            if sized {
                c.front = Some(texture(&self.gpu, size, 1));
            }
            let Some(front) = c.front.clone() else {
                return false;
            };
            let mark = self.book.mark();
            self.seen = Default::default();
            let to = Matrix([dpr, 0.0, 0.0, dpr, 0.0, 0.0]);
            let mut layer = Layer::new(front, [0.0; 2]);
            let walk = Walk {
                f,
                page: false,
                skip: &[],
                page_to: Some(to),
                glass_to: to,
                along: [0.0; 2],
                svg: false,
                beside: [0.0; 2],
                moved: [0.0; 2],
            };
            let place = Place {
                matrix: to,
                clip: 0.0,
                opacity: 1.0,
                room: layer.room(),
                smooth: false,
                mixed: false,
                left: None,
            };
            self.walk(items, &walk, place, &mut layer);
            if sized || self.seen[0].0 != c.rides {
                c.rides = self.seen[0].0;
                self.flush(&mut layer, true);
                stale = true;
            } else {
                self.book.back_to(mark);
            }
        } else if c.front.take().is_some() {
            stale = true;
        }

        // What its rim mirrors.
        if let Some(reach) = m.around() {
            let (fading, waits) = self.mirror(id, m, reach, &mut c, f, [busy, asked, hushed]);
            stale |= fading;
            again |= waits;
            self.goes |= fading;
            if let Some(a) = &c.around {
                let unit = m.unit;
                let wide = a.size.map(|v| f64::from(v) / AROUND_SCALE / unit);
                u.uAroundBox = small([
                    (a.place[0] - m.left - a.reach) / unit,
                    (a.place[1] - m.top - a.reach) / unit,
                    wide[0],
                    wide[1],
                ]);
                u.uAroundScale = (AROUND_SCALE * unit) as f32;
                u.uReach = (reach / unit) as f32;
            }
        }

        again |= c.late;
        let cut = cut_out(v.cut, m, dpr, size);
        let same = match asked {
            true => c.sent == bytemuck::bytes_of(&u),
            false => apart(&c.sent, &u) <= c.hair,
        };
        if !stale && same && c.cut == cut {
            self.glass.insert(id, c);
            return again;
        }
        c.sent = bytemuck::bytes_of(&u).to_vec();
        c.cut.clone_from(&cut);
        c.times += 1;
        c.laid = Laid::of(m);
        let texel = m.frost_texel(dpr, false);
        let parts = m.parts(!v.near.is_empty(), texel > 0.0);
        let front = c
            .front
            .as_ref()
            .map_or(&self.blank.view, |t| &t.view)
            .clone();
        let beside = c
            .around
            .as_ref()
            .map_or(&self.blank.view, |a| &a.pic.view)
            .clone();
        let mut reads = [c.back.view.clone(), front, beside, self.blank.view.clone()];
        if texel > 0.0 {
            // The frost's own pass (FROST_PASS), into a smaller picture that the glass then reads.
            let [fw, fh] = size.map(|v| (f64::from(v) / texel).ceil() as u32 + 1);
            let frost = self.lend([fw, fh], 1);
            let [tw, th] = frost.size.map(f64::from);
            u.uFrostPass = small([1.0, texel, 1.0 / (texel * tw), 1.0 / (texel * th)]);
            let slot = self.book.slot(bytemuck::bytes_of(&u));
            let draw = Draw::Full(Pipe::Lens(parts), slot, reads.clone(), Some([0, 0, fw, fh]));
            self.book
                .ops
                .push(Op::Pass(frost.view.clone(), true, vec![draw], None));
            u.uFrostPass[0] = 2.0;
            reads[3] = frost.view;
        } else {
            u.uFrostPass = [0.0, 1.0, 0.0, 0.0];
        }
        let slot = self.book.slot(bytemuck::bytes_of(&u));
        let draws = cut
            .iter()
            .map(|room| Draw::Full(Pipe::Lens(parts), slot, reads.clone(), Some(*room)))
            .collect();
        self.book
            .ops
            .push(Op::Pass(c.out.view.clone(), true, draws, None));
        self.glass.insert(id, c);
        again
    }

    /// The hosts that are left out of a glass's pictures of the page: its own, a popup's control and panel both, and
    /// what [`Scene::excepts`] says.
    fn left_out(&self, f: &Frame<'_>, id: Id) -> Vec<Id> {
        let mut out = vec![id];
        for (control, (_, panel)) in &f.engine.popups {
            if *control == id || *panel == id {
                out = vec![*control, *panel];
            }
        }
        out.extend(f.scene.excepts.get(&id).into_iter().flatten());
        out
    }

    /// The picture of what surrounds a glass: taken when it is due, and faded to. Whether the glass has to be drawn for it, and the next frame too.
    fn mirror(
        &mut self,
        id: Id,
        m: &Lens,
        reach: f64,
        c: &mut Canvas,
        f: &Frame<'_>,
        [busy, asked, hushed]: [bool; 3],
    ) -> (bool, bool) {
        let size =
            [m.width, m.height].map(|v| ((v + 2.0 * reach) * AROUND_SCALE).ceil().max(2.0) as u32);
        let live = f.scene.live.contains(&id);
        // (Live glass takes one picture after another, and goes from each to the next in the time between two.)
        let over = if live { FADE.min(AROUND_EVERY) } else { FADE };
        let first = c.around.is_none();
        let a = c.around.get_or_insert_with(|| Around {
            pic: self.blank.clone(),
            was: self.blank.clone(),
            next: self.blank.clone(),
            since: None,
            from: [0.0; 2],
            size: [0; 2],
            reach: 0.0,
            at: f64::NEG_INFINITY,
            place: [m.left, m.top],
            seen: 0,
            lacks: false,
            read: 0,
            fill: m.surface,
            looked: f64::NEG_INFINITY,
            due: true,
            busy: false,
        });
        let levels = size[0].max(size[1]).ilog2() + 1;
        if a.size != size || a.reach != reach || a.lacks {
            a.due = true;
        }
        if let Some(v) = f.engine.views.get(&id).filter(|v| v.read != a.read) {
            (a.read, a.due) = (v.read, true);
        }
        if std::mem::replace(&mut a.fill, m.surface) != m.surface {
            a.due = true;
        }
        let origin = [m.screen[0] - m.cx, m.screen[1] - m.cy - m.lifted];
        let k = AROUND_SCALE;
        let to = Matrix([
            k,
            0.0,
            0.0,
            k,
            k * (reach - origin[0]),
            k * (reach - origin[1]),
        ]);
        let skip = self.left_out(f, id);
        let walk = Walk {
            f,
            page: false,
            skip: &skip,
            page_to: None,
            glass_to: to,
            along: [0.0; 2],
            svg: false,
            beside: [0.0; 2],
            moved: [0.0; 2],
        };
        // Something of the page has changed around it: on the original, its observers say so.
        let blind = !live && f.engine.views.get(&id).is_some_and(|v| v.blind);
        let look = !a.due && !blind && f.now - a.looked >= PAGE_EVERY - 1e-9;
        if look {
            a.looked = f.now;
            let mark = self.book.mark();
            self.seen = Default::default();
            let mut layer = Layer::new(a.pic.clone(), [0.0; 2]);
            let place = Place {
                matrix: to,
                clip: 0.0,
                opacity: 1.0,
                room: layer.room(),
                smooth: false,
                mixed: false,
                left: None,
            };
            self.looks = true;
            self.walk(&f.scene.items, &walk, place, &mut layer);
            self.looks = false;
            self.book.back_to(mark);
            a.due = self.seen[1].0 | 1 != a.seen && a.seen != 0 || live;
        }
        let mut waits = false;
        let mut stale = false;
        let since = f.now - a.at;
        if a.due && !first && hushed {
            // (What surrounds it still changes: whoever says so says when it rests.)
        } else if a.due && !first && busy && !live && (since < AROUND_WAIT || !asked) {
            a.busy = true;
        } else if a.due && !first && since < AROUND_EVERY - 1e-9 {
            waits = true;
        } else if a.due {
            a.due = false;
            if a.since.is_some_and(|s| f.now - s >= over - 1e-9) {
                std::mem::swap(&mut a.pic, &mut a.next);
                a.since = None;
            }
            let same = !first && a.size == size && a.reach == reach;
            let fresh = texture(&self.gpu, size, levels);
            let mut layer = Layer::new(fresh.clone(), [0.0; 2]);
            self.seen = Default::default();
            self.lacks = false;
            let place = Place {
                matrix: to,
                clip: 0.0,
                opacity: 1.0,
                room: layer.room(),
                smooth: false,
                mixed: false,
                left: None,
            };
            self.walk(&f.scene.items, &walk, place, &mut layer);
            self.flush(&mut layer, true);
            self.levels(&fresh, levels);
            a.seen = self.seen[1].0 | 1;
            a.lacks = self.lacks | std::mem::take(&mut self.late);
            a.looked = f.now;
            if same {
                // What the glass read until now is where the fade starts from.
                a.was = std::mem::replace(&mut a.pic, texture(&self.gpu, size, levels));
                a.next = fresh;
                a.since = Some(f.now);
                let wide = size.map(f64::from);
                a.from = [
                    (m.left - a.place[0]) * k / wide[0],
                    (m.top - a.place[1]) * k / wide[1],
                ];
            } else {
                a.pic = fresh;
                a.since = None;
            }
            (a.size, a.reach, a.at, a.place) = (size, reach, f.now, [m.left, m.top]);
            a.busy |= moves(f);
            stale = true;
        }
        if let Some(begun) = a.since {
            stale = true;
            let t = (f.now - begun) / over;
            if t >= 1.0 {
                std::mem::swap(&mut a.pic, &mut a.next);
                a.since = None;
            } else {
                waits = true;
                let share = if live {
                    t
                } else {
                    0.5 - 0.5 * (std::f64::consts::PI * t).cos()
                };
                let told = [small([a.from[0], a.from[1], share, 0.0]), [0.0; 4]];
                let (was, next, pic) = (a.was.view.clone(), a.next.view.clone(), a.pic.clone());
                let to = level(&pic, 0);
                self.step(Tool::Mixed, FORMAT, to, [&was, &next], told);
                // (The glass may have changed its size since, and its next picture wait.)
                self.levels(&pic, pic.texture.mip_level_count());
            }
        }
        (stale, waits)
    }

    /// The canvases of the controls that keep a renderer of their own.
    fn smalls(&mut self, f: &Frame<'_>) -> bool {
        let all: Vec<&Small> = f
            .scene
            .items
            .iter()
            .filter_map(|it| {
                if let Item::Small(s) = it {
                    Some(&**s)
                } else {
                    None
                }
            })
            .collect();
        self.small.truncate(all.len());
        for (i, s) in all.into_iter().enumerate() {
            // (Its canvas has whole px and no more than 2 to a CSS px; what is painted on it keeps to the scale.)
            let size = s.uniforms.uSize.map(|v| v.clamp(1.0, 8192.0) as u32);
            let scale = f.dpr.min(2.0);
            let to = Matrix([scale, 0.0, 0.0, scale, 0.0, 0.0]);
            let mark = self.book.mark();
            self.seen = Default::default();
            let mut sides = [self.blank.view.clone(), self.blank.view.clone()];
            for (side, items) in sides.iter_mut().zip([&s.back, &s.front]) {
                let levels = size[0].max(size[1]).ilog2() + 1;
                let tex = self.lend(size, levels);
                let mut layer = Layer::new(tex.clone(), [0.0; 2]);
                let walk = Walk {
                    f,
                    page: false,
                    skip: &[],
                    page_to: Some(to),
                    glass_to: to,
                    along: [0.0; 2],
                    svg: false,
                    beside: [0.0; 2],
                    moved: [0.0; 2],
                };
                let place = Place {
                    matrix: to,
                    clip: 0.0,
                    opacity: 1.0,
                    room: layer.room(),
                    smooth: false,
                    mixed: false,
                    left: None,
                };
                self.walk(items, &walk, place, &mut layer);
                self.flush(&mut layer, true);
                self.levels(&tex, levels);
                *side = tex.view;
            }
            let mut u = s.uniforms;
            (u.uPage, u.uGrow, u.uAt) = ([0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, 0.0], [0.0; 2]);
            let sum = self.seen[0].0;
            let bytes = bytemuck::bytes_of(&u).to_vec();
            if self
                .small
                .get(i)
                .is_some_and(|(tex, sent, seen)| tex.size == size && *sent == bytes && *seen == sum)
            {
                self.book.back_to(mark);
                continue;
            }
            let out = match self.small.get(i) {
                Some((tex, ..)) if tex.size == size => tex.clone(),
                _ => texture(&self.gpu, size, 1),
            };
            let slot = self.book.slot(&bytes);
            let [back, front] = sides;
            let none = self.blank.view.clone();
            let draw = Draw::Full(Pipe::Knob, slot, [back, front, none.clone(), none], None);
            self.book
                .ops
                .push(Op::Pass(out.view.clone(), true, vec![draw], None));
            if let Some(at) = self.small.get_mut(i) {
                *at = (out, bytes, sum);
            } else {
                self.small.push((out, bytes, sum));
            }
        }
        false
    }

    // ── The list ─────────────────────────────────────────────────────────────

    /// [`View::beside`] of a host that is scaled.
    fn beside(&self, w: &Walk<'_>, id: Id) -> Option<[f64; 2]> {
        let from = if w.moved == [0.0; 2] {
            w.moved
        } else {
            w.beside
        };
        w.f.engine.views.get(&id)?.beside(w.f.grid, from)
    }

    /// Where the canvas of a glass is painted, whose box on the page is `r`: on whole px, counted in the box it is in.
    fn glass_at(&self, r: &Rect, id: Id, m: &Lens, w: &Walk<'_>) -> Rect {
        let [x, y] = w.f.engine.views.get(&id).map_or([0.0; 2], |v| v.slid);
        let r = r.moved(x, y);
        let [x, y] = self.beside(w, id).unwrap_or(w.beside);
        let [along, down] = w.along;
        on_grid(m, &r.moved(x - along, y - down), w.f.grid)
            .moved(along + w.moved[0], down + w.moved[1])
    }

    fn walk(&mut self, items: &[Item], w: &Walk<'_>, place: Place, layer: &mut Layer) {
        if empty(place.room) {
            return;
        }
        let snap = |r: &Rect| w.snapped(r);
        let mut i = 0;
        while i < items.len() {
            let item = &items[i];
            i += 1;
            match item {
                Item::Fill(r, corners, paint) => {
                    let of = snap(r);
                    if let (true, Paint::Flat(color), Some(Item::Line(also, round, width, line))) =
                        (w.page, paint, items.get(i))
                        && also == r
                        && round == corners
                        && *corners != [0.0; 4]
                    {
                        let at = self.note(&[premultiplied(*line, 1.0)]);
                        let more = [border(*width, w.f.grid) as f32, 0.0, 0.0, 0.0];
                        let it = self.shape(
                            6,
                            &of,
                            fitted(&of, *corners),
                            premultiplied(*color, 1.0),
                            more,
                            [at, place.opacity as f32],
                        );
                        self.put(it, &around(&place.matrix, &of), &place, layer, None);
                        i += 1;
                        continue;
                    }
                    // On a canvas, one right on top of another.
                    if let (
                        false,
                        Paint::Flat(under),
                        Some(Item::Fill(on, round, Paint::Flat(over))),
                    ) = (w.page || layer.four.is_some(), paint, items.get(i))
                        && *corners != [0.0; 4]
                        && *round != [0.0; 4]
                        && holds(&of, on)
                    {
                        let at = self.note(&[
                            small([on.x, on.y, on.w, on.h]),
                            small(fitted(on, *round)),
                            premultiplied(*over, 1.0),
                        ]);
                        let corners = fitted(&of, *corners);
                        let cut = canvas_chords(corners, &place.matrix);
                        let it = self.shape(
                            0,
                            &of,
                            corners,
                            premultiplied(*under, 1.0),
                            [cut, at, 0.0, 0.0],
                            [0.0, place.opacity as f32],
                        );
                        self.put(it, &around(&place.matrix, &of), &place, layer, None);
                        i += 1;
                        continue;
                    }
                    // (Where an edge of it is one of the clip it is in, the two smooth that once.)
                    let once = *corners == [0.0; 4] && matches!(paint, Paint::Flat(_));
                    let of = match place.left.filter(|_| once) {
                        Some(left) => past(&of, &left, 2.0 / grown(&place.matrix).max(1e-6)),
                        None => of,
                    };
                    self.fill(&of, *corners, paint, &place, layer, !w.page);
                }
                Item::Line(r, corners, width, color) => {
                    let r = snap(r);
                    let width = if w.page {
                        border(*width, w.f.grid)
                    } else {
                        *width
                    };
                    let skirts = w.page && self.sampled && *corners != [0.0; 4];
                    let more = [width as f32, f32::from(u8::from(skirts)), 0.0, 0.0];
                    let it = self.shape(
                        1,
                        &r,
                        fitted(&r, *corners),
                        premultiplied(*color, place.opacity),
                        more,
                        [0.0; 2],
                    );
                    self.put(it, &around(&place.matrix, &r), &place, layer, None);
                }
                Item::Shadow {
                    of,
                    corners,
                    by,
                    blur,
                    spread,
                    color,
                    inset,
                } if w.page => {
                    // (Under a box that is opaque Chromium leaves the shadow out from a px further in: the box's soft edge lies
                    // on the shadow. Under any other it ends where the box begins, and lets the page through there.)
                    let ground = items[i..]
                        .iter()
                        .find(|next| !matches!(next, Item::Shadow { .. }));
                    let opaque = matches!(ground, Some(Item::Fill(r, _, Paint::Flat(color)))
                        if r == of && color[3] >= 1.0);
                    let of = snap(of);
                    let corners = fitted(&of, *corners);
                    let grow = if *inset { -spread } else { *spread };
                    let cast = Rect::new(of.x + by[0], of.y + by[1], of.w, of.h).grown(grow);
                    if cast.w <= 0.0 || cast.h <= 0.0 {
                        if *inset {
                            self.fill(&of, corners, &Paint::Flat(*color), &place, layer, !w.page);
                        }
                        continue;
                    }
                    let round = fitted(
                        &cast,
                        corners.map(|r| if r > 0.0 { (r + grow).max(0.0) } else { 0.0 }),
                    );
                    let sigma = blur / 2.0;
                    let at = if opaque && !inset {
                        let px = 1.0 / w.f.grid;
                        let out = corners.map(|r| (r - px).max(0.0));
                        self.note(&[rect(&of.grown(-px)), small(out)])
                    } else {
                        self.note(&[rect(&of), small(corners)])
                    };
                    let it = self.shape(
                        if *inset { 3 } else { 2 },
                        &cast,
                        round,
                        premultiplied(*color, place.opacity),
                        [sigma as f32, 0.0, 0.0, 0.0],
                        [at, 0.0],
                    );
                    let seen = if *inset { of } else { cast.grown(3.2 * sigma) };
                    self.put(it, &around(&place.matrix, &seen), &place, layer, None);
                }
                Item::Shadow { .. } => {}
                Item::Picture(id, r) => self.show(*id, &snap(r), None, &place, layer),
                Item::Ink(id, r, color) => self.show(*id, r, Some(*color), &place, layer),
                Item::Stroke {
                    points,
                    width,
                    color,
                } => {
                    let all = [straight(points)];
                    let alone = place.smooth && circular(&all[0]);
                    self.line(&all, *width, *color, alone, &place, layer);
                }
                Item::Drawn {
                    d,
                    at,
                    scale,
                    width,
                    color,
                } => {
                    let by = grown(&place.matrix);
                    let cut = Cut::Drawn(scale * by, width * by);
                    let all: Vec<_> = Path::parse_as(d, cut).placed(*scale, *at).bends().collect();
                    // (One straight line is no path to Skia, but a box with round ends.)
                    let alone = one_line(&all);
                    if let Some(shaft) =
                        boxed(&all, *width).filter(|_| place.mixed && width * by >= 1.0)
                        && let Some(Item::Drawn { color: next, .. }) = items.get(i)
                        && next == color
                        && mixed(&items[i..=i])
                    {
                        self.shaft = Some((shaft, *width));
                        continue;
                    }
                    self.line(&all, *width, *color, alone, &place, layer);
                }
                Item::Glass(id) => {
                    let Some(m) = f_lens(w.f.engine, *id) else {
                        continue;
                    };
                    // (What a layer of one's own puts in by itself is there, whatever its picture of the page leaves out.)
                    if !w.page && w.page_to.is_none() && w.skip.contains(id) {
                        continue;
                    }
                    let Some((tex, times)) = self
                        .glass
                        .get(id)
                        .filter(|c| c.times > 0)
                        .map(|c| (c.out.clone(), c.times))
                    else {
                        let r = w.stands(*id, m, Laid::of(m));
                        self.lacks |= !empty(meet(around(&w.glass_to, &r), place.room));
                        continue;
                    };
                    let mut r = w.stands(*id, m, self.lies(*id, m, w));
                    let mut through = [0.0; 4];
                    let veiled = w.f.engine.carries.get(id).is_some_and(Carry::filters);
                    if w.page {
                        let view = w.f.engine.views.get(id);
                        let by = shifted(&place.matrix, &w.glass_to);
                        let even = m.scale == 1.0 && m.stretched == [1.0; 2];
                        if let Some(b) = view.and_then(|v| v.borne).filter(|_| even) {
                            r = snapped(&r, w.f.grid);
                            let wordless = view.is_some_and(|v| v.wordless && !veiled);
                            (r, through) = borne(&r, &b, w.f.grid, w.f.dpr, wordless);
                        } else if by != [0.0; 2] && even && [w.along, w.moved] == [[0.0; 2]; 2] {
                            // (A canvas in something that was moved stands on the grid from there. What says itself how
                            // it was moved has its place worked out by that: `glass_at`.)
                            let [x, y] = [(r.x, by[0]), (r.y, by[1])].map(|(v, by)| laid(v, by));
                            r = snapped(&Rect::new(x, y, r.w, r.h), w.f.grid).moved(by[0], by[1]);
                        } else {
                            r = self.glass_at(&r, *id, m, w);
                        }
                    }
                    let at = Place {
                        matrix: w.glass_to,
                        ..place
                    };
                    let by = (w.f.engine.views.get(id))
                        .filter(|v| w.page && v.wordless && !veiled && v.borne.is_none())
                        .map(|v| v.carried())
                        .filter(|by| by.x == 0.0 && by.y == 0.0 && by.sx != 1.0)
                        .map_or(0.0, |by| {
                            f64::from(if by.sx > 1.0 { FINER } else { 1.0 }) * w.f.dpr / by.sx
                        });
                    self.canvas_on(
                        &tex,
                        &r,
                        through,
                        &at,
                        layer,
                        Some(u64::from(*id) << 40 | times),
                        [f32::from(u8::from(w.page)), by as f32],
                    );
                }
                Item::Small(s) => {
                    // (Counted from the start of the scene: only its own list has any.)
                    let Some(n) =
                        w.f.scene
                            .items
                            .iter()
                            .filter(|it| matches!(it, Item::Small(_)))
                            .position(|it| std::ptr::eq(it, item))
                    else {
                        continue;
                    };
                    let Some((tex, _, sum)) = self.small.get(n) else {
                        continue;
                    };
                    let (tex, sum) = (tex.clone(), *sum);
                    let matrix = place
                        .matrix
                        .then(&Matrix::about(s.origin, s.scale, [0.0; 2]));
                    self.canvas_on(
                        &tex,
                        &snap(&s.at),
                        [0.0; 4],
                        &Place { matrix, ..place },
                        layer,
                        Some(sum),
                        [0.0; 2],
                    );
                }
                Item::Open(g) => {
                    let end = end_of(items, i, true);
                    self.group(&items[i..end], g, w, place, layer);
                    i = end + 1;
                }
                Item::Close | Item::Leave => {}
                Item::Enter(owner) => {
                    if let Owner::Host(id) = owner {
                        self.owner = (*id, 0);
                    }
                    let out = match owner {
                        Owner::Gone => w.page,
                        Owner::Skip => !w.page && (w.page_to.is_none() || !w.skip.is_empty()),
                        Owner::Host(id) => !w.page && w.skip.contains(id),
                        Owner::Part(_) => false,
                    };
                    // (What is left out may open and close groups, all of them its own.)
                    let end = end_of(items, i, false);
                    if out {
                        i = end + 1;
                    } else if let (true, Owner::Host(id)) = (w.page, owner)
                        && let Some(by) = self.beside(w, *id)
                    {
                        let more = [0, 1].map(|i| (by[i] - w.beside[i]) * w.f.dpr);
                        let place = Place {
                            matrix: Matrix::shift(more[0], more[1]).then(&place.matrix),
                            ..place
                        };
                        self.walk(&items[i..end], &Walk { beside: by, ..*w }, place, layer);
                        i = end + 1;
                    } else if !w.page && matches!(owner, Owner::Host(_)) {
                        // Like its glass, what moves in another host is no change of the page: no observer of the original's
                        // tells the glass beside it (the highlight of a bar that is dragged).
                        let still = self.seen[1];
                        self.walk(&items[i..end], w, place, layer);
                        self.seen[1] = still;
                        i = end + 1;
                    }
                }
                Item::Backdrop {
                    at,
                    corners,
                    blur,
                    saturate,
                    mask,
                } => {
                    let at = snap(at);
                    let whole = Place {
                        matrix: if w.page {
                            cut_to_grid(&place.matrix, &at, w.f.dpr)
                        } else {
                            place.matrix
                        },
                        ..place
                    };
                    self.backdrop(
                        &at,
                        *corners,
                        *blur,
                        if w.page { *saturate } else { 1.0 },
                        mask,
                        w,
                        &whole,
                        layer,
                    );
                }
                Item::Page(smaller) => self.page_in(None, *smaller, w, place, layer),
                Item::Part(id, smaller) => self.page_in(Some(*id), *smaller, w, place, layer),
                Item::Own(own) => {
                    if w.page {
                        self.own(own, w, &place, layer);
                    }
                }
            }
        }
    }

    /// The page in a glass's own back layer, or in a sheet; or one part of it.
    fn page_in(
        &mut self,
        part: Option<Id>,
        smaller: f64,
        w: &Walk<'_>,
        place: Place,
        layer: &mut Layer,
    ) {
        let to = w.page_to.unwrap_or(place.matrix);
        let Some((items, lies)) = part_of(&w.f.scene.items, part) else {
            return;
        };
        let to = to.then(&lies);
        let walk = Walk {
            page_to: None,
            glass_to: to,
            along: [0.0; 2],
            beside: [0.0; 2],
            moved: [0.0; 2],
            svg: false,
            ..*w
        };
        if smaller <= 1.0 {
            return self.walk(
                items,
                &walk,
                Place {
                    matrix: to,
                    ..place
                },
                layer,
            );
        }
        // (As glass-badge.tsx does it: so many times smaller to the last digit, on a canvas of whole px, which is then
        // stretched over all of this one.)
        let room = layer.room();
        let size =
            [room[2] - room[0], room[3] - room[1]].map(|v| (v / smaller).round().max(1.0) as u32);
        let tex = self.lend_exact(size);
        let k = 1.0 / smaller;
        let down = Matrix([k, 0.0, 0.0, k, -room[0] * k, -room[1] * k]);
        let mut less = Layer::new(tex.clone(), [0.0; 2]);
        let matrix = down.then(&to);
        let inner = Place {
            matrix,
            clip: 0.0,
            opacity: 1.0,
            room: less.room(),
            smooth: false,
            mixed: false,
            left: None,
        };
        self.walk(
            items,
            &Walk {
                glass_to: matrix,
                along: [0.0; 2],
                beside: [0.0; 2],
                moved: [0.0; 2],
                svg: false,
                ..walk
            },
            inner,
            &mut less,
        );
        self.flush(&mut less, true);
        self.laid(&tex, room, None, &Group::default(), &place, layer);
    }

    /// Whether an icon is in a picture of the page yet. The original makes an image of each `<svg>` it pictures (`drawSvg` of
    /// dom-snapshot.ts), and another one when its colour or its size in whole px is another: that is there from the next
    /// frame on, and then the glass is read again as if its host had changed.
    fn arrives(&mut self, inside: &[Item], which: u32, lies: &Room, w: &Walk<'_>) -> bool {
        let who = self.owner;
        let to = w.glass_to.0;
        let size =
            [(lies[2] - lies[0]) / to[0], (lies[3] - lies[1]) / to[3]].map(|v| v.round() as i64);
        let color = inside.iter().find_map(|i| match i {
            Item::Ink(_, _, c) | Item::Stroke { color: c, .. } | Item::Drawn { color: c, .. } => {
                Some(*c)
            }
            _ => None,
        });
        let color = color.map_or([0; 4], |c| c.map(|v| (v * 255.0).round() as u8));
        let now = w.f.now;
        let known = self
            .icons
            .get(&who)
            .filter(|i| (i.which, i.size, i.color) == (which, size, color))
            .map(|i| i.since);
        if known.is_some_and(|since| since < now) {
            return true;
        }
        if !self.looks {
            if known.is_none() {
                let icon = Icon {
                    which,
                    size,
                    color,
                    since: now,
                };
                self.icons.insert(who, icon);
            }
            self.late = true;
        }
        false
    }

    /// How the canvas of a glass lies. In a picture for other glass, as it was drawn last: one whose turn comes later in the
    /// same frame has its host where it is now, and its canvas still as large as it was.
    fn lies(&self, id: Id, m: &Lens, w: &Walk<'_>) -> Laid {
        let drawn = self.glass.get(&id).filter(|c| !w.page && c.times > 0);
        drawn.map_or_else(|| Laid::of(m), |c| c.laid)
    }

    fn group(&mut self, inside: &[Item], g: &Group, w: &Walk<'_>, place: Place, layer: &mut Layer) {
        let icon = g.svg.filter(|_| !w.page && w.page_to.is_none());
        if icon.is_some() {
            self.owner.1 += 1;
        }
        if g.sight.hides(w.page, self.began)
            || g.opacity * place.opacity < if w.page { 1e-4 } else { 0.01 }
        {
            return;
        }
        let house = g.housed.filter(|_| !w.page);
        if house.is_some_and(|r| empty(meet(around(&place.matrix, &r), place.room))) {
            return;
        }
        let mut matrix = place.matrix;
        let (moved, drawn);
        let mut w = w;
        if let Some([x, y]) = g.stands.filter(|_| w.page) {
            let Matrix([a, b, c, d, along, down]) = g.matrix;
            let mut inner = *w;
            if [a, b, c, d] == [1.0, 0.0, 0.0, 1.0] {
                // (What is only moved keeps the part of a px by which it is laid out beside whole ones.)
                inner.along = [w.along[0] + along, w.along[1] + down];
            } else {
                let to = w.snapped(&Rect::new(x, y, 0.0, 0.0));
                let by = [to.x - x, to.y - y];
                matrix = matrix.then(&Matrix::shift(by[0], by[1]));
                inner.beside = [w.beside[0] + by[0], w.beside[1] + by[1]];
            }
            moved = inner;
            w = &moved;
        }
        let svg = g.svg.filter(|r| w.page && r.w > 0.0 && r.h > 0.0);
        if let Some(r) = svg {
            let to = w.snapped(&r);
            let [x, y] = [to.w / r.w, to.h / r.h];
            matrix = matrix.then(&Matrix([x, 0.0, 0.0, y, to.x - r.x * x, to.y - r.y * y]));
            drawn = Walk { svg: true, ..*w };
            w = &drawn;
        }
        // (A transform of the `<svg>` itself goes about where its box has been put.)
        let put = w.put(g);
        matrix = matrix.then(&put).then(&g.matrix);
        // What is in such a layer lies on whole px as seen from its corner. (With `layer` its items say where that is.)
        let inner = Walk {
            beside: match (g.corner, g.layer) {
                (Some(_), Some(at)) => at.map(|v| v.round() - v),
                _ => [0, 1]
                    .map(|i| w.beside[i] + put.0[4 + i] - if w.page { g.moved[i] } else { 0.0 }),
            },
            moved: [0, 1].map(|i| w.moved[i] + if w.page { g.moved[i] } else { 0.0 }),
            ..*w
        };
        let w = &inner;
        if undone(&matrix).is_none() {
            return;
        }
        let left = place.left.filter(|_| matrix == place.matrix);
        let mut clipped = Place {
            matrix,
            left,
            ..place
        };
        if g.svg.is_some() {
            clipped.smooth = w.page && smooth(inside);
            clipped.mixed = mixed(inside);
        }
        let mut within = 0.0;
        if let Some((r, corners)) = &g.clip {
            let r = if g.loose { *r } else { w.snapped(r) };
            let before = clipped.clip;
            self.clip(&r, *corners, &mut clipped);
            if w.page && g.loose && clipped.clip != before {
                self.book.numbers[clipped.clip as usize + 1][2] = -1.0;
            }
            if !w.page && *corners != [0.0; 4] && clipped.clip != before {
                let chords = canvas_chords(fitted(&r, *corners), &matrix);
                let at = clipped.clip as usize + 1;
                self.book.numbers[at][2] = -2.0 - chords;
                // (What is masked is painted by itself and clipped there, and the mask laid over that.)
                if !g.mask.is_empty() {
                    self.book.numbers[at][3] = 0.0;
                    within = clipped.clip;
                    clipped.clip = before;
                }
            }
        }
        if let Some(path) = &g.path {
            self.clip_path(path, &mut clipped);
        }
        for (r, paint) in &g.mask {
            self.mask(&w.snapped(r), paint, &mut clipped);
        }
        if let Some(r) = icon {
            let lies = around(&matrix, &r);
            if !empty(meet(lies, clipped.room)) && !self.arrives(inside, g.which, &lies, w) {
                return;
            }
        }
        if empty(clipped.room) {
            return;
        }
        // By how much of a px a layer of the browser's lies beside where it was painted.
        let mut corner = {
            let [x, y] = g.layer.unwrap_or_default();
            Rect::new(x, y, 0.0, 0.0)
        };
        if svg.is_none() {
            corner = w.snapped(&corner);
        }
        let [left, top] = matrix.map([corner.x, corner.y]);
        let beside = if g.layer.is_some() && w.page {
            [left - left.round(), top - top.round()].map(|v| if v.abs() < 1e-3 { 0.0 } else { v })
        } else {
            [0.0; 2]
        };
        // (On a canvas a round clip lets each of a px's four samples through or not, whatever is painted in it how often: as if
        // that were one picture.)
        let round = !w.page
            && layer.four.is_none()
            && matches!(&g.clip, Some((_, corners)) if *corners != [0.0; 4]);
        if !stands_alone(g, w.page) && !round && beside == [0.0; 2] {
            clipped.opacity *= g.opacity;
            if let Some((r, corners, blur)) = &g.backdrop {
                self.backdrop(r, *corners, *blur, 1.0, &[], w, &clipped, layer);
            }
            return self.walk(inside, w, clipped, layer);
        }
        // A layer that turns was painted upright, once.
        let [_, b, c, ..] = matrix.0;
        let upright = (g.layer.is_some() && w.page && b.hypot(c) > 1e-9).then(|| {
            let k = grown(&matrix);
            Matrix([k, 0.0, 0.0, k, -k * corner.x, -k * corner.y])
        });
        let lies = matrix;
        let matrix = upright.unwrap_or_else(|| Matrix::shift(-beside[0], -beside[1]).then(&matrix));
        // Painted by itself, as large as what is in it shows.
        let sigma = if w.page { g.blur * grown(&matrix) } else { 0.0 };
        let bloom = g.bloom.filter(|b| w.page && b[0] > 0.0 && b[1] > 0.0);
        let glow = bloom.map_or(0.0, |b| b[0] * grown(&matrix));
        let spill = (3.0 * (sigma + glow)).ceil() + 1.0;
        let wide = upright.map_or(clipped.room, |_| [-4096.0, -4096.0, 4096.0, 4096.0]);
        let wide = [
            wide[0] - spill,
            wide[1] - spill,
            wide[2] + spill,
            wide[3] + spill,
        ];
        let Some(room) = self
            .extent(inside, &matrix, w)
            .map(|r| meet(r, wide))
            .filter(|r| !empty(*r))
        else {
            return;
        };
        let origin = [(room[0] - spill).floor(), (room[1] - spill).floor()];
        let size = [
            (room[2] + spill).ceil() - origin[0],
            (room[3] + spill).ceil() - origin[1],
        ]
        .map(|v| v.max(1.0) as u32);
        let tex = self.lend(size, 1);
        let mut inner = Layer::new(tex.clone(), origin);
        let at = Place {
            matrix,
            clip: within,
            opacity: if w.page {
                1.0
            } else {
                place.opacity * g.opacity
            },
            room: inner.room(),
            smooth: false,
            mixed: false,
            left: clipped.left.filter(|_| round),
        };
        self.walk(inside, w, at, &mut inner);
        self.flush(&mut inner, true);
        if let Some([_, alpha]) = bloom {
            let middle = [
                (room[0] + room[2]) / 2.0 - origin[0],
                (room[1] + room[3]) / 2.0 - origin[1],
            ];
            let glow = (glow * glow + sigma * sigma).sqrt();
            let (soft, at) = self.soften(tex.clone(), origin, middle, glow, false);
            let [x, y] = [at[0] + beside[0], at[1] + beside[1]];
            let r = Rect::new(x, y, at[2] - at[0], at[3] - at[1]);
            let at = Place {
                matrix: Matrix::ONE,
                ..clipped
            };
            let color = premultiplied([1.0, 1.0, 1.0, alpha * g.opacity], place.opacity);
            let it = self.shape(4, &r, [0.0; 4], color, [0.0, 1.0, 0.0, 0.0], [0.0; 2]);
            self.put(it, &around(&at.matrix, &r), &at, layer, Some(&soft.view));
        }
        let (mut tex, mut covers) = (tex, inner.room());
        if sigma > 0.0 {
            let middle = [
                (room[0] + room[2]) / 2.0 - origin[0],
                (room[1] + room[3]) / 2.0 - origin[1],
            ];
            (tex, covers) = self.soften(tex, origin, middle, sigma, false);
        }
        // What lies behind its box is blurred on its own, and the group put over that: both then go on the page as one.
        if let Some((r, corners, blur)) = g.backdrop.as_ref().filter(|_| w.page) {
            // (Chrome begins that on a whole device px, wherever its box does.)
            let mut at = w.snapped(r);
            let all = around(&matrix, &at);
            let [x, y] = [all[0], all[1]].map(|v| (v + 1e-3).floor() - v);
            // (Where nothing scales it, it ends on one too: it is as large as the box is laid out, and the box may be
            // painted larger than that.)
            let dpr = w.f.dpr;
            if matrix.0[..4] == [dpr, 0.0, 0.0, dpr] {
                (at.w, at.h) = ((r.w * dpr).round() / dpr, (r.h * dpr).round() / dpr);
            }
            let r = at;
            let matrix = Matrix::shift(x, y).then(&matrix);
            let under = Place {
                matrix,
                clip: 0.0,
                opacity: 1.0,
                room: layer.room(),
                smooth: false,
                mixed: false,
                left: None,
            };
            // (Chrome blurs that by the group's own filter as well, and cuts it out by the box afterwards.)
            let blur = blur.hypot(g.blur);
            if let Some((soft, of)) = self.blurred(&r, [blur, 1.0], w, &under, layer) {
                let all = meet(join(covers, around(&matrix, &r)), wide);
                let from = [all[0].floor(), all[1].floor()];
                let size = [all[2].ceil() - from[0], all[3].ceil() - from[1]];
                let both = self.lend(size.map(|v| v.max(1.0) as u32), 1);
                let mut whole = Layer::new(both.clone(), from);
                let at = Place {
                    room: whole.room(),
                    ..under
                };
                let how = Group::default();
                self.lay_behind((&soft, of), (&r, *corners), &[], &how, &at, &mut whole);
                self.laid(&tex, covers, None, &how, &at, &mut whole);
                self.flush(&mut whole, true);
                (tex, covers) = (both, whole.room());
            }
        }
        if let Some(back) = upright.and_then(|m| undone(&m)) {
            let r = Rect::new(
                covers[0],
                covers[1],
                covers[2] - covers[0],
                covers[3] - covers[1],
            );
            let at = Place {
                matrix: lies.then(&back),
                ..clipped
            };
            let color = premultiplied([1.0, 1.0, 1.0, g.opacity], place.opacity);
            let it = self.shape(4, &r, [0.0; 4], color, [0.0; 4], [0.0; 2]);
            self.put(it, &around(&at.matrix, &r), &at, layer, Some(&tex.view));
            return;
        }
        for (i, v) in covers.iter_mut().enumerate() {
            *v += beside[i % 2];
        }
        let how = if w.page { g.clone() } else { Group::default() };
        self.laid(
            &tex,
            covers,
            None,
            &how,
            &Place {
                opacity: if w.page { place.opacity } else { 1.0 },
                ..clipped
            },
            layer,
        );
    }

    /// A picture that covers `room` (device px), put down as a group is.
    fn laid(
        &mut self,
        tex: &Tex,
        room: Room,
        within: Option<Room>,
        g: &Group,
        place: &Place,
        layer: &mut Layer,
    ) {
        let more = [
            (g.opacity * place.opacity) as f32,
            g.brightness as f32,
            g.saturate as f32,
            0.0,
        ];
        let lies = [room[0], room[1], room[2] - room[0], room[3] - room[1]];
        let it = self.shape(7, &Rect::default(), lies, [0.0; 4], more, [0.0; 2]);
        let shows = within.map_or(room, |w| meet(w, room));
        self.put(it, &shows, place, layer, Some(&tex.view));
    }

    fn fill(
        &mut self,
        r: &Rect,
        corners: [f64; 4],
        paint: &Paint,
        place: &Place,
        layer: &mut Layer,
        canvas: bool,
    ) {
        let (kind, color, at, count) = self.stops(paint, r, 1.0);
        let corners = fitted(r, corners);
        let cut = if canvas {
            canvas_chords(corners, &place.matrix)
        } else {
            0.0
        };
        let it = self.shape(
            0,
            r,
            corners,
            color,
            [cut, 0.0, kind, count],
            [at, place.opacity as f32],
        );
        self.put(it, &around(&place.matrix, r), place, layer, None);
    }

    fn show(
        &mut self,
        id: PictureId,
        r: &Rect,
        color: Option<Rgba>,
        place: &Place,
        layer: &mut Layer,
    ) {
        let Some(Some(given)) = self.given.get(id as usize) else {
            return;
        };
        let (view, size, levels) = (
            given.tex.view.clone(),
            given.tex.size.map(f64::from),
            given.levels,
        );
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let k = grown(&place.matrix);
        // (How many of its pixels lie on one of the page's.)
        let lod = (size[0] / (r.w * k)).max(size[1] / (r.h * k)).log2();
        let lod = if lod < 0.02 {
            0.0
        } else {
            lod.min(f64::from(levels - 1))
        };
        for s in &mut self.seen {
            s.add(u64::from(id) + 1);
        }
        let color_ = color.map_or([0.0, 0.0, 0.0, place.opacity as f32], |c| {
            premultiplied(c, place.opacity)
        });
        let it = self.shape(
            4,
            r,
            [0.0; 4],
            color_,
            [lod as f32, f32::from(u8::from(color.is_some())), 0.0, 0.0],
            [0.0; 2],
        );
        self.put(it, &around(&place.matrix, r), place, layer, Some(&view));
    }

    /// A canvas drawn by other code: a glass, or a control's own. `through`: how large the texels of a layer are that it
    /// comes through on its way, and where the first one begins. `hard`: as Chrome's compositor lays one, whose edge is
    /// not smoothed while it stands upright: a px is in it or not. (A droplet that reaches past its canvas shows it.)
    #[allow(clippy::too_many_arguments)]
    fn canvas_on(
        &mut self,
        tex: &Tex,
        r: &Rect,
        through: [f64; 4],
        place: &Place,
        layer: &mut Layer,
        version: Option<u64>,
        [hard, between]: [f32; 2],
    ) {
        let still = self.seen[1];
        let it = self.shape(
            4,
            r,
            through,
            [0.0, 0.0, 0.0, place.opacity as f32],
            [0.0, 0.0, hard, between],
            [0.0; 2],
        );
        let drawn = self.put(it, &around(&place.matrix, r), place, layer, Some(&tex.view));
        if let Some(v) = version.filter(|_| drawn) {
            self.seen[0].add(v);
        }
        self.seen[1] = still;
    }

    #[allow(clippy::too_many_arguments)]
    fn backdrop(
        &mut self,
        r: &Rect,
        corners: [f64; 4],
        blur: f64,
        saturate: f64,
        mask: &[Paint],
        w: &Walk<'_>,
        place: &Place,
        layer: &mut Layer,
    ) {
        if let Some((soft, covers)) = self.blurred(r, [blur, saturate], w, place, layer) {
            let how = Group {
                saturate,
                ..Group::default()
            };
            self.lay_behind((&soft, covers), (r, corners), mask, &how, place, layer);
        }
    }

    /// What has been painted under a box, blurred (and the px it covers); `None` if there is nothing to see of it.
    fn blurred(
        &mut self,
        r: &Rect,
        [blur, saturate]: [f64; 2],
        w: &Walk<'_>,
        place: &Place,
        layer: &mut Layer,
    ) -> Option<(Tex, Room)> {
        let sigma = blur * grown(&place.matrix);
        let all = around(&place.matrix, r);
        let room = meet(all, layer.room());
        if empty(meet(room, place.room)) || sigma <= 0.0 && saturate == 1.0 {
            return None;
        }
        // The part of what has been painted that lies under it, with room around it: the edge mirrored, as Chrome does (repeated in a picture of the page).
        self.flush(layer, false);
        let from = [room[0].floor(), room[1].floor()];
        let size = [room[2].ceil() - from[0], room[3].ceil() - from[1]];
        let pad = (3.0 * sigma).ceil() + 8.0;
        let to = self.lend(size.map(|v| (v + 2.0 * pad) as u32), 1);
        let told = [
            small([
                from[0] - layer.origin[0],
                from[1] - layer.origin[1],
                size[0],
                size[1],
            ]),
            [pad as f32, if w.page { 2.0 } else { 1.0 }, 0.0, 0.0],
        ];
        let (read, none) = (layer.to.view.clone(), self.blank.view.clone());
        self.step(Tool::Padded, FORMAT, to.view.clone(), [&read, &none], told);
        let origin = [from[0] - pad, from[1] - pad];
        let middle = [pad + size[0] / 2.0, pad + size[1] / 2.0];
        Some(self.soften(to, origin, middle, sigma, true))
    }

    /// Puts that down within the box.
    fn lay_behind(
        &mut self,
        (soft, covers): (&Tex, Room),
        (r, corners): (&Rect, [f64; 4]),
        mask: &[Paint],
        how: &Group,
        place: &Place,
        layer: &mut Layer,
    ) {
        let mut at = *place;
        self.clip(r, corners, &mut at);
        for paint in mask {
            self.mask(r, paint, &mut at);
        }
        let all = around(&place.matrix, r);
        self.laid(soft, covers, Some(all), how, &at, layer);
    }

    fn own(&mut self, own: &Rc<dyn Own>, w: &Walk<'_>, place: &Place, layer: &mut Layer) {
        let mut reads = Vec::new();
        for sheet in own.pictures() {
            reads.push(self.sheet(&sheet, w));
        }
        self.flush(layer, false);
        let behind = self.lend_exact(layer.to.size);
        let size = layer.to.size;
        self.book.ops.push(Op::Copy(
            layer.to.texture.clone(),
            behind.texture.clone(),
            size,
        ));
        let matrix = Matrix::shift(-layer.origin[0], -layer.origin[1]).then(&place.matrix);
        self.book.ops.push(Op::Own(
            Rc::clone(own),
            layer.to.view.clone(),
            behind.view,
            matrix,
            size,
            reads,
        ));
    }

    fn sheet(&mut self, sheet: &Rc<Sheet>, w: &Walk<'_>) -> TextureView {
        let key = Rc::as_ptr(sheet) as usize;
        let size = sheet.size.map(|v| v.max(1));
        let count = self.count;
        let held = self
            .sheets
            .get_mut(&key)
            .filter(|k| k.version == sheet.version && k.tex.size == size);
        if let Some(k) = held {
            k.used = count;
            return k.tex.view.clone();
        }
        let levels = size[0].max(size[1]).ilog2() + 1;
        let tex = match self.sheets.get(&key) {
            Some(k) if k.tex.size == size => k.tex.clone(),
            _ => texture(&self.gpu, size, levels),
        };
        let matrix = Matrix([sheet.scale, 0.0, 0.0, sheet.scale, 0.0, 0.0]);
        let mut layer = Layer::new(tex.clone(), [0.0; 2]);
        // (Chrome draws a canvas with four samples a px, and a px that several things cover a part of is then a quarter of
        // the topmost in each. Things that draw into the picture by themselves do not know of them.)
        let by_themselves = |i: &Item| match i {
            Item::Own(_) | Item::Backdrop { .. } => true,
            Item::Open(g) => g.backdrop.is_some(),
            _ => false,
        };
        if !sheet.items.iter().any(by_themselves) {
            layer.four = Some(samples(&self.gpu, size));
        }
        let walk = Walk {
            f: w.f,
            page: false,
            skip: &[],
            page_to: None,
            glass_to: matrix,
            along: [0.0; 2],
            svg: false,
            beside: [0.0; 2],
            moved: [0.0; 2],
        };
        let place = Place {
            matrix,
            clip: 0.0,
            opacity: 1.0,
            room: layer.room(),
            smooth: false,
            mixed: false,
            left: None,
        };
        self.walk(&sheet.items, &walk, place, &mut layer);
        self.flush(&mut layer, true);
        self.levels(&tex, levels);
        let view = tex.view.clone();
        self.sheets.insert(
            key,
            Kept {
                sheet: Rc::clone(sheet),
                version: sheet.version,
                tex,
                used: count,
            },
        );
        view
    }

    /// Where a list shows, in device px.
    fn extent(&self, items: &[Item], matrix: &Matrix, w: &Walk<'_>) -> Option<Room> {
        let mut all = NOWHERE;
        let mut i = 0;
        while i < items.len() {
            let item = &items[i];
            i += 1;
            let here = match item {
                Item::Fill(r, ..)
                | Item::Line(r, ..)
                | Item::Picture(_, r)
                | Item::Ink(_, r, _)
                | Item::Backdrop { at: r, .. } => around(matrix, r),
                Item::Shadow {
                    of,
                    by,
                    blur,
                    spread,
                    inset,
                    ..
                } => {
                    let r = Rect::new(of.x + by[0], of.y + by[1], of.w, of.h)
                        .grown(spread + 1.6 * blur);
                    around(matrix, if *inset { of } else { &r })
                }
                Item::Stroke { points, width, .. } => {
                    let r = points
                        .iter()
                        .fold(NOWHERE, |r, p| join(r, [p[0], p[1], p[0], p[1]]));
                    if empty([r[0] - 1.0, r[1] - 1.0, r[2], r[3]]) {
                        continue;
                    }
                    around(
                        matrix,
                        &Rect::new(r[0], r[1], r[2] - r[0], r[3] - r[1]).grown(width / 2.0),
                    )
                }
                Item::Drawn {
                    d,
                    at,
                    scale,
                    width,
                    ..
                } => {
                    let path = Path::parse(d).placed(*scale, *at);
                    let r = path
                        .runs
                        .iter()
                        .flatten()
                        .fold(NOWHERE, |r, p| join(r, [p[0], p[1], p[0], p[1]]));
                    if empty([r[0] - 1.0, r[1] - 1.0, r[2], r[3]]) {
                        continue;
                    }
                    around(
                        matrix,
                        &Rect::new(r[0], r[1], r[2] - r[0], r[3] - r[1]).grown(width / 2.0),
                    )
                }
                Item::Glass(id) => match f_lens(w.f.engine, *id) {
                    Some(m) => around(&w.glass_to, &w.stands(*id, m, self.lies(*id, m, w))),
                    None => continue,
                },
                Item::Small(s) => around(
                    &matrix.then(&Matrix::about(s.origin, s.scale, [0.0; 2])),
                    &s.at,
                ),
                Item::Open(g) => {
                    let end = end_of(items, i, true);
                    let inner = matrix.then(&w.put(g)).then(&g.matrix);
                    let found = (!g.sight.hides(w.page, self.began))
                        .then_some(&items[i..end])
                        .and_then(|it| self.extent(it, &inner, w));
                    i = end + 1;
                    let Some(mut r) = found else { continue };
                    let spill = if w.page {
                        3.0 * (g.blur + g.bloom.map_or(0.0, |b| b[0])) * grown(&inner)
                    } else {
                        0.0
                    };
                    r = [r[0] - spill, r[1] - spill, r[2] + spill, r[3] + spill];
                    if let Some((c, _)) = &g.clip {
                        r = meet(r, around(&inner, c));
                    }
                    if empty(r) {
                        continue;
                    }
                    r
                }
                Item::Own(_) | Item::Page(_) | Item::Part(..) => [
                    f64::MIN / 4.0,
                    f64::MIN / 4.0,
                    f64::MAX / 4.0,
                    f64::MAX / 4.0,
                ],
                Item::Close | Item::Enter(_) | Item::Leave => continue,
            };
            all = join(all, here);
        }
        (!empty(all)).then_some(all)
    }

    // ── Shapes ───────────────────────────────────────────────────────────────

    fn shape(
        &self,
        kind: u8,
        r: &Rect,
        round: [f64; 4],
        color: [f32; 4],
        more: [f32; 4],
        extra: [f32; 2],
    ) -> Shape {
        Shape {
            turn: [0.0; 4],
            shift: [0.0; 2],
            kind: f32::from(kind),
            clip: 0.0,
            at: rect(r),
            round: small(round),
            color,
            more,
            quad: [0.0; 4],
            extra,
            origin: [0.0; 2],
        }
    }

    /// Writes a shape down that shows within `shows` (device px). False: nothing of it does.
    fn put(
        &mut self,
        mut it: Shape,
        shows: &Room,
        place: &Place,
        layer: &mut Layer,
        picture: Option<&TextureView>,
    ) -> bool {
        // (A px around it for what its smoothed edge covers.)
        let quad = meet(
            [
                shows[0] - 1.0,
                shows[1] - 1.0,
                shows[2] + 1.0,
                shows[3] + 1.0,
            ],
            place.room,
        );
        let Some(back) = undone(&place.matrix).filter(|_| !empty(quad)) else {
            return false;
        };
        let quad = [
            quad[0].floor(),
            quad[1].floor(),
            quad[2].ceil(),
            quad[3].ceil(),
        ];
        let [a, b, c, d, e, f] = back.0;
        it.turn = small([a, b, c, d]);
        it.shift = [e as f32, f as f32];
        it.clip = place.clip;
        let [ox, oy] = layer.origin;
        let [w, h] = layer.to.size.map(f64::from);
        it.quad = small([
            (quad[0] - ox) / w * 2.0 - 1.0,
            1.0 - (quad[1] - oy) / h * 2.0,
            (quad[2] - ox) / w * 2.0 - 1.0,
            1.0 - (quad[3] - oy) / h * 2.0,
        ]);
        it.origin = [ox as f32, oy as f32];
        // What is told apart is what it looks like: where in the book its clip and its stops stand is of no interest.
        let mut told = it;
        (told.clip, told.extra) = (0.0, [0.0, it.extra[1]]);
        for s in &mut self.seen {
            s.take(bytemuck::cast_slice(bytemuck::bytes_of(&told)));
        }
        let n = self.book.shapes.len() as u32;
        self.book.shapes.push(it);
        match (layer.draws.last_mut(), picture) {
            (Some(Draw::Shapes(_, range)), None) if range.end == n => range.end = n + 1,
            (Some(Draw::Shapes(view, range)), Some(p)) if range.end == n && view == p => {
                range.end = n + 1
            }
            (_, p) => layer.draws.push(Draw::Shapes(
                p.unwrap_or(&self.blank.view).clone(),
                n..n + 1,
            )),
        }
        true
    }

    /// Writes numbers down that a shape refers to, and says where they stand.
    fn note(&mut self, all: &[[f32; 4]]) -> f32 {
        let at = self.book.numbers.len();
        self.book.numbers.extend_from_slice(all);
        for s in &mut self.seen {
            s.take(all.as_flattened());
        }
        at as f32
    }

    /// The lines of one path, with round ends and corners, or none at its ends where one is closed: what two of them
    /// cover is covered once.
    fn line(
        &mut self,
        runs: &[Vec<[f64; 4]>],
        width: f64,
        color: Rgba,
        alone: bool,
        place: &Place,
        layer: &mut Layer,
    ) {
        // Where one begins, the way that leads there says so: 1000, or 2000 where it is closed.
        let mut all: Vec<[f32; 4]> = Vec::new();
        for bends in runs {
            let [Some(first), Some(last)] = [bends.first(), bends.last()] else {
                continue;
            };
            let closed = bends.len() > 2 && (first[0] - last[0]).hypot(first[1] - last[1]) < 1e-6;
            let begins = all.len();
            all.extend(bends.iter().map(|b| small(*b)));
            all[begins][2] = if closed { 2000.0 } else { 1000.0 };
        }
        if all.is_empty() {
            return;
        }
        let count = all.len() as f32;
        // One straight way along an axis is a rounded box to Skia (GrStyledShape): beside a path that is smoothed by
        // samples it is drawn with four of them too, each smoothed by the distance.
        let shaft = self.shaft.take();
        let color = premultiplied(color, place.opacity);
        if let Some(r) = boxed(runs, width).filter(|_| place.mixed) {
            let round = [width / 2.0; 4];
            let it = self.shape(0, &r, round, color, [-1.0, 0.0, 0.0, 0.0], [0.0, 1.0]);
            self.put(it, &around(&place.matrix, &r), place, layer, None);
            return;
        }
        if let Some((r, width)) = shaft {
            all.extend([small([r.x, r.y, r.w, r.h]), [width as f32 / 2.0; 4]]);
        }
        let at = self.note(&all);
        let all = runs
            .iter()
            .flatten()
            .fold(NOWHERE, |r, p| join(r, [p[0], p[1], p[0], p[1]]));
        let r = Rect::new(all[0], all[1], all[2] - all[0], all[3] - all[1]).grown(width / 2.0);
        let (r, over) = shaft.map_or((r, 0.0), |(s, _)| {
            let [a, b, c, d] = [&r, &s]
                .map(|r| [r.x, r.y, r.right(), r.bottom()])
                .into_iter()
                .fold(NOWHERE, join);
            (Rect::new(a, b, c - a, d - b), 1.0)
        });
        let turns = match runs {
            [only] if circular(only) => 0.0,
            _ => turns(width, &place.matrix),
        };
        let more = [width as f32, turns, f32::from(u8::from(alone)), count];
        let it = self.shape(5, &r, [0.0; 4], color, more, [at, over]);
        self.put(it, &around(&place.matrix, &r), place, layer, None);
    }

    fn points(&mut self, points: &[[f64; 2]]) -> f32 {
        let all: Vec<[f32; 4]> = points
            .chunks(2)
            .map(|p| {
                small([
                    p[0][0],
                    p[0][1],
                    p.get(1).map_or(0.0, |q| q[0]),
                    p.get(1).map_or(0.0, |q| q[1]),
                ])
            })
            .collect();
        self.note(&all)
    }

    /// A paint for the shader: its kind, its numbers, where its stops stand and how many.
    fn stops(&mut self, paint: &Paint, r: &Rect, by: f64) -> (f32, [f32; 4], f32, f32) {
        let (kind, color, stops) = match paint {
            Paint::Flat(c) => return (0.0, premultiplied(*c, by), 0.0, 0.0),
            Paint::Linear(angle, stops) => {
                let (s, c) = angle.to_radians().sin_cos();
                let long = ((r.w * s).abs() + (r.h * c).abs()).max(1e-6);
                (1.0, [s / long, -c / long, 0.0, 0.0], stops)
            }
            Paint::Radial(at, radii, stops) => (2.0, [at[0], at[1], radii[0], radii[1]], stops),
        };
        if stops.is_empty() {
            return (0.0, [0.0; 4], 0.0, 0.0);
        }
        let all: Vec<[f32; 4]> = stops
            .iter()
            .flat_map(|(t, c)| [[*t as f32, 0.0, 0.0, 0.0], premultiplied(*c, by)])
            .collect();
        (kind, small(color), self.note(&all), stops.len() as f32)
    }

    fn clip(&mut self, r: &Rect, corners: [f64; 4], place: &mut Place) {
        place.left = Some(*r);
        place.room = meet(place.room, around(&place.matrix, r));
        // A box that stands on whole px cuts nothing but what is outside it: the quads end there.
        let [_, b, c, ..] = place.matrix.0;
        let whole = place.room.iter().all(|v| (v - v.round()).abs() < 1e-6);
        if b == 0.0 && c == 0.0 && whole && corners == [0.0; 4] {
            return;
        }
        let Some(back) = undone(&place.matrix) else {
            return;
        };
        let [a, b, c, d, e, f] = back.0;
        let next = place.clip;
        let at = self.note(&[
            small([a, b, c, d]),
            [e as f32, f as f32, 0.0, 0.0],
            rect(r),
            small(fitted(r, corners)),
        ]);
        self.book.numbers[at as usize + 1][3] = next;
        place.clip = at;
    }

    fn mask(&mut self, r: &Rect, paint: &Paint, place: &mut Place) {
        place.room = meet(place.room, around(&place.matrix, r));
        let Some(back) = undone(&place.matrix) else {
            return;
        };
        let (kind, color, stops, count) = self.stops(paint, r, 1.0);
        let [a, b, c, d, e, f] = back.0;
        let next = place.clip;
        let at = self.note(&[
            small([a, b, c, d]),
            [e as f32, f as f32, 2.0, 0.0],
            rect(r),
            color,
            [kind, 0.0, count, 0.0],
        ]);
        self.book.numbers[at as usize + 1][3] = next;
        self.book.numbers[at as usize + 4][1] = stops;
        place.clip = at;
    }

    fn clip_path(&mut self, path: &[[f64; 2]], place: &mut Place) {
        if path.len() < 3 {
            place.room = [0.0; 4];
            return;
        }
        let all = path
            .iter()
            .fold(NOWHERE, |r, p| join(r, [p[0], p[1], p[0], p[1]]));
        let seen = around(
            &place.matrix,
            &Rect::new(all[0], all[1], all[2] - all[0], all[3] - all[1]),
        );
        place.room = meet(
            place.room,
            [
                seen[0].floor(),
                seen[1].floor(),
                seen[2].ceil(),
                seen[3].ceil(),
            ],
        );
        let Some(back) = undone(&place.matrix) else {
            return;
        };
        let points = self.points(path);
        let [a, b, c, d, e, f] = back.0;
        let next = place.clip;
        let at = self.note(&[
            small([a, b, c, d]),
            [e as f32, f as f32, 1.0, 0.0],
            [0.0; 4],
            [0.0; 4],
        ]);
        self.book.numbers[at as usize + 1][3] = next;
        self.book.numbers[at as usize + 2] = [points, path.len() as f32, 0.0, 0.0];
        place.clip = at;
    }

    // ── Steps on whole pictures ──────────────────────────────────────────────

    /// What a layer has to draw so far goes into the book. `all`: even nothing, as the texture has to be cleared.
    fn flush(&mut self, layer: &mut Layer, all: bool) {
        if layer.draws.is_empty() && !(layer.fresh && all) && !layer.fresh {
            return;
        }
        let to = if layer.to.texture.mip_level_count() > 1 {
            level(&layer.to, 0)
        } else {
            layer.to.view.clone()
        };
        self.book.ops.push(Op::Pass(
            to,
            layer.fresh,
            std::mem::take(&mut layer.draws),
            layer.four.clone(),
        ));
        layer.fresh = false;
    }

    fn step(
        &mut self,
        tool: Tool,
        format: TextureFormat,
        to: TextureView,
        [a, b]: [&TextureView; 2],
        told: [[f32; 4]; 2],
    ) {
        let slot = self.book.slot(bytemuck::bytes_of(&told));
        let none = self.blank.view.clone();
        let draw = Draw::Full(
            Pipe::Tool(tool, format),
            slot,
            [a.clone(), b.clone(), none.clone(), none],
            None,
        );
        self.book.ops.push(Op::Pass(to, true, vec![draw], None));
    }

    /// The smaller levels of a picture, from its first.
    fn levels(&mut self, tex: &Tex, levels: u32) {
        let none = self.blank.view.clone();
        let mut from = level(tex, 0);
        for i in 1..levels {
            let to = level(tex, i);
            let size = tex.size.map(|v| (v >> i).max(1) as f32);
            self.step(
                Tool::Halved,
                FORMAT,
                to.clone(),
                [&from, &none],
                [[size[0], size[1], 0.0, 0.0], [0.0; 4]],
            );
            from = to;
        }
    }

    /// A Gaussian blur, and where it then lies (device px). `origin`: where it lies now, `middle`: the middle of what is
    /// in it, in its own px. As Skia does it (FilterResult::rescale): a deviation over 4 px is brought down to 4 by making
    /// the picture smaller about its middle, by halves and then by what is left, or only by `halves` for a backdrop.
    fn soften(
        &mut self,
        from: Tex,
        origin: [f64; 2],
        middle: [f64; 2],
        sigma: f64,
        halves: bool,
    ) -> (Tex, Room) {
        let none = self.blank.view.clone();
        let (mut tex, mut origin, mut middle, mut by) = (from, origin, middle, 1.0f64);
        let mut less = (4.0 / sigma).min(1.0);
        let mut steps = (1.0 / less).log2().ceil() as i32;
        if halves {
            less = 0.5f64.powi(steps);
        } else if steps > 0
            && less * f64::from(1 << (steps - 1)) >= if steps == 1 { 0.999 } else { 0.9 }
        {
            steps -= 1;
        }
        for step in (1..=steps).rev() {
            let s = if step > 1 {
                0.5
            } else {
                less * f64::from(1 << (steps - 1))
            };
            let first = middle.map(|c| (c - c * s).floor());
            let last =
                [0, 1].map(|i| (middle[i] + (f64::from(tex.size[i]) - middle[i]) * s).ceil());
            let to = self.lend_exact([0, 1].map(|i| (last[i] - first[i]).max(1.0) as u32));
            let shift = [0, 1].map(|i| (first[i] - middle[i]) / s + middle[i]);
            let told = [small([1.0 / s, 1.0 / s, shift[0], shift[1]]), [0.0; 4]];
            self.step(
                Tool::Lessened,
                FORMAT,
                to.view.clone(),
                [&tex.view, &none],
                told,
            );
            origin = [0, 1].map(|i| origin[i] + by * shift[i]);
            middle = [0, 1].map(|i| middle[i] - first[i]);
            by /= s;
            tex = to;
        }
        let left = sigma / by;
        if left >= 0.03 {
            for way in [[1.0, 0.0], [0.0, 1.0]] {
                let to = self.lend_exact(tex.size);
                let told = [[way[0], way[1], left as f32, 0.0], [0.0; 4]];
                self.step(
                    Tool::Softened,
                    FORMAT,
                    to.view.clone(),
                    [&tex.view, &none],
                    told,
                );
                tex = to;
            }
        }
        let [x, y] = origin;
        let [w, h] = tex.size.map(|v| f64::from(v) * by);
        (tex, [x, y, x + w, y + h])
    }

    /// A texture for this frame, at least this large: a little more, so that one that grows is not made anew on every frame.
    fn lend(&mut self, size: [u32; 2], levels: u32) -> Tex {
        if levels > 1 {
            return self.lend_as(size, levels);
        }
        self.lend_as(size.map(|v| v.max(1).next_multiple_of(64)), 1)
    }
    fn lend_exact(&mut self, size: [u32; 2]) -> Tex {
        self.lend_as(size.map(|v| v.max(1)), 1)
    }
    fn lend_as(&mut self, size: [u32; 2], levels: u32) -> Tex {
        let tex = match self.spare.get_mut(&(size, levels)).and_then(Vec::pop) {
            Some(s) => s.tex,
            None => texture(&self.gpu, size, levels),
        };
        self.lent.push((tex.clone(), levels));
        tex
    }

    // ── To the GPU ───────────────────────────────────────────────────────────

    fn hand_over(&mut self) {
        let book = std::mem::take(&mut self.book);
        let shapes: &[u8] = if book.shapes.is_empty() {
            &[0; size_of::<Shape>()]
        } else {
            bytemuck::cast_slice(&book.shapes)
        };
        let slots: &[u8] = if book.slots.is_empty() {
            &[0; SLOT]
        } else {
            &book.slots
        };
        let numbers: &[u8] = bytemuck::cast_slice(&book.numbers);
        let storage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let uniform = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let mut ready = Vec::new();
        for ((at, bytes), usage) in self
            .buffers
            .iter_mut()
            .zip([shapes, numbers, slots])
            .zip([storage, storage, uniform])
        {
            // (A slot is bound as large as the largest of them: there is room for that behind the last.)
            let need = (bytes.len() + MOST) as u64;
            if at.as_ref().is_none_or(|b| b.size() < need) {
                *at = Some(self.gpu.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("liquid glass"),
                    size: need.next_power_of_two().max(1 << 16),
                    usage,
                    mapped_at_creation: false,
                }));
            }
            if let Some(b) = at {
                self.queue.write_buffer(b, 0, bytes);
                ready.push(b.clone());
            }
        }
        let [shapes, numbers, slots] = &ready[..] else {
            return;
        };
        let mut enc = self
            .gpu
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("liquid glass"),
            });
        for op in &book.ops {
            match op {
                Op::Pass(to, clear, draws, four) => {
                    let shapes_ = if four.is_some() {
                        Pipe::Four
                    } else {
                        Pipe::Shapes
                    };
                    let binds: Vec<_> = draws
                        .iter()
                        .map(|d| match d {
                            Draw::Shapes(view, _) => (
                                self.tools.pipe(&self.gpu, shapes_),
                                self.tools.bind_shapes(&self.gpu, shapes, numbers, view),
                            ),
                            Draw::Full(pipe, _, views, _) => (
                                self.tools.pipe(&self.gpu, *pipe),
                                self.tools.bind_full(&self.gpu, slots, views),
                            ),
                        })
                        .collect();
                    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("liquid glass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: four.as_ref().unwrap_or(to),
                            depth_slice: None,
                            resolve_target: four.as_ref().map(|_| to),
                            ops: wgpu::Operations {
                                load: if *clear {
                                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                                } else {
                                    wgpu::LoadOp::Load
                                },
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    for (d, (pipe, bind)) in draws.iter().zip(&binds) {
                        pass.set_pipeline(pipe);
                        match d {
                            Draw::Shapes(_, range) => {
                                pass.set_bind_group(0, bind, &[]);
                                pass.draw(0..4, range.clone());
                            }
                            Draw::Full(_, slot, _, room) => {
                                pass.set_bind_group(0, bind, &[*slot]);
                                // Pixels are worked out four at a time, in squares that begin at
                                // even places. A square that the scissor cuts gets wrong slopes
                                // from some software renderers, so whole ones are drawn; the shader
                                // leaves out what was not asked for, which it is told in the instance.
                                let mut start = 0;
                                if let Some([x, y, w, h]) = *room {
                                    let (l, t) = (x & !1, y & !1);
                                    pass.set_scissor_rect(l, t, x - l + w, y - t + h);
                                    start = x | y << 16;
                                }
                                pass.draw(0..3, start..start + 1);
                            }
                        }
                    }
                }
                Op::Copy(from, to, [w, h]) => {
                    let size = wgpu::Extent3d {
                        width: *w,
                        height: *h,
                        depth_or_array_layers: 1,
                    };
                    enc.copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), size);
                }
                Op::Own(own, page, behind, matrix, size, pictures) => own.draw(
                    &self.gpu,
                    &self.queue,
                    &mut enc,
                    page,
                    behind,
                    *matrix,
                    *size,
                    pictures,
                ),
            }
        }
        self.queue.submit([enc.finish()]);
        self.book = book;
        let count = self.count;
        for (tex, levels) in self.lent.drain(..) {
            self.spare
                .entry((tex.size, levels))
                .or_default()
                .push(Spare { tex, used: count });
        }
        self.spare.retain(|_, all| {
            all.retain(|s| count - s.used < IDLE);
            !all.is_empty()
        });
        self.sheets
            .retain(|_, k| count - k.used < IDLE && Rc::strong_count(&k.sheet) > 1);
    }
}

fn f_lens(engine: &Engine, id: Id) -> Option<&Lens> {
    engine.views.get(&id)?.lens.as_ref()
}

fn rect(r: &Rect) -> [f32; 4] {
    small([r.x, r.y, r.w, r.h])
}

/// A border is a whole number of px wide, and never nothing.
fn border(width: f64, grid: f64) -> f64 {
    (width * grid).floor().max(1.0) / grid
}

/// By how much a group has been moved on the page `to`, where that is all that has been done to it.
fn shifted(group: &Matrix, to: &Matrix) -> [f64; 2] {
    let [part, page] = [group.0, to.0];
    if part[..4] == page[..4] && page[0] > 0.0 && page[3] > 0.0 {
        [(part[4] - page[4]) / page[0], (part[5] - page[5]) / page[3]]
    } else {
        [0.0; 2]
    }
}

/// Where a canvas at `v` is laid out in a host that is moved `by` so much. Its `left` and `top` undo that, in 64ths of a
/// px, cut off towards nothing; and since it reaches out of its host they are below that.
fn laid(v: f64, by: f64) -> f64 {
    if by == 0.0 {
        v
    } else {
        ((v - by) * 64.0 - 1e-6).ceil() / 64.0
    }
}

/// Where the canvas of a host lies that is moved and scaled, and the layer it comes through (see `canvas_on`).
fn borne(r: &Rect, b: &Borne, grid: f64, dpr: f64, wordless: bool) -> (Rect, [f64; 4]) {
    if b.to != [0.0; 2] {
        // Laid out a fraction of a px off its host's corner, it is painted from a whole one on, and then scaled.
        let off = |v: f64, by: f64| (laid(v, by) * grid + 0.5 + 1e-6).floor() / grid - (v - by);
        let x = r.x + off(r.x, b.to[0]) * b.by[0];
        let y = r.y + off(r.y, b.to[1]) * b.by[1];
        return (Rect::new(x, y, r.w, r.h), [0.0; 4]);
    }
    // Chrome paints the canvas of a host without text with the rest of it. What is scaled is painted half as large again as the page, so as not to be painted anew at every step, and as
    // large as the page once it is smaller than that.
    if b.by == [1.0; 2] || !wordless {
        return (*r, [0.0; 4]);
    }
    let [x, y] = b.by.map(|k| k / (dpr * if k > 1.0 { 1.5 } else { 1.0 }));
    (*r, [x, y, b.at[0], b.at[1]])
}

/// A box of the layout on whole px: each side by itself, as browsers put it there.
fn snapped(r: &Rect, grid: f64) -> Rect {
    let to = |v: f64| (v * grid + 0.5 + 1e-6).floor() / grid;
    let (x, y) = (to(r.x), to(r.y));
    Rect::new(x, y, to(r.x + r.w) - x, to(r.y + r.h) - y)
}

/// A glass's canvas, whose box on the page is `r`, on whole px. Inside a host that is scaled it is put there before the scale,
/// seen from the host's corner.
fn on_grid(m: &Lens, r: &Rect, grid: f64) -> Rect {
    let [kx, ky] = m.stretched.map(|v| v * m.scale);
    if [kx, ky] == [1.0; 2] {
        return snapped(r, grid);
    }
    let own = Rect::new(m.left, m.top, m.width, m.height);
    let to = snapped(&own, grid);
    Rect::new(
        r.x + (to.x - own.x) * kx,
        r.y + (to.y - own.y) * ky,
        to.w * kx,
        to.h * ky,
    )
}

/// The parts of a canvas that are drawn, in its device px: all of it, one box of it or all but that box (the seam
/// between a control and what it opens, in the page's CSS px).
fn cut_out(
    cut: Option<(crate::popup::Rect, bool)>,
    m: &Lens,
    dpr: f64,
    [w, h]: [u32; 2],
) -> Vec<[u32; 4]> {
    let Some((r, only)) = cut else {
        return vec![[0, 0, w, h]];
    };
    let on = stands(m, Laid::of(m));
    let at = |v: f64, most: u32| ((v * dpr).round().max(0.0) as u32).min(most);
    let (l, t) = (at(r.x - on.x, w), at(r.y - on.y, h));
    let (r_, b) = (at(r.x + r.w - on.x, w), at(r.y + r.h - on.y, h));
    let all = if only {
        vec![[l, t, r_, b]]
    } else {
        vec![[0, 0, w, t], [0, t, l, b], [r_, t, w, b], [0, b, w, h]]
    };
    all.into_iter()
        .filter(|[l, t, r, b]| r > l && b > t)
        .map(|[l, t, r, b]| [l, t, r - l, b - t])
        .collect()
}

fn texture(gpu: &wgpu::Device, [w, h]: [u32; 2], levels: u32) -> Tex {
    let size = [w.max(1), h.max(1)];
    let texture = gpu.create_texture(&wgpu::TextureDescriptor {
        label: Some("liquid glass"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    Tex {
        texture,
        view,
        size,
    }
}

/// Four samples for each px of a picture.
fn samples(gpu: &wgpu::Device, [width, height]: [u32; 2]) -> TextureView {
    gpu.create_texture(&wgpu::TextureDescriptor {
        label: Some("liquid glass"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 4,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
    .create_view(&Default::default())
}

/// One level of a texture.
fn level(tex: &Tex, i: u32) -> TextureView {
    tex.texture.create_view(&wgpu::TextureViewDescriptor {
        base_mip_level: i,
        mip_level_count: Some(1),
        ..Default::default()
    })
}

// ── Pipelines ────────────────────────────────────────────────────────────────

/// The largest set of parameters a shader takes.
const MOST: usize = size_of::<Uniforms>().next_multiple_of(SLOT);

struct Tools {
    smooth: wgpu::Sampler,
    shapes: wgpu::BindGroupLayout,
    full: wgpu::BindGroupLayout,
    made: HashMap<Pipe, wgpu::RenderPipeline>,
    modules: HashMap<&'static str, wgpu::ShaderModule>,
}

impl Tools {
    fn new(gpu: &wgpu::Device) -> Self {
        let smooth = gpu.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("liquid glass"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        };
        let buffer = |ty, dynamic| wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: dynamic,
            min_binding_size: None,
        };
        let picture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let store = buffer(wgpu::BufferBindingType::Storage { read_only: true }, false);
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            gpu.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("liquid glass"),
                entries,
            })
        };
        Self {
            smooth,
            shapes: layout(&[
                entry(0, store),
                entry(1, store),
                entry(2, sampler),
                entry(3, picture),
            ]),
            full: layout(&[
                entry(0, buffer(wgpu::BufferBindingType::Uniform, true)),
                entry(1, sampler),
                entry(2, picture),
                entry(3, picture),
                entry(4, picture),
                entry(5, picture),
            ]),
            made: HashMap::new(),
            modules: HashMap::new(),
        }
    }

    fn bind_shapes(
        &self,
        gpu: &wgpu::Device,
        shapes: &wgpu::Buffer,
        numbers: &wgpu::Buffer,
        view: &TextureView,
    ) -> wgpu::BindGroup {
        gpu.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("liquid glass"),
            layout: &self.shapes,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: shapes.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: numbers.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.smooth),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(view),
                },
            ],
        })
    }

    fn bind_full(
        &self,
        gpu: &wgpu::Device,
        slots: &wgpu::Buffer,
        views: &[TextureView; 4],
    ) -> wgpu::BindGroup {
        let slot = wgpu::BufferBinding {
            buffer: slots,
            offset: 0,
            size: wgpu::BufferSize::new(MOST as u64),
        };
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(slot),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&self.smooth),
            },
        ];
        entries.extend(views.iter().enumerate().map(|(i, v)| wgpu::BindGroupEntry {
            binding: i as u32 + 2,
            resource: wgpu::BindingResource::TextureView(v),
        }));
        gpu.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("liquid glass"),
            layout: &self.full,
            entries: &entries,
        })
    }

    fn pipe(&mut self, gpu: &wgpu::Device, pipe: Pipe) -> wgpu::RenderPipeline {
        if let Some(p) = self.made.get(&pipe) {
            return p.clone();
        }
        let (name, source, entry, format, mixed, binds) = match pipe {
            Pipe::Shapes => (
                "shapes",
                include_str!("shapes.wgsl"),
                "fs",
                FORMAT,
                true,
                &self.shapes,
            ),
            Pipe::Four => (
                "shapes",
                include_str!("shapes.wgsl"),
                "fs_four",
                FORMAT,
                true,
                &self.shapes,
            ),
            Pipe::Lens(_) => (
                "lens",
                include_str!("lens.wgsl"),
                "fs",
                FORMAT,
                false,
                &self.full,
            ),
            Pipe::Knob => (
                "knob",
                include_str!("knob.wgsl"),
                "fs",
                FORMAT,
                false,
                &self.full,
            ),
            Pipe::Tool(tool, format) => (
                "tools",
                include_str!("tools.wgsl"),
                tool.entry(),
                format,
                false,
                &self.full,
            ),
        };
        let module = self
            .modules
            .entry(name)
            .or_insert_with(|| {
                gpu.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(name),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                })
            })
            .clone();
        let constants = if let Pipe::Lens(parts) = pipe {
            parts.constants().to_vec()
        } else {
            Vec::new()
        };
        let layout = gpu.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(name),
            bind_group_layouts: &[Some(binds)],
            immediate_size: 0,
        });
        let made = gpu.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(name),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: if matches!(pipe, Pipe::Shapes | Pipe::Four) {
                    wgpu::PrimitiveTopology::TriangleStrip
                } else {
                    wgpu::PrimitiveTopology::TriangleList
                },
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: if pipe == Pipe::Four { 4 } else { 1 },
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &constants,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: mixed.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        self.made.insert(pipe, made.clone());
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_stand_on_the_grid() {
        let r = Rect::new(160.3, 20.6, 120.5, 79.7);
        assert_eq!(snapped(&r, 1.0), Rect::new(160.0, 21.0, 121.0, 79.0));
        assert_eq!(snapped(&r, 2.0), Rect::new(160.5, 20.5, 120.5, 80.0));
        assert_eq!(border(1.0, 1.5), 1.0 / 1.5);
        assert_eq!(border(0.2, 2.0), 0.5);
    }

    #[test]
    fn a_canvas_in_a_host_that_is_scaled_lies_where_a_browser_has_it() {
        // (A fraction of a px that undoes the host's is cut off at 64ths.)
        assert_eq!((laid(3.3, 0.0), laid(3.0, 0.01)), (3.3, 192.0 / 64.0));
        let r = Rect::new(10.0, 20.0, 81.0, 120.0);
        let by = |k: f64| Borne {
            to: [0.0; 2],
            by: [k; 2],
            at: [26.0, 56.0],
        };
        let small = |k: f64| borne(&r, &by(k), 2.0, 2.0, true);
        assert_eq!(small(1.0), (r, [0.0; 4]));
        assert_eq!(small(1.02), (r, [0.34, 0.34, 26.0, 56.0]));
        assert_eq!(small(0.98), (r, [0.49, 0.49, 26.0, 56.0]));
        // With text in its host it is a layer by itself.
        assert_eq!(borne(&r, &by(1.02), 2.0, 2.0, false), (r, [0.0; 4]));
    }

    #[test]
    fn radii_shrink_together() {
        let r = Rect::new(0.0, 0.0, 100.0, 40.0);
        assert_eq!(fitted(&r, [30.0; 4]), [20.0; 4]);
        assert_eq!(fitted(&r, [10.0, 20.0, 5.0, 0.0]), [10.0, 20.0, 5.0, 0.0]);
        assert_eq!(fitted(&r, [-3.0; 4]), [0.0; 4]);
    }

    #[test]
    fn a_matrix_is_undone() {
        let m = Matrix([1.5, 0.3, -0.2, 0.8, 12.0, -7.0]);
        let back = undone(&m).expect("it can be undone");
        let p = back.map(m.map([3.0, 4.0]));
        assert!((p[0] - 3.0).abs() < 1e-9 && (p[1] - 4.0).abs() < 1e-9);
        assert!(undone(&Matrix([0.0; 6])).is_none());
        assert!(undone(&Matrix([f64::NAN; 6])).is_none());
    }

    #[test]
    fn groups_end_where_they_close() {
        let open = || Item::Open(Box::default());
        let items = [
            open(),
            Item::Close,
            Item::Enter(Owner::Skip),
            Item::Close,
            Item::Leave,
        ];
        assert_eq!(end_of(&items, 0, true), 3);
        assert_eq!(end_of(&items, 2, true), 3);
        assert_eq!(end_of(&items, 3, false), 4);
        // (One that is never closed goes to the end.)
        assert_eq!(end_of(&items[..3], 1, false), 3);
    }

    #[test]
    fn what_is_smoothed_by_samples() {
        use crate::icon::Icon;
        let of = |icon: Icon| {
            let mut scene = Scene::default();
            icon.paint([0.0; 2], 24.0, 2.0, [1.0; 4], &mut scene);
            // (Without the group around it.)
            scene.items[1..scene.items.len() - 1].to_vec()
        };
        // A circle and one straight line; a circle among rays; no circle at all.
        assert!(smooth(&of(Icon::Search)));
        assert!(!smooth(&of(Icon::Sun)) && !smooth(&of(Icon::Plus)));
        assert!(sampled(&of(Icon::Sun)));
        let flat = Item::Line(Rect::new(0.0, 0.0, 9.0, 9.0), [4.0; 4], 1.0, [1.0; 4]);
        assert!(!sampled(&[flat]) && !sampled(&[]));
    }
}
