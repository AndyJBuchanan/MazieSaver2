//! Development window and benchmark.
//!
//! mazie-app [choices] [--fullscreen] [--novsync] [--seconds N]
//! mazie-app --bench
//! mazie-app --check-keep [choices] [--size WxH] [--scale S] [--seed N]
//!     Compare redrawing only what changes with redrawing everything.
//! mazie-app --timings [--seconds N] [--windowed] [--out FILE]
//!     Fixed rounds for comparing computers, with a report. Also what runs when
//!     the program is named MazieTimings.
//! mazie-app --shot FILE.png [choices] [--size WxH] [--scale S] [--phase NAME]
//!           [--at FRACTION]
//!
//! Choices, otherwise random: --style walls|lines|pipes|neon|caves|hedge (hedge
//! takes none of the other choices, and is only picked at random if none is given),
//! --palette NAME|generated, --cell PIXELS, --build animated|instant,
//! --solve every|route|shown, --view whole|follow, --layout current|web.
//! --dimension 2d|3d (unless given, 3d for pipes and 2d for the rest; giving
//! 3d means walls unless a style is given, followed unless the view is whole or
//! the solve shown).
//! --seed N picks the first maze.
//! --settings TEXT picks as the saver would with those settings, such as
//! "walls=3d+follow+often speed=2" (see settings.rs).
//! --assume-slow draws 3D mazes (pipes only while moving) and hedges at half size, as
//! on a slow machine.
//! --phase start|build|pause|clear|approach|solve|return|trace|hold is where --at
//! applies (solve unless given).

use mazie_core::{Builder, Event, Maze};
use mazie_render::{
    Choices, Dimension, Layout, PALETTES, Phase, Screen, Settings, Show, Solve, Style, View, request_device,
    surface_config, wgpu,
};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

mod offscreen;
mod timings;

struct Options {
    choices: Choices,
    seed: Option<u64>,
    fullscreen: bool,
    vsync: bool,
    seconds: Option<f64>,
    assume_slow: bool,
}

fn seed() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
}

struct Running {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    show: Show,
    started: Instant,
    last: Instant,
    report: Instant,
    frames: u32,
    /// Seed of the maze last announced.
    announced: u64,
}

struct App {
    options: Options,
    running: Option<Running>,
}

impl App {
    fn start(&self, event_loop: &ActiveEventLoop) -> Result<Running, String> {
        let mut attributes = Window::default_attributes()
            .with_title("Mazie")
            .with_inner_size(winit::dpi::LogicalSize::new(1280, 800));
        if self.options.fullscreen {
            attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = Arc::new(event_loop.create_window(attributes).map_err(|e| e.to_string())?);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(event_loop.owned_display_handle()),
        ));
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let (adapter, device, queue) = request_device(&instance, Some(&surface))?;
        let size = window.inner_size();
        let config =
            surface_config(&surface, &adapter, size.width, size.height, self.options.vsync)?;
        surface.configure(&device, &config);
        let screen = Screen {
            width: config.width,
            height: config.height,
            scale: window.scale_factor() as f32,
        };
        let first = self.options.seed.unwrap_or_else(seed);
        let mut show = Show::new(&device, config.format, screen, self.options.choices, first);
        if self.options.assume_slow {
            show.set_slow();
        }
        let info = adapter.get_info();
        println!(
            "{} ({:?}), window {}x{}",
            info.name, info.backend, config.width, config.height
        );
        let now = Instant::now();
        Ok(Running {
            window,
            surface,
            config,
            device,
            queue,
            show,
            started: now,
            last: now,
            report: now,
            frames: 0,
            announced: first.wrapping_sub(1),
        })
    }
}

impl Running {
    fn frame(&mut self) {
        let now = Instant::now();
        self.show.advance(&self.device, (now - self.last).as_secs_f64().min(0.1));
        self.last = now;
        if self.show.recipe().seed != self.announced {
            self.announced = self.show.recipe().seed;
            println!("{}, maze {:?}", self.show.recipe().describe(), self.show.size());
        }

        use wgpu::CurrentSurfaceTexture as Next;
        let texture = match self.surface.get_current_texture() {
            Next::Success(t) | Next::Suboptimal(t) => t,
            Next::Outdated | Next::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let target = texture.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.show.draw(
            &self.queue,
            &mut encoder,
            &target,
            (self.config.width, self.config.height),
        );
        self.queue.submit([encoder.finish()]);
        self.queue.present(texture);

        self.frames += 1;
        let since = (now - self.report).as_secs_f64();
        if since >= 1.0 {
            println!("{:.0} frames/s", self.frames as f64 / since);
            (self.frames, self.report) = (0, now);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        match self.start(event_loop) {
            Ok(r) => self.running = Some(r),
            Err(e) => {
                eprintln!("could not start: {e}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(r) = self.running.as_mut() else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && event.logical_key == Key::Named(NamedKey::Escape) =>
            {
                event_loop.exit()
            }
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                (r.config.width, r.config.height) = (size.width, size.height);
                r.surface.configure(&r.device, &r.config);
                r.show.resize(size.width, size.height);
            }
            WindowEvent::RedrawRequested => r.frame(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(r) = &self.running {
            if self.options.seconds.is_some_and(|s| r.started.elapsed().as_secs_f64() >= s) {
                event_loop.exit();
            }
            r.window.request_redraw();
        }
    }
}

/// Read the forced choices; a name that is not known is an error.
fn choices<'a>(value: &impl Fn(&str) -> Option<&'a String>) -> Result<Choices, String> {
    let style = value("--style")
        .map(|v| {
            Style::ALL.into_iter().find(|s| s.name() == v).ok_or(format!("unknown style {v}"))
        })
        .transpose()?;
    if style == Some(Style::Hedge) {
        const OTHERS: [&str; 7] = ["--palette", "--cell", "--build", "--solve", "--view", "--layout", "--dimension"];
        if let Some(other) = OTHERS.into_iter().find(|o| value(o).is_some()) {
            return Err(format!("--style hedge does not take {other}"));
        }
    }
    let palette = value("--palette")
        .map(|v| match PALETTES.iter().position(|p| p.name == v) {
            Some(i) => Ok(i),
            None if v == "generated" => Ok(PALETTES.len()),
            None => Err(format!("unknown palette {v}")),
        })
        .transpose()?;
    let animate_build = value("--build")
        .map(|v| match v.as_str() {
            "animated" => Ok(true),
            "instant" => Ok(false),
            _ => Err(format!("--build is animated or instant, not {v}")),
        })
        .transpose()?;
    let solve = value("--solve")
        .map(|v| {
            Solve::ALL.into_iter().find(|s| s.name() == v).ok_or(format!("unknown solve {v}"))
        })
        .transpose()?;
    let view = value("--view")
        .map(|v| View::ALL.into_iter().find(|s| s.name() == v).ok_or(format!("unknown view {v}")))
        .transpose()?;
    if view == Some(View::Follow) && solve == Some(Solve::Shown) {
        return Err("--view follow needs --solve every or route".into());
    }
    let layout = value("--layout")
        .map(|v| {
            Layout::ALL.into_iter().find(|l| l.name() == v).ok_or(format!("unknown layout {v}"))
        })
        .transpose()?;
    let cell = value("--cell").and_then(|v| v.parse().ok()).map(|c: u32| c.max(1));
    let dimension = value("--dimension")
        .map(|v| {
            Dimension::ALL
                .into_iter()
                .find(|d| d.name() == v)
                .ok_or(format!("unknown dimension {v}"))
        })
        .transpose()?;
    let settings = value("--settings").map(|v| Settings::parse(v)).unwrap_or_default();
    if let Some(fault) = settings.fault() {
        return Err(fault);
    }
    Ok(Choices { style, cell, palette, animate_build, solve, view, layout, dimension, settings, ..Default::default() })
}

/// Time and describe each layout, averaged over a few seeds.
fn generator_bench() {
    const SEEDS: u64 = 5;
    for (w, h) in [(216, 140), (504, 327), (1000, 1000), (2000, 2000), (3840, 2160)] {
        for layout in Layout::ALL {
            let (mut generate, mut solve, mut stepped) = (0.0, 0.0, 0.0);
            let (mut steps, mut bytes) = (0, 0);
            let (mut stragglers, mut dead_ends, mut route, mut events) = (0, 0, 0, 0);
            for seed in 1..=SEEDS {
                let started = Instant::now();
                let maze = Maze::generate_with(w, h, seed, layout);
                generate += started.elapsed().as_secs_f64() * 1e3;
                let started = Instant::now();
                let mut builder = Builder::new(w, h, seed, layout);
                steps += (&mut builder).count();
                stepped += started.elapsed().as_secs_f64() * 1e3;
                bytes = bytes.max(builder.working_bytes());
                let started = Instant::now();
                let solution = maze.solve_depth_first();
                solve += started.elapsed().as_secs_f64() * 1e3;
                stragglers += maze.stragglers;
                // The entrance and exit openings count as sides, as drawn.
                dead_ends += maze.cells.iter().filter(|c| c.count_ones() == 1).count();
                let path = solution.iter().filter(|e| matches!(e, Event::Path(_))).count();
                route += path;
                events += solution.len() - path;
            }
            let n = SEEDS as f64;
            let cells = n * (w * h) as f64;
            println!(
                "{w}x{h} {:<7}: generate {:.1} ms, solve {:.1} ms, stragglers {:.3}%, \
                 dead ends {:.1}%, route {:.1}%, steps {:.0}, solve shown over {:.0} s",
                layout.name(),
                generate / n,
                solve / n,
                100.0 * stragglers as f64 / cells,
                100.0 * dead_ends as f64 / cells,
                100.0 * route as f64 / cells,
                events as f64 / n,
                mazie_render::solve_seconds((events as u64 / SEEDS) as usize),
            );
            println!(
                "{w}x{h} {:<7}: stepped {:.1} ms in {:.0} steps, up to {:.1} MB",
                layout.name(),
                stepped / n,
                steps as f64 / n,
                bytes as f64 / 1e6,
            );
        }
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    // The copy packaged for other computers is only this, run by double click.
    let packaged = std::env::current_exe()
        .is_ok_and(|path| path.file_stem().is_some_and(|name| name == "MazieTimings"));
    if packaged || flag("--timings") {
        return timings::run(timings::Settings {
            seconds: value("--seconds").and_then(|v| v.parse().ok()),
            fullscreen: !flag("--windowed"),
            out: value("--out").map(Into::into),
        });
    }
    let choices = choices(&value)?;
    let options = Options {
        choices,
        seed: value("--seed").and_then(|v| v.parse().ok()).or(choices.settings.seed),
        fullscreen: flag("--fullscreen"),
        vsync: !flag("--novsync"),
        seconds: value("--seconds").and_then(|v| v.parse().ok()),
        assume_slow: flag("--assume-slow"),
    };

    if flag("--bench") {
        generator_bench();
        return offscreen::bench();
    }
    let (width, height) = value("--size")
        .and_then(|v| v.split_once('x'))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or((1280, 768));
    let scale = value("--scale").and_then(|v| v.parse().ok()).unwrap_or(2.0);
    if flag("--check-keep") {
        let screen = Screen { width, height, scale };
        return offscreen::check_keep(screen, options.choices, options.seed.unwrap_or(11));
    }
    if let Some(path) = value("--shot") {
        let at = value("--at").and_then(|v| v.parse().ok()).unwrap_or(0.55);
        let screen = Screen { width, height, scale };
        let phase = value("--phase")
            .map(|v| Phase::ALL.into_iter().find(|p| p.name() == v).ok_or(format!("unknown phase {v}")))
            .transpose()?
            .unwrap_or(Phase::Solve);
        // Make sure the maze has the phase asked for.
        let mut choices = options.choices;
        if phase < Phase::Solve {
            choices.animate_build.get_or_insert(true);
        }
        if phase == Phase::Trace {
            choices.solve.get_or_insert(Solve::Every);
        }
        if matches!(phase, Phase::Approach | Phase::Return) {
            choices.view.get_or_insert(View::Follow);
        }
        let seed = options.seed.unwrap_or(11);
        return offscreen::shot(path, screen, choices, seed, (phase, at), options.assume_slow);
    }

    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Poll);
    event_loop.run_app(&mut App { options, running: None }).map_err(|e| e.to_string())
}
