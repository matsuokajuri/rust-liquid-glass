//! The components on one page, in a window to try them in.
//!
//! `cargo run --release --example gallery [-- --light] [--still] [--font FILE] [--picture FILE.png]`
//!
//! T changes the theme, Escape closes what is open. `--picture` opens no window: it writes the page as a PNG.

#[path = "common/gpu.rs"]
mod gpu;
#[path = "common/letters.rs"]
mod letters;

use std::sync::Arc;
use std::time::Instant;

use letters::{Letters, icons};
use liquid_glass::components::action_button::{ActionSize, GlassActionButton};
use liquid_glass::components::badge::GlassBadge;
use liquid_glass::components::button::{ButtonSize, Colors, Glass, GlassButton};
use liquid_glass::components::button_group::{Body, GlassButtonGroup, GroupItem, GroupSize, Part};
use liquid_glass::components::menu::GlassMenu;
use liquid_glass::components::opener::Piece;
use liquid_glass::components::rows::Row;
use liquid_glass::components::tab_bar::{GlassTabBar, TabBarItem};
use liquid_glass::components::tabs::{GlassTabs, TabOption, TabsSize};
use liquid_glass::components::{Component, Event, Key};
use liquid_glass::engine::{Engine, Id};
use liquid_glass::painter::{Frame, Painter};
use liquid_glass::scene::{Rect, Rgba, Scene, Words, hex};
use liquid_glass::surface::Surface;
use liquid_glass::swap::Shown;
use liquid_glass::view::Rgb;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as Pressed, NamedKey};
use winit::window::{Window, WindowId};

const SIZE: [f64; 2] = [960.0, 640.0];

struct Options {
    light: bool,
    still: bool,
    font: Option<String>,
    picture: Option<String>,
}

fn main() {
    let mut options = Options {
        light: false,
        still: false,
        font: None,
        picture: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--light" => options.light = true,
            "--still" => options.still = true,
            "--font" => options.font = args.next(),
            "--picture" => options.picture = args.next(),
            _ => panic!("what is {arg}?"),
        }
    }
    if let Some(path) = options.picture.take() {
        let gpu = gpu::Gpu::new();
        let mut painter = Painter::new(&gpu.device, &gpu.queue);
        let dpr = 2.0;
        let mut page = Page::new(&mut painter, &options, dpr);
        // Two seconds: what the glass lies on is pictured, and every label has come in.
        for i in 0..240 {
            page.draw(
                &mut painter,
                f64::from(i) / 120.0,
                SIZE,
                dpr,
                |painter, frame| painter.paint_page(frame),
            );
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

// ── The page ─────────────────────────────────────────────────────────────────

/// Something on the page, and what the page does with it after each frame.
struct Spot {
    what: What,
}

enum What {
    Plain(Box<dyn Component>),
    /// Its action takes a moment, and ends well.
    Action(Box<GlassActionButton>, Option<f64>),
    Menu(Box<GlassMenu>),
}

impl Spot {
    fn part(&mut self) -> &mut dyn Component {
        match &mut self.what {
            What::Plain(c) => c.as_mut(),
            What::Action(c, _) => c.as_mut(),
            What::Menu(c) => c.as_mut(),
        }
    }
    fn seen(&self) -> &dyn Component {
        match &self.what {
            What::Plain(c) => c.as_ref(),
            What::Action(c, _) => c.as_ref(),
            What::Menu(c) => c.as_ref(),
        }
    }
    /// It lies over the rest of the page and has the user's attention.
    fn open(&self) -> bool {
        matches!(&self.what, What::Menu(m) if m.is_open())
    }
}

/// How long the action of the action button takes.
const WORK: f64 = 2.2;

struct Page {
    engine: Engine,
    spots: Vec<Spot>,
    titles: Vec<([f64; 2], Words)>,
    lines: Vec<Words>,
    light: bool,
}

impl Page {
    fn new(painter: &mut Painter, options: &Options, dpr: f64) -> Self {
        let mut type_ = Letters::new(options.font.as_deref(), dpr);
        let light = options.light;
        let page = Self::ground(light);
        let page: Rgb = [page[0], page[1], page[2]];
        let mut engine = Engine::default();
        (engine.dpr, engine.window, engine.still) = (dpr, SIZE, options.still);
        let mut spots = Vec::new();
        let mut put = |what: What| spots.push(Spot { what });
        let mut ids = 0..;
        let mut id = move || -> Id { ids.next().expect("an id") };
        id();

        // Buttons: the three surfaces, a coloured one, one of one icon.
        let mut x = 40.0;
        for (name, surface, colors) in [
            ("Liquid", Some(Surface::Liquid), None),
            ("Frosted", Some(Surface::Frosted), None),
            ("Hybrid", Some(Surface::Hybrid), None),
            (
                "Tinted",
                None,
                Some(Colors::new(hex(0x3b_82_f6, 1.0), [1.0; 4])),
            ),
        ] {
            let label = type_.words(painter, name, 15.0, true);
            let mut b = GlassButton::new(id(), ButtonSize::Large, Shown::Text(label));
            b.at = [x, 64.0];
            b.page = page;
            b.glass = match colors {
                Some(colors) => Glass::tinted(colors),
                None => Glass { surface, ..b.glass },
            };
            x += b.rect().w + 14.0;
            put(What::Plain(Box::new(b)));
        }
        let deploy = type_.words(painter, "Deploy", 15.0, true);
        let mut a = GlassActionButton::new(id(), ActionSize::Large, Shown::Text(deploy));
        a.pending_label = Some(Shown::Text(type_.words(painter, "Deploying…", 15.0, true)));
        a.success_label = Some(Shown::Text(type_.words(painter, "Deployed", 15.0, true)));
        a.reset_after = 1.6;
        a.at = [x + 26.0, 64.0];
        a.page = page;
        put(What::Action(Box::new(a), None));

        // A group of buttons, tabs, and a menu.
        let items = [icons::LEFT, icons::NEXT, icons::PLUS, icons::FIND]
            .map(|i| type_.icon(painter, "icon", 18.0, i))
            .map(|i| Part::Item(Box::new(GroupItem::new([Shown::Piece(i)]))));
        let mut group =
            GlassButtonGroup::new([40.0, 168.0], Body::new(id(), GroupSize::Medium, items));
        group.page = page;
        put(What::Plain(Box::new(group)));
        let options_ = ["Day", "Week", "Month", "Year"]
            .map(|t| TabOption::new(type_.words(painter, t, 13.0, true)))
            .to_vec();
        let mut tabs = GlassTabs::new(id(), id(), options_, Some(1));
        tabs.size = TabsSize::Medium;
        tabs.at = [270.0, 168.0];
        tabs.page = page;
        tabs.dark = Some(!light);
        put(What::Plain(Box::new(tabs)));
        let mut words = |t: &str| type_.words(painter, t, 15.0, false);
        let rows = vec![
            Row::item(words("New board")),
            Row::item(words("Duplicate")),
            Row::check(words("Show grid"), true),
            Row::check(words("Snap to grid"), false),
            Row::sub(
                words("Share"),
                id(),
                vec![
                    Row::item(words("Copy link")),
                    Row::item(words("Send by mail")),
                ],
            ),
            Row::item(words("Delete")),
        ];
        let face = vec![Piece::Text(type_.words(painter, "Board", 15.0, true))];
        let mut menu = GlassMenu::new(id(), id(), [560.0, 164.0], face, rows);
        menu.opener.behind = page;
        menu.dark = !light;
        put(What::Menu(Box::new(menu)));

        // Badges, and the bar of an app.
        for (i, (text, color)) in [
            ("Live", 0xef_44_44),
            ("New in 3.4", 0x32_91_ff),
            ("Beta", 0x22_c5_5e),
        ]
        .into_iter()
        .enumerate()
        {
            let mut b = GlassBadge::new(id(), type_.words(painter, text, 11.0, true));
            b.at = [40.0 + 84.0 * i as f64, 262.0];
            b.fill = hex(color, 1.0);
            b.page = page;
            put(What::Plain(Box::new(b)));
        }
        let tabs_ = [
            ("Home", icons::HOME),
            ("Play", icons::PLAY),
            ("Lists", icons::ROWS),
            ("You", icons::PERSON),
        ]
        .map(|(t, i)| TabBarItem {
            icon: Some(type_.icon(painter, t, 28.0, i)),
            label: type_.words(painter, t, 10.0, true),
            disabled: false,
        })
        .to_vec();
        let mut bar = GlassTabBar::new(id(), id(), tabs_, Some(0));
        bar.at = [308.0, 540.0];
        bar.page = page;
        bar.dark = Some(!light);
        put(What::Plain(Box::new(bar)));

        let titles = [
            ([40.0, 32.0], "Button, Action Button"),
            ([40.0, 138.0], "Button Group, Tabs, Menu"),
            ([40.0, 236.0], "Badge"),
            ([308.0, 510.0], "Tab Bar"),
        ]
        .map(|(at, t)| (at, type_.words(painter, t, 12.0, true)))
        .to_vec();
        let lines = [
            "Glass bends what lies behind it, and lets it through out of focus.",
            "Press a button and hold it: it grows, and light comes in under the pointer.",
            "Pull it away and it follows a little, stretched, and swings back.",
            "Two that lie close melt into one another while one of them is pressed.",
        ]
        .map(|t| type_.words(painter, t, 15.0, false))
        .to_vec();
        Self {
            engine,
            spots,
            titles,
            lines,
            light,
        }
    }

    const fn ground(light: bool) -> Rgba {
        if light {
            hex(0xfa_fa_fa, 1.0)
        } else {
            hex(0x10_10_12, 1.0)
        }
    }

    /// Input goes to what is open, else to everything: each part knows whether it is meant.
    fn event(&mut self, event: &Event) {
        let open = self.spots.iter().position(Spot::open);
        for (i, spot) in self.spots.iter_mut().enumerate() {
            if open.is_none_or(|o| o == i) || matches!(event, Event::Gone | Event::Up(_)) {
                spot.part().event(event, &mut self.engine);
            }
        }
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
        for spot in &mut self.spots {
            if let What::Action(a, ends) = &mut spot.what {
                if a.started() {
                    *ends = Some(now + WORK);
                }
                if ends.is_some_and(|at| at <= now) {
                    *ends = None;
                    a.finish(true, &mut self.engine);
                }
            }
            if let What::Menu(m) = &mut spot.what {
                m.chosen();
            }
        }
        let mut parts: Vec<&mut dyn Component> = self.spots.iter_mut().map(Spot::part).collect();
        let moving = self.engine.frame_with(now, &mut parts);
        let waits = self
            .spots
            .iter()
            .any(|s| s.seen().waits() || matches!(&s.what, What::Action(_, Some(_))));
        let mut scene = Scene::default();
        self.scenery(&mut scene, window);
        // (What is open lies over the rest.)
        for open in [false, true] {
            for spot in self.spots.iter().filter(|s| s.open() == open) {
                spot.seen().paint(&self.engine, &mut scene);
            }
        }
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
        moving || waits || again
    }

    /// Flat colour and text for the glass to bend.
    fn scenery(&self, s: &mut Scene, [w, h]: [f64; 2]) {
        s.fill(Rect::new(0.0, 0.0, w, h), 0.0, Self::ground(self.light));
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
        for (x, y, w, h, color, round) in [
            (88.0, 54.0, 84.0, 84.0, 0x25_63_eb, 42.0),
            (300.0, 88.0, 190.0, 18.0, 0xf5_9e_0b, 9.0),
            (560.0, 44.0, 70.0, 70.0, 0xdc_26_26, 16.0),
            (120.0, 160.0, 60.0, 60.0, 0x16_a3_4a, 12.0),
            (330.0, 190.0, 120.0, 14.0, 0xa8_55_f7, 7.0),
            (640.0, 210.0, 170.0, 170.0, 0x0e_a5_e9, 85.0),
            (350.0, 560.0, 46.0, 46.0, 0x00f9_7316, 23.0),
            (470.0, 552.0, 130.0, 20.0, 0x22_c5_5e, 10.0),
        ] {
            s.fill(Rect::new(x, y, w, h), round, hex(color, 1.0));
        }
        let ink = if self.light {
            hex(0x17_17_17, 1.0)
        } else {
            hex(0xed_ed_ed, 1.0)
        };
        let soft = [ink[0], ink[1], ink[2], 0.6];
        for (at, words) in &self.titles {
            words.paint(*at, soft, s);
        }
        for (i, words) in self.lines.iter().enumerate() {
            words.paint([40.0, 330.0 + 30.0 * i as f64], ink, s);
        }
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
    page: Page,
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
        let page = Page::new(&mut painter, &self.options, dpr);
        Showing {
            window,
            surface,
            config,
            device,
            queue,
            painter,
            page,
            dpr,
        }
    }

    fn event(&mut self, event: Event) {
        if let Some(s) = &mut self.shown {
            s.page.event(&event);
            s.window.request_redraw();
        }
    }
}

impl Showing {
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
            .page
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
            WindowEvent::RedrawRequested => s.draw(self.began.elapsed().as_secs_f64()),
            WindowEvent::Resized(size) => {
                (s.config.width, s.config.height) = (size.width.max(1), size.height.max(1));
                s.surface.configure(&s.device, &s.config);
                s.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                s.dpr = scale_factor;
                s.page = Page::new(&mut s.painter, &self.options, scale_factor);
                s.window.request_redraw();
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
                let open = s.page.spots.iter().any(Spot::open);
                if let Some(key) = named(&event.logical_key) {
                    self.event(Event::Key {
                        key,
                        down,
                        shift: self.shift,
                    });
                } else if down && !open && event.text.as_deref() == Some("t") {
                    self.options.light = !self.options.light;
                    s.page = Page::new(&mut s.painter, &self.options, s.dpr);
                    s.window.request_redraw();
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
