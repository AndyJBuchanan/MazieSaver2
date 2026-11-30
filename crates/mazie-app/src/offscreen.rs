//! Drawing without a window: timing, and pictures for checking the output.

use mazie_render::{Show, request_device, wgpu};
use std::time::Instant;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn target(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn gpu() -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    request_device(&instance, None)
}

/// Time whole frames (animation step, upload, draw, wait for the GPU).
pub fn bench() -> Result<(), String> {
    let (adapter, device, queue) = gpu()?;
    let info = adapter.get_info();
    println!("{} ({:?})", info.name, info.backend);
    let (sw, sh) = (3840, 2160);
    let texture = target(&device, sw, sh);
    let view = texture.create_view(&Default::default());
    for (w, h) in [(640, 360), (960, 540), (1920, 1080), (2048, 2048)] {
        let mut show = Show::new(&device, FORMAT, w, h, 1);
        let frames = 600;
        let started = Instant::now();
        for _ in 0..frames {
            show.advance(&device, 1.0 / 60.0);
            let mut encoder = device.create_command_encoder(&Default::default());
            show.view.draw(&queue, &mut encoder, &view, (sw, sh));
            queue.submit([encoder.finish()]);
            device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        }
        println!(
            "{w}x{h} maze at {sw}x{sh}: {:.2} ms per frame while solving",
            started.elapsed().as_secs_f64() * 1e3 / frames as f64
        );
    }
    Ok(())
}

/// Save a picture taken part way through a solve.
pub fn shot(path: &str, cell: u32) -> Result<(), String> {
    let (_, device, queue) = gpu()?;
    let (sw, sh) = (1280u32, 768u32);
    let texture = target(&device, sw, sh);
    let mut show = Show::new(&device, FORMAT, (sw / cell) as usize, (sh / cell) as usize, 11);
    show.advance(&device, 11.0);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (sw * sh * 4) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    show.view.draw(&queue, &mut encoder, &texture.create_view(&Default::default()), (sw, sh));
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(sw * 4),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d { width: sw, height: sh, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map failed"));
    device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
    let pixels = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;

    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut png = png::Encoder::new(std::io::BufWriter::new(file), sw, sh);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()
        .and_then(|mut w| w.write_image_data(&pixels))
        .map_err(|e| e.to_string())
}
