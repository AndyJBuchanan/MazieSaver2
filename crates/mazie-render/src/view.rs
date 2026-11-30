//! The maze on the GPU: one texel per cell.

use crate::{Recipe, Style};
use mazie_core::{Event, Maze};

const UNIFORM_FLOATS: usize = 36;

/// What part of the maze is on screen.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// The point of the maze at the middle of the screen, in cells.
    pub centre: [f32; 2],
    /// Pixels per cell.
    pub cell_px: f32,
    /// Keep cell edges on whole pixels: sharper, but not for moving views.
    pub snap: bool,
}

impl Camera {
    /// The whole maze, centred.
    pub fn whole(maze: (usize, usize), screen: (u32, u32)) -> Camera {
        let fit = (screen.0 as f32 / maze.0 as f32).min(screen.1 as f32 / maze.1 as f32);
        // Whole pixels per cell keeps walls even; smaller than that, just fit.
        let cell_px = if fit >= 1.0 { fit.floor() } else { fit };
        Camera { centre: [maze.0 as f32 * 0.5, maze.1 as f32 * 0.5], cell_px, snap: true }
    }
}

pub struct MazeView {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    width: usize,
    height: usize,
    /// CPU copy of the texture.
    texels: Vec<u8>,
    /// Rows changed since the last upload.
    dirty: Option<(usize, usize)>,
    recipe: Recipe,
    /// Cell x, cell y, side entered (0 for none), progress.
    head: [f32; 4],
}

impl MazeView {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, maze: &Maze, recipe: &Recipe) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("maze.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("maze"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view"),
            size: (UNIFORM_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (texture, bind_group) = Self::cell_texture(device, &pipeline, &uniform, maze);

        let mut view = MazeView {
            pipeline,
            uniform,
            texture,
            bind_group,
            width: maze.width,
            height: maze.height,
            texels: Vec::new(),
            dirty: None,
            recipe: *recipe,
            head: [0.0; 4],
        };
        view.reset(maze, recipe);
        view
    }

    fn cell_texture(
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        uniform: &wgpu::Buffer,
        maze: &Maze,
    ) -> (wgpu::Texture, wgpu::BindGroup) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cells"),
            size: wgpu::Extent3d {
                width: maze.width as u32,
                height: maze.height as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("maze"),
            layout: &pipeline.get_bind_group_layout(0),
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

    /// Show a different maze.
    pub fn set_maze(&mut self, device: &wgpu::Device, maze: &Maze, recipe: &Recipe) {
        if (maze.width, maze.height) != (self.width, self.height) {
            (self.texture, self.bind_group) =
                Self::cell_texture(device, &self.pipeline, &self.uniform, maze);
            (self.width, self.height) = (maze.width, maze.height);
        }
        self.reset(maze, recipe);
    }

    fn reset(&mut self, maze: &Maze, recipe: &Recipe) {
        self.recipe = *recipe;
        self.head = [0.0; 4];
        self.texels.clone_from(&maze.cells);
        self.dirty = Some((0, self.height - 1));
    }

    pub fn apply(&mut self, event: Event) {
        let (cell, state) = match event {
            Event::Visit(c) => (c as usize, 1u8),
            Event::Abandon(c) => (c as usize, 2),
            Event::Path(c) => (c as usize, 3),
        };
        self.texels[cell] = (self.texels[cell] & 0x0F) | (state << 4);
        let row = cell / self.width;
        self.dirty = Some(match self.dirty {
            Some((lo, hi)) => (lo.min(row), hi.max(row)),
            None => (row, row),
        });
    }

    /// The cell the solver is part way into, and how far (0 to 1).
    pub fn set_head(&mut self, head: Option<(usize, f32)>) {
        self.head = [0.0; 4];
        let Some((cell, progress)) = head else { return };
        let (x, y) = (cell % self.width, cell / self.width);
        // Entered from the open side already reached; the entrance, from outside.
        let sides = [
            (1u8, (x > 0).then(|| cell - 1)),
            (2, (x + 1 < self.width).then(|| cell + 1)),
            (4, (y > 0).then(|| cell - self.width)),
            (8, (y + 1 < self.height).then(|| cell + self.width)),
        ];
        let open = |bit: u8| self.texels[cell] & bit != 0;
        let from = sides
            .iter()
            .position(|&(bit, n)| open(bit) && n.is_some_and(|n| self.texels[n] >> 4 != 0))
            .or_else(|| sides.iter().position(|&(bit, n)| open(bit) && n.is_none()));
        if let Some(side) = from {
            self.head = [x as f32, y as f32, side as f32 + 1.0, progress];
        }
    }

    /// Send changed rows and draw into `target`.
    pub fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        screen: (u32, u32),
        camera: Camera,
    ) {
        if let Some((lo, hi)) = self.dirty.take() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: 0, y: lo as u32, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &self.texels[lo * self.width..(hi + 1) * self.width],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.width as u32),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: self.width as u32,
                    height: (hi - lo + 1) as u32,
                    depth_or_array_layers: 1,
                },
            );
        }

        let data = self.uniforms(screen, camera);
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_ne_bytes()).collect();
        queue.write_buffer(&self.uniform, 0, &bytes);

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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Laid out as `View` in the shader.
    fn uniforms(&self, screen: (u32, u32), camera: Camera) -> [f32; UNIFORM_FLOATS] {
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
        data[3] = (inset_px / cell_px).min(0.4);
        data[4] = self.recipe.style as u32 as f32;
        data[8..12].copy_from_slice(&self.head);
        let p = self.recipe.palette;
        let colours = [p.wall, p.floor, p.visited, p.dead, p.path, p.tube_idle()];
        for (i, colour) in colours.iter().enumerate() {
            let [r, g, b] = colour.map(|v| v as f32 / 255.0);
            data[12 + i * 4..16 + i * 4].copy_from_slice(&[r, g, b, 1.0]);
        }
        data
    }
}
