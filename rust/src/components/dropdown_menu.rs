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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Words;

    fn rows() -> Vec<Row> {
        let words = |says: &str| Words::whole(0, [60.0, 22.5], says);
        vec![Row::item(words("Copy")), Row::item(words("Paste"))]
    }

    /// The surface's box once it is open and at rest.
    fn opened(mut m: GlassDropdownMenu, on: [f64; 2]) -> Rect {
        let mut e = Engine::default();
        (e.dpr, e.window) = (1.0, [900.0, 700.0]);
        for event in [Event::Move(on), Event::Down(on), Event::Up(on)] {
            e.frame_with(0.0, &mut [&mut m]);
            m.event(&event, &mut e);
        }
        for i in 1..=300 {
            e.frame_with(f64::from(i) * 0.01, &mut [&mut m]);
        }
        assert!(m.menu.is_open());
        m.menu.opener.sheet(&e).unwrap()
    }

    #[test]
    fn it_hangs_below_its_button_or_lies_over_it() {
        let face = || vec![Piece::Icon(0, 1.0)];
        let menu = || GlassDropdownMenu::new(1, 2, [300.0, 200.0], face(), rows());
        let button = menu().menu.opener.at;
        let below = opened(menu(), button.middle());
        assert_eq!(below.y, button.bottom() + OFF);
        assert!((below.middle()[0] - button.middle()[0]).abs() < 1.0);
        let over = opened(menu().over(Over::Center), button.middle());
        assert!((over.middle()[1] - button.middle()[1]).abs() < 1.0);
        assert_eq!((over.w, over.h), (below.w, below.h));
    }

    #[test]
    fn it_opens_out_of_a_whole_group_by_one_of_its_items() {
        let group = Rect::new(300.0, 200.0, 200.0, 40.0);
        let mut opener = Opener::new(1, 2, group, Opening::Stretch);
        opener.button = Some(Rect::new(400.0, 200.0, 50.0, 40.0));
        let m = GlassDropdownMenu::out_of(opener, Vec::new(), rows());
        let sheet = opened(m, [425.0, 220.0]);
        assert_eq!(sheet.y, group.bottom() + OFF);
    }
}
