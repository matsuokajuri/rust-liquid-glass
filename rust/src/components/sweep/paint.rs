//! How a sweep is drawn: its pictures of the two pages, the wave or the band in a canvas of its own,
//! and the three layers laid over the page. The wave's part is a port of the `WaveRenderer` of
//! glass-wave-renderer.ts (Distortion Waves, MIT, Copyright (c) 2026 Jakub Antalik: the notice is in
//! wave.wgsl), pass by pass, into textures of the same size and format.

use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt as _;

use super::model::{Front, LUMPS, Style, oklab};
use crate::scene::{Matrix, Own, Sheet};

/// Near copy's blur radius, in points.
const NEAR: f64 = 7.0;
/// What a canvas and a texture of WebGL are kept in.
const CANVAS: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DRAWN: wgpu::TextureUsages =
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING);

fn f<const N: usize>(v: [f64; N]) -> [f32; N] {
    v.map(|x| x as f32)
}

fn four([x, y, z]: [f64; 3]) -> [f32; 4] {
    f([x, y, z, 0.0])
}

fn flag(v: bool) -> f32 {
    f32::from(u8::from(v))
}

/// The parameters of the wave, in the order of wave.wgsl's `struct Wave`, by their names in the original.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[allow(non_snake_case)]
pub struct WaveUniforms {
    /// 19 numbers, in the original's order.
    pub uF: [f32; 20],
    pub uPal: [[f32; 4]; 9],
    pub uLumps: [[f32; 4]; LUMPS],
    pub uAhead: [f32; 4],
    pub uBehind: [f32; 4],
    pub uSize: [f32; 2],
    pub uPx: [f32; 2],
    pub uContent: f32,
    pub uRevealed: f32,
    pub uLens: f32,
    pub uSame: f32,
    pub uRound: f32,
    pub uFloor: f32,
    pub uRelease: f32,
    pub uAmplitude: f32,
    pub uLensWidth: f32,
    pub uAberration: f32,
    pub uBlur: f32,
    pub uBlurAhead: f32,
    pub uBlurBehind: f32,
    pub uNear: f32,
    pub uPalCount: f32,
    pub uLead: f32,
    pub uTail: f32,
    pub uStrength: f32,
    pub uRimWidth: f32,
    pub uRimSoftness: f32,
    pub uCorner: f32,
    pub uUneven: f32,
    pub uPulse: f32,
    pub uHairW: f32,
    pub uHairO: f32,
    pub uHairWhite: f32,
    pub uLight: f32,
    pub uPad: f32,
}

/// What a frame of the wave is asked for besides its front (`FrameOptions` of the original, `gain` 1,
/// `floor` 0 and `round` as a sweep has them).
pub(super) struct Asked {
    /// The screen in points, and in the canvas's pixels.
    pub points: [f64; 2],
    pub pixels: [u32; 2],
    /// One screen on both sides of the wave.
    pub same: bool,
    pub light: bool,
    pub release: f64,
}

impl WaveUniforms {
    pub(super) fn of(
        front: &Front,
        style: &Style,
        lumps: [[f64; 3]; LUMPS],
        asked: &Asked,
    ) -> Self {
        let acting = front.energy > 0.0;
        let mut u = Self::zeroed();
        for (to, from) in u.uF.iter_mut().zip([
            front.ox,
            front.oy,
            front.spine,
            front.radius,
            front.squash,
            front.time,
            front.energy,
            front.swell,
            front.width,
            front.height,
            front.gravity,
            front.glow,
            front.clear_radius,
            front.rim,
            front.tilt,
            f64::from(u8::from(front.ring)),
            front.hold,
            f64::from(u8::from(front.launched)),
            front.hair_clear_radius,
        ]) {
            *to = from as f32;
        }
        for (to, from) in u.uPal.iter_mut().zip(&style.palette.colors) {
            *to = four(oklab(*from));
        }
        u.uLumps = lumps.map(four);
        u.uAhead = four(oklab(style.palette.ahead));
        u.uBehind = four(oklab(style.palette.behind));
        u.uSize = f(asked.points);
        u.uPx = asked.pixels.map(|v| v as f32);
        u.uContent = flag(!front.has_cleared);
        u.uRevealed = flag(front.launched);
        u.uLens = flag(acting || front.gravity > 0.0);
        u.uSame = flag(asked.same);
        u.uRound = 1.0;
        u.uRelease = asked.release.max(0.0) as f32;
        u.uAmplitude = style.amplitude as f32;
        u.uLensWidth = style.lens_width as f32;
        u.uAberration = style.aberration as f32;
        u.uBlur = if acting {
            style.blur.max(NEAR) as f32
        } else {
            0.0
        };
        u.uBlurAhead = style.blur_ahead as f32;
        u.uBlurBehind = style.blur_behind as f32;
        u.uNear = NEAR as f32;
        u.uPalCount = style.palette.colors.len().clamp(1, 9) as f32;
        u.uLead = style.lead as f32;
        u.uTail = style.tail as f32;
        u.uStrength = style.strength as f32;
        u.uRimWidth = style.rim_width as f32;
        u.uRimSoftness = style.rim_softness as f32;
        u.uCorner = style.corner_radius as f32;
        u.uUneven = style.rim_unevenness as f32;
        u.uPulse = style.rim_pulse as f32;
        u.uHairW = style.hairline_width as f32;
        u.uHairO = style.hairline_opacity as f32;
        u.uHairWhite = style.hairline_white as f32;
        u.uLight = flag(asked.light);
        u
    }
}

/// The parameters of the particles, in the order of wave.wgsl's `struct Dots`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[allow(non_snake_case)]
pub struct DotUniforms {
    pub uSize: [f32; 2],
    pub uPx: [f32; 2],
    pub uScale: f32,
    pub uPoint: f32,
    pub uLight: f32,
    pub uPad: f32,
}

impl DotUniforms {
    pub(super) fn of(style: &Style, asked: &Asked) -> Self {
        let scale = f64::from(asked.pixels[0]) / asked.points[0];
        Self {
            uSize: f(asked.points),
            uPx: asked.pixels.map(|v| v as f32),
            uScale: scale as f32,
            // Big enough for the largest dot, with a pixel to spare for its edge.
            uPoint: (((style.particle_size + 1.0) * scale).ceil() + 2.0) as f32,
            uLight: flag(asked.light),
            uPad: 0.0,
        }
    }
}

/// The parameters of the band, in the order of band.wgsl's `struct Band`, by their names in the original.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
#[allow(non_snake_case)]
pub struct BandUniforms {
    pub uUnder: [f32; 4],
    pub uC: [[f32; 4]; 4],
    pub uPalA: [f32; 4],
    pub uPalB: [f32; 4],
    pub uPalC: [f32; 4],
    pub uPalD: [f32; 4],
    pub uRes: [f32; 2],
    pub uTravel: [f32; 2],
    pub uOrigin: [f32; 2],
    pub uTime: f32,
    pub uProgress: f32,
    pub uAlpha: f32,
    pub uTight: f32,
    pub uFrom: f32,
    pub uEdge: f32,
    pub uWake: f32,
    pub uLine: f32,
    pub uDots: f32,
    pub uDpr: f32,
    pub uLinger: f32,
    pub uUnderR: f32,
    pub uUnderA: f32,
    pub uDusk: f32,
    pub uTones: f32,
    pub uStops: f32,
    pub uHue: f32,
    pub uBrightness: f32,
    pub uSwell: f32,
    pub uCurve: f32,
    pub uCenter: f32,
    pub uPad: f32,
}

/// The parameters of a layer laid over the page, in the order of page.wgsl's `struct Laid`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
#[allow(non_snake_case)]
struct Laid {
    uFrom: [f32; 4],
    uVeil: [f32; 4],
    uCut: [[f32; 4]; 32],
    uCount: f32,
    uSoft: f32,
    uPad: [f32; 2],
}

/// A picture that runs from nothing to whole, `size` texels, a byte each.
#[derive(Debug, PartialEq)]
pub(super) struct Veil {
    pub id: u64,
    pub size: [u32; 2],
    pub texels: Vec<u8>,
}

/// What shows of the old page.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Cut {
    #[default]
    Whole,
    /// What is inside this polygon of the page, by the even-odd rule.
    To(Vec<[f64; 2]>),
    /// As much as the veil lets through, which lies here on the page.
    Veiled(Rc<Veil>, crate::scene::Rect),
}

/// Where a picture of a page comes from.
#[derive(Clone)]
pub(super) enum Source {
    /// What has been painted under the sweep on this frame.
    Painted,
    /// The one of this place among [`Own::pictures`].
    Sheet(usize),
    View(wgpu::TextureView),
}

/// A picture of a page for the wave to read, taken on the first frame it is asked for.
#[derive(Clone)]
pub(super) struct Screen {
    pub id: u64,
    pub from: Source,
}

/// What the wave's canvas is made with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Canvas {
    pub pixels: [u32; 2],
    /// How many points wide the screen is, and how far the far copies are blurred, in points.
    pub wide: f64,
    pub blur: f64,
    pub mirror: [bool; 2],
}

pub(super) enum Drawn {
    Nothing,
    Wave(Box<WaveUniforms>, DotUniforms, Vec<[f32; 3]>),
    Band(Box<BandUniforms>),
}

/// One frame of a sweep.
pub(super) struct Shown {
    pub kit: Shared,
    /// The page in CSS px.
    pub window: [f64; 2],
    /// The old page's picture, while it lies over the new one, and what shows of it.
    pub old: Option<(u64, Cut)>,
    pub lean: Option<Rc<dyn Own>>,
    pub canvas: Canvas,
    /// Ahead of the wave and behind it.
    pub screens: [Option<Screen>; 2],
    pub drawn: Drawn,
    pub sheets: Vec<Rc<Sheet>>,
}

pub(super) type Shared = Arc<Mutex<Option<Kit>>>;

struct Taken {
    id: u64,
    sharp: wgpu::Texture,
    near: wgpu::Texture,
    far: wgpu::Texture,
}

/// What a sweep is drawn with, made on the first draw.
pub(super) struct Kit {
    gpu: wgpu::Device,
    format: wgpu::TextureFormat,
    smoothly: wgpu::Sampler,
    copy: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    wave: wgpu::RenderPipeline,
    dots: wgpu::RenderPipeline,
    band: wgpu::RenderPipeline,
    lay: wgpu::RenderPipeline,
    blank: wgpu::TextureView,
    veil: Option<(u64, wgpu::TextureView)>,
    old: Option<(u64, wgpu::Texture)>,
    lean: Option<wgpu::Texture>,
    canvas: Option<wgpu::Texture>,
    screens: [Option<Taken>; 2],
}

/// One level of a texture, or all of them.
fn level(texture: &wgpu::Texture, base_mip_level: u32, count: Option<u32>) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        base_mip_level,
        mip_level_count: count,
        ..Default::default()
    })
}

fn all(texture: &wgpu::Texture) -> wgpu::TextureView {
    level(texture, 0, None)
}

fn sized(texture: &wgpu::Texture, [w, h]: [u32; 2]) -> bool {
    texture.width() == w && texture.height() == h
}

impl Kit {
    pub(super) fn new(gpu: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = |label, code: &str| {
            gpu.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(code.into()),
            })
        };
        let wave = module("sweep, wave", include_str!("wave.wgsl"));
        let band = module("sweep, band", include_str!("band.wgsl"));
        let page = module("sweep, page", include_str!("page.wgsl"));
        let pipeline =
            |module: &wgpu::ShaderModule, [vertex, fragment]: [&str; 2], format, over| {
                let specks = fragment == "speck";
                gpu.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(fragment),
                    layout: None,
                    vertex: wgpu::VertexState {
                        module,
                        entry_point: Some(vertex),
                        compilation_options: Default::default(),
                        buffers: if specks {
                            &[Some(wgpu::VertexBufferLayout {
                                array_stride: 12,
                                step_mode: wgpu::VertexStepMode::Instance,
                                attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                            })]
                        } else {
                            &[]
                        },
                    },
                    fragment: Some(wgpu::FragmentState {
                        module,
                        entry_point: Some(fragment),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: over,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleStrip,
                        ..Default::default()
                    },
                    depth_stencil: None,
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        let blank = gpu.create_texture(&wgpu::TextureDescriptor {
            label: Some("sweep, blank"),
            size: wgpu::Extent3d::default(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: CANVAS,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        Self {
            gpu: gpu.clone(),
            format,
            smoothly: gpu.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            copy: pipeline(&wave, ["vs", "copy"], CANVAS, None),
            blur: pipeline(&wave, ["vs", "blur"], CANVAS, None),
            wave: pipeline(&wave, ["vs", "wave"], CANVAS, None),
            dots: pipeline(&wave, ["dots", "speck"], CANVAS, over),
            band: pipeline(&band, ["vs", "band"], CANVAS, None),
            lay: pipeline(&page, ["vs", "laid"], format, over),
            blank: all(&blank),
            veil: None,
            old: None,
            lean: None,
            canvas: None,
            screens: [None, None],
        }
    }

    pub(super) fn fits(&self, gpu: &wgpu::Device, format: wgpu::TextureFormat) -> bool {
        self.gpu == *gpu && self.format == format
    }

    /// The canvas of the wave or the band as it was last drawn, and the pictures it read: the screen ahead of the
    /// wave and the one behind it, each sharp, and its near and far blurred copies.
    pub(super) fn seen(&self) -> (Option<wgpu::Texture>, Vec<[wgpu::Texture; 3]>) {
        let screens = self.screens.iter().flatten();
        let three = |it: &Taken| [it.sharp.clone(), it.near.clone(), it.far.clone()];
        (self.canvas.clone(), screens.map(three).collect())
    }

    /// What a turn is drawn with is as large as the screen, several times over. Nobody sees it once the page has turned.
    pub(super) fn let_go(&mut self) {
        (self.old, self.lean, self.canvas, self.veil) = (None, None, None, None);
        self.screens = [None, None];
    }

    fn texture(
        &self,
        [width, height]: [u32; 2],
        format: wgpu::TextureFormat,
        mips: bool,
    ) -> wgpu::Texture {
        self.gpu.create_texture(&wgpu::TextureDescriptor {
            label: Some("sweep"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: if mips {
                width.max(height).max(1).ilog2() + 1
            } else {
                1
            },
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: DRAWN | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    /// One pass over `to`, which is emptied first unless it is drawn over.
    #[allow(clippy::too_many_arguments)]
    fn pass(
        &self,
        on: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        uniforms: &[u8],
        reads: &[&wgpu::TextureView],
        to: &wgpu::TextureView,
        over: bool,
        specks: Option<&[[f32; 3]]>,
    ) {
        let buffer = |contents, usage| {
            self.gpu
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("sweep"),
                    contents,
                    usage,
                })
        };
        let uniforms = buffer(uniforms, wgpu::BufferUsages::UNIFORM);
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: uniforms.as_entire_binding(),
        }];
        if !reads.is_empty() {
            entries.push(wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&self.smoothly),
            });
        }
        for (i, view) in (2..).zip(reads) {
            entries.push(wgpu::BindGroupEntry {
                binding: i,
                resource: wgpu::BindingResource::TextureView(view),
            });
        }
        let bind = self.gpu.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sweep"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let specks = specks.map(|dots| {
            (
                buffer(bytemuck::cast_slice(dots), wgpu::BufferUsages::VERTEX),
                dots.len() as u32,
            )
        });
        let mut pass = on.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sweep"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: to,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if over {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        let many = specks.map_or(1, |(dots, many)| {
            pass.set_vertex_buffer(0, dots.slice(..));
            many
        });
        pass.draw(0..4, 0..many);
    }

    /// `part`: what of `from` is read, from its top left, 0 to 1; turned over where a side is negative.
    fn copied(
        &self,
        on: &mut wgpu::CommandEncoder,
        from: &wgpu::TextureView,
        part: [f64; 4],
        lod: f64,
        to: &wgpu::TextureView,
    ) {
        let uniforms = [f(part), f([lod, 0.0, 0.0, 0.0])];
        self.pass(
            on,
            &self.copy,
            bytemuck::cast_slice(&uniforms),
            &[from],
            to,
            false,
            None,
        );
    }

    /// A blurred copy: downsampled so the kernel stays short, then blurred along x and y. `sigma` in points.
    fn blurred(
        &self,
        on: &mut wgpu::CommandEncoder,
        sharp: &wgpu::Texture,
        wide: f64,
        sigma: f64,
    ) -> wgpu::Texture {
        let [w, h] = [sharp.width(), sharp.height()].map(f64::from);
        let sigma = sigma * w / wide;
        let smaller = (sigma / 5.0).round().max(1.0);
        let size = [w, h].map(|v| (v / smaller).round().max(1.0));
        let pixels = size.map(|v| v as u32);
        let (small, scratch) = (
            self.texture(pixels, CANVAS, false),
            self.texture(pixels, CANVAS, false),
        );
        let (one, other) = (all(&small), all(&scratch));
        self.copied(on, &all(sharp), [0.0, 0.0, 1.0, 1.0], smaller.log2(), &one);
        let sigma = (sigma / smaller).max(0.01);
        for (from, step, to) in [
            (&one, [1.0 / size[0], 0.0], &other),
            (&other, [0.0, 1.0 / size[1]], &one),
        ] {
            let uniforms = f([step[0], step[1], sigma, 0.0]);
            self.pass(
                on,
                &self.blur,
                bytemuck::bytes_of(&uniforms),
                &[from],
                to,
                false,
                None,
            );
        }
        small
    }

    /// Takes a picture of a page with its blurred copies (`setScreen` of the original, and `take` of glass-sweep.ts before it).
    fn taken(
        &self,
        on: &mut wgpu::CommandEncoder,
        id: u64,
        from: &wgpu::TextureView,
        part: [f64; 4],
        canvas: &Canvas,
    ) -> Taken {
        let sharp = self.texture(canvas.pixels, CANVAS, true);
        let [mut x, mut y, mut w, mut h] = part;
        if canvas.mirror[0] {
            (x, w) = (x + w, -w);
        }
        if canvas.mirror[1] {
            (y, h) = (y + h, -h);
        }
        self.copied(on, from, [x, y, w, h], 0.0, &level(&sharp, 0, Some(1)));
        for i in 1..sharp.mip_level_count() {
            let before = level(&sharp, i - 1, Some(1));
            self.copied(
                on,
                &before,
                [0.0, 0.0, 1.0, 1.0],
                0.0,
                &level(&sharp, i, Some(1)),
            );
        }
        let near = self.blurred(on, &sharp, canvas.wide, NEAR);
        let far = self.blurred(on, &sharp, canvas.wide, canvas.blur.max(NEAR));
        Taken {
            id,
            sharp,
            near,
            far,
        }
    }

    /// Lays a picture over the page. `at`: its box there, in device px.
    fn laid(
        &self,
        on: &mut wgpu::CommandEncoder,
        picture: &wgpu::TextureView,
        at: [f64; 4],
        cut: &Cut,
        matrix: Matrix,
        to: &wgpu::TextureView,
    ) {
        let [x, y, w, h] = at;
        let mut laid = Laid {
            uFrom: f([-x / w, -y / h, 1.0 / w, 1.0 / h]),
            ..Laid::zeroed()
        };
        let mut veil = &self.blank;
        match cut {
            Cut::Whole => {}
            Cut::To(points) => {
                for (i, point) in points.iter().take(64).enumerate() {
                    let [x, y] = f(matrix.map(*point));
                    laid.uCut[i / 2][i % 2 * 2] = x;
                    laid.uCut[i / 2][i % 2 * 2 + 1] = y;
                }
                laid.uCount = points.len().min(64) as f32;
            }
            Cut::Veiled(_, at) => {
                laid.uSoft = 1.0;
                laid.uVeil = f(placed(matrix, [at.x, at.y, at.w, at.h]));
                if let Some((_, view)) = &self.veil {
                    veil = view;
                }
            }
        }
        self.pass(
            on,
            &self.lay,
            bytemuck::bytes_of(&laid),
            &[picture, veil],
            to,
            true,
            None,
        );
    }
}

/// A box of the page, in device px.
fn placed(matrix: Matrix, [x, y, w, h]: [f64; 4]) -> [f64; 4] {
    let [x0, y0] = matrix.map([x, y]);
    let [x1, y1] = matrix.map([x + w, y + h]);
    [x0, y0, x1 - x0, y1 - y0]
}

impl Own for Shown {
    fn pictures(&self) -> Vec<Rc<Sheet>> {
        self.sheets.clone()
    }

    fn draw(
        &self,
        gpu: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: &mut wgpu::CommandEncoder,
        page: &wgpu::TextureView,
        behind: &wgpu::TextureView,
        matrix: Matrix,
        size: [u32; 2],
        pictures: &[wgpu::TextureView],
    ) {
        let mut held = self.kit.lock().unwrap_or_else(PoisonError::into_inner);
        let format = page.texture().format();
        if !held.as_ref().is_some_and(|x| x.fits(gpu, format)) {
            *held = Some(Kit::new(gpu, format));
        }
        let Some(kit) = held.as_mut() else { return };
        let whole = size.map(f64::from);
        // The browser puts a canvas on whole device px.
        let [w, h] = self.window;
        let at = placed(matrix, [0.0, 0.0, w, h]).map(f64::round);
        if size.contains(&0) || !(at[2] >= 1.0 && at[3] >= 1.0) {
            return;
        }

        for (place, screen) in self.screens.iter().enumerate() {
            let Some(screen) = screen else { continue };
            if kit.screens[place]
                .as_ref()
                .is_some_and(|it| it.id == screen.id)
            {
                continue;
            }
            // (Asked for under another name: the page that is behind the wave is all there is from now on.)
            if let Some(i) = (0..2).find(|i| {
                kit.screens[*i]
                    .as_ref()
                    .is_some_and(|it| it.id == screen.id)
            }) {
                kit.screens.swap(place, i);
                continue;
            }
            let all_of_it = [0.0, 0.0, 1.0, 1.0];
            let part = [
                at[0] / whole[0],
                at[1] / whole[1],
                at[2] / whole[0],
                at[3] / whole[1],
            ];
            let (from, part) = match &screen.from {
                Source::Painted => (behind, part),
                Source::View(view) => (view, all_of_it),
                Source::Sheet(i) => match pictures.get(*i) {
                    Some(view) => (view, all_of_it),
                    None => (behind, part),
                },
            };
            kit.screens[place] = Some(kit.taken(pass, screen.id, from, part, &self.canvas));
        }

        // The old page, as the browser's picture of it, and the lean, which is a picture of it too: both cut behind the front.
        let mut cut = &Cut::Whole;
        if let Some((id, how)) = &self.old {
            cut = how;
            let all_of_it = [0.0, 0.0, whole[0], whole[1]];
            if kit.old.as_ref().is_none_or(|(held, _)| held != id) {
                let picture = match kit.old.take() {
                    Some((_, old)) if sized(&old, size) => old,
                    _ => kit.texture(size, format, false),
                };
                let to = all(&picture);
                kit.pass(
                    pass,
                    &kit.lay,
                    bytemuck::bytes_of(&Laid {
                        uFrom: f([0.0, 0.0, 1.0 / whole[0], 1.0 / whole[1]]),
                        ..Laid::zeroed()
                    }),
                    &[behind, &kit.blank],
                    &to,
                    false,
                    None,
                );
                kit.old = Some((*id, picture));
            }
            if let Cut::Veiled(veil, _) = how
                && kit.veil.as_ref().is_none_or(|(held, _)| *held != veil.id)
            {
                let [width, height] = veil.size;
                let texture = gpu.create_texture_with_data(
                    queue,
                    &wgpu::TextureDescriptor {
                        label: Some("sweep, veil"),
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::R8Unorm,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    Default::default(),
                    &veil.texels,
                );
                kit.veil = Some((veil.id, all(&texture)));
            }
            if let Some((_, old)) = &kit.old {
                kit.laid(pass, &all(old), all_of_it, cut, matrix, page);
            }
        }
        if let Some(lean) = &self.lean {
            if *cut == Cut::Whole {
                lean.draw(gpu, queue, pass, page, behind, matrix, size, &[]);
            } else {
                let layer = match kit.lean.take() {
                    Some(layer) if sized(&layer, size) => layer,
                    _ => kit.texture(size, format, false),
                };
                let view = all(&layer);
                empty(pass, &view);
                lean.draw(gpu, queue, pass, &view, behind, matrix, size, &[]);
                kit.laid(
                    pass,
                    &view,
                    [0.0, 0.0, whole[0], whole[1]],
                    cut,
                    matrix,
                    page,
                );
                kit.lean = Some(layer);
            }
        }

        // The wave, or the band, in a canvas of its own; then that one over all of it.
        if matches!(self.drawn, Drawn::Nothing) {
            return;
        }
        let canvas = match kit.canvas.take() {
            Some(canvas) if sized(&canvas, self.canvas.pixels) => canvas,
            _ => kit.texture(self.canvas.pixels, CANVAS, false),
        };
        let view = all(&canvas);
        match &self.drawn {
            Drawn::Nothing => {}
            Drawn::Band(uniforms) => kit.pass(
                pass,
                &kit.band,
                bytemuck::bytes_of(&**uniforms),
                &[],
                &view,
                false,
                None,
            ),
            Drawn::Wave(uniforms, specks, dots) => {
                if let Some(ahead) = &kit.screens[0] {
                    let past = kit.screens[1]
                        .as_ref()
                        .filter(|_| self.screens[1].is_some())
                        .unwrap_or(ahead);
                    let reads = [
                        &ahead.sharp,
                        &ahead.near,
                        &ahead.far,
                        &past.sharp,
                        &past.near,
                        &past.far,
                    ]
                    .map(all);
                    let reads = reads.each_ref();
                    kit.pass(
                        pass,
                        &kit.wave,
                        bytemuck::bytes_of(&**uniforms),
                        &reads,
                        &view,
                        false,
                        None,
                    );
                    if !dots.is_empty() {
                        kit.pass(
                            pass,
                            &kit.dots,
                            bytemuck::bytes_of(specks),
                            &[],
                            &view,
                            true,
                            Some(dots),
                        );
                    }
                }
            }
        }
        let [mut x, mut y, mut w, mut h] = at;
        // (The pictures are taken mirrored, so the canvas is turned over.)
        if self.canvas.mirror[0] {
            (x, w) = (x + w, -w);
        }
        if self.canvas.mirror[1] {
            (y, h) = (y + h, -h);
        }
        kit.laid(pass, &view, [x, y, w, h], &Cut::Whole, matrix, page);
        kit.canvas = Some(canvas);
    }
}

fn empty(on: &mut wgpu::CommandEncoder, view: &wgpu::TextureView) {
    on.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("sweep"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
}
