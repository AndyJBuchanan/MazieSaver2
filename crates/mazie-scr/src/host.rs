//! The Windows-only part: a window on each monitor (or the preview window),
//! the log, and the settings message. Written without a Windows machine to
//! hand; what the first Windows run shows is in the log.

use crate::args::{Mode, parse};
use crate::dismiss::Dismiss;
use mazie_render::{At, Choices, Report, Screen, Show, request_device, surface_config, wgpu};
use std::io::Write;
use std::num::NonZeroIsize;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle, Win32WindowHandle};
use winit::window::{Window, WindowAttributes, WindowId, WindowLevel};

// ---- the log: %LOCALAPPDATA%\MazieSaver2\saver.log ----

/// "0.1.0 (build 42)"; the build number is given by whatever builds a release.
fn version() -> String {
    format!("{} (build {})", env!("CARGO_PKG_VERSION"), option_env!("MAZIE_BUILD").unwrap_or("unnumbered"))
}

/// The log is started afresh when it passes this size.
const LOG_LIMIT: u64 = 1_000_000;

fn log_path() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("MazieSaver2");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("saver.log"))
}

fn started() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

fn log(text: &str) {
    let Some(path) = log_path() else { return };
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return };
    let _ = writeln!(file, "[+{:8.3}s] {text}", started().elapsed().as_secs_f64());
}

fn start_log() {
    started();
    if let Some(path) = log_path() {
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_LIMIT) {
            let _ = std::fs::remove_file(&path);
        }
    }
    let unix = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    log(&format!(
        "---- mazie-scr {} started, unix time {unix}, arguments {:?}",
        version(),
        std::env::args().skip(1).collect::<Vec<_>>()
    ));
    std::panic::set_hook(Box::new(|info| log(&format!("panic: {info}"))));
}

// ---- Windows calls ----

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn settings() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW};
    let text = wide(&format!("MazieSaver2 {}\n\nThere are no settings yet.", version()));
    let title = wide("Mazie");
    // SAFETY: both strings end in a zero and outlive the call.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION) };
}

/// The size of the preview window, or None if the handle is not a window.
fn preview_size(hwnd: isize) -> Option<(u32, u32)> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: rect is a valid out pointer; a bad handle only makes the call fail.
    let ok = unsafe { GetClientRect(hwnd as _, &mut rect) };
    (ok != 0).then(|| ((rect.right - rect.left).max(1) as u32, (rect.bottom - rect.top).max(1) as u32))
}

fn window_exists(hwnd: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindow;
    // SAFETY: any value may be asked about.
    unsafe { IsWindow(hwnd as _) != 0 }
}

// ---- drawing ----

fn seed(extra: u64) -> u64 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
    nanos ^ extra.wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// Makes what Windows paints in this window before we have drawn black, not
/// white, at whatever size the window passes through.
fn black_background(window: &Window) {
    use windows_sys::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GCLP_HBRBACKGROUND, SetClassLongPtrW};
    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else { return };
    // SAFETY: the handle is our own live window; the stock brush is never freed.
    unsafe {
        let brush = GetStockObject(BLACK_BRUSH);
        SetClassLongPtrW(handle.hwnd.get() as _, GCLP_HBRBACKGROUND, brush as isize);
    }
}

/// Puts the window back on exactly this rectangle, topmost.
fn place(window: &Window, (x, y, width, height): (i32, i32, u32, u32)) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_TOPMOST, SWP_NOACTIVATE, SetWindowPos};
    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else { return };
    // SAFETY: the handle is our own live window.
    unsafe { SetWindowPos(handle.hwnd.get() as _, HWND_TOPMOST, x, y, width as i32, height as i32, SWP_NOACTIVATE) };
}

/// One window with its own maze.
struct Pane {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    show: Show,
    report: Report,
    dismiss: Dismiss,
    last: Instant,
    /// For the log: which monitor.
    label: String,
    /// What the surface last said when asked for a texture, and how many frames
    /// have been asked for, so the log says what each window is doing.
    status: &'static str,
    frames: u64,
    /// A saver window, not the preview: it takes the focus.
    fullscreen: bool,
    /// Where a saver window must be: its monitor's rectangle.
    rect: Option<(i32, i32, u32, u32)>,
}

impl Pane {
    fn new(
        instance: &wgpu::Instance,
        window: Arc<Window>,
        label: String,
        seed: u64,
        fullscreen: bool,
    ) -> Result<Pane, String> {
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let (adapter, device, queue) = request_device(instance, Some(&surface))?;
        let window_rect = window
            .current_monitor()
            .map(|m| (m.position().x, m.position().y, m.size().width, m.size().height));
        let size = window.inner_size();
        let config = surface_config(&surface, &adapter, size.width, size.height, true)?;
        surface.configure(&device, &config);
        let screen = Screen { width: config.width, height: config.height, scale: window.scale_factor() as f32 };
        let show = Show::new(&device, config.format, screen, Choices::default(), seed);
        let info = adapter.get_info();
        log(&format!(
            "{label}: {} ({:?}), window {}x{}, scale {}",
            info.name, info.backend, config.width, config.height, screen.scale
        ));
        let now = Instant::now();
        let mut pane = Pane {
            window,
            surface,
            config,
            device,
            queue,
            show,
            report: Report::default(),
            dismiss: Dismiss::default(),
            last: now,
            label,
            status: "none yet",
            frames: 0,
            fullscreen,
            rect: window_rect.filter(|_| fullscreen),
        };
        // The window was made hidden: draw one real frame, and only then show it.
        pane.draw(0.0);
        log(&format!("{}: first frame presented, showing window", pane.label));
        pane.window.set_visible(true);
        if pane.fullscreen {
            pane.window.focus_window();
        }
        let size = pane.window.inner_size();
        log(&format!("{}: shown, window {}x{}", pane.label, size.width, size.height));
        Ok(pane)
    }

    /// Called on a resize event. The event's size may be stale, so the window
    /// is asked what size it is now; the swapchain is only rebuilt (slow, and
    /// nothing is drawn meanwhile) if that really differs from what it has.
    fn resize(&mut self) {
        let size = self.window.inner_size();
        let outer = self.window.outer_position().map(|p| (p.x, p.y)).unwrap_or_default();
        log(&format!("{}: window is now {}x{} at {},{}", self.label, size.width, size.height, outer.0, outer.1));
        if let Some((x, y, w, h)) = self.rect {
            if (size.width, size.height) != (w, h) || outer != (x, y) {
                log(&format!("{}: not on its monitor, placing it at {w}x{h} at {x},{y}", self.label));
                place(&self.window, (x, y, w, h));
                return;
            }
        }
        let (width, height) = (size.width, size.height);
        if width == 0 || height == 0 || (width, height) == (self.config.width, self.config.height) {
            return;
        }
        (self.config.width, self.config.height) = (width, height);
        self.surface.configure(&self.device, &self.config);
        self.show.resize(width, height);
    }

    fn frame(&mut self) {
        self.frames += 1;
        if self.frames == 1 {
            log(&format!("{}: first frame asked for", self.label));
        }
        let now = Instant::now();
        let seconds = (now - self.last).as_secs_f64();
        self.last = now;
        let shown = self.draw(seconds);
        let recipe = *self.show.recipe();
        let at = At { seed: recipe.seed, phase: self.show.phase().name(), small: self.show.small() };
        let ((width, height), size) = (self.show.size(), (self.config.width, self.config.height));
        self.report.frame(at, seconds, shown, || {
            format!("screen {}x{}, maze {width}x{height}, {}", size.0, size.1, recipe.describe())
        });
        while let Some(line) = self.report.take() {
            log(&format!("{}: {line}", self.label));
        }
    }

    fn draw(&mut self, seconds: f64) -> bool {
        self.show.advance(&self.device, seconds.clamp(0.0, 0.1));
        use wgpu::CurrentSurfaceTexture as Next;
        let acquired = self.surface.get_current_texture();
        let status = match &acquired {
            Next::Success(_) => "success",
            Next::Suboptimal(_) => "suboptimal",
            Next::Outdated => "outdated",
            Next::Lost => "lost",
            _ => "other (not drawn)",
        };
        if status != self.status {
            log(&format!("{}: surface says {status} (frame {})", self.label, self.frames));
            self.status = status;
        }
        let texture = match acquired {
            Next::Success(t) | Next::Suboptimal(t) => t,
            Next::Outdated | Next::Lost => {
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            _ => return false,
        };
        let target = texture.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.show.draw(&self.queue, &mut encoder, &target, (self.config.width, self.config.height));
        self.queue.submit([encoder.finish()]);
        self.queue.present(texture);
        true
    }
}

/// Input in this long after the windows open is ignored, in case the window
/// system sends something that is not the user's.
const GRACE_SECONDS: f64 = 0.5;

struct App {
    mode: Mode,
    instance: Option<wgpu::Instance>,
    panes: Vec<Pane>,
    opened: Option<Instant>,
}

impl App {
    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
            event_loop.owned_display_handle(),
        )));
        let mut windows: Vec<(WindowAttributes, String)> = Vec::new();
        match self.mode {
            Mode::Preview(hwnd) => {
                let (width, height) = preview_size(hwnd).ok_or("the preview handle is not a window")?;
                let parent = NonZeroIsize::new(hwnd).ok_or("the preview handle is zero")?;
                let attributes = Window::default_attributes()
                    .with_title("Mazie preview")
                    .with_visible(false)
                    .with_decorations(false)
                    .with_inner_size(PhysicalSize::new(width, height));
                // SAFETY: Windows gave us the parent, and the preview ends when it goes.
                let attributes = unsafe {
                    attributes.with_parent_window(Some(RawWindowHandle::Win32(Win32WindowHandle::new(parent))))
                };
                windows.push((attributes, format!("preview {width}x{height}")));
            }
            _ => {
                let monitors: Vec<_> = event_loop.available_monitors().collect();
                log(&format!("{} monitor(s)", monitors.len()));
                let base = || {
                    Window::default_attributes()
                        .with_title("Mazie")
                        .with_visible(false)
                        .with_decorations(false)
                        .with_window_level(WindowLevel::AlwaysOnTop)
                };
                if monitors.is_empty() {
                    windows.push((base().with_inner_size(PhysicalSize::new(1920, 1080)), "screen".into()));
                }
                for (i, monitor) in monitors.into_iter().enumerate() {
                    let name = monitor.name().unwrap_or_default();
                    // Made at the monitor's own position and size, not asked to go
                    // fullscreen, so it never passes through a smaller window.
                    let (at, size) = (monitor.position(), monitor.size());
                    windows.push((
                        base()
                            .with_position(PhysicalPosition::new(at.x, at.y))
                            .with_inner_size(PhysicalSize::new(size.width, size.height)),
                        format!("monitor {i} {name}"),
                    ));
                }
            }
        }
        for (i, (attributes, label)) in windows.into_iter().enumerate() {
            let result = event_loop
                .create_window(attributes)
                .map_err(|e| e.to_string())
                .and_then(|window| {
                    black_background(&window);
                    if self.mode == Mode::Screen {
                        window.set_cursor_visible(false);
                    }
                    Pane::new(&instance, Arc::new(window), label.clone(), seed(i as u64), self.mode == Mode::Screen)
                });
            match result {
                Ok(pane) => self.panes.push(pane),
                Err(e) => log(&format!("{label}: could not start: {e}")),
            }
        }
        self.instance = Some(instance);
        self.opened = Some(Instant::now());
        if self.panes.is_empty() { Err("no window could be started".into()) } else { Ok(()) }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.instance.is_some() {
            return;
        }
        if let Err(e) = self.open(event_loop) {
            log(&format!("could not start: {e}"));
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(pane) = self.panes.iter_mut().find(|p| p.window.id() == id) else { return };
        let since_open = self.opened.map_or(0.0, |t| t.elapsed().as_secs_f64());
        let ends_on_input = self.mode == Mode::Screen;
        let live = ends_on_input && since_open >= GRACE_SECONDS;
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, is_synthetic, .. } if ends_on_input && event.state == ElementState::Pressed => {
                let what = format!(
                    "key {:?} (physical {:?}), synthetic {is_synthetic}, repeat {}, {since_open:.3} s after opening",
                    event.logical_key, event.physical_key, event.repeat
                );
                if live && !is_synthetic && !event.repeat {
                    log(&format!("ending: {what}"));
                    event_loop.exit()
                } else {
                    log(&format!("ignored: {what}"));
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } if live => {
                log(&format!("ending: mouse button, {since_open:.3} s after opening"));
                event_loop.exit()
            }
            WindowEvent::CursorMoved { position, .. } if live => {
                if pane.dismiss.moved(position.x, position.y) {
                    log(&format!("ending: mouse moved, {since_open:.3} s after opening"));
                    event_loop.exit()
                }
            }
            WindowEvent::Resized(size) => {
                log(&format!("{}: resize event {}x{}", pane.label, size.width, size.height));
                pane.resize()
            }
            WindowEvent::Occluded(hidden) => log(&format!("{}: occluded {hidden}", pane.label)),
            WindowEvent::Focused(focused) => log(&format!("{}: focused {focused}", pane.label)),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                log(&format!("{}: scale factor {scale_factor}", pane.label))
            }
            // Windows does not reliably send this to every window that asks
            // (winit issue 3648), so every window is drawn from `about_to_wait`.
            WindowEvent::RedrawRequested => {}
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Mode::Preview(hwnd) = self.mode {
            if !window_exists(hwnd) {
                log("ending: the preview window has gone");
                event_loop.exit();
                return;
            }
        }
        for pane in &mut self.panes {
            pane.frame();
        }
    }
}

pub fn main() {
    start_log();
    let mode = match parse(std::env::args().skip(1)) {
        Ok(mode) => mode,
        Err(e) => {
            log(&format!("{e}"));
            return;
        }
    };
    log(&format!("mode {mode:?}"));
    if mode == Mode::Settings {
        settings();
        return;
    }
    let result = EventLoop::new().map_err(|e| e.to_string()).and_then(|event_loop| {
        event_loop.set_control_flow(ControlFlow::Poll);
        let mut app = App { mode, instance: None, panes: Vec::new(), opened: None };
        event_loop.run_app(&mut app).map_err(|e| e.to_string())
    });
    match result {
        Ok(()) => log("ended"),
        Err(e) => log(&format!("event loop failed: {e}")),
    }
}
