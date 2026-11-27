use cuty_core::{SizePreset, ThemePreset};

pub const CALC_CARD_HEIGHT: f32 = 96.0;
pub const CURRENCY_PANEL_HEIGHT: f32 = 132.0;
pub const OUTER_BORDER: f32 = 1.0;
pub const BEZEL_INSET: f32 = 4.0;
pub const INNER_BORDER: f32 = 1.0;
pub const OUTER_RADIUS: f32 = 18.0;
pub const INNER_RADIUS: f32 = OUTER_RADIUS - OUTER_BORDER - BEZEL_INSET;
pub const ROW_HEIGHT: f32 = 36.0;
pub const ROW_GAP: f32 = 4.0;
pub const HEADER_HEIGHT: f32 = 44.0;
pub const FOOTER_HEIGHT: f32 = 32.0;
pub const OUTER_PADDING: f32 = 12.0;
pub const SECTION_GAP: f32 = 8.0;

pub fn list_height(size: SizePreset) -> f32 {
    let rows = size.visible_rows() as f32;
    rows * ROW_HEIGHT + (rows - 1.0) * ROW_GAP
}

pub fn window_height(size: SizePreset) -> f32 {
    (OUTER_BORDER + BEZEL_INSET + INNER_BORDER + OUTER_PADDING) * 2.0
        + HEADER_HEIGHT
        + list_height(size)
        + FOOTER_HEIGHT
        + SECTION_GAP * 2.0
}

#[derive(Clone, Copy)]
pub struct ThemePalette {
    pub outer_bg: u32,
    pub outer_border: u32,
    pub surface: u32,
    pub inner_border: u32,
    pub elevated: u32,
    pub active_row_bg: u32,
    pub active_row_border: u32,
    pub hover: u32,
    pub subtle_border: u32,
    pub accent: u32,
    pub selection_bg: u32,
}

impl ThemePalette {
    pub fn from_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::Obsidian => Self {
                outer_bg: 0x101014,
                outer_border: 0x27272e,
                surface: 0x17171c,
                inner_border: 0x383842,
                elevated: 0x222229,
                active_row_bg: 0x182936,
                active_row_border: 0x28475c,
                hover: 0x1e1e25,
                subtle_border: 0x3b3b45,
                accent: 0x38bdf8,
                selection_bg: 0x0369a1cc,
            },
            ThemePreset::Midnight => Self {
                outer_bg: 0x0b0b14,
                outer_border: 0x23233a,
                surface: 0x12121f,
                inner_border: 0x333352,
                elevated: 0x1e1e33,
                active_row_bg: 0x221d3d,
                active_row_border: 0x3e336b,
                hover: 0x18182a,
                subtle_border: 0x363656,
                accent: 0xa78bfa,
                selection_bg: 0x6d28d9cc,
            },
            ThemePreset::Nord => Self {
                outer_bg: 0x1e222a,
                outer_border: 0x323946,
                surface: 0x252a34,
                inner_border: 0x434c5e,
                elevated: 0x313846,
                active_row_bg: 0x283c4a,
                active_row_border: 0x3f5f75,
                hover: 0x2b313e,
                subtle_border: 0x4c566a,
                accent: 0x88c0d0,
                selection_bg: 0x4c7c8fcc,
            },
            ThemePreset::Rose => Self {
                outer_bg: 0x130e12,
                outer_border: 0x30222b,
                surface: 0x1b1419,
                inner_border: 0x473340,
                elevated: 0x291e26,
                active_row_bg: 0x331a26,
                active_row_border: 0x5c2d42,
                hover: 0x22181f,
                subtle_border: 0x4d3745,
                accent: 0xfb7185,
                selection_bg: 0xbe123ccc,
            },
        }
    }
}

