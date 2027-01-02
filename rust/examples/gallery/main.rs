//! Every component of the kit, in a window to try them in.
//!
//! `cargo run --release --example gallery [-- --light] [--still] [--font FILE] [--sheet NAME] [--picture FILE.png]`
//!
//! The tabs at the top turn to another sheet, as do Page Up and Page Down; F2 changes the theme behind a
//! sweep. `--picture` opens no window: it writes the sheet as a PNG, two seconds after it was opened.

#[path = "../common/gpu.rs"]
mod gpu;
#[path = "../common/letters.rs"]
mod letters;
mod sheets;

use std::sync::Arc;
use std::time::Instant;

use letters::{Letters, icons};
use liquid_glass::components::field::Write;
use liquid_glass::components::sweep::{Call, Numbers, Picture, Place, Side, Sweep};
use liquid_glass::components::tabs::{GlassTabs, TabOption, TabsSize};
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::painter::{Frame, Painter};
use liquid_glass::scene::{Owner, PictureId, Rect, Rgba, Scene, Words, hex};
use liquid_glass::view::Rgb;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as Pressed, NamedKey};
use winit::window::{Window, WindowId};

/// The window, and how much of its top the tabs take.
pub const SIZE: [f64; 2] = [960.0, 640.0];
pub const TOP: f64 = 72.0;

#[derive(Clone)]
struct Options {
    light: bool,
    still: bool,
    font: Option<String>,
    picture: Option<String>,
    sheet: usize,
}

fn main() {
    let mut options = Options {
        light: false,
        still: false,
        font: None,
        picture: None,
        sheet: 0,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--light" => options.light = true,
            "--still" => options.still = true,
            "--font" => options.font = args.next(),
            "--picture" => options.picture = args.next(),
            "--sheet" => {
                let name = args.next().unwrap_or_default();
                let of = |(n, _): &(&str, _)| n.eq_ignore_ascii_case(&name);
                options.sheet = sheets::ALL.iter().position(of).expect("a sheet's name");
            }
            _ => panic!("what is {arg}?"),
        }
    }
    if let Some(path) = options.picture.take() {
        let gpu = gpu::Gpu::new();
        let mut painter = Painter::new(&gpu.device, &gpu.queue);
        let dpr = 2.0;
        let mut book = Book::new(&mut painter, &options, 0.0, SIZE, dpr);
        // Two seconds: what the glass lies on is pictured, and every label has come in.
        for i in 0..240 {
            let now = f64::from(i) / 120.0;
            book.draw(&mut painter, now, SIZE, dpr, |painter, frame| {
                painter.paint_page(frame)
            });
        }
        let (size, rgba) = gpu.read(painter.page().expect("a page"));
        gpu::save(&path, size, &rgba);
        return;
    }
    let events = EventLoop::new().expect("an event loop");
    events.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        options,
        began: Instant::now(),
        shown: None,
        at: [0.0; 2],
        shift: false,
    };
    events.run_app(&mut app).expect("it ran");
}

// ── A sheet ──────────────────────────────────────────────────────────────────

/// What a sheet is made with.
pub struct Kit<'a> {
    pub painter: &'a mut Painter,
    letters: &'a mut Letters,
    pub engine: &'a mut Engine,
    pub light: bool,
    /// The colour of the page under the glass.
    pub page: Rgb,
    pub window: [f64; 2],
    /// Seconds: what the sheet's first frame will be told.
    pub now: f64,
    ids: &'a mut Id,
}

impl Kit<'_> {
    /// A number for a glass that no other has.
    pub fn id(&mut self) -> Id {
        *self.ids += 1;
        *self.ids
    }
    /// `count` of them in a row: the first.
    pub fn ids(&mut self, count: Id) -> Id {
        *self.ids += count;
        *self.ids - count + 1
    }
    /// A line of text, in the regular face or the heavier one.
    pub fn words(&mut self, text: &str, px: f32, bold: bool) -> Words {
        self.letters.words(self.painter, text, px, bold)
    }
    /// The same line a quarter, a half and three quarters of a device px further to the right.
    pub fn steps(&mut self, text: &str, px: f32, bold: bool) -> Vec<Words> {
        [0.25, 0.5, 0.75]
            .map(|from| self.letters.words_from(self.painter, text, px, bold, from))
            .to_vec()
    }
    /// Draws whatever is typed, in the same faces.
    pub fn write(&mut self, px: f32, bold: bool) -> Write {
        self.letters.write(self.painter, px, bold)
    }
    /// An icon of [`icons`] as something that is shown like text, and as a picture.
    pub fn icon(&mut self, says: &str, size: f64, lines: icons::Lines) -> Words {
        self.letters.icon(self.painter, says, size, lines)
    }
    pub fn picture(&mut self, size: f64, lines: icons::Lines) -> PictureId {
        self.letters.drawn(self.painter, size, lines)
    }
}

/// One sheet of the gallery: some components, and what the app around them does.
pub trait Sheet {
    /// The components, in the order they are painted in.
    fn parts(&self) -> Vec<&dyn Component>;
    fn parts_mut(&mut self) -> Vec<&mut dyn Component>;
    /// The one that is open over the rest: it alone takes what the user does, and is painted last.
    fn open(&self) -> Option<usize> {
        None
    }
    /// Whether it is painted over the tabs: something of it covers the whole window.
    fn over(&self) -> bool {
        self.open().is_some()
    }
    /// The app's own part, before every frame: what was chosen, pressed or typed is answered here. True while it waits
    /// for something that time brings.
    fn live(&mut self, _now: f64, _engine: &mut Engine) -> bool {
        false
    }
    /// Flat colours and text for the glass to bend, under everything. The page's own colour and lines are there already.
    fn scenery(&self, _scene: &mut Scene, _ink: Rgba, _window: [f64; 2]) {}
    /// What the user does. Left alone, all of it goes to what is open, else to every component: each knows whether it
    /// is meant.
    fn event(&mut self, event: &Event, engine: &mut Engine) {
        let open = self.open();
        for (i, part) in self.parts_mut().into_iter().enumerate() {
            if open.is_none_or(|o| o == i) || matches!(event, Event::Gone | Event::Up(_)) {
                part.event(event, engine);
            }
        }
    }
    /// Left alone, each component paints itself.
    fn paint(&self, engine: &Engine, scene: &mut Scene) {
        let open = self.open();
        let parts = self.parts();
        let last = open.and_then(|o| parts.get(o));
        let rest = parts.iter().enumerate();
        for (_, part) in rest.filter(|(i, _)| Some(*i) != open) {
            part.paint(engine, scene);
        }
        if let Some(part) = last {
            part.paint(engine, scene);
        }
    }
}

// ── The sheets and the tabs over them ────────────────────────────────────────

struct Book {
    engine: Engine,
    letters: Letters,
    ids: Id,
    tabs: GlassTabs,
    sheet: Box<dyn Sheet>,
    shown: usize,
    light: bool,
    /// What the theme changes behind.
    sweep: Sweep,
}

const fn ground(light: bool) -> Rgba {
    if light {
        hex(0x00fa_fafa, 1.0)
    } else {
        hex(0x0010_1012, 1.0)
    }
}

impl Book {
    fn new(painter: &mut Painter, options: &Options, now: f64, window: [f64; 2], dpr: f64) -> Self {
        let mut letters = Letters::new(options.font.as_deref(), dpr);
        let light = options.light;
        let [r, g, b, _] = ground(light);
        let mut engine = Engine::default();
        (engine.dpr, engine.window, engine.still) = (dpr, window, options.still);
        let named = sheets::ALL.map(|(n, _)| TabOption::new(letters.words(painter, n, 13.0, true)));
        let mut tabs = GlassTabs::new(0, 1, named.to_vec(), Some(options.sheet));
        tabs.size = TabsSize::Medium;
        tabs.page = [r, g, b];
        tabs.dark = Some(!light);
        tabs.at = [(window[0] - tabs.rect().w) / 2.0, 16.0];
        let mut ids = 1;
        let kit = Kit {
            painter,
            letters: &mut letters,
            engine: &mut engine,
            light,
            page: [r, g, b],
            window,
            now,
            ids: &mut ids,
        };
        let sheet = sheets::ALL[options.sheet].1(kit);
        Self {
            engine,
            letters,
            ids,
            tabs,
            sheet,
            shown: options.sheet,
            light,
            sweep: Sweep::default(),
        }
    }

    /// Turns to another sheet. The glass of the one before goes with it; the tabs stay.
    fn turn(&mut self, painter: &mut Painter, to: usize, now: f64) {
        let own = [0, 1];
        self.engine.views.retain(|id, _| own.contains(id));
        self.engine.popups.clear();
        self.engine.carries.clear();
        self.engine.tabs.retain(|id, _| own.contains(id));
        let [r, g, b, _] = ground(self.light);
        let window = self.engine.window;
        let kit = Kit {
            painter,
            letters: &mut self.letters,
            engine: &mut self.engine,
            light: self.light,
            page: [r, g, b],
            window,
            now,
            ids: &mut self.ids,
        };
        self.sheet = sheets::ALL[to].1(kit);
        self.shown = to;
    }

    /// Has a band cross the page from the top, as where the original's own site changes its theme. True: it does, and will ask
    /// for the other theme.
    fn sweeps(&mut self, now: f64) -> bool {
        let tabs = self.tabs.rect();
        let [r, g, b, _] = ground(self.light);
        let call = Call {
            at: tabs.middle(),
            keep: Some(Place {
                at: tabs,
                radius: tabs.h / 2.0,
            }),
            from: Some(Side::Top),
            ground: [r, g, b],
            dark: !self.light,
            ..Call::default()
        };
        let numbers = Numbers::theme(self.light);
        let plays = self.sweep.play(&mut self.engine, now, call, Some(numbers));
        if plays {
            self.sweep.done(now);
        }
        plays || self.sweep.playing()
    }

    fn event(&mut self, event: &Event) {
        self.sweep.event(event, &mut self.engine);
        if self.sheet.open().is_none() {
            self.tabs.event(event, &mut self.engine);
        }
        self.sheet.event(event, &mut self.engine);
    }

    /// One frame. True: the next one is wanted too.
    fn draw(
        &mut self,
        painter: &mut Painter,
        now: f64,
        window: [f64; 2],
        dpr: f64,
        paint: impl FnOnce(&mut Painter, &Frame<'_>) -> bool,
    ) -> bool {
        (self.engine.dpr, self.engine.window) = (dpr, window);
        self.tabs.at[0] = ((window[0] - self.tabs.rect().w) / 2.0).round();
        if let Some(to) = self.tabs.value().filter(|to| *to != self.shown) {
            self.turn(painter, to, now);
        }
        let asks = self.sheet.live(now, &mut self.engine);
        let mut parts = self.sheet.parts_mut();
        parts.extend([&mut self.tabs as &mut dyn Component, &mut self.sweep]);
        let moving = self.engine.frame_with(now, &mut parts);
        let waits = self.tabs.waits() || self.sheet.parts().iter().any(|p| p.waits());
        let mut scene = Scene::default();
        self.scenery(&mut scene, window);
        let over = self.sheet.over();
        if !over {
            self.sheet.paint(&self.engine, &mut scene);
        }
        // (What the page leans in towards is left out of the picture of it that leans.)
        if self.sweep.playing() {
            scene.within(Owner::Skip, |s| self.tabs.paint(&self.engine, s));
        } else {
            self.tabs.paint(&self.engine, &mut scene);
        }
        if over {
            self.sheet.paint(&self.engine, &mut scene);
        }
        self.sweep.paint(&self.engine, &mut scene);
        let frame = Frame {
            scene: &scene,
            engine: &self.engine,
            now,
            moving,
            size: window.map(|v| (v * dpr).round() as u32),
            dpr,
            grid: dpr,
        };
        let again = paint(painter, &frame);
        moving || waits || asks || again
    }

    fn scenery(&self, s: &mut Scene, [w, h]: [f64; 2]) {
        s.fill(Rect::new(0.0, 0.0, w, h), 0.0, ground(self.light));
        let line = if self.light {
            [0.0, 0.0, 0.0, 0.06]
        } else {
            [1.0, 1.0, 1.0, 0.06]
        };
        for i in 0..(w / 32.0).ceil() as u32 {
            s.fill(Rect::new(f64::from(i) * 32.0, 0.0, 1.0, h), 0.0, line);
        }
        for i in 0..(h / 32.0).ceil() as u32 {
            s.fill(Rect::new(0.0, f64::from(i) * 32.0, w, 1.0), 0.0, line);
        }
        let ink = if self.light { 0x0017_1717 } else { 0x00ed_eded };
        self.sheet.scenery(s, hex(ink, 1.0), [w, h]);
    }
}

// ── The window ───────────────────────────────────────────────────────────────

struct Showing {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    painter: Painter,
    book: Book,
    dpr: f64,
}

struct App {
    options: Options,
    began: Instant,
    shown: Option<Showing>,
    at: [f64; 2],
    shift: bool,
}

impl App {
    fn open(&mut self, events: &ActiveEventLoop) -> Showing {
        let window = Window::default_attributes()
            .with_title("Liquid Glass")
            .with_inner_size(winit::dpi::LogicalSize::new(SIZE[0], SIZE[1]));
        let window = Arc::new(events.create_window(window).expect("a window"));
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone()).expect("a surface");
        let (adapter, device, queue) = pollster::block_on(async {
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    compatible_surface: Some(&surface),
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    ..Default::default()
                })
                .await
                .expect("a GPU");
            let (device, queue) = adapter
                .request_device(&Default::default())
                .await
                .expect("a device");
            (adapter, device, queue)
        });
        let size = window.inner_size();
        let config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .expect("the GPU draws to this window");
        surface.configure(&device, &config);
        let mut painter = Painter::new(&device, &queue);
        let dpr = window.scale_factor();
        let inside = [size.width, size.height].map(|v| f64::from(v) / dpr);
        let now = self.began.elapsed().as_secs_f64();
        let book = Book::new(&mut painter, &self.options, now, inside, dpr);
        Showing {
            window,
            surface,
            config,
            device,
            queue,
            painter,
            book,
            dpr,
        }
    }

    fn event(&mut self, event: Event) {
        if let Some(s) = &mut self.shown {
            s.book.event(&event);
            s.window.request_redraw();
        }
    }
}

impl Showing {
    /// Everything anew: another theme, or another scale, for which all the letters are drawn again.
    fn again(&mut self, options: &Options, now: f64) {
        let size = [self.config.width, self.config.height].map(|v| f64::from(v) / self.dpr);
        self.book = Book::new(&mut self.painter, options, now, size, self.dpr);
        self.window.request_redraw();
    }

    /// The other theme, and the sweep it comes behind, if there is one, goes on over it.
    fn other_theme(&mut self, options: &mut Options, now: f64) {
        options.light = !options.light;
        options.sheet = self.book.shown;
        let gather = std::mem::take(&mut self.book.engine.gather);
        let mut sweep = std::mem::take(&mut self.book.sweep);
        self.again(options, now);
        self.book.engine.gather = gather;
        sweep.turned(&mut self.book.engine, now, Picture::Painted);
        self.book.sweep = sweep;
    }

    fn draw(&mut self, now: f64) {
        use wgpu::CurrentSurfaceTexture::{Lost, Outdated, Suboptimal, Success};
        let (texture, again) = match self.surface.get_current_texture() {
            Success(texture) => (texture, false),
            Suboptimal(texture) => (texture, true),
            Outdated | Lost => {
                self.surface.configure(&self.device, &self.config);
                return self.window.request_redraw();
            }
            _ => return,
        };
        let view = texture.texture.create_view(&Default::default());
        let size = [self.config.width, self.config.height].map(|v| f64::from(v) / self.dpr);
        let format = self.config.format;
        let moving = self
            .book
            .draw(&mut self.painter, now, size, self.dpr, |painter, frame| {
                painter.paint(frame, &view, format)
            });
        self.queue.present(texture);
        if again {
            self.surface.configure(&self.device, &self.config);
        }
        if moving || again {
            self.window.request_redraw();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.shown.is_none() {
            self.shown = Some(self.open(events));
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(s) = &mut self.shown else { return };
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::RedrawRequested => {
                let now = self.began.elapsed().as_secs_f64();
                if s.book.sweep.asks() {
                    s.other_theme(&mut self.options, now);
                }
                s.draw(now);
            }
            WindowEvent::Resized(size) => {
                (s.config.width, s.config.height) = (size.width.max(1), size.height.max(1));
                s.surface.configure(&s.device, &s.config);
                s.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                s.dpr = scale_factor;
                s.again(&self.options, self.began.elapsed().as_secs_f64());
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.at = [position.x / s.dpr, position.y / s.dpr];
                self.event(Event::Move(self.at));
            }
            WindowEvent::CursorLeft { .. } => self.event(Event::Gone),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.event(match state {
                ElementState::Pressed => Event::Down(self.at),
                ElementState::Released => Event::Up(self.at),
            }),
            WindowEvent::MouseWheel { delta, .. } => {
                let by = match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        [-f64::from(x) * 100.0, -f64::from(y) * 100.0]
                    }
                    MouseScrollDelta::PixelDelta(p) => [-p.x / s.dpr, -p.y / s.dpr],
                };
                self.event(Event::Wheel(self.at, by));
            }
            WindowEvent::ModifiersChanged(held) => self.shift = held.state().shift_key(),
            WindowEvent::KeyboardInput { event, .. } => {
                let down = event.state == ElementState::Pressed;
                let turn = match event.logical_key {
                    Pressed::Named(NamedKey::F2) => {
                        if down {
                            let now = self.began.elapsed().as_secs_f64();
                            if !s.book.sweeps(now) {
                                s.other_theme(&mut self.options, now);
                            }
                            s.window.request_redraw();
                        }
                        return;
                    }
                    Pressed::Named(NamedKey::PageUp) => s.book.shown.checked_sub(1),
                    Pressed::Named(NamedKey::PageDown) => Some(s.book.shown + 1),
                    _ => None,
                };
                let turn =
                    turn.filter(|to| *to < sheets::ALL.len() && s.book.sheet.open().is_none());
                if let Some(to) = turn {
                    if down {
                        s.book.tabs.set_value(Some(to), false);
                        s.window.request_redraw();
                    }
                } else if let Some(key) = named(&event.logical_key) {
                    self.event(Event::Key {
                        key,
                        down,
                        shift: self.shift,
                    });
                } else if let Some(text) = event.text.filter(|_| down) {
                    self.event(Event::Text(text.to_string()));
                }
            }
            _ => {}
        }
    }
}

fn named(key: &Pressed) -> Option<Key> {
    let Pressed::Named(key) = key else {
        return None;
    };
    Some(match key {
        NamedKey::Enter => Key::Enter,
        NamedKey::Space => Key::Space,
        NamedKey::Escape => Key::Escape,
        NamedKey::Tab => Key::Tab,
        NamedKey::ArrowLeft => Key::Left,
        NamedKey::ArrowRight => Key::Right,
        NamedKey::ArrowUp => Key::Up,
        NamedKey::ArrowDown => Key::Down,
        NamedKey::Home => Key::Home,
        NamedKey::End => Key::End,
        NamedKey::PageUp => Key::PageUp,
        NamedKey::PageDown => Key::PageDown,
        NamedKey::Backspace => Key::Backspace,
        NamedKey::Delete => Key::Delete,
        _ => return None,
    })
}
