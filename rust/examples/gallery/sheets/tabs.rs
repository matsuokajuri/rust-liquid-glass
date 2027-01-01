//! Tabs, Tab Bar, Badge.

use liquid_glass::components::Component;
use liquid_glass::components::badge::GlassBadge;
use liquid_glass::components::tab_bar::{GlassTabBar, TabBarItem};
use liquid_glass::components::tabs::{GlassTabs, TabOption, TabsSize};
use liquid_glass::scene::{Rect, Rgba, Scene, hex};

use crate::letters::icons;
use crate::{Kit, Sheet, TOP};

struct Bars {
    tabs: Vec<GlassTabs>,
    badges: Vec<GlassBadge>,
    bar: GlassTabBar,
}

pub fn new(mut kit: Kit<'_>) -> Box<dyn Sheet> {
    let page = kit.page;
    let mut y = TOP + 40.0;
    let mut tabs = Vec::new();
    for size in [TabsSize::Small, TabsSize::Medium, TabsSize::Large] {
        let named = ["Day", "Week", "Month", "Year"]
            .map(|t| TabOption::new(kit.words(t, 13.0, true)))
            .to_vec();
        let mut t = GlassTabs::new(kit.id(), kit.id(), named, Some(1));
        t.size = size;
        t.at = [40.0, y];
        t.page = page;
        t.dark = Some(!kit.light);
        y += t.rect().h + 24.0;
        tabs.push(t);
    }
    let mut badges = Vec::new();
    for (i, (text, color)) in [
        ("Live", 0x00ef_4444),
        ("New in 3.4", 0x0032_91ff),
        ("Beta", 0x0022_c55e),
    ]
    .into_iter()
    .enumerate()
    {
        let words = kit.words(text, 11.0, true);
        let mut b = GlassBadge::new(kit.id(), words);
        b.at = [520.0 + 84.0 * i as f64, TOP + 48.0];
        b.fill = hex(color, 1.0);
        b.page = page;
        badges.push(b);
    }
    let items = [
        ("Home", icons::HOME),
        ("Play", icons::PLAY),
        ("Lists", icons::ROWS),
        ("You", icons::PERSON),
    ]
    .map(|(t, i)| TabBarItem {
        icon: Some(kit.icon(t, 28.0, i)),
        label: kit.words(t, 10.0, true),
        disabled: false,
    })
    .to_vec();
    let mut bar = GlassTabBar::new(kit.id(), kit.id(), items, Some(0));
    bar.at = [308.0, kit.window[1] - 100.0];
    bar.page = page;
    bar.dark = Some(!kit.light);
    Box::new(Bars { tabs, badges, bar })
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

    fn scenery(&self, s: &mut Scene, _: Rgba, [_, h]: [f64; 2]) {
        for (x, y, w, h, color, round) in [
            (100.0, TOP + 60.0, 120.0, 14.0, 0x00a8_55f7, 7.0),
            (60.0, TOP + 120.0, 70.0, 70.0, 0x0016_a34a, 35.0),
            (640.0, TOP + 120.0, 170.0, 170.0, 0x000e_a5e9, 85.0),
            (350.0, h - 80.0, 46.0, 46.0, 0x00f9_7316, 23.0),
            (470.0, h - 88.0, 130.0, 20.0, 0x0022_c55e, 10.0),
        ] {
            s.fill(Rect::new(x, y, w, h), round, hex(color, 1.0));
        }
    }
}
