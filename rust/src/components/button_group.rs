//! `GlassButtonGroup` (glass-button-group.tsx): related actions in one body of glass. Point at any of them and the
//! whole body swells, press one and it grows. Groups may hold groups: the outer one then only spaces them, 8 px apart,
//! each a body of its own.
//!
//! The group is a toolbar: one stop of the Tab key, and the arrow keys (Home and End too) move between its items.

use std::collections::BTreeMap;

use super::button::{Colors, DISABLED, Glass, PILL, Placed, RING};
use super::{Component, Event, Key, Tick};
use crate::css::{Transition, laid};
use crate::engine::{Engine, Id, View};
use crate::scene::{Group, Matrix, Owner, Rect, Rgba, Scene, Words, hex, with_alpha};
use crate::spring::Tempo;
use crate::swap::{REVEAL, Reveal, Shown, Swap};
use crate::view::Rgb;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// The sizes of a group and of what is in it, in px.
struct Measures {
    /// The body's padding, and its corners when stacked (an item's half height plus the padding).
    pad: f64,
    stacked: f64,
    /// An item: its height and least width, the space between an icon and a word, the space at each end, an icon.
    item: f64,
    gap: f64,
    ends: f64,
    icon: f64,
    /// A separator in a row: half an item.
    rule: f64,
}

impl GroupSize {
    const fn measures(self) -> Measures {
        let [pad, stacked, item, gap, ends, icon, rule] = match self {
            Self::Small => [2.0, 16.0, 28.0, 6.0, 12.0, 14.0, 14.0],
            Self::Medium => [4.0, 20.0, 32.0, 8.0, 14.0, 16.0, 16.0],
            Self::Large => [4.0, 24.0, 40.0, 8.0, 18.0, 18.0, 20.0],
        };
        Measures {
            pad,
            stacked,
            item,
            gap,
            ends,
            icon,
            rule,
        }
    }
    pub const fn icon(self) -> f64 {
        self.measures().icon
    }
    /// The type an item's word is set in: font size and line height. Weight 600, and 500 for [`Part::Text`].
    pub const fn font(self) -> [f64; 2] {
        match self {
            Self::Small => [13.0, 19.5],
            Self::Medium => [14.0, 20.0],
            Self::Large => [15.0, 22.5],
        }
    }
}

/// Between the bodies of a group of groups.
const APART: f64 = 8.0;
/// The glass sizes its shadow by its height. A stack is several items tall: this brings the shadow back to about one's.
const STACKED: f64 = 0.35;
/// How long a word that a finger brought stays after the finger has lifted.
const TOUCH_HOLD: f64 = 1.2;

enum Face {
    /// Icons and words, one beside the other, each changing by itself.
    Plain(Vec<Swap>),
    /// An icon whose word comes in beside it (`reveal`).
    Word {
        reveal: Box<Reveal>,
        /// The space at the item's ends opens with the word.
        ends: Transition,
        /// The page keeps the word shown (`--glass-open: 1`).
        keep: bool,
        /// Under the pointer, or with the keyboard's focus on it; and when that is to end.
        open: bool,
        closing: Option<f64>,
        /// The word was told to come or go since the last frame.
        turned: bool,
    },
}

/// For as long as a word opens or closes, the glass of every body is measured at the start of a frame, before it is
/// drawn: the browser would say so one frame later (`followGlass`).
#[derive(Default)]
struct Follow {
    /// For how long nothing has moved.
    still: f64,
    /// Where each body was last, in hundredths of a pixel.
    placed: BTreeMap<Id, [f64; 4]>,
}

/// The measuring stops this long after the last body came to rest.
const FOLLOWED: f64 = 0.25;

/// One action: a plain button that lies in the group's glass.
pub struct GroupItem {
    face: Face,
    pub disabled: bool,
    /// It is a link, or another element of your own (`asChild`): the space key does not press it, and what it shows
    /// changes at once.
    pub link: bool,
    /// Its width, and the space at its ends, where they are not what the size gives.
    pub width: Option<f64>,
    pub padding: Option<f64>,
}

impl GroupItem {
    /// It shows these, one beside the other.
    pub fn new(shown: impl IntoIterator<Item = Shown>) -> Self {
        Self::with(Face::Plain(shown.into_iter().map(Swap::new).collect()))
    }

    /// An icon whose word shows under the pointer. `keep`: always, where there is room for it.
    pub fn reveal(icon: Words, word: Words, keep: bool) -> Self {
        Self::with(Face::Word {
            reveal: Box::new(Reveal::new(word, icon, true, 0.0, keep)),
            ends: Transition::at(f64::from(u8::from(keep))),
            keep,
            open: false,
            closing: None,
            turned: false,
        })
    }

    const fn with(face: Face) -> Self {
        Self {
            face,
            disabled: false,
            link: false,
            width: None,
            padding: None,
        }
    }

    /// What it shows in place `at` changes.
    pub fn set(&mut self, at: usize, shown: Shown) {
        if let Face::Plain(all) = &mut self.face
            && let Some(swap) = all.get_mut(at)
        {
            if self.link {
                *swap = Swap::new(shown);
            } else {
                swap.set(shown);
            }
        }
    }

    /// Whether the page has room for the word at all times.
    pub fn keep_open(&mut self, on: bool) {
        if let Face::Word { keep, .. } = &mut self.face {
            *keep = on;
        }
    }

    /// The pointer or the focus brings the word, or lets it go, `after` seconds from now.
    fn turn(&mut self, to: bool, after: Option<f64>) {
        if let Face::Word {
            open,
            closing,
            turned,
            ..
        } = &mut self.face
        {
            *closing = after;
            if after.is_none() {
                (*open, *turned) = (to, true);
            }
        }
    }

    fn step(&mut self, tick: Tick, tempo: Tempo, size: GroupSize) -> bool {
        match &mut self.face {
            Face::Plain(all) => all
                .iter_mut()
                .fold(false, |moving, s| s.step(tick, tempo) | moving),
            Face::Word {
                reveal,
                ends,
                keep,
                open,
                closing,
                turned,
            } => {
                if closing.is_some_and(|at| tick.now >= at) {
                    (*open, *closing, *turned) = (false, None, true);
                }
                let show = *open || *keep;
                let time = if tick.still { 0.0 } else { REVEAL.0 };
                ends.go(f64::from(u8::from(show)), tick.now, time, REVEAL.1);
                reveal.gap = size.measures().gap;
                reveal.show(show);
                reveal.step(tick) || ends.moving(tick.now) || closing.is_some()
            }
        }
    }

    fn content(&self, gap: f64) -> f64 {
        match &self.face {
            Face::Plain(all) => {
                let shown = all.iter().filter(|s| *s.shown() != Shown::Nothing);
                (shown.map(|s| s.shown().size()[0] + gap).sum::<f64>() - gap).max(0.0)
            }
            Face::Word { reveal, .. } => reveal.size()[0],
        }
    }

    fn wide(&self, size: GroupSize, now: f64) -> f64 {
        let m = size.measures();
        let ends = match &self.face {
            Face::Plain(_) => self.padding.unwrap_or(m.ends),
            Face::Word { ends, .. } => laid(m.ends * ends.value(now)),
        };
        self.width
            .unwrap_or(self.content(m.gap) + 2.0 * ends)
            .max(m.item)
    }

    fn paint(
        &self,
        at: Rect,
        size: GroupSize,
        color: Rgba,
        off: bool,
        ring: bool,
        scene: &mut Scene,
    ) {
        let clear = Group {
            opacity: if off { DISABLED } else { 1.0 },
            ..Group::default()
        };
        scene.group(clear, |s| {
            let gap = size.measures().gap;
            let mut x = at.x + (at.w - self.content(gap)) / 2.0;
            match &self.face {
                Face::Plain(all) => {
                    for one in all.iter().filter(|s| *s.shown() != Shown::Nothing) {
                        let [w, h] = one.shown().size();
                        one.paint([x, at.y + (at.h - h) / 2.0], color, s);
                        x += w + gap;
                    }
                }
                Face::Word { reveal, .. } => {
                    reveal.paint([x, at.y + (at.h - reveal.size()[1]) / 2.0], color, s);
                }
            }
            if ring {
                s.within(Owner::Skip, |s| s.ring(at, at.h / 2.0, 2.0, RING));
            }
        });
    }
}

/// What a group holds.
pub enum Part {
    Item(Box<GroupItem>),
    /// A hairline between two items.
    Separator,
    /// Text that is not a button: a unit, a count, a label for the items next to it.
    Text(Words),
    Group(Box<Body>),
}

impl From<GroupItem> for Part {
    fn from(item: GroupItem) -> Self {
        Self::Item(Box::new(item))
    }
}

impl From<Body> for Part {
    fn from(body: Body) -> Self {
        Self::Group(Box::new(body))
    }
}

/// One body of glass and what lies in it; or, where it holds other groups, only the space between them.
pub struct Body {
    /// Its glass.
    pub id: Id,
    pub vertical: bool,
    pub size: GroupSize,
    pub glass: Glass,
    /// Its corners' radius, where it is not what the size and the way it lies give.
    pub corners: Option<f64>,
    /// Stops every item in it from being used. They stay reachable with the arrow keys.
    pub disabled: bool,
    /// The page's own text colour: what stands loose between the bodies of a group of groups has no glass, and is
    /// written in it.
    pub loose: Rgba,
    pub parts: Vec<Part>,
}

impl Body {
    pub fn new(id: Id, size: GroupSize, parts: impl IntoIterator<Item = Part>) -> Self {
        Self {
            id,
            vertical: false,
            size,
            glass: Glass::default(),
            corners: None,
            disabled: false,
            loose: hex(0x17_17_17, 1.0),
            parts: parts.into_iter().collect(),
        }
    }

    pub fn stacked(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// `material="tinted"` with no colour of your own: white, in light and dark.
    pub fn white() -> Glass {
        Glass::tinted(Colors::new([1.0; 4], hex(0x17_17_17, 1.0)))
    }

    fn spaces(&self) -> bool {
        self.parts.iter().any(|p| matches!(p, Part::Group(_)))
    }

    /// The size its items have, and whether its separators lie: what is loose in a group of groups is in no body, and
    /// is as in a medium row.
    fn inner(&self) -> (GroupSize, bool) {
        if self.spaces() {
            (GroupSize::Medium, false)
        } else {
            (self.size, self.vertical)
        }
    }

    fn radius(&self) -> f64 {
        let own = if self.vertical {
            self.size.measures().stacked
        } else {
            PILL
        };
        self.corners.unwrap_or(own)
    }

    /// The space round what it holds: padding and border.
    fn inset(&self) -> f64 {
        if self.spaces() {
            0.0
        } else {
            self.size.measures().pad + self.glass.border()
        }
    }

    /// The box and the margins of a part: across and down.
    fn part_size(&self, part: &Part, now: f64) -> ([f64; 2], [f64; 2]) {
        let (size, lying) = self.inner();
        let m = size.measures();
        match part {
            Part::Item(i) => ([i.wide(size, now), m.item], [0.0; 2]),
            Part::Separator if lying => ([0.0, 1.0], [10.0, 2.0]),
            Part::Separator => ([1.0, m.rule], [2.0, 0.0]),
            Part::Text(w) => ([(w.size[0] + 2.0 * m.ends).max(m.item), m.item], [0.0; 2]),
            Part::Group(b) => (b.wants(now), [0.0; 2]),
        }
    }

    /// As large as what it holds makes it.
    fn wants(&self, now: f64) -> [f64; 2] {
        let along = usize::from(self.vertical);
        let mut size = [0.0_f64; 2];
        for part in &self.parts {
            let (own, margin) = self.part_size(part, now);
            size[along] += own[along] + 2.0 * margin[along];
            size[1 - along] = size[1 - along].max(own[1 - along] + 2.0 * margin[1 - along]);
        }
        if self.spaces() {
            size[along] += APART * self.parts.len().saturating_sub(1) as f64;
        }
        size.map(|v| v + 2.0 * self.inset())
    }

    /// Where its parts are, in turn, in a body at `at`: a stack stretches them, a row centres them.
    fn places(&self, at: Rect, now: f64) -> Vec<Rect> {
        let inset = self.inset();
        let gap = if self.spaces() { APART } else { 0.0 };
        let (mut x, mut y) = (at.x + inset, at.y + inset);
        let (wide, tall) = (at.w - 2.0 * inset, at.h - 2.0 * inset);
        let place = |part: &Part| {
            let ([w, h], [mx, my]) = self.part_size(part, now);
            if self.vertical {
                let fixed = matches!(part, Part::Separator) && !self.inner().1;
                let r = Rect::new(x + mx, y + my, if fixed { w } else { wide - 2.0 * mx }, h);
                y += h + 2.0 * my + gap;
                r
            } else {
                let r = Rect::new(x + mx, y + (tall - h) / 2.0, w, h);
                x += w + 2.0 * mx + gap;
                r
            }
        };
        self.parts.iter().map(place).collect()
    }

    /// Every item, its box at rest, its size and its body, in the page's order.
    fn items<'a>(&'a self, at: Rect, now: f64, off: bool, out: &mut Vec<Seat<'a>>) {
        let off = off || self.disabled;
        for (part, at) in self.parts.iter().zip(self.places(at, now)) {
            match part {
                Part::Item(item) => out.push(Seat {
                    at,
                    body: self,
                    off: off || item.disabled,
                }),
                Part::Group(b) => b.items(at, now, off, out),
                _ => {}
            }
        }
    }

    fn each(&mut self, f: &mut impl FnMut(&mut GroupItem, GroupSize)) {
        let size = self.inner().0;
        for part in &mut self.parts {
            match part {
                Part::Item(item) => f(item, size),
                Part::Group(b) => b.each(f),
                _ => {}
            }
        }
    }

    fn bodies(&self, at: Rect, now: f64, out: &mut Vec<(Id, Rect)>) {
        if !self.spaces() {
            out.push((self.id, at));
            return;
        }
        for (part, at) in self.parts.iter().zip(self.places(at, now)) {
            if let Part::Group(b) = part {
                b.bodies(at, now, out);
            }
        }
    }

    fn put(
        &self,
        at: Rect,
        now: f64,
        off: bool,
        page: Rgb,
        over: &BTreeMap<Id, bool>,
        engine: &mut Engine,
    ) {
        let off = off || self.disabled;
        if self.spaces() {
            for (part, at) in self.parts.iter().zip(self.places(at, now)) {
                if let Part::Group(b) = part {
                    b.put(at, now, off, page, over, engine);
                }
            }
            return;
        }
        let mut make = self.glass.make(over.get(&self.id) == Some(&true));
        if self.vertical {
            (make.optics.shadow_offset, make.optics.shadow_softness) = (STACKED, STACKED);
        }
        Placed {
            make,
            at,
            corners: self.radius(),
            page,
            pull: true,
            disabled: false,
            over_text: self.glass.over_text,
            late: true,
        }
        .put(self.id, engine);
        if let Some(view) = engine.views.get_mut(&self.id) {
            view.dull = off;
            view.wordless = self.parts.iter().all(|part| match part {
                Part::Item(item) => match &item.face {
                    Face::Plain(all) => all.iter().all(|one| one.shown().wordless()),
                    Face::Word { reveal, .. } => reveal.wordless(),
                },
                Part::Separator => true,
                Part::Text(_) | Part::Group(_) => false,
            });
        }
    }

    /// `ring`: which item has the focus ring, counted from this body's first. Returns how many items it holds.
    fn paint(
        &self,
        at: Rect,
        now: f64,
        ring: Option<usize>,
        off: bool,
        engine: &Engine,
        scene: &mut Scene,
    ) -> usize {
        let off = off || self.disabled;
        let places = self.places(at, now);
        let mut count = 0;
        if self.spaces() {
            for (part, at) in self.parts.iter().zip(places) {
                let ring = ring.and_then(|r| r.checked_sub(count));
                count += match part {
                    Part::Group(b) => b.paint(at, now, ring, off, engine, scene),
                    _ => self.paint_part(part, at, self.loose, ring, off, scene),
                };
            }
            return count;
        }
        let Some(view) = engine.views.get(&self.id) else {
            let items = self.parts.iter().filter(|p| matches!(p, Part::Item(_)));
            return items.count();
        };
        let ink = self.glass.ink(view);
        let carried = Group {
            matrix: view.carry(),
            ..Group::default()
        };
        scene.within(Owner::Host(self.id), |s| {
            s.glass(self.id);
            s.group(carried, |s| {
                for (part, at) in self.parts.iter().zip(places) {
                    let ring = ring.and_then(|r| r.checked_sub(count));
                    count += self.paint_part(part, at, ink, ring, off, s);
                }
            });
        });
        count
    }

    /// One item, line or text. Returns how many items that was.
    fn paint_part(
        &self,
        part: &Part,
        at: Rect,
        ink: Rgba,
        ring: Option<usize>,
        off: bool,
        scene: &mut Scene,
    ) -> usize {
        let faint = |a: f64| with_alpha([ink[0], ink[1], ink[2]], ink[3] * a);
        match part {
            Part::Item(item) => {
                let (size, off) = (self.inner().0, off || item.disabled);
                item.paint(at, size, ink, off, ring == Some(0), scene);
                return 1;
            }
            Part::Separator => scene.fill(at, 0.0, faint(0.2)),
            Part::Text(w) => {
                let [x, y] = at.middle();
                let at = [x - w.size[0] / 2.0, y - w.size[1] / 2.0];
                w.paint(at, faint(0.7), scene);
            }
            Part::Group(_) => {}
        }
        0
    }
}

/// An item where it is.
struct Seat<'a> {
    at: Rect,
    body: &'a Body,
    /// It is disabled, by itself or by a group around it.
    off: bool,
}

pub struct GlassButtonGroup {
    /// Where its top left corner is at rest.
    pub at: [f64; 2],
    pub body: Body,
    /// The colour of the page under it.
    pub page: Rgb,
    /// Whether the arrow keys wrap from the last item to the first.
    pub wraps: bool,
    pub tempo: Option<Tempo>,
    /// The pointer is a finger: a word it brings stays a moment after it has lifted.
    pub touch: bool,
    now: f64,
    over: BTreeMap<Id, bool>,
    /// The item under the pointer, the one that was pressed, and the one a key is down on.
    under: Option<usize>,
    armed: Option<usize>,
    key: Option<Key>,
    /// The item the Tab key comes to: the last one that had the focus, else the first that can be used.
    stop: Option<usize>,
    focused: Option<usize>,
    ring: bool,
    pressed: Option<usize>,
    follow: Option<Follow>,
    /// Where its glasses were laid out on the last frame, and whether that was elsewhere than on the one before.
    laid: Vec<(Id, Rect)>,
    shifted: bool,
}

impl GlassButtonGroup {
    pub fn new(at: [f64; 2], body: Body) -> Self {
        Self {
            at,
            body,
            page: [1.0; 3],
            wraps: true,
            tempo: None,
            touch: false,
            now: 0.0,
            over: BTreeMap::new(),
            under: None,
            armed: None,
            key: None,
            stop: None,
            focused: None,
            ring: false,
            pressed: None,
            follow: None,
            laid: Vec::new(),
            shifted: false,
        }
    }

    /// Its box at rest, in page px.
    pub fn rect(&self) -> Rect {
        let [w, h] = self.body.wants(self.now);
        Rect::new(self.at[0], self.at[1], w, h)
    }

    /// Calls `f` with item `i`, counted over all its bodies in the page's order.
    pub fn item(&mut self, i: usize, f: impl FnOnce(&mut GroupItem)) {
        let (mut at, mut f) = (0, Some(f));
        self.body.each(&mut |item, _| {
            if at == i
                && let Some(f) = f.take()
            {
                f(item);
            }
            at += 1;
        });
    }

    /// The item pressed since this was last asked.
    pub fn pressed(&mut self) -> Option<usize> {
        self.pressed.take()
    }

    pub fn focused(&self) -> Option<usize> {
        self.focused
    }

    /// The focus comes to the group (the Tab key), or leaves it. `ring`: it came by the keyboard.
    pub fn focus(&mut self, on: bool, ring: bool, engine: &mut Engine) {
        let seats = self.items();
        // The stop: what had the focus last, else the first item that can be used, else the first.
        let free = || seats.iter().position(|(_, _, off)| !off).unwrap_or(0);
        let to = self.stop.filter(|i| *i < seats.len()).unwrap_or_else(free);
        let to = (on && !seats.is_empty()).then_some(to);
        self.focus_on(to, ring, engine);
    }

    /// The focus is on this item, or on none.
    pub fn focus_on(&mut self, to: Option<usize>, ring: bool, engine: &mut Engine) {
        if self.focused != to {
            if let Some(was) = self.focused {
                self.item(was, |i| i.turn(false, None));
            }
            self.key = None;
        }
        if to.is_none() {
            engine.blur();
        }
        (self.focused, self.ring) = (to, to.is_some() && ring);
        if let Some(i) = to {
            self.stop = Some(i);
            if ring {
                self.item(i, |i| i.turn(true, None));
            }
        }
    }

    /// Each item's box at rest, the glass it lies in (what is loose in a group of groups: none), and whether it is
    /// disabled, in the order the arrow keys go through them.
    pub fn items(&self) -> Vec<(Rect, Option<Id>, bool)> {
        let mut all = Vec::new();
        self.body.items(self.rect(), self.now, false, &mut all);
        let id = |b: &Body| (!b.spaces()).then_some(b.id);
        all.iter().map(|s| (s.at, id(s.body), s.off)).collect()
    }

    /// The item at a point of the page. (A disabled one lets the pointer through.)
    fn hit(&self, at: [f64; 2], engine: &Engine) -> Option<usize> {
        self.items().iter().position(|(r, id, off)| {
            let carry = match id {
                Some(id) => engine.views.get(id).map(View::carry),
                None => Some(Matrix::ONE),
            };
            !off && carry.is_some_and(|m| r.hit(&[PILL; 4], &m, at))
        })
    }

    fn hover(&mut self, at: Option<[f64; 2]>, engine: &mut Engine) {
        let mut bodies = Vec::new();
        self.body.bodies(self.rect(), self.now, &mut bodies);
        for (id, _) in bodies {
            let over = at.is_some_and(|at| engine.views.get(&id).is_some_and(|v| v.hit(at)));
            if over != (self.over.insert(id, over) == Some(true)) {
                if over {
                    engine.enter(id)
                } else {
                    engine.leave(id)
                }
            }
        }
        let under = at.and_then(|at| self.hit(at, engine));
        if under != self.under {
            // (A finger leaves as it lifts: the word stays a moment, long enough to be read.)
            let after = self.touch.then_some(self.now + TOUCH_HOLD);
            if let Some(i) = self.under {
                self.item(i, |i| i.turn(false, after));
            }
            if let Some(i) = under {
                self.item(i, |i| i.turn(true, None));
            }
            self.under = under;
        }
    }

    fn is_link(&mut self, i: usize) -> bool {
        let mut link = false;
        self.item(i, |item| link = item.link);
        link
    }

    /// What an arrow key, Home or End makes of the focus.
    fn travel(&self, key: Key, count: usize) -> Option<usize> {
        let (back, on) = if self.body.vertical {
            (Key::Up, Key::Down)
        } else {
            (Key::Left, Key::Right)
        };
        let at = self.focused.filter(|_| count > 0)?;
        match key {
            Key::Home => Some(0),
            Key::End => Some(count - 1),
            k if k == on && at + 1 < count => Some(at + 1),
            k if k == on => Some(if self.wraps { 0 } else { at }),
            k if k == back && at > 0 => Some(at - 1),
            k if k == back => Some(if self.wraps { count - 1 } else { at }),
            _ => None,
        }
    }
}

impl GlassButtonGroup {
    fn follow(&mut self, dt: f64, engine: &mut Engine) -> bool {
        let mut bodies = Vec::new();
        self.body.bodies(self.rect(), self.now, &mut bodies);
        let Some(follow) = &mut self.follow else {
            return false;
        };
        let mut moved = false;
        for (id, at) in bodies {
            let Some(view) = engine.views.get_mut(&id) else {
                continue;
            };
            let m = view.carry();
            let (a, b) = (m.map([at.x, at.y]), m.map([at.x + at.w, at.y + at.h]));
            let here = [a[0], a[1], b[0] - a[0], b[1] - a[1]].map(|v| (v * 100.0).round());
            if follow.placed.insert(id, here) != Some(here) {
                view.again();
                moved = true;
            }
        }
        follow.still = if moved { 0.0 } else { follow.still + dt };
        let on = follow.still < FOLLOWED;
        if !on {
            self.follow = None;
        }
        on
    }
}

impl Component for GlassButtonGroup {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        match *event {
            Event::Move(at) => {
                engine.pointer(at);
                self.hover(Some(at), engine);
            }
            Event::Gone => {
                engine.pointer_gone();
                self.hover(None, engine);
            }
            Event::Down(at) => {
                let on = self.over.iter().find(|o| *o.1).map(|o| *o.0);
                self.armed = self.hit(at, engine);
                if on.is_none() && self.armed.is_none() {
                    return false;
                }
                if let Some(id) = on {
                    engine.down(id, at, None);
                }
                self.ring = false;
            }
            Event::Up(at) => {
                if self.armed.is_some() && self.hit(at, engine) == self.armed {
                    self.pressed = self.armed;
                }
                self.armed = None;
                engine.up();
            }
            Event::Key { key, down, .. } => {
                let (Some(at), seats) = (self.focused, self.items()) else {
                    return false;
                };
                if let Some(to) = self.travel(key, seats.len()).filter(|_| down) {
                    self.focus_on(Some(to), true, engine);
                    return true;
                }
                if !matches!(key, Key::Enter | Key::Space) {
                    return false;
                }
                // (A key lights nothing here: the glass is the group's, and the key goes to the item.)
                let click = match key {
                    Key::Enter => down,
                    _ => !down && self.key == Some(key) && !self.is_link(at),
                };
                self.key = down.then_some(key);
                if click && seats.get(at).is_some_and(|s| !s.2) {
                    self.pressed = Some(at);
                }
            }
            _ => return false,
        }
        true
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        // (What is laid out anew under a resting mouse: see `Pressing::look`.)
        if std::mem::take(&mut self.shifted) && engine.points() && !self.touch {
            self.hover(Some(engine.pointing()), engine);
        }
        self.now = tick.now;
        let mut turned = false;
        let (tempo, mut moving) = (engine.tempo_of(self.tempo), false);
        self.body.each(&mut |item, size| {
            moving |= item.step(tick, tempo, size);
            if let Face::Word { turned: t, .. } = &mut item.face {
                turned |= std::mem::take(t);
            }
        });
        if turned {
            self.follow.get_or_insert_default();
        }
        self.body
            .put(self.rect(), self.now, false, self.page, &self.over, engine);
        let mut laid = Vec::new();
        self.body.bodies(self.rect(), self.now, &mut laid);
        self.shifted = !self.laid.is_empty() && self.laid != laid;
        self.laid = laid;
        moving | self.shifted | self.follow(tick.dt, engine)
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let ring = self.focused.filter(|_| self.ring);
        self.body
            .paint(self.rect(), self.now, ring, false, engine, scene);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(w: f64) -> Words {
        Words::whole(1, [w, 20.0], "word")
    }

    fn icon() -> Words {
        Words::whole(2, [16.0; 2], "icon")
    }

    fn item(w: f64) -> Part {
        GroupItem::new([Shown::Text(word(w))]).into()
    }

    fn tick(now: f64) -> Tick {
        Tick {
            now,
            dt: 0.01,
            still: false,
        }
    }

    #[test]
    fn a_row_is_as_wide_as_what_it_holds() {
        let body = Body::new(
            1,
            GroupSize::Medium,
            [item(40.0), Part::Separator, item(0.0)],
        );
        // An item is never narrower than it is tall; clear glass has a border of 1 px.
        assert_eq!(body.wants(0.0), [68.0 + 5.0 + 32.0 + 10.0, 42.0]);
        let places = body.places(Rect::new(0.0, 0.0, 115.0, 42.0), 0.0);
        assert_eq!(places[1], Rect::new(75.0, 13.0, 1.0, 16.0));
    }

    #[test]
    fn groups_in_a_group_stand_apart() {
        let inner = |id| Part::from(Body::new(id, GroupSize::Medium, [item(40.0)]));
        let body = Body::new(0, GroupSize::Medium, [inner(1), inner(2)]);
        assert_eq!(body.wants(0.0), [78.0 * 2.0 + 8.0, 42.0]);
        let mut bodies = Vec::new();
        body.bodies(Rect::new(10.0, 0.0, 164.0, 42.0), 0.0, &mut bodies);
        assert_eq!(bodies[1], (2, Rect::new(96.0, 0.0, 78.0, 42.0)));
    }

    #[test]
    fn arrow_keys_wrap_and_reach_what_is_disabled() {
        let mut off = GroupItem::new([Shown::Text(word(40.0))]);
        off.disabled = true;
        let body = Body::new(1, GroupSize::Medium, [off.into(), item(40.0), item(40.0)]);
        let (mut g, mut engine) = (GlassButtonGroup::new([0.0; 2], body), Engine::default());
        let mut press = |g: &mut GlassButtonGroup, key| {
            g.event(
                &Event::Key {
                    key,
                    down: true,
                    shift: false,
                },
                &mut engine,
            );
            g.focused()
        };
        g.focus(true, true, &mut Engine::default());
        // Tab comes to the first item that can be used; the arrows go to all of them.
        assert_eq!(g.focused(), Some(1));
        assert_eq!(press(&mut g, Key::Left), Some(0));
        press(&mut g, Key::Enter);
        assert_eq!(g.pressed(), None);
        assert_eq!(press(&mut g, Key::Left), Some(2));
        press(&mut g, Key::Enter);
        assert_eq!(g.pressed(), Some(2));
        g.wraps = false;
        assert_eq!(press(&mut g, Key::Right), Some(2));
    }

    #[test]
    fn a_word_opens_beside_its_icon() {
        let mut one = GroupItem::reveal(icon(), word(40.0), false);
        one.step(tick(0.0), Tempo::Default, GroupSize::Medium);
        assert_eq!(one.wide(GroupSize::Medium, 0.0), 32.0);
        one.turn(true, None);
        one.step(tick(0.0), Tempo::Default, GroupSize::Medium);
        one.step(tick(0.4), Tempo::Default, GroupSize::Medium);
        assert_eq!(one.wide(GroupSize::Medium, 0.4), 16.0 + 8.0 + 40.0 + 28.0);
    }

    /// An item between two bodies has no glass, and works like any other. A link changes what it says at once, and only
    /// the Enter key presses it.
    #[test]
    fn what_is_loose_has_no_glass() {
        let body = |id| Part::from(Body::new(id, GroupSize::Large, [item(40.0)]));
        let mut link = GroupItem::new([Shown::Text(word(60.0))]);
        link.link = true;
        let outer = Body::new(0, GroupSize::Large, [body(1), link.into(), body(2)]);
        let (mut g, mut engine) = (GlassButtonGroup::new([0.0; 2], outer), Engine::default());
        g.step(tick(0.0), &mut engine);
        let mut scene = Scene::default();
        g.paint(&engine, &mut scene);
        assert_eq!(engine.views.len(), 2);
        let (at, glass, off) = g.items()[1];
        assert_eq!((at.w, at.h, glass, off), (88.0, 32.0, None, false));
        let on = at.middle();
        g.event(&Event::Down(on), &mut engine);
        g.event(&Event::Up(on), &mut engine);
        assert_eq!(g.pressed(), Some(1));
        g.focus_on(Some(1), true, &mut engine);
        for (key, presses) in [(Key::Space, None), (Key::Enter, Some(1))] {
            for down in [true, false] {
                let shift = false;
                g.event(&Event::Key { key, down, shift }, &mut engine);
            }
            assert_eq!(g.pressed(), presses);
        }
        g.item(1, |i| i.set(0, Shown::Text(word(80.0))));
        assert_eq!(g.items()[1].0.w, 108.0);
    }
}
