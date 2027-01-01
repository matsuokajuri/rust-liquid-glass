//! What a button says or shows, and how that changes inside glass: `GlassSwap` and `GlassReveal` of glass-layer.tsx.

use crate::components::Tick;
use crate::css::{EASE_OUT, Ease, QUICK_OUT, SOFT_OUT, Transition, laid, played, told};
use crate::scene::{Group, Matrix, Rect, Rgba, Scene, Words};
use crate::spring::Tempo;

/// What a button shows in one place.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Shown {
    #[default]
    Nothing,
    /// Plain text: a new one comes in letter by letter.
    Text(Words),
    /// Anything else (an icon): a new one rises in as one piece.
    Piece(Words),
}

impl Shown {
    pub fn words(&self) -> Option<&Words> {
        match self {
            Self::Nothing => None,
            Self::Text(w) | Self::Piece(w) => Some(w),
        }
    }
    pub fn size(&self) -> [f64; 2] {
        self.words().map_or([0.0; 2], |w| w.size)
    }
    /// Whether there is no text in it, as far as is known here.
    pub(crate) fn wordless(&self) -> bool {
        !matches!(self, Self::Text(_))
    }
    /// Whether the two look the same (`sameLook`).
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Nothing, Self::Nothing) => true,
            (Self::Text(a), Self::Text(b)) => a.says == b.says,
            (Self::Piece(a), Self::Piece(b)) => {
                a.says == b.says
                    && a.letters
                        .iter()
                        .map(|l| l.0)
                        .eq(b.letters.iter().map(|l| l.0))
            }
            _ => false,
        }
    }
}

/// One letter as it comes in, or a piece: how clear, how blurred, how bright and how far down it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coming {
    pub opacity: f64,
    pub blur: f64,
    pub brightness: f64,
    pub down: f64,
}

impl Coming {
    const HERE: Self = Self {
        opacity: 1.0,
        blur: 0.0,
        brightness: 1.0,
        down: 0.0,
    };

    pub fn group(&self) -> Group {
        Group {
            matrix: Matrix::shift(0.0, self.down),
            opacity: self.opacity,
            blur: self.blur,
            brightness: self.brightness,
            ..Group::default()
        }
    }
}

const fn letter_time(tempo: Tempo) -> (f64, Ease) {
    match tempo {
        Tempo::Default => (0.4, EASE_OUT),
        Tempo::Quick => (0.25, QUICK_OUT),
    }
}

const fn piece_time(tempo: Tempo) -> (f64, Ease) {
    match tempo {
        Tempo::Default => (0.38, SOFT_OUT),
        Tempo::Quick => (0.25, QUICK_OUT),
    }
}

/// Under reduced motion both only fade.
const FADE: f64 = 0.15;

/// Letter `i` of a label that began to come in `for_` seconds ago (`glass-letter`).
pub fn letter(i: usize, for_: f64, tempo: Tempo, still: bool) -> Coming {
    if still {
        return Coming {
            opacity: played(for_, 0.0, 0.0, FADE, EASE_OUT),
            ..Coming::HERE
        };
    }
    let (time, ease) = letter_time(tempo);
    let p = played(for_, 0.0, i as f64 * 0.01, time, ease);
    Coming {
        opacity: p,
        blur: 10.0 * (1.0 - p),
        brightness: p,
        down: 0.0,
    }
}

/// An icon that began to come in `for_` seconds ago (`glass-in`).
pub fn piece(for_: f64, tempo: Tempo, still: bool) -> Coming {
    if still {
        return letter(0, for_, tempo, true);
    }
    let (time, ease) = piece_time(tempo);
    let p = played(for_, 0.0, 0.0, time, ease);
    Coming {
        opacity: p,
        blur: 3.0 * (1.0 - p),
        brightness: 1.0,
        down: 4.0 * (1.0 - p),
    }
}

/// `GlassSwap`: when what it shows becomes something else, plain text comes in letter by letter, each out of a blur
/// and the dark, and anything else rises in as one piece out of a soft blur. Nothing plays for what was there from
/// the start.
#[derive(Clone, Debug, Default)]
pub struct Swap {
    shown: Shown,
    /// It has changed since: `None` before the first frame that shows the change.
    since: Option<Option<f64>>,
    /// How long it has been coming in, its tempo, and whether it may only fade: as of the last step.
    for_: f64,
    tempo: Tempo,
    still: bool,
}

impl Swap {
    pub fn new(shown: Shown) -> Self {
        Self {
            shown,
            ..Self::default()
        }
    }

    pub fn shown(&self) -> &Shown {
        &self.shown
    }

    /// What it shows from now on.
    pub fn set(&mut self, next: Shown) {
        if !self.shown.same(&next) {
            (self.since, self.for_) = (Some(None), 0.0);
        }
        self.shown = next;
    }

    /// True while something still comes in.
    pub fn step(&mut self, tick: Tick, tempo: Tempo) -> bool {
        (self.tempo, self.still) = (tempo, tick.still);
        let Some(since) = &mut self.since else {
            return false;
        };
        self.for_ = tick.now - *since.get_or_insert(tick.now);
        let all = match &self.shown {
            _ if tick.still => FADE,
            Shown::Nothing => 0.0,
            Shown::Text(w) => {
                letter_time(tempo).0 + w.letters.len().saturating_sub(1) as f64 * 0.01
            }
            Shown::Piece(_) => piece_time(tempo).0,
        };
        self.for_ < all
    }

    /// How letter `i` (or the piece) is on this frame.
    pub fn coming(&self, i: usize) -> Coming {
        match (&self.shown, self.since) {
            (_, None) => Coming::HERE,
            (Shown::Piece(_), _) => piece(self.for_, self.tempo, self.still),
            _ => letter(i, self.for_, self.tempo, self.still),
        }
    }

    /// Its top left at `at`, in `currentColor`.
    pub fn paint(&self, at: [f64; 2], color: Rgba, scene: &mut Scene) {
        match &self.shown {
            Shown::Nothing => {}
            Shown::Piece(w) => scene.group(self.coming(0).group(), |s| w.paint_icon(at, color, s)),
            Shown::Text(w) if self.since.is_none() => w.paint(at, color, scene),
            Shown::Text(w) => {
                for (i, letter) in w.letters.iter().enumerate() {
                    let one = Words {
                        letters: vec![*letter],
                        ..Words::default()
                    };
                    scene.group(self.coming(i).group(), |s| one.paint(at, color, s));
                }
            }
        }
    }
}

/// How a button changes between its icon and its word (GLASS_REVEAL): begins as gently as it ends.
pub const REVEAL: (f64, Ease) = (0.32, Ease(0.4, 0.0, 0.6, 1.0));

/// `GlassReveal`: an icon that opens into its word, and back. Its button grows or shrinks to what it shows.
#[derive(Clone, Debug)]
pub struct Reveal {
    pub word: Words,
    pub icon: Words,
    /// The icon stays where it is and the word comes in beside it; otherwise the word takes its place.
    pub keep: bool,
    /// The space between the icon and the word (`--glass-gap`), which opens with the word.
    pub gap: f64,
    /// 0 to 1: how far it is open, as `width` and `opacity` go.
    open: Transition,
    to: bool,
    now: f64,
}

impl Reveal {
    pub fn new(word: Words, icon: Words, keep: bool, gap: f64, shown: bool) -> Self {
        Self {
            word,
            icon,
            keep,
            gap,
            open: Transition::at(f64::from(u8::from(shown))),
            to: shown,
            now: 0.0,
        }
    }

    pub fn show(&mut self, shown: bool) {
        self.to = shown;
    }

    pub fn shown(&self) -> bool {
        self.to
    }

    pub fn step(&mut self, tick: Tick) -> bool {
        self.now = tick.now;
        let time = if tick.still { 0.0 } else { REVEAL.0 };
        self.open
            .go(f64::from(u8::from(self.to)), tick.now, time, REVEAL.1);
        self.open.moving(tick.now)
    }

    /// How far it is open on this frame (0 to 1).
    pub fn open(&self) -> f64 {
        self.open.value(self.now)
    }

    pub fn size(&self) -> [f64; 2] {
        let t = self.open();
        let tall = self.word.size[1].max(self.icon.size[1]);
        if self.keep {
            let beside = laid(told(self.gap + self.word.size[0]) * t);
            return [self.icon.size[0] + beside, tall];
        }
        // (Its two widths are read back from the page, and are as exact as the page tells them.)
        let [icon, word] = [&self.icon, &self.word].map(|w| told(w.size[0]));
        [laid(icon + (word - icon) * t), tall]
    }

    /// Whether no letter of its word shows: it is closed, or open by no more than the space in front of the word.
    pub(crate) fn wordless(&self) -> bool {
        let first = self.word.letters.iter().map(|l| l.1.x);
        self.keep && self.size()[0] - self.icon.size[0] <= self.gap + first.fold(f64::MAX, f64::min)
    }

    /// Its top left at `at`.
    pub fn paint(&self, [x, y]: [f64; 2], color: Rgba, scene: &mut Scene) {
        let t = self.open();
        let [wide, tall] = self.size();
        let middle = |w: &Words| y + (tall - w.size[1]) / 2.0;
        let fade = |opacity: f64, clip: Option<Rect>| Group {
            opacity,
            clip: clip.map(|r| (r, [0.0; 4])),
            ..Group::default()
        };
        if self.keep {
            self.icon.paint_icon([x, middle(&self.icon)], color, scene);
            let left = x + self.icon.size[0];
            let clip = Rect::new(
                left,
                middle(&self.word),
                wide - self.icon.size[0],
                self.word.size[1],
            );
            if t > 0.0 {
                scene.group(fade(t, Some(clip)), |s| {
                    self.word.paint([left + self.gap, clip.y], color, s);
                });
            }
            return;
        }
        scene.group(fade(1.0, Some(Rect::new(x, y, wide, tall))), |s| {
            s.group(fade(t, None), |s| {
                self.word.paint([x, middle(&self.word)], color, s)
            });
            s.group(fade(1.0 - t, None), |s| {
                self.icon.paint_icon([x, middle(&self.icon)], color, s)
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(now: f64) -> Tick {
        Tick {
            now,
            dt: 1.0 / 60.0,
            still: false,
        }
    }

    fn text(says: &str) -> Shown {
        Shown::Text(Words {
            size: [30.0, 20.0],
            letters: says
                .chars()
                .enumerate()
                .map(|(i, _)| (i as u32, Rect::new(i as f64 * 8.0, 0.0, 8.0, 20.0)))
                .collect(),
            says: says.to_owned(),
        })
    }

    #[test]
    fn what_was_there_from_the_start_does_not_come_in() {
        let mut s = Swap::new(text("Save"));
        assert!(!s.step(tick(1.0), Tempo::Default));
        assert_eq!(s.coming(0), Coming::HERE);
        s.set(text("Save"));
        assert!(!s.step(tick(1.1), Tempo::Default));
        s.set(text("Saved"));
        assert!(s.step(tick(1.2), Tempo::Default));
        assert_eq!(s.coming(0).opacity, 0.0);
        // The last of five letters is 40 ms behind the first.
        assert!(s.step(tick(1.2 + 0.43), Tempo::Default));
        assert!(s.coming(0).opacity == 1.0 && s.coming(4).opacity < 1.0);
        assert!(!s.step(tick(1.2 + 0.45), Tempo::Default));
    }

    #[test]
    fn a_reveal_grows_by_the_word_and_its_gap() {
        let word = Words::whole(1, [40.0, 20.0], "Share");
        let icon = Words::whole(2, [16.0, 16.0], "share");
        let mut r = Reveal::new(word, icon, true, 8.0, false);
        assert_eq!(r.size(), [16.0, 20.0]);
        r.show(true);
        r.step(tick(0.0));
        r.step(tick(0.05));
        // (So far only the gap in front of the word has opened.)
        assert!(r.size()[0] > 16.0 && r.wordless());
        r.step(tick(0.2));
        assert!(!r.wordless());
        assert!(!r.step(tick(0.33)));
        assert_eq!(r.size(), [64.0, 20.0]);
    }
}
