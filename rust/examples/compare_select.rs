//! Holds [`GlassSelect`] against recordings of the original: `cargo run --example compare_select -- recording.json …`

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/opened.rs"]
mod opened;
#[path = "common/pixels.rs"]
mod pixels;

use std::rc::Rc;

use liquid_glass::components::opener::Opener;
use liquid_glass::components::select::{Choice, Find, GlassSelect};
use liquid_glass::scene::PictureId;
use liquid_glass::spring::Tempo;
use liquid_glass::surface::Surface;
use opened::{Given, Opens, PANEL, Pictures, TRIGGER};

const CITIES: [(&str, &str); 11] = [
    ("Izmir", "T\u{fc}rkiye"),
    ("Ankara", "T\u{fc}rkiye"),
    ("Konya", "T\u{fc}rkiye"),
    ("Madinah", "Hejaz"),
    ("Makkah", "Hejaz"),
    ("Cairo", "Misr"),
    ("Aswan", "Misr"),
    ("Luxor", "Misr"),
    ("Tanta", "Misr"),
    ("Giza", "Misr"),
    ("Port Said", "Misr"),
];

fn build(g: &Given, p: &mut Pictures) -> Box<dyn Opens> {
    let plain = |label: &str, p: &mut Pictures| Choice {
        label: g.words("words", label, p),
        bold: g.bold(label, p),
        ..Choice::default()
    };
    let choices: Vec<Choice> = match g.name {
        "sel_keys" => CITIES
            .iter()
            .map(|(label, _)| Choice {
                disabled: *label == "Konya",
                ..plain(label, p)
            })
            .collect(),
        "sel_search" => CITIES
            .iter()
            .map(|(label, group)| Choice {
                label: g.spelt(label, 15.0, 500.0, p),
                bold: g.spelt(label, 15.0, 600.0, p),
                group: Some(g.words("words", group, p)),
                disabled: false,
            })
            .collect(),
        _ => ["Standard", "Express", "Same day", "Pickup (closed today)"]
            .iter()
            .enumerate()
            .map(|(i, label)| Choice {
                disabled: i == 3,
                ..plain(label, p)
            })
            .collect(),
    };
    let (label, placeholder) = if g.name == "sel_search" {
        ("City", "Pick a city")
    } else {
        ("Delivery", "Choose a speed")
    };
    let mut label = g.words("label_words", label, p);
    label.size[1] = 20.0;
    let placeholder = g.words("host_words", placeholder, p);
    let chevron = p.id("i:host");
    let at = [g.host.x, g.host.y - 28.0];
    let mut m = GlassSelect::new(TRIGGER, PANEL, at, label, placeholder, chevron, choices);
    if g.name == "sel_search" {
        let typed = ["a", "an", "anx"].map(|s| g.spelt(s, 15.0, 500.0, p));
        let write = Rc::new(move |s: &str| {
            let found = typed.iter().find(|w| w.says == s);
            found.cloned().unwrap_or_default()
        });
        // (`text-sm`: lines of 20 px.)
        let mut none = g.spelt("No results", 14.0, 400.0, p);
        none.size[1] = 20.0;
        for (_, r) in &mut none.letters {
            r.h = 20.0;
        }
        m = m.with_search(Find::new(
            write,
            g.spelt("Search cities", 15.0, 400.0, p),
            none,
            p.id("i:glass"),
            p.id("i:check"),
        ));
    }
    m.dark = g.dark;
    m.opener.behind = g.page();
    match g.name {
        "sel_quick" => m.opener.tempo = Some(Tempo::Quick),
        "sel_liquid" => m.opener.surface = Surface::Liquid,
        "sel_frosted" => m.opener.surface = Surface::Frosted,
        "sel_keys" => m.opener.focus(true, true),
        "sel_search" => m.opener.focus(true, false),
        _ => {}
    }
    Box::new(m)
}

impl Opens for GlassSelect {
    fn opener(&self) -> &Opener {
        &self.opener
    }
    fn rows(&self) -> Vec<PictureId> {
        let shown = self.shown().into_iter();
        let first = |i: usize| self.choices[i].label.letters.first().map(|l| l.0);
        let shown = shown.map(|i| first(i).unwrap_or(PictureId::MAX));
        shown.collect()
    }
    fn names(&self) -> Vec<String> {
        let shown = self.shown().into_iter();
        let mut names: Vec<String> = shown
            .filter_map(|i| self.choices[i].group.as_ref())
            .map(|g| g.says.clone())
            .collect();
        names.dedup();
        names
    }
}

fn main() {
    opened::all(build);
}
