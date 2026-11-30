use crate::{ItemAction, LauncherItem};

/// RGB color with lossless HEX, RGB, and HSL formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub fn as_u32(self) -> u32 {
        (u32::from(self.r) << 16) | (u32::from(self.g) << 8) | u32::from(self.b)
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_rgb_string(self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    pub fn to_hsl_string(self) -> String {
        let r = f32::from(self.r) / 255.0;
        let g = f32::from(self.g) / 255.0;
        let b = f32::from(self.b) / 255.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let l = (max + min) / 2.0;

        let (h, s) = if delta.abs() < f32::EPSILON {
            (0.0, 0.0)
        } else {
            let s = delta / (1.0 - (2.0 * l - 1.0).abs());
            let mut h = if (max - r).abs() < f32::EPSILON {
                60.0 * (((g - b) / delta) % 6.0)
            } else if (max - g).abs() < f32::EPSILON {
                60.0 * (((b - r) / delta) + 2.0)
            } else {
                60.0 * (((r - g) / delta) + 4.0)
            };
            if h < 0.0 {
                h += 360.0;
            }
            (h, s)
        };

        format!(
            "hsl({}, {}%, {}%)",
            h.round() as u16 % 360,
            (s * 100.0).round() as u8,
            (l * 100.0).round() as u8
        )
    }

    /// Parses `#RRGGBB`, `#RGB`, or `rgb(r, g, b)` strings.
    pub fn parse(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        if let Some(hex) = trimmed.strip_prefix('#') {
            if hex.len() == 6 {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                return Some(Self { r, g, b });
            }
            if hex.len() == 3 {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                return Some(Self { r, g, b });
            }
        }

        let lower = trimmed.to_ascii_lowercase();
        if let Some(inner) = lower
            .strip_prefix("rgb(")
            .and_then(|s| s.strip_suffix(')'))
        {
            let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
            if parts.len() == 3 {
                let r = parts[0].parse::<u8>().ok()?;
                let g = parts[1].parse::<u8>().ok()?;
                let b = parts[2].parse::<u8>().ok()?;
                return Some(Self { r, g, b });
            }
        }

        None
    }
}

pub fn resolve_color_query(query: &str) -> Vec<LauncherItem> {
    let Some(c) = RgbColor::parse(query) else {
        return Vec::new();
    };
    let hex = c.to_hex();
    let rgb = c.to_rgb_string();
    let hsl = c.to_hsl_string();

    vec![
        LauncherItem {
            id: format!("color:hex:{hex}"),
            title: hex.clone(),
            subtitle: "HEX · Enter to copy".to_owned(),
            aliases: Vec::new(),
            action: ItemAction::CopyToClipboard(hex),
        },
        LauncherItem {
            id: format!("color:rgb:{rgb}"),
            title: rgb.clone(),
            subtitle: "RGB · Enter to copy".to_owned(),
            aliases: Vec::new(),
            action: ItemAction::CopyToClipboard(rgb),
        },
        LauncherItem {
            id: format!("color:hsl:{hsl}"),
            title: hsl.clone(),
            subtitle: "HSL · Enter to copy".to_owned(),
            aliases: Vec::new(),
            action: ItemAction::CopyToClipboard(hsl),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_hex_rgb_and_hsl_accurately() {
        let c = RgbColor::parse("#38bdf8").expect("parse hex");
        assert_eq!(c, RgbColor { r: 56, g: 189, b: 248 });
        assert_eq!(c.to_hex(), "#38BDF8");
        assert_eq!(c.to_rgb_string(), "rgb(56, 189, 248)");
        assert_eq!(c.to_hsl_string(), "hsl(198, 93%, 60%)");
    }

    #[test]
    fn parses_short_hex_and_rgb_function() {
        assert_eq!(RgbColor::parse("#fff"), Some(RgbColor { r: 255, g: 255, b: 255 }));
        assert_eq!(
            RgbColor::parse("rgb(16, 32, 48)"),
            Some(RgbColor { r: 16, g: 32, b: 48 })
        );
        assert_eq!(RgbColor::parse("not a color"), None);
    }
}
