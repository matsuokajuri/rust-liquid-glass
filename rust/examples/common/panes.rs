//! What the comparisons of the panes share: the browser's styles of an element, and the same of what is painted here.
//!
//! Beside what `common` reads, their recordings have `css` (element, what the browser computes for it; only when that
//! changed), `gone` (an element that is no longer there) and `end` (the frame is over).
#![allow(dead_code)]

use std::collections::BTreeMap;

use liquid_glass::scene::{Item, Matrix, PictureId, Rect, Scene, Words};
use serde_json::Value;

use super::n;

/// What the browser last said of every element, by its name (`toast#3`).
pub type Said = BTreeMap<String, Value>;

/// The worst difference of each kind of style, and how often it was looked at.
#[derive(Default)]
pub struct Styles {
    worst: BTreeMap<String, (f64, String, usize)>,
    pub show: bool,
    shown: usize,
}

impl Styles {
    pub fn same(&mut self, ms: f64, what: &str, kind: &str, theirs: f64, ours: f64) {
        let d = (theirs - ours).abs();
        let w = self.worst.entry(kind.to_string()).or_default();
        w.2 += 1;
        if d > w.0 || !d.is_finite() {
            w.0 = d;
            w.1 = format!("{what} at {ms:.0} ms: theirs {theirs:.5}, ours {ours:.5}");
        }
        if self.show && d > 0.02 && self.shown < 60 {
            self.shown += 1;
            println!("  {ms:.1} ms {what} {kind}: theirs {theirs:.5}, ours {ours:.5}");
        }
    }
    pub fn rect(&mut self, ms: f64, what: &str, kind: &str, theirs: Rect, ours: Rect) {
        let sides = [
            (theirs.x, ours.x),
            (theirs.y, ours.y),
            (theirs.w, ours.w),
            (theirs.h, ours.h),
        ];
        for (theirs, ours) in sides {
            self.same(ms, what, kind, theirs, ours);
        }
    }
    pub fn report(&self) {
        println!("the worst difference of each kind of style (and how many were looked at):");
        for (kind, (d, at, count)) in &self.worst {
            println!("  {kind:16} {d:.6}  ({count})  {at}");
        }
    }
}

/// `getBoundingClientRect`.
pub fn rect(v: &Value) -> Rect {
    let at = &v["r"];
    Rect::new(n(&at[0]), n(&at[1]), n(&at[2]), n(&at[3]))
}

/// The numbers in a CSS value: `blur(1.5px)`, `0px 8px`, `none`.
pub fn numbers(v: &Value) -> Vec<f64> {
    if v.is_number() {
        return vec![n(v)];
    }
    let s = v.as_str().unwrap_or("");
    s.split(|c: char| !(c.is_ascii_digit() || "+-.e".contains(c)))
        .filter_map(|s| s.parse().ok())
        .collect()
}

/// The one number of a CSS value, or what it is where there is none.
pub fn number(v: &Value, none: f64) -> f64 {
    numbers(v).first().copied().unwrap_or(none)
}

/// One thing painted, with all that is done to it on the way to the page.
pub struct Flat {
    pub item: Item,
    pub matrix: Matrix,
    pub opacity: f64,
    /// Of the nearest group that has one.
    pub blur: f64,
}

impl Flat {
    pub fn on(&self, r: &Rect) -> Rect {
        let a = self.matrix.map([r.x, r.y]);
        let b = self.matrix.map([r.x + r.w, r.y + r.h]);
        Rect::new(a[0], a[1], b[0] - a[0], b[1] - a[1])
    }
}

/// A scene without its groups.
pub fn flat(scene: &Scene) -> Vec<Flat> {
    let mut all = Vec::new();
    let mut stack = vec![(Matrix::ONE, 1.0, 0.0)];
    for item in &scene.items {
        let (matrix, opacity, blur) = *stack.last().expect("a group is open");
        match item {
            Item::Open(g) => stack.push((
                matrix.then(&g.matrix),
                opacity * g.opacity,
                if g.blur > 0.0 { g.blur } else { blur },
            )),
            Item::Close => {
                stack.pop();
            }
            item => all.push(Flat {
                item: item.clone(),
                matrix,
                opacity,
                blur,
            }),
        }
    }
    all
}

/// The run of text that is this picture, as it stands on the page.
pub fn ink(all: &[Flat], picture: PictureId) -> Option<(Rect, f64, f64)> {
    all.iter().find_map(|f| match &f.item {
        Item::Ink(p, r, color) if *p == picture => Some((f.on(r), f.opacity * color[3], f.blur)),
        _ => None,
    })
}

/// A run of text that is one picture.
pub fn words(picture: PictureId, size: [f64; 2]) -> Words {
    Words::whole(picture, size, &picture.to_string())
}
