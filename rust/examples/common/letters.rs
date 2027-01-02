//! Words and icons for the examples. The kit draws no text: a label is a picture for each letter, and this makes them,
//! from a font of the system, with `swash`. It sets one plain line, without kerning: an application has its own text.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::rc::Rc;

use liquid_glass::components::field::Write;
use liquid_glass::painter::Painter;
use liquid_glass::scene::{PictureId, Rect, Words};
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;
use swash::{CacheKey, FontRef};

/// Where systems keep a plain font and its semibold one.
const FONTS: &[[&str; 2]] = &[
    [
        "C:/Windows/Fonts/segoeui.ttf",
        "C:/Windows/Fonts/seguisb.ttf",
    ],
    [
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    ],
    [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    ],
    [
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    ],
];

pub struct Letters {
    fonts: [(Vec<u8>, u32, CacheKey); 2],
    context: ScaleContext,
    /// Device px to a CSS px.
    dpr: f32,
}

impl Letters {
    /// `own`: a font file to use in place of the system's.
    pub fn new(own: Option<&str>, dpr: f64) -> Self {
        let read = |path: &str| {
            let file = std::fs::read(path).ok()?;
            let (offset, key) = {
                let font = FontRef::from_index(&file, 0)?;
                (font.offset, font.key)
            };
            Some((file, offset, key))
        };
        let fonts = own
            .and_then(|path| Some([read(path)?, read(path)?]))
            .or_else(|| {
                FONTS.iter().find_map(|[plain, bold]| {
                    Some([read(plain)?, read(bold).or_else(|| read(plain))?])
                })
            })
            .expect("a font: name one with --font FILE");
        Self {
            fonts,
            context: ScaleContext::new(),
            dpr: dpr as f32,
        }
    }

    /// A line of text, a picture a letter. Its box is as tall as CSS makes it with `line-height: normal`.
    pub fn words(&mut self, painter: &mut Painter, text: &str, px: f32, bold: bool) -> Words {
        self.words_from(painter, text, px, bold, 0.0)
    }

    /// The same, `from` device px further to the right, for text that flows: see `GlassBadge::steps`.
    pub fn words_from(
        &mut self,
        painter: &mut Painter,
        text: &str,
        px: f32,
        bold: bool,
        from: f32,
    ) -> Words {
        let (file, offset, key) = &self.fonts[usize::from(bold)];
        let font = FontRef {
            data: file,
            offset: *offset,
            key: *key,
        };
        let size = px * self.dpr;
        let metrics = font.metrics(&[]).scale(size);
        let advances = font.glyph_metrics(&[]).scale(size);
        let charmap = font.charmap();
        let mut scaler = self.context.builder(font).size(size).hint(false).build();
        let (mut x, mut letters) = (from, Vec::new());
        for c in text.chars() {
            let glyph = charmap.map(c);
            // Each letter's picture starts on a whole pixel; what is left of its place goes into the picture.
            let (whole, part) = (x.floor(), x.fract());
            let drawn = Render::new(&[Source::Outline])
                .format(Format::Alpha)
                .offset(swash::zeno::Vector::new(part, 0.0))
                .render(&mut scaler, glyph);
            x += advances.advance_width(glyph);
            let Some(image) = drawn.filter(|i| i.placement.width > 0 && i.placement.height > 0)
            else {
                continue;
            };
            let at = image.placement;
            let ink: Vec<u8> = image
                .data
                .iter()
                .flat_map(|a| [255, 255, 255, *a])
                .collect();
            let picture = painter.picture([at.width, at.height], &ink);
            let css = |v: f32| f64::from(v / self.dpr);
            letters.push((
                picture,
                Rect::new(
                    css(whole + at.left as f32),
                    css(metrics.ascent.round() - at.top as f32),
                    css(at.width as f32),
                    css(at.height as f32),
                ),
            ));
        }
        Words {
            size: [
                f64::from((x - from) / self.dpr),
                f64::from((metrics.ascent + metrics.descent).round() / self.dpr),
            ],
            letters,
            says: text.to_owned(),
        }
    }

    /// Draws whatever is typed: a picture a character, blanks too, each beginning where the caret stands before it.
    pub fn write(&mut self, painter: &mut Painter, px: f32, bold: bool) -> Write {
        let (file, offset, key) = &self.fonts[usize::from(bold)];
        let font = FontRef {
            data: file,
            offset: *offset,
            key: *key,
        };
        let size = px * self.dpr;
        let metrics = font.metrics(&[]).scale(size);
        let advances = font.glyph_metrics(&[]).scale(size);
        let charmap = font.charmap();
        let mut scaler = self.context.builder(font).size(size).hint(false).build();
        let all: BTreeMap<char, (PictureId, [f32; 3], f32)> = (' '..='~')
            .chain('\u{a0}'..='ÿ')
            .chain(['–', '—', '…'])
            .map(|c| {
                let glyph = charmap.map(c);
                let drawn = Render::new(&[Source::Outline])
                    .format(Format::Alpha)
                    .render(&mut scaler, glyph);
                let at = drawn.as_ref().map(|i| i.placement).unwrap_or_default();
                let before = at.left.max(0) as u32;
                let [wide, tall] = [(before + at.width).max(1), at.height.max(1)];
                let mut ink = [255, 255, 255, 0].repeat((wide * tall) as usize);
                for (i, a) in drawn.iter().flat_map(|i| &i.data).enumerate() {
                    let i = i as u32;
                    let to = i / at.width * wide + before + i % at.width;
                    ink[to as usize * 4 + 3] = *a;
                }
                let top = metrics.ascent.round() - at.top as f32;
                let picture = painter.picture([wide, tall], &ink);
                let seen = [top, wide as f32, tall as f32];
                (c, (picture, seen, advances.advance_width(glyph)))
            })
            .collect();
        let (dpr, tall) = (
            self.dpr,
            (metrics.ascent + metrics.descent).round() / self.dpr,
        );
        Rc::new(move |text| {
            let (mut x, mut letters) = (0.0_f32, Vec::new());
            for c in text.chars() {
                let (picture, seen, wide) = all[if all.contains_key(&c) { &c } else { &'?' }];
                let [y, w, h] = seen.map(|v| f64::from(v / dpr));
                letters.push((picture, Rect::new(f64::from(x.round() / dpr), y, w, h)));
                x += wide;
            }
            Words {
                size: [f64::from(x / dpr), f64::from(tall)],
                letters,
                says: text.to_owned(),
            }
        })
    }

    /// An icon of lines in a box of 24 by 24, `size` CSS px large, 1.5 wide as icons usually are.
    pub fn icon(
        &self,
        painter: &mut Painter,
        says: &str,
        size: f64,
        lines: &[&[[f32; 2]]],
    ) -> Words {
        Words::whole(self.drawn(painter, size, lines), [size; 2], says)
    }

    pub fn drawn(&self, painter: &mut Painter, size: f64, lines: &[&[[f32; 2]]]) -> PictureId {
        let n = (size as f32 * self.dpr).round().max(1.0);
        let unit = 24.0 / n;
        let far = |p: [f32; 2], [a, b]: [[f32; 2]; 2]| {
            let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
            let long = ab[0] * ab[0] + ab[1] * ab[1];
            let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / long.max(1e-6)).clamp(0.0, 1.0);
            (ap[0] - t * ab[0]).hypot(ap[1] - t * ab[1])
        };
        let ink: Vec<u8> = (0..(n * n) as u32)
            .flat_map(|i| {
                let p = [i % n as u32, i / n as u32].map(|v| (v as f32 + 0.5) * unit);
                let near = lines
                    .iter()
                    .flat_map(|line| line.windows(2))
                    .map(|w| far(p, [w[0], w[1]]))
                    .fold(f32::MAX, f32::min);
                let cover = ((0.8 - near) / unit + 0.5).clamp(0.0, 1.0);
                [255, 255, 255, (cover * 255.0).round() as u8]
            })
            .collect();
        painter.picture([n as u32; 2], &ink)
    }
}

/// Icons of a few lines each.
pub mod icons {
    pub type Lines = &'static [&'static [[f32; 2]]];
    pub const RIGHT: Lines = &[
        &[[4.0, 12.0], [20.0, 12.0]],
        &[[14.0, 6.0], [20.0, 12.0], [14.0, 18.0]],
    ];
    pub const LEFT: Lines = &[&[[14.5, 6.0], [8.5, 12.0], [14.5, 18.0]]];
    pub const NEXT: Lines = &[&[[9.5, 6.0], [15.5, 12.0], [9.5, 18.0]]];
    pub const DOWN: Lines = &[&[[6.0, 9.5], [12.0, 15.5], [18.0, 9.5]]];
    pub const UP: Lines = &[&[[6.0, 14.5], [12.0, 8.5], [18.0, 14.5]]];
    pub const PLUS: Lines = &[&[[12.0, 5.0], [12.0, 19.0]], &[[5.0, 12.0], [19.0, 12.0]]];
    pub const CROSS: Lines = &[&[[6.0, 6.0], [18.0, 18.0]], &[[18.0, 6.0], [6.0, 18.0]]];
    pub const CHECK: Lines = &[&[[5.0, 13.0], [9.5, 17.5], [19.0, 7.0]]];
    pub const HOME: Lines = &[
        &[[3.5, 11.0], [12.0, 4.0], [20.5, 11.0]],
        &[[5.5, 9.5], [5.5, 20.0], [18.5, 20.0], [18.5, 9.5]],
        &[[10.0, 20.0], [10.0, 14.0], [14.0, 14.0], [14.0, 20.0]],
    ];
    pub const PLAY: Lines = &[&[[7.5, 5.0], [19.0, 12.0], [7.5, 19.0], [7.5, 5.0]]];
    pub const PAUSE: Lines = &[&[[8.5, 5.5], [8.5, 18.5]], &[[15.5, 5.5], [15.5, 18.5]]];
    pub const ROWS: Lines = &[
        &[[4.0, 7.0], [20.0, 7.0]],
        &[[4.0, 12.0], [20.0, 12.0]],
        &[[4.0, 17.0], [14.0, 17.0]],
    ];
    pub const FIND: Lines = &[
        &[
            [17.0, 10.5],
            [16.0, 14.0],
            [13.5, 16.4],
            [10.5, 17.0],
            [7.0, 16.0],
            [4.6, 13.5],
            [4.0, 10.5],
            [5.0, 7.0],
            [7.5, 4.6],
            [10.5, 4.0],
            [14.0, 5.0],
            [16.4, 7.5],
            [17.0, 10.5],
        ],
        &[[15.3, 15.3], [20.0, 20.0]],
    ];
    pub const PERSON: Lines = &[
        &[
            [8.0, 7.5],
            [9.2, 4.8],
            [12.0, 3.6],
            [14.8, 4.8],
            [16.0, 7.5],
            [14.8, 10.3],
            [12.0, 11.5],
            [9.2, 10.3],
            [8.0, 7.5],
        ],
        &[
            [4.5, 20.0],
            [5.5, 16.8],
            [8.0, 15.0],
            [12.0, 14.5],
            [16.0, 15.0],
            [18.5, 16.8],
            [19.5, 20.0],
        ],
    ];
    pub const FILE: Lines = &[
        &[
            [14.0, 3.5],
            [6.0, 3.5],
            [6.0, 20.5],
            [18.5, 20.5],
            [18.5, 8.0],
            [14.0, 3.5],
        ],
        &[[14.0, 3.5], [14.0, 8.0], [18.5, 8.0]],
    ];
    pub const COPY: Lines = &[
        &[
            [8.5, 8.5],
            [20.0, 8.5],
            [20.0, 20.0],
            [8.5, 20.0],
            [8.5, 8.5],
        ],
        &[
            [15.5, 8.5],
            [15.5, 4.0],
            [4.0, 4.0],
            [4.0, 15.5],
            [8.5, 15.5],
        ],
    ];
    pub const APPS: Lines = &[
        &[
            [4.0, 4.0],
            [10.0, 4.0],
            [10.0, 10.0],
            [4.0, 10.0],
            [4.0, 4.0],
        ],
        &[
            [14.0, 4.0],
            [20.0, 4.0],
            [20.0, 10.0],
            [14.0, 10.0],
            [14.0, 4.0],
        ],
        &[
            [4.0, 14.0],
            [10.0, 14.0],
            [10.0, 20.0],
            [4.0, 20.0],
            [4.0, 14.0],
        ],
        &[
            [14.0, 14.0],
            [20.0, 14.0],
            [20.0, 20.0],
            [14.0, 20.0],
            [14.0, 14.0],
        ],
    ];
    pub const MAIL: Lines = &[
        &[
            [3.5, 6.0],
            [20.5, 6.0],
            [20.5, 18.0],
            [3.5, 18.0],
            [3.5, 6.0],
        ],
        &[[3.5, 7.0], [12.0, 13.0], [20.5, 7.0]],
    ];
    pub const BIN: Lines = &[
        &[[4.5, 6.5], [19.5, 6.5]],
        &[[9.0, 6.0], [9.5, 3.5], [14.5, 3.5], [15.0, 6.0]],
        &[[6.5, 7.0], [7.5, 20.5], [16.5, 20.5], [17.5, 7.0]],
        &[[10.0, 10.5], [10.3, 17.0]],
        &[[14.0, 10.5], [13.7, 17.0]],
    ];
    pub const PLUS_ROUND: Lines = &[
        &[
            [21.0, 12.0],
            [20.7, 14.3],
            [19.8, 16.5],
            [18.4, 18.4],
            [16.5, 19.8],
            [14.3, 20.7],
            [12.0, 21.0],
            [9.7, 20.7],
            [7.5, 19.8],
            [5.6, 18.4],
            [4.2, 16.5],
            [3.3, 14.3],
            [3.0, 12.0],
            [3.3, 9.7],
            [4.2, 7.5],
            [5.6, 5.6],
            [7.5, 4.2],
            [9.7, 3.3],
            [12.0, 3.0],
            [14.3, 3.3],
            [16.5, 4.2],
            [18.4, 5.6],
            [19.8, 7.5],
            [20.7, 9.7],
            [21.0, 12.0],
        ],
        &[[12.0, 8.0], [12.0, 16.0]],
        &[[8.0, 12.0], [16.0, 12.0]],
    ];
    pub const MINUS: Lines = &[&[[5.0, 12.0], [19.0, 12.0]]];
}
