//! The maze on the GPU: one texel per cell.

use crate::{Dimension, Recipe, Style, playback::Cells};

const UNIFORM_FLOATS: usize = 56;

/// The 3D view's vertical field of view, in radians (40 degrees).
const FIELD_OF_VIEW: f32 = 0.698;
/// 3D walls are thinner than flat ones, and this many times as high as thick.
const HEIGHT_PER_THICKNESS: f32 = 2.0;

/// Half the thickness of a 3D wall, in cells: 0.1 to 0.15, following the
/// recipe's 0.15 to 0.3.
fn solid_inset(wall: f32) -> f32 {
    0.1 + (wall - 0.15) / 3.0
}

/// Half the width of a cave passage, as in the shader.
const CAVE: f32 = 0.36;

/// Half the width of a pipe's collar, as in the shader.
const COLLAR: f32 = 0.39;

/// The height of a neon tube's centre line and the room above it, as in the
/// shader.
const NEON_AXIS: f32 = 0.35;
const NEON_ROOM: f32 = 0.1;

/// Half a 3D wall's thickness and its height, in cells. For caves the first is
/// only the rock left between a passage and the edge of its cell; pipes and neon
/// have no walls, and their height is that of the top of their tubes.
fn solid_walls(style: Style, wall: f32) -> (f32, f32) {
    let height = HEIGHT_PER_THICKNESS * 2.0 * solid_inset(wall);
    match style {
        // Thin walls as tall as thick ones would flicker.
        Style::Lines => (0.05, 0.35),
        Style::Caves => (0.5 - CAVE, height),
        Style::Pipes => (0.0, 2.0 * COLLAR),
        Style::Neon => (0.0, NEON_AXIS + NEON_ROOM),
        _ => (solid_inset(wall), height),
    }
}

/// Both shaders are one module: the 3D one uses the flat one's shapes and colours.
const SHADER: &str = concat!(include_str!("maze.wgsl"), include_str!("solid.wgsl"));

/// What part of the maze is on screen.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// The point of the maze at the middle of the screen, in cells.
    pub centre: [f32; 2],
    /// Pixels per cell.
    pub cell_px: f32,
    /// Keep cell edges on whole pixels: sharper, but not for moving views.
    pub snap: bool,
    /// How far the view leans from straight down, in radians. Only 3D drawing
    /// leans; `cell_px` is then the scale at the centre.
    pub tilt: f32,
    /// How far the 3D view is turned from north up, in radians, towards east.
    pub yaw: f32,
}

impl Camera {
    /// The whole maze, centred.
    pub fn whole(maze: (usize, usize), screen: (u32, u32)) -> Camera {
        let fit = (screen.0 as f32 / maze.0 as f32).min(screen.1 as f32 / maze.1 as f32);
        // Whole pixels per cell keeps walls even; smaller than that, just fit.
        let cell_px = if fit >= 1.0 { fit.floor() } else { fit };
        Camera { centre: [maze.0 as f32 * 0.5, maze.1 as f32 * 0.5], cell_px, snap: true, tilt: 0.0, yaw: 0.0 }
    }
}

/// Whether a 3D tile type casts four rays only for the pixels on an edge, which
/// takes two passes.
fn smooths_edges(style: Style) -> bool {
    style == Style::Pipes
}

/// How a 3D tile type is drawn.
enum Solid {
    /// Four rays for every pixel.
    Direct(wgpu::RenderPipeline),
    /// One ray a pixel into a picture of its own, then that picture with four
    /// rays on the edges.
    Edges { one: wgpu::RenderPipeline, edges: wgpu::RenderPipeline },
}

/// Makes the pipelines: the flat one at the start, and those of each 3D tile
/// type when it is first shown.
struct Pipelines {
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    /// With the first pass's picture too.
    edge_layout: wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
}

impl Pipelines {
    fn make(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        fragment: &str,
        constants: &[(&str, f64)],
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("maze"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some(fragment),
                compilation_options: wgpu::PipelineCompilationOptions { constants, ..Default::default() },
                targets: &[Some(self.format.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    fn solid(&self, device: &wgpu::Device, style: Style) -> Solid {
        let constants = [("STYLE", style as u32 as f64)];
        if smooths_edges(style) {
            Solid::Edges {
                one: self.make(device, &self.layout, "fs_one", &constants),
                edges: self.make(device, &self.edge_layout, "fs_edges", &constants),
            }
        } else {
            Solid::Direct(self.make(device, &self.layout, "fs_solid", &constants))
        }
    }
}

/// The first pass's picture, the size of the screen.
struct First {
    size: (u32, u32),
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

/// Draw the whole screen with one pipeline.
fn pass(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind_groups: &[&wgpu::BindGroup],
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("maze"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    for (i, bind_group) in bind_groups.iter().enumerate() {
        pass.set_bind_group(i as u32, *bind_group, &[]);
    }
    pass.draw(0..3, 0..1);
}

pub struct MazeView {
    /// Kept to make the first pass's picture when the screen size is known.
    device: wgpu::Device,
    pipelines: Pipelines,
    flat: wgpu::RenderPipeline,
    /// 3D, by tile type.
    solid: [Option<Solid>; Style::ALL.len()],
    first_layout: wgpu::BindGroupLayout,
    /// Present while a type drawn in two passes is shown.
    first: Option<First>,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    width: usize,
    height: usize,
    recipe: Recipe,
}

impl MazeView {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat, cells: &Cells, recipe: &Recipe) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("maze"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        // One layout for both pipelines, so that they share the bind group.
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("maze"),
            entries: &[
                entry(0, wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                }),
                entry(1, wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Uint,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                }),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("maze"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let first_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("first pass"),
            entries: &[entry(0, wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            })],
        });
        let edge_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("edges"),
            bind_group_layouts: &[Some(&layout), Some(&first_layout)],
            immediate_size: 0,
        });
        let pipelines = Pipelines { shader, layout: pipeline_layout, edge_layout, format };
        let flat = pipelines.make(device, &pipelines.layout, "fs", &[]);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view"),
            size: (UNIFORM_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (width, height) = (cells.width, cells.height);
        let (texture, bind_group) = Self::cell_texture(device, &layout, &uniform, width, height);
        let solid = Default::default();
        let mut view = MazeView {
            device: device.clone(),
            pipelines,
            flat,
            solid,
            first_layout,
            first: None,
            layout,
            uniform,
            texture,
            bind_group,
            width,
            height,
            recipe: *recipe,
        };
        view.prepare_pipeline(device);
        view
    }

    /// Make the pipelines the recipe needs, if there are none yet.
    fn prepare_pipeline(&mut self, device: &wgpu::Device) {
        if self.recipe.dimension == Dimension::Solid {
            let style = self.recipe.style;
            self.solid[style as usize].get_or_insert_with(|| self.pipelines.solid(device, style));
        }
    }

    fn cell_texture(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniform: &wgpu::Buffer,
        width: usize,
        height: usize,
    ) -> (wgpu::Texture, wgpu::BindGroup) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cells"),
            size: wgpu::Extent3d {
                width: width as u32,
                height: height as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("maze"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
            ],
        });
        (texture, bind_group)
    }

    /// Show a different maze. Its cells arrive with the next draw.
    pub(crate) fn set_maze(&mut self, device: &wgpu::Device, cells: &Cells, recipe: &Recipe) {
        if (cells.width, cells.height) != (self.width, self.height) {
            (self.width, self.height) = (cells.width, cells.height);
            (self.texture, self.bind_group) =
                Self::cell_texture(device, &self.layout, &self.uniform, self.width, self.height);
        }
        self.recipe = *recipe;
        self.prepare_pipeline(device);
        if recipe.dimension != Dimension::Solid || !smooths_edges(recipe.style) {
            self.first = None;
        }
    }

    /// Have a picture for the first pass, the size of the screen.
    fn prepare_first(&mut self, size: (u32, u32)) {
        if self.first.as_ref().is_some_and(|first| first.size == size) {
            return;
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("first pass"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.pipelines.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("first pass"),
            layout: &self.first_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }],
        });
        self.first = Some(First { size, view, bind_group });
    }

    /// Send changed rows and draw into `target`.
    pub(crate) fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        screen: (u32, u32),
        camera: Camera,
        cells: &mut Cells,
    ) {
        if let Some((lo, hi)) = cells.take_dirty() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: lo as u32, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                cells.texels[lo * self.width..(hi + 1) * self.width].as_flattened(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(2 * self.width as u32),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: self.width as u32,
                    height: (hi - lo + 1) as u32,
                    depth_or_array_layers: 1,
                },
            );
        }

        let data = self.uniforms(screen, camera, cells);
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_ne_bytes()).collect();
        queue.write_buffer(&self.uniform, 0, &bytes);

        if self.recipe.dimension == Dimension::Flat {
            pass(encoder, target, &self.flat, &[&self.bind_group]);
            return;
        }
        if smooths_edges(self.recipe.style) {
            self.prepare_first(screen);
        }
        match self.solid[self.recipe.style as usize].as_ref().expect("made with the recipe") {
            Solid::Direct(pipeline) => pass(encoder, target, pipeline, &[&self.bind_group]),
            Solid::Edges { one, edges } => {
                let first = self.first.as_ref().expect("just made");
                pass(encoder, &first.view, one, &[&self.bind_group]);
                pass(encoder, target, edges, &[&self.bind_group, &first.bind_group]);
            }
        }
    }

    /// Laid out as `View` in the shader.
    fn uniforms(&self, screen: (u32, u32), camera: Camera, cells: &Cells) -> [f32; UNIFORM_FLOATS] {
        let cell_px = camera.cell_px;
        let mut origin = [
            screen.0 as f32 * 0.5 - camera.centre[0] * cell_px,
            screen.1 as f32 * 0.5 - camera.centre[1] * cell_px,
        ];
        if camera.snap {
            origin = origin.map(f32::floor);
        }
        let thickness = match self.recipe.style {
            Style::Lines => 0.06,
            _ => self.recipe.wall,
        };
        // At least a pixel on each side of a wall, and on the grid when snapping.
        let mut inset_px = (thickness * cell_px).max(1.0);
        if camera.snap {
            inset_px = inset_px.floor();
        }

        let mut data = [0.0f32; UNIFORM_FLOATS];
        data[0..2].copy_from_slice(&origin);
        data[2] = cell_px;
        let (inset, height) = solid_walls(self.recipe.style, self.recipe.wall);
        data[3] = match self.recipe.dimension {
            Dimension::Flat => (inset_px / cell_px).min(0.4),
            Dimension::Solid => inset,
        };
        data[4] = self.recipe.style as u32 as f32;
        data[8..12].copy_from_slice(&cells.head);
        data[5] = cells.head_state as f32;
        data[6] = cells.head_exit as f32;
        let p = self.recipe.palette;
        let colours =
            [p.wall, p.floor, p.visited, p.dead, p.path, p.tube_idle(), p.near, p.far];
        for (i, colour) in colours.iter().enumerate() {
            let [r, g, b] = colour.map(|v| v as f32 / 255.0);
            data[12 + i * 4..16 + i * 4].copy_from_slice(&[r, g, b, 1.0]);
        }
        let focal = screen.1 as f32 * 0.5 / (FIELD_OF_VIEW * 0.5).tan();
        data[44..48].copy_from_slice(&[screen.0 as f32, screen.1 as f32, focal, height]);
        let (sin, cos) = camera.tilt.sin_cos();
        data[48..52].copy_from_slice(&[camera.centre[0], camera.centre[1], sin, cos]);
        let (sin, cos) = camera.yaw.sin_cos();
        data[52..54].copy_from_slice(&[sin, cos]);
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use naga::valid::{Capabilities, ValidationFlags, Validator};

    #[test]
    fn widths_match_the_shader() {
        assert!(SHADER.contains(&format!("const CAVE: f32 = {CAVE};")));
        assert!(SHADER.contains(&format!("const COLLAR: f32 = {COLLAR};")));
        assert!(SHADER.contains(&format!("const NEON_AXIS: f32 = {NEON_AXIS};")));
        assert!(SHADER.contains(&format!("const NEON_ROOM: f32 = {NEON_ROOM};")));
    }

    /// A style's number picks its code in the shader.
    #[test]
    fn style_numbers_match_the_shader() {
        for style in Style::ALL {
            let line = format!("const {}: u32 = {}u;", style.name().to_uppercase(), style as u32);
            assert!(SHADER.contains(&line), "no {line}");
        }
    }

    /// The shaders are otherwise only compiled on drawing.
    #[test]
    fn shaders_are_valid() {
        let module = naga::front::wgsl::parse_str(SHADER)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(SHADER)));
        for name in ["vs", "fs", "fs_solid", "fs_one", "fs_edges"] {
            assert!(module.entry_points.iter().any(|e| e.name == name), "no {name}");
        }
        // `View` must match what `uniforms` sends.
        let view = module.types.iter().find(|(_, t)| t.name.as_deref() == Some("View"));
        let Some((_, view)) = view else { panic!("no View") };
        assert_eq!(view.inner.size(module.to_ctx()) as usize, UNIFORM_FLOATS * 4);
    }
}
