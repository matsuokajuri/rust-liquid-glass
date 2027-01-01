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
