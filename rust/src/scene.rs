//! What a component paints on one frame: a list from back to front, in the page's CSS px.
//! It says what CSS would paint, and no more; [`crate::painter`] draws it.

use std::borrow::Cow;
use std::rc::Rc;

use crate::engine::Id;
use crate::view::Rgb;

/// A colour, 0 to 1 each, not premultiplied.
pub type Rgba = [f64; 4];

pub const CLEAR: Rgba = [0.0; 4];

pub const fn with_alpha([r, g, b]: Rgb, a: f64) -> Rgba {
    [r, g, b, a]
}

/// `#rrggbb` as a colour.
pub const fn hex(v: u32, a: f64) -> Rgba {
    [
        ((v >> 16) & 255) as f64 / 255.0,
        ((v >> 8) & 255) as f64 / 255.0,
        (v & 255) as f64 / 255.0,
        a,
    ]
}

/// A box: left, top, width and height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    pub fn middle(&self) -> [f64; 2] {
        [self.x + self.w / 2.0, self.y + self.h / 2.0]
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn has(&self, [x, y]: [f64; 2]) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    /// Whether the pointer at `at` is on this box, its corners cut, under `matrix` (which may move and scale it).
    /// As in Chrome, the pointer is a CSS px that begins where it points, and it is enough that the two touch. A box
    /// with round corners is moreover where it is drawn, on whole px.
    pub fn hit(&self, corners: &Corners, matrix: &Matrix, at: [f64; 2]) -> bool {
        let Matrix([sx, _, _, sy, x, y]) = *matrix;
        let back = |v: f64, i: usize| (v - [x, y][i]) / [sx, sy][i].max(1e-6);
        let px = [0, 1].map(|i| [back(at[i], i), back(at[i] + 1.0, i)]);
        let from = [[self.x, self.right()], [self.y, self.bottom()]];
        if (0..2).any(|i| px[i][1] <= from[i][0] || px[i][0] >= from[i][1]) {
            return false;
        }
        if *corners == [0.0; 4] {
            return true;
        }
        let drawn = from.map(|ends| ends.map(|v| (v + 0.5).floor()));
        if (0..2).any(|i| px[i][1] < drawn[i][0] || px[i][0] > drawn[i][1]) {
            return false;
        }
        let far = [0, 1].map(|i| px[i][0] > (drawn[i][0] + drawn[i][1]) / 2.0);
        let corner = match far {
            [false, false] => 0,
            [true, false] => 1,
            [true, true] => 2,
            [false, true] => 3,
        };
        let r = drawn
            .iter()
            .fold(corners[corner], |r, [a, b]| r.min((b - a) / 2.0));
        let into = [0, 1].map(|i| {
            let [a, b] = drawn[i];
            let out = if far[i] {
                px[i][0] - (b - r)
            } else {
                a + r - px[i][1]
            };
            out.max(0.0)
        });
        into[0].hypot(into[1]) <= r
    }
    pub const fn moved(&self, x: f64, y: f64) -> Self {
        Self::new(self.x + x, self.y + y, self.w, self.h)
    }
    /// Larger by this much on every side.
    pub fn grown(&self, by: f64) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            self.w + 2.0 * by,
            self.h + 2.0 * by,
        )
    }
}

/// The corners' radii: top left, top right, bottom right, bottom left.
pub type Corners = [f64; 4];

/// A CSS `matrix(a, b, c, d, e, f)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix(pub [f64; 6]);

impl Default for Matrix {
    fn default() -> Self {
        Self::ONE
    }
}

impl Matrix {
    pub const ONE: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub const fn shift(x: f64, y: f64) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, x, y])
    }

    /// Scaled about a point, then moved: CSS `translate: x y; scale: sx sy` with `transform-origin: about`.
    pub const fn about([ox, oy]: [f64; 2], [sx, sy]: [f64; 2], [x, y]: [f64; 2]) -> Self {
        Self([sx, 0.0, 0.0, sy, ox + x - sx * ox, oy + y - sy * oy])
    }

    /// Turned about a point, in radians, clockwise.
    pub fn turned([ox, oy]: [f64; 2], angle: f64) -> Self {
        let (s, c) = angle.sin_cos();
        Self([c, s, -s, c, ox - c * ox + s * oy, oy - s * ox - c * oy])
    }

    /// `self` applied to what `inner` gives.
    pub fn then(&self, inner: &Self) -> Self {
        let ([a, b, c, d, e, f], [g, h, i, j, k, l]) = (self.0, inner.0);
        Self([
            a * g + c * h,
            b * g + d * h,
            a * i + c * j,
            b * i + d * j,
            a * k + c * l + e,
            b * k + d * l + f,
        ])
    }

    pub fn map(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [a, b, c, d, e, f] = self.0;
        [a * x + c * y + e, b * x + d * y + f]
    }
}

/// What fills a box.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Flat(Rgba),
    /// CSS `linear-gradient`: its angle in degrees (0 points up, 90 right) and its stops. Mixed premultiplied, as CSS does.
    Linear(f64, Vec<(f64, Rgba)>),
    /// CSS `radial-gradient(circle|ellipse)`: centre and radii in px from the box's top left, and its stops.
    Radial([f64; 2], [f64; 2], Vec<(f64, Rgba)>),
}

/// A picture the caller has given the painter ([`crate::painter::Painter::picture`]): an image, an icon, a run of text.
pub type PictureId = u32;

/// A closed outline: its points in turn, curves cut into short lines. Filled non-zero.
pub type Outline = Rc<[[f64; 2]]>;

/// How a group of items is put on the page, all of it at once (CSS `transform`, `opacity`, `filter`, `overflow`, `mask`).
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub matrix: Matrix,
    pub opacity: f64,
    /// `filter: blur() brightness() saturate()`, applied in this order. The blur is a deviation, in the group's own px.
    pub blur: f64,
    pub brightness: f64,
    pub saturate: f64,
    /// `drop-shadow(0 0 … rgb(255 255 255 / …))`: a white bloom under what is in the group, blurred by this deviation
    /// (the group's own px), this opaque.
    pub bloom: Option<[f64; 2]>,
    /// Nothing shows outside it. In the group's own px.
    pub clip: Option<(Rect, Corners)>,
    /// `clip-path: path()`, in the group's own px.
    pub path: Option<Outline>,
    /// `mask-image` over these boxes: only their alpha counts, multiplied where there are several (`mask-composite: intersect`).
    pub mask: Vec<(Rect, Paint)>,
    /// It is an `<svg>`, and this is its box in the group's own px: as a browser does, it is put on whole px of the page,
    /// and all that is in it with it. `matrix` is then its own, and goes about that place.
    pub svg: Option<Rect>,
    /// Which of the `<svg>`s that take turns in this place it is: one that has just taken the place of another is in no
    /// picture for other glass before the next frame, as a browser has to make an image of it first.
    pub which: u32,
    /// It is a box with a `transform` (or `scale`, `translate`), and this is its top left in the group's own px. What is
    /// in it, glass too, lies on whole px as it is laid out, and not where the matrix takes it; where it is scaled, its
    /// own top left does.
    pub stands: Option<[f64; 2]>,
    /// The browser keeps a layer for it, as it does for what moves over a canvas: it is painted on whole px, and that
    /// picture is laid where the matrix has it, smoothed. This is the layer's top left in the group's own px: where
    /// the group is scaled, whole px are counted from there.
    pub layer: Option<[f64; 2]>,
    /// The box's own `backdrop-filter: blur()` where it has an opacity or a filter too: its rect, its corners and the
    /// blur (px). What lies behind is blurred within it, what is in the group is put over that, and both are laid on the
    /// page as one. The group's own `blur` softens both, but spreads only what is in it past the box, as in Chrome.
    /// ([`Item::Backdrop`] in such a group would only see what is in the group.)
    pub backdrop: Option<(Rect, Corners, f64)>,
    /// It is a picture of its own, laid on the page as a whole, as the browser does with what stands before a canvas:
    /// where several things in it are see-through, the page is mixed with them (and rounded) once.
    pub alone: bool,
    /// It is a box with `will-change: transform`, and this is its top left in the group's own px: a browser puts that on
    /// whole px of the page, whatever its transform is, and forgets what was left over. `matrix` goes about that place.
    /// (Together with `layer` this is in the px of what the group is in, and that one in the group's own.)
    pub corner: Option<[f64; 2]>,
    /// Who sees it.
    pub sight: Sight,
    /// The box it is laid out in, in the px of what the group is in, where it has been carried out of that. The original's
    /// pictures for glass leave out a box that lies outside them without a look at what is in it (`drawDom` in
    /// dom-snapshot.ts).
    pub housed: Option<Rect>,
    /// By how much its `translate` has carried it. What is in it says where it is now: a browser puts that on whole px where
    /// it is laid out, and moves it from there. (For things that say where they are laid out: `stands`.)
    pub moved: [f64; 2],
    /// `clip` is a CSS `clip-path`: the browser leaves it between the px, where it puts the clip of a box
    /// (`overflow: hidden`) on whole ones.
    pub loose: bool,
}

/// Who sees a group: for a thing that a frame loop of its own moves, which began to run at this time (s) and has not stopped
/// since. A browser runs what waits for a frame in the order in which it was asked for, and a loop asks for its next frame
/// in this one. So as long as the loop of the glass began before that, or with it, the pictures that glass takes show the
/// thing where it was on the frame before: it is then painted twice, as it was and as it is now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sight {
    #[default]
    All,
    /// As it was: only for such pictures.
    Was(f64),
    /// As it is now: for the page, and for pictures taken after it was moved.
    Now(f64),
}

impl Sight {
    /// Whether the page, or else a picture that glass takes, goes without it: the loop of the glass began at `began`.
    pub(crate) fn hides(self, page: bool, began: f64) -> bool {
        match self {
            Self::All => false,
            Self::Was(since) => page || began > since,
            Self::Now(since) => !page && began <= since,
        }
    }
}

impl Default for Group {
    fn default() -> Self {
        Self {
            matrix: Matrix::ONE,
            opacity: 1.0,
            blur: 0.0,
            brightness: 1.0,
            saturate: 1.0,
            bloom: None,
            clip: None,
            path: None,
            mask: Vec::new(),
            svg: None,
            which: 0,
            stands: None,
            backdrop: None,
            layer: None,
            alone: false,
            corner: None,
            sight: Sight::All,
            housed: None,
            moved: [0.0; 2],
            loose: false,
        }
    }
}

/// One thing painted.
#[derive(Clone)]
pub enum Item {
    /// `background`, with its corners.
    Fill(Rect, Corners, Paint),
    /// `border`, inside the box's edge: its width and colour.
    Line(Rect, Corners, f64, Rgba),
    /// `box-shadow`: shifted, blurred (the CSS length: twice the deviation), spread, and not under the box itself.
    Shadow {
        of: Rect,
        corners: Corners,
        by: [f64; 2],
        blur: f64,
        spread: f64,
        color: Rgba,
        inset: bool,
    },
    /// A picture, in this box.
    Picture(PictureId, Rect),
    /// A picture's alpha, in one colour: an icon or a run of text in `currentColor`.
    Ink(PictureId, Rect, Rgba),
    /// An open line through these points, with round caps and joins (an SVG or Canvas2D stroke).
    Stroke {
        points: Vec<[f64; 2]>,
        width: f64,
        color: Rgba,
    },
    /// An SVG path (its `d`) drawn as a line with round caps and joins. Its curves are cut as the browser cuts them for
    /// the screen it is on, so every px of their edges is the browser's.
    Drawn {
        d: Cow<'static, str>,
        /// Where the path's origin is, and how large its unit.
        at: [f64; 2],
        scale: f64,
        width: f64,
        color: Rgba,
    },
    /// What the glass of this view draws. What was painted before it is what it bends.
    Glass(Id),
    /// Everything up to the matching `Close` is put on the page as a [`Group`].
    Open(Box<Group>),
    Close,
    /// `backdrop-filter: blur() saturate()` on a box, over what has been painted in the nearest group
    /// that stands by itself (one with an opacity, a filter, a clip path or a mask), or on the page.
    /// Nothing past the box is read: its edge is mirrored, as Chrome does.
    Backdrop {
        at: Rect,
        corners: Corners,
        blur: f64,
        saturate: f64,
        /// `mask-image` over the box: only its alpha counts, multiplied where there are several (`mask-composite: intersect`).
        mask: Vec<Paint>,
    },
    /// In [`Scene::backs`]: the page as this glass would take its picture (its own host and what is skipped
    /// left out), over the whole canvas. Taken this many times smaller, and enlarged again smoothly.
    /// In a [`Sheet`]: the page so pictured, its CSS px being the list's own here.
    Page(f64),
    /// The same, of one element alone: only what is inside [`Owner::Part`] with this number is in the picture.
    Part(Id, f64),
    /// A component that has shaders of its own draws by itself.
    Own(Rc<dyn Own>),
    /// Small glass with a renderer of its own (the thumb of a slider, a switch, a checkbox).
    Small(Box<Small>),
    /// What follows, up to the matching `Leave`, is inside this element. May be nested.
    ///
    /// Glass takes its picture of the page as the original does (dom-snapshot.ts): everything on the
    /// page, painted before it or after it, except what is inside its own host, what is inside
    /// [`Owner::Skip`], and the hosts of the glass it melts into. Shadows and filters are not in that picture.
    Enter(Owner),
    Leave,
}

/// Whose the items are between an [`Item::Enter`] and its `Leave`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The host of this view's glass: put the glass, its label and all it holds in here.
    Host(Id),
    /// `data-glass-skip`: in no glass's picture of the page.
    Skip,
    /// The other way round: only the pictures that are taken on this frame find it. What the page shows no more, once
    /// something has been drawn that took its picture just before (the flat highlight under a lens that opens).
    Gone,
    /// An element that some glass pictures by itself ([`Item::Part`]): the card a badge hangs on, badge and all.
    Part(Id),
}

/// See [`Item::Small`]: a canvas drawn by `knob.wgsl`.
#[derive(Clone)]
pub struct Small {
    /// The canvas's box on the page; `origin` and `scale` are those of the CSS transform it stands under.
    pub at: Rect,
    pub origin: [f64; 2],
    pub scale: [f64; 2],
    pub uniforms: crate::knob::KnobUniforms,
    /// What it bends, and what rides inside it, in the canvas's own CSS px.
    pub back: Vec<Item>,
    pub front: Vec<Item>,
}

/// A picture the painter draws for an [`Own`]: `items` on clear ground, `scale` texels for each CSS px,
/// premultiplied, with all its mip levels. Kept, and drawn again when `version` changes.
pub struct Sheet {
    pub size: [u32; 2],
    pub scale: f64,
    pub version: u64,
    pub items: Vec<Item>,
}

/// See [`Item::Own`].
pub trait Own {
    /// The pictures it reads. They are told apart by the `Rc`: keep the same one for as long as it is the same picture.
    fn pictures(&self) -> Vec<Rc<Sheet>> {
        Vec::new()
    }
    /// `page`: what has been painted so far, at the page's size in device px (`RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_SRC`);
    /// `behind`: a copy of it, to read while `page` is drawn to. `matrix`: from CSS px to their texels. In a group that
    /// stands by itself both are that group's. `pictures`: what [`Own::pictures`] asked for, in its order.
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        gpu: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: &mut wgpu::CommandEncoder,
        page: &wgpu::TextureView,
        behind: &wgpu::TextureView,
        matrix: Matrix,
        size: [u32; 2],
        pictures: &[wgpu::TextureView],
    );
}

/// The list, and where its glass has labels that ride inside it.
#[derive(Clone, Default)]
pub struct Scene {
    pub items: Vec<Item>,
    /// `refraction.paint`'s front layer: what rides in the glass of a view and is bent by it, in the
    /// canvas's own CSS px (its origin is the canvas's top left).
    pub fronts: std::collections::BTreeMap<Id, Vec<Item>>,
    /// `refraction.paint`'s back layer, for glass that paints its own in place of the page's picture: what it
    /// bends, in the canvas's own CSS px. [`Item::Page`] puts the page in, and [`Item::Glass`] another view's
    /// glass where it is on the page.
    pub backs: std::collections::BTreeMap<Id, Vec<Item>>,
    /// `live`: glass over something that moves by itself reads the page behind it on every frame.
    pub live: std::collections::BTreeSet<Id>,
    /// `except`: the hosts that a glass leaves out of its pictures of the page beside its own, as they lie next to it
    /// and not behind it (the tiles of an Accordion).
    pub excepts: std::collections::BTreeMap<Id, Vec<Id>>,
}

impl Scene {
    pub fn fill(&mut self, at: Rect, corners: f64, color: Rgba) {
        if color[3] > 0.0 {
            self.items
                .push(Item::Fill(at, [corners; 4], Paint::Flat(color)));
        }
    }
    pub fn line(&mut self, at: Rect, corners: f64, width: f64, color: Rgba) {
        if color[3] > 0.0 && width > 0.0 {
            self.items.push(Item::Line(at, [corners; 4], width, color));
        }
    }
    /// A ring all round a box: CSS `box-shadow: 0 0 0 width` (Tailwind's `ring`). Not the same as a line there: the box is cut
    /// out of it, and a browser smooths that edge in another way.
    pub fn ring(&mut self, at: Rect, corners: f64, width: f64, color: Rgba) {
        if color[3] > 0.0 && width > 0.0 {
            self.items.push(Item::Shadow {
                of: at,
                corners: [corners; 4],
                by: [0.0; 2],
                blur: 0.0,
                spread: width,
                color,
                inset: false,
            });
        }
    }
    /// The glass of a view. It stands where its lens says ([`crate::view::Lens::screen`], `scale`), whatever
    /// the matrices of the groups it is in: their opacity, filter and clip count.
    pub fn glass(&mut self, id: Id) {
        self.items.push(Item::Glass(id));
    }
    /// What `inside` paints belongs to `owner`.
    pub fn within(&mut self, owner: Owner, inside: impl FnOnce(&mut Self)) {
        self.items.push(Item::Enter(owner));
        inside(self);
        self.items.push(Item::Leave);
    }
    /// A group around what `inside` paints. One that changes nothing is left out.
    pub fn group(&mut self, how: Group, inside: impl FnOnce(&mut Self)) {
        if how == Group::default() {
            return inside(self);
        }
        self.items.push(Item::Open(Box::new(how)));
        inside(self);
        self.items.push(Item::Close);
    }
}

/// A run of text the caller has drawn, a picture for each letter, so that a label can come in letter by letter.
/// The kit lays nothing out itself: a label brings its size with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub size: [f64; 2],
    /// Each letter's picture and its box, from the top left of the run.
    pub letters: Vec<(PictureId, Rect)>,
    /// What it says: two labels that say the same are the same label.
    pub says: String,
}

impl Words {
    /// A run that is one picture (an icon, a label that never moves apart).
    pub fn whole(picture: PictureId, size: [f64; 2], says: &str) -> Self {
        Self {
            size,
            letters: vec![(picture, Rect::new(0.0, 0.0, size[0], size[1]))],
            says: says.to_owned(),
        }
    }

    /// An icon: as the `<svg>` it is on the original's page ([`Group::svg`]), in one colour, its top left at `at`.
    pub fn paint_icon(&self, at: [f64; 2], color: Rgba, scene: &mut Scene) {
        let svg = Group {
            svg: Some(Rect::new(at[0], at[1], self.size[0], self.size[1])),
            ..Group::default()
        };
        scene.group(svg, |s| self.paint(at, color, s));
    }

    /// In one colour, its top left at `at`.
    pub fn paint(&self, [x, y]: [f64; 2], color: Rgba, scene: &mut Scene) {
        for (picture, r) in &self.letters {
            scene.items.push(Item::Ink(
                *picture,
                Rect::new(x + r.x, y + r.y, r.w, r.h),
                color,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where Chrome says that the pointer comes onto two buttons and leaves them, one with round ends.
    #[test]
    fn the_pointer_is_a_px_wide() {
        let on = |left: f64, round: f64, x: f64| {
            Rect::new(left, 50.390625, 40.0, 32.296875).hit(&[round; 4], &Matrix::ONE, [x, 66.4])
        };
        for (left, round, from, to) in
            [(20.171875, 0.0, 19.2, 60.1), (80.71875, 999.0, 80.0, 120.7)]
        {
            assert!(on(left, round, from) && on(left, round, to));
            assert!(!on(left, round, from - 0.1) && !on(left, round, to + 0.1));
        }
    }

    /// Of a thing painted twice, the page and a picture each see one.
    #[test]
    fn a_picture_sees_what_moved_as_its_own_loop_found_it() {
        let (was, now) = (Sight::Was(2.0), Sight::Now(2.0));
        for began in [1.0, 2.0, 3.0] {
            assert!(was.hides(true, began) && !now.hides(true, began));
            assert!(was.hides(false, began) != now.hides(false, began));
            assert!(!Sight::All.hides(true, began) && !Sight::All.hides(false, began));
        }
        // The loop of the glass began first, or on the same frame: it has not seen the thing move.
        assert!(!was.hides(false, 1.0) && !was.hides(false, 2.0) && was.hides(false, 3.0));
    }
}
