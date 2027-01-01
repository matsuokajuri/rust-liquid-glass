//! Accordion, as pills and as tiles, and Date Reel, for a date and for a time.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use liquid_glass::components::Component;
use liquid_glass::components::accordion::{
    Accordion, Align, Control, Entry, Icons, Setup, Variant,
};
use liquid_glass::components::date_reel::{self, Date, DateReel, Field, Locale, Mode, name};
use liquid_glass::scene::{Rect, Rgba, Scene, Words, hex};

use crate::letters::icons;
use crate::{Kit, Sheet, TOP};

const PILLS: [(&str, [&str; 3]); 3] = [
    (
        "Shipping",
        [
            "Orders leave the next working day and",
            "arrive within a week. You get a link to",
            "follow the parcel as soon as it is on its way.",
        ],
    ),
    (
        "Returns",
        [
            "Send anything back within 30 days, used",
            "or not. We pay the postage, and the money",
            "is with you two days after the parcel is here.",
        ],
    ),
    (
        "Repairs",
        [
            "Everything is made to be mended. Parts",
            "are kept for ten years, and the first",
            "repair is free, whatever happened.",
        ],
    ),
];
const TILES: [(&str, [&str; 2]); 3] = [
    (
        "Can I change my order?",
        [
            "Until it leaves the house, yes. Write to us",
            "with its number and what you want instead.",
        ],
    ),
    (
        "Do you ship abroad?",
        [
            "To most countries. Duties and taxes are in",
            "the price you see when you pay.",
        ],
    ),
    (
        "Is there a shop I can visit?",
        [
            "One, in Lisbon, open from ten to six every",
            "day but Sunday.",
        ],
    ),
];

/// The years that can be chosen.
const YEARS: [i32; 2] = [2024, 2034];

struct Reels {
    pills: Accordion,
    tiles: Accordion,
    date: DateReel,
    time: DateReel,
    names: Rc<HashMap<(Field, i32, bool), Words>>,
}

/// Lines of text as one picture, `leading` px from one to the next.
fn lines(kit: &mut Kit<'_>, text: &[&str], px: f32, bold: bool, leading: f64) -> Words {
    let mut all = Words {
        size: [0.0, leading * text.len() as f64],
        letters: Vec::new(),
        says: text.join(" "),
    };
    for (i, line) in text.iter().enumerate() {
        let words = kit.words(line, px, bold);
        let down = leading * i as f64 + (leading - words.size[1]) / 2.0;
        all.size[0] = all.size[0].max(words.size[0]);
        for (picture, r) in words.letters {
            all.letters
                .push((picture, Rect::new(r.x, r.y + down, r.w, r.h)));
        }
    }
    all
}

/// The same with a line under it, for a label that the pointer is over.
fn underlined(kit: &mut Kit<'_>, label: &Words) -> Words {
    let ink = kit.painter.picture([1, 1], &[255; 4]);
    let [w, h] = label.size;
    let mut all = label.clone();
    all.letters.push((ink, Rect::new(0.0, h - 4.0, w, 1.0)));
    all
}

pub fn new(mut kit: Kit<'_>) -> Box<dyn Sheet> {
    let icons = Icons {
        plus: kit.picture(28.0, icons::PLUS_ROUND),
        arrow: kit.picture(16.0, icons::DOWN),
        controls: [icons::UP, icons::DOWN, icons::CROSS].map(|i| kit.picture(20.0, i)),
    };
    let setup = Setup {
        dark: !kit.light,
        behind: kit.page,
        icons,
        ..Setup::default()
    };

    // Pills that grow into cards, with buttons beside them that step from one to the next.
    let entries = PILLS
        .iter()
        .map(|(label, text)| Entry {
            id: kit.id(),
            label: lines(&mut kit, &[label], 16.0, true, 24.0),
            content: lines(&mut kit, text, 16.0, false, 24.0),
            ..Entry::default()
        })
        .collect();
    let room = Rect::new(88.0, TOP + 16.0, 400.0, 276.0);
    let mut pills = Accordion::new(setup.clone(), entries, room, Align::Center, kit.engine);
    for (what, at) in [
        (Control::Previous, [36.0, TOP + 108.0]),
        (Control::Next, [36.0, TOP + 164.0]),
        (Control::Close, [492.0, TOP + 24.0]),
    ] {
        pills = pills.with_control(what, kit.id(), at, kit.engine);
    }

    // A block of tiles that part to let one open.
    let mut entries = Vec::new();
    for (label, text) in TILES {
        let label = lines(&mut kit, &[label], 16.0, true, 24.0);
        entries.push(Entry {
            id: kit.id(),
            underlined: Some(underlined(&mut kit, &label)),
            label,
            content: lines(&mut kit, &text, 15.0, false, 26.0),
            ..Entry::default()
        });
    }
    let first = entries[0].id;
    let setup = Setup {
        variant: Variant::Tiles,
        ..setup
    };
    let room = Rect::new(88.0, TOP + 308.0, 400.0, 244.0);
    let tiles =
        Accordion::new(setup, entries, room, Align::Start, kit.engine).opened(&[first], kit.engine);

    // Every entry of the reels is drawn beforehand: faint on the drum, and heavier in the band.
    let mut locale = Locale::of("en-GB");
    let months = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec";
    locale.months = months.split(' ').map(Into::into).collect();
    let mut names = HashMap::new();
    for (field, from, to) in [
        (Field::Day, 1, 31),
        (Field::Month, 1, 12),
        (Field::Year, YEARS[0], YEARS[1]),
        (Field::Hour, 0, 23),
        (Field::Minute, 0, 59),
    ] {
        for value in from..=to {
            for sharp in [false, true] {
                let text = name(field, value, false, &locale);
                names.insert((field, value, sharp), kit.words(&text, 18.0, sharp));
            }
        }
    }
    let names = Rc::new(names);
    let say: date_reel::Say = {
        let names = names.clone();
        Rc::new(move |field, value, sharp| {
            let known = names.get(&(field, value, sharp));
            known.cloned().unwrap_or_default()
        })
    };
    let days = SystemTime::now().duration_since(UNIX_EPOCH);
    let days = days.map_or(0, |t| (t.as_secs() / 86_400) as i64);
    let setup = date_reel::Setup {
        mode: Mode::Date,
        min: Some(format!("{}-01-01", YEARS[0])),
        max: Some(format!("{}-12-31", YEARS[1])),
        locale,
        dark: !kit.light,
        now: (Date::of_number(days), [9, 0]),
        ..date_reel::Setup::default()
    };
    let date = DateReel::new(setup.clone(), [560.0, TOP + 24.0], say.clone())
        .with_value(Some("2027-03-14"));
    let setup = date_reel::Setup {
        mode: Mode::Time,
        min: None,
        max: None,
        minute_step: 5,
        ..setup
    };
    let time = DateReel::new(setup, [560.0, TOP + 300.0], say).with_value(Some("09:30"));
    Box::new(Reels {
        pills,
        tiles,
        date,
        time,
        names,
    })
}

impl Reels {
    /// What a reel has chosen, in the words of its own entries: an ISO string is taken apart for it.
    fn chosen(&self, of: &DateReel, parts: &[Field]) -> Vec<Words> {
        let value = of.value().unwrap_or_default();
        let figures = value
            .split(['-', ':'])
            .map(|part| part.parse().unwrap_or(0));
        let mut named: Vec<Words> = parts
            .iter()
            .zip(figures)
            .filter_map(|(field, v)| self.names.get(&(*field, v, true)).cloned())
            .collect();
        if parts[0] == Field::Year {
            named.reverse();
        }
        named
    }
}

impl Sheet for Reels {
    fn parts(&self) -> Vec<&dyn Component> {
        vec![&self.pills, &self.tiles, &self.date, &self.time]
    }

    fn parts_mut(&mut self) -> Vec<&mut dyn Component> {
        vec![
            &mut self.pills,
            &mut self.tiles,
            &mut self.date,
            &mut self.time,
        ]
    }

    fn scenery(&self, s: &mut Scene, ink: Rgba, _: [f64; 2]) {
        for (x, y, w, h, color, round) in [
            (60.0, 40.0, 110.0, 110.0, 0x0025_63eb, 55.0),
            (190.0, 120.0, 260.0, 16.0, 0x00f5_9e0b, 8.0),
            (230.0, 200.0, 84.0, 84.0, 0x00dc_2626, 18.0),
            (120.0, 330.0, 60.0, 60.0, 0x0016_a34a, 12.0),
            (350.0, 380.0, 170.0, 170.0, 0x000e_a5e9, 85.0),
            (60.0, 470.0, 200.0, 16.0, 0x00a8_55f7, 8.0),
        ] {
            s.fill(Rect::new(x, TOP + y, w, h), round, hex(color, 1.0));
        }
        let day = self.chosen(&self.date, &[Field::Year, Field::Month, Field::Day]);
        let time = self.chosen(&self.time, &[Field::Hour, Field::Minute]);
        for (reel, words) in [(&self.date, day), (&self.time, time)] {
            let r = reel.rect();
            let mut x = r.x + r.w + 32.0;
            for word in words {
                word.paint([x, r.y + (r.h - word.size[1]) / 2.0], ink, s);
                x += word.size[0] + 6.0;
            }
        }
    }
}
