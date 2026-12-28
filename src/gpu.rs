use std::sync::mpsc;

use super::{camera_at, FlameRenderer, RenderConfig, FRAME_RATE};

const WORKGROUP_SIZE: u32 = 256;
const POINT_SIZE: u64 = 32;

pub(super) struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    bind_group: wgpu::BindGroup,
    params: wgpu::Buffer,
    points: wgpu::Buffer,
    readback: wgpu::Buffer,
    accumulator: FlameRenderer,
    config: RenderConfig,
}

impl GpuRenderer {
    pub(super) fn new(require_hardware: bool, config: RenderConfig) -> Result<Self, String> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))
        .map_err(|error| format!("no compatible GPU adapter: {error}"))?;
        let adapter_info = adapter.get_info();
        if require_hardware && adapter_info.device_type == wgpu::DeviceType::Cpu {
            return Err(format!(
                "only software adapter '{}' is available",
                adapter_info.name
            ));
        }

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("electrostatic-cat compute device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults(),
            ..Default::default()
        }))
        .map_err(|error| format!("could not create GPU device: {error}"))?;

        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flame parameters"),
            size: 80,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let points_size = config.points_per_frame as u64 * POINT_SIZE;
        let points = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("generated flame points"),
            size: points_size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("flame point readback"),
            size: points_size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("3D fractal flame compute shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("flame.wgsl").into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("fractal flame point generation"),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let bind_group_layout = pipeline.get_bind_group_layout(0);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("flame compute bindings"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: points.as_entire_binding(),
                },
            ],
        });

        Ok(Self {
            device,
            queue,
            pipeline,
            bind_group,
            params,
            points,
            readback,
            accumulator: FlameRenderer::with_config(config),
            config,
        })
    }

    pub(super) fn config(&self) -> RenderConfig {
        self.config
    }

    pub(super) fn render(&mut self, frame: &mut [u8], frame_number: u32) -> Result<(), String> {
        self.write_params(frame_number);

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fractal flame frame"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("generate flame points"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.dispatch_workgroups(
                (self.config.points_per_frame as u32).div_ceil(WORKGROUP_SIZE),
                1,
                1,
            );
        }
        encoder.copy_buffer_to_buffer(&self.points, 0, &self.readback, 0, self.points.size());
        let submission = self.queue.submit(Some(encoder.finish()));

        let slice = self.readback.slice(..);
        let (sender, receiver) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .map_err(|error| format!("GPU readback failed: {error}"))?;
        receiver
            .recv()
            .map_err(|error| format!("GPU readback callback failed: {error}"))?
            .map_err(|error| format!("GPU buffer mapping failed: {error}"))?;
        {
            let mapped = slice.get_mapped_range();
            self.accumulator.render_gpu_points(frame, &mapped);
        }
        self.readback.unmap();
        Ok(())
    }

    fn write_params(&self, frame_number: u32) {
        let time = frame_number as f32 / FRAME_RATE as f32;
        let camera = camera_at(time);
        let mut words = Vec::with_capacity(20);
        words.extend([
            time.to_bits(),
            self.config.points_per_frame as u32,
            self.config.width as u32,
            self.config.height as u32,
        ]);
        for vector in [camera.position, camera.right, camera.up, camera.forward] {
            words.extend(vector.into_iter().map(f32::to_bits));
            words.push(0);
        }
        let bytes: Vec<u8> = words.into_iter().flat_map(u32::to_ne_bytes).collect();
        self.queue.write_buffer(&self.params, 0, &bytes);
    }
}
