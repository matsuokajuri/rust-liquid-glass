//! `GlassBadge` (glass-badge.tsx): a small tinted glass drop with text flowing through it ("New ▪ New ▪ …"). The text
//! is drawn beneath the glass, so the rim bends the letters as they pass; what the badge hangs on shows through,
//! softly blurred.

use super::tabs::{resolved, rgb};
use super::{Component, Event, Tick};
use crate::engine::{Engine, Id, View};
use crate::layer::{Host, Make};
use crate::scene::{Item, Owner, Rect, Rgba, Scene, Words, hex, with_alpha};
use crate::spring::unit;
use crate::view::{Droplet, Lens, Refraction, Rgb, Tuning};

const OPTION_UNITS: f64 = 80.0;
const OPTICS: f64 = (OPTION_UNITS * 1.35) / 120.0;
/// Under a pointer on what it hangs on the text goes on this much faster, and how soon.
const HOVER_SPEED: f64 = 3.5;
const HOVER_ACCEL: f64 = 1.6;
/// The canvas past the badge, at its sides and above it.
const PAD: [f64; 2] = [6.0, 8.0];
/// From one text to the next, and the square between them.
const GAP: f64 = 12.0;
const DOT: f64 = 4.0;
/// A badge in its own colour (more tint than a clear button's) mirrors nothing.
const MIRRORS: f64 = 0.6;

pub struct GlassBadge {
    pub id: Id,
    /// Its top left corner, and its size (`h-[22px] w-16`).
    pub at: [f64; 2],
    pub size: [f64; 2],
    /// Its text, in 12 px and weight 600. The middle of its picture's height is where a canvas has the middle of the
    /// text (`textBaseline = 'middle'`): halfway up the em square, not halfway between ascent and descent.
    pub text: Words,
    /// The same text drawn a little further to the right: with three of them, by a quarter, a half and three quarters
    /// of a device px. That is how finely a browser sets a letter between two px. So the text stays sharp as it flows;
    /// without them its one picture is moved by fractions of a px, which softens it.
    pub steps: Vec<Words>,
    /// Its own colour (the CSS background), the text's, and the squares'; the text's where that is not said.
    pub fill: Rgba,
    pub ink: Rgba,
    pub dot: Option<Rgba>,
    /// Loops per second at rest.
    pub speed: f64,
    /// Opacity of its colour over what lies behind it (0 to 1).
    pub tint: f64,
    /// The box it hangs on, and its corners (the nearest positioned parent): a pointer there speeds the text up.
    pub parent: Option<(Rect, f64)>,
    /// What that box paints is between [`Owner::Part`] with this number: it is all that shows through the badge.
    /// Without it, all the page does.
    pub part: Option<Id>,
    /// The colour of the page under it all.
    pub page: Rgb,
    offset: f64,
    rate: f64,
    hovered: bool,
    /// A pointer is down, here. The badge takes no events (`pointer-events: none`): it lights up when one is over it.
    held: Option<[f64; 2]>,
    still: bool,
}

impl GlassBadge {
    pub fn new(id: Id, text: Words) -> Self {
        Self {
            id,
            at: [0.0; 2],
            size: [64.0, 22.0],
            text,
            steps: Vec::new(),
            fill: hex(0x32_91_ff, 1.0),
            ink: [1.0; 4],
            dot: None,
            speed: 0.4,
            tint: 0.82,
            parent: None,
            part: None,
            page: [1.0; 3],
            offset: 0.0,
            rate: 1.0,
            hovered: false,
            held: None,
            still: false,
        }
    }

    pub fn rect(&self) -> Rect {
        Rect::new(self.at[0], self.at[1], self.size[0], self.size[1])
    }

    /// Where its text starts, in loops: two badges side by side need not go in step.
    pub fn flow_from(&mut self, loops: f64) {
        self.offset = loops;
    }

    /// How many loops the text has gone since the start, and how fast it goes, in its speed at rest.
    pub fn flow(&self) -> [f64; 2] {
        [self.offset, self.rate]
    }

    fn look(&self, host: &Host) -> Option<Lens> {
        let (w, h) = (host.w, host.h);
        if w < 2.0 || h < 2.0 {
            return None;
        }
        let surface = rgb(resolved(with_alpha(self.page, 1.0)));
        let below = (h * 0.9 + 6.0).round();
        let at = self.rect();
        Some(Lens {
            left: -PAD[0],
            top: -PAD[1],
            width: w + 2.0 * PAD[0],
            height: h + PAD[1] + below,
            room: [0.0; 2],
            unit: h / OPTION_UNITS,
            cx: PAD[0] + w / 2.0,
            cy: PAD[1] + h / 2.0,
            hx: w / 2.0,
            hy: h / 2.0,
            radius: 999.0,
            corners: None,
            body_x: 0.0,
            droplet: Droplet::default(),
            droplets: Vec::new(),
            blob: None,
            face: None,
            frame: None,
            bevel: OPTION_UNITS * 0.42,
            band: 0.0,
            shadow: 0.1,
            shadow_softness: 30.0 * OPTICS,
            shadow_offset: 12.0 * OPTICS,
            shadow_flush: false,
            strength: 1.0,
            color: surface,
            surface,
            edge_clear: 0.0,
            border: None,
            border_alpha: 1.0,
            border_width: 1.0,
            outline: None,
            refraction: Some(Refraction {
                refract: 22.0 * OPTICS,
                magnify: 0.1,
                dispersion: 0.12,
                blur_center: 0.0,
                blur_edge: 2.2,
                frost: 0.0,
                blur: 0.0,
                blur_mix: 1.0,
                radial: 0.0,
                bezel: None,
                tab: None,
            }),
            reflection: (self.tint <= MIRRORS).then_some(h),
            tune: Tuning::default(),
            cursor_light: true,
            pointer_light: true,
            glow: None,
            screen: [at.x + w / 2.0, at.y + h / 2.0],
            scale: 1.0,
            stretched: [1.0; 2],
            aside: [0.0; 2],
            lifted: 0.0,
        })
    }

    /// The text, its first letter at `x`.
    fn word(&self, x: f64, m: &Lens, dpr: f64, back: &mut Scene) {
        // Up and down it goes by whole px, as a browser's line of text does.
        let top = PAD[1] + m.hy + 0.5 - self.text.size[1] / 2.0;
        let top = (top * dpr - 0.5).ceil() / dpr;
        if self.steps.is_empty() {
            return self.text.paint([x, top], self.ink, back);
        }
        let n = self.steps.len() + 1;
        let at = (x * dpr * n as f64 + 0.5).floor();
        let step = at.rem_euclid(n as f64);
        let words = (step as usize).checked_sub(1).map(|i| &self.steps[i]);
        let whole = (at - step) / n as f64 / dpr;
        words
            .unwrap_or(&self.text)
            .paint([whole, top], self.ink, back);
    }

    /// What is beneath the glass, in the canvas's own px.
    fn beneath(&self, m: &Lens, dpr: f64) -> Vec<Item> {
        let mut back = Scene::default();
        let all = Rect::new(0.0, 0.0, m.width, m.height);
        back.fill(all, 0.0, with_alpha(m.surface, 1.0));
        // What lies behind it, at a quarter of its size: a cheap blur.
        back.items.push(match self.part {
            Some(part) => Item::Part(part, 4.0),
            None => Item::Page(4.0),
        });
        let [r, g, b, _] = resolved(self.fill);
        back.fill(all, 0.0, [r, g, b, unit(self.tint)]);
        let (w, h) = (2.0 * m.hx, 2.0 * m.hy);
        let wide = self.text.size[0];
        if self.still {
            self.word(PAD[0] + (w - wide) / 2.0, m, dpr, &mut back);
            return back.items;
        }
        let each = wide + GAP;
        let mut x = -((self.offset % 1.0) * each) - each;
        while x < w + each {
            self.word(PAD[0] + x + 6.0, m, dpr, &mut back);
            let dot = Rect::new(PAD[0] + x - 2.0, PAD[1] + h / 2.0 - 1.5, DOT, DOT);
            back.fill(dot, 0.0, self.dot.unwrap_or(self.ink));
            x += each;
        }
        back.items
    }
}

impl Component for GlassBadge {
    /// It only looks on: what happens is for what is under it, and it never takes an event for itself.
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        match *event {
            Event::Move(at) => {
                engine.pointer(at);
                self.held = self.held.map(|_| at);
                self.hovered = self.parent.is_some_and(|(r, corners)| {
                    let round = corners.min(r.w / 2.0).min(r.h / 2.0);
                    let [x, y] = r.middle();
                    let dx = ((at[0] - x).abs() - r.w / 2.0 + round).max(0.0);
                    let dy = ((at[1] - y).abs() - r.h / 2.0 + round).max(0.0);
                    r.has(at) && dx.hypot(dy) <= round.max(1e-6)
                });
            }
            Event::Gone => {
                engine.pointer_gone();
                self.hovered = false;
            }
            Event::Down(at) => self.held = Some(at),
            Event::Up(_) => {
                self.held = None;
                if let Some(view) = engine.views.get_mut(&self.id) {
                    view.light.press = false;
                }
            }
            _ => {}
        }
        false
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let make = Make {
            swell: false,
            ..Make::default()
        };
        let view = engine
            .views
            .entry(self.id)
            .or_insert_with(|| View::new(make.clone()));
        (view.make, view.pull, view.own, view.visible) = (make, false, false, true);
        view.host = Some(Host::of(self.rect(), [self.size[1] / 2.0; 4], self.page));
        self.still = tick.still;
        if tick.still {
            // (The light of a press comes on the frame after the one that finds it.)
            return self.held.is_some() && !view.light.press;
        }
        let to = if self.hovered { HOVER_SPEED } else { 1.0 };
        self.rate += (to - self.rate) * (tick.dt * HOVER_ACCEL).min(1.0);
        self.offset += tick.dt * self.speed * self.rate;
        true
    }

    fn shape(&mut self, engine: &mut Engine) {
        let Some(view) = engine.views.get_mut(&self.id) else {
            return;
        };
        view.lens = view.host.and_then(|h| self.look(&h));
        if let (Some(at), Some(m)) = (self.held, &view.lens) {
            view.light.press_at(at, m);
        }
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let Some(m) = engine.views.get(&self.id).and_then(|v| v.lens.as_ref()) else {
            return;
        };
        scene.within(Owner::Host(self.id), |s| s.glass(self.id));
        scene.backs.insert(self.id, self.beneath(m, engine.dpr));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn badge() -> (GlassBadge, Engine) {
        let mut b = GlassBadge::new(1, Words::whole(0, [24.0, 15.0], "New"));
        b.at = [100.0, 50.0];
        b.parent = Some((Rect::new(0.0, 50.0, 160.0, 100.0), 30.0));
        (b, Engine::default())
    }

    #[test]
    fn hover_of_what_it_hangs_on_speeds_it_up() {
        let (mut b, mut e) = badge();
        let run = |b: &mut GlassBadge, e: &mut Engine| {
            for i in 0..600 {
                e.frame_with(f64::from(i) / 60.0, &mut [b]);
            }
        };
        assert!(!b.event(&Event::Move([80.0, 100.0]), &mut e));
        run(&mut b, &mut e);
        assert!((b.flow()[1] - HOVER_SPEED).abs() < 1e-3);
        // In the corner that its round leaves free it is not over the parent.
        b.event(&Event::Move([2.0, 52.0]), &mut e);
        run(&mut b, &mut e);
        assert!((b.flow()[1] - 1.0).abs() < 1e-3);
    }

    #[test]
    fn press_lights_it_though_it_takes_no_events() {
        let (mut b, mut e) = badge();
        e.frame_with(0.0, &mut [&mut b]);
        assert!(!b.event(&Event::Down([120.0, 60.0]), &mut e));
        e.frame_with(0.016, &mut [&mut b]);
        assert!(e.views[&1].light.press);
        b.event(&Event::Up([120.0, 60.0]), &mut e);
        assert!(!e.views[&1].light.press);
    }

    /// Between two px the picture is another one, and each goes on whole px.
    #[test]
    fn flowing_text_is_set_by_quarters() {
        let (mut b, mut e) = badge();
        b.steps = (1..4)
            .map(|i| Words::whole(i, [24.0, 15.0], "New"))
            .collect();
        e.dpr = 2.0;
        e.frame_with(0.0, &mut [&mut b]);
        let m = e.views[&1].lens.clone().expect("its glass");
        for (x, picture, at) in [(10.0, 0, 10.0), (10.13, 1, 10.0), (10.45, 0, 10.5)] {
            let mut s = Scene::default();
            b.word(x, &m, e.dpr, &mut s);
            let Some(Item::Ink(id, r, _)) = s.items.first() else {
                panic!("no word");
            };
            assert_eq!((*id, r.x), (picture, at));
            assert_eq!((r.y * e.dpr).fract(), 0.0);
        }
    }

    #[test]
    fn still_text_is_centred_and_alone() {
        let (mut b, mut e) = badge();
        e.still = true;
        assert!(!e.frame_with(0.0, &mut [&mut b]));
        let mut s = Scene::default();
        b.paint(&e, &mut s);
        let words: Vec<_> = s.backs[&1]
            .iter()
            .filter_map(|i| match i {
                Item::Ink(_, r, _) => Some(*r),
                _ => None,
            })
            .collect();
        assert_eq!(words.len(), 1);
        assert_eq!(words[0].x, PAD[0] + 20.0);
    }
}
