//! A popover its button unfolds into, and folds back from: a title, a few words and the buttons that close it.
//! Ported from `glass-popover.tsx`; the focus and the keys are UI SDK's popover.
// MIT, https://github.com/bilalgursen/liquid-glass

use std::rc::Rc;

use super::opener::{self, Opener, Piece, Turn};
use super::parts::grey;
use super::{Component, Event, Key, Tick};
use crate::css::{Ease, Transition};
use crate::engine::{Engine, Id};
use crate::layer::fixed;
use crate::place::{Align, Over, Side, Spot};
use crate::popup::{Opening, Panel, lit};
use crate::scene::{Group, Matrix, Rect, Scene, Words, with_alpha};
use crate::spring::Tempo;
use crate::view::Rgb;

/// `h-12 px-5` of the button, and its border.
const TALL: f64 = 48.0;
const IN: f64 = 21.0;
/// `w-72 p-4 rounded-[26px]`, and `max-w-[calc(100vw-1rem)]`.
const WIDE: f64 = 288.0;
const AROUND: f64 = 16.0;
const CORNERS: f64 = 26.0;
const MARGIN: f64 = 16.0;
/// `gap-3` between its children, `gap-1.5` between buttons.
const GAP: f64 = 12.0;
const CLOSE_GAP: f64 = 6.0;
/// `px-1` of the title and the text, `-mt-2` and `opacity-70` of the text.
const TEXT_IN: f64 = 4.0;
const TEXT_UP: f64 = -8.0;
const TEXT_ALPHA: f64 = 0.7;
/// `h-10 px-5` of a button that closes it. (`px-4` beside it, as in the docs, changes nothing: `px-5` is the later rule
/// of the two.)
const CLOSE: f64 = 40.0;
const ASIDE: f64 = 20.0;
/// `transition-[background-color,scale] duration-150`, with Tailwind's own curve; `active:scale-[0.97]`.
const TURNS: f64 = 0.15;
const CURVE: Ease = Ease(0.4, 0.0, 0.2, 1.0);
const PRESSED: f64 = 0.97;

/// A button that closes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Close {
    /// 14 px semibold.
    pub label: Words,
    /// 16 px, before the label.
    pub icon: Option<crate::scene::PictureId>,
    /// `variant="solid"`: the main action. Else a soft button in the popover's own tone.
    pub solid: bool,
    /// Its label stands at its start (`justify-start`), not in its middle.
    pub start: bool,
}

/// What paints a block of yours: it is given the block's box and the colour things are written in there.
pub type Own = Rc<dyn Fn(&mut Scene, Rect, Rgb)>;

/// One thing in the popover, under the last.
#[derive(Clone)]
pub enum Block {
    /// 16 px semibold on a line of 24, letters -.025 em apart.
    Title(Words),
    /// 14 px on lines of 22.75, 248 px wide at most.
    Text(Words),
    Closes(Vec<Close>),
    /// Anything else, this tall.
    Own(f64, Own),
}

/// How a button looks now: how far its `hover:` colour has come, the grey of one that is solid, and its scale.
#[derive(Clone, Debug)]
struct Touch {
    hover: Transition,
    shade: Transition,
    scale: Transition,
}

pub struct GlassPopover {
    pub opener: Opener,
    /// What the button shows.
    pub face: Vec<Piece>,
    pub blocks: Vec<Block>,
    /// Around its button, the button in its middle, or from the button's own edge. `None`: where `side` and `off` say.
    pub over: Option<Over>,
    /// Away from the button's edge, down or up; it flips when there is no room.
    pub side: Side,
    pub align: Align,
    pub off: f64,
    pub along: f64,
    /// Its width.
    pub wide: f64,
    touches: Vec<Touch>,
    chosen: Option<usize>,
    /// The button the pointer went down on, the one it is over, and the one the keyboard has.
    pressed: Option<usize>,
    hovered: Option<usize>,
    /// Where the pointer was on the last frame.
    seen: Option<[f64; 2]>,
    focus: Option<usize>,
    /// Space is held on it.
    held: bool,
    room: f64,
    now: f64,
    still: bool,
}

impl GlassPopover {
    /// A popover out of a button whose top left corner is at `at`. `trigger` and `panel`: two ids no other glass has.
    pub fn new(trigger: Id, panel: Id, at: [f64; 2], face: Vec<Piece>, blocks: Vec<Block>) -> Self {
        let wide = opener::extent(&face, opener::GAP)[0] + 2.0 * IN;
        let at = Rect::new(at[0], at[1], wide, TALL);
        Self::out_of(
            Opener::new(trigger, panel, at, Opening::Morph),
            face,
            blocks,
        )
    }

    /// A popover out of any control.
    pub fn out_of(mut opener: Opener, face: Vec<Piece>, blocks: Vec<Block>) -> Self {
        (opener.opening, opener.from_bottom) = (Opening::Morph, true);
        Self {
            opener,
            face,
            blocks,
            over: Some(Over::Center),
            side: Side::Bottom,
            align: Align::Center,
            off: 0.0,
            along: 0.0,
            wide: WIDE,
            touches: Vec::new(),
            chosen: None,
            pressed: None,
            hovered: None,
            seen: None,
            focus: None,
            held: false,
            room: f64::MAX,
            now: 0.0,
            still: false,
        }
    }

    /// The button that has closed it since this was last asked, counted from the first.
    pub fn chosen(&mut self) -> Option<usize> {
        self.chosen.take()
    }

    pub fn is_open(&self) -> bool {
        self.opener.is_open()
    }

    /// Opens or shuts it from outside.
    pub fn set_open(&mut self, open: bool) {
        if open {
            self.open();
        } else {
            self.shut();
        }
    }

    fn open(&mut self) {
        self.opener.turn(true);
        // (The first thing in it that can have the focus gets it; its ring shows when a key did this.)
        let any = self.closes().next().is_some();
        self.focus = any.then_some(0);
        self.held = false;
    }

    fn shut(&mut self) {
        self.opener.turn(false);
        (self.pressed, self.hovered, self.focus, self.held) = (None, None, None, false);
    }

    fn closes(&self) -> impl Iterator<Item = &Close> {
        self.blocks.iter().flat_map(|b| match b {
            Block::Closes(all) => &all[..],
            _ => &[],
        })
    }

    fn width(&self) -> f64 {
        self.wide.min(self.room - MARGIN)
    }

    /// The box of each block in the list, which begins at the top left of the surface's padding.
    fn boxes(&self) -> Vec<Rect> {
        let wide = self.width() - 2.0 * AROUND;
        let mut y = 0.0;
        self.blocks
            .iter()
            .map(|b| {
                let (up, tall) = match b {
                    Block::Title(w) => (0.0, w.size[1]),
                    Block::Text(w) => (TEXT_UP, w.size[1]),
                    Block::Closes(all) => {
                        let n = all.len() as f64;
                        (0.0, (n * (CLOSE + CLOSE_GAP) - CLOSE_GAP).max(0.0))
                    }
                    Block::Own(tall, _) => (0.0, *tall),
                };
                let at = Rect::new(0.0, y + up, wide, tall);
                y += up + tall + GAP;
                at
            })
            .collect()
    }

    /// The box of each button that closes it, in the list.
    fn close_boxes(&self) -> Vec<Rect> {
        let both = self.blocks.iter().zip(self.boxes());
        both.flat_map(|(b, at)| {
            let count = if let Block::Closes(all) = b {
                all.len()
            } else {
                0
            };
            (0..count).map(move |i| {
                let y = at.y + i as f64 * (CLOSE + CLOSE_GAP);
                Rect::new(at.x, y, at.w, CLOSE)
            })
        })
        .collect()
    }

    fn panel(&self) -> (Panel, Rect) {
        let boxes = self.boxes();
        let tall = boxes.last().map_or(0.0, Rect::bottom);
        let wide = self.width();
        let list = Rect::new(AROUND, AROUND, wide - 2.0 * AROUND, tall);
        let spot = Spot {
            side: self.side,
            align: self.align,
            off: self.off,
            along: self.along,
            over: self.over,
            by_script: false,
        };
        let size = [wide, tall + 2.0 * AROUND];
        (Panel::new(size, CORNERS, list, 0, spot), list)
    }

    /// The box of each button that closes it, on the page, as large as it is now.
    pub fn close_rects(&self, engine: &Engine) -> Vec<Rect> {
        let Some(sheet) = self.opener.sheet(engine) else {
            return Vec::new();
        };
        let boxes = self.close_boxes().into_iter().enumerate();
        boxes
            .map(|(i, r)| {
                let k = self.touches.get(i).map_or(1.0, |t| t.scale.value(self.now));
                let [x, y] = r.middle();
                let (x, y) = (sheet.x + AROUND + x, sheet.y + AROUND + y);
                Rect::new(x - r.w * k / 2.0, y - r.h * k / 2.0, r.w * k, r.h * k)
            })
            .collect()
    }

    fn hit(&self, engine: &Engine, at: [f64; 2]) -> Option<usize> {
        if !self.opener.on_sheet(engine, at) {
            return None;
        }
        let m = self.opener.on_list(engine, at)?;
        let all = self.close_rects(engine);
        all.iter().position(|r| r.hit(&[r.h / 2.0; 4], &m, at))
    }

    fn choose(&mut self, i: usize) {
        self.chosen = Some(i);
        self.shut();
    }

    /// A press made by a key lights the surface around the button's middle.
    fn light(&self, i: usize, engine: &mut Engine) {
        if let (Some(r), Some((p, _))) = (
            self.close_rects(engine).get(i).copied(),
            engine.popups.get_mut(&self.opener.trigger),
        ) {
            p.pick_at(r.middle());
        }
    }

    fn key(&mut self, key: Key, down: bool, shift: bool, engine: &mut Engine) -> bool {
        if !down {
            engine.blur();
            if let Some(i) = self
                .focus
                .filter(|_| key == Key::Space && std::mem::take(&mut self.held) && self.is_open())
            {
                self.choose(i);
            }
            return true;
        }
        self.opener.keyed();
        if !self.is_open() {
            if self.opener.opens(key) {
                self.open();
                return true;
            }
            return false;
        }
        let count = self.closes().count();
        match (key, self.focus) {
            (Key::Escape, _) => self.shut(),
            (Key::Tab, Some(i)) if !shift && i + 1 < count => self.focus = Some(i + 1),
            (Key::Tab, Some(i)) if shift && i > 0 => self.focus = Some(i - 1),
            // (The focus leaves it, and what has lost the focus shuts.)
            (Key::Tab, _) => self.shut(),
            (Key::Enter, Some(i)) => {
                self.light(i, engine);
                self.choose(i);
            }
            (Key::Space, Some(i)) => {
                if !std::mem::replace(&mut self.held, true) {
                    self.light(i, engine);
                }
            }
            _ => return false,
        }
        true
    }
}

/// neutral-900, neutral-800, neutral-200 and white.
const N900: f64 = 0.205;
const N800: f64 = 0.269;
const N200: f64 = 0.922;

/// The lightness of a solid button: `bg-neutral-900 hover:bg-neutral-800`, on a dark surface `bg-white
/// hover:bg-neutral-200`.
fn shade(dark: bool, hovered: bool) -> f64 {
    match (dark, hovered) {
        (false, false) => N900,
        (false, true) => N800,
        (true, false) => 1.0,
        (true, true) => N200,
    }
}

impl Component for GlassPopover {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        match *event {
            Event::Move(at) => self.opener.moved(engine, Some(at)),
            Event::Gone => self.opener.moved(engine, None),
            Event::Down(at) => {
                if self.opener.on_sheet(engine, at) {
                    self.opener.pointed(engine, at);
                    self.pressed = self.hit(engine, at);
                    let size = self.pressed.map(|i| self.close_boxes()[i]);
                    engine.down(self.opener.panel, at, size.map(|r| [r.w, r.h]));
                    self.focus = self.pressed;
                } else if self.opener.down(engine, at) == Turn::Shut {
                    self.shut();
                }
            }
            Event::Up(at) => {
                let pressed = self.pressed.take();
                if self.opener.up(engine, at) == Turn::Open {
                    self.open();
                }
                if let Some(i) = pressed.filter(|_| self.hit(engine, at) == pressed) {
                    self.choose(i);
                }
            }
            Event::Key { key, down, shift } => return self.key(key, down, shift, engine),
            Event::Text(_) => self.opener.keyed(),
            Event::Wheel(..) => return false,
        }
        true
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let last = std::mem::replace(&mut self.now, tick.now);
        self.still = tick.still;
        self.room = engine.window[0];
        self.opener.holds(&self.face);
        self.opener.mount(engine);
        let (panel, _) = self.panel();
        self.opener.show(engine, panel);
        self.opener.hover(engine);
        let over = self.opener.pointer().and_then(|at| self.hit(engine, at));
        self.hovered = over;
        // (What is under a pointer at rest, on a surface that is there at once, is found as soon as that is laid out.)
        let rests =
            std::mem::replace(&mut self.seen, self.opener.pointer()) == self.opener.pointer();
        let found = if rests && tick.still { last } else { tick.now };
        let solid: Vec<bool> = self.closes().map(|c| c.solid).collect();
        if self.opener.sheet(engine).is_none() {
            self.touches.clear();
        }
        // (Every surface is made for a light page, and is told on its second frame that it is a dark one: a solid button
        // is seen to change its colour then.)
        let dark = self.opener.dark(engine) && !self.touches.is_empty();
        self.touches.resize_with(solid.len(), || Touch {
            hover: Transition::at(0.0),
            shade: Transition::at(shade(false, false)),
            scale: Transition::at(1.0),
        });
        for (i, t) in self.touches.iter_mut().enumerate() {
            let on = f64::from(u8::from(over == Some(i)));
            t.hover.turn(on, last, found, TURNS, CURVE);
            // (Only a solid one has such a colour: another is not waited for.)
            let to = shade(dark && solid[i], over == Some(i) && solid[i]);
            t.shade.turn(to, last, tick.now, TURNS, CURVE);
            let held = self.pressed == Some(i) || self.held && self.focus == Some(i);
            let to = if held && !tick.still { PRESSED } else { 1.0 };
            t.scale.turn(to, last, tick.now, TURNS, CURVE);
        }
        // (It leaves only once its buttons have come to rest.)
        let ends = self
            .touches
            .iter()
            .flat_map(|t| [&t.hover, &t.shade, &t.scale]);
        let busy = ends.map(Transition::ends).fold(0.0, f64::max);
        if let Some((p, _)) = engine.popups.get_mut(&self.opener.trigger) {
            p.busy = busy;
        }
        false
    }

    fn waits(&self) -> bool {
        let moves = |t: &Touch| {
            [&t.hover, &t.shade, &t.scale]
                .iter()
                .any(|c| c.moving(self.now))
        };
        self.touches.iter().any(moves)
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let k = self.opener.carry(engine);
        let (ink, dark) = (self.opener.ink(engine), self.opener.dark(engine));
        let quick = engine.tempo_of(self.opener.tempo) == Tempo::Quick;
        self.opener.paint(engine, scene, |scene| {
            opener::label(scene, &k, self.opener.at, &self.face, ink, true, quick);
        });
        let (_, list) = self.panel();
        let even = k.zoom.iter().all(|z| fixed(*z, 4) == 1.0) && lit(k.list_lit).is_none();
        self.opener.paint_sheet(engine, scene, list, |scene, at| {
            let layer = Group {
                clip: even.then(|| self.layer(at, [list.w, list.h])).flatten(),
                ..Group::default()
            };
            scene.group(layer, |scene| {
                let mut closes = self.close_boxes().into_iter().enumerate();
                for (block, b) in self.blocks.iter().zip(self.boxes()) {
                    let b = Rect::new(at[0] + b.x, at[1] + b.y, b.w, b.h);
                    let to = [b.x + TEXT_IN, b.y];
                    match block {
                        Block::Title(words) => words.paint(to, with_alpha(ink, 1.0), scene),
                        Block::Text(words) => {
                            let faint = Group {
                                opacity: TEXT_ALPHA,
                                ..Group::default()
                            };
                            scene
                                .group(faint, |scene| words.paint(to, with_alpha(ink, 1.0), scene));
                        }
                        Block::Own(_, paint) => paint(scene, b, ink),
                        Block::Closes(all) => {
                            for (close, (i, r)) in all.iter().zip(closes.by_ref()) {
                                let r = Rect::new(at[0] + r.x, at[1] + r.y, r.w, r.h);
                                self.paint_close(scene, close, i, r, dark);
                            }
                        }
                    }
                }
            });
        });
    }
}

impl GlassPopover {
    /// The button with the ring of the keyboard.
    fn ring(&self) -> Option<usize> {
        self.focus.filter(|_| self.opener.by_key())
    }

    /// The layer a browser keeps for what is in the popover ends with the last of its buttons: where that is between
    /// two px, as on a surface centred over its control, their outermost px are smoothed twice (not while it is zoomed
    /// or lit: then it is painted anew). `at`: where its blocks begin.
    fn layer(&self, at: [f64; 2], size: [f64; 2]) -> Option<(Rect, [f64; 4])> {
        let own = self.blocks.iter().any(|b| matches!(b, Block::Own(..)));
        let ends = matches!(self.blocks.last(), Some(Block::Closes(all)) if !all.is_empty());
        (ends && !own && self.ring().is_none())
            .then(|| (Rect::new(at[0], at[1], size[0], size[1]), [0.0; 4]))
    }

    fn paint_close(&self, scene: &mut Scene, close: &Close, i: usize, r: Rect, dark: bool) {
        let now = self.now;
        let (hover, shade, scale) = self
            .touches
            .get(i)
            .map_or((0.0, shade(dark, false), 1.0), |t| {
                (t.hover.value(now), t.shade.value(now), t.scale.value(now))
            });
        let (fill, ink) = if close.solid {
            (with_alpha(grey(shade), 1.0), opener::ink(!dark))
        } else {
            let ink = opener::ink(dark);
            (with_alpha(ink, 0.1 + 0.05 * hover), ink)
        };
        // (One that is pressed has a layer to itself: its outermost px are smoothed twice, and only the first ones where
        // it is scaled, as the layer then ends beyond it.)
        let scaled = scale != 1.0 || self.touches.get(i).is_some_and(|t| t.scale.moving(now));
        let own = scaled || self.pressed == Some(i);
        let past = if scaled { 9.0 } else { 0.0 };
        let layer = Rect::new(r.x, r.y, r.w + past, r.h + past);
        let pressed = Group {
            matrix: Matrix::about(r.middle(), [scale; 2], [0.0; 2]),
            clip: (own && self.ring() != Some(i)).then_some((layer, [0.0; 4])),
            ..Group::default()
        };
        scene.group(pressed, |scene| {
            scene.fill(r, CLOSE / 2.0, fill);
            let icon = close.icon.map(|i| Piece::Icon(i, 1.0));
            let face: Vec<Piece> = icon
                .into_iter()
                .chain([Piece::Text(close.label.clone())])
                .collect();
            let wide = opener::extent(&face, opener::GAP)[0];
            let x = if close.start {
                r.x + ASIDE
            } else {
                r.x + (r.w - wide) / 2.0
            };
            opener::row(scene, &face, [x, r.y + r.h / 2.0], ink);
            if self.ring() == Some(i) {
                scene.line(r.grown(4.0), CLOSE / 2.0 + 4.0, 2.0, opener::FOCUS);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::popup::Carry;

    const MIDDLE: [f64; 2] = [300.0, 224.0];

    fn words(says: &str) -> Words {
        Words::whole(0, [60.0, 20.0], says)
    }

    fn popover() -> (GlassPopover, Engine) {
        let close = |says: &str, solid| Close {
            label: words(says),
            icon: None,
            solid,
            start: false,
        };
        let blocks = vec![
            Block::Title(Words::whole(0, [80.0, 24.0], "Share")),
            Block::Closes(vec![close("Not now", false), close("Copy link", true)]),
        ];
        let mut engine = Engine::default();
        (engine.dpr, engine.window) = (1.0, [900.0, 600.0]);
        let face = vec![Piece::Text(words("Share"))];
        (
            GlassPopover::new(1, 2, [249.0, 200.0], face, blocks),
            engine,
        )
    }

    /// Runs up to `to`, and hands over what was seen on each frame: the surface, and how all goes with it.
    fn run(
        m: &mut GlassPopover,
        e: &mut Engine,
        from: &mut f64,
        seconds: f64,
    ) -> Vec<(Option<Rect>, Carry)> {
        let frames = (seconds / 0.01).round() as usize;
        (0..frames)
            .map(|_| {
                *from += 0.01;
                e.frame_with(*from, &mut [m]);
                (m.opener.sheet(e), m.opener.carry(e))
            })
            .collect()
    }

    fn press(m: &mut GlassPopover, e: &mut Engine, key: Key) {
        for down in [true, false] {
            let shift = false;
            m.event(&Event::Key { key, down, shift }, e);
        }
    }

    fn click(m: &mut GlassPopover, e: &mut Engine, at: [f64; 2]) {
        for event in [Event::Move(at), Event::Down(at), Event::Up(at)] {
            m.event(&event, e);
        }
    }

    #[test]
    fn it_unfolds_over_its_button_and_folds_back() {
        let (mut m, mut e) = popover();
        let t = &mut 0.0;
        run(&mut m, &mut e, t, 0.1);
        click(&mut m, &mut e, MIDDLE);
        assert!(m.is_open());
        let (sheet, k) = run(&mut m, &mut e, t, 2.5).pop().unwrap();
        // 288 wide, 16 around a title of 24, 12 between, two buttons of 40 with 6 between; its middle on the button's.
        assert_eq!(sheet, Some(Rect::new(156.0, 147.0, 288.0, 154.0)));
        assert!(k.out == 1.0 && k.clip.is_none() && k.zoom == [1.0; 2] && k.label == 0.0);
        let at = m.close_rects(&e)[1];
        assert_eq!(at, Rect::new(172.0, 245.0, 256.0, 40.0));
        click(&mut m, &mut e, at.middle());
        assert_eq!(m.chosen(), Some(1));
        assert!(!m.is_open());
        let (sheet, k) = run(&mut m, &mut e, t, 2.5).pop().unwrap();
        assert!(sheet.is_none() && k.label == 1.0);
    }

    #[test]
    fn turned_half_way_it_goes_back_from_where_it_is() {
        let (mut m, mut e) = popover();
        let t = &mut 0.0;
        run(&mut m, &mut e, t, 0.1);
        m.set_open(true);
        let there = run(&mut m, &mut e, t, 0.2).pop().unwrap().1;
        assert!(there.zoom[0] > 0.3 && there.zoom[0] < 1.0);
        let mut last = there.zoom;
        let mut follow = |m: &mut GlassPopover, e: &mut Engine, t: &mut f64| {
            for (_, k) in run(m, e, t, 0.1) {
                let most = (k.zoom[0] - last[0]).abs().max((k.zoom[1] - last[1]).abs());
                assert!(most < 0.08, "{last:?} {:?}", k.zoom);
                last = k.zoom;
            }
        };
        m.set_open(false);
        follow(&mut m, &mut e, t);
        m.set_open(true);
        follow(&mut m, &mut e, t);
        let (sheet, k) = run(&mut m, &mut e, t, 2.5).pop().unwrap();
        assert!(sheet.is_some() && k.zoom == [1.0; 2]);
    }

    #[test]
    fn with_reduced_motion_it_is_there_at_once_and_leaves_when_its_buttons_rest() {
        let (mut m, mut e) = popover();
        e.still = true;
        let t = &mut 0.0;
        run(&mut m, &mut e, t, 0.1);
        m.set_open(true);
        let (sheet, k) = run(&mut m, &mut e, t, 0.02).pop().unwrap();
        assert!(sheet.is_some() && k.zoom == [1.0; 2] && k.clip.is_none() && k.out == 1.0);
        // Nothing in it moves: three frames.
        m.set_open(false);
        let left = |all: Vec<(Option<Rect>, Carry)>| all.iter().filter(|f| f.0.is_some()).count();
        assert_eq!(left(run(&mut m, &mut e, t, 1.0)), 3);
        // A button under the pointer takes .15 s to lose its colour.
        m.set_open(true);
        run(&mut m, &mut e, t, 0.1);
        let at = m.close_rects(&e)[0].middle();
        m.event(&Event::Move(at), &mut e);
        run(&mut m, &mut e, t, 1.0);
        m.set_open(false);
        let seen = left(run(&mut m, &mut e, t, 1.0));
        assert!((15..=17).contains(&seen), "{seen}");
    }

    #[test]
    fn keys_go_through_its_buttons() {
        let (mut m, mut e) = popover();
        let t = &mut 0.0;
        m.opener.focus(true, true);
        run(&mut m, &mut e, t, 0.1);
        press(&mut m, &mut e, Key::Enter);
        // (Opened by a key it is there at once.)
        let (sheet, k) = run(&mut m, &mut e, t, 0.02).pop().unwrap();
        assert!(sheet.is_some() && k.zoom == [1.0; 2]);
        press(&mut m, &mut e, Key::Tab);
        press(&mut m, &mut e, Key::Space);
        assert_eq!((m.chosen(), m.is_open()), (Some(1), false));
        press(&mut m, &mut e, Key::Enter);
        press(&mut m, &mut e, Key::Escape);
        assert_eq!((m.chosen(), m.is_open()), (None, false));
        press(&mut m, &mut e, Key::Enter);
        press(&mut m, &mut e, Key::Tab);
        press(&mut m, &mut e, Key::Tab);
        assert!(!m.is_open());
    }

    #[test]
    fn a_solid_button_is_dark_on_light_glass_and_white_on_dark() {
        let all = [(false, false), (false, true), (true, false), (true, true)];
        let bytes = all.map(|(dark, hovered)| (grey(shade(dark, hovered))[0] * 255.0).round());
        assert_eq!(bytes, [23.0, 38.0, 255.0, 229.0]);
    }
}
