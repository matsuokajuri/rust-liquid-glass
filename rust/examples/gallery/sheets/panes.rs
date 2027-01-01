//! Card, Input, Dialog, Toast.

use std::f64::consts::PI;

use liquid_glass::adapt::Levels;
use liquid_glass::components::button::{ButtonSize, GlassButton};
use liquid_glass::components::card::GlassCard;
use liquid_glass::components::dialog::{self, Answer, GlassDialog, Variant};
use liquid_glass::components::input::{self, GlassInput, InputSize, Message};
use liquid_glass::components::parts::arc;
use liquid_glass::components::toast::{self, Kind, Side, Toast, ToastId, Toaster};
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::Engine;
use liquid_glass::scene::{Item, Paint, Rect, Rgba, Scene, Words, hex};
use liquid_glass::swap::Shown;
use liquid_glass::view::Rgb;

use crate::letters::icons;
use crate::{Kit, Sheet, TOP};

/// Where the wallpaper lies under the cards, its discs (left, top, across, colour), and how long an upload takes.
const WALL: Rect = Rect::new(20.0, TOP + 12.0, 452.0, 420.0);
const DISCS: [(f64, f64, f64, u32); 3] = [
    (20.0, -36.0, 160.0, 0xff_d60a),
    (270.0, 160.0, 200.0, 0x30_d158),
    (96.0, 310.0, 170.0, 0xff_ffff),
];
const UPLOAD: f64 = 2.4;

struct Panes {
    cards: Vec<GlassCard>,
    written: Vec<Written>,
    told: bool,
    fields: Vec<GlassInput>,
    labels: [Words; 2],
    text: [String; 2],
    letters: Alphabet,
    buttons: Vec<GlassButton>,
    rename: GlassDialog,
    empty: GlassDialog,
    toaster: Toaster,
    toasts: Vec<Toast>,
    next: usize,
    /// The toast of an upload, and when that is done.
    upload: Option<(ToastId, f64)>,
}

/// What is written on a card: on which, where from its corner, the colour (`None`: the card's own) and how clear.
struct Written {
    card: usize,
    at: [f64; 2],
    words: Words,
    color: Option<Rgba>,
    clear: f64,
}

/// Every letter that can be typed, each a picture of its own: what an application's text does for it.
struct Alphabet(Vec<(char, Words)>);

impl Alphabet {
    fn write(&self, text: &str) -> Words {
        let mut line = Words::default();
        for c in text.chars() {
            let Some((_, letter)) = self.0.iter().find(|l| l.0 == c) else {
                continue;
            };
            let x = line.size[0];
            let moved = |(picture, r): &(u32, Rect)| (*picture, Rect::new(x + r.x, r.y, r.w, r.h));
            line.letters.extend(letter.letters.iter().map(moved));
            line.size = [x + letter.size[0], letter.size[1]];
            line.says.push(c);
        }
        line
    }
}

pub fn new(mut kit: Kit<'_>) -> Box<dyn Sheet> {
    let page = kit.page;
    let [x, y] = [WALL.x + 40.0, WALL.y + 40.0];
    let cards = [
        Rect::new(x, y, 176.0, 176.0),
        Rect::new(x + 196.0, y, 176.0, 176.0),
        Rect::new(x, y + 196.0, 372.0, 144.0),
    ]
    .map(|at| {
        let mut card = GlassCard::new(kit.id(), at);
        card.page = page;
        card
    })
    .into();

    let red = Some(hex(0xff_375f, 1.0));
    let mut written = Vec::new();
    for (card, at, text, px, bold, color, clear) in [
        (0, [17.0, 108.0], "420/600", 26.0, true, None, 1.0),
        (0, [17.0, 143.0], "MOVE · KCAL", 11.0, true, red, 1.0),
        (1, [17.0, 16.0], "Phone", 12.0, true, None, 1.0),
        (1, [17.0, 75.0], "Earbuds", 12.0, true, None, 1.0),
        (1, [17.0, 133.0], "Watch", 12.0, true, None, 1.0),
        (2, [145.0, 24.0], "NOW PLAYING", 11.0, true, None, 0.6),
        (2, [145.0, 41.0], "Slow Liquid", 17.0, true, None, 1.0),
        (2, [145.0, 64.0], "Glasswork", 13.0, false, None, 0.6),
    ] {
        written.push(Written {
            card,
            at,
            words: kit.words(text, px, bold),
            color,
            clear,
        });
    }

    // A name, and an address that is checked.
    let mut fields = Vec::new();
    for (i, hint) in ["Board", "you@example.com"].into_iter().enumerate() {
        let at = [520.0, TOP + 44.0 + 92.0 * i as f64];
        let mut field = GlassInput::new(kit.id(), at, InputSize::Large, page);
        field.width = 400.0;
        field.placeholder = Some(kit.words(hint, 16.0, false));
        fields.push(field);
    }
    fields[1].start = Some(kit.icon("email", 18.0, icons::MAIL));
    let under = fields[1].under();
    fields[1].messages = ["Enter your email address.", "Enter a valid email address."]
        .map(|t| Message::new(kit.words(t, 14.0, false), under))
        .into();

    let mut buttons = Vec::new();
    for name in ["Send", "Rename…", "Empty Trash…", "Toast"] {
        let label = Shown::Text(kit.words(name, 14.0, true));
        let mut button = GlassButton::new(kit.id(), ButtonSize::Medium, label);
        button.page = page;
        let x = buttons
            .last()
            .map_or(520.0, |b: &GlassButton| b.at[0] + b.rect().w + 12.0);
        button.at = [x, TOP + 44.0 + 184.0];
        buttons.push(button);
    }

    let mut rename = GlassDialog::new(kit.id(), kit.window, page);
    rename.title = Some(kit.words("Rename Board?", 17.0, true));
    let text = "Everyone on the team will see the new name.";
    rename.description = Some(kit.words(text, 15.0, false));
    rename.answers = vec![
        Answer::new(kit.words("Cancel", 15.0, true), Variant::Quiet),
        Answer::new(kit.words("Save", 15.0, true), Variant::Solid),
    ];
    let mut empty = GlassDialog::alert(kit.id(), kit.window, page);
    empty.icon = Some(kit.icon("bin", 24.0, icons::BIN));
    empty.title = Some(kit.words("Empty the trash?", 17.0, true));
    empty.description = Some(kit.words("Three boards will be gone for good.", 15.0, false));
    empty.answers = vec![
        Answer::new(kit.words("Cancel", 15.0, true), Variant::Quiet),
        Answer::new(kit.words("Empty Trash", 15.0, true), Variant::Solid),
    ];

    let (less, clear) = (
        kit.words("Show less", 13.0, true),
        kit.words("Clear", 13.0, true),
    );
    let first = kit.ids(toast::VIEWS);
    let mut toaster = Toaster::new(first, kit.window, page, less, clear);
    toaster.side = Side::Bottom;
    toaster.title = Some(kit.words("Notifications", 15.0, true));
    let mut toast = |kind, title: &str, text: &str, action: Option<&str>| Toast {
        description: (!text.is_empty()).then(|| kit.words(text, 14.0, false)),
        action: action.map(|a| kit.words(a, 13.0, true)),
        ..Toast::new(kind, kit.words(title, 14.0, true))
    };
    let toasts = vec![
        toast(
            Kind::Success,
            "Invitation sent",
            "They can open the board now.",
            None,
        ),
        toast(Kind::Success, "Board renamed", "", None),
        toast(
            Kind::Plain,
            "Trash emptied",
            "Three boards are gone.",
            Some("Undo"),
        ),
        toast(
            Kind::Info,
            "A new version is ready",
            "Restart to use it.",
            Some("Restart"),
        ),
        toast(Kind::Loading, "Uploading cover.png", "", None),
        toast(Kind::Warning, "Almost full", "2 GB are left of 100.", None),
        toast(
            Kind::Success,
            "Uploaded",
            "cover.png is on the board.",
            None,
        ),
    ];
    let letters = (' '..='~').map(|c| (c, kit.words(&c.to_string(), 16.0, false)));
    let letters = Alphabet(letters.collect());
    Box::new(Panes {
        cards,
        written,
        told: false,
        labels: ["Name", "Email"].map(|t| kit.words(t, 14.0, true)),
        fields,
        text: Default::default(),
        letters,
        buttons,
        rename,
        empty,
        toaster,
        toasts,
        next: 3,
        upload: None,
    })
}

/// The wallpaper's colour at a point of it: bands of colour under three discs. The cards answer what is behind them.
fn wall([x, y]: [f64; 2]) -> Rgb {
    let within = |d: &&(f64, f64, f64, u32)| {
        let r = d.2 / 2.0;
        (x - d.0 - r).hypot(y - d.1 - r) <= r
    };
    let color = DISCS
        .iter()
        .rev()
        .find(within)
        .map(|d| d.3)
        .unwrap_or_else(|| {
            // (A CSS gradient at 155 degrees: from one corner's foot on its line to the other's.)
            let (s, c) = (155.0 * PI / 180.0).sin_cos();
            let long = (WALL.w * s).abs() + (WALL.h * c).abs();
            let t = ((x - WALL.w / 2.0) * s - (y - WALL.h / 2.0) * c) / long + 0.5;
            BANDS.iter().find(|b| t < b.1).map_or(0, |b| b.2)
        });
    let [r, g, b, _] = hex(color, 1.0);
    [r, g, b]
}

/// From, to, colour.
const BANDS: [(f64, f64, u32); 5] = [
    (0.0, 0.24, 0x0a_84ff),
    (0.24, 0.46, 0x5e_5ce6),
    (0.46, 0.66, 0xbf_5af2),
    (0.66, 0.84, 0xff_375f),
    (0.84, 9.0, 0xff_9f0a),
];

impl Panes {
    fn write(&mut self, i: usize, text: String) {
        self.fields[i].typed.words = self.letters.write(&text);
        self.text[i] = text;
    }

    /// Only an address with something on both sides of an @ is sent.
    fn send(&mut self) {
        let email = &self.text[1];
        let parts = email.split_once('@');
        if email.is_empty() {
            self.fields[1].fail(Some(0));
        } else if parts.is_none_or(|(name, at)| name.is_empty() || at.is_empty()) {
            self.fields[1].fail(Some(1));
        } else {
            self.write(1, String::new());
            self.toaster.show(self.toasts[0].clone());
        }
    }

    /// Info, an upload, a warning, and again.
    fn toast(&mut self, now: f64) {
        let id = self.toaster.show(self.toasts[self.next].clone());
        if self.next == 4 {
            self.upload = Some((id, now + UPLOAD));
        }
        self.next = 3 + (self.next - 2) % 3;
    }

    /// The caret stands after the text, which slides when it is longer than its room.
    fn caret(&mut self) {
        for field in &mut self.fields {
            let (room, wide) = (field.places().input, field.typed.words.size[0]);
            field.typed.scrolled = (wide + 2.0 - room.w).max(0.0);
            let on = field.focused() == Some(input::Spot::Text);
            let x = wide - field.typed.scrolled;
            field.typed.caret = on.then(|| Rect::new(x, room.h / 2.0 - 10.0, 1.5, 20.0));
        }
    }
}

impl Sheet for Panes {
    fn parts(&self) -> Vec<&dyn Component> {
        let cards = self.cards.iter().map(|c| c as &dyn Component);
        cards
            .chain(self.fields.iter().map(|f| f as _))
            .chain(self.buttons.iter().map(|b| b as _))
            .chain([&self.rename as &dyn Component, &self.empty, &self.toaster])
            .collect()
    }

    fn parts_mut(&mut self) -> Vec<&mut dyn Component> {
        let cards = self.cards.iter_mut().map(|c| c as &mut dyn Component);
        cards
            .chain(self.fields.iter_mut().map(|f| f as _))
            .chain(self.buttons.iter_mut().map(|b| b as _))
            .chain([
                &mut self.rename as &mut dyn Component,
                &mut self.empty,
                &mut self.toaster,
            ])
            .collect()
    }

    fn open(&self) -> Option<usize> {
        let first = self.cards.len() + self.fields.len() + self.buttons.len();
        let open = [&self.rename, &self.empty].iter().position(|d| d.is_open());
        open.map(|i| first + i)
    }

    /// (The page leans in towards a toast, the tabs with it.)
    fn over(&self) -> bool {
        true
    }

    fn event(&mut self, event: &Event, engine: &mut Engine) {
        // The toasts are over everything, an open dialog too.
        let used = self.toaster.event(event, engine);
        if used && matches!(event, Event::Down(_) | Event::Key { .. }) {
            return;
        }
        let writing = (0..2).find(|i| self.fields[*i].focused() == Some(input::Spot::Text));
        match (event, writing) {
            _ if self.open().is_some() => {}
            (Event::Text(more), Some(i)) => {
                let text = self.text[i].clone() + more;
                self.write(i, text);
                self.fields[i].check(None);
            }
            (
                Event::Key {
                    key, down: true, ..
                },
                Some(i),
            ) => match key {
                Key::Space => self.write(i, self.text[i].clone() + " "),
                Key::Enter => self.send(),
                Key::Backspace => {
                    let mut text = self.text[i].clone();
                    text.pop();
                    self.write(i, text);
                }
                Key::Tab => {
                    self.fields[i].focus(None, false);
                    self.fields[1 - i].focus(Some(input::Spot::Text), true);
                }
                _ => {}
            },
            _ => {}
        }
        let open = self.open();
        let last = self.parts().len() - 1;
        let parts = self.parts_mut();
        for (i, part) in parts.into_iter().enumerate().filter(|p| p.0 != last) {
            if open.is_none_or(|o| o == i) || matches!(event, Event::Gone | Event::Up(_)) {
                part.event(event, engine);
            }
        }
    }

    fn live(&mut self, now: f64, engine: &mut Engine) -> bool {
        for dialog in [&mut self.rename, &mut self.empty] {
            dialog.window = Rect::new(0.0, 0.0, engine.window[0], engine.window[1]);
        }
        self.toaster.window = engine.window;
        if !self.told && engine.views.contains_key(&self.cards[0].id) {
            self.told = true;
            for card in &self.cards {
                let at = [card.at.x - WALL.x, card.at.y - WALL.y];
                let behind = |x, y| wall([at[0] + f64::from(x), at[1] + f64::from(y)]);
                let size = Levels::size([card.at.w, card.at.h]);
                card.read(Levels::read(size, 1.0, behind), engine);
            }
        }
        for i in 0..2 {
            for said in self.fields[i].said() {
                if said == input::Said::Cleared {
                    self.write(i, String::new());
                }
            }
        }
        for i in 0..self.buttons.len() {
            if self.buttons[i].presses() > 0 {
                match i {
                    0 => self.send(),
                    1 => self.rename.open(false),
                    2 => self.empty.open(false),
                    _ => self.toast(now),
                }
            }
        }
        for (dialog, done) in [(&mut self.rename, 1), (&mut self.empty, 2)] {
            for said in dialog.said() {
                if said == dialog::Said::Closed(dialog::Why::Answer(1)) {
                    self.toaster.show(self.toasts[done].clone());
                }
            }
        }
        if let Some((id, _)) = self.upload.filter(|u| u.1 <= now) {
            self.upload = None;
            self.toaster.update(id, self.toasts[6].clone());
        }
        self.caret();
        self.upload.is_some()
    }

    fn scenery(&self, s: &mut Scene, ink: Rgba, _: [f64; 2]) {
        let stops = BANDS.iter().flat_map(|(a, b, color)| {
            let color = hex(*color, 1.0);
            [(*a, color), (b.min(1.0), color)]
        });
        let paint = Paint::Linear(155.0, stops.collect());
        s.items.push(Item::Fill(WALL, [24.0; 4], paint));
        let clip = liquid_glass::scene::Group {
            clip: Some((WALL, [24.0; 4])),
            ..Default::default()
        };
        s.group(clip, |s| {
            for (x, y, d, color) in DISCS {
                let at = Rect::new(WALL.x + x, WALL.y + y, d, d);
                s.fill(at, d / 2.0, hex(color, 1.0));
            }
        });
        for (words, field) in self.labels.iter().zip(&self.fields) {
            words.paint([field.at[0] + 18.0, field.at[1] - 26.0], ink, s);
        }
        for (x, y, w, h, color, round) in [
            (560.0, 320.0, 110.0, 110.0, 0x25_63eb, 55.0),
            (700.0, 350.0, 180.0, 20.0, 0xf5_9e0b, 10.0),
            (700.0, 386.0, 120.0, 20.0, 0xdc_2626, 10.0),
            (860.0, 130.0, 60.0, 60.0, 0x16_a34a, 30.0),
            (620.0, 470.0, 260.0, 44.0, 0x0e_a5e9, 12.0),
        ] {
            s.fill(Rect::new(x, TOP + y, w, h), round, hex(color, 1.0));
        }
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        for (i, card) in self.cards.iter().enumerate() {
            card.paint_with(engine, scene, |s, ink| self.on_card(i, card.at, ink, s));
        }
        for part in &self.parts()[self.cards.len()..] {
            part.paint(engine, scene);
        }
    }
}

impl Panes {
    /// What lies on a card: a ring that is 70 % full, three batteries, or the track that plays.
    fn on_card(&self, i: usize, at: Rect, ink: Rgba, s: &mut Scene) {
        let soft = |a: f64| [ink[0], ink[1], ink[2], ink[3] * a];
        let bar = |s: &mut Scene, y: f64, [x, w]: [f64; 2], part: f64, color: Rgba| {
            let r = Rect::new(at.x + x, at.y + y, w, 4.0);
            s.fill(r, 2.0, soft(0.15));
            s.fill(Rect { w: w * part, ..r }, 2.0, color);
        };
        let (red, green) = (0xff_375f, 0x30_d158);
        match i {
            0 => {
                let middle = [at.x + 53.0, at.y + 53.0];
                for (part, color) in [(1.0, hex(red, 0.22)), (0.7, hex(red, 1.0))] {
                    let top = -PI / 2.0;
                    s.items.push(Item::Stroke {
                        points: arc(middle, 31.5, top, top + 2.0 * PI * part),
                        width: 9.0,
                        color,
                    });
                }
            }
            1 => {
                for (k, level) in [0.82, 0.64, 0.18].into_iter().enumerate() {
                    let color = hex(if level > 0.2 { green } else { red }, 1.0);
                    bar(s, 38.0 + 58.5 * k as f64, [17.0, 142.0], level, color);
                }
            }
            _ => {
                let cover = Rect::new(at.x + 21.0, at.y + 20.0, 104.0, 104.0);
                let fade = vec![(0.0, hex(red, 1.0)), (1.0, hex(0x5e_5ce6, 1.0))];
                let paint = Paint::Linear(135.0, fade);
                s.items.push(Item::Fill(cover, [16.0; 4], paint));
                let sun = Rect::new(cover.x + 13.0, cover.y + 13.0, 36.0, 36.0);
                s.fill(sun, 18.0, hex(0xff_d60a, 1.0));
                bar(s, 102.0, [145.0, 206.0], 0.38, ink);
            }
        }
        for w in self.written.iter().filter(|w| w.card == i) {
            let color = w.color.unwrap_or(soft(w.clear));
            w.words.paint([at.x + w.at[0], at.y + w.at[1]], color, s);
        }
    }
}
