//! `GlassTabBar` (glass-tab-bar.tsx): a floating tab bar, a capsule of glass with the main sections of an app on it, an
//! icon over a word each. Press a tab and the selection comes to it and lifts into a lens; drag, and the lens follows.
//! The bar swells under the press, and stretches after a pointer that leaves it. The motion is [`super::tab_bar_motion`].

use super::tab_bar_motion::{MAGNIFY, TabBarFrame, TabBarMotion, TabBarSize, TabSlot};
use super::tabs::{Asked, OFF, resolved, rgb};
use super::{Component, Event, Key, Tick};
use crate::engine::{Engine, Id, View};
use crate::layer::{Host, Make, Optics, fixed};
use crate::press::Stretch;
use crate::scene::{Group, Item, Owner, Rect, Rgba, Scene, Words, hex};
use crate::surface::{self, Surface, luminance};
use crate::view::{Droplet, Lens, Refraction, Rgb, Tab, Tuning};

/// The bar's height, what each tab asks for, and how large an icon is drawn.
const TALL: f64 = 62.0;
const ASKS: f64 = 86.0;
const ICON: f64 = 28.0;
/// The line its word is set on.
const LINE: f64 = 12.0;
/// This much of a button's light under a press: the bar is long, and at the whole of it the row turns grey on a dark page.
const FLASH: f64 = 0.25;
/// The lens is shaded as Tabs' lens is when it is open: this share of the shader's first lens.
const SHADE: f64 = (80.0 * 1.35) / 120.0;
/// The pill reaches this far past its tab at each side, and the row this far in from the bar's ends (px).
const PILL_OVER: f64 = 4.0;
const ROW_IN: f64 = 8.0;
/// The bar's canvas keeps room for this much stretch, and its picture of the page for this much way.
const STRETCH: f64 = 0.18;
const SLACK: f64 = 40.0;
/// The lens's canvas past the bar: at its sides, above it, and below it for its shadow (px).
const PAD: [f64; 3] = [32.0, 20.0, 44.0];
/// From here on the lens covers what is under it, and the tabs read as unchosen around it.
const COVERS: f64 = 0.25;
/// The ring of a tab that has the keyboard's focus: `ring-2 ring-inset ring-[#3291FF]`.
const RING: Rgba = hex(0x32_91_ff, 1.0);
/// The chosen tab's colour on a light page and on a dark one (`--tab-bar-accent`).
const ACCENT: [Rgba; 2] = [hex(0x00_55_b3, 1.0), hex(0x7a_c0_ff, 1.0)];
/// The text's on light glass and on dark glass.
const INK: [Rgba; 2] = [hex(0x17_17_17, 1.0), [1.0; 4]];

/// One tab: an icon over a word.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabBarItem {
    /// 28 px large. Icon and word are in `currentColor`.
    pub icon: Option<Words>,
    /// Set in 10 px on a line of 12, weight 600, letters 0.1 px apart.
    pub label: Words,
    pub disabled: bool,
}

pub struct GlassTabBar {
    /// The view of the bar, and the one of the lens.
    pub bar: Id,
    pub lens: Id,
    /// Where its top left corner is at rest.
    pub at: [f64; 2],
    /// Its width, where it is not the 86 px each tab asks for.
    pub width: Option<f64>,
    /// `None`: `Hybrid`, or `Liquid` where you tint or tune the glass yourself.
    pub surface: Option<Surface>,
    /// The glass of the lens: frosted, or the kit's own clear glass. `None`: clear on a `Liquid` bar.
    pub clear_lens: Option<bool>,
    /// How much of the glass's own colour covers what is behind the bar, and how much it frosts it (px).
    pub tint: Option<f64>,
    pub blur: Option<f64>,
    pub optics: Option<Optics>,
    /// Something moves behind the bar by itself.
    pub live: bool,
    /// The colour of the page under it.
    pub page: Rgb,
    /// The page's theme (`dark:`). `None`: as its colour is.
    pub dark: Option<bool>,
    /// The chosen tab's colour (`--tab-bar-accent`).
    pub accent: Option<Rgba>,
    pub asked: Option<Asked>,
    items: Vec<TabBarItem>,
    value: Option<usize>,
    chosen: Option<usize>,
    /// The page's colour as the lens last took it: with its picture of the page, which is made after the lens of the
    /// same frame. The first one it ever shows is white.
    surface_seen: Option<Rgb>,
    motion: TabBarMotion,
    size: TabBarSize,
    now: Option<TabBarFrame>,
    /// Lifted this far on the last frame, the lens is drawn.
    over: bool,
    /// A pointer holds it: where the bar rested then.
    finger: Option<[f64; 2]>,
    /// Without the motion a press is a plain click: the tab it began on.
    clicked: Option<usize>,
    focus: Option<usize>,
    /// The focus came by a pointer (`data-glass-pointed`): no ring.
    pointed: bool,
    /// A choice its owner turned down: the selection goes back after the next frame.
    refused: bool,
}

impl GlassTabBar {
    pub fn new(bar: Id, lens: Id, items: Vec<TabBarItem>, value: Option<usize>) -> Self {
        let value = value.filter(|v| *v < items.len());
        let mut it = Self {
            bar,
            lens,
            at: [0.0; 2],
            width: None,
            surface: None,
            clear_lens: None,
            tint: None,
            blur: None,
            optics: None,
            live: false,
            page: [1.0; 3],
            dark: None,
            accent: None,
            asked: None,
            items,
            value,
            chosen: None,
            surface_seen: None,
            motion: TabBarMotion::new(TabBarSize::default(), 0),
            size: TabBarSize::default(),
            now: None,
            over: false,
            finger: None,
            clicked: None,
            focus: None,
            pointed: false,
            refused: false,
        };
        it.size = it.measure();
        it.motion = TabBarMotion::new(it.size.clone(), value.unwrap_or(0));
        it
    }

    pub fn value(&self) -> Option<usize> {
        self.value
    }

    /// The tab the user has chosen since this was last asked.
    pub fn chosen(&mut self) -> Option<usize> {
        self.chosen.take()
    }

    /// The motion of this frame, while there is any.
    pub fn frame(&self) -> Option<TabBarFrame> {
        self.now
    }

    /// Its box at rest, in page px.
    pub fn rect(&self) -> Rect {
        let n = self.items.len() as f64;
        let wide = self.width.unwrap_or(n * ASKS + 2.0 * ROW_IN);
        Rect::new(self.at[0], self.at[1], wide, TALL)
    }

    /// A tab's box, from the bar's corner.
    fn tab(&self, i: usize) -> Rect {
        let wide = (self.rect().w - 2.0 * ROW_IN) / (self.items.len().max(1)) as f64;
        Rect::new(
            ROW_IN + i as f64 * wide,
            PILL_OVER,
            wide,
            TALL - 2.0 * PILL_OVER,
        )
    }

    fn measure(&self) -> TabBarSize {
        // (`offsetLeft` and `offsetWidth`: whole px.)
        let whole = |v: f64| (v + 0.5).floor();
        TabBarSize {
            w: whole(self.rect().w),
            h: TALL,
            slots: (0..self.items.len())
                .map(|i| {
                    let t = self.tab(i);
                    TabSlot {
                        x: whole(t.x) + whole(t.w) / 2.0,
                        w: whole(t.w) + 2.0 * PILL_OVER,
                        off: self.items[i].disabled,
                    }
                })
                .collect(),
        }
    }

    fn glass(&self) -> Surface {
        let own = self.tint.is_some() || self.blur.is_some() || self.optics.is_some();
        self.surface.unwrap_or(if own {
            Surface::Liquid
        } else {
            Surface::Hybrid
        })
    }

    fn is_dark(&self) -> bool {
        self.dark.unwrap_or(luminance(self.page) <= 0.5)
    }

    fn accent(&self) -> Rgba {
        self.accent.unwrap_or(ACCENT[usize::from(self.is_dark())])
    }

    fn pill_color(&self) -> Rgba {
        match (self.is_dark(), self.glass() == Surface::Liquid) {
            (false, _) => [0.0, 0.0, 0.0, 0.075],
            (true, false) => [0.0, 0.0, 0.0, 0.34],
            (true, true) => [1.0, 1.0, 1.0, 0.12],
        }
    }

    fn pill_height(&self, f: &TabBarFrame) -> f64 {
        (self.size.h - 2.0 * PILL_OVER + f.grow) * f.sy
    }

    /// Where the bar rests in the window, its pull left out: as the glass takes it, in whole px about the same middle.
    fn rest_at(&self) -> [f64; 2] {
        let [x, y] = self.rect().middle();
        [x - self.size.w / 2.0, y - self.size.h / 2.0]
    }

    /// Still until now: the bar may have changed size since it last moved.
    fn measure_again(&mut self, i: usize) {
        if self.now.is_none() {
            self.size = self.measure();
            self.motion.layout(self.size.clone());
            self.motion.rest(i);
        }
    }

    /// The selection goes to the tab that is the value now (`selectRef`).
    fn select(&mut self, still: bool) {
        let Some(i) = self.value else { return };
        if self.motion.held() || i == self.motion.selected() {
            return;
        }
        if still {
            self.motion.rest(i);
            self.now = None;
            return;
        }
        self.measure_again(self.motion.selected());
        self.motion.select(i);
        self.now = self.now.or(Some(TabBarFrame::default()));
    }

    /// Chosen from outside: the pill slides there, and stays a pill.
    pub fn set_value(&mut self, value: Option<usize>, still: bool) {
        let value = value.filter(|v| *v < self.items.len());
        if value != self.value {
            self.value = value;
            self.select(still);
        }
    }

    pub fn set_items(&mut self, items: Vec<TabBarItem>) {
        self.items = items;
        self.value = self.value.filter(|v| *v < self.items.len());
        self.size = self.measure();
        self.motion = TabBarMotion::new(self.size.clone(), self.value.unwrap_or(0));
        (self.now, self.finger) = (None, None);
    }

    /// A choice of the user's (the click of a tab). False: its owner has turned it down.
    fn choose(&mut self, i: usize, still: bool) -> bool {
        let free = self.items.get(i).is_some_and(|o| !o.disabled);
        if !free || self.value == Some(i) {
            return true;
        }
        if self.asked.as_mut().is_some_and(|ask| !ask(i)) {
            return false;
        }
        self.chosen = Some(i);
        self.set_value(Some(i), still);
        true
    }

    /// The keyboard's focus comes (to the chosen tab), or goes.
    pub fn focus(&mut self, on: bool) {
        let first = self.items.iter().position(|o| !o.disabled);
        self.focus = on.then(|| self.value.or(first)).flatten();
        self.pointed = false;
    }

    /// The tab that has the focus.
    pub fn focused(&self) -> Option<usize> {
        self.focus
    }

    /// The tab the pointer is on, as the browser finds it ([`Rect::hit`]): at the edge of two, the upper one.
    fn tab_under(&self, at: [f64; 2], engine: &Engine) -> Option<usize> {
        let carry = engine.views.get(&self.bar)?.carry();
        (0..self.items.len()).rfind(|i| {
            let t = self.tab(*i);
            let on = Rect::new(self.at[0] + t.x, self.at[1] + t.y, t.w, t.h);
            on.hit(&[t.w.min(t.h) / 2.0; 4], &carry, at)
        })
    }

    /// The glass of the lens on this frame (`lens` of the original).
    fn look(&self, dark_glass: bool) -> Option<Lens> {
        let f = self.now.filter(|f| f.up >= 0.002)?;
        let (h, size) = (self.pill_height(&f), &self.size);
        let clear = self.clear_lens.unwrap_or(self.glass() == Surface::Liquid);
        let up = f.up.max(1e-4);
        let surface = self.surface_seen.unwrap_or([1.0; 3]);
        let [left, top] = self.rest_at();
        Some(Lens {
            left: -PAD[0],
            top: -PAD[1],
            width: size.w + 2.0 * PAD[0],
            height: size.h + PAD[1] + PAD[2],
            room: [0.0; 2],
            // (Shaded as the lens of Tabs is when open: designed for one 120 units tall over an option of 80.)
            unit: (size.h - 2.0 * PILL_OVER) / 80.0,
            cx: PAD[0] + f.x,
            cy: PAD[1] + size.h / 2.0,
            hx: f.w / 2.0,
            hy: h / 2.0,
            radius: 999.0,
            corners: None,
            body_x: 0.0,
            droplet: Droplet::default(),
            droplets: Vec::new(),
            blob: None,
            face: (!clear)
                .then(|| surface::face(Surface::Frosted, [f.w, h], dark_glass, false, 0.5)),
            frame: None,
            bevel: 62.0 * SHADE,
            band: 0.0,
            shadow: 0.12,
            shadow_softness: 34.0 * SHADE,
            shadow_offset: 22.0 * SHADE,
            shadow_flush: false,
            strength: up,
            color: surface,
            surface,
            edge_clear: 0.0,
            border: None,
            border_alpha: 1.0,
            border_width: 1.0,
            outline: None,
            refraction: Some(Refraction {
                refract: 0.0,
                magnify: 0.0,
                dispersion: 0.0,
                blur_center: 0.0,
                blur_edge: 0.0,
                frost: 0.0,
                blur: 0.0,
                blur_mix: 1.0,
                radial: 0.0,
                bezel: None,
                tab: Some(Tab {
                    lift: up,
                    size: f.size,
                    zoom: 1.0 + MAGNIFY * f.size,
                    dark: dark_glass,
                    px: 1.0,
                }),
            }),
            reflection: Some(size.h),
            tune: Tuning::default(),
            cursor_light: true,
            pointer_light: true,
            glow: None,
            screen: [
                left + f.pull[0] + size.w / 2.0 + (f.x - size.w / 2.0) * f.scale[0],
                top + f.pull[1] + size.h / 2.0,
            ],
            scale: 1.0,
            stretched: f.scale,
            // (The canvas hangs on the bar's own left edge, which may lie between two px.)
            aside: [(self.rect().w - size.w) / 2.0, 0.0],
            lifted: 0.0,
        })
    }

    /// The icon and the word of every tab, moved by `by`.
    fn labels(&self, by: [f64; 2], ink: impl Fn(usize) -> Rgba, scene: &mut Scene) {
        for (i, item) in self.items.iter().enumerate() {
            let t = self.tab(i);
            let color = ink(i);
            let middle = by[0] + t.x + t.w / 2.0;
            // (`pt-px`, and a pixel between the icon and its word.)
            let top = by[1] + t.y + 1.0 + (t.h - 1.0 - (ICON + 1.0 + LINE)) / 2.0;
            if let Some(icon) = &item.icon {
                let [w, h] = icon.size;
                let at = [middle - w / 2.0, top + (ICON - h) / 2.0];
                icon.paint(at, color, scene);
            }
            let [w, h] = item.label.size;
            let at = [middle - w / 2.0, top + ICON + 1.0 + (LINE - h) / 2.0];
            item.label.paint(at, color, scene);
        }
    }

    /// The selection comes and goes with a held pointer that leaves the bar: what is lit follows.
    fn hover(&mut self, over: bool, engine: &mut Engine) {
        if over != self.over {
            self.over = over;
            if over {
                engine.enter(self.lens);
            } else {
                engine.leave(self.lens);
                // (A glass layer is read again when the pointer leaves it, also one that holds still.)
                if let Some(v) = engine.views.get_mut(&self.bar) {
                    v.read = v.read.wrapping_add(1);
                }
            }
        }
    }

    fn moving(&self) -> bool {
        self.now.is_some_and(|f| f.up >= COVERS)
    }
}

impl Component for GlassTabBar {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        let still = engine.still;
        let hit = |at| engine.views.get(&self.bar).is_some_and(|v| v.hit(at));
        match *event {
            Event::Move(at) => {
                let over = hit(at);
                engine.pointer(at);
                self.hover(over, engine);
                if let Some(rest) = self.finger {
                    self.motion.drag_to([at[0] - rest[0], at[1] - rest[1]]);
                }
                true
            }
            Event::Gone => {
                engine.pointer_gone();
                self.hover(false, engine);
                true
            }
            Event::Down(at) => {
                if !hit(at) {
                    engine.pointer(at);
                    self.focus = None;
                    return false;
                }
                // The bar takes its share of the flash, and the lens the soft light beneath it.
                engine.down(self.bar, at, None);
                engine.down(self.lens, at, None);
                self.over = true;
                self.pointed = true;
                let on = self.tab_under(at, engine);
                self.focus = on.filter(|i| !self.items[*i].disabled);
                if still {
                    self.clicked = on;
                    return true;
                }
                self.measure_again(self.value.unwrap_or(0));
                let rest = self.rest_at();
                if self.motion.press([at[0] - rest[0], at[1] - rest[1]]) {
                    self.finger = Some(rest);
                    self.now = self.now.or(Some(TabBarFrame::default()));
                }
                true
            }
            Event::Up(at) => {
                engine.up();
                if self.finger.take().is_some() {
                    let i = self.motion.release(true);
                    // (That tab is clicked: it has the focus then, whether its owner lets it be chosen or not.)
                    if self.value != Some(i) && !self.items[i].disabled {
                        self.focus = Some(i);
                    }
                    self.refused |= !self.choose(i, still);
                } else if let Some(i) = self.clicked.take()
                    && self.tab_under(at, engine) == Some(i)
                {
                    self.choose(i, still);
                }
                true
            }
            Event::Key { key, down, shift } => {
                // (On the window in the original: Tab is pressed before the bar has the focus.)
                self.pointed &= !down;
                let Some(from) = self.focus.filter(|_| down && !shift) else {
                    return false;
                };
                let n = self.items.len();
                let to = match key {
                    Key::Right => (from + 1) % n,
                    Key::Left => (from + n - 1) % n,
                    Key::Home => 0,
                    Key::End => n - 1,
                    Key::Enter | Key::Space => from,
                    _ => return false,
                };
                // (A disabled tab can have the focus, so that it can be read, but is not chosen.)
                self.focus = Some(to);
                self.choose(to, still);
                true
            }
            _ => false,
        }
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        let size = self.measure();
        if size != self.size {
            self.size = size;
            self.motion.layout(self.size.clone());
            if self.now.is_none() {
                self.motion.rest(self.motion.selected());
            }
        }
        if tick.still && self.now.is_some() {
            self.motion.release(false);
            self.motion.rest(self.value.unwrap_or(0));
            (self.now, self.finger) = (None, None);
        }
        if self.now.is_some() {
            self.now = Some(self.motion.step(tick.dt)).filter(|f| f.moving);
        }
        let moving = self.now.is_some();
        if std::mem::take(&mut self.refused) {
            self.select(tick.still);
        }

        let surface = self.glass();
        let mut make = Make {
            surface,
            floating: true,
            tint: self.tint.unwrap_or(0.6),
            blur: self.blur.unwrap_or(0.0),
            covers: surface == Surface::Liquid && self.tint.is_none() && self.blur.is_none(),
            swell: false,
            flash: FLASH,
            slack: [SLACK; 2],
            fixed_width: true,
            optics: Optics {
                pointer_light: false,
                ..Optics::default()
            },
            ..Make::default()
        };
        if let Some(own) = &self.optics {
            make.optics = own.clone();
        }
        let at = self.rect();
        let host = Host::of(at, [TALL / 2.0; 4], self.page);
        let still_glass = Make {
            swell: false,
            ..Make::default()
        };
        for (id, make) in [(self.bar, make), (self.lens, still_glass)] {
            let view = engine
                .views
                .entry(id)
                .or_insert_with(|| View::new(make.clone()));
            (view.make, view.pull) = (make, false);
            (view.host, view.wide, view.visible) = (Some(host), Some(at.w), true);
        }
        if let Some(bar) = engine.views.get_mut(&self.bar) {
            bar.layer.room = STRETCH;
            bar.stretched = Some(self.now.map_or_else(Stretch::default, |f| Stretch {
                x: f.pull[0],
                y: f.pull[1],
                sx: f.scale[0],
                sy: f.scale[1],
            }));
        }
        if let Some(lens) = engine.views.get_mut(&self.lens) {
            (lens.own, lens.inside) = (false, Some(self.bar));
        }
        moving
    }

    fn shape(&mut self, engine: &mut Engine) {
        let dark = engine
            .views
            .get(&self.bar)
            .is_some_and(|v| v.layer.tone(&v.make, self.page));
        let lens = self.look(dark);
        if lens.is_some() {
            let [r, g, b] = self.page;
            self.surface_seen = Some(rgb(resolved([r, g, b, 1.0])));
        }
        if let Some(view) = engine.views.get_mut(&self.lens) {
            view.lens = lens;
        }
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let Some(view) = engine.views.get(&self.bar) else {
            return;
        };
        if self.live {
            scene.live.insert(self.bar);
            scene.live.insert(self.lens);
        }
        let (at, tone) = (self.rect(), view.layer.tone(&view.make, self.page));
        let base = INK[usize::from(tone)];
        let accent = self.accent();
        let faint = |[r, g, b, a]: Rgba, i: usize| {
            let off = self.items[i].disabled;
            [r, g, b, if off { a * OFF } else { a }]
        };
        scene.within(Owner::Host(self.bar), |s| {
            s.glass(self.bar);
            let carried = Group {
                matrix: view.carry(),
                ..Group::default()
            };
            s.group(carried, |s| {
                // The resting selection: while it moves its place is the motion's, and it fades as the lens takes over.
                if let Some(i) = self.value {
                    let [r, g, b, a] = self.pill_color();
                    let (pill, share) = match &self.now {
                        Some(f) => {
                            let h = self.pill_height(f);
                            let of = Rect::new(
                                at.x + fixed(f.x - f.w / 2.0, 2),
                                at.y + fixed((self.size.h - h) / 2.0, 2),
                                fixed(f.w, 2),
                                fixed(h, 2),
                            );
                            (of, fixed(1.0 - f.up, 3))
                        }
                        None => {
                            let t = self.tab(i);
                            let of = Rect::new(
                                at.x + t.x - PILL_OVER,
                                at.y + t.y,
                                t.w + 2.0 * PILL_OVER,
                                t.h,
                            );
                            (of, 1.0)
                        }
                    };
                    let round = pill.w.min(pill.h) / 2.0;
                    s.fill(pill, round, [r, g, b, a * share]);
                }
                if let Some(i) = self.focus.filter(|_| !self.pointed) {
                    let t = self.tab(i);
                    s.items.push(Item::Shadow {
                        of: Rect::new(at.x + t.x, at.y + t.y, t.w, t.h),
                        corners: [t.w.min(t.h) / 2.0; 4],
                        by: [0.0; 2],
                        blur: 0.0,
                        spread: 2.0,
                        color: faint(RING, i),
                        inset: true,
                    });
                }
                let own = |i| {
                    let marked = self.value == Some(i) && !self.moving();
                    faint(if marked { accent } else { base }, i)
                };
                self.labels(self.at, own, s);
            });
            if let Some(f) = &self.now {
                let shown = Group {
                    opacity: fixed((f.up / COVERS).min(1.0), 3),
                    ..Group::default()
                };
                s.within(Owner::Host(self.lens), |s| {
                    s.group(shown, |s| s.glass(self.lens));
                });
            }
        });
        let drawn = engine.views.get(&self.lens).and_then(|v| v.lens.as_ref());
        if let (Some(m), Some(f)) = (drawn, &self.now) {
            let (mut back, mut front) = (Scene::default(), Scene::default());
            let [r, g, b] = self.page;
            back.fill(Rect::new(0.0, 0.0, m.width, m.height), 0.0, [r, g, b, 1.0]);
            back.items.push(Item::Page(1.0));
            back.glass(self.bar);
            if f.up < 1.0 {
                let h = self.pill_height(f);
                let pill = Rect::new(
                    PAD[0] + f.x - f.w / 2.0,
                    PAD[1] + (self.size.h - h) / 2.0,
                    f.w,
                    h,
                );
                let [r, g, b, a] = self.pill_color();
                back.fill(pill, f.w.min(h) / 2.0, [r, g, b, a * (1.0 - f.up)]);
            }
            // The labels are bent by themselves: the lens magnifies them, and not the bar.
            self.labels([PAD[0], PAD[1]], |_| accent, &mut front);
            scene.fronts.insert(self.lens, front.items);
            scene.backs.insert(self.lens, back.items);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(off: &[usize]) -> (GlassTabBar, Engine) {
        let items = (0..4).map(|i| TabBarItem {
            icon: None,
            label: Words::whole(0, [30.0, 14.0], "word"),
            disabled: off.contains(&i),
        });
        let mut bar = GlassTabBar::new(1, 2, items.collect(), Some(0));
        bar.at = [100.0, 50.0];
        let mut engine = Engine::default();
        run(&mut bar, &mut engine, 0.0, 30);
        (bar, engine)
    }

    fn run(b: &mut GlassTabBar, e: &mut Engine, from: f64, frames: u32) {
        for i in 0..frames {
            e.frame_with(from + f64::from(i) / 60.0, &mut [&mut *b]);
        }
    }

    fn key(b: &mut GlassTabBar, e: &mut Engine, key: Key) {
        let (down, shift) = (true, false);
        b.event(&Event::Key { key, down, shift }, e);
    }

    fn middle(b: &GlassTabBar, i: usize) -> [f64; 2] {
        let t = b.tab(i);
        [b.at[0] + t.x + t.w / 2.0, b.at[1] + t.y + t.h / 2.0]
    }

    /// A disabled tab takes the focus, so that it can be read, and is not chosen.
    #[test]
    fn arrows_stop_on_a_disabled_tab() {
        let (mut b, mut e) = bar(&[1]);
        b.focus(true);
        key(&mut b, &mut e, Key::Right);
        assert_eq!((b.value(), b.focused()), (Some(0), Some(1)));
        key(&mut b, &mut e, Key::Right);
        assert_eq!(b.value(), Some(2));
        key(&mut b, &mut e, Key::End);
        key(&mut b, &mut e, Key::Right);
        assert_eq!(b.value(), Some(0));
    }

    /// Nothing to choose from, or nothing that may be chosen.
    #[test]
    fn with_no_tabs_nothing_happens() {
        let bare = GlassTabBar::new(1, 2, Vec::new(), Some(3));
        let (full, _) = bar(&[0, 1, 2, 3]);
        for mut b in [bare, full] {
            let mut e = Engine::default();
            let was = b.value();
            run(&mut b, &mut e, 0.0, 3);
            b.focus(true);
            for k in [Key::Right, Key::Left, Key::Home, Key::End, Key::Space] {
                key(&mut b, &mut e, k);
            }
            let r = b.rect();
            b.event(&Event::Down([r.x + 20.0, r.y + 20.0]), &mut e);
            run(&mut b, &mut e, 0.1, 30);
            b.event(&Event::Move([r.x + 400.0, r.y]), &mut e);
            run(&mut b, &mut e, 0.7, 30);
            b.event(&Event::Up([r.x + 400.0, r.y]), &mut e);
            run(&mut b, &mut e, 1.3, 30);
            b.paint(&e, &mut Scene::default());
            assert_eq!((b.value(), b.chosen()), (was, None));
        }
    }

    /// The lens takes the page's colour with its first picture of it, which is made after the lens itself.
    #[test]
    fn the_first_lens_is_white() {
        let (mut b, mut e) = bar(&[]);
        b.page = [0.0; 3];
        b.event(&Event::Down(middle(&b, 2)), &mut e);
        let mut seen = Vec::new();
        for i in 0..10 {
            run(&mut b, &mut e, 1.0 + f64::from(i) / 60.0, 1);
            seen.extend(e.views[&2].lens.as_ref().map(|m| m.surface));
        }
        assert_eq!(seen[..2], [[1.0; 3], [0.0; 3]]);
    }

    /// Turned down by its owner, the selection goes back to where it was.
    #[test]
    fn a_refused_choice_goes_back() {
        let (mut b, mut e) = bar(&[]);
        b.asked = Some(Box::new(|i| i != 2));
        let at = middle(&b, 2);
        b.event(&Event::Down(at), &mut e);
        run(&mut b, &mut e, 1.0, 20);
        b.event(&Event::Up(at), &mut e);
        assert_eq!((b.value(), b.chosen()), (Some(0), None));
        run(&mut b, &mut e, 1.4, 300);
        assert!(b.frame().is_none());
        assert_eq!(b.motion.selected(), 0);
    }

    /// Dragged past the end, the last tab is chosen, and the focus goes there with it.
    #[test]
    fn the_focus_goes_with_what_is_dragged() {
        let (mut b, mut e) = bar(&[]);
        b.event(&Event::Down(middle(&b, 0)), &mut e);
        assert_eq!(b.focused(), Some(0));
        let past = [b.at[0] + b.rect().w + 60.0, middle(&b, 3)[1]];
        for i in 0..30 {
            b.event(&Event::Move(past), &mut e);
            run(&mut b, &mut e, 1.0 + f64::from(i) / 60.0, 1);
        }
        b.event(&Event::Up(past), &mut e);
        assert_eq!((b.value(), b.focused()), (Some(3), Some(3)));
    }

    /// The bar's canvas is stretched with its host, and its glass is drawn as long as at rest.
    #[test]
    fn the_bars_glass_is_stretched_as_it_is() {
        let (mut b, mut e) = bar(&[]);
        let rest = e.views[&1].lens.as_ref().map(|m| m.hx);
        b.event(&Event::Down(middle(&b, 2)), &mut e);
        run(&mut b, &mut e, 1.0, 6);
        let m = e.views[&1].lens.as_ref().expect("its glass");
        assert!(m.stretched[1] > 1.005);
        assert_eq!(Some(m.hx), rest);
    }
}
