#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    #[inline]
    pub const fn rgb_u8(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: 1.0,
        }
    }

    #[inline]
    pub const fn rgba_u8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    #[inline]
    pub const fn hex(rgb: u32) -> Self {
        Self::rgb_u8(
            ((rgb >> 16) & 0xFF) as u8,
            ((rgb >> 8) & 0xFF) as u8,
            (rgb & 0xFF) as u8,
        )
    }

    #[inline]
    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    #[inline]
    pub const fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

/// Living Slate design tokens synchronized with ZeroUI (.NET / React).
#[derive(Debug, Clone, Copy)]
pub struct ZTheme {
    pub is_dark: bool,
    pub bg_primary: Color,
    pub bg_card: Color,
    pub bg_input: Color,
    pub bg_hover: Color,
    pub bg_active: Color,
    pub border_default: Color,
    pub border_subtle: Color,
    pub primary_accent: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
}

impl ZTheme {
    pub const fn clean_light() -> Self {
        Self {
            is_dark: false,
            bg_primary: Color::hex(0xF8FAFC),
            bg_card: Color::hex(0xFFFFFF),
            bg_input: Color::hex(0xF1F5F9),
            bg_hover: Color::hex(0xE2E8F0),
            bg_active: Color::hex(0xCBD5E1),
            border_default: Color::hex(0xCBD5E1),
            border_subtle: Color::hex(0xE2E8F0),
            primary_accent: Color::hex(0x0284C7),
            selection_bg: Color::rgba_u8(2, 132, 199, 34),
            selection_fg: Color::hex(0xFFFFFF),
            text_primary: Color::hex(0x0F172A),
            text_secondary: Color::hex(0x334155),
            text_muted: Color::hex(0x475569),
            success: Color::hex(0x16A34A),
            warning: Color::hex(0xD97706),
            danger: Color::hex(0xDC2626),
        }
    }

    pub const fn obsidian_dark() -> Self {
        Self {
            is_dark: true,
            bg_primary: Color::hex(0x0D1117),
            bg_card: Color::hex(0x161B22),
            bg_input: Color::hex(0x1E242E),
            bg_hover: Color::hex(0x28303D),
            bg_active: Color::hex(0x323C4C),
            border_default: Color::hex(0x30363D),
            border_subtle: Color::hex(0x21262D),
            primary_accent: Color::hex(0x38BDF8),
            selection_bg: Color::rgba_u8(56, 189, 248, 42),
            selection_fg: Color::hex(0x0F172A),
            text_primary: Color::hex(0xF1F5F9),
            text_secondary: Color::hex(0x94A3B8),
            text_muted: Color::hex(0x8B949E),
            success: Color::hex(0x22C55E),
            warning: Color::hex(0xF59E0B),
            danger: Color::hex(0xEF4444),
        }
    }

    #[inline]
    pub const fn semantic_success_fg(&self) -> Color {
        if self.is_dark {
            self.success
        } else {
            Color::hex(0x15803D)
        }
    }

    #[inline]
    pub const fn semantic_warning_fg(&self) -> Color {
        if self.is_dark {
            self.warning
        } else {
            Color::hex(0xB45309)
        }
    }

    #[inline]
    pub const fn semantic_danger_fg(&self) -> Color {
        if self.is_dark {
            self.danger
        } else {
            Color::hex(0xB91C1C)
        }
    }
}
