//! A CSS property made of several numbers (`translate`, `scale`, a colour) under `transition`, with a
//! delay and any timing function the kit uses, `linear()` included. [`crate::css::Transition`] is the
//! same for one number without a delay.

use std::rc::Rc;

use crate::css::Ease;

/// `transition-timing-function`.
#[derive(Clone, Debug, PartialEq)]
pub enum Timing {
    Curve(Ease),
    /// `linear(a, b, …)`: these values, evenly apart in time.
    Stops(Rc<[f64]>),
}

impl Timing {
    pub fn stops(all: &[f64]) -> Self {
        Self::Stops(all.into())
    }

    pub fn at(&self, t: f64) -> f64 {
        match self {
            Self::Curve(ease) => ease.at(t),
            Self::Stops(all) if all.len() < 2 => all.first().copied().unwrap_or(t),
            Self::Stops(all) => {
                let place = t.clamp(0.0, 1.0) * (all.len() - 1) as f64;
                let i = (place.floor() as usize).min(all.len() - 2);
                all[i] + (all[i + 1] - all[i]) * (place - i as f64)
            }
        }
    }
}

/// How a property goes to a new value: for how long, after what delay (seconds), and along what.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub time: f64,
    pub wait: f64,
    pub timing: Timing,
}

impl Way {
    pub const fn new(time: f64, ease: Ease) -> Self {
        Self {
            time,
            wait: 0.0,
            timing: Timing::Curve(ease),
        }
    }
    pub const fn along(time: f64, timing: Timing) -> Self {
        Self {
            time,
            wait: 0.0,
            timing,
        }
    }
    #[must_use]
    pub fn after(mut self, wait: f64) -> Self {
        self.wait = wait;
        self
    }
}

/// `transition-timing-function` of Tailwind's `transition-*` classes when no other is asked for.
pub const TAILWIND: Ease = Ease(0.4, 0.0, 0.2, 1.0);

/// The property.
#[derive(Clone, Debug)]
pub struct Moves<const N: usize> {
    from: [f64; N],
    to: [f64; N],
    /// When its run ends: a run under way (or still waiting), from when, and how.
    run: Option<(f64, Way)>,
    /// What turning back would return to, and how much of the whole time this run has ("reversing shortening factor").
    back: [f64; N],
    share: f64,
}

impl<const N: usize> Moves<N> {
    /// At rest.
    pub fn at(value: [f64; N]) -> Self {
        Self {
            from: value,
            to: value,
            run: None,
            back: value,
            share: 1.0,
        }
    }

    pub fn target(&self) -> [f64; N] {
        self.to
    }

    /// Seconds until it is over (0 at rest).
    pub fn left(&self, now: f64) -> f64 {
        self.run.as_ref().map_or(0.0, |(since, way)| {
            (since + way.wait + way.time - now).max(0.0)
        })
    }

    pub fn moving(&self, now: f64) -> bool {
        self.left(now) > 0.0
    }

    /// How far its timing function is.
    fn along(&self, now: f64) -> f64 {
        let Some((since, way)) = &self.run else {
            return 1.0;
        };
        let t = now - since - way.wait;
        if t < 0.0 {
            0.0
        } else if t >= way.time {
            1.0
        } else {
            way.timing.at(t / way.time)
        }
    }

    pub fn value(&self, now: f64) -> [f64; N] {
        if !self.moving(now) {
            return self.to;
        }
        let k = self.along(now);
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k)
    }

    /// The style says `to` on this frame. `None`: the property is not (or no longer) under `transition`: it is there at once.
    pub fn go(&mut self, to: [f64; N], now: f64, way: Option<&Way>) {
        self.go_seen(to, now, now, way);
    }

    /// The same of a style that was worked out before this frame, when `seen` was the last one: it sets out from what
    /// that frame showed. (A page that measures itself after a change has its styles worked out there and then, and the
    /// clock of what moves stands still between frames. What only the frame itself finds out, as what is under the
    /// pointer, goes from where things have got to on it.)
    pub fn go_seen(&mut self, to: [f64; N], seen: f64, now: f64, way: Option<&Way>) {
        let Some(way) = way.filter(|w| w.time + w.wait > 0.0) else {
            *self = Self::at(to);
            return;
        };
        if to == self.to {
            return;
        }
        let here = self.value(seen);
        if here == to {
            *self = Self::at(to);
            return;
        }
        let (mut share, mut back) = (1.0, here);
        if self.moving(seen) && self.back == to {
            share = (self.along(seen) * self.share + 1.0 - self.share)
                .abs()
                .clamp(0.0, 1.0);
            back = self.to;
        }
        *self = Self {
            from: here,
            to,
            run: Some((
                now,
                Way {
                    time: way.time * share,
                    wait: if way.wait < 0.0 {
                        way.wait * share
                    } else {
                        way.wait
                    },
                    timing: way.timing.clone(),
                },
            )),
            back,
            share,
        };
    }
}

/// A spring from 0 to 1 as a CSS `linear()` easing, and the time it is sampled over: until it is within a
/// five-hundredth of its rest. (`springEasing` of glass-toast.tsx in 24 steps, and `springCurve` of glass-input.tsx
/// in 48: CSS runs them, on the same sums.)
pub fn spring(mass: f64, stiffness: f64, damping: f64, steps: usize) -> Way {
    let (mass, stiffness) = (mass.max(0.05), stiffness.max(1.0));
    let omega = (stiffness / mass).sqrt();
    let zeta = (damping / (2.0 * (stiffness * mass).sqrt())).max(0.05);
    let time = (500f64.ln() / (zeta.min(1.0) * omega)).clamp(0.15, 3.0);
    let at = |t: f64| {
        if zeta < 1.0 {
            let wd = omega * (1.0 - zeta * zeta).sqrt();
            let swing = (wd * t).cos() + ((zeta * omega) / wd) * (wd * t).sin();
            return 1.0 - (-zeta * omega * t).exp() * swing;
        }
        // Critically damped (heavier damping is drawn as this: it only arrives later).
        1.0 - (-omega * t).exp() * (1.0 + omega * t)
    };
    let steps = steps.max(1);
    let stops: Vec<f64> = (0..=steps)
        .map(|i| match i {
            i if i == steps => 1.0,
            i => crate::layer::fixed(at(time * i as f64 / steps as f64), 3),
        })
        .collect();
    Way::along(crate::layer::fixed(time, 3), Timing::stops(&stops))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css::LINEAR;

    #[test]
    fn linear_goes_from_stop_to_stop() {
        let t = Timing::stops(&[0.0, 0.5, 1.2, 1.0]);
        assert_eq!((t.at(0.0), t.at(1.0)), (0.0, 1.0));
        assert!((t.at(0.5) - 0.85).abs() < 1e-12);
        assert_eq!(Timing::stops(&[]).at(0.3), 0.3);
    }

    #[test]
    fn it_waits_and_turns_back_in_less_time() {
        let way = Way::new(1.0, LINEAR).after(0.5);
        let mut m = Moves::at([0.0, 10.0]);
        m.go([1.0, 0.0], 0.0, Some(&way));
        assert_eq!(m.value(0.5), [0.0, 10.0]);
        assert!((m.value(0.75)[0] - 0.25).abs() < 1e-12);
        m.go([0.0, 10.0], 0.75, Some(&Way::new(1.0, LINEAR)));
        assert!((m.left(0.75) - 0.25).abs() < 1e-12);
        m.go([5.0, 5.0], 0.8, None);
        assert_eq!((m.value(0.8), m.left(0.8)), ([5.0, 5.0], 0.0));
    }

    #[test]
    fn what_was_worked_out_before_the_frame_sets_out_from_the_last_one() {
        let way = Way::new(1.0, LINEAR);
        let mut m = Moves::at([0.0]);
        m.go([1.0], 0.0, Some(&way));
        m.go_seen([0.5], 0.2, 0.3, Some(&way));
        assert!((m.value(0.3)[0] - 0.2).abs() < 1e-12);
        assert_eq!(m.left(0.3), 1.0);
    }

    /// The curve a toast arrives on, whose stops the original writes out as its fallback.
    #[test]
    fn the_spring_of_a_toast() {
        let way = spring(1.0, 256.0, 19.2, 24);
        assert!((way.time - 0.647).abs() < 1e-9);
        let Timing::Stops(all) = &way.timing else {
            unreachable!()
        };
        assert_eq!(all.len(), 25);
        let most = all.iter().copied().fold(0.0, f64::max);
        assert!((most - 1.094).abs() < 0.003, "{most}");
    }
}
