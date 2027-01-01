//! The glass on the two ends of a carousel (`createBend` in glass-carousel.tsx): the slides' pictures on one
//! sheet, and what the shader is told to draw them bent over each end.

use std::cell::RefCell;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};

use crate::scene::{Group, Item, Matrix, Own, Rect, Scene, Sheet};

/// The most slides the glass at the ends draws (a uniform array's length).
pub const BENT: usize = 16;
/// The share of the glass's depth, at its inner end, over which it fades into the slides themselves.
const MEET: f64 = 0.4;
/// Clear room around a slide's picture among the others (device px), so one never shows in its neighbour's blur.
const GUTTER: f64 = 8.0;
/// How much of the blur the glass draws itself the pictures need (`SOFT`): its points, how far out they lie, and how
/// strong it is beside the layers of `backdrop-filter` it stands for.
const SOFT_TAPS: f64 = 16.0;
const SOFT_REACH: f64 = 2.0;
const SOFT_STRENGTH: f64 = 1.1;
/// In how many layers a blurred end gets to its blur.
pub const LAYERS: usize = 4;

/// The glass on the ends, in shares of a slide's length along the way the slides go (`CAROUSEL.bend`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend {
    /// How far the edge pushes what is under it towards the middle, and over what length that falls to 1/e.
    pub push: f64,
    pub reach: f64,
    /// How much taller a slide is at the very edge, and that one's length.
    pub swell: f64,
    pub swell_reach: f64,
    /// How much stronger the push is along the middle line than at the slides' top and bottom.
    pub bow: f64,
    /// How deep the glass is, in reaches: there the bend is nothing.
    pub depth: f64,
    /// How far it parts the colours, as a share of the push.
    pub split: f64,
}

impl Default for Bend {
    fn default() -> Self {
        Self {
            push: 2.0,
            reach: 2.0,
            swell: 0.095,
            swell_reach: 0.89,
            bow: 0.31,
            depth: 3.15,
            split: 1.255,
        }
    }
}

/// A blur the glass draws itself, where the page does not: how strong at the very edge, and how wide an end is (px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Soft {
    pub blur: f64,
    pub edge: f64,
}

/// A slide as the glass draws it: its box on the page without its scale, its scale and its opacity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bent {
    pub at: Rect,
    pub scale: f64,
    pub opacity: f64,
}

/// How the glass lies on a window of this size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// Where the slides begin to come in under the glass, and where they are all there (px from each end).
    pub hand: f64,
    pub now: f64,
    /// The room the glass asks above and below the window.
    pub tall: f64,
    /// The room its canvas has there.
    pad: f64,
    bent: f64,
    by: f64,
    glass: bool,
    end: f64,
    /// The clear room around a picture (device px).
    clear: f64,
    along: f64,
    across: f64,
    length: f64,
    ratio: f64,
    bend: Bend,
    soft: Option<Soft>,
}

/// The pictures are taken, and the glass drawn, at no more than twice the page's px.
fn ratio(dpr: f64) -> f64 {
    (if dpr > 0.0 { dpr } else { 1.0 }).min(2.0)
}

/// None: no room for glass on the ends, so the slides show there themselves.
pub fn cut(
    [along, across]: [f64; 2],
    length: f64,
    bend: Option<Bend>,
    soft: Option<Soft>,
    dpr: f64,
) -> Option<Cut> {
    if !(along > 0.0 && length > 0.0) {
        return None;
    }
    let ratio = ratio(dpr);
    let clear = match soft {
        Some(s) => {
            let far = s.blur * ((1.0 - 0.25_f64.powi(LAYERS as i32)) / 0.75).sqrt() * SOFT_STRENGTH;
            let spread = (std::f64::consts::PI / SOFT_TAPS).sqrt() * SOFT_REACH;
            (spread * far * ratio).ceil().clamp(GUTTER, 64.0)
        }
        None => GUTTER,
    };
    let b = bend.unwrap_or_default();
    // How deep the glass is: as deep as the bend asks, but never over the slide in the middle.
    let full = (b.reach * b.depth * length).max(1.0);
    let room = ((along - length) / 2.0).floor().max(0.0);
    let thick = if bend.is_some() {
        round(full).min(room)
    } else {
        0.0
    };
    let glass = if thick >= 8.0 { thick } else { 0.0 };
    let end = soft.map_or(0.0, |s| round(s.edge).min(room));
    let now = glass.max(end);
    if now < 8.0 {
        return None;
    }
    // The bend ends before the glass does: over the rest the glass fades into the slides
    // themselves, which are the same picture there, so no line shows where one takes over.
    let bent = round(glass * (1.0 - MEET));
    let hand = if soft.is_some() {
        bent.max(now - (glass - bent).max(round(end / LAYERS as f64)))
    } else {
        bent
    };
    let tall = (((across * b.swell) / 2.0).ceil() + 2.0).max(16.0);
    let pad = soft.map_or(tall, |s| {
        (s.blur * 2.5)
            .ceil()
            .max(if glass > 0.0 { tall } else { 0.0 })
    });
    Some(Cut {
        hand,
        now,
        tall,
        pad,
        bent,
        by: bent / full,
        glass: glass > 0.0,
        end,
        clear,
        along,
        across,
        length,
        ratio,
        bend: b,
        soft,
    })
}

/// `Math.round`: a half goes up.
fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// What the shader is handed, in the order of `struct Bend` in carousel.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Uniforms {
    pub origin: [f32; 2],
    pub window: [f32; 2],
    pub atlas: [f32; 2],
    pub cell: [f32; 2],
    pub ratio: f32,
    pub canvas: f32,
    pub depth: f32,
    pub hand: f32,
    pub meet: f32,
    pub push: f32,
    pub reach: f32,
    pub swell: f32,
    pub swell_reach: f32,
    pub bow: f32,
    pub cols: f32,
    pub split: f32,
    pub turn: f32,
    pub gutter: f32,
    pub spread: f32,
    pub blur: f32,
    pub edge: f32,
    pub count: f32,
    /// Where the canvas is on what is drawn to, and how large its px are there: set as it is drawn.
    pub at: [f32; 2],
    pub grain: [f32; 2],
    pub spare: [f32; 2],
    pub boxes: [[f32; 4]; BENT],
    pub look: [[f32; 4]; BENT],
}

/// The glass over one end: the top left of its canvas on the page, its size in px of its own, and what its shader is handed.
#[derive(Clone, Copy)]
pub struct End {
    pub at: [f64; 2],
    pub size: [f64; 2],
    pub uniforms: Uniforms,
}

/// The sheet the slides' pictures lie on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Atlas {
    /// One picture, in texels.
    pub cell: [f64; 2],
    pub cols: usize,
    pub size: [u32; 2],
    gutter: f64,
}

impl Cut {
    pub fn atlas(&self, [w, h]: [f64; 2], count: usize) -> Atlas {
        let cell = [(w * self.ratio).ceil(), (h * self.ratio).ceil()];
        let wide = cell[0] + self.clear * 2.0;
        let cols = ((4096.0 / wide).floor() as usize).min(count).max(1);
        Atlas {
            cell,
            cols,
            size: [
                (cols as f64 * wide) as u32,
                (count.div_ceil(cols) as f64 * (cell[1] + self.clear * 2.0)) as u32,
            ],
            gutter: self.clear,
        }
    }

    /// Every slide's picture, side by side on one sheet, each at the size it has in the middle.
    pub fn sheet(
        &self,
        atlas: &Atlas,
        count: usize,
        version: u64,
        slide: impl Fn(usize, &mut Scene),
    ) -> Sheet {
        let px = self.ratio;
        let mut items = Vec::new();
        for i in 0..count {
            let x = (i % atlas.cols) as f64 * (atlas.cell[0] + atlas.gutter * 2.0) + atlas.gutter;
            let y = (i / atlas.cols) as f64 * (atlas.cell[1] + atlas.gutter * 2.0) + atlas.gutter;
            let mut one = Scene::default();
            slide(i, &mut one);
            items.push(Item::Open(Box::new(Group {
                matrix: Matrix::shift(x / px, y / px),
                clip: Some((
                    Rect::new(0.0, 0.0, atlas.cell[0] / px, atlas.cell[1] / px),
                    [0.0; 4],
                )),
                ..Group::default()
            })));
            // (A picture of the page has no shadows in it: dom-snapshot.ts.)
            items.extend(
                one.items
                    .into_iter()
                    .filter(|x| !matches!(x, Item::Shadow { .. })),
            );
            items.push(Item::Close);
        }
        Sheet {
            size: atlas.size,
            scale: px,
            version,
            items,
        }
    }

    /// The canvas over an end (the second one, or the first), in px of its own: its size, and where its top left is
    /// from the window's, in CSS px.
    pub fn canvas(&self, second: bool, upright: bool) -> ([f64; 2], [f64; 2]) {
        let deep = round(self.now * self.ratio);
        let wide = round((self.across + self.pad * 2.0) * self.ratio);
        let x = if second { self.along - self.now } else { 0.0 };
        if upright {
            ([wide, deep], [-self.pad, x])
        } else {
            ([deep, wide], [x, -self.pad])
        }
    }

    pub fn uniforms(
        &self,
        second: bool,
        upright: bool,
        window: Rect,
        atlas: &Atlas,
        slides: &[Bent],
    ) -> Uniforms {
        let (size, origin) = self.canvas(second, upright);
        let f = |x: f64| x as f32;
        let (b, by, l) = (&self.bend, self.by, self.length);
        let on = |x: f64, or: f64| f(if self.glass { x } else { or });
        let mut u = Uniforms {
            origin: origin.map(f),
            window: [f(self.along), f(self.across)],
            atlas: atlas.size.map(|x| x as f32),
            cell: atlas.cell.map(f),
            ratio: f(self.ratio),
            canvas: f(size[1]),
            // (With no glass nothing is pushed, over a depth that is only there to divide by.)
            depth: on(self.bent, 1.0),
            hand: f(self.hand),
            meet: f(self.now),
            push: on(b.push * l * by, 0.0),
            reach: on(b.reach * l * by, 1.0),
            swell: on(b.swell, 0.0),
            swell_reach: on(b.swell_reach * l * by, 1.0),
            bow: f(b.bow),
            cols: atlas.cols as f32,
            split: on(b.split, 0.0),
            turn: f32::from(u8::from(upright)),
            gutter: f(self.clear),
            spread: f(if self.soft.is_some() { self.clear } else { 0.0 }),
            blur: f(self.soft.map_or(0.0, |s| s.blur)),
            edge: f(self.end.max(1.0)),
            count: slides.len().min(BENT) as f32,
            at: [0.0; 2],
            grain: [1.0; 2],
            spare: [0.0; 2],
            boxes: [[0.0; 4]; BENT],
            look: [[0.0; 4]; BENT],
        };
        for (i, s) in slides.iter().take(BENT).enumerate() {
            let mid = s.at.middle();
            u.boxes[i] = [
                mid[0] - window.x,
                mid[1] - window.y,
                (s.at.w * s.scale) / 2.0,
                (s.at.h * s.scale) / 2.0,
            ]
            .map(f);
            u.look[i] = [f(s.opacity), i as f32, 0.0, 0.0];
        }
        u
    }

    pub fn soft(&self) -> bool {
        self.soft.is_some()
    }
}

/// The program of the ends, made once.
pub type Made = Rc<RefCell<Option<Programs>>>;

pub struct Programs {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// For a format: the one that bends, and the one that also blurs.
    pipes: Vec<(wgpu::TextureFormat, [wgpu::RenderPipeline; 2])>,
}

impl Programs {
    fn new(gpu: &wgpu::Device) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = gpu.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("carousel"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let sampler = gpu.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("carousel"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Self {
            layout,
            sampler,
            pipes: Vec::new(),
        }
    }

    fn pipe(
        &mut self,
        gpu: &wgpu::Device,
        format: wgpu::TextureFormat,
        soft: bool,
    ) -> &wgpu::RenderPipeline {
        let at = match self.pipes.iter().position(|(f, _)| *f == format) {
            Some(at) => at,
            None => {
                let module = gpu.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("carousel"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("carousel.wgsl").into()),
                });
                let lay = gpu.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("carousel"),
                    bind_group_layouts: &[Some(&self.layout)],
                    immediate_size: 0,
                });
                let make = |entry: &str| {
                    gpu.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                        label: Some("carousel"),
                        layout: Some(&lay),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some("corner"),
                            compilation_options: Default::default(),
                            buffers: &[],
                        },
                        primitive: Default::default(),
                        depth_stencil: None,
                        multisample: Default::default(),
                        multiview_mask: None,
                        cache: None,
                        fragment: Some(wgpu::FragmentState {
                            module: &module,
                            entry_point: Some(entry),
                            compilation_options: Default::default(),
                            targets: &[Some(wgpu::ColorTargetState {
                                format,
                                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                                write_mask: wgpu::ColorWrites::ALL,
                            })],
                        }),
                    })
                };
                self.pipes.push((format, [make("bend"), make("soft")]));
                self.pipes.len() - 1
            }
        };
        &self.pipes[at].1[usize::from(soft)]
    }
}

/// The glass over both ends, for one frame.
pub struct Ends {
    pub sheet: Rc<Sheet>,
    pub made: Made,
    /// For each end: the top left of its canvas on the page (CSS px), its size in px of its own, and its uniforms.
    pub sides: Vec<End>,
    pub soft: bool,
}

impl Own for Ends {
    fn pictures(&self) -> Vec<Rc<Sheet>> {
        vec![self.sheet.clone()]
    }

    fn draw(
        &self,
        gpu: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: &mut wgpu::CommandEncoder,
        page: &wgpu::TextureView,
        _behind: &wgpu::TextureView,
        matrix: Matrix,
        size: [u32; 2],
        pictures: &[wgpu::TextureView],
    ) {
        let Some(picture) = pictures.first() else {
            return;
        };
        let mut made = self.made.borrow_mut();
        let made = made.get_or_insert_with(|| Programs::new(gpu));
        let [sx, _, _, sy, ..] = matrix.0;
        for End {
            at,
            size: [w, h],
            uniforms,
        } in &self.sides
        {
            let mut u = *uniforms;
            let px = f64::from(u.ratio);
            let grain = [sx / px, sy / px];
            // (A canvas lies on whole px of the screen.)
            let at = matrix.map(*at).map(f64::round);
            let [x0, y0] = at.map(|v| v.max(0.0) as u32);
            let x1 = ((at[0] + w * grain[0]).round().max(0.0) as u32).min(size[0]);
            let y1 = ((at[1] + h * grain[1]).round().max(0.0) as u32).min(size[1]);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            u.at = at.map(|v| v as f32);
            u.grain = grain.map(|v| v as f32);
            let buffer = gpu.create_buffer(&wgpu::BufferDescriptor {
                label: Some("carousel"),
                size: size_of::<Uniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytemuck::bytes_of(&u));
            let group = gpu.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("carousel"),
                layout: &made.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(picture),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&made.sampler),
                    },
                ],
            });
            let pipe = made.pipe(gpu, page.texture().format(), self.soft);
            let mut pass = pass.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("carousel"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: page,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
