//! What a carousel paints: the slides with what lies over their ends, and the controls.

use std::rc::Rc;

use super::bend::{Cut, Ends, LAYERS};
use super::{
    DISABLED, DOTS, Disc, GLYPH, GlassCarousel, ICON, NEXT, PLAY, PREVIOUS, Part, RING, Stage, TWIN,
};
use crate::engine::{Engine, Id, View};
use crate::layer::Drops;
use crate::scene::{CLEAR, Group, Item, Matrix, Owner, Paint, Rect, Rgba, Scene, hex};
use crate::spring::{Tempo, unit};
use crate::swap::piece;

const BLACK: Rgba = [0.0, 0.0, 0.0, 1.0];
/// Text on dark glass, and on light glass (`neutral-900`).
const ON_DARK: Rgba = [1.0; 4];
const ON_LIGHT: Rgba = hex(0x17_17_17, 1.0);

/// An icon on a box of 24: its outlines, and how thick they are drawn.
type Glyph = (Vec<Vec<[f64; 2]>>, f64);

/// The arrow of a step: to the slide before or the one after, up and down in a vertical carousel.
fn chevron(vertical: bool, after: bool) -> Glyph {
    let points = match (vertical, after) {
        (false, false) => [[15.0, 18.0], [9.0, 12.0], [15.0, 6.0]],
        (false, true) => [[9.0, 18.0], [15.0, 12.0], [9.0, 6.0]],
        (true, false) => [[18.0, 15.0], [12.0, 9.0], [6.0, 15.0]],
        (true, true) => [[6.0, 9.0], [12.0, 15.0], [18.0, 9.0]],
    };
    (vec![points.to_vec()], 1.75)
}

// Play and pause are Hugeicons' PlayIcon and PauseIcon (the free set, MIT): where each begins, and its curves.
const PLAY_AT: [f64; 2] = [18.8906, 12.846];
const PLAY_CURVES: [[f64; 6]; 9] = [
    [18.5371, 14.189, 16.8667, 15.138, 13.5257, 17.0361],
    [10.296, 18.8709, 8.6812, 19.7884, 7.37983, 19.4196],
    [6.8418, 19.2671, 6.35159, 18.9776, 5.95624, 18.5787],
    [5.0, 17.6139, 5.0, 15.7426, 5.0, 12.0],
    [5.0, 8.2574, 5.0, 6.3861, 5.95624, 5.42132],
    [6.35159, 5.02245, 6.8418, 4.73288, 7.37983, 4.58042],
    [8.6812, 4.21165, 10.296, 5.12907, 13.5257, 6.96393],
    [16.8667, 8.86197, 18.5371, 9.811, 18.8906, 11.154],
    [19.0365, 11.7084, 19.0365, 12.2916, 18.8906, 12.846],
];
const PAUSE_AT: [f64; 2] = [4.0, 7.0];
const PAUSE_CURVES: [[f64; 6]; 9] = [
    [4.0, 5.58579, 4.0, 4.87868, 4.43934, 4.43934],
    [4.87868, 4.0, 5.58579, 4.0, 7.0, 4.0],
    [8.41421, 4.0, 9.12132, 4.0, 9.56066, 4.43934],
    [10.0, 4.87868, 10.0, 5.58579, 10.0, 7.0],
    // (A straight side.)
    [10.0, 7.0, 10.0, 17.0, 10.0, 17.0],
    [10.0, 18.4142, 10.0, 19.1213, 9.56066, 19.5607],
    [9.12132, 20.0, 8.41421, 20.0, 7.0, 20.0],
    [5.58579, 20.0, 4.87868, 20.0, 4.43934, 19.5607],
    [4.0, 19.1213, 4.0, 18.4142, 4.0, 17.0],
];

/// A closed outline of curves, cut into short lines.
fn outline(from: [f64; 2], curves: &[[f64; 6]], right: f64) -> Vec<[f64; 2]> {
    const CUTS: usize = 16;
    let mut at = from;
    let mut points = vec![[from[0] + right, from[1]]];
    for [ax, ay, bx, by, x, y] in curves {
        for i in 1..=CUTS {
            let t = i as f64 / CUTS as f64;
            let s = 1.0 - t;
            let (a, b, c, d) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
            points.push([
                a * at[0] + b * ax + c * bx + d * x + right,
                a * at[1] + b * ay + c * by + d * y,
            ]);
        }
        at = [*x, *y];
    }
    points.push(points[0]);
    points
}

/// What the play button shows while the carousel stands still, and while it turns.
fn glyph(playing: bool) -> Glyph {
    let all = if playing {
        vec![
            outline(PAUSE_AT, &PAUSE_CURVES, 0.0),
            outline(PAUSE_AT, &PAUSE_CURVES, 10.0),
        ]
    } else {
        vec![outline(PLAY_AT, &PLAY_CURVES, 0.0)]
    };
    (all, 1.5)
}

/// Draws an icon with its middle at `at`.
fn draw((lines, width): &Glyph, at: [f64; 2], color: Rgba, scene: &mut Scene) {
    let k = GLYPH / 24.0;
    for line in lines {
        scene.items.push(Item::Stroke {
            points: line
                .iter()
                .map(|[x, y]| [at[0] + (x - 12.0) * k, at[1] + (y - 12.0) * k])
                .collect(),
            width: width * k,
            color,
        });
    }
}

/// The same with its opacity put on all of it at once.
fn clear(opacity: f64) -> Group {
    Group {
        opacity,
        ..Group::default()
    }
}

impl GlassCarousel {
    /// Nothing at both ends, all of it from `from` to `to` px on.
    fn ends_out(&self, long: f64, from: f64, to: f64) -> Paint {
        let (a, b) = (from / long.max(1e-9), to / long.max(1e-9));
        Paint::Linear(
            if self.options.vertical { 180.0 } else { 90.0 },
            vec![(a, CLEAR), (b, BLACK), (1.0 - b, BLACK), (1.0 - a, CLEAR)],
        )
    }

    pub(super) fn paint_slides(&self, scene: &mut Scene) {
        let (w, upright) = (self.places.window, self.options.vertical);
        let [long, _] = self.ways([w.w, w.h]);
        if self.shown.is_empty() || long <= 0.0 {
            return;
        }
        let cut = self.cut();
        let room = self.room(cut.as_ref());
        let frame = if upright {
            Rect::new(w.x - room, w.y, w.w + 2.0 * room, w.h)
        } else {
            Rect::new(w.x, w.y - room, w.w, w.h + 2.0 * room)
        };
        let fade = self.options.fade.as_ref();
        let edge = fade.map_or(0.0, |f| (f.edge)(self.root_size()));
        let faded = Group {
            mask: fade
                .map(|_| (frame, self.ends_out(long, 0.0, edge)))
                .into_iter()
                .collect(),
            ..Group::default()
        };
        scene.group(faded, |s| {
            self.paint_window(cut.as_ref(), long, s);
            self.paint_ends(cut.as_ref(), s);
            if let Some(f) = fade.filter(|f| f.blur > 0.0 && self.blurs()) {
                self.paint_blur(frame, edge, f.blur, s);
            }
        });
    }

    /// The slides in their window, which is cut where the glass on the ends begins.
    fn paint_window(&self, cut: Option<&Cut>, long: f64, scene: &mut Scene) {
        let w = self.places.window;
        let corners = self.options.corners;
        let window = Group {
            clip: Some((w, [corners; 4])),
            mask: cut
                .map(|c| (w, self.ends_out(long, c.hand, c.now)))
                .into_iter()
                .collect(),
            ..Group::default()
        };
        let size = self.face();
        scene.group(window, |s| {
            for (i, (slide, shown)) in self.slides.iter().zip(&self.shown).enumerate() {
                let at = self.home(i);
                let slid = if self.options.vertical {
                    [0.0, shown.slid]
                } else {
                    [shown.slid, 0.0]
                };
                let face = Matrix::about(at.middle(), [shown.scale; 2], slid);
                let reach = Rect::new(at.x + slid[0], at.y + slid[1], at.w, at.h);
                if reach.x >= w.x + w.w
                    || reach.y >= w.y + w.h
                    || reach.x + reach.w <= w.x
                    || reach.y + reach.h <= w.y
                {
                    continue;
                }
                let how = Group {
                    matrix: face.then(&Matrix::shift(at.x, at.y)),
                    opacity: shown.opacity,
                    ..Group::default()
                };
                s.group(how, |s| (slide.paint)(size, s));
            }
        });
        // (Under the glass the window's mask takes the ring away.)
        if self.ring && self.focus == Some(Part::Row) && cut.is_none() {
            scene.line(w.grown(4.0), corners + 4.0, 2.0, self.options.ring);
        }
    }

    fn paint_ends(&self, cut: Option<&Cut>, scene: &mut Scene) {
        let (Some(cut), Some(sheet), Some(sides)) = (cut, &self.sheet, self.ends()) else {
            return;
        };
        scene.items.push(Item::Own(Rc::new(Ends {
            sheet: sheet.clone(),
            made: self.made.clone(),
            sides: sides.to_vec(),
            soft: cut.soft(),
        })));
    }

    /// The ends' blur: every layer shows in its own band, and blurs twice as much as the one inside it.
    fn paint_blur(&self, frame: Rect, edge: f64, blur: f64, scene: &mut Scene) {
        let upright = self.options.vertical;
        for second in [false, true] {
            let (at, angle) = match (upright, second) {
                (false, false) => (Rect::new(frame.x, frame.y, edge, frame.h), 270.0),
                (false, true) => {
                    let x = frame.x + frame.w - edge;
                    (Rect::new(x, frame.y, edge, frame.h), 90.0)
                }
                (true, false) => (Rect::new(frame.x, frame.y, frame.w, edge), 0.0),
                (true, true) => {
                    let y = frame.y + frame.h - edge;
                    (Rect::new(frame.x, y, frame.w, edge), 180.0)
                }
            };
            for i in 0..LAYERS {
                let band = |k: usize| k as f64 / LAYERS as f64;
                scene.items.push(Item::Backdrop {
                    at,
                    corners: [0.0; 4],
                    blur: blur / f64::from(1 << (LAYERS - 1 - i)),
                    saturate: 1.0,
                    mask: vec![Paint::Linear(
                        angle,
                        vec![(band(i), CLEAR), (band(i + 1), BLACK)],
                    )],
                });
            }
        }
    }

    // ── The controls ────────────────────────────────────────────────────────

    pub(super) fn paint_controls(&self, engine: &Engine, scene: &mut Scene) {
        for (group, (parts, buds)) in self.written().iter().enumerate() {
            let arrival = &self.arrivals[group];
            let clarity = arrival.shown(self.now)[1];
            if parts.is_empty() || clarity <= 0.0 {
                continue;
            }
            // (Where the first buds off the second, that one's glass draws both until they are at rest.)
            let budding = *buds && arrival.stage != Stage::Done;
            let steps = group == 1;
            scene.group(clear(clarity), |s| {
                // (In a column the upper of two lies over the lower one's shadow.)
                let mut order: Vec<Part> = parts.clone();
                if self.options.vertical {
                    order.sort_by_key(|p| matches!(p, Part::Play | Part::Previous));
                }
                for part in order {
                    let waits = budding && (steps || part == Part::Play);
                    if part == Part::Pill {
                        self.paint_pill(engine, s);
                    } else if !waits {
                        self.paint_button(part, engine, s);
                    }
                }
                if budding && steps {
                    self.paint_twin(engine, s);
                }
            });
        }
    }

    /// `currentColor` in a control.
    fn ink(view: &View, disc: &Disc) -> Rgba {
        match (disc.paint, view.host) {
            (Some((_, ink)), _) => ink,
            (_, Some(h)) if view.layer.tone(&view.make, h.surface) => ON_DARK,
            _ => ON_LIGHT,
        }
    }

    fn paint_button(&self, part: Part, engine: &Engine, scene: &mut Scene) {
        let (k, disc): (Id, &Disc) = match part {
            Part::Play => (PLAY, &self.options.play),
            Part::Previous => (PREVIOUS, &self.options.steps),
            _ => (NEXT, &self.options.steps),
        };
        let id = self.id + k;
        let (Some(view), Some(at)) = (engine.views.get(&id), self.part(part)) else {
            return;
        };
        let (ink, middle) = (Self::ink(view, disc), at.middle());
        let how = clear(if view.disabled { DISABLED } else { 1.0 });
        scene.within(Owner::Host(id), |s| {
            s.group(how, |s| {
                s.glass(id);
                let carried = Group {
                    matrix: view.carry(),
                    ..Group::default()
                };
                s.group(carried, |s| {
                    self.paint_icon(part, middle, ink, engine, s);
                    if self.ring && self.focus == Some(part) {
                        s.line(at.grown(4.0), at.h.min(at.w) / 2.0 + 4.0, 2.0, RING);
                    }
                });
            });
        });
    }

    fn paint_icon(
        &self,
        part: Part,
        middle: [f64; 2],
        ink: Rgba,
        engine: &Engine,
        scene: &mut Scene,
    ) {
        let after = part == Part::Next;
        if part == Part::Play {
            let icon = glyph(self.rail.playing);
            let how = self.swap.flatten().map_or(Group::default(), |since| {
                piece(self.now - since, self.tempo(engine), engine.still).group()
            });
            return scene.group(how, |s| draw(&icon, middle, ink, s));
        }
        match &self.options.icons[usize::from(after)] {
            Some(w) => {
                let at = [middle[0] - w.size[0] / 2.0, middle[1] - w.size[1] / 2.0];
                w.paint(at, ink, scene);
            }
            None => draw(&chevron(self.options.vertical, after), middle, ink, scene),
        }
    }

    fn tempo(&self, engine: &Engine) -> Tempo {
        engine.tempo_of(None)
    }

    /// The pill, its dots, and the play button's stand-in while the two arrive.
    fn paint_pill(&self, engine: &Engine, scene: &mut Scene) {
        let id = self.id + DOTS;
        let Some(view) = engine.views.get(&id) else {
            return;
        };
        let ink = Self::ink(view, &self.options.dots);
        let upright = self.options.vertical;
        scene.within(Owner::Host(id), |s| {
            s.glass(id);
            for i in 0..self.places.dots.len() {
                let (Some((bar, tone, filled)), Some(button)) =
                    (self.bar(i), self.part(Part::Dot(i)))
                else {
                    continue;
                };
                let round = bar.w.min(bar.h) / 2.0;
                s.fill(bar, round, [ink[0], ink[1], ink[2], ink[3] * tone]);
                if filled > 0.0 {
                    // It runs along the bar from its start, inside the bar's own corners.
                    let scale = if upright {
                        [1.0, filled]
                    } else {
                        [filled, 1.0]
                    };
                    let run = Group {
                        matrix: Matrix::about([bar.x, bar.y], scale, [0.0; 2]),
                        ..Group::default()
                    };
                    let inside = Group {
                        clip: (filled < 1.0).then_some((bar, [round; 4])),
                        ..Group::default()
                    };
                    s.group(inside, |s| s.group(run, |s| s.fill(bar, round, ink)));
                }
                if self.ring && self.focus == Some(Part::Dot(i)) {
                    s.line(button, button.w.min(button.h) / 2.0, 2.0, RING);
                }
            }
            let play = self
                .part(Part::Play)
                .filter(|_| view.layer.drops != Drops::None);
            if let Some(at) = play {
                let icon = glyph(self.rail.playing);
                self.paint_rider(view, at, &icon, ink, s);
            }
        });
    }

    /// The glass of previous and next while the two arrive: over the second of them, the first its droplet.
    fn paint_twin(&self, engine: &Engine, scene: &mut Scene) {
        let id = self.id + TWIN;
        let places = (self.part(Part::Previous), self.part(Part::Next));
        let (Some(view), (Some(before), Some(after))) = (engine.views.get(&id), places) else {
            return;
        };
        let (ink, upright) = (Self::ink(view, &Disc::default()), self.options.vertical);
        scene.within(Owner::Skip, |s| {
            s.within(Owner::Host(id), |s| {
                s.glass(id);
                draw(&chevron(upright, true), after.middle(), ink, s);
                self.paint_rider(view, before, &chevron(upright, false), ink, s);
            });
        });
    }

    /// How an icon comes with its droplet: it fades up, grows and clears as that comes to its place.
    fn paint_rider(&self, view: &View, at: Rect, icon: &Glyph, ink: Rgba, scene: &mut Scene) {
        let Some(ride) = view.layer.rides().first().copied() else {
            return;
        };
        let [focus, scale, blur] = super::rides(ride.out);
        if focus <= 0.0 {
            return;
        }
        let middle = at.middle();
        let how = Group {
            matrix: Matrix::about(middle, [ride.size * scale; 2], [0.0; 2]),
            opacity: focus,
            blur,
            ..Group::default()
        };
        scene.within(Owner::Skip, |s| {
            s.group(how, |s| draw(icon, middle, ink, s))
        });
    }
}

/// The opacity, the scale and the blur of an icon whose droplet is this far out.
pub(super) fn rides(out: f64) -> [f64; 3] {
    let [from, to, scale, blur] = ICON;
    let focus = unit((out - from) / (to - from));
    [focus, scale + (1.0 - scale) * focus, (1.0 - focus) * blur]
}
