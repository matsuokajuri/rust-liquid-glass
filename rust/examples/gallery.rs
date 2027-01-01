//! Draws the components on a coloured page and writes a picture of it: `gallery out.png [light]`.

#[path = "common/gpu.rs"]
mod gpu;

use liquid_glass::components::Component;
use liquid_glass::components::button::{ButtonSize, GlassButton};
use liquid_glass::engine::Engine;
use liquid_glass::painter::{Frame, Painter};
use liquid_glass::scene::{Rect, Scene, Words, hex};
use liquid_glass::surface::Surface;
use liquid_glass::swap::Shown;

fn main() {
    let out = std::env::args().nth(1).expect("where to");
    let dark = std::env::args().nth(2).is_none();
    let gpu = gpu::Gpu::new();
    let mut painter = Painter::new(&gpu.device, &gpu.queue);
    let text = painter.picture([2, 2], &[255; 16]);
    let page = if dark {
        hex(0x101012, 1.0)
    } else {
        hex(0xf4f4f5, 1.0)
    };
    let (dpr, size) = (2.0, [1800, 1120]);
    let mut engine = Engine::default();
    (engine.dpr, engine.window) = (dpr, [900.0, 560.0]);
    let mut all = Vec::new();
    for (i, surface) in [Surface::Liquid, Surface::Frosted, Surface::Hybrid]
        .into_iter()
        .enumerate()
    {
        let label = Shown::Text(Words::whole(text, [70.0, 24.0], "Button"));
        let mut b = GlassButton::new(i as u32 + 1, ButtonSize::Large, label);
        b.at = [60.0 + 160.0 * i as f64, 82.0];
        b.page = [page[0], page[1], page[2]];
        b.glass.surface = Some(surface);
        all.push(b);
    }
    let mut now = 0.0;
    for frame in 0..200 {
        now = f64::from(frame) * 0.011;
        let mut parts: Vec<&mut dyn Component> =
            all.iter_mut().map(|b| b as &mut dyn Component).collect();
        let moving = engine.frame_with(now, &mut parts);
        let mut s = Scene::default();
        s.fill(Rect::new(0.0, 0.0, 900.0, 560.0), 0.0, page);
        for (x, y, w, h, c, r) in [
            (40.0, 60.0, 140.0, 90.0, 0x2563eb, 20.0),
            (200.0, 40.0, 90.0, 160.0, 0xf59e0b, 0.0),
            (330.0, 90.0, 200.0, 24.0, 0xdc2626, 12.0),
            (330.0, 126.0, 200.0, 24.0, 0x16a34a, 12.0),
        ] {
            s.fill(Rect::new(x, y, w, h), r, hex(c, 1.0));
        }
        for b in &all {
            b.paint(&engine, &mut s);
        }
        let frame = Frame {
            scene: &s,
            engine: &engine,
            now,
            moving,
            size,
            dpr,
            grid: dpr,
        };
        painter.paint_page(&frame);
    }
    let (size, rgba) = gpu.read(painter.page().expect("a page"));
    gpu::save(&out, size, &rgba);
    println!("{now:.2} s");
}
