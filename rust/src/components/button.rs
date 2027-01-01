//! `GlassButton` (glass-button.tsx): a button, or a link, that is a drop of glass. It swells under the pointer, grows
//! and clears while pressed, follows a pull a little way, and its label and icon change out of a blur.

use super::{Component, Event, Key, Tick};
use crate::engine::{Engine, Id, View};
use crate::layer::{Host, Make, Painted};
use crate::scene::{Group, Matrix, Owner, Rect, Rgba, Scene, hex};
use crate::spring::Tempo;
use crate::surface::Surface;
use crate::swap::{Shown, Swap};
use crate::view::Rgb;

/// The focus ring of the kit.
pub(crate) const RING: Rgba = hex(0x32_91_ff, 1.0);
/// Text on dark glass, and on light glass (`neutral-900`).
const ON_DARK: Rgba = [1.0; 4];
const ON_LIGHT: Rgba = hex(0x17_17_17, 1.0);
/// What is disabled is this clear.
pub(crate) const DISABLED: f64 = 0.4;
/// `rounded-full`: larger than any glass.
pub const PILL: f64 = 1e9;

/// `material="tinted"`: the colours of the button's own classes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub fill: Rgba,
    /// The fill under the pointer, where it has one (`hover:bg-…`). It cross-fades.
    pub hover: Option<Rgba>,
    /// Width and colour. It counts in the button's width, as in CSS.
    pub border: Option<(f64, Rgba)>,
    /// The text's.
    pub ink: Rgba,
}

impl Colors {
    pub const fn new(fill: Rgba, ink: Rgba) -> Self {
        Self {
            fill,
            hover: None,
            border: None,
            ink,
        }
    }

    pub(crate) fn painted(&self, hovered: bool) -> Painted {
        Painted {
            fill: self.hover.filter(|_| hovered).unwrap_or(self.fill),
            border: self.border.filter(|b| b.0 > 0.0).map(|b| b.1),
        }
    }
}

/// What Button, Action Button and Button Group all say about their glass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Glass {
    /// `None`: `Hybrid`, or `Liquid` where you tint it yourself.
    pub surface: Option<Surface>,
    /// Clear glass: how much tint covers the page behind it (0 to 1).
    pub tint: Option<f64>,
    /// Clear glass: the colour of that tint (`--glass-tint`).
    pub tint_color: Option<Rgb>,
    /// Tinted glass, in these colours.
    pub colors: Option<Colors>,
    /// The page has text right behind the glass: clear glass covers it more, so that its own label can be read.
    /// (The original finds that out by itself as it takes its picture of the page, `found.text` of `drawDom`.)
    pub over_text: bool,
}

impl Glass {
    pub fn tinted(colors: Colors) -> Self {
        Self {
            colors: Some(colors),
            ..Self::default()
        }
    }

    pub(crate) fn make(&self, hovered: bool) -> Make {
        let own = self.tint.is_some() || self.tint_color.is_some();
        let surface = self.surface.unwrap_or(if own {
            Surface::Liquid
        } else {
            Surface::Hybrid
        });
        let mut make = Make {
            surface,
            painted: self.colors.map(|c| c.painted(hovered)),
            tint: self.tint.unwrap_or(0.6),
            covers: surface == Surface::Liquid && self.tint.is_none(),
            ..Make::default()
        };
        make.optics.tint_color = self.tint_color;
        make
    }

    /// The width of the host's border. Clear glass has one too, that cannot be seen once the glass is drawn.
    pub(crate) fn border(&self) -> f64 {
        self.colors.map_or(1.0, |c| c.border.map_or(0.0, |b| b.0))
    }

    /// `currentColor` in it: tinted glass brings its own, clear glass goes by its tone.
    pub(crate) fn ink(&self, view: &View) -> Rgba {
        match (self.colors, view.host) {
            (Some(c), _) => c.ink,
            (_, Some(h)) if view.layer.tone(&view.make, h.surface) => ON_DARK,
            _ => ON_LIGHT,
        }
    }
}

/// How the pointer and the keys are on one host, and what that makes of its glass.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pressing {
    pub over: bool,
    armed: bool,
    key: Option<Key>,
    focused: bool,
    /// The focus came by the keyboard: its ring shows.
    pub ring: bool,
    /// Its host was laid out elsewhere on the last frame.
    shifted: bool,
}

impl Pressing {
    /// What is laid out anew under a resting pointer has a browser look again at what that is on: before the next frame,
    /// and as the last one stands.
    pub fn look(&mut self, engine: &mut Engine, id: Id) {
        if std::mem::take(&mut self.shifted)
            && engine.points()
            && let Some(view) = engine.views.get(&id)
        {
            let over = view.hit(engine.pointing());
            self.hover(over, engine, id);
        }
    }

    /// [`Placed::put`], which may shift it. Whether there is something to look at again.
    pub fn put(&mut self, placed: Placed, id: Id, engine: &mut Engine) -> bool {
        let was = engine.views.get(&id).and_then(|v| v.host);
        placed.put(id, engine);
        let is = engine.views.get(&id).and_then(|v| v.host);
        let at = |h: Option<Host>| h.map(|h| [h.x, h.y, h.w, h.h]);
        self.shifted = was.is_some() && at(was) != at(is);
        self.shifted
    }

    /// One thing the user did. Whether it changes anything, and whether it is a press of the button (a click).
    pub fn event(&mut self, event: &Event, engine: &mut Engine, id: Id, link: bool) -> [bool; 2] {
        let Some(view) = engine.views.get(&id) else {
            return [false; 2];
        };
        let free = !view.disabled;
        match *event {
            Event::Move(at) => {
                let over = view.hit(at);
                engine.pointer(at);
                self.hover(over, engine, id);
                [true, false]
            }
            Event::Gone => {
                engine.pointer_gone();
                self.hover(false, engine, id);
                [true, false]
            }
            Event::Down(at) => {
                let on = view.hit(at);
                if on {
                    engine.down(id, at, None);
                    self.ring = false;
                }
                self.armed = on && free;
                [on, false]
            }
            Event::Up(at) => {
                let click = self.armed && view.hit(at);
                engine.up();
                self.armed = false;
                [true, click]
            }
            Event::Key { key, down, .. }
                if self.focused && matches!(key, Key::Enter | Key::Space) =>
            {
                let again = down && self.key == Some(key);
                if !again {
                    engine.key(id, down);
                }
                let click = match key {
                    Key::Enter => down,
                    _ => !link && !down && self.key == Some(key),
                };
                self.key = down.then_some(key);
                [true, click && free]
            }
            _ => [false; 2],
        }
    }

    fn hover(&mut self, over: bool, engine: &mut Engine, id: Id) {
        if over != self.over {
            self.over = over;
            if over {
                engine.enter(id)
            } else {
                engine.leave(id)
            }
        }
    }

    /// The focus comes, or goes. `ring`: it came by the keyboard.
    pub fn focus(&mut self, on: bool, ring: bool, engine: &mut Engine) {
        if !on {
            engine.blur();
            self.key = None;
        }
        (self.focused, self.ring) = (on, on && ring);
    }
}

/// A host as this frame has it.
pub(crate) struct Placed {
    pub make: Make,
    pub at: Rect,
    pub corners: f64,
    /// The colour of the page under it.
    pub page: Rgb,
    pub pull: bool,
    pub disabled: bool,
    pub over_text: bool,
    /// See [`View::late`].
    pub late: bool,
}

impl Placed {
    /// Tells the host's glass.
    pub fn put(self, id: Id, engine: &mut Engine) {
        let view = engine
            .views
            .entry(id)
            .or_insert_with(|| View::new(Make::default()));
        view.pull = self.pull && self.make.swell;
        if view.disabled != self.disabled {
            view.again();
        }
        (view.make, view.disabled, view.visible) = (self.make, self.disabled, true);
        view.late = self.late;
        view.layer.over_text = Some(self.over_text);
        view.host = Some(Host::of(self.at, [self.corners; 4], self.page));
        (view.wide, view.tall) = (Some(self.at.w), Some(self.at.h));
    }
}

/// The ring round a host that has the keyboard's focus: `outline: 2px solid; outline-offset: 2px`. Glass beside it does not
/// have it in its picture of the page.
pub(crate) fn ring(at: Rect, corners: f64, scene: &mut Scene) {
    let r = corners.min(at.w / 2.0).min(at.h / 2.0);
    scene.within(Owner::Skip, |s| s.line(at.grown(4.0), r + 4.0, 2.0, RING));
}

/// The same on a host that is `carried`: the browser has painted it on a layer of its own, as it has a canvas over it.
pub(crate) fn ring_on(at: Rect, corners: f64, carried: Matrix, scene: &mut Scene) {
    let on = Group {
        matrix: carried,
        layer: Some([at.x - 4.0, at.y - 4.0]),
        ..Group::default()
    };
    scene.group(on, |s| ring(at, corners, s));
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    #[default]
    Medium,
    Large,
    ExtraLarge,
}

impl ButtonSize {
    /// Height, the space between label and icon, the space at each end, and how large an icon is.
    pub const fn measures(self) -> [f64; 4] {
        match self {
            Self::Small => [32.0, 6.0, 16.0, 14.0],
            Self::Medium => [40.0, 8.0, 20.0, 16.0],
            Self::Large => [48.0, 8.0, 24.0, 18.0],
            Self::ExtraLarge => [64.0, 10.0, 32.0, 20.0],
        }
    }
    /// The type its label is set in: font size and line height. Weight 600.
    pub const fn font(self) -> [f64; 2] {
        match self {
            Self::Small => [13.0, 19.5],
            Self::Medium => [14.0, 20.0],
            Self::Large => [15.0, 22.5],
            Self::ExtraLarge => [18.0, 28.0],
        }
    }
}

pub struct GlassButton {
    pub id: Id,
    /// Where its top left corner is at rest.
    pub at: [f64; 2],
    pub size: ButtonSize,
    pub glass: Glass,
    /// The colour of the page under it.
    pub page: Rgb,
    /// Its corners' radius; a pill if not said.
    pub corners: f64,
    /// Its width and the space at its ends, where they are not what its size gives.
    pub width: Option<f64>,
    pub padding: Option<f64>,
    /// The icon stands before the label.
    pub icon_first: bool,
    pub pull: bool,
    pub disabled: bool,
    /// A link (`asChild` on an `<a>`): Space does not press it.
    pub link: bool,
    pub tempo: Option<Tempo>,
    label: Swap,
    icon: Swap,
    pressing: Pressing,
    presses: u32,
    /// It shows something else since the last frame.
    changed: bool,
}

impl GlassButton {
    pub fn new(id: Id, size: ButtonSize, label: Shown) -> Self {
        Self {
            id,
            at: [0.0; 2],
            size,
            glass: Glass::default(),
            page: [1.0; 3],
            corners: PILL,
            width: None,
            padding: None,
            icon_first: false,
            pull: true,
            disabled: false,
            link: false,
            tempo: None,
            label: Swap::new(label),
            icon: Swap::default(),
            pressing: Pressing::default(),
            presses: 0,
            changed: false,
        }
    }

    /// With an icon, before its label or after it.
    pub fn with_icon(mut self, icon: Shown, first: bool) -> Self {
        self.icon = Swap::new(icon);
        self.icon_first = first;
        self
    }

    pub fn set_label(&mut self, label: Shown) {
        self.changed |= *self.label.shown() != label;
        self.label.set(label);
    }

    /// An icon that becomes another comes in out of a blur; one where there was none is there at once.
    pub fn set_icon(&mut self, icon: Shown) {
        self.changed |= *self.icon.shown() != icon;
        if *self.icon.shown() == Shown::Nothing || icon == Shown::Nothing {
            self.icon = Swap::new(icon);
        } else {
            self.icon.set(icon);
        }
    }

    pub fn focus(&mut self, on: bool, ring: bool, engine: &mut Engine) {
        self.pressing.focus(on, ring, engine);
    }

    /// How often it has been pressed since this was last asked.
    pub fn presses(&mut self) -> u32 {
        std::mem::take(&mut self.presses)
    }

    /// Its box at rest, in page px.
    pub fn rect(&self) -> Rect {
        let [tall, _, pad, _] = self.size.measures();
        let border = self.glass.border();
        let wide = self
            .width
            .unwrap_or_else(|| self.content() + 2.0 * (border + self.padding.unwrap_or(pad)));
        Rect::new(self.at[0], self.at[1], wide, tall)
    }

    /// What it shows, from left to right.
    fn parts(&self) -> impl Iterator<Item = &Swap> {
        let (a, b) = if self.icon_first {
            (&self.icon, &self.label)
        } else {
            (&self.label, &self.icon)
        };
        [a, b].into_iter().filter(|s| *s.shown() != Shown::Nothing)
    }

    fn content(&self) -> f64 {
        let gap = self.size.measures()[1];
        let widths = self.parts().map(|s| s.shown().size()[0] + gap).sum::<f64>();
        (widths - gap).max(0.0)
    }
}

impl Component for GlassButton {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        let [wanted, click] = self.pressing.event(event, engine, self.id, self.link);
        self.presses += u32::from(click);
        wanted
    }

    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.pressing.look(engine, self.id);
        let tempo = engine.tempo_of(self.tempo);
        let make = self.glass.make(self.pressing.over);
        let placed = Placed {
            make,
            at: self.rect(),
            corners: self.corners,
            page: self.page,
            pull: self.pull,
            disabled: self.disabled,
            over_text: self.glass.over_text,
            late: true,
        };
        let shifted = self.pressing.put(placed, self.id, engine);
        let changed = std::mem::take(&mut self.changed);
        if let Some(view) = engine.views.get_mut(&self.id) {
            view.wordless = self.label.shown().wordless() && self.icon.shown().wordless();
            if changed {
                view.again();
            }
        }
        self.label.step(tick, tempo) | self.icon.step(tick, tempo) | shifted
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let Some(view) = engine.views.get(&self.id) else {
            return;
        };
        let (at, ink, gap) = (self.rect(), self.glass.ink(view), self.size.measures()[1]);
        let clear = Group {
            opacity: if self.disabled { DISABLED } else { 1.0 },
            ..Group::default()
        };
        scene.within(Owner::Host(self.id), |s| {
            s.group(clear, |s| {
                s.glass(self.id);
                let carried = Group {
                    matrix: view.carry(),
                    ..Group::default()
                };
                s.group(carried, |s| {
                    let mut x = at.x + (at.w - self.content()) / 2.0;
                    for part in self.parts() {
                        let [w, h] = part.shown().size();
                        part.paint([x, at.y + (at.h - h) / 2.0], ink, s);
                        x += w + gap;
                    }
                });
                if self.pressing.ring {
                    ring_on(at, self.corners, view.carry(), s);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Words;

    fn button(engine: &mut Engine) -> GlassButton {
        let label = Shown::Text(Words::whole(1, [60.0, 22.5], "Save"));
        let icon = Shown::Piece(Words::whole(2, [18.0; 2], "disk"));
        let mut b = GlassButton::new(1, ButtonSize::Large, label).with_icon(icon, false);
        engine.frame_with(0.0, &mut [&mut b]);
        b
    }

    #[test]
    fn a_button_is_as_wide_as_what_it_shows() {
        let mut b = button(&mut Engine::default());
        // Label, gap, icon, both ends, and the border that clear glass has in CSS.
        assert_eq!(
            b.rect(),
            Rect::new(0.0, 0.0, 60.0 + 8.0 + 18.0 + 48.0 + 2.0, 48.0)
        );
        b.set_icon(Shown::Nothing);
        b.glass = Glass::tinted(Colors::new([1.0; 4], [0.0; 4]));
        assert_eq!(b.rect().w, 60.0 + 48.0);
    }

    #[test]
    fn a_press_counts_where_it_ends_on_the_button() {
        let mut engine = Engine::default();
        let mut b = button(&mut engine);
        let mut go = |b: &mut GlassButton, all: &[Event]| {
            for e in all {
                b.event(e, &mut engine);
            }
            b.presses()
        };
        let (on, off) = ([60.0, 20.0], [300.0, 20.0]);
        assert_eq!(
            go(&mut b, &[Event::Move(on), Event::Down(on), Event::Up(on)]),
            1
        );
        assert_eq!(
            go(&mut b, &[Event::Down(on), Event::Move(off), Event::Up(off)]),
            0
        );
        // The corner of its box is not on a pill.
        assert_eq!(go(&mut b, &[Event::Down([1.0; 2]), Event::Up([1.0; 2])]), 0);
    }

    #[test]
    fn enter_presses_as_it_goes_down_and_space_as_it_comes_up() {
        let mut engine = Engine::default();
        let mut b = button(&mut engine);
        let key = |key, down| Event::Key {
            key,
            down,
            shift: false,
        };
        b.event(&key(Key::Enter, true), &mut engine);
        assert_eq!(b.presses(), 0, "it has no focus");
        b.focus(true, true, &mut engine);
        b.event(&key(Key::Enter, true), &mut engine);
        assert_eq!(b.presses(), 1);
        b.event(&key(Key::Enter, false), &mut engine);
        b.event(&key(Key::Space, true), &mut engine);
        assert_eq!(b.presses(), 0);
        b.event(&key(Key::Space, false), &mut engine);
        assert_eq!(b.presses(), 1);
        b.link = true;
        b.event(&key(Key::Space, true), &mut engine);
        b.event(&key(Key::Space, false), &mut engine);
        assert_eq!(b.presses(), 0);
    }
}
