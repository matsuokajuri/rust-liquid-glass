//! What the original leaves to the browser: easing curves, transitions and animations of CSS, worked out
//! as the browser does.

/// `cubic-bezier(x1, y1, x2, y2)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ease(pub f64, pub f64, pub f64, pub f64);

pub const LINEAR: Ease = Ease(0.0, 0.0, 1.0, 1.0);
/// CSS's own `ease`, `ease-in-out` and `ease-out`.
pub const EASE: Ease = Ease(0.25, 0.1, 0.25, 1.0);
pub const EASE_IN_OUT: Ease = Ease(0.42, 0.0, 0.58, 1.0);
pub const EASE_OUT: Ease = Ease(0.0, 0.0, 0.58, 1.0);
/// The site's theme: the class `ease-out` of Tailwind, which the `quick` tempo takes too.
pub const QUICK_OUT: Ease = Ease(0.23, 1.0, 0.32, 1.0);
/// The curve most of the kit's own changes of place run on.
pub const SOFT_OUT: Ease = Ease(0.2, 0.8, 0.2, 1.0);

impl Ease {
    /// How far the change is, at `t` of its time (0 to 1).
    pub fn at(&self, t: f64) -> f64 {
        let Ease(x1, y1, x2, y2) = *self;
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        let along = |a: f64, b: f64, s: f64| {
            let (c, d) = (3.0 * a, 3.0 * (b - a) - 3.0 * a);
            ((1.0 - c - d) * s + d) * s * s + c * s
        };
        // (x grows all the way for the curves CSS allows: halving finds the one place.)
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..48 {
            let middle = (low + high) / 2.0;
            if along(x1, x2, middle) < t {
                low = middle;
            } else {
                high = middle;
            }
        }
        along(y1, y2, (low + high) / 2.0)
    }
}

/// A length as the browser's layout keeps it: in 64ths of a px, what is over cut off and not rounded.
pub fn laid(length: f64) -> f64 {
    (length * 64.0 + 1e-9f64.copysign(length)).trunc() / 64.0
}

/// A length as `getComputedStyle` tells it: six digits, no more.
pub fn told(length: f64) -> f64 {
    let whole = length.abs().max(1.0).log10().floor() as i32 + 1;
    let unit = 10f64.powi(6 - whole);
    (length * unit).round() / unit
}

/// A colour as the original's `resolveColor` has it: painted on a canvas of 8 bits, which keeps it multiplied by its
/// alpha, and read back (a half goes to the even one).
pub fn read_back(color: [f64; 4]) -> [f64; 4] {
    let whole = |v: f64| (v * 255.0).round_ties_even().clamp(0.0, 255.0);
    let a = whole(color[3]);
    let back = |v: f64| {
        if a == 0.0 {
            0.0
        } else {
            (whole(v * a / 255.0) * 255.0 / a)
                .round_ties_even()
                .min(255.0)
                / 255.0
        }
    };
    [back(color[0]), back(color[1]), back(color[2]), a / 255.0]
}

/// How far an animation is that began at `since` (`animation-fill-mode: both`): eased, 0 to 1.
pub fn played(now: f64, since: f64, delay: f64, time: f64, ease: Ease) -> f64 {
    ease.at((now - since - delay) / time.max(1e-9))
}

/// A property under `transition`. It starts where it is whenever it is told to go elsewhere, and turned back
/// half way it takes as much less time as it had gone (CSS Transitions, "faster reversing of interrupted transitions").
#[derive(Clone, Copy, Debug)]
pub struct Transition {
    from: f64,
    to: f64,
    since: f64,
    time: f64,
    ease: Ease,
    /// When it was told to go: `since` less the delay.
    told: f64,
    /// What turning back would return to, and how much of the full time this run had.
    back: f64,
    share: f64,
}

impl Transition {
    /// At rest.
    pub fn at(value: f64) -> Self {
        Self {
            from: value,
            to: value,
            since: 0.0,
            time: 0.0,
            ease: LINEAR,
            told: f64::NEG_INFINITY,
            back: value,
            share: 1.0,
        }
    }

    pub fn target(&self) -> f64 {
        self.to
    }

    pub fn moving(&self, now: f64) -> bool {
        // (Less a hair: a sum of times in seconds carries noise that the browser's ms do not.)
        self.from != self.to && now < self.since + self.time - 1e-7
    }

    /// When it comes to rest, or did.
    pub fn ends(&self) -> f64 {
        self.since + self.time
    }

    pub fn value(&self, now: f64) -> f64 {
        if !self.moving(now) {
            return self.to;
        }
        self.from + (self.to - self.from) * self.ease.at((now - self.since) / self.time)
    }

    /// The style says `to` from this frame on.
    pub fn go(&mut self, to: f64, now: f64, time: f64, ease: Ease) {
        self.go_after(to, now, 0.0, time, ease);
    }

    /// The same, for one that may still be on its way: a browser turns it where the last frame, at `last`, showed it.
    pub fn turn(&mut self, to: f64, last: f64, now: f64, time: f64, ease: Ease) {
        self.leave(to, last, now, 0.0, time, ease);
    }

    /// The same with a `transition-delay`.
    pub fn go_after(&mut self, to: f64, now: f64, delay: f64, time: f64, ease: Ease) {
        self.leave(to, now, now, delay, time, ease);
    }

    fn leave(&mut self, to: f64, last: f64, now: f64, delay: f64, time: f64, ease: Ease) {
        if to == self.to {
            return;
        }
        let here = self.value(last);
        if time + delay <= 0.0 || here == to {
            *self = Self::at(to);
            return;
        }
        let (mut share, mut back) = (1.0, here);
        if self.moving(last) && self.back == to {
            let gone = self.ease.at((last - self.since) / self.time);
            share = (gone * self.share + 1.0 - self.share).abs().clamp(0.0, 1.0);
            back = self.to;
        }
        *self = Self {
            from: here,
            to,
            since: now + delay,
            time: time * share,
            ease,
            told: now,
            back,
            share,
        };
    }

    /// Told to go at `last` or after it, it sets out `by` later: a change made while nothing was drawn is
    /// first seen on the next frame.
    pub fn hold_back(&mut self, last: f64, by: f64) {
        if self.told >= last {
            self.since += by;
            self.told += by;
        }
    }

    /// At once, with no transition.
    pub fn set(&mut self, to: f64) {
        *self = Self::at(to);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_width_that_is_read_back_loses_a_64th() {
        assert_eq!(told(37.703125), 37.7031);
        assert_eq!(laid(37.703125), 37.703125);
        assert_eq!(laid(told(37.703125)), 37.6875);
        assert_eq!((laid(told(43.0625)), laid(-0.02)), (43.0625, -0.015625));
    }

    #[test]
    fn a_clear_colour_is_read_back_from_8_bits() {
        let read = |c: [u8; 3], a| {
            let [r, g, b] = c.map(|v| f64::from(v) / 255.0);
            read_back([r, g, b, a]).map(|v| (v * 255.0).round())
        };
        assert_eq!(
            read([225, 29, 72], 136.0 / 255.0),
            [225.0, 28.0, 71.0, 136.0]
        );
        assert_eq!(read([225, 29, 72], 0.8), [225.0, 29.0, 72.0, 204.0]);
        assert_eq!(read([9, 9, 9], 0.0), [0.0; 4]);
    }

    #[test]
    fn curves_go_from_one_end_to_the_other() {
        assert!((LINEAR.at(0.3) - 0.3).abs() < 1e-12);
        // (Chrome's own value of `ease` half way.)
        assert!((EASE.at(0.5) - 0.802_403_4).abs() < 1e-5);
        assert_eq!((SOFT_OUT.at(-1.0), SOFT_OUT.at(2.0)), (0.0, 1.0));
    }

    /// Turned back after a tenth of its time, it takes only as long as the way it had come.
    #[test]
    fn turning_back_half_way_is_faster() {
        let mut t = Transition::at(0.0);
        t.go(1.0, 0.0, 1.0, LINEAR);
        assert!((t.value(0.1) - 0.1).abs() < 1e-12);
        t.go(0.0, 0.1, 1.0, LINEAR);
        assert!((t.value(0.15) - 0.05).abs() < 1e-9);
        assert!(!t.moving(0.201) && t.value(0.201) == 0.0);
    }

    #[test]
    fn nothing_moves_before_its_delay_is_over() {
        let mut t = Transition::at(1.0);
        t.go_after(0.0, 0.0, 0.2, 0.3, LINEAR);
        assert!(t.moving(0.1) && t.value(0.2) == 1.0);
        assert!((t.value(0.35) - 0.5).abs() < 1e-9);
        // Called back before it has set out: nothing to do.
        let mut back = t;
        back.go_after(1.0, 0.1, 0.2, 0.3, LINEAR);
        assert!(!back.moving(0.1) && back.value(0.3) == 1.0);
        // First seen a second later.
        t.hold_back(0.0, 1.0);
        assert!((t.value(1.35) - 0.5).abs() < 1e-9);
    }
}
