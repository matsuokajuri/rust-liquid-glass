//! Holds [`GlassPopover`] against recordings of the original: `cargo run --example compare_popover -- recording.json …`

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/opened.rs"]
mod opened;
#[path = "common/pixels.rs"]
mod pixels;

use liquid_glass::components::opener::{Opener, Piece};
use liquid_glass::components::popover::{Block, Close, GlassPopover};
use liquid_glass::place::{Align, Over, Side};
use liquid_glass::popup::Opening;
use liquid_glass::scene::PictureId;
use liquid_glass::spring::Tempo;
use liquid_glass::surface::Surface;
use opened::{Given, Opens, PANEL, Pictures, TRIGGER};

fn build(g: &Given, p: &mut Pictures) -> Box<dyn Opens> {
    let mark = p.id("i:row");
    let mut text = |says: &str| g.words("words", says, p);
    let blocks = vec![
        Block::Title(text("Remind me")),
        Block::Text(text("We will send one notification, then leave you alone.")),
        Block::Closes(vec![
            Close {
                label: text("In an hour"),
                icon: Some(mark),
                solid: false,
                start: true,
            },
            Close {
                label: text("Tonight at 8"),
                icon: None,
                solid: false,
                start: true,
            },
            Close {
                label: text("Tomorrow morning"),
                icon: None,
                solid: true,
                start: false,
            },
        ]),
    ];
    let face = vec![
        Piece::Icon(p.id("i:host"), 1.0),
        Piece::Text(g.letters("Remind me", p)),
    ];
    let mut opener = Opener::new(TRIGGER, PANEL, g.host, Opening::Morph);
    opener.behind = g.page();
    match g.name {
        "pop_top" => opener.surface = Surface::Liquid,
        "pop_quick" => (opener.surface, opener.tempo) = (Surface::Frosted, Some(Tempo::Quick)),
        _ => {}
    }
    let mut m = GlassPopover::out_of(opener, face, blocks);
    match g.name {
        "pop_edge" => (m.over, m.opener.from_bottom) = (Some(Over::Edge), false),
        "pop_top" => {
            (m.over, m.side, m.align) = (Some(Over::Edge), Side::Top, Align::Start);
        }
        _ => {}
    }
    Box::new(m)
}

impl Opens for GlassPopover {
    fn faint(&self, says: &str) -> f64 {
        if says.starts_with("We will") {
            0.7
        } else {
            1.0
        }
    }

    fn opener(&self) -> &Opener {
        &self.opener
    }
    fn rows(&self) -> Vec<PictureId> {
        let closes = self.blocks.iter().filter_map(|b| match b {
            Block::Closes(all) => Some(all),
            _ => None,
        });
        closes.flatten().map(|c| c.label.letters[0].0).collect()
    }
}

fn main() {
    opened::all(build);
}
