//! CSS transitions: one number on its way from one value to another, as a browser runs it.

/// A CSS `cubic-bezier(x1, y1, x2, y2)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bezier(pub [f64; 4]);

/// The site's (and Tailwind's) `ease-out` as the original's classes have it: its theme sets it to this curve.
pub const EASE_OUT: Bezier = Bezier([0.23, 1.0, 0.32, 1.0]);
/// What a `transition-*` class of Tailwind runs on when nothing else is said.
pub const EASE: Bezier = Bezier([0.4, 0.0, 0.2, 1.0]);

impl Bezier {
    /// How far along it is (0 to 1) at a share of its time (0 to 1).
    pub fn at(&self, x: f64) -> f64 {
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        let [x1, y1, x2, y2] = self.0;
        let on = |a: f64, b: f64, t: f64| {
            let u = 1.0 - t;
            3.0 * a * t * u * u + 3.0 * b * t * t * u + t * t * t
        };
        // x only ever grows with t, so halving finds it; 60 times is as far as a double goes.
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..60 {
            let t = (low + high) / 2.0;
            if on(x1, x2, t) < x {
                low = t;
            } else {
                high = t;
            }
        }
        on(y1, y2, (low + high) / 2.0)
    }
}

/// How a property goes to its new value: `transition-duration`, `-delay` and `-timing-function`, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    pub long: f64,
    pub wait: f64,
    pub ease: Bezier,
}

impl Way {
    pub const fn new(long: f64, wait: f64, ease: Bezier) -> Self {
        Self { long, wait, ease }
    }
}

/// One property under a transition. Turned round before it has arrived, the way back takes as much
/// less time as the way it had come was short of the whole (CSS Transitions, "reversing").
#[derive(Clone, Copy, Debug)]
pub struct Transition {
    from: f64,
    to: f64,
    start: f64,
    way: Way,
    /// The value it set out from before it was turned round, and how much of the full time this way takes.
    origin: f64,
    share: f64,
}

impl Transition {
    /// At rest on a value.
    pub const fn at(x: f64) -> Self {
        Self {
            from: x,
            to: x,
            start: f64::NEG_INFINITY,
            way: Way::new(0.0, 0.0, EASE),
            origin: x,
            share: 1.0,
        }
    }

    /// Where it goes.
    pub fn target(&self) -> f64 {
        self.to
    }

    /// Its value at a moment.
    pub fn value(&self, now: f64) -> f64 {
        self.from + (self.to - self.from) * self.way.ease.at(self.along(now))
    }

    fn along(&self, now: f64) -> f64 {
        let t = now - self.start - self.way.wait;
        if t >= self.way.long {
            1.0
        } else {
            (t / self.way.long).max(0.0)
        }
    }

    pub fn moving(&self, now: f64) -> bool {
        self.along(now) < 1.0
    }

    /// The style now says `to`. `still`: at once.
    pub fn go(&mut self, to: f64, way: Way, now: f64, still: bool) {
        if to == self.to && !still {
            return;
        }
        let here = self.value(now);
        if still || way.long + way.wait <= 0.0 || here == to {
            *self = Self::at(to);
            return;
        }
        let back = self.moving(now) && to == self.origin;
        let share = if back {
            (self.way.ease.at(self.along(now)) * self.share + 1.0 - self.share).clamp(0.0, 1.0)
        } else {
            1.0
        };
        *self = Self {
            from: here,
            to,
            start: now,
            way: Way {
                long: way.long * share,
                ..way
            },
            origin: if back { self.to } else { here },
            share,
        };
    }

    /// When it was told to go, by the clock its caller keeps.
    pub fn began(&self) -> f64 {
        self.start
    }

    /// It begins this much later: a change made between two frames is first seen on the second.
    pub fn later(&mut self, by: f64) {
        self.start += by;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_goes_through_its_ends_and_only_up() {
        for curve in [EASE, EASE_OUT, Bezier([0.645, 0.045, 0.355, 1.0])] {
            assert_eq!((curve.at(0.0), curve.at(1.0)), (0.0, 1.0));
            let all: Vec<f64> = (0..=100).map(|i| curve.at(f64::from(i) / 100.0)).collect();
            assert!(all.windows(2).all(|w| w[0] <= w[1]));
        }
        assert!((Bezier([0.25, 0.25, 0.75, 0.75]).at(0.3) - 0.3).abs() < 1e-12);
    }

    #[test]
    fn turned_round_half_way_it_takes_half_the_time() {
        let way = Way::new(1.0, 0.0, Bezier([0.25, 0.25, 0.75, 0.75]));
        let mut t = Transition::at(0.0);
        t.go(1.0, way, 10.0, false);
        assert!((t.value(10.5) - 0.5).abs() < 1e-9);
        t.go(0.0, way, 10.5, false);
        assert!(t.moving(10.9) && !t.moving(11.0001));
        assert!((t.value(10.75) - 0.25).abs() < 1e-9);
        // And once more: a quarter of the way from nothing.
        t.go(1.0, way, 10.75, false);
        assert!((t.value(11.5) - 1.0).abs() < 1e-9 && t.moving(11.49));
    }

    #[test]
    fn nothing_moves_before_its_delay_is_over() {
        let mut t = Transition::at(1.0);
        t.go(0.0, Way::new(0.3, 0.2, EASE), 0.0, false);
        assert_eq!(t.value(0.2), 1.0);
        assert!(t.value(0.25) < 1.0);
        // Called back before it has set out: nothing to do.
        t.go(1.0, Way::new(0.3, 0.2, EASE), 0.1, false);
        assert!(!t.moving(0.1));
    }
}
