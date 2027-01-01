//! Tabs, Tab Bar, Badge.

use liquid_glass::components::Component;
use liquid_glass::components::badge::GlassBadge;
use liquid_glass::components::tab_bar::{GlassTabBar, TabBarItem};
use liquid_glass::components::tabs::{GlassTabs, TabOption, TabsSize};
use liquid_glass::scene::{Rect, Rgba, Scene, Words, hex};
use liquid_glass::surface::Surface;

use crate::letters::icons;
use crate::{Kit, Sheet, TOP};

/// How many columns the chart has for each of the tabs over it: hours, days, days, months.
const COLUMNS: [usize; 4] = [24, 7, 30, 12];

/// What the badges hang on, and its corners.
const CARDS: [(Rect, u32); 3] = [
    (Rect::new(660.0, TOP + 48.0, 120.0, 92.0), 0x00ff_375f),
    (Rect::new(800.0, TOP + 48.0, 120.0, 92.0), 0x003b_82f6),
    (Rect::new(660.0, TOP + 176.0, 260.0, 92.0), 0x00f5_9e0b),
];
const ROUND: f64 = 22.0;

struct Bars {
    /// The first of them is for the chart.
    tabs: Vec<GlassTabs>,
    badges: Vec<GlassBadge>,
    bar: GlassTabBar,
    /// What the tab bar leads to, and a text that lies under some of the tabs.
    titles: Vec<Words>,
    lines: Vec<Words>,
}

pub fn new(mut kit: Kit<'_>) -> Box<dyn Sheet> {
    // Three sizes. Each has a text size of its own, and one for its icons.
    let range = ["Day", "Week", "Month", "Year"].map(|t| word(&mut kit, TabsSize::Small, t));
    let mut range = tabs(
        &mut kit,
        TabsSize::Small,
        [40.0, TOP + 32.0],
        range.to_vec(),
    );
    range.set_value(Some(1), true);

    let player = [
        ("Play", icons::PLAY),
        ("Lists", icons::ROWS),
        ("Search", icons::FIND),
    ]
    .map(|(t, i)| {
        let size = TabsSize::Medium.measures()[3];
        word(&mut kit, TabsSize::Medium, t).with_icon(kit.icon(t, size, i))
    });
    let player = tabs(
        &mut kit,
        TabsSize::Medium,
        [40.0, TOP + 186.0],
        player.to_vec(),
    );

    let mut plans = ["Free", "Pro", "Team"].map(|t| word(&mut kit, TabsSize::Large, t));
    plans[2].disabled = true;
    let plans = tabs(
        &mut kit,
        TabsSize::Large,
        [40.0, TOP + 246.0],
        plans.to_vec(),
    );

    // One under another, with words and without.
    let rooms = ["General", "Account", "Sound", "Privacy"];
    let rooms = rooms.map(|t| word(&mut kit, TabsSize::Medium, t));
    let mut rooms = tabs(
        &mut kit,
        TabsSize::Medium,
        [420.0, TOP + 32.0],
        rooms.to_vec(),
    );
    rooms.vertical = true;

    let size = TabsSize::Large.measures()[3];
    let tools = [icons::HOME, icons::PERSON, icons::PLUS].map(|i| TabOption {
        icon: Some(kit.icon("tool", size, i)),
        ..TabOption::default()
    });
    let mut tools = tabs(
        &mut kit,
        TabsSize::Large,
        [560.0, TOP + 32.0],
        tools.to_vec(),
    );
    tools.vertical = true;

    // In a colour of its own, and over text, where clear glass has to cover more.
    let state = ["On", "Auto", "Off"].map(|t| word(&mut kit, TabsSize::Medium, t));
    let mut state = tabs(
        &mut kit,
        TabsSize::Medium,
        [420.0, TOP + 249.0],
        state.to_vec(),
    );
    let green = if kit.light { 0x0086_efac } else { 0x0016_a34a };
    state.highlight = Some(hex(green, 1.0));

    let over = ["Original", "Translation"].map(|t| word(&mut kit, TabsSize::Medium, t));
    let mut over = tabs(
        &mut kit,
        TabsSize::Medium,
        [90.0, TOP + 343.0],
        over.to_vec(),
    );
    over.surface = Some(Surface::Liquid);
    over.over_text = true;

    let badges = [("Live", 64.0), ("New in 3.4", 96.0), ("Beta", 64.0)];
    let mut badges = badges.map(|(t, wide)| {
        let mut b = GlassBadge::new(kit.id(), kit.words(t, 12.0, true));
        b.steps = kit.steps(t, 12.0, true);
        // (A badge has the middle of the em square in its middle. In a line of text that is a tenth of the size above
        // the middle of the line. So the line counts as higher, by room under it.)
        b.text.size[1] += 2.4;
        b.size[0] = wide;
        b.page = kit.page;
        b
    });
    for (b, (card, color)) in badges.iter_mut().zip(CARDS) {
        // On the card's upper right corner. A pointer on the card hurries the text.
        b.at = [card.x + card.w - b.size[0] + 8.0, card.y - 8.0];
        b.parent = Some((card, ROUND));
        b.fill = hex(color, 1.0);
    }
    badges[1].dot = Some(hex(0x00ff_d60a, 1.0));
    // Clear, so that more of the card is seen through it; and slower.
    badges[2].tint = 0.35;
    badges[2].speed = 0.25;
    badges[2].at = [CARDS[2].0.x + 20.0, CARDS[2].0.y + 20.0];

    let places = [
        ("Home", icons::HOME),
        ("Play", icons::PLAY),
        ("Lists", icons::ROWS),
        ("You", icons::PERSON),
    ];
    let items = places.map(|(t, i)| TabBarItem {
        icon: Some(kit.icon(t, 28.0, i)),
        label: kit.words(t, 10.0, true),
        disabled: false,
    });
    let mut bar = GlassTabBar::new(kit.id(), kit.id(), items.to_vec(), Some(0));
    bar.at = [308.0, kit.window[1] - 100.0];
    bar.page = kit.page;
    bar.dark = Some(!kit.light);

    let lines = [
        "A text may run on under the tabs, as it does here. Told so,",
        "they cover more of what lies behind them, and their words",
        "are read as well over it as they are on a plain page.",
    ];
    Box::new(Bars {
        tabs: vec![range, player, plans, rooms, tools, state, over],
        badges: badges.into(),
        bar,
        titles: places.map(|(t, _)| kit.words(t, 30.0, true)).to_vec(),
        lines: lines.map(|t| kit.words(t, 14.0, false)).to_vec(),
    })
}

/// Tabs of which the first is chosen.
fn tabs(kit: &mut Kit<'_>, size: TabsSize, at: [f64; 2], options: Vec<TabOption>) -> GlassTabs {
    let mut t = GlassTabs::new(kit.id(), kit.id(), options, Some(0));
    (t.size, t.at) = (size, at);
    (t.page, t.dark) = (kit.page, Some(!kit.light));
    t
}

fn word(kit: &mut Kit<'_>, size: TabsSize, text: &str) -> TabOption {
    TabOption::new(kit.words(text, size.font()[0] as f32, true))
}

impl Sheet for Bars {
    fn parts(&self) -> Vec<&dyn Component> {
        let tabs = self.tabs.iter().map(|t| t as &dyn Component);
        let badges = self.badges.iter().map(|b| b as &dyn Component);
        tabs.chain(badges)
            .chain([&self.bar as &dyn Component])
            .collect()
    }

    fn parts_mut(&mut self) -> Vec<&mut dyn Component> {
        let tabs = self.tabs.iter_mut().map(|t| t as &mut dyn Component);
        let badges = self.badges.iter_mut().map(|b| b as &mut dyn Component);
        tabs.chain(badges)
            .chain([&mut self.bar as &mut dyn Component])
            .collect()
    }

    fn scenery(&self, s: &mut Scene, ink: Rgba, [_, h]: [f64; 2]) {
        // The chart, for what is chosen over it.
        let columns = COLUMNS[self.tabs[0].value().unwrap_or(0)];
        let each = 340.0 / columns as f64;
        for i in 0..columns {
            let tall = 40.0 + 60.0 * (i as f64 * 2.4 + columns as f64).sin().abs();
            let at = Rect::new(40.0 + each * i as f64, TOP + 160.0 - tall, each * 0.7, tall);
            s.fill(at, 3.0, hex(0x000e_a5e9, 1.0));
        }
        for (card, color) in CARDS {
            s.fill(card, ROUND, hex(color, 1.0));
        }
        for (i, words) in self.lines.iter().enumerate() {
            words.paint([40.0, TOP + 324.0 + 30.0 * i as f64], ink, s);
        }
        // Where the tab bar leads, and something for its glass to bend.
        if let Some(title) = self.bar.value().and_then(|i| self.titles.get(i)) {
            title.paint([40.0, h - 92.0], ink, s);
        }
        for (x, y, w, h, color) in [
            (350.0, h - 80.0, 46.0, 46.0, 0x00f9_7316),
            (470.0, h - 88.0, 130.0, 20.0, 0x0022_c55e),
            (440.0, TOP + 60.0, 60.0, 60.0, 0x00a8_55f7),
            (110.0, TOP + 190.0, 90.0, 24.0, 0x0016_a34a),
            (704.0, TOP + 188.0, 90.0, 20.0, 0x00dc_2626),
        ] {
            s.fill(Rect::new(x, y, w, h), h / 2.0, hex(color, 1.0));
        }
    }
}
