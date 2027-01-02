//! Where a surface that opens lies against its control: the sides, the alignment, and what happens when
//! there is no room. The kit leaves this to UI SDK: its placement of an anchored box, and the CSS
//! anchor positioning it writes where the browser has it. Rewritten in Rust from
//! `@ui-sdk/core` 0.1.0-beta.13 (Copyright 2026 Vercel, Inc., Apache-2.0: see `LICENSE-APACHE`).

use crate::scene::Rect;

/// The side of the control a surface opens on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Bottom,
    Top,
    Right,
    Left,
}

impl Side {
    const fn opposite(self) -> Self {
        match self {
            Self::Bottom => Self::Top,
            Self::Top => Self::Bottom,
            Self::Right => Self::Left,
            Self::Left => Self::Right,
        }
    }
    /// Above or below the control.
    pub const fn upright(self) -> bool {
        matches!(self, Self::Bottom | Self::Top)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// `over`: the surface lies over its control (OVER_CENTER and OVER_EDGE of glass-popup.tsx).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    /// Around it, the control in its middle.
    Center,
    /// From its own edge, growing away from it.
    Edge,
}

/// How near to the window's edge a surface may come (`collisionPadding`).
const PADDING: f64 = 8.0;

/// A surface's place against its control.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub side: Side,
    pub align: Align,
    /// `sideOffset` and `alignOffset`.
    pub off: f64,
    pub along: f64,
    pub over: Option<Over>,
    /// Placed by script, as a surface with a transition of its own is: on whole device px. Otherwise by CSS, on whole CSS px.
    pub by_script: bool,
}

/// CSS `round()`: a half goes up.
fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// The box of an anchor as CSS sees it: the 64ths of a px it touches.
fn enclosing(r: Rect) -> Rect {
    let low = |v: f64| (f64::from(v as f32) * 64.0).floor() / 64.0;
    let high = |v: f64| (f64::from(v as f32) * 64.0).ceil() / 64.0;
    let (x, y) = (low(r.x), low(r.y));
    Rect::new(x, y, high(r.right()) - x, high(r.bottom()) - y)
}

/// `min` wins over `max`, as in UI SDK.
fn held(v: f64, low: f64, high: f64) -> f64 {
    v.max(low).min(high.max(low))
}

impl Spot {
    /// The surface's box, and the side it landed on. `tall`: the control's height as `--anchor-height` has it.
    pub fn place(
        &self,
        anchor: Rect,
        tall: f64,
        [w, h]: [f64; 2],
        window: [f64; 2],
        dpr: f64,
    ) -> (Rect, Side) {
        let anchor = if self.by_script {
            anchor
        } else {
            enclosing(anchor)
        };
        let side = if self.over == Some(Over::Center) {
            self.side
        } else {
            self.landed(anchor, [w, h], window)
        };
        let (start, length, size, room) = if side.upright() {
            (anchor.x, anchor.w, w, window[0])
        } else {
            (anchor.y, anchor.h, h, window[1])
        };
        let wanted = match self.align {
            Align::Start => start + self.along,
            // (`anchor(center)` is a 64th of a px by itself.)
            Align::Center if !self.by_script => {
                start + (length * 32.0).round() / 64.0 - size / 2.0 + self.along
            }
            Align::Center => start + (length - size) / 2.0 + self.along,
            Align::End => start + length - size - self.along,
        };
        // In the window, and never off the control altogether.
        let inside = held(wanted, PADDING, room - size - PADDING);
        let across = if (inside - wanted).abs() > 1e-9 {
            held(inside, start - size, start + length)
        } else {
            wanted
        };
        // No room on either side of a control as long as the surface itself: it lies over the control, in the window.
        let (near, long, deep, all) = if side.upright() {
            (anchor.y, anchor.h, h, window[1])
        } else {
            (anchor.x, anchor.w, w, window[0])
        };
        let over = (self.past(side, anchor, [w, h], window) > 0.0 && deep > 0.0 && long >= deep)
            .then(|| {
                let v = self.ahead(side, anchor, [w, h]);
                held(
                    held(v, PADDING, all - deep - PADDING),
                    near,
                    near + long - deep,
                )
            });
        let (across, ahead) = if self.by_script || over.is_some() {
            let snap = |v: f64| round(v * dpr) / dpr;
            let ahead = over.unwrap_or_else(|| self.ahead(side, anchor, [w, h]));
            (snap(across), snap(ahead))
        } else {
            let far = |edge: f64, all: f64| all - round(all - edge);
            (
                round(across),
                match side {
                    Side::Bottom => round(anchor.bottom()) + self.off,
                    Side::Top => far(anchor.y, window[1]) - self.off - h,
                    Side::Right => round(anchor.right()) + self.off,
                    Side::Left => far(anchor.x, window[0]) - self.off - w,
                },
            )
        };
        let (x, mut y) = if side.upright() {
            (across, ahead)
        } else {
            (ahead, across)
        };
        // (The box is placed as if it had no transform, and then moved over its control.)
        y += self.shift(side, tall, h);
        (Rect::new(x, y, w, h), side)
    }

    /// How far the surface's own `transform` takes it back over its control.
    pub fn shift(&self, side: Side, tall: f64, h: f64) -> f64 {
        let way = if side == Side::Top { 1.0 } else { -1.0 };
        match self.over {
            Some(Over::Center) => way * (tall + h) / 2.0,
            Some(Over::Edge) if side.upright() => way * tall,
            _ => 0.0,
        }
    }

    /// Where it begins along the way it opens.
    fn ahead(&self, side: Side, a: Rect, [w, h]: [f64; 2]) -> f64 {
        match side {
            Side::Bottom => a.bottom() + self.off,
            Side::Top => a.y - h - self.off,
            Side::Right => a.right() + self.off,
            Side::Left => a.x - w - self.off,
        }
    }

    /// How far it would reach out of the window there.
    fn past(&self, side: Side, a: Rect, size: [f64; 2], window: [f64; 2]) -> f64 {
        let at = self.ahead(side, a, size);
        match side {
            Side::Bottom => at + size[1] - (window[1] - PADDING),
            Side::Right => at + size[0] - (window[0] - PADDING),
            Side::Top | Side::Left => PADDING - at,
        }
    }

    /// The side asked for, or the one across when there is no room on it and more on the other.
    fn landed(&self, a: Rect, size: [f64; 2], window: [f64; 2]) -> Side {
        let other = self.side.opposite();
        let past = |side| self.past(side, a, size, window);
        if past(self.side) > 0.0 && past(other) < past(self.side) {
            other
        } else {
            self.side
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: [f64; 2] = [1440.0, 900.0];

    fn put(spot: Spot, anchor: Rect, size: [f64; 2]) -> ([f64; 2], Side) {
        let (r, side) = spot.place(anchor, anchor.h, size, WINDOW, 1.5);
        ([r.x, r.y], side)
    }

    /// The boxes of the recordings: a select's list, and a popover around its button.
    #[test]
    fn lies_where_the_website_has_it() {
        let list = Spot {
            off: 12.0,
            ..Spot::default()
        };
        let trigger = Rect::new(560.0, 358.0, 256.0, 48.0);
        assert_eq!(
            put(list, trigger, [256.0, 172.0]),
            ([560.0, 418.0], Side::Bottom)
        );
        // Under the pointer the control swells, and its list goes along on whole px.
        let swollen = Rect::new(556.1088, 357.2704, 263.7825, 49.4592);
        assert_eq!(
            put(list, swollen, [256.0, 172.0]),
            ([556.0, 419.0], Side::Bottom)
        );
        let around = Spot {
            align: Align::Center,
            over: Some(Over::Center),
            ..Spot::default()
        };
        let button = Rect::new(640.0, 390.0, 143.59375, 48.0);
        assert_eq!(put(around, button, [288.0, 249.5]).0, [568.0, 289.25]);
    }

    #[test]
    fn turns_to_the_other_side_where_there_is_more_room() {
        let list = Spot {
            off: 12.0,
            ..Spot::default()
        };
        let low = Rect::new(560.0, 768.0, 256.0, 48.0);
        assert_eq!(put(list, low, [256.0, 172.0]), ([560.0, 584.0], Side::Top));
        // No room on either side: it stays where there is more.
        assert_eq!(put(list, low, [256.0, 840.0]).1, Side::Top);
        let high = Rect::new(560.0, 100.0, 256.0, 48.0);
        assert_eq!(put(list, high, [256.0, 840.0]).1, Side::Bottom);
    }

    #[test]
    fn keeps_off_the_edges_of_the_window_but_not_of_its_control() {
        let end = Spot {
            align: Align::End,
            off: 8.0,
            ..Spot::default()
        };
        let corner = Rect::new(20.0, 20.0, 48.0, 48.0);
        assert_eq!(put(end, corner, [200.0, 100.0]).0, [8.0, 76.0]);
        let gone = Rect::new(-300.0, 20.0, 48.0, 48.0);
        assert_eq!(put(end, gone, [200.0, 100.0]).0[0], -252.0);
    }

    #[test]
    fn the_middle_of_a_control_is_a_64th_by_itself() {
        // (Measured: a control on its way back from a pull.)
        let spot = Spot {
            side: Side::Bottom,
            align: Align::Center,
            off: 8.0,
            ..Spot::default()
        };
        let at = |x: f64, w: f64| put(spot, Rect::new(x, 391.0, w, 52.0), [176.0, 221.0]).0[0];
        assert_eq!(at(697.1654, 52.6512), 636.0);
        assert_eq!(at(695.853, 49.252), 632.0);
    }

    #[test]
    fn by_script_it_lies_on_device_px() {
        let sub = Spot {
            side: Side::Right,
            off: 14.0,
            along: -6.0,
            by_script: true,
            ..Spot::default()
        };
        let row = Rect::new(600.2, 400.1, 180.0, 40.0);
        let ([x, y], _) = put(sub, row, [176.0, 132.0]);
        assert!((x - 1191.0 / 1.5).abs() < 1e-9 && (y - 591.0 / 1.5).abs() < 1e-9);
    }
}
