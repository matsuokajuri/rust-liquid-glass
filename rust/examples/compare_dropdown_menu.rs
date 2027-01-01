//! Holds [`GlassDropdownMenu`] against recordings of the original: `cargo run --example compare_dropdown_menu -- recording.json …`

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/opened.rs"]
mod opened;
#[path = "common/pixels.rs"]
mod pixels;

use liquid_glass::components::dropdown_menu::GlassDropdownMenu;
use liquid_glass::components::opener::{Opener, Piece};
use liquid_glass::components::rows::Row;
use liquid_glass::place::Over;
use liquid_glass::popup::Opening;
use liquid_glass::scene::PictureId;
use liquid_glass::spring::Tempo;
use liquid_glass::surface::Surface;
use opened::{Given, Opens, PANEL, Pictures, TRIGGER};

fn build(g: &Given, p: &mut Pictures) -> Box<dyn Opens> {
    let mark = p.id("i:row");
    let mut text = |says: &str| g.words("words", says, p);
    let rows = vec![
        Row::item(text("Rename")).icon(mark),
        Row::item(text("Duplicate")).icon(mark),
        Row::item(text("Share")).icon(mark).disabled(),
        Row::line(),
        Row::item(text("Delete")).icon(mark).destructive(),
    ];
    let over = match g.name {
        "drop_center" | "drop_bottom" | "drop_quick" => Some(Over::Center),
        "drop_edge" | "drop_up" => Some(Over::Edge),
        _ => None,
    };
    let face = match g.name {
        "drop_small" => vec![Piece::Icon(p.id("i:host"), 0.6)],
        "drop_group" => Vec::new(),
        _ => vec![
            Piece::Text(g.letters("Options", p)),
            Piece::Icon(p.id("i:host"), 0.6),
        ],
    };
    let mut opener = Opener::new(TRIGGER, PANEL, g.host, Opening::Stretch);
    opener.behind = g.page();
    match g.name {
        "drop_bottom" => opener.surface = Surface::Frosted,
        "drop_quick" => (opener.surface, opener.tempo) = (Surface::Liquid, Some(Tempo::Quick)),
        "drop_quick2" => opener.tempo = Some(Tempo::Quick),
        _ => {}
    }
    opener.button = (g.name == "drop_group")
        .then(|| g.inner("button", 1))
        .flatten();
    let mut m = GlassDropdownMenu::out_of(opener, face, rows);
    if let Some(over) = over {
        m = m.over(over);
    }
    if g.name == "drop_bottom" {
        m = m.from_bottom();
    }
    m.menu.dark = g.dark;
    Box::new(m)
}

impl Opens for GlassDropdownMenu {
    fn opener(&self) -> &Opener {
        &self.menu.opener
    }
    fn rows(&self) -> Vec<PictureId> {
        // (The line between them is a `data-glass-item` too.)
        let says = |r: &Row| r.label.letters.first().map_or(PictureId::MAX, |l| l.0);
        self.menu.rows.iter().map(says).collect()
    }
}

fn main() {
    opened::all(build);
}
