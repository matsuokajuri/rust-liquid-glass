//! The picture of the page behind glass that travels over a page that is still (`slack` in glass-layer.tsx: a tile of an
//! Accordion, a toast, the Tab Bar).
//!
//! The original takes that picture with room to spare and goes on reading it while the glass moves, from where the
//! glass now is but by whole device px, so that nothing is resampled. Once all such glass has been still for a moment
//! each takes a picture of its own where it rests, one after the other. Here every picture is painted anew, as that
//! costs a GPU little, but as if from where the original's was taken: the same px come out.

use crate::view::Rgb;

/// How long glass has been still when it takes its picture, and how far apart two of them are, in seconds (`SETTLE`).
const AFTER: f64 = 0.12;
const APART: f64 = 0.05;

/// The canvas of a glass as its picture is taken: its corner on the page and its size in CSS px and in device px (that
/// one grows in steps, GROW in glass-layer.tsx), the texels of a px each way, and the colour under the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub at: [f64; 2],
    pub size: [f64; 2],
    pub canvas: [u32; 2],
    pub fits: [f64; 2],
    pub fill: Rgb,
}

/// The picture a glass reads.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Taken {
    from: Spot,
    /// Where the glass was on the last frame, and by how many texels the picture was moved for it.
    last: Spot,
    by: [f64; 2],
    when: f64,
    /// When the picture last was another one.
    news: f64,
    /// When the glass asks for a picture of its own, and the number of the timer that it has set for it.
    due: Option<(f64, u64)>,
    stale: bool,
}

/// Whose turn it is to take one: one line for the page.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Turns {
    from: f64,
    moved: f64,
    timers: u64,
}

impl Default for Turns {
    fn default() -> Self {
        Self {
            from: f64::NEG_INFINITY,
            moved: f64::NEG_INFINITY,
            timers: 0,
        }
    }
}

impl Turns {
    /// A timer for that time (`setTimeout`). Of those of one time the one that was set first goes first.
    fn timer(&mut self, at: f64) -> Option<(f64, u64)> {
        self.timers += 1;
        Some((at, self.timers))
    }

    /// What has come due since the last frame (`whenSettled`): a timer that finds others moving, or one that has just
    /// taken its picture, waits again.
    pub fn settle<'a>(&mut self, all: impl Iterator<Item = &'a mut Taken>, now: f64) {
        let mut due: Vec<((f64, u64), &mut Taken)> = all
            .filter_map(|t| Some((t.due.filter(|due| due.0 <= now + 1e-9)?, t)))
            .collect();
        due.sort_by(|(a, _), (b, _)| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, t) in due {
            let free = self.from.max(self.moved + AFTER);
            if free > now + 1e-9 {
                t.due = self.timer(free);
            } else {
                self.from = now + APART;
                (t.due, t.stale) = (None, true);
            }
        }
    }
}

impl Taken {
    /// Whether a later frame has something to do.
    pub fn waits(&self) -> bool {
        self.due.is_some()
    }

    /// Where the glass is, as far as it knows: if it is `coarse`, a move that does not show in the hundredths of a px is none.
    pub fn told(this: &Option<Self>, here: Spot, coarse: bool) -> Spot {
        let hundredths = |s: &Spot| {
            let [[x, y], [w, h]] = [s.at, s.size];
            [x, y, w, h].map(|v| (v * 100.0).round())
        };
        match this {
            Some(t)
                if coarse
                    && t.last.fits == here.fits
                    && hundredths(&t.last) == hundredths(&here) =>
            {
                Spot {
                    fill: here.fill,
                    canvas: here.canvas,
                    ..t.last
                }
            }
            _ => here,
        }
    }

    /// From where on the page the picture is to be painted. `again`: the page behind it is another one now. `told`: the
    /// glass is drawn again, moved or not, as its host or what it shows did something. `drawn`: it is for whatever
    /// reason, a light as well, which looks at the page behind it only now and then (REPAINT_EVERY). Glass that is away
    /// from where its picture was taken then waits anew.
    pub fn read(
        this: &mut Option<Self>,
        here: Spot,
        room: [f64; 2],
        [again, told, drawn]: [bool; 3],
        now: f64,
        turns: &mut Turns,
    ) -> [f64; 2] {
        let holds = |t: &Self| {
            let inside = |i: usize| {
                let (a, b) = (t.from.at[i] - room[i], here.at[i]);
                let end = t.from.at[i] + t.from.size[i] + room[i];
                b > a - 0.05 && b + here.size[i] < end + 0.05
            };
            let fill = |p: &Spot| p.fill.map(|v| (v * 255.0).round());
            !again
                && !t.stale
                && t.from.fits == here.fits
                && fill(&t.from) == fill(&here)
                && inside(0)
                && inside(1)
        };
        let Some(t) = this.as_mut().filter(|t| holds(t)) else {
            *this = Some(Self {
                from: here,
                last: here,
                by: [0.0; 2],
                when: now,
                news: now,
                due: None,
                stale: false,
            });
            return here.at;
        };
        let gone = [0, 1].map(|i| here.at[i] - t.from.at[i]);
        let by = [0, 1].map(|i| (gone[i] * here.fits[i] + 0.5).floor());
        if by != t.by || here.canvas != t.last.canvas {
            (turns.moved, t.news) = (now, now);
        }
        if told || here != t.last || drawn && now - t.news >= AFTER {
            let rides = gone.iter().all(|v| v.abs() < 0.05) && here.canvas == t.from.canvas;
            t.due = None;
            if !rides || now - t.when > AFTER {
                t.due = turns.timer(now + AFTER);
            }
        }
        (t.last, t.by) = (here, by);
        [0, 1].map(|i| t.from.at[i] + by[i] / here.fits[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: f64) -> Spot {
        Spot {
            at: [10.0, y],
            size: [100.0, 50.0],
            canvas: [150, 75],
            fits: [1.5; 2],
            fill: [0.0; 3],
        }
    }

    #[test]
    fn a_picture_moves_by_whole_px_and_is_taken_anew_at_rest() {
        let (mut t, mut q) = (None, Turns::default());
        let go = |t: &mut Option<Taken>, q: &mut Turns, y: f64, now: f64| {
            q.settle(t.iter_mut(), now);
            Taken::read(t, at(y), [0.0, 40.0], [false; 3], now, q)[1]
        };
        assert_eq!(go(&mut t, &mut q, 20.0, 0.0), 20.0);
        // 0.3 px is less than half a texel, 0.5 px is more.
        assert_eq!(go(&mut t, &mut q, 20.3, 0.01), 20.0);
        assert!((go(&mut t, &mut q, 20.5, 0.02) - (20.0 + 1.0 / 1.5)).abs() < 1e-9);
        // At rest: the same until 120 ms have gone, then its own.
        assert!(go(&mut t, &mut q, 20.5, 0.1) > 20.6);
        assert!(t.unwrap().waits());
        assert_eq!(go(&mut t, &mut q, 20.5, 0.15), 20.5);
        assert!(!t.unwrap().waits());
    }

    #[test]
    fn a_hair_is_no_move_to_coarse_glass() {
        for (coarse, rests) in [(true, 0.15), (false, 0.17)] {
            let (mut t, mut q) = (None, Turns::default());
            for (now, y) in [(0.0, 20.0), (0.01, 25.2), (0.03, 25.25), (0.05, 25.252)] {
                let here = Taken::told(&t, at(y), coarse);
                Taken::read(&mut t, here, [0.0, 40.0], [false; 3], now, &mut q);
            }
            assert!((t.unwrap().due.unwrap().0 - rests).abs() < 1e-9);
        }
    }

    #[test]
    fn light_holds_it_up() {
        for (drawn, waits) in [(true, true), (false, false)] {
            let (mut t, mut q) = (None, Turns::default());
            for (now, y) in [(0.0, 20.0), (0.01, 25.2)] {
                Taken::read(&mut t, at(y), [0.0, 40.0], [false; 3], now, &mut q);
            }
            Taken::read(
                &mut t,
                at(25.2),
                [0.0, 40.0],
                [false, false, drawn],
                0.131,
                &mut q,
            );
            q.settle(t.iter_mut(), 0.2);
            assert_eq!(t.unwrap().waits(), waits);
        }
    }

    #[test]
    fn past_its_room_it_takes_another() {
        let (mut t, mut q) = (None, Turns::default());
        for (y, want) in [(20.0, 20.0), (59.9, 20.0 + 60.0 / 1.5), (60.2, 60.2)] {
            let got = Taken::read(&mut t, at(y), [0.0, 40.0], [false; 3], 0.0, &mut q)[1];
            assert!((got - want).abs() < 1e-9, "{y}: {got}");
        }
    }

    #[test]
    fn they_take_turns() {
        let mut q = Turns::default();
        let mut all = [None, None];
        for (now, y) in [(0.0, 20.0), (0.01, 25.0)] {
            for t in &mut all {
                Taken::read(t, at(y), [0.0, 40.0], [false; 3], now, &mut q);
            }
        }
        let stale = |all: &[Option<Taken>; 2]| all.map(|t| t.unwrap().stale);
        q.settle(all.iter_mut().flatten(), 0.129);
        assert_eq!(stale(&all), [false, false]);
        q.settle(all.iter_mut().flatten(), 0.131);
        assert_eq!(stale(&all), [true, false]);
        q.settle(all.iter_mut().flatten(), 0.181);
        assert_eq!(stale(&all), [true, true]);
    }

    #[test]
    fn what_was_told_last_goes_last() {
        let mut q = Turns::default();
        let mut all = [None, None];
        for (now, y) in [(0.0, 20.0), (0.01, 25.0)] {
            for t in &mut all {
                Taken::read(t, at(y), [0.0, 40.0], [false; 3], now, &mut q);
            }
        }
        // The first has come to rest, and its host says so once more: it waits anew.
        let told = [false, true, false];
        Taken::read(&mut all[0], at(25.0), [0.0, 40.0], told, 0.02, &mut q);
        let stale = |all: &[Option<Taken>; 2]| all.map(|t| t.unwrap().stale);
        for (now, want) in [
            (0.131, [false, true]),
            (0.141, [false, true]),
            (0.182, [true, true]),
        ] {
            q.settle(all.iter_mut().flatten(), now);
            assert_eq!(stale(&all), want, "{now}");
        }
    }
}
