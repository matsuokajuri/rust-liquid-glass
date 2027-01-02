//! The steps of a slider's value: how a place becomes a value and what a key adds to it. The kit
//! takes this from UI SDK; the sums are its own, so that the same press and the same keys give the same numbers.
//! Rewritten in Rust from the number code of `@ui-sdk/core` 0.1.0-beta.13 (Copyright 2026 Vercel, Inc., Apache-2.0: see
//! `LICENSE-APACHE`).

/// The range of a slider: its ends and its step, and what a large step is (Shift, Page Up, Page Down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steps {
    pub min: f64,
    pub max: f64,
    /// 0 or less: no steps.
    pub step: f64,
    pub large: f64,
}

/// What a key asks of a slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nudge {
    Step(i8),
    Large(i8),
    Min,
    Max,
}

/// How many digits a number has after the point when it is written out.
fn digits(v: f64) -> usize {
    if !v.is_finite() {
        return 0;
    }
    format!("{v}")
        .split('.')
        .nth(1)
        .map_or(0, str::len)
        .min(100)
}

/// Written out with so many digits and read again: no 0.30000000000000004.
fn cut(v: f64, digits: usize) -> f64 {
    format!("{v:.digits$}").parse().unwrap_or(v)
}

/// `a / b` to 15 digits, so that a whole number of steps is one.
fn steps(a: f64, b: f64) -> f64 {
    format!("{:.14e}", a / b).parse().unwrap_or(a / b)
}

impl Steps {
    fn from(&self) -> f64 {
        if self.min.is_finite() { self.min } else { 0.0 }
    }

    fn digits(&self) -> usize {
        digits(self.step).max(digits(self.from()))
    }

    /// The last step that is not past the end.
    pub fn last(&self) -> f64 {
        if !self.max.is_finite() || self.step <= 0.0 {
            return self.max;
        }
        let from = self.from();
        cut(
            from + steps(self.max - from, self.step).floor() * self.step,
            self.digits(),
        )
    }

    /// The value nearest to `v` that is a whole number of steps, inside the range.
    pub fn nearest(&self, v: f64) -> f64 {
        if self.step <= 0.0 {
            return v.min(self.max).max(self.min);
        }
        let from = self.from();
        // (A half goes up, as `Math.round` has it.)
        let whole = (steps(v - from, self.step) + 0.5).floor();
        let near = cut(from + whole * self.step, self.digits());
        cut(near.max(self.min).min(self.last()), self.digits())
    }

    /// The value a key goes to from `v`. Between two steps it goes to the next one that way.
    pub fn nudged(&self, v: f64, by: Nudge) -> f64 {
        match by {
            Nudge::Min => self.min,
            Nudge::Max => self.last(),
            Nudge::Large(way) => {
                let large = if self.large > 0.0 {
                    self.large
                } else {
                    self.step * 10.0
                };
                self.nearest((v + f64::from(way) * large).max(self.min).min(self.max))
            }
            Nudge::Step(way) => {
                let way = f64::from(way);
                if self.step <= 0.0 {
                    return (v + way).max(self.min).min(self.max);
                }
                let from = self.from();
                let at = steps(v - from, self.step);
                let whole = if at.fract() == 0.0 {
                    at
                } else if way > 0.0 {
                    at.floor()
                } else {
                    at.ceil()
                };
                let to = (from + (whole + way) * self.step)
                    .max(self.min)
                    .min(self.last());
                cut(to, self.digits())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn range(min: f64, max: f64, step: f64) -> Steps {
        Steps {
            min,
            max,
            step,
            large: (max - min) / 10.0,
        }
    }

    #[test]
    fn a_step_counts_from_the_start_of_the_range() {
        let odd = range(1.0, 10.0, 2.0);
        assert_eq!(odd.nearest(4.1), 5.0);
        assert_eq!(odd.nearest(10.0), 9.0, "10 is not on a step");
        assert_eq!(odd.nudged(5.0, Nudge::Max), 9.0);
    }

    #[test]
    fn tenths_stay_tenths() {
        let s = range(0.0, 1.0, 0.1);
        let mut v = 0.0;
        for want in [0.1, 0.2, 0.3, 0.4] {
            v = s.nudged(v, Nudge::Step(1));
            assert_eq!(v, want);
        }
    }

    #[test]
    fn a_key_from_between_two_steps_goes_to_the_next() {
        let s = range(0.0, 100.0, 10.0);
        assert_eq!(s.nudged(14.0, Nudge::Step(1)), 20.0);
        assert_eq!(s.nudged(14.0, Nudge::Step(-1)), 10.0);
        assert_eq!(s.nudged(95.0, Nudge::Large(1)), 100.0);
    }

    #[test]
    fn odd_ranges_do_not_panic() {
        for s in [
            range(0.0, 0.0, 0.0),
            range(5.0, 1.0, 2.0),
            range(f64::NAN, f64::INFINITY, 1.0),
        ] {
            for v in [0.0, f64::NAN, f64::INFINITY, -1e300] {
                let _ = s.nearest(v);
                let _ = s.nudged(v, Nudge::Step(1));
                let _ = s.nudged(v, Nudge::Large(-1));
            }
        }
    }
}
