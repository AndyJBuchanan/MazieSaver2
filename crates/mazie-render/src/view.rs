//! The maze on the GPU: one texel per cell.

use mazie_core::{Event, Maze, Rng};

const UNIFORM_BYTES: u64 = 96;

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
    colours: [[f32; 4]; 5],
    wall: f32,
}

impl MazeView {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, maze: &Maze, seed: u64) -> Self {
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
            size: UNIFORM_BYTES,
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
            colours: [[0.0; 4]; 5],
            wall: 0.2,
        };
        view.reset(maze, seed);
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

    /// Show a different maze, with fresh colours.
    pub fn set_maze(&mut self, device: &wgpu::Device, maze: &Maze, seed: u64) {
        if (maze.width, maze.height) != (self.width, self.height) {
            (self.texture, self.bind_group) =
                Self::cell_texture(device, &self.pipeline, &self.uniform, maze);
            (self.width, self.height) = (maze.width, maze.height);
        }
        self.reset(maze, seed);
    }

    fn reset(&mut self, maze: &Maze, seed: u64) {
        let mut rng = Rng::new(seed ^ 0xC0105);
        let mut colour = |scale: f32| {
            let mut c = [0.0, 0.0, 0.0, 1.0];
            for v in &mut c[..3] {
                *v = (0.15 + 0.85 * rng.unit()) * scale;
            }
            c
        };
        // wall, floor, visited, dead end, path
        self.colours = [colour(0.8), colour(0.12), colour(0.8), colour(0.45), colour(1.0)];
        self.wall = 0.15 + 0.15 * rng.unit();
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

    /// Send changed rows and draw into `target`, with the whole maze centred.
    pub fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        screen: (u32, u32),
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

        let (sw, sh) = (screen.0 as f32, screen.1 as f32);
        let fit = (sw / self.width as f32).min(sh / self.height as f32);
        // Whole pixels per cell keeps walls even; smaller than that, just fit.
        let cell_px = if fit >= 1.0 { fit.floor() } else { fit };
        let mut data = [0.0f32; UNIFORM_BYTES as usize / 4];
        data[0] = ((sw - cell_px * self.width as f32) * 0.5).floor();
        data[1] = ((sh - cell_px * self.height as f32) * 0.5).floor();
        data[2] = cell_px;
        data[3] = self.wall;
        for (i, c) in self.colours.iter().enumerate() {
            data[4 + i * 4..8 + i * 4].copy_from_slice(c);
        }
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
}
