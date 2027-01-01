//! `GlassCard` (glass-card.tsx): a card made of glass. What the caller puts on it sits on glass that softens or bends
//! what lies behind, and answers it, so text stays readable. The glass stays still under the pointer: a card holds
//! content, it is not a button. A press is not lit either.
//!
//! What answers the page needs to be told what is there: hand a [`Levels`] of the picture behind the card to
//! [`GlassCard::read`], at most every [`READ_EVERY`](crate::adapt::READ_EVERY) seconds.

use super::parts::{ink, inside};
use super::{Component, Event, Tick};
use crate::adapt::Levels;
use crate::engine::{Engine, Id, View};
use crate::layer::{Host, Optics, Painted};
use crate::makes::CardLook;
use crate::scene::{Group, Item, Owner, Rect, Rgba, Scene};
use crate::view::Rgb;

/// `rounded-[28px]`, unless you bring your own.
pub const CORNERS: f64 = 28.0;

/// The card's drop shadow (SHADOW): two soft layers under it, so that it reads the same at every size. How far down,
/// how soft, and how dark.
const SHADOW: [[f64; 3]; 2] = [[16.5, 36.0, 0.08], [26.4, 55.9, 0.08]];

/// Lays the card's shadow under a box, and `deeper` ones under that.
pub(crate) fn shadow(of: Rect, corners: f64, deeper: &[[f64; 3]], scene: &mut Scene) {
    scene.items.push(Item::Open(Box::new(Group {
        alone: true,
        ..Group::default()
    })));
    for [down, blur, clear] in deeper.iter().chain(SHADOW.iter().rev()).copied() {
        scene.items.push(Item::Shadow {
            of,
            corners: [corners; 4],
            by: [0.0, down],
            blur,
            spread: 0.0,
            color: [0.0, 0.0, 0.0, clear],
            inset: false,
        });
    }
    scene.items.push(Item::Close);
}

pub struct GlassCard {
    pub id: Id,
    /// Its box on the page, its 1 px of border counted in.
    pub at: Rect,
    pub corners: [f64; 4],
    /// Which glass: `surface`, `tintAmount`, `tintColor`, `adaptive`, `tint`, `blur`, and the colours of a tinted one.
    pub look: CardLook,
    /// The last word on its glass on a light page (false) or a dark one (true): your `optics`.
    pub optics: Option<fn(&mut Optics, bool)>,
    /// `material="tinted"`: the colour of its text. Clear glass has that of its own tone.
    pub ink: Option<Rgba>,
    /// Something moves behind it: what is there is pictured anew on every frame.
    pub live: bool,
    /// The colour of the page under it.
    pub page: Rgb,
    visible: bool,
    over: bool,
}

impl GlassCard {
    pub fn new(id: Id, at: Rect) -> Self {
        Self {
            id,
            at,
            corners: [CORNERS; 4],
            look: CardLook::default(),
            optics: None,
            ink: None,
            live: false,
            page: [1.0; 3],
            visible: true,
            over: false,
        }
    }

    /// Of this make.
    pub fn with(mut self, look: CardLook) -> Self {
        self.look = look;
        self
    }

    /// Glass painted in a colour of its own (`material="tinted"` and a `bg-*` class).
    pub fn tinted(mut self, fill: Rgba, ink: Rgba) -> Self {
        self.look.painted = Some(Painted { fill, border: None });
        self.ink = Some(ink);
        self
    }

    /// How wide the border is that clear glass has and that cannot be seen once the glass is drawn: the card's padding
    /// starts inside it.
    pub fn border(&self) -> f64 {
        if self.look.painted.is_some() {
            0.0
        } else {
            1.0
        }
    }

    /// The box its content is laid out in, `padding` px in from the card's own.
    pub fn inside(&self, padding: f64) -> Rect {
        self.at.grown(-self.border() - padding)
    }

    /// What lies behind it, for glass that answers its page. True: it changes by it.
    pub fn read(&self, levels: Levels, engine: &mut Engine) -> bool {
        let view = engine.views.get_mut(&self.id);
        view.is_some_and(|v| v.layer.read(levels))
    }

    /// Whether its glass is dark, its text light.
    pub fn dark(&self, engine: &Engine) -> bool {
        let view = engine.views.get(&self.id);
        view.is_some_and(|v| v.layer.tone(&v.make, self.page))
    }

    /// The colour of its text (`currentColor`).
    pub fn color(&self, engine: &Engine) -> Rgba {
        self.ink.unwrap_or_else(|| {
            let [r, g, b] = ink(self.dark(engine));
            [r, g, b, 1.0]
        })
    }

    /// Paints it with what sits on it, which gets the colour of its text. What is painted here is part of the card:
    /// its glass does not picture it.
    pub fn paint_with(
        &self,
        engine: &Engine,
        scene: &mut Scene,
        content: impl FnOnce(&mut Scene, Rgba),
    ) {
        if self.live {
            scene.live.insert(self.id);
        }
        scene.within(Owner::Host(self.id), |s| {
            if self.look.casts(self.dark(engine)) {
                shadow(self.inside(0.0), self.corners[0], &[], s);
            }
            s.glass(self.id);
            content(s, self.color(engine));
        });
    }
}

impl GlassCard {
    fn hover(&mut self, over: bool, engine: &mut Engine) {
        if std::mem::replace(&mut self.over, over) == over {
            return;
        }
        if over {
            engine.enter(self.id);
        } else {
            engine.leave(self.id);
        }
    }
}

impl Component for GlassCard {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        // (The rim of a `hybrid` card leans to the pointer, wherever that is.)
        match *event {
            Event::Move(at) => {
                engine.pointer(at);
                self.hover(inside(self.at, self.corners[0], at), engine);
            }
            Event::Gone => {
                engine.pointer_gone();
                self.hover(false, engine);
            }
            Event::Down(at) if engine.within(self.id, at) => engine.down(self.id, at, None),
            Event::Up(_) => engine.up(),
            _ => return false,
        }
        true
    }

    fn step(&mut self, _tick: Tick, engine: &mut Engine) -> bool {
        let dark_page = crate::surface::luminance(self.page) <= 0.5;
        let mut make = self.look.make(dark_page);
        if let Some(own) = self.optics {
            own(&mut make.optics, dark_page);
        }
        let view = engine
            .views
            .entry(self.id)
            .or_insert_with(|| View::new(make.clone()));
        (view.make, view.visible, view.pull) = (make, self.visible, false);
        view.blind = true;
        view.host = Some(Host::of(self.at, self.corners, self.page));
        (view.wide, view.tall) = (Some(self.at.w), Some(self.at.h));
        // (It draws for as long as it is on the screen.)
        self.live
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        self.paint_with(engine, scene, |_, _| ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::Surface;

    fn card(look: CardLook) -> (GlassCard, Engine) {
        let (mut card, mut engine) = (
            GlassCard::new(1, Rect::new(10.0, 10.0, 200.0, 100.0)).with(look),
            Engine::default(),
        );
        engine.frame_with(0.0, &mut [&mut card]);
        (card, engine)
    }

    #[test]
    fn faces_with_a_shadow_of_their_own_cast_no_other() {
        for (surface, more) in [
            (Surface::Frosted, 0),
            (Surface::Clear, 0),
            (Surface::Liquid, 2),
        ] {
            let (card, engine) = card(CardLook {
                surface,
                ..CardLook::default()
            });
            let mut scene = Scene::default();
            card.paint(&engine, &mut scene);
            let all = scene.items.iter();
            let shadows = all.filter(|i| matches!(i, Item::Shadow { .. })).count();
            assert_eq!(shadows, more, "{surface:?}");
        }
    }

    /// A strong colour decides what its text looks like, whatever lies behind.
    #[test]
    fn dark_glass_has_light_text() {
        let (card, engine) = card(CardLook {
            color: Some(([0.0, 0.2, 0.6], 0.7)),
            ..CardLook::default()
        });
        assert_eq!(card.color(&engine), [1.0; 4]);
    }

    /// The glass takes no swell, so nothing of a press is left on it.
    #[test]
    fn a_press_leaves_it_still() {
        let (mut card, mut engine) = card(CardLook::default());
        for e in [Event::Move([50.0; 2]), Event::Down([50.0; 2])] {
            card.event(&e, &mut engine);
        }
        engine.frame_with(0.1, &mut [&mut card]);
        assert!(!engine.lit(1));
        assert_eq!(engine.views[&1].carried().sx, 1.0);
    }
}
