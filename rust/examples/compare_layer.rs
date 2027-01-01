//! Holds the glass itself ([`liquid_glass::layer`]) against recordings of the original's `GlassLayer`, with every prop
//! it has: `cargo run --example compare_layer -- recording.json …`

mod common;
#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/pixels.rs"]
mod pixels;
#[path = "common/replay.rs"]
mod replay;

use common::n;
use liquid_glass::adapt::Levels;
use liquid_glass::components::{Component, Event, Tick};
use liquid_glass::engine::{Alight, Engine, Id, View};
use liquid_glass::layer::{Bend, Bud, Dark, Drops, Host, Make, Optics, Painted, Side};
use liquid_glass::scene::{Group, Item, Owner, PictureId, Rect, Scene};
use liquid_glass::surface::Surface;
use liquid_glass::view::Rgb;
use replay::{Given, Part, Pictures, rect};
use serde_json::Value;

const PILL: f64 = 1e9;

struct Glass {
    id: Id,
    told: Value,
    page: Rgb,
    at: Rect,
    /// The mark in its corner, the element of each droplet, and how the content bends.
    dot: PictureId,
    rides: [PictureId; 4],
    bend: PictureId,
    over: bool,
    /// What the page's `pulse` and droplets are now.
    pulse: Value,
    drops: Vec<Value>,
}

fn build(g: &Given, pictures: &mut Pictures) -> (Box<dyn Part>, usize) {
    let t = g.told;
    (
        Box::new(Glass {
            id: g.id,
            told: t.clone(),
            page: g.page,
            at: rect(&t["at"]),
            dot: pictures.id("i:dot"),
            rides: [0, 1, 2, 3].map(|i| pictures.id(&format!("i:ride{i}"))),
            bend: pictures.id("i:bend"),
            over: false,
            pulse: t["g"]["pulse"].clone(),
            drops: t["drops"].as_array().cloned().unwrap_or_default(),
        }),
        1,
    )
}

/// `#rrggbb` or `#rrggbbaa`, as the page's own 8-bit canvas reads it.
fn hex(v: &Value) -> Option<(Rgb, f64)> {
    let s = v.as_str()?.strip_prefix('#')?;
    let part = |i: usize| {
        s.get(i * 2..i * 2 + 2)
            .and_then(|h| u8::from_str_radix(h, 16).ok())
    };
    let c = [0, 1, 2].map(|i| f64::from(part(i).unwrap_or(0)) / 255.0);
    Some((c, f64::from(part(3).unwrap_or(255)) / 255.0))
}

fn surface(v: &Value) -> Option<Surface> {
    Some(match v.as_str()? {
        "liquid" => Surface::Liquid,
        "frosted" => Surface::Frosted,
        "clear" => Surface::Clear,
        _ => Surface::Hybrid,
    })
}

/// A line: its colour, how clear it is, and (the outline) how wide.
fn line(o: &Value, what: &str) -> Option<(Rgb, f64)> {
    let (c, a) = hex(&o[format!("{what}Color")])?;
    Some((c, o[format!("{what}Alpha")].as_f64()? * a))
}

fn optics(o: &Value) -> Optics {
    let mut out = Optics::default();
    let set = |to: &mut f64, name: &str| {
        if let Some(v) = o[name].as_f64() {
            *to = v;
        }
    };
    for (to, name) in [
        (&mut out.tune.rim, "rim"),
        (&mut out.tune.rim_width, "rimWidth"),
        (&mut out.tune.fresnel, "fresnel"),
        (&mut out.tune.inner, "inner"),
        (&mut out.tune.reflection, "reflection"),
        (&mut out.tune.caustic, "caustic"),
        (&mut out.tune.mirror, "mirror"),
        (&mut out.tune.bend_curve, "bendCurve"),
        (&mut out.tune.saturation, "saturation"),
        (&mut out.tune.frost_edge, "frostEdge"),
        (&mut out.border_width, "borderWidth"),
        (&mut out.frost_mix, "frostMix"),
        (&mut out.clear_blur, "clearBlur"),
        (&mut out.clear_blur_edge, "clearBlurEdge"),
        (&mut out.magnify, "magnify"),
        (&mut out.zoom, "zoom"),
        (&mut out.rim_shine, "rimShine"),
        (&mut out.light, "light"),
        (&mut out.bevel, "bevel"),
        (&mut out.shadow, "shadow"),
        (&mut out.shadow_softness, "shadowSoftness"),
        (&mut out.shadow_offset, "shadowOffset"),
    ] {
        set(to, name);
    }
    out.refraction = o["refraction"].as_f64();
    out.bend_depth = o["bendDepth"].as_f64();
    out.dispersion = o["dispersion"].as_f64();
    out.bend = match o["bendMode"].as_str() {
        Some("radial") => Bend::Radial,
        Some("bezel") => Bend::Bezel,
        _ => Bend::Edge,
    };
    out.frame = o["frame"] == true;
    out.shadow_flush = o["shadowFlush"] == true;
    out.pointer_light = o["pointerLight"] != false;
    out.cursor_light = o["cursorLight"] != false;
    out.tint_color = hex(&o["tintColor"]).map(|c| c.0);
    let wide = o["outlineWidth"].as_f64().unwrap_or(1.0);
    out.border = line(o, "border");
    out.outline = line(o, "outline").map(|(c, a)| (c, a, wide));
    let dark = &o["dark"];
    if let Some((c, _)) = hex(&dark["tintColor"]) {
        out.dark_color = c;
    }
    out.dark = Dark {
        tint: dark["tint"].as_f64(),
        border: line(dark, "border"),
        outline: line(dark, "outline").map(|(c, a)| (c, a, wide)),
    };
    out
}

impl Glass {
    fn make(&self) -> Make {
        let g = &self.told["g"];
        let look = &g["look"];
        let surface_ = surface(&g["surface"]).unwrap_or(Surface::Liquid);
        let (tint, blur) = (g["tint"].as_f64(), g["blur"].as_f64());
        let bg = &self.told["bg"];
        let border = &self.told["line"];
        let slack = &g["slack"];
        Make {
            surface: surface_,
            floating: g["floating"] == true,
            amount: look["amount"].as_f64().unwrap_or(0.5),
            dye: hex(&look["color"]),
            painted: (g["material"] == "tinted").then(|| Painted {
                fill: replay::color(bg),
                border: (border[0].as_f64() > Some(0.0)).then(|| replay::color(&border[1])),
            }),
            dark_surface: surface(&g["darkSurface"]),
            flash: g["flash"].as_f64().unwrap_or(0.0),
            adaptive: look["adaptive"] == true,
            looked: look.is_object() && matches!(surface_, Surface::Frosted | Surface::Clear),
            tint: tint.unwrap_or(0.6),
            blur: blur.unwrap_or(0.0),
            covers: surface_ == Surface::Liquid
                && tint.is_none()
                && blur.is_none()
                && g["optics"]["dark"]["tint"].is_null(),
            optics: optics(&g["optics"]),
            rest_height: g["restHeight"].as_f64(),
            swell: g["swell"] != false,
            slack: [n(&slack["x"]), n(&slack["y"])],
            fixed_width: slack["fixedWidth"] == true,
            ..Make::default()
        }
    }

    /// The mark in its corner, inside its border.
    fn dot_at(&self) -> Rect {
        let line = self.told["line"][0].as_f64().unwrap_or(0.0);
        Rect::new(self.at.x + line + 10.0, self.at.y + line + 6.0, 10.0, 10.0)
    }

    /// The choice under the pointer, where the scene has one in this glass.
    fn choice(&self, at: [f64; 2]) -> Option<[f64; 2]> {
        let c = self.told["choice"].as_array()?;
        let c = Rect::new(
            self.at.x + n(&c[0]),
            self.at.y + n(&c[1]),
            n(&c[2]),
            n(&c[3]),
        );
        let on = |i: usize, from: f64, size: f64| (from..from + size).contains(&at[i]);
        (on(0, c.x, c.w) && on(1, c.y, c.h)).then_some([c.w, c.h])
    }
}

impl Component for Glass {
    fn event(&mut self, event: &Event, engine: &mut Engine) -> bool {
        let hit = |engine: &Engine, at| engine.views.get(&self.id).is_some_and(|v| v.hit(at));
        match *event {
            Event::Move(at) => {
                let over = hit(engine, at);
                engine.pointer(at);
                if over != self.over {
                    self.over = over;
                    if over {
                        engine.enter(self.id);
                    } else {
                        engine.leave(self.id);
                    }
                }
            }
            Event::Down(at) if hit(engine, at) => engine.down(self.id, at, self.choice(at)),
            Event::Up(_) => engine.up(),
            _ => {}
        }
        true
    }

    fn step(&mut self, _: Tick, engine: &mut Engine) -> bool {
        let make = self.make();
        let r = &self.told["r"];
        let corners = match r.as_array() {
            Some(all) => [0, 1, 2, 3].map(|i| n(&all[i])),
            None => [r.as_f64().unwrap_or(PILL); 4],
        };
        let v = engine
            .views
            .entry(self.id)
            .or_insert_with(|| View::new(Make::default()));
        v.pull = make.swell;
        (v.make, v.visible) = (make, true);
        v.host = Some(Host::of(self.at, corners, self.page));
        // (The dot on it is hit as the glass is, where it reaches past a round corner too.)
        v.reach = Some(self.dot_at());
        v.wordless = true;
        v.layer.over_text = Some(false);
        v.layer.drops = match self.told["g"]["droplet"].as_str() {
            Some("apart") => Drops::Apart,
            Some("merged") => Drops::Merged,
            _ => Drops::None,
        };
        let how = self
            .drops
            .first()
            .map_or("", |d| d[3].as_str().unwrap_or(""));
        v.layer.side = match how {
            "above" => Side::Above,
            "beside" => Side::Beside,
            _ => Side::Row,
        };
        v.layer.buds.clear();
        if v.layer.drops != Drops::None && (self.drops.len() > 1 || !how.is_empty()) {
            v.layer.buds.extend(self.drops.iter().map(|d| Bud {
                x: n(&d[0]) + n(&d[2]) / 2.0 - self.at.w / 2.0,
                y: n(&d[1]) + n(&d[2]) / 2.0 - self.at.h / 2.0,
                r: n(&d[2]) / 2.0,
            }));
        }
        if self.told["g"]["pulse"] != self.pulse {
            self.pulse = self.told["g"]["pulse"].clone();
            engine.pulse(self.id, self.told["g"]["pulseHold"].as_f64());
        }
        false
    }

    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let Some(v) = engine.views.get(&self.id) else {
            return;
        };
        scene.within(Owner::Host(self.id), |s| {
            s.glass(self.id);
            let dot = self.dot_at();
            let how = Group {
                matrix: v.carry(),
                ..Group::default()
            };
            let svg = Group {
                svg: Some(dot),
                ..Group::default()
            };
            s.group(how, |s| {
                s.group(svg, |s| s.items.push(Item::Picture(self.dot, dot)));
            });
            // (Not places on the page: what the styles say.)
            for (ride, id) in v.layer.rides().iter().zip(self.rides) {
                let at = Rect::new(ride.x, 0.0, ride.size, ride.out);
                s.items.push(Item::Picture(id, at));
            }
            let [x, y] = v.layer.bend();
            if [x, y] != [1.0; 2] {
                s.items
                    .push(Item::Picture(self.bend, Rect::new(x, y, 1.0, 1.0)));
            }
        });
    }
}

impl Part for Glass {
    fn told(&mut self, entry: &[Value], engine: &mut Engine) {
        match entry[1].as_str() {
            Some("told") => {
                let i = self.told["n"].as_u64().unwrap_or(0);
                if let Some(now) = entry[3][format!("g{i}")].as_object() {
                    for (k, v) in now {
                        self.told["g"][k] = v.clone();
                    }
                }
                for what in ["bg", "line"] {
                    if let Some(v) = entry[3].get(format!("{what}{i}")) {
                        self.told[what] = v.clone();
                    }
                }
            }
            // (Made to light up by the scene.)
            Some("lit") if entry[3] == self.told["n"] => engine.light(self.id, Alight::default()),
            Some("read") => {
                let size = [3, 4].map(|i| n(&entry[i]));
                if size == [self.at.w, self.at.h] {
                    let px = base64(entry[6].as_str().unwrap_or(""));
                    let (w, h) = (size[0] as u32, size[1] as u32);
                    let at = |x: u32, y: u32| {
                        let i = ((y * w + x) * 3) as usize;
                        [0, 1, 2].map(|c| f64::from(px.get(i + c).copied().unwrap_or(0)) / 255.0)
                    };
                    let levels = Levels::read([w, h], n(&entry[5]), at);
                    if let Some(v) = engine.views.get_mut(&self.id) {
                        v.layer.read(levels);
                    }
                }
            }
            _ => {}
        }
    }
}

fn base64(s: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let s = s.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for four in s.chunks(4) {
        let mut all = 0u32;
        for i in 0..4 {
            all = all << 6 | four.get(i).map_or(0, |c| u32::from(value(*c)));
        }
        out.extend(&all.to_be_bytes()[1..four.len().max(1)]);
    }
    out
}

fn main() {
    replay::all(build);
}
