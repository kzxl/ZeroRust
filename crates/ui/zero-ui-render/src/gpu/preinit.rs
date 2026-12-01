use super::pipeline::{create_pipelines_with_cache, PipelineBundle};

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
    pub(super) instance: wgpu::Instance,
    pub(super) adapter: wgpu::Adapter,
    pub(super) device: wgpu::Device,
    pub(super) queue: wgpu::Queue,
    pub(super) pipeline_cache: Option<wgpu::PipelineCache>,
    pub(super) pipelines: PipelineBundle,
    pub(super) pipeline_format: wgpu::TextureFormat,
    pub(super) timings: GpuInitTimings,
}

pub(super) fn backend_name(b: wgpu::Backend) -> &'static str {
    match b {
        wgpu::Backend::Vulkan => "Vulkan",
        wgpu::Backend::Dx12 => "Dx12",
        wgpu::Backend::Metal => "Metal",
        wgpu::Backend::Gl => "Gl",
        wgpu::Backend::BrowserWebGpu => "WebGpu",
        wgpu::Backend::Empty => "Empty",
    }
}

pub(super) fn default_backends() -> wgpu::Backends {
    if cfg!(target_os = "windows") {
        // Vulkan-first on Windows preserves lower iGPU RAM (~245 MB), PipelineCache support,
        // and faster Present latency; `GpuPreInit` falls back to PRIMARY (DX12/WARP) if unavailable.
        wgpu::Backends::VULKAN
    } else {
        wgpu::Backends::PRIMARY
    }
}

pub(super) fn default_instance_flags() -> wgpu::InstanceFlags {
    if cfg!(debug_assertions) {
        wgpu::InstanceFlags::debugging()
    } else {
        wgpu::InstanceFlags::DISCARD_HAL_LABELS
    }
}

pub(super) fn request_best_adapter(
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

pub(super) fn open_device_with_cache(
    adapter: &wgpu::Adapter,
) -> Result<(wgpu::Device, wgpu::Queue, bool), String> {
    let supports_cache = adapter.features().contains(wgpu::Features::PIPELINE_CACHE);
    let required_features = if supports_cache {
        wgpu::Features::PIPELINE_CACHE
    } else {
        wgpu::Features::empty()
    };
    let limits = wgpu::Limits {
        max_texture_dimension_2d: adapter.limits().max_texture_dimension_2d,
        ..wgpu::Limits::default()
    };
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("ZeroUI Device"),
            required_features,
            required_limits: limits,
            memory_hints: wgpu::MemoryHints::MemoryUsage,
        },
        None,
    ))
    .map_err(|e| format!("Failed to request GPU device: {e}"))?;
    Ok((device, queue, supports_cache))
}

pub(super) fn load_or_create_pipeline_cache(
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    supports_cache: bool,
) -> (Option<wgpu::PipelineCache>, std::path::PathBuf, bool) {
    let info = adapter.get_info();
    let cache_path = std::env::temp_dir().join(format!(
        "zeroui_pipeline_cache_v7_{:04x}_{:04x}.bin",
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

pub(super) fn persist_pipeline_cache(cache: Option<&wgpu::PipelineCache>, cache_path: &std::path::Path) {
    if let Some(pc) = cache {
        if let Some(data) = pc.get_data() {
            if !data.is_empty() {
                let _ = std::fs::write(cache_path, data);
            }
        }
    }
}

pub(super) fn build_surface_config(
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
