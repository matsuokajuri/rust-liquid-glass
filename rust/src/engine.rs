//! One frame of all the glass: each view's springs, then the pull, then the lights, and last the
//! melting of buttons that are near each other. From engine.ts of the original (`frame`, `cohere`
//! and what it does with the pointer and the keys).

use std::collections::BTreeMap;

use super::components::gather::{Gather, Page};
use super::components::{Component, Tick};
use super::layer::{Host, Layer, Make, fixed};
use super::popup::{Carry, Popup, Rect};
use super::press::{Flash, Lit, Pulled, Stretch, Strike};
use super::scene::Matrix;
use super::spring::{Tempo, cohesion, smooth, unit};
use super::tabs::Tabs;
use super::view::{Around, Lens, NEAR, Near, Pointer, Uniforms};

pub type Id = u32;

/// One glass: what it is made of, what it lies on, and where its motion is.
pub struct View {
    pub make: Make,
    pub host: Option<Host>,
    pub visible: bool,
    /// It works out its own lens. That of a popup and its control is [`Popup`]'s, that of a
    /// component with `shape` the component's.
    pub own: bool,
    pub layer: Layer,
    pub flash: Flash,
    pub light: Lit,
    pub pulled: Pulled,
    pub stretch: Stretch,
    /// A pointer that holds it pulls it along (PULL).
    pub pull: bool,
    pub lens: Option<Lens>,
    pub near: Vec<Near>,
    /// Whose they are: the picture of the page behind this glass leaves them out, as they are one body with it.
    pub near_of: Vec<Id>,
    /// It moved or its light changed on this frame by itself, and not because of its neighbours or the pointer.
    pub stirs: bool,
    /// The moving part of [`View::stirs`]: what it shows moved, and not only its light.
    pub moves: bool,
    /// How often its sizes and colours have been read again (`dirty` of the original): the pointer came or went, or its
    /// host became another one. What its rim mirrors is then pictured again.
    pub read: u32,
    /// Its host's size as it was laid out on the last frame, and whether that was another one than before.
    was: Option<[f64; 2]>,
    resized: bool,
    /// Nobody but the browser tells this glass that its host has been resized (a label that changes, a `transition`), and
    /// that is a frame late: a ResizeObserver speaks once the frame has been laid out. Until then it is drawn as large
    /// as it was. False: its owner resizes the host frame by frame and says so each time (`glass-measure`, `followGlass`).
    pub late: bool,
    /// The host's size (`offsetWidth`) as it was last read, and the [`View::read`] of that time.
    measured: Option<(u32, [f64; 2])>,
    /// Nobody watches what surrounds it: its rim goes on mirroring an older picture of the page until it is read again
    /// (the original has no observer on this one).
    pub blind: bool,
    /// The original makes it anew each time it is shown (a surface that opens out of a control): its rim starts from a
    /// new picture of the page then.
    pub anew: bool,
    /// Only this part is drawn (`true`), or all but this part (`false`): the seam between a control
    /// and the surface it opens.
    pub cut: Option<(Rect, bool)>,
    /// Whose light it takes: that of its control, while a surface still hangs on to it.
    pub light_of: Option<Id>,
    /// Its host takes no presses (`:disabled`): it neither swells nor lights up, and is not pulled.
    pub disabled: bool,
    /// Its host is disabled in words of its own (`data-disabled`: a whole toolbar), not as a button is: it swells under
    /// the pointer and a press as ever, but it is neither lit nor pulled.
    pub dull: bool,
    /// A box of what the host holds that sticks out of it, where it lies at rest: the pointer on that is on the host too.
    pub reach: Option<Rect>,
    /// The host holds pictures and no text at all (a button with nothing but an icon): a browser then draws its canvas a
    /// little softer while it is swollen.
    pub wordless: bool,
    /// How much of a press's flash it takes. `None`: all of it, or [`Make::flash`] for a surface that works out its own lens.
    pub share: Option<f64>,
    /// A choice pressed in it (a row of a list) lights it up around the choice. False: its owner brings that light itself.
    pub choices: bool,
    /// What the host's owner has made of it (the Tab Bar), in place of the pull. Its canvas is stretched with it:
    /// `stretchGlass` is there to have the glass drawn as long as that instead, but the engine writes `pulled` anew
    /// (`stepPull`) after the owner did and before the glass is drawn.
    pub stretched: Option<Stretch>,
    /// How far its host goes once the glass is drawn and before the frame is shown: the canvas goes along with it (a
    /// surface whose control moves with the glass that holds the two).
    pub slip: [f64; 2],
    /// How its host is moved and scaled, where that shows in the picture (the control of a popup).
    pub borne: Option<Borne>,
    /// The glass whose host holds this one's: a button on a card. The two never melt together, and a press on this one
    /// is not the other's.
    pub inside: Option<Id>,
    /// Which dialog it is in, by any number: glass in different dialogs never melts together.
    pub dialog: Option<u32>,
    /// Its host lets the pointer through (`pointer-events: none`): a press anywhere inside its body lights it, whatever
    /// lies there and is pressed.
    pub through: bool,
    /// Its host's `z-index`. Glass lies over glass with a lower one, then over glass with a lower id.
    pub stack: i32,
    /// How wide the host is laid out, where that is not whole px ([`Host::w`] is): see [`Host::of`].
    pub wide: Option<f64>,
    /// The same for its height.
    pub tall: Option<f64>,
    /// What CSS scales the host by, about its middle, besides what the glass makes of it (a toast down the pile, a
    /// dialog on its way in).
    pub size: f64,
    /// Its host is being moved by CSS, and nothing tells the glass so (a field that shakes): while this is set, its
    /// picture of the page is taken again only when the glass is drawn for another reason.
    pub untold: bool,
    /// How far its host has moved since the engine measured it on this frame: the original moves a toast under the
    /// pointer after the glass has been drawn, so that its canvas is carried along with the picture of the frame before.
    pub slid: [f64; 2],
    /// Where its host goes is told to the glass in hundredths of a px (`useFollow` of the toasts): a smaller move, as the last
    /// of one that slows down, is none to it, until it is drawn for another reason.
    pub coarse: bool,
}

/// How to light a glass by itself: see [`Engine::light`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Alight {
    /// The size of what the light is measured on, where that is not the host (a thumb in its track).
    pub on: Option<[f64; 2]>,
    /// The flash of a press, also on glass that is a surface: it then spills past the edge.
    pub press: bool,
    /// It comes and goes in no time.
    pub brief: bool,
}

impl View {
    pub fn new(make: Make) -> Self {
        Self {
            pull: make.swell,
            make,
            host: None,
            visible: false,
            own: true,
            layer: Layer::default(),
            flash: Flash::default(),
            light: Lit::default(),
            pulled: Pulled::default(),
            stretch: Stretch::default(),
            lens: None,
            near: Vec::new(),
            near_of: Vec::new(),
            stirs: false,
            moves: false,
            read: 0,
            was: None,
            resized: false,
            late: false,
            measured: None,
            blind: false,
            anew: false,
            cut: None,
            light_of: None,
            disabled: false,
            dull: false,
            reach: None,
            wordless: false,
            share: None,
            choices: true,
            stretched: None,
            slip: [0.0; 2],
            borne: None,
            inside: None,
            dialog: None,
            through: false,
            stack: 0,
            wide: None,
            tall: None,
            size: 1.0,
            untold: false,
            slid: [0.0; 2],
            coarse: false,
        }
    }

    /// Its host has changed: another class, state or child (`dirty`). See [`View::read`]. A host that is resized, or that
    /// the pointer comes onto or leaves, says so by itself.
    pub fn again(&mut self) {
        self.read = self.read.wrapping_add(1);
    }

    /// What the host as a whole is moved and scaled by (its label and icon ride along): the `translate` and `scale` the
    /// original writes on it, to as many digits.
    pub fn carried(&self) -> Stretch {
        let (g, s) = (self.layer.grow(), self.stretch);
        let even = s.sx == 1.0 && s.sy == 1.0;
        let scale = |k: f64| if even { fixed(g, 4) } else { fixed(g * k, 5) };
        Stretch {
            x: fixed(s.x, 3),
            y: fixed(s.y, 3),
            sx: scale(s.sx),
            sy: scale(s.sy),
        }
    }

    /// Everything inside the host, as the glass's swell and pull carry it.
    pub fn carry(&self) -> Matrix {
        let c = self.carried();
        let middle = self.host.map_or([0.0; 2], |h| h.middle());
        Matrix::about(middle, [c.sx, c.sy], [c.x, c.y])
    }

    /// By how much the host stands beside where it is laid out, in CSS px, with all that is in it. A browser puts the corner
    /// of an element it scales on whole px and forgets what was left over (`PaintOffsetTranslation`), so a host that
    /// stands at a fraction of a px moves over as soon as it swells. `grid`: px for each CSS px. `from`: by how much what it
    /// is in stands beside its own place. `None`: it is not scaled.
    pub fn beside(&self, grid: f64, from: [f64; 2]) -> Option<[f64; 2]> {
        let (host, c) = (self.host?, self.carried());
        if c.sx == 1.0 && c.sy == 1.0 {
            return None;
        }
        let (middle, size) = (host.middle(), self.laid(&host));
        Some([0, 1].map(|i| {
            let at = middle[i] - size[i] / 2.0;
            ((at + from[i]) * grid + 0.5 + 1e-6).floor() / grid - at
        }))
    }

    /// Whether `at` (on the page) is on the host as it is now: swollen and pulled, its corners cut.
    pub fn hit(&self, at: [f64; 2]) -> bool {
        self.host.is_some_and(|host| {
            let ([w, h], [x, y]) = (self.laid(&host).map(|v| v * self.size), host.middle());
            let at_rest = super::scene::Rect::new(x - w / 2.0, y - h / 2.0, w, h);
            at_rest.hit(&host.corners, &self.carry(), at)
                || (self.reach).is_some_and(|r| r.hit(&[0.0; 4], &self.carry(), at))
        })
    }

    fn share(&self) -> f64 {
        self.share.unwrap_or(if self.own && !self.make.swell {
            self.make.flash
        } else {
            1.0
        })
    }

    /// The middle of the host where it rests, as the original finds it (`restOf`): where it shows, less how far it is
    /// pulled. It shows where its style says, which has three digits.
    fn home(&self, host: &Host) -> [f64; 2] {
        let [x, y] = host.middle();
        if self.stretched.is_some() {
            return [x, y];
        }
        let (shown, is) = (self.stretch, [self.pulled.x.x, self.pulled.y.x]);
        [x + fixed(shown.x, 3) - is[0], y + fixed(shown.y, 3) - is[1]]
    }

    /// The host's size as it is laid out.
    fn laid(&self, host: &Host) -> [f64; 2] {
        [self.wide.unwrap_or(host.w), self.tall.unwrap_or(host.h)]
    }

    /// The host as the glass has it: as large as when it was last measured, about where the host's middle is now.
    fn measure(&mut self, host: &Host) -> Host {
        let size = match self.measured {
            Some((read, size)) if self.late && read == self.read => size,
            _ => [host.w, host.h],
        };
        self.measured = Some((self.read, size));
        let [x, y] = host.middle();
        Host {
            x: x - size[0] / 2.0,
            y: y - size[1] / 2.0,
            w: size[0],
            h: size[1],
            ..*host
        }
    }

    /// Puts the lens where the host's rounded style puts the canvas, which is as large as the host in whole px and
    /// begins where the host does.
    fn settle(&self, m: &mut Lens, host: &Host) {
        let c = self.carried();
        let middle = host.middle();
        m.screen = [middle[0] + c.x, middle[1] + c.y];
        let [wide, tall] = self.laid(host);
        m.scale = self.size * c.sx / self.stretch.sx.max(1e-3);
        m.aside[0] += (wide - host.w) / 2.0;
        m.aside[1] += (tall - host.h) / 2.0;
    }
}

/// A host that its style moves and scales, with a canvas in it that undoes both.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Borne {
    /// The style's `translate`. The canvas is laid out on a fraction of a px that undoes it: a browser paints it from a
    /// whole one on.
    pub to: [f64; 2],
    /// The style's `scale`.
    pub by: [f64; 2],
    /// Its top left on the page, scaled.
    pub at: [f64; 2],
}

#[derive(Default)]
pub struct Engine {
    pub views: BTreeMap<Id, View>,
    /// The surfaces that open: by their control, and with each the view that is its panel.
    pub popups: BTreeMap<Id, (Popup, Id)>,
    /// How the label and the list move with the glass on this frame.
    pub carries: BTreeMap<Id, Carry>,
    /// The lens that slides over tabs.
    pub tabs: BTreeMap<Id, Tabs>,
    /// What the slider, the switch and the checkbox share: their glass has a loop and a pointer of its own.
    pub knobs: super::knob::Runtime,
    pointer: Pointer,
    active: bool,
    /// It has moved since the last frame, and whether it had before this one, or its light came or went on it.
    moved: bool,
    relit: bool,
    /// The pointer that is held: where it is and which glass it pressed.
    beam: Option<([f64; 2], Option<Id>)>,
    /// A press on what has no glass of its own lights the glass around it (a dialog, a card).
    pub around: Option<([f64; 2], Id)>,
    pub last: Option<f64>,
    /// The last frame's time, also where all has been still since.
    rested: Option<f64>,
    /// One more frame was asked for during the last one ([`Engine::wake`]).
    woken: bool,
    /// Nothing of the last frame moved: the next one is only asked for because a colour still changes or a timer runs,
    /// which in the original are the browser's affair and not its engine's.
    pub waits: bool,
    /// The time of what the user does, for a component that counts from it (a press that is held): set it before
    /// [`Component::event`], in the seconds of [`Engine::frame`]. Left alone, it is the last frame's.
    pub clock: f64,
    /// `prefers-reduced-motion`.
    pub still: bool,
    /// The page's tempo (`setGlassTempo`), for every component that has none of its own.
    pub tempo: Tempo,
    pub dpr: f64,
    pub window: [f64; 2],
    /// The one field of the page: it leans in towards what arrives.
    pub gather: Gather,
    /// The last toast that arrived anywhere on the page: see [`News`].
    pub news: News,
    /// The boxes that have scrolled since the last frame: see [`Engine::scrolled`].
    pub(crate) scrolls: Vec<(Id, Rect)>,
}

/// One place on the page has news at a time: how many toasts have arrived so far, and the toaster and the place of
/// the last one. Toasters that stand elsewhere with a queue of their own clear themselves (`useOneStand` of glass-toast.tsx).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct News {
    pub count: u64,
    pub of: Id,
    pub place: u8,
}

impl Engine {
    /// The page as a lean of it is begun on ([`Gather::gather_page`]).
    pub fn page(&self, now: f64) -> Page {
        Page {
            now,
            window: self.window,
            dpr: self.dpr,
            still: self.still,
        }
    }

    pub fn pointer(&mut self, at: [f64; 2]) {
        (self.pointer.x, self.pointer.y) = (at[0], at[1]);
        (self.active, self.moved) = (true, true);
        for v in self.views.values_mut() {
            v.pulled.move_to(at);
        }
        if let Some((beam, _)) = &mut self.beam {
            *beam = at;
        }
    }

    /// Where the pointer is.
    pub fn pointing(&self) -> [f64; 2] {
        [self.pointer.x, self.pointer.y]
    }

    /// The pointer is over the page.
    pub fn points(&self) -> bool {
        self.active
    }

    /// A box has scrolled: `who` is any number that stays its own, `window` is where it shows on the page. Glass beside it
    /// that mirrors it takes no picture of its surroundings until it has come to rest, and then a new one (AROUND_REST). To be
    /// said in [`Component::step`], on the frame after the one that scrolled it: that is when a browser tells.
    pub fn scrolled(&mut self, who: Id, window: Rect) {
        self.scrolls.push((who, window));
    }

    /// Its light is another one on this frame: every glass it falls on is drawn again.
    pub fn relit(&self) -> bool {
        self.relit
    }

    /// How much the rim light leans to the pointer.
    pub fn leaning(&self) -> f64 {
        self.pointer.mix
    }

    pub fn pointer_gone(&mut self) {
        (self.active, self.moved) = (false, true);
    }

    /// Whether `at` is inside this glass at its rest.
    pub fn within(&self, id: Id, at: [f64; 2]) -> bool {
        let host = self.views.get(&id).and_then(|v| v.host);
        host.is_some_and(|h| (h.x..h.x + h.w).contains(&at[0]) && (h.y..h.y + h.h).contains(&at[1]))
    }

    pub fn enter(&mut self, id: Id) {
        if let Some((p, _)) = self.popups.get_mut(&id) {
            p.hovered = true;
        }
        if let Some(v) = self
            .views
            .get_mut(&id)
            .filter(|v| v.make.swell && !v.disabled)
        {
            v.layer.hovered = true;
            v.again();
        }
        // A held pointer that comes onto other glass lights that too.
        if let Some((_, over)) = &mut self.beam {
            *over = Some(id);
        }
    }

    pub fn leave(&mut self, id: Id) {
        let popup = self.popups.get_mut(&id);
        let layer = popup.is_some();
        if let Some((p, _)) = popup {
            (p.hovered, p.pressed) = (false, false);
        }
        if let Some(v) = self.views.get_mut(&id) {
            // (Also a glass layer that holds still: its `onLeave` asks for it to be read again whatever it is. The thumb of
            // a slide and the lens of the Tabs are none, and hear nothing of the pointer.)
            if layer || v.own || v.make.swell {
                v.again();
            }
            v.layer.hovered = false;
            v.layer.pressed = false;
            if let Some((_, over)) = &mut self.beam
                && *over == Some(id)
            {
                *over = v.inside;
            }
        }
    }

    /// A press that lands on no glass. (It lights glass that lets the pointer through, see [`View::through`], and what
    /// the held pointer comes onto.)
    pub fn miss(&mut self, at: [f64; 2]) {
        self.pointer(at);
        self.beam = Some((at, None));
    }

    /// A press on `id`. `choice`: the size of the row, when it lands on a choice inside the glass.
    pub fn down(&mut self, id: Id, at: [f64; 2], choice: Option<[f64; 2]>) {
        self.pointer(at);
        self.beam = Some((at, Some(id)));
        let still = self.still;
        let Some(v) = self.views.get_mut(&id) else {
            return;
        };
        let Some(host) = v.host.filter(|_| !v.disabled) else {
            return;
        };
        if let Some((p, _)) = self.popups.get_mut(&id) {
            p.by_key = false;
            let (g, c) = (p.grow(), v.stretch);
            let home = host.middle();
            p.press(
                [at[0] - home[0] - c.x, at[1] - home[1] - c.y],
                [host.w * g * c.sx, host.h * g * c.sy],
            );
        }
        let within = self.popups.values_mut().find(|(_, panel)| *panel == id);
        let choice = match (within, choice) {
            (Some((p, _)), Some(_)) if !p.grows() => {
                p.pick_at(at);
                None
            }
            _ => choice,
        };
        if v.make.swell {
            v.layer.pressed = true;
        }
        if v.dull {
            return;
        }
        if v.pull && !still && choice.is_none() {
            v.pulled.hold(at, v.home(&host), [host.w, host.h]);
            v.layer.held = true;
        }
        // (The bar of a Tab Bar takes its share of a press anywhere on it, whatever lies there.)
        let whole = v.make.swell || v.make.flash > 0.0;
        let choice = choice.filter(|_| !whole && v.choices);
        if whole || choice.is_some() {
            v.strike(Some(at), choice, false, false);
            v.flash.held = true;
        }
    }

    pub fn up(&mut self) {
        // (The light it held is another one now, as if it had moved: `lift`.)
        self.moved |= self.beam.is_some();
        (self.beam, self.around) = (None, None);
        for (p, _) in self.popups.values_mut() {
            p.pressed = false;
        }
        for v in self.views.values_mut() {
            v.layer.pressed = false;
            v.layer.held = false;
            v.pulled.let_go();
            v.flash.held = false;
            v.light.press = false;
        }
    }

    /// For glass that came out of another after the press that made it: it is pressed for the `held`
    /// seconds it missed, and let go.
    pub fn bud(&mut self, id: Id, at: [f64; 2], held: f64) {
        let (Some((p, _)), Some(v)) = (self.popups.get_mut(&id), self.views.get_mut(&id)) else {
            return;
        };
        let (Some(host), Some(m)) = (v.host, v.lens.as_ref()) else {
            return;
        };
        let home = host.middle();
        p.press([at[0] - home[0], at[1] - home[1]], [host.w, host.h]);
        v.light.press_at(at, m);
        for _ in 0..(held * 60.0).round() as usize {
            p.step(1.0 / 60.0, self.still, false);
            v.light.step(1.0 / 60.0, self.still);
        }
        (p.pressed, v.light.press) = (false, false);
    }

    /// The glass swells by itself as under a hover and a press at once, for `hold` seconds (0.16 if not said), and
    /// is lit at its centre as if pressed there once (`pulse` of a GlassLayer).
    /// (Glass that takes no presses does it too: a button that has just finished its action is the one this is for.)
    pub fn pulse(&mut self, id: Id, hold: Option<f64>) {
        if let Some(v) = self.views.get_mut(&id).filter(|v| v.make.swell) {
            v.layer.pulse(hold);
            v.strike(None, None, false, false);
        }
    }

    /// Lights a glass that does something by itself: a button, or anything with `press`, as a press at its centre
    /// does; a surface with the soft light of a choice as large as itself (`light` of the original, `lightGlass`).
    pub fn light(&mut self, id: Id, how: Alight) {
        let Some(v) = self.views.get_mut(&id) else {
            return;
        };
        if v.own {
            v.again();
        }
        let button = v.make.swell;
        if button || how.press {
            v.strike_on(None, None, how.on, how.press && !button, how.brief);
        } else {
            let all = how.on.or(v.host.map(|h| [h.w, h.h]));
            v.strike(None, all, false, how.brief);
        }
    }

    /// Whether a press or its light still shows on this glass.
    pub fn lit(&self, id: Id) -> bool {
        self.views
            .get(&id)
            .is_some_and(|v| v.flash.glow.x > 0.004 || v.light.glow.x > 0.004)
    }

    /// The tempo of a component that asks for `own`.
    pub fn tempo_of(&self, own: Option<Tempo>) -> Tempo {
        own.unwrap_or(self.tempo)
    }

    /// The focus has left: no key holds anything any more.
    pub fn blur(&mut self) {
        for v in self.views.values_mut() {
            (v.flash.key, v.light.key) = (false, false);
        }
    }

    /// Space or Enter on a focused choice inside a surface: it lights up around the choice, whose middle and size
    /// these are, for as long as the key is down.
    pub fn key_on(&mut self, id: Id, middle: [f64; 2], size: [f64; 2], down: bool) {
        let Some(v) = self.views.get_mut(&id) else {
            return;
        };
        if down && v.choices && !v.make.swell && !v.disabled {
            v.strike(Some(middle), Some(size), false, false);
        }
        v.flash.key = down && v.choices && !v.disabled;
    }

    /// Space or Enter on the focused control, down or up. One that only says that it is disabled (`aria-disabled`, as
    /// an action button that is not idle) still has the focus: it is lit, but does not flash.
    pub fn key(&mut self, id: Id, down: bool) {
        let Some(v) = self.views.get_mut(&id) else {
            return;
        };
        if down && !v.light.press && !v.light.key {
            v.light.at = [v.lens.as_ref().map_or(0.0, |m| m.body_x), 0.0];
        }
        v.light.key = down;
        let flashes = down && !v.disabled && !v.dull;
        if flashes && v.make.swell {
            v.strike(None, None, false, false);
        }
        v.flash.key = flashes;
    }

    /// Goes on by one frame, at `now` seconds; true while anything still moves.
    pub fn frame(&mut self, now: f64) -> bool {
        self.frame_with(now, &mut [])
    }

    /// The same, with the components whose glass is in this engine.
    pub fn frame_with(&mut self, now: f64, parts: &mut [&mut dyn Component]) -> bool {
        // (In ms, as the page's clock has them: what waits for a sum of frames is otherwise a last digit short of it.)
        let since = |last: f64| (now * 1000.0 - last * 1000.0) / 1000.0;
        // (Glass that read something new as it was drawn on the last frame asked for this one before that was over: the
        // loop has not stopped in between.)
        let woken = std::mem::take(&mut self.woken);
        let answers = woken || self.views.values().any(|v| v.layer.answers());
        let rested = self.rested.filter(|at| answers && since(*at) <= 1.0 / 30.0);
        let dt = self
            .last
            .or(rested)
            .map_or(1.0 / 60.0, |last| since(last).min(1.0 / 30.0));
        self.rested = Some(now);
        let calm = self.last.replace(now).is_none();
        self.clock = now;
        self.scrolls.clear();
        let still = self.still;
        let target = f64::from(u8::from(self.active && !still));
        let before = self.pointer.mix;
        self.pointer.mix += (target - self.pointer.mix) * (dt * 6.0).min(1.0);
        if (self.pointer.mix - target).abs() < 0.002 {
            self.pointer.mix = target;
        }
        self.relit = std::mem::take(&mut self.moved) || self.pointer.mix != before;
        let mut running = self.pointer.mix != target;
        let mut waiting = false;
        for part in parts.iter_mut() {
            running |= part.step(Tick { now, dt, still }, self);
            waiting |= part.waits();
        }
        running |= self.gather.step(now, self.window);
        let all = self.popups.iter_mut();
        let changed = all.filter_map(|(id, (p, _))| p.rereads().then_some(*id));
        for id in changed.collect::<Vec<_>>() {
            self.reread(id);
        }
        for (id, (p, _)) in &mut self.popups {
            let Some(v) = self.views.get_mut(id) else {
                continue;
            };
            (p.now, p.host, p.held) = (now, v.host, v.pulled.held());
            running |= p.step(dt, still, calm);
            waiting |= p.waits();
            v.pull = p.shut();
            if !v.pull {
                v.pulled.let_go();
            }
        }
        for (id, t) in &mut self.tabs {
            let Some(v) = self.views.get_mut(id) else {
                continue;
            };
            let lit = v.flash.glow.x > 0.004 || v.light.glow.x > 0.004;
            let went = t.step(dt, still, now, lit);
            if went.landed {
                // A surface that lands by itself takes the soft light of a choice (`light`).
                let all = v.host.map(|h| [h.w, h.h]);
                v.strike(None, all, false, true);
            }
            running |= went.moving;
            waiting |= went.waiting;
        }
        for v in self.views.values_mut() {
            let Some(host) = v.host else { continue };
            (v.stirs, v.moves) = (false, false);
            if v.own {
                // (A ResizeObserver says so once the frame that resized it has been laid out.)
                if std::mem::take(&mut v.resized) {
                    v.again();
                }
                let size = v.laid(&host);
                v.resized = v.was.replace(size).is_some_and(|was| was != size);
                // (It asks for one more frame, and is no motion that a picture of the surroundings waits for.)
                waiting |= v.resized;
                v.layer.at(now);
                v.stirs = v.layer.step(&v.make, &host, dt, still, v.visible);
                if std::mem::take(&mut v.layer.poked) {
                    v.again();
                }
                waiting |= v.layer.waits();
            }
            let (stretch, moving) = v.pulled.step(dt, still, v.home(&host), [host.w, host.h]);
            v.stretch = v.stretched.unwrap_or(stretch);
            v.moves = v.stirs | moving;
            v.stirs |= moving | v.light.step(dt, still) | v.flash.step(dt, still);
            running |= v.stirs;
        }
        for v in self.views.values_mut().filter(|v| v.own) {
            let Some(host) = v.host.filter(|_| v.visible) else {
                v.lens = None;
                continue;
            };
            let host = v.measure(&host);
            v.layer.look(&v.make, &host);
            running |= v.layer.turns();
            let drawn = v.stretched.map_or(v.stretch, |_| Stretch::default());
            let mut lens = v.layer.lens(&v.make, &host, drawn);
            if let Some(m) = &mut lens {
                v.settle(m, &host);
                if let Some(s) = v.stretched {
                    m.stretched = [s.sx, s.sy].map(|k| fixed(k, 5));
                }
            }
            v.lens = lens;
        }
        let popups: Vec<Id> = self.popups.keys().copied().collect();
        for id in popups {
            self.remeasure(id);
        }
        for (id, t) in &mut self.tabs {
            if let Some(v) = self.views.get_mut(id) {
                v.lens = t.lens();
            }
        }
        for part in parts.iter_mut() {
            part.shape(self);
        }
        // (Neighbours are handed each other's light before a press on this frame lights a glass: the original finds that
        // out as it draws it.)
        self.cohere();
        for (id, v) in &mut self.views {
            let Some(m) = &v.lens else { continue };
            v.light.home = m.screen;
            if let Some((at, over)) = self.beam
                && (v.through || over == Some(*id))
                && v.light_of.is_none()
                && !v.disabled
                && !v.dull
            {
                running |= v.light.press_at(at, m);
            }
            if let Some((at, over)) = self.around
                && over == *id
            {
                running |= v.light.press_at(at, m);
            }
        }
        if !running {
            self.last = None;
        }
        self.waits = waiting && !running;
        running || waiting || self.woken
    }

    /// Asks for one more frame while one is being worked out, as a host does that has its glass measured again
    /// (`glass-measure`): the loop does not stop in between, so what begins on the next frame goes on from this one.
    pub fn wake(&mut self) {
        self.woken = true;
    }

    /// The glass of a control and its surface is read again.
    fn reread(&mut self, id: Id) {
        let panel = self.popups.get(&id).map(|(_, panel)| *panel);
        for id in [Some(id), panel].into_iter().flatten() {
            if let Some(v) = self.views.get_mut(&id) {
                v.read = v.read.wrapping_add(1);
            }
        }
    }

    /// The shape of a control and its surface now. Called again when their place changes.
    pub fn remeasure(&mut self, id: Id) {
        let Some((p, panel)) = self.popups.get_mut(&id) else {
            return;
        };
        let Some(v) = self.views.get_mut(&id) else {
            return;
        };
        p.host = v.host;
        p.settle(v.stretch, self.window, self.dpr);
        let shape = p.measure(v.stretch);
        if let Some(s) = &shape {
            if !p.left || !self.carries.contains_key(&id) {
                self.carries.insert(id, p.carry(s, self.dpr));
            }
            p.follow(s, self.window, self.dpr);
        }
        let drawn = shape.as_ref().and_then(|s| p.trigger(s, self.dpr));
        v.cut = drawn.as_ref().and_then(|(_, cut)| cut.map(|c| (c, true)));
        v.borne = p.borne(v.stretch);
        v.lens = drawn.map(|(m, _)| m);
        let Some(v) = self.views.get_mut(panel) else {
            return;
        };
        let was = v.host;
        v.host = p.panel.zip(p.host).map(|(panel, host)| Host {
            x: panel.at.x,
            y: panel.at.y,
            w: panel.at.w,
            h: panel.at.h,
            corners: [panel.radius; 4],
            ..host
        });
        // (The lag of `--anchor-height` is a fraction of a px, and the browser lays the canvas on whole ones without it.)
        v.slip = p.slip;
        // The surface's glass is drawn while the surface moves, and not for the light of a press alone: once the surface
        // is there, that stays on it as it was until something has it drawn again. It goes where its host does.
        let read = v.read;
        if let (Some(m), Some(from), Some(to)) = (&mut v.lens, was, v.host)
            && !(p.moves || p.again || v.stirs || self.relit || p.read != read)
        {
            let by = [to.x - from.x, to.y - from.y];
            (m.screen[0], m.screen[1]) = (m.screen[0] + by[0], m.screen[1] + by[1]);
            if let Some((r, _)) = &mut v.cut {
                (r.x, r.y) = (r.x + by[0], r.y + by[1]);
            }
            return;
        }
        p.read = read;
        let drawn = shape.as_ref().and_then(|s| p.panel(s, self.dpr));
        v.cut = drawn.as_ref().and_then(|(_, cut)| cut.map(|c| (c, false)));
        v.light_of = shape.is_some_and(|s| s.together()).then_some(id);
        v.lens = drawn.map(|(m, _)| m);
    }

    /// Buttons near each other run together as two drops do (COHESION).
    pub fn cohere(&mut self) {
        let pool: Vec<(Id, Melt)> = self
            .views
            .iter()
            .filter(|(_, v)| v.make.swell)
            .filter_map(|(id, v)| Some((*id, Melt::of(v)?)))
            .collect();
        let mut nears: Vec<(Id, Vec<Near>, Vec<Id>)> = Vec::new();
        for (i, (id, a)) in pool.iter().enumerate() {
            let mut found: Vec<(f64, usize, f64, f64)> = Vec::new();
            for (j, (_, b)) in pool.iter().enumerate() {
                let soft = cohesion::softness(a.rest.min(b.rest));
                let gap = ((b.x - a.x).abs() - a.hx - b.hx).max((b.y - a.y).abs() - a.hy - b.hy);
                if i == j || gap >= soft || self.parted(*id, pool[j].0) {
                    continue;
                }
                let k = soft * (1.0 - smooth(0.5, 1.0, gap / soft));
                if k > 0.05 {
                    let join = (1.0 - smooth(soft / 4.0, soft / 2.0, gap)) * unit(cohesion::LIGHT);
                    found.push((gap, j, k, join));
                }
            }
            found.sort_by(|p, q| p.0.total_cmp(&q.0));
            let (near, of) = found
                .iter()
                .take(NEAR)
                .map(|&(_, j, k, join)| {
                    let (of, b) = &pool[j];
                    (self.near(a, *id, b, *of, k, join), *of)
                })
                .unzip();
            nears.push((*id, near, of));
        }
        for v in self.views.values_mut() {
            v.near.clear();
            v.near_of.clear();
        }
        for (id, near, of) in nears {
            if let Some(v) = self.views.get_mut(&id) {
                (v.near, v.near_of) = (near, of);
            }
        }
    }

    /// Whether these two can never be one body: one lies inside the other, or they are in different dialogs.
    fn parted(&self, a: Id, b: Id) -> bool {
        let holds = |outer: Id, inner: Id| {
            let up = |id: &Id| self.views.get(id).and_then(|v| v.inside);
            std::iter::successors(up(&inner), up)
                .take(self.views.len())
                .any(|id| id == outer)
        };
        self.views[&a].dialog != self.views[&b].dialog || holds(a, b) || holds(b, a)
    }

    fn near(&self, a: &Melt, ia: Id, b: &Melt, ib: Id, k: f64, join: f64) -> Near {
        let to = 1.0 / a.du;
        let (va, vb) = (&self.views[&ia], &self.views[&ib]);
        let (Some(ma), Some(m)) = (&va.lens, &vb.lens) else {
            return Near::default();
        };
        let r = m.refraction.as_ref();
        let width = if m.border.is_some() {
            m.border_width.max(0.0)
        } else {
            0.0
        };
        let line = m.border.unwrap_or(m.color);
        let [deep, reach, soft] = m.mirror_shape();
        let mine = ma.mirrors();
        let place = |x: f64, y: f64, r: f64| {
            [
                (b.sx + x * b.g - a.sx) * to,
                (b.sy + y * b.g - a.sy) * to,
                r * b.g * to,
            ]
        };
        let glow = m.glow.or_else(|| vb.flash.shown(vb.layer.grow()));
        let glow = glow.map_or([0.0, 0.0, 1.0, 0.0], |g| {
            let [x, y, r] = place(g.x, g.y, g.r);
            [x, y, r, g.amount.max(0.0)]
        });
        let lit = vb.light.shown(m).map_or([0.0, 0.0, 1.0, 0.0], |l| {
            let [x, y, r] = place(l[0], l[1], l[2]);
            [x, y, r, l[3]]
        });
        let mirrors = if mine > 0.0 { m.mirrors() / mine } else { 0.0 };
        Near(
            [
                [(b.x - a.sx) * to, (b.y - a.sy) * to, b.hx * to, b.hy * to],
                [
                    b.r * to,
                    b.fr * to,
                    (k * to).max(1e-3),
                    m.bevel.max(2.0) * b.du * to,
                ],
                with(m.color, r.map_or(0.0, |r| unit(r.frost))),
                with(
                    line,
                    if width > 0.0 {
                        unit(m.border_alpha)
                    } else {
                        0.0
                    },
                ),
                [
                    r.map_or(0.0, |r| r.refract) * b.du * to,
                    f64::from(u8::from(r.is_some())),
                    width * b.g * to,
                    m.aim(self.pointer).0,
                ],
                [
                    m.shadow * m.strength,
                    m.shadow_softness * b.du * to,
                    m.shadow_offset * b.du * to,
                    b.du * to,
                ],
                [deep * b.g * to, reach * b.g * to, soft * b.g * to, mirrors],
                glow,
                lit,
            ],
            [f64::from(u8::from((vb.stack, ib) > (va.stack, ia))), join],
        )
    }

    /// The shader's parameters on this frame.
    pub fn uniforms(&self, id: Id) -> Option<Uniforms> {
        let v = self.views.get(&id)?;
        let m = v.lens.as_ref()?;
        let light = match v.light_of.and_then(|id| self.views.get(&id)) {
            Some(from) => {
                let mut light = from.light;
                for i in 0..2 {
                    light.at[i] += light.home[i] - m.screen[i];
                }
                light
            }
            None => v.light,
        };
        Some(m.uniforms(&Around {
            dpr: self.dpr,
            window: self.window,
            pointer: self.pointer,
            glow: v.flash.shown(v.layer.grow()),
            light: light.shown(m),
            near: &v.near,
        }))
    }
}

impl View {
    /// Lights it once. `at`: where in the window; `None` is its middle.
    pub fn strike(
        &mut self,
        at: Option<[f64; 2]>,
        choice: Option<[f64; 2]>,
        halo: bool,
        brief: bool,
    ) {
        self.strike_on(at, choice, None, halo, brief);
    }

    /// The same, the light measured on something other than the host (`on`, its size).
    fn strike_on(
        &mut self,
        at: Option<[f64; 2]>,
        choice: Option<[f64; 2]>,
        on: Option<[f64; 2]>,
        halo: bool,
        brief: bool,
    ) {
        let share = self.share();
        let Some(host) = self.host else { return };
        let c = self.carried();
        let middle = host.middle();
        let home = [middle[0] + c.x, middle[1] + c.y];
        self.flash.strike(Strike {
            at: at.map_or([0.0; 2], |at| [at[0] - home[0], at[1] - home[1]]),
            shown: [host.w * c.sx, host.h * c.sy],
            on: choice.or(on).unwrap_or([host.w, host.h]),
            choice: choice.is_some(),
            halo,
            brief,
            share,
        });
    }
}

fn with([r, g, b]: [f64; 3], a: f64) -> [f64; 4] {
    [r, g, b, a]
}

/// A button's body on screen, as melting sees it.
struct Melt {
    g: f64,
    sx: f64,
    sy: f64,
    x: f64,
    y: f64,
    hx: f64,
    hy: f64,
    r: f64,
    fr: f64,
    rest: f64,
    du: f64,
}

impl Melt {
    fn of(v: &View) -> Option<Self> {
        let m = v.lens.as_ref()?;
        // (The original measures its scale: the host's box on the screen over its `offsetWidth`.)
        let host = v.host?;
        let g = m.scale * v.laid(&host)[0] / host.w.max(1e-3);
        let g = if g > 0.0 { g } else { 1.0 };
        let radius = m.radius.min(m.hx - 0.5).min(m.hy - 0.5).max(0.0);
        let band = if m.refraction.is_some() {
            m.band * m.unit
        } else {
            0.0
        };
        let most = (m.hx.min(m.hy) - 0.5).max(0.0);
        Some(Self {
            g,
            sx: m.screen[0],
            sy: m.screen[1],
            x: m.screen[0] + m.body_x * g,
            y: m.screen[1],
            hx: m.hx.max(0.5 * m.unit) * g,
            hy: m.hy.max(0.5 * m.unit) * g,
            r: radius * g,
            fr: radius.max(band).min(most) * g,
            rest: super::view::DESIGN_HEIGHT * m.unit * g,
            du: m.unit * g,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letting_go_moves_the_light() {
        let mut engine = Engine::default();
        engine.pointer([5.0; 2]);
        let relit = |engine: &mut Engine, now: f64| {
            engine.frame(now);
            engine.relit()
        };
        // (It leans in first, for as long as that takes.)
        for i in 0..200 {
            relit(&mut engine, f64::from(i) / 60.0);
        }
        assert!(!relit(&mut engine, 4.0));
        engine.miss([5.0; 2]);
        assert!(relit(&mut engine, 4.1) && !relit(&mut engine, 4.2));
        engine.up();
        assert!(relit(&mut engine, 4.3) && !relit(&mut engine, 4.4));
        // (Nothing was held: nothing changes.)
        engine.up();
        assert!(!relit(&mut engine, 4.5));
    }

    #[test]
    fn only_a_glass_layer_is_read_again_when_the_pointer_leaves() {
        let mut engine = Engine::default();
        for (id, own) in [(1, true), (2, false)] {
            let mut view = View::new(Make {
                swell: false,
                ..Make::default()
            });
            view.own = own;
            engine.views.insert(id, view);
            engine.leave(id);
        }
        assert_eq!([1, 2].map(|id| engine.views[&id].read), [1, 0]);
    }
}
