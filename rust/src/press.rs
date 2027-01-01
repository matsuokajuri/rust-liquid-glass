//! What a press does: a light that comes up where it lands and spreads (GLOW), the light from
//! within while it is held (LIGHT), and the glass coming after the pointer like gel (PULL).
//! Line by line from engine.ts of the original.

use std::f64::consts::TAU;

use super::spring::{
    GLOW, GLOW_SMALL, Glow, Spring, lerp, light, pull, rubber_band, smooth, tune, unit,
};
use super::surface::luminance;
use super::view::{Glowing, Halo, Lens};

/// The flash of a press: it comes up where the press landed, spreads, and fades once let go.
#[derive(Clone, Debug, Default)]
pub struct Flash {
    pub glow: Spring,
    pub spread: Spring,
    at: [f64; 2],
    hold: f64,
    level: f64,
    small: f64,
    height: f64,
    /// A pointer holds it, or a key.
    pub held: bool,
    pub key: bool,
    choice: bool,
    halo: bool,
    brief: bool,
}

/// How to light it.
#[derive(Clone, Copy, Debug)]
pub struct Strike {
    /// Where the press landed, from the middle of the glass.
    pub at: [f64; 2],
    /// The size of the glass as it shows now.
    pub shown: [f64; 2],
    /// The size of what is pressed (in a menu: the row).
    pub on: [f64; 2],
    pub choice: bool,
    pub halo: bool,
    pub brief: bool,
    /// How much of a press it is worth (`flash` of a view).
    pub share: f64,
}

impl Flash {
    fn tune(&self) -> Glow {
        let t = Glow::between(GLOW, GLOW_SMALL, self.small);
        if self.brief { t.brief() } else { t }
    }

    pub fn strike(&mut self, s: Strike) {
        if self.glow.x < 0.08 {
            self.spread = Spring::at(0.0);
        }
        self.at = [0, 1].map(|i| s.at[i].clamp(-s.shown[i] / 2.0, s.shown[i] / 2.0));
        (self.choice, self.halo, self.brief) = (s.choice, s.halo, s.brief);
        self.height = s.on[1];
        self.small = if s.choice {
            0.0
        } else {
            1.0 - smooth(2.0, 2.4, s.on[0] / s.on[1].max(1.0))
        };
        let t = self.tune();
        let more = if s.choice { t.select } else { s.share };
        self.level = (self.glow.x.max(0.0) + more).min(t.stack * s.share);
        self.hold = t.hold;
    }

    pub fn step(&mut self, dt: f64, still: bool) -> bool {
        if still {
            let changed = self.glow.x != 0.0;
            self.glow = Spring::default();
            self.spread = Spring::default();
            self.hold = 0.0;
            return changed;
        }
        let holding = self.hold > 0.0;
        let lit = self.held || self.key || holding;
        self.hold -= dt;
        // (Steps that add up to the hold exactly end it, whatever their sum is off by.)
        if self.hold < 1e-9 {
            self.hold = 0.0;
        }
        let t = self.tune();
        let speed = if lit { t.rise_speed } else { t.fade_speed };
        let to = if lit { self.level } else { 0.0 };
        let a = self.glow.step(to, tune(speed, 1.0), dt);
        let wide = f64::from(u8::from(lit || self.glow.x > 0.004));
        let b = self.spread.step(wide, tune(t.spread_speed, 1.0), dt);
        holding || a || (b && self.glow.x > 0.004)
    }

    /// The light as the lens takes it. The canvas is scaled with the host by `grow`: divided back out.
    pub fn shown(&self, grow: f64) -> Option<Glowing> {
        if self.glow.x <= 0.004 {
            return None;
        }
        let t = self.tune();
        let k = grow.max(0.5);
        let far = unit(self.spread.x);
        let reach = if self.choice {
            t.select_reach + t.select_spread * far
        } else {
            t.reach + t.spread * far
        };
        Some(Glowing {
            x: self.at[0] / k,
            y: self.at[1] / k,
            r: self.height * reach,
            amount: self.glow.x.max(0.0) * t.amount,
            blob: 1.0,
            halo: self.halo.then_some(Halo::Body(t.halo)),
        })
    }
}

/// The light from within while the glass is held.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lit {
    pub glow: Spring,
    /// Where the light is, from the middle of the lens.
    pub at: [f64; 2],
    pub press: bool,
    pub key: bool,
    /// The press landed on the second body (`Blob`): the light takes its size from it.
    pub on_blob: bool,
    /// Where the middle of the lens was in the window when it was last drawn.
    pub home: [f64; 2],
}

impl Lit {
    /// The press is on the glass (or the glass has come under a held pointer): the light comes up
    /// there and does not follow the pointer.
    pub fn press_at(&mut self, at: [f64; 2], m: &Lens) -> bool {
        let off = [at[0] - m.screen[0], at[1] - m.screen[1]];
        let on_body = (off[0] - m.body_x).abs() <= m.hx && off[1].abs() <= m.hy;
        let on_blob = m
            .blob
            .as_ref()
            .is_some_and(|b| (off[0] - b.x).abs() <= b.hx && (off[1] - b.y).abs() <= b.hy);
        if self.press || !(on_body || on_blob) {
            return false;
        }
        (self.press, self.at, self.on_blob) = (true, off, on_blob && !on_body);
        true
    }
    pub fn step(&mut self, dt: f64, still: bool) -> bool {
        let held = self.press || self.key;
        let target = if held { light::PRESS } else { 0.0 };
        if still {
            let changed = self.glow.x != target;
            self.glow = Spring::at(target);
            return changed;
        }
        let t = if held {
            tune(TAU / light::RISE, 1.0 - light::RISE_BOUNCE)
        } else {
            tune(TAU / light::FADE, 1.0)
        };
        self.glow.step(target, t, dt)
    }

    /// Where, how large and how white it is.
    pub fn shown(&self, m: &Lens) -> Option<[f64; 4]> {
        let shine = if m.pointer_light {
            unit(self.glow.x)
        } else {
            0.0
        };
        if shine <= 0.0 {
            return None;
        }
        let side = match &m.blob {
            Some(b) if self.on_blob => b.hx.max(b.hy),
            _ => m.hx.max(m.hy),
        };
        let span = (light::SIZE * 2.0 * side).clamp(light::SIZE_MIN, light::SIZE_MAX);
        let page = smooth(0.25, 0.6, luminance(m.surface));
        let strength = unit(lerp(light::STRENGTH_DARK, light::STRENGTH, page));
        Some([self.at[0], self.at[1], span, shine * strength])
    }
}

/// Held and dragged away, the glass comes a little way and stretches along the pull.
#[derive(Clone, Debug, Default)]
pub struct Pulled {
    pub x: Spring,
    pub y: Spring,
    by: Option<By>,
    drift: [f64; 2],
}

#[derive(Clone, Copy, Debug)]
struct By {
    from: [f64; 2],
    now: [f64; 2],
    home: [f64; 2],
    last: [f64; 2],
    size: f64,
}

/// What the pull makes of the glass: how far it is from its rest and how it is stretched each way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub x: f64,
    pub y: f64,
    pub sx: f64,
    pub sy: f64,
}

impl Default for Stretch {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            sx: 1.0,
            sy: 1.0,
        }
    }
}

impl Pulled {
    pub fn held(&self) -> bool {
        self.by.is_some()
    }

    /// Held at `at`; `home` is the middle of the glass at rest, `size` its width and height.
    pub fn hold(&mut self, at: [f64; 2], home: [f64; 2], size: [f64; 2]) {
        self.by = Some(By {
            from: at,
            now: at,
            home,
            last: home,
            size: size[0].max(size[1]),
        });
        self.drift = [0.0; 2];
    }

    pub fn move_to(&mut self, at: [f64; 2]) {
        if let Some(by) = &mut self.by {
            by.now = at;
        }
    }

    pub fn let_go(&mut self) {
        self.by = None;
    }

    pub fn step(
        &mut self,
        dt: f64,
        still: bool,
        home: [f64; 2],
        size: [f64; 2],
    ) -> (Stretch, bool) {
        if still {
            (self.x, self.y) = (Spring::default(), Spring::default());
            self.drift = [0.0; 2];
            return (Stretch::default(), false);
        }
        let quiet = Spring::default();
        if self.by.is_none() && self.x == quiet && self.y == quiet && self.drift == [0.0; 2] {
            return (Stretch::default(), false);
        }
        let side = size.map(|v| v.max(1.0));
        let longest = side[0].max(side[1]);
        let small = longest <= pull::SMALL_UNTIL;
        let mut to = [0.0; 2];
        if let Some(by) = &mut self.by {
            let limit = if small {
                pull::SMALL_REACH + pull::SMALL_REACH_PER_PX * longest
            } else {
                (pull::REACH + pull::REACH_PER_PX * longest).min(pull::REACH_MAX)
            };
            for i in 0..2 {
                let off = if small {
                    by.now[i] - by.from[i] - (home[i] - by.home[i])
                } else {
                    by.now[i] - by.now[i].clamp(home[i] - side[i] / 2.0, home[i] + side[i] / 2.0)
                };
                to[i] = rubber_band(off, limit, pull::RESISTANCE);
                if dt > 0.0 {
                    let speed = (home[i] - by.last[i]) / dt;
                    self.drift[i] += (speed - self.drift[i]) * (dt * pull::DRIFT_IN).min(1.0);
                }
            }
            by.last = home;
        } else {
            for d in &mut self.drift {
                *d = if d.abs() < 1.0 {
                    0.0
                } else {
                    *d * (-dt * pull::DRIFT_OUT).exp()
                };
            }
        }
        let spring = match &self.by {
            Some(by) => tune(TAU / (pull::FOLLOW + pull::FOLLOW_PER_PX * by.size), 1.0),
            None => tune(TAU / pull::RELEASE, 1.0 - pull::RELEASE_BOUNCE),
        };
        let mx = self.x.step(to[0], spring, dt);
        let my = self.y.step(to[1], spring, dt);
        let most = if small {
            pull::SMALL_STRETCH_MAX
        } else {
            pull::STRETCH_MAX
        };
        let along = |s: Spring, length: f64, drift: f64| {
            (pull::STRETCH * s.x.abs() / length
                + pull::STRETCH_PER_SPEED * s.v.abs()
                + pull::STRETCH_PER_DRIFT * drift.abs())
            .min(most)
        };
        let kx = along(self.x, side[0], self.drift[0]);
        let ky = along(self.y, side[1], self.drift[1]);
        let (sx, sy) = (
            (1.0 + kx) / (1.0 + ky).sqrt(),
            (1.0 + ky) / (1.0 + kx).sqrt(),
        );
        let moving = self.by.is_some() || mx || my || self.drift != [0.0; 2];
        let on = self.x.x.abs() > 0.01 || self.y.x.abs() > 0.01;
        let even = (sx - 1.0).abs() < 1e-4 && (sy - 1.0).abs() < 1e-4;
        let shown = Stretch {
            x: if on { self.x.x } else { 0.0 },
            y: if on { self.y.x } else { 0.0 },
            sx: if even { 1.0 } else { sx },
            sy: if even { 1.0 } else { sy },
        };
        (shown, moving)
    }
}
