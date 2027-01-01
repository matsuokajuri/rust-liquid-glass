//! The motion of [`GlassTabBar`](super::tab_bar::GlassTabBar) (glass-tab-bar-motion.ts): the selection that lifts into a
//! lens under a press, follows a drag, thins and lengthens with its speed and lands on a tab, and the bar that swells
//! under the press and stretches after a pointer that leaves it. No drawing here: numbers in, numbers out.
//!
//! The laws and their numbers are those of moerat's Liquid Glass (<https://github.com/unzoid/liquid-glass>,
//! its `motion/lens.ts`, `lift.ts`, `deform.ts` and `press.ts`), taken as they stand in the kit, written on its springs;
//! the kit's own is only that a pointer past an end chooses the tab at that end, however fast it got there. Do not tune
//! them casually. Its notice:
//!
//! ```text
//! MIT License
//! Copyright (c) 2026 Glass HQ
//! Copyright (c) 2026 unzoid
//! Copyright (c) 2026 ktiays (UiUi)
//! Copyright (c) 2025-2026 ktiays (IPR)
//! Copyright (c) 2024-Present ktiays (Respring)
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy of this software
//! and associated documentation files (the "Software"), to deal in the Software without
//! restriction, including without limitation the rights to use, copy, modify, merge, publish,
//! distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
//! Software is furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all copies or
//! substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
//! BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
//! NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
//! DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
//! ```

use crate::spring::{Spring, tune, unit};
use std::f64::consts::TAU;

/// A spring as its period (seconds) and its damping (1: no bounce), as the numbers below are given.
#[derive(Clone, Copy, Debug)]
struct Period {
    response: f64,
    damping: f64,
}

const fn period(response: f64, damping: f64) -> Period {
    Period { response, damping }
}

/// The selection landing on a tab, following a drag, and taking the width of its tab.
const SETTLE: Period = period(0.4, 0.85);
const FOLLOW: Period = period(0.2, 0.85);
const SIZE: Period = period(0.25, 1.0);
/// Lifted, the lens is this much wider and taller than the resting pill (px), and magnifies by this much.
const LIFT: f64 = 16.0;
pub const MAGNIFY: f64 = 0.16;
/// Rising, and going down again; the glass clears and fades with these.
const RISE: Period = period(0.25, 1.0);
const FADE: Period = period(0.4, 1.0);
/// Up for this long (seconds) at the least, however short the press.
const HANG: f64 = 0.22;
/// Let go, the lens stays up until it is this near its tab (px).
const NEAR: f64 = 8.0;
/// The furthest a pull takes the bar (px), whichever way.
const PULL: f64 = 32.0;

/// The bar's swell and pull, by its size: longer bars swell less, taller ones are heavier.
#[derive(Clone, Copy, Debug)]
struct Weight {
    scale: f64,
    threshold: f64,
    hold: Period,
    release: Period,
}

fn weigh(w: f64, h: f64) -> Weight {
    let long = w.max(h);
    let small = long < 120.0;
    let share = |v: f64| {
        if small { 0.0 } else { unit((v - 44.0) / 116.0) }
    };
    let (t, s) = (share(w.min(h)), share(long));
    Weight {
        scale: if long > 0.0 {
            1.0 + (16.0 - 12.0 * t) / long
        } else {
            1.0
        },
        threshold: if small { 2000.0 } else { 6000.0 + 18000.0 * t },
        hold: period(0.262 + 0.052 * s, 0.625),
        release: period(0.4 - 0.04 * s, 0.375 + 0.225 * s),
    }
}

/// `per`: how many px one of the spring's own units is on screen. Within a hundredth of a px, and nearly still, it rests.
fn step(s: &mut Spring, target: f64, by: Period, dt: f64, per: f64) -> bool {
    let moving = s.step(target, tune(TAU / by.response, by.damping), dt);
    if !moving || (s.x - target).abs() * per >= 0.01 || s.v.abs() * per >= 0.2 {
        return moving;
    }
    *s = Spring::at(target);
    false
}

/// `clamp(v, low, high)` of the kit, which takes bounds the wrong way round too.
fn clamp(v: f64, low: f64, high: f64) -> f64 {
    v.max(low).min(high)
}

/// Past `low` and `high` a value goes on only a little further, and ever less.
fn soft(x: f64, low: f64, high: f64) -> f64 {
    let edge = clamp(x, low, high);
    let tail = (high - low) / 3.0;
    if tail > 0.0 {
        edge + tail * ((0.55 * (x - edge)) / tail).tanh()
    } else {
        edge
    }
}

/// The lens gives way to its own speed: speeding up it lengthens and thins, slowing down it gathers.
#[derive(Clone, Copy, Debug)]
struct Flex {
    width: Spring,
    height: Spring,
    drift: Spring,
    at: Option<f64>,
    speed: f64,
    change: f64,
    sampled: bool,
    since: f64,
    /// Where the three are on their way to, worked out at the end of the frame before.
    to: [f64; 3],
    by: Period,
}

impl Default for Flex {
    fn default() -> Self {
        Self {
            width: Spring::at(1.0),
            height: Spring::at(1.0),
            drift: Spring::default(),
            at: None,
            speed: 0.0,
            change: 0.0,
            sampled: false,
            since: 0.0,
            to: [1.0, 1.0, 0.0],
            by: period(0.444, 0.56),
        }
    }
}

impl Flex {
    fn reset(&mut self) {
        *self = Self {
            by: self.by,
            ..Self::default()
        };
    }

    /// `x`: the lens's centre on the page; `w`, `h`: the size it is on its way to.
    fn step(&mut self, dt: f64, x: f64, w: f64, h: f64) -> bool {
        self.since += dt;
        let drawn = x + self.drift.x * self.width.x;
        match self.at {
            Some(at) if self.since <= 0.05 + 1e-9 => {
                if self.since >= 0.4 / 120.0 {
                    let next = at + 0.3 * (drawn - at);
                    let weight = if self.sampled { 0.3 } else { 1.0 };
                    let now = self.speed + weight * ((next - at) / self.since - self.speed);
                    self.change +=
                        weight * ((now.abs() - self.speed.abs()) / self.since - self.change);
                    self.speed = now;
                    self.at = Some(next);
                    self.sampled = true;
                    self.since = 0.0;
                }
            }
            _ => {
                self.sampled = false;
                self.at = Some(drawn);
                (self.speed, self.change, self.since) = (0.0, 0.0, 0.0);
            }
        }
        let a = step(&mut self.width, self.to[0], self.by, dt, w);
        let b = step(&mut self.height, self.to[1], self.by, dt, h);
        let c = step(&mut self.drift, self.to[2], self.by, dt, 1.0);
        let t = unit((w.min(h) - 37.0) / 33.0);
        let room = 10.0 + 90.0 * t;
        let low = 0.9 - 0.15 * t;
        let high = 1.1 + 0.05 * t;
        let push = if self.change.abs() < 0.001 {
            0.0
        } else {
            self.change / (2000.0 + 500.0 * t)
        };
        let widest = high.min(1.0 + room / w);
        let thinnest = low.max(1.0 - room / h);
        let sx = soft(1.0 + push * (widest - 1.0), low.max(1.0 - room / w), widest);
        let sy = soft(
            1.0 + push * (thinnest - 1.0),
            thinnest,
            high.min(1.0 + room / h),
        );
        let back = if self.speed < -0.001 { -1.0 } else { 1.0 };
        self.to = [sx, sy, (((1.0 - sx) * w) / 2.0) * back];
        self.by = period(0.444 + 0.056 * t, 0.56 + 0.34 * t);
        a || b || c || (sx - self.width.x).abs() > 1e-4 || (sy - self.height.x).abs() > 1e-4
    }
}

/// A tab's resting pill along the bar (px from the bar's left): its centre and width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabSlot {
    pub x: f64,
    pub w: f64,
    pub off: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabBarSize {
    pub w: f64,
    pub h: f64,
    pub slots: Vec<TabSlot>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TabBarFrame {
    /// The bar: how far it has been pulled (px) and its scale each way.
    pub pull: [f64; 2],
    pub scale: [f64; 2],
    /// The selection, in the bar's own px: its centre along the bar, its width, and how much taller than the resting
    /// pill (px) and × that it is.
    pub x: f64,
    pub w: f64,
    pub grow: f64,
    pub sy: f64,
    /// How far the glass is up (0 to 1), and its size with it.
    pub up: f64,
    pub size: f64,
    pub moving: bool,
}

#[derive(Clone, Copy, Debug)]
struct Hold {
    index: usize,
    from: [f64; 2],
    over: usize,
    dragged: bool,
}

/// Where the bar is on its way to: its swell, how far it is pulled, and how much more it stretches one way than the other.
#[derive(Clone, Copy, Debug)]
struct Goal {
    grow: f64,
    x: f64,
    y: f64,
    strain: f64,
}

const STILL: Goal = Goal {
    grow: 1.0,
    x: 0.0,
    y: 0.0,
    strain: 0.0,
};

#[derive(Clone, Debug)]
pub struct TabBarMotion {
    at: TabBarSize,
    index: usize,
    x: Spring,
    w: Spring,
    goal: f64,
    wide: f64,
    how: Period,
    /// The glass going up and down.
    lift: Spring,
    clear: Spring,
    raised: bool,
    raised_for: f64,
    lowering: bool,
    /// Let go away from its tab: the lens stays up until it is nearly there.
    arriving: bool,
    flex: Flex,
    bending: bool,
    /// The bar under the press.
    weight: Weight,
    grow: Spring,
    pull_x: Spring,
    pull_y: Spring,
    strain: Spring,
    to: Goal,
    hold: Option<Hold>,
}

impl TabBarMotion {
    pub fn new(at: TabBarSize, selected: usize) -> Self {
        let x = at.slots.get(selected).map_or(at.w / 2.0, |s| s.x);
        let w = at.slots.get(selected).map_or(at.h, |s| s.w);
        Self {
            index: selected,
            x: Spring::at(x),
            w: Spring::at(w),
            goal: x,
            wide: w,
            how: SETTLE,
            lift: Spring::default(),
            clear: Spring::default(),
            raised: false,
            raised_for: 0.0,
            lowering: false,
            arriving: false,
            flex: Flex::default(),
            bending: false,
            weight: weigh(at.w, at.h),
            grow: Spring::at(1.0),
            pull_x: Spring::default(),
            pull_y: Spring::default(),
            strain: Spring::default(),
            to: STILL,
            hold: None,
            at,
        }
    }

    fn centre(&self, i: usize) -> f64 {
        self.at.slots.get(i).map_or(self.at.w / 2.0, |s| s.x)
    }

    /// The tab at a point along the bar; the chosen one keeps what it shares with its neighbours.
    fn tab_at(&self, px: f64) -> Option<usize> {
        let inside = |s: &TabSlot| px >= s.x - s.w / 2.0 && px < s.x + s.w / 2.0;
        if self.at.slots.get(self.index).is_some_and(inside) {
            return Some(self.index);
        }
        self.at.slots.iter().position(inside)
    }

    /// The tab nearest to a point, for a pointer that has left the bar.
    fn nearest(&self, px: f64) -> usize {
        let far = |i: &usize| (self.centre(*i) - px).abs();
        (0..self.at.slots.len())
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap_or(0)
    }

    fn travel(&mut self, i: usize, target: f64, by: Period) {
        self.goal = target;
        self.wide = self.at.slots.get(i).map_or(self.wide, |s| s.w);
        self.how = by;
    }

    fn pull_to(&mut self, p: [f64; 2]) {
        let Some(Hold { from, .. }) = self.hold else {
            return;
        };
        // Within the bar only a quarter of the way counts; past its edge, all of it.
        let along = |now: f64, start: f64, length: f64| {
            let way = now - start;
            let inside = clamp(now, 0.0, length) - clamp(start, 0.0, length);
            let far = (way.abs() - 0.75 * inside.abs()) / self.weight.threshold;
            way.signum() * (PULL / length.max(1.0)).min(far)
        };
        let dx = along(p[0], from[0], self.at.w);
        let dy = along(p[1], from[1], self.at.h);
        self.to = Goal {
            grow: self.weight.scale,
            x: dx * self.at.w,
            y: dy * self.at.h,
            strain: dx.abs() - dy.abs(),
        };
    }

    pub fn selected(&self) -> usize {
        self.index
    }

    pub fn held(&self) -> bool {
        self.hold.is_some()
    }

    /// The tab under the pointer that holds the bar, or the chosen one.
    pub fn over(&self) -> usize {
        self.hold.map_or(self.index, |h| h.over)
    }

    /// New measurements: at rest, the selection is simply there.
    pub fn layout(&mut self, next: TabBarSize) {
        self.at = next;
        self.weight = weigh(self.at.w, self.at.h);
        if self.hold.is_none() {
            self.travel(self.index, self.centre(self.index), SETTLE);
        }
    }

    /// The bar is still: put everything where it rests.
    pub fn rest(&mut self, i: usize) {
        self.index = i;
        self.travel(i, self.centre(i), SETTLE);
        self.x = Spring::at(self.goal);
        self.w = Spring::at(self.wide);
    }

    pub fn press(&mut self, p: [f64; 2]) -> bool {
        let Some(i) = self.tab_at(p[0]).filter(|i| !self.at.slots[*i].off) else {
            return false;
        };
        (self.arriving, self.lowering) = (false, false);
        self.hold = Some(Hold {
            index: i,
            from: p,
            over: i,
            dragged: false,
        });
        self.pull_to(p);
        self.travel(i, self.centre(i), SETTLE);
        (self.raised, self.raised_for) = (true, 0.0);
        true
    }

    pub fn drag_to(&mut self, p: [f64; 2]) {
        let Some(mut hold) = self.hold else { return };
        let way = p[0] - hold.from[0];
        hold.over = self.tab_at(p[0]).unwrap_or_else(|| self.nearest(p[0]));
        let still = way == 0.0 && !hold.dragged;
        hold.dragged |= !still;
        self.hold = Some(hold);
        self.pull_to(p);
        if still {
            return;
        }
        let half = self.at.slots.get(hold.over).map_or(self.wide, |s| s.w) / 2.0;
        let to = clamp(
            self.centre(hold.index) + way,
            half,
            half.max(self.at.w - half),
        );
        self.travel(hold.over, to, FOLLOW);
    }

    /// Let go: the selection lands on the tab under the pointer, or (`choose` false) goes back. The tab it lands on.
    pub fn release(&mut self, choose: bool) -> usize {
        let Some(Hold { over, .. }) = self.hold.take() else {
            return self.index;
        };
        self.to = STILL;
        if choose && self.at.slots.get(over).is_some_and(|s| !s.off) {
            self.index = over;
        }
        self.travel(self.index, self.centre(self.index), SETTLE);
        self.arriving = (self.x.x - self.goal).abs() >= NEAR;
        self.lowering = !self.arriving;
        self.index
    }

    /// Chosen from outside (a key, a controlled value): the pill slides there, and stays a pill.
    pub fn select(&mut self, i: usize) {
        if self.hold.is_some() || i == self.index {
            return;
        }
        self.index = i;
        self.travel(i, self.centre(i), SETTLE);
    }

    pub fn step(&mut self, dt: f64) -> TabBarFrame {
        let a = step(&mut self.x, self.goal, self.how, dt, 1.0);
        let b = step(&mut self.w, self.wide, SIZE, dt, 1.0);
        if self.arriving && (self.x.x - self.goal).abs() < NEAR {
            (self.arriving, self.lowering) = (false, true);
        }
        self.raised_for += dt;
        if self.lowering && self.raised_for >= HANG {
            (self.raised, self.lowering) = (false, false);
        }
        let high = f64::from(u8::from(self.raised));
        let c = step(&mut self.lift, high, RISE, dt, LIFT);
        let clears = if self.raised { RISE } else { FADE };
        let d = step(&mut self.clear, high, clears, dt, 2.0);
        let (w, h) = (self.at.w, self.at.h);
        let by = if self.hold.is_some() {
            self.weight.hold
        } else {
            self.weight.release
        };
        let e = step(&mut self.grow, self.to.grow, by, dt, w);
        let f = step(&mut self.pull_x, self.to.x, by, dt, 1.0);
        let g = step(&mut self.pull_y, self.to.y, by, dt, 1.0);
        let s = step(&mut self.strain, self.to.strain, by, dt, w);
        let sx = (self.grow.x + self.strain.x).max(0.01);
        let sy = (self.grow.x - self.strain.x).max(0.01);
        // (On until the lens has its own shape back: let go of sooner, it would snap to it.)
        if self.raised || c || d || self.bending {
            let more = LIFT * high;
            let x = w / 2.0 + self.pull_x.x * sx + (self.x.x - w / 2.0) * sx;
            self.bending = self.flex.step(dt, x, self.wide + more, h - 8.0 + more);
        } else {
            self.flex.reset();
        }
        let Flex {
            width,
            height,
            drift,
            ..
        } = self.flex;
        TabBarFrame {
            pull: [self.pull_x.x * sx, self.pull_y.x * sy],
            scale: [sx, sy],
            x: self.x.x + drift.x * width.x,
            w: (self.w.x + LIFT * self.lift.x) * width.x,
            grow: LIFT * self.lift.x,
            sy: height.x,
            up: unit(self.clear.x),
            size: self.lift.x,
            moving: a
                || b
                || c
                || d
                || e
                || f
                || g
                || s
                || self.bending
                || self.arriving
                || self.lowering
                || self.hold.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar() -> TabBarMotion {
        let slots = (0..5)
            .map(|i| TabSlot {
                x: 51.0 + 86.0 * f64::from(i),
                w: 94.0,
                off: i == 3,
            })
            .collect();
        let size = TabBarSize {
            w: 446.0,
            h: 62.0,
            slots,
        };
        TabBarMotion::new(size, 0)
    }

    fn run(m: &mut TabBarMotion, frames: usize) -> TabBarFrame {
        (0..frames)
            .map(|_| m.step(1.0 / 60.0))
            .last()
            .unwrap_or_default()
    }

    #[test]
    fn short_press_still_shows_the_glass() {
        let mut m = bar();
        assert!(m.press([51.0, 31.0]));
        m.step(1.0 / 60.0);
        assert_eq!(m.release(true), 0);
        assert!(run(&mut m, 11).up > 0.8);
        let end = run(&mut m, 240);
        assert!(!end.moving && end.up == 0.0);
        assert_eq!((end.x, end.w, end.scale), (51.0, 94.0, [1.0; 2]));
    }

    #[test]
    fn past_an_end_the_tab_there_is_chosen_and_the_bar_stretches() {
        let mut m = bar();
        m.press([137.0, 31.0]);
        m.drag_to([3000.0, 31.0]);
        let held = run(&mut m, 200);
        assert_eq!(m.over(), 4);
        assert!(held.moving && held.scale[0] > held.scale[1]);
        assert!(held.pull[0] > 30.0 && held.pull[1] == 0.0);
        // The lens stays within the bar.
        assert!((held.x - (446.0 - 47.0)).abs() < 1.0);
        assert_eq!(m.release(true), 4);
    }

    #[test]
    fn disabled_tab_is_neither_pressed_nor_dropped_on() {
        let mut m = bar();
        assert!(!m.press([309.0, 31.0]));
        m.press([223.0, 31.0]);
        m.drag_to([309.0, 31.0]);
        assert_eq!(m.release(true), 0);
        assert!(run(&mut m, 2).up > 0.0);
    }

    #[test]
    fn chosen_from_outside_it_stays_a_pill() {
        let mut m = bar();
        m.select(2);
        for _ in 0..60 {
            assert_eq!(m.step(1.0 / 60.0).up, 0.0);
        }
        assert_eq!(run(&mut m, 120).x, 223.0);
    }
}
