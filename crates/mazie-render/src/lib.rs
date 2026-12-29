//! wgpu drawing and playback. Knows nothing about windows or screensavers.

mod camera;
mod hedge;
mod pace;
mod palette;
mod picture;
mod playback;
mod recipe;
mod report;
mod settings;
mod show;
mod slow;
mod view;

pub use mazie_core::Layout;
pub use palette::{PALETTES, Palette};
pub use playback::Phase;
pub use recipe::{Choices, Dimension, Recipe, Screen, Solve, Style, View, solve_seconds};
pub use report::{At, Report};
pub use settings::{LONGEST, Look, Often, SPEEDS, Settings};
pub use show::Show;
pub use view::Camera;
use view::MazeView;
pub use wgpu;

/// A device that works within the limits of modest hardware (the Pi included),
/// apart from allowing textures as large as the adapter supports.
pub fn request_device(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface>,
) -> Result<(wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    pollster::block_on(async {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: surface,
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .map_err(|e| e.to_string())?;
        Ok((adapter, device, queue))
    })
}

/// A surface set up for direct (non-sRGB) colours.
pub fn surface_config(
    surface: &wgpu::Surface,
    adapter: &wgpu::Adapter,
    width: u32,
    height: u32,
    vsync: bool,
) -> Result<wgpu::SurfaceConfiguration, String> {
    let mut config = surface
        .get_default_config(adapter, width.max(1), height.max(1))
        .ok_or("surface not supported by this adapter")?;
    let formats = surface.get_capabilities(adapter).formats;
    if let Some(f) = formats.iter().find(|f| !f.is_srgb()) {
        config.format = *f;
    }
    config.present_mode =
        if vsync { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync };
    Ok(config)
}
