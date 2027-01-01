//! A line of text that is typed into: what a browser's `<input>` does for the kit's search fields. How letters look is
//! the caller's business, as everywhere: it draws whatever has been typed.

use std::rc::Rc;

use super::Key;
use crate::scene::{Group, Rect, Rgba, Scene, Words};

/// Draws a text: one picture for each of its characters, so that the caret knows where it stands.
pub type Write = Rc<dyn Fn(&str) -> Words>;

/// How long the caret shows, and how long it is gone.
const BLINK: f64 = 0.53;

#[derive(Clone)]
pub struct Field {
    write: Write,
    text: String,
    /// Before which character it stands.
    caret: usize,
    words: Words,
    /// When it was last moved: it shows from then on, and then blinks.
    since: f64,
}

impl Field {
    pub fn new(write: Write) -> Self {
        let words = write("");
        Self {
            write,
            text: String::new(),
            caret: 0,
            words,
            since: 0.0,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn words(&self) -> &Words {
        &self.words
    }

    /// Another text, drawn as this one is.
    pub fn drawn(&self, text: &str) -> Words {
        (self.write)(text)
    }

    /// Whether the caret stands after the last letter.
    pub fn at_end(&self) -> bool {
        self.caret == self.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// The caret goes to the end.
    pub fn set(&mut self, text: &str) {
        text.clone_into(&mut self.text);
        self.caret = self.len();
        self.words = (self.write)(text);
    }

    /// Where a character begins in the text.
    fn byte(&self, at: usize) -> usize {
        let mut all = self.text.char_indices().map(|(i, _)| i);
        all.nth(at).unwrap_or(self.text.len())
    }

    /// Typed or pasted: it goes in at the caret, in one line.
    pub fn insert(&mut self, text: &str, now: f64) -> bool {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if text.is_empty() {
            return false;
        }
        let at = self.byte(self.caret);
        self.text.insert_str(at, &text);
        self.caret += text.chars().count();
        self.since = now;
        self.words = (self.write)(&self.text);
        true
    }

    /// A key that moves the caret or takes a character away. Whether the text has changed.
    pub fn key(&mut self, key: Key, now: f64) -> bool {
        let count = self.len();
        let gone = match key {
            Key::Backspace if self.caret > 0 => Some(self.caret - 1),
            Key::Delete if self.caret < count => Some(self.caret),
            _ => None,
        };
        self.caret = match key {
            Key::Left => self.caret.saturating_sub(1),
            Key::Right => (self.caret + 1).min(count),
            Key::Home => 0,
            Key::End => count,
            _ => gone.unwrap_or(self.caret),
        };
        self.since = now;
        let Some(at) = gone else { return false };
        let at = self.byte(at);
        self.text.remove(at);
        self.words = (self.write)(&self.text);
        true
    }

    /// Where the caret stands, from the start of the text.
    fn caret_at(&self) -> f64 {
        let letters = &self.words.letters;
        if letters.len() != self.len() {
            // (Drawn in one piece: only its two ends are known.)
            return if self.caret == 0 {
                0.0
            } else {
                self.words.size[0]
            };
        }
        letters
            .get(self.caret)
            .map_or(self.words.size[0], |l| l.1.x)
    }

    /// The text in `at`, its line in the middle; the caret when it has the focus. A text too long for it is moved so that
    /// the caret shows.
    pub fn paint(&self, scene: &mut Scene, at: Rect, color: Rgba, now: f64, focused: bool) {
        let caret = self.caret_at();
        let off = (caret + 1.0 - at.w).max(0.0);
        let inside = Group {
            clip: Some((at, [0.0; 4])),
            ..Group::default()
        };
        let y = at.y + at.h / 2.0;
        scene.group(inside, |scene| {
            self.words
                .paint([at.x - off, y - self.words.size[1] / 2.0], color, scene);
            if focused && ((now - self.since) / BLINK).rem_euclid(2.0) < 1.0 {
                let tall = self.words.size[1];
                let line = Rect::new(at.x - off + caret, y - tall / 2.0, 1.0, tall);
                scene.fill(line, 0.0, color);
            }
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Every letter 8 px wide.
    pub(crate) fn even() -> Write {
        Rc::new(|text: &str| Words {
            size: [text.chars().count() as f64 * 8.0, 22.5],
            letters: (0..text.chars().count())
                .map(|i| (0, Rect::new(i as f64 * 8.0, 0.0, 8.0, 22.5)))
                .collect(),
            says: text.to_owned(),
        })
    }

    #[test]
    fn letters_go_in_and_out_at_the_caret() {
        let mut f = Field::new(even());
        assert!(f.insert("a\u{e9}c\n", 0.0));
        assert_eq!((f.text(), f.caret_at()), ("a\u{e9}c", 24.0));
        f.key(Key::Left, 0.0);
        f.key(Key::Left, 0.0);
        assert!(f.key(Key::Delete, 0.0));
        assert!(f.insert("b", 0.0));
        assert_eq!((f.text(), f.caret_at()), ("abc", 16.0));
        f.key(Key::Home, 0.0);
        assert!(!f.key(Key::Backspace, 0.0));
        f.key(Key::End, 0.0);
        assert!(f.key(Key::Backspace, 0.0));
        assert_eq!(f.text(), "ab");
        assert!(!f.insert("", 0.0));
    }
}
