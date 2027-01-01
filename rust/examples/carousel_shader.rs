//! Draws the glass on the ends of a carousel offscreen, from a recorded draw of the original's shader (the same
//! textures and uniforms), to be compared with its pixels: `carousel_shader LIST`, each line of it
//! `OUT UNIFORMS WIDTH HEIGHT PICTURE WIDTH HEIGHT LEVELS bend|soft`. All pixels are RGBA bytes, rows from the top.

use liquid_glass::scene::{Matrix, Own};

fn main() {
    let list = std::env::args().nth(1).expect("the list");
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .expect("an adapter");
    let (gpu, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("a device");
    let texture = |w: u32, h: u32, levels: u32, usage| {
        gpu.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage,
            view_formats: &[],
        })
    };
    use wgpu::TextureUsages as Use;
    for line in std::fs::read_to_string(list).expect("the list").lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| f[i].parse::<u32>().expect("a number");
        let (w, h) = (n(2), n(3));
        let (pw, ph, levels) = (n(5), n(6), n(7));
        let data = std::fs::read(f[4]).expect("the picture");
        let picture = texture(pw, ph, levels, Use::COPY_DST | Use::TEXTURE_BINDING);
        let mut at = 0;
        for level in 0..levels {
            let (lw, lh) = ((pw >> level).max(1), (ph >> level).max(1));
            let len = (lw * lh * 4) as usize;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &picture,
                    mip_level: level,
                    origin: Default::default(),
                    aspect: Default::default(),
                },
                &data[at..at + len],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(lw * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: lw,
                    height: lh,
                    depth_or_array_layers: 1,
                },
            );
            at += len;
        }
        // (The canvas somewhere on a larger page, at odd px: where it stands must not matter.)
        let [x, y] = [37, 21];
        let page = texture(
            w + 64,
            h + 48,
            1,
            Use::RENDER_ATTACHMENT | Use::COPY_SRC | Use::TEXTURE_BINDING | Use::COPY_DST,
        );
        let clear = vec![0; ((w + 64) * (h + 48) * 4) as usize];
        queue.write_texture(
            page.as_image_copy(),
            &clear,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((w + 64) * 4),
                rows_per_image: None,
            },
            page.size(),
        );
        let bytes = std::fs::read(f[1]).expect("the uniforms");
        let ends = liquid_glass::components::carousel::ends_from(
            bytemuck::pod_read_unaligned(&bytes),
            [f64::from(w), f64::from(h)],
            f[8] == "soft",
        );
        let mut pass = gpu.create_command_encoder(&Default::default());
        let px = f64::from(f32::from_le_bytes(
            bytes[32..36].try_into().expect("the ratio"),
        ));
        let view = page.create_view(&Default::default());
        let matrix = Matrix([px, 0.0, 0.0, px, f64::from(x), f64::from(y)]);
        ends.draw(
            &gpu,
            &queue,
            &mut pass,
            &view,
            &view,
            matrix,
            [w + 64, h + 48],
            &[picture.create_view(&Default::default())],
        );
        let row = ((w + 64) * 4).next_multiple_of(256);
        let buffer = gpu.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * (h + 48)),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        pass.copy_texture_to_buffer(
            page.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            page.size(),
        );
        queue.submit([pass.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("mapped"));
        gpu.poll(wgpu::PollType::wait_indefinitely())
            .expect("drawn");
        let all = buffer.slice(..).get_mapped_range().expect("mapped");
        let out: Vec<u8> = all
            .chunks(row as usize)
            .skip(y as usize)
            .take(h as usize)
            .flat_map(|l| l[x as usize * 4..(x + w) as usize * 4].to_vec())
            .collect();
        std::fs::write(f[0], out).expect("written");
    }
}
