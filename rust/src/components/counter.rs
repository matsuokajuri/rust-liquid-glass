//! `GlassCounter` (glass-counter.tsx): a number whose digits roll to their new value, each on a drum of 0-9. It is the
//! "Spinning counter" of Jakub Antalik's Transitions.dev (<https://transitions.dev/detail.html?t=spinning-counter>),
//! whose look, roll, landing and numbers are taken as they stand, with what the kit added to it: a drum still turning
//! goes on from where it is, and [`GlassCounter::follow`] turns it the way the value went.
//!
//! Not glass: no engine. It is a part of other components, which step and paint it. The number comes as text, since
//! how it is written is up to the caller's language (`Intl.NumberFormat` in the original).

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI};

use super::Tick;
use crate::layer::fixed;
use crate::scene::{Group, Matrix, Rgba, Scene, Words};

/// Milliseconds a drum takes for one number, and between one column starting and the next.
const STEP_DUR: f64 = 130.0;
const STAGGER: f64 = 90.0;
const EASE: [f64; 4] = [0.35, -0.02, 0.43, 1.0];
/// The neighbours of the digit in the middle: how small, how far (em), how dim.
const SIDE_SCALE: f64 = 0.7;
const SIDE_OFFSET: f64 = 0.52;
const SIDE_OPACITY: f64 = 0.17;
/// The digit in the middle while the drum turns: its size and its blur (em).
const CENTER_SCALE: f64 = 0.9;
const CENTER_BLUR: f64 = 0.042;
/// The target pulling back before it lands: how long, how small, how far up (em).
const ANTIC_DUR: f64 = 100.0;
const ANTIC_SCALE: f64 = 0.94;
const ANTIC_LIFT: f64 = 0.125;
/// The spring it lands on, and how far past its size it goes.
const LAND_DUR: f64 = 740.0;
const LAND_PEAK: f64 = 1.03;
/// Drum angle between two digits.
const STEP: f64 = 50.0 * PI / 180.0;
/// Rest to rolling.
const ENTER_MS: f64 = 120.0;
/// Steps from the middle where a digit is gone, and where the target starts landing.
const FADE_END: f64 = 1.8;
const LAND_AT: f64 = 0.6;
/// Share of the spring where it reaches the middle.
const ARRIVE_AT: f64 = 0.29;
/// Blur and neighbours clearing at the start of the spring.
const CLEAR_MS: f64 = 200.0;
/// The height of a line, in em.
pub const LINE: f64 = 1.2;

/// The neighbours' blur in px at a font size.
fn side_blur(em: f64) -> f64 {
    (0.067 * em).max(0.171 * em - 2.1)
}

/// The original's own way along a CSS curve: twenty halvings.
fn ease(x: f64) -> f64 {
    let at = |a: f64, b: f64, t: f64| {
        3.0 * a * t * (1.0 - t) * (1.0 - t) + 3.0 * b * t * t * (1.0 - t) + t * t * t
    };
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (mut lo, mut hi, mut t) = (0.0, 1.0, x);
    for _ in 0..20 {
        if at(EASE[0], EASE[2], t) < x {
            lo = t;
        } else {
            hi = t;
        }
        t = (lo + hi) / 2.0;
    }
    at(EASE[1], EASE[3], t)
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Damped wave: starts at 1, crosses 0, swings negative (the bounce), ends at 0.
fn wave(s: f64) -> f64 {
    if s >= 1.0 {
        0.0
    } else {
        (-3.0 * s).exp() * (3.0 * PI * s).cos() * (1.0 - s)
    }
}

/// How far below 0 it swings.
fn trough() -> f64 {
    (1..400)
        .map(|i| wave(f64::from(i) / 400.0))
        .fold(0.0, |low: f64, w| low.min(w))
        .abs()
}

/// The pictures of the digits and of whatever else the numbers hold, in one type.
#[derive(Clone, Debug, Default)]
pub struct Glyphs {
    /// The font's size in px.
    pub em: f64,
    /// How wide a digit's column is: that of `0` in tabular figures.
    pub column: f64,
    pub of: BTreeMap<char, Words>,
}

impl Glyphs {
    fn wide(&self, c: char) -> f64 {
        if c.is_ascii_digit() {
            self.column
        } else {
            self.of.get(&c).map_or(0.0, |w| w.size[0])
        }
    }
}

/// How one digit of a drum is on this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub y: f64,
    pub scale: f64,
    pub blur: f64,
    pub opacity: f64,
    pub z: i32,
}

impl Cell {
    const fn rest(opacity: f64) -> Self {
        Self {
            y: 0.0,
            scale: 1.0,
            blur: 0.0,
            opacity,
            z: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Look {
    angle: f64,
    scale: f64,
    back: f64,
}

struct Land {
    scale: f64,
    lift: f64,
    opacity: f64,
    arrive: f64,
}

#[derive(Clone, Debug)]
struct Column {
    cells: [Cell; 10],
    /// The digit it is going to, and where the drum is now (a digit and a fraction).
    digit: u8,
    pos: f64,
    from: f64,
    /// Numbers to turn through, and which way (1: upcoming digits come down from above).
    total: f64,
    dir: f64,
    start: f64,
    /// Went on from a drum that was already turning: no wait, no easing in, a steady speed.
    carried: bool,
    land_at: Option<f64>,
    land_from: Option<Look>,
    done: bool,
}

fn look(dist: f64, middle: f64) -> Look {
    let angle = (dist * STEP).min(FRAC_PI_2);
    // 1 in the middle, 0 at one step away, below 0 further back.
    let face = (angle.cos() - STEP.cos()) / (1.0 - STEP.cos());
    Look {
        angle,
        scale: SIDE_SCALE + (middle - SIDE_SCALE) * face,
        back: if dist <= 1.0 {
            1.0 + (SIDE_OPACITY - 1.0) * dist
        } else {
            SIDE_OPACITY * (1.0 - (dist - 1.0) / (FADE_END - 1.0))
        },
    }
}

impl Column {
    fn new(digit: u8) -> Self {
        let mut col = Self {
            cells: [Cell::rest(0.0); 10],
            digit,
            pos: 0.0,
            from: f64::from(digit),
            total: 0.0,
            dir: 1.0,
            start: 0.0,
            carried: false,
            land_at: None,
            land_from: None,
            done: true,
        };
        col.rest(f64::from(digit));
        col
    }

    fn rest(&mut self, digit: f64) {
        self.pos = digit;
        for (d, cell) in self.cells.iter_mut().enumerate() {
            *cell = Cell::rest(if d as f64 == digit { 1.0 } else { 0.0 });
        }
    }

    fn place(&mut self, pos: f64, spread: f64, middle: f64, em: f64, land: Option<&Land>) {
        let radius = SIDE_OFFSET * em / STEP.sin();
        let (center, side) = (CENTER_BLUR * em, side_blur(em));
        for (d, cell) in self.cells.iter_mut().enumerate() {
            let mut p = (d as f64 - pos).rem_euclid(10.0);
            if p > 5.0 {
                p -= 10.0;
            }
            let dist = p.abs();
            if dist >= FADE_END {
                cell.opacity = 0.0;
                continue;
            }
            let l = look(dist, middle);
            // Upcoming digits sit above the middle, so the drum turns downward.
            let mut y = if p < 0.0 { 1.0 } else { -1.0 } * radius * l.angle.sin();
            let blur = (center + (side - center) * dist.min(1.0)) * spread;
            let away = ((dist - 0.3) / 0.5).clamp(0.0, 1.0);
            let mut opacity = l.back * (1.0 - (1.0 - spread) * away);
            let mut scale = l.scale;
            let mut z = 100 - (dist * 10.0 + 0.5).floor() as i32;
            if let Some(land) = land
                && d == usize::from(self.digit)
            {
                y = y * land.arrive + land.lift;
                (scale, opacity, z) = (land.scale, land.opacity, 200);
            }
            *cell = Cell {
                y: fixed(y, 2),
                scale: fixed(scale, 4),
                blur: if blur > 0.01 { fixed(blur, 2) } else { 0.0 },
                opacity: fixed(opacity, 3),
                z,
            };
        }
    }

    /// One frame at `t`. Says whether it is still going.
    fn step(&mut self, t: f64, em: f64) -> bool {
        if self.done {
            return false;
        }
        let local = t - self.start;
        if local <= 0.0 {
            return true;
        }
        // Time per number is fixed, so a longer roll takes longer.
        let share = if self.total > 0.0 {
            local / (self.total * STEP_DUR)
        } else {
            1.0
        };
        let gone = if self.carried {
            share.min(1.0)
        } else {
            ease(share)
        };
        let left = self.total * (1.0 - gone);
        let pos = self.from + self.dir * (self.total - left);
        self.pos = pos;
        let enter = if self.carried {
            1.0
        } else {
            (local / ENTER_MS).min(1.0)
        };
        if self.land_at.is_none() && left < LAND_AT {
            self.land_at = Some(t);
        }
        let since = self.land_at.map_or(-1.0, |at| t - at);
        if since >= ANTIC_DUR + LAND_DUR {
            self.rest(f64::from(self.digit));
            self.done = true;
            return false;
        }
        let middle = 1.0 + (CENTER_SCALE - 1.0) * enter;
        let mut spread = enter;
        let mut land = None;
        if since >= 0.0 {
            // Start from how the target looks right now, so nothing jumps.
            let from = *self.land_from.get_or_insert(look(left, middle));
            let arrive = 1.0 - smooth(since / (ANTIC_DUR + LAND_DUR * ARRIVE_AT));
            land = Some(if since < ANTIC_DUR {
                // Anticipation: eases to its small size, pulling back against the roll.
                let a = smooth(since / ANTIC_DUR);
                Land {
                    scale: from.scale + (ANTIC_SCALE - from.scale) * a,
                    lift: -ANTIC_LIFT * em * a,
                    opacity: from.back + (1.0 - from.back) * a,
                    arrive,
                }
            } else {
                // Spring: snaps into the middle, past 100%, then settles.
                let sp = since - ANTIC_DUR;
                let sn = sp / LAND_DUR;
                let w = wave(sn);
                spread = 1.0 - (sp / CLEAR_MS).min(1.0);
                Land {
                    scale: if sn < 1.0 / 6.0 {
                        1.0 + (ANTIC_SCALE - 1.0) * w
                    } else {
                        1.0 - ((LAND_PEAK - 1.0) * w) / trough()
                    },
                    lift: -ANTIC_LIFT * em * w,
                    opacity: 1.0,
                    arrive,
                }
            });
        }
        self.place(pos, spread, middle, em, land.as_ref());
        true
    }
}

pub struct GlassCounter {
    pub glyphs: Glyphs,
    /// The drum turns the way the value went (a slider). Without it, always onward (a counter).
    pub follow: bool,
    text: String,
    value: f64,
    cols: Vec<Column>,
    still: bool,
}

impl GlassCounter {
    pub fn new(glyphs: Glyphs, value: f64, text: &str, follow: bool) -> Self {
        Self {
            glyphs,
            follow,
            text: text.to_owned(),
            value,
            cols: digits(text).map(Column::new).collect(),
            still: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The box of the whole number.
    pub fn size(&self) -> [f64; 2] {
        let wide = self.text.chars().map(|c| self.glyphs.wide(c)).sum();
        [wide, LINE * self.glyphs.em]
    }

    /// The value is another, at `now` seconds, and `text` is how it is written.
    pub fn set(&mut self, value: f64, text: &str, now: f64) {
        // The same number, said again (a value that rounds to it): the drums are left as they are.
        if text == self.text {
            self.value = value;
            return;
        }
        let (now, em) = (now * 1000.0, self.glyphs.em);
        let dir = if self.follow && value < self.value {
            -1.0
        } else {
            1.0
        };
        let old: Vec<u8> = digits(&self.text).collect();
        let mut cols: Vec<Column> = digits(text).map(Column::new).collect();
        let before = std::mem::take(&mut self.cols);
        (self.text, self.value) = (text.to_owned(), value);
        if !self.still {
            let count = cols.len();
            for (i, c) in cols.iter_mut().enumerate() {
                // Each column starts where its drum was, aligned from the right: mid-turn if it was turning, else on
                // its digit of the old number.
                let from_end = count - 1 - i;
                let was = before
                    .len()
                    .checked_sub(1 + from_end)
                    .and_then(|at| before.get(at));
                let digit = old.len().checked_sub(1 + from_end).map_or(0, |at| old[at]);
                let turning = was.filter(|w| !w.done);
                // Still on its way to the same digit (another column changed): it goes on exactly as it was.
                if let Some(was) = turning.filter(|w| w.digit == c.digit && w.start <= now) {
                    *c = was.clone();
                    c.step(now, em);
                    continue;
                }
                c.carried = turning.is_some();
                c.from = turning.map_or(f64::from(digit), |w| w.pos.rem_euclid(10.0));
                c.dir = dir;
                c.total = ((f64::from(c.digit) - c.from) * dir).rem_euclid(10.0);
                // A drum caught a hair past its digit goes back to it, not all the way round.
                if c.carried && c.total > 9.5 {
                    c.dir = -dir;
                    c.total = 10.0 - c.total;
                }
                c.start = if c.carried {
                    now
                } else {
                    now + i as f64 * STAGGER
                };
                c.done = !c.carried && c.from == f64::from(c.digit);
                if c.carried {
                    c.step(now + 0.01, em);
                } else {
                    c.rest(c.from);
                }
            }
        }
        self.cols = cols;
    }

    /// True while a drum turns.
    pub fn step(&mut self, tick: Tick) -> bool {
        self.still = tick.still;
        let mut running = false;
        for c in &mut self.cols {
            running |= c.step(tick.now * 1000.0, self.glyphs.em);
        }
        running
    }

    /// Every digit of every drum as it is now, column by column.
    pub fn drums(&self) -> impl Iterator<Item = &[Cell; 10]> {
        self.cols.iter().map(|c| &c.cells)
    }

    /// Its top left at `at`.
    pub fn paint(&self, [x, y]: [f64; 2], color: Rgba, scene: &mut Scene) {
        let (em, mut left, mut cols) = (self.glyphs.em, x, self.cols.iter());
        // (All cells share one stacking context: what is further up in `z` is painted later, whatever its column.)
        let mut all = Vec::new();
        for ch in self.text.chars() {
            let wide = self.glyphs.wide(ch);
            if ch.is_ascii_digit() {
                let cells = cols
                    .next()
                    .into_iter()
                    .flat_map(|c| c.cells.iter().enumerate());
                all.extend(cells.map(|(d, c)| (left, wide, char::from(b'0' + d as u8), *c)));
            } else {
                all.push((left, wide, ch, Cell::rest(1.0)));
            }
            left += wide;
        }
        all.sort_by_key(|(.., c)| c.z);
        for (left, wide, ch, c) in all {
            let Some(glyph) = self.glyphs.of.get(&ch).filter(|_| c.opacity > 0.0) else {
                continue;
            };
            let middle = [left + wide / 2.0, y + LINE * em / 2.0];
            let how = Group {
                matrix: Matrix::about(middle, [c.scale; 2], [0.0, c.y]),
                opacity: c.opacity,
                blur: if self.still { 0.0 } else { c.blur },
                // (`will-change: transform` of `.t-reel-digit`, which is as large as its column. A comma has none.)
                corner: ch.is_ascii_digit().then_some([left, y]),
                ..Group::default()
            };
            let [w, h] = glyph.size;
            scene.group(how, |s| {
                glyph.paint([middle[0] - w / 2.0, middle[1] - h / 2.0], color, s);
            });
        }
    }
}

fn digits(text: &str) -> impl Iterator<Item = u8> {
    text.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(ms: f64) -> Tick {
        Tick {
            now: ms / 1000.0,
            dt: 0.011,
            still: false,
        }
    }

    fn counter(value: f64, follow: bool) -> GlassCounter {
        let glyphs = Glyphs {
            em: 16.0,
            column: 9.0,
            of: BTreeMap::new(),
        };
        GlassCounter::new(glyphs, value, &value.to_string(), follow)
    }

    fn shown(c: &GlassCounter) -> Vec<f64> {
        c.cols.iter().map(|c| c.pos).collect()
    }

    #[test]
    fn digits_line_up_from_the_right_and_land() {
        let mut c = counter(9.0, false);
        c.set(12.0, "12", 0.0);
        // The new column comes from 0, and waits for nobody; the second starts 90 ms later, three numbers on.
        assert!(c.step(tick(80.0)));
        assert!(c.cols[0].pos > 0.0 && c.cols[1].pos == 9.0);
        let mut ms = 80.0;
        while c.step(tick(ms)) {
            ms += 11.0;
        }
        assert_eq!(shown(&c), [1.0, 2.0]);
        assert_eq!(c.cols[1].cells[2], Cell::rest(1.0));
        assert!((1100.0..1500.0).contains(&ms), "{ms}");
    }

    #[test]
    fn it_turns_the_way_the_value_went() {
        let mut up = counter(5.0, true);
        up.set(4.0, "4", 0.0);
        assert_eq!((up.cols[0].total, up.cols[0].dir), (1.0, -1.0));
        let mut on = counter(5.0, false);
        on.set(4.0, "4", 0.0);
        assert_eq!((on.cols[0].total, on.cols[0].dir), (9.0, 1.0));
    }

    /// The value goes on while a drum turns: it keeps its place and does not wait again.
    #[test]
    fn a_turning_drum_goes_on_from_where_it_is() {
        let mut c = counter(1.0, true);
        c.set(5.0, "5", 0.0);
        c.step(tick(200.0));
        let pos = c.cols[0].pos;
        c.set(7.0, "7", 0.2);
        assert!(c.cols[0].carried && (c.cols[0].pos - pos).abs() < 1e-3);
        assert!((c.cols[0].total - (7.0 - pos)).abs() < 1e-9);
    }

    #[test]
    fn under_reduced_motion_the_number_is_there() {
        let mut c = counter(1.0, false);
        c.step(Tick {
            still: true,
            ..tick(0.0)
        });
        c.set(5.0, "5", 0.0);
        assert!(!c.step(Tick {
            still: true,
            ..tick(1.0)
        }));
        assert_eq!(c.cols[0].cells[5], Cell::rest(1.0));
    }

    #[test]
    fn digits_stand_on_whole_px_and_a_comma_where_it_is() {
        let glyph = || Words::whole(0, [5.0, 19.2], "");
        let glyphs = Glyphs {
            em: 16.0,
            column: 9.3,
            of: [('1', glyph()), ('2', glyph()), (',', glyph())].into(),
        };
        let c = GlassCounter::new(glyphs, 12.0, "1,2", false);
        let mut scene = Scene::default();
        c.paint([3.0, 4.0], [1.0; 4], &mut scene);
        let corners: Vec<_> = (scene.items.iter())
            .filter_map(|i| match i {
                crate::scene::Item::Open(g) => Some(g.corner),
                _ => None,
            })
            .collect();
        // (What is as it was has no group at all.)
        assert_eq!(corners, [Some([3.0, 4.0]), Some([3.0 + 9.3 + 5.0, 4.0])]);
    }
}
