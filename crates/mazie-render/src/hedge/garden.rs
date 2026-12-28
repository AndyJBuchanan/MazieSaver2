//! Draws the hedges as triangles, with a depth buffer, four samples a pixel and
//! a shadow picture made once.

use super::{Pose, leaves, plants::{self, Hedges, V3, cross, dot, unit}};
use crate::view::{Copier, Picture, pass};
use mazie_core::{BOTTOM, LEFT, Maze, RIGHT, TOP};
use wgpu::util::DeviceExt;

const SHADER: &str = include_str!("hedge.wgsl");

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The shadow picture's: half the memory.
const SHADE_DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth16Unorm;
const SAMPLES: u32 = 4;
const SHADE_SIZE: u32 = 4096;
/// Beyond this many cells, the simpler shapes. The shader has blended the near ones
/// into them by then, so that the change does not show.
const SIMPLER: f32 = 1.35;
/// The shadows are drawn in this many goes, as one holding every plant takes
/// hundreds of megabytes.
const GOES: usize = 40;
/// Texels of the ground's picture along each cell.
const PER_CELL: usize = 32;
const UNIFORM_FLOATS: usize = 36;
/// Eyes lower than this do not see over hedges.
const LOW: f32 = 0.8;

/// A shape's corners and triangles, ready to send.
type Mesh = (Vec<u8>, Vec<u32>);

struct Part {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

/// Plants of one kind over one cell of the maze, in the order they thin out.
struct Clump {
    /// The cell it is over.
    cell: (isize, isize),
    shapes: [usize; 3],
    first: u32,
    count: u32,
    middle: V3,
    near: f32,
}

/// Everything worked out for a garden before the graphics chip is needed, so that
/// it can be done away from the render thread.
pub(crate) struct Stock {
    hedge: Mesh,
    shapes: Vec<Mesh>,
    plants: Vec<u8>,
    clumps: Vec<Clump>,
    /// How near the hedge is over the ground, and how open to the sky.
    ground: Vec<u8>,
    /// The leaf, gravel and grass pictures, each with its smaller copies.
    pictures: Vec<Vec<Vec<u8>>>,
    maze: (usize, usize),
    cells: Vec<u8>,
}

pub(crate) struct Garden {
    device: wgpu::Device,
    format: wgpu::TextureFormat,
    sky: wgpu::RenderPipeline,
    ground: wgpu::RenderPipeline,
    body: wgpu::RenderPipeline,
    plant: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    hedge: Part,
    shapes: Vec<Part>,
    plants: wgpu::Buffer,
    clumps: Vec<Clump>,
    maze: (usize, usize),
    cells: Vec<u8>,
    /// The size drawn at, with the samples' colours and depths.
    samples: Option<((u32, u32), wgpu::TextureView, wgpu::TextureView)>,
    /// Used when drawn smaller than the screen or not every frame.
    copier: Option<Copier>,
    picture: Option<Picture>,
}

/// Hand memory freed by the making back to the system, which otherwise keeps it by.
fn give_back() {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
        }
        // SAFETY: a null zone means all of them, and a goal of 0 as much as can be.
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    }
}

fn bytes<const N: usize>(rows: &[[f32; N]]) -> Vec<u8> {
    rows.iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
}

fn part(device: &wgpu::Device, (vertices, indices): &Mesh) -> Part {
    let make = |contents: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents, usage });
    Part {
        vertices: make(vertices, wgpu::BufferUsages::VERTEX),
        indices: make(&indices.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<_>>(), wgpu::BufferUsages::INDEX),
        count: indices.len() as u32,
    }
}

/// Laid out as `View` in the shader.
fn uniforms(at: Pose, size: (u32, u32), maze: (usize, usize), time: f64) -> [f32; UNIFORM_FLOATS] {
    let [x, y, z, heading, pitch, view] = at.map(|v| v as f32);
    let (hs, hc) = heading.to_radians().sin_cos();
    let (ps, pc) = pitch.to_radians().sin_cos();
    let focal = size.1 as f32 * 0.5 / (view.to_radians() * 0.5).tan();
    // Afternoon sun from the south-west.
    let (sun_s, sun_c) = 238f32.to_radians().sin_cos();
    let (up_s, up_c) = 48f32.to_radians().sin_cos();
    let sun = [sun_s * up_c, -sun_c * up_c, up_s];
    let right = unit(cross([0.0, 0.0, 1.0], sun));
    let up = cross(sun, right);
    let (w, h) = (maze.0 as f32, maze.1 as f32);
    [
        x, y, z, focal,
        hc, hs, 0.0, size.0 as f32,
        -hs * ps, hc * ps, pc, size.1 as f32,
        hs * pc, -hc * pc, ps, 0.0,
        sun[0], sun[1], sun[2], 0.0,
        right[0], right[1], right[2], w.hypot(h) * 0.5 + 0.9,
        up[0], up[1], up[2], time as f32,
        w * 0.5, h * 0.5, 0.4, 0.0,
        w, h, 0.0, 0.0,
    ]
}

/// Cells that a level line from the eye reaches, and those behind the hedges it
/// stops at, whose shoots may show over the top. Counts cells just outside the
/// maze too, as `place` does.
fn sights(maze: (usize, usize), cells: &[u8], eye: V3) -> Vec<bool> {
    let (w, h) = (maze.0 as isize, maze.1 as isize);
    let mut seen = vec![false; ((w + 2) * (h + 2)) as usize];
    let inside = |x: isize, y: isize| x >= 0 && y >= 0 && x < w && y < h;
    const LINES: usize = 1440;
    for i in 0..LINES {
        let (dy, dx) = (i as f32 / LINES as f32 * std::f32::consts::TAU).sin_cos();
        let (mut x, mut y) = (eye[0].floor() as isize, eye[1].floor() as isize);
        let step = (dx.signum() as isize, dy.signum() as isize);
        let next = |v: f32, d: f32| if d > 0.0 { (v.floor() + 1.0 - v) / d } else { (v.floor() - v) / d };
        let (mut to_x, mut to_y) = (next(eye[0], dx), next(eye[1], dy));
        for _ in 0..(w + h) * 2 {
            if x >= -1 && y >= -1 && x <= w && y <= h { seen[place(maze, (x, y))] = true; }
            let (from, along) = ((x, y), to_x < to_y);
            if along { x += step.0; to_x += 1.0 / dx.abs(); } else { y += step.1; to_y += 1.0 / dy.abs(); }
            let way = match (along, step) { (true, (1, _)) => RIGHT, (true, _) => LEFT, (_, (_, 1)) => BOTTOM, _ => TOP };
            let back = match way { RIGHT => LEFT, LEFT => RIGHT, TOP => BOTTOM, _ => TOP };
            let open = |c: (isize, isize), side: u8| cells[(c.1 * w + c.0) as usize] & side != 0;
            let blocked = if inside(from.0, from.1) { !open(from, way) } else { inside(x, y) && !open((x, y), back) };
            if blocked {
                if x >= -1 && y >= -1 && x <= w && y <= h { seen[place(maze, (x, y))] = true; }
                break;
            }
        }
    }
    seen
}

/// Where a cell, or one just outside the maze, is in a list of them.
fn place(maze: (usize, usize), (x, y): (isize, isize)) -> usize {
    (y + 1) as usize * (maze.0 + 2) + (x + 1) as usize
}

impl Stock {
    /// `trail` is the petals, each with its place, when laid and when gone.
    pub fn new(maze: &Maze, trail: &[([f64; 2], f64, f64)], seed: u64) -> Stock {
        let hedges = Hedges::new(maze);
        let body = plants::body(&hedges);
        let planting = plants::planting(&hedges, &body, seed);
        let hedge = (bytes(&body.vertices), body.indices);
        let shapes: Vec<Mesh> = planting.shapes.into_iter().map(|s| (bytes(&s.vertices), s.indices)).collect();

        // Sort each kind by cell, then by the order it thins out.
        let (across, down) = (maze.width + 2, maze.height + 2);
        let mut rows: Vec<[f32; 13]> = Vec::new();
        let mut clumps = Vec::new();
        for bed in &planting.beds {
            let mut cells = vec![Vec::new(); across * down];
            for p in &bed.plants {
                let cell = |v: f32, n: usize| ((v + 1.0).max(0.0) as usize).min(n - 1);
                cells[cell(p[1], down) * across + cell(p[0], across)].push(*p);
            }
            for (i, mut some) in cells.into_iter().enumerate().filter(|(_, c)| !c.is_empty()) {
                some.sort_by(|a, b| a[10].total_cmp(&b[10]));
                clumps.push(Clump {
                    cell: ((i % across) as isize - 1, (i / across) as isize - 1),
                    shapes: bed.shapes,
                    first: rows.len() as u32,
                    count: some.len() as u32,
                    middle: [(i % across) as f32 - 0.5, (i / across) as f32 - 0.5, 0.5],
                    near: bed.near,
                });
                rows.extend(some.iter().map(|p| std::array::from_fn(|k| if k < 12 { p[k] } else { bed.near })));
            }
        }
        // The trail, last and in one piece. A time below nought marks it.
        let first = rows.len() as u32;
        let petal = shapes.len() - 1;
        rows.extend(trail.iter().enumerate().map(|(i, (p, laid, gone))| {
            let k = |n: f32| (i as f32 * n).fract();
            let way = unit([0.35 * (k(0.618) - 0.5), 0.35 * (k(0.414) - 0.5), 1.0]);
            [p[0] as f32, p[1] as f32, 0.002, 0.8 + 0.6 * k(0.732), way[0], way[1], way[2], 6.283 * k(0.236), k(0.317), 0.95, *gone as f32, 0.1, -(*laid as f32)]
        }));
        if !trail.is_empty() {
            clumps.push(Clump { cell: (0, 0), shapes: [petal; 3], first, count: trail.len() as u32, middle: [0.0; 3], near: -1.0 });
        }
        let (mw, mh) = ((maze.width + 2) * PER_CELL, (maze.height + 2) * PER_CELL);
        let ground = (0..mw * mh)
            .flat_map(|i| {
                let p = [((i % mw) as f32 + 0.5) / PER_CELL as f32 - 1.0, ((i / mw) as f32 + 0.5) / PER_CELL as f32 - 1.0, 0.05];
                [hedges.clipped(p) * 2.0, hedges.openness(p, [0.0, 0.0, 1.0])].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)
            })
            .collect();
        Stock {
            hedge,
            shapes,
            plants: bytes(&rows),
            clumps,
            ground,
            pictures: leaves::pictures(),
            maze: (maze.width, maze.height),
            cells: maze.cells.clone(),
        }
    }
}

impl Garden {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, stock: Stock) -> Garden {
        let hedge = part(device, &stock.hedge);
        let shapes: Vec<Part> = stock.shapes.iter().map(|s| part(device, s)).collect();
        let plants = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("plants"),
            contents: &stock.plants,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let (mw, mh) = ((stock.maze.0 + 2) * PER_CELL, (stock.maze.1 + 2) * PER_CELL);
        let picture = |label, w: u32, h: u32, layers: u32, levels: u32, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: layers },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | if format == SHADE_DEPTH { wgpu::TextureUsages::RENDER_ATTACHMENT } else { wgpu::TextureUsages::COPY_DST },
                view_formats: &[],
            })
        };
        let write = |texture: &wgpu::Texture, level: u32, layer: u32, data: &[u8], w: u32, h: u32, per: u32| {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture, mip_level: level, origin: wgpu::Origin3d { x: 0, y: 0, z: layer }, aspect: wgpu::TextureAspect::All },
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * per), rows_per_image: None },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        };
        let floor_map = picture("floor", mw as u32, mh as u32, 1, 1, wgpu::TextureFormat::Rg8Unorm);
        write(&floor_map, 0, 0, &stock.ground, mw as u32, mh as u32, 2);
        let pictures = &stock.pictures;
        let side = leaves::SIZE as u32;
        let tiles = picture("tiles", side, side, leaves::LAYERS, pictures[0].len() as u32, wgpu::TextureFormat::Rgba8Unorm);
        for (layer, levels) in pictures.iter().enumerate() {
            for (level, data) in levels.iter().enumerate() {
                write(&tiles, level as u32, layer as u32, data, side >> level, side >> level, 4);
            }
        }
        let shade_size = SHADE_SIZE.min(device.limits().max_texture_dimension_2d);
        let shade = picture("shade", shade_size, shade_size, 1, 1, SHADE_DEPTH);
        let shade_view = shade.create_view(&Default::default());

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let test = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view"),
            size: (UNIFORM_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None };
        let buffer = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
        let texture = |sample_type, view_dimension| wgpu::BindingType::Texture { sample_type, view_dimension, multisampled: false };
        let float = wgpu::TextureSampleType::Float { filterable: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hedge"),
            entries: &[
                entry(0, buffer),
                entry(1, texture(float, wgpu::TextureViewDimension::D2Array)),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(3, texture(wgpu::TextureSampleType::Depth, wgpu::TextureViewDimension::D2)),
                entry(4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                entry(5, texture(float, wgpu::TextureViewDimension::D2)),
            ],
        });
        let shade_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("shade"), entries: &[entry(0, buffer)] });
        let view = wgpu::BindingResource::TextureView;
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hedge"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: view(&tiles.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })),
                },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                wgpu::BindGroupEntry { binding: 3, resource: view(&shade_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&test) },
                wgpu::BindGroupEntry { binding: 5, resource: view(&floor_map.create_view(&Default::default())) },
            ],
        });
        let shade_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shade"),
            layout: &shade_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hedge"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = |l: &wgpu::BindGroupLayout| device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(l)], immediate_size: 0 });
        let (main_layout, dark_layout) = (pipeline_layout(&layout), pipeline_layout(&shade_layout));
        use wgpu::VertexFormat::{Float32, Float32x2, Float32x3, Float32x4};
        let at = |format, offset, shader_location| wgpu::VertexAttribute { format, offset, shader_location };
        let body_rows = [at(Float32x3, 0, 0), at(Float32x3, 12, 1), at(Float32x2, 24, 2)];
        let shape_rows = [at(Float32x3, 0, 0), at(Float32x3, 12, 1), at(Float32x4, 24, 2), at(Float32x3, 40, 7), at(Float32x3, 52, 8)];
        let plant_rows = [at(Float32x4, 0, 3), at(Float32x4, 16, 4), at(Float32x4, 32, 5), at(Float32, 48, 6)];
        let body_buffers = [Some(wgpu::VertexBufferLayout { array_stride: 32, step_mode: wgpu::VertexStepMode::Vertex, attributes: &body_rows })];
        let plant_buffers = [
            Some(wgpu::VertexBufferLayout { array_stride: 64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &shape_rows }),
            Some(wgpu::VertexBufferLayout { array_stride: 52, step_mode: wgpu::VertexStepMode::Instance, attributes: &plant_rows }),
        ];
        let colours = [Some(format.into())];
        let make = |vertex: &str, fragment: Option<&str>, buffers: &[Option<wgpu::VertexBufferLayout>], strip: bool, behind: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(vertex),
                layout: Some(if fragment.is_some() { &main_layout } else { &dark_layout }),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vertex), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState {
                    topology: if strip { wgpu::PrimitiveTopology::TriangleStrip } else { wgpu::PrimitiveTopology::TriangleList },
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: if fragment.is_some() { DEPTH } else { SHADE_DEPTH },
                    depth_write_enabled: Some(!behind),
                    depth_compare: Some(if behind { wgpu::CompareFunction::LessEqual } else { wgpu::CompareFunction::Less }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: if fragment.is_some() { SAMPLES } else { 1 }, ..Default::default() },
                fragment: fragment.map(|entry| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &colours,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let dark_body = make("vs_body_shade", None, &body_buffers, false, false);
        let dark_plant = make("vs_plant_shade", None, &plant_buffers, false, false);

        let garden = Garden {
            device: device.clone(),
            format,
            sky: make("vs_sky", Some("fs_sky"), &[], false, true),
            ground: make("vs_ground", Some("fs_ground"), &[], true, false),
            body: make("vs_body", Some("fs_body"), &body_buffers, false, false),
            plant: make("vs_plant", Some("fs_plant"), &plant_buffers, false, false),
            uniform,
            bind_group,
            hedge,
            shapes,
            plants,
            clumps: stock.clumps,
            maze: stock.maze,
            cells: stock.cells,
            samples: None,
            copier: None,
            picture: None,
        };
        // The sun stands still, so its shadows are drawn once.
        queue.write_buffer(&garden.uniform, 0, &bytes(&[uniforms([0.0, 0.0, 1.0, 0.0, 0.0, 60.0], (100, 100), garden.maze, 0.0)]));
        for go in 0..GOES {
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shade"),
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &shade_view,
                        depth_ops: Some(wgpu::Operations {
                            load: if go == 0 { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load },
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                pass.set_bind_group(0, &shade_group, &[]);
                if go == 0 {
                    pass.set_pipeline(&dark_body);
                    garden.hedge.draw(&mut pass, 0..1);
                }
                pass.set_pipeline(&dark_plant);
                pass.set_vertex_buffer(1, garden.plants.slice(..));
                for (_, c) in garden.clumps.iter().enumerate().filter(|(i, c)| i % GOES == go && c.near > 0.0) {
                    garden.shapes[c.shapes[2]].draw(&mut pass, c.first..c.first + c.count);
                }
            }
            queue.submit([encoder.finish()]);
            // One at a time, or they need their memory all at once.
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
        }
        drop((stock.hedge, stock.shapes, stock.plants, stock.ground, stock.pictures));
        give_back();
        garden
    }

    /// Draw into `target`, which is `screen` in size: at `size`, enlarged to fit if
    /// smaller. Without `fresh` the last picture is shown again, if there is one.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        screen: (u32, u32),
        size: (u32, u32),
        at: Pose,
        time: f64,
        light: f64,
        every: bool,
        fresh: bool,
    ) {
        if size == screen && every {
            self.picture = None;
            self.draw_garden(queue, encoder, target, size, at, (time, light));
            return;
        }
        let copier = self.copier.get_or_insert_with(|| Copier::new(&self.device, self.format));
        let had = self.picture.as_ref().is_some_and(|p| p.size == size);
        if !had {
            self.picture = Some(copier.picture(&self.device, size, self.format));
        }
        if fresh || !had {
            let view = self.picture.as_ref().expect("just made").view.clone();
            self.draw_garden(queue, encoder, &view, size, at, (time, light));
        }
        let (copier, picture) = (self.copier.as_ref().expect("just made"), self.picture.as_ref().expect("just made"));
        pass(encoder, target, &copier.pipeline, &[&picture.bind_group], None);
    }

    fn draw_garden(&mut self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: (u32, u32), at: Pose, (time, light): (f64, f64)) {
        if self.samples.as_ref().is_none_or(|s| s.0 != size) {
            let make = |format| {
                self.device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("samples"),
                        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: SAMPLES,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        // Never stored, so some chips need no memory for them.
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TRANSIENT_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            self.samples = Some((size, make(self.format), make(DEPTH)));
        }
        let (_, colour, depth) = self.samples.as_ref().expect("just made");
        let mut u = uniforms(at, size, self.maze, time);
        u[15] = light as f32;
        queue.write_buffer(&self.uniform, 0, &bytes(&[u]));
        let eye: V3 = [u[0], u[1], u[2]];
        let (right, up, ahead) = ([u[4], u[5], u[6]], [u[8], u[9], u[10]], [u[12], u[13], u[14]]);
        let (tan_x, tan_y) = (size.0 as f32 * 0.5 / u[3], size.1 as f32 * 0.5 / u[3]);
        // From the middle of a cell to the furthest part of a plant over it.
        const REACH: f32 = 0.95;
        let in_view = |p: V3| {
            let q = plants::add(p, plants::mul(eye, -1.0));
            let depth = dot(q, ahead);
            let inside = |v: f32, tan: f32| v.abs() <= depth * tan + REACH * (1.0 + tan * tan).sqrt();
            depth > -REACH && inside(dot(q, right), tan_x) && inside(dot(q, up), tan_y)
        };
        // Below the tops of the hedges, only what is down some line of sight.
        let sights = (eye[2] < LOW).then(|| sights(self.maze, &self.cells, eye));
        let could_see = |cell| sights.as_ref().is_none_or(|s| s[place(self.maze, cell)]);

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hedge"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: colour,
                depth_slice: None,
                resolve_target: Some(target),
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Discard },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_pipeline(&self.body);
        self.hedge.draw(&mut pass, 0..1);
        pass.set_pipeline(&self.plant);
        pass.set_vertex_buffer(1, self.plants.slice(..));
        for c in &self.clumps {
            // The trail is always drawn whole.
            if c.near < 0.0 {
                self.shapes[c.shapes[if eye[2] < 1.5 { 0 } else { 2 }]].draw(&mut pass, c.first..c.first + c.count);
                continue;
            }
            if !in_view(c.middle) || !could_see(c.cell) {
                continue;
            }
            let q = plants::add(c.middle, plants::mul(eye, -1.0));
            let far = (dot(q, q).sqrt() - REACH).max(0.01);
            // A little over what the shader shows, which shrinks the rest away.
            let share = (c.near / far * 1.12).min(1.0);
            let count = ((c.count as f32 * share * 1.08) as u32 + 2).min(c.count);
            // The third and simplest is only for shadows: it cannot be blended into.
            self.shapes[c.shapes[(far > SIMPLER) as usize]].draw(&mut pass, c.first..c.first + count);
        }
        pass.set_pipeline(&self.ground);
        pass.draw(0..4, 0..1);
        pass.set_pipeline(&self.sky);
        pass.draw(0..3, 0..1);
    }
}

impl Part {
    fn draw(&self, pass: &mut wgpu::RenderPass, instances: std::ops::Range<u32>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.count, 0, instances);
    }
}

#[cfg(test)]
mod tests {
    use super::super::good_maze;
    use super::*;
    use naga::valid::{Capabilities, ValidationFlags, Validator};

    #[test]
    fn shader_is_valid_and_converts_to_hlsl() {
        let module = naga::front::wgsl::parse_str(SHADER).unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        // As Direct3D 12 on Windows would have it.
        let mut hlsl = String::new();
        let options = naga::back::hlsl::Options::default();
        let pipeline = naga::back::hlsl::PipelineOptions::default();
        naga::back::hlsl::Writer::new(&mut hlsl, &options, &pipeline).write(&module, &info, None).expect("HLSL");
        for entry in ["vs_sky", "fs_sky", "vs_ground", "fs_ground", "vs_body", "fs_body", "vs_body_shade", "vs_plant", "fs_plant", "vs_plant_shade"] {
            assert!(hlsl.contains(entry), "no {entry} in the HLSL");
        }
        let view = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("View")).expect("a View").1;
        let naga::TypeInner::Struct { span, .. } = view.inner else { panic!("not a struct") };
        assert_eq!(span as usize, UNIFORM_FLOATS * 4);
    }

    #[test]
    fn every_plant_is_in_one_clump_and_thins_out_in_order() {
        let (maze, tour) = good_maze(1, None);
        let stock = Stock::new(&maze, &tour.trail, 1);
        const ROW: usize = 13 * 4;
        let mut next = 0;
        for c in &stock.clumps {
            assert_eq!(c.first, next);
            next += c.count;
            assert!(c.shapes.iter().all(|&s| s < stock.shapes.len()));
            if c.near < 0.0 { continue; }
            let order = |i: u32| f32::from_le_bytes(stock.plants[i as usize * ROW + 40..][..4].try_into().unwrap());
            assert!((c.first + 1..next).all(|i| order(i - 1) <= order(i)));
        }
        assert_eq!(next as usize * ROW, stock.plants.len());
        assert!((100_000..300_000).contains(&next), "{next}");
        for (corners, triangles) in stock.shapes.iter().chain([&stock.hedge]) {
            let most = *triangles.iter().max().unwrap() as usize;
            assert!(most * 32 < corners.len() && triangles.len() % 3 == 0);
        }
    }

    /// Hedges are only left out if no open line reaches them.
    #[test]
    fn what_can_be_seen_is_never_left_out() {
        for seed in 0..5 {
            let (maze, tour) = good_maze(seed, None);
            let size = (maze.width, maze.height);
            let hedges = Hedges::new(&maze);
            for i in 0..40 {
                let at = tour.camera(tour.seconds() * i as f64 / 40.0, 1.6);
                if at[2] as f32 >= LOW { continue; }
                let eye: V3 = [at[0] as f32, at[1] as f32, at[2] as f32];
                let seen = sights(size, &maze.cells, eye);
                // Walk out along lines of our own until inside a hedge.
                for line in 0..97 {
                    let (dy, dx) = (line as f32 / 97.0 * std::f32::consts::TAU).sin_cos();
                    for step in 0..1000 {
                        let p = [eye[0] + dx * step as f32 * 0.02, eye[1] + dy * step as f32 * 0.02, 0.5];
                        let cell = (p[0].floor() as isize, p[1].floor() as isize);
                        let inside = |v: isize, n: usize| (-1..=n as isize).contains(&v);
                        if !inside(cell.0, size.0) || !inside(cell.1, size.1) || hedges.clipped(p) < 0.0 { break; }
                        assert!(seen[place(size, cell)], "seed {seed}: {cell:?} from {eye:?}");
                    }
                }
            }
        }
    }
}
