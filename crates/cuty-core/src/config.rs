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

/// Basic user configuration persisted in `%APPDATA%\cuty\config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub hotkey: String,
    pub launch_at_login: bool,
    pub theme: ThemePreset,
    pub size: SizePreset,
    pub backdrop: BackdropMode,
    /// Card surface opacity percentage (`40..=100`, default `80`).
    pub opacity_percent: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: "Alt+Space".to_owned(),
            launch_at_login: false,
            theme: ThemePreset::Obsidian,
            size: SizePreset::Standard,
            backdrop: BackdropMode::Subtle,
            opacity_percent: 80,
        }
    }
}

impl Config {
    /// Alpha byte for the main results sheet (`40%..=100%`).
    pub fn sheet_alpha(&self) -> u8 {
        let pct = u16::from(self.opacity_percent.clamp(40, 100));
        ((pct * 255 + 50) / 100) as u8
    }

    /// Alpha byte for the floating search capsule and sub-views (slightly denser for contrast).
    pub fn capsule_alpha(&self) -> u8 {
        let pct = u16::from(self.opacity_percent.saturating_add(4).clamp(44, 100));
        ((pct * 255 + 50) / 100) as u8
    }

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
             # Glass opacity percentage: 40..=100\n\
             opacity = {}\n",
            self.hotkey,
            self.launch_at_login,
            self.theme.as_str(),
            self.size.as_str(),
            self.backdrop.as_str(),
            self.opacity_percent.clamp(40, 100),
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
                "opacity" => {
                    config.opacity_percent = if let Ok(n) = val.parse::<u8>() {
                        n.clamp(40, 100)
                    } else {
                        match val.to_ascii_lowercase().as_str() {
                            "solid" => 96,
                            "glass" => 68,
                            "clear" => 56,
                            _ => 80,
                        }
                    };
                }
                _ => {}
            }
        }
        config
    }
}

