use cuty_core::{SizePreset, ThemePreset};
use gpui::{BoxShadow, Rgba, hsla, point, px, rgba};

pub const CALC_CARD_HEIGHT: f32 = 96.0;
pub const INSTANT_CARD_HEIGHT: f32 = 136.0;
pub const CURRENCY_PANEL_HEIGHT: f32 = 132.0;
pub const INNER_BORDER: f32 = 1.0;
pub const OUTER_RADIUS: f32 = 18.0;
pub const INNER_RADIUS: f32 = 18.0;
pub const ROW_HEIGHT: f32 = 36.0;
pub const ROW_GAP: f32 = 4.0;
pub const HEADER_HEIGHT: f32 = 48.0;
pub const DETACHED_GAP: f32 = 10.0;
pub const FOOTER_HEIGHT: f32 = 32.0;
pub const OUTER_PADDING: f32 = 12.0;
pub const SECTION_GAP: f32 = 8.0;
pub const SHADOW_MARGIN: f32 = 48.0;

/// Combines a 24-bit RGB hex color with a subtle glass lift and 8-bit alpha channel.
pub fn glass(hex: u32, alpha: u8) -> Rgba {
    let r = (((hex >> 16) & 0xFF) + 12).min(255);
    let g = (((hex >> 8) & 0xFF) + 14).min(255);
    let b = ((hex & 0xFF) + 18).min(255);
    rgba((r << 24) | (g << 16) | (b << 8) | u32::from(alpha))
}

/// Soft outer elevation shadow tuned for translucent GPUI cards (GPUI fills the interior
/// of a `BoxShadow`, so low alpha keeps the glass translucency uniform across the whole card).
pub fn floating_shadows() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: hsla(0.0, 0.0, 0.0, 0.16),
        offset: point(px(0.0), px(8.0)),
        blur_radius: px(28.0),
        spread_radius: px(0.0),
    }]
}

pub fn list_height(size: SizePreset) -> f32 {
    let rows = size.visible_rows() as f32;
    rows * ROW_HEIGHT + (rows - 1.0) * ROW_GAP
}

pub fn window_width(size: SizePreset) -> f32 {
    size.width() + SHADOW_MARGIN * 2.0
}

pub fn window_height(size: SizePreset) -> f32 {
    SHADOW_MARGIN * 2.0
        + HEADER_HEIGHT
        + DETACHED_GAP
        + (INNER_BORDER + OUTER_PADDING) * 2.0
        + list_height(size)
        + SECTION_GAP
        + FOOTER_HEIGHT
}

#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub outer_bg: u32,
    pub surface: u32,
    pub inner_border: u32,
    pub elevated: u32,
    pub active_row_bg: u32,
    pub active_row_border: u32,
    pub hover: u32,
    pub subtle_border: u32,
    pub accent: u32,
    pub accent_fg: u32,
    pub selection_bg: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub success: u32,
    pub danger: u32,
    pub danger_text: u32,
    pub danger_border: u32,
    pub hover_overlay: u32,
    pub selected_border: u32,
    pub divider: u32,
    pub keycap_text: u32,
}

impl ThemePalette {
    pub fn from_preset(preset: ThemePreset) -> Self {
        if preset == ThemePreset::Paper {
            return Self {
                outer_bg: 0xe9ecf1,
                surface: 0xf4f5f7,
                inner_border: 0xd4d4d8,
                elevated: 0xe4e4e7,
                active_row_bg: 0xe0f2fe,
                active_row_border: 0x7dd3fc,
                hover: 0xeaebef,
                subtle_border: 0xd4d4d8,
                accent: 0x0284c7,
                accent_fg: 0xffffff,
                selection_bg: 0x38bdf866,
                text_primary: 0x18181b,
                text_secondary: 0x52525b,
                text_muted: 0x71717a,
                success: 0x059669,
                danger: 0xdc2626,
                danger_text: 0xb91c1c,
                danger_border: 0xfca5a5,
                hover_overlay: 0x0000000a,
                selected_border: 0x00000024,
                divider: 0x00000014,
                keycap_text: 0x3f3f46,
            };
        }

        let (
            outer_bg,
            surface,
            inner_border,
            elevated,
            active_row_bg,
            active_row_border,
            hover,
            subtle_border,
            accent,
            selection_bg,
        ) = match preset {
            ThemePreset::Obsidian => (
                0x101014, 0x17171c, 0x383842, 0x222229, 0x182936, 0x28475c, 0x1e1e25, 0x3b3b45,
                0x38bdf8, 0x0369a1cc,
            ),
            ThemePreset::Midnight => (
                0x0b0b14, 0x12121f, 0x333352, 0x1e1e33, 0x221d3d, 0x3e336b, 0x18182a, 0x363656,
                0xa78bfa, 0x6d28d9cc,
            ),
            ThemePreset::Nord => (
                0x1e222a, 0x252a34, 0x434c5e, 0x313846, 0x283c4a, 0x3f5f75, 0x2b313e, 0x4c566a,
                0x88c0d0, 0x4c7c8fcc,
            ),
            ThemePreset::Paper => unreachable!(),
        };

        Self {
            outer_bg,
            surface,
            inner_border,
            elevated,
            active_row_bg,
            active_row_border,
            hover,
            subtle_border,
            accent,
            accent_fg: 0x09090b,
            selection_bg,
            text_primary: 0xf4f4f5,
            text_secondary: 0xa1a1aa,
            text_muted: 0x71717a,
            success: 0x34d399,
            danger: 0xf87171,
            danger_text: 0xfca5a5,
            danger_border: 0x7f1d1d,
            hover_overlay: 0xffffff12,
            selected_border: 0xffffff30,
            divider: 0xffffff14,
            keycap_text: 0xd4d4d8,
        }
    }
}

