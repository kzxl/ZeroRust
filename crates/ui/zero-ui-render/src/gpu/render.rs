use super::pipeline::{
    srgb_channel_to_linear, upload_instances, GlobalsUniform, QuadInstance, VectorInstance,
};
use super::GpuRenderer;
use crate::text::{TexInstance, TextEngine, ATLAS_SIZE};
use bytemuck::Zeroable;
use zero_ui_core::{Color, DrawList, ImageHandle, Rect, VectorCmd, VectorKind};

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

/// Snaps a logical rectangle to physical pixel boundaries while preserving non-zero hairlines.
#[inline]
pub fn snap_quad_rect(rect: Rect, scale: f32) -> [f32; 4] {
    let x0 = (rect.x * scale).round();
    let y0 = (rect.y * scale).round();
    let x1 = ((rect.x + rect.w) * scale).round();
    let y1 = ((rect.y + rect.h) * scale).round();
    let mut w = (x1 - x0).max(0.0);
    let mut h = (y1 - y0).max(0.0);
    if rect.w > 0.0 && w < 1.0 {
        w = 1.0;
    }
    if rect.h > 0.0 && h < 1.0 {
        h = 1.0;
    }
    [x0, y0, w, h]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BoundPipe {
    None,
    Quad,
    Vector,
    Image,
    Glyph,
}

/// Collects sorted unique `z_index` layers across quads, vectors, images, and texts.
pub fn collect_sorted_layers(draw_list: &DrawList, out: &mut Vec<i16>) {
    out.clear();
    out.extend_from_slice(&draw_list.quad_layers);
    out.extend_from_slice(&draw_list.vector_layers);
    out.extend_from_slice(&draw_list.image_layers);
    out.extend_from_slice(&draw_list.text_layers);
    out.sort_unstable();
    out.dedup();
}

#[inline]
fn bucket_indices_by_layer(
    layer_scratch: &[i16],
    item_layers: &[i16],
    expected_len: usize,
    counts: &mut Vec<u32>,
    offsets: &mut Vec<u32>,
    out_order: &mut Vec<usize>,
    out_ranges: &mut Vec<std::ops::Range<u32>>,
) {
    let num_layers = layer_scratch.len();
    counts.clear();
    counts.resize(num_layers, 0);

    let has_exact_layers = item_layers.len() == expected_len;
    if has_exact_layers {
        for &lz in item_layers {
            if let Ok(li) = layer_scratch.binary_search(&lz) {
                counts[li] += 1;
            }
        }
    } else if let Ok(li) = layer_scratch.binary_search(&0) {
        counts[li] = expected_len as u32;
    }

    offsets.clear();
    out_ranges.clear();
    let mut cursor = 0u32;
    for &cnt in counts.iter() {
        offsets.push(cursor);
        out_ranges.push(cursor..(cursor + cnt));
        cursor += cnt;
    }
    out_order.resize(cursor as usize, 0);

    if has_exact_layers {
        for (idx, &lz) in item_layers.iter().enumerate() {
            if let Ok(li) = layer_scratch.binary_search(&lz) {
                let dst = offsets[li] as usize;
                offsets[li] += 1;
                out_order[dst] = idx;
            }
        }
    } else if let Ok(li) = layer_scratch.binary_search(&0) {
        let start = offsets[li] as usize;
        for idx in 0..expected_len {
            out_order[start + idx] = idx;
        }
    }
}

impl GpuRenderer {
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
        let is_srgb = u32::from(self.config.format.is_srgb());
        let globals_key = (self.config.width, self.config.height, is_srgb);
        if self.last_globals != Some(globals_key) {
            self.queue.write_buffer(
                &self.globals_buffer,
                0,
                bytemuck::bytes_of(&GlobalsUniform {
                    screen_size: [self.config.width as f32, self.config.height as f32],
                    is_srgb,
                    _pad: 0,
                }),
            );
            self.last_globals = Some(globals_key);
        }

        self.quad_scratch.clear();
        self.quad_ranges.clear();
        self.text_ranges.clear();
        self.image_ranges.clear();

        let make_quad = |q: &zero_ui_core::QuadCmd| {
            let is_shadow = q.border_width <= 0.0 && q.shadow_blur > 0.01;
            let rect = if is_shadow {
                [
                    q.rect.x * scale,
                    q.rect.y * scale,
                    q.rect.w * scale,
                    q.rect.h * scale,
                ]
            } else {
                snap_quad_rect(q.rect, scale)
            };
            let border_w = if q.border_width > 0.0 {
                (q.border_width * scale).round().max(1.0)
            } else {
                0.0
            };
            let p2 = if border_w > 0.0 {
                q.border_sides as f32
            } else {
                q.shadow_blur * scale
            };
            let grad_dir = if q.bg_color_end != q.bg_color {
                [q.gradient_angle.sin(), q.gradient_angle.cos()]
            } else {
                [0.0, 0.0]
            };
            QuadInstance {
                rect,
                bg_color: q.bg_color.to_array(),
                border_color: q.border_color.to_array(),
                clip_rect: snap_quad_rect(q.clip_rect, scale),
                params: [
                    q.corner_radius * scale,
                    border_w,
                    p2,
                    q.clip_radius * scale,
                ],
                bg_color_end: q.bg_color_end.to_array(),
                grad_dir,
                _pad: [0.0, 0.0],
            }
        };

        let layered = draw_list.has_layers
            && draw_list.quad_layers.len() == draw_list.quads.len()
            && draw_list.text_layers.len() == draw_list.texts.len();

        if layered {
            collect_sorted_layers(draw_list, &mut self.layer_scratch);
            let num_layers = self.layer_scratch.len();
            self.bucket_counts.clear();
            self.bucket_counts.resize(num_layers, 0);
            for &qz in &draw_list.quad_layers {
                if let Ok(li) = self.layer_scratch.binary_search(&qz) {
                    self.bucket_counts[li] += 1;
                }
            }
            self.bucket_offsets.clear();
            let mut cursor = 0u32;
            for &cnt in &self.bucket_counts {
                self.bucket_offsets.push(cursor);
                self.quad_ranges.push(cursor..(cursor + cnt));
                cursor += cnt;
            }
            self.quad_scratch
                .resize(cursor as usize, QuadInstance::zeroed());
            for (q, &qz) in draw_list.quads.iter().zip(draw_list.quad_layers.iter()) {
                if let Ok(li) = self.layer_scratch.binary_search(&qz) {
                    let dst = self.bucket_offsets[li] as usize;
                    self.bucket_offsets[li] += 1;
                    self.quad_scratch[dst] = make_quad(q);
                }
            }
        } else {
            self.quad_scratch.extend(draw_list.quads.iter().map(make_quad));
        }

        self.wire_scratch.clear();
        self.wire_scratch.extend(draw_list.wireframes.iter().map(|q| QuadInstance {
            rect: snap_quad_rect(q.rect, scale),
            bg_color: q.bg_color.to_array(),
            border_color: q.border_color.to_array(),
            clip_rect: snap_quad_rect(q.clip_rect, scale),
            params: [0.0, 1.0, 15.0, 0.0],
            bg_color_end: q.bg_color.to_array(),
            grad_dir: [0.0, 0.0],
            _pad: [0.0, 0.0],
        }));
        timings.quad_count = self.quad_scratch.len();
        timings.quad_prep_ms = t_quad.elapsed().as_secs_f64() * 1000.0;

        let t_text = std::time::Instant::now();
        if layered {
            let mut tmp_ranges = std::mem::take(&mut self.image_ranges);
            bucket_indices_by_layer(
                &self.layer_scratch,
                &draw_list.text_layers,
                draw_list.texts.len(),
                &mut self.bucket_counts,
                &mut self.bucket_offsets,
                &mut self.text_order,
                &mut tmp_ranges,
            );
            for _attempt in 0..2 {
                text_engine.begin_text_pass();
                self.text_scratch.clear();
                self.text_ranges.clear();
                for ord_range in &tmp_ranges {
                    let start = self.text_scratch.len() as u32;
                    for &ti in &self.text_order[ord_range.start as usize..ord_range.end as usize] {
                        text_engine.layout_text_instances(
                            &draw_list.texts[ti],
                            scale,
                            &mut self.text_scratch,
                        );
                    }
                    let end = self.text_scratch.len() as u32;
                    self.text_ranges.push(start..end);
                }
                if !text_engine.take_atlas_reset() {
                    break;
                }
            }
            tmp_ranges.clear();
            self.image_ranges = tmp_ranges;
        } else {
            for _attempt in 0..2 {
                text_engine.begin_text_pass();
                self.text_scratch.clear();
                for t in &draw_list.texts {
                    text_engine.layout_text_instances(t, scale, &mut self.text_scratch);
                }
                if !text_engine.take_atlas_reset() {
                    break;
                }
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
                    bytes_per_row: Some(ATLAS_SIZE),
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

        let make_vector = |v: &VectorCmd| {
            let p0 = [v.p0[0] * scale, v.p0[1] * scale];
            let p1 = match v.kind {
                VectorKind::Arc => [v.p1[0] * scale, v.p1[1]],
                VectorKind::Circle => [v.p1[0] * scale, 0.0],
                _ => [v.p1[0] * scale, v.p1[1] * scale],
            };
            let p2 = match v.kind {
                VectorKind::Arc | VectorKind::Circle => v.p2,
                _ => [v.p2[0] * scale, v.p2[1] * scale],
            };
            VectorInstance {
                bounds: [
                    v.bounds.x * scale,
                    v.bounds.y * scale,
                    v.bounds.w * scale,
                    v.bounds.h * scale,
                ],
                p01: [p0[0], p0[1], p1[0], p1[1]],
                p2_params: [
                    p2[0],
                    p2[1],
                    v.stroke_width * scale,
                    v.clip_radius * scale,
                ],
                fill_color: v.fill_color.to_array(),
                stroke_color: v.stroke_color.to_array(),
                clip_rect: snap_quad_rect(v.clip_rect, scale),
                kind: v.kind as u32,
                _pad: [0, 0, 0],
            }
        };

        self.vector_scratch.clear();
        self.vector_ranges.clear();
        if layered {
            let mut vec_ord_ranges = Vec::new();
            bucket_indices_by_layer(
                &self.layer_scratch,
                &draw_list.vector_layers,
                draw_list.vectors.len(),
                &mut self.bucket_counts,
                &mut self.bucket_offsets,
                &mut self.vector_order,
                &mut vec_ord_ranges,
            );
            for ord_range in &vec_ord_ranges {
                let start = self.vector_scratch.len() as u32;
                for &vi in &self.vector_order[ord_range.start as usize..ord_range.end as usize] {
                    self.vector_scratch
                        .push(make_vector(&draw_list.vectors[vi]));
                }
                let end = self.vector_scratch.len() as u32;
                self.vector_ranges.push(start..end);
            }
        } else {
            self.vector_scratch
                .extend(draw_list.vectors.iter().map(make_vector));
        }

        let has_vectors = upload_instances(
            &self.device,
            &self.queue,
            &mut self.vector_vb,
            "Vector VB",
            &self.vector_scratch,
        );

        let make_image = |img: &zero_ui_core::ImageCmd| TexInstance {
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
            mode: img.transform_flags & !1u32,
            tex_size: img.tex_size,
            clip_radius: img.clip_radius * scale,
        };

        self.image_scratch.clear();
        self.image_meta.clear();
        if layered {
            let mut img_ord_ranges = Vec::new();
            bucket_indices_by_layer(
                &self.layer_scratch,
                &draw_list.image_layers,
                draw_list.images.len(),
                &mut self.bucket_counts,
                &mut self.bucket_offsets,
                &mut self.image_order,
                &mut img_ord_ranges,
            );
            for ord_range in &img_ord_ranges {
                let start = self.image_scratch.len() as u32;
                for &ii in &self.image_order[ord_range.start as usize..ord_range.end as usize] {
                    let img = &draw_list.images[ii];
                    if !self.images.contains_key(&img.handle) {
                        continue;
                    }
                    self.image_scratch.push(make_image(img));
                    self.image_meta.push(img.handle);
                }
                let end = self.image_scratch.len() as u32;
                self.image_ranges.push(start..end);
            }
        } else {
            for img in &draw_list.images {
                if !self.images.contains_key(&img.handle) {
                    continue;
                }
                self.image_scratch.push(make_image(img));
                self.image_meta.push(img.handle);
            }
        }
        let has_images = upload_instances(
            &self.device,
            &self.queue,
            &mut self.image_vb,
            "Image VB",
            &self.image_scratch,
        );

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

            pass.set_bind_group(0, &self.globals_bind_group, &[]);
            let mut pipe = BoundPipe::None;

            let draw_image_range = |pass: &mut wgpu::RenderPass<'_>,
                                    pipe: &mut BoundPipe,
                                    vb: &wgpu::Buffer,
                                    range: std::ops::Range<u32>,
                                    image_meta: &[ImageHandle],
                                    images: &std::collections::HashMap<
                ImageHandle,
                super::GpuImage,
            >,
                                    tex_pipeline: &wgpu::RenderPipeline| {
                let mut i = range.start as usize;
                let end = range.end as usize;
                while i < end {
                    let handle = image_meta[i];
                    let mut run_end = i + 1;
                    while run_end < end && image_meta[run_end] == handle {
                        run_end += 1;
                    }
                    if let Some(gpu_img) = images.get(&handle) {
                        if *pipe != BoundPipe::Image {
                            pass.set_pipeline(tex_pipeline);
                            pass.set_vertex_buffer(0, vb.slice(..));
                            *pipe = BoundPipe::Image;
                        }
                        pass.set_bind_group(1, &gpu_img.bind_group, &[]);
                        pass.draw(0..6, (i as u32)..(run_end as u32));
                    }
                    i = run_end;
                }
            };

            if layered {
                let num_layers = self.layer_scratch.len();
                for li in 0..num_layers {
                    if has_quads {
                        let range = &self.quad_ranges[li];
                        if !range.is_empty() {
                            if let Some((ref vb, _)) = self.quad_vb {
                                if pipe != BoundPipe::Quad {
                                    pass.set_pipeline(&self.quad_pipeline);
                                    pass.set_vertex_buffer(0, vb.slice(..));
                                    pipe = BoundPipe::Quad;
                                }
                                pass.draw(0..6, range.clone());
                            }
                        }
                    }
                    if has_vectors {
                        let range = &self.vector_ranges[li];
                        if !range.is_empty() {
                            if let Some((ref vb, _)) = self.vector_vb {
                                if pipe != BoundPipe::Vector {
                                    pass.set_pipeline(&self.vector_pipeline);
                                    pass.set_vertex_buffer(0, vb.slice(..));
                                    pipe = BoundPipe::Vector;
                                }
                                pass.draw(0..6, range.clone());
                            }
                        }
                    }
                    if has_images {
                        let range = self.image_ranges[li].clone();
                        if !range.is_empty() {
                            if let Some((ref vb, _)) = self.image_vb {
                                draw_image_range(
                                    &mut pass,
                                    &mut pipe,
                                    vb,
                                    range,
                                    &self.image_meta,
                                    &self.images,
                                    &self.tex_pipeline,
                                );
                            }
                        }
                    }
                    if has_texts {
                        let range = &self.text_ranges[li];
                        if !range.is_empty() {
                            if let Some((ref vb, _)) = self.text_vb {
                                if pipe != BoundPipe::Glyph {
                                    pass.set_pipeline(&self.glyph_pipeline);
                                    pass.set_bind_group(1, &self.atlas_bind_group, &[]);
                                    pass.set_vertex_buffer(0, vb.slice(..));
                                    pipe = BoundPipe::Glyph;
                                }
                                pass.draw(0..6, range.clone());
                            }
                        }
                    }
                }
            } else {
                if has_quads {
                    if let Some((ref vb, _)) = self.quad_vb {
                        pass.set_pipeline(&self.quad_pipeline);
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pipe = BoundPipe::Quad;
                        pass.draw(0..6, 0..self.quad_scratch.len() as u32);
                    }
                }

                if has_vectors {
                    if let Some((ref vb, _)) = self.vector_vb {
                        pass.set_pipeline(&self.vector_pipeline);
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pipe = BoundPipe::Vector;
                        pass.draw(0..6, 0..self.vector_scratch.len() as u32);
                    }
                }

                if has_images {
                    if let Some((ref vb, _)) = self.image_vb {
                        draw_image_range(
                            &mut pass,
                            &mut pipe,
                            vb,
                            0..(self.image_meta.len() as u32),
                            &self.image_meta,
                            &self.images,
                            &self.tex_pipeline,
                        );
                    }
                }

                if has_texts {
                    if let Some((ref vb, _)) = self.text_vb {
                        pass.set_pipeline(&self.glyph_pipeline);
                        pass.set_bind_group(1, &self.atlas_bind_group, &[]);
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pipe = BoundPipe::Glyph;
                        pass.draw(0..6, 0..self.text_scratch.len() as u32);
                    }
                }
            }

            if has_wires {
                if let Some((ref vb, _)) = self.wire_vb {
                    if pipe != BoundPipe::Quad {
                        pass.set_pipeline(&self.quad_pipeline);
                        pass.set_vertex_buffer(0, vb.slice(..));
                    }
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
