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

    #[inline]
    pub fn lerp(self, other: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        Color {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    #[inline]
    pub const fn darken(self, factor: f32) -> Color {
        let f = if factor < 0.0 {
            0.0
        } else if factor > 1.0 {
            1.0
        } else {
            factor
        };
        Color {
            r: self.r * f,
            g: self.g * f,
            b: self.b * f,
            a: self.a,
        }
    }

    #[inline]
    pub fn lighten(self, amount: f32) -> Color {
        self.lerp(
            Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: self.a,
            },
            amount,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Density {
    Compact,
    #[default]
    Standard,
    Comfortable,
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
    pub focus_ring: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub control_height: f32,
    pub font_size_sm: f32,
    pub font_size_md: f32,
    pub font_size_lg: f32,
}

impl ZTheme {
    pub const fn clean_light() -> Self {
        let accent = Color::hex(0x0284C7);
        Self {
            is_dark: false,
            bg_primary: Color::hex(0xF8FAFC),
            bg_card: Color::hex(0xFFFFFF),
            bg_input: Color::hex(0xF1F5F9),
            bg_hover: Color::hex(0xE2E8F0),
            bg_active: Color::hex(0xCBD5E1),
            border_default: Color::hex(0xCBD5E1),
            border_subtle: Color::hex(0xE2E8F0),
            primary_accent: accent,
            focus_ring: accent.with_alpha(0.75),
            selection_bg: Color::rgba_u8(2, 132, 199, 34),
            selection_fg: Color::hex(0xFFFFFF),
            text_primary: Color::hex(0x0F172A),
            text_secondary: Color::hex(0x334155),
            text_muted: Color::hex(0x475569),
            success: Color::hex(0x16A34A),
            warning: Color::hex(0xD97706),
            danger: Color::hex(0xDC2626),
            radius_sm: 4.0,
            radius_md: 6.0,
            radius_lg: 8.0,
            control_height: 28.0,
            font_size_sm: 11.5,
            font_size_md: 12.5,
            font_size_lg: 14.5,
        }
    }

    pub const fn obsidian_dark() -> Self {
        let accent = Color::hex(0x38BDF8);
        Self {
            is_dark: true,
            bg_primary: Color::hex(0x0D1117),
            bg_card: Color::hex(0x161B22),
            bg_input: Color::hex(0x1E242E),
            bg_hover: Color::hex(0x28303D),
            bg_active: Color::hex(0x323C4C),
            border_default: Color::hex(0x30363D),
            border_subtle: Color::hex(0x21262D),
            primary_accent: accent,
            focus_ring: accent.with_alpha(0.75),
            selection_bg: Color::rgba_u8(56, 189, 248, 42),
            selection_fg: Color::hex(0x0F172A),
            text_primary: Color::hex(0xF1F5F9),
            text_secondary: Color::hex(0x94A3B8),
            text_muted: Color::hex(0x8B949E),
            success: Color::hex(0x22C55E),
            warning: Color::hex(0xF59E0B),
            danger: Color::hex(0xEF4444),
            radius_sm: 4.0,
            radius_md: 6.0,
            radius_lg: 8.0,
            control_height: 28.0,
            font_size_sm: 11.5,
            font_size_md: 12.5,
            font_size_lg: 14.5,
        }
    }

    #[inline]
    pub const fn with_density(mut self, density: Density) -> Self {
        match density {
            Density::Compact => {
                self.control_height = 24.0;
                self.font_size_sm = 11.0;
                self.font_size_md = 12.0;
                self.font_size_lg = 13.5;
                self.radius_sm = 3.0;
                self.radius_md = 5.0;
                self.radius_lg = 6.0;
            }
            Density::Standard => {
                self.control_height = 28.0;
                self.font_size_sm = 11.5;
                self.font_size_md = 12.5;
                self.font_size_lg = 14.5;
                self.radius_sm = 4.0;
                self.radius_md = 6.0;
                self.radius_lg = 8.0;
            }
            Density::Comfortable => {
                self.control_height = 34.0;
                self.font_size_sm = 12.0;
                self.font_size_md = 13.5;
                self.font_size_lg = 15.5;
                self.radius_sm = 5.0;
                self.radius_md = 8.0;
                self.radius_lg = 10.0;
            }
        }
        self
    }

    #[inline]
    pub const fn with_accent(mut self, accent: Color) -> Self {
        self.primary_accent = accent;
        self.focus_ring = accent.with_alpha(0.75);
        self.selection_bg = accent.with_alpha(if self.is_dark { 0.165 } else { 0.133 });
        self
    }

    #[inline]
    pub const fn with_radius(mut self, sm: f32, md: f32, lg: f32) -> Self {
        self.radius_sm = sm;
        self.radius_md = md;
        self.radius_lg = lg;
        self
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
