pub mod gpu;
pub mod text;

pub use gpu::{GpuRenderer, RenderTimings};
pub use text::TextEngine;

#[cfg(test)]
mod tests {
    use super::*;
    use zero_ui_core::{Rect, TextCmd, TextMeasurer, ZTheme};

    #[test]
    fn text_engine_measures_and_rasterizes_vietnamese_glyphs() {
        let mut engine = TextEngine::new();
        let (w, h) = engine.measure("Trạm Quan Sát Ảnh", 14.0, true, false, None);
        assert!(w > 20.0);
        assert!(h >= 16.0);

        let cmd = TextCmd {
            rect: Rect::new(10.0, 10.0, w, h),
            text: "ZView GPU 120fps".to_string(),
            color: ZTheme::clean_light().text_primary,
            font_size: 14.0,
            bold: false,
            mono: true,
            clip_rect: Rect::new(0.0, 0.0, 800.0, 600.0),
        };
        let mut instances = Vec::new();
        engine.layout_text_instances(&cmd, 1.0, &mut instances);
        assert!(!instances.is_empty());
        assert!(engine.take_dirty_atlas().is_some());
    }

    #[test]
    fn wgsl_shader_compiles_with_zero_validation_errors() {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            }))
        })
        .expect("headless GPU or WARP adapter should be available for WGSL validation");

        let (device, _queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("ZeroUI Headless Validation Device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .expect("headless GPU device request should succeed");

        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let _pipelines = gpu::create_pipelines(&device, wgpu::TextureFormat::Bgra8UnormSrgb);
        let validation_err = pollster::block_on(device.pop_error_scope());
        assert!(
            validation_err.is_none(),
            "WGSL/pipeline validation error detected: {validation_err:?}"
        );
    }

    #[test]
    fn text_engine_caches_measurement_and_shaping() {
        let mut engine = TextEngine::new();
        let d1 = engine.measure("ZeroUI Benchmark SKU-0001", 13.0, true, false, Some(240.0));
        let d2 = engine.measure("ZeroUI Benchmark SKU-0001", 13.0, true, false, Some(240.0));
        assert_eq!(d1, d2);

        let cmd = TextCmd {
            rect: Rect::new(12.0, 24.0, 240.0, d1.1),
            text: "ZeroUI Benchmark SKU-0001".to_string(),
            color: ZTheme::clean_light().text_primary,
            font_size: 13.0,
            bold: true,
            mono: false,
            clip_rect: Rect::new(0.0, 0.0, 800.0, 600.0),
        };
        let mut inst1 = Vec::new();
        let mut inst2 = Vec::new();
        engine.layout_text_instances(&cmd, 1.0, &mut inst1);
        engine.layout_text_instances(&cmd, 1.0, &mut inst2);
        assert_eq!(inst1.len(), inst2.len());
        assert!(!inst1.is_empty());
        assert_eq!(engine.cache_counts(), (1, 1));
    }
}
