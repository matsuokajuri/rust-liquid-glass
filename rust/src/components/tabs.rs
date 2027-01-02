//! `GlassTabs` (glass-tabs.tsx): a segmented control with a sliding glass lens ([`crate::tabs`], `GlassLens`).
//! On `hybrid` and `frosted` glass its track is glass too; on `liquid` a faint fill, and the chosen option a white pill.

use super::{Component, Event, Key, Tick};
use crate::css::{Ease, Transition};
use crate::engine::{Alight, Engine, Id, View};
use crate::layer::{Host, Make};
use crate::scene::{Item, Owner, Rect, Rgba, Scene, Words, hex};
use crate::spring::lerp;
use crate::surface::{Surface, luminance};
use crate::tabs::{Slot, Tabs};
use crate::view::Rgb;

/// `p-1` of the track and `gap-1` between the options.
const ROOM: f64 = 4.0;
/// The ring of an option that has the keyboard's focus: `ring-2 ring-[#3291FF]`.
const RING: Rgba = hex(0x32_91_ff, 1.0);
/// How much is left of what is disabled.
pub(crate) const OFF: f64 = 0.4;
/// `transition-colors duration-200` of a label, on the curve of Tailwind's transitions.
const RECOLOR: (f64, Ease) = (0.2, Ease(0.4, 0.0, 0.2, 1.0));
/// So long after the lens is gone the colour of the chosen label is read again (its transition is over by then).
const READ_AGAIN: f64 = 0.4;

/// Tailwind's greys by their lightness in OKLab: `neutral-100`, `300`, `400`, `500`, `600`, `700`, `900` and white.
mod gray {
    pub const G100: f64 = 0.97;
    pub const G300: f64 = 0.87;
    pub const G400: f64 = 0.708;
    pub const G500: f64 = 0.556;
    pub const G600: f64 = 0.439;
    pub const G700: f64 = 0.371;
    pub const G900: f64 = 0.205;
    pub const WHITE: f64 = 1.0;
}

/// A grey of this lightness in OKLab.
fn gray([l, a]: [f64; 2]) -> Rgba {
    let c = l * l * l;
    let v = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    [v, v, v, a]
}

/// A colour as the engine reads it from CSS: through one pixel of a canvas, so in 255 steps (`resolveColor`).
pub(crate) fn resolved(c: Rgba) -> Rgba {
    c.map(|v| (v * 255.0).round().clamp(0.0, 255.0) / 255.0)
}

pub(crate) fn rgb([r, g, b, _]: Rgba) -> Rgb {
    [r, g, b]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabsSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl TabsSize {
    /// An option's height, the space at each end of it, the space between icon and label, how large the icon is, and
    /// the track's corners when the options stand one under another.
    pub const fn measures(self) -> [f64; 5] {
        match self {
            Self::Small => [28.0, 12.0, 6.0, 14.0, 18.0],
            Self::Medium => [32.0, 14.0, 6.0, 16.0, 20.0],
            Self::Large => [40.0, 16.0, 8.0, 16.0, 24.0],
        }
    }
    /// The type its labels are set in: font size and line height. Weight 600.
    pub const fn font(self) -> [f64; 2] {
        match self {
            Self::Small => [12.0, 16.0],
            Self::Medium => [13.0, 19.5],
            Self::Large => [14.0, 20.0],
        }
    }
}

/// One choice: an icon, a word or both. Both are in `currentColor`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabOption {
    /// As large as [`TabsSize::measures`] says: it is not scaled here.
    pub icon: Option<Words>,
    pub label: Option<Words>,
    /// Passed over by the keyboard and the lens, and fainter. The original's tabs know no such option: it looks like
    /// one of its tab bar.
    pub disabled: bool,
}

impl TabOption {
    pub fn new(label: Words) -> Self {
        Self {
            label: Some(label),
            ..Self::default()
        }
    }
    /// Before the label.
    pub fn with_icon(mut self, icon: Words) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// Asked before a choice of the user's takes effect; false turns it down.
pub type Asked = Box<dyn FnMut(usize) -> bool>;

/// See [`GlassTabs`]: the parts of a label's colour that are kept from frame to frame.
struct Ink {
    light: Transition,
    /// What the lens saw when it last pictured the labels.
    seen: f64,
    /// Told between two frames where to go: it sets out with the next one.
    told: bool,
}

pub struct GlassTabs {
    /// The view of the track, and the one of the lens.
    pub track: Id,
    pub lens: Id,
    /// Where its top left corner is.
    pub at: [f64; 2],
    pub size: TabsSize,
    /// The options one under another.
    pub vertical: bool,
    /// `None`: `Hybrid`, or `Liquid` where you colour the track or the highlight yourself.
    pub surface: Option<Surface>,
    /// The colour of the page under it.
    pub page: Rgb,
    /// The page's theme (`dark:`). `None`: as its colour is.
    pub dark: Option<bool>,
    /// The highlight in a colour of yours, and its corners where it is no pill.
    pub highlight: Option<Rgba>,
    pub highlight_corners: Option<f64>,
    /// The track in a colour of yours, and its corners (a pill, or those of its size where it is vertical).
    pub fill: Option<Rgba>,
    pub corners: Option<f64>,
    /// Text lies behind the track (`data-glass-over-text`): on `liquid` it covers more then.
    pub over_text: bool,
    /// Without it the highlight simply jumps (`GlassLens disabled`).
    pub lively: bool,
    pub asked: Option<Asked>,
    options: Vec<TabOption>,
    value: Option<usize>,
    chosen: Option<usize>,
    motion: Tabs,
    laid: Vec<Slot>,
    ink: Vec<Ink>,
    over: Option<usize>,
    /// The pointer is on the control.
    entered: bool,
    focus: Option<(usize, bool)>,
    /// The pointer went down on the track, and on which of its options: let go there too it is a click.
    pressed: Option<Option<usize>>,
    /// The lens is drawn for the first time on this frame: what its rim mirrors was pictured just before, with the
    /// highlight still there.
    opens: bool,
    /// The last change came by a key, which is pressed often: the lens is there at once.
    by_key: bool,
    /// What a label under the lens looks like, as last read, and when it is to be read again.
    selected_ink: f64,
    read_at: Vec<f64>,
    /// The track as the clear lens shows it, as last read.
    ground: Rgb,
    now: f64,
}

impl GlassTabs {
    pub fn new(track: Id, lens: Id, options: Vec<TabOption>, value: Option<usize>) -> Self {
        Self {
            track,
            lens,
            at: [0.0; 2],
            size: TabsSize::default(),
            vertical: false,
            surface: None,
            page: [1.0; 3],
            dark: None,
            highlight: None,
            highlight_corners: None,
            fill: None,
            corners: None,
            over_text: false,
            lively: true,
            asked: None,
            value: value.filter(|v| *v < options.len()),
            options,
            chosen: None,
            motion: Tabs::default(),
            laid: Vec::new(),
            ink: Vec::new(),
            over: None,
            entered: false,
            focus: None,
            pressed: None,
            opens: false,
            by_key: false,
            selected_ink: 0.0,
            read_at: Vec::new(),
            ground: [1.0; 3],
            now: 0.0,
        }
    }

    pub fn value(&self) -> Option<usize> {
        self.value
    }

    /// The option the user has chosen since this was last asked.
    pub fn chosen(&mut self) -> Option<usize> {
        self.chosen.take()
    }

    /// Chosen from outside: the lens travels there.
    pub fn set_value(&mut self, value: Option<usize>, still: bool) {
        let value = value.filter(|v| *v < self.options.len());
        if value != self.value {
            self.value = value;
            // (The lens measures the options as soon as another one is chosen. So the labels' new colours are seen at
            // once: from what they were on the last frame, or with no transition if the lens is still there.)
            self.recolor(true);
            self.sync(!self.by_key && !still && self.lively);
        }
    }

    pub fn set_options(&mut self, options: Vec<TabOption>) {
        self.options = options;
        self.value = self.value.filter(|v| *v < self.options.len());
        self.laid.clear();
    }

    pub fn surface(&self) -> Surface {
        self.surface
            .unwrap_or(if self.fill.is_some() || self.highlight.is_some() {
                Surface::Liquid
            } else {
                Surface::Hybrid
            })
    }

    fn is_dark(&self) -> bool {
        self.dark.unwrap_or(luminance(self.page) <= 0.5)
    }

    /// The width and height each option asks for.
    fn asks(&self, o: &TabOption) -> [f64; 2] {
        let [tall, pad, gap, icon, _] = self.size.measures();
        let label = o.label.as_ref().map_or(0.0, |w| w.size[0]);
        let icon = match (&o.icon, &o.label) {
            (None, _) => 0.0,
            (Some(_), None) => icon,
            (Some(_), Some(_)) => icon + gap,
        };
        [label + icon + 2.0 * pad, tall]
    }

    fn option_rects(&self) -> Vec<Rect> {
        let asks: Vec<_> = self.options.iter().map(|o| self.asks(o)).collect();
        let widest = asks.iter().map(|a| a[0]).fold(0.0, f64::max);
        let mut from = ROOM;
        asks.iter()
            .map(|&[w, h]| {
                let r = if self.vertical {
                    Rect::new(ROOM, from, widest, h)
                } else {
                    Rect::new(from, ROOM, w, h)
                };
                from += ROOM + if self.vertical { h } else { w };
                r
            })
            .collect()
    }

    /// Its box, in page px.
    pub fn rect(&self) -> Rect {
        let [x, y] = self.at;
        let all = self.option_rects();
        let far = |of: fn(&Rect) -> f64| all.iter().map(of).fold(ROOM, f64::max) + ROOM;
        Rect::new(x, y, far(|r| r.x + r.w), far(|r| r.y + r.h))
    }

    /// The track's corners.
    fn round(&self, at: &Rect) -> f64 {
        let own = if self.vertical {
            self.size.measures()[4]
        } else {
            f64::INFINITY
        };
        self.corners.unwrap_or(own).min(at.w / 2.0).min(at.h / 2.0)
    }

    fn highlight_color(&self) -> Rgba {
        self.highlight
            .unwrap_or(match (self.surface() != Surface::Liquid, self.is_dark()) {
                (true, false) => [0.0, 0.0, 0.0, 0.075],
                (true, true) => [0.0, 0.0, 0.0, 0.34],
                (false, false) => [1.0; 4],
                (false, true) => gray([gray::G700, 1.0]),
            })
    }

    /// What the track is filled with where it is no glass.
    fn track_color(&self) -> Rgba {
        self.fill.unwrap_or(match (self.over_text, self.is_dark()) {
            (false, false) => [0.0, 0.0, 0.0, 0.05],
            (false, true) => [1.0, 1.0, 1.0, 0.08],
            (true, false) => gray([gray::G100, 0.9]),
            (true, true) => gray([gray::G900, 0.9]),
        })
    }

    /// The colour a label is to have, as a lightness.
    fn ink_of(&self, i: usize) -> f64 {
        let dark = self.is_dark();
        let full = if dark { gray::WHITE } else { gray::G900 };
        let quiet = if dark { gray::G400 } else { gray::G500 };
        if self.surface() != Surface::Liquid {
            full
        } else if Some(i) == self.value {
            if self.motion.traveling() { quiet } else { full }
        } else if self.over == Some(i) {
            full
        } else if self.over_text && self.fill.is_none() {
            if dark { gray::G300 } else { gray::G600 }
        } else {
            quiet
        }
    }

    /// The labels' colours, which change at once while the lens is there. `told`: between two frames.
    fn recolor(&mut self, told: bool) {
        for i in 0..self.ink.len() {
            let to = self.ink_of(i);
            let ink = &mut self.ink[i];
            if self.motion.moving() {
                ink.light.set(to);
            } else if ink.light.target() != to {
                ink.light.go(to, self.now, RECOLOR.0, RECOLOR.1);
                ink.told = told;
            }
        }
    }

    /// Measures the options, and puts the highlight and the lens where they belong (`sync`).
    fn sync(&mut self, slide: bool) {
        let min = |r: &Rect| r.w.min(r.h) / 2.0;
        let laid: Vec<_> = self
            .option_rects()
            .iter()
            .zip(&self.options)
            .map(|(r, o)| Slot {
                x: r.x + r.w / 2.0,
                y: r.y + r.h / 2.0,
                w: r.w,
                h: r.h,
                r: self.highlight_corners.filter(|c| *c < min(r) - 0.5),
                off: o.disabled,
            })
            .collect();
        self.laid.clone_from(&laid);
        self.motion.slots = laid;
        if self.ink.len() != self.options.len() {
            self.ink = (0..self.options.len())
                .map(|i| Ink {
                    light: Transition::at(self.ink_of(i)),
                    seen: self.ink_of(i),
                    told: false,
                })
                .collect();
        }
        let under = resolved([self.page[0], self.page[1], self.page[2], 1.0]);
        self.motion.color = rgb(resolved(self.highlight_color()));
        self.motion.surface = rgb(under);
        let t = if self.surface() == Surface::Liquid {
            resolved(self.track_color())
        } else {
            [0.0; 4]
        };
        self.ground = [0, 1, 2].map(|i| lerp(under[i], t[i], t[3]));
        // (Read while its own change of colour has only just begun: what it was before it was chosen.)
        let keep = self.selected_ink;
        if let Some(ink) = self.value.and_then(|i| self.ink.get(i))
            && !self.motion.active()
        {
            self.selected_ink = ink.light.value(self.now);
        }
        if self.motion.select(self.value, slide) {
            self.selected_ink = keep;
        }
    }

    /// A choice of the user's.
    fn choose(&mut self, i: usize, still: bool) {
        let free = self.options.get(i).is_some_and(|o| !o.disabled);
        if !free || self.value == Some(i) || self.asked.as_mut().is_some_and(|ask| !ask(i)) {
            return;
        }
        self.chosen = Some(i);
        self.set_value(Some(i), still);
    }

    /// A pointer that is held takes its light with it when it leaves the control, and back in.
    fn cross(&mut self, on: bool, engine: &mut Engine) {
        if on != self.entered {
            self.entered = on;
            if on {
                engine.enter(self.lens);
            } else {
                engine.leave(self.lens);
                // (A glass layer is read again when the pointer leaves it, also one that holds still.)
                if let Some(v) = engine.views.get_mut(&self.track) {
                    v.read = v.read.wrapping_add(1);
                }
            }
        }
    }

    /// The option the pointer is on, as the browser finds it ([`Rect::hit`]): at the edge of two, the upper one.
    fn option_at(&self, at: [f64; 2], engine: &Engine) -> Option<usize> {
        let carry = engine.views.get(&self.track)?.carry();
        self.option_rects().iter().rposition(|r| {
            let on = Rect::new(self.at[0] + r.x, self.at[1] + r.y, r.w, r.h);
            on.hit(&[r.w.min(r.h) / 2.0; 4], &carry, at)
        })
    }

    fn inside(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        [x - self.at[0], y - self.at[1]]
    }

    /// The keyboard's focus comes (to the chosen option), or goes. `ring`: it came by the keyboard.
    pub fn focus(&mut self, on: bool, ring: bool) {
        let first = || self.options.iter().position(|o| !o.disabled);
        let to = self.value.filter(|v| !self.options[*v].disabled);
        self.focus = on.then(|| to.or_else(first)).flatten().map(|i| (i, ring));
    }

    /// The option that has the focus.
    pub fn focused(&self) -> Option<usize> {
        self.focus.map(|f| f.0)
    }

    /// An arrow: the next option, round and round, and not one that is disabled. It chooses it at once.
    fn arrow(&mut self, back: bool, still: bool) {
        let Some((from, _)) = self.focus else { return };
        let n = self.options.len();
        let to = (1..=n)
            .map(|k| (from + if back { n - k } else { k }) % n)
            .find(|i| !self.options[*i].disabled);
        if let Some(to) = to.filter(|to| *to != from) {
            self.focus = Some((to, true));
            self.choose(to, still);
        }
    }

    /// The colour a label has beneath the clear lens: the chosen label's, so that the colour changes at the lens's
    /// edge; not where that would be lost on the track, there it keeps its own (`through` of glass-lens.tsx).
    fn through(&self, own: f64) -> f64 {
        let light = |c: Rgb| {
            let [r, g, b] = c.map(|v| {
                if v <= 0.040_45 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let reads = |l: f64| {
            let (a, b) = (light(rgb(resolved(gray([l, 1.0])))), light(self.ground));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        if reads(self.selected_ink) >= reads(own) {
            self.selected_ink
        } else {
            own
        }
    }

    /// The icon and the word of every option, moved by `by`. `ink`: the lightness of each.
    fn labels(&self, by: [f64; 2], ink: impl Fn(usize) -> f64, scene: &mut Scene) {
        let [_, _, gap, side, _] = self.size.measures();
        for (i, (o, r)) in self.options.iter().zip(self.option_rects()).enumerate() {
            let color = gray([ink(i), if o.disabled { OFF } else { 1.0 }]);
            let wide = self.asks(o)[0] - 2.0 * self.size.measures()[1];
            let mut x = by[0] + r.x + (r.w - wide) / 2.0;
            let middle = by[1] + r.y + r.h / 2.0;
            if let Some(icon) = &o.icon {
                let [w, h] = icon.size;
                icon.paint([x + (side - w) / 2.0, middle - h / 2.0], color, scene);
                x += side + gap;
            }
            if let Some(words) = &o.label {
                // (The line stands in the middle, and the letters in the line, by whole px: half-leading is rounded down.)
                let line = self.size.font()[1];
                let lead = ((line - words.size[1]) / 2.0).floor();
                words.paint([x, middle - line / 2.0 + lead], color, scene);
            }
        }
    }
}

impl Component for GlassTabs {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        let (still, clock) = (engine.still, engine.clock);
        let hit = |at| engine.views.get(&self.track).is_some_and(|v| v.hit(at));
        match *event {
            Event::Move(at) => {
                let on = hit(at);
                engine.pointer(at);
                self.cross(on, engine);
                self.over = self.option_at(at, engine);
                self.motion.drag_to(self.inside(at));
                true
            }
            Event::Gone => {
                engine.pointer_gone();
                self.cross(false, engine);
                self.over = None;
                true
            }
            Event::Down(at) => {
                let on = hit(at);
                engine.pointer(at);
                let local = self.inside(at);
                self.pressed = None;
                if !on {
                    self.focus = None;
                    return false;
                }
                self.by_key = false;
                engine.down(self.lens, at, None);
                self.entered = true;
                self.over = self.option_at(at, engine);
                self.pressed = Some(self.over);
                let Some(on) = self.over else { return true };
                if self.lively && !still {
                    self.motion.down(on, local, clock);
                }
                if !self.options[on].disabled {
                    self.focus = Some((on, false));
                }
                true
            }
            Event::Up(at) => {
                let inside = hit(at);
                engine.up();
                // Dragged, the option nearest to the lens is chosen; a click chooses the one under it.
                let dragged = self.motion.up(clock);
                if let Some(i) = dragged {
                    self.choose(i, still);
                }
                let on = self.option_at(at, engine);
                let pressed = self.pressed.take();
                if let Some(i) = on.filter(|_| pressed == Some(on)) {
                    self.choose(i, still);
                } else if pressed.is_some() && inside {
                    // Pressed in one place of the track and let go of in another: that is a click on the track itself,
                    // which gives the chosen option the focus.
                    self.focus = self.value.map(|i| (i, false)).or(self.focus);
                }
                true
            }
            Event::Key { key, down, shift } if self.focus.is_some() => {
                self.by_key |= down;
                match key {
                    Key::Right | Key::Down if down && !shift => self.arrow(false, still),
                    Key::Left | Key::Up if down && !shift => self.arrow(true, still),
                    Key::Space if !down => {
                        if let Some((i, _)) = self.focus {
                            self.choose(i, still);
                        }
                    }
                    _ => return false,
                }
                true
            }
            _ => false,
        }
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        for ink in &mut self.ink {
            if std::mem::take(&mut ink.told) {
                ink.light.hold_back(self.now, tick.now - self.now);
            }
        }
        self.now = tick.now;
        let surface = self.surface();
        let at = self.rect();
        let host = Host::of(at, [self.round(&at); 4], self.page);
        // The track: glass that holds still, and is not lit by a press (`TRACK`).
        let glass = surface != Surface::Liquid;
        let mut make = Make {
            surface: if glass { surface } else { Surface::Hybrid },
            swell: false,
            ..Make::default()
        };
        make.optics.pointer_light = false;
        for (id, make) in [
            (self.track, make),
            (
                self.lens,
                Make {
                    swell: false,
                    ..Make::default()
                },
            ),
        ] {
            let view = engine
                .views
                .entry(id)
                .or_insert_with(|| View::new(make.clone()));
            (view.make, view.pull, view.host) = (make, false, Some(host));
        }
        if let Some(track) = engine.views.get_mut(&self.track) {
            (track.own, track.visible) = (true, glass);
        }
        if let Some(lens) = engine.views.get_mut(&self.lens) {
            (lens.own, lens.visible, lens.inside) = (false, true, Some(self.track));
        }

        let first = self.laid.is_empty();
        let m = &mut self.motion;
        (m.kind, m.vertical, m.dark) = (surface, self.vertical, luminance(self.page) <= 0.5);
        m.root = Some(crate::popup::Rect {
            x: at.x,
            y: at.y,
            w: host.w,
            h: host.h,
        });
        if first || !self.motion.active() {
            let all = self.option_rects();
            let same = self.laid.len() == all.len()
                && all.iter().zip(&self.laid).all(|(r, s)| {
                    r.w == s.w && r.h == s.h && r.x + r.w / 2.0 == s.x && r.y + r.h / 2.0 == s.y
                });
            if !same {
                self.sync(false);
            }
        }

        // What the lens pictures on this frame: the labels as the page has them until it is drawn.
        let was = self.motion.moving();
        let lit = engine.lit(self.lens);
        let active = self.motion.active();
        let went = self.motion.step(tick.dt, tick.still, tick.now, lit);
        if went.landed {
            engine.light(
                self.lens,
                Alight {
                    brief: true,
                    ..Alight::default()
                },
            );
        }
        if active && !self.motion.active() {
            self.read_at.push(tick.now + READ_AGAIN);
        }
        for i in 0..self.ink.len() {
            self.ink[i].seen = if was {
                self.ink_of(i)
            } else {
                self.ink[i].light.value(tick.now)
            };
        }
        went.moving
    }

    fn waits(&self) -> bool {
        self.motion.waits()
            || !self.read_at.is_empty()
            || self.ink.iter().any(|i| i.light.moving(self.now))
    }

    fn shape(&mut self, engine: &mut Engine) {
        let was = self.motion.moving();
        if let Some(view) = engine.views.get_mut(&self.lens) {
            view.lens = self.motion.lens();
        }
        self.opens = !was && self.motion.moving();
        self.recolor(false);
        if self.read_at.iter().any(|at| *at <= self.now) {
            self.read_at.retain(|at| *at > self.now);
            if let Some(ink) = self.value.and_then(|i| self.ink.get(i))
                && !self.motion.active()
            {
                self.selected_ink = ink.light.value(self.now);
            }
        }
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let at = self.rect();
        let (round, glass) = (self.round(&at), self.surface() != Surface::Liquid);
        scene.within(Owner::Host(self.track), |s| {
            if glass {
                s.glass(self.track);
            } else {
                if self.over_text && self.fill.is_none() {
                    s.items.push(Item::Backdrop {
                        at,
                        corners: [round; 4],
                        blur: 3.0,
                        saturate: 1.0,
                        mask: Vec::new(),
                    });
                }
                s.fill(at, round, self.track_color());
            }
            let of = |r: &Rect| Rect::new(at.x + r.x, at.y + r.y, r.w, r.h);
            let pill = |r: &Rect| r.w.min(r.h) / 2.0;
            let all = self.option_rects();
            if let Some(r) = self.focus.filter(|f| f.1).and_then(|f| all.get(f.0)) {
                // (The ring is the option's, which has no ground: the highlight is a box of its own in it. By itself here, or the
                // painter takes the highlight for the ground, and the page does not show between the two.)
                s.within(Owner::Skip, |s| s.ring(of(r), pill(r), 2.0, RING));
            }
            let chosen = self.value.and_then(|i| all.get(i));
            let options = |s: &mut Scene, share: f64, ink: &dyn Fn(usize) -> f64| {
                if let Some(r) = chosen {
                    let [red, green, blue, a] = self.highlight_color();
                    let round = self.highlight_corners.map_or(pill(r), |c| c.min(pill(r)));
                    s.fill(of(r), round, [red, green, blue, a * share]);
                }
                self.labels(self.at, ink, s);
            };
            let (share, ink) = (self.motion.highlight(), |i: usize| {
                self.ink[i].light.value(self.now)
            });
            if self.opens {
                s.within(Owner::Gone, |s| options(s, 1.0, &|i| self.ink[i].seen));
                s.within(Owner::Skip, |s| options(s, share, &ink));
            } else {
                options(s, share, &ink);
            }
            s.within(Owner::Host(self.lens), |s| s.glass(self.lens));
        });
        let drawn = engine.views.get(&self.lens).and_then(|v| v.lens.as_ref());
        if let (Some(m), Some(open)) = (drawn, self.motion.open()) {
            let [pad_x, pad_top, _] = self.motion.room();
            let (mut back, mut front) = (Scene::default(), Scene::default());
            if glass {
                let all = Rect::new(0.0, 0.0, m.width, m.height);
                let [r, g, b] = m.surface;
                back.fill(all, 0.0, [r, g, b, 1.0]);
                back.items.push(Item::Page(1.0));
                back.glass(self.track);
                let [r, g, b, a] = self.highlight_color();
                let pill = Rect::new(
                    pad_x + open.x - open.hx,
                    pad_top + open.y - open.hy,
                    2.0 * open.hx,
                    2.0 * open.hy,
                );
                back.fill(pill, open.radius, [r, g, b, a * (1.0 - open.clear)]);
            } else {
                let of = Rect::new(pad_x, pad_top, at.w, at.h);
                back.fill(of, round, self.track_color());
            }
            let by = [pad_x, pad_top];
            // The clear lens bends the labels with the track. The frosted one bends them by themselves: it magnifies
            // them, and not the track.
            if self.surface() != Surface::Frosted {
                self.labels(by, |i| self.through(self.ink[i].seen), &mut back);
            }
            if self.surface() != Surface::Hybrid {
                self.labels(by, |_| self.selected_ink, &mut front);
                scene.fronts.insert(self.lens, front.items);
            }
            scene.backs.insert(self.lens, back.items);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(off: &[usize]) -> (GlassTabs, Engine) {
        let options = (0..4).map(|i| TabOption {
            disabled: off.contains(&i),
            ..TabOption::new(Words::whole(0, [40.0, 20.0], "word"))
        });
        let mut tabs = GlassTabs::new(1, 2, options.collect(), Some(0));
        tabs.at = [100.0, 50.0];
        let mut engine = Engine::default();
        run(&mut tabs, &mut engine, 0.0, 30);
        (tabs, engine)
    }

    fn run(t: &mut GlassTabs, e: &mut Engine, from: f64, frames: u32) {
        for i in 0..frames {
            e.frame_with(from + f64::from(i) / 60.0, &mut [&mut *t]);
        }
    }

    fn key(t: &mut GlassTabs, e: &mut Engine, key: Key) {
        for down in [true, false] {
            let shift = false;
            t.event(&Event::Key { key, down, shift }, e);
        }
    }

    #[test]
    fn arrows_go_round_and_pass_what_is_disabled() {
        let (mut t, mut e) = tabs(&[1, 3]);
        t.focus(true, true);
        key(&mut t, &mut e, Key::Right);
        assert_eq!(t.value(), Some(2));
        key(&mut t, &mut e, Key::Down);
        assert_eq!(t.value(), Some(0));
        key(&mut t, &mut e, Key::Left);
        assert_eq!(t.value(), Some(2));
    }

    /// The highlight is not the ground of the option that has the ring: something lies between the two in the list.
    #[test]
    fn the_ring_stands_by_itself() {
        let (mut t, e) = tabs(&[]);
        t.focus(true, true);
        let mut s = Scene::default();
        t.paint(&e, &mut s);
        let at = s
            .items
            .iter()
            .position(|i| matches!(i, Item::Shadow { .. }));
        assert!(matches!(s.items[at.unwrap() + 1], Item::Leave));
    }

    /// The owner keeps its value: the focus goes on, the choice does not.
    #[test]
    fn a_refused_choice_is_none() {
        let (mut t, mut e) = tabs(&[]);
        t.asked = Some(Box::new(|i| i != 1));
        t.focus(true, true);
        key(&mut t, &mut e, Key::Right);
        assert_eq!((t.value(), t.focused()), (Some(0), Some(1)));
        assert_eq!(t.chosen(), None);
        key(&mut t, &mut e, Key::Right);
        assert_eq!((t.value(), t.chosen()), (Some(2), Some(2)));
    }

    /// Nothing to choose from, or nothing that may be chosen.
    #[test]
    fn with_no_options_nothing_happens() {
        let bare = GlassTabs::new(1, 2, Vec::new(), Some(3));
        let (full, _) = tabs(&[0, 1, 2, 3]);
        for mut t in [bare, full] {
            let mut e = Engine::default();
            let was = t.value();
            run(&mut t, &mut e, 0.0, 3);
            t.focus(true, true);
            for k in [Key::Right, Key::Left, Key::Home, Key::End, Key::Space] {
                key(&mut t, &mut e, k);
            }
            let r = t.rect();
            t.event(&Event::Down([r.x + 4.0, r.y + 4.0]), &mut e);
            run(&mut t, &mut e, 0.1, 30);
            t.event(&Event::Move([r.x + 400.0, r.y]), &mut e);
            t.event(&Event::Up([r.x + 400.0, r.y]), &mut e);
            run(&mut t, &mut e, 1.0, 30);
            t.paint(&e, &mut Scene::default());
            assert_eq!((t.value(), t.chosen()), (was, None));
        }
    }

    #[test]
    fn a_press_on_what_is_disabled_chooses_nothing() {
        let (mut t, mut e) = tabs(&[1]);
        let slot = t.motion.slots[1];
        let at = [t.at[0] + slot.x, t.at[1] + slot.y];
        t.event(&Event::Down(at), &mut e);
        run(&mut t, &mut e, 1.0, 30);
        t.event(&Event::Up(at), &mut e);
        assert_eq!(t.value(), Some(0));
    }

    /// Without movement nothing is dragged: pressed on one option and let go of on another is a click on the track.
    #[test]
    fn a_press_that_slides_off_chooses_nothing() {
        let (mut t, mut e) = tabs(&[]);
        e.still = true;
        let at = |t: &GlassTabs, i: usize| {
            let slot = t.motion.slots[i];
            [t.at[0] + slot.x, t.at[1] + slot.y]
        };
        t.event(&Event::Down(at(&t, 2)), &mut e);
        assert_eq!(t.focused(), Some(2));
        t.event(&Event::Up(at(&t, 1)), &mut e);
        assert_eq!((t.value(), t.focused()), (Some(0), Some(0)));
    }

    /// The flat highlight goes as the lens comes, but what the lens mirrors on its first frame was pictured before that.
    #[test]
    fn the_first_picture_still_has_the_highlight() {
        let (mut t, mut e) = tabs(&[]);
        t.set_value(Some(3), false);
        let gone = (0..90)
            .map(|i| {
                run(&mut t, &mut e, 1.0 + f64::from(i) / 60.0, 1);
                let mut scene = Scene::default();
                t.paint(&e, &mut scene);
                let of = |i: &&Item| matches!(i, Item::Enter(Owner::Gone));
                scene.items.iter().filter(of).count()
            })
            .collect::<Vec<_>>();
        assert_eq!(gone.iter().sum::<usize>(), 1);
        assert!(gone[..3].contains(&1));
    }

    /// Dragged, the lens chooses what it is over when it is let go of, and what it passed is not chosen.
    #[test]
    fn a_drag_chooses_where_it_ends() {
        let (mut t, mut e) = tabs(&[]);
        let at = |t: &GlassTabs, i: usize| {
            let slot = t.motion.slots[i];
            [t.at[0] + slot.x, t.at[1] + slot.y]
        };
        let (from, to) = (at(&t, 0), at(&t, 3));
        t.event(&Event::Down(from), &mut e);
        for i in 1..=10 {
            let k = f64::from(i) / 10.0;
            let here = [from[0] + (to[0] - from[0]) * k, from[1]];
            t.event(&Event::Move(here), &mut e);
            run(&mut t, &mut e, 1.0 + k, 1);
            assert_eq!(t.value(), Some(0));
        }
        run(&mut t, &mut e, 2.1, 30);
        t.event(&Event::Up(to), &mut e);
        assert_eq!(t.chosen(), Some(3));
    }
}
