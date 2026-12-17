use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::currency::DollarRates;
use crate::quicklinks::{expand_quicklink_url, link_subtitle};
use crate::{ItemAction, LauncherItem, ResolvedEntry, calc, color, currency, notes, symbols, timer};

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
fn builtin_commands() -> &'static [LauncherItem; 15] {
    static COMMANDS: OnceLock<[LauncherItem; 15]> = OnceLock::new();
    COMMANDS.get_or_init(|| [
        LauncherItem {
            id: "cmd:notes".into(),
            title: "Notes".into(),
            subtitle: "Simple scratchpad & Markdown notes".into(),
            aliases: vec![
                "notas".into(),
                "scratchpad".into(),
                "apuntes".into(),
                "quick note".into(),
            ],
            action: ItemAction::OpenNotes,
        },
        LauncherItem {
            id: "cmd:quicklink:create".into(),
            title: "Create Quicklink".into(),
            subtitle: "Add custom folder or web link".into(),
            aliases: vec![
                "new quicklink".into(),
                "add quicklink".into(),
                "add folder".into(),
                "add link".into(),
                "nuevo quicklink".into(),
            ],
            action: ItemAction::CreateQuicklink,
        },
        LauncherItem {
            id: "cmd:quicklink:manage".into(),
            title: "Manage Quicklinks".into(),
            subtitle: "Edit or delete folders & links".into(),
            aliases: vec![
                "quicklinks".into(),
                "folders".into(),
                "links".into(),
                "carpetas".into(),
            ],
            action: ItemAction::ManageQuicklinks,
        },
        LauncherItem {
            id: "cmd:timer".into(),
            title: "Timer".into(),
            subtitle: "Countdown · e.g. timer 5m".into(),
            aliases: Vec::new(),
            action: ItemAction::OpenTimer,
        },
        LauncherItem {
            id: "cmd:stopwatch".into(),
            title: "Stopwatch".into(),
            subtitle: "Elapsed time & laps".into(),
            aliases: Vec::new(),
            action: ItemAction::OpenStopwatch,
        },
        LauncherItem {
            id: "cmd:clipboard".into(),
            title: "Clipboard History".into(),
            subtitle: "Search recent copied items".into(),
            aliases: Vec::new(),
            action: ItemAction::OpenClipboard,
        },
        LauncherItem {
            id: "cmd:colorpicker".into(),
            title: "Color Picker".into(),
            subtitle: "Pick screen pixel · HEX / RGB / HSL".into(),
            aliases: Vec::new(),
            action: ItemAction::PickScreenColor,
        },
        LauncherItem {
            id: "cmd:qr".into(),
            title: "Scan Screen QR Code".into(),
            subtitle: "Decode QR codes visible on screen".into(),
            aliases: Vec::new(),
            action: ItemAction::ScanScreenQr,
        },
        LauncherItem {
            id: "cmd:screenshot".into(),
            title: "Screenshot to Clipboard".into(),
            subtitle: "Capture screen · Copy image".into(),
            aliases: Vec::new(),
            action: ItemAction::CaptureScreenshot,
        },
        LauncherItem {
            id: "cmd:sysmon".into(),
            title: "System Resource Monitor".into(),
            subtitle: "Live CPU, RAM & top processes".into(),
            aliases: Vec::new(),
            action: ItemAction::OpenSystemMonitor,
        },
        LauncherItem {
            id: "cmd:settings".into(),
            title: "Cuty Settings".into(),
            subtitle: "Theme, window size & startup".into(),
            aliases: Vec::new(),
            action: ItemAction::OpenSettings,
        },
        LauncherItem {
            id: "cmd:bluetooth".into(),
            title: "Toggle Bluetooth".into(),
            subtitle: "System · On / Off".into(),
            aliases: Vec::new(),
            action: ItemAction::ToggleBluetooth,
        },
        LauncherItem {
            id: "cmd:mute".into(),
            title: "Toggle Mute / Unmute".into(),
            subtitle: "Audio · System volume".into(),
            aliases: Vec::new(),
            action: ItemAction::ToggleMute,
        },
        LauncherItem {
            id: "cmd:config".into(),
            title: "Open Config File".into(),
            subtitle: "Edit config.toml".into(),
            aliases: Vec::new(),
            action: ItemAction::OpenConfig,
        },
        LauncherItem {
            id: "cmd:reload".into(),
            title: "Reload Apps".into(),
            subtitle: "Command".into(),
            aliases: Vec::new(),
            action: ItemAction::ReloadApps,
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
                item: clone_for_display(m.item),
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

    // 1b. Dynamic `{query}` quicklink prefix search (e.g. `yt lofi hip hop` or `youtube rust`).
    if let Some((trigger, raw_arg)) = trimmed.split_once(char::is_whitespace) {
        let arg = raw_arg.trim();
        if !trigger.is_empty() && !arg.is_empty() {
            for item in apps {
                if let ItemAction::PromptQuicklinkQuery { id, name, template } = &item.action {
                    let matches_trigger = item.title.eq_ignore_ascii_case(trigger)
                        || item.aliases.iter().any(|a| a.eq_ignore_ascii_case(trigger));
                    if matches_trigger {
                        entries.push(ResolvedEntry {
                            item: LauncherItem {
                                id: id.clone(),
                                title: format!("Search {name} for \"{arg}\""),
                                subtitle: link_subtitle(template),
                                aliases: Vec::new(),
                                action: ItemAction::OpenUrl(expand_quicklink_url(template, arg)),
                            },
                            matched_indices: Vec::new(),
                        });
                    }
                }
            }
        }
    }

    // 2. Live inline calculator always takes the top slot when the query is valid math.
    if let Some(result) = calc::evaluate_expression(trimmed, true) {
        entries.push(ResolvedEntry {
            item: LauncherItem {
                id: format!("calc:{result}"),
                title: format!("= {result}"),
                subtitle: "Copy result".to_owned(),
                aliases: Vec::new(),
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

    // 4b. Quick timer start (`timer 5m coffee`) and Spanish timer/stopwatch aliases.
    if let Some(item) = timer::resolve_timer_query(trimmed) {
        entries.push(ResolvedEntry {
            item,
            matched_indices: Vec::new(),
        });
    }

    // 4c. Quick note capture (`note <text>` / `nota <text>`).
    if let Some(item) = notes::resolve_note_query(trimmed) {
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
        if let Some((score, matched_indices)) = score_item(item, &query_chars) {
            ranked.push((
                score + usage_boost(usage.launch_count(&item.id)),
                ResolvedEntry {
                    item: clone_for_display(item),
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
        aliases: Vec::new(),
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
            score_item(item, &query_chars).map(|(score, matched_indices)| MatchResult {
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

/// Clones a [`LauncherItem`] for UI rendering without copying search-only `aliases`.
fn clone_for_display(item: &LauncherItem) -> LauncherItem {
    LauncherItem {
        id: item.id.clone(),
        title: item.title.clone(),
        subtitle: item.subtitle.clone(),
        aliases: Vec::new(),
        action: item.action.clone(),
    }
}

/// Matches an item against its primary title and any invisible aliases, returning the best score.
/// Character highlight indices are only returned when the primary title matched best.
fn score_item(item: &LauncherItem, query_chars: &[char]) -> Option<(i32, Vec<usize>)> {
    let mut best = score_match(&item.title, query_chars);
    for alias in &item.aliases {
        if let Some((alias_score, _)) = score_match(alias, query_chars) {
            let beats_best = best.as_ref().is_none_or(|(s, _)| alias_score > *s);
            if beats_best {
                best = Some((alias_score, Vec::new()));
            }
        }
    }
    best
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

    // Strong boost for exact title/alias matches so e.g. alias "y" beats frecency on "Antigravity".
    if title_len == query_chars.len() {
        score += 150;
    }

    // Prefer shorter titles when match quality is otherwise equal.
    score -= (title_len as i32) / 4;

    Some((score, matched_indices))
}

