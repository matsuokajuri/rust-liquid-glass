//! A menu that comes out of its button like a drop, or that its button turns into. Ported from
//! `glass-dropdown-menu.tsx`; it is the same menu as [`GlassMenu`] in what the pointer and the keys do.
// MIT, https://github.com/bilalgursen/liquid-glass

use super::menu::GlassMenu;
use super::opener::{self, Opener, Piece};
use super::rows::Row;
use super::{Component, Event, Tick};
use crate::engine::{Engine, Id};
use crate::place::{Align, Over, Side};
use crate::popup::Opening;
use crate::scene::{Rect, Scene};

/// `h-10 px-5` of the button, and its border.
const TALL: f64 = 40.0;
const IN: f64 = 21.0;
/// `sideOffset`: 12 px under its button, or none over it.
const OFF: f64 = 12.0;

/// The list, centred on its control unless `menu.align` says otherwise. Its rows arrive one after another, or together
/// where it lies over its control.
pub struct GlassDropdownMenu {
    pub menu: GlassMenu,
}

impl GlassDropdownMenu {
    /// A menu out of a button of its own whose top left corner is at `at`. `trigger` and `panel`: two ids no other
    /// glass has.
    pub fn new(trigger: Id, panel: Id, at: [f64; 2], face: Vec<Piece>, rows: Vec<Row>) -> Self {
        let wide = opener::extent(&face, opener::GAP)[0] + 2.0 * IN;
        let at = Rect::new(at[0], at[1], wide, TALL);
        Self::out_of(
            Opener::new(trigger, panel, at, Opening::Stretch),
            face,
            rows,
        )
    }

    /// Out of any control: with an empty face, out of a whole button group (`asChild`), whose box is the opener's `at`
    /// and whose item is its `button`.
    pub fn out_of(mut opener: Opener, face: Vec<Piece>, rows: Vec<Row>) -> Self {
        opener.opening = Opening::Stretch;
        let mut menu = GlassMenu::out_of(opener, face, rows);
        (menu.align, menu.off) = (Align::Center, OFF);
        Self { menu }
    }

    /// It lies over its control, and the control turns into it. The label goes, and comes back letter by letter.
    #[must_use]
    pub fn over(mut self, over: Over) -> Self {
        let m = &mut self.menu;
        (m.opener.opening, m.spells) = (Opening::Morph, true);
        (m.over, m.off) = (Some(over), 0.0);
        if over == Over::Center {
            m.side = Side::Bottom;
        }
        self
    }

    /// With [`Self::over`]: which way it comes into place. By itself the control is thrown down and the menu comes
    /// down from above; `from: 'bottom'` is the other way up.
    #[must_use]
    pub fn from_bottom(mut self) -> Self {
        self.menu.opener.from_bottom = true;
        self
    }
}

impl Component for GlassDropdownMenu {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        self.menu.event(event, engine)
    }
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.menu.step(tick, engine)
    }
    fn waits(&self) -> bool {
        self.menu.waits()
    }
    fn shape(&mut self, engine: &mut Engine) {
        self.menu.shape(engine);
    }
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        self.menu.paint(engine, scene);
    }
}
