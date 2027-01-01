//! How a frosted or clear face answers what lies behind it, so what sits on it stays readable: glass-adapt.ts
//! of the original, itself ported from moerat's Liquid Glass (<https://github.com/unzoid/liquid-glass>,
//! `core/adapt.ts` and `measure.frag.glsl`, MIT), its numbers as they stand. A reading of the page goes in; the
//! face, a little changed, comes out:
//!
//! * frosted glass over text draws its tone towards the label's opposite and casts a deeper shadow; over flat
//!   light it casts a fainter one.
//! * clear glass has no tone of its own. Over bright content it takes a dark layer (up to 35%, more over text)
//!   under light labels; over a flat light page the labels are dark and it needs none.

use super::spring::smooth;
use super::surface::luminance;
use super::view::{Face, Rgb};

/// The page is read at most this often, in seconds.
pub const READ_EVERY: f64 = 0.2;
/// Seconds a reading takes to settle into the glass (SETTLE: frosted, clear), how long the page must call for other
/// labels before they change, and how long that takes.
const SETTLE_FROSTED: f64 = 0.29;
const SETTLE_CLEAR: f64 = 0.55;
const HOLD: f64 = 0.35;
const FADE: f64 = 0.5;
/// The dark layer of clear glass, what text with bright strokes adds to it, and its frost over text (CLEAR).
const DIM: f64 = 0.35;
const BUSY: f64 = 0.25;
const FROST: f64 = 3.0;
/// SHADOW.
const SHADOW_TEXT: f64 = 1.5;
const SHADOW_LIGHT: f64 = 0.5;
/// The least a reading must change to be acted on: of any of its shares, of the layer, of the frost (STEP).
const STEP: [f64; 3] = [0.03, 0.06, 1.0];
const GRID: u32 = 16;
/// The picture is read at most this large (px a side).
const READ: f64 = 384.0;

/// The labels a strong colour of the glass calls for, whatever is behind it: true for light ones, `None` when it
/// leaves that open (`labelsOn` of glass-surface.tsx).
pub fn labels_on(color: Rgb, alpha: f64) -> Option<bool> {
    let luma = luminance(color);
    match () {
        () if alpha < 0.45 => None,
        () if luma < 0.52 => Some(true),
        () if luma > 0.78 => Some(false),
        () => None,
    }
}

/// What lies behind the glass, 0 to 1 each: its mean light, how much that varies, the bright share, and how much
/// fine detail there is (text).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Levels {
    pub luma: f64,
    pub contrast: f64,
    pub bright: f64,
    pub detail: f64,
}

impl Levels {
    /// How large a picture of the glass's place on the page to read, for glass of this size (CSS px).
    pub fn size(glass: [f64; 2]) -> [u32; 2] {
        glass.map(|v| (v + 0.5).floor().clamp(2.0, READ) as u32)
    }

    /// Reads that picture (`readLevels`): `at` gives the colour of a pixel of it. `scale`: how many px of the picture
    /// of the page made one CSS px.
    pub fn read([w, h]: [u32; 2], scale: f64, at: impl Fn(u32, u32) -> Rgb) -> Self {
        let (w, h) = (w.max(1), h.max(1));
        let at = |x: u32, y: u32| luminance(at(x.min(w - 1), y.min(h - 1)));
        let (mut sum, mut squares, mut bright, mut detail) = (0.0, 0.0, 0.0, 0.0);
        for y in 0..GRID {
            for x in 0..GRID {
                // A fixed jitter in each cell keeps the grid from locking onto lines of text.
                let (fx, fy) = (f64::from(x), f64::from(y));
                let jitter = |a: f64, b: f64| ((fx * a + fy * b).sin() * 43758.5453).abs() % 1.0;
                let grid = f64::from(GRID);
                let px = ((fx + jitter(12.9898, 78.233)) / grid * f64::from(w)).floor() as u32;
                let py = ((fy + jitter(39.3468, 11.135)) / grid * f64::from(h)).floor() as u32;
                let l = at(px, py);
                // (1.5 px on: halfway between the next two.)
                detail += ((at(px + 1, py) + at(px + 2, py)) / 2.0 - l).abs()
                    + ((at(px, py + 1) + at(px, py + 2)) / 2.0 - l).abs();
                sum += l;
                squares += l * l;
                bright += f64::from(u8::from(l >= 0.6));
            }
        }
        let n = f64::from(GRID * GRID);
        // Behind frost the page is pictured coarser than it is, and strokes a few px apart have run together there
        // by about as much.
        let coarse = (1.0 / scale.max(1e-6)).clamp(1.0, 2.0);
        let luma = sum / n;
        Self {
            luma,
            contrast: (2.0 * (squares / n - luma * luma).max(0.0).sqrt()).min(1.0),
            bright: bright / n,
            detail: ((2.0 * detail * coarse) / n).min(1.0),
        }
    }

    fn all(&self) -> [f64; 4] {
        [self.luma, self.contrast, self.bright, self.detail]
    }

    fn far(&self, other: &Self, by: f64) -> bool {
        self.all()
            .iter()
            .zip(other.all())
            .any(|(a, b)| (a - b).abs() > by)
    }

    fn busy(&self) -> f64 {
        smooth(0.1, 0.4, self.detail)
    }

    /// The dark layer and the frost clear glass takes over this (`clearLook`).
    fn clear_look(&self) -> [f64; 2] {
        let busy = self.busy();
        // (The bright share counts twice: white text on black needs the layer too.)
        let dim = DIM * smooth(0.3, 0.75, self.luma.max(2.0 * self.bright))
            + BUSY * busy * smooth(0.03, 0.2, self.bright);
        [dim, FROST * busy]
    }

    /// Whether the glass is dark (its labels light) over this: dark labels over a flat, light page, light ones over
    /// anything else. It keeps what it has near the line between the two (`toneOver`).
    fn tone(&self, was_dark: bool) -> bool {
        if was_dark {
            !(self.luma > 0.7 && self.contrast < 0.22)
        } else {
            self.luma < 0.6 || self.contrast > 0.32
        }
    }
}

/// One glass's answer to its page: it is told what it reads, steps on the engine's frame, and changes a face.
#[derive(Clone, Debug)]
pub struct Adapting {
    clear: bool,
    dark: bool,
    target: Option<Levels>,
    shown: Option<Levels>,
    /// True: dark glass, light labels.
    tone: bool,
    labels: f64,
    calling: f64,
}

impl Adapting {
    pub fn new(clear: bool, dark: bool) -> Self {
        Self {
            clear,
            dark,
            target: None,
            shown: None,
            tone: dark,
            labels: f64::from(u8::from(dark)),
            calling: 0.0,
        }
    }

    /// Takes a reading; whether the glass has something to do about it.
    pub fn read(&mut self, next: Levels) -> bool {
        let matters = self.target.is_none_or(|was| {
            if !self.clear {
                return next.far(&was, STEP[0]);
            }
            let (now, then) = (was.clear_look(), next.clear_look());
            next.tone(self.tone) != was.tone(self.tone)
                || (then[0] - now[0]).abs() >= STEP[1]
                || (then[1] - now[1]).abs() >= STEP[2]
        });
        if matters {
            self.target = Some(next);
        }
        matters
    }

    /// Whether it still moves. `still`: no motion, it takes what it read at once.
    pub fn step(&mut self, dt: f64, still: bool) -> bool {
        let Some(target) = self.target else {
            return false;
        };
        let first = self.shown.is_none();
        let mut moving = false;
        match self.shown {
            Some(shown) if !still && shown != target => {
                let k = 1.0
                    - (-dt.min(0.1)
                        / if self.clear {
                            SETTLE_CLEAR
                        } else {
                            SETTLE_FROSTED
                        })
                    .exp();
                let near = |a: f64, b: f64| a + (b - a) * k;
                let next = Levels {
                    luma: near(shown.luma, target.luma),
                    contrast: near(shown.contrast, target.contrast),
                    bright: near(shown.bright, target.bright),
                    detail: near(shown.detail, target.detail),
                };
                moving = next.far(&target, 0.004);
                self.shown = Some(if moving { next } else { target });
            }
            _ => self.shown = Some(target),
        }
        if self.clear {
            let wanted = target.tone(self.tone);
            self.calling = if wanted == self.tone {
                0.0
            } else {
                self.calling + dt
            };
            // (The first reading decides at once: nothing was shown before it.)
            if wanted != self.tone && (first || still || self.calling >= HOLD) {
                self.tone = wanted;
                self.calling = 0.0;
            }
            let to = f64::from(u8::from(self.tone));
            self.labels = match () {
                () if first || still => to,
                () if self.labels < to => (self.labels + dt / FADE).min(to),
                () => (self.labels - dt / FADE).max(to),
            };
            moving |= self.labels != to || self.calling > 0.0;
        }
        moving
    }

    /// The tone clear glass has taken once it has read the page: true for dark, with light labels. (Frosted glass
    /// keeps its own.)
    pub fn tone(&self) -> Option<bool> {
        (self.clear && self.target.is_some()).then_some(self.tone)
    }

    /// Changes this frame's face. `called`: the labels a strong colour of the glass calls for ([`labels_on`]).
    pub fn apply(&self, face: &mut Face, called: Option<bool>) {
        let Some(shown) = self.shown else { return };
        let busy = shown.busy();
        if self.clear {
            let [dim, frost] = shown.clear_look();
            face.frost = Some(
                face.frost
                    .unwrap_or(0.0)
                    .max((frost / 1.5 + 0.5).floor() * 1.5),
            );
            let light = called.map_or(self.labels, |light| f64::from(u8::from(light)));
            face.dim = dim * light * light * (3.0 - 2.0 * light);
            return;
        }
        let veil = (busy * 12.0 + 0.5).floor() / 64.0;
        face.lift = face.lift * (1.0 - veil)
            + if called.unwrap_or(self.dark) {
                0.0
            } else {
                veil
            };
        face.gain *= 1.0 - veil;
        face.curve *= 1.0 - veil;
        face.saturation *= 1.0 - veil;
        let flat = shown.luma * (1.0 - busy) * (1.0 - smooth(0.1, 0.4, shown.contrast));
        face.shadow.alpha = (face.shadow.alpha
            * (1.0 + SHADOW_TEXT * busy)
            * (1.0 - SHADOW_LIGHT * smooth(0.6, 0.95, flat)))
        .min(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_page_has_no_detail_and_stripes_have_all() {
        let flat = Levels::read([64, 32], 1.5, |_, _| [0.5; 3]);
        assert!((flat.luma - 0.5).abs() < 1e-12 && flat.contrast < 1e-6 && flat.detail == 0.0);
        let stripes = Levels::read([64, 32], 1.5, |_, y| [f64::from(y / 2 % 2); 3]);
        assert!(stripes.detail > 0.5 && stripes.contrast > 0.9);
    }

    /// Clear glass on a white page has dark labels; once the page has called for light ones for a third of a second
    /// they change, and its dark layer comes in with them.
    #[test]
    fn clear_glass_changes_its_labels_after_a_while() {
        let white = Levels {
            luma: 0.95,
            contrast: 0.05,
            bright: 1.0,
            detail: 0.0,
        };
        let photo = Levels {
            luma: 0.5,
            contrast: 0.6,
            bright: 0.4,
            detail: 0.1,
        };
        let mut a = Adapting::new(true, false);
        assert_eq!(a.tone(), None);
        assert!(a.read(white));
        a.step(1.0 / 60.0, false);
        assert_eq!(a.tone(), Some(false));
        assert!(a.read(photo));
        let waited = (0..)
            .take_while(|_| a.step(1.0 / 60.0, false) && a.tone() == Some(false))
            .count();
        assert!((19..23).contains(&waited), "{waited}");
        while a.step(1.0 / 60.0, false) {}
        let mut face = crate::surface::face(
            crate::surface::Surface::Clear,
            [80.0, 40.0],
            false,
            false,
            0.5,
        );
        a.apply(&mut face, None);
        assert!(face.dim > 0.3);
    }
}
