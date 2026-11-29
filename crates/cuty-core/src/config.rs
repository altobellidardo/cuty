/// Curated dark theme presets for Cuty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreset {
    #[default]
    Obsidian,
    Midnight,
    Nord,
    Rose,
}

impl ThemePreset {
    pub const ALL: [Self; 4] = [Self::Obsidian, Self::Midnight, Self::Nord, Self::Rose];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Obsidian => "obsidian",
            Self::Midnight => "midnight",
            Self::Nord => "nord",
            Self::Rose => "rose",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::Midnight => "Midnight",
            Self::Nord => "Nord",
            Self::Rose => "Rose",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "midnight" => Self::Midnight,
            "nord" => Self::Nord,
            "rose" => Self::Rose,
            _ => Self::Obsidian,
        }
    }
}

/// Fixed window size presets for Cuty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SizePreset {
    Compact,
    #[default]
    Standard,
    Large,
}

impl SizePreset {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Standard, Self::Large];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Standard => "standard",
            Self::Large => "large",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Standard => "Standard",
            Self::Large => "Large",
        }
    }

    pub fn width(self) -> f32 {
        match self {
            Self::Compact => 620.0,
            Self::Standard => 680.0,
            Self::Large => 760.0,
        }
    }

    pub fn visible_rows(self) -> usize {
        match self {
            Self::Compact => 6,
            Self::Standard => 7,
            Self::Large => 9,
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "compact" => Self::Compact,
            "large" => Self::Large,
            _ => Self::Standard,
        }
    }
}

/// Screen backdrop dimming intensity behind the floating launcher window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropMode {
    Off,
    #[default]
    Subtle,
    Strong,
}

impl BackdropMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Subtle, Self::Strong];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Subtle => "subtle",
            Self::Strong => "strong",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Subtle => "Subtle",
            Self::Strong => "Strong",
        }
    }

    /// Win32 `LWA_ALPHA` opacity byte (0 = hidden, 255 = opaque black).
    pub fn alpha(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::Subtle => 70,
            Self::Strong => 140,
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" => Self::Off,
            "strong" => Self::Strong,
            _ => Self::Subtle,
        }
    }
}

/// Card surface translucency presets for Cuty's floating glass UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlassOpacity {
    Solid,
    #[default]
    Balanced,
    Glass,
    Clear,
}

impl GlassOpacity {
    pub const ALL: [Self; 4] = [Self::Solid, Self::Balanced, Self::Glass, Self::Clear];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Balanced => "balanced",
            Self::Glass => "glass",
            Self::Clear => "clear",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Balanced => "80%",
            Self::Glass => "68%",
            Self::Clear => "56%",
        }
    }

    /// Alpha byte for the main results sheet.
    pub fn sheet_alpha(self) -> u8 {
        match self {
            Self::Solid => 0xF5,
            Self::Balanced => 0xCC,
            Self::Glass => 0xAD,
            Self::Clear => 0x8F,
        }
    }

    /// Alpha byte for the floating search capsule and sub-views.
    pub fn capsule_alpha(self) -> u8 {
        match self {
            Self::Solid => 0xFA,
            Self::Balanced => 0xD6,
            Self::Glass => 0xB8,
            Self::Clear => 0x99,
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "solid" => Self::Solid,
            "glass" => Self::Glass,
            "clear" => Self::Clear,
            _ => Self::Balanced,
        }
    }
}

/// Basic user configuration persisted in `%APPDATA%\cuty\config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub hotkey: String,
    pub launch_at_login: bool,
    pub theme: ThemePreset,
    pub size: SizePreset,
    pub backdrop: BackdropMode,
    pub opacity: GlassOpacity,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: "Alt+Space".to_owned(),
            launch_at_login: false,
            theme: ThemePreset::Obsidian,
            size: SizePreset::Standard,
            backdrop: BackdropMode::Subtle,
            opacity: GlassOpacity::Balanced,
        }
    }
}

impl Config {
    pub fn to_toml(&self) -> String {
        format!(
            "# Cuty launcher configuration\n\
             # Supported hotkeys: Alt+Space, Ctrl+Space, Ctrl+Alt+Space\n\
             hotkey = \"{}\"\n\
             launch_at_login = {}\n\
             # Themes: obsidian, midnight, nord, rose\n\
             theme = \"{}\"\n\
             # Window size: compact, standard, large\n\
             size = \"{}\"\n\
             # Backdrop dim: off, subtle, strong\n\
             backdrop = \"{}\"\n\
             # Glass opacity: solid, balanced, glass, clear\n\
             opacity = \"{}\"\n",
            self.hotkey,
            self.launch_at_login,
            self.theme.as_str(),
            self.size.as_str(),
            self.backdrop.as_str(),
            self.opacity.as_str(),
        )
    }

    pub fn from_toml(content: &str) -> Self {
        let mut config = Self::default();
        for raw_line in content.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            let Some((key, val)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let val = val.trim().trim_matches('"').trim_matches('\'');

            match key {
                "hotkey" if !val.is_empty() => config.hotkey = val.to_owned(),
                "launch_at_login" => {
                    if let Ok(parsed) = val.parse::<bool>() {
                        config.launch_at_login = parsed;
                    }
                }
                "theme" => config.theme = ThemePreset::parse(val),
                "size" => config.size = SizePreset::parse(val),
                "backdrop" => config.backdrop = BackdropMode::parse(val),
                "opacity" => config.opacity = GlassOpacity::parse(val),
                _ => {}
            }
        }
        config
    }
}

