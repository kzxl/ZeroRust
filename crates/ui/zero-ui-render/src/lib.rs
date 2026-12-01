pub mod gpu;
pub mod text;

pub use gpu::{GpuInitTimings, GpuPreInit, GpuRenderer, RenderTimings};
pub use text::{DirtyAtlasSlice, TextEngine};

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

    #[test]
    fn single_pass_measure_then_layout_shapes_only_once() {
        let mut engine = TextEngine::new();
        let dims = engine.measure("SKU-04821", 12.0, false, true, Some(110.0));
        let cmd = TextCmd {
            rect: Rect::new(10.0, 10.0, 110.0, dims.1),
            text: "SKU-04821".to_string(),
            color: ZTheme::clean_light().text_primary,
            font_size: 12.0,
            bold: false,
            mono: true,
            clip_rect: Rect::new(0.0, 0.0, 1280.0, 800.0),
        };
        let mut out = Vec::new();
        engine.layout_text_instances(&cmd, 1.0, &mut out);
        assert!(!out.is_empty());
        assert_eq!(
            engine.shape_calls(),
            1,
            "measure() and layout_text_instances() must share one shaping pass"
        );
    }

    #[test]
    fn dirty_atlas_rect_tracks_minimal_band() {
        let mut engine = TextEngine::new();
        let _ = engine.take_dirty_atlas_rect();
        assert!(engine.take_dirty_atlas_rect().is_none());

        let cmd = TextCmd {
            rect: Rect::new(0.0, 0.0, 200.0, 20.0),
            text: "ABC".to_string(),
            color: ZTheme::clean_light().text_primary,
            font_size: 14.0,
            bold: false,
            mono: false,
            clip_rect: Rect::new(0.0, 0.0, 800.0, 600.0),
        };
        let mut out = Vec::new();
        engine.layout_text_instances(&cmd, 1.0, &mut out);
        let slice = engine
            .take_dirty_atlas_rect()
            .expect("atlas should track dirty row band");
        assert!(slice.height > 0 && slice.height < text::ATLAS_SIZE);
    }

    #[test]
    fn collect_sorted_layers_deduplicates_and_orders_z_indices() {
        let mut dl = zero_ui_core::DrawList::default();
        let rect = Rect::new(0.0, 0.0, 20.0, 20.0);
        dl.push_quad(
            zero_ui_core::QuadCmd {
                rect,
                bg_color: ZTheme::clean_light().bg_card,
                border_color: zero_ui_core::Color::TRANSPARENT,
                corner_radius: 0.0,
                border_width: 0.0,
                clip_rect: rect,
            },
            20,
        );
        dl.push_text(rect, "Hi", ZTheme::clean_light().text_primary, 12.0, false, false, rect, 0);
        dl.push_text(rect, "Top", ZTheme::clean_light().text_primary, 12.0, false, false, rect, 20);
        assert!(dl.has_layers);
        let mut layers = Vec::new();
        gpu::collect_sorted_layers(&dl, &mut layers);
        assert_eq!(layers, vec![0, 20]);
    }

    #[test]
    fn atlas_overflow_sets_reset_flag_and_recovers_cleanly() {
        let mut engine = TextEngine::new();
        let cmd = TextCmd {
            rect: Rect::new(0.0, 0.0, 240.0, 24.0),
            text: "Overflow Test".to_string(),
            color: ZTheme::clean_light().text_primary,
            font_size: 14.0,
            bold: false,
            mono: false,
            clip_rect: Rect::new(0.0, 0.0, 800.0, 600.0),
        };
        let mut out = Vec::new();
        engine.begin_text_pass();
        engine.force_atlas_near_full();
        engine.layout_text_instances(&cmd, 1.0, &mut out);
        assert!(
            engine.take_atlas_reset(),
            "overflowing atlas during pass must signal reset"
        );

        engine.begin_text_pass();
        out.clear();
        engine.layout_text_instances(&cmd, 1.0, &mut out);
        assert!(!engine.take_atlas_reset());
        assert!(!out.is_empty());
        assert!(engine.take_dirty_atlas_rect().is_some());
    }
}
