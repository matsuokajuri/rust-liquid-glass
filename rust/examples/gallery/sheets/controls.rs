//! Slider, Switch, Checkbox, Slide to Confirm.

use liquid_glass::components::checkbox::{Checkbox, Shaped};
use liquid_glass::components::counter::{GlassCounter, Glyphs};
use liquid_glass::components::range_slider::{RangeSlider, spelled};
use liquid_glass::components::slide_to_confirm::{Mark, Size, SlideToConfirm};
use liquid_glass::components::switch::Switch;
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::Engine;
use liquid_glass::icon::Icon;
use liquid_glass::scene::{Rect, Rgba, Scene, Words, hex};
use liquid_glass::view::Rgb;

use crate::{Kit, Sheet, TOP};

/// How long what a slide sets off takes, in seconds.
const WORK: f64 = 1.6;
const ORANGE: Rgb = [0.976, 0.451, 0.086];
const GREEN: Rgb = [0.133, 0.773, 0.369];
const RED: Rgb = [0.937, 0.267, 0.267];

/// A slide, whether what it sets off works out, and when that is known.
struct Slide {
    part: SlideToConfirm,
    works: bool,
    ends: Option<f64>,
}

struct Controls {
    sliders: Vec<RangeSlider>,
    switches: Vec<Switch>,
    checks: Vec<Checkbox>,
    slides: Vec<Slide>,
    /// What the last of them mirrors: no button, a flat colour with a word on it.
    snooze: Words,
    /// Which of those that can be used has the keyboard, in this order.
    focused: Option<usize>,
}

/// The digits a slider's value rolls in.
fn digits(kit: &mut Kit<'_>, px: f32) -> Glyphs {
    let of: std::collections::BTreeMap<_, _> = "0123456789.,-"
        .chars()
        .map(|c| (c, kit.words(&c.to_string(), px, true)))
        .collect();
    Glyphs {
        em: f64::from(px),
        column: of[&'0'].size[0],
        of,
    }
}

pub fn new(mut kit: Kit<'_>) -> Box<dyn Sheet> {
    let (page, dark) = (kit.page, !kit.light);

    let mut sliders = Vec::new();
    for (i, (name, value, icon, color)) in [
        ("Volume", 64.0, Icon::Volume, None),
        ("Brightness", 35.0, Icon::Sun, Some(ORANGE)),
    ]
    .into_iter()
    .enumerate()
    {
        let mut s = RangeSlider::new([40.0, TOP + 40.0 + 92.0 * i as f64], 340.0, value);
        s.label = Some(kit.words(name, 13.0, true));
        s.counter = Some(GlassCounter::new(
            digits(&mut kit, 13.0),
            value,
            &spelled(value),
            true,
        ));
        s.start_icon = Some(icon);
        (s.color, s.surface, s.dark) = (color, Some(page), dark);
        sliders.push(s);
    }

    let mut switches = Vec::new();
    for (i, (name, more, on, color)) in [
        ("Wi-Fi", "Joined: Home", true, None),
        ("Do not disturb", "Until tomorrow", false, Some(GREEN)),
        ("Aeroplane mode", "Managed by your device", false, None),
    ]
    .into_iter()
    .enumerate()
    {
        let mut s = Switch::new([450.0, TOP + 40.0 + 60.0 * i as f64], on);
        s.label = Some(kit.words(name, 13.0, true));
        s.description = Some(kit.words(more, 12.0, false));
        (s.color, s.surface, s.dark) = (color, Some(page), dark);
        s.disabled = i == 2;
        switches.push(s);
    }

    let mut checks = Vec::new();
    for (i, (name, on, shape)) in [
        ("Keep me signed in", true, Shaped::default()),
        ("Send me the news", false, Shaped::default()),
        ("I have read the terms", false, Shaped::Circle),
    ]
    .into_iter()
    .enumerate()
    {
        let mut c = Checkbox::new([720.0, TOP + 44.0 + 60.0 * i as f64], on);
        c.label = Some(kit.words(name, 13.0, true));
        (c.shape, c.surface, c.dark) = (shape, Some(page), dark);
        checks.push(c);
    }

    let mut slides = Vec::new();
    for (at, width, size, px, [label, during, after], works) in [
        (
            [40.0, TOP + 280.0],
            340.0,
            Size::Lg,
            15.0,
            ["Slide to pay", "Paying…", "Paid"],
            true,
        ),
        (
            [40.0, TOP + 380.0],
            340.0,
            Size::Lg,
            15.0,
            [
                "Slide to delete",
                "Deleting…",
                "Still in use: nothing deleted",
            ],
            false,
        ),
        (
            [600.0, TOP + 356.0],
            300.0,
            Size::Xl,
            20.0,
            ["Slide to stop", "", "Stopped"],
            true,
        ),
    ] {
        let words = kit.words(label, px, true);
        let mut s = SlideToConfirm::new(kit.id(), at, width, words);
        (s.size, s.page, s.dark) = (size, page, dark);
        s.pending_label = (!during.is_empty()).then(|| kit.words(during, px, true));
        let after = Some(kit.words(after, px, true));
        if works {
            s.success_label = after;
        } else {
            (s.error_label, s.fill_color) = (after, RED);
        }
        s.reset_after = 2.0;
        if size == Size::Xl {
            // Its thumb mirrors the orange pill above it, and bends the label alone.
            (s.mirror, s.fill) = (true, false);
            s.mark = Some(Mark::Square(28.0, 6.0));
            (s.fill_color, s.fill_ink) = if dark {
                ([1.0; 3], [0.09; 3])
            } else {
                ([0.09; 3], [1.0; 3])
            };
        }
        slides.push(Slide {
            part: s,
            works,
            ends: None,
        });
    }
    Box::new(Controls {
        sliders,
        switches,
        checks,
        slides,
        snooze: kit.words("Snooze", 20.0, true),
        focused: None,
    })
}

impl Controls {
    /// Tab brings the keyboard to the next of them, Shift and Tab to the one before.
    fn tab(&mut self, back: bool) {
        let usable = self.switches.iter().filter(|s| !s.disabled).count();
        let count = self.sliders.len() + usable + self.checks.len() + self.slides.len();
        let to = match self.focused {
            None if back => count - 1,
            None => 0,
            Some(i) if back => (i + count - 1) % count,
            Some(i) => (i + 1) % count,
        };
        self.focused = Some(to);
        let mut at = 0..;
        let mut mine = || at.next() == Some(to);
        for s in &mut self.sliders {
            if mine() { s.focus(true) } else { s.blur() }
        }
        for s in self.switches.iter_mut().filter(|s| !s.disabled) {
            if mine() { s.focus(true) } else { s.blur() }
        }
        for c in &mut self.checks {
            if mine() { c.focus(true) } else { c.blur() }
        }
        for s in &mut self.slides {
            if mine() {
                s.part.focus(true);
            } else {
                s.part.blur();
            }
        }
    }
}

impl Sheet for Controls {
    fn parts(&self) -> Vec<&dyn Component> {
        let sliders = self.sliders.iter().map(|s| s as &dyn Component);
        let switches = self.switches.iter().map(|s| s as &dyn Component);
        let checks = self.checks.iter().map(|c| c as &dyn Component);
        let slides = self.slides.iter().map(|s| &s.part as &dyn Component);
        sliders
            .chain(switches)
            .chain(checks)
            .chain(slides)
            .collect()
    }

    fn parts_mut(&mut self) -> Vec<&mut dyn Component> {
        let sliders = self.sliders.iter_mut().map(|s| s as &mut dyn Component);
        let switches = self.switches.iter_mut().map(|s| s as &mut dyn Component);
        let checks = self.checks.iter_mut().map(|c| c as &mut dyn Component);
        let slides = self
            .slides
            .iter_mut()
            .map(|s| &mut s.part as &mut dyn Component);
        sliders
            .chain(switches)
            .chain(checks)
            .chain(slides)
            .collect()
    }

    fn event(&mut self, event: &Event, engine: &mut Engine) {
        if let Event::Key {
            key: Key::Tab,
            down: true,
            shift,
        } = event
        {
            return self.tab(*shift);
        }
        if matches!(event, Event::Down(_)) {
            self.focused = None;
        }
        for part in self.parts_mut() {
            part.event(event, engine);
        }
    }

    fn live(&mut self, now: f64, _: &mut Engine) -> bool {
        for s in &mut self.slides {
            if s.part.take_confirm() {
                s.ends = Some(now + WORK);
            }
            if s.ends.is_some_and(|at| at <= now) {
                s.ends = None;
                if s.works {
                    s.part.succeed();
                } else {
                    s.part.fail();
                }
            }
        }
        self.slides.iter().any(|s| s.ends.is_some())
    }

    fn scenery(&self, s: &mut Scene, _: Rgba, _: [f64; 2]) {
        let snooze = Rect::new(600.0, TOP + 248.0, 300.0, 96.0);
        s.fill(snooze, 48.0, hex(0x00f9_7316, 1.0));
        let [w, h] = self.snooze.size;
        let at = [
            snooze.x + (snooze.w - w) / 2.0,
            snooze.y + (snooze.h - h) / 2.0,
        ];
        self.snooze.paint(at, [1.0; 4], s);
    }
}
