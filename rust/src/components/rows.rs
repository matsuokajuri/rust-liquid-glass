//! The rows of a list that opens out of a control: items, groups, lines, marks and shortcuts, where each lies, and how
//! it comes in and lights up. The measures are the classes of glass-dropdown-menu.tsx, glass-menu.tsx and
//! glass-select.tsx (`ROW`), the arrival is `[data-glass-item]` of glass-popup.tsx.

use crate::components::opener::{DISABLED, ICON};
use crate::engine::Id;
use crate::popup::{Carry, arrived};
use crate::scene::{Group, Item, Matrix, PictureId, Rect, Rgba, Scene, Words, with_alpha};
use crate::view::Rgb;

/// `h-10`, `px-3.5`, `gap-2.5`, `rounded-2xl`.
pub const ROW: f64 = 40.0;
pub const ROW_IN: f64 = 14.0;
const ROW_GAP: f64 = 10.0;
pub const ROW_CORNERS: f64 = 16.0;
/// `p-1.5`: the surface around its list.
pub const AROUND: f64 = 6.0;
/// `rounded-3xl`.
pub const CORNERS: f64 = 24.0;
/// `min-w-44`.
const MIN_WIDTH: f64 = 176.0;
/// `my-1 h-px`.
const LINE: f64 = 9.0;
/// `pt-2 pb-1` of a group's name, `opacity-55`.
const LABEL_OVER: f64 = 8.0;
const LABEL_UNDER: f64 = 4.0;
pub const LABEL_ALPHA: f64 = 0.55;
/// An item that has not come in yet lies this far under its place.
const RISE: f64 = 6.0;
/// The words of something destructive: red-600, and red-400 on a dark surface.
const RED: Rgb = [231.0 / 255.0, 0.0, 11.0 / 255.0];
const RED_ON_DARK: Rgb = [1.0, 100.0 / 255.0, 103.0 / 255.0];

/// What a row is.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Item,
    /// Something that is on or off.
    Check(bool),
    /// One of several: those next to each other, whatever labels lie between, belong together.
    Radio(bool),
    /// It opens the submenu of these rows, whose glass is the view of this id.
    Sub(Id, Vec<Row>),
    /// The name of what follows.
    Label,
    /// A hairline.
    Line,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: Kind,
    /// 15 px medium; a label's 12 px medium.
    pub label: Words,
    /// Drawn 16 px large.
    pub icon: Option<PictureId>,
    /// The keys that do the same, 13 px, letters .025 em apart.
    pub keys: Option<Words>,
    pub disabled: bool,
    /// Written in red.
    pub destructive: bool,
    /// Whether choosing it closes the menu. Default: an item does, a check or a radio does not.
    pub closes: Option<bool>,
}

impl Row {
    fn of(kind: Kind, label: Words) -> Self {
        Self {
            kind,
            label,
            icon: None,
            keys: None,
            disabled: false,
            destructive: false,
            closes: None,
        }
    }
    pub fn item(label: Words) -> Self {
        Self::of(Kind::Item, label)
    }
    pub fn check(label: Words, on: bool) -> Self {
        Self::of(Kind::Check(on), label)
    }
    pub fn radio(label: Words, on: bool) -> Self {
        Self::of(Kind::Radio(on), label)
    }
    pub fn sub(label: Words, glass: Id, rows: Vec<Self>) -> Self {
        Self::of(Kind::Sub(glass, rows), label)
    }
    pub fn label(label: Words) -> Self {
        Self::of(Kind::Label, label)
    }
    pub fn line() -> Self {
        Self::of(Kind::Line, Words::default())
    }
    #[must_use]
    pub fn icon(mut self, icon: PictureId) -> Self {
        self.icon = Some(icon);
        self
    }
    #[must_use]
    pub fn keys(mut self, keys: Words) -> Self {
        self.keys = Some(keys);
        self
    }
    #[must_use]
    pub const fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }
    #[must_use]
    pub const fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Whether the highlight stops at it.
    pub const fn is_item(&self) -> bool {
        !matches!(self.kind, Kind::Label | Kind::Line)
    }

    /// Whether it opens a submenu.
    pub const fn opens(&self) -> bool {
        matches!(self.kind, Kind::Sub(..)) && !self.disabled
    }

    pub fn height(&self) -> f64 {
        match self.kind {
            Kind::Line => LINE,
            Kind::Label => LABEL_OVER + self.label.size[1] + LABEL_UNDER,
            _ => ROW,
        }
    }

    /// What stands at its end, and the space before it (`pl-4`, `pl-6`).
    fn end(&self) -> Option<[f64; 2]> {
        match self.kind {
            Kind::Check(true) => Some([16.0, ICON]),
            Kind::Radio(true) => Some([16.0, DOT]),
            Kind::Sub(..) => Some([0.0, ICON]),
            _ => self.keys.as_ref().map(|k| [24.0, k.size[0]]),
        }
    }

    /// How wide it is by itself.
    fn width(&self) -> f64 {
        match self.kind {
            Kind::Line => 0.0,
            Kind::Label => self.label.size[0] + 2.0 * ROW_IN,
            _ => {
                let icon = self.icon.map_or(0.0, |_| ICON + ROW_GAP);
                let end = self.end().map_or(0.0, |[room, w]| ROW_GAP + room + w);
                icon + self.label.size[0] + end + 2.0 * ROW_IN
            }
        }
    }
}

/// `size-2`.
const DOT: f64 = 8.0;

/// The pictures every menu needs: the check (stroke 2.4) and the arrow of a submenu, both 16 px.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub check: PictureId,
    pub more: PictureId,
}

/// How its rows are painted.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub ink: Rgb,
    /// The surface reads as dark.
    pub dark: bool,
    pub marks: Marks,
    /// The labels, lines and submenu rows wait their turn with the rest (Dropdown Menu counts its separators).
    pub counts_lines: bool,
}

/// How large the surface of these rows is.
pub fn size(rows: &[Row]) -> [f64; 2] {
    size_within(rows, AROUND)
}

/// The same with this much around the rows.
pub fn size_within(rows: &[Row], around: f64) -> [f64; 2] {
    let wide = rows.iter().map(Row::width).fold(0.0, f64::max);
    let tall: f64 = rows.iter().map(Row::height).sum();
    [(wide + 2.0 * around).max(MIN_WIDTH), tall + 2.0 * around]
}

/// The box of each row, from the top left of a list this wide.
pub fn boxes(rows: &[Row], width: f64) -> Vec<Rect> {
    let mut y = 0.0;
    rows.iter()
        .map(|r| {
            let h = r.height();
            let at = match r.kind {
                Kind::Line => Rect::new(ROW_IN, y + 4.0, width - 2.0 * ROW_IN, 1.0),
                _ => Rect::new(0.0, y, width, h),
            };
            y += h;
            at
        })
        .collect()
}

/// The item the pointer is on. `list`: how the list stands, from its top left.
pub fn hit(rows: &[Row], width: f64, list: &Matrix, at: [f64; 2]) -> Option<usize> {
    boxes(rows, width)
        .iter()
        .zip(rows)
        .rposition(|(b, r)| r.is_item() && b.hit(&[ROW_CORNERS; 4], list, at))
}

/// The item `way` leads to from `here`: round and round, over the disabled ones too, as in a menu of UI SDK.
pub fn step(rows: &[Row], here: Option<usize>, way: i32) -> Option<usize> {
    let items: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].is_item()).collect();
    let n = items.len();
    if n == 0 {
        return None;
    }
    let now = here.and_then(|h| items.iter().position(|&i| i == h));
    Some(match now {
        Some(k) if way > 0 => items[(k + 1) % n],
        Some(k) => items[(k + n - 1) % n],
        None if way > 0 => items[0],
        None => items[n - 1],
    })
}

/// What an item of a list goes through as the surface arrives: it comes up into its place and out of nothing,
/// one after the other. `base`: how opaque it is once there.
pub fn arriving(
    scene: &mut Scene,
    k: &Carry,
    place: usize,
    base: f64,
    inside: impl FnOnce(&mut Scene),
) {
    let there = if k.arriving {
        arrived(k.items, place)
    } else {
        1.0
    };
    let how = Group {
        matrix: if there < 1.0 {
            Matrix::shift(0.0, (1.0 - there) * RISE)
        } else {
            Matrix::ONE
        },
        opacity: base * there,
        ..Group::default()
    };
    scene.group(how, inside);
}

/// The rows, in a list whose top left is at `at`. `lit`: the highlighted one and the one whose submenu is open.
/// `k`: how the surface they are in is coming.
pub fn paint(
    scene: &mut Scene,
    rows: &[Row],
    at: [f64; 2],
    width: f64,
    look: Look,
    lit: [Option<usize>; 2],
    k: &Carry,
) {
    let mut place = 0;
    for (i, (row, b)) in rows.iter().zip(boxes(rows, width)).enumerate() {
        let b = Rect::new(at[0] + b.x, at[1] + b.y, b.w, b.h);
        let counted = row.is_item() || look.counts_lines;
        let base = match row.kind {
            Kind::Label => LABEL_ALPHA,
            _ if row.disabled => DISABLED,
            _ => 1.0,
        };
        let turn = if look.counts_lines { i } else { place };
        place += usize::from(row.is_item());
        let lit = lit.contains(&Some(i));
        if counted {
            arriving(scene, k, turn, base, |scene| one(scene, row, b, look, lit));
        } else {
            let how = Group {
                opacity: base,
                ..Group::default()
            };
            scene.group(how, |scene| one(scene, row, b, look, lit));
        }
    }
}

fn one(scene: &mut Scene, row: &Row, b: Rect, look: Look, lit: bool) {
    let Look { ink, marks, .. } = look;
    if row.kind == Kind::Line {
        return scene.fill(b, 0.0, with_alpha(ink, 0.15));
    }
    let ink = match (row.destructive, look.dark) {
        (true, true) => RED_ON_DARK,
        (true, false) => RED,
        _ => ink,
    };
    if lit {
        scene.fill(b, ROW_CORNERS, with_alpha(ink, 0.1));
    }
    let color = with_alpha(ink, 1.0);
    if row.kind == Kind::Label {
        return row
            .label
            .paint([b.x + ROW_IN, b.y + LABEL_OVER], color, scene);
    }
    let middle = b.y + b.h / 2.0;
    let mut x = b.x + ROW_IN;
    if let Some(icon) = row.icon {
        ink_at(scene, icon, [x, middle - ICON / 2.0], color);
        x += ICON + ROW_GAP;
    }
    row.label
        .paint([x, middle - row.label.size[1] / 2.0], color, scene);
    let end = b.right() - ROW_IN;
    match row.kind {
        Kind::Check(true) => {
            ink_at(scene, marks.check, [end - ICON, middle - ICON / 2.0], color);
        }
        Kind::Radio(true) => {
            let dot = Rect::new(end - DOT, middle - DOT / 2.0, DOT, DOT);
            scene.fill(dot, DOT / 2.0, color);
        }
        Kind::Sub(..) => {
            let at = [end - ICON, middle - ICON / 2.0];
            ink_at(scene, marks.more, at, with_alpha(ink, 0.5));
        }
        _ => {
            if let Some(keys) = &row.keys {
                let at = [end - keys.size[0], middle - keys.size[1] / 2.0];
                keys.paint(at, with_alpha(ink, 0.5), scene);
            }
        }
    }
}

/// An icon of 16 px, its top left at `at`.
pub fn ink_at(scene: &mut Scene, icon: PictureId, at: [f64; 2], color: Rgba) {
    let r = Rect::new(at[0], at[1], ICON, ICON);
    scene.items.push(Item::Ink(icon, r, color));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w: f64) -> Words {
        Words::whole(0, [w, 22.5], "x")
    }

    #[test]
    fn rows_lie_under_each_other() {
        let rows = [
            Row::label(Words::whole(0, [40.0, 16.0], "View")),
            Row::item(words(100.0)).icon(0),
            Row::line(),
            Row::item(words(150.0)).keys(words(40.0)).disabled(),
        ];
        assert_eq!(
            size(&rows),
            [14.0 + 150.0 + 10.0 + 24.0 + 40.0 + 14.0 + 12.0, 129.0]
        );
        let b = boxes(&rows, 200.0);
        assert_eq!(b[0], Rect::new(0.0, 0.0, 200.0, 28.0));
        assert_eq!(b[2], Rect::new(14.0, 72.0, 172.0, 1.0));
        assert_eq!(hit(&rows, 200.0, &Matrix::ONE, [5.0, 48.0]), Some(1));
        // (Its corners are round for the pointer too.)
        assert_eq!(hit(&rows, 200.0, &Matrix::ONE, [2.0, 30.0]), None);
        assert_eq!(hit(&rows, 200.0, &Matrix::ONE, [5.0, 10.0]), None);
        assert_eq!(size(&[]), [176.0, 12.0]);
    }

    #[test]
    fn the_arrows_go_round_over_disabled_items() {
        let rows = [
            Row::item(words(1.0)),
            Row::line(),
            Row::item(words(1.0)).disabled(),
        ];
        assert_eq!(step(&rows, None, 1), Some(0));
        assert_eq!(step(&rows, None, -1), Some(2));
        assert_eq!(step(&rows, Some(0), 1), Some(2));
        assert_eq!(step(&rows, Some(2), 1), Some(0));
        assert_eq!(step(&rows, Some(0), -1), Some(2));
        assert_eq!(step(&[], None, 1), None);
    }
}
