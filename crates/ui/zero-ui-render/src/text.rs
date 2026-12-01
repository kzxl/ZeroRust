use bytemuck::{Pod, Zeroable};
use cosmic_text::{
    Attrs, Buffer, CacheKey, Family, FontSystem, Metrics, Shaping, SubpixelBin, SwashCache,
    SwashContent, Weight,
};
use std::collections::HashMap;
use zero_ui_core::{TextAlign, TextCmd, TextMeasurer, TextOverflow};

pub const ATLAS_SIZE: u32 = 2048;
const MAX_CACHE_ENTRIES: usize = 8_192;

#[derive(Clone, Copy)]
struct ShapedGlyph {
    cache_key: CacheKey,
    x: i32,
    y: i32,
}

struct CachedEllipsis {
    text: Box<str>,
    font_bits: u32,
    bold: bool,
    mono: bool,
    max_w_px: i32,
    layout_slot: u64,
}

impl CachedEllipsis {
    #[inline]
    fn matches(&self, text: &str, font_bits: u32, bold: bool, mono: bool, max_w_px: i32) -> bool {
        self.font_bits == font_bits
            && self.bold == bold
            && self.mono == mono
            && self.max_w_px == max_w_px
            && self.text.as_ref() == text
    }
}

struct CachedTextLayout {
    text: Box<str>,
    font_bits: u32,
    bold: bool,
    mono: bool,
    max_w_px: i32,
    logical_w: f32,
    logical_h: f32,
    glyphs: Vec<ShapedGlyph>,
}

impl CachedTextLayout {
    #[inline]
    fn matches(&self, text: &str, font_bits: u32, bold: bool, mono: bool, max_w_px: i32) -> bool {
        self.font_bits == font_bits
            && self.bold == bold
            && self.mono == mono
            && self.max_w_px == max_w_px
            && self.text.as_ref() == text
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct TexInstance {
    pub rect: [f32; 4],
    pub uv_rect: [f32; 4],
    pub tint: [f32; 4],
    pub clip_rect: [f32; 4],
    pub mode: u32,
    pub tex_size: [u32; 2],
    pub clip_radius: f32,
}

#[derive(Clone, Copy)]
struct AtlasEntry {
    uv: [f32; 4],
    left: i32,
    top: i32,
    width: u32,
    height: u32,
}

/// Dirty horizontal band inside the glyph atlas to avoid re-uploading all 4 MB on minor text changes.
pub struct DirtyAtlasSlice<'a> {
    pub y_offset: u32,
    pub height: u32,
    pub bytes: &'a [u8],
}

struct GlyphAtlas {
    font_system: FontSystem,
    swash_cache: SwashCache,
    atlas_r8: Vec<u8>,
    atlas_dirty: bool,
    atlas_reset_in_pass: bool,
    system_fonts_loaded: bool,
    dirty_y_min: u32,
    dirty_y_max: u32,
    cursor_x: u32,
    cursor_y: u32,
    shelf_h: u32,
    entries: HashMap<CacheKey, Option<AtlasEntry>>,
}

fn create_fast_font_system() -> (FontSystem, bool) {
    #[cfg(target_os = "windows")]
    {
        let mut db = cosmic_text::fontdb::Database::new();
        let windir = std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\Windows"));
        let fonts_dir = windir.join("Fonts");
        for file in [
            "segoeui.ttf",
            "seguisb.ttf",
            "segoeuib.ttf",
            "segoeuii.ttf",
            "consola.ttf",
            "consolab.ttf",
            "CascadiaMono.ttf",
            "CascadiaCode.ttf",
            "arial.ttf",
            "arialbd.ttf",
            "seguisym.ttf",
        ] {
            let p = fonts_dir.join(file);
            if p.exists() {
                let _ = db.load_font_file(&p);
            }
        }
        db.set_sans_serif_family("Segoe UI");
        db.set_monospace_family("Consolas");
        if db.faces().count() >= 2 {
            return (
                FontSystem::new_with_locale_and_db("en-US".to_string(), db),
                false,
            );
        }
    }
    (FontSystem::new(), true)
}

impl GlyphAtlas {
    fn new() -> Self {
        let (font_system, system_fonts_loaded) = create_fast_font_system();
        Self {
            font_system,
            swash_cache: SwashCache::new(),
            atlas_r8: vec![0u8; (ATLAS_SIZE * ATLAS_SIZE) as usize],
            atlas_dirty: true,
            atlas_reset_in_pass: false,
            system_fonts_loaded,
            dirty_y_min: 0,
            dirty_y_max: ATLAS_SIZE,
            cursor_x: 1,
            cursor_y: 1,
            shelf_h: 0,
            entries: HashMap::with_capacity(512),
        }
    }

    fn take_dirty_rect(&mut self) -> Option<DirtyAtlasSlice<'_>> {
        if !self.atlas_dirty || self.dirty_y_max <= self.dirty_y_min {
            self.atlas_dirty = false;
            return None;
        }
        let y0 = self.dirty_y_min.min(ATLAS_SIZE);
        let y1 = self.dirty_y_max.min(ATLAS_SIZE);
        self.atlas_dirty = false;
        self.dirty_y_min = ATLAS_SIZE;
        self.dirty_y_max = 0;
        let row_bytes = ATLAS_SIZE as usize;
        let start = y0 as usize * row_bytes;
        let end = y1 as usize * row_bytes;
        Some(DirtyAtlasSlice {
            y_offset: y0,
            height: y1 - y0,
            bytes: &self.atlas_r8[start..end],
        })
    }

    fn take_dirty_full(&mut self) -> Option<&[u8]> {
        if self.atlas_dirty {
            self.atlas_dirty = false;
            self.dirty_y_min = ATLAS_SIZE;
            self.dirty_y_max = 0;
            Some(&self.atlas_r8)
        } else {
            None
        }
    }

    fn get_or_rasterize(&mut self, key: CacheKey) -> Option<AtlasEntry> {
        if let Some(cached) = self.entries.get(&key) {
            return *cached;
        }

        let image = self
            .swash_cache
            .get_image_uncached(&mut self.font_system, key)?;
        let gw = image.placement.width;
        let gh = image.placement.height;

        if gw == 0 || gh == 0 || gw + 2 > ATLAS_SIZE || gh + 2 > ATLAS_SIZE {
            self.entries.insert(key, None);
            return None;
        }

        if self.cursor_x + gw + 1 >= ATLAS_SIZE {
            self.cursor_x = 1;
            self.cursor_y += self.shelf_h + 2;
            self.shelf_h = 0;
        }

        if self.cursor_y + gh + 1 >= ATLAS_SIZE {
            self.atlas_r8.fill(0);
            self.entries.clear();
            self.cursor_x = 1;
            self.cursor_y = 1;
            self.shelf_h = 0;
            self.dirty_y_min = 0;
            self.dirty_y_max = ATLAS_SIZE;
            self.atlas_reset_in_pass = true;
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
                        let dst_i = ((ay + y) * ATLAS_SIZE + (ax + x)) as usize;
                        self.atlas_r8[dst_i] = alpha;
                    }
                }
            }
            SwashContent::Color => {
                for y in 0..gh {
                    for x in 0..gw {
                        let src_i = ((y * gw + x) as usize) * 4;
                        let dst_i = ((ay + y) * ATLAS_SIZE + (ax + x)) as usize;
                        self.atlas_r8[dst_i] = image.data[src_i + 3];
                    }
                }
            }
        }

        self.atlas_dirty = true;
        self.dirty_y_min = self.dirty_y_min.min(ay);
        self.dirty_y_max = self.dirty_y_max.max((ay + gh + 1).min(ATLAS_SIZE));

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

/// Unified single-pass text measurement, shaping, and shelf-packed R8Unorm glyph atlas powered by `cosmic-text`.
pub struct TextEngine {
    atlas: GlyphAtlas,
    scale_factor: f32,
    layouts: HashMap<u64, CachedTextLayout>,
    ellipsis_cache: HashMap<u64, CachedEllipsis>,
    scratch_buffer: Buffer,
    shape_calls: u64,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    pub fn new() -> Self {
        let mut atlas = GlyphAtlas::new();
        let scratch_buffer = Buffer::new(&mut atlas.font_system, Metrics::new(14.0, 20.0));
        Self {
            atlas,
            scale_factor: 1.0,
            layouts: HashMap::with_capacity(1024),
            ellipsis_cache: HashMap::with_capacity(512),
            scratch_buffer,
            shape_calls: 0,
        }
    }

    pub fn set_scale_factor(&mut self, scale: f32) {
        let clamped = scale.max(0.5);
        if clamped.to_bits() != self.scale_factor.to_bits() {
            self.scale_factor = clamped;
            self.layouts.clear();
            self.ellipsis_cache.clear();
        }
    }

    pub fn cache_counts(&self) -> (usize, usize) {
        let len = self.layouts.len();
        (len, len)
    }

    pub fn shape_calls(&self) -> u64 {
        self.shape_calls
    }

    pub fn take_dirty_atlas(&mut self) -> Option<&[u8]> {
        self.atlas.take_dirty_full()
    }

    pub fn take_dirty_atlas_rect(&mut self) -> Option<DirtyAtlasSlice<'_>> {
        self.atlas.take_dirty_rect()
    }

    #[inline]
    pub fn begin_text_pass(&mut self) {
        self.atlas.atlas_reset_in_pass = false;
    }

    #[inline]
    pub fn take_atlas_reset(&mut self) -> bool {
        std::mem::replace(&mut self.atlas.atlas_reset_in_pass, false)
    }

    #[cfg(test)]
    pub(crate) fn force_atlas_near_full(&mut self) {
        self.atlas.cursor_x = ATLAS_SIZE - 4;
        self.atlas.cursor_y = ATLAS_SIZE - 4;
        self.atlas.shelf_h = 4;
    }

    fn find_slot(
        &self,
        hash: u64,
        text: &str,
        font_bits: u32,
        bold: bool,
        mono: bool,
        max_w_px: i32,
    ) -> Option<u64> {
        let mut slot = hash;
        for _ in 0..8 {
            match self.layouts.get(&slot) {
                Some(entry) if entry.matches(text, font_bits, bold, mono, max_w_px) => {
                    return Some(slot);
                }
                Some(_) => slot = slot.wrapping_add(1),
                None => return None,
            }
        }
        None
    }

    fn insert_layout(&mut self, hash: u64, entry: CachedTextLayout) -> u64 {
        if self.layouts.len() >= MAX_CACHE_ENTRIES {
            self.layouts.clear();
            self.ellipsis_cache.clear();
        }
        let mut slot = hash;
        for _ in 0..8 {
            if !self.layouts.contains_key(&slot) {
                self.layouts.insert(slot, entry);
                return slot;
            }
            slot = slot.wrapping_add(1);
        }
        self.layouts.insert(hash, entry);
        hash
    }

    fn find_ellipsis_slot(
        &self,
        hash: u64,
        text: &str,
        font_bits: u32,
        bold: bool,
        mono: bool,
        max_w_px: i32,
    ) -> Option<u64> {
        let mut slot = hash;
        for _ in 0..4 {
            match self.ellipsis_cache.get(&slot) {
                Some(entry) if entry.matches(text, font_bits, bold, mono, max_w_px) => {
                    if self.layouts.contains_key(&entry.layout_slot) {
                        return Some(entry.layout_slot);
                    }
                    return None;
                }
                Some(_) => slot = slot.wrapping_add(1),
                None => return None,
            }
        }
        None
    }

    fn insert_ellipsis(&mut self, hash: u64, entry: CachedEllipsis) {
        if self.ellipsis_cache.len() >= MAX_CACHE_ENTRIES {
            self.ellipsis_cache.clear();
        }
        let mut slot = hash;
        for _ in 0..4 {
            if !self.ellipsis_cache.contains_key(&slot) {
                self.ellipsis_cache.insert(slot, entry);
                return;
            }
            slot = slot.wrapping_add(1);
        }
        self.ellipsis_cache.insert(hash, entry);
    }

    fn shape_into_scratch(
        &mut self,
        text: &str,
        font_px: f32,
        line_h: f32,
        bold: bool,
        mono: bool,
        max_w_phys: Option<f32>,
    ) {
        self.scratch_buffer.set_metrics_and_size(
            &mut self.atlas.font_system,
            Metrics::new(font_px, line_h),
            max_w_phys,
            None,
        );
        let attrs = make_attrs(bold, mono);
        let shaping = if text.is_ascii() {
            Shaping::Basic
        } else {
            Shaping::Advanced
        };
        self.scratch_buffer
            .set_text(&mut self.atlas.font_system, text, attrs, shaping);
        self.scratch_buffer
            .shape_until_scroll(&mut self.atlas.font_system, false);
        if !text.is_ascii() && !self.atlas.system_fonts_loaded {
            let has_missing_glyph = self
                .scratch_buffer
                .layout_runs()
                .any(|run| run.glyphs.iter().any(|g| g.glyph_id == 0));
            if has_missing_glyph {
                self.atlas.font_system.db_mut().load_system_fonts();
                self.atlas.system_fonts_loaded = true;
                self.scratch_buffer
                    .set_text(&mut self.atlas.font_system, text, attrs, shaping);
                self.scratch_buffer
                    .shape_until_scroll(&mut self.atlas.font_system, false);
            }
        }
        self.shape_calls += 1;
    }

    /// Shapes once and caches both `(logical_w, logical_h)` and physical glyph offsets.
    /// Single-line runs are stored under `max_w_px = -1` so `measure` and `layout_text_instances`
    /// share the exact same entry with zero duplicate shaping.
    fn get_or_shape(
        &mut self,
        text: &str,
        font_size: f32,
        bold: bool,
        mono: bool,
        max_width_logical: Option<f32>,
    ) -> u64 {
        let scale = self.scale_factor;
        let font_bits = font_size.to_bits();

        // Fast-path: check unconstrained single-line entry first (`max_w_px = -1`).
        let unlim_hash = key_hash(text, font_bits, bold, mono, -1);
        if let Some(slot) = self.find_slot(unlim_hash, text, font_bits, bold, mono, -1) {
            let fits_constraint = match max_width_logical {
                Some(limit) => self.layouts[&slot].logical_w <= limit + 1.0,
                None => true,
            };
            if fits_constraint {
                return slot;
            }
        }

        let max_w_px = max_width_logical
            .map(|w| (w * scale).round() as i32)
            .unwrap_or(-1);
        if max_w_px != -1 {
            let constrained_hash = key_hash(text, font_bits, bold, mono, max_w_px);
            if let Some(slot) =
                self.find_slot(constrained_hash, text, font_bits, bold, mono, max_w_px)
            {
                return slot;
            }
        }

        // Integer physical font ppem engages crisp TrueType hinting without fractional blur.
        let font_px = (font_size * scale).round().max(6.0);
        let line_h = (font_px * 1.35).ceil();
        let max_w_phys = max_width_logical.map(|w| w * scale);
        self.shape_into_scratch(text, font_px, line_h, bold, mono, max_w_phys);

        let mut phys_w = 0.0f32;
        let mut phys_h = 0.0f32;
        let mut run_count = 0usize;
        let mut glyphs = Vec::new();

        for run in self.scratch_buffer.layout_runs() {
            run_count += 1;
            phys_w = phys_w.max(run.line_w);
            phys_h = phys_h.max(run.line_top + run.line_height);
            let line_y = run.line_y.round();
            for glyph in run.glyphs.iter() {
                let mut physical = glyph.physical((0.0, line_y), 1.0);
                // Zero vertical subpixel binning keeps horizontal strokes sharp and cuts atlas entries 4x.
                physical.cache_key.y_bin = SubpixelBin::Zero;
                if scale >= 1.75 {
                    physical.cache_key.x_bin = SubpixelBin::Zero;
                }
                glyphs.push(ShapedGlyph {
                    cache_key: physical.cache_key,
                    x: physical.x,
                    y: physical.y,
                });
            }
        }

        let min_line_h = (font_size * 1.35).ceil();
        let logical_w = (phys_w / scale).ceil().max(1.0);
        let logical_h = (phys_h / scale).ceil().max(min_line_h);

        let wrapped = run_count > 1;
        let stored_max_w = if wrapped { max_w_px } else { -1 };
        let store_hash = if stored_max_w == -1 {
            unlim_hash
        } else {
            key_hash(text, font_bits, bold, mono, stored_max_w)
        };

        let entry = CachedTextLayout {
            text: text.into(),
            font_bits,
            bold,
            mono,
            max_w_px: stored_max_w,
            logical_w,
            logical_h,
            glyphs,
        };
        self.insert_layout(store_hash, entry)
    }

    fn measure_scratch_width(
        &mut self,
        text: &str,
        font_px: f32,
        line_h: f32,
        bold: bool,
        mono: bool,
    ) -> f32 {
        self.shape_into_scratch(text, font_px, line_h, bold, mono, None);
        let phys_w = self
            .scratch_buffer
            .layout_runs()
            .map(|r| r.line_w)
            .fold(0.0f32, f32::max);
        (phys_w / self.scale_factor).ceil().max(1.0)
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
        self.set_scale_factor(scale_factor);

        let scale = self.scale_factor;
        let font_bits = cmd.font_size.to_bits();
        let slot = if cmd.text_overflow == TextOverflow::Ellipsis && cmd.rect.w > 8.0 {
            let max_w_px = (cmd.rect.w * scale).round() as i32;
            let ell_hash = key_hash(&cmd.text, font_bits, cmd.bold, cmd.mono, max_w_px);
            if let Some(cached_slot) =
                self.find_ellipsis_slot(ell_hash, &cmd.text, font_bits, cmd.bold, cmd.mono, max_w_px)
            {
                cached_slot
            } else {
                let unlim_slot =
                    self.get_or_shape(&cmd.text, cmd.font_size, cmd.bold, cmd.mono, None);
                let full_w = self
                    .layouts
                    .get(&unlim_slot)
                    .map(|c| c.logical_w)
                    .unwrap_or(0.0);
                let final_slot = if full_w <= cmd.rect.w + 0.5 {
                    unlim_slot
                } else {
                    let font_px = (cmd.font_size * scale).round().max(6.0);
                    let line_h = (font_px * 1.35).ceil();
                    let chars: Vec<(usize, char)> = cmd.text.char_indices().collect();
                    let mut lo = 0usize;
                    let mut hi = chars.len();
                    let mut best = 0usize;
                    let mut probe = String::with_capacity(cmd.text.len() + 4);
                    while lo <= hi {
                        let mid = (lo + hi) / 2;
                        probe.clear();
                        if mid < chars.len() {
                            probe.push_str(&cmd.text[..chars[mid].0]);
                        } else {
                            probe.push_str(&cmd.text);
                        }
                        probe.push('…');
                        let pw = self.measure_scratch_width(
                            &probe,
                            font_px,
                            line_h,
                            cmd.bold,
                            cmd.mono,
                        );
                        if pw <= cmd.rect.w + 0.5 {
                            best = mid;
                            lo = mid + 1;
                        } else if mid == 0 {
                            break;
                        } else {
                            hi = mid - 1;
                        }
                    }
                    probe.clear();
                    if best > 0 && best < chars.len() {
                        probe.push_str(&cmd.text[..chars[best].0]);
                    }
                    probe.push('…');
                    self.get_or_shape(&probe, cmd.font_size, cmd.bold, cmd.mono, None)
                };
                self.insert_ellipsis(
                    ell_hash,
                    CachedEllipsis {
                        text: cmd.text.as_str().into(),
                        font_bits,
                        bold: cmd.bold,
                        mono: cmd.mono,
                        max_w_px,
                        layout_slot: final_slot,
                    },
                );
                final_slot
            }
        } else {
            let max_w_logical = if cmd.text_overflow == TextOverflow::Ellipsis || cmd.rect.w <= 1.0
            {
                None
            } else {
                Some(cmd.rect.w + 2.0)
            };
            self.get_or_shape(&cmd.text, cmd.font_size, cmd.bold, cmd.mono, max_w_logical)
        };

        let cached_w = self.layouts.get(&slot).map(|c| c.logical_w).unwrap_or(0.0);
        let align_dx = match cmd.text_align {
            TextAlign::Left => 0.0,
            TextAlign::Center => (cmd.rect.w - cached_w).max(0.0) * 0.5,
            TextAlign::Right => (cmd.rect.w - cached_w).max(0.0),
        };
        let ox = ((cmd.rect.x + align_dx) * scale).round() as i32;
        let oy = (cmd.rect.y * scale).round() as i32;
        let tint = cmd.color.to_array();
        let clip_rect = if cmd.clip_radius > 0.01 {
            [
                (cmd.clip_rect.x * scale).round(),
                (cmd.clip_rect.y * scale).round(),
                (cmd.clip_rect.w * scale).round(),
                (cmd.clip_rect.h * scale).round(),
            ]
        } else {
            [
                (cmd.clip_rect.x * scale).floor(),
                (cmd.clip_rect.y * scale).floor(),
                (cmd.clip_rect.w * scale).ceil(),
                (cmd.clip_rect.h * scale).ceil(),
            ]
        };

        // Disjoint field borrows: &self.layouts and &mut self.atlas compile cleanly with zero inner HashMap probes.
        if let Some(cached) = self.layouts.get(&slot) {
            for g in &cached.glyphs {
                if let Some(entry) = self.atlas.get_or_rasterize(g.cache_key) {
                    if entry.width == 0 || entry.height == 0 {
                        continue;
                    }
                    let gx = (ox + g.x + entry.left) as f32;
                    let gy = (oy + g.y - entry.top) as f32;
                    out.push(TexInstance {
                        rect: [gx, gy, entry.width as f32, entry.height as f32],
                        uv_rect: entry.uv,
                        tint,
                        clip_rect,
                        mode: 1,
                        tex_size: [0, 0],
                        clip_radius: cmd.clip_radius * scale,
                    });
                }
            }
        }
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
        let slot = self.get_or_shape(text, font_size, bold, mono, max_width);
        let entry = &self.layouts[&slot];
        (entry.logical_w, entry.logical_h)
    }
}

#[inline]
fn key_hash(text: &str, font_bits: u32, bold: bool, mono: bool, max_w_px: i32) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in text.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let flags = ((bold as u32) << 1) | (mono as u32);
    for v in [font_bits, max_w_px as u32, flags] {
        for b in v.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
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
