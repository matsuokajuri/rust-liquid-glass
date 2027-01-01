//! Button, Action Button, Button Group.

use liquid_glass::components::Component;
use liquid_glass::components::action_button::{ActionSize, GlassActionButton};
use liquid_glass::components::button::{ButtonSize, Colors, Glass, GlassButton};
use liquid_glass::components::button_group::{Body, GlassButtonGroup, GroupItem, GroupSize, Part};
use liquid_glass::engine::Engine;
use liquid_glass::scene::{Rect, Rgba, Scene, Words, hex};
use liquid_glass::surface::Surface;
use liquid_glass::swap::Shown;

use crate::letters::icons;
use crate::{Kit, Sheet, TOP};

/// How long the action of the action button takes, in seconds.
const WORK: f64 = 2.2;

struct Buttons {
    buttons: Vec<GlassButton>,
    action: GlassActionButton,
    /// When its action is done.
    ends: Option<f64>,
    group: GlassButtonGroup,
    lines: Vec<Words>,
}

pub fn new(mut kit: Kit<'_>) -> Box<dyn Sheet> {
    let page = kit.page;
    let mut x = 40.0;
    let mut buttons = Vec::new();
    for (name, surface, colors) in [
        ("Liquid", Some(Surface::Liquid), None),
        ("Frosted", Some(Surface::Frosted), None),
        ("Hybrid", Some(Surface::Hybrid), None),
        (
            "Tinted",
            None,
            Some(Colors::new(hex(0x003b_82f6, 1.0), [1.0; 4])),
        ),
    ] {
        let label = kit.words(name, 15.0, true);
        let mut b = GlassButton::new(kit.id(), ButtonSize::Large, Shown::Text(label));
        b.at = [x, TOP + 40.0];
        b.page = page;
        b.glass = match colors {
            Some(colors) => Glass::tinted(colors),
            None => Glass { surface, ..b.glass },
        };
        x += b.rect().w + 14.0;
        buttons.push(b);
    }
    let deploy = kit.words("Deploy", 15.0, true);
    let mut action = GlassActionButton::new(kit.id(), ActionSize::Large, Shown::Text(deploy));
    action.pending_label = Some(Shown::Text(kit.words("Deploying…", 15.0, true)));
    action.success_label = Some(Shown::Text(kit.words("Deployed", 15.0, true)));
    action.reset_after = 1.6;
    action.at = [x + 26.0, TOP + 40.0];
    action.page = page;

    let items = [icons::LEFT, icons::NEXT, icons::PLUS, icons::FIND]
        .map(|i| kit.icon("icon", 18.0, i))
        .map(|i| Part::Item(Box::new(GroupItem::new([Shown::Piece(i)]))));
    let body = Body::new(kit.id(), GroupSize::Medium, items);
    let mut group = GlassButtonGroup::new([40.0, TOP + 144.0], body);
    group.page = page;

    let lines = [
        "Glass bends what lies behind it, and lets it through out of focus.",
        "Press a button and hold it: it grows, and light comes in under the pointer.",
        "Pull it away and it follows a little, stretched, and swings back.",
        "Two that lie close melt into one another while one of them is pressed.",
    ]
    .map(|t| kit.words(t, 15.0, false))
    .to_vec();
    Box::new(Buttons {
        buttons,
        action,
        ends: None,
        group,
        lines,
    })
}

impl Sheet for Buttons {
    fn parts(&self) -> Vec<&dyn Component> {
        let buttons = self.buttons.iter().map(|b| b as &dyn Component);
        buttons
            .chain([&self.action as &dyn Component, &self.group])
            .collect()
    }

    fn parts_mut(&mut self) -> Vec<&mut dyn Component> {
        let buttons = self.buttons.iter_mut().map(|b| b as &mut dyn Component);
        buttons
            .chain([&mut self.action as &mut dyn Component, &mut self.group])
            .collect()
    }

    fn live(&mut self, now: f64, engine: &mut Engine) -> bool {
        if self.action.started() {
            self.ends = Some(now + WORK);
        }
        if self.ends.is_some_and(|at| at <= now) {
            self.ends = None;
            self.action.finish(true, engine);
        }
        self.ends.is_some()
    }

    fn scenery(&self, s: &mut Scene, ink: Rgba, _: [f64; 2]) {
        for (x, y, w, h, color, round) in [
            (88.0, 30.0, 84.0, 84.0, 0x0025_63eb, 42.0),
            (300.0, 64.0, 190.0, 18.0, 0x00f5_9e0b, 9.0),
            (560.0, 20.0, 70.0, 70.0, 0x00dc_2626, 16.0),
            (120.0, 136.0, 60.0, 60.0, 0x0016_a34a, 12.0),
            (640.0, 210.0, 170.0, 170.0, 0x000e_a5e9, 85.0),
        ] {
            s.fill(Rect::new(x, TOP + y, w, h), round, hex(color, 1.0));
        }
        for (i, words) in self.lines.iter().enumerate() {
            words.paint([40.0, TOP + 260.0 + 30.0 * i as f64], ink, s);
        }
    }
}
