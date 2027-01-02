//! What every control that opens a surface has in common: the press and when it opens, the glass of the two,
//! where the surface lies, and how the label of the one and the list of the other ride along.
//! From glass-popup.tsx (`GlassPopupAnchor`, `GlassPopupSurface`) and, for what opens and closes it, UI SDK.

use crate::components::Key;
use crate::engine::{Engine, Id, View};
use crate::layer::{Host, Make, fixed};
use crate::popup::{Carry, Opening, Panel, Popup, letter, lit, nod_styles};
use crate::press::Stretch;
use crate::scene::{Group, Matrix, Owner, PictureId, Rect, Rgba, Scene, Words, with_alpha};
use crate::spring::Tempo;
use crate::surface::Surface;
use crate::view::Rgb;

/// What is written on a surface, by how dark that reads.
pub const fn ink(dark: bool) -> Rgb {
    if dark { WHITE } else { INK }
}

/// neutral-900 and white: the two colours of everything written on a surface.
pub const INK: Rgb = [0x17 as f64 / 255.0; 3];
pub const WHITE: Rgb = [1.0; 3];
/// The ring around what the keyboard has focused.
pub const FOCUS: Rgba = crate::scene::hex(0x0032_91FF, 1.0);
/// `disabled:opacity-40`, and a list's own disabled rows.
pub const DISABLED: f64 = 0.4;

/// One thing on a control: an icon (16 px) or a run of text.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// A picture, and how opaque it is (`opacity-60` on a chevron).
    Icon(PictureId, f64),
    Text(Words),
}

impl Piece {
    pub fn size(&self) -> [f64; 2] {
        match self {
            Self::Icon(..) => [ICON; 2],
            Self::Text(w) => w.size,
        }
    }
}

/// `size-4`.
pub const ICON: f64 = 16.0;
/// `gap-2` between an icon and its text.
pub const GAP: f64 = 8.0;

/// How wide and how tall a row of pieces is.
pub fn extent(face: &[Piece], gap: f64) -> [f64; 2] {
    let between = gap * face.len().saturating_sub(1) as f64;
    face.iter().fold([between, 0.0], |[w, h], p| {
        let [pw, ph] = p.size();
        [w + pw, h.max(ph)]
    })
}

/// What the user's last move means for the surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Stay,
    Open,
    Shut,
}

/// A control, its glass and the glass of the surface it opens.
#[derive(Clone, Debug)]
pub struct Opener {
    /// The glass of the control and of the surface: two ids no other glass has.
    pub trigger: Id,
    pub panel: Id,
    /// The control's box on the page, at rest, and its corners. Out of a button group: the group's.
    pub at: Rect,
    /// How far down it lies in an element of its component's own (a field under its label).
    pub down: f64,
    pub corners: f64,
    /// What takes the press, when that is only a part of `at` (an item of a group).
    pub button: Option<Rect>,
    /// The colour of the page behind it.
    pub behind: Rgb,
    pub opening: Opening,
    /// `from: 'bottom'`.
    pub from_bottom: bool,
    /// Its own tempo, or the page's.
    pub tempo: Option<Tempo>,
    pub surface: Surface,
    /// `data-glass-fill`: the colour the control is painted in.
    pub fill: Option<Rgb>,
    pub disabled: bool,
    /// Its surface is mounted once and for all, and not each time it opens (Select).
    pub stays: bool,
    /// The control holds pictures and no text at all ([`crate::engine::View::wordless`]). A menu and a popover see that
    /// from the face they are given; out of a button group, its owner says so.
    pub wordless: bool,
    /// It has the keyboard: keys act on it. Set by [`Opener::focus`].
    pub focused: bool,
    open: bool,
    /// Whether what last pressed anything on the page was a key (`byKey`), and whether the focus shows for it.
    by_key: bool,
    /// A ring shows that the keyboard is on it (`:focus-visible`).
    pub ring: bool,
    hovered: bool,
    /// Where the open surface lay as the pointer was last looked for.
    laid: Option<Rect>,
    /// Pressed while shut: it opens when let go on the control.
    waiting: bool,
    pointer: Option<[f64; 2]>,
}

impl Opener {
    pub fn new(trigger: Id, panel: Id, at: Rect, opening: Opening) -> Self {
        Self {
            trigger,
            panel,
            at,
            down: 0.0,
            corners: 999.0,
            button: None,
            behind: WHITE,
            opening,
            from_bottom: false,
            tempo: None,
            surface: Surface::Hybrid,
            fill: None,
            disabled: false,
            stays: false,
            wordless: false,
            focused: false,
            open: false,
            by_key: false,
            ring: false,
            hovered: false,
            laid: None,
            waiting: false,
            pointer: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens or shuts it. `by_key`: at once, without the motion.
    pub fn turn(&mut self, open: bool) {
        self.open = open;
        // (What opens takes the keyboard, and gives it back with a ring only if a key has shut it.)
        self.ring &= !open;
        self.waiting = false;
    }

    /// Gives it the keyboard, or takes it away. `shown`: it came by a key, so a ring shows it.
    pub fn focus(&mut self, on: bool, shown: bool) {
        self.focused = on;
        self.ring = on && shown;
        if on {
            self.by_key = shown;
        }
    }

    /// Any key anywhere: what opens or shuts next does so without motion.
    pub fn keyed(&mut self) {
        (self.by_key, self.ring) = (true, true);
    }

    pub fn by_key(&self) -> bool {
        self.by_key
    }

    pub fn pointer(&self) -> Option<[f64; 2]> {
        self.pointer
    }

    /// What its control shows.
    pub fn holds(&mut self, face: &[Piece]) {
        if !face.is_empty() {
            self.wordless = face.iter().all(|p| matches!(p, Piece::Icon(..)));
        }
    }

    /// The glass it needs, put into the engine or brought up to date there.
    pub fn mount(&mut self, engine: &mut Engine) {
        let corner = self.corners.min(self.at.w / 2.0).min(self.at.h / 2.0);
        let host = Host {
            x: self.at.x,
            y: self.at.y,
            w: self.at.w,
            h: self.at.h,
            corners: [corner; 4],
            surface: self.behind,
        };
        let glass = || {
            let mut v = View::new(Make {
                swell: false,
                ..Make::default()
            });
            (v.own, v.pull, v.visible) = (false, false, true);
            v
        };
        let v = engine.views.entry(self.trigger).or_insert_with(glass);
        v.host = Some(host);
        v.make.surface = self.surface;
        v.disabled = self.disabled;
        v.wordless = self.wordless;
        let v = engine.views.entry(self.panel).or_insert_with(glass);
        v.choices = self.opening == Opening::Grow;
        v.anew = !self.stays;
        let quick = engine.tempo_of(self.tempo) == Tempo::Quick;
        let (p, panel) = engine
            .popups
            .entry(self.trigger)
            .or_insert_with(|| (Popup::default(), self.panel));
        *panel = self.panel;
        p.opening = self.opening;
        p.from_bottom = self.from_bottom;
        p.quick = quick;
        p.kind = self.surface;
        p.fill = self.fill;
        (p.host, p.down, p.item) = (Some(host), self.down, self.button);
        p.wanted = self.open;
        p.by_key = self.by_key;
    }

    /// Takes its glass out of the engine.
    pub fn unmount(&self, engine: &mut Engine) {
        for id in [self.trigger, self.panel] {
            engine.views.remove(&id);
        }
        engine.popups.remove(&self.trigger);
        engine.carries.remove(&self.trigger);
    }

    /// The surface while it is on the page: from its opening until it is back in the control.
    pub fn show(&self, engine: &mut Engine, panel: Panel) {
        let now = engine.clock;
        let Some((p, _)) = engine.popups.get_mut(&self.trigger) else {
            return;
        };
        // (One that never leaves the page is hidden at once where nothing may move.)
        let hidden = self.stays && engine.still;
        if !self.open && (p.gone || p.panel.is_none() || hidden || p.let_go(now)) {
            p.panel = None;
            // (The next one is a new surface: it starts without this one's light.)
            if let Some(v) = engine.views.get_mut(&self.panel) {
                (v.light, v.flash) = Default::default();
            }
            return;
        }
        let was = p.panel.map(|p| p.at);
        let mut panel = panel;
        if let Some(was) = was {
            // (Its place is the engine's to say.)
            panel.list.x += was.x - panel.at.x;
            panel.list.y += was.y - panel.at.y;
            (panel.at.x, panel.at.y) = (was.x, was.y);
        }
        p.panel = Some(panel);
    }

    /// The surface's box on the page as it is painted, while it is there.
    pub fn sheet(&self, engine: &Engine) -> Option<Rect> {
        let (p, _) = engine.popups.get(&self.trigger)?;
        let at = p.panel?.at;
        Some(Rect::new(at.x + p.slip[0], at.y + p.slip[1], at.w, at.h))
    }

    /// Whether `at` is on the open surface.
    pub fn on_sheet(&self, engine: &Engine, at: [f64; 2]) -> bool {
        let panel = engine.popups.get(&self.trigger).and_then(|(p, _)| p.panel);
        let corners = [panel.map_or(0.0, |p| p.radius); 4];
        self.open
            && self
                .sheet(engine)
                .is_some_and(|r| r.hit(&corners, &Matrix::ONE, at))
    }

    /// How the list stands, by which the boxes it has at rest are found under the pointer: it rides its glass, zoomed
    /// and cut to it. None where `at` is on what is cut off.
    pub fn on_list(&self, engine: &Engine, at: [f64; 2]) -> Option<Matrix> {
        let (p, _) = engine.popups.get(&self.trigger)?;
        let list = p.panel?.list;
        let list = Rect::new(list.x + p.slip[0], list.y + p.slip[1], list.w, list.h);
        let k = self.carry(engine);
        let how = Matrix::about(list.middle(), k.zoom, k.ride);
        let seen = k.clip.is_none_or(|[top, right, bottom, left, ..]| {
            let (w, h) = (list.w - left - right, list.h - top - bottom);
            Rect::new(list.x + left, list.y + top, w, h).hit(&[0.0; 4], &how, at)
        });
        seen.then_some(how)
    }

    /// Whether `at` is on the control as it stands: swollen, pulled, with its round corners, and not under the surface.
    pub fn on_control(&self, engine: &Engine, at: [f64; 2]) -> bool {
        if self.on_sheet(engine, at) {
            return false;
        }
        let stands = engine.popups.get(&self.trigger).and_then(|(p, _)| {
            p.anchor(
                engine
                    .views
                    .get(&self.trigger)
                    .map_or(Stretch::default(), |v| v.stretch),
            )
        });
        let (own, r) = (self.at, stands.unwrap_or(self.at));
        let corner = self.corners.min(own.w / 2.0).min(own.h / 2.0);
        // (Its corners are scaled with it.)
        let [[x0, y0], [x1, y1]] = [own.middle(), r.middle()];
        let by = [r.w / own.w.max(1e-6), r.h / own.h.max(1e-6)];
        let how = Matrix::about(own.middle(), by, [x1 - x0, y1 - y0]);
        own.hit(&[corner; 4], &how, at)
    }

    fn on_button(&self, engine: &Engine, at: [f64; 2]) -> bool {
        self.on_control(engine, at)
            && self
                .button
                .is_none_or(|b| b.hit(&[0.0; 4], &Matrix::ONE, at))
    }

    /// The pointer is at `at` now, or gone.
    pub fn moved(&mut self, engine: &mut Engine, at: Option<[f64; 2]>) {
        self.pointer = at;
        match at {
            Some(at) => engine.pointer(at),
            None => engine.pointer_gone(),
        }
        self.look(engine);
    }

    /// A press or its end is here. (The light goes by where the pointer moves alone.)
    fn touched(&mut self, engine: &mut Engine, at: [f64; 2]) {
        self.pointer = Some(at);
        self.look(engine);
    }

    /// Whether the pointer is over the control changes as something opens over it, too. (A browser looks again once it
    /// has laid something out anew, which a control does not need to be for its swelling and its being pulled.)
    pub fn hover(&mut self, engine: &mut Engine) {
        let sheet = self.sheet(engine).filter(|_| self.open);
        if std::mem::replace(&mut self.laid, sheet) != sheet {
            self.look(engine);
        }
    }

    fn look(&mut self, engine: &mut Engine) {
        let over = self.pointer.is_some_and(|at| self.on_control(engine, at));
        if over != self.hovered {
            self.hovered = over;
            if over && !self.disabled {
                engine.enter(self.trigger);
            } else {
                engine.leave(self.trigger);
            }
        }
    }

    /// A press on the open surface, or on one that came out of it: the pointer has the say again.
    pub fn pointed(&mut self, engine: &mut Engine, at: [f64; 2]) {
        self.by_key = false;
        self.touched(engine, at);
        if let Some((p, _)) = engine.popups.get_mut(&self.trigger) {
            p.by_key = false;
        }
    }

    /// A press anywhere but on the open surface. (The one that shuts it does nothing else on the page.)
    pub fn down(&mut self, engine: &mut Engine, at: [f64; 2]) -> Turn {
        self.pointed(engine, at);
        let on = !self.disabled && self.on_control(engine, at);
        self.ring &= on;
        if on {
            engine.down(self.trigger, at, None);
        }
        if self.open {
            return Turn::Shut;
        }
        // The surface opens when the press is let go, not when it lands: until then the control is a button
        // under the pointer, pressed and pulled about.
        self.waiting = on && self.on_button(engine, at);
        Turn::Stay
    }

    /// The pointer is let go.
    pub fn up(&mut self, engine: &mut Engine, at: [f64; 2]) -> Turn {
        engine.up();
        self.touched(engine, at);
        if std::mem::take(&mut self.waiting) && self.on_button(engine, at) {
            Turn::Open
        } else {
            Turn::Stay
        }
    }

    /// Space or Enter on the focused control, and the arrows where they open it.
    pub fn opens(&self, key: Key) -> bool {
        self.focused && !self.disabled && !self.open && matches!(key, Key::Enter | Key::Space)
    }

    /// How its label and list ride on this frame.
    pub fn carry(&self, engine: &Engine) -> Carry {
        engine
            .carries
            .get(&self.trigger)
            .copied()
            .unwrap_or_default()
    }

    /// Whether the glass reads as dark, so what is written on it is white.
    pub fn dark(&self, engine: &Engine) -> bool {
        engine
            .popups
            .get(&self.trigger)
            .is_some_and(|(p, _)| p.dark())
    }

    pub fn ink(&self, engine: &Engine) -> Rgb {
        ink(self.dark(engine))
    }

    /// The control: its glass, and what `inside` paints on it, which swells and is pulled with it.
    pub fn paint(&self, engine: &Engine, scene: &mut Scene, inside: impl FnOnce(&mut Scene)) {
        let stands = engine.popups.get(&self.trigger).and_then(|(p, _)| {
            p.anchor(
                engine
                    .views
                    .get(&self.trigger)
                    .map_or(Stretch::default(), |v| v.stretch),
            )
        });
        let (from, to) = (self.at.middle(), stands.unwrap_or(self.at));
        let [x, y] = to.middle();
        let by = Matrix::about(
            from,
            [to.w / self.at.w.max(1e-6), to.h / self.at.h.max(1e-6)],
            [x - from[0], y - from[1]],
        );
        let corner = self.corners.min(self.at.w / 2.0).min(self.at.h / 2.0);
        let dim = Group {
            opacity: if self.disabled { DISABLED } else { 1.0 },
            ..Group::default()
        };
        scene.within(Owner::Host(self.trigger), |scene| {
            scene.group(dim, |scene| {
                scene.glass(self.trigger);
                let moved = Group {
                    matrix: by,
                    ..Group::default()
                };
                scene.group(moved, |scene| {
                    inside(scene);
                    if self.focused && self.ring && !self.open && !self.disabled {
                        // (The browser's layer begins with the ring, whose first px it smooths twice where it is scaled. It
                        // begins also between two px then, and is so many whole px wide and high: it cuts the ring's first and
                        // last ones where they end within it.)
                        let ring = self.at.grown(4.0);
                        let scaled = by.0[0] != 1.0 || by.0[3] != 1.0;
                        let whole = |v: f64, by: f64| {
                            let k = by.abs().max(1e-6) * engine.dpr;
                            (v * k - 1e-6).ceil() / k
                        };
                        let [w, h] = if scaled {
                            [whole(ring.w, by.0[0]), whole(ring.h, by.0[3])]
                        } else {
                            [ring.w + 9.0, ring.h + 9.0]
                        };
                        let layer = Group {
                            clip: Some((Rect::new(ring.x, ring.y, w, h), [0.0; 4])),
                            loose: scaled,
                            ..Group::default()
                        };
                        scene.group(layer, |scene| scene.line(ring, corner + 4.0, 2.0, FOCUS));
                    }
                });
            });
        });
    }

    /// The surface, where it is on the page: its shadow, its glass, and what `inside` paints in the list, whose top
    /// left is given to it. `list`: the list's box in the surface.
    pub fn paint_sheet(
        &self,
        engine: &Engine,
        scene: &mut Scene,
        list: Rect,
        inside: impl FnOnce(&mut Scene, [f64; 2]),
    ) {
        let (Some(sheet), Some((p, _))) = (self.sheet(engine), engine.popups.get(&self.trigger))
        else {
            return;
        };
        let k = self.carry(engine);
        let shown = p.panel.map_or(sheet, |p| p.at);
        // (What is in a surface over its control stands on the grid from where that is laid out.)
        let part = p.transform(&sheet);
        let moved = Group {
            matrix: Matrix::shift(0.0, part),
            ..Group::default()
        };
        let sheet = Rect::new(sheet.x, sheet.y - part, sheet.w, sheet.h);
        scene.within(Owner::Skip, |scene| {
            scene.within(Owner::Host(self.panel), |scene| {
                scene.group(moved, |scene| {
                    if let Some((mut at, r, out)) = k.shadow {
                        at.y -= part;
                        let shown = Rect::new(shown.x, shown.y - part, shown.w, shown.h);
                        cast(scene, sheet, shown, at, r, out, p.dark());
                    }
                    scene.glass(self.panel);
                    let at = Rect::new(sheet.x + list.x, sheet.y + list.y, list.w, list.h);
                    ride(scene, &k, at, inside);
                });
            });
        });
    }
}

/// `data-glass-card-shadow`: the surface's drop shadow is CSS, and follows the surface as it swells out of the
/// control. `sheet`: the surface as painted; `shown`: where its glass was worked out.
fn cast(
    scene: &mut Scene,
    sheet: Rect,
    shown: Rect,
    glass: Rect,
    corner: f64,
    out: f64,
    dark: bool,
) {
    let out = fixed(out, 3);
    let [top, right, bottom, left] = [
        glass.y - shown.y,
        shown.right() - glass.right(),
        shown.bottom() - glass.bottom(),
        glass.x - shown.x,
    ]
    .map(|v| fixed(v, 1));
    let of = Rect::new(
        sheet.x + left,
        sheet.y + top,
        sheet.w - left - right,
        sheet.h - top - bottom,
    );
    if out <= 0.0 || of.w <= 0.0 || of.h <= 0.0 {
        return;
    }
    let corners = [fixed(corner, 1).min(of.w / 2.0).min(of.h / 2.0); 4];
    let black = |a: f64| with_alpha([0.0; 3], a * out);
    let mut shadow = |down: f64, blur: f64, a: f64| {
        scene.items.push(crate::scene::Item::Shadow {
            of,
            corners,
            by: [0.0, down],
            blur,
            spread: 0.0,
            color: black(a),
            inset: false,
        });
    };
    if dark {
        shadow(22.0, 55.0, 0.34);
    } else {
        // (The first of CSS's list lies on top.)
        shadow(3.0, 10.0, 0.045);
        shadow(20.0, 48.0, 0.105);
    }
}

/// The list rides its glass: moved, zoomed about its middle, cut to the glass, out of focus and lit.
fn ride(scene: &mut Scene, k: &Carry, mut at: Rect, inside: impl FnOnce(&mut Scene, [f64; 2])) {
    let out = fixed(k.out, 3);
    if out <= 0.0 {
        return;
    }
    let [zx, zy] = k.zoom.map(|z| fixed(z, 4));
    // (What is scaled is so from a whole px: the browser drops the rest.)
    let whole = |v: f64| (v + 0.5 + 1e-6).floor();
    if zx != 1.0 {
        at.x = whole(at.x);
    }
    if zy != 1.0 {
        at.y = whole(at.y);
    }
    let [x, y] = k.ride.map(|v| fixed(v, 2));
    let matrix = Matrix::about(at.middle(), [zx, zy], [x, y]);
    let clip = k.clip.map(|c| {
        let [top, right, bottom, left, rx, ry] = c.map(|v| fixed(v, 1));
        let [x0, y0] = matrix.map([at.x + left, at.y + top]);
        let [x1, y1] = matrix.map([at.right() - right, at.bottom() - bottom]);
        let r = f64::midpoint(rx * zx, ry * zy);
        let (w, h) = ((x1 - x0).max(0.0), (y1 - y0).max(0.0));
        (Rect::new(x0, y0, w, h), [r.min(w / 2.0).min(h / 2.0); 4])
    });
    let shown = Group {
        opacity: out,
        clip,
        ..Group::default()
    };
    let light = lit(k.list_lit);
    let moved = Group {
        matrix,
        blur: fixed(k.soft, 2),
        brightness: light.map_or(1.0, |(b, _)| fixed(b, 3)),
        bloom: light.map(|(_, b)| b),
        ..Group::default()
    };
    scene.group(shown, |scene| {
        scene.group(moved, |scene| inside(scene, [at.x, at.y]));
    });
}

/// The label of a control: its pieces in a row in the middle of `at`. It sways with the glass, is lit by the press,
/// and leaves as a surface takes its place; the letters of one that `spells` come back one after the other.
pub fn label(
    scene: &mut Scene,
    k: &Carry,
    at: Rect,
    face: &[Piece],
    ink: Rgb,
    spells: bool,
    quick: bool,
) {
    let [w, h] = extent(face, GAP);
    let [x, y] = at.middle();
    let whole = Rect::new(x - w / 2.0, y - h / 2.0, w, h);
    sway(scene, k, whole, |scene| {
        let mut x = whole.x;
        for piece in face {
            let [w, h] = piece.size();
            let at = [x, y - h / 2.0];
            write(scene, k, piece, at, ink, spells, quick);
            x += w + GAP;
        }
    });
}

/// Pieces in a row, from `x` on, about the line at `y`.
pub fn row(scene: &mut Scene, face: &[Piece], [mut x, y]: [f64; 2], ink: Rgb) {
    for piece in face {
        let [w, h] = piece.size();
        let still = Carry::default();
        write(scene, &still, piece, [x, y - h / 2.0], ink, false, false);
        x += w + GAP;
    }
}

/// What an element of a control goes through with the glass (`[data-glass-anchor] > :not(canvas)`).
pub fn sway(scene: &mut Scene, k: &Carry, at: Rect, inside: impl FnOnce(&mut Scene)) {
    let light = lit(k.label_lit);
    let [y, sx, sy] = nod_styles(k.sway);
    let moved = Group {
        matrix: Matrix::about(at.middle(), [sx, sy], [0.0, y]),
        opacity: if k.morphing { fixed(k.label, 3) } else { 1.0 },
        blur: if k.morphing {
            fixed(k.label_blur, 2)
        } else {
            0.0
        },
        brightness: light.map_or(1.0, |(b, _)| fixed(b, 3)),
        bloom: light.map(|(_, b)| b),
        ..Group::default()
    };
    scene.group(moved, inside);
}

/// A piece of a label. While the label goes its icons and single letters are gone at once (`data-glass-morphing`);
/// on the way back they come out of a blur and the dark.
pub fn write(
    scene: &mut Scene,
    k: &Carry,
    piece: &Piece,
    at: [f64; 2],
    ink: Rgb,
    spells: bool,
    quick: bool,
) {
    match piece {
        Piece::Icon(picture, alpha) => {
            if k.morphing && !k.still {
                return;
            }
            let back = k.spelt.map(|t| letter(t, 0, 0.0, quick));
            let r = Rect::new(at[0], at[1], ICON, ICON);
            // (An animated icon is as opaque as the animation says, and stays so until the next opening.)
            let full = back.is_some() || k.still;
            let color = with_alpha(ink, if full { 1.0 } else { *alpha });
            scene.group(coming(back), |scene| {
                scene
                    .items
                    .push(crate::scene::Item::Ink(*picture, r, color));
            });
        }
        Piece::Text(words) if spells => {
            if k.morphing && !k.still {
                return;
            }
            for (i, (picture, r)) in words.letters.iter().enumerate() {
                let back = k.spelt.map(|t| letter(t, i, 0.0, quick));
                let r = Rect::new(at[0] + r.x, at[1] + r.y, r.w, r.h);
                scene.group(coming(back), |scene| {
                    scene
                        .items
                        .push(crate::scene::Item::Ink(*picture, r, with_alpha(ink, 1.0)));
                });
            }
        }
        Piece::Text(words) => words.paint(at, with_alpha(ink, 1.0), scene),
    }
}

fn coming(back: Option<[f64; 3]>) -> Group {
    back.map_or_else(Group::default, |[opacity, blur, brightness]| Group {
        opacity,
        blur,
        brightness,
        ..Group::default()
    })
}
