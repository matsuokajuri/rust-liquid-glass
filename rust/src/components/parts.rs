//! Small things the panes share: the theme's greys, the focus ring, the icons the kit draws itself,
//! and the flat pills of text that lie on a pane (a toast's action, its cancel).

use crate::css::{EASE_IN_OUT, Ease, played};
use crate::engine::View;
use crate::layer::Host;
use crate::moves::{Moves, TAILWIND, Way};
use crate::scene::{Group, Item, Matrix, Owner, Rect, Rgba, Scene, Words, hex, with_alpha};
use crate::view::Rgb;

/// A neutral grey of the theme, `oklch(l 0 0)`: 0.205 is `neutral-900`, 0.269 `-800`, 0.439 `-600`, 0.87 `-300`.
pub fn grey(l: f64) -> Rgb {
    let linear = l.clamp(0.0, 1.0).powi(3);
    let v = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    [v; 3]
}

/// What is written on a pane: white on dark glass, `neutral-900` on light.
pub fn ink(dark: bool) -> Rgb {
    if dark { [1.0; 3] } else { grey(0.205) }
}

/// The ring around what the keyboard is on: `outline: 2px solid #3291FF; outline-offset: 2px`.
pub fn ring(at: Rect, corners: f64, scene: &mut Scene) {
    let around = at.grown(4.0);
    let corners = corners.min(at.w.min(at.h) / 2.0) + 4.0;
    // (dom-snapshot.ts paints no outlines: no glass has one in its picture of the page.)
    scene.within(Owner::Skip, |s| {
        s.line(around, corners, 2.0, hex(0x32_91ff, 1.0));
    });
}

/// Whether a pointer is on a box with round corners. Chromium asks it of the whole CSS px the pointer is in, against the box on whole pixels: a box is hit up to 1 px to the left of and above its edge.
pub fn inside(at: Rect, corners: f64, [x, y]: [f64; 2]) -> bool {
    let at = Rect {
        x: at.x.round(),
        y: at.y.round(),
        w: (at.x + at.w).round() - at.x.round(),
        h: (at.y + at.h).round() - at.y.round(),
    };
    let (x, y) = (x.floor(), y.floor());
    if x + 1.0 <= at.x || y + 1.0 <= at.y || x >= at.x + at.w || y >= at.y + at.h {
        return false;
    }
    let r = corners.min(at.w / 2.0).min(at.h / 2.0);
    // From the nearest point of the square to the box less its corners.
    let from = |v: f64, low: f64, long: f64| (low + r - v - 1.0).max(v - (low + long - r)).max(0.0);
    from(x, at.x, at.w).hypot(from(y, at.y, at.h)) <= r
}

/// The glass of `v` on a host that is laid out at `r` and stands, scaled by `size`, about `middle`.
pub(crate) fn scaled(v: &mut View, r: Rect, middle: [f64; 2], size: f64, corners: f64, page: Rgb) {
    let (w, h) = ((r.w + 0.5).floor(), (r.h + 0.5).floor());
    v.host = Some(Host {
        x: middle[0] - w / 2.0,
        y: middle[1] - h / 2.0,
        w,
        h,
        corners: [corners; 4],
        surface: page,
    });
    if (v.wide, v.tall) != (Some(r.w), Some(r.h)) {
        // (A host that is resized is read again.)
        v.read = v.read.wrapping_add(1);
    }
    (v.wide, v.tall, v.size) = (Some(r.w), Some(r.h), size);
    (v.visible, v.blind) = (true, true);
}

/// A circle, or a part of one, as a line: about `c`, from angle `a` to `b` (radians, clockwise from the right).
pub fn arc([x, y]: [f64; 2], r: f64, a: f64, b: f64) -> Vec<[f64; 2]> {
    let count = ((b - a).abs() * 12.0).ceil().max(1.0) as usize;
    (0..=count)
        .map(|i| {
            let (s, c) = (a + (b - a) * i as f64 / count as f64).sin_cos();
            [x + r * c, y + r * s]
        })
        .collect()
}

/// A line icon of the kit, drawn in a square whose view box is 24 units wide: each line, and how clear it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub lines: Vec<(Vec<[f64; 2]>, f64)>,
    /// `stroke-width`, in units.
    pub width: f64,
}

impl Icon {
    pub fn paint(&self, [x, y]: [f64; 2], size: f64, color: Rgba, scene: &mut Scene) {
        let k = size / 24.0;
        for (points, clear) in self.lines.iter().filter(|l| !l.0.is_empty()) {
            scene.items.push(Item::Stroke {
                points: points
                    .iter()
                    .map(|p| [x + p[0] * k, y + p[1] * k])
                    .collect(),
                width: self.width * k,
                color: [color[0], color[1], color[2], color[3] * clear],
            });
        }
    }

    /// The cross that closes something.
    pub fn cross(width: f64) -> Self {
        Self {
            lines: vec![
                (vec![[6.0, 6.0], [18.0, 18.0]], 1.0),
                (vec![[18.0, 6.0], [6.0, 18.0]], 1.0),
            ],
            width,
        }
    }

    /// The arrow that folds a list: up, or down.
    pub fn fold(up: bool, width: f64) -> Self {
        let (low, high) = if up { (15.0, 9.0) } else { (9.0, 15.0) };
        Self {
            lines: vec![(vec![[6.0, low], [12.0, high], [18.0, low]], 1.0)],
            width,
        }
    }
}

/// The first `long` of a line of points: a check that draws itself in (`stroke-dashoffset`).
pub fn beginning(points: &[[f64; 2]], long: f64) -> Vec<[f64; 2]> {
    let mut left = long;
    let mut out = Vec::new();
    for pair in points.windows(2) {
        if left <= 0.0 {
            break;
        }
        if out.is_empty() {
            out.push(pair[0]);
        }
        let length = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
        let t = (left / length.max(1e-9)).min(1.0);
        out.push([0, 1].map(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * t));
        left -= length;
    }
    out
}

/// `glass-draw`: how much of a check (25 units and more) is there, `t` seconds after it was first shown.
pub fn drawn(t: f64, still: bool) -> f64 {
    if still {
        return 25.0;
    }
    25.0 * played(t, 0.0, DRAW.1, DRAW.0, Ease(0.65, 0.0, 0.35, 1.0))
}
/// Its time and its delay.
pub const DRAW: (f64, f64) = (0.42, 0.12);

/// `glass-spin` (and `glass-breathe` under reduced motion): a spinner's turn in radians and its opacity.
pub fn spin(t: f64, still: bool) -> (f64, f64) {
    if !still {
        return ((t / 0.8).fract() * std::f64::consts::TAU, 1.0);
    }
    let half = (t / 0.8).rem_euclid(2.0);
    let way = if half < 1.0 { half } else { 2.0 - half };
    // (Each half of the breath has the easing to itself.)
    let gone = if half < 1.0 {
        EASE_IN_OUT.at(way)
    } else {
        1.0 - EASE_IN_OUT.at(1.0 - way)
    };
    (0.0, 1.0 - 0.65 * gone)
}

/// How a flat pill looks: the ground under it (an opacity of `currentColor`), how clear it is, and under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PillLook {
    pub ground: [f64; 2],
    pub clear: [f64; 2],
}

/// A button of text on a pane: `transition-[background-color,scale,opacity] duration-150`, `active:scale-[0.97]`,
/// `data-[pending]:opacity-60`.
#[derive(Clone, Debug)]
pub struct Pill {
    look: PillLook,
    pub hovered: bool,
    pub active: bool,
    pub pending: bool,
    ground: Moves<1>,
    size: Moves<1>,
    clear: Moves<1>,
}

const PILL: Way = Way::new(0.15, TAILWIND);

impl Pill {
    pub fn new(look: PillLook) -> Self {
        Self {
            look,
            hovered: false,
            active: false,
            pending: false,
            ground: Moves::at([look.ground[0]]),
            size: Moves::at([1.0]),
            clear: Moves::at([look.clear[0]]),
        }
    }

    /// Goes on to this frame, from what the one before (`seen`) showed; the seconds until it is at rest.
    pub fn step(&mut self, seen: f64, now: f64, still: bool) -> f64 {
        let over = usize::from(self.hovered);
        let clear = if self.pending {
            0.6
        } else {
            self.look.clear[over]
        };
        let size = if self.active && !still { 0.97 } else { 1.0 };
        self.ground
            .go_seen([self.look.ground[over]], seen, now, Some(&PILL));
        self.clear.go_seen([clear], seen, now, Some(&PILL));
        self.size.go_seen([size], seen, now, Some(&PILL));
        self.ground
            .left(now)
            .max(self.clear.left(now))
            .max(self.size.left(now))
    }

    /// Its opacity of ground, its opacity and its scale on this frame.
    pub fn now(&self, now: f64) -> [f64; 3] {
        [
            self.ground.value(now)[0],
            self.clear.value(now)[0],
            self.size.value(now)[0],
        ]
    }

    /// The pill at `at`, `words` in its middle.
    pub fn paint(
        &self,
        at: Rect,
        words: &Words,
        color: Rgb,
        focus: bool,
        now: f64,
        scene: &mut Scene,
    ) {
        let [ground, clear, size] = self.now(now);
        let how = Group {
            matrix: Matrix::about(at.middle(), [size; 2], [0.0; 2]),
            stands: Some([at.x, at.y]),
            opacity: clear,
            ..Group::default()
        };
        scene.group(how, |s| {
            s.fill(at, at.h / 2.0, with_alpha(color, ground));
            words.paint(
                [
                    at.x + (at.w - words.size[0]) / 2.0,
                    at.y + (at.h - words.size[1]) / 2.0,
                ],
                with_alpha(color, 1.0),
                s,
            );
            if focus {
                ring(at, at.h / 2.0, s);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greys_are_those_of_the_theme() {
        let as_byte = |l| (grey(l)[0] * 255.0).round() as u8;
        // neutral-900, -800, -600, -300 as Chrome draws them.
        assert_eq!(
            [0.205, 0.269, 0.439, 0.87].map(as_byte),
            [0x17, 0x26, 0x52, 0xd4]
        );
    }

    #[test]
    fn round_corners_are_not_pressed() {
        let r = Rect::new(0.0, 0.0, 100.0, 40.0);
        assert!(inside(r, 20.0, [50.0, 1.0]) && inside(r, 20.0, [1.0, 20.0]));
        assert!(!inside(r, 20.0, [2.0, 2.0]) && inside(r, 0.0, [0.0, 0.0]));
    }

    #[test]
    fn a_check_draws_itself_from_its_start() {
        let line = [[0.0, 0.0], [3.0, 4.0], [3.0, 14.0]];
        assert!(beginning(&line, 0.0).is_empty());
        assert_eq!(beginning(&line, 2.5).last(), Some(&[1.5, 2.0]));
        assert_eq!(beginning(&line, 25.0).len(), 3);
        assert_eq!((drawn(0.1, false), drawn(0.6, false)), (0.0, 25.0));
    }

    #[test]
    fn a_spinner_breathes_without_motion() {
        assert_eq!(spin(0.8, true).1, 0.35);
        assert!((spin(0.4, true).1 - spin(1.2, true).1).abs() < 1e-9);
        assert!((spin(0.2, false).0 - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    }
}
