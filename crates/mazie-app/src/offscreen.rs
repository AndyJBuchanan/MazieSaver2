//! Drawing without a window: timing, and pictures for checking the output.

use mazie_render::{
    Choices, Dimension, Phase, Screen, Show, Solve, Style, View, request_device, wgpu,
};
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

/// Average milliseconds over 300 frames: animation step, upload, draw and wait
/// for the GPU.
fn time_frames(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    show: &mut Show,
    view: &wgpu::TextureView,
    screen: (u32, u32),
) -> Result<f64, String> {
    let frames = 300;
    let started = Instant::now();
    for _ in 0..frames {
        show.advance(device, 1.0 / 60.0);
        let mut encoder = device.create_command_encoder(&Default::default());
        show.draw(queue, &mut encoder, view, screen);
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
    }
    Ok(started.elapsed().as_secs_f64() * 1e3 / frames as f64)
}

/// Time whole frames.
pub fn bench() -> Result<(), String> {
    let (adapter, device, queue) = gpu()?;
    let info = adapter.get_info();
    println!("{} ({:?})", info.name, info.backend);
    let (sw, sh) = (3840, 2160);
    let texture = target(&device, sw, sh);
    let view = texture.create_view(&Default::default());
    let screen = Screen { width: sw, height: sh, scale: 2.0 };
    let styles = Style::ALL.map(|s| (s, 12));
    // Then the largest mazes: tiny cells, down to less than a pixel each.
    for (style, cell) in styles.into_iter().chain([(Style::Walls, 6), (Style::Walls, 2), (Style::Walls, 1)]) {
        let mut times = [0.0; 3];
        let mut size = (0, 0);
        // While solving, while growing a maze from the middle of its build, and
        // while following (a maze of its own, smaller size).
        for (i, time) in times.iter_mut().enumerate() {
            let (building, following) = (i == 1, i == 2);
            let choices = Choices {
                style: Some(style),
                cell: (!following).then_some(cell),
                palette: Some(0),
                animate_build: Some(building),
                solve: (!following).then_some(Solve::Every),
                view: following.then_some(View::Follow),
                layout: None,
                dimension: None,
            };
            let mut show = Show::new(&device, FORMAT, screen, choices, 1);
            if building {
                show.skip_to(Phase::Build, 0.5);
            }
            if following {
                show.skip_to(Phase::Solve, 0.5);
            }
            *time = time_frames(&device, &queue, &mut show, &view, (sw, sh))?;
            if !following {
                size = show.size();
            }
        }
        println!(
            "{} {}x{} at {sw}x{sh}: {:.2} ms per frame while solving, {:.2} while building, \
             {:.2} following",
            style.name(),
            size.0,
            size.1,
            times[0],
            times[1],
            times[2]
        );
    }
    // The same maze followed flat and in 3D, in each style 3D has.
    let styles = [Style::Walls, Style::Lines, Style::Pipes, Style::Caves];
    for (style, dimension) in styles.into_iter().flat_map(|s| Dimension::ALL.map(|d| (s, d))) {
        let choices = Choices {
            style: Some(style),
            palette: Some(0),
            animate_build: Some(false),
            solve: Some(Solve::Route),
            view: Some(View::Follow),
            dimension: Some(dimension),
            ..Default::default()
        };
        let mut show = Show::new(&device, FORMAT, screen, choices, 1);
        show.skip_to(Phase::Solve, 0.5);
        let time = time_frames(&device, &queue, &mut show, &view, (sw, sh))?;
        println!(
            "followed route {} {} at {sw}x{sh}: {time:.2} ms per frame",
            dimension.name(),
            style.name()
        );
    }
    Ok(())
}

/// Save a picture taken part way through a phase of a round.
pub fn shot(path: &str, screen: Screen, choices: Choices, seed: u64, at: (Phase, f64)) -> Result<(), String> {
    let (_, device, queue) = gpu()?;
    let (sw, sh) = (screen.width, screen.height);
    let texture = target(&device, sw, sh);
    let mut show = Show::new(&device, FORMAT, screen, choices, seed);
    show.skip_to(at.0, at.1);
    println!("{}, maze {:?}", show.recipe().describe(), show.size());
    // Rows copied out of a texture are padded to a multiple of 256 bytes.
    let stride = (sw * 4).next_multiple_of(256);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (stride * sh) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    show.draw(&queue, &mut encoder, &texture.create_view(&Default::default()), (sw, sh));
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d { width: sw, height: sh, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map failed"));
    device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
    let padded = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
    let pixels: Vec<u8> =
        padded.chunks(stride as usize).flat_map(|row| &row[..(sw * 4) as usize]).copied().collect();

    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut png = png::Encoder::new(std::io::BufWriter::new(file), sw, sh);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()
        .and_then(|mut w| w.write_image_data(&pixels))
        .map_err(|e| e.to_string())
}
