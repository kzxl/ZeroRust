mod pipeline;
mod preinit;
mod render;

pub use pipeline::{create_pipelines, create_pipelines_with_cache, PipelineBundle};
pub use preinit::{GpuInitTimings, GpuPreInit};
pub use render::{collect_sorted_layers, snap_quad_rect, RenderTimings};

use crate::text::{TexInstance, ATLAS_SIZE};
use pipeline::{GlobalsUniform, QuadInstance, VectorInstance};
use preinit::{
    backend_name, build_surface_config, default_instance_flags, load_or_create_pipeline_cache,
    open_device_with_cache, persist_pipeline_cache, request_best_adapter,
};
use std::collections::HashMap;
use wgpu::util::DeviceExt;
use zero_ui_core::ImageHandle;

pub(super) struct GpuImage {
    pub(super) texture: wgpu::Texture,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) mip_level_count: u32,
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
    last_globals: Option<(u32, u32, u32)>,
    quad_pipeline: wgpu::RenderPipeline,
    tex_pipeline: wgpu::RenderPipeline,
    glyph_pipeline: wgpu::RenderPipeline,
    vector_pipeline: wgpu::RenderPipeline,
    tex_bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    atlas_texture: wgpu::Texture,
    atlas_bind_group: wgpu::BindGroup,
    quad_vb: Option<(wgpu::Buffer, usize)>,
    text_vb: Option<(wgpu::Buffer, usize)>,
    image_vb: Option<(wgpu::Buffer, usize)>,
    vector_vb: Option<(wgpu::Buffer, usize)>,
    wire_vb: Option<(wgpu::Buffer, usize)>,
    quad_scratch: Vec<QuadInstance>,
    wire_scratch: Vec<QuadInstance>,
    text_scratch: Vec<TexInstance>,
    image_scratch: Vec<TexInstance>,
    vector_scratch: Vec<VectorInstance>,
    image_meta: Vec<ImageHandle>,
    layer_scratch: Vec<i16>,
    quad_ranges: Vec<std::ops::Range<u32>>,
    text_ranges: Vec<std::ops::Range<u32>>,
    image_ranges: Vec<std::ops::Range<u32>>,
    vector_ranges: Vec<std::ops::Range<u32>>,
    bucket_counts: Vec<u32>,
    bucket_offsets: Vec<u32>,
    text_order: Vec<usize>,
    image_order: Vec<usize>,
    vector_order: Vec<usize>,
    images: HashMap<ImageHandle, GpuImage>,
    next_image_id: u64,
    max_texture_dim: u32,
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
        let glyph_pipeline = pipelines.glyph_pipeline;
        let vector_pipeline = pipelines.vector_pipeline;

        let globals_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ZeroUI Globals"),
            contents: bytemuck::bytes_of(&GlobalsUniform {
                screen_size: [config.width as f32, config.height as f32],
                is_srgb: u32::from(config.format.is_srgb()),
                _pad: 0,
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
            label: Some("ZeroUI Image Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let glyph_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ZeroUI Glyph Nearest Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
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
            format: wgpu::TextureFormat::R8Unorm,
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
                    resource: wgpu::BindingResource::Sampler(&glyph_sampler),
                },
            ],
        });

        timings.total_ms = t_total.elapsed().as_secs_f64() * 1000.0;

        let initial_globals = (config.width, config.height, u32::from(config.format.is_srgb()));

        let max_texture_dim = device.limits().max_texture_dimension_2d.max(2048);

        Ok(Self {
            surface,
            device,
            queue,
            config,
            init_timings: timings,
            globals_buffer,
            globals_bind_group,
            last_globals: Some(initial_globals),
            quad_pipeline,
            tex_pipeline,
            glyph_pipeline,
            vector_pipeline,
            tex_bind_group_layout,
            sampler,
            atlas_texture,
            atlas_bind_group,
            quad_vb: None,
            text_vb: None,
            image_vb: None,
            vector_vb: None,
            wire_vb: None,
            quad_scratch: Vec::with_capacity(512),
            wire_scratch: Vec::with_capacity(128),
            text_scratch: Vec::with_capacity(2048),
            image_scratch: Vec::with_capacity(32),
            vector_scratch: Vec::with_capacity(128),
            image_meta: Vec::with_capacity(32),
            layer_scratch: Vec::with_capacity(8),
            quad_ranges: Vec::with_capacity(8),
            text_ranges: Vec::with_capacity(8),
            image_ranges: Vec::with_capacity(8),
            vector_ranges: Vec::with_capacity(8),
            bucket_counts: Vec::with_capacity(8),
            bucket_offsets: Vec::with_capacity(8),
            text_order: Vec::with_capacity(512),
            image_order: Vec::with_capacity(32),
            vector_order: Vec::with_capacity(128),
            images: HashMap::new(),
            next_image_id: 1,
            max_texture_dim,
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
        if width == 0 || height == 0 {
            return;
        }
        let expected_bytes = (width as usize).saturating_mul(height as usize).saturating_mul(4);
        if expected_bytes == 0 || bgra.len() < expected_bytes {
            return;
        }

        let mut owned_scaled: Option<Vec<u8>> = None;
        let mut w0 = width;
        let mut h0 = height;
        while w0 > self.max_texture_dim || h0 > self.max_texture_dim {
            let src_slice = owned_scaled.as_deref().unwrap_or(bgra);
            let (next_buf, nw, nh) = downsample_bgra_2x2(src_slice, w0, h0);
            w0 = nw;
            h0 = nh;
            owned_scaled = Some(next_buf);
        }
        let upload_bytes = owned_scaled.as_deref().unwrap_or(bgra);
        let mip_level_count = if w0 >= 512 || h0 >= 512 {
            ((w0.max(h0) as f32).log2().floor() as u32 + 1).min(3)
        } else {
            1
        };

        let reuse_existing = self.images.get(&handle).is_some_and(|img| {
            img.width == w0 && img.height == h0 && img.mip_level_count == mip_level_count
        });

        let write_all_mips = |texture: &wgpu::Texture| {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                upload_bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w0 * 4),
                    rows_per_image: Some(h0),
                },
                wgpu::Extent3d {
                    width: w0,
                    height: h0,
                    depth_or_array_layers: 1,
                },
            );

            if mip_level_count > 1 {
                let mut cur_w = w0;
                let mut cur_h = h0;
                let mut prev: Vec<u8> = Vec::new();
                for level in 1..mip_level_count {
                    let src_slice = if level == 1 {
                        upload_bytes
                    } else {
                        prev.as_slice()
                    };
                    let (next_buf, nw, nh) = downsample_bgra_2x2(src_slice, cur_w, cur_h);
                    self.queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture,
                            mip_level: level,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        &next_buf,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(nw * 4),
                            rows_per_image: Some(nh),
                        },
                        wgpu::Extent3d {
                            width: nw,
                            height: nh,
                            depth_or_array_layers: 1,
                        },
                    );
                    prev = next_buf;
                    cur_w = nw;
                    cur_h = nh;
                }
            }
        };

        if reuse_existing {
            if let Some(existing) = self.images.get(&handle) {
                write_all_mips(&existing.texture);
            }
            return;
        }

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ZeroImage Texture"),
            size: wgpu::Extent3d {
                width: w0,
                height: h0,
                depth_or_array_layers: 1,
            },
            mip_level_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        write_all_mips(&texture);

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
                texture,
                bind_group,
                width: w0,
                height: h0,
                mip_level_count,
            },
        );
    }

    pub fn remove_image(&mut self, handle: ImageHandle) {
        self.images.remove(&handle);
    }
}

/// 2x2 box-filter downsampler for BGRA8 mipmap generation.
pub fn downsample_bgra_2x2(src: &[u8], w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    let w_u = w.max(1) as usize;
    let h_u = h.max(1) as usize;
    let nw = (w_u / 2).max(1);
    let nh = (h_u / 2).max(1);
    let mut dst = vec![0u8; nw * nh * 4];
    let src_row_stride = w_u * 4;
    if src.len() < h_u.saturating_mul(src_row_stride) {
        return (dst, nw as u32, nh as u32);
    }
    if w_u >= 2 && h_u >= 2 {
        for ny in 0..nh {
            let sy = ny * 2;
            let row0 = &src[sy * src_row_stride..(sy + 1) * src_row_stride];
            let row1 = &src[(sy + 1) * src_row_stride..(sy + 2) * src_row_stride];
            let dst_row = &mut dst[ny * nw * 4..(ny + 1) * nw * 4];
            for ((p0, p1), out) in row0
                .as_chunks::<8>()
                .0
                .iter()
                .zip(row1.as_chunks::<8>().0.iter())
                .zip(dst_row.as_chunks_mut::<4>().0.iter_mut())
            {
                for c in 0..4 {
                    let sum = u16::from(p0[c])
                        + u16::from(p0[c + 4])
                        + u16::from(p1[c])
                        + u16::from(p1[c + 4])
                        + 2;
                    out[c] = (sum >> 2) as u8;
                }
            }
        }
        return (dst, nw as u32, nh as u32);
    }
    for ny in 0..nh {
        let sy0 = (ny * 2).min(h_u - 1);
        let sy1 = (sy0 + 1).min(h_u - 1);
        let row0 = &src[sy0 * src_row_stride..(sy0 + 1) * src_row_stride];
        let row1 = &src[sy1 * src_row_stride..(sy1 + 1) * src_row_stride];
        let dst_row = &mut dst[ny * nw * 4..(ny + 1) * nw * 4];
        for nx in 0..nw {
            let sx0 = (nx * 2).min(w_u - 1) * 4;
            let sx1 = (nx * 2 + 1).min(w_u - 1) * 4;
            let out_i = nx * 4;
            for c in 0..4 {
                let sum = u16::from(row0[sx0 + c])
                    + u16::from(row0[sx1 + c])
                    + u16::from(row1[sx0 + c])
                    + u16::from(row1[sx1 + c])
                    + 2;
                dst_row[out_i + c] = (sum >> 2) as u8;
            }
        }
    }
    (dst, nw as u32, nh as u32)
}
