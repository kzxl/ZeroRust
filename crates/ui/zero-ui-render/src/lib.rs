pub mod gpu;
pub mod text;

pub use gpu::{
    downsample_bgra_2x2, snap_quad_rect, GpuInitTimings, GpuPreInit, GpuRenderer, RenderTimings,
};
pub use text::{DirtyAtlasSlice, TextEngine};

#[cfg(test)]
mod tests {
    use super::*;
    use zero_ui_core::{Rect, TextAlign, TextCmd, TextMeasurer, TextOverflow, ZTheme, BORDER_ALL};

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
            text_align: TextAlign::Left,
            text_overflow: TextOverflow::Clip,
            clip_rect: Rect::new(0.0, 0.0, 800.0, 600.0),
            clip_radius: 0.0,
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
            text_align: TextAlign::Left,
            text_overflow: TextOverflow::Clip,
            clip_rect: Rect::new(0.0, 0.0, 800.0, 600.0),
            clip_radius: 0.0,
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
            text_align: TextAlign::Left,
            text_overflow: TextOverflow::Clip,
            clip_rect: Rect::new(0.0, 0.0, 1280.0, 800.0),
            clip_radius: 0.0,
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
            text_align: TextAlign::Left,
            text_overflow: TextOverflow::Clip,
            clip_rect: Rect::new(0.0, 0.0, 800.0, 600.0),
            clip_radius: 0.0,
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
                bg_color_end: zero_ui_core::Color::TRANSPARENT,
                gradient_angle: 0.0,
                border_color: zero_ui_core::Color::TRANSPARENT,
                corner_radius: 0.0,
                border_width: 0.0,
                border_sides: BORDER_ALL,
                shadow_blur: 0.0,
                clip_rect: rect,
                clip_radius: 0.0,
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
            text_align: TextAlign::Left,
            text_overflow: TextOverflow::Clip,
            clip_rect: Rect::new(0.0, 0.0, 800.0, 600.0),
            clip_radius: 0.0,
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

    #[test]
    fn text_align_right_and_ellipsis_truncation_adjust_glyph_positions() {
        let mut engine = TextEngine::new();
        let base_cmd = |align: TextAlign, overflow: TextOverflow, w: f32, txt: &str| TextCmd {
            rect: Rect::new(0.0, 0.0, w, 24.0),
            text: txt.to_string(),
            color: ZTheme::clean_light().text_primary,
            font_size: 13.0,
            bold: false,
            mono: false,
            text_align: align,
            text_overflow: overflow,
            clip_rect: Rect::new(0.0, 0.0, 400.0, 100.0),
            clip_radius: 0.0,
        };

        let mut left_out = Vec::new();
        let mut right_out = Vec::new();
        engine.layout_text_instances(
            &base_cmd(TextAlign::Left, TextOverflow::Clip, 300.0, "ZeroUI"),
            1.0,
            &mut left_out,
        );
        engine.layout_text_instances(
            &base_cmd(TextAlign::Right, TextOverflow::Clip, 300.0, "ZeroUI"),
            1.0,
            &mut right_out,
        );
        assert!(
            right_out[0].rect[0] > left_out[0].rect[0] + 100.0,
            "Right-aligned glyphs should shift toward right edge"
        );

        let long_txt = "Very long product description that should truncate cleanly";
        let mut clip_out = Vec::new();
        let mut ell_out = Vec::new();
        engine.layout_text_instances(
            &base_cmd(TextAlign::Left, TextOverflow::Clip, 90.0, long_txt),
            1.0,
            &mut clip_out,
        );
        engine.layout_text_instances(
            &base_cmd(TextAlign::Left, TextOverflow::Ellipsis, 90.0, long_txt),
            1.0,
            &mut ell_out,
        );
        assert!(ell_out.len() < clip_out.len());
        let max_right = ell_out
            .iter()
            .map(|g| g.rect[0] + g.rect[2])
            .fold(0.0f32, f32::max);
        assert!(
            max_right <= 92.0,
            "Ellipsis glyphs must fit within 90px box, got {max_right}"
        );
    }

    #[test]
    fn bgra_mip_downsample_halves_dimensions_and_averages_pixels() {
        let mut src = vec![0u8; 4 * 4 * 4];
        // Fill top-left 2x2 block with [0, 40, 80, 200] and [40, 80, 120, 200] alternating
        for y in 0..2 {
            for x in 0..2 {
                let i = ((y * 4 + x) * 4) as usize;
                if (x + y) % 2 == 0 {
                    src[i..i + 4].copy_from_slice(&[0, 40, 80, 200]);
                } else {
                    src[i..i + 4].copy_from_slice(&[40, 80, 120, 200]);
                }
            }
        }
        let (dst, nw, nh) = downsample_bgra_2x2(&src, 4, 4);
        assert_eq!((nw, nh), (2, 2));
        assert_eq!(dst.len(), 16);
        assert_eq!(&dst[0..4], &[20, 60, 100, 200]);

        // Odd dimensions and short buffer safety guard.
        let odd = vec![40u8; 3 * 3 * 4];
        let (odd_dst, ow, oh) = downsample_bgra_2x2(&odd, 3, 3);
        assert_eq!((ow, oh), (1, 1));
        assert_eq!(odd_dst, vec![40, 40, 40, 40]);

        let (short_dst, sw, sh) = downsample_bgra_2x2(&[1, 2, 3], 4, 4);
        assert_eq!((sw, sh), (2, 2));
        assert_eq!(short_dst.len(), 16);
    }

    #[test]
    fn ellipsis_truncation_uses_o1_cache_without_polluting_layout_cache() {
        let mut engine = TextEngine::new();
        let cmd = TextCmd {
            rect: Rect::new(0.0, 0.0, 90.0, 24.0),
            text: "ZeroUI Enterprise Industrial Sensor Telemetry Row #1024".to_string(),
            color: ZTheme::clean_light().text_primary,
            font_size: 13.0,
            bold: false,
            mono: false,
            text_align: TextAlign::Left,
            text_overflow: TextOverflow::Ellipsis,
            clip_rect: Rect::new(0.0, 0.0, 400.0, 100.0),
            clip_radius: 0.0,
        };

        let mut out1 = Vec::new();
        engine.layout_text_instances(&cmd, 1.0, &mut out1);
        assert!(!out1.is_empty());
        assert_eq!(
            engine.cache_counts().0,
            2,
            "only full text and winning truncated string belong in layout cache"
        );
        let shapes_after_first = engine.shape_calls();

        let mut out2 = Vec::new();
        engine.layout_text_instances(&cmd, 1.0, &mut out2);
        assert_eq!(out1.len(), out2.len());
        assert_eq!(
            engine.shape_calls(),
            shapes_after_first,
            "repeated ellipsis frame must hit O(1) ellipsis cache with zero shaping calls"
        );
    }

    #[test]
    fn snap_quad_rect_eliminates_subpixel_blur_and_preserves_thin_dividers() {
        let r1 = Rect::new(10.3, 20.4, 99.4, 30.2);
        let r2 = Rect::new(109.7, 20.4, 50.3, 30.2);
        let s1 = snap_quad_rect(r1, 1.0);
        let s2 = snap_quad_rect(r2, 1.0);
        assert_eq!(s1, [10.0, 20.0, 100.0, 31.0]);
        assert_eq!(s2, [110.0, 20.0, 50.0, 31.0]);
        assert!((s1[0] + s1[2] - s2[0]).abs() < f32::EPSILON);

        let div = snap_quad_rect(Rect::new(0.0, 12.2, 200.0, 0.4), 1.0);
        assert_eq!(div[3], 1.0, "non-zero hairline divider must remain >= 1px");

        assert_eq!(
            snap_quad_rect(Rect::new(0.0, 0.0, 0.0, 0.0), 1.0),
            [0.0, 0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn text_engine_integer_font_px_and_zero_y_bin_produce_pixel_aligned_glyphs() {
        let mut engine = TextEngine::new();
        let cmd = TextCmd {
            rect: Rect::new(10.4, 20.6, 200.0, 24.0),
            text: "Sharp 120Hz Grid Text".to_string(),
            color: ZTheme::obsidian_dark().text_primary,
            font_size: 13.4,
            bold: true,
            mono: false,
            text_align: TextAlign::Left,
            text_overflow: TextOverflow::Clip,
            clip_rect: Rect::new(0.0, 0.0, 800.0, 600.0),
            clip_radius: 0.0,
        };

        for scale in [1.0f32, 2.0f32] {
            let mut out = Vec::new();
            engine.layout_text_instances(&cmd, scale, &mut out);
            assert!(!out.is_empty());
            for inst in &out {
                assert_eq!(inst.rect[0].fract(), 0.0, "glyph x must land on pixel grid");
                assert_eq!(inst.rect[1].fract(), 0.0, "glyph y must land on pixel grid");
            }
        }
    }

    #[test]
    fn collect_sorted_layers_includes_vector_layers() {
        let mut dl = zero_ui_core::DrawList::default();
        let rect = Rect::new(0.0, 0.0, 50.0, 50.0);
        dl.push_vector(
            zero_ui_core::VectorCmd {
                bounds: rect,
                p0: [10.0, 10.0],
                p1: [40.0, 40.0],
                p2: [0.0, 0.0],
                fill_color: zero_ui_core::Color::TRANSPARENT,
                stroke_color: ZTheme::obsidian_dark().primary_accent,
                stroke_width: 2.0,
                clip_rect: rect,
                clip_radius: 0.0,
                kind: zero_ui_core::VectorKind::Line,
            },
            15,
        );
        assert!(dl.has_layers);
        let mut layers = Vec::new();
        gpu::collect_sorted_layers(&dl, &mut layers);
        assert_eq!(layers, vec![15]);
    }
}
