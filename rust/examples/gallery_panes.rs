//! Draws the panes at work and writes a picture of each: `gallery_panes folder [light]`.
//!
//! `widgets`: the widgets demo of the original's card page (glass-card-widgets.tsx), three cards on a wallpaper of hard
//! bands and discs; `dialog`, `input` and `toast` on a coloured page. There is no text here (a run of it is a picture
//! that the caller makes): bars stand where the words are.

#[path = "common/gpu.rs"]
mod gpu;

use std::f64::consts::PI;

use liquid_glass::components::Component;
use liquid_glass::components::card::GlassCard;
use liquid_glass::components::dialog::{Answer, GlassDialog, Variant};
use liquid_glass::components::input::{GlassInput, InputSize, Message};
use liquid_glass::components::parts::arc;
use liquid_glass::components::toast::{Kind, Toast, Toaster};
use liquid_glass::engine::Engine;
use liquid_glass::painter::{Frame, Painter};
use liquid_glass::scene::{Item, Paint, PictureId, Rect, Rgba, Scene, Words, hex};

const WINDOW: [f64; 2] = [900.0, 560.0];
const DPR: f64 = 1.5;

struct Stage {
    gpu: gpu::Gpu,
    painter: Painter,
    /// A white picture: a bar where words would be.
    bar: PictureId,
    out: String,
    page: Rgba,
}

impl Stage {
    fn words(&self, w: f64, h: f64) -> Words {
        let inked = Rect::new(0.0, h * 0.3, w, h * 0.4);
        let mut words = Words::whole(self.bar, [w, h], "");
        for letter in &mut words.letters {
            letter.1 = inked;
        }
        words
    }

    /// Runs them for `time` seconds on what `under` paints, and writes the last frame.
    fn draw(
        &mut self,
        name: &str,
        time: f64,
        all: &mut [&mut dyn Component],
        under: impl Fn(&mut Scene),
        over: impl Fn(&Engine, &mut Scene),
    ) {
        let mut engine = Engine::default();
        (engine.dpr, engine.window) = (DPR, WINDOW);
        let size = WINDOW.map(|v| (v * DPR) as u32);
        for frame in 0..=(time / 0.011) as u32 {
            let now = f64::from(frame) * 0.011;
            let moving = engine.frame_with(now, all);
            let mut scene = Scene::default();
            under(&mut scene);
            for it in all.iter() {
                it.paint(&engine, &mut scene);
            }
            over(&engine, &mut scene);
            self.painter.paint_page(&Frame {
                scene: &scene,
                engine: &engine,
                now,
                moving,
                size,
                dpr: DPR,
                grid: 1.0,
            });
        }
        let (size, rgba) = self.gpu.read(self.painter.page().expect("a page"));
        gpu::save(&format!("{}/{name}.png", self.out), size, &rgba);
    }
}

fn main() {
    let out = std::env::args().nth(1).expect("where to");
    let dark = std::env::args().nth(2).is_none();
    let gpu = gpu::Gpu::new();
    let mut painter = Painter::new(&gpu.device, &gpu.queue);
    let bar = painter.picture([2, 2], &[255; 16]);
    let page = hex(if dark { 0x10_1012 } else { 0xf4_f4f5 }, 1.0);
    let mut stage = Stage {
        gpu,
        painter,
        bar,
        out,
        page,
    };
    widgets(&mut stage);
    others(&mut stage);
}

/// The demo's box, 672 px wide, and the three cards in its middle.
fn widgets(stage: &mut Stage) {
    let demo = Rect::new(114.0, 46.0, 672.0, 468.0);
    let [x, y] = [264.0, 110.0];
    let rgb = [stage.page[0], stage.page[1], stage.page[2]];
    let mut cards = [
        Rect::new(x, y, 176.0, 176.0),
        Rect::new(x + 196.0, y, 176.0, 176.0),
        Rect::new(x, y + 196.0, 372.0, 144.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, at)| {
        let mut card = GlassCard::new(1 + i as u32, at);
        card.page = rgb;
        card
    })
    .collect::<Vec<_>>();
    let boxes: Vec<Rect> = cards.iter().map(|c| c.inside(16.0)).collect();
    let wide = cards[2].inside(20.0);
    let wallpaper = |s: &mut Scene| {
        s.fill(Rect::new(0.0, 0.0, 900.0, 560.0), 0.0, stage_page(rgb));
        let band = |c: u32, a: f64, b: f64| [(a, hex(c, 1.0)), (b, hex(c, 1.0))];
        let stops = [
            band(0x0a_84ff, 0.0, 0.24),
            band(0x5e_5ce6, 0.24, 0.46),
            band(0xbf_5af2, 0.46, 0.66),
            band(0xff_375f, 0.66, 0.84),
            band(0xff_9f0a, 0.84, 1.0),
        ];
        let paint = Paint::Linear(155.0, stops.concat());
        s.items.push(Item::Fill(demo, [24.0; 4], paint));
        let clip = liquid_glass::scene::Group {
            clip: Some((demo, [24.0; 4])),
            ..Default::default()
        };
        s.group(clip, |s| {
            let mut disc = |x: f64, y: f64, d: f64, c: u32| {
                s.fill(Rect::new(x, y, d, d), d / 2.0, hex(c, 1.0));
            };
            disc(demo.x + 0.08 * demo.w, demo.y - 40.0, 160.0, 0xff_d60a);
            let right = demo.x + 0.94 * demo.w - 224.0;
            disc(right, demo.y + 0.38 * demo.h, 224.0, 0x30_d158);
            let low = demo.y + demo.h + 64.0 - 192.0;
            disc(demo.x + 0.22 * demo.w, low, 192.0, 0xff_ffff);
        });
    };
    let content = |engine: &Engine, s: &mut Scene| {
        let light = engine
            .views
            .get(&1)
            .is_some_and(|v| v.layer.tone(&v.make, rgb));
        let ink = if light { [1.0; 3] } else { [0.09; 3] };
        let ink = |a: f64| [ink[0], ink[1], ink[2], a];
        let level = |s: &mut Scene, at: Rect, part: f64, color: Rgba| {
            s.fill(at, 2.0, ink(0.15));
            s.fill(
                Rect {
                    w: at.w * part,
                    ..at
                },
                2.0,
                color,
            );
        };
        // The ring is 9 px wide, inside a box of 72.
        let (b, red) = (boxes[0], hex(0xff_375f, 1.0));
        let middle = [b.x + 36.0, b.y + 36.0];
        let mut ring = |to: f64, color: Rgba| {
            s.items.push(Item::Stroke {
                points: arc(middle, 31.5, -PI / 2.0, -PI / 2.0 + 2.0 * PI * to),
                width: 9.0,
                color,
            });
        };
        ring(1.0, [red[0], red[1], red[2], 0.22]);
        ring(0.7, red);
        for (i, (part, color)) in [(0.82, 0x30_d158), (0.64, 0x30_d158), (0.18, 0xff_375f)]
            .into_iter()
            .enumerate()
        {
            // (Three rows, one at the top, one at the bottom.)
            let y = boxes[1].y + (boxes[1].h - 22.0) / 2.0 * i as f64 + 18.0;
            let at = Rect::new(boxes[1].x, y, boxes[1].w, 4.0);
            level(s, at, part, hex(color, 1.0));
        }
        let cover = Rect::new(wide.x, wide.y + (wide.h - 104.0) / 2.0, 104.0, 104.0);
        let fade = vec![(0.0, hex(0xff_375f, 1.0)), (1.0, hex(0x5e_5ce6, 1.0))];
        s.items
            .push(Item::Fill(cover, [16.0; 4], Paint::Linear(135.0, fade)));
        s.fill(
            Rect::new(cover.x + 14.0, cover.y + 14.0, 34.0, 34.0),
            17.0,
            hex(0xff_d60a, 1.0),
        );
        let x = cover.x + 124.0;
        let at = Rect::new(x, cover.y + 74.0, wide.x + wide.w - x, 4.0);
        level(s, at, 0.38, ink(1.0));
    };
    let mut all: Vec<&mut dyn Component> = cards.iter_mut().map(|c| c as _).collect();
    stage.draw("widgets", 1.0, &mut all, wallpaper, content);
}

fn stage_page([r, g, b]: [f64; 3]) -> Rgba {
    [r, g, b, 1.0]
}

fn others(stage: &mut Stage) {
    let page = stage.page;
    let rgb = [page[0], page[1], page[2]];
    let under = move |s: &mut Scene| {
        s.fill(Rect::new(0.0, 0.0, 900.0, 560.0), 0.0, page);
        for (x, y, w, h, c, r) in [
            (40.0, 60.0, 140.0, 90.0, 0x25_63eb, 20.0),
            (200.0, 40.0, 90.0, 160.0, 0xf5_9e0b, 0.0),
            (330.0, 90.0, 200.0, 24.0, 0xdc_2626, 12.0),
            (560.0, 30.0, 120.0, 120.0, 0x7c_3aed, 60.0),
            (700.0, 60.0, 160.0, 60.0, 0x0e_a5e9, 0.0),
            (40.0, 260.0, 820.0, 4.0, 0x64_748b, 0.0),
            (40.0, 290.0, 820.0, 4.0, 0x64_748b, 0.0),
            (300.0, 240.0, 60.0, 120.0, 0xec_4899, 30.0),
            (560.0, 420.0, 300.0, 40.0, 0x0e_a5e9, 20.0),
            (330.0, 440.0, 100.0, 100.0, 0x16_a34a, 50.0),
        ] {
            s.fill(Rect::new(x, y, w, h), r, hex(c, 1.0));
        }
    };
    let mut dialog = GlassDialog::new(1, WINDOW, rgb);
    dialog.title = Some(stage.words(120.0, 22.0));
    dialog.description = Some(stage.words(300.0, 20.0));
    dialog.answers = vec![
        Answer::new(stage.words(46.0, 22.5), Variant::Quiet),
        Answer::new(stage.words(34.0, 22.5), Variant::Solid),
    ];
    dialog.open(true);
    stage.draw("dialog", 1.0, &mut [&mut dialog], under, |_, _| ());

    let mut fields = [(60.0, 40.0), (180.0, 0.0), (300.0, 90.0)]
        .into_iter()
        .enumerate()
        .map(|(i, (y, w))| {
            let mut it = GlassInput::new(1 + i as u32, [60.0, y], InputSize::Large, rgb);
            it.typed.words = stage.words(w, 24.0);
            it.placeholder = Some(stage.words(110.0, 24.0));
            it
        })
        .collect::<Vec<_>>();
    let under_it = fields[2].under();
    fields[2].messages = vec![Message::new(stage.words(160.0, 20.0), under_it)];
    fields[2].fail(Some(0));
    let mut all: Vec<&mut dyn Component> = fields.iter_mut().map(|f| f as _).collect();
    stage.draw("input", 1.0, &mut all, under, |_, _| ());

    let (less, clear) = (stage.words(63.0, 19.5), stage.words(33.5, 19.5));
    let mut toaster = Toaster::new(1, WINDOW, rgb, less, clear);
    for kind in [Kind::Plain, Kind::Success, Kind::Error] {
        toaster.show(Toast {
            kind,
            title: Some(stage.words(110.0, 19.5)),
            description: Some(stage.words(190.0, 18.0)),
            ..Toast::default()
        });
    }
    stage.draw("toast", 1.5, &mut [&mut toaster], under, |_, _| ());
}
