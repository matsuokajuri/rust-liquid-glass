//! Which glass the kit's components are made of, and its numbers: glass-surface.tsx.
//!
//! [`Surface::Hybrid`] is what the components are made of when nobody says. One that is given a
//! `tint`, `blur` or `optics` is [`Surface::Liquid`] then: those are that glass's. The lens that moves over Tabs is
//! the clear glass of `liquid`, that of Tab Bar is `frosted`'s, and on a dark page the light on the glass is
//! that of `liquid`, and a Card is its Card, line and all.
//!
//! `frosted` is the regular material of moerat's Liquid Glass (<https://github.com/unzoid/liquid-glass>,
//! `core/material.ts` and its shaders at 918891d): the numbers below are its own, taken as they
//! stand, and so is the way the shader draws them (the `face` functions in lens.wgsl). It builds on
//! ktiays's UiUi and IPR. Do not tune them casually. Its notice:
//!
//! ```text
//! MIT License
//! Copyright (c) 2026 Glass HQ
//! Copyright (c) 2026 unzoid
//! Copyright (c) 2026 ktiays (UiUi)
//! Copyright (c) 2025-2026 ktiays (IPR)
//! Copyright (c) 2024-Present ktiays (Respring)
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy of this software
//! and associated documentation files (the "Software"), to deal in the Software without
//! restriction, including without limitation the rights to use, copy, modify, merge, publish,
//! distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
//! Software is furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all copies or
//! substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
//! BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
//! NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
//! DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
//! ```

use super::spring::{lerp, unit};
use super::view::{Cast, Face, Frame, Rgb};

/// The look only: a component moves, answers the keyboard and is used in the same way on any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Surface {
    /// The kit's own glass: clear, bent deep at the rim, lit from the side.
    Liquid,
    /// A soft, milky glass: what lies behind is blurred, its tones are drawn towards white (black on a
    /// dark page), and the light comes from straight above.
    Frosted,
    /// `Frosted` with a brighter light on its rim, which comes from the side the pointer is on. On a dark
    /// page it is darker.
    #[default]
    Hybrid,
    /// For a card alone: no frost and no tone at all, only the bend, a split of the colours at the
    /// rim, and the light. It is the other material of the same source.
    Clear,
}

/// The frost of `frosted`, in CSS px.
pub const FROST: f64 = 10.0;

/// The face's tone (`lift`, `gain` and `curve`), and its light: shine, sheen, the hairline and its cap.
struct Tone {
    gamma: f64,
    lift: f64,
    gain: f64,
    curve: f64,
    saturation: f64,
    line: [f64; 4],
}

const LIGHT: Tone = Tone {
    gamma: 1.4,
    lift: 128.0 / 255.0,
    gain: 0.55,
    curve: 0.06,
    saturation: 1.2,
    line: [0.198, 0.099, 0.38, 0.3],
};
const DARK: Tone = Tone {
    gamma: 0.8,
    lift: 30.0 / 255.0,
    gain: 0.83,
    curve: 0.405,
    saturation: 1.3,
    line: [0.275, 0.0825, 0.46, 0.0],
};

/// The drop shadow: how far down, its deviation and its strength, under a control, a panel and glass that floats.
const fn cast(y: f64, sigma: f64, alpha: f64) -> Cast {
    Cast { y, sigma, alpha }
}
const CONTROL: Cast = cast(7.0, 2.2, 0.012);
const PANEL: Cast = cast(8.0, 12.0, 0.06);
const FLOATING: Cast = cast(8.0, 24.0, 0.12);
const FLOATING_DARK: Cast = cast(8.0, 24.0, 0.18);

/// `clear`, where it is not `frosted`: how wide its bend is (a share of the shorter side), how far it
/// pulls at most, how far the colours part, and its light.
const BARE: [f64; 3] = [0.36, 1.3, 0.22];
const BARE_LIGHT: [f64; 4] = [0.165, 0.099, 0.34, 0.3];
const BARE_DARK: [f64; 4] = [0.22, 0.0825, 0.34, 0.0];

/// What opens over a dark page (a menu, a popover, a toast, a dialog, an accordion) is tinted so
/// that it is the colour of the controls it opens from: this grey at this cover.
/// It is a flat tint, not a face: it shows a dark page as light as `hybrid`'s dark face does, and a
/// white one dark enough for white text (4.5:1).
pub const PANEL_DARK: (Rgb, f64) = ([0.2, 0.2, 0.2], 0.7);
/// The same beside `liquid` controls, whose dark tint is black.
pub const PANEL_DARK_LIQUID: (Rgb, f64) = ([0.0, 0.0, 0.0], 0.6);

/// The dark tint of a surface that opens over the page, by the glass the controls around it are made of.
pub fn panel_dark(around: Surface) -> (Rgb, f64) {
    if around == Surface::Liquid {
        PANEL_DARK_LIQUID
    } else {
        PANEL_DARK
    }
}

pub fn luminance([r, g, b]: Rgb) -> f64 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// A colour as the page tells it to the glass (`resolveColor`): it is painted on a canvas and read back, and a canvas
/// keeps bytes, its colours multiplied by how clear they are.
pub fn resolved([r, g, b, a]: [f64; 4]) -> [f64; 4] {
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round();
    let a = byte(a);
    let back = |v: f64| byte(byte(v * a / 255.0) / a.max(1.0)) / 255.0;
    [back(r), back(g), back(b), a / 255.0]
}

/// The frame of a frosted Card, for glass with a look of its own (a Dialog, the list that opens
/// out of a Select): the light on its rim and the line outside it.
pub fn frame(dark: bool, body: f64) -> Frame {
    let [shine, sheen, hairline, hairline_cap] = if dark { DARK.line } else { LIGHT.line };
    Frame {
        shine,
        sheen,
        hairline,
        hairline_cap,
        body,
    }
}

/// The face of glass this large (`faceOf`). `amount`: how much of the material there is, on `frosted`.
/// `floating`: it stands off the page (a tab bar), and casts the deeper shadow.
pub fn face(kind: Surface, size: [f64; 2], dark: bool, floating: bool, amount: f64) -> Face {
    let tone = if dark { DARK } else { LIGHT };
    let shorter = size[0].min(size[1]).max(1.0);
    let panel = unit((shorter - 64.0) / 96.0);
    let hybrid = kind == Surface::Hybrid;
    let bare = kind == Surface::Clear;
    // More or less of the material than it has as it is: its frost, its lift on a light page, its
    // range and its saturation.
    let more = if kind == Surface::Frosted {
        unit(amount) - 0.5
    } else {
        0.0
    };
    let range = 1.0 - (if dark { 0.3 } else { 0.5 }) * more;
    let [shine, sheen, hairline, hairline_cap] = match (bare, dark) {
        (true, true) => BARE_DARK,
        (true, false) => BARE_LIGHT,
        _ => tone.line,
    };
    let between = |a: f64, b: f64| lerp(a, b, panel);
    let mut made = Face {
        dark,
        gamma: tone.gamma,
        lift: if dark {
            tone.lift
        } else {
            unit(tone.lift * (1.0 + 0.5 * more))
        },
        gain: tone.gain * range,
        curve: tone.curve * range,
        saturation: tone.saturation * (1.0 - 0.4 * more),
        bezel: (shorter * if bare { BARE[0] } else { 0.25 }).min(20.0),
        pull: (120.0 / shorter).min(if bare { BARE[1] } else { 1.0 }),
        shine: if hybrid { shine * 1.5 } else { shine },
        sheen,
        hairline,
        hairline_cap,
        follow: f64::from(u8::from(hybrid && !dark)),
        kit_light: None,
        share: 1.0,
        spread: 3.0,
        frost: (more != 0.0).then_some(FROST * (1.0 + 0.8 * more)),
        split: 0.0,
        dim: 0.0,
        tint: None,
        squircle: false,
        shadow: match (floating, dark) {
            (true, true) => FLOATING_DARK,
            (true, false) => FLOATING,
            _ => cast(
                between(CONTROL.y, PANEL.y),
                between(CONTROL.sigma, PANEL.sigma),
                between(CONTROL.alpha, PANEL.alpha),
            ),
        },
    };
    if bare {
        made.frost = Some(0.0);
        (made.lift, made.gain, made.curve, made.saturation) = (0.0, 1.0, 0.0, 1.0);
        made.split = BARE[2];
    }
    if hybrid && dark {
        // Its body stays darker over bright colour, so that white text reads there, the light is the
        // kit's own, and the face draws no line around itself.
        (made.gain, made.curve) = (0.62, 0.34);
        made.kit_light = Some(0.6);
        made.hairline = 0.0;
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_the_material_is_the_material_as_it_is() {
        for dark in [false, true] {
            let made = face(Surface::Frosted, [260.0, 180.0], dark, false, 0.5);
            assert_eq!(made.frost, None);
            assert_eq!(made.gain, if dark { 0.83 } else { 0.55 });
            let all = face(Surface::Frosted, [260.0, 180.0], dark, false, 1.0);
            assert!(all.frost == Some(14.0) && all.gain < made.gain);
        }
    }

    #[test]
    fn a_clear_colour_loses_a_little_on_the_page_s_canvas() {
        // #0088ff40, as Chrome reads it back.
        let [r, g, b, a] = resolved([0.0, 136.0 / 255.0, 1.0, 64.0 / 255.0]);
        let bytes = [r, g, b, a].map(|v| (v * 255.0).round());
        assert_eq!(bytes, [0.0, 135.0, 255.0, 64.0]);
        assert_eq!(resolved([0.2, 0.4, 0.6, 1.0]), [0.2, 0.4, 0.6, 1.0]);
        assert_eq!(resolved([1.0, 0.0, 0.0, 0.0]), [0.0; 4]);
    }
}
