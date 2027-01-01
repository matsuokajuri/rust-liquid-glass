//! The page leans in towards a point, lets go, and a ripple runs out of it: glass-gather.ts.
//!
//! What arrives on a page nobody pressed (a toast) is met by the page itself: for a third of a
//! second the page around the place it lands is drawn in towards that place, softening in a ring
//! around it; then it lets go, and one crest runs outwards and leaves the page flat again
//! ([`Gather::gather_page`]). A page that waits on something it was asked for leans in for as long as that
//! takes, and its caller keeps the time: [`Gather::lean_page`] is the lean alone, and the ripple only
//! when its caller runs one.
//!
//! There is one field for the page ([`crate::engine::Engine::gather`]), and one run at a time: a second one takes over
//! from where the first had the page. Whoever began a run paints it ([`Gather::paint`]) over the page
//! and under what opens over the page; [`Gather::step`] is called once a frame, by the engine.
//!
//! Ported there from GlimmScope, the page effect of glimm (glimm.dev, MIT, Noman Ijaz), with its
//! numbers. MIT — <https://github.com/bilalgursen/liquid-glass>
//!
//! Not here, because it only spares a browser time and changes no pixel: compiling and picturing ahead in
//! idle moments (`whileIdle`, `warmGather`, `warmLean`, `primeLean`). [`Gather::prepare`] compiles ahead.

use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt as _;

use crate::scene::{Item, Matrix, Own, Rect, Scene};
use crate::spring::unit;

/// The lean and the ripple. `span` is the length the field is measured by, in CSS px (glimm: the
/// shorter side of its box): the lean is strongest 0.45 × span from the point and the field ends
/// `reach` × span from it, where the page is no longer moved. `lean_in` is how long the page leans in,
/// `release` how long it takes to let go, `run` how long the crest takes to reach the end of the
/// field (all seconds). `peek` is where the crest starts, as a share of the reach, and `tight` how
/// narrow it is (its half-width is half the reach over the root of it).
/// How hard the page moves: `pull` is the share of its distance from the point a place is read
/// further out by, at the point itself, and `falloff` the share of the span over which that fades
/// to 1/e; `haze` is the blur of the ring around the point (a toast asks for a wider one of its
/// own, [`Options::haze`]), `crest` and `trough` how far the
/// ripple pushes the page on and pulls it back, `wake` the blur behind the crest and `split` how
/// far apart the colours are read at it (all CSS px on a span of 600 or more, less on a shorter one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers {
    pub span: f64,
    pub reach: f64,
    pub lean_in: f64,
    pub release: f64,
    pub run: f64,
    pub ramp: f64,
    pub ring_in: f64,
    pub peek: f64,
    pub tight: f64,
    pub pull: f64,
    pub falloff: f64,
    pub haze: f64,
    pub crest: f64,
    pub trough: f64,
    pub wake: f64,
    pub split: f64,
}

pub const GATHER: Numbers = Numbers {
    span: 420.0,
    reach: 1.15,
    lean_in: 0.36,
    release: 0.22,
    run: 1.1,
    ramp: 0.14,
    ring_in: 0.12,
    peek: 0.08,
    tight: 28.0,
    pull: 0.16,
    falloff: 0.45,
    haze: 16.0,
    crest: 22.0,
    trough: 8.0,
    wake: 14.0,
    split: 2.0,
};

/// A field with something in it that moves by itself ([`Gather::moving`]) is pictured again this often while
/// the page is held (seconds). A field that is still is pictured once.
const RETAKE: f64 = 0.12;

/// How long after a lean the field keeps its picture, in case another comes (seconds).
pub const REST: f64 = 10.0;

/// The furthest a lean goes: twice the gather's own. Past 1 the page is drawn in harder than a
/// gather draws it (a blow, before it is let go).
const DEEPEST: f64 = 2.0;

/// The page a run is begun on: the time (seconds), its size and how many device px make a CSS px.
/// `still`: `prefers-reduced-motion`, and nothing is begun.
#[derive(Clone, Copy, Debug)]
pub struct Page {
    pub now: f64,
    pub window: [f64; 2],
    pub dpr: f64,
    pub still: bool,
}

/// An element left as it is, live, with the page leaning in around it: what was pressed, when it
/// draws itself. Its box and corner as they are now, and how much smaller it is drawn than it is laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keep {
    pub at: Rect,
    pub radius: f64,
    pub drawn: f64,
}

impl Keep {
    pub const fn new(at: Rect, radius: f64) -> Self {
        Self {
            at,
            radius,
            drawn: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// The length the field is measured by, in CSS px (`None`: [`Numbers::span`]): the page leans most
    /// 0.45 × this from the point, and is left alone past 1.15 × this.
    pub span: Option<f64>,
    /// See [`Keep`]; [`Gather::keep`] says where it has gone since.
    pub keep: Option<Keep>,
    /// How far in from `keep`'s edge the picture of the page fades out, in CSS px (0: it ends at the
    /// edge). For a `keep` that is a box of empty room around the glass: what the glass casts
    /// into that room then fades towards the box's edge, where the picture would cut it off on a line.
    /// Never more than the room: the picture would lie over the glass.
    pub soft: f64,
    /// A line of the page the field does not reach above (CSS px from its top): what runs by
    /// itself up there is left out of the picture, and is not covered by it.
    pub above: f64,
    /// The blur of the ring around the point, in CSS px (`None`: [`Numbers::haze`]).
    pub haze: Option<f64>,
}

/// One run of the field: what [`Gather::gather_page`] and [`Gather::lean_page`] begin. A run that has
/// been taken over or has ended no longer answers to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunId(u64);

/// Where the page is, one frame of it: how far in, how soft the ring around the point is, where
/// the crest is (CSS px from the point) and how strong.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Frame {
    gather: f64,
    haze: f64,
    front: f64,
    ring: f64,
}

#[derive(Clone, Copy, Debug)]
enum Plan {
    /// A gather runs by the clock. How far in the page was when it was let go.
    Gather { top: f64 },
    /// Its caller says. The front is a share of the reach. `fixed`: the picture is not taken again.
    Lean { frame: Frame, fixed: bool },
}

#[derive(Clone, Debug)]
struct Run {
    id: RunId,
    began: f64,
    /// How far in the run before this one had the page.
    from: f64,
    reach: f64,
    plan: Plan,
    gather: f64,
    /// The field on the page, and how large its picture is.
    at: Rect,
    size: [u32; 2],
    window: [f64; 2],
    keep: Option<Keep>,
    soft: f64,
    /// Kept as they are sent: what the field can show is worked out from them.
    pull: f64,
    fades: f64,
    haze: f64,
    picture: u64,
    taken: f64,
    /// How far out of the point this frame shows anything (CSS px).
    far: f64,
    uniforms: FieldUniforms,
}

/// The parameters of the shader, in the order of gather.wgsl's `struct Field`, by their names in the original.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[allow(non_snake_case)]
pub struct FieldUniforms {
    pub uKeep: [f32; 4],
    pub uWave: [f32; 4],
    pub uRes: [f32; 2],
    pub uO: [f32; 2],
    pub uLean: [f32; 2],
    pub uAt: [f32; 2],
    pub uShown: [f32; 2],
    pub uDpr: f32,
    pub uSpan: f32,
    pub uReach: f32,
    pub uScale: f32,
    pub uGather: f32,
    pub uHaze: f32,
    pub uFront: f32,
    pub uWidth: f32,
    pub uRing: f32,
    pub uSplit: f32,
    pub uKeepR: f32,
    pub uKeepSoft: f32,
    pub uPad: [f32; 2],
}

fn f<const N: usize>(v: [f64; N]) -> [f32; N] {
    v.map(|x| x as f32)
}

fn ease(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// A power whose base rounding may have taken a hair under nothing.
fn power(base: f64, to: f64) -> f64 {
    base.max(0.0).powf(to)
}

/// How far from the point a lean can show at all (CSS px): 0 when it shows nowhere, `reach` when
/// that is not known to be less. The picture is drawn only where it moves the page by a fifth of
/// a pixel or more (`shown` in the shader), and without a ripple a place `dist` from the point is
/// moved by `dist × a × e^(−dist / l)` and softened by `b × e^(−2 dist / l)` at most, and not
/// softened at all within 48 px of the point (`a`: the gather times its pull, `b`: the haze in px,
/// `l`: the length the lean fades over). Both fall from `l` on, so past the distance where their
/// sum is under a fifth of a pixel nothing shows, and the GPU is not asked for it.
fn shown_within(a: f64, b: f64, l: f64, reach: f64) -> f64 {
    const SHOWS: f64 = 0.19;
    let most = |dist: f64| dist * a * (-dist / l).exp() + b * ((-2.0 * dist) / l).exp();
    // Nowhere: the pull is strongest `l` from the point, the haze where it begins.
    if (a * l) / std::f64::consts::E + b * (-96.0 / l).exp() < SHOWS {
        return 0.0;
    }
    if most(reach) >= SHOWS {
        return reach;
    }
    let mut lo = l.min(reach);
    if most(lo) < SHOWS {
        return lo;
    }
    let mut hi = reach;
    for _ in 0..24 {
        let mid = f64::midpoint(lo, hi);
        if most(mid) >= SHOWS {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// The one field of the page.
pub struct Gather {
    /// The numbers a gather begins with (its times are read on every frame).
    pub numbers: Numbers,
    /// Something in the page under the field moves by itself right now (an animation that is running): the
    /// picture of it is taken again every [`RETAKE`] seconds. For the caller to say.
    pub moving: bool,
    run: Option<Run>,
    ids: u64,
    pictures: u64,
    /// How many are on the page that may lean it at any moment ([`Gather::hold`]).
    held: u32,
    ended: Option<f64>,
    field: Arc<Mutex<Option<Field>>>,
}

impl Default for Gather {
    fn default() -> Self {
        Self {
            numbers: GATHER,
            moving: false,
            run: None,
            ids: 0,
            pictures: 0,
            held: 0,
            ended: None,
            field: Arc::default(),
        }
    }
}

impl Gather {
    /// Gathers the page towards a point of it (CSS px), then lets it go. One gather at a time: a
    /// second one takes over from the first where the first had the page. `None` when nothing was
    /// started (reduced motion, or too little room).
    pub fn gather_page(&mut self, page: Page, point: [f64; 2], options: Options) -> Option<RunId> {
        self.play(page, point, options, Plan::Gather { top: 1.0 })
    }

    /// The lean alone, for as long as its caller says and as far ([`Gather::lean`]). No ripple follows it
    /// unless its caller runs one ([`Gather::ripple`]). It starts flat, and ends on a scroll or a new size
    /// as a gather does.
    pub fn lean_page(&mut self, page: Page, point: [f64; 2], options: Options) -> Option<RunId> {
        let plan = Plan::Lean {
            frame: Frame::default(),
            fixed: false,
        };
        self.play(page, point, options, plan)
    }

    fn play(
        &mut self,
        page: Page,
        [x, y]: [f64; 2],
        options: Options,
        plan: Plan,
    ) -> Option<RunId> {
        if page.still {
            return None;
        }
        let n = self.numbers;
        let span = options.span.unwrap_or(n.span).max(120.0);
        let reach = span * n.reach;
        // The field: as far as the page is moved, and no further than the page.
        let left = (x - reach).floor().max(0.0);
        let top = (y - reach).floor().max(options.above.ceil()).max(0.0);
        let right = (x + reach).ceil().min(page.window[0]);
        let bottom = (y + reach).ceil().min(page.window[1]);
        let (w, h) = (right - left, bottom - top);
        if !(x.is_finite() && y.is_finite() && reach.is_finite() && w >= 8.0 && h >= 8.0) {
            return None;
        }
        let dpr = page.dpr.clamp(0.1, 2.0);
        // The page takes over from where the last gather had it.
        let from = self.run.take().map_or(0.0, |run| run.gather);
        let scale = (span / 600.0).clamp(0.25, 1.0);
        let haze = options.haze.unwrap_or(n.haze);
        self.ids += 1;
        self.pictures += 1;
        let mut run = Run {
            id: RunId(self.ids),
            began: page.now,
            from,
            reach,
            plan,
            gather: from,
            at: Rect::new(left, top, w, h),
            size: [w, h].map(|v| ((v * dpr).round() as u32).max(1)),
            window: page.window,
            keep: None,
            soft: options.soft.max(0.0),
            pull: n.pull,
            fades: n.falloff * span,
            haze: haze * scale,
            picture: self.pictures,
            taken: page.now,
            far: 0.0,
            uniforms: FieldUniforms {
                uWave: f([haze, n.crest, n.trough, n.wake]),
                uRes: f([w, h]),
                uO: f([x - left, y - top]),
                uLean: f([n.pull, n.falloff]),
                uDpr: dpr as f32,
                uSpan: span as f32,
                uReach: reach as f32,
                uScale: scale as f32,
                uWidth: ((0.5 * reach) / n.tight.sqrt()) as f32,
                uSplit: n.split as f32,
                ..FieldUniforms::zeroed()
            },
        };
        if let Some(keep) = options.keep {
            run.keep_at(keep);
        }
        let id = run.id;
        self.run = Some(run);
        Some(id)
    }

    /// The run `id`, while it is the one on the page.
    fn on(&mut self, id: RunId) -> Option<&mut Run> {
        self.run.as_mut().filter(|run| run.id == id)
    }

    /// Whether this run is still on the page.
    pub fn runs(&self, id: RunId) -> bool {
        self.run.as_ref().is_some_and(|run| run.id == id)
    }

    /// How far in the page is, and how soft the ring around the point is (0 to 1). 1 is as far as
    /// a gather takes the page; up to 2 is further in still.
    pub fn lean(&mut self, id: RunId, gather: f64, haze: f64) {
        if let Some(Plan::Lean { frame, .. }) = self.on(id).map(|run| &mut run.plan) {
            (frame.gather, frame.haze) = (gather.clamp(0.0, DEEPEST), unit(haze));
        }
    }

    /// The crest of the ripple, on its caller's clock: how far out of the point it is, as a share
    /// of the field (0 to 1), and how strong (0: none; 1: a gather's own).
    pub fn ripple(&mut self, id: RunId, along: f64, strength: f64) {
        if let Some(Plan::Lean { frame, .. }) = self.on(id).map(|run| &mut run.plan) {
            (frame.front, frame.ring) = (unit(along), strength.clamp(0.0, DEEPEST));
        }
    }

    /// The picture is not taken again from here on: the page under it is about to change.
    pub fn hold_still(&mut self, id: RunId) {
        if let Some(Plan::Lean { fixed, .. }) = self.on(id).map(|run| &mut run.plan) {
            *fixed = true;
        }
    }

    /// Where what is left as it is has gone since. (Once the picture is fixed it is not followed.)
    pub fn keep(&mut self, id: RunId, keep: Keep) {
        if let Some(run) = self.on(id).filter(|run| !run.fixed()) {
            run.keep_at(keep);
        }
    }

    /// The page is let go at once.
    pub fn end(&mut self, id: RunId) {
        if self.runs(id) {
            self.run = None;
        }
    }

    /// The page has scrolled: the picture is of the page where it was. (Once the picture is fixed the page
    /// under it is changing, and may scroll as it does: its caller ends it.)
    pub fn scrolled(&mut self) {
        if self.run.as_ref().is_some_and(|run| !run.fixed()) {
            self.run = None;
        }
    }

    /// Something that was missing from the picture is there now: it is taken again.
    pub fn take_again(&mut self) {
        if let Some(run) = self.run.as_mut().filter(|run| !run.fixed()) {
            self.pictures += 1;
            run.picture = self.pictures;
        }
    }

    /// Keeps the picture's texture for as long as something that may lean the page is on it, until `hold(false)`.
    pub fn hold(&mut self, on: bool) {
        self.held = if on {
            self.held.saturating_add(1)
        } else {
            self.held.saturating_sub(1)
        };
    }

    /// One frame, at `now` (seconds); true while a run is on the page. `window`: the page's size, and a new one ends the run.
    pub fn step(&mut self, now: f64, window: [f64; 2]) -> bool {
        let n = self.numbers;
        let (moving, pictures) = (self.moving, &mut self.pictures);
        if let Some(run) = &mut self.run
            && (run.window != window || !run.step(now, &n, moving, pictures))
        {
            self.run = None;
        }
        if self.run.is_some() || self.held > 0 {
            self.ended = None;
        } else if now - *self.ended.get_or_insert(now) >= REST {
            // The picture is as large as what a lean covers, and nobody sees it once it has ended.
            if let Some(field) = &mut *self.field.lock().unwrap_or_else(PoisonError::into_inner) {
                field.picture = None;
            }
        }
        self.run.is_some()
    }

    /// The parameters of this frame's draw, where the page shows it (`uAt` and `uShown` are the painter's).
    pub fn uniforms(&self) -> Option<&FieldUniforms> {
        self.run
            .as_ref()
            .filter(|r| r.far > 0.0)
            .map(|r| &r.uniforms)
    }

    /// Where the field lies on the page.
    pub fn field(&self) -> Option<Rect> {
        self.run.as_ref().map(|run| run.at)
    }

    /// Paints the field of this run, over the page and under what opens over the page. What has been painted
    /// before it is what it leans, so this is called on every frame of the run, also where nothing shows yet:
    /// its picture of the page is taken on the first.
    pub fn paint(&self, id: RunId, scene: &mut Scene) {
        let Some(run) = self.run.as_ref().filter(|run| run.id == id) else {
            return;
        };
        scene.items.push(Item::Own(Rc::new(Shown {
            field: Arc::clone(&self.field),
            at: run.at,
            size: run.size,
            picture: run.picture,
            far: run.far,
            uniforms: run.uniforms,
        })));
    }

    /// Compiles what the first run needs, ahead of it. `format`: the page's.
    pub fn prepare(&self, gpu: &wgpu::Device, format: wgpu::TextureFormat) {
        let mut field = self.field.lock().unwrap_or_else(PoisonError::into_inner);
        if !field.as_ref().is_some_and(|x| x.fits(gpu, format)) {
            *field = Some(Field::new(gpu, format));
        }
    }
}

impl Run {
    fn fixed(&self) -> bool {
        matches!(self.plan, Plan::Lean { fixed: true, .. })
    }

    fn keep_at(&mut self, keep: Keep) {
        if self.keep == Some(keep) {
            return;
        }
        self.keep = Some(keep);
        let (r, u) = (keep.at, &mut self.uniforms);
        u.uKeep = f([
            r.x + r.w / 2.0 - self.at.x,
            r.y + r.h / 2.0 - self.at.y,
            r.w / 2.0,
            r.h / 2.0,
        ]);
        u.uKeepR = (r.w / 2.0).min(r.h / 2.0).min(keep.radius) as f32;
        // Its room is as much smaller as it is drawn smaller.
        u.uKeepSoft = (self.soft * keep.drawn) as f32;
    }

    fn step(&mut self, now: f64, n: &Numbers, moving: bool, pictures: &mut u64) -> bool {
        if !self.fixed() && now - self.taken >= RETAKE - 1e-9 {
            self.taken = now;
            if moving {
                *pictures += 1;
                self.picture = *pictures;
            }
        }
        let Some(page) = self.frame(now - self.began, n) else {
            return false;
        };
        self.gather = page.gather;
        // How far out of the point this frame can show anything: all of the field while a ripple runs.
        self.far = if page.ring > 0.0 {
            self.reach
        } else {
            let (a, b) = (page.gather.abs() * self.pull, page.haze.abs() * self.haze);
            shown_within(a, b, self.fades, self.reach)
        };
        if self.far > 0.0 {
            let u = &mut self.uniforms;
            [u.uGather, u.uHaze, u.uFront, u.uRing] =
                f([page.gather, page.haze, page.front, page.ring]);
        }
        true
    }

    /// Where the page is `t` seconds in; `None` when it has finished.
    fn frame(&mut self, t: f64, n: &Numbers) -> Option<Frame> {
        let (from, reach) = (self.from, self.reach);
        let top = match &mut self.plan {
            Plan::Lean { frame, .. } => {
                return Some(Frame {
                    front: frame.front * reach,
                    ..*frame
                });
            }
            Plan::Gather { top } => top,
        };
        if t < n.lean_in {
            let pull = t / n.lean_in;
            *top = from + (1.0 - from) * ease(pull) * pull;
            return Some(Frame {
                gather: *top,
                haze: *top,
                ..Frame::default()
            });
        }
        let since = t - n.lean_in;
        let k = unit(since / n.run);
        if k >= 1.0 {
            return None;
        }
        let gather = *top * (1.0 - since / n.release).max(0.0).powi(2);
        let front = (n.peek + (1.0 - n.peek) * (1.0 - power(1.0 - k, 2.4))) * reach;
        let ring = power(1.0 - k, 1.2) * ease(unit(since / n.ramp)) * ease(unit(since / n.ring_in));
        Some(Frame {
            gather,
            haze: gather,
            front,
            ring,
        })
    }
}

/// What the field is drawn with, made on the first draw.
struct Field {
    gpu: wgpu::Device,
    format: wgpu::TextureFormat,
    smooth: wgpu::Sampler,
    draw: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    /// Which picture of the page is in the texture, and its levels.
    picture: Option<(u64, wgpu::Texture)>,
}

/// One level of the picture.
fn level(texture: &wgpu::Texture, base_mip_level: u32, count: Option<u32>) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        base_mip_level,
        mip_level_count: count,
        ..Default::default()
    })
}

impl Field {
    fn new(gpu: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = gpu.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gather"),
            source: wgpu::ShaderSource::Wgsl(include_str!("gather.wgsl").into()),
        });
        let pipeline = |entry: &str, format, blend| {
            gpu.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("gather"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            gpu: gpu.clone(),
            format,
            smooth: gpu.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            draw: pipeline(
                "fs",
                format,
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            ),
            copy: pipeline("copy", PICTURE, None),
            picture: None,
        }
    }

    fn fits(&self, gpu: &wgpu::Device, format: wgpu::TextureFormat) -> bool {
        self.gpu == *gpu && self.format == format
    }

    /// One pass over `to`, reading `from`.
    fn pass(
        &self,
        on: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        uniforms: &[u8],
        from: &wgpu::TextureView,
        to: &wgpu::TextureView,
        scissor: Option<[u32; 4]>,
    ) {
        let buffer = self
            .gpu
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("gather"),
                contents: uniforms,
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let bind = self.gpu.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gather"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.smooth),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(from),
                },
            ],
        });
        let mut pass = on.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("gather"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: to,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: match scissor {
                        Some(_) => wgpu::LoadOp::Load,
                        None => wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if let Some([x, y, w, h]) = scissor {
            pass.set_scissor_rect(x, y, w, h);
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Takes the picture of the page, and makes every smaller level of it from the one before, each half of it
    /// rounded down, as WebGL's `generateMipmap` has them.
    fn take(
        &mut self,
        on: &mut wgpu::CommandEncoder,
        page: &wgpu::TextureView,
        part: [f64; 4],
        size: [u32; 2],
        picture: u64,
    ) {
        let old = self.picture.take().map(|(_, texture)| texture);
        let fits = |t: &wgpu::Texture| [t.width(), t.height()] == size;
        let texture = old.filter(fits).unwrap_or_else(|| {
            self.gpu.create_texture(&wgpu::TextureDescriptor {
                label: Some("the page, leaning"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: size[0].max(size[1]).ilog2() + 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: PICTURE,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        });
        for i in 0..texture.mip_level_count() {
            let (from, part) = match i.checked_sub(1) {
                None => (page.clone(), part),
                Some(before) => (level(&texture, before, Some(1)), [0.0, 0.0, 1.0, 1.0]),
            };
            let [w, h] = size.map(|v| f64::from((v >> i).max(1)));
            let uniforms = [f(part), f([w, h, 0.0, 0.0])];
            let to = level(&texture, i, Some(1));
            self.pass(
                on,
                &self.copy,
                bytemuck::cast_slice(&uniforms),
                &from,
                &to,
                None,
            );
        }
        self.picture = Some((picture, texture));
    }
}

/// The picture is stored as the original stores its own.
const PICTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// One frame of the field, as it stands in a [`Scene`].
struct Shown {
    field: Arc<Mutex<Option<Field>>>,
    at: Rect,
    size: [u32; 2],
    picture: u64,
    far: f64,
    uniforms: FieldUniforms,
}

impl Own for Shown {
    fn draw(
        &self,
        gpu: &wgpu::Device,
        _queue: &wgpu::Queue,
        pass: &mut wgpu::CommandEncoder,
        page: &wgpu::TextureView,
        behind: &wgpu::TextureView,
        matrix: Matrix,
        size: [u32; 2],
        _pictures: &[wgpu::TextureView],
    ) {
        let mut held = self.field.lock().unwrap_or_else(PoisonError::into_inner);
        let format = page.texture().format();
        if !held.as_ref().is_some_and(|x| x.fits(gpu, format)) {
            *held = Some(Field::new(gpu, format));
        }
        let Some(field) = held.as_mut() else { return };
        // The browser puts a canvas on whole device px.
        let [x0, y0] = matrix.map([self.at.x, self.at.y]).map(f64::round);
        let [x1, y1] = matrix
            .map([self.at.x + self.at.w, self.at.y + self.at.h])
            .map(f64::round);
        let shown = [x1 - x0, y1 - y0];
        if !(shown[0] >= 1.0 && shown[1] >= 1.0) || size.contains(&0) {
            return;
        }
        if field
            .picture
            .as_ref()
            .is_none_or(|(held, _)| *held != self.picture)
        {
            let [w, h] = size.map(f64::from);
            let part = [x0 / w, y0 / h, shown[0] / w, shown[1] / h];
            field.take(pass, behind, part, self.size, self.picture);
        }
        if self.far <= 0.0 {
            return;
        }
        let uniforms = FieldUniforms {
            uAt: f([x0, y0]),
            uShown: f(shown),
            ..self.uniforms
        };
        // Only as far as it shows (a px to spare): past that every pixel would come out empty.
        let u = &self.uniforms;
        let mut scissor = [0; 4];
        for i in 0..2 {
            let (from, side, css) = ([x0, y0][i], shown[i], f64::from(u.uRes[i]));
            let to = side / css;
            let low = ((f64::from(u.uO[i]) - self.far - 1.0) * to)
                .floor()
                .max(0.0)
                + from;
            let high = ((f64::from(u.uO[i]) + self.far + 1.0) * to)
                .ceil()
                .min(side)
                + from;
            let low = low.clamp(0.0, f64::from(size[i])) as u32;
            let high = high.clamp(0.0, f64::from(size[i])) as u32;
            if high <= low {
                return;
            }
            (scissor[i], scissor[i + 2]) = (low, high - low);
        }
        let Some((_, texture)) = &field.picture else {
            return;
        };
        let picture = level(texture, 0, None);
        field.pass(
            pass,
            &field.draw,
            bytemuck::bytes_of(&uniforms),
            &picture,
            page,
            Some(scissor),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Page = Page {
        now: 0.0,
        window: [1200.0, 720.0],
        dpr: 2.0,
        still: false,
    };

    #[test]
    fn a_gather_leans_lets_go_and_ends_by_itself() {
        let mut g = Gather::default();
        let id = g
            .gather_page(PAGE, [600.0, 300.0], Options::default())
            .unwrap();
        assert!(
            g.step(0.0, PAGE.window) && g.uniforms().is_none(),
            "flat at first"
        );
        assert!(g.step(0.35, PAGE.window));
        let u = *g.uniforms().unwrap();
        assert!(u.uGather > 0.9 && u.uRing == 0.0);
        assert!(g.step(0.9, PAGE.window));
        let u = *g.uniforms().unwrap();
        assert!(u.uGather == 0.0 && u.uRing > 0.0 && u.uFront > 0.0);
        assert!(!g.step(1.47, PAGE.window) && !g.runs(id));
    }

    #[test]
    fn a_second_gather_takes_over_where_the_first_had_the_page() {
        let mut g = Gather::default();
        let first = g
            .gather_page(PAGE, [600.0, 300.0], Options::default())
            .unwrap();
        g.step(0.3, PAGE.window);
        let had = g.uniforms().unwrap().uGather;
        let page = Page { now: 0.3, ..PAGE };
        let second = g
            .gather_page(page, [610.0, 300.0], Options::default())
            .unwrap();
        assert!(!g.runs(first) && g.runs(second));
        g.step(0.3, PAGE.window);
        assert_eq!(g.uniforms().unwrap().uGather, had);
    }

    #[test]
    fn a_lean_goes_where_its_caller_says_and_ends_on_a_scroll() {
        let mut g = Gather::default();
        let id = g
            .lean_page(PAGE, [600.0, 300.0], Options::default())
            .unwrap();
        g.lean(id, 5.0, 0.5);
        assert!(g.step(3.0, PAGE.window));
        let u = g.uniforms().unwrap();
        assert_eq!((u.uGather, u.uHaze), (2.0, 0.5));
        g.hold_still(id);
        g.scrolled();
        assert!(g.runs(id), "the page under a fixed picture may scroll");
        g.end(id);
        assert!(!g.runs(id));
        let id = g
            .lean_page(PAGE, [600.0, 300.0], Options::default())
            .unwrap();
        g.scrolled();
        assert!(!g.runs(id));
    }

    #[test]
    fn nothing_begins_without_motion_or_room() {
        let mut g = Gather::default();
        let still = Page {
            still: true,
            ..PAGE
        };
        assert!(
            g.gather_page(still, [600.0, 300.0], Options::default())
                .is_none()
        );
        for point in [[5000.0, 5000.0], [f64::NAN, 300.0]] {
            assert!(
                g.gather_page(PAGE, point, Options::default()).is_none(),
                "{point:?}"
            );
        }
    }

    #[test]
    fn what_cannot_show_is_not_drawn() {
        let reach = GATHER.span * GATHER.reach;
        let l = GATHER.falloff * GATHER.span;
        assert_eq!(shown_within(1e-4, 0.0, l, reach), 0.0);
        assert_eq!(shown_within(0.16, 11.2, l, reach), reach);
        let some = shown_within(0.004, 0.0, l, reach);
        assert!(some > l && some < reach);
    }
}
