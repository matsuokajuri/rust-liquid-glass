//! Holds [`GlassMenu`] against recordings of the original: `cargo run --example compare_menu -- recording.json …`

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/opened.rs"]
mod opened;
#[path = "common/pixels.rs"]
mod pixels;

use liquid_glass::components::menu::GlassMenu;
use liquid_glass::components::opener::{Opener, Piece};
use liquid_glass::components::rows::{Kind, Marks, Row};
use liquid_glass::components::{Component, Event, Tick};
use liquid_glass::engine::Engine;
use liquid_glass::place::{Align, Side};
use liquid_glass::popup::Opening;
use liquid_glass::scene::{PictureId, Scene};
use liquid_glass::spring::Tempo;
use liquid_glass::surface::Surface;
use opened::{Given, Opens, PANEL, Pictures, SUBS, TRIGGER};

struct One(GlassMenu);

fn build(g: &Given, p: &mut Pictures) -> Box<dyn Opens> {
    let mark = p.id("i:row");
    let mut text = |says: &str| g.words("words", says, p);
    let rows = match g.name {
        "menu_opts" => vec![
            Row::label(text("View")),
            Row::check(text("Grid"), true),
            Row::check(text("Names"), false),
            Row::line(),
            Row::label(text("Sort by")),
            Row::radio(text("Date"), true),
            Row::radio(text("Size"), false),
            Row::line(),
            Row::item(text("Save")).icon(mark).keys(text("Ctrl S")),
            Row::item(text("Print")).keys(text("Ctrl+P")),
        ],
        "menu_group" => vec![Row::item(text("One")), Row::item(text("Two"))],
        _ => {
            let inner = ["Favourites", "Archive", "New folder\u{2026}"];
            let inner = inner.map(|s| Row::item(g.words("sub_words", s, p))).into();
            let mut text = |says: &str| g.words("words", says, p);
            vec![
                Row::item(text("Save to library")).icon(mark),
                Row::item(text("Share")).icon(mark),
                Row::item(text("Download")).icon(mark).disabled(),
                Row::sub(text("Move to"), SUBS, inner).icon(mark),
                Row::line(),
                Row::item(text("Delete")).icon(mark).destructive(),
            ]
        }
    };
    let face = match g.name {
        "menu_wide" => vec![Piece::Text(g.words("host_words", "More", p))],
        "menu_group" => Vec::new(),
        _ => vec![Piece::Icon(p.id("i:host"), 1.0)],
    };
    let mut opener = Opener::new(TRIGGER, PANEL, g.host, Opening::Grow);
    opener.behind = g.page();
    let mut m = GlassMenu::out_of(opener, face, rows);
    m.dark = g.dark;
    m.marks = Marks {
        check: p.id("i:check"),
        more: p.id("i:more"),
    };
    m.align = Align::Center;
    match g.name {
        "menu_opts" | "menu_wide" => m.align = Align::Start,
        "menu_group" => m.align = Align::End,
        "menu_top" => {
            (m.side, m.align) = (Side::Top, Align::End);
            m.opener.surface = Surface::Liquid;
        }
        "menu_left" => {
            (m.side, m.align) = (Side::Left, Align::Start);
            m.opener.surface = Surface::Frosted;
        }
        "menu_right" => {
            (m.side, m.align, m.off) = (Side::Right, Align::End, 20.0);
            m.opener.tempo = Some(Tempo::Quick);
        }
        _ => {}
    }
    m.opener.focus(g.name == "menu_keys", true);
    Box::new(One(m))
}

impl Component for One {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        self.0.event(event, engine)
    }
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.0.step(tick, engine)
    }
    fn shape(&mut self, engine: &mut Engine) {
        self.0.shape(engine);
    }
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        self.0.paint(engine, scene);
    }
}

impl Opens for One {
    fn opener(&self) -> &Opener {
        &self.0.opener
    }
    fn rows(&self) -> Vec<PictureId> {
        let items = self.0.rows.iter().filter(|r| r.kind != Kind::Line);
        let items = items.filter(|r| r.is_item());
        items.map(|r| r.label.letters[0].0).collect()
    }
}

fn main() {
    opened::all(build);
}
