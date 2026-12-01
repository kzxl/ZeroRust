use crate::text::TexInstance;
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(super) struct GlobalsUniform {
    pub(super) screen_size: [f32; 2],
    pub(super) is_srgb: u32,
    pub(super) _pad: u32,
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(super) struct QuadInstance {
    pub(super) rect: [f32; 4],
    pub(super) bg_color: [f32; 4],
    pub(super) border_color: [f32; 4],
    pub(super) clip_rect: [f32; 4],
    pub(super) params: [f32; 4],
    pub(super) bg_color_end: [f32; 4],
    pub(super) grad_dir: [f32; 2],
    pub(super) _pad: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub(super) struct VectorInstance {
    pub(super) bounds: [f32; 4],
    pub(super) p01: [f32; 4],
    pub(super) p2_params: [f32; 4],
    pub(super) fill_color: [f32; 4],
    pub(super) stroke_color: [f32; 4],
    pub(super) clip_rect: [f32; 4],
    pub(super) kind: u32,
    pub(super) _pad: [u32; 3],
}

pub struct PipelineBundle {
    pub globals_bgl: wgpu::BindGroupLayout,
    pub tex_bind_group_layout: wgpu::BindGroupLayout,
    pub quad_pipeline: wgpu::RenderPipeline,
    pub tex_pipeline: wgpu::RenderPipeline,
    pub glyph_pipeline: wgpu::RenderPipeline,
    pub vector_pipeline: wgpu::RenderPipeline,
}

#[inline]
pub(super) fn srgb_channel_to_linear(c: f32) -> f64 {
    let c = c.clamp(0.0, 1.0) as f64;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(super) fn upload_instances<T: Pod>(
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
        source: wgpu::ShaderSource::Wgsl(include_str!("../shader.wgsl").into()),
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
                    4 => Float32x4,
                    5 => Float32x4,
                    6 => Float32x2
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
                    4 => Uint32,
                    5 => Uint32x2,
                    6 => Float32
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

    let glyph_attrs = [
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: std::mem::offset_of!(TexInstance, rect) as wgpu::BufferAddress,
            shader_location: 0,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: std::mem::offset_of!(TexInstance, uv_rect) as wgpu::BufferAddress,
            shader_location: 1,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: std::mem::offset_of!(TexInstance, tint) as wgpu::BufferAddress,
            shader_location: 2,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: std::mem::offset_of!(TexInstance, clip_rect) as wgpu::BufferAddress,
            shader_location: 3,
        },
        wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32,
            offset: std::mem::offset_of!(TexInstance, clip_radius) as wgpu::BufferAddress,
            shader_location: 6,
        },
    ];

    let glyph_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ZeroUI Crisp Glyph Pipeline"),
        layout: Some(&tex_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_glyph"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<TexInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &glyph_attrs,
            }],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_glyph"),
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

    let vector_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ZeroUI SDF Vector Canvas Pipeline"),
        layout: Some(&quad_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_vector"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<VectorInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4,
                    1 => Float32x4,
                    2 => Float32x4,
                    3 => Float32x4,
                    4 => Float32x4,
                    5 => Float32x4,
                    6 => Uint32
                ],
            }],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_vector"),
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
        glyph_pipeline,
        vector_pipeline,
    }
}
