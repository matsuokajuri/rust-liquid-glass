//! The icons of the controls (`controls/Icon.tsx`): strokes on a grid of 24 by 24.

use crate::path::Path;
use crate::scene::{Group, Item, Rect, Rgba, Scene};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Icon {
    Sun,
    Moon,
    Plus,
    Minus,
    Check,
    Close,
    Search,
    ArrowRight,
    ChevronDown,
    Settings,
    Bell,
    Volume,
    #[default]
    Sparkle,
}

impl Icon {
    /// Its circles (middle and radius) and its paths.
    const fn shape(self) -> (&'static [[f64; 3]], &'static [&'static str]) {
        match self {
            Self::Sun => (
                &[[12.0, 12.0, 4.0]],
                &[
                    "M12 2.5v2M12 19.5v2M4.6 4.6l1.4 1.4M18 18l1.4 1.4M2.5 12h2M19.5 12h2M4.6 19.4 6 18M18 6l1.4-1.4",
                ],
            ),
            Self::Moon => (
                &[],
                &["M20.5 14.2A8.5 8.5 0 0 1 9.8 3.5a8.5 8.5 0 1 0 10.7 10.7Z"],
            ),
            Self::Plus => (&[], &["M12 5v14M5 12h14"]),
            Self::Minus => (&[], &["M5 12h14"]),
            Self::Check => (&[], &["m5 12.5 4.5 4.5L19 7.5"]),
            Self::Close => (&[], &["M6 6l12 12M18 6 6 18"]),
            Self::Search => (&[[11.0, 11.0, 6.5]], &["m16 16 4.5 4.5"]),
            Self::ArrowRight => (&[], &["M4.5 12h15M13.5 6l6 6-6 6"]),
            Self::ChevronDown => (&[], &["m6 9 6 6 6-6"]),
            Self::Settings => (
                &[[12.0, 12.0, 3.0]],
                &[
                    "M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.6 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.6a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z",
                ],
            ),
            Self::Bell => (
                &[],
                &[
                    "M18 8.5a6 6 0 1 0-12 0c0 7-3 8.5-3 8.5h18s-3-1.5-3-8.5Z",
                    "M13.7 20.5a2 2 0 0 1-3.4 0",
                ],
            ),
            Self::Volume => (
                &[],
                &[
                    "M11 5 6 9H2.5v6H6l5 4V5Z",
                    "M15.5 8.5a5 5 0 0 1 0 7M18.5 5.5a9 9 0 0 1 0 13",
                ],
            ),
            Self::Sparkle => (
                &[],
                &[
                    "M12 3c.6 4.6 2.4 6.4 7 7-4.6.6-6.4 2.4-7 7-.6-4.6-2.4-6.4-7-7 4.6-.6 6.4-2.4 7-7Z",
                ],
            ),
        }
    }

    /// Its top left at `at`, `size` px wide and tall. `width` is the stroke's on the grid (2 where nobody says).
    pub fn paint(self, at: [f64; 2], size: f64, width: f64, color: Rgba, scene: &mut Scene) {
        let (circles, paths) = self.shape();
        let k = size / 24.0;
        let svg = Group {
            svg: Some(Rect::new(at[0], at[1], size, size)),
            ..Group::default()
        };
        scene.group(svg, |scene| {
            for &[x, y, r] in circles {
                let mut p = Path::default();
                p.move_to([x + r, y]);
                p.arc_to([r, r], false, true, [x - r, y]);
                p.arc_to([r, r], false, true, [x + r, y]);
                for points in p.placed(k, at).runs {
                    scene.items.push(Item::Stroke {
                        points,
                        width: width * k,
                        color,
                    });
                }
            }
            for &d in paths {
                scene.items.push(Item::Drawn {
                    d: d.into(),
                    at,
                    scale: k,
                    width: width * k,
                    color,
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every icon is drawn inside its grid: a letter read wrongly throws a line far out of it.
    #[test]
    fn icons_stay_on_their_grid() {
        use Icon::*;
        for icon in [
            Sun,
            Moon,
            Plus,
            Minus,
            Check,
            Close,
            Search,
            ArrowRight,
            ChevronDown,
            Settings,
            Bell,
            Volume,
            Sparkle,
        ] {
            let mut scene = Scene::default();
            icon.paint([0.0; 2], 24.0, 2.0, [1.0; 4], &mut scene);
            assert!(!scene.items.is_empty());
            for item in &scene.items {
                let points = match item {
                    Item::Stroke { points, .. } => points.clone(),
                    Item::Drawn { d, .. } => Path::parse(d).runs.concat(),
                    _ => continue,
                };
                assert!(
                    points.iter().flatten().all(|v| (0.0..=24.0).contains(v)),
                    "{icon:?} {points:?}"
                );
            }
        }
    }
}
