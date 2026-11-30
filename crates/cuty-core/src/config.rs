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
    /// User-defined folder shortcuts (`(name, path)`) searchable in the launcher.
    pub folders: Vec<(String, String)>,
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
            folders: Vec::new(),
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
        let mut out = format!(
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
        );

        if !self.folders.is_empty() {
            out.push_str("\n# Folder shortcuts (Name = 'C:\\path\\to\\folder')\n[folders]\n");
            for (name, path) in &self.folders {
                let needs_quotes = name.contains(' ') || name.contains('=');
                if needs_quotes {
                    out.push_str(&format!("\"{name}\" = '{path}'\n"));
                } else {
                    out.push_str(&format!("{name} = '{path}'\n"));
                }
            }
        }

        out
    }

    pub fn from_toml(content: &str) -> Self {
        let mut config = Self::default();
        let mut in_folders = false;

        for raw_line in content.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                let section = trimmed[1..trimmed.len() - 1].trim();
                in_folders = section.eq_ignore_ascii_case("folders");
                continue;
            }

            let line = strip_inline_comment(trimmed);
            let Some((raw_key, raw_val)) = line.split_once('=') else {
                continue;
            };
            let key = raw_key.trim().trim_matches('"').trim_matches('\'');
            let val_trimmed = raw_val.trim();

            if in_folders {
                let path = parse_toml_string(val_trimmed);
                if !key.is_empty() && !path.is_empty() {
                    config.folders.push((key.to_owned(), path));
                }
                continue;
            }

            let val = parse_toml_string(val_trimmed);
            match key {
                "hotkey" if !val.is_empty() => config.hotkey = val,
                "launch_at_login" => {
                    if let Ok(parsed) = val.parse::<bool>() {
                        config.launch_at_login = parsed;
                    }
                }
                "theme" => config.theme = ThemePreset::parse(&val),
                "size" => config.size = SizePreset::parse(&val),
                "backdrop" => config.backdrop = BackdropMode::parse(&val),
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

fn strip_inline_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double => return line[..idx].trim_end(),
            _ => {}
        }
    }
    line
}

fn parse_toml_string(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        raw[1..raw.len() - 1].to_owned()
    } else if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        raw[1..raw.len() - 1].replace("\\\\", "\\")
    } else {
        raw.to_owned()
    }
}

