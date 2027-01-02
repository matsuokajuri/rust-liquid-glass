//! What a carousel paints: the slides with what lies over their ends, and the controls.

use std::rc::Rc;

use super::bend::{Cut, Ends, LAYERS};
use super::{
    DISABLED, DOTS, GLYPH, Glass, GlassCarousel, ICON, NEXT, PLAY, PREVIOUS, Part, RING, Shown,
    TWIN,
};
use crate::components::button::ring_on;
use crate::engine::{Engine, Id, View};
use crate::layer::Drops;
use crate::scene::{CLEAR, Group, Item, Matrix, Owner, Paint, Rect, Rgba, Scene, Sight};
use crate::spring::unit;

const BLACK: Rgba = [0.0, 0.0, 0.0, 1.0];

/// An icon on a box of 24: its paths, and how thick they are drawn.
type Glyph = (&'static [&'static str], f64);

/// The arrow of a step: to the slide before or the one after, up and down in a vertical carousel.
const fn chevron(vertical: bool, after: bool) -> Glyph {
    let path = match (vertical, after) {
        (false, false) => &["m15 18-6-6 6-6"],
        (false, true) => &["m9 18 6-6-6-6"],
        (true, false) => &["m18 15-6-6-6 6"],
        (true, true) => &["m6 9 6 6 6-6"],
    };
    (path, 1.75)
}

// Play and pause are Hugeicons' PlayIcon and PauseIcon (the free set, MIT), drawn here as that set
// draws them, an outline 1.5 wide on a 24 box.
const PLAY_ICON: [&str; 1] = [
    "M18.8906 12.846C18.5371 14.189 16.8667 15.138 13.5257 17.0361C10.296 18.8709 8.6812 19.7884 7.37983 19.4196C6.8418 19.2671 6.35159 18.9776 5.95624 18.5787C5 17.6139 5 15.7426 5 12C5 8.2574 5 6.3861 5.95624 5.42132C6.35159 5.02245 6.8418 4.73288 7.37983 4.58042C8.6812 4.21165 10.296 5.12907 13.5257 6.96393C16.8667 8.86197 18.5371 9.811 18.8906 11.154C19.0365 11.7084 19.0365 12.2916 18.8906 12.846Z",
];
const PAUSE_ICON: [&str; 2] = [
    "M4 7C4 5.58579 4 4.87868 4.43934 4.43934C4.87868 4 5.58579 4 7 4C8.41421 4 9.12132 4 9.56066 4.43934C10 4.87868 10 5.58579 10 7V17C10 18.4142 10 19.1213 9.56066 19.5607C9.12132 20 8.41421 20 7 20C5.58579 20 4.87868 20 4.43934 19.5607C4 19.1213 4 18.4142 4 17V7Z",
    "M14 7C14 5.58579 14 4.87868 14.4393 4.43934C14.8787 4 15.5858 4 17 4C18.4142 4 19.1213 4 19.5607 4.43934C20 4.87868 20 5.58579 20 7V17C20 18.4142 20 19.1213 19.5607 19.5607C19.1213 20 18.4142 20 17 20C15.5858 20 14.8787 20 14.4393 19.5607C14 19.1213 14 18.4142 14 17V7Z",
];

/// What the play button shows while the carousel stands still, and while it turns.
const fn glyph(playing: bool) -> Glyph {
    if playing {
        (&PAUSE_ICON, 1.5)
    } else {
        (&PLAY_ICON, 1.5)
    }
}

/// Draws an icon with its middle at `middle`: it is an `<svg>` of its own, which a browser puts on whole px.
/// (`which`: see [`Group::which`].)
fn draw(&(paths, width): &Glyph, which: u32, middle: [f64; 2], color: Rgba, scene: &mut Scene) {
    let (at, scale) = (middle.map(|v| v - GLYPH / 2.0), GLYPH / 24.0);
    let svg = Group {
        svg: Some(Rect::new(at[0], at[1], GLYPH, GLYPH)),
        which,
        ..Group::default()
    };
    scene.group(svg, |s| {
        for &d in paths {
            s.items.push(Item::Drawn {
                d: d.into(),
                at,
                scale,
                width: width * scale,
                color,
            });
        }
    });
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
        let w = self.places.window;
        let [long, _] = self.ways([w.w, w.h]);
        if self.shown.is_empty() || long <= 0.0 {
            return;
        }
        let cut = self.cut();
        let frame = self.frame();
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
        let gone = self.rail.pulled() - self.rail.scroll;
        let gone = if self.options.vertical {
            [0.0, gone]
        } else {
            [gone, 0.0]
        };
        scene.group(window, |s| {
            let put = |stand: &[(Rect, Shown)], sight, s: &mut Scene| {
                for (slide, &(at, shown)) in self.slides.iter().zip(stand) {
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
                        // (`will-change:scale,opacity`. It is laid out in the row before that scrolls, or is pulled past its end.)
                        corner: Some([at.x - gone[0], at.y - gone[1]]),
                        layer: Some([0.0; 2]),
                        sight,
                        housed: (shown.slid != 0.0).then_some(at),
                        ..Group::default()
                    };
                    s.group(how, |s| (slide.paint)(size, s));
                }
            };
            let now = self.stand_now();
            if let Some((since, stood)) = &self.stood {
                put(stood, Sight::Was(*since), s);
                put(&now, Sight::Now(*since), s);
            } else {
                put(&now, Sight::All, s);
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
            let gone = self.risen(group);
            // (Where the first buds off the second, that one's glass draws both until they are at rest.)
            let budding = *buds && self.budding(group);
            let steps = group == 1;
            // (As it comes it has a `translate`, and after that none.)
            let coming = arrival.stage == super::Stage::Coming;
            let how = Group {
                moved: if coming { gone } else { [0.0; 2] },
                ..clear(clarity)
            };
            scene.group(how, |s| {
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

    fn paint_button(&self, part: Part, engine: &Engine, scene: &mut Scene) {
        let (k, glass): (Id, &Glass) = match part {
            Part::Play => (PLAY, &self.options.play),
            Part::Previous => (PREVIOUS, &self.options.previous),
            _ => (NEXT, &self.options.next),
        };
        let id = self.id + k;
        let (Some(view), Some(at)) = (engine.views.get(&id), self.part(part)) else {
            return;
        };
        let (ink, middle) = (glass.ink(view), at.middle());
        let how = clear(if view.disabled { DISABLED } else { 1.0 });
        scene.within(Owner::Host(id), |s| {
            s.group(how, |s| {
                s.glass(id);
                // (On a host that swells or is pulled, as on one that rises, its picture is stretched: it is not painted anew.)
                let stretched = view.carry() != Matrix::ONE;
                let carried = Group {
                    matrix: view.carry(),
                    layer: self
                        .rising(part, at)
                        .or(stretched.then_some(middle.map(|v| v - GLYPH / 2.0))),
                    ..Group::default()
                };
                s.group(carried, |s| self.paint_icon(part, middle, ink, engine, s));
                if self.ring && self.focus == Some(part) {
                    ring_on(at, at.h.min(at.w) / 2.0, view.carry(), s);
                }
            });
        });
    }

    /// The corner of what a browser keeps as a layer of its own in previous and next (the icon): as the controls come, it is
    /// painted once, on whole px, and laid between them where it is. (As measured: the icon of play is painted with its row.)
    fn rising(&self, part: Part, at: Rect) -> Option<[f64; 2]> {
        let comes = |a: &super::Arrival| a.stage == super::Stage::Coming;
        let layer = part != Part::Play && self.arrivals.iter().any(comes);
        layer.then_some([at.x, at.y])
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
            let how = self.swapping(engine);
            return scene.group(how, |s| draw(&icon, self.swaps, middle, ink, s));
        }
        match &self.options.icons[usize::from(after)] {
            Some(w) => {
                let at = [middle[0] - w.size[0] / 2.0, middle[1] - w.size[1] / 2.0];
                w.paint_icon(at, ink, scene);
            }
            None => draw(
                &chevron(self.options.vertical, after),
                0,
                middle,
                ink,
                scene,
            ),
        }
    }

    /// The pill, its dots, and the play button's stand-in while the two arrive.
    fn paint_pill(&self, engine: &Engine, scene: &mut Scene) {
        let id = self.id + DOTS;
        let Some(view) = engine.views.get(&id) else {
            return;
        };
        let ink = self.options.dots.ink(view);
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
                        stands: Some([bar.x, bar.y]),
                        ..Group::default()
                    };
                    let inside = Group {
                        clip: (filled < 1.0).then_some((bar, [round; 4])),
                        ..Group::default()
                    };
                    s.group(inside, |s| s.group(run, |s| s.fill(bar, round, ink)));
                }
                if self.ring && self.focus == Some(Part::Dot(i)) {
                    s.items.push(Item::Shadow {
                        of: button,
                        corners: [button.w.min(button.h) / 2.0; 4],
                        by: [0.0; 2],
                        blur: 0.0,
                        spread: 2.0,
                        color: RING,
                        inset: true,
                    });
                }
            }
            let play = self.stands(0).filter(|_| view.layer.drops != Drops::None);
            if let Some([_, at]) = play {
                let icon = glyph(self.rail.playing);
                self.paint_rider(view, (Part::Play, at), &icon, ink, s);
            }
        });
    }

    /// The glass of previous and next while the two arrive: over the second of them, the first its droplet.
    fn paint_twin(&self, engine: &Engine, scene: &mut Scene) {
        let id = self.id + TWIN;
        let (Some(view), Some([after, before])) = (engine.views.get(&id), self.stands(1)) else {
            return;
        };
        let (ink, upright) = (Glass::default().ink(view), self.options.vertical);
        scene.within(Owner::Skip, |s| {
            s.within(Owner::Host(id), |s| {
                s.glass(id);
                let layer = Group {
                    layer: self.rising(Part::Next, after),
                    ..Group::default()
                };
                s.group(layer, |s| {
                    draw(&chevron(upright, true), 0, after.middle(), ink, s)
                });
                let first = (Part::Previous, before);
                self.paint_rider(view, first, &chevron(upright, false), ink, s);
            });
        });
    }

    /// How an icon comes with its droplet: it fades up, grows and clears as that comes to its place.
    fn paint_rider(
        &self,
        view: &View,
        (part, at): (Part, Rect),
        icon: &Glyph,
        ink: Rgba,
        scene: &mut Scene,
    ) {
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
            layer: self.rising(part, at),
            ..Group::default()
        };
        scene.within(Owner::Skip, |s| {
            s.group(how, |s| draw(icon, 0, middle, ink, s))
        });
    }
}

/// The opacity, the scale and the blur of an icon whose droplet is this far out.
pub(super) fn rides(out: f64) -> [f64; 3] {
    let [from, to, scale, blur] = ICON;
    let focus = unit((out - from) / (to - from));
    [focus, scale + (1.0 - scale) * focus, (1.0 - focus) * blur]
}
