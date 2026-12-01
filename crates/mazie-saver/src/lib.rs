//! C interface for the macOS screensaver host. See hosts/macos/mazie.h.

#![cfg(target_os = "macos")]

mod report;

use mazie_render::{Choices, Screen, Show, Solve, Style, View, request_device, surface_config, wgpu};
use report::{At, Report};
use std::ffi::{CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

pub struct Saver {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    show: Show,
    report: Report,
    /// The line last handed to the host.
    line: CString,
}

/// With the `tour` feature, for testing: on a full screen, the first rounds are
/// pipes seen whole, followed, then whole again.
fn opening(screen: Screen) -> Vec<Choices> {
    if !cfg!(feature = "tour") || screen.width < 1000 {
        return Vec::new();
    }
    let pipes = |view, solve| Choices {
        style: Some(Style::Pipes),
        view: Some(view),
        solve: Some(solve),
        animate_build: Some(true),
        ..Default::default()
    };
    vec![pipes(View::Whole, Solve::Every), pipes(View::Follow, Solve::Route), pipes(View::Whole, Solve::Route)]
}

impl Saver {
    unsafe fn new(layer: *mut c_void, width: u32, height: u32, scale: f32, seed: u64) -> Result<Saver, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        // SAFETY: the caller keeps the layer alive until mazie_free.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))
        }
        .map_err(|e| e.to_string())?;
        let (adapter, device, queue) = request_device(&instance, Some(&surface))?;
        let config = surface_config(&surface, &adapter, width, height, true)?;
        surface.configure(&device, &config);
        let screen = Screen { width: config.width, height: config.height, scale: scale.max(0.5) };
        let show = Show::with_opening(&device, config.format, screen, &opening(screen), Choices::default(), seed);
        Ok(Saver { surface, config, device, queue, show, report: Report::default(), line: CString::default() })
    }

    fn frame(&mut self, seconds: f64) -> bool {
        let shown = self.draw(seconds);
        let recipe = *self.show.recipe();
        let at = At {
            seed: recipe.seed,
            phase: self.show.phase().name(),
            small: self.show.small(),
        };
        let ((width, height), size) = (self.show.size(), (self.config.width, self.config.height));
        self.report.frame(at, seconds, shown, || {
            format!("screen {}x{}, maze {width}x{height}, {}", size.0, size.1, recipe.describe())
        });
        shown
    }

    fn draw(&mut self, seconds: f64) -> bool {
        self.show.advance(&self.device, seconds.clamp(0.0, 0.1));
        use wgpu::CurrentSurfaceTexture as Next;
        let texture = match self.surface.get_current_texture() {
            Next::Success(t) | Next::Suboptimal(t) => t,
            Next::Outdated | Next::Lost => {
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            _ => return false,
        };
        let target = texture.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let screen = (self.config.width, self.config.height);
        self.show.draw(&self.queue, &mut encoder, &target, screen);
        self.queue.submit([encoder.finish()]);
        self.queue.present(texture);
        true
    }
}

/// `scale` is pixels per point; cell sizes follow it. Returns null on failure.
///
/// # Safety
/// `layer` must be a CAMetalLayer that outlives the returned value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mazie_new(layer: *mut c_void, width: u32, height: u32, scale: f32, seed: u64) -> *mut Saver {
    // A panic must never unwind into the screensaver host.
    let made = catch_unwind(|| unsafe { Saver::new(layer, width, height, scale, seed) });
    match made {
        Ok(Ok(saver)) => Box::into_raw(Box::new(saver)),
        Ok(Err(e)) => {
            eprintln!("mazie: {e}");
            std::ptr::null_mut()
        }
        Err(_) => std::ptr::null_mut(),
    }
}

/// Returns true if a frame reached the screen.
///
/// # Safety
/// `saver` must be null or a live pointer from `mazie_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mazie_frame(saver: *mut Saver, seconds: f64) -> bool {
    let Some(saver) = (unsafe { saver.as_mut() }) else { return false };
    catch_unwind(AssertUnwindSafe(|| saver.frame(seconds))).unwrap_or(false)
}

/// The next line about how well it is keeping up, or null. The text lasts until
/// the next call.
///
/// # Safety
/// `saver` must be null or a live pointer from `mazie_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mazie_report(saver: *mut Saver) -> *const c_char {
    let Some(saver) = (unsafe { saver.as_mut() }) else { return std::ptr::null() };
    let Some(line) = saver.report.take() else { return std::ptr::null() };
    saver.line = CString::new(line).unwrap_or_default();
    saver.line.as_ptr()
}

/// # Safety
/// `saver` must be null or a live pointer from `mazie_new`, not used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mazie_free(saver: *mut Saver) {
    if !saver.is_null() {
        let saver = unsafe { Box::from_raw(saver) };
        let _ = catch_unwind(AssertUnwindSafe(|| drop(saver)));
    }
}
