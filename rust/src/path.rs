//! SVG paths cut into short lines: what [`crate::scene::Item::Drawn`] draws and
//! [`crate::scene::Group::path`] clips to.

use std::f32::consts::{FRAC_PI_2, PI};

/// A curve is cut so that no line is further than this from it, in the path's own units.
const NEAR: f64 = 0.004;

/// How a curve is cut: into lines so short that nobody sees them, or as the browser does it (Skia's tessellator), whose
/// edges one does see, a quarter of a px beside the curve at most.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Cut {
    #[default]
    Fine,
    /// On a screen of this many px to the path's unit, filled.
    Filled(f64),
    /// The same, drawn as a line this many px wide.
    Drawn(f64, f64),
}

/// A path being drawn: its runs of points, each begun by a move.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub runs: Vec<Vec<[f64; 2]>>,
    /// Which way the path comes to each point and leaves it (angles): on a curve that is not the way of the lines
    /// beside it, and where the two differ it has a corner.
    ways: Vec<Vec<[f64; 2]>>,
    cut: Cut,
}

/// A quarter of a px in Wang's formulas, for a path whose unit is so many px.
fn per_unit(scale: f64) -> f64 {
    4.0 * scale.max(1e-6)
}

impl Path {
    pub fn cut(cut: Cut) -> Self {
        Self {
            cut,
            ..Self::default()
        }
    }

    fn last(&self) -> [f64; 2] {
        self.runs
            .last()
            .and_then(|r| r.last())
            .copied()
            .unwrap_or([0.0; 2])
    }

    pub fn move_to(&mut self, to: [f64; 2]) {
        self.runs.push(vec![to]);
        self.ways.push(vec![[0.0; 2]]);
    }

    /// On to a point, leaving the last one the one way and coming there the other.
    fn on_to(&mut self, to: [f64; 2], leaves: f64, comes: f64) {
        if let (Some(run), Some(ways)) = (self.runs.last_mut(), self.ways.last_mut()) {
            if let Some(last) = ways.last_mut() {
                last[1] = leaves;
            }
            run.push(to);
            ways.push([comes; 2]);
        } else {
            self.move_to(to);
        }
    }

    pub fn line_to(&mut self, to: [f64; 2]) {
        let from = self.last();
        let way = (to[1] - from[1]).atan2(to[0] - from[0]);
        self.on_to(to, way, way);
    }

    /// A cubic Bézier curve.
    pub fn curve_to(&mut self, a: [f64; 2], b: [f64; 2], to: [f64; 2]) {
        let from = self.last();
        let bend = |i: usize| {
            (from[i] - 2.0 * a[i] + b[i])
                .abs()
                .max((a[i] - 2.0 * b[i] + to[i]).abs())
        };
        let bend = bend(0).hypot(bend(1));
        // (`wangs_formula::cubic`.)
        let parts = |precision: f64| (0.75 * bend * precision).sqrt();
        let at = |t: f64| {
            let s = 1.0 - t;
            [0, 1].map(|i| {
                s * s * s * from[i]
                    + 3.0 * s * s * t * a[i]
                    + 3.0 * s * t * t * b[i]
                    + t * t * t * to[i]
            })
        };
        let (p, q, r) = (less(a, from), less(b, a), less(to, b));
        let way = |t: f64| {
            let s = 1.0 - t;
            [0, 1].map(|i| s * s * p[i] + 2.0 * s * t * q[i] + t * t * r[i])
        };
        let first = [p, less(b, from)].into_iter().find(|v| long(*v));
        let last = [r, less(to, a)].into_iter().find(|v| long(*v));
        let Some(ends) = first.zip(last) else {
            return self.line_to(to);
        };
        self.bend_to(to, parts, at, way, ends);
    }

    /// A piece of an ellipse: a rational curve with the weight `w` on its second point.
    fn conic_to(&mut self, a: [f64; 2], to: [f64; 2], w: f64) {
        let from = self.last();
        let all = [from, a, to];
        let middle = [0, 1].map(|i| {
            let low = all.iter().map(|p| p[i]).fold(f64::MAX, f64::min);
            let high = all.iter().map(|p| p[i]).fold(f64::MIN, f64::max);
            (low + high) / 2.0
        });
        let far = all
            .iter()
            .map(|p| (p[0] - middle[0]).hypot(p[1] - middle[1]))
            .fold(0.0, f64::max);
        let bend = [0, 1].map(|i| from[i] - 2.0 * w * (a[i] - middle[i]) + to[i] - 2.0 * middle[i]);
        let bend = bend[0].hypot(bend[1]);
        // (`wangs_formula::conic`.)
        let parts = |precision: f64| {
            let more = (far * precision - 1.0).max(0.0) * (2.0 - 2.0 * w).abs();
            ((bend * precision + more) / (4.0 * w.clamp(1e-6, 1.0))).sqrt()
        };
        let at = |t: f64| {
            let s = 1.0 - t;
            let all = s * s + 2.0 * s * t * w + t * t;
            [0, 1].map(|i| (s * s * from[i] + 2.0 * s * t * w * a[i] + t * t * to[i]) / all)
        };
        let (near, whole) = (less(a, from), less(to, from));
        let way = |t: f64| {
            [0, 1].map(|i| {
                let first = w * near[i];
                t * t * (w - 1.0) * whole[i] + t * (whole[i] - 2.0 * first) + first
            })
        };
        self.bend_to(to, parts, at, way, (near, less(to, a)));
    }

    /// A curve, given by where it is at a time from 0 to 1, which way it goes then, and how it begins and ends.
    /// `parts`: into how many even times to cut it for a precision (1 to so much of a unit).
    fn bend_to(
        &mut self,
        to: [f64; 2],
        parts: impl Fn(f64) -> f64,
        at: impl Fn(f64) -> [f64; 2],
        way: impl Fn(f64) -> [f64; 2],
        (first, last): ([f64; 2], [f64; 2]),
    ) {
        let parts = |precision: f64| parts(precision).ceil().clamp(1.0, 256.0);
        let even = |count: f64| (1..count as usize).map(move |k| k as f64 / count);
        let mut times: Vec<f64> = match self.cut {
            Cut::Fine => even(parts(1.0 / NEAR)).collect(),
            Cut::Filled(scale) => {
                even(parts(per_unit(scale)).log2().ceil().exp2()).collect::<Vec<_>>()
            }
            Cut::Drawn(scale, wide) => {
                // Where it has turned by each of the equal parts its whole turn is cut into, besides.
                let whole = between(first, last);
                let turns = (whole.abs() * per_radian(wide / 2.0)).ceil().max(1.0);
                let turned = (1..turns as usize).map(|k| {
                    let goal = whole.abs() * k as f64 / turns;
                    let (mut low, mut high) = (0.0, 1.0);
                    for _ in 0..40 {
                        let t = (low + high) / 2.0;
                        if between(first, way(t)) * whole.signum() < goal {
                            low = t;
                        } else {
                            high = t;
                        }
                    }
                    low
                });
                let mut all: Vec<f64> = even(parts(per_unit(scale))).chain(turned).collect();
                all.sort_by(f64::total_cmp);
                all.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
                all
            }
        };
        times.retain(|t| (1e-6..1.0 - 1e-6).contains(t));
        let angle = |v: [f64; 2]| v[1].atan2(v[0]);
        let mut leaves = angle(first);
        for t in times {
            let here = angle(way(t));
            self.on_to(at(t), leaves, here);
            leaves = here;
        }
        self.on_to(to, leaves, angle(last));
    }

    /// An arc of an ellipse that is not tilted: SVG's `A rx ry 0 large sweep x y`.
    pub fn arc_to(&mut self, radii: [f64; 2], large: bool, sweep: bool, to: [f64; 2]) {
        let from = self.last();
        if radii.iter().any(|r| r.abs() < 1e-9) || from == to {
            return self.line_to(to);
        }
        // As `SkPath::arcTo` has it, and with its 32 bits: where the arc is half an ellipse, the middle is the root of
        // a difference that should be nothing, and lies up to 1/40 px beside where it should, which the four samples
        // of a pixel do see.
        let [mut rx, mut ry] = radii.map(|r| r.abs() as f32);
        let ([x0, y0], [x1, y1]) = (from.map(|v| v as f32), to.map(|v| v as f32));
        let half = [(x0 - x1) * 0.5, (y0 - y1) * 0.5];
        let over = half[0] * half[0] / (rx * rx) + half[1] * half[1] / (ry * ry);
        if over > 1.0 {
            (rx, ry) = (rx * over.sqrt(), ry * over.sqrt());
        }
        // (From here on the ellipse is a circle with the radius 1.)
        let [kx, ky] = [1.0 / rx, 1.0 / ry];
        let (a, b) = ([x0 * kx, y0 * ky], [x1 * kx, y1 * ky]);
        let way = [b[0] - a[0], b[1] - a[1]];
        let off = (1.0 / (way[0] * way[0] + way[1] * way[1]) - 0.25)
            .max(0.0)
            .sqrt();
        let off = if large == sweep { -off } else { off };
        let middle = [
            (a[0] + b[0]) * 0.5 - way[1] * off,
            (a[1] + b[1]) * 0.5 + way[0] * off,
        ];
        let angle = |p: [f32; 2]| (p[1] - middle[1]).atan2(p[0] - middle[0]);
        let start = angle(a);
        let mut turn = angle(b) - start;
        if sweep && turn < 0.0 {
            turn += 2.0 * PI;
        } else if !sweep && turn > 0.0 {
            turn -= 2.0 * PI;
        }
        if !turn.is_finite() || turn.abs() < PI / 1e6 {
            return self.line_to(to);
        }
        // One piece for every third of a turn.
        let parts = (turn / (2.0 * PI / 3.0)).abs().ceil().max(1.0);
        let by = turn / parts;
        let out = (0.5 * by).tan();
        let w = (0.5 + by.cos() * 0.5).sqrt();
        let snapped = |v: f32| if v.abs() < 1.0 / 4096.0 { 0.0 } else { v };
        // (Quarters between whole numbers stay on whole numbers.)
        let whole = (FRAC_PI_2 - by.abs()).abs() <= 1.0 / 4096.0
            && [rx, ry, x1, y1].iter().all(|v| *v == v.floor());
        let back = |p: [f32; 2]| {
            [p[0] * rx, p[1] * ry].map(|v| f64::from(if whole { (v + 0.5).floor() } else { v }))
        };
        let mut at = start;
        for k in 0..parts as usize {
            at += by;
            let (s, c) = (snapped(at.sin()), snapped(at.cos()));
            let end = [c + middle[0], s + middle[1]];
            let bend = [end[0] + out * s, end[1] - out * c];
            let end = if k + 1 == parts as usize {
                to
            } else {
                back(end)
            };
            self.conic_to(back(bend), end, f64::from(w));
        }
    }

    pub fn close(&mut self) {
        let last = self.last();
        let Some(first) = self.runs.last().and_then(|r| r.first()).copied() else {
            return;
        };
        if (first[0] - last[0]).hypot(first[1] - last[1]) > 1e-6 {
            self.line_to(first);
        } else if let Some(end) = self.runs.last_mut().and_then(|r| r.last_mut()) {
            *end = first;
        }
    }

    /// Every run as the painter wants it: where its points are, and which way it comes there and goes on.
    pub(crate) fn bends(&self) -> impl Iterator<Item = Vec<[f64; 4]>> {
        self.runs.iter().zip(&self.ways).map(|(run, ways)| {
            run.iter()
                .zip(ways)
                .map(|(p, w)| [p[0], p[1], w[0], w[1]])
                .collect()
        })
    }

    /// The `d` of an SVG path (everything but the quadratic curves, which the kit does not use).
    /// What cannot be read ends it.
    pub fn parse(d: &str) -> Self {
        Self::parse_as(d, Cut::Fine)
    }

    /// The same, its curves cut in another way.
    pub fn parse_as(d: &str, cut: Cut) -> Self {
        let mut path = Self::cut(cut);
        let mut read = Reader(d.as_bytes());
        let mut command = b' ';
        // The second control point of the curve before, for `S`.
        let mut second = None;
        while let Some(next) = read.command(command) {
            command = next;
            let from = path.last();
            let by = if command.is_ascii_lowercase() {
                from
            } else {
                [0.0; 2]
            };
            let mut pair = || Some([read.number()? + by[0], read.number()? + by[1]]);
            let mut curved = None;
            let done = match command.to_ascii_uppercase() {
                b'M' => pair().map(|to| {
                    path.move_to(to);
                    command = if command == b'm' { b'l' } else { b'L' };
                }),
                b'L' => pair().map(|to| path.line_to(to)),
                b'H' => read.number().map(|x| path.line_to([x + by[0], from[1]])),
                b'V' => read.number().map(|y| path.line_to([from[0], y + by[1]])),
                b'C' | b'S' => {
                    let a = if command.eq_ignore_ascii_case(&b'C') {
                        pair()
                    } else {
                        let b: [f64; 2] = second.unwrap_or(from);
                        Some([2.0 * from[0] - b[0], 2.0 * from[1] - b[1]])
                    };
                    a.zip(pair()).zip(pair()).map(|((a, b), to)| {
                        curved = Some(b);
                        path.curve_to(a, b, to);
                    })
                }
                b'A' => read.arc().map(|(radii, large, sweep, x, y)| {
                    path.arc_to(radii, large, sweep, [x + by[0], y + by[1]]);
                }),
                b'Z' => {
                    path.close();
                    // (What follows without a move goes on from there; a number cannot follow.)
                    command = b' ';
                    Some(())
                }
                _ => None,
            };
            second = curved;
            if done.is_none() {
                break;
            }
        }
        path
    }

    /// Every point scaled, then moved.
    #[must_use]
    pub fn placed(&self, scale: f64, [x, y]: [f64; 2]) -> Self {
        Self {
            cut: self.cut,
            ways: self.ways.clone(),
            runs: self
                .runs
                .iter()
                .map(|run| {
                    run.iter()
                        .map(|p| [x + p[0] * scale, y + p[1] * scale])
                        .collect()
                })
                .collect(),
        }
    }
}

/// Into how many straight edges Skia cuts a radian of a round line `radius` px to either side of its middle
/// (`CalcNumRadialSegmentsPerRadian`, to a quarter of a px).
pub fn per_radian(radius: f64) -> f64 {
    (0.5 / (1.0 - 0.25 / radius.max(1e-3)).max(-1.0).acos()).min(32.0)
}

fn less(p: [f64; 2], q: [f64; 2]) -> [f64; 2] {
    [p[0] - q[0], p[1] - q[1]]
}

fn long(v: [f64; 2]) -> bool {
    v[0].hypot(v[1]) > 1e-9
}

/// How far to turn from the one way to the other.
fn between(p: [f64; 2], q: [f64; 2]) -> f64 {
    (p[0] * q[1] - p[1] * q[0]).atan2(p[0] * q[0] + p[1] * q[1])
}

/// Reads an SVG path's letters and numbers: `a1.65 1.65 0 0 0-.33 1.82` is one letter and seven numbers.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn skip(&mut self) {
        while let [b' ' | b',' | b'\n' | b'\t' | b'\r', rest @ ..] = self.0 {
            self.0 = rest;
        }
    }

    /// The next letter; where there is a number instead, the command before goes on.
    fn command(&mut self, before: u8) -> Option<u8> {
        self.skip();
        let (&first, rest) = self.0.split_first()?;
        if first.is_ascii_alphabetic() {
            self.0 = rest;
            return Some(first);
        }
        (before != b' ').then_some(before)
    }

    fn number(&mut self) -> Option<f64> {
        self.skip();
        let mut end = 0;
        let (mut point, mut power) = (false, false);
        for (i, c) in self.0.iter().enumerate() {
            let taken = match c {
                b'0'..=b'9' => true,
                b'-' | b'+' => i == 0 || matches!(self.0[i - 1], b'e' | b'E'),
                b'.' => !std::mem::replace(&mut point, true) && !power,
                b'e' | b'E' => i > 0 && !std::mem::replace(&mut power, true),
                _ => false,
            };
            if !taken {
                break;
            }
            end = i + 1;
        }
        let (text, rest) = self.0.split_at(end);
        self.0 = rest;
        std::str::from_utf8(text).ok()?.parse().ok()
    }

    /// The flags of an arc are one digit each, and nothing need stand between them.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let (&first, rest) = self.0.split_first()?;
        self.0 = rest;
        matches!(first, b'0' | b'1').then_some(first == b'1')
    }

    fn arc(&mut self) -> Option<([f64; 2], bool, bool, f64, f64)> {
        let radii = [self.number()?, self.number()?];
        self.number()?;
        Some((
            radii,
            self.flag()?,
            self.flag()?,
            self.number()?,
            self.number()?,
        ))
    }
}

/// The first `length` of a line of points: a stroke that draws itself in (`stroke-dasharray`).
pub fn beginning(points: &[[f64; 2]], length: f64) -> Vec<[f64; 2]> {
    let mut left = length;
    let mut out = Vec::new();
    for pair in points.windows(2) {
        if out.is_empty() {
            out.push(pair[0]);
        }
        let long = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
        if long >= left {
            let t = if long > 0.0 { left / long } else { 0.0 };
            out.push([0, 1].map(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * t));
            break;
        }
        left -= long;
        out.push(pair[1]);
    }
    out
}

/// How long a line of points is.
pub fn length(points: &[[f64; 2]]) -> f64 {
    points
        .windows(2)
        .map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_need_nothing_between_them() {
        let p = Path::parse("M4.6 4.6l1.4 1.4M6 18l1.4-1.4h2v-.5");
        assert_eq!(p.runs.len(), 2);
        let end = p.runs[1].last().unwrap();
        assert!(
            (end[0] - 9.4).abs() < 1e-9 && (end[1] - 16.1).abs() < 1e-9,
            "{end:?}"
        );
    }

    /// The spinner of Slide to Confirm: three quarters and more of a circle about the middle.
    #[test]
    fn an_arc_keeps_its_distance_from_its_middle() {
        let p = Path::parse("M21 12a9 9 0 1 1-6.22-8.56");
        for [x, y] in &p.runs[0] {
            assert!(((x - 12.0).hypot(y - 12.0) - 9.0).abs() < 0.01, "{x} {y}");
        }
        let low = p.runs[0].iter().map(|p| p[1]).fold(0.0, f64::max);
        assert!((low - 21.0).abs() < 0.01, "it goes round the bottom: {low}");
    }

    #[test]
    fn a_closed_path_ends_where_it_began() {
        let p = Path::parse(
            "M12 3c.6 4.6 2.4 6.4 7 7-4.6.6-6.4 2.4-7 7-.6-4.6-2.4-6.4-7-7 4.6-.6 6.4-2.4 7-7Z",
        );
        assert_eq!(p.runs[0].first(), p.runs[0].last());
    }

    #[test]
    fn what_is_no_path_does_not_panic() {
        for d in [
            "",
            "Z",
            "M",
            "M1",
            "A1 1 0 2 2 1 1",
            "M0 0A0 0 0 0 0 0 0",
            "1 2 3",
            "M1 1e",
            "Q1 1 1 1",
        ] {
            let _ = Path::parse(d);
        }
    }

    #[test]
    fn a_line_cut_short() {
        let line = [[0.0, 0.0], [3.0, 4.0], [3.0, 10.0]];
        assert_eq!(length(&line), 11.0);
        assert_eq!(
            beginning(&line, 7.0),
            vec![[0.0, 0.0], [3.0, 4.0], [3.0, 6.0]]
        );
        assert_eq!(beginning(&line, 0.0), vec![[0.0, 0.0], [0.0, 0.0]]);
    }
}
