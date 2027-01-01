//! Draws the boxes, shadows, gradients, groups and filters of compare/shapes.html, to be held against a browser's.
//! `check_shapes OUT_DIR`: shapes-1.png, shapes-1.5.png and shapes-2.png.

#[path = "common/gpu.rs"]
mod gpu;

use liquid_glass::engine::Engine;
use liquid_glass::painter::{Frame, Painter};
use liquid_glass::scene::{Group, Item, Matrix, Paint, Rect, Scene, hex};

fn at(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w, h)
}

fn main() {
    let out = std::env::args().nth(1).expect("where to");
    let gpu = gpu::Gpu::new();
    let mut s = Scene::default();
    let flat = |s: &mut Scene, r: Rect, round: f64, c: u32| s.fill(r, round, hex(c, 1.0));
    flat(&mut s, at(0.0, 0.0, 800.0, 600.0), 0.0, 0xf4f1ea);
    flat(&mut s, at(20.0, 20.0, 120.0, 80.0), 20.0, 0x2563eb);
    let (r, round) = (at(160.3, 20.6, 120.5, 79.7), [12.0, 40.0, 4.0, 60.0]);
    s.items
        .push(Item::Fill(r, round, Paint::Flat(hex(0xdc2626, 1.0))));
    s.items.push(Item::Line(r, round, 3.0, hex(0x111827, 1.0)));
    let stops = vec![
        (0.0, hex(0xf59e0b, 1.0)),
        (0.4, hex(0xec4899, 1.0)),
        (1.0, hex(0x3b82f6, 0.2)),
    ];
    s.items.push(Item::Fill(
        at(300.0, 20.0, 120.0, 80.0),
        [24.0; 4],
        Paint::Linear(135.0, stops),
    ));
    let stops = vec![
        (0.0, hex(0x10b981, 1.0)),
        (0.8, hex(0x0f172a, 1.0)),
        (1.0, hex(0, 0.0)),
    ];
    s.items.push(Item::Fill(
        at(440.0, 20.0, 120.0, 80.0),
        [0.0; 4],
        Paint::Radial([40.0, 30.0], [60.0, 40.0], stops),
    ));
    let shadow = |of, round: f64, by, blur, spread, color, inset| Item::Shadow {
        of,
        corners: [round; 4],
        by,
        blur,
        spread,
        color,
        inset,
    };
    let r = at(580.0, 20.0, 200.0, 80.0);
    s.items
        .push(shadow(r, 20.0, [0.0, 10.0], 30.0, 2.0, hex(0, 0.35), false));
    flat(&mut s, r, 20.0, 0xffffff);
    s.items.push(shadow(
        r,
        20.0,
        [0.0, 2.0],
        6.0,
        0.0,
        hex(0x2563eb, 0.6),
        true,
    ));
    let r = at(20.0, 130.0, 120.0, 80.0);
    s.items
        .push(shadow(r, 40.0, [0.0, 4.0], 8.0, -2.0, hex(0, 0.5), false));
    flat(&mut s, r, 40.0, 0xffffff);
    let moved = |x, y| Matrix::shift(x, y);
    s.group(
        Group {
            matrix: moved(160.0, 130.0),
            opacity: 0.5,
            ..Default::default()
        },
        |s| {
            flat(s, at(0.0, 0.0, 80.0, 60.0), 0.0, 0x2563eb);
            flat(s, at(40.0, 20.0, 80.0, 60.0), 10.0, 0xdc2626);
        },
    );
    s.group(
        Group {
            matrix: moved(300.0, 130.0),
            blur: 3.0,
            brightness: 1.2,
            saturate: 1.5,
            ..Default::default()
        },
        |s| {
            flat(s, at(0.0, 0.0, 80.0, 60.0), 0.0, 0x2563eb);
            flat(s, at(40.0, 20.0, 80.0, 60.0), 10.0, 0xa16207);
        },
    );
    s.group(
        Group {
            matrix: moved(440.0, 130.0),
            blur: 12.0,
            ..Default::default()
        },
        |s| flat(s, at(20.0, 10.0, 80.0, 60.0), 0.0, 0x2563eb),
    );
    s.group(
        Group {
            matrix: moved(580.0, 130.0),
            clip: Some((at(0.0, 0.0, 200.0, 80.0), [30.0; 4])),
            ..Default::default()
        },
        |s| {
            flat(s, at(-10.0, -10.0, 110.0, 120.0), 0.0, 0x7c3aed);
            flat(s, at(100.0, 0.0, 110.0, 120.0), 0.0, 0xf97316);
        },
    );
    for i in 0..26 {
        flat(
            &mut s,
            at(20.0 + 10.0 * f64::from(i), 240.0, 10.0, 120.0),
            0.0,
            if i % 2 == 0 { 0x111827 } else { 0xfbbf24 },
        );
    }
    let r = at(50.0, 260.0, 200.0, 80.0);
    s.items.push(Item::Backdrop {
        at: r,
        corners: [24.0; 4],
        blur: 6.0,
        saturate: 1.8,
        mask: Vec::new(),
    });
    s.fill(r, 24.0, hex(0xffffff, 0.3));
    let r = at(300.0, 240.0, 120.0, 120.0);
    let fade = Paint::Linear(180.0, vec![(0.0, hex(0, 1.0)), (1.0, hex(0, 0.0))]);
    s.group(
        Group {
            mask: vec![(r, fade)],
            ..Default::default()
        },
        |s| flat(s, r, 0.0, 0x0ea5e9),
    );
    let r = at(440.0, 240.0, 120.0, 120.0);
    let turn = Matrix::turned(r.middle(), 20f64.to_radians()).then(&Matrix::about(
        r.middle(),
        [0.8; 2],
        [0.0; 2],
    ));
    s.group(
        Group {
            matrix: turn,
            ..Default::default()
        },
        |s| {
            flat(s, r, 16.0, 0x16a34a);
            s.line(r, 16.0, 4.0, hex(0, 1.0));
        },
    );
    let path = [
        [0.0, 0.0],
        [200.0, 0.0],
        [150.0, 60.0],
        [200.0, 120.0],
        [40.0, 120.0],
        [0.0, 60.0],
    ];
    s.group(
        Group {
            matrix: moved(580.0, 240.0),
            path: Some(path.into()),
            ..Default::default()
        },
        |s| flat(s, at(0.0, 0.0, 200.0, 120.0), 0.0, 0xbe185d),
    );
    let points = [[40.0, 440.0], [90.0, 475.0], [170.0, 405.0], [200.0, 450.0]].to_vec();
    s.items.push(Item::Stroke {
        points,
        width: 7.0,
        color: hex(0x111827, 1.0),
    });
    flat(&mut s, at(240.0, 390.0, 1.0, 100.0), 0.0, 0);
    flat(&mut s, at(250.5, 390.0, 100.0, 1.0), 0.0, 0);
    s.line(at(250.0, 400.4, 100.0, 40.3), 0.0, 1.0, hex(0, 1.0));
    let r = at(400.0, 390.0, 100.0, 60.0);
    s.group(
        Group {
            matrix: Matrix::about(r.middle(), [1.07, 0.94], [3.3, 4.7]),
            ..Default::default()
        },
        |s| flat(s, r, 30.0, 0x334155),
    );
    flat(&mut s, at(520.0, 380.0, 240.0, 120.0), 20.0, 0xfde68a);
    let r = at(540.0, 400.0, 200.0, 80.0);
    s.items
        .push(shadow(r, 40.0, [0.0; 2], 0.0, 1.0, hex(0, 0.2), false));
    s.items
        .push(shadow(r, 40.0, [0.0, 24.0], 60.0, 0.0, hex(0, 0.5), false));
    flat(&mut s, r, 40.0, 0xffffff);
    s.group(
        Group {
            matrix: moved(20.0, 510.0),
            opacity: 0.6,
            blur: 1.0,
            ..Default::default()
        },
        |s| {
            let r = at(10.0, 10.0, 300.0, 50.0);
            s.items
                .push(shadow(r, 25.0, [0.0, 6.0], 12.0, 0.0, hex(0, 0.6), false));
            flat(s, r, 25.0, 0x0f766e);
            let r = at(330.0, 10.0, 300.0, 50.0);
            flat(s, r, 12.0, 0xb45309);
            s.group(
                Group {
                    clip: Some((r, [12.0; 4])),
                    ..Default::default()
                },
                |s| flat(s, at(310.0, 30.0, 200.0, 60.0), 30.0, 0xfef3c7),
            );
        },
    );
    let engine = Engine::default();
    for dpr in [1.0, 1.5, 2.0] {
        let mut painter = Painter::new(&gpu.device, &gpu.queue);
        let size = [(800.0 * dpr) as u32, (600.0 * dpr) as u32];
        let frame = Frame {
            scene: &s,
            engine: &engine,
            now: 0.0,
            moving: false,
            size,
            dpr,
            grid: 1.0,
        };
        gpu.shoot(&mut painter, &frame, &format!("{out}/shapes-{dpr}.png"));
    }
}
