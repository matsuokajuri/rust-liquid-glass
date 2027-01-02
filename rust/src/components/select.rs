//! A field that opens into its list: the list hangs out of it like a drop, lets go and lands, and its options arrive
//! one after the other. With a search field at the top of the list, if asked. Ported from `glass-select.tsx`; what the
//! pointer and the keys do is UI SDK's select.
// MIT, https://github.com/bilalgursen/liquid-glass

use super::field::{Field, Write};
use super::opener::{self, DISABLED, ICON, Opener, Turn};
use super::rows::{AROUND, CORNERS, LABEL_ALPHA, ROW, ROW_CORNERS, ROW_IN, arriving, ink_at};
use super::{Component, Event, Key, Tick};
use crate::engine::{Engine, Id};
use crate::place::{Align, Side, Spot};
use crate::popup::{Carry, Opening, Panel};
use crate::scene::{Group, Item, PictureId, Rect, Scene, Words, with_alpha};
use crate::text::{TypeAhead, found};
use crate::view::Rgb;

/// `w-64`, `gap-2` between the label and the field, `h-12 pl-5 pr-4` and a border of 1 px.
const WIDE: f64 = 256.0;
const UNDER_LABEL: f64 = 8.0;
const TALL: f64 = 48.0;
const START: f64 = 21.0;
const END: f64 = 17.0;
/// `sideOffset`.
const OFF: f64 = 12.0;
/// `max-h-72 rounded-[18px]`.
const MOST: f64 = 288.0;
const LIST_CORNERS: f64 = 18.0;
/// A group's name: `pt-2 pb-1`.
const NAME_OVER: f64 = 8.0;
const NAME_UNDER: f64 = 4.0;
/// The search field's row: `h-10 gap-2.5`, and its line, `h-px mb-1.5`.
const FIND: f64 = 47.0;
const FIND_GAP: f64 = 10.0;
/// What steps back: icons, the placeholder, letters that do not match.
const FAINT: f64 = 0.6;
/// "No results": `py-6`.
const NONE_IN: f64 = 24.0;
/// `gap-3` between an option and its check.
const CHECK_GAP: f64 = 12.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// 15 px medium. With a search, one picture for each character, so that those that match can stand out.
    pub label: Words,
    /// The same in semibold: how the chosen one is written in the list.
    pub bold: Words,
    /// The name of its group, 12 px medium. Options of one group lie next to each other.
    pub group: Option<Words>,
    pub disabled: bool,
}

/// A search field at the top of the list.
#[derive(Clone)]
pub struct Find {
    /// 15 px medium.
    pub field: Field,
    /// 15 px normal.
    pub placeholder: Words,
    /// "No results", 14 px.
    pub none: Words,
    /// The magnifying glass, and the check of the chosen option (stroke 2.4). Both 16 px.
    pub glass: PictureId,
    pub check: PictureId,
}

impl Find {
    pub fn new(
        write: Write,
        placeholder: Words,
        none: Words,
        glass: PictureId,
        check: PictureId,
    ) -> Self {
        Self {
            field: Field::new(write),
            placeholder,
            none,
            glass,
            check,
        }
    }
}

/// One line of the list: a group's name or an option, and where it lies.
#[derive(Clone, Copy, Debug)]
struct Line {
    of: usize,
    name: bool,
    at: Rect,
}

pub struct GlassSelect {
    pub opener: Opener,
    /// 14 px medium, over the field.
    pub label: Words,
    pub placeholder: Words,
    pub chevron: PictureId,
    pub choices: Vec<Choice>,
    pub find: Option<Find>,
    /// The page's theme (`dark:`).
    pub dark: bool,
    /// How wide a scroll bar is that takes room of its own (Windows: 15). 0 where bars lie over the page.
    pub bar: f64,
    value: Option<usize>,
    chosen: Option<usize>,
    here: Option<usize>,
    scroll: f64,
    typed: TypeAhead,
    pressed: Option<usize>,
    last: Option<[f64; 2]>,
    now: f64,
}

impl GlassSelect {
    /// A field, its label's top left corner at `at`. `trigger` and `panel`: two ids no other glass has.
    pub fn new(
        trigger: Id,
        panel: Id,
        at: [f64; 2],
        label: Words,
        placeholder: Words,
        chevron: PictureId,
        choices: Vec<Choice>,
    ) -> Self {
        let y = at[1] + label.size[1] + UNDER_LABEL;
        let host = Rect::new(at[0], y, WIDE, TALL);
        let mut opener = Opener::new(trigger, panel, host, Opening::Stretch);
        opener.down = y - at[1];
        opener.stays = true;
        Self {
            opener,
            label,
            placeholder,
            chevron,
            choices,
            find: None,
            dark: false,
            bar: 0.0,
            value: None,
            chosen: None,
            here: None,
            scroll: 0.0,
            typed: TypeAhead::default(),
            pressed: None,
            last: None,
            now: 0.0,
        }
    }

    #[must_use]
    pub fn with_search(mut self, find: Find) -> Self {
        self.find = Some(find);
        self
    }

    pub fn value(&self) -> Option<usize> {
        self.value
    }

    pub fn set_value(&mut self, value: Option<usize>) {
        self.value = value.filter(|v| *v < self.choices.len());
    }

    /// The option the user has chosen since this was last asked.
    pub fn chosen(&mut self) -> Option<usize> {
        self.chosen.take()
    }

    pub fn is_open(&self) -> bool {
        self.opener.is_open()
    }

    pub fn highlighted(&self) -> Option<usize> {
        self.here
    }

    /// Opens or shuts it from outside.
    pub fn set_open(&mut self, open: bool) {
        if open {
            self.open(None);
        } else {
            self.shut();
        }
    }

    fn query(&self) -> &str {
        self.find.as_ref().map_or("", |f| f.field.text())
    }

    /// The options that are in the list: those whose label, or whose group's name, has what was typed in it.
    pub fn shown(&self) -> Vec<usize> {
        let query = self.query();
        let has = |w: &Words| found(&w.says, query).is_some();
        (0..self.choices.len())
            .filter(|&i| {
                let c = &self.choices[i];
                query.trim().is_empty() || has(&c.label) || c.group.as_ref().is_some_and(has)
            })
            .collect()
    }

    /// The lines of the list, from its top; and how tall they are together.
    fn lines(&self) -> (Vec<Line>, f64) {
        let wide = self.width() - 2.0 * AROUND;
        let (mut all, mut y) = (Vec::new(), 0.0);
        let mut last: Option<usize> = None;
        for i in self.shown() {
            let name = |i: usize| self.choices[i].group.as_ref().map(|g| &g.says);
            let begins = last.is_none_or(|l| name(l) != name(i));
            if let Some(g) = self.choices[i].group.as_ref().filter(|_| begins) {
                let tall = NAME_OVER + g.size[1] + NAME_UNDER;
                let at = Rect::new(0.0, y, wide, tall);
                all.push(Line {
                    of: i,
                    name: true,
                    at,
                });
                y += tall;
            }
            let at = Rect::new(0.0, y, wide, ROW);
            all.push(Line {
                of: i,
                name: false,
                at,
            });
            y += ROW;
            last = Some(i);
        }
        if y > MOST {
            for l in &mut all {
                l.at.w -= self.bar;
            }
        }
        (all, y)
    }

    /// (`matchWidth`: the field's `offsetWidth`.)
    fn width(&self) -> f64 {
        (self.opener.at.w + 0.5).floor()
    }

    /// The list's box in the surface.
    fn list(&self, tall: f64) -> Rect {
        let over = if self.find.is_some() { FIND } else { 0.0 };
        let wide = self.width() - 2.0 * AROUND;
        Rect::new(AROUND, AROUND + over, wide, tall.min(MOST))
    }

    /// The surface, and the box of what rides along with its glass.
    fn panel(&self) -> (Panel, Rect) {
        let (lines, tall) = self.lines();
        let list = self.list(tall);
        let mut inner = list.bottom() - AROUND;
        if let Some(find) = self.find.as_ref().filter(|_| lines.is_empty()) {
            inner += find.none.size[1] + 2.0 * NONE_IN;
        }
        let spot = Spot {
            side: Side::Bottom,
            align: Align::Start,
            off: OFF,
            along: 0.0,
            over: None,
            by_script: false,
        };
        let size = [self.width(), inner + 2.0 * AROUND];
        let all = Rect::new(AROUND, AROUND, list.w, inner);
        // (All that arrives: the field, the names and the options.)
        let items = lines.len() + usize::from(self.find.is_some());
        (Panel::new(size, CORNERS, all, items, spot), all)
    }

    /// `to`: which end the highlight begins at; else at the chosen one, or the first there is.
    fn open(&mut self, to: Option<i32>) {
        self.opener.turn(true);
        self.typed.clear();
        self.scroll = 0.0;
        let chosen = self.value.filter(|&v| !self.choices[v].disabled);
        self.here = match to {
            Some(way) => self.step_from(None, way),
            None => chosen.or_else(|| self.step_from(None, 1)),
        };
        self.follow();
    }

    fn shut(&mut self) {
        self.opener.turn(false);
        // (A text field shows that it has the keyboard, however it came by it, and so does what gets it from one.)
        self.opener.ring |= self.find.is_some();
        (self.here, self.pressed) = (None, None);
    }

    /// The option `way` leads to from `from`, round and round; those that are disabled are passed over.
    fn step_from(&self, from: Option<usize>, way: i32) -> Option<usize> {
        let mut all = self.shown();
        all.retain(|&i| !self.choices[i].disabled);
        let n = all.len();
        if n == 0 {
            return None;
        }
        let now = from.and_then(|f| all.iter().position(|&i| i == f));
        Some(match now {
            Some(k) if way > 0 => all[(k + 1) % n],
            Some(k) => all[(k + n - 1) % n],
            None if way > 0 => all[0],
            None => all[n - 1],
        })
    }

    /// The highlighted option is scrolled into view, by its nearer edge.
    fn follow(&mut self) {
        let (lines, tall) = self.lines();
        let seen = tall.min(MOST);
        if let Some(l) = lines.iter().find(|l| !l.name && Some(l.of) == self.here) {
            if l.at.y < self.scroll {
                self.scroll = l.at.y;
            } else if l.at.bottom() > self.scroll + seen {
                self.scroll = l.at.bottom() - seen;
            }
        }
        self.scroll = self.scroll.clamp(0.0, tall - seen);
    }

    fn highlight(&mut self, to: Option<usize>) {
        if to.is_some() {
            self.here = to;
            self.follow();
        }
    }

    fn choose(&mut self, i: usize) {
        if self.choices.get(i).is_some_and(|c| !c.disabled) {
            self.value = Some(i);
            self.chosen = Some(i);
            self.shut();
        }
    }

    /// The box of each option on the page, and the option.
    pub fn boxes(&self, engine: &Engine) -> Vec<(usize, Rect)> {
        let Some(sheet) = self.opener.sheet(engine) else {
            return Vec::new();
        };
        let (lines, tall) = self.lines();
        let list = self.list(tall);
        let (x, y) = (sheet.x + list.x, sheet.y + list.y - self.scroll);
        lines
            .iter()
            .filter(|l| !l.name)
            .map(|l| (l.of, Rect::new(x + l.at.x, y + l.at.y, l.at.w, l.at.h)))
            .collect()
    }

    fn hit(&self, engine: &Engine, at: [f64; 2]) -> Option<usize> {
        let sheet = self
            .opener
            .sheet(engine)
            .filter(|_| self.opener.on_sheet(engine, at))?;
        let list = self.list(self.lines().1);
        let seen = Rect::new(sheet.x + list.x, sheet.y + list.y, list.w, list.h);
        let m = self.opener.on_list(engine, at)?;
        let all = self.boxes(engine);
        let (i, _) = all
            .iter()
            .rfind(|(_, r)| r.hit(&[ROW_CORNERS; 4], &m, at))?;
        (seen.hit(&[LIST_CORNERS; 4], &m, at) && !self.choices[*i].disabled).then_some(*i)
    }

    /// Enter and Space light the surface around the option they choose.
    fn light(&self, engine: &mut Engine) {
        let all = self.boxes(engine);
        if let Some((_, r)) = all.iter().find(|(i, _)| Some(*i) == self.here)
            && let Some((p, _)) = engine.popups.get_mut(&self.opener.trigger)
        {
            p.pick_at(r.middle());
        }
    }

    fn key(&mut self, key: Key, engine: &mut Engine) -> bool {
        self.opener.keyed();
        if !self.is_open() {
            if !self.opener.focused || self.opener.disabled {
                return false;
            }
            match key {
                Key::Space if self.typed.busy(self.now) => return self.types(' '),
                Key::Enter | Key::Space | Key::Up | Key::Down => self.open(None),
                Key::Home => self.open(Some(1)),
                Key::End => self.open(Some(-1)),
                _ => return false,
            }
            return true;
        }
        let searches = self.find.is_some();
        let to = match key {
            Key::Down => self.step_from(self.here, 1),
            Key::Up => self.step_from(self.here, -1),
            Key::PageUp => self.step_from(None, 1),
            Key::PageDown => self.step_from(None, -1),
            Key::Home if !searches => self.step_from(None, 1),
            Key::End if !searches => self.step_from(None, -1),
            Key::Escape | Key::Tab => {
                self.shut();
                return true;
            }
            Key::Space if searches => return false,
            Key::Enter | Key::Space => {
                if key == Key::Space && self.typed.busy(self.now) {
                    if self.types(' ') {
                        return true;
                    }
                    self.typed.clear();
                }
                if let Some(i) = self.here {
                    // (In a field a key is a letter, not a press.)
                    if !searches {
                        self.light(engine);
                    }
                    self.choose(i);
                }
                return true;
            }
            _ => {
                let now = self.now;
                let changed = self.find.as_mut().is_some_and(|f| f.field.key(key, now));
                if changed {
                    self.searched();
                }
                return searches;
            }
        };
        self.highlight(to);
        true
    }

    /// What is typed has changed: the first option that matches is highlighted.
    fn searched(&mut self) {
        self.scroll = 0.0;
        self.here = self.step_from(None, 1);
        self.follow();
    }

    /// A letter on the closed field chooses at once; in the open list it moves the highlight.
    fn types(&mut self, letter: char) -> bool {
        let mut all = self.shown();
        all.retain(|&i| !self.choices[i].disabled);
        let names: Vec<String> = all
            .iter()
            .map(|&i| self.choices[i].label.says.clone())
            .collect();
        let open = self.is_open();
        let from = if open { self.here } else { self.value };
        let from = from.and_then(|f| all.iter().position(|&i| i == f));
        let Some(to) = self.typed.find(letter, self.now, from, &names) else {
            return false;
        };
        if open {
            self.highlight(Some(all[to]));
        } else {
            self.value = Some(all[to]);
            self.chosen = Some(all[to]);
        }
        true
    }

    fn text(&mut self, text: &str) -> bool {
        self.opener.keyed();
        let now = self.now;
        if self.is_open()
            && let Some(find) = &mut self.find
        {
            if find.field.insert(text, now) {
                self.searched();
            }
            return true;
        }
        let Some(letter) = text.chars().next().filter(|c| *c != ' ') else {
            return false;
        };
        (self.is_open() || self.opener.focused && !self.opener.disabled) && self.types(letter)
    }

    fn paint_line(&self, scene: &mut Scene, l: &Line, b: Rect, ink: Rgb) {
        let choice = &self.choices[l.of];
        if l.name {
            if let Some(g) = &choice.group {
                g.paint([b.x + ROW_IN, b.y + NAME_OVER], with_alpha(ink, 1.0), scene);
            }
            return;
        }
        if self.here == Some(l.of) {
            // (`bg-black/8`, or on a dark page `bg-white/12`, whatever the glass.)
            let (c, a) = if self.dark { (1.0, 0.12) } else { (0.0, 0.08) };
            scene.fill(b, ROW_CORNERS, [c, c, c, a]);
        }
        let chosen = self.value == Some(l.of);
        let words = if chosen { &choice.bold } else { &choice.label };
        let at = [b.x + ROW_IN, b.y + (b.h - words.size[1]) / 2.0];
        let hit = self
            .find
            .as_ref()
            .and_then(|_| found(&words.says, self.query()))
            .filter(|_| words.letters.len() == words.says.chars().count());
        let plain = with_alpha(ink, 1.0);
        let Some(find) = &self.find else {
            return words.paint(at, plain, scene);
        };
        let check = b.right() - ROW_IN - ICON;
        let room = check - CHECK_GAP - at[0];
        for (i, (picture, r)) in words.letters.iter().enumerate() {
            // (`truncate`: a label too long for its line is cut off.)
            if chosen && r.right() > room {
                break;
            }
            let steps_back = hit.is_some_and(|(from, to)| i < from || i >= to);
            let color = with_alpha(ink, if steps_back { FAINT } else { 1.0 });
            let r = Rect::new(at[0] + r.x, at[1] + r.y, r.w, r.h);
            scene.items.push(Item::Ink(*picture, r, color));
        }
        if chosen {
            let y = b.y + (b.h - ICON) / 2.0;
            ink_at(scene, find.check, [check, y], plain);
        }
    }

    fn paint_find(&self, scene: &mut Scene, find: &Find, at: [f64; 2], ink: Rgb) {
        let wide = self.width() - 2.0 * AROUND;
        let y = at[1] + (ROW - ICON) / 2.0;
        ink_at(
            scene,
            find.glass,
            [at[0] + ROW_IN, y],
            with_alpha(ink, FAINT),
        );
        let x = at[0] + ROW_IN + ICON + FIND_GAP;
        let line = Rect::new(x, at[1], at[0] + wide - ROW_IN - x, ROW);
        if find.field.is_empty() {
            let y = at[1] + (ROW - find.placeholder.size[1]) / 2.0;
            find.placeholder
                .paint([x, y], with_alpha(ink, FAINT), scene);
        }
        let open = self.is_open();
        find.field
            .paint(scene, line, with_alpha(ink, 1.0), self.now, open);
        let under = Rect::new(at[0] + ROW_IN, at[1] + ROW, wide - 2.0 * ROW_IN, 1.0);
        scene.fill(under, 0.0, with_alpha(ink, 0.1));
    }

    fn paint_list(&self, scene: &mut Scene, at: [f64; 2], k: &Carry, ink: Rgb) {
        let first = usize::from(self.find.is_some());
        let (lines, tall) = self.lines();
        let mut y = at[1];
        if let Some(find) = &self.find {
            arriving(scene, k, 0, 1.0, |scene| {
                self.paint_find(scene, find, at, ink);
            });
            y += FIND;
        }
        let wide = self.width() - 2.0 * AROUND;
        let seen = Rect::new(at[0], y, wide, tall.min(MOST));
        let window = Group {
            clip: Some((seen, [LIST_CORNERS.min(seen.h / 2.0); 4])),
            ..Group::default()
        };
        scene.group(window, |scene| {
            for l in &lines {
                let b = Rect::new(at[0] + l.at.x, y + l.at.y - self.scroll, l.at.w, l.at.h);
                if b.bottom() < seen.y - 8.0 || b.y > seen.bottom() {
                    continue;
                }
                let base = match (l.name, self.choices[l.of].disabled) {
                    (true, _) => LABEL_ALPHA,
                    (_, true) => DISABLED,
                    _ => 1.0,
                };
                arriving(scene, k, l.of + first, base, |scene| {
                    self.paint_line(scene, l, b, ink);
                });
            }
        });
        if let Some(find) = self.find.as_ref().filter(|_| lines.is_empty()) {
            let x = at[0] + (wide - find.none.size[0]) / 2.0;
            let faint = Group {
                opacity: FAINT,
                ..Group::default()
            };
            scene.group(faint, |scene| {
                find.none
                    .paint([x, y + NONE_IN], with_alpha(ink, 1.0), scene);
            });
        }
    }
}

impl Component for GlassSelect {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        match event {
            Event::Move(at) => {
                self.opener.moved(engine, Some(*at));
                if let Some(i) = self.hit(engine, *at).filter(|_| self.last != Some(*at)) {
                    self.here = Some(i);
                }
                self.last = Some(*at);
            }
            Event::Gone => {
                self.opener.moved(engine, None);
                self.last = None;
            }
            Event::Down(at) => {
                if self.opener.on_sheet(engine, *at) {
                    self.opener.pointed(engine, *at);
                    self.pressed = self.hit(engine, *at);
                    let wide = self.width() - 2.0 * AROUND;
                    engine.down(self.opener.panel, *at, self.pressed.map(|_| [wide, ROW]));
                } else if self.opener.down(engine, *at) == Turn::Shut {
                    self.shut();
                    self.opener.ring &= self.opener.on_control(engine, *at);
                }
            }
            Event::Up(at) => {
                let pressed = self.pressed.take();
                if self.opener.up(engine, *at) == Turn::Open {
                    self.open(None);
                }
                if let Some(i) = pressed.filter(|_| self.hit(engine, *at) == pressed) {
                    self.choose(i);
                }
            }
            Event::Key { key, down, .. } => {
                if *down {
                    return self.key(*key, engine);
                }
                engine.blur();
            }
            Event::Text(text) => return self.text(text),
            Event::Wheel(at, by) => {
                if !self.opener.on_sheet(engine, *at) {
                    return false;
                }
                let tall = self.lines().1;
                self.scroll = (self.scroll + by[1]).clamp(0.0, (tall - MOST).max(0.0));
            }
        }
        true
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.now = tick.now;
        self.opener.mount(engine);
        let (panel, _) = self.panel();
        self.opener.show(engine, panel);
        self.opener.hover(engine);
        // (What was typed is forgotten once the list is gone.)
        let gone = !self.is_open() && self.opener.sheet(engine).is_none();
        if let Some(find) = self.find.as_mut().filter(|f| gone && !f.field.is_empty()) {
            find.field.set("");
        }
        false
    }

    fn waits(&self) -> bool {
        // (The caret blinks.)
        self.find.is_some() && self.is_open()
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let k = self.opener.carry(engine);
        let ink = self.opener.ink(engine);
        let at = self.opener.at;
        let on_page = with_alpha(opener::ink(self.dark), 1.0);
        let over = at.y - UNDER_LABEL - self.label.size[1];
        self.label.paint([at.x, over], on_page, scene);
        self.opener.paint(engine, scene, |scene| {
            let words = self
                .value
                .map_or(&self.placeholder, |v| &self.choices[v].label);
            let y = at.y + at.h / 2.0;
            let [w, h] = words.size;
            let text = Rect::new(at.x + START, y - h / 2.0, w, h);
            let plain = with_alpha(ink, 1.0);
            opener::sway(scene, &k, text, |scene| {
                words.paint([text.x, text.y], plain, scene);
            });
            let x = at.right() - END - ICON;
            let arrow = Rect::new(x, y - ICON / 2.0, ICON, ICON);
            opener::sway(scene, &k, arrow, |scene| {
                ink_at(
                    scene,
                    self.chevron,
                    [arrow.x, arrow.y],
                    with_alpha(ink, if k.still { 1.0 } else { FAINT }),
                );
            });
        });
        let (_, list) = self.panel();
        self.opener.paint_sheet(engine, scene, list, |scene, at| {
            self.paint_list(scene, at, &k, ink);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::field::tests::even;

    fn select(search: bool) -> (GlassSelect, Engine) {
        let write = even();
        let of = |says: &str, group: &str, disabled: bool| Choice {
            label: write(says),
            bold: write(says),
            group: (!group.is_empty()).then(|| Words::whole(0, [40.0, 16.0], group)),
            disabled,
        };
        let choices = vec![
            of("Izmir", "T\u{fc}rkiye", false),
            of("Ankara", "T\u{fc}rkiye", false),
            of("Konya", "T\u{fc}rkiye", true),
            of("Cairo", "Misr", false),
            of("Aswan", "Misr", false),
            of("Luxor", "Misr", false),
            of("Tanta", "Misr", false),
            of("Giza", "Misr", false),
        ];
        let label = Words::whole(0, [50.0, 20.0], "City");
        let mut s = GlassSelect::new(1, 2, [100.0, 50.0], label, write("Pick"), 0, choices);
        if search {
            s = s.with_search(Find::new(even(), write("Search"), write("None"), 0, 0));
        }
        s.opener.focus(true, true);
        let mut engine = Engine::default();
        (engine.dpr, engine.window) = (1.0, [900.0, 700.0]);
        (s, engine)
    }

    fn press(s: &mut GlassSelect, e: &mut Engine, key: Key) {
        for down in [true, false] {
            let shift = false;
            s.event(&Event::Key { key, down, shift }, e);
        }
    }

    #[test]
    fn keys_pass_over_disabled_options_and_scroll_the_list() {
        let (mut s, mut e) = select(false);
        e.frame_with(0.0, &mut [&mut s]);
        press(&mut s, &mut e, Key::Down);
        assert_eq!(s.highlighted(), Some(0));
        e.frame_with(0.01, &mut [&mut s]);
        press(&mut s, &mut e, Key::Down);
        press(&mut s, &mut e, Key::Down);
        assert_eq!((s.highlighted(), s.scroll), (Some(3), 0.0));
        press(&mut s, &mut e, Key::End);
        // 8 options and 2 names are 376 px, of which 288 show.
        assert_eq!((s.highlighted(), s.scroll), (Some(7), 88.0));
        press(&mut s, &mut e, Key::Down);
        assert_eq!((s.highlighted(), s.scroll), (Some(0), 28.0));
        s.event(&Event::Text("a".into()), &mut e);
        assert_eq!(s.highlighted(), Some(1));
        press(&mut s, &mut e, Key::Enter);
        assert_eq!(
            (s.chosen(), s.value(), s.is_open()),
            (Some(1), Some(1), false)
        );
        // On the closed field a letter chooses at once.
        s.typed.clear();
        s.event(&Event::Text("g".into()), &mut e);
        assert_eq!((s.value(), s.is_open()), (Some(7), false));
    }

    #[test]
    fn a_search_finds_labels_and_groups() {
        let (mut s, mut e) = select(true);
        e.frame_with(0.0, &mut [&mut s]);
        press(&mut s, &mut e, Key::Enter);
        e.frame_with(0.01, &mut [&mut s]);
        let [_, tall] = [0.0, s.panel().0.at.h];
        assert_eq!(tall, 12.0 + 47.0 + 288.0);
        s.event(&Event::Text("turk".into()), &mut e);
        assert_eq!((s.shown(), s.highlighted()), (vec![0, 1, 2], Some(0)));
        press(&mut s, &mut e, Key::Backspace);
        press(&mut s, &mut e, Key::Backspace);
        s.event(&Event::Text("x".into()), &mut e);
        assert_eq!((s.shown(), s.highlighted()), (vec![], None));
        assert_eq!(s.panel().0.at.h, 12.0 + 47.0 + 48.0 + 22.5);
        press(&mut s, &mut e, Key::Enter);
        assert!(s.is_open());
        press(&mut s, &mut e, Key::Escape);
        for i in 0..200 {
            e.frame_with(0.02 + f64::from(i) * 0.01, &mut [&mut s]);
        }
        assert!(!s.is_open() && s.query().is_empty());
    }
}
