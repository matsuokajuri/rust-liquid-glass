//! SVG paths cut into short lines: what [`crate::scene::Item::Stroke`] draws and
//! [`crate::scene::Group::path`] clips to.

use std::f64::consts::{PI, TAU};

/// A curve is cut so that no line is further than this from it, in the path's own units.
const NEAR: f64 = 0.004;

/// A path being drawn: its runs of points, each begun by a move.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub runs: Vec<Vec<[f64; 2]>>,
}

impl Path {
    fn last(&self) -> [f64; 2] {
        self.runs
            .last()
            .and_then(|r| r.last())
            .copied()
            .unwrap_or([0.0; 2])
    }

    pub fn move_to(&mut self, to: [f64; 2]) {
        self.runs.push(vec![to]);
    }

    pub fn line_to(&mut self, to: [f64; 2]) {
        match self.runs.last_mut() {
            Some(run) => run.push(to),
            None => self.move_to(to),
        }
    }

    /// A cubic Bézier curve.
    pub fn curve_to(&mut self, a: [f64; 2], b: [f64; 2], to: [f64; 2]) {
        let from = self.last();
        // How far its control points bend it, and from that how many lines are near enough.
        let bend = |i: usize| {
            (from[i] - 2.0 * a[i] + b[i])
                .abs()
                .max((a[i] - 2.0 * b[i] + to[i]).abs())
        };
        let count = (0.75 * bend(0).hypot(bend(1)) / NEAR)
            .sqrt()
            .ceil()
            .clamp(1.0, 256.0);
        for k in 1..=count as usize {
            let t = k as f64 / count;
            let s = 1.0 - t;
            let at = |i: usize| {
                s * s * s * from[i]
                    + 3.0 * s * s * t * a[i]
                    + 3.0 * s * t * t * b[i]
                    + t * t * t * to[i]
            };
            self.line_to([at(0), at(1)]);
        }
    }

    /// An arc of an ellipse that is not tilted: SVG's `A rx ry 0 large sweep x y`.
    pub fn arc_to(&mut self, radii: [f64; 2], large: bool, sweep: bool, to: [f64; 2]) {
        let from = self.last();
        let [mut rx, mut ry] = radii.map(f64::abs);
        if rx < 1e-9 || ry < 1e-9 || from == to {
            return self.line_to(to);
        }
        // From the ends to the middle: SVG 2, appendix B.2.4.
        let half = [(from[0] - to[0]) / 2.0, (from[1] - to[1]) / 2.0];
        let over = (half[0] / rx).powi(2) + (half[1] / ry).powi(2);
        if over > 1.0 {
            (rx, ry) = (rx * over.sqrt(), ry * over.sqrt());
        }
        let (a, b) = (rx * half[1], ry * half[0]);
        let under = a * a + b * b;
        let off = ((rx * rx * ry * ry - under).max(0.0) / under).sqrt();
        let off = if large == sweep { -off } else { off };
        let mid = [off * rx * half[1] / ry, -off * ry * half[0] / rx];
        let angle = |x: f64, y: f64| (y / ry).atan2(x / rx);
        let start = angle(half[0] - mid[0], half[1] - mid[1]);
        let mut turn = angle(-half[0] - mid[0], -half[1] - mid[1]) - start;
        if sweep && turn < 0.0 {
            turn += TAU;
        } else if !sweep && turn > 0.0 {
            turn -= TAU;
        }
        let middle = [
            mid[0] + (from[0] + to[0]) / 2.0,
            mid[1] + (from[1] + to[1]) / 2.0,
        ];
        let step = 2.0 * (1.0 - (NEAR / rx.max(ry)).min(1.0)).acos();
        let count = (turn.abs() / step.max(PI / 128.0)).ceil().clamp(1.0, 256.0);
        for k in 1..count as usize {
            let (s, c) = (start + turn * k as f64 / count).sin_cos();
            self.line_to([middle[0] + rx * c, middle[1] + ry * s]);
        }
        self.line_to(to);
    }

    pub fn close(&mut self) {
        if let Some(run) = self.runs.last_mut()
            && let Some(first) = run.first().copied()
        {
            run.push(first);
        }
    }

    /// The `d` of an SVG path (everything but the quadratic curves, which the kit does not use).
    /// What cannot be read ends it.
    pub fn parse(d: &str) -> Self {
        let mut path = Self::default();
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
