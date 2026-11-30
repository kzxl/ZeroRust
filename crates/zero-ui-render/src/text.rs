use bytemuck::{Pod, Zeroable};
use cosmic_text::{
    Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight,
};
use std::collections::HashMap;
use zero_ui_core::{TextCmd, TextMeasurer};

pub const ATLAS_SIZE: u32 = 1024;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct TexInstance {
    pub rect: [f32; 4],
    pub uv_rect: [f32; 4],
    pub tint: [f32; 4],
    pub clip_rect: [f32; 4],
    pub mode: u32,
    pub _pad: [u32; 3],
}

#[derive(Clone, Copy)]
struct AtlasEntry {
    uv: [f32; 4],
    left: i32,
    top: i32,
    width: u32,
    height: u32,
}

/// CPU-backed shelf-packed RGBA8 glyph atlas powered by `cosmic-text` (supports Vietnamese, CJK, Latin).
pub struct TextEngine {
    font_system: FontSystem,
    swash_cache: SwashCache,
    atlas_rgba: Vec<u8>,
    atlas_dirty: bool,
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
    entries: HashMap<CacheKey, Option<AtlasEntry>>,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    pub fn new() -> Self {
        Self {
            font_system: FontSystem::new(),
            swash_cache: SwashCache::new(),
            atlas_rgba: vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize],
            atlas_dirty: true,
            cursor_x: 1,
            cursor_y: 1,
            shelf_h: 0,
            entries: HashMap::with_capacity(512),
        }
    }

    pub fn take_dirty_atlas(&mut self) -> Option<&[u8]> {
        if self.atlas_dirty {
            self.atlas_dirty = false;
            Some(&self.atlas_rgba)
        } else {
            None
        }
    }

    pub fn layout_text_instances(
        &mut self,
        cmd: &TextCmd,
        scale_factor: f32,
        out: &mut Vec<TexInstance>,
    ) {
        if cmd.text.is_empty() {
            return;
        }
        let scale = scale_factor.max(0.5);
        let font_px = (cmd.font_size * scale).max(6.0);
        let line_h = (font_px * 1.35).ceil();

        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(font_px, line_h));
        let max_w = if cmd.rect.w > 1.0 {
            Some(cmd.rect.w * scale + 2.0)
        } else {
            None
        };
        buffer.set_size(&mut self.font_system, max_w, None);

        let attrs = make_attrs(cmd.bold, cmd.mono);
        buffer.set_text(&mut self.font_system, &cmd.text, attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let origin_x = cmd.rect.x * scale;
        let origin_y = cmd.rect.y * scale;
        let tint = cmd.color.to_array();
        let clip_rect = [
            cmd.clip_rect.x * scale,
            cmd.clip_rect.y * scale,
            cmd.clip_rect.w * scale,
            cmd.clip_rect.h * scale,
        ];

        for run in buffer.layout_runs() {
            for glyph in run.glyphs.iter() {
                let physical = glyph.physical((origin_x, origin_y + run.line_y), 1.0);
                if let Some(entry) = self.get_or_rasterize_glyph(physical.cache_key) {
                    if entry.width == 0 || entry.height == 0 {
                        continue;
                    }
                    let gx = (physical.x + entry.left) as f32;
                    let gy = (physical.y - entry.top) as f32;
                    out.push(TexInstance {
                        rect: [gx, gy, entry.width as f32, entry.height as f32],
                        uv_rect: entry.uv,
                        tint,
                        clip_rect,
                        mode: 1,
                        _pad: [0; 3],
                    });
                }
            }
        }
    }

    fn get_or_rasterize_glyph(&mut self, key: CacheKey) -> Option<AtlasEntry> {
        if let Some(cached) = self.entries.get(&key) {
            return *cached;
        }

        let image = self
            .swash_cache
            .get_image_uncached(&mut self.font_system, key)?;
        let gw = image.placement.width;
        let gh = image.placement.height;

        if gw == 0 || gh == 0 {
            self.entries.insert(key, None);
            return None;
        }

        if gw + 2 > ATLAS_SIZE || gh + 2 > ATLAS_SIZE {
            self.entries.insert(key, None);
            return None;
        }

        if self.cursor_x + gw + 1 >= ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y += self.shelf_h + 2;
            self.shelf_h = 0;
        }

        if self.cursor_y + gh + 1 >= ATLAS_SIZE {
            // Reset full atlas cleanly when exhausted
            self.atlas_rgba.fill(0);
            self.entries.clear();
            self.cursor_x = 1;
            self.cursor_y = 1;
            self.shelf_h = 0;
        }

        let ax = self.cursor_x;
        let ay = self.cursor_y;
        self.cursor_x += gw + 2;
        self.shelf_h = self.shelf_h.max(gh);

        match image.content {
            SwashContent::Mask | SwashContent::SubpixelMask => {
                let stride = if image.content == SwashContent::SubpixelMask {
                    3
                } else {
                    1
                };
                for y in 0..gh {
                    for x in 0..gw {
                        let src_i = ((y * gw + x) as usize) * stride;
                        let alpha = if stride == 3 {
                            ((image.data[src_i] as u16
                                + image.data[src_i + 1] as u16
                                + image.data[src_i + 2] as u16)
                                / 3) as u8
                        } else {
                            image.data[src_i]
                        };
                        let dst_i = (((ay + y) * ATLAS_SIZE + (ax + x)) as usize) * 4;
                        self.atlas_rgba[dst_i] = 255;
                        self.atlas_rgba[dst_i + 1] = 255;
                        self.atlas_rgba[dst_i + 2] = 255;
                        self.atlas_rgba[dst_i + 3] = alpha;
                    }
                }
            }
            SwashContent::Color => {
                for y in 0..gh {
                    for x in 0..gw {
                        let src_i = ((y * gw + x) as usize) * 4;
                        let dst_i = (((ay + y) * ATLAS_SIZE + (ax + x)) as usize) * 4;
                        self.atlas_rgba[dst_i..dst_i + 4]
                            .copy_from_slice(&image.data[src_i..src_i + 4]);
                    }
                }
            }
        }

        self.atlas_dirty = true;
        let entry = AtlasEntry {
            uv: [
                ax as f32 / ATLAS_SIZE as f32,
                ay as f32 / ATLAS_SIZE as f32,
                (ax + gw) as f32 / ATLAS_SIZE as f32,
                (ay + gh) as f32 / ATLAS_SIZE as f32,
            ],
            left: image.placement.left,
            top: image.placement.top,
            width: gw,
            height: gh,
        };
        self.entries.insert(key, Some(entry));
        Some(entry)
    }
}

impl TextMeasurer for TextEngine {
    fn measure(
        &mut self,
        text: &str,
        font_size: f32,
        bold: bool,
        mono: bool,
        max_width: Option<f32>,
    ) -> (f32, f32) {
        if text.is_empty() {
            return (0.0, (font_size * 1.35).ceil());
        }
        let line_h = (font_size * 1.35).ceil();
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(font_size, line_h));
        buffer.set_size(&mut self.font_system, max_width, None);
        let attrs = make_attrs(bold, mono);
        buffer.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let mut w = 0.0f32;
        let mut h = 0.0f32;
        for run in buffer.layout_runs() {
            w = w.max(run.line_w);
            h = h.max(run.line_top + run.line_height);
        }
        (w.ceil().max(1.0), h.ceil().max(line_h))
    }
}

fn make_attrs<'a>(bold: bool, mono: bool) -> Attrs<'a> {
    let mut attrs = Attrs::new().family(if mono {
        Family::Monospace
    } else {
        Family::SansSerif
    });
    if bold {
        attrs = attrs.weight(Weight::SEMIBOLD);
    }
    attrs
}
