pub mod calc;
pub mod clipboard;
pub mod color;
pub mod currency;
pub mod input;
pub mod symbols;

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::currency::DollarRates;

/// Action executed when the user presses `Enter` on a launcher item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemAction {
    Launch(String),
    OpenUrl(String),
    CopyToClipboard(String),
    ToggleBluetooth,
    ToggleMute,
    PickScreenColor,
    ScanScreenQr,
    CaptureScreenshot,
    OpenSystemMonitor,
    OpenClipboard,
    OpenSettings,
    OpenConfig,
    ReloadApps,
    Quit,
}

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

/// A searchable entry displayed in the launcher results list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub action: ItemAction,
}

/// A resolved row ready to display in the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedEntry {
    pub item: LauncherItem,
    pub matched_indices: Vec<usize>,
}

/// Basic user configuration persisted in `%APPDATA%\cuty\config.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub hotkey: String,
    pub launch_at_login: bool,
    pub theme: ThemePreset,
    pub size: SizePreset,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: "Alt+Space".to_owned(),
            launch_at_login: false,
            theme: ThemePreset::Obsidian,
            size: SizePreset::Standard,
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
             size = \"{}\"\n",
            self.hotkey,
            self.launch_at_login,
            self.theme.as_str(),
            self.size.as_str(),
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
                _ => {}
            }
        }
        config
    }
}

/// Tracks how often each item id has been launched so frequent apps rank higher.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UsageStats {
    counts: HashMap<String, u32>,
}

impl UsageStats {
    pub fn record_launch(&mut self, id: &str) {
        *self.counts.entry(id.to_owned()).or_insert(0) += 1;
    }

    pub fn launch_count(&self, id: &str) -> u32 {
        self.counts.get(id).copied().unwrap_or(0)
    }

    /// Serializes usage stats to a simple tab-separated format (`count\tid`).
    pub fn to_tsv(&self) -> String {
        let mut lines: Vec<String> = self
            .counts
            .iter()
            .map(|(id, count)| format!("{count}\t{id}"))
            .collect();
        lines.sort_unstable();
        lines.join("\n")
    }

    /// Parses usage stats from the tab-separated format, ignoring malformed lines.
    pub fn from_tsv(content: &str) -> Self {
        let mut counts = HashMap::new();
        for line in content.lines() {
            if let Some((count_str, id)) = line.split_once('\t')
                && let Ok(count) = count_str.trim().parse::<u32>()
                && !id.is_empty()
            {
                counts.insert(id.to_owned(), count);
            }
        }
        Self { counts }
    }
}

/// A fuzzy-matched launcher item with its relevance score and matched character indices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchResult<'a> {
    pub item: &'a LauncherItem,
    pub score: i32,
    pub matched_indices: Vec<usize>,
}

/// Built-in Cuty commands searchable directly alongside applications (cached once).
fn builtin_commands() -> &'static [LauncherItem; 11] {
    static COMMANDS: OnceLock<[LauncherItem; 11]> = OnceLock::new();
    COMMANDS.get_or_init(|| [
        LauncherItem {
            id: "cmd:clipboard".into(),
            title: "Clipboard History".into(),
            subtitle: "Search recent copied items".into(),
            action: ItemAction::OpenClipboard,
        },
        LauncherItem {
            id: "cmd:colorpicker".into(),
            title: "Color Picker".into(),
            subtitle: "Pick screen pixel · HEX / RGB / HSL".into(),
            action: ItemAction::PickScreenColor,
        },
        LauncherItem {
            id: "cmd:qr".into(),
            title: "Scan Screen QR Code".into(),
            subtitle: "Decode QR codes visible on screen".into(),
            action: ItemAction::ScanScreenQr,
        },
        LauncherItem {
            id: "cmd:screenshot".into(),
            title: "Screenshot to Clipboard".into(),
            subtitle: "Capture screen · Copy image".into(),
            action: ItemAction::CaptureScreenshot,
        },
        LauncherItem {
            id: "cmd:sysmon".into(),
            title: "System Resource Monitor".into(),
            subtitle: "Live CPU, RAM & top processes".into(),
            action: ItemAction::OpenSystemMonitor,
        },
        LauncherItem {
            id: "cmd:settings".into(),
            title: "Cuty Settings".into(),
            subtitle: "Theme, window size & startup".into(),
            action: ItemAction::OpenSettings,
        },
        LauncherItem {
            id: "cmd:bluetooth".into(),
            title: "Toggle Bluetooth".into(),
            subtitle: "System · On / Off".into(),
            action: ItemAction::ToggleBluetooth,
        },
        LauncherItem {
            id: "cmd:mute".into(),
            title: "Toggle Mute / Unmute".into(),
            subtitle: "Audio · System volume".into(),
            action: ItemAction::ToggleMute,
        },
        LauncherItem {
            id: "cmd:config".into(),
            title: "Open Config File".into(),
            subtitle: "Edit config.toml".into(),
            action: ItemAction::OpenConfig,
        },
        LauncherItem {
            id: "cmd:reload".into(),
            title: "Reload Apps".into(),
            subtitle: "Command".into(),
            action: ItemAction::ReloadApps,
        },
        LauncherItem {
            id: "cmd:quit".into(),
            title: "Quit Cuty".into(),
            subtitle: "Command".into(),
            action: ItemAction::Quit,
        },
    ])
}

/// Resolves any user query directly in one unified Raycast-style index:
/// inline calculator + Argentina currency converter + apps + built-in commands + symbols/emojis.
pub fn resolve_query(
    apps: &[LauncherItem],
    query: &str,
    usage: &UsageStats,
    rates: Option<&DollarRates>,
) -> Vec<ResolvedEntry> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return fuzzy_search(apps, "", usage)
            .into_iter()
            .map(|m| ResolvedEntry {
                item: m.item.clone(),
                matched_indices: Vec::new(),
            })
            .collect();
    }

    let mut entries = Vec::new();

    // 1. Explicit `g <query>` or `google <query>` puts Google Web Search right at the top.
    if let Some(web_query) = trimmed
        .strip_prefix("g ")
        .or_else(|| trimmed.strip_prefix("G "))
        .or_else(|| trimmed.strip_prefix("google "))
        .or_else(|| trimmed.strip_prefix("Google "))
        .map(str::trim)
        .filter(|q| !q.is_empty())
    {
        return vec![ResolvedEntry {
            item: google_search_item(web_query),
            matched_indices: Vec::new(),
        }];
    }

    // 2. Live inline calculator always takes the top slot when the query is valid math.
    if let Some(result) = calc::evaluate_expression(trimmed, true) {
        entries.push(ResolvedEntry {
            item: LauncherItem {
                id: format!("calc:{result}"),
                title: format!("= {result}"),
                subtitle: "Copy result".to_owned(),
                action: ItemAction::CopyToClipboard(result),
            },
            matched_indices: Vec::new(),
        });
    }

    // 3. Argentina USD/ARS live converter (Oficial, Blue, Cripto).
    for item in currency::resolve_currency(trimmed, rates) {
        entries.push(ResolvedEntry {
            item,
            matched_indices: Vec::new(),
        });
    }

    // 4. Direct HEX / RGB color converter (e.g. `#38bdf8`, `rgb(56, 189, 248)`).
    for item in color::resolve_color_query(trimmed) {
        entries.push(ResolvedEntry {
            item,
            matched_indices: Vec::new(),
        });
    }

    // 5. Unified single-pass scored ranking across apps, built-in commands, and symbols/emojis.
    let query_chars: Vec<char> = trimmed.chars().flat_map(char::to_lowercase).collect();
    let commands = builtin_commands();
    let mut ranked: Vec<(i32, ResolvedEntry)> = Vec::with_capacity(16);

    for item in apps.iter().chain(commands.iter()) {
        if let Some((score, matched_indices)) = score_match(&item.title, &query_chars) {
            ranked.push((
                score + usage_boost(usage.launch_count(&item.id)),
                ResolvedEntry {
                    item: item.clone(),
                    matched_indices,
                },
            ));
        }
    }

    ranked.extend(
        symbols::search_symbols_scored(trimmed)
            .into_iter()
            .map(|(score, item)| {
                (
                    score,
                    ResolvedEntry {
                        item,
                        matched_indices: Vec::new(),
                    },
                )
            }),
    );

    ranked.sort_unstable_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| cmp_ignore_case(&a.1.item.title, &b.1.item.title))
    });

    entries.extend(ranked.into_iter().map(|(_, entry)| entry));

    // Always offer Google Web Search at the end (or as the #1 result when nothing else matches).
    entries.push(ResolvedEntry {
        item: google_search_item(trimmed),
        matched_indices: Vec::new(),
    });

    entries
}

fn google_search_item(query: &str) -> LauncherItem {
    let encoded = percent_encode(query);
    LauncherItem {
        id: format!("web:google:{query}"),
        title: format!("Search Google for \"{query}\""),
        subtitle: "Web Search · Google".to_owned(),
        action: ItemAction::OpenUrl(format!("https://www.google.com/search?q={encoded}")),
    }
}

/// RFC-3986 percent-encoding for safe URL query parameters (zero external crates).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            b => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0F) as usize] as char);
            }
        }
    }
    out
}

/// Searches and ranks items using a scored subsequence fuzzy matcher boosted by `usage`.
///
/// Higher scores appear first. Ties are broken alphabetically (case-insensitively) by title.
pub fn fuzzy_search<'a>(
    items: &'a [LauncherItem],
    query: &str,
    usage: &UsageStats,
) -> Vec<MatchResult<'a>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        let mut results: Vec<MatchResult<'a>> = items
            .iter()
            .map(|item| MatchResult {
                item,
                score: usage_boost(usage.launch_count(&item.id)),
                matched_indices: Vec::new(),
            })
            .collect();

        results.sort_unstable_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| cmp_ignore_case(&a.item.title, &b.item.title))
        });
        return results;
    }

    let query_chars: Vec<char> = trimmed.chars().flat_map(char::to_lowercase).collect();
    let mut results: Vec<MatchResult<'a>> = items
        .iter()
        .filter_map(|item| {
            score_match(&item.title, &query_chars).map(|(score, matched_indices)| MatchResult {
                item,
                score: score + usage_boost(usage.launch_count(&item.id)),
                matched_indices,
            })
        })
        .collect();

    results.sort_unstable_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| cmp_ignore_case(&a.item.title, &b.item.title))
    });

    results
}

fn usage_boost(launches: u32) -> i32 {
    (launches.min(20) * 5) as i32
}

/// Zero-allocation case-insensitive string comparison.
fn cmp_ignore_case(a: &str, b: &str) -> Ordering {
    let mut a_chars = a.chars().flat_map(char::to_lowercase);
    let mut b_chars = b.chars().flat_map(char::to_lowercase);

    loop {
        match (a_chars.next(), b_chars.next()) {
            (Some(ac), Some(bc)) => match ac.cmp(&bc) {
                Ordering::Equal => continue,
                non_eq => return non_eq,
            },
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
        }
    }
}

/// Streaming fuzzy scorer that avoids allocating a `Vec<char>` for the title.
fn score_match(title: &str, query_chars: &[char]) -> Option<(i32, Vec<usize>)> {
    let mut matched_indices = Vec::new();

    let mut q_idx = 0;
    let mut score: i32 = 0;
    let mut prev_match_idx: Option<usize> = None;
    let mut prev_char: Option<char> = None;
    let mut title_len: usize = 0;

    for (t_idx, ch) in title.chars().enumerate() {
        title_len = t_idx + 1;

        if q_idx < query_chars.len() && ch.to_lowercase().next() == Some(query_chars[q_idx]) {
            if matched_indices.is_empty() {
                matched_indices.reserve_exact(query_chars.len());
            }
            matched_indices.push(t_idx);
            score += 10;

            match prev_char {
                None => score += 25,
                Some(prev) => {
                    let is_word_boundary = prev == ' '
                        || prev == '-'
                        || prev == '_'
                        || (prev.is_lowercase() && ch.is_uppercase());
                    if is_word_boundary {
                        score += 20;
                    }
                }
            }

            if let Some(prev_idx) = prev_match_idx {
                if t_idx == prev_idx + 1 {
                    score += 15;
                } else {
                    let gap = (t_idx - prev_idx - 1) as i32;
                    score -= gap.min(10);
                }
            }

            prev_match_idx = Some(t_idx);
            q_idx += 1;
        }

        prev_char = Some(ch);
    }

    if q_idx != query_chars.len() {
        return None;
    }

    // Prefer shorter titles when match quality is otherwise equal.
    score -= (title_len as i32) / 4;

    Some((score, matched_indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_items() -> Vec<LauncherItem> {
        vec![
            LauncherItem {
                id: "vscode".into(),
                title: "Visual Studio Code".into(),
                subtitle: "Application".into(),
                action: ItemAction::Launch("vscode".into()),
            },
            LauncherItem {
                id: "terminal".into(),
                title: "Windows Terminal".into(),
                subtitle: "Application".into(),
                action: ItemAction::Launch("terminal".into()),
            },
            LauncherItem {
                id: "calc".into(),
                title: "Calculator".into(),
                subtitle: "Application".into(),
                action: ItemAction::Launch("calc".into()),
            },
            LauncherItem {
                id: "chrome".into(),
                title: "Google Chrome".into(),
                subtitle: "Application".into(),
                action: ItemAction::Launch("chrome".into()),
            },
        ]
    }

    #[test]
    fn returns_all_items_when_query_is_empty() {
        let items = sample_items();
        let results = fuzzy_search(&items, "   ", &UsageStats::default());
        assert_eq!(results.len(), items.len());
    }

    #[test]
    fn frequently_used_items_rank_first_when_query_is_empty() {
        let items = sample_items();
        let mut usage = UsageStats::default();
        usage.record_launch("terminal");
        usage.record_launch("terminal");
        usage.record_launch("vscode");

        let results = fuzzy_search(&items, "", &usage);
        assert_eq!(results[0].item.id, "terminal");
        assert_eq!(results[1].item.id, "vscode");
    }

    #[test]
    fn usage_stats_roundtrip_tsv() {
        let mut usage = UsageStats::default();
        usage.record_launch("C:\\Apps\\Brave.lnk");
        usage.record_launch("C:\\Apps\\Brave.lnk");
        usage.record_launch("C:\\Apps\\Code.lnk");

        let parsed = UsageStats::from_tsv(&usage.to_tsv());
        assert_eq!(parsed, usage);
    }

    #[test]
    fn matches_initials_as_fuzzy_subsequence() {
        let items = sample_items();
        let results = fuzzy_search(&items, "vsc", &UsageStats::default());
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].item.id, "vscode");
        assert_eq!(results[0].matched_indices, vec![0, 2, 14]);
    }

    #[test]
    fn ranks_prefix_match_higher_than_loose_match() {
        let items = vec![
            LauncherItem {
                id: "loose".into(),
                title: "Cloud One Drive Editor".into(),
                subtitle: "Application".into(),
                action: ItemAction::Launch("loose".into()),
            },
            LauncherItem {
                id: "prefix".into(),
                title: "Code".into(),
                subtitle: "Application".into(),
                action: ItemAction::Launch("prefix".into()),
            },
        ];

        let results = fuzzy_search(&items, "code", &UsageStats::default());
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].item.id, "prefix");
    }

    #[test]
    fn returns_empty_when_nothing_matches() {
        let items = sample_items();
        let results = fuzzy_search(&items, "zzzzz", &UsageStats::default());
        assert!(results.is_empty());
    }

    #[test]
    fn handles_unicode_titles_safely() {
        let items = vec![LauncherItem {
            id: "config".into(),
            title: "Configuración".into(),
            subtitle: "System".into(),
            action: ItemAction::Launch("config".into()),
        }];

        let empty = UsageStats::default();
        assert_eq!(fuzzy_search(&items, "cón", &empty).len(), 1);
        assert_eq!(fuzzy_search(&items, "ción", &empty).len(), 1);
        assert_eq!(fuzzy_search(&items, "cion", &empty).len(), 0);
    }

    #[test]
    fn config_roundtrip_toml() {
        let cfg = Config {
            hotkey: "Ctrl+Space".to_owned(),
            launch_at_login: true,
            theme: ThemePreset::Nord,
            size: SizePreset::Large,
        };
        let parsed = Config::from_toml(&cfg.to_toml());
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn config_uses_defaults_on_invalid_or_empty_toml() {
        let parsed = Config::from_toml("# comment only\nunknown = 123\n");
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn resolves_symbols_commands_and_calculator_directly_without_slash() {
        let items = sample_items();
        let empty = UsageStats::default();

        let sym = resolve_query(&items, "ohm", &empty, None);
        assert_eq!(sym[0].item.action, ItemAction::CopyToClipboard("Ω".into()));

        let cmd = resolve_query(&items, "reload", &empty, None);
        assert_eq!(cmd[0].item.action, ItemAction::ReloadApps);

        let calc = resolve_query(&items, "25 * 4", &empty, None);
        assert_eq!(calc[0].item.title, "= 100");
        assert_eq!(
            calc[0].item.action,
            ItemAction::CopyToClipboard("100".into())
        );

        let rates = DollarRates {
            blue: currency::RatePair {
                compra: 1280.0,
                venta: 1300.0,
            },
            oficial: currency::RatePair {
                compra: 1100.0,
                venta: 1150.0,
            },
            cripto: currency::RatePair {
                compra: 1290.0,
                venta: 1315.0,
            },
            updated_at_epoch: 1,
        };
        let fx = resolve_query(&items, "100 usd", &empty, Some(&rates));
        assert_eq!(fx[0].item.title, "$ 115.000");

        let bt = resolve_query(&items, "bluetooth", &empty, None);
        assert_eq!(bt[0].item.action, ItemAction::ToggleBluetooth);
        let shot = resolve_query(&items, "shot", &empty, None);
        assert_eq!(shot[0].item.action, ItemAction::CaptureScreenshot);

        let mute = resolve_query(&items, "mute", &empty, None);
        assert_eq!(mute[0].item.action, ItemAction::ToggleMute);

        let web_fallback = resolve_query(&items, "rust ownership guide", &empty, None);
        assert_eq!(
            web_fallback[0].item.action,
            ItemAction::OpenUrl("https://www.google.com/search?q=rust+ownership+guide".into())
        );

        let explicit_web = resolve_query(&items, "g brave & rust", &empty, None);
        assert_eq!(
            explicit_web[0].item.action,
            ItemAction::OpenUrl("https://www.google.com/search?q=brave+%26+rust".into())
        );
    }

    #[test]
    fn percent_encodes_reserved_and_unicode_characters() {
        assert_eq!(percent_encode("a + b & c"), "a+%2B+b+%26+c");
        assert_eq!(percent_encode("café"), "caf%C3%A9");
    }
}
