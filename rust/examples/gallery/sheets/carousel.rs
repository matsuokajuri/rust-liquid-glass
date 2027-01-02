//! Carousel: a row that fades and bends at its ends, and a column.

use std::rc::Rc;

use liquid_glass::components::carousel::{Bend, GlassCarousel, Options, Part, Slide};
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::Engine;
use liquid_glass::scene::{Group, Rect, Rgba, Scene, hex};

use crate::{Kit, Sheet, TOP};

/// Hours of a day: the sky, the sun or the moon and how high it stands, the land.
const HOURS: [(&str, &str, [u32; 4], f64); 7] = [
    (
        "Dawn",
        "05:40",
        [0xf4b8a0, 0xfbe3c8, 0x7a5c7e, 0x4b3b5c],
        0.52,
    ),
    (
        "Morning",
        "08:15",
        [0xbfe0ee, 0xfff3c4, 0x86b074, 0x4f7f52],
        0.34,
    ),
    (
        "Noon",
        "12:00",
        [0x6fb7e9, 0xffe066, 0x7db85a, 0x3f8a4c],
        0.16,
    ),
    (
        "Afternoon",
        "15:30",
        [0x8fc7e8, 0xffd166, 0xa9b665, 0x6c8a3f],
        0.28,
    ),
    (
        "Sunset",
        "19:05",
        [0xe8734a, 0xffd08a, 0x8a3b4a, 0x4a2238],
        0.5,
    ),
    (
        "Dusk",
        "20:20",
        [0x53558f, 0xf3c6d3, 0x353763, 0x1f2142],
        0.4,
    ),
    (
        "Night",
        "23:45",
        [0x131a35, 0xe9ecf5, 0x1d2a4a, 0x0c1226],
        0.2,
    ),
];
/// A slide's caption: its height under the picture, and the corners of the picture.
const CAPTION: f64 = 48.0;
const CORNERS: f64 = 20.0;

struct Carousels {
    /// The row and the column, and the one of them that has the keyboard.
    both: [GlassCarousel; 2],
    keyed: usize,
}

pub fn new(mut kit: Kit<'_>) -> Box<dyn Sheet> {
    let ink = hex(if kit.light { 0x17_17_17 } else { 0xff_ff_ff }, 1.0);
    let faint = hex(if kit.light { 0x73_73_73 } else { 0xa3_a3_a3 }, 1.0);
    let slides = HOURS.map(|(name, time, colors, height)| {
        let (name, time) = (kit.words(name, 13.0, true), kit.words(time, 12.0, false));
        let colors = colors.map(|c| hex(c, 1.0));
        Slide {
            paint: Rc::new(move |[w, h], s| {
                landscape([w, h - CAPTION], colors, height, s);
                name.paint([4.0, h - 36.0], ink, s);
                time.paint([4.0, h - 18.0], faint, s);
            }),
            // (In the column a slide is as tall as the column says.)
            tall: Rc::new(|w| w + CAPTION),
        }
    });

    let row = Options {
        slide: Rc::new(|[w, _]| (0.5 * w).min(280.0)),
        interval: Some(3.0),
        loops: true,
        bend: Some(Bend::default()),
        ..Options::row().fading()
    };
    let column = Options {
        height: 440.0,
        page: 3,
        bend: Some(Bend::default()),
        ..Options::column()
    };
    let both = [(row, 40.0, 560.0), (column, 640.0, 280.0)].map(|(options, x, width)| {
        let id = kit.ids(GlassCarousel::VIEWS);
        let mut c = GlassCarousel::new(id, options, slides.to_vec());
        (c.at, c.width, c.page) = ([x, TOP + 44.0], width, kit.page);
        c
    });
    Box::new(Carousels { both, keyed: 0 })
}

/// A sun over two hills.
fn landscape([w, h]: [f64; 2], [sky, sun, far, near]: [Rgba; 4], height: f64, s: &mut Scene) {
    let whole = Rect::new(0.0, 0.0, w, h);
    let inside = Group {
        clip: Some((whole, [CORNERS; 4])),
        ..Group::default()
    };
    let round = |x: f64, y: f64, r: f64| Rect::new(x - r, y - r, 2.0 * r, 2.0 * r);
    s.group(inside, |s| {
        s.fill(whole, 0.0, sky);
        s.fill(round(0.66 * w, (height + 0.06) * h, 0.11 * w), w, sun);
        s.fill(round(0.24 * w, 1.24 * h, 0.66 * w), w, far);
        s.fill(round(0.86 * w, 1.42 * h, 0.76 * w), w, near);
    });
}

impl Carousels {
    /// The tab key goes through the slides and the controls, of the one and then of the other.
    fn tab(&mut self, back: bool, engine: &mut Engine) {
        let all: Vec<(usize, Part)> = (0..2)
            .flat_map(|i| self.both[i].stops().into_iter().map(move |p| (i, p)))
            .collect();
        let here = all
            .iter()
            .position(|(i, p)| *i == self.keyed && self.both[*i].focused() == Some(*p));
        let next = match (here, back) {
            (None, _) => 0,
            (Some(i), false) => (i + 1) % all.len(),
            (Some(i), true) => (i + all.len() - 1) % all.len(),
        };
        self.both[self.keyed].focus(None, false, engine);
        self.keyed = all[next].0;
        self.both[self.keyed].focus(Some(all[next].1), true, engine);
    }
}

impl Sheet for Carousels {
    fn parts(&self) -> Vec<&dyn Component> {
        self.both.iter().map(|c| c as &dyn Component).collect()
    }

    fn parts_mut(&mut self) -> Vec<&mut dyn Component> {
        let both = self.both.iter_mut();
        both.map(|c| c as &mut dyn Component).collect()
    }

    fn event(&mut self, event: &Event, engine: &mut Engine) {
        if let Event::Key {
            key: Key::Tab,
            down,
            shift,
        } = *event
        {
            if down {
                self.tab(shift, engine);
            }
            return;
        }
        for (i, c) in self.both.iter_mut().enumerate() {
            c.event(event, engine);
            if matches!(event, Event::Down(_)) && c.focused().is_some() {
                self.keyed = i;
            }
        }
    }
}
