//! Frame timings to take on other computers: a few fixed rounds in a full screen
//! window, each also timed off screen, written to a text file. The report names
//! the hardware but not the computer or its user, and is not sent anywhere.
//!
//! This set compares 3D pipes redrawn in full with redrawing only what changes,
//! and followed ones at full and half size.

use mazie_render::{
    Choices, Dimension, Layout, Phase, Screen, Show, Solve, Style, View, request_device,
    surface_config, wgpu,
};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

/// Time for the window to settle at its full size.
const SETTLE_SECONDS: f64 = 2.0;
/// Frames left out at the start of each window run.
const WARM_UP_SECONDS: f64 = 1.0;
/// Most frames, and most seconds, for the timing off screen.
const OFF_SCREEN_FRAMES: usize = 120;
const OFF_SCREEN_SECONDS: f64 = 4.0;
const SEED: u64 = 12;
pub struct Settings {
    /// How long each window run lasts, in place of its own time.
    pub seconds: Option<f64>,
    pub fullscreen: bool,
    /// Where the report goes; the desktop if not given.
    pub out: Option<PathBuf>,
}

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    style: Style,
    dimension: Dimension,
    view: View,
    /// Cell size in points; followed mazes pick their own.
    cell: Option<f32>,
    /// Redraw only what changes.
    keep: bool,
    /// The share of the width and height drawn at.
    share: f32,
    /// Start with the maze being built, in place of the solve.
    build: bool,
    seconds: f64,
}

const WHOLE_SMALL: Case = Case {
    name: "whole maze, small cells, redrawn in full",
    style: Style::Pipes,
    dimension: Dimension::Solid,
    view: View::Whole,
    cell: Some(12.0),
    keep: false,
    share: 1.0,
    build: false,
    seconds: 20.0,
};
const FOLLOWED: Case = Case { name: "followed route, full size", view: View::Follow, cell: None, ..WHOLE_SMALL };

const CASES: [Case; 9] = [
    Case { name: "flat walls, whole maze", style: Style::Walls, dimension: Dimension::Flat, cell: Some(6.0), seconds: 10.0, ..WHOLE_SMALL },
    WHOLE_SMALL,
    Case { name: "whole maze, small cells, only changes redrawn", keep: true, ..WHOLE_SMALL },
    Case { name: "whole maze, large cells, redrawn in full", cell: Some(28.0), seconds: 15.0, ..WHOLE_SMALL },
    Case { name: "whole maze, large cells, only changes redrawn", cell: Some(28.0), keep: true, seconds: 15.0, ..WHOLE_SMALL },
    Case { name: "whole maze, small cells, building and clearing, only changes redrawn", keep: true, build: true, seconds: 30.0, ..WHOLE_SMALL },
    FOLLOWED,
    Case { name: "followed route, half size", share: 0.5, ..FOLLOWED },
    Case { name: "whole maze, small cells, redrawn in full, again", ..WHOLE_SMALL },
];

impl Case {
    fn choices(&self, screen: Screen) -> Choices {
        // As the random picks: pipes are never smaller than 24 pixels.
        let smallest = if self.style == Style::Pipes { 24.0 } else { 4.0 };
        Choices {
            style: Some(self.style),
            cell: self.cell.map(|points| (points * screen.scale).max(smallest).round() as u32),
            palette: Some(0),
            animate_build: Some(self.build),
            solve: Some(if self.view == View::Follow { Solve::Route } else { Solve::Every }),
            view: Some(self.view),
            layout: Some(Layout::Web),
            dimension: Some(self.dimension),
            no_hedges: true,
            ..Default::default()
        }
    }

}

/// The value at this fraction of the way through the sorted values.
fn at(values: &[f64], fraction: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(((sorted.len() as f64 * fraction) as usize).min(sorted.len().saturating_sub(1))).copied().unwrap_or(0.0)
}

/// What a window run showed, from the seconds between its frames.
fn describe_frames(intervals: &[f64], refresh: f64) -> String {
    let total: f64 = intervals.iter().sum();
    if total <= 0.0 {
        return "no frames were shown".into();
    }
    // Frames in each whole second.
    let (mut seconds, mut time, mut frames) = (Vec::new(), 0.0, 0);
    for &interval in intervals {
        time += interval;
        frames += 1;
        if time >= 1.0 {
            seconds.push(frames as f64 / time);
            (time, frames) = (0.0, 0);
        }
    }
    let average = intervals.len() as f64 / total;
    let slowest = seconds.iter().copied().fold(average, f64::min);
    let share = |limit: f64| {
        100.0 * intervals.iter().filter(|&&i| i > limit).count() as f64 / intervals.len() as f64
    };
    format!(
        "{average:.1} frames/s, slowest second {slowest:.1}, late {:.1}%, over 40 ms {:.1}%, longest gap {:.0} ms",
        share(1.5 / refresh),
        share(0.040),
        1000.0 * intervals.iter().copied().fold(0.0, f64::max),
    )
}

/// The first line printed by a command, for describing the hardware.
fn first_line(command: &str, args: &[&str]) -> String {
    Command::new(command)
        .args(args)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8_lossy(&out.stdout).lines().next().map(|l| l.trim().to_string()))
        .unwrap_or_else(|| "unknown".into())
}

struct Running {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    adapter: wgpu::Adapter,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    opened: Instant,
    /// Index into `CASES`.
    case: usize,
    show: Option<Show>,
    setup_ms: f64,
    began: Instant,
    last: Option<Instant>,
    /// Seconds between frames, and the phase each was in.
    intervals: Vec<(Phase, f64)>,
    missed: u32,
}

impl Running {
    fn refresh(&self) -> Option<f64> {
        let millihertz = self.window.current_monitor()?.refresh_rate_millihertz()?;
        Some(millihertz as f64 / 1000.0)
    }

    fn screen(&self) -> Screen {
        Screen {
            width: self.config.width,
            height: self.config.height,
            scale: self.window.scale_factor() as f32,
        }
    }

    fn header(&self) -> String {
        let info = self.adapter.get_info();
        let screen = self.screen();
        format!(
            "Mazie timings {}\nmodel {}\nprocessor {}\ngraphics {} ({:?}, {:?})\nmacOS {}, built for {}\n\
             power: {}\nwindow {}x{}, scale {}, refresh {}, displays {}\n",
            env!("CARGO_PKG_VERSION"),
            first_line("sysctl", &["-n", "hw.model"]),
            first_line("sysctl", &["-n", "machdep.cpu.brand_string"]),
            info.name,
            info.backend,
            info.device_type,
            first_line("sw_vers", &["-productVersion"]),
            std::env::consts::ARCH,
            first_line("pmset", &["-g", "batt"]),
            screen.width,
            screen.height,
            screen.scale,
            self.refresh().map_or("unknown".into(), |hz| format!("{hz:.0} Hz")),
            self.window.available_monitors().count(),
        )
    }

    fn start_case(&mut self) {
        let case = &CASES[self.case];
        let screen = self.screen();
        let started = Instant::now();
        let mut show = Show::new(&self.device, self.config.format, screen, case.choices(screen), SEED);
        show.set_keep(case.keep);
        show.set_scale(case.share);
        if case.build {
            show.skip_to(Phase::Build, 0.5);
        } else {
            show.skip_to(Phase::Solve, 0.05);
        }
        self.setup_ms = started.elapsed().as_secs_f64() * 1e3;
        self.show = Some(show);
        (self.began, self.last, self.missed) = (Instant::now(), None, 0);
        self.intervals.clear();
    }

    /// Show one frame in the window.
    fn frame(&mut self) {
        let Some(show) = self.show.as_mut() else { return };
        let now = Instant::now();
        let since = self.last.map_or(0.0, |last| (now - last).as_secs_f64());
        show.advance(&self.device, since.min(0.1));
        use wgpu::CurrentSurfaceTexture as Next;
        let texture = match self.surface.get_current_texture() {
            Next::Success(t) | Next::Suboptimal(t) => t,
            Next::Outdated | Next::Lost => {
                self.surface.configure(&self.device, &self.config);
                self.missed += 1;
                return;
            }
            _ => {
                self.missed += 1;
                return;
            }
        };
        let target = texture.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        show.draw(&self.queue, &mut encoder, &target, (self.config.width, self.config.height));
        self.queue.submit([encoder.finish()]);
        self.queue.present(texture);
        if self.last.is_some() && self.began.elapsed().as_secs_f64() > WARM_UP_SECONDS {
            self.intervals.push((show.phase(), since));
        }
        self.last = Some(now);
    }

    /// Milliseconds a frame without waiting for the screen: the middle one and
    /// the one 19 in 20 are quicker than.
    fn off_screen(&mut self) -> Result<String, String> {
        let Some(show) = self.show.as_mut() else { return Ok("not run".into()) };
        let size = (self.config.width, self.config.height);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("timings"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let (mut times, started) = (Vec::new(), Instant::now());
        while times.len() < OFF_SCREEN_FRAMES
            && (times.len() < 10 || started.elapsed().as_secs_f64() < OFF_SCREEN_SECONDS)
        {
            let frame = Instant::now();
            show.advance(&self.device, 1.0 / 60.0);
            let mut encoder = self.device.create_command_encoder(&Default::default());
            show.draw(&self.queue, &mut encoder, &view, size);
            self.queue.submit([encoder.finish()]);
            self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
            times.push(frame.elapsed().as_secs_f64() * 1e3);
        }
        Ok(format!("{:.1} ms a frame (19 in 20 under {:.1})", at(&times, 0.5), at(&times, 0.95)))
    }

    /// Report on the case just run.
    fn finish_case(&mut self) -> String {
        let refresh = self.refresh().unwrap_or(60.0);
        let case = CASES[self.case];
        let name = case.name;
        let seconds: Vec<f64> = self.intervals.iter().map(|&(_, s)| s).collect();
        let mut window = describe_frames(&seconds, refresh);
        if self.missed > 0 {
            window.push_str(&format!(", {} frames not shown", self.missed));
        }
        if case.build {
            for phase in Phase::ALL {
                let during: Vec<f64> = self.intervals.iter().filter(|(p, _)| *p == phase).map(|&(_, s)| s).collect();
                if !during.is_empty() {
                    window.push_str(&format!("\n    {}: {}", phase.name(), describe_frames(&during, refresh)));
                }
            }
        }
        let off_screen = self.off_screen().unwrap_or_else(|e| format!("failed: {e}"));
        let Some(show) = self.show.as_ref() else { return String::new() };
        let (recipe, (width, height)) = (show.recipe(), show.size());
        format!(
            "\n{name}\n  cell {} pixels, maze {width}x{height}, drawn at {:.0}%, setup {:.0} ms\n  window: {window}\n  off screen: {off_screen}\n",
            recipe.cell,
            100.0 * case.share,
            self.setup_ms,
        )
    }
}

struct App {
    settings: Settings,
    running: Option<Running>,
    report: String,
    written: bool,
}

impl App {
    fn open(&self, event_loop: &ActiveEventLoop) -> Result<Running, String> {
        let mut attributes = Window::default_attributes()
            .with_title("Mazie timings")
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 800));
        if self.settings.fullscreen {
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = Arc::new(event_loop.create_window(attributes).map_err(|e| e.to_string())?);
        window.set_cursor_visible(false);
        // Neither the screensaver nor display sleep may start while this runs.
        let _ = Command::new("caffeinate").args(["-d", "-i", "-w", &std::process::id().to_string()]).spawn();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(event_loop.owned_display_handle()),
        ));
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let (adapter, device, queue) = request_device(&instance, Some(&surface))?;
        let size = window.inner_size();
        let config = surface_config(&surface, &adapter, size.width, size.height, true)?;
        surface.configure(&device, &config);
        let now = Instant::now();
        Ok(Running {
            window,
            surface,
            adapter,
            config,
            device,
            queue,
            opened: now,
            case: 0,
            show: None,
            setup_ms: 0.0,
            began: now,
            last: None,
            intervals: Vec::new(),
            missed: 0,
        })
    }

    /// Write the report, once, and show where it is.
    fn write(&mut self) {
        if self.written || self.report.is_empty() {
            return;
        }
        self.written = true;
        println!("{}", self.report);
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let model = first_line("sysctl", &["-n", "hw.model"]).replace(',', "-");
        let name = format!("mazie-timings-{model}-{seconds}.txt");
        let desktop = std::env::home_dir().map(|home| home.join("Desktop").join(&name));
        let wanted = self.settings.out.clone().or(desktop);
        let spare = std::env::temp_dir().join(&name);
        let path = wanted.into_iter().chain([spare]).find(|p| std::fs::write(p, &self.report).is_ok());
        match path {
            Some(path) => {
                println!("report written to {}", path.display());
                if self.settings.out.is_none() {
                    let _ = Command::new("open").arg("-R").arg(&path).status();
                }
            }
            None => eprintln!("could not write the report"),
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        match self.open(event_loop) {
            Ok(r) => self.running = Some(r),
            Err(e) => {
                // Why it could not run is worth reporting too.
                self.report = format!("Mazie timings: could not start: {e}\n");
                self.write();
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(r) = self.running.as_mut() else { return };
        match event {
            WindowEvent::CloseRequested => {
                self.report.push_str("\nstopped early\n");
                self.write();
                event_loop.exit();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && event.logical_key == Key::Named(NamedKey::Escape) =>
            {
                self.report.push_str("\nstopped early\n");
                self.write();
                event_loop.exit();
            }
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                (r.config.width, r.config.height) = (size.width, size.height);
                r.surface.configure(&r.device, &r.config);
                if let Some(show) = r.show.as_mut() {
                    show.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => r.frame(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.written {
            return;
        }
        let Some(r) = self.running.as_mut() else { return };
        if self.report.is_empty() {
            if r.opened.elapsed().as_secs_f64() >= SETTLE_SECONDS {
                self.report = r.header();
                r.start_case();
            }
        } else {
            let seconds = self.settings.seconds.unwrap_or(CASES[r.case].seconds);
            if r.began.elapsed().as_secs_f64() >= seconds {
                let part = r.finish_case();
                self.report.push_str(&part);
                r.case += 1;
                if r.case == CASES.len() {
                    self.write();
                    event_loop.exit();
                    return;
                }
                r.start_case();
            }
        }
        r.window.request_redraw();
    }
}

pub fn run(settings: Settings) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App { settings, running: None, report: String::new(), written: false };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_summed_up() {
        // Two seconds at 50 a second, then one at 20.
        let mut intervals = vec![0.02; 100];
        intervals.extend([0.05; 20]);
        let text = describe_frames(&intervals, 60.0);
        assert!(text.starts_with("40.0 frames/s, slowest second 20.0, late 16.7%, over 40 ms 16.7%"), "{text}");
        assert_eq!(describe_frames(&[], 60.0), "no frames were shown");
        assert_eq!(at(&[3.0, 1.0, 2.0], 0.5), 2.0);
    }

    #[test]
    fn cases_give_the_rounds_named() {
        let screen = Screen { width: 1920, height: 1080, scale: 1.0 };
        assert_eq!(CASES[0].choices(screen).cell, Some(6));
        assert_eq!(WHOLE_SMALL.choices(screen).cell, Some(24));
        assert_eq!(CASES[3].choices(screen).cell, Some(28));
        assert_eq!(FOLLOWED.choices(screen).cell, None);
    }
}
