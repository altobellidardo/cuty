use crate::quicklinks::{Quicklink, QuicklinkKind, next_quicklink_id};

/// Curated theme presets for Cuty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreset {
    #[default]
    Obsidian,
    Midnight,
    Nord,
    Paper,
}

impl ThemePreset {
    pub const ALL: [Self; 4] = [Self::Obsidian, Self::Midnight, Self::Nord, Self::Paper];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Obsidian => "obsidian",
            Self::Midnight => "midnight",
            Self::Nord => "nord",
            Self::Paper => "paper",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::Midnight => "Midnight",
            Self::Nord => "Nord",
            Self::Paper => "Paper",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "midnight" => Self::Midnight,
            "nord" => Self::Nord,
            "paper" => Self::Paper,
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

/// Home screen layout when the search input is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HomeMode {
    #[default]
    List,
    Zen,
}

impl HomeMode {
    pub const ALL: [Self; 2] = [Self::List, Self::Zen];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Zen => "zen",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::List => "List",
            Self::Zen => "Zen",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "zen" => Self::Zen,
            _ => Self::List,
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
    pub home_mode: HomeMode,
    /// Card surface opacity percentage (`40..=100`, default `80`).
    pub opacity_percent: u8,
    /// Application IDs hidden from launcher search results.
    pub hidden_apps: Vec<String>,
    /// User-defined folder and web link quicklinks searchable in the launcher.
    pub quicklinks: Vec<Quicklink>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: "Alt+Space".to_owned(),
            launch_at_login: false,
            theme: ThemePreset::Obsidian,
            size: SizePreset::Standard,
            backdrop: BackdropMode::Subtle,
            home_mode: HomeMode::List,
            opacity_percent: 80,
            hidden_apps: Vec::new(),
            quicklinks: Vec::new(),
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
             # Themes: obsidian, midnight, nord, paper\n\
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
        if self.home_mode != HomeMode::List {
            out.push_str(&format!("home_mode = \"{}\"\n", self.home_mode.as_str()));
        }

        if !self.hidden_apps.is_empty() {
            let encoded: Vec<String> = self
                .hidden_apps
                .iter()
                .map(|id| format_toml_string(id))
                .collect();
            out.push_str(&format!("hidden_apps = [{}]\n", encoded.join(", ")));
        }

        if !self.quicklinks.is_empty() {
            out.push_str("\n# Custom quicklinks (folders & web links)\n");
            for ql in &self.quicklinks {
                out.push_str("[[quicklinks]]\n");
                out.push_str(&format!("id = {}\n", format_toml_string(&ql.id)));
                out.push_str(&format!("kind = \"{}\"\n", ql.kind.as_str()));
                out.push_str(&format!("name = {}\n", format_toml_string(&ql.name)));
                out.push_str(&format!("target = {}\n", format_toml_target(&ql.target)));
                if !ql.aliases.is_empty() {
                    let encoded: Vec<String> =
                        ql.aliases.iter().map(|a| format_toml_string(a)).collect();
                    out.push_str(&format!("aliases = [{}]\n", encoded.join(", ")));
                }
                out.push('\n');
            }
        }

        out
    }

    pub fn from_toml(content: &str) -> Self {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Section {
            Root,
            LegacyFolders,
            Quicklink,
            Other,
        }

        let mut config = Self::default();
        let mut section = Section::Root;
        let mut current_ql: Option<PendingQuicklink> = None;

        let flush_ql = |pending: &mut Option<PendingQuicklink>, out: &mut Vec<Quicklink>| {
            if let Some(p) = pending.take()
                && !p.name.is_empty()
                && !p.target.is_empty()
            {
                let id = if p.id.is_empty() {
                    next_quicklink_id(out)
                } else {
                    p.id
                };
                out.push(Quicklink {
                    id,
                    kind: p.kind,
                    name: p.name,
                    target: p.target,
                    aliases: p.aliases,
                });
            }
        };

        for raw_line in content.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with("[[") && trimmed.ends_with("]]") {
                flush_ql(&mut current_ql, &mut config.quicklinks);
                let name = trimmed[2..trimmed.len() - 2].trim();
                if name.eq_ignore_ascii_case("quicklinks") {
                    section = Section::Quicklink;
                    current_ql = Some(PendingQuicklink::default());
                } else {
                    section = Section::Other;
                }
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                flush_ql(&mut current_ql, &mut config.quicklinks);
                let name = trimmed[1..trimmed.len() - 1].trim();
                section = if name.eq_ignore_ascii_case("folders") {
                    Section::LegacyFolders
                } else {
                    Section::Other
                };
                continue;
            }

            let line = strip_inline_comment(trimmed);
            let Some((raw_key, raw_val)) = line.split_once('=') else {
                continue;
            };
            let key = raw_key.trim().trim_matches('"').trim_matches('\'');
            let val_trimmed = raw_val.trim();

            match section {
                Section::LegacyFolders => {
                    let path = parse_toml_string(val_trimmed);
                    if !key.is_empty() && !path.is_empty() {
                        let id = next_quicklink_id(&config.quicklinks);
                        config.quicklinks.push(Quicklink {
                            id,
                            kind: QuicklinkKind::Folder,
                            name: key.to_owned(),
                            target: path,
                            aliases: Vec::new(),
                        });
                    }
                    continue;
                }
                Section::Quicklink => {
                    if let Some(ql) = current_ql.as_mut() {
                        match key {
                            "id" => ql.id = parse_toml_string(val_trimmed),
                            "kind" => ql.kind = QuicklinkKind::parse(&parse_toml_string(val_trimmed)),
                            "name" => ql.name = parse_toml_string(val_trimmed),
                            "target" => ql.target = parse_toml_string(val_trimmed),
                            "aliases" => ql.aliases = parse_toml_string_array(val_trimmed),
                            _ => {}
                        }
                    }
                    continue;
                }
                Section::Other => continue,
                Section::Root => {}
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
                "home_mode" => config.home_mode = HomeMode::parse(&val),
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
                "hidden_apps" => config.hidden_apps = parse_toml_string_array(val_trimmed),
                _ => {}
            }
        }
        flush_ql(&mut current_ql, &mut config.quicklinks);
        config
    }
}

#[derive(Default)]
struct PendingQuicklink {
    id: String,
    kind: QuicklinkKind,
    name: String,
    target: String,
    aliases: Vec<String>,
}

fn format_toml_string(s: &str) -> String {
    let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn format_toml_target(s: &str) -> String {
    if !s.contains('\'') {
        format!("'{s}'")
    } else {
        format_toml_string(s)
    }
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double => return line[..idx].trim_end(),
            _ => {}
        }
    }
    line
}

fn parse_toml_string(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
        trimmed[1..trimmed.len() - 1].to_owned()
    } else if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('\\') => out.push('\\'),
                    Some('"') => out.push('"'),
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        out
    } else {
        trimmed.to_owned()
    }
}

fn parse_toml_string_array(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);

    let mut items = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in inner.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => {
                current.push(ch);
                escaped = true;
            }
            '\'' if !in_double => {
                in_single = !in_single;
                current.push(ch);
            }
            '"' if !in_single => {
                in_double = !in_double;
                current.push(ch);
            }
            ',' if !in_single && !in_double => {
                let parsed = parse_toml_string(&current);
                if !parsed.is_empty() {
                    items.push(parsed);
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    let parsed = parse_toml_string(&current);
    if !parsed.is_empty() {
        items.push(parsed);
    }
    items
}

