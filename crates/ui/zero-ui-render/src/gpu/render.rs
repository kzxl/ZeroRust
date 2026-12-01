use super::pipeline::{srgb_channel_to_linear, upload_instances, GlobalsUniform, QuadInstance};
use super::GpuRenderer;
use crate::text::{TexInstance, TextEngine, ATLAS_SIZE};
use zero_ui_core::{Color, DrawList};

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

/// Collects sorted unique `z_index` layers across quads, images, and texts.
pub fn collect_sorted_layers(draw_list: &DrawList, out: &mut Vec<i16>) {
    out.clear();
    out.extend_from_slice(&draw_list.quad_layers);
    out.extend_from_slice(&draw_list.image_layers);
    out.extend_from_slice(&draw_list.text_layers);
    out.sort_unstable();
    out.dedup();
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
        self.queue.write_buffer(
            &self.globals_buffer,
            0,
            bytemuck::bytes_of(&GlobalsUniform {
                screen_size: [self.config.width as f32, self.config.height as f32],
                is_srgb: u32::from(self.config.format.is_srgb()),
                _pad: 0,
            }),
        );

        self.quad_scratch.clear();
        self.quad_ranges.clear();
        self.text_ranges.clear();

        let make_quad = |q: &zero_ui_core::QuadCmd| {
            let p2 = if q.border_width > 0.0 {
                q.border_sides as f32
            } else {
                q.shadow_blur * scale
            };
            QuadInstance {
                rect: [q.rect.x * scale, q.rect.y * scale, q.rect.w * scale, q.rect.h * scale],
                bg_color: q.bg_color.to_array(),
                border_color: q.border_color.to_array(),
                clip_rect: [
                    q.clip_rect.x * scale,
                    q.clip_rect.y * scale,
                    q.clip_rect.w * scale,
                    q.clip_rect.h * scale,
                ],
                params: [
                    q.corner_radius * scale,
                    q.border_width * scale,
                    p2,
                    q.clip_radius * scale,
                ],
            }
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
            params: [0.0, 1.0, 15.0, 0.0],
        }));
        timings.quad_count = self.quad_scratch.len();
        timings.quad_prep_ms = t_quad.elapsed().as_secs_f64() * 1000.0;

        let t_text = std::time::Instant::now();
        for _attempt in 0..2 {
            text_engine.begin_text_pass();
            self.text_scratch.clear();
            self.text_ranges.clear();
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
            if !text_engine.take_atlas_reset() {
                break;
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

        self.image_scratch.clear();
        self.image_meta.clear();
        for (i, img) in draw_list.images.iter().enumerate() {
            if !self.images.contains_key(&img.handle) {
                continue;
            }
            let layer_z = draw_list.image_layers.get(i).copied().unwrap_or(0);
            self.image_scratch.push(TexInstance {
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
            });
            self.image_meta.push((img.handle, layer_z));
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
                    if has_images {
                        if let Some((ref vb, _)) = self.image_vb {
                            for (idx, (handle, iz)) in self.image_meta.iter().enumerate() {
                                if *iz == layer_z {
                                    if let Some(gpu_img) = self.images.get(handle) {
                                        let i = idx as u32;
                                        pass.set_pipeline(&self.tex_pipeline);
                                        pass.set_bind_group(0, &self.globals_bind_group, &[]);
                                        pass.set_bind_group(1, &gpu_img.bind_group, &[]);
                                        pass.set_vertex_buffer(0, vb.slice(..));
                                        pass.draw(0..6, i..(i + 1));
                                    }
                                }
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

                if has_images {
                    if let Some((ref vb, _)) = self.image_vb {
                        for (idx, (handle, _)) in self.image_meta.iter().enumerate() {
                            if let Some(gpu_img) = self.images.get(handle) {
                                let i = idx as u32;
                                pass.set_pipeline(&self.tex_pipeline);
                                pass.set_bind_group(0, &self.globals_bind_group, &[]);
                                pass.set_bind_group(1, &gpu_img.bind_group, &[]);
                                pass.set_vertex_buffer(0, vb.slice(..));
                                pass.draw(0..6, i..(i + 1));
                            }
                        }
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
