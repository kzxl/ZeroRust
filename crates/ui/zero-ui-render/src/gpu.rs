use crate::text::{TexInstance, TextEngine, ATLAS_SIZE};
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use wgpu::util::DeviceExt;
use zero_ui_core::{Color, DrawList, ImageHandle};

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct GlobalsUniform {
    screen_size: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct QuadInstance {
    rect: [f32; 4],
    bg_color: [f32; 4],
    border_color: [f32; 4],
    clip_rect: [f32; 4],
    params: [f32; 4],
}

struct GpuImage {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RenderTimings {
    pub acquire_ms: f64,
    pub quad_prep_ms: f64,
    pub text_layout_ms: f64,
    pub atlas_upload_ms: f64,
    pub gpu_submit_ms: f64,
    pub present_ms: f64,
    pub quad_count: usize,
    pub text_instance_count: usize,
    pub atlas_uploaded: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct GpuInitTimings {
    pub backend: &'static str,
    pub instance_ms: f64,
    pub adapter_ms: f64,
    pub device_ms: f64,
    pub surface_ms: f64,
    pub pipeline_ms: f64,
    pub total_ms: f64,
    pub preinit_used: bool,
    pub cache_hit: bool,
}

impl Default for GpuInitTimings {
    fn default() -> Self {
        Self {
            backend: "None",
            instance_ms: 0.0,
            adapter_ms: 0.0,
            device_ms: 0.0,
            surface_ms: 0.0,
            pipeline_ms: 0.0,
            total_ms: 0.0,
            preinit_used: false,
            cache_hit: false,
        }
    }
}

pub struct GpuPreInit {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline_cache: Option<wgpu::PipelineCache>,
    pipelines: PipelineBundle,
    pipeline_format: wgpu::TextureFormat,
    timings: GpuInitTimings,
}

fn backend_name(b: wgpu::Backend) -> &'static str {
    match b {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Dx12 => "Dx12",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::Gl => "Gl",
        wgpu::Backend::BrowserWebGpu => "WebGpu",
        wgpu::Backend::Empty => "Empty",
    }
}

fn default_backends() -> wgpu::Backends {
    if cfg!(target_os = "windows") {
        // Vulkan-first on Windows preserves lower iGPU RAM (~245 MB), PipelineCache support,
        // and faster Present latency; `GpuPreInit` falls back to PRIMARY (DX12/WARP) if unavailable.
        wgpu::Backends::VULKAN
    } else {
        wgpu::Backends::PRIMARY
    }
}

fn default_instance_flags() -> wgpu::InstanceFlags {
    if cfg!(debug_assertions) {
        wgpu::InstanceFlags::debugging()
    } else {
        wgpu::InstanceFlags::DISCARD_HAL_LABELS
    }
}

fn request_best_adapter(
    instance: &wgpu::Instance,
    compatible_surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, String> {
    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface,
        force_fallback_adapter: false,
    }))
    .or_else(|| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface,
            force_fallback_adapter: true,
        }))
    })
    .ok_or_else(|| "No compatible GPU adapter found (including software fallback)".to_string())
}

fn open_device_with_cache(
    adapter: &wgpu::Adapter,
) -> Result<(wgpu::Device, wgpu::Queue, bool), String> {
    let supports_cache = adapter.features().contains(wgpu::Features::PIPELINE_CACHE);
    let required_features = if supports_cache {
        wgpu::Features::PIPELINE_CACHE
    } else {
        wgpu::Features::empty()
    };
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("ZeroUI Device"),
            required_features,
            required_limits: wgpu::Limits::default(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .map_err(|e| format!("Failed to request GPU device: {e}"))?;
    Ok((device, queue, supports_cache))
}

fn load_or_create_pipeline_cache(
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    supports_cache: bool,
) -> (Option<wgpu::PipelineCache>, std::path::PathBuf, bool) {
    let info = adapter.get_info();
    let cache_path = std::env::temp_dir().join(format!(
        "zeroui_pipeline_cache_{:04x}_{:04x}.bin",
        info.vendor, info.device
    ));
    if !supports_cache {
        return (None, cache_path, false);
    }
    let cached_bytes = std::fs::read(&cache_path).ok();
    let cache_hit = cached_bytes.as_ref().is_some_and(|b| !b.is_empty());
    let desc = wgpu::PipelineCacheDescriptor {
        label: Some("ZeroUI Pipeline Cache"),
        data: cached_bytes.as_deref(),
        fallback: true,
    };
    // Safety: `fallback: true` allows wgpu to ignore incompatible blobs safely.
    let cache = unsafe { device.create_pipeline_cache(&desc) };
    (Some(cache), cache_path, cache_hit)
}

fn persist_pipeline_cache(cache: Option<&wgpu::PipelineCache>, cache_path: &std::path::Path) {
    if let Some(pc) = cache {
        if let Some(data) = pc.get_data() {
            if !data.is_empty() {
                let _ = std::fs::write(cache_path, data);
            }
        }
    }
}

impl GpuPreInit {
    /// Warms GPU instance, Vulkan/Primary adapter, device, and cached pipelines off the UI thread.
    pub fn start() -> Option<Self> {
        let t_inst = std::time::Instant::now();
        let mut instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: default_backends(),
            flags: default_instance_flags(),
            ..Default::default()
        });
        let mut instance_ms = t_inst.elapsed().as_secs_f64() * 1000.0;

        let t_adap = std::time::Instant::now();
        let adapter = if let Some(hw) = pollster::block_on(instance.request_adapter(
            &wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
            },
        )) {
            hw
        } else {
            let t_fb_inst = std::time::Instant::now();
            instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::PRIMARY,
                flags: default_instance_flags(),
                ..Default::default()
            });
            instance_ms += t_fb_inst.elapsed().as_secs_f64() * 1000.0;
            request_best_adapter(&instance, None).ok()?
        };
        let adapter_ms = t_adap.elapsed().as_secs_f64() * 1000.0;
        let backend = backend_name(adapter.get_info().backend);

        let t_dev = std::time::Instant::now();
        let (device, queue, supports_cache) = open_device_with_cache(&adapter).ok()?;
        let device_ms = t_dev.elapsed().as_secs_f64() * 1000.0;

        let t_pipe = std::time::Instant::now();
        let (pipeline_cache, cache_path, cache_hit) =
            load_or_create_pipeline_cache(&adapter, &device, supports_cache);
        let pipeline_format = wgpu::TextureFormat::Bgra8UnormSrgb;
        let pipelines =
            create_pipelines_with_cache(&device, pipeline_format, pipeline_cache.as_ref());
        persist_pipeline_cache(pipeline_cache.as_ref(), &cache_path);
        let pipeline_ms = t_pipe.elapsed().as_secs_f64() * 1000.0;

        Some(Self {
            instance,
            adapter,
            device,
            queue,
            pipeline_cache,
            pipelines,
            pipeline_format,
            timings: GpuInitTimings {
                backend,
                instance_ms,
                adapter_ms,
                device_ms,
                surface_ms: 0.0,
                pipeline_ms,
                total_ms: instance_ms + adapter_ms + device_ms + pipeline_ms,
                preinit_used: true,
                cache_hit,
            },
        })
    }
}

pub struct PipelineBundle {
    pub globals_bgl: wgpu::BindGroupLayout,
    pub tex_bind_group_layout: wgpu::BindGroupLayout,
    pub quad_pipeline: wgpu::RenderPipeline,
    pub tex_pipeline: wgpu::RenderPipeline,
}

fn srgb_channel_to_linear(c: f32) -> f64 {
    let c = c.clamp(0.0, 1.0) as f64;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Collects sorted unique `z_index` layers across quads, images, and texts.
pub fn collect_sorted_layers(draw_list: &DrawList, out: &mut Vec<i16>) {
    out.clear();
    out.extend_from_slice(&draw_list.quad_layers);
    out.extend_from_slice(&draw_list.image_layers);
    out.extend_from_slice(&draw_list.text_layers);
    out.sort_unstable();
    out.dedup();
}

/// Compile `shader.wgsl` and create both production render pipelines and layouts.
pub fn create_pipelines(device: &wgpu::Device, format: wgpu::TextureFormat) -> PipelineBundle {
    create_pipelines_with_cache(device, format, None)
}

/// Compile `shader.wgsl` with an optional `wgpu::PipelineCache`.
pub fn create_pipelines_with_cache(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    cache: Option<&wgpu::PipelineCache>,
) -> PipelineBundle {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ZeroUI SDF Shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
    });

    let globals_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Globals BGL"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });

    let tex_bind_group_layout =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Tex BGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

    let quad_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Quad Pipeline Layout"),
        bind_group_layouts: &[&globals_bgl],
        push_constant_ranges: &[],
    });

    let quad_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ZeroUI SDF Quad Pipeline"),
        layout: Some(&quad_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_quad"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<QuadInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4,
                    2 => Float32x4,
                    3 => Float32x4,
                    4 => Float32x4
                ],
            }],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_quad"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache,
    });

    let tex_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Tex Pipeline Layout"),
        bind_group_layouts: &[&globals_bgl, &tex_bind_group_layout],
        push_constant_ranges: &[],
    });

    let tex_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ZeroUI Texture Pipeline"),
        layout: Some(&tex_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_tex"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<TexInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4,
                    2 => Float32x4,
                    3 => Float32x4,
                    4 => Uint32
                ],
            }],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_tex"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache,
    });

    PipelineBundle {
        globals_bgl,
        tex_bind_group_layout,
        quad_pipeline,
        tex_pipeline,
    }
}

/// Instanced wgpu GPU renderer: renders rounded rects/borders in 1 draw call,
/// uploads zero-image BGRA32 buffers directly without swizzling, and draws cosmic-text glyphs.
pub struct GpuRenderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    init_timings: GpuInitTimings,
    globals_buffer: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,
    quad_pipeline: wgpu::RenderPipeline,
    tex_pipeline: wgpu::RenderPipeline,
    tex_bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    atlas_texture: wgpu::Texture,
    atlas_bind_group: wgpu::BindGroup,
    quad_vb: Option<(wgpu::Buffer, usize)>,
    text_vb: Option<(wgpu::Buffer, usize)>,
    wire_vb: Option<(wgpu::Buffer, usize)>,
    quad_scratch: Vec<QuadInstance>,
    wire_scratch: Vec<QuadInstance>,
    text_scratch: Vec<TexInstance>,
    layer_scratch: Vec<i16>,
    quad_ranges: Vec<(i16, std::ops::Range<u32>)>,
    text_ranges: Vec<(i16, std::ops::Range<u32>)>,
    images: HashMap<ImageHandle, GpuImage>,
    next_image_id: u64,
}

fn upload_instances<T: Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    slot: &mut Option<(wgpu::Buffer, usize)>,
    label: &str,
    data: &[T],
) -> bool {
    if data.is_empty() {
        return false;
    }
    let bytes: &[u8] = bytemuck::cast_slice(data);
    let need = bytes.len();
    let can_reuse = slot.as_ref().is_some_and(|(_, cap)| need <= *cap);
    if can_reuse {
        if let Some((ref buf, _)) = slot {
            queue.write_buffer(buf, 0, bytes);
        }
    } else {
        let cap = need.next_power_of_two().max(4096);
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: cap as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buf, 0, bytes);
        *slot = Some((buf, cap));
    }
    true
}

fn build_surface_config(
    caps: &wgpu::SurfaceCapabilities,
    width: u32,
    height: u32,
    vsync: bool,
) -> (wgpu::TextureFormat, wgpu::SurfaceConfiguration) {
    let format = caps
        .formats
        .iter()
        .copied()
        .find(|f| f.is_srgb())
        .unwrap_or(caps.formats[0]);

    let present_mode = if vsync {
        wgpu::PresentMode::AutoVsync
    } else if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
        wgpu::PresentMode::Immediate
    } else if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
        wgpu::PresentMode::Mailbox
    } else {
        wgpu::PresentMode::AutoNoVsync
    };

    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: width.max(1),
        height: height.max(1),
        present_mode,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
        desired_maximum_frame_latency: if vsync { 2 } else { 3 },
    };
    (format, config)
}

impl GpuRenderer {
    pub fn new(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        Self::new_with_vsync(target, width, height, true)
    }

    pub fn new_with_vsync(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
        vsync: bool,
    ) -> Result<Self, String> {
        Self::from_preinit(None, target, width, height, vsync)
    }

    pub fn from_preinit(
        preinit: Option<GpuPreInit>,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
        vsync: bool,
    ) -> Result<Self, String> {
        let t_total = std::time::Instant::now();
        let target = target.into();

        let (surface, adapter, device, queue, pipelines, config, mut timings) =
            if let Some(p) = preinit {
                let t_surf = std::time::Instant::now();
                let surface = p
                    .instance
                    .create_surface(target)
                    .map_err(|e| format!("Failed to create wgpu surface: {e}"))?;
                let caps = surface.get_capabilities(&p.adapter);
                if caps.formats.is_empty() {
                    return Err("Pre-initialized GPU adapter is incompatible with window surface"
                        .to_string());
                }
                let (format, config) = build_surface_config(&caps, width, height, vsync);
                surface.configure(&p.device, &config);
                let surface_ms = t_surf.elapsed().as_secs_f64() * 1000.0;

                let mut timings = p.timings;
                timings.surface_ms = surface_ms;
                let pipelines = if format == p.pipeline_format {
                    p.pipelines
                } else {
                    let t_pipe = std::time::Instant::now();
                    let rebuilt = create_pipelines_with_cache(
                        &p.device,
                        format,
                        p.pipeline_cache.as_ref(),
                    );
                    timings.pipeline_ms += t_pipe.elapsed().as_secs_f64() * 1000.0;
                    rebuilt
                };
                (
                    surface,
                    p.adapter,
                    p.device,
                    p.queue,
                    pipelines,
                    config,
                    timings,
                )
            } else {
                let t_inst = std::time::Instant::now();
                let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                    backends: wgpu::Backends::PRIMARY,
                    flags: default_instance_flags(),
                    ..Default::default()
                });
                let instance_ms = t_inst.elapsed().as_secs_f64() * 1000.0;

                let t_surf = std::time::Instant::now();
                let surface = instance
                    .create_surface(target)
                    .map_err(|e| format!("Failed to create wgpu surface: {e}"))?;
                let surface_create_ms = t_surf.elapsed().as_secs_f64() * 1000.0;

                let t_adap = std::time::Instant::now();
                let adapter = request_best_adapter(&instance, Some(&surface))?;
                let adapter_ms = t_adap.elapsed().as_secs_f64() * 1000.0;
                let backend = backend_name(adapter.get_info().backend);

                let t_dev = std::time::Instant::now();
                let (device, queue, supports_cache) = open_device_with_cache(&adapter)?;
                let device_ms = t_dev.elapsed().as_secs_f64() * 1000.0;

                let t_cfg = std::time::Instant::now();
                let caps = surface.get_capabilities(&adapter);
                let (format, config) = build_surface_config(&caps, width, height, vsync);
                surface.configure(&device, &config);
                let surface_ms = surface_create_ms + t_cfg.elapsed().as_secs_f64() * 1000.0;

                let t_pipe = std::time::Instant::now();
                let (pipeline_cache, cache_path, cache_hit) =
                    load_or_create_pipeline_cache(&adapter, &device, supports_cache);
                let pipelines =
                    create_pipelines_with_cache(&device, format, pipeline_cache.as_ref());
                persist_pipeline_cache(pipeline_cache.as_ref(), &cache_path);
                let pipeline_ms = t_pipe.elapsed().as_secs_f64() * 1000.0;

                let timings = GpuInitTimings {
                    backend,
                    instance_ms,
                    adapter_ms,
                    device_ms,
                    surface_ms,
                    pipeline_ms,
                    total_ms: 0.0,
                    preinit_used: false,
                    cache_hit,
                };
                (surface, adapter, device, queue, pipelines, config, timings)
            };

        let _ = adapter;
        let globals_bgl = pipelines.globals_bgl;
        let tex_bind_group_layout = pipelines.tex_bind_group_layout;
        let quad_pipeline = pipelines.quad_pipeline;
        let tex_pipeline = pipelines.tex_pipeline;

        let globals_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ZeroUI Globals"),
            contents: bytemuck::bytes_of(&GlobalsUniform {
                screen_size: [config.width as f32, config.height as f32],
                _pad: [0.0; 2],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Globals BG"),
            layout: &globals_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buffer.as_entire_binding(),
            }],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ZeroUI Linear Sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let atlas_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ZeroUI Glyph Atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        let atlas_view = atlas_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let atlas_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Atlas BG"),
            layout: &tex_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        timings.total_ms = t_total.elapsed().as_secs_f64() * 1000.0;

        Ok(Self {
            surface,
            device,
            queue,
            config,
            init_timings: timings,
            globals_buffer,
            globals_bind_group,
            quad_pipeline,
            tex_pipeline,
            tex_bind_group_layout,
            sampler,
            atlas_texture,
            atlas_bind_group,
            quad_vb: None,
            text_vb: None,
            wire_vb: None,
            quad_scratch: Vec::with_capacity(512),
            wire_scratch: Vec::with_capacity(128),
            text_scratch: Vec::with_capacity(2048),
            layer_scratch: Vec::with_capacity(8),
            quad_ranges: Vec::with_capacity(8),
            text_ranges: Vec::with_capacity(8),
            images: HashMap::new(),
            next_image_id: 1,
        })
    }

    pub fn init_timings(&self) -> GpuInitTimings {
        self.init_timings
    }

    pub fn present_mode_name(&self) -> &'static str {
        match self.config.present_mode {
            wgpu::PresentMode::Immediate => "Immediate",
            wgpu::PresentMode::Mailbox => "Mailbox",
            wgpu::PresentMode::Fifo => "Fifo",
            wgpu::PresentMode::FifoRelaxed => "FifoRelaxed",
            wgpu::PresentMode::AutoVsync => "AutoVsync",
            wgpu::PresentMode::AutoNoVsync => "AutoNoVsync",
        }
    }

    pub fn wait_idle(&self) {
        self.device.poll(wgpu::Maintain::Wait);
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    /// Uploads a BGRA32 pixel buffer directly from `zero-image` without CPU swizzling.
    pub fn upload_bgra_image(&mut self, width: u32, height: u32, bgra: &[u8]) -> ImageHandle {
        let id = self.next_image_id;
        self.next_image_id += 1;
        let handle = ImageHandle(id);
        self.upload_bgra_with_handle(handle, width, height, bgra);
        handle
    }

    pub fn upload_bgra_with_handle(
        &mut self,
        handle: ImageHandle,
        width: u32,
        height: u32,
        bgra: &[u8],
    ) {

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ZeroImage Texture"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bgra,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
        );

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ZeroImage BG"),
            layout: &self.tex_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        self.images.insert(
            handle,
            GpuImage {
                _texture: texture,
                bind_group,
            },
        );
    }

    pub fn remove_image(&mut self, handle: ImageHandle) {
        self.images.remove(&handle);
    }

    pub fn render(
        &mut self,
        draw_list: &DrawList,
        text_engine: &mut TextEngine,
        clear_color: Color,
        scale_factor: f32,
    ) -> Result<(), String> {
        self.render_profiled(draw_list, text_engine, clear_color, scale_factor)
            .map(|_| ())
    }

    pub fn render_profiled(
        &mut self,
        draw_list: &DrawList,
        text_engine: &mut TextEngine,
        clear_color: Color,
        scale_factor: f32,
    ) -> Result<RenderTimings, String> {
        let mut timings = RenderTimings::default();
        let t_acquire = std::time::Instant::now();
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return Ok(timings);
            }
            Err(e) => return Err(format!("Surface error: {e}")),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        timings.acquire_ms = t_acquire.elapsed().as_secs_f64() * 1000.0;

        let t_quad = std::time::Instant::now();
        let scale = scale_factor.max(0.5);
        self.queue.write_buffer(
            &self.globals_buffer,
            0,
            bytemuck::bytes_of(&GlobalsUniform {
                screen_size: [self.config.width as f32, self.config.height as f32],
                _pad: [0.0; 2],
            }),
        );

        self.quad_scratch.clear();
        self.quad_ranges.clear();
        self.text_ranges.clear();

        let make_quad = |q: &zero_ui_core::QuadCmd| QuadInstance {
            rect: [q.rect.x * scale, q.rect.y * scale, q.rect.w * scale, q.rect.h * scale],
            bg_color: q.bg_color.to_array(),
            border_color: q.border_color.to_array(),
            clip_rect: [
                q.clip_rect.x * scale,
                q.clip_rect.y * scale,
                q.clip_rect.w * scale,
                q.clip_rect.h * scale,
            ],
            params: [q.corner_radius * scale, q.border_width * scale, 0.0, 0.0],
        };

        let layered = draw_list.has_layers
            && draw_list.quad_layers.len() == draw_list.quads.len()
            && draw_list.text_layers.len() == draw_list.texts.len();

        if layered {
            collect_sorted_layers(draw_list, &mut self.layer_scratch);
            for &layer_z in &self.layer_scratch {
                let start = self.quad_scratch.len() as u32;
                for (q, &qz) in draw_list.quads.iter().zip(draw_list.quad_layers.iter()) {
                    if qz == layer_z {
                        self.quad_scratch.push(make_quad(q));
                    }
                }
                let end = self.quad_scratch.len() as u32;
                if end > start {
                    self.quad_ranges.push((layer_z, start..end));
                }
            }
        } else {
            self.quad_scratch.extend(draw_list.quads.iter().map(make_quad));
        }

        self.wire_scratch.clear();
        self.wire_scratch.extend(draw_list.wireframes.iter().map(|q| QuadInstance {
            rect: [q.rect.x * scale, q.rect.y * scale, q.rect.w * scale, q.rect.h * scale],
            bg_color: q.bg_color.to_array(),
            border_color: q.border_color.to_array(),
            clip_rect: [
                q.clip_rect.x * scale,
                q.clip_rect.y * scale,
                q.clip_rect.w * scale,
                q.clip_rect.h * scale,
            ],
            params: [0.0, 1.0, 0.0, 0.0],
        }));
        timings.quad_count = self.quad_scratch.len();
        timings.quad_prep_ms = t_quad.elapsed().as_secs_f64() * 1000.0;

        let t_text = std::time::Instant::now();
        self.text_scratch.clear();
        if layered {
            for &layer_z in &self.layer_scratch {
                let start = self.text_scratch.len() as u32;
                for (t, &tz) in draw_list.texts.iter().zip(draw_list.text_layers.iter()) {
                    if tz == layer_z {
                        text_engine.layout_text_instances(t, scale, &mut self.text_scratch);
                    }
                }
                let end = self.text_scratch.len() as u32;
                if end > start {
                    self.text_ranges.push((layer_z, start..end));
                }
            }
        } else {
            for t in &draw_list.texts {
                text_engine.layout_text_instances(t, scale, &mut self.text_scratch);
            }
        }
        timings.text_instance_count = self.text_scratch.len();
        timings.text_layout_ms = t_text.elapsed().as_secs_f64() * 1000.0;

        let t_atlas = std::time::Instant::now();
        if let Some(slice) = text_engine.take_dirty_atlas_rect() {
            timings.atlas_uploaded = true;
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.atlas_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: slice.y_offset,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                slice.bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ATLAS_SIZE * 4),
                    rows_per_image: Some(slice.height),
                },
                wgpu::Extent3d {
                    width: ATLAS_SIZE,
                    height: slice.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        timings.atlas_upload_ms = t_atlas.elapsed().as_secs_f64() * 1000.0;

        let t_submit = std::time::Instant::now();
        let has_quads = upload_instances(
            &self.device,
            &self.queue,
            &mut self.quad_vb,
            "Quad VB",
            &self.quad_scratch,
        );
        let has_wires = upload_instances(
            &self.device,
            &self.queue,
            &mut self.wire_vb,
            "Wire VB",
            &self.wire_scratch,
        );
        let has_texts = upload_instances(
            &self.device,
            &self.queue,
            &mut self.text_vb,
            "Text VB",
            &self.text_scratch,
        );

        let img_vbs: Vec<(ImageHandle, i16, wgpu::Buffer)> = draw_list
            .images
            .iter()
            .enumerate()
            .filter_map(|(i, img)| {
                if !self.images.contains_key(&img.handle) {
                    return None;
                }
                let layer_z = draw_list.image_layers.get(i).copied().unwrap_or(0);
                let inst = TexInstance {
                    rect: [
                        img.rect.x * scale,
                        img.rect.y * scale,
                        img.rect.w * scale,
                        img.rect.h * scale,
                    ],
                    uv_rect: img.uv_rect,
                    tint: img.tint.to_array(),
                    clip_rect: [
                        img.clip_rect.x * scale,
                        img.clip_rect.y * scale,
                        img.clip_rect.w * scale,
                        img.clip_rect.h * scale,
                    ],
                    mode: 0,
                    _pad: [0; 3],
                };
                let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Image VB"),
                    contents: bytemuck::bytes_of(&inst),
                    usage: wgpu::BufferUsages::VERTEX,
                });
                Some((img.handle, layer_z, vb))
            })
            .collect();

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ZeroUI Frame Encoder"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ZeroUI Main Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(if self.config.format.is_srgb() {
                            wgpu::Color {
                                r: srgb_channel_to_linear(clear_color.r),
                                g: srgb_channel_to_linear(clear_color.g),
                                b: srgb_channel_to_linear(clear_color.b),
                                a: 1.0,
                            }
                        } else {
                            wgpu::Color {
                                r: clear_color.r as f64,
                                g: clear_color.g as f64,
                                b: clear_color.b as f64,
                                a: 1.0,
                            }
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            if layered {
                for &layer_z in &self.layer_scratch {
                    if has_quads {
                        if let Some((ref vb, _)) = self.quad_vb {
                            for (rz, range) in &self.quad_ranges {
                                if *rz == layer_z {
                                    pass.set_pipeline(&self.quad_pipeline);
                                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                                    pass.set_vertex_buffer(0, vb.slice(..));
                                    pass.draw(0..6, range.clone());
                                }
                            }
                        }
                    }
                    for (handle, iz, vb) in &img_vbs {
                        if *iz == layer_z {
                            if let Some(gpu_img) = self.images.get(handle) {
                                pass.set_pipeline(&self.tex_pipeline);
                                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                                pass.set_bind_group(1, &gpu_img.bind_group, &[]);
                                pass.set_vertex_buffer(0, vb.slice(..));
                                pass.draw(0..6, 0..1);
                            }
                        }
                    }
                    if has_texts {
                        if let Some((ref vb, _)) = self.text_vb {
                            for (rz, range) in &self.text_ranges {
                                if *rz == layer_z {
                                    pass.set_pipeline(&self.tex_pipeline);
                                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                                    pass.set_bind_group(1, &self.atlas_bind_group, &[]);
                                    pass.set_vertex_buffer(0, vb.slice(..));
                                    pass.draw(0..6, range.clone());
                                }
                            }
                        }
                    }
                }
            } else {
                if has_quads {
                    if let Some((ref vb, _)) = self.quad_vb {
                        pass.set_pipeline(&self.quad_pipeline);
                        pass.set_bind_group(0, &self.globals_bind_group, &[]);
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.draw(0..6, 0..self.quad_scratch.len() as u32);
                    }
                }

                for (handle, _, vb) in &img_vbs {
                    if let Some(gpu_img) = self.images.get(handle) {
                        pass.set_pipeline(&self.tex_pipeline);
                        pass.set_bind_group(0, &self.globals_bind_group, &[]);
                        pass.set_bind_group(1, &gpu_img.bind_group, &[]);
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.draw(0..6, 0..1);
                    }
                }

                if has_texts {
                    if let Some((ref vb, _)) = self.text_vb {
                        pass.set_pipeline(&self.tex_pipeline);
                        pass.set_bind_group(0, &self.globals_bind_group, &[]);
                        pass.set_bind_group(1, &self.atlas_bind_group, &[]);
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.draw(0..6, 0..self.text_scratch.len() as u32);
                    }
                }
            }

            if has_wires {
                if let Some((ref vb, _)) = self.wire_vb {
                    pass.set_pipeline(&self.quad_pipeline);
                    pass.set_bind_group(0, &self.globals_bind_group, &[]);
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.draw(0..6, 0..self.wire_scratch.len() as u32);
                }
            }
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        timings.gpu_submit_ms = t_submit.elapsed().as_secs_f64() * 1000.0;

        let t_present = std::time::Instant::now();
        frame.present();
        timings.present_ms = t_present.elapsed().as_secs_f64() * 1000.0;
        Ok(timings)
    }
}
