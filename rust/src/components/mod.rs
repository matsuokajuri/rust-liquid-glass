//! The components of the kit, one module each. A component holds its own state and motion, keeps the
//! glass it is made of in the shared [`Engine`], and paints itself into a [`Scene`].
//!
//! On every frame [`Engine::frame`] calls [`Component::step`] (springs move), then
//! [`Component::shape`] (the glass of this frame is set), then the light and the melting of
//! neighbours are worked out over all glass, and the caller asks for [`Component::paint`].

pub mod accordion;
pub mod action_button;
pub mod badge;
pub mod button;
pub mod button_group;
pub mod card;
pub mod carousel;
pub mod checkbox;
pub mod counter;
pub mod date_reel;
pub mod dialog;
pub mod dropdown_menu;
pub mod field;
pub mod gather;
pub mod input;
pub mod menu;
pub mod opener;
pub mod parts;
pub mod popover;
pub mod range_slider;
pub mod rows;
pub mod search;
pub mod select;
pub mod slide_to_confirm;
pub mod sweep;
pub mod switch;
pub mod tab_bar;
pub mod tab_bar_motion;
pub mod tabs;
pub mod toast;

use crate::engine::Engine;
use crate::scene::Scene;

/// One frame's time.
#[derive(Clone, Copy, Debug)]
pub struct Tick {
    /// Seconds, from any origin.
    pub now: f64,
    /// Seconds since the last frame, 1/30 at most.
    pub dt: f64,
    /// `prefers-reduced-motion`: every spring is at its target.
    pub still: bool,
}

/// What the user does. Places are in the page's CSS px.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Move([f64; 2]),
    /// The pointer has left the page.
    Gone,
    Down([f64; 2]),
    Up([f64; 2]),
    /// Where the pointer is, and how far it turned.
    Wheel([f64; 2], [f64; 2]),
    Key {
        key: Key,
        down: bool,
        shift: bool,
    },
    /// Text typed or pasted.
    Text(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Space,
    Escape,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
}

pub trait Component {
    /// Something the user did, before the frame that shows it. True: a frame is wanted.
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool;
    /// Moves on by one frame; true while anything still moves.
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool;
    /// Something of it still moves that is no business of the engine: what the original leaves to CSS runs while the
    /// engine sleeps, and a frame is wanted all the same.
    fn waits(&self) -> bool {
        false
    }
    /// Sets the glass it draws itself (`View::own` is false) for this frame.
    fn shape(&mut self, _engine: &mut Engine) {}
    /// What it paints, from back to front.
    fn paint(&self, engine: &Engine, scene: &mut Scene);
}
