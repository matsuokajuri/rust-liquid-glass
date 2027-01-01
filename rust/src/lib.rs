//! Liquid Glass in Rust: the components of [liquid-glass](https://github.com/bilalgursen/liquid-glass)
//! (MIT, Bilal Abdullah Gürşen), ported line by line from its TypeScript and GLSL and drawn with wgpu.
//!
//! * [`components`]: one module per component of the kit: its state, its motion and what it paints.
//! * [`engine`]: what all glass shares: the press and its light, the pull, the melting of neighbours.
//! * [`view`]: one glass shape of one frame ([`view::Lens`]) and the shader's parameters made from it.
//! * [`scene`]: the list of what a component paints, from back to front.
//! * [`painter`]: draws that list with wgpu.
//!
//! Every length is in CSS px, y points down, times are in seconds.
//!
//! # Using it
//!
//! A component is told what the user does and moved on once a frame; then it paints itself into a [`scene::Scene`],
//! over whatever the app has painted there: that is what the glass bends. The [`painter::Painter`] draws the scene.
//!
//! ```no_run
//! use liquid_glass::components::Component;
//! use liquid_glass::components::button::{ButtonSize, GlassButton};
//! use liquid_glass::engine::Engine;
//! use liquid_glass::painter::{Frame, Painter};
//! use liquid_glass::scene::{Rect, Scene, Words, hex};
//! use liquid_glass::swap::Shown;
//!
//! # fn letters() -> Words { todo!() }
//! # fn frame(device: &wgpu::Device, queue: &wgpu::Queue, to: &wgpu::TextureView, format: wgpu::TextureFormat, now: f64) {
//! // Once. A label is a picture of its letters, drawn by the app: see `examples/common/letters.rs`.
//! let mut painter = Painter::new(device, queue);
//! let mut engine = Engine::default();
//! (engine.dpr, engine.window) = (2.0, [960.0, 640.0]);
//! let mut button = GlassButton::new(1, ButtonSize::Large, Shown::Text(letters()));
//! button.at = [40.0, 40.0];
//!
//! // What the user does goes to `button.event(&event, &mut engine)`. Then, every frame:
//! let moving = engine.frame_with(now, &mut [&mut button]);
//! let mut scene = Scene::default();
//! scene.fill(Rect::new(0.0, 0.0, 960.0, 640.0), 0.0, hex(0xff_ffff, 1.0));
//! scene.fill(Rect::new(30.0, 60.0, 80.0, 80.0), 40.0, hex(0x25_63eb, 1.0));
//! button.paint(&engine, &mut scene);
//! let frame = Frame { scene: &scene, engine: &engine, now, moving, size: [1920, 1280], dpr: 2.0, grid: 2.0 };
//! let again = painter.paint(&frame, to, format);
//! // Nothing has to be drawn until something happens, unless one of these is true.
//! let _ = moving || button.waits() || again;
//! # }
//! ```

pub mod adapt;
pub mod components;
pub mod css;
pub mod engine;
pub mod icon;
pub mod knob;
pub mod layer;
pub mod makes;
pub mod moves;
pub mod painter;
pub mod path;
pub mod place;
pub mod popup;
pub mod press;
pub mod scene;
mod slack;
pub mod spring;
pub mod steps;
pub mod surface;
pub mod swap;
pub mod tabs;
pub mod text;
pub mod view;
