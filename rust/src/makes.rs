//! What the kit's panes are made of: the glass of a Card (glass-card.tsx), and of everything that
//! opens over the page (glass-dialog.tsx, glass-toast.tsx, `surfaceCard` in glass-popup.tsx).
//!
//! A caller's own `optics` are laid over these: change the fields of the [`Make`] that comes back.

use super::layer::{Bend, Make, Optics, Painted};
use super::surface::{PANEL_DARK, Surface, panel_dark, resolved};
use super::view::{Rgb, Tuning};

/// A Card's glass, as its props say it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardLook {
    /// Which glass. The card's own default is [`Surface::Frosted`].
    pub surface: Surface,
    /// `frosted`: how much of the material there is, from `clear` (0: more of what is behind shows
    /// through) to `tinted` (1: frostier, flatter). 0.5 is the material as it is.
    pub amount: f64,
    /// `frosted` and `clear`: coloured glass. Its opacity is how strongly it colours.
    pub color: Option<(Rgb, f64)>,
    /// `frosted` and `clear`: the glass answers what is behind it (busy, bright or flat), so what sits on it stays
    /// readable: see [`Layer::read`](super::layer::Layer::read).
    pub adaptive: bool,
    /// `liquid`: how much tint covers the backdrop (0–1). `None`: 0.85 of white on a light page, 0.62 of
    /// a dark grey on a dark one; yours applies to both.
    pub tint: Option<f64>,
    /// `liquid`: how much the backdrop is frosted, in px like CSS `blur()`.
    pub blur: f64,
    /// `material="tinted"`: painted in this colour, the card's own background, and its border.
    pub painted: Option<Painted>,
}

impl Default for CardLook {
    fn default() -> Self {
        Self {
            surface: Surface::Frosted,
            amount: 0.5,
            color: None,
            adaptive: true,
            tint: None,
            blur: 3.0,
            painted: None,
        }
    }
}

impl CardLook {
    /// Its glass on a dark page, or a light one.
    pub fn make(&self, dark: bool) -> Make {
        let plain = liquid(dark);
        let surface = self.surface;
        let looked = self.painted.is_none() && matches!(surface, Surface::Frosted | Surface::Clear);
        Make {
            surface,
            // A `hybrid` card is the kit's own card on a dark page.
            dark_surface: (surface == Surface::Hybrid).then_some(Surface::Liquid),
            looked,
            adaptive: looked && self.adaptive,
            amount: if looked { self.amount } else { 0.5 },
            dye: self.color.filter(|_| looked).map(|([r, g, b], a)| {
                let [r, g, b, a] = resolved([r, g, b, a]);
                ([r, g, b], a)
            }),
            painted: self.painted,
            tint: self.tint.unwrap_or(plain.tint),
            blur: self.blur.max(0.0),
            ..plain
        }
    }

    /// Whether the card lays its two soft CSS shadows under it. (The `frosted` and `clear` faces cast their own;
    /// a `hybrid` card has that face on a light page only.)
    pub fn casts(&self, dark: bool) -> bool {
        self.painted.is_some()
            || match self.surface {
                Surface::Frosted | Surface::Clear => false,
                Surface::Hybrid => dark,
                Surface::Liquid => true,
            }
    }
}

/// A Card's optics (CARD_OPTICS). The rim pulls the backdrop towards the centre by 6.5% of the viewport,
/// fading as (1 − d / (0.7 × half))^12, so the bend stays close to the edge, 1.5 times as saturated.
/// Light glass draws no line at its edge. No colour split, no light: the drop shadow is CSS.
fn optics() -> Optics {
    Optics {
        tune: Tuning {
            bend_curve: 12.0,
            saturation: 1.5,
            ..Tuning::default()
        },
        bend: Bend::Radial,
        border_width: 0.95,
        refraction: Some(1.0),
        bend_depth: Some(0.7),
        dispersion: Some(0.0),
        light: 0.0,
        cursor_light: false,
        shadow: 0.0,
        ..Optics::default()
    }
}

/// The `liquid` Card: a 3 px frost over the bent picture under an 85% white tint (62% of rgb(40 40 40) on
/// a dark page). Dark glass has a white line at 45% just inside its rim, 0.95 px wide, and a 0.1 px black
/// outline at 17% on its very edge. The dark tint, the frost and the saturation are those of Glisse's
/// glass (github.com/0kzh/glisse, MIT).
pub fn liquid(dark: bool) -> Make {
    let mut optics = optics();
    if dark {
        optics.dark_color = [f64::from(0x28_u8) / 255.0; 3];
        optics.border = Some(([1.0; 3], 0.45));
        optics.outline = Some(([0.0; 3], 0.17, 0.1));
    }
    Make {
        surface: Surface::Liquid,
        tint: if dark { 0.62 } else { 0.85 },
        blur: 3.0,
        swell: false,
        optics,
        ..Make::default()
    }
}

/// The glass of every surface that opens over the page: a 60% tint (white, or the controls' own grey
/// on a dark page: [`PANEL_DARK`]), a 10.25 px frost that lets 11% of the sharp page through and is a little
/// heavier at the rim, a bend that stays close to the edge, in the frame of a frosted Card: the light on its rim,
/// the dark line outside it, and its corners.
fn pane(dark: bool) -> Make {
    let mut m = liquid(dark);
    let (color, tint) = if dark { PANEL_DARK } else { ([1.0; 3], 0.6) };
    (m.tint, m.blur) = (tint, 10.25);
    m.optics.border = None;
    m.optics.dark_color = color;
    m.optics.frame = true;
    m.optics.frost_mix = 0.89;
    m.optics.tune.frost_edge = 1.15;
    m
}

/// A Dialog's pane. (It keeps the dark Card's outline on its very edge.)
pub fn dialog(dark: bool) -> Make {
    pane(dark)
}

/// A Toast. It travels over a page that stays where it is, and takes its picture of that page this much
/// wider than itself; it keeps its width, so its canvas ends 14 px past it.
pub fn toast(dark: bool) -> Make {
    let mut m = pane(dark);
    m.optics.border_width = 0.3;
    m.optics.outline = None;
    (m.slack, m.fixed_width) = ([96.0, 240.0], true);
    m
}

/// A card that opens over the page in a component of its own (a menu's submenu): `surfaceCard`.
pub fn sheet(dark: bool) -> Make {
    let mut m = pane(dark);
    m.optics.outline = None;
    m
}

/// What opens over a dark page where the controls around it are made of `around`: `liquid` ones are tinted black,
/// and so is this (`usePanelDark`).
pub fn beside(mut m: Make, around: Surface, dark: bool) -> Make {
    if dark {
        (m.optics.dark_color, m.tint) = panel_dark(around);
    }
    m
}

/// The glass of a text field (OPTICS of glass-input.tsx, the same as those of glass-search.tsx, so that a field and a
/// search field side by side are one material): a button's glass with a frosted face that takes a quarter of the kit's
/// light, a hairline of dark on its very edge, vivid colour through it and a card's shadow.
pub fn field() -> Make {
    Make {
        tint: 0.74,
        blur: 3.5,
        swell: false,
        optics: Optics {
            tune: Tuning {
                inner: 0.25,
                reflection: 0.25,
                caustic: 0.25,
                rim: 0.75,
                mirror: 0.25,
                saturation: 2.0,
                ..Tuning::default()
            },
            outline: Some(([0.0; 3], 0.13, 0.85)),
            shadow: 1.74,
            shadow_softness: 4.17,
            shadow_offset: 1.82,
            shadow_flush: true,
            ..Optics::default()
        },
        ..Make::default()
    }
}

/// A button of glass painted in a colour of its own (`material="tinted"`).
pub fn tinted(paint: Rgb) -> Make {
    Make {
        paint: Some(paint),
        ..Make::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hybrid_card_is_the_kits_own_on_a_dark_page() {
        let card = CardLook {
            surface: Surface::Hybrid,
            ..CardLook::default()
        };
        let make = card.make(true);
        assert!(make.dark_surface == Some(Surface::Liquid) && !make.looked);
        assert!(card.casts(true) && !card.casts(false));
    }

    #[test]
    fn a_tint_of_yours_is_for_both_pages() {
        let card = CardLook {
            surface: Surface::Liquid,
            tint: Some(0.4),
            ..CardLook::default()
        };
        assert!(
            [true, false]
                .iter()
                .all(|&dark| card.make(dark).tint == 0.4)
        );
    }
}
