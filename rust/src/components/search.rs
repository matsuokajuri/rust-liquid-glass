//! `GlassSearch` (glass-search.tsx): a search field that looks in several layers at once and opens into its results,
//! one body of glass throughout. Waited on while it is empty, its layers bud off its end as droplets; typed in, it
//! takes them back and grows down into the list. What the arrows, Enter and the pointer do in the list is UI SDK's
//! Command.
// MIT, https://github.com/bilalgursen/liquid-glass

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, VecDeque};

use super::field::{Field, Write};
use super::opener::{DISABLED, FOCUS, INK, WHITE};
use super::{Component, Event, Key, Tick};
use crate::css::{EASE_OUT, Ease, QUICK_OUT, SOFT_OUT, Transition, laid};
use crate::engine::{Engine, Id, View};
use crate::layer::{Bud, Drops, Host, Make, Optics, fixed};
use crate::scene::{
    Group, Item, Matrix, Owner, Paint, PictureId, Rect, Rgba, Scene, Words, with_alpha,
};
use crate::spring::{Spring, Tempo, Tune, unit};
use crate::surface::Surface;
use crate::text::bare;
use crate::view::{Rgb, Tuning};

/// The field is 48 px tall and so are its droplets. The glass draws four of them at most.
const HEIGHT: f64 = 48.0;
const DROPLETS: usize = 4;
/// `SEARCH`: the gap between droplets, and what the field keeps of itself when they are out.
const APART: f64 = 8.0;
const BODY_MIN: f64 = 120.0;
/// A spring as the original writes them: mass, stiffness, damping.
type Weight = [f64; 3];
const OPENING: Weight = [7.0, 586.0, 132.0];
const CLOSING: Weight = [4.0, 307.0, 132.0];
/// It opens this much later when its droplets were out.
const MELT: f64 = 0.091;
/// The room of the text follows the field's end over these times.
const ROW: f64 = 0.5;
const ROW_BACK: f64 = 0.248;
/// How far out a droplet is when its icon begins to show and when it is all there; its size and blur on the way.
const ICON_FROM: f64 = 0.7;
const ICON_TO: f64 = 0.99;
const ICON_SCALE: f64 = 0.4;
const ICON_BLUR: f64 = 7.0;
/// A placeholder too long for the field flows: px a second, and px between its two copies. It fades out over 14 px.
const FLOW_SPEED: f64 = 44.0;
const FLOW_GAP: f64 = 40.0;
const FLOW_FADE: f64 = 14.0;
/// `arrive`.
const ARRIVE: f64 = 0.149;
const ARRIVE_SCALE: f64 = 1.1;
const ARRIVE_BLUR: f64 = 4.0;
const ARRIVE_EASE: Ease = Ease(0.2, 0.9, 0.3, 1.12);
const ARRIVE_STILL: f64 = 0.15;
/// `SEARCH_QUICK`.
mod quick {
    pub const OPENING: super::Weight = [1.0, 545.0, 47.0];
    pub const CLOSING: super::Weight = [1.0, 841.0, 58.0];
    pub const ROW: f64 = 0.25;
    pub const ROW_BACK: f64 = 0.2;
}

/// The field's border: what is in it is laid out inside.
const EDGE: f64 = 1.0;
/// The row: `pl-4 gap-2.5`, `paddingRight: 14`; the magnifying glass, `size-[18px]`, and the top result's icon,
/// `size-5` in a `size-6` box.
const IN: f64 = 16.0;
const GAP: f64 = 10.0;
const END: f64 = 14.0;
const LENS: f64 = 18.0;
const TOP: f64 = 24.0;
const ICON: f64 = 20.0;
const FAINT: f64 = 0.6;
const HALF: f64 = 0.5;
/// What completes the text lies on a wash as tall as its line.
const WASH: f64 = 24.0;
const WASH_CORNERS: f64 = 5.0;
/// Text longer than this is not completed.
const COMPLETES: usize = 32;
/// The line under the field: `mx-4 h-px`, which fades in 200 ms.
const LINE_IN: f64 = 16.0;
const LINE_FADE: f64 = 0.2;
/// A chip: `h-7 gap-1.5 pl-2 pr-2.5`, its icon `size-3.5`; the row of them: `gap-1.5 px-3 pt-2.5`.
const CHIP: f64 = 28.0;
const CHIP_IN: f64 = 8.0;
const CHIP_END: f64 = 10.0;
const CHIP_GAP: f64 = 6.0;
const CHIP_ICON: f64 = 14.0;
const CHIPS_IN: f64 = 12.0;
const CHIPS_TOP: f64 = 10.0;
/// The list: `max-h-[min(20rem,60vh)] p-1.5`; a result: `min-h-11 gap-3 px-2.5 py-1.5 rounded-2xl`, its icon in a
/// `size-7` box, and `pr-1` after its layer's name.
const MOST: f64 = 320.0;
const MOST_OF: f64 = 0.6;
const AROUND: f64 = 6.0;
const LEAST: f64 = 44.0;
const ROW_IN: f64 = 10.0;
const ROW_TOP: f64 = 6.0;
const ROW_GAP: f64 = 12.0;
const ROW_CORNERS: f64 = 16.0;
const BOX: f64 = 28.0;
const ASIDE_END: f64 = 4.0;
/// Nothing found: `py-6`.
const NONE_IN: f64 = 24.0;

/// A result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchItem {
    /// Tells it apart in its layer.
    pub value: String,
    /// 15 px medium on a line of 20. What typing is matched against.
    pub label: Words,
    /// A second, quieter line: 12 px on a line of 16.
    pub description: Option<Words>,
    /// Else its layer's.
    pub icon: Option<PictureId>,
    /// More words typing matches.
    pub keywords: Vec<String>,
    pub disabled: bool,
}

/// Where it looks: apps, files, people.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchLayer {
    pub icon: PictureId,
    /// Its name as a chip, 13 px medium; at the end of a result, 12 px; and after what completes the text, with a dash
    /// before it (" — Apps"), 16 px.
    pub chip: Words,
    pub name: Words,
    pub after: Words,
    /// Results known up front. Typing ranks them.
    pub items: Vec<SearchItem>,
    /// It answers later: see [`GlassSearch::asks`].
    pub asks: bool,
}

/// A question to a layer that takes a while ([`SearchLayer::asks`]). Answer it with [`GlassSearch::answer`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub layer: usize,
    pub query: String,
    /// Which question it is: the answer to an older one is not wanted any more.
    pub turn: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct Found {
    layer: usize,
    item: SearchItem,
    score: u8,
}

/// What the field has opened into. It stays in the glass until that has shut over it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Results {
    rows: Vec<Found>,
    chips: Vec<usize>,
    /// It looks in every layer, so a result says which one it is from.
    all: bool,
}

/// What the keyboard is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focus {
    /// The layer that was chosen, in the field.
    Chosen,
    Field,
    Chip(usize),
    Droplet(usize),
}

/// What the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum On {
    Chosen,
    Chip(usize),
    Row(usize),
    Droplet(usize),
    Body,
}

pub struct GlassSearch {
    pub id: Id,
    /// The field's box when it is shut (48 px tall).
    pub at: Rect,
    /// The colour of the page behind it.
    pub behind: Rgb,
    pub layers: Vec<SearchLayer>,
    /// 16 px medium.
    pub field: Field,
    /// 16 px.
    pub placeholder: Words,
    /// "No results", 14 px on a line of 20.
    pub none: Words,
    /// The magnifying glass, 18 px.
    pub lens: PictureId,
    pub surface: Surface,
    pub tempo: Option<Tempo>,
    /// How long the empty field waits, under focus or the pointer, before its layers bud off, in seconds.
    pub layers_after: f64,
    /// The most results listed at once.
    pub limit: usize,
    /// It comes in out of a blur, a little large, when it is first seen.
    pub arrive: bool,
    /// A chosen result takes a while: the field empties only when you call [`Self::settle`].
    pub settles: bool,
    /// So many frames after results are listed the field knows how tall they are. A page finds that out once it has laid
    /// them out: mostly by the next frame.
    pub learns: usize,
    /// How wide a scroll bar is that takes room of its own. 0 where bars lie over the page.
    pub bar: f64,

    layer: Option<usize>,
    sent: BTreeMap<usize, Vec<SearchItem>>,
    waiting: Vec<usize>,
    asked: Vec<Ask>,
    turn: u64,
    rows: Vec<Found>,
    chips: Vec<usize>,
    open: bool,
    leaving: bool,
    shown: Results,
    here: Option<usize>,
    scroll: f64,
    /// How far the row of chips is scrolled, where it is too long for the field.
    slid: f64,
    chosen: Option<(usize, String)>,
    /// A result whose action has not ended, and the turn it was chosen in.
    pending: Vec<(usize, String, u64)>,

    focus: Option<Focus>,
    by_key: bool,
    pointer: Option<[f64; 2]>,
    hovered: bool,
    over: Option<On>,
    pressed: Option<On>,
    /// Since when it is waited on, and whether its layers are out.
    waited_on: bool,
    since: Option<f64>,
    apart: bool,
    /// Until when its droplets are on their way in, and whether that time is up.
    melting: Option<f64>,
    melted: bool,

    tall: Spring,
    /// How tall the glass is, and what cuts the results: a frame behind it.
    height: f64,
    cut: f64,
    goal: (f64, bool),
    /// How tall the results have been on the last frames.
    listed: VecDeque<f64>,
    driven: bool,
    /// It has got to its height on this frame, and has the glass measured once more.
    landed: bool,
    pad: Transition,
    line: Transition,
    /// It was on the page on the last frame.
    lined: bool,
    flows: bool,
    flowing: Option<f64>,
    /// When it was first seen.
    born: Option<f64>,
    now: f64,
    still: bool,
    window: [f64; 2],
}

impl GlassSearch {
    /// A field by its top left corner and its width. `id`: one no other glass has. `write` draws what is typed
    /// (16 px medium).
    pub fn new(
        id: Id,
        [x, y, wide]: [f64; 3],
        layers: Vec<SearchLayer>,
        write: Write,
        placeholder: Words,
        none: Words,
        lens: PictureId,
    ) -> Self {
        Self {
            id,
            at: Rect::new(x, y, wide, HEIGHT),
            behind: WHITE,
            layers,
            field: Field::new(write),
            placeholder,
            none,
            lens,
            surface: Surface::Hybrid,
            tempo: None,
            layers_after: 2.0,
            limit: 50,
            arrive: false,
            settles: false,
            learns: 1,
            bar: 0.0,
            layer: None,
            sent: BTreeMap::new(),
            waiting: Vec::new(),
            asked: Vec::new(),
            turn: 0,
            rows: Vec::new(),
            chips: Vec::new(),
            open: false,
            leaving: false,
            shown: Results::default(),
            here: None,
            scroll: 0.0,
            slid: 0.0,
            chosen: None,
            pending: Vec::new(),
            focus: None,
            by_key: false,
            pointer: None,
            hovered: false,
            over: None,
            pressed: None,
            waited_on: false,
            since: None,
            apart: false,
            melting: None,
            melted: false,
            tall: Spring::at(HEIGHT),
            height: HEIGHT,
            cut: HEIGHT,
            goal: (HEIGHT, false),
            listed: VecDeque::new(),
            driven: false,
            landed: false,
            pad: Transition::at(END),
            line: Transition::at(0.0),
            lined: false,
            flows: false,
            flowing: None,
            born: None,
            now: 0.0,
            still: false,
            window: [f64::MAX; 2],
        }
    }

    pub fn query(&self) -> &str {
        self.field.text()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The layer it looks in alone.
    pub fn layer(&self) -> Option<usize> {
        self.layer
    }

    /// The result the user has chosen since this was last asked: its layer and its `value`.
    pub fn chosen(&mut self) -> Option<(usize, String)> {
        self.chosen.take()
    }

    /// The results as they are listed: each one's layer and `value`.
    pub fn results(&self) -> impl Iterator<Item = (usize, &str)> {
        self.rows.iter().map(|r| (r.layer, r.item.value.as_str()))
    }

    pub fn highlighted(&self) -> Option<usize> {
        self.here
    }

    /// Gives the field the keyboard, or takes it away.
    pub fn set_focus(&mut self, on: bool) {
        self.focus = on.then_some(Focus::Field);
        self.wait(true);
    }

    /// What is to be looked up in the layers that answer later, once for each.
    pub fn asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asked)
    }

    /// What a layer has found (`None`: it failed). Its results join the list; they are not filtered again, only ranked.
    /// What it sent last stays listed until then.
    pub fn answer(&mut self, ask: &Ask, items: Option<Vec<SearchItem>>) {
        if ask.turn != self.turn || !self.waiting.contains(&ask.layer) {
            return;
        }
        self.waiting.retain(|l| *l != ask.layer);
        if let Some(items) = items {
            self.sent.insert(ask.layer, items);
        }
        self.look(false);
    }

    /// What the chosen result does has ended (`settles`). The field empties, if it has not been touched since and it
    /// went well.
    pub fn settle(&mut self, well: bool) {
        let turns: Vec<u64> = self.pending.drain(..).map(|p| p.2).collect();
        if well && turns.contains(&self.turn) {
            self.write("");
        }
    }

    /// Looks for something else, as if it had been typed.
    pub fn write(&mut self, text: &str) {
        self.field.set(text);
        self.typed();
    }

    /// The field looks in this layer alone, or in every one.
    pub fn pick(&mut self, layer: Option<usize>) {
        self.layer = layer.filter(|l| *l < self.layers.len());
        self.focus = Some(Focus::Field);
        self.ask();
        self.look(false);
    }

    fn typed(&mut self) {
        self.ask();
        self.look(true);
    }

    fn active(&self) -> bool {
        !self.field.is_empty() || self.layer.is_some()
    }

    /// Asks the layers that answer later. What was asked before is not wanted any more.
    fn ask(&mut self) {
        self.turn += 1;
        self.waiting.clear();
        self.asked.clear();
        if !self.active() {
            self.sent.clear();
            return;
        }
        for (i, l) in self.layers.iter().enumerate() {
            if l.asks && self.layer.is_none_or(|c| c == i) {
                self.waiting.push(i);
                self.asked.push(Ask {
                    layer: i,
                    query: self.field.text().to_owned(),
                    turn: self.turn,
                });
            }
        }
    }

    /// Finds the results again. `first`: what was typed has changed, so the best one is highlighted.
    fn look(&mut self, first: bool) {
        let here = self.here.and_then(|i| self.rows.get(i));
        let here = here.map(|r| (r.layer, r.item.value.clone()));
        self.rows.clear();
        let typed = bare(self.field.text().trim());
        if self.active() {
            for (i, l) in self.layers.iter().enumerate() {
                if self.layer.is_some_and(|c| c != i) {
                    continue;
                }
                let from = self.rows.len();
                let sent = self.sent.get(&i).into_iter().flatten();
                // (A layer that looked for itself has matched already.)
                let sent = sent.map(|item| (item, rank(item, &typed).max(1)));
                let own = l.items.iter().map(|item| (item, rank(item, &typed)));
                for (item, score) in own.chain(sent) {
                    let seen = self.rows[from..].iter().any(|r| r.item.value == item.value);
                    if score > 0 && !seen {
                        self.rows.push(Found {
                            layer: i,
                            item: item.clone(),
                            score,
                        });
                    }
                }
            }
        }
        // Every layer that answered is named, also one whose results the limit leaves out.
        self.chips = match self.layer {
            Some(_) => Vec::new(),
            None => (0..self.layers.len())
                .filter(|l| self.rows.iter().any(|r| r.layer == *l))
                .collect(),
        };
        // The best first; equals keep the layers' order.
        self.rows.sort_by_key(|r| std::cmp::Reverse(r.score));
        self.rows.truncate(self.limit.max(1));
        let stays = |(layer, value): &(usize, String)| {
            let mut all = self.rows.iter();
            all.position(|r| r.layer == *layer && r.item.value == *value)
        };
        let stays = here.as_ref().filter(|_| !first).and_then(stays);
        self.here = stays.or_else(|| self.rows.iter().position(|r| !r.item.disabled));

        let open = self.active() && (!self.rows.is_empty() || self.waiting.is_empty());
        if open != self.open {
            if open && !self.leaving {
                self.slid = 0.0;
            }
            (self.open, self.leaving) = (open, !open);
            self.scroll = 0.0;
        }
        if open {
            self.shown = Results {
                rows: self.rows.clone(),
                chips: self.chips.clone(),
                all: self.layer.is_none(),
            };
        }
        if let Some(Focus::Chip(i)) = self.focus
            && (!open || i >= self.chips.len())
        {
            self.focus = None;
        }
        self.follow();
        self.wait(true);
        self.flow();
    }

    /// The layers bud off once the empty field has been waited on, under focus or the pointer. `now`: a press or a key
    /// counts from when it happened; a hover from the first frame that shows it.
    fn wait(&mut self, now: bool) {
        let waits = (self.focus.is_some() || self.hovered) && !self.active() && self.fit() > 0;
        self.waited_on = waits;
        if waits && now {
            self.since.get_or_insert(self.now);
        } else if !waits {
            self.since = None;
            if std::mem::take(&mut self.apart) {
                (self.melting, self.melted) = (Some(self.now + MELT), false);
            }
        }
    }

    /// As many droplets as leave the field room to type in. Fewer than two are none.
    fn fit(&self) -> usize {
        let wide = (self.at.w + 0.5).floor();
        let fit = ((wide - BODY_MIN) / (HEIGHT + APART)).floor().max(0.0) as usize;
        let fit = fit.min(DROPLETS).min(self.layers.len());
        if fit > 1 { fit } else { 0 }
    }

    /// Where a droplet's button lies, at rest.
    fn droplet(&self, i: usize) -> Rect {
        let from_end = self.fit().saturating_sub(i + 1) as f64;
        let x = self.at.right() - EDGE - from_end * (HEIGHT + APART) - HEIGHT;
        Rect::new(x, self.at.y + EDGE, HEIGHT, HEIGHT)
    }

    fn row_middle(&self) -> f64 {
        self.at.y + EDGE + HEIGHT / 2.0
    }

    /// The chosen layer's button in the field.
    fn chosen_box(&self) -> Option<Rect> {
        let l = self.layers.get(self.layer?)?;
        let x = self.at.x + EDGE + IN + LENS + GAP;
        let y = self.row_middle() - CHIP / 2.0;
        Some(Rect::new(x, y, chip_wide(l), CHIP))
    }

    /// The best match's icon shows at the field's end once the field has it back.
    fn crowned(&self) -> Option<&Found> {
        let back = self.melting.is_none();
        self.rows.first().filter(|_| self.open && back)
    }

    /// The box of the glass now, as far as it has opened.
    pub fn stands(&self) -> Rect {
        Rect::new(self.at.x, self.at.y, self.at.w, self.height)
    }

    /// The box the text has: where the window of an input method belongs.
    pub fn text_box(&self) -> Rect {
        let x = self
            .chosen_box()
            .map_or(self.at.x + EDGE + IN + LENS, |r| r.right())
            + GAP;
        let top = if self.crowned().is_some() {
            TOP + GAP
        } else {
            0.0
        };
        let end = self.at.right() - EDGE - self.pad.value(self.now) - top;
        let y = self.at.y + EDGE;
        Rect::new(x, y, (end - x).max(0.0), HEIGHT)
    }

    /// Whether the placeholder is too long for it (both in whole px, as they are measured).
    fn flow(&mut self) {
        let whole = |v: f64| (v + 0.5).floor();
        let long = whole(self.placeholder.size[0]) > whole(self.text_box().w) + 0.5;
        self.flows = long && self.field.is_empty();
    }

    /// What completes the text: the rest of the best match, when it begins with what is typed.
    fn completion(&self) -> Option<(String, &Found)> {
        let (top, query) = (self.rows.first()?, self.field.text());
        let count = query.chars().count();
        let label = &top.item.label.says;
        let at = label.char_indices().nth(count)?.0;
        let begins = count > 0 && count < COMPLETES && bare(&label[..at]) == bare(query);
        begins.then(|| (label[at..].to_owned(), top))
    }

    fn most(&self) -> f64 {
        MOST.min(self.window[1] * MOST_OF)
    }

    /// The results below the field: the chips' boxes, the list's, and each row's in the list (before it is scrolled),
    /// all from the top left of the body; and how tall all of it is.
    fn body(&self, of: &Results) -> Body {
        let wide = self.at.w - 2.0 * EDGE;
        let mut y = 1.0;
        let mut chips = Vec::new();
        if of.chips.len() > 1 {
            y += CHIPS_TOP;
            let mut x = CHIPS_IN - self.slid;
            for l in of.chips.iter().filter_map(|l| self.layers.get(*l)) {
                let w = chip_wide(l);
                chips.push(Rect::new(x, y, w, CHIP));
                x += w + CHIP_GAP;
            }
            y += CHIP;
        }
        let mut rows = Vec::new();
        let mut tall = 0.0;
        if !of.rows.is_empty() {
            tall = AROUND;
            for r in &of.rows {
                let h = (words_tall(&r.item).max(BOX) + 2.0 * ROW_TOP).max(LEAST);
                rows.push(Rect::new(AROUND, tall, wide - 2.0 * AROUND, h));
                tall += h;
            }
            tall += AROUND;
        }
        let list = Rect::new(0.0, y, wide, tall.min(self.most()));
        if tall > list.h && !self.leaving {
            for r in &mut rows {
                r.w -= self.bar;
            }
        }
        y += list.h;
        if of.rows.is_empty() {
            y += self.none.size[1] + 2.0 * NONE_IN;
        }
        Body {
            chips,
            rows,
            list,
            inner: tall,
            tall: y,
        }
    }

    /// How far the row of chips can be scrolled.
    fn slides(&self, chips: &[Rect]) -> f64 {
        let end = chips.last().map_or(0.0, |r| r.right() + self.slid);
        (end + CHIPS_IN - (self.at.w - 2.0 * EDGE)).max(0.0)
    }

    /// The box the row of chips is cut to (`overflow-x-auto`), from the top left of the body.
    fn chips_box(&self) -> Rect {
        Rect::new(0.0, 1.0, self.at.w - 2.0 * EDGE, CHIPS_TOP + CHIP)
    }

    /// A chip that takes the focus is scrolled into view, by its nearer edge.
    fn show_chip(&mut self, i: usize) {
        let chips = self.body(&self.shown).chips;
        let (wide, most) = (self.at.w - 2.0 * EDGE, self.slides(&chips));
        if let Some(r) = chips.get(i) {
            if r.x < 0.0 {
                self.slid += r.x;
            } else if r.right() > wide {
                self.slid += r.right() - wide;
            }
        }
        self.slid = self.slid.clamp(0.0, most);
    }

    /// The highlighted result is scrolled into view, by its nearer edge.
    fn follow(&mut self) {
        let body = self.body(&self.shown);
        if let Some(r) = self.here.and_then(|i| body.rows.get(i)) {
            if r.y < self.scroll {
                self.scroll = r.y;
            } else if r.bottom() > self.scroll + body.list.h {
                self.scroll = r.bottom() - body.list.h;
            }
        }
        let most = (body.inner - body.list.h).max(0.0);
        self.scroll = self.scroll.clamp(0.0, most);
    }

    /// The top left of the results.
    fn under(&self) -> [f64; 2] {
        [self.at.x + EDGE, self.at.y + EDGE + HEIGHT]
    }

    /// What lies there.
    fn hit(&self, engine: &Engine, at: [f64; 2]) -> Option<On> {
        if self.apart {
            let all = self.droplets(engine);
            let on = |(r, _): &(Rect, f64)| r.hit(&[r.w / 2.0; 4], &Matrix::ONE, at);
            if let Some(i) = all.iter().rposition(on) {
                return Some(On::Droplet(i));
            }
        }
        let host = self.stands();
        let corner = (HEIGHT / 2.0).min(self.height / 2.0);
        if !host.hit(&[corner; 4], &Matrix::ONE, at) {
            return None;
        }
        if self
            .chosen_box()
            .is_some_and(|r| r.hit(&[CHIP / 2.0; 4], &Matrix::ONE, at))
        {
            return Some(On::Chosen);
        }
        let [x, y] = self.under();
        let here = Matrix::shift(x, y);
        if self.open && at[1] < self.at.y + EDGE + self.cut {
            let body = self.body(&self.shown);
            let chip = body
                .chips
                .iter()
                .position(|r| r.hit(&[CHIP / 2.0; 4], &here, at))
                .filter(|_| self.chips_box().hit(&[0.0; 4], &here, at));
            if let Some(i) = chip {
                return Some(On::Chip(i));
            }
            if body.list.hit(&[0.0; 4], &here, at) {
                let list = Matrix::shift(x, y + body.list.y - self.scroll);
                let mut rows = body.rows.iter();
                if let Some(i) = rows.position(|r| r.hit(&[ROW_CORNERS; 4], &list, at)) {
                    return Some(On::Row(i));
                }
            }
        }
        Some(On::Body)
    }

    /// The box of each layer's droplet as it rides out of the field, and how far out it is (0 to 1).
    pub fn droplets(&self, engine: &Engine) -> Vec<(Rect, f64)> {
        let rides = engine.views.get(&self.id).map(|v| v.layer.rides());
        let rides = rides.unwrap_or_default().into_iter().enumerate();
        rides
            .map(|(i, ride)| {
                let [x, y] = self.droplet(i).middle();
                let size = HEIGHT * ride.size;
                let at = Rect::new(x + ride.x - size / 2.0, y - size / 2.0, size, size);
                (at, ride.out)
            })
            .collect()
    }

    /// The box of each result on the page, as it is listed now.
    pub fn boxes(&self) -> Vec<Rect> {
        let ([x, y], body) = (self.under(), self.body(&self.shown));
        let to = [x, y + body.list.y - self.scroll];
        body.rows
            .iter()
            .map(|r| Rect::new(r.x + to[0], r.y + to[1], r.w, r.h))
            .collect()
    }

    fn run(&mut self, i: usize) {
        let Some(r) = self.rows.get(i) else { return };
        let (layer, value) = (r.layer, r.item.value.clone());
        let busy = |p: &(usize, String, u64)| p.0 == layer && p.1 == value;
        if r.item.disabled || self.pending.iter().any(busy) {
            return;
        }
        self.turn += 1;
        // (What was asked is still wanted: only the field's own changes drop it.)
        for a in &mut self.asked {
            a.turn = self.turn;
        }
        self.chosen = Some((layer, value.clone()));
        if self.settles {
            self.pending.push((layer, value, self.turn));
        } else {
            self.write("");
        }
    }

    fn moved(&mut self, engine: &mut Engine, at: Option<[f64; 2]>) {
        let was = self.pointer;
        self.pointer = at;
        self.over = at.and_then(|at| self.hit(engine, at));
        let on = self.over.is_some();
        match at {
            Some(at) => engine.pointer(at),
            None => engine.pointer_gone(),
        }
        let hovered = on || at.is_some_and(|at| self.at.has(at));
        if hovered != self.hovered {
            self.hovered = hovered;
            if hovered {
                engine.enter(self.id);
            } else {
                engine.leave(self.id);
            }
            self.wait(false);
        }
        if let Some(On::Row(i)) = self.over.filter(|_| was != at)
            && self.rows.get(i).is_some_and(|r| !r.item.disabled)
        {
            self.here = Some(i);
        }
    }

    fn down(&mut self, engine: &mut Engine, at: [f64; 2]) -> bool {
        self.by_key = false;
        self.moved(engine, Some(at));
        self.pressed = self.over;
        let Some(on) = self.over else {
            self.focus = None;
            self.wait(true);
            return false;
        };
        let body = self.body(&self.shown);
        let choice = match on {
            On::Row(i) => body.rows.get(i).map(|r| [r.w, r.h]),
            On::Chip(i) => body.chips.get(i).map(|r| [r.w, r.h]),
            _ => None,
        };
        engine.down(self.id, at, choice);
        self.focus = Some(match on {
            On::Chosen => Focus::Chosen,
            On::Chip(i) => Focus::Chip(i),
            On::Droplet(i) => Focus::Droplet(i),
            On::Row(_) | On::Body => Focus::Field,
        });
        self.wait(true);
        true
    }

    fn up(&mut self, engine: &mut Engine, at: [f64; 2]) {
        engine.up();
        self.moved(engine, Some(at));
        match self.pressed.take().filter(|p| Some(*p) == self.over) {
            Some(On::Chosen) => self.pick(None),
            Some(On::Chip(i)) => self.pick(self.chips.get(i).copied()),
            Some(On::Droplet(i)) => self.pick(Some(i)),
            Some(On::Row(i)) => self.run(i),
            _ => {}
        }
    }

    /// The next stop of the Tab key, in the order they are on the page.
    fn next(&self, from: Focus, back: bool) -> Option<Focus> {
        let mut all: Vec<Focus> = Vec::new();
        all.extend(self.layer.map(|_| Focus::Chosen));
        all.push(Focus::Field);
        if self.open && self.chips.len() > 1 {
            all.extend((0..self.chips.len()).map(Focus::Chip));
        }
        if self.apart {
            all.extend((0..self.fit()).map(Focus::Droplet));
        }
        let now = all.iter().position(|f| *f == from)?;
        let to = if back { now.checked_sub(1)? } else { now + 1 };
        all.get(to).copied()
    }

    fn step_from(&self, from: Option<usize>, way: i32) -> Option<usize> {
        let n = self.rows.len();
        let on = |i: &usize| !self.rows[*i].item.disabled;
        match (from, way > 0) {
            (Some(f), true) => (1..=n).map(|d| (f + d) % n).find(on),
            (Some(f), false) => (1..=n).map(|d| (f + n - d) % n).find(on),
            (None, true) => (0..n).find(on),
            (None, false) => (0..n).rev().find(on),
        }
    }

    fn key(&mut self, key: Key, shift: bool) -> bool {
        self.by_key = true;
        let Some(focus) = self.focus else {
            return false;
        };
        if key == Key::Tab {
            if let Some((rest, _)) = self
                .completion()
                .filter(|_| focus == Focus::Field && !shift)
            {
                let _ = rest;
                let whole = self.rows[0].item.label.says.clone();
                self.write(&whole);
                return true;
            }
            self.focus = self.next(focus, shift);
            if let Some(Focus::Chip(i)) = self.focus {
                self.show_chip(i);
            }
            self.wait(true);
            return self.focus.is_some();
        }
        if focus != Focus::Field {
            if !matches!(key, Key::Enter | Key::Space) {
                return false;
            }
            match focus {
                Focus::Chip(i) => self.pick(self.chips.get(i).copied()),
                Focus::Droplet(i) => self.pick(Some(i)),
                _ => self.pick(None),
            }
            return true;
        }
        let to = match key {
            Key::Down => self.step_from(self.here, 1),
            Key::Up => self.step_from(self.here, -1),
            Key::PageUp => self.step_from(None, 1),
            Key::PageDown => self.step_from(None, -1),
            Key::Right if self.field.at_end() && self.completion().is_some() => {
                let whole = self.rows[0].item.label.says.clone();
                self.write(&whole);
                return true;
            }
            Key::Enter => {
                if let Some(i) = self.here {
                    self.run(i);
                }
                return true;
            }
            Key::Escape if !self.field.is_empty() => {
                self.write("");
                return true;
            }
            Key::Escape | Key::Backspace if self.field.is_empty() => {
                let chosen = self.layer.is_some();
                if chosen {
                    self.pick(None);
                }
                return chosen;
            }
            Key::Space => return false,
            _ => {
                if self.field.key(key, self.now) {
                    self.typed();
                }
                return true;
            }
        };
        if to.is_some() {
            self.here = to;
            self.follow();
        }
        true
    }

    /// The field's height: it rides a spring into its results and back over them. Open, a new count of results gives
    /// it its new height at once.
    fn grow(&mut self, dt: f64, quick: bool) {
        let listed = if self.open || self.leaving {
            (self.body(&self.shown).tall + 0.5).floor()
        } else {
            0.0
        };
        self.listed.push_back(listed);
        while self.listed.len() > self.learns + 1 {
            self.listed.pop_front();
        }
        let body = if self.open && self.melting.is_none() {
            self.listed[0]
        } else {
            0.0
        };
        let goal = (HEIGHT + body, self.open);
        if goal != self.goal {
            self.goal = goal;
            let growing = self.tall.v.abs() > 0.5;
            if self.still || self.open && !growing && self.tall.x > HEIGHT + 0.5 {
                self.land();
            } else {
                self.driven = true;
            }
        }
        if !self.driven {
            self.leaving = false;
            return;
        }
        let [mass, stiffness, damping] = match (self.open, quick) {
            (true, false) => OPENING,
            (false, false) => CLOSING,
            (true, true) => quick::OPENING,
            (false, true) => quick::CLOSING,
        };
        let tune = Tune {
            omega: (stiffness / mass).sqrt(),
            zeta: damping / (2.0 * (stiffness * mass).sqrt()),
        };
        let moving = self.tall.step(self.goal.0, tune, dt);
        // What cuts the results stays a frame behind the glass.
        self.cut = self.height;
        // (A swing past the shut field is held just short of it.)
        self.height = laid(fixed(self.tall.x.max(HEIGHT * 0.85), 2));
        if !moving {
            self.land();
            // (The page lets go of the results after this frame.)
            self.leaving = !self.open;
        }
    }

    fn land(&mut self) {
        self.tall = Spring::at(self.goal.0);
        (self.height, self.cut, self.driven) = (self.goal.0, self.goal.0, false);
        self.landed = true;
        if !self.open {
            self.leaving = false;
        }
    }

    fn mount(&mut self, engine: &mut Engine) {
        let v = match engine.views.entry(self.id) {
            Entry::Occupied(v) => v.into_mut(),
            Entry::Vacant(v) => {
                let mut view = View::new(made());
                (view.visible, view.pull) = (true, false);
                v.insert(view)
            }
        };
        v.make.surface = self.surface;
        let at = self.stands();
        v.host = Some(Host::of(at, [HEIGHT / 2.0; 4], self.behind));
        v.wide = Some(self.at.w);
        let fit = self.fit();
        v.layer.drops = match (fit, self.apart) {
            (0, _) => Drops::None,
            (_, true) => Drops::Apart,
            _ => Drops::Merged,
        };
        let (w, h) = ((self.at.w + 0.5).floor(), (self.height + 0.5).floor());
        v.layer.buds = (0..fit)
            .map(|i| {
                let [x, y] = self.droplet(i).middle();
                Bud {
                    x: x - self.at.x - w / 2.0,
                    y: y - self.at.y - h / 2.0,
                    r: HEIGHT / 2.0,
                }
            })
            .collect();
    }

    /// Takes its glass out of the engine.
    pub fn unmount(&self, engine: &mut Engine) {
        engine.views.remove(&self.id);
    }

    /// How it comes in (`arrive`): its opacity, scale and blur.
    fn arriving(&self) -> [f64; 3] {
        let gone = self.now - self.born.unwrap_or(self.now);
        let time = if self.still { ARRIVE_STILL } else { ARRIVE };
        if !self.arrive || gone >= time {
            return [1.0, 1.0, 0.0];
        }
        if self.still {
            return [EASE_OUT.at(gone / time), 1.0, 0.0];
        }
        let t = ARRIVE_EASE.at(gone / time);
        let scale = ARRIVE_SCALE + (1.0 - ARRIVE_SCALE) * t;
        [unit(t), scale, (ARRIVE_BLUR * (1.0 - t)).max(0.0)]
    }

    /// Everything about the middle of the shut field, as large as it is while it arrives.
    fn scaled(&self) -> Matrix {
        Matrix::about(self.at.middle(), [self.arriving()[1]; 2], [0.0; 2])
    }
}

struct Body {
    chips: Vec<Rect>,
    rows: Vec<Rect>,
    list: Rect,
    /// The list with nothing cut off.
    inner: f64,
    tall: f64,
}

/// How well a result answers what was typed (folded): the start of its label counts most, then the start of a word,
/// then anywhere, then a keyword.
fn rank(item: &SearchItem, typed: &str) -> u8 {
    if typed.is_empty() {
        return 1;
    }
    let text = bare(&item.label.says);
    let word = |c: char| c.is_whitespace() || matches!(c, '-' | '_' | '.' | '/');
    if text.starts_with(typed) {
        5
    } else if text.split(word).any(|w| w.starts_with(typed)) {
        4
    } else if text.contains(typed) {
        3
    } else if item.keywords.iter().any(|k| bare(k).contains(typed)) {
        2
    } else {
        0
    }
}

fn chip_wide(l: &SearchLayer) -> f64 {
    CHIP_IN + CHIP_ICON + CHIP_GAP + l.chip.size[0] + CHIP_END
}

fn words_tall(item: &SearchItem) -> f64 {
    item.label.size[1] + item.description.as_ref().map_or(0.0, |d| d.size[1])
}

/// The field's own glass (`OPTICS`): a button's, with a face that takes only a quarter of the kit's light, a hairline
/// of dark on its very edge, vivid colour through it, and a card's soft shadow that begins right at the edge.
fn made() -> Make {
    Make {
        tint: 0.74,
        blur: 3.5,
        swell: false,
        rest_height: Some(HEIGHT),
        optics: Optics {
            tune: Tuning {
                inner: 0.25,
                reflection: 0.25,
                caustic: 0.25,
                rim: 0.75,
                mirror: 0.25,
                saturation: 2.0,
                ..Tuning::default()
            },
            outline: Some(([0.0; 3], 0.13, 0.85)),
            shadow: 1.74,
            shadow_softness: 4.17,
            shadow_offset: 1.82,
            shadow_flush: true,
            ..Optics::default()
        },
        ..Make::default()
    }
}

impl Component for GlassSearch {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        match event {
            Event::Move(at) => self.moved(engine, Some(*at)),
            Event::Gone => self.moved(engine, None),
            Event::Down(at) => return self.down(engine, *at),
            Event::Up(at) => self.up(engine, *at),
            Event::Key { key, down, shift } => return *down && self.key(*key, *shift),
            Event::Text(text) => {
                self.by_key = true;
                if self.focus != Some(Focus::Field) {
                    return false;
                }
                if self.field.insert(text, self.now) {
                    self.typed();
                }
            }
            Event::Wheel(at, by) => {
                let [x, y] = self.under();
                let body = self.body(&self.shown);
                let on = [at[0] - x, at[1] - y];
                if self.open && !body.chips.is_empty() && self.chips_box().has(on) && by[0] != 0.0 {
                    let most = self.slides(&body.chips);
                    self.slid = (self.slid + by[0]).clamp(0.0, most);
                    return true;
                }
                if !self.open || !body.list.has(on) {
                    return false;
                }
                let most = (body.inner - body.list.h).max(0.0);
                self.scroll = (self.scroll + by[1]).clamp(0.0, most);
            }
        }
        true
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let last = std::mem::replace(&mut self.now, tick.now);
        (self.still, self.window) = (tick.still, engine.window);
        self.born.get_or_insert(tick.now);
        if std::mem::take(&mut self.melted) {
            self.melting = None;
        }
        let quick = engine.tempo_of(self.tempo) == Tempo::Quick;
        self.grow(tick.dt, quick);
        if std::mem::take(&mut self.landed) {
            engine.wake();
        }
        let room = self.fit() as f64 * (HEIGHT + APART);
        let (pad, time) = match (self.apart, quick) {
            (true, false) => (room + APART, ROW),
            (true, true) => (room + APART, quick::ROW),
            (false, false) => (END, ROW_BACK),
            (false, true) => (END, quick::ROW_BACK),
        };
        let time = if tick.still { 0.0 } else { time };
        self.pad.turn(pad, last, tick.now, time, SOFT_OUT);
        // (It is there at once with the results, and fades with the last letter.)
        let lined = std::mem::replace(&mut self.lined, self.open || self.leaving);
        if self.open && !lined {
            self.line.set(1.0);
        } else if self.lined {
            let to = f64::from(u8::from(self.open));
            self.line.turn(to, last, tick.now, LINE_FADE, QUICK_OUT);
        } else {
            self.line.set(0.0);
        }
        if !self.flows {
            self.flowing = None;
        } else if self.flowing.is_none() {
            self.flowing = Some(tick.now);
        }
        self.mount(engine);
        // A timer that has run out by this frame is seen on the next one: the page answers it after it has drawn.
        if self.waited_on && !self.apart {
            let since = *self.since.get_or_insert(tick.now);
            self.apart = tick.now >= since + self.layers_after.max(0.0);
        }
        self.melted = self.melting.is_some_and(|until| tick.now >= until);
        self.flow();
        self.driven
    }

    fn waits(&self) -> bool {
        let timed = self.waited_on && !self.apart || self.melting.is_some();
        let moves = self.pad.moving(self.now) || self.line.moving(self.now) || self.flows;
        // (The caret blinks.)
        timed || moves || self.focus == Some(Focus::Field) || self.arriving()[1] != 1.0
    }

    fn shape(&mut self, engine: &mut Engine) {
        let [_, scale, _] = self.arriving();
        if scale != 1.0
            && let Some(m) = engine.views.get_mut(&self.id).and_then(|v| v.lens.as_mut())
        {
            m.screen = self.scaled().map(m.screen);
            m.scale *= scale;
        }
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let [opacity, _, blur] = self.arriving();
        let arrives = Group {
            opacity,
            blur,
            ..Group::default()
        };
        scene.group(arrives, |scene| {
            scene.within(Owner::Host(self.id), |scene| {
                scene.glass(self.id);
                let all = Group {
                    matrix: self.scaled(),
                    ..Group::default()
                };
                scene.group(all, |scene| self.paint_inside(engine, scene));
            });
        });
    }
}

impl GlassSearch {
    fn paint_inside(&self, engine: &Engine, scene: &mut Scene) {
        let Some(v) = engine.views.get(&self.id) else {
            return;
        };
        let ink = if v.layer.tone(&v.make, self.behind) {
            WHITE
        } else {
            INK
        };
        let wide = self.at.w - 2.0 * EDGE;
        let seen = Rect::new(self.at.x + EDGE, self.at.y + EDGE, wide, self.cut);
        let cut = Group {
            clip: Some((seen, [(HEIGHT / 2.0).min(self.cut / 2.0); 4])),
            ..Group::default()
        };
        scene.group(cut, |scene| {
            self.paint_row(scene, ink);
            if self.open || self.leaving {
                self.paint_body(scene, ink);
            }
        });
        for (i, ride) in v.layer.rides().into_iter().enumerate() {
            let Some(l) = self.layers.get(i) else { break };
            let r = self.droplet(i);
            let rides = Group {
                matrix: Matrix::about(r.middle(), [ride.size; 2], [ride.x, 0.0]),
                ..Group::default()
            };
            let come = unit((ride.out - ICON_FROM) / (ICON_TO - ICON_FROM));
            let focused = self.focus == Some(Focus::Droplet(i)) && self.by_key;
            if come <= 0.0 && !focused {
                continue;
            }
            let size = ICON_SCALE + (1.0 - ICON_SCALE) * come;
            let icon = Group {
                matrix: Matrix::about(r.middle(), [size; 2], [0.0; 2]),
                opacity: come,
                blur: (1.0 - come) * ICON_BLUR,
                ..Group::default()
            };
            scene.group(rides, |scene| {
                if come > 0.0 {
                    scene.group(icon, |scene| {
                        centred(scene, l.icon, r, ICON, with_alpha(ink, 1.0));
                    });
                }
                if focused {
                    scene.line(r.grown(4.0), HEIGHT / 2.0 + 4.0, 2.0, FOCUS);
                }
            });
        }
    }

    fn paint_chip(&self, scene: &mut Scene, l: &SearchLayer, r: Rect, ink: Rgb, on: bool) {
        let wash = if on { 0.15 } else { 0.1 };
        scene.fill(r, CHIP / 2.0, with_alpha(ink, wash));
        let icon = Rect::new(r.x + CHIP_IN, r.y, CHIP_ICON, r.h);
        centred(scene, l.icon, icon, CHIP_ICON, with_alpha(ink, 1.0));
        let to = [icon.right() + CHIP_GAP, r.y + (r.h - l.chip.size[1]) / 2.0];
        l.chip.paint(to, with_alpha(ink, 1.0), scene);
    }

    fn paint_row(&self, scene: &mut Scene, ink: Rgb) {
        let y = self.row_middle();
        let lens = Rect::new(self.at.x + EDGE + IN, y - LENS / 2.0, LENS, LENS);
        let plain = with_alpha(ink, 1.0);
        centred(scene, self.lens, lens, LENS, with_alpha(ink, FAINT));
        if let Some((r, l)) = self
            .chosen_box()
            .and_then(|r| Some((r, self.layers.get(self.layer?)?)))
        {
            self.paint_chip(scene, l, r, ink, self.over == Some(On::Chosen));
            if self.focus == Some(Focus::Chosen) && self.by_key {
                scene.line(r.grown(4.0), CHIP / 2.0 + 4.0, 2.0, FOCUS);
            }
        }
        let text = self.text_box();
        if self.field.is_empty() {
            self.paint_placeholder(scene, text, ink);
        }
        let inside = Group {
            clip: Some((text, [0.0; 4])),
            ..Group::default()
        };
        if let Some((rest, top)) = self.completion() {
            let rest = self.field.drawn(&rest);
            scene.group(inside, |scene| {
                let x = text.x + self.field.words().size[0];
                let wash = Rect::new(x, y - WASH / 2.0, rest.size[0], WASH);
                scene.fill(wash, WASH_CORNERS, with_alpha(ink, 0.15));
                rest.paint([x, y - rest.size[1] / 2.0], plain, scene);
                if let Some(l) = self.layers.get(top.layer) {
                    let to = [wash.right(), y - l.after.size[1] / 2.0];
                    l.after.paint(to, with_alpha(ink, HALF), scene);
                }
            });
        }
        let focused = self.focus == Some(Focus::Field);
        self.field.paint(scene, text, plain, self.now, focused);
        if let Some(top) = self.crowned() {
            let icon = self.icon_of(top);
            let r = Rect::new(text.right() + GAP, y - TOP / 2.0, TOP, TOP);
            centred(scene, icon, r, ICON, plain);
        }
    }

    fn icon_of(&self, r: &Found) -> PictureId {
        let of = self.layers.get(r.layer).map(|l| l.icon);
        r.item.icon.or(of).unwrap_or_default()
    }

    /// Still while it fits; else two copies of it slide by one without end, and fade out at both ends of the field.
    fn paint_placeholder(&self, scene: &mut Scene, text: Rect, ink: Rgb) {
        let color = with_alpha(ink, HALF);
        let y = text.middle()[1] - self.placeholder.size[1] / 2.0;
        let mut room = Group {
            clip: Some((text, [0.0; 4])),
            ..Group::default()
        };
        let Some(since) = self.flowing.filter(|_| !self.still) else {
            if self.flows {
                room.mask = vec![(text, faded(text.w))];
            }
            return scene.group(room, |scene| {
                self.placeholder.paint([text.x, y], color, scene);
            });
        };
        room.mask = vec![(text, faded(text.w))];
        let whole = (self.placeholder.size[0] + 0.5).floor();
        let time = fixed((whole + FLOW_GAP) / FLOW_SPEED, 2);
        let each = self.placeholder.size[0] + FLOW_GAP;
        let gone = ((self.now - since) / time).rem_euclid(1.0) * each;
        scene.group(room, |scene| {
            for copy in 0..2 {
                let x = text.x - gone + f64::from(copy) * each;
                self.placeholder.paint([x, y], color, scene);
            }
        });
    }

    fn paint_body(&self, scene: &mut Scene, ink: Rgb) {
        let [x, y] = self.under();
        let body = self.body(&self.shown);
        let wide = self.at.w - 2.0 * EDGE;
        let line = Rect::new(x + LINE_IN, y, wide - 2.0 * LINE_IN, 1.0);
        let fades = Group {
            opacity: self.line.value(self.now),
            ..Group::default()
        };
        scene.group(fades, |scene| scene.fill(line, 0.0, with_alpha(ink, 0.1)));
        let row = self.chips_box();
        let long = self.slides(&body.chips) > 0.0;
        let cut = Group {
            clip: long.then(|| (Rect::new(x + row.x, y + row.y, row.w, row.h), [0.0; 4])),
            ..Group::default()
        };
        scene.group(cut, |scene| {
            for (i, (l, r)) in self.shown.chips.iter().zip(&body.chips).enumerate() {
                let Some(l) = self.layers.get(*l) else {
                    continue;
                };
                let r = Rect::new(x + r.x, y + r.y, r.w, r.h);
                self.paint_chip(scene, l, r, ink, self.over == Some(On::Chip(i)));
                if self.focus == Some(Focus::Chip(i)) && self.by_key {
                    scene.line(r, CHIP / 2.0, 2.0, FOCUS);
                }
            }
        });
        if self.shown.rows.is_empty() {
            let to = [
                x + (wide - self.none.size[0]) / 2.0,
                y + body.list.y + NONE_IN,
            ];
            // (Nothing was found, and nothing stays while it shuts.)
            if self.open {
                self.none.paint(to, with_alpha(ink, FAINT), scene);
            }
            return;
        }
        let list = Rect::new(x, y + body.list.y, body.list.w, body.list.h);
        let window = Group {
            clip: Some((list, [0.0; 4])),
            ..Group::default()
        };
        // Shut over, it is a picture of the rows from the top, the first one highlighted.
        let (scroll, here) = if self.open {
            (self.scroll, self.here)
        } else {
            (0.0, Some(0))
        };
        scene.group(window, |scene| {
            for (i, (row, r)) in self.shown.rows.iter().zip(&body.rows).enumerate() {
                let r = Rect::new(list.x + r.x, list.y + r.y - scroll, r.w, r.h);
                if r.bottom() > list.y && r.y < list.bottom() {
                    self.paint_result(scene, row, r, ink, here == Some(i));
                }
            }
        });
    }

    fn paint_result(&self, scene: &mut Scene, row: &Found, r: Rect, ink: Rgb, here: bool) {
        let busy = |p: &(usize, String, u64)| p.0 == row.layer && p.1 == row.item.value;
        let look = Group {
            opacity: match (row.item.disabled, self.pending.iter().any(busy)) {
                (true, _) => DISABLED,
                (_, true) => FAINT,
                _ => 1.0,
            },
            ..Group::default()
        };
        scene.group(look, |scene| {
            if here {
                scene.fill(r, ROW_CORNERS, with_alpha(ink, 0.1));
            }
            let plain = with_alpha(ink, 1.0);
            let icon = Rect::new(r.x + ROW_IN, r.y, BOX, r.h);
            centred(scene, self.icon_of(row), icon, ICON, plain);
            let mut end = r.right() - ROW_IN;
            if self.shown.all
                && let Some(l) = self.layers.get(row.layer)
            {
                let [w, h] = l.name.size;
                end -= w + ASIDE_END;
                let to = [end, r.y + (r.h - h) / 2.0];
                l.name.paint(to, with_alpha(ink, HALF), scene);
                end -= ROW_GAP;
            }
            let x = icon.right() + ROW_GAP;
            let y = r.y + (r.h - words_tall(&row.item)) / 2.0;
            // (`truncate`: what is too long is cut off.)
            let room = Group {
                clip: Some((Rect::new(x, r.y, (end - x).max(0.0), r.h), [0.0; 4])),
                ..Group::default()
            };
            scene.group(room, |scene| {
                row.item.label.paint([x, y], plain, scene);
                if let Some(d) = &row.item.description {
                    let to = [x, y + row.item.label.size[1]];
                    d.paint(to, with_alpha(ink, FAINT), scene);
                }
            });
        });
    }
}

/// An icon in the middle of a box.
fn centred(scene: &mut Scene, icon: PictureId, at: Rect, size: f64, color: Rgba) {
    let [x, y] = at.middle();
    let r = Rect::new(x - size / 2.0, y - size / 2.0, size, size);
    scene.items.push(Item::Ink(icon, r, color));
}

/// `linear-gradient(to right, transparent, #000 14px, #000 calc(100% - 14px), transparent)`.
fn faded(wide: f64) -> Paint {
    let (none, full) = ([0.0; 4], [0.0, 0.0, 0.0, 1.0]);
    let edge = FLOW_FADE / wide.max(1.0);
    Paint::Linear(
        90.0,
        vec![(0.0, none), (edge, full), (1.0 - edge, full), (1.0, none)],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::field::tests::even;

    fn item(says: &str) -> SearchItem {
        SearchItem {
            value: says.to_lowercase(),
            label: even()(says),
            ..SearchItem::default()
        }
    }

    fn search() -> (GlassSearch, Engine) {
        let layer = |says: &str, items: &[&str], asks: bool| SearchLayer {
            chip: even()(says),
            name: even()(says),
            after: even()(says),
            items: items.iter().map(|i| item(i)).collect(),
            asks,
            ..SearchLayer::default()
        };
        let mut apps = layer("Apps", &["Calendar", "Notes", "Maps"], false);
        apps.items[0].keywords = vec!["night".into()];
        let layers = vec![
            apps,
            layer("Files", &[], true),
            layer("Actions", &["New note", "Mute", "Ni\u{f1}o"], false),
        ];
        let (hint, none) = (even()("Search"), even()("None"));
        let s = GlassSearch::new(1, [100.0, 50.0, 400.0], layers, even(), hint, none, 0);
        let mut engine = Engine::default();
        (engine.dpr, engine.window) = (1.0, [900.0, 700.0]);
        (s, engine)
    }

    fn values(s: &GlassSearch) -> Vec<&str> {
        s.results().map(|(_, v)| v).collect()
    }

    fn press(s: &mut GlassSearch, e: &mut Engine, key: Key) -> bool {
        let (down, shift) = (true, false);
        s.event(&Event::Key { key, down, shift }, e)
    }

    #[test]
    fn the_best_match_comes_first_and_completes_the_text() {
        let (mut s, mut e) = search();
        s.set_focus(true);
        e.frame_with(0.0, &mut [&mut s]);
        s.event(&Event::Text("n".into()), &mut e);
        // Labels that begin with it, in the layers' order; then words, then anywhere, then keywords.
        assert_eq!(values(&s), ["notes", "new note", "ni\u{f1}o", "calendar"]);
        assert_eq!(s.completion().unwrap().0, "otes");
        s.event(&Event::Text("in".into()), &mut e);
        assert_eq!(values(&s), ["ni\u{f1}o"]);
        assert!(press(&mut s, &mut e, Key::Tab));
        assert_eq!(s.query(), "Ni\u{f1}o");
        // An answer joins the list and leaves the highlight; one to an older question is dropped.
        let old = s.asks();
        press(&mut s, &mut e, Key::Backspace);
        let new = s.asks();
        s.answer(&old[0], Some(vec![item("old")]));
        s.answer(&new[0], Some(vec![item("Ni\u{f1} 1"), item("zzz")]));
        assert_eq!(values(&s), ["ni\u{f1} 1", "ni\u{f1}o", "zzz"]);
        assert_eq!((s.highlighted(), s.chips.len()), (Some(1), 2));
        press(&mut s, &mut e, Key::Enter);
        assert_eq!(s.chosen(), Some((2, "ni\u{f1}o".into())));
        assert!(s.query().is_empty() && !s.is_open() && s.leaving);
    }

    #[test]
    fn a_row_of_chips_too_long_for_the_field_scrolls() {
        let layer = |says: &str| SearchLayer {
            chip: even()(says),
            name: even()(says),
            after: even()(says),
            items: vec![item("note")],
            ..SearchLayer::default()
        };
        let layers = ["Applications", "Documents", "Messages"]
            .map(layer)
            .to_vec();
        let (hint, none) = (even()("Search"), even()("None"));
        let mut s = GlassSearch::new(1, [100.0, 50.0, 250.0], layers, even(), hint, none, 0);
        let mut e = Engine::default();
        (e.dpr, e.window) = (1.0, [900.0, 700.0]);
        s.set_focus(true);
        e.frame_with(0.0, &mut [&mut s]);
        s.event(&Event::Text("n".into()), &mut e);
        e.frame_with(0.01, &mut [&mut s]);
        let wide = 250.0 - 2.0 * EDGE;
        let chips = |s: &GlassSearch| s.body(&s.shown).chips;
        assert!(chips(&s)[0].x == CHIPS_IN && chips(&s)[2].right() > wide);
        // By the wheel as far as it goes, and back to what the keyboard comes to.
        let [x, y] = s.under();
        let wheel = Event::Wheel([x + 50.0, y + 20.0], [999.0, 0.0]);
        assert!(s.event(&wheel, &mut e));
        assert!((chips(&s)[2].right() - (wide - CHIPS_IN)).abs() < 1e-9);
        // (The first takes the completion.)
        press(&mut s, &mut e, Key::Tab);
        press(&mut s, &mut e, Key::Tab);
        assert!(s.focus == Some(Focus::Chip(0)));
        assert_eq!(chips(&s)[0].x, 0.0);
    }

    #[test]
    fn droplets_come_out_when_it_is_waited_on_and_choose_a_layer() {
        let (mut s, mut e) = search();
        let mut at = 0.0;
        let mut run = |s: &mut GlassSearch, e: &mut Engine, time: f64| {
            for _ in 0..(time * 100.0) as usize {
                at += 0.01;
                e.frame_with(at, &mut [s]);
            }
        };
        run(&mut s, &mut e, 0.1);
        s.event(&Event::Move([120.0, 70.0]), &mut e);
        run(&mut s, &mut e, 1.9);
        assert!(!s.apart);
        run(&mut s, &mut e, 2.0);
        assert!(s.apart && s.pad.value(s.now) == 176.0);
        let [x, y] = s.droplet(2).middle();
        s.event(&Event::Down([x, y]), &mut e);
        s.event(&Event::Up([x, y]), &mut e);
        assert_eq!(
            (s.layer(), s.apart, s.focus),
            (Some(2), false, Some(Focus::Field))
        );
        assert_eq!(values(&s), ["new note", "mute", "ni\u{f1}o"]);
        // It takes its droplets back first.
        run(&mut s, &mut e, 0.05);
        assert_eq!(s.height, HEIGHT);
        run(&mut s, &mut e, 2.0);
        assert_eq!(s.height, HEIGHT + 1.0 + 12.0 + 3.0 * LEAST);
        press(&mut s, &mut e, Key::Backspace);
        assert!(s.layer().is_none() && s.leaving);
        run(&mut s, &mut e, 3.0);
        assert!(!s.leaving && s.height == HEIGHT);
    }

    #[test]
    fn a_result_that_takes_a_while_keeps_the_text_until_it_has_ended() {
        let (mut s, mut e) = search();
        s.settles = true;
        s.set_focus(true);
        e.frame_with(0.0, &mut [&mut s]);
        s.event(&Event::Text("mute".into()), &mut e);
        press(&mut s, &mut e, Key::Enter);
        assert!(s.chosen().is_some());
        // Chosen again while it is at it: nothing.
        press(&mut s, &mut e, Key::Enter);
        assert_eq!((s.chosen(), s.query()), (None, "mute"));
        s.settle(false);
        assert_eq!(s.query(), "mute");
        press(&mut s, &mut e, Key::Enter);
        s.settle(true);
        assert!(s.query().is_empty());
    }
}
