//! Menu, Dropdown Menu, Popover, Select, Search.

use liquid_glass::components::dropdown_menu::GlassDropdownMenu;
use liquid_glass::components::field::Write;
use liquid_glass::components::menu::GlassMenu;
use liquid_glass::components::opener::{Opener, Piece};
use liquid_glass::components::popover::{Block, Close, GlassPopover};
use liquid_glass::components::rows::{Kind, Marks, Row};
use liquid_glass::components::search::{Ask, GlassSearch, SearchItem, SearchLayer};
use liquid_glass::components::select::{Choice, Find, GlassSelect};
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::Engine;
use liquid_glass::place::Over;
use liquid_glass::scene::{Rect, Rgba, Scene, Words, hex};

use crate::letters::icons;
use crate::{Kit, Sheet, TOP};

const PEOPLE: [&str; 5] = ["Ada", "Edith", "Grace", "Hedy", "Katherine"];
const ORDERS: [&str; 3] = ["By name", "By date", "By size"];
const COUNTRIES: [&str; 6] = ["Brazil", "Canada", "Ghana", "Japan", "Norway", "Portugal"];
const ZONES: [(&str, &str); 8] = [
    ("Africa", "Cairo"),
    ("Africa", "Nairobi"),
    ("America", "Bogotá"),
    ("America", "Toronto"),
    ("Asia", "Seoul"),
    ("Asia", "Tokyo"),
    ("Europe", "Lisbon"),
    ("Europe", "Oslo"),
];
const APPS: [&str; 5] = ["Calculator", "Calendar", "Camera", "Mail", "Maps"];
const FILES: [(&str, &str); 3] = [
    ("Letter to Ada.txt", "Documents"),
    ("Calendar 2027.pdf", "Downloads"),
    ("Map of Oslo.png", "Pictures"),
];
/// How long people take to be found, in seconds.
const LOOKS: f64 = 0.6;

struct Menus {
    menu: GlassMenu,
    options: GlassDropdownMenu,
    order: GlassDropdownMenu,
    /// How the files are ordered, as the button says it.
    orders: Vec<Words>,
    delete: GlassPopover,
    country: GlassSelect,
    zone: GlassSelect,
    search: GlassSearch,
    /// What was asked about people, and when the answer is there.
    asked: Option<(Ask, f64)>,
    people: Vec<SearchItem>,
    write: Write,
    /// What has happened last.
    said: Words,
    /// The one that was open last: it is painted over the others until it has shut.
    top: usize,
}

pub fn new(mut kit: Kit<'_>) -> Box<dyn Sheet> {
    let (page, dark) = (kit.page, !kit.light);
    let write = kit.write(15.0, true);
    let marks = Marks {
        check: kit.picture(16.0, icons::CHECK),
        more: kit.picture(16.0, icons::NEXT),
    };

    let share = PEOPLE[..3].iter().map(|n| Row::item(write(n))).collect();
    let mut rows = vec![
        Row::item(write("New file"))
            .icon(kit.picture(16.0, icons::PLUS))
            .keys(kit.words("Ctrl N", 13.0, false)),
        Row::item(write("Copy link"))
            .icon(kit.picture(16.0, icons::COPY))
            .keys(kit.words("Ctrl L", 13.0, false)),
        Row::sub(write("Share with"), kit.id(), share).icon(kit.picture(16.0, icons::PERSON)),
        Row::line(),
        Row::label(kit.words("View", 12.0, true)),
        Row::check(write("Hidden files"), false),
        Row::radio(write("As a list"), true),
        Row::radio(write("As tiles"), false),
        Row::line(),
        Row::item(write("Delete")).destructive(),
    ];
    let face = vec![Piece::Icon(kit.picture(16.0, icons::ROWS), 1.0)];
    let mut menu = GlassMenu::new(kit.id(), kit.id(), [40.0, TOP + 40.0], face, rows);
    (menu.marks, menu.dark) = (marks, dark);

    rows = ["Duplicate", "Rename", "Move to…"]
        .map(|n| Row::item(write(n)))
        .into();
    rows[2] = rows[2].clone().disabled();
    let face = vec![Piece::Text(kit.words("Options", 14.0, true))];
    let mut options = GlassDropdownMenu::new(kit.id(), kit.id(), [112.0, TOP + 44.0], face, rows);
    (options.menu.marks, options.menu.dark) = (marks, dark);

    let orders = ORDERS.map(|n| kit.words(n, 14.0, true)).to_vec();
    rows = ORDERS.map(|n| Row::radio(write(n), n == ORDERS[0])).into();
    for row in &mut rows {
        row.closes = Some(true);
    }
    let face = vec![Piece::Text(orders[0].clone())];
    let mut order = GlassDropdownMenu::new(kit.id(), kit.id(), [230.0, TOP + 44.0], face, rows)
        .over(Over::Center);
    (order.menu.marks, order.menu.dark) = (marks, dark);

    let face = vec![Piece::Text(kit.words("Delete…", 15.0, true))];
    let mut close = |label: &str, solid| Close {
        label: kit.words(label, 14.0, true),
        icon: None,
        solid,
        start: false,
    };
    let closes = vec![close("Keep it", false), close("Delete", true)];
    let blocks = vec![
        Block::Title(kit.words("Delete this file?", 16.0, true)),
        Block::Text(kit.words("It can be brought back for 30 days.", 14.0, false)),
        Block::Closes(closes),
    ];
    let delete = GlassPopover::new(kit.id(), kit.id(), [362.0, TOP + 40.0], face, blocks);

    let mut field = |x: f64, label: &str, placeholder: &str, choices| {
        let mut field = GlassSelect::new(
            kit.id(),
            kit.id(),
            [x, TOP + 148.0],
            kit.words(label, 14.0, true),
            kit.words(placeholder, 15.0, true),
            kit.picture(16.0, icons::DOWN),
            choices,
        );
        field.dark = dark;
        field
    };
    let choice = |name: &str| Choice {
        label: write(name),
        bold: write(name),
        ..Choice::default()
    };
    let mut countries = COUNTRIES.map(choice);
    countries[2].disabled = true;
    let mut country = field(40.0, "Country", "Choose one", countries.into());
    country.set_value(Some(3));
    let mut zone = field(320.0, "Time zone", "Choose one", Vec::new());
    zone.choices = ZONES
        .map(|(continent, city)| Choice {
            group: Some(kit.words(continent, 12.0, true)),
            ..choice(city)
        })
        .into();
    let zone = zone.with_search(Find::new(
        write.clone(),
        kit.words("Search", 15.0, false),
        kit.words("No results", 14.0, false),
        kit.picture(16.0, icons::FIND),
        marks.check,
    ));

    let item = |name: &str| SearchItem {
        value: name.to_owned(),
        label: write(name),
        ..SearchItem::default()
    };
    let mut layer = |name: &str, icon, items| SearchLayer {
        icon: kit.picture(18.0, icon),
        chip: kit.words(name, 13.0, true),
        name: kit.words(name, 12.0, false),
        after: kit.words(&format!(" — {name}"), 16.0, false),
        items,
        asks: false,
    };
    let apps = layer("Apps", icons::APPS, APPS.map(item).into());
    let mut files = layer("Files", icons::FILE, Vec::new());
    let mut people = layer("People", icons::PERSON, Vec::new());
    people.asks = true;
    files.items = FILES
        .map(|(name, folder)| SearchItem {
            description: Some(kit.words(folder, 12.0, false)),
            ..item(name)
        })
        .into();
    let mut search = GlassSearch::new(
        kit.id(),
        [500.0, TOP + 40.0, 420.0],
        vec![apps, files, people],
        kit.write(16.0, true),
        kit.words("Search", 16.0, false),
        kit.words("No results", 14.0, false),
        kit.picture(18.0, icons::FIND),
    );
    (search.behind, search.layers_after) = (page, 0.5);

    let mut sheet = Menus {
        menu,
        options,
        order,
        orders,
        delete,
        country,
        zone,
        search,
        asked: None,
        people: PEOPLE.map(item).into(),
        said: write("Press a control, or go through them with Tab."),
        write,
        top: 0,
    };
    for opener in sheet.openers() {
        opener.behind = page;
    }
    //DEBUG
    match std::env::var("OPEN").unwrap_or_default().as_str() {
        "0" => sheet.menu.set_open(true),
        "1" => sheet.options.menu.set_open(true),
        "2" => sheet.order.menu.set_open(true),
        "3" => sheet.delete.set_open(true),
        "4" => sheet.country.set_open(true),
        "5" => sheet.zone.set_open(true),
        "6" => {
            sheet.search.set_focus(true);
            sheet.search.write("cal");
        }
        "7" => {
            sheet.search.set_focus(true);
        }
        _ => {}
    }
    //END
    Box::new(sheet)
}

impl Menus {
    fn openers(&mut self) -> [&mut Opener; 6] {
        [
            &mut self.menu.opener,
            &mut self.options.menu.opener,
            &mut self.order.menu.opener,
            &mut self.delete.opener,
            &mut self.country.opener,
            &mut self.zone.opener,
        ]
    }

    fn say(&mut self, what: &str) {
        self.said = (self.write)(what);
    }

    /// Tab: the keyboard goes on to the next control, or back to the one before. The search is the last.
    fn tab(&mut self, back: bool) {
        let here = self.openers().iter().position(|o| o.focused);
        let to = match (here, back) {
            (None, false) => 0,
            (None, true) => 5,
            (Some(i), false) => i + 1,
            (Some(i), true) => (i + 6) % 7,
        };
        for (i, opener) in self.openers().into_iter().enumerate() {
            opener.focus(i == to, true);
        }
        self.search.set_focus(to == 6);
    }
}

impl Sheet for Menus {
    fn parts(&self) -> Vec<&dyn Component> {
        vec![
            &self.menu,
            &self.options,
            &self.order,
            &self.delete,
            &self.country,
            &self.zone,
            &self.search,
        ]
    }

    fn parts_mut(&mut self) -> Vec<&mut dyn Component> {
        vec![
            &mut self.menu,
            &mut self.options,
            &mut self.order,
            &mut self.delete,
            &mut self.country,
            &mut self.zone,
            &mut self.search,
        ]
    }

    fn open(&self) -> Option<usize> {
        let open = [
            self.menu.is_open(),
            self.options.menu.is_open(),
            self.order.menu.is_open(),
            self.delete.is_open(),
            self.country.is_open(),
            self.zone.is_open(),
            self.search.is_open(),
        ];
        open.iter().position(|o| *o)
    }

    fn event(&mut self, event: &Event, engine: &mut Engine) {
        let open = self.open();
        match event {
            Event::Down(at) if open.is_none() => {
                for opener in self.openers() {
                    let on = opener.on_control(engine, *at);
                    opener.focus(on, false);
                }
            }
            Event::Key {
                key: Key::Tab,
                down,
                shift,
            } if open.is_none() => {
                if *down {
                    self.tab(*shift);
                }
                return;
            }
            _ => {}
        }
        for (i, part) in self.parts_mut().into_iter().enumerate() {
            if open.is_none_or(|o| o == i) || matches!(event, Event::Gone | Event::Up(_)) {
                part.event(event, engine);
            }
        }
    }

    fn live(&mut self, now: f64, _: &mut Engine) -> bool {
        self.top = self.open().unwrap_or(self.top);
        // A row is told by its place, and one of a submenu by the places that lead to it.
        if let Some(path) = self.menu.chosen() {
            let row = match path[..] {
                [i, j] => match &self.menu.rows[i].kind {
                    Kind::Sub(_, rows) => &rows[j],
                    _ => return false,
                },
                [i] => &self.menu.rows[i],
                _ => return false,
            };
            // (Marks turn by themselves.)
            let said = match row.kind {
                Kind::Check(on) => {
                    format!(
                        "{}: {}",
                        row.label.says,
                        if on { "shown" } else { "hidden" }
                    )
                }
                _ => format!("Menu: {}", row.label.says),
            };
            self.say(&said);
        }
        if let Some(path) = self.options.menu.chosen() {
            let said = format!("Options: {}", self.options.menu.rows[path[0]].label.says);
            self.say(&said);
        }
        if let Some(path) = self.order.menu.chosen() {
            self.order.menu.face = vec![Piece::Text(self.orders[path[0]].clone())];
            self.say(&format!(
                "Files are ordered {}",
                ORDERS[path[0]].to_lowercase()
            ));
        }
        if let Some(close) = self.delete.chosen() {
            self.say(["The file stays", "The file is deleted"][close]);
        }
        if let Some(i) = self.country.chosen() {
            self.say(&format!("Country: {}", COUNTRIES[i]));
        }
        if let Some(i) = self.zone.chosen() {
            self.say(&format!("Time zone: {}/{}", ZONES[i].0, ZONES[i].1));
        }
        if let Some((_, value)) = self.search.chosen() {
            self.say(&format!("Found: {value}"));
        }
        if let Some(ask) = self.search.asks().pop() {
            self.asked = Some((ask, now + LOOKS));
        }
        if let Some((ask, _)) = self.asked.take_if(|(_, at)| *at <= now) {
            let typed = ask.query.to_lowercase();
            let found = self.people.iter();
            let found = found.filter(|p| p.value.to_lowercase().contains(&typed));
            self.search.answer(&ask, Some(found.cloned().collect()));
        }
        self.asked.is_some()
    }

    fn scenery(&self, s: &mut Scene, ink: Rgba, [_, h]: [f64; 2]) {
        for (x, y, w, tall, color, round) in [
            (60.0, 66.0, 96.0, 96.0, 0x0025_63eb, 48.0),
            (250.0, 20.0, 120.0, 18.0, 0x00f5_9e0b, 9.0),
            (420.0, 60.0, 76.0, 76.0, 0x00dc_2626, 16.0),
            (690.0, 70.0, 130.0, 130.0, 0x000e_a5e9, 65.0),
            (360.0, 230.0, 90.0, 60.0, 0x0016_a34a, 12.0),
            (110.0, 300.0, 150.0, 150.0, 0x0093_33ea, 75.0),
            (560.0, 300.0, 240.0, 20.0, 0x00f5_9e0b, 10.0),
        ] {
            s.fill(Rect::new(x, TOP + y, w, tall), round, hex(color, 1.0));
        }
        self.said.paint([40.0, h - 48.0], ink, s);
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let parts = self.parts();
        for (i, part) in parts.iter().enumerate() {
            if i != self.top {
                part.paint(engine, scene);
            }
        }
        parts[self.top].paint(engine, scene);
    }
}
