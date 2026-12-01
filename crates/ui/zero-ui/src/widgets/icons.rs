use zero_ui_core::{box_el, text_static, Color, Element};

/// Crisp geometric and symbol icon set for desktop UI controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZIcon {
    Check,
    ChevronDown,
    ChevronUp,
    ChevronLeft,
    ChevronRight,
    Close,
    Plus,
    Minus,
    Search,
    Filter,
    Folder,
    Image,
    Info,
    Sun,
    Moon,
    Settings,
    AlertTriangle,
    CheckCircle,
    XCircle,
}

impl ZIcon {
    #[inline]
    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Check => "\u{2713}",
            Self::ChevronDown => "\u{25BE}",
            Self::ChevronUp => "\u{25B4}",
            Self::ChevronLeft => "\u{2039}",
            Self::ChevronRight => "\u{203A}",
            Self::Close => "\u{2715}",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Search => "\u{2315}",
            Self::Filter => "\u{2AE7}",
            Self::Folder => "\u{25A4}",
            Self::Image => "\u{25A3}",
            Self::Info => "\u{24D8}",
            Self::Sun => "\u{2600}",
            Self::Moon => "\u{263E}",
            Self::Settings => "\u{2699}",
            Self::AlertTriangle => "\u{26A0}",
            Self::CheckCircle => "\u{25CF}",
            Self::XCircle => "\u{2297}",
        }
    }
}

/// Renders a geometric SDF icon (`Plus`, `Minus`) or centered symbol icon at `size` logical px.
pub fn z_icon(icon: ZIcon, size: f32, color: Color) -> Element {
    let s = size.max(8.0);
    let bar_len = (s * 0.72).max(6.0);
    let stroke = (s * 0.14).clamp(1.25, 2.0);
    let half = (s * 0.5).floor();

    match icon {
        ZIcon::Minus => box_el().w(s).h(s).child(
            box_el()
                .absolute()
                .left((s - bar_len) * 0.5)
                .top(half - stroke * 0.5)
                .w(bar_len)
                .h(stroke)
                .rounded(stroke * 0.5)
                .bg(color),
        ),
        ZIcon::Plus => box_el()
            .w(s)
            .h(s)
            .child(
                box_el()
                    .absolute()
                    .left((s - bar_len) * 0.5)
                    .top(half - stroke * 0.5)
                    .w(bar_len)
                    .h(stroke)
                    .rounded(stroke * 0.5)
                    .bg(color),
            )
            .child(
                box_el()
                    .absolute()
                    .left(half - stroke * 0.5)
                    .top((s - bar_len) * 0.5)
                    .w(stroke)
                    .h(bar_len)
                    .rounded(stroke * 0.5)
                    .bg(color),
            ),
        _ => box_el()
            .w(s)
            .h(s)
            .items_center()
            .justify_center()
            .child(
                text_static(icon.glyph())
                    .font_size(s)
                    .color(color)
                    .text_center(),
            ),
    }
}
