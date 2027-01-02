//! A GPU without a window, and pictures in and out.
#![allow(dead_code)]

use liquid_glass::painter::{Frame, Painter};

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    pub fn new() -> Self {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        pollster::block_on(async {
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    ..Default::default()
                })
                .await
                .expect("a GPU");
            let (device, queue) = adapter
                .request_device(&Default::default())
                .await
                .expect("a device");
            Self { device, queue }
        })
    }

    /// Reads a texture back: four bytes a pixel, row by row.
    pub fn read(&self, from: &wgpu::Texture) -> ([u32; 2], Vec<u8>) {
        let (w, h) = (from.width(), from.height());
        let row = (w * 4).next_multiple_of(256);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            from.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([enc.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |r| r.expect("mapped"));
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("polled");
        let all = buffer.get_mapped_range(..).expect("mapped");
        let out = all
            .chunks(row as usize)
            .flat_map(|r| r[..(w * 4) as usize].to_vec())
            .collect();
        ([w, h], out)
    }

    /// Draws a frame and writes the page as a PNG.
    pub fn shoot(&self, painter: &mut Painter, frame: &Frame<'_>, path: &str) -> bool {
        let again = painter.paint_page(frame);
        let (size, bytes) = self.read(painter.page().expect("a page"));
        save(path, size, &bytes);
        again
    }
}

pub fn save(path: &str, [w, h]: [u32; 2], rgba: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("a file"));
    let mut png = png::Encoder::new(file, w, h);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.set_compression(png::Compression::Fast);
    png.write_header()
        .and_then(|mut w| w.write_image_data(rgba))
        .expect("written");
}

/// A PNG as four bytes a pixel, not premultiplied.
pub fn load(path: &str) -> ([u32; 2], Vec<u8>) {
    decode(&std::fs::read(path).expect(path))
}

pub fn decode(file: &[u8]) -> ([u32; 2], Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(file));
    reader.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = reader.read_info().expect("a PNG");
    let mut out = vec![0; reader.output_buffer_size().expect("its size")];
    let told = reader.next_frame(&mut out).expect("its pixels");
    out.truncate(told.buffer_size());
    let rgba = match told.color_type {
        png::ColorType::Rgba => out,
        _ => out
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
    };
    ([told.width, told.height], rgba)
}
