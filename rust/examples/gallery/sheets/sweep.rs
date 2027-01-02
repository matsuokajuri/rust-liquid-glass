//! Sweep: a page that turns behind a wave, and one that only leans.

use liquid_glass::components::Component;
use liquid_glass::components::button::{ButtonSize, GlassButton};
use liquid_glass::components::gather::{self, Keep, RunId};
use liquid_glass::components::sweep::{
    Call, Control, Look, Numbers, Picture, Place, Side, Sweep, sweep_from,
};
use liquid_glass::components::tabs::{GlassTabs, TabOption, TabsSize};
use liquid_glass::engine::Engine;
use liquid_glass::scene::{Owner, Rect, Rgba, Scene, Words, hex};
use liquid_glass::swap::Shown;
use liquid_glass::view::Rgb;

use crate::{Kit, Sheet, TOP};

const SIDES: [(&str, Side); 5] = [
    ("Top", Side::Top),
    ("Bottom", Side::Bottom),
    ("Left", Side::Left),
    ("Right", Side::Right),
    ("Button", Side::Center),
];

/// Four colours each, from the back of the wave to its front. None: the kit's own.
const SETS: [(&str, &[u32]); 5] = [
    ("Kit", &[]),
    (
        "Green",
        &[0x000d_4d1e, 0x003f_ae2a, 0x0086_d44a, 0x00e4_f5dc],
    ),
    (
        "Ocean",
        &[0x0018_c8ff, 0x002f_6bff, 0x005b_3dff, 0x0019_e0c4],
    ),
    (
        "Sunset",
        &[0x00ff_c233, 0x00ff_7a2f, 0x00ff_3d6e, 0x00b4_5cff],
    ),
    (
        "Candy",
        &[0x00ff_5ac8, 0x00ff_c233, 0x0030_d5ff, 0x008a_5cff],
    ),
];

/// How long what the page waits for takes, in seconds.
const WORK: f64 = 0.3;

struct Pages {
    from: GlassTabs,
    colors: GlassTabs,
    /// Turn the page, turn it behind the band, lean it.
    buttons: [GlassButton; 3],
    sweep: Sweep,
    /// Which of them was pressed, and when what the page waits for is done.
    pressed: usize,
    ends: Option<f64>,
    lean: Option<RunId>,
    /// The page that is there, and what each says.
    shown: usize,
    words: [[Words; 2]; 2],
    page: Rgb,
    light: bool,
}

pub fn new(mut kit: Kit<'_>) -> Box<dyn Sheet> {
    let (page, light) = (kit.page, kit.light);
    let middle = kit.window[0] / 2.0;
    let mut choice = |names: &[&str], y: f64| {
        let named = names
            .iter()
            .map(|t| TabOption::new(kit.words(t, 13.0, true)));
        let named = named.collect();
        let mut t = GlassTabs::new(kit.id(), kit.id(), named, Some(0));
        t.size = TabsSize::Small;
        (t.page, t.dark) = (page, Some(!light));
        t.at = [(middle - t.rect().w / 2.0).round(), TOP + y];
        t
    };
    let from = choice(&SIDES.map(|(name, _)| name), 40.0);
    let colors = choice(&SETS.map(|(name, _)| name), 88.0);
    let mut buttons = ["Turn the page", "With the band", "Only lean it"].map(|name| {
        let label = Shown::Text(kit.words(name, 15.0, true));
        let mut b = GlassButton::new(kit.id(), ButtonSize::Large, label);
        b.page = page;
        b
    });
    let all: f64 = buttons.iter().map(|b| b.rect().w + 16.0).sum();
    let mut x = (middle - (all - 16.0) / 2.0).round();
    for b in &mut buttons {
        b.at = [x, TOP + 210.0];
        x += b.rect().w + 16.0;
    }
    let words = [
        [
            "Page one",
            "The wave bends the page as it passes, and the next one is behind it.",
        ],
        [
            "Page two",
            "Turn it back, from another side or in other colours.",
        ],
    ]
    .map(|[name, text]| [kit.words(name, 36.0, true), kit.words(text, 15.0, false)]);
    Box::new(Pages {
        from,
        colors,
        buttons,
        sweep: Sweep::default(),
        pressed: 0,
        ends: None,
        lean: None,
        shown: 0,
        words,
        page,
        light,
    })
}

impl Pages {
    fn place(&self) -> Place {
        let at = self.buttons[self.pressed].rect();
        Place {
            at,
            radius: at.h / 2.0,
        }
    }

    fn turn(&mut self, now: f64, engine: &mut Engine) {
        let control = Control {
            place: self.place(),
            ..Control::default()
        };
        let side = SIDES[self.from.value().unwrap_or(0)].1;
        let colors = SETS[self.colors.value().unwrap_or(0)].1;
        let call = Call {
            colors: Some(colors.iter().map(|c| rgb(*c)).collect()),
            ground: self.page,
            dark: !self.light,
            ..sweep_from(&control, side, engine.window, 0.0)
        };
        let band = (self.pressed == 1).then(|| Numbers {
            look: Look::Band,
            ..Numbers::default()
        });
        if self.sweep.play(engine, now, call, band) {
            self.ends = Some(now + WORK);
        } else {
            // (Nothing plays: under reduced motion, the page just turns.)
            self.shown = 1 - self.shown;
        }
    }
}

fn rgb(color: u32) -> Rgb {
    let [r, g, b, _] = hex(color, 1.0);
    [r, g, b]
}

impl Sheet for Pages {
    fn parts(&self) -> Vec<&dyn Component> {
        let [turn, band, lean] = &self.buttons;
        vec![&self.from, &self.colors, turn, band, lean, &self.sweep]
    }

    fn parts_mut(&mut self) -> Vec<&mut dyn Component> {
        let [turn, band, lean] = &mut self.buttons;
        vec![
            &mut self.from,
            &mut self.colors,
            turn,
            band,
            lean,
            &mut self.sweep,
        ]
    }

    /// The sweep, while it is on: it goes over everything, and nothing under it takes a press.
    fn open(&self) -> Option<usize> {
        self.sweep.playing().then_some(5)
    }

    fn live(&mut self, now: f64, engine: &mut Engine) -> bool {
        // The frame before this one was the old page's last.
        if self.sweep.asks() {
            self.shown = 1 - self.shown;
            self.sweep.turned(engine, now, Picture::Painted);
        }
        if self.ends.is_some_and(|at| at <= now) {
            self.ends = None;
            self.sweep.done(now);
        }
        for i in 0..3 {
            if self.buttons[i].presses() == 0 || self.sweep.playing() {
                continue;
            }
            self.pressed = i;
            if i < 2 {
                self.turn(now, engine);
                continue;
            }
            let Place { at, radius } = self.place();
            let options = gather::Options {
                keep: Some(Keep::new(at, radius)),
                ..gather::Options::default()
            };
            let page = engine.page(now);
            self.lean = engine.gather.gather_page(page, at.middle(), options);
        }
        self.ends.is_some()
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        self.from.paint(engine, scene);
        self.colors.paint(engine, scene);
        // What was pressed is in no picture of the page while it turns, and a ring comes out from under it.
        let (playing, over) = (self.sweep.playing(), self.sweep.holds());
        for (i, button) in self.buttons.iter().enumerate() {
            if !playing || i != self.pressed {
                button.paint(engine, scene);
            } else if !over {
                scene.within(Owner::Skip, |s| button.paint(engine, s));
            }
        }
        if let Some(lean) = self.lean {
            engine.gather.paint(lean, scene);
        }
        self.sweep.paint(engine, scene);
        if over {
            self.buttons[self.pressed].paint(engine, scene);
        }
    }

    fn scenery(&self, s: &mut Scene, ink: Rgba, [w, h]: [f64; 2]) {
        let second = self.shown == 1;
        let (at, color) = if second {
            (Rect::new(0.0, TOP + 300.0, w, h), 0x000e_a5e9)
        } else {
            (Rect::new(0.0, TOP + 440.0, w, h), 0x00f5_9e0b)
        };
        s.fill(at, 0.0, hex(color, 0.9));
        for i in 0..6 {
            let x = w / 2.0 - 340.0 + 120.0 * f64::from(i);
            let round = if second { 40.0 } else { 12.0 };
            s.fill(
                Rect::new(x, TOP + 400.0, 80.0, 80.0),
                round,
                hex(color, 1.0),
            );
        }
        let mut y = TOP + 288.0;
        for words in &self.words[self.shown] {
            words.paint([((w - words.size[0]) / 2.0).round(), y], ink, s);
            y += 56.0;
        }
    }
}
