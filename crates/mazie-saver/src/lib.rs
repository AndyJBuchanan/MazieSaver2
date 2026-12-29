//! C interface for the macOS screensaver host. See hosts/macos/mazie.h.

#![cfg(target_os = "macos")]

use mazie_render::{At, Choices, Report, Screen, Settings, Show, Solve, Style, View, request_device, surface_config, wgpu};
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

pub struct Saver {
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    show: Show,
    report: Report,
    /// The line last handed to the host.
    line: CString,
}

/// For testing, on a full screen. With the `tour` feature the first rounds are pipes
/// seen whole, followed, then whole again; with `hedge`, the first is a hedge maze.
fn opening(screen: Screen) -> Vec<Choices> {
    if screen.width < 1000 {
        return Vec::new();
    }
    if cfg!(feature = "hedge") {
        return vec![Choices { style: Some(Style::Hedge), ..Default::default() }];
    }
    if !cfg!(feature = "tour") {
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
    unsafe fn new(layer: *mut c_void, width: u32, height: u32, scale: f32, seed: u64, settings: Settings, copy: (u64, u64)) -> Result<Saver, String> {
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
        let choices = Choices { settings, ..Default::default() };
        let seed = settings.seed.unwrap_or(seed);
        let show = Show::with_opening(&device, config.format, screen, &opening(screen), choices, seed, Some(copy));
        Ok(Saver { instance, surface, config, device, queue, show, report: Report::default(), line: CString::default() })
    }

    fn frame(&mut self, seconds: f64) -> bool {
        let shown = self.draw(seconds);
        let recipe = *self.show.recipe();
        let at = At {
            seed: recipe.seed,
            phase: self.show.phase().name(),
            eased: self.show.eased(),
        };
        let ((width, height), size) = (self.show.size(), (self.config.width, self.config.height));
        self.report.frame(at, seconds, shown, || {
            format!("screen {}x{}, maze {width}x{height}, {}", size.0, size.1, recipe.describe())
        });
        shown
    }

    /// Start afresh on the graphics chip, which gives back what a hedge round needed.
    /// Takes about a tenth of a second, while the screen is dark between rounds.
    fn renew(&mut self) {
        // Failing that, the old one still works.
        let Ok((_, device, queue)) = request_device(&self.instance, Some(&self.surface)) else { return };
        self.surface.configure(&device, &self.config);
        self.show.renew(&device);
        (self.device, self.queue) = (device, queue);
    }

    fn draw(&mut self, seconds: f64) -> bool {
        self.show.advance(&self.device, seconds.clamp(0.0, 0.1));
        if self.show.spent() {
            self.renew();
        }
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

/// # Safety
/// `text` must be null or end in a zero.
unsafe fn read_settings(text: *const c_char) -> Settings {
    if text.is_null() {
        return Settings::default();
    }
    Settings::parse(&unsafe { CStr::from_ptr(text) }.to_string_lossy())
}

/// Keep some text for the host, until the next call on this thread.
fn lend(text: String) -> *const c_char {
    thread_local!(static LENT: RefCell<CString> = RefCell::default());
    LENT.with(|lent| {
        *lent.borrow_mut() = CString::new(text).unwrap_or_default();
        lent.borrow().as_ptr()
    })
}

/// The settings in full, with the default for any part `text` leaves out. The text
/// lasts until the next call to this or `mazie_settings_fault` on the same thread.
///
/// # Safety
/// `text` must be null or end in a zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mazie_settings(text: *const c_char) -> *const c_char {
    lend(unsafe { read_settings(text) }.text())
}

/// What is wrong with these settings, in words for the user, or null. Lasts as long.
///
/// # Safety
/// `text` must be null or end in a zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mazie_settings_fault(text: *const c_char) -> *const c_char {
    unsafe { read_settings(text) }.fault().map_or(std::ptr::null(), lend)
}

/// `scale` is pixels per point; cell sizes follow it. `seed` is for the first maze,
/// unless the settings give one. `screen` says which one it is for, and `copy` which
/// this is of the copies in this process: older ones, with lower numbers, leave the
/// hedge mazes to the newest. Returns null on failure.
///
/// # Safety
/// `layer` must be a CAMetalLayer that outlives the returned value, and `settings`
/// null or end in a zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mazie_new(
    layer: *mut c_void,
    width: u32,
    height: u32,
    scale: f32,
    seed: u64,
    settings: *const c_char,
    screen: u32,
    copy: u32,
) -> *mut Saver {
    // A panic must never unwind into the screensaver host.
    let made = catch_unwind(|| unsafe { Saver::new(layer, width, height, scale, seed, read_settings(settings), (screen as u64, copy as u64)) });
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
