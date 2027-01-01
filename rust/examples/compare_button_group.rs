//! Holds [`GlassButtonGroup`] against recordings of the original:
//! `cargo run --example compare_button_group -- recording.json …`

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/looks.rs"]
mod looks;
#[path = "common/pixels.rs"]
mod pixels;
#[path = "common/replay.rs"]
mod replay;

use common::n;
use liquid_glass::components::button_group::{
    Body, GlassButtonGroup, GroupItem, GroupSize, Part as Piece,
};
use liquid_glass::components::{Component, Event, Tick};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::scene::{Group, Item, Owner, PictureId, Scene};
use liquid_glass::spring::Tempo;
use liquid_glass::swap::Shown;
use replay::{Given, Part, Pictures};
use serde_json::Value;

struct One {
    group: GlassButtonGroup,
    /// The glass and the place in it of every item.
    items: Vec<(Id, usize)>,
    /// The labels the first item may take, for the scene where it changes.
    texts: Vec<Shown>,
    /// What stands for an item's box.
    mark: PictureId,
}

struct Builder<'a, 'b> {
    given: &'a Given<'a>,
    pictures: &'b mut Pictures,
    hosts: usize,
    items: Vec<(Id, usize)>,
    texts: Vec<Shown>,
}

impl Builder<'_, '_> {
    fn body(&mut self, t: &Value) -> Body {
        let size = match t["size"].as_str() {
            Some("sm") => GroupSize::Small,
            Some("lg") => GroupSize::Large,
            _ => GroupSize::Medium,
        };
        let kids: Vec<&Value> = t["kids"].as_array().into_iter().flatten().collect();
        let spaces = kids.iter().any(|k| k["kids"].is_array());
        let host = self.hosts;
        self.hosts += usize::from(!spaces);
        let id = self.given.id + host as Id;
        let mut count = 0;
        let mut parts = Vec::new();
        for kid in kids {
            if kid["kids"].is_array() {
                parts.push(self.body(kid).into());
            } else if *kid == "sep" {
                parts.push(Piece::Separator);
            } else if let Some(says) = kid["text"].as_str() {
                // (Its weight is 500: measured apart from the items.)
                let words = self.given.text(host, &format!("{says}|500"));
                parts.push(Piece::Text(self.pictures.words(words, false)));
            } else {
                self.items.push((id, count));
                count += 1;
                parts.push(self.item(kid, host, size).into());
            }
        }
        let mut body = Body::new(id, size, parts);
        body.vertical = t["vertical"] == true;
        body.disabled = t["disabled"] == true;
        body.corners = t["corners"].as_f64();
        body.glass = if t["white"] == true {
            Body::white()
        } else {
            looks::glass(t)
        };
        body
    }

    fn item(&mut self, t: &Value, host: usize, size: GroupSize) -> GroupItem {
        let mut item = if let Some(word) = t["reveal"].as_str() {
            let word = self.pictures.words(self.given.text(host, word), false);
            let icon = self
                .pictures
                .icon(t["icon"].as_str().unwrap_or(""), size.icon());
            GroupItem::reveal(icon, word, t["keep"] == true)
        } else {
            let mut shown = Vec::new();
            for one in t["shown"].as_array().into_iter().flatten() {
                shown.push(match one["text"].as_str() {
                    Some(says) => {
                        Shown::Text(self.pictures.words(self.given.text(host, says), false))
                    }
                    None => {
                        let name = one["icon"].as_str().unwrap_or("");
                        Shown::Piece(self.pictures.icon(name, size.icon()))
                    }
                });
            }
            GroupItem::new(shown)
        };
        for says in t["texts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let words = self.pictures.words(self.given.text(host, says), true);
            self.texts.push(Shown::Text(words));
        }
        item.disabled = t["disabled"] == true;
        item.padding = t["pad"].as_f64();
        item
    }
}

fn build(given: &Given, pictures: &mut Pictures) -> (Box<dyn Part>, usize) {
    let t = given.told;
    let mut b = Builder {
        given,
        pictures,
        hosts: 0,
        items: Vec::new(),
        texts: Vec::new(),
    };
    let body = b.body(t);
    let mut group = GlassButtonGroup::new([n(&t["at"][0]), n(&t["at"][1])], body);
    group.page = given.page;
    group.wraps = t["loop"] != false;
    group.tempo = (t["tempo"] == "quick").then_some(Tempo::Quick);
    let (items, texts, hosts) = (b.items, b.texts, b.hosts);
    let mark = pictures.id("item");
    (
        Box::new(One {
            group,
            items,
            texts,
            mark,
        }),
        hosts,
    )
}

impl Component for One {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        self.group.event(event, engine)
    }
    fn step(&mut self, tick: Tick, engine: &mut Engine) -> bool {
        self.group.step(tick, engine)
    }
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        self.group.paint(engine, scene);
        // (Where each item is, its padding included: the browser says so too.)
        for (at, id, off) in self.group.items() {
            let Some(view) = id.and_then(|id| engine.views.get(&id)) else {
                continue;
            };
            let carried = Group {
                matrix: view.carry(),
                opacity: if off { 0.4 } else { 1.0 },
                ..Group::default()
            };
            scene.within(Owner::Host(id.unwrap_or(0)), |s| {
                s.group(carried, |s| s.items.push(Item::Picture(self.mark, at)));
            });
        }
    }
}

impl Part for One {
    fn bare(&self, scene: &mut Scene) {
        // (The separators are in the text's colour.)
        scene.items.retain(|i| !matches!(i, Item::Fill(..)));
    }

    fn told(&mut self, entry: &[Value], engine: &mut Engine) {
        match entry[1].as_str() {
            Some("focusin") => {
                let here = |(id, at): &(Id, usize)| entry[2] == *id && entry[3] == *at;
                let at = self.items.iter().position(here);
                let by_key = entry[4] == true;
                if at.is_some() && by_key && self.group.focused().is_none() {
                    // (The Tab key: the group itself knows where it comes to.)
                    self.group.focus(true, true, engine);
                }
                if at != self.group.focused() && (by_key || at.is_none()) {
                    println!(
                        "  the focus: theirs {at:?}, ours {:?} at {}",
                        self.group.focused(),
                        entry[0]
                    );
                }
                self.group.focus_on(at, by_key, engine);
            }
            Some("focusout") if self.group.focused().is_some() && self.ours(&entry[2]) => {
                // (Within the group the focus has already gone on by itself.)
                let was = self.group.focused().and_then(|i| self.items.get(i));
                if was.is_some_and(|(id, at)| entry[2] == *id && entry[3] == *at) {
                    self.group.focus_on(None, false, engine);
                }
            }
            Some("told") if !self.texts.is_empty() => {
                let says = entry[3]["t"].as_str().unwrap_or("Follow");
                let find = |x: &&Shown| x.words().is_some_and(|w| w.says == says);
                let next = self
                    .texts
                    .iter()
                    .find(find)
                    .cloned()
                    .expect("a text of the scene");
                self.group.item(0, |i| i.set(0, next));
            }
            _ => {}
        }
    }
}

impl One {
    fn ours(&self, id: &Value) -> bool {
        self.items.iter().any(|(i, _)| *id == *i)
    }
}

fn main() {
    replay::all(build);
}
