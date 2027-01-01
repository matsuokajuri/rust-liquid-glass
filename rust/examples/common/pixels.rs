//! Holds painted frames against a browser's pictures of the same ones, pixel by pixel.
//!
//! Beside a recording `name.json` lies a folder `name`: `behind.png`, the page without its glass, and a picture for
//! every `shot` in the log. The scene is painted on that page on every frame, as its glass takes pictures of it by the
//! clock, and where there is a shot the two are subtracted.
#![allow(dead_code)]

use liquid_glass::engine::Engine;
use liquid_glass::painter::{Frame, Painter};
use liquid_glass::scene::{Item, PictureId, Rect, Scene};

use crate::gpu::{Gpu, load, save};

/// Pictures that the page is made of besides its glass, by their ids in the scene.
pub type Given = Vec<(PictureId, PictureId)>;

pub struct Shots {
    gpu: Gpu,
    /// Give it the pictures of the words here, where they are not left out.
    pub painter: Painter,
    pub folder: String,
    behind: PictureId,
    size: [u32; 2],
    dpr: f64,
    /// Words and icons are left out on both sides.
    pub bare: bool,
    /// The whole page is held against theirs, not only what is around the glass.
    pub everywhere: bool,
    /// Where else the two are held against each other than around glass, in CSS px: what has none.
    pub around: Vec<Rect>,
    found: Vec<Found>,
    last: Vec<u8>,
}

/// What came out of one picture, around the glass and with [`Shots::everywhere`] over the whole page.
struct Found {
    name: String,
    near: Sum,
    page: Option<Sum>,
}

/// The differences of some pixels' channels, of 255.
#[derive(Clone, Copy, Default)]
struct Sum {
    sum: u64,
    /// The largest.
    most: u8,
    /// How many of the pixels are off by more than 4, and how many there are.
    off: u64,
    count: u64,
}

impl Sum {
    fn add(&mut self, sum: u64, most: u8) {
        self.sum += sum;
        self.most = self.most.max(most);
        self.off += u64::from(most > 4);
        self.count += 1;
    }
    fn mean(&self) -> f64 {
        self.sum as f64 / 3.0 / self.count.max(1) as f64
    }
    fn over(all: impl Iterator<Item = Self>) -> Self {
        all.fold(Self::default(), |a, b| Self {
            sum: a.sum + b.sum,
            most: a.most.max(b.most),
            off: a.off + b.off,
            count: a.count + b.count,
        })
    }
}

impl std::fmt::Display for Sum {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let share = self.off as f64 / self.count.max(1) as f64 * 100.0;
        let (mean, most) = (self.mean(), self.most);
        write!(
            f,
            "mean {mean:.3}, largest {most}, {share:.3} % off by more than 4"
        )
    }
}

impl Shots {
    /// `None` where there are no pictures beside the recording.
    pub fn beside(recording: &str, dpr: f64) -> Option<Self> {
        let folder = recording.strip_suffix(".json")?.to_owned();
        std::fs::metadata(format!("{folder}/behind.png")).ok()?;
        let gpu = Gpu::new();
        let mut painter = Painter::new(&gpu.device, &gpu.queue);
        let (size, rgba) = load(&format!("{folder}/behind.png"));
        let behind = painter.picture(size, &rgba);
        Some(Self {
            gpu,
            painter,
            folder,
            behind,
            size,
            dpr,
            bare: true,
            everywhere: false,
            around: Vec::new(),
            found: Vec::new(),
            last: Vec::new(),
        })
    }

    /// A picture of one colour, for a scene to paint with.
    pub fn plain(&mut self, rgba: [u8; 4]) -> PictureId {
        self.painter.picture([1, 1], &rgba)
    }

    /// Paints a frame at `now` (seconds); with the name of a shot it is held against it.
    pub fn frame(
        &mut self,
        mut scene: Scene,
        engine: &Engine,
        now: f64,
        moving: bool,
        shot: Option<&str>,
    ) {
        if self.bare {
            scene
                .items
                .retain(|i| !matches!(i, Item::Ink(..) | Item::Stroke { .. } | Item::Picture(..)));
        }
        let all = Rect::new(
            0.0,
            0.0,
            f64::from(self.size[0]) / self.dpr,
            f64::from(self.size[1]) / self.dpr,
        );
        scene.items.insert(0, Item::Picture(self.behind, all));
        // (A browser whose dpr is emulated puts its boxes on whole CSS px.)
        let frame = Frame {
            scene: &scene,
            engine,
            now,
            moving,
            size: self.size,
            dpr: self.dpr,
            grid: 1.0,
        };
        self.painter.paint_page(&frame);
        // AROUND=5: what the rim of the glass with this number mirrors, at each shot.
        if let Some(id) = std::env::var("AROUND").ok().and_then(|v| v.parse().ok())
            && let Some(back) = self.painter.around(id)
            && let Some(n) = shot
        {
            let (size, rgba) = self.gpu.read(back);
            save(&format!("{}/around-{id}-{n}", self.folder), size, &rgba);
        }
        // BEHIND=5: what the glass with this number bends, each time it is another picture.
        if let Some(id) = std::env::var("BEHIND").ok().and_then(|v| v.parse().ok())
            && let Some(back) = self.painter.behind(id)
        {
            let (size, rgba) = self.gpu.read(back);
            if rgba != self.last {
                let _ = std::fs::create_dir_all(format!("{}/back", self.folder));
                save(
                    &format!("{}/back/{id}-{:05.0}.png", self.folder, now * 1000.0),
                    size,
                    &rgba,
                );
                self.last = rgba;
            }
        }
        let Some(name) = shot else { return };
        let (size, ours) = self.gpu.read(self.painter.page().expect("a page"));
        let (theirs_size, theirs) = load(&format!("{}/{name}", self.folder));
        assert_eq!(size, theirs_size, "the pictures' sizes");
        let near = self.near(&scene, engine);
        let mut diff = vec![0u8; ours.len()];
        let (mut around, mut page) = (Sum::default(), Sum::default());
        for (i, ((a, b), d)) in ours
            .chunks(4)
            .zip(theirs.chunks(4))
            .zip(diff.chunks_mut(4))
            .enumerate()
        {
            let (x, y) = (i as u32 % size[0], i as u32 / size[0]);
            d[3] = 255;
            let close = near
                .iter()
                .any(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]);
            if !close && !self.everywhere {
                continue;
            }
            let (mut sum, mut most) = (0, 0);
            for c in 0..3 {
                let e = a[c].abs_diff(b[c]);
                d[c] = e.saturating_mul(8);
                sum += u64::from(e);
                most = most.max(e);
            }
            page.add(sum, most);
            if close {
                around.add(sum, most);
            }
        }
        self.found.push(Found {
            name: name.to_owned(),
            near: around,
            page: self.everywhere.then_some(page),
        });
        let stem = name.trim_end_matches(".png");
        let out = format!("{}/ours", self.folder);
        std::fs::create_dir_all(&out).expect("a folder");
        save(&format!("{out}/{stem}.png"), size, &ours);
        save(&format!("{out}/{stem}-diff.png"), size, &diff);
    }

    /// Around the glass, in device px: that is where the two are held against each other.
    fn near(&self, scene: &Scene, engine: &Engine) -> Vec<[u32; 4]> {
        let to = |v: f64, most: u32| ((v * self.dpr).max(0.0) as u32).min(most);
        let [w, h] = self.size;
        let of = |id: &u32| {
            let m = engine.views.get(id)?.lens.as_ref()?;
            let half = [m.width * m.scale / 2.0, m.height * m.scale / 2.0];
            let [x, y] = m.screen;
            Some([
                to(x - half[0], w),
                to(y - half[1], h),
                to(x + half[0], w),
                to(y + half[1], h),
            ])
        };
        let given = self
            .around
            .iter()
            .map(|r| [to(r.x, w), to(r.y, h), to(r.x + r.w, w), to(r.y + r.h, h)]);
        scene
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Glass(id) => of(id),
                Item::Small(s) => {
                    let to = |v: f64, most: u32| ((v * self.dpr).max(0.0) as u32).min(most);
                    let [w, h] = self.size;
                    Some([
                        to(s.at.x, w),
                        to(s.at.y, h),
                        to(s.at.x + s.at.w, w),
                        to(s.at.y + s.at.h, h),
                    ])
                }
                _ => None,
            })
            .chain(given)
            .collect()
    }

    pub fn report(&self) {
        let n = self.found.len();
        let all = Sum::over(self.found.iter().map(|f| f.near));
        println!("{n} pictures, around the glass: {all}");
        if self.found.iter().any(|f| f.page.is_some()) {
            let all = Sum::over(self.found.iter().filter_map(|f| f.page));
            println!("  over the whole page: {all}");
        }
        let mut worst: Vec<_> = self.found.iter().collect();
        worst.sort_by(|a, b| b.near.mean().total_cmp(&a.near.mean()));
        for f in worst.iter().take(5) {
            println!("  {}: {}", f.name, f.near);
        }
        if let Some(f) = self.found.first() {
            println!("  the first, {}: {}", f.name, f.near);
        }
    }
}
