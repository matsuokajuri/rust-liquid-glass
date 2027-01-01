//! Button, Action Button, Button Group and Counter.

use std::collections::BTreeMap;

use liquid_glass::components::action_button::{ActionSize, GlassActionButton};
use liquid_glass::components::button::{ButtonSize, Colors, Glass, GlassButton};
use liquid_glass::components::button_group::{Body, GlassButtonGroup, GroupItem, GroupSize, Part};
use liquid_glass::components::counter::{GlassCounter, Glyphs};
use liquid_glass::components::{Component, Event, Key, Tick};
use liquid_glass::engine::Engine;
use liquid_glass::scene::{Rect, Rgba, Scene, Words, hex};
use liquid_glass::surface::Surface;
use liquid_glass::swap::Shown;

use crate::letters::icons;
use crate::{Kit, Sheet, TOP};

/// How long the actions take, in seconds.
const WORK: f64 = 2.2;
const BLUE: u32 = 0x0025_63eb;

/// A number is no glass and takes nothing the user does: it only turns, and is painted.
struct Number {
    counter: GlassCounter,
    value: u32,
    at: [f64; 2],
    ink: Rgba,
}

impl Number {
    fn add(&mut self, by: i32, now: f64) {
        self.value = self.value.saturating_add_signed(by);
        self.counter
            .set(f64::from(self.value), &written(self.value), now);
    }
}

impl Component for Number {
    fn event(&mut self, _: &Event, _: &mut Engine) -> bool {
        false
    }
    fn step(&mut self, tick: Tick, _: &mut Engine) -> bool {
        self.counter.step(tick)
    }
    fn paint(&self, _: &Engine, scene: &mut Scene) {
        self.counter.paint(self.at, self.ink, scene);
    }
}

/// With a comma before the thousands.
fn written(value: u32) -> String {
    match value {
        0..1000 => value.to_string(),
        _ => format!("{},{:03}", value / 1000, value % 1000),
    }
}

/// An action button, when its action is done, and whether that goes wrong.
struct Action {
    button: GlassActionButton,
    ends: Option<f64>,
    fails: bool,
}

struct Buttons {
    buttons: Vec<GlassButton>,
    /// The one of them that says whether all is saved, and its two labels.
    save: usize,
    saved: bool,
    labels: [Shown; 2],
    actions: [Action; 2],
    groups: [GlassButtonGroup; 4],
    number: Number,
    lines: Vec<([f64; 2], Words)>,
    /// Which one has the keyboard: the buttons, the actions and the groups, counted in this order.
    focused: Option<usize>,
}

pub fn new(mut kit: Kit<'_>) -> Box<dyn Sheet> {
    let mut buttons = Vec::new();
    // Every kind of glass.
    let blue = Colors {
        hover: Some(hex(0x001d_4ed8, 1.0)),
        ..Colors::new(hex(BLUE, 1.0), [1.0; 4])
    };
    let kind = |surface| Glass {
        surface: Some(surface),
        ..Glass::default()
    };
    let violet = Glass {
        tint_color: Some([0.486, 0.227, 0.929]),
        ..Glass::default()
    };
    let mut x = 40.0;
    for (name, glass) in [
        ("Liquid", kind(Surface::Liquid)),
        ("Frosted", kind(Surface::Frosted)),
        ("Hybrid", kind(Surface::Hybrid)),
        ("Violet", violet),
        ("Blue", Glass::tinted(blue)),
        ("Disabled", Glass::default()),
    ] {
        let mut b = button(&mut kit, name, ButtonSize::Large, [x, 24.0]);
        b.glass = glass;
        b.disabled = name == "Disabled";
        x += b.rect().w + 14.0;
        buttons.push(b);
    }
    // Every size, with an icon or without. Two that lie close are one body while one of them is pressed.
    let mut x = 40.0;
    for (name, size, icon, first) in [
        ("Small", ButtonSize::Small, None, false),
        ("Next", ButtonSize::Medium, Some(icons::NEXT), false),
        ("Play", ButtonSize::Large, Some(icons::PLAY), true),
        ("New project", ButtonSize::ExtraLarge, None, false),
    ] {
        let [tall, _, _, px] = size.measures();
        let mut b = button(&mut kit, name, size, [x, 128.0 - tall / 2.0]);
        if let Some(lines) = icon {
            b = b.with_icon(Shown::Piece(kit.icon(name, px, lines)), first);
        }
        if name == "New project" {
            b.corners = 18.0;
        }
        x += b.rect().w + 10.0;
        buttons.push(b);
    }
    // Only an icon: a round one.
    let [tall, _, _, px] = ButtonSize::Large.measures();
    let plus = Shown::Piece(kit.icon("Add", px, icons::PLUS));
    let mut b = GlassButton::new(kit.id(), ButtonSize::Large, plus);
    (b.at, b.page) = ([x, TOP + 128.0 - tall / 2.0], kit.page);
    (b.width, b.padding) = (Some(tall), Some(0.0));
    buttons.push(b);
    // A label that changes comes in letter by letter.
    let save = buttons.len();
    let labels = ["Save", "Saved"].map(|t| Shown::Text(kit.words(t, 15.0, true)));
    buttons.push(button(&mut kit, "Save", ButtonSize::Large, [500.0, 192.0]));
    // Clear glass over text covers more of it. The page knows that there is text; the glass is told.
    let mut over = button(&mut kit, "Read it all", ButtonSize::Large, [700.0, 444.0]);
    over.glass = Glass {
        over_text: true,
        ..kind(Surface::Liquid)
    };
    buttons.push(over);

    let actions = [
        ("Deploy", "Deploying…", "Deployed", 40.0, false),
        ("Send", "Sending…", "Sent", 270.0, true),
    ]
    .map(|(label, pending, success, x, fails)| {
        let mut text = |t| Shown::Text(kit.words(t, 15.0, true));
        let [label, pending, success] = [text(label), text(pending), text(success)];
        let again = text("Try again");
        let mut b = GlassActionButton::new(kit.id(), ActionSize::Large, label);
        b.pending_label = Some(pending);
        b.success_label = Some(success);
        b.error_label = Some(again);
        b.reset_after = 1.6;
        (b.at, b.page) = ([x, TOP + 192.0], kit.page);
        Action {
            button: b,
            ends: None,
            fails,
        }
    });

    let size = GroupSize::Medium;
    let px = size.font()[0] as f32;
    let icon = |kit: &mut Kit<'_>, says, lines| {
        let icon = kit.icon(says, size.icon(), lines);
        Part::from(GroupItem::new([Shown::Piece(icon)]))
    };
    let word = |kit: &mut Kit<'_>, says| {
        Part::from(GroupItem::new([Shown::Text(kit.words(says, px, true))]))
    };
    // Less, a number of its own, more: see `live`.
    let step = [
        icon(&mut kit, "Less", icons::MINUS),
        Part::Separator,
        icon(&mut kit, "More", icons::PLUS),
    ];
    // Two bodies, 8 px apart.
    let one = [
        word(&mut kit, "Copy"),
        Part::Separator,
        word(&mut kit, "Paste"),
    ];
    let other = [
        Part::Text(kit.words("Zoom", px, false)),
        word(&mut kit, "100 %"),
    ];
    let split = [
        Part::from(Body::new(kit.id(), size, one)),
        Part::from(Body::new(kit.id(), size, other)),
    ];
    // An icon that says its name under the pointer.
    let names = [
        ("Home", icons::HOME),
        ("Search", icons::FIND),
        ("Account", icons::PERSON),
    ]
    .map(|(says, lines)| {
        let icon = kit.icon(says, size.icon(), lines);
        Part::from(GroupItem::reveal(icon, kit.words(says, px, true), false))
    });
    let tools = [
        ("Up", icons::UP),
        ("Down", icons::DOWN),
        ("Close", icons::CROSS),
    ]
    .map(|(says, lines)| icon(&mut kit, says, lines));
    let bodies = [
        Body::new(kit.id(), size, step),
        Body::new(0, size, split),
        Body::new(kit.id(), size, names),
        Body::new(kit.id(), size, tools).stacked(),
    ];
    let places = [
        [200.0, 300.0],
        [320.0, 300.0],
        [660.0, 300.0],
        [860.0, 180.0],
    ];
    let mut places = places.into_iter();
    let groups = bodies.map(|body| {
        let [x, y] = places.next().unwrap_or_default();
        let mut group = GlassButtonGroup::new([x, TOP + y], body);
        group.page = kit.page;
        group
    });

    // The digits of the number, all as wide as a nought.
    let em = 40.0;
    let of: BTreeMap<char, Words> = "0123456789,"
        .chars()
        .map(|c| (c, kit.words(&c.to_string(), em as f32, true)))
        .collect();
    let column = of[&'0'].size[0];
    let value = 1284;
    let glyphs = Glyphs { em, column, of };
    let number = Number {
        counter: GlassCounter::new(glyphs, f64::from(value), &written(value), true),
        value,
        at: [40.0, TOP + 297.0],
        ink: hex(if kit.light { 0x0017_1717 } else { 0x00ed_eded }, 1.0),
    };

    let lines = [
        (
            40.0,
            420.0,
            "Glass bends what lies behind it, and lets it through out of focus.",
        ),
        (
            40.0,
            446.0,
            "Press a button and hold it: it grows, and light comes in under the pointer.",
        ),
        (
            40.0,
            472.0,
            "Pull it away and it follows a little, stretched, and swings back.",
        ),
        (40.0, 498.0, "The Tab key and the arrow keys work here too."),
        (624.0, 420.0, "A label has to be read over other text"),
        (624.0, 446.0, "too, and nothing is harder for clear"),
        (624.0, 472.0, "glass: there it lets less of the page"),
        (624.0, 498.0, "through, and blurs what it does."),
    ]
    .map(|(x, y, text)| ([x, TOP + y], kit.words(text, 15.0, false)))
    .to_vec();
    Box::new(Buttons {
        buttons,
        save,
        saved: false,
        labels,
        actions,
        groups,
        number,
        lines,
        focused: None,
    })
}

/// A button that says `text`, `at` from the tabs.
fn button(kit: &mut Kit<'_>, text: &str, size: ButtonSize, [x, y]: [f64; 2]) -> GlassButton {
    let label = Shown::Text(kit.words(text, size.font()[0] as f32, true));
    let mut b = GlassButton::new(kit.id(), size, label);
    (b.at, b.page) = ([x, TOP + y], kit.page);
    b
}

impl Buttons {
    /// The Tab key: the next one that can be used has the keyboard, or the one before.
    fn travel(&mut self, back: bool, engine: &mut Engine) {
        let count = self.buttons.len() + self.actions.len() + self.groups.len();
        let usable = |i: usize| self.buttons.get(i).is_none_or(|b| !b.disabled);
        let next = |i: usize| (if back { i + count - 1 } else { i + 1 }) % count;
        let first = self.focused.map_or(if back { count - 1 } else { 0 }, next);
        let to = std::iter::successors(Some(first), |i| Some(next(*i))).find(|i| usable(*i));
        self.focus(to, engine);
    }

    fn focus(&mut self, to: Option<usize>, engine: &mut Engine) {
        for (i, on) in [(self.focused, false), (to, true)] {
            let Some(i) = i else { continue };
            let (buttons, actions) = (self.buttons.len(), self.actions.len());
            if let Some(b) = self.buttons.get_mut(i) {
                b.focus(on, on, engine);
            } else if let Some(a) = self.actions.get_mut(i - buttons) {
                a.button.focus(on, on, engine);
            } else if let Some(g) = self.groups.get_mut(i - buttons - actions) {
                g.focus(on, on, engine);
            }
        }
        self.focused = to;
    }
}

impl Sheet for Buttons {
    fn parts(&self) -> Vec<&dyn Component> {
        let buttons = self.buttons.iter().map(|b| b as &dyn Component);
        let actions = self.actions.iter().map(|a| &a.button as &dyn Component);
        let groups = self.groups.iter().map(|g| g as &dyn Component);
        let parts = buttons.chain(actions).chain(groups);
        parts.chain([&self.number as &dyn Component]).collect()
    }

    fn parts_mut(&mut self) -> Vec<&mut dyn Component> {
        let buttons = self.buttons.iter_mut().map(|b| b as &mut dyn Component);
        let actions = self.actions.iter_mut();
        let actions = actions.map(|a| &mut a.button as &mut dyn Component);
        let groups = self.groups.iter_mut().map(|g| g as &mut dyn Component);
        let parts = buttons.chain(actions).chain(groups);
        parts
            .chain([&mut self.number as &mut dyn Component])
            .collect()
    }

    fn event(&mut self, event: &Event, engine: &mut Engine) {
        match event {
            Event::Key {
                key: Key::Tab,
                down,
                shift,
            } => {
                if *down {
                    self.travel(*shift, engine);
                }
                return;
            }
            Event::Down(_) => self.focus(None, engine),
            _ => {}
        }
        for part in self.parts_mut() {
            part.event(event, engine);
        }
    }

    fn live(&mut self, now: f64, engine: &mut Engine) -> bool {
        if self.buttons[self.save].presses() % 2 == 1 {
            self.saved = !self.saved;
            let label = self.labels[usize::from(self.saved)].clone();
            self.buttons[self.save].set_label(label);
        }
        // The first of its two items takes one off the number, the second adds one.
        if let Some(i) = self.groups[0].pressed() {
            self.number.add(if i == 0 { -1 } else { 1 }, now);
        }
        for a in &mut self.actions {
            if a.button.started() {
                a.ends = Some(now + WORK);
            }
            if a.ends.is_some_and(|at| at <= now) {
                a.ends = None;
                a.button.finish(!a.fails, engine);
                // (It goes wrong once, and well the next time.)
                a.fails = false;
            }
        }
        self.actions.iter().any(|a| a.ends.is_some())
    }

    fn scenery(&self, s: &mut Scene, ink: Rgba, _: [f64; 2]) {
        for (x, y, w, h, color, round) in [
            (80.0, 14.0, 84.0, 84.0, BLUE, 42.0),
            (250.0, 40.0, 190.0, 18.0, 0x00f5_9e0b, 9.0),
            (610.0, 8.0, 66.0, 66.0, 0x00dc_2626, 16.0),
            (210.0, 96.0, 64.0, 64.0, 0x0016_a34a, 12.0),
            (430.0, 110.0, 150.0, 36.0, 0x000e_a5e9, 18.0),
            (150.0, 200.0, 120.0, 12.0, 0x00a8_55f7, 6.0),
            (360.0, 210.0, 60.0, 60.0, 0x00f4_3f5e, 30.0),
            (340.0, 312.0, 130.0, 16.0, 0x0014_b8a6, 8.0),
            (680.0, 286.0, 70.0, 70.0, 0x00f5_9e0b, 35.0),
            (846.0, 220.0, 70.0, 44.0, BLUE, 12.0),
        ] {
            s.fill(Rect::new(x, TOP + y, w, h), round, hex(color, 1.0));
        }
        for (at, words) in &self.lines {
            words.paint(*at, ink, s);
        }
    }
}
