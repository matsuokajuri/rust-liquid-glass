//! A menu that grows out of its button: the button's own glass becomes the menu, on any side of it, with groups,
//! marks, shortcuts and submenus. Ported from `glass-menu.tsx`; what the pointer and the keys do in it is UI SDK's menu.
// MIT, https://github.com/bilalgursen/liquid-glass

use std::collections::BTreeMap;

use super::opener::{self, Opener, Piece, Turn};
use super::rows::{self, AROUND, CORNERS, Kind, Look, Marks, Row};
use super::{Component, Event, Key, Tick};
use crate::css::{QUICK_OUT, Transition};
use crate::engine::{Engine, Id, View};
use crate::layer::Host;
use crate::makes;
use crate::place::{Align, Over, Side, Spot};
use crate::popup::{Carry, Opening, Panel};
use crate::scene::{Group, Matrix, Owner, Rect, Scene};
use crate::spring::Tempo;
use crate::surface::luminance;
use crate::text::TypeAhead;

/// `h-12 px-5` of the button, `w-12` of one that shows an icon alone.
const TALL: f64 = 48.0;
const IN: f64 = 20.0;
/// `sideOffset` of the menu; of a submenu, and its `alignOffset`: 8 px clear of the menu's edge, the first rows level.
const OFF: f64 = 8.0;
const SUB_OFF: f64 = 14.0;
const SUB_ALONG: f64 = -6.0;
/// A submenu's way in and out.
const SUB_IN: f64 = 0.15;
const SUB_OUT: f64 = 0.1;
const SUB_SCALE: f64 = 0.97;
/// How long the pointer rests on a row before its submenu opens (`delay`).
const REST: f64 = 0.1;
/// How long it may rest on its way to the open submenu, and how far that way spreads past the submenu's ends.
const LINGER: f64 = 0.3;
const SPREAD: f64 = 8.0;

/// What the user chose: the places of the rows that lead to it, outermost first.
pub type Chosen = Vec<usize>;

/// The pointer on its way from a row to the submenu it opened: as long as it heads there, the rows it crosses do nothing.
#[derive(Clone, Copy, Debug)]
struct Heading {
    from: [f64; 2],
    last: [f64; 2],
    /// Resting on its way until then, it has changed its mind.
    until: f64,
}

/// One open list: the menu itself, or a submenu.
#[derive(Clone, Debug, Default)]
struct Level {
    here: Option<usize>,
    typed: TypeAhead,
    /// The row whose submenu is open.
    open: Option<usize>,
    /// The row the pointer rests on, and when its submenu opens.
    soon: Option<(usize, f64)>,
    heading: Option<Heading>,
}

/// A submenu on the page: open, or on its way out.
#[derive(Clone, Debug)]
struct Sub {
    /// The places of the rows that lead to it.
    path: Chosen,
    /// Its box as laid out, and the point it is scaled about, from its top left.
    at: Rect,
    origin: [f64; 2],
    opacity: Transition,
    scale: Transition,
    open: bool,
    /// It was put on the page on this frame: it sets out on the next.
    fresh: bool,
}

impl Sub {
    fn scaled(&self, now: f64) -> Matrix {
        let k = self.scale.value(now);
        let about = [self.at.x + self.origin[0], self.at.y + self.origin[1]];
        Matrix::about(about, [k, k], [0.0; 2])
    }
}

pub struct GlassMenu {
    pub opener: Opener,
    /// What the button shows, in the middle of it. Empty in a button group, which shows its own.
    pub face: Vec<Piece>,
    pub rows: Vec<Row>,
    pub marks: Marks,
    /// Where it lies against its button; it flips when there is no room.
    pub side: Side,
    pub align: Align,
    /// `sideOffset` and `alignOffset`.
    pub off: f64,
    pub along: f64,
    /// It lies over its control.
    pub over: Option<Over>,
    /// The menu is at least this wide.
    pub wide: f64,
    /// The label leaves and comes back letter by letter (Dropdown Menu with `over`).
    pub spells: bool,
    /// The page's theme (`dark:`).
    pub dark: bool,
    levels: Vec<Level>,
    /// The list the keys go to.
    level: usize,
    subs: BTreeMap<Id, Sub>,
    chosen: Option<Chosen>,
    /// The row the pointer went down on.
    pressed: Option<Chosen>,
    pointer: Option<[f64; 2]>,
    now: f64,
    still: bool,
}

impl GlassMenu {
    /// A menu out of a button whose top left corner is at `at`. `trigger` and `panel`: two ids no other glass has.
    pub fn new(trigger: Id, panel: Id, at: [f64; 2], face: Vec<Piece>, rows: Vec<Row>) -> Self {
        let wide = match face[..] {
            [Piece::Icon(..)] => TALL,
            _ => opener::extent(&face, opener::GAP)[0] + 2.0 * (IN + 1.0),
        };
        let at = Rect::new(at[0], at[1], wide, TALL);
        Self::out_of(Opener::new(trigger, panel, at, Opening::Grow), face, rows)
    }

    /// A menu out of any control: with an empty face, out of a whole button group (`asChild`), whose box is the
    /// opener's `at` and whose item is its `button`.
    pub fn out_of(opener: Opener, face: Vec<Piece>, rows: Vec<Row>) -> Self {
        Self {
            opener,
            face,
            rows,
            marks: Marks::default(),
            side: Side::Bottom,
            align: Align::Start,
            off: OFF,
            along: 0.0,
            over: None,
            wide: 0.0,
            spells: false,
            dark: false,
            levels: vec![Level::default()],
            level: 0,
            subs: BTreeMap::new(),
            chosen: None,
            pressed: None,
            pointer: None,
            now: 0.0,
            still: false,
        }
    }

    /// The item the user has chosen since this was last asked.
    pub fn chosen(&mut self) -> Option<Chosen> {
        self.chosen.take()
    }

    pub fn is_open(&self) -> bool {
        self.opener.is_open()
    }

    /// Opens or shuts it from outside.
    pub fn set_open(&mut self, open: bool) {
        if open && !self.is_open() {
            self.open(None);
        } else if !open {
            self.shut();
        }
    }

    fn size(&self) -> [f64; 2] {
        let [w, h] = rows::size(&self.rows);
        [w.max(self.wide), h]
    }

    /// The places of the rows that lead to the list at this level.
    fn path(&self, level: usize) -> Chosen {
        let levels = &self.levels[..level.min(self.levels.len())];
        levels.iter().filter_map(|l| l.open).collect()
    }

    fn rows_at(&self, level: usize) -> &[Row] {
        find(&self.rows, &self.path(level)).map_or(&[], |(_, rows)| rows)
    }

    /// The list at this level on the page, and the glass it is on.
    fn list_at(&self, level: usize, engine: &Engine) -> Option<(Rect, Id)> {
        if level == 0 {
            let r = self.opener.sheet(engine)?;
            return Some((r.grown(-AROUND), self.opener.panel));
        }
        let id = find(&self.rows, &self.path(level))?.0?;
        Some((self.subs.get(&id)?.at.grown(-AROUND), id))
    }

    /// The open list under this point, the innermost first, and the row there.
    fn hit(&self, engine: &Engine, at: [f64; 2]) -> Option<(usize, Option<usize>)> {
        if !self.is_open() {
            return None;
        }
        (0..self.levels.len()).rev().find_map(|level| {
            let (list, _) = self.list_at(level, engine)?;
            let sheet = list.grown(AROUND);
            sheet.hit(&[0.0; 4], &Matrix::ONE, at).then(|| {
                let how = match level {
                    0 => self.opener.on_list(engine, at),
                    _ => Some(Matrix::ONE),
                };
                let row = how.and_then(|m| {
                    let m = m.then(&Matrix::shift(list.x, list.y));
                    rows::hit(self.rows_at(level), list.w, &m, at)
                });
                (level, row)
            })
        })
    }

    /// `to`: which end the highlight begins at. Nothing is highlighted when a pointer opened it.
    fn open(&mut self, to: Option<i32>) {
        self.opener.turn(true);
        self.levels = vec![Level::default()];
        self.level = 0;
        self.levels[0].here = to.and_then(|way| rows::step(&self.rows, None, way));
    }

    fn shut(&mut self) {
        self.opener.turn(false);
        self.levels = vec![Level::default()];
        self.level = 0;
        for sub in self.subs.values_mut() {
            sub.open = false;
        }
    }

    /// Shuts the submenus past this level.
    fn shut_past(&mut self, level: usize) {
        self.levels.truncate(level + 1);
        if let Some(l) = self.levels.last_mut() {
            (l.open, l.heading) = (None, None);
        }
        for sub in self.subs.values_mut() {
            sub.open &= sub.path.len() <= level;
        }
        self.level = self.level.min(level);
    }

    /// The highlight goes to a row, and the keys with it; the submenu of another one shuts.
    fn highlight(&mut self, level: usize, row: Option<usize>) {
        let Some(l) = self.levels.get(level) else {
            return;
        };
        if row.is_some() && l.open.is_some() && l.open != row {
            self.shut_past(level);
        }
        self.levels[level].here = row;
        self.level = level;
    }

    /// Opens the submenu of a row. `first`: by a key, its first item highlighted.
    fn open_sub(&mut self, level: usize, row: usize, first: bool) {
        self.levels[level].soon = None;
        if self.levels[level].open != Some(row) {
            self.shut_past(level);
            self.levels[level].open = Some(row);
            self.levels.push(Level::default());
        }
        if first {
            self.levels[level + 1].here = rows::step(self.rows_at(level + 1), None, 1);
            self.level = level + 1;
        }
    }

    /// The pointer moves over a row (`hoverItem`). `rested`: it has rested there on its way to a submenu.
    fn hover(&mut self, level: usize, row: usize, at: [f64; 2], rested: bool, engine: &Engine) {
        if self.levels[level].open.is_some_and(|open| open != row) {
            if !rested && self.heads(level, at, engine) {
                return;
            }
            self.shut_past(level);
        }
        self.highlight(level, Some(row));
        let opens = self.rows_at(level)[row].opens();
        self.levels[level].soon = opens.then_some((row, self.now + REST));
    }

    /// Whether the pointer heads for the open submenu: within the triangle from where it left the row to the
    /// submenu's near side, and not going back.
    fn heads(&mut self, level: usize, at: [f64; 2], engine: &Engine) -> bool {
        let Some((list, _)) = self.list_at(level + 1, engine) else {
            return false;
        };
        let (to, now) = (list.grown(AROUND), self.now);
        let Some(h) = &mut self.levels[level].heading else {
            return false;
        };
        let near = if to.x >= h.from[0] { to.x } else { to.right() };
        let (top, bottom) = ([near, to.y - SPREAD], [near, to.bottom() + SPREAD]);
        let side = |e: [f64; 2], t: [f64; 2], n: [f64; 2]| {
            (e[0] - n[0]) * (t[1] - n[1]) - (t[0] - n[0]) * (e[1] - n[1])
        };
        let turns = [
            side(at, h.from, top),
            side(at, top, bottom),
            side(at, bottom, h.from),
        ];
        let inside = !(turns.iter().any(|t| *t < 0.0) && turns.iter().any(|t| *t > 0.0));
        let on = (near - at[0]).abs() <= (near - h.last[0]).abs() + 1.0;
        h.last = at;
        if !(inside && on) {
            self.levels[level].heading = None;
            return false;
        }
        h.until = now + LINGER;
        true
    }

    fn moved(&mut self, at: Option<[f64; 2]>, engine: &mut Engine) {
        let was = self.pointer;
        self.pointer = at;
        self.opener.moved(engine, at);
        let now = at.and_then(|p| self.hit(engine, p));
        let before = was.and_then(|p| self.hit(engine, p));
        // It leaves a row: on its way to the submenu that is open there, or too soon for one to open.
        if let (Some((level, Some(row))), Some(from)) = (before, at.or(was))
            && now != before
        {
            let l = &mut self.levels[level];
            if l.open == Some(row) {
                l.heading = Some(Heading {
                    from,
                    last: from,
                    until: f64::INFINITY,
                });
            } else if l.soon.is_some_and(|s| s.0 == row) {
                l.soon = None;
            }
        }
        let (now_in, was_in) = (now.map(|n| n.0), before.map(|b| b.0));
        if let Some(level) = now_in.filter(|l| *l > 0 && was_in != now_in) {
            self.levels[level - 1].heading = None;
        }
        // (A submenu is inside its menu: only what leaves them all leaves the menu.)
        if let Some(level) = was_in {
            for l in (now_in.map_or(0, |n| n + 1)..=level).rev() {
                if self.levels[l].open.is_none() && self.levels[l].here.is_some() {
                    self.highlight(l, None);
                }
            }
        }
        if let (Some((level, Some(row))), Some(at)) = (now, at) {
            self.hover(level, row, at, false, engine);
        }
    }

    /// Chooses a row, as a click or Enter on it does.
    fn choose(&mut self, level: usize, row: usize, by_key: bool) {
        let Some(r) = self.rows_at(level).get(row).filter(|r| !r.disabled) else {
            return;
        };
        if r.opens() {
            return self.open_sub(level, row, by_key);
        }
        let closes = r.closes.unwrap_or(r.kind == Kind::Item);
        let mut path = self.path(level);
        if let Some(rows) = find_mut(&mut self.rows, &path) {
            turn(rows, row);
        }
        path.push(row);
        self.chosen = Some(path);
        if closes {
            self.shut();
        }
    }

    fn key(&mut self, key: Key, engine: &mut Engine) -> bool {
        self.opener.keyed();
        if !self.is_open() {
            let way = match key {
                Key::Enter | Key::Space | Key::Down => 1,
                Key::Up => -1,
                _ => return false,
            };
            if !self.opener.focused || self.opener.disabled {
                return false;
            }
            self.open(Some(way));
            return true;
        }
        let level = self.level.min(self.levels.len() - 1);
        let here = self.levels[level].here;
        let rows = self.rows_at(level);
        let to = match key {
            Key::Down => rows::step(rows, here, 1),
            Key::Up => rows::step(rows, here, -1),
            Key::Home | Key::PageUp => rows::step(rows, None, 1),
            Key::End | Key::PageDown => rows::step(rows, None, -1),
            Key::Right => {
                if let Some(row) = here.filter(|&r| rows[r].opens()) {
                    self.open_sub(level, row, true);
                }
                return true;
            }
            Key::Left | Key::Escape if level > 0 => {
                let row = self.levels[level - 1].open;
                self.shut_past(level - 1);
                self.highlight(level - 1, row);
                return true;
            }
            Key::Escape | Key::Tab => {
                self.shut();
                return true;
            }
            Key::Enter | Key::Space => {
                if key == Key::Space && self.levels[level].typed.busy(self.now) {
                    if self.types(level, ' ') {
                        return true;
                    }
                    self.levels[level].typed.clear();
                }
                if let Some(row) = here {
                    self.light(level, row, engine);
                    self.choose(level, row, true);
                }
                return true;
            }
            _ => return false,
        };
        self.highlight(level, to);
        true
    }

    /// A choice made by a key lights up around its middle, as the engine lights any that has the focus.
    fn light(&self, level: usize, row: usize, engine: &mut Engine) {
        let Some((list, id)) = self.list_at(level, engine) else {
            return;
        };
        let r = rows::boxes(self.rows_at(level), list.w)[row];
        let [x, y] = r.middle();
        let at = [list.x + x, list.y + y];
        if level == 0 && self.opener.opening != Opening::Grow {
            if let Some((p, _)) = engine.popups.get_mut(&self.opener.trigger) {
                p.pick_at(at);
            }
        } else {
            engine.key_on(id, at, [r.w, r.h], true);
        }
    }

    fn types(&mut self, level: usize, letter: char) -> bool {
        let rows = self.rows_at(level);
        let items: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].is_item()).collect();
        let names: Vec<String> = items.iter().map(|&i| rows[i].label.says.clone()).collect();
        let now = self.now;
        let l = &mut self.levels[level];
        let here = l.here.and_then(|h| items.iter().position(|&i| i == h));
        let Some(to) = l.typed.find(letter, now, here, &names) else {
            return false;
        };
        self.highlight(level, Some(items[to]));
        true
    }

    /// The submenus that are to be on the page, each where its row puts it.
    fn place_subs(&mut self, engine: &mut Engine) {
        for level in 1..self.levels.len() {
            let path = self.path(level);
            let Some((Some(id), inner)) = find(&self.rows, &path) else {
                continue;
            };
            let size = rows::size(inner);
            let Some((list, _)) = self.list_at(level - 1, engine) else {
                continue;
            };
            let boxes = rows::boxes(self.rows_at(level - 1), list.w);
            let Some(row) = path.last().and_then(|&r| boxes.get(r)) else {
                continue;
            };
            let row = Rect::new(list.x + row.x, list.y + row.y, row.w, row.h);
            let least = if self.still { 1.0 } else { SUB_SCALE };
            let sub = self.subs.entry(id).or_insert_with(|| Sub {
                path: Vec::new(),
                at: Rect::default(),
                origin: [0.0; 2],
                opacity: Transition::at(0.0),
                scale: Transition::at(least),
                open: true,
                fresh: true,
            });
            (sub.open, sub.path) = (true, path);
            // (What is scaled is placed by its scaled size, and its distances with it.)
            let k = sub.scale.value(self.now);
            let spot = Spot {
                side: Side::Right,
                align: Align::Start,
                off: SUB_OFF * k,
                along: SUB_ALONG * k,
                over: None,
                by_script: true,
            };
            let shown = [size[0] * k, size[1] * k];
            let (at, side) = spot.place(row, row.h, shown, engine.window, engine.dpr);
            // `--transform-origin`: the row's middle, on the side the submenu comes from.
            let y = (row.y + row.h / 2.0 - at.y).clamp(0.0, size[1]);
            let x = if side == Side::Left { size[0] } else { 0.0 };
            sub.origin = [x, (y + 0.5).floor()];
            sub.at = Rect::new(
                at.x - sub.origin[0] * (1.0 - k),
                at.y - sub.origin[1] * (1.0 - k),
                size[0],
                size[1],
            );
        }
    }

    /// Their way in and out; the glass of each is on the page as long as it is.
    fn step_subs(&mut self, last: f64, engine: &mut Engine) -> bool {
        let (now, still, dark) = (self.now, self.still, self.dark);
        let mut moving = false;
        self.subs.retain(|id, sub| {
            let (to, time) = if sub.open {
                (1.0, SUB_IN)
            } else {
                (0.0, SUB_OUT)
            };
            if std::mem::take(&mut sub.fresh) {
                moving = true;
            } else {
                sub.opacity.turn(to, last, now, time, QUICK_OUT);
                let small = if still { 1.0 } else { SUB_SCALE };
                let to = if sub.open { 1.0 } else { small };
                sub.scale.turn(to, last, now, time, QUICK_OUT);
            }
            let goes = sub.opacity.moving(now) || sub.scale.moving(now);
            moving |= goes;
            if !sub.open && !goes {
                engine.views.remove(id);
                return false;
            }
            let page = if dark { [0.0; 3] } else { [1.0; 3] };
            let v = engine
                .views
                .entry(*id)
                .or_insert_with(|| View::new(makes::sheet(dark)));
            v.host = Some(Host::of(sub.at, [CORNERS; 4], page));
            v.wide = Some(sub.at.w);
            v.visible = true;
            true
        });
        moving
    }

    /// The box of every row of the open lists on the page, by level.
    pub fn boxes(&self, engine: &Engine) -> Vec<(usize, Rect)> {
        (0..self.levels.len())
            .filter_map(|level| Some((level, self.list_at(level, engine)?.0)))
            .flat_map(|(level, list)| {
                let boxes = rows::boxes(self.rows_at(level), list.w).into_iter();
                boxes.map(move |r| (level, Rect::new(list.x + r.x, list.y + r.y, r.w, r.h)))
            })
            .collect()
    }

    /// The highlighted row of each open list.
    pub fn highlighted(&self) -> Vec<Option<usize>> {
        self.levels.iter().map(|l| l.here).collect()
    }

    fn panel(&self) -> (Panel, Rect) {
        let [w, h] = self.size();
        let list = Rect::new(AROUND, AROUND, w - 2.0 * AROUND, h - 2.0 * AROUND);
        let spot = Spot {
            side: self.side,
            align: self.align,
            off: self.off,
            along: self.along,
            over: self.over,
            by_script: false,
        };
        let items = self.rows.len();
        (Panel::new([w, h], CORNERS, list, items, spot), list)
    }
}

/// The rows these places lead to, and the glass of that submenu.
fn find<'a>(rows: &'a [Row], path: &[usize]) -> Option<(Option<Id>, &'a [Row])> {
    let Some((first, rest)) = path.split_first() else {
        return Some((None, rows));
    };
    let Kind::Sub(id, inner) = &rows.get(*first)?.kind else {
        return None;
    };
    if rest.is_empty() {
        Some((Some(*id), inner))
    } else {
        find(inner, rest)
    }
}

fn find_mut<'a>(rows: &'a mut [Row], path: &[usize]) -> Option<&'a mut [Row]> {
    let Some((first, rest)) = path.split_first() else {
        return Some(rows);
    };
    match &mut rows.get_mut(*first)?.kind {
        Kind::Sub(_, inner) => find_mut(inner, rest),
        _ => None,
    }
}

/// A check changes over; a radio comes on and the others of its group go off.
fn turn(rows: &mut [Row], at: usize) {
    match &mut rows[at].kind {
        Kind::Check(on) => *on = !*on,
        Kind::Radio(_) => {
            let same = |r: &Row| matches!(r.kind, Kind::Radio(_) | Kind::Label);
            let first = (0..at).rev().take_while(|&i| same(&rows[i])).last();
            let last = (at..rows.len()).take_while(|&i| same(&rows[i])).last();
            for (i, row) in rows.iter_mut().enumerate() {
                if let Kind::Radio(on) = &mut row.kind
                    && (first.unwrap_or(at)..=last.unwrap_or(at)).contains(&i)
                {
                    *on = i == at;
                }
            }
        }
        _ => {}
    }
}

impl Component for GlassMenu {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        match event {
            Event::Move(at) => self.moved(Some(*at), engine),
            Event::Gone => self.moved(None, engine),
            Event::Down(at) => {
                if let Some((level, row)) = self.hit(engine, *at) {
                    self.pointer = Some(*at);
                    self.opener.pointed(engine, *at);
                    let Some((list, id)) = self.list_at(level, engine) else {
                        return true;
                    };
                    let rows = self.rows_at(level);
                    let row = row.filter(|&r| !rows[r].disabled);
                    let size = row
                        .map(|r| rows::boxes(rows, list.w)[r])
                        .map(|r| [r.w, r.h]);
                    engine.down(id, *at, size);
                    self.pressed = row.map(|r| {
                        let mut path = self.path(level);
                        path.push(r);
                        path
                    });
                } else if self.opener.down(engine, *at) == Turn::Shut {
                    self.shut();
                }
            }
            Event::Up(at) => {
                let pressed = self.pressed.take();
                if self.opener.up(engine, *at) == Turn::Open {
                    self.open(None);
                }
                if let (Some(path), Some((level, Some(row)))) = (pressed, self.hit(engine, *at))
                    && path.len() == level + 1
                    && path.last() == Some(&row)
                {
                    self.choose(level, row, false);
                }
            }
            Event::Key { key, down, .. } => {
                if *down {
                    return self.key(*key, engine);
                }
                engine.blur();
            }
            Event::Text(text) => {
                self.opener.keyed();
                let Some(letter) = text.chars().next().filter(|c| self.is_open() && *c != ' ')
                else {
                    return false;
                };
                self.types(self.level.min(self.levels.len() - 1), letter);
            }
            Event::Wheel(..) => return false,
        }
        true
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let last = std::mem::replace(&mut self.now, tick.now);
        self.still = tick.still;
        for level in 0..self.levels.len() {
            let l = &mut self.levels[level];
            if let Some((row, _)) = l.soon.filter(|s| tick.now >= s.1) {
                self.open_sub(level, row, false);
                break;
            }
            if l.heading.is_some_and(|h| tick.now >= h.until) {
                l.heading = None;
                if let Some(at) = self.pointer
                    && let Some((l, Some(row))) = self.hit(engine, at)
                    && l == level
                {
                    self.hover(level, row, at, true, engine);
                }
                break;
            }
        }
        self.opener.mount(engine);
        let (panel, _) = self.panel();
        self.opener.show(engine, panel);
        self.opener.hover(engine);
        self.place_subs(engine);
        let waits = |l: &Level| l.soon.is_some() || l.heading.is_some_and(|h| h.until.is_finite());
        self.step_subs(last, engine) || self.levels.iter().any(waits)
    }

    fn shape(&mut self, engine: &mut Engine) {
        for (id, sub) in &self.subs {
            if let Some(m) = engine.views.get_mut(id).and_then(|v| v.lens.as_mut()) {
                m.screen = sub.scaled(self.now).map(m.screen);
                m.scale *= sub.scale.value(self.now);
            }
        }
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let k = self.opener.carry(engine);
        let (ink, dark) = (self.opener.ink(engine), self.opener.dark(engine));
        let quick = engine.tempo_of(self.opener.tempo) == Tempo::Quick;
        self.opener.paint(engine, scene, |scene| {
            let at = self.opener.at;
            opener::label(scene, &k, at, &self.face, ink, self.spells, quick);
        });
        let (_, list) = self.panel();
        let look = Look {
            ink,
            dark,
            marks: self.marks,
            counts_lines: self.opener.opening != Opening::Grow,
        };
        self.opener.paint_sheet(engine, scene, list, |scene, at| {
            let l = &self.levels[0];
            rows::paint(scene, &self.rows, at, list.w, look, [l.here, l.open], &k);
        });
        for (id, sub) in &self.subs {
            let Some((_, rows)) = find(&self.rows, &sub.path) else {
                continue;
            };
            let level = self.levels.get(sub.path.len()).filter(|_| sub.open);
            let lit = level.map_or([None; 2], |l| [l.here, l.open]);
            let dark = engine
                .views
                .get(id)
                .and_then(|v| v.lens.as_ref())
                .map_or(self.dark, |m| luminance(m.surface) < 0.5);
            let look = Look {
                ink: opener::ink(dark),
                dark,
                marks: self.marks,
                counts_lines: false,
            };
            let shown = Group {
                opacity: sub.opacity.value(self.now),
                ..Group::default()
            };
            let moved = Group {
                matrix: sub.scaled(self.now),
                ..Group::default()
            };
            scene.within(Owner::Skip, |scene| {
                scene.within(Owner::Host(*id), |scene| {
                    scene.group(shown, |scene| {
                        scene.glass(*id);
                        scene.group(moved, |scene| {
                            let at = [sub.at.x + AROUND, sub.at.y + AROUND];
                            let wide = sub.at.w - 2.0 * AROUND;
                            rows::paint(scene, rows, at, wide, look, lit, &Carry::default());
                        });
                    });
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Words;

    fn words(says: &str) -> Words {
        Words::whole(0, [60.0, 22.5], says)
    }

    fn menu() -> (GlassMenu, Engine) {
        let inner = vec![Row::item(words("Favourites")), Row::item(words("Archive"))];
        let rows = vec![
            Row::item(words("Save")),
            Row::item(words("Share")).disabled(),
            Row::sub(words("Move to"), 9, inner),
            Row::line(),
            Row::item(words("Delete")),
        ];
        let mut engine = Engine::default();
        (engine.dpr, engine.window) = (1.0, [900.0, 600.0]);
        let face = vec![Piece::Icon(0, 1.0)];
        let mut m = GlassMenu::new(1, 2, [100.0, 100.0], face, rows);
        m.opener.focus(true, true);
        (m, engine)
    }

    fn run(m: &mut GlassMenu, e: &mut Engine, from: f64, seconds: f64) -> f64 {
        let frames = (seconds / 0.01).round() as usize;
        for i in 1..=frames {
            e.frame_with(from + i as f64 * 0.01, &mut [m]);
        }
        from + seconds
    }

    fn press(m: &mut GlassMenu, e: &mut Engine, key: Key) {
        for down in [true, false] {
            let shift = false;
            m.event(&Event::Key { key, down, shift }, e);
        }
    }

    #[test]
    fn a_press_opens_it_when_it_is_let_go() {
        let (mut m, mut e) = menu();
        let mut t = run(&mut m, &mut e, 0.0, 0.1);
        let at = [124.0, 124.0];
        m.event(&Event::Move(at), &mut e);
        m.event(&Event::Down(at), &mut e);
        t = run(&mut m, &mut e, t, 0.1);
        assert!(!m.is_open());
        m.event(&Event::Up(at), &mut e);
        assert!(m.is_open() && m.highlighted() == [None]);
        t = run(&mut m, &mut e, t, 2.0);
        let b = m.boxes(&e);
        assert_eq!(b[0].1, Rect::new(106.0, 162.0, 164.0, 40.0));
        // A press on it chooses, and it goes back into its button.
        let row = b[0].1.middle();
        for event in [Event::Move(row), Event::Down(row), Event::Up(row)] {
            m.event(&event, &mut e);
        }
        assert_eq!(m.chosen(), Some(vec![0]));
        assert!(!m.is_open());
        run(&mut m, &mut e, t, 2.0);
        assert!(m.boxes(&e).is_empty());
    }

    #[test]
    fn a_submenu_opens_under_a_resting_pointer_and_by_the_arrow() {
        let (mut m, mut e) = menu();
        let mut t = run(&mut m, &mut e, 0.0, 0.1);
        press(&mut m, &mut e, Key::Down);
        t = run(&mut m, &mut e, t, 0.5);
        let row = m.boxes(&e)[2].1;
        m.event(&Event::Move(row.middle()), &mut e);
        t = run(&mut m, &mut e, t, 0.05);
        assert_eq!(m.highlighted(), [Some(2)]);
        t = run(&mut m, &mut e, t, 0.3);
        assert_eq!(m.highlighted(), [Some(2), None]);
        // On its way to the submenu it may cross another row.
        let to = m.boxes(&e).last().expect("a submenu").1;
        m.event(
            &Event::Move([row.right() - 2.0, row.bottom() - 1.0]),
            &mut e,
        );
        m.event(
            &Event::Move([row.right() + 1.0, row.bottom() + 1.0]),
            &mut e,
        );
        assert_eq!(m.highlighted().len(), 2);
        m.event(&Event::Move(to.middle()), &mut e);
        assert_eq!(m.highlighted(), [Some(2), Some(1)]);
        press(&mut m, &mut e, Key::Left);
        assert_eq!(m.highlighted(), [Some(2)]);
        press(&mut m, &mut e, Key::Right);
        assert_eq!(m.highlighted(), [Some(2), Some(0)]);
        t = run(&mut m, &mut e, t, 0.3);
        press(&mut m, &mut e, Key::Enter);
        assert_eq!(m.chosen(), Some(vec![2, 0]));
        run(&mut m, &mut e, t, 1.0);
        assert!(!m.is_open() && !e.views.contains_key(&9));
    }

    #[test]
    fn letters_find_rows_and_disabled_ones_do_nothing() {
        let (mut m, mut e) = menu();
        let t = run(&mut m, &mut e, 0.0, 0.1);
        press(&mut m, &mut e, Key::Enter);
        run(&mut m, &mut e, t, 0.5);
        assert_eq!(m.highlighted(), [Some(0)]);
        m.event(&Event::Text("s".into()), &mut e);
        assert_eq!(m.highlighted(), [Some(1)]);
        press(&mut m, &mut e, Key::Enter);
        assert!(m.is_open() && m.chosen().is_none());
        m.event(&Event::Text("d".into()), &mut e);
        press(&mut m, &mut e, Key::Escape);
        assert!(!m.is_open());
    }

    #[test]
    fn a_radio_turns_the_others_of_its_group_off() {
        let mut rows = vec![
            Row::label(words("Sort by")),
            Row::radio(words("Date"), true),
            Row::radio(words("Size"), false),
            Row::line(),
            Row::radio(words("Other"), true),
            Row::check(words("Grid"), false),
        ];
        turn(&mut rows, 2);
        turn(&mut rows, 5);
        let on: Vec<bool> = rows
            .iter()
            .map(|r| matches!(r.kind, Kind::Radio(true) | Kind::Check(true)))
            .collect();
        assert_eq!(on, [false, false, true, false, true, true]);
    }
}
