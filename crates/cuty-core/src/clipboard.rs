const MAX_HISTORY_ENTRIES: usize = 50;
const MAX_ENTRY_CHARS: usize = 4096;
const MAX_IMAGE_ENTRIES: usize = 15;
const IMAGE_PREFIX: &str = "\x00IMG\t";

/// Filter mode for the Clipboard History view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClipboardFilter {
    #[default]
    All,
    Text,
    Images,
}

impl ClipboardFilter {
    pub const ALL: [Self; 3] = [Self::All, Self::Text, Self::Images];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Text => "Text",
            Self::Images => "Images",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Text,
            Self::Text => Self::Images,
            Self::Images => Self::All,
        }
    }
}

/// A single entry stored in Cuty's clipboard history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardEntry {
    Text(String),
    Image {
        file_name: String,
        width: u32,
        height: u32,
        byte_len: u64,
    },
}

impl ClipboardEntry {
    pub fn is_image(&self) -> bool {
        matches!(self, Self::Image { .. })
    }

    pub fn image_file_name(&self) -> Option<&str> {
        match self {
            Self::Image { file_name, .. } => Some(file_name.as_str()),
            Self::Text(_) => None,
        }
    }
}

/// Stores recent clipboard entries (most recent first, deduplicated).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipboardHistory {
    entries: Vec<ClipboardEntry>,
}

impl ClipboardHistory {
    pub fn entries(&self) -> &[ClipboardEntry] {
        &self.entries
    }

    /// Inserts a newly copied text entry at the top, returning `true` if the history changed.
    pub fn push(&mut self, text: String) -> bool {
        self.push_text(text).0
    }

    /// Inserts a newly copied text entry at the top, deduplicating and capping length.
    /// Returns `(changed, evicted_image_files)`.
    pub fn push_text(&mut self, text: String) -> (bool, Vec<String>) {
        if text.trim().is_empty() {
            return (false, Vec::new());
        }

        let bounded: String = if text.chars().count() > MAX_ENTRY_CHARS {
            text.chars().take(MAX_ENTRY_CHARS).collect()
        } else {
            text
        };

        let new_entry = ClipboardEntry::Text(bounded);
        if self.entries.first().is_some_and(|first| first == &new_entry) {
            return (false, Vec::new());
        }

        self.entries.retain(|existing| existing != &new_entry);
        self.entries.insert(0, new_entry);
        let evicted = self.enforce_caps();
        (true, evicted)
    }

    /// Inserts a newly copied image entry at the top, deduplicating by `file_name` and
    /// enforcing both `MAX_IMAGE_ENTRIES` and `MAX_HISTORY_ENTRIES`.
    /// Returns `(changed, evicted_image_files)`.
    pub fn push_image(
        &mut self,
        file_name: String,
        width: u32,
        height: u32,
        byte_len: u64,
    ) -> (bool, Vec<String>) {
        if file_name.trim().is_empty() || width == 0 || height == 0 {
            return (false, Vec::new());
        }

        if self
            .entries
            .first()
            .is_some_and(|first| first.image_file_name() == Some(file_name.as_str()))
        {
            return (false, Vec::new());
        }

        self.entries
            .retain(|existing| existing.image_file_name() != Some(file_name.as_str()));
        self.entries.insert(
            0,
            ClipboardEntry::Image {
                file_name,
                width,
                height,
                byte_len,
            },
        );
        let evicted = self.enforce_caps();
        (true, evicted)
    }

    fn enforce_caps(&mut self) -> Vec<String> {
        let mut evicted = Vec::new();

        // Cap total image entries (keeping the newest MAX_IMAGE_ENTRIES images).
        let mut seen_images = 0usize;
        self.entries.retain(|entry| {
            if let ClipboardEntry::Image { file_name, .. } = entry {
                seen_images += 1;
                if seen_images > MAX_IMAGE_ENTRIES {
                    evicted.push(file_name.clone());
                    return false;
                }
            }
            true
        });

        // Cap total entries.
        if self.entries.len() > MAX_HISTORY_ENTRIES {
            for dropped in self.entries.drain(MAX_HISTORY_ENTRIES..) {
                if let ClipboardEntry::Image { file_name, .. } = dropped {
                    evicted.push(file_name);
                }
            }
        }

        evicted
    }

    /// Removes the entry at `index`, returning `(removed, removed_image_file_name)`.
    pub fn remove(&mut self, index: usize) -> (bool, Option<String>) {
        if index < self.entries.len() {
            let removed = self.entries.remove(index);
            let file_name = match removed {
                ClipboardEntry::Image { file_name, .. } => Some(file_name),
                ClipboardEntry::Text(_) => None,
            };
            (true, file_name)
        } else {
            (false, None)
        }
    }

    /// Clears all entries and returns all image filenames that were stored.
    pub fn clear(&mut self) -> Vec<String> {
        let files = self
            .entries
            .iter()
            .filter_map(|e| e.image_file_name().map(str::to_owned))
            .collect();
        self.entries.clear();
        files
    }

    /// Returns `(original_index, &ClipboardEntry)` pairs matching `query` and `filter`.
    pub fn search_filtered(
        &self,
        query: &str,
        filter: ClipboardFilter,
    ) -> Vec<(usize, &ClipboardEntry)> {
        let trimmed = query.trim().to_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| match (filter, entry) {
                (ClipboardFilter::Text, ClipboardEntry::Image { .. }) => false,
                (ClipboardFilter::Images, ClipboardEntry::Text(_)) => false,
                (_, ClipboardEntry::Text(text)) => {
                    trimmed.is_empty() || text.to_lowercase().contains(&trimmed)
                }
                (_, ClipboardEntry::Image { width, height, .. }) => {
                    if trimmed.is_empty() {
                        return true;
                    }
                    let dims = format!("{width}x{height}");
                    "image".contains(&trimmed)
                        || "imagen".contains(&trimmed)
                        || "png".contains(&trimmed)
                        || dims.contains(&trimmed)
                }
            })
            .collect()
    }

    /// Single-line preview suitable for displaying in a compact row.
    pub fn preview(entry: &str) -> String {
        let collapsed: String = entry
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ↵ ");
        if collapsed.chars().count() > 80 {
            let truncated: String = collapsed.chars().take(77).collect();
            format!("{truncated}...")
        } else {
            collapsed
        }
    }

    /// Formats a byte count into a human-readable label (e.g. `124 KB`).
    pub fn format_bytes(bytes: u64) -> String {
        if bytes < 1024 {
            format!("{bytes} B")
        } else if bytes < 1024 * 1024 {
            format!("{} KB", (bytes + 512) / 1024)
        } else {
            format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
        }
    }

    /// Serializes entries with escaped backslashes and newlines (one entry per line).
    pub fn to_storage(&self) -> String {
        self.entries
            .iter()
            .map(|entry| match entry {
                ClipboardEntry::Text(text) => escape_entry(text),
                ClipboardEntry::Image {
                    file_name,
                    width,
                    height,
                    byte_len,
                } => format!("{IMAGE_PREFIX}{file_name}\t{width}\t{height}\t{byte_len}"),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Parses entries previously serialized by `to_storage`.
    pub fn from_storage(content: &str) -> Self {
        let mut entries = Vec::new();
        for line in content.lines() {
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix(IMAGE_PREFIX) {
                let parts: Vec<&str> = rest.split('\t').collect();
                if parts.len() == 4
                    && !parts[0].is_empty()
                    && let (Ok(width), Ok(height), Ok(byte_len)) = (
                        parts[1].parse::<u32>(),
                        parts[2].parse::<u32>(),
                        parts[3].parse::<u64>(),
                    )
                {
                    entries.push(ClipboardEntry::Image {
                        file_name: parts[0].to_owned(),
                        width,
                        height,
                        byte_len,
                    });
                }
            } else {
                let decoded = unescape_entry(line);
                if !decoded.trim().is_empty() {
                    entries.push(ClipboardEntry::Text(decoded));
                }
            }
            if entries.len() >= MAX_HISTORY_ENTRIES {
                break;
            }
        }
        Self { entries }
    }
}

fn escape_entry(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

fn unescape_entry(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_and_moves_recent_entry_to_top() {
        let mut history = ClipboardHistory::default();
        assert!(history.push("first".into()));
        assert!(history.push("second".into()));
        assert!(!history.push("second".into()));
        assert!(history.push("first".into()));

        assert_eq!(
            history.entries(),
            &[
                ClipboardEntry::Text("first".into()),
                ClipboardEntry::Text("second".into())
            ]
        );
    }

    #[test]
    fn roundtrips_multiline_snippets_and_backslashes() {
        let mut history = ClipboardHistory::default();
        history.push("C:\\Users\\Dardo\nfn main() {}".into());
        history.push("hello world".into());
        history.push_image("clip_1.png".into(), 1920, 1080, 124_000);

        let parsed = ClipboardHistory::from_storage(&history.to_storage());
        assert_eq!(parsed.entries(), history.entries());
    }

    #[test]
    fn searches_and_filters_text_and_images() {
        let mut history = ClipboardHistory::default();
        history.push("cargo run -p cuty-ui".into());
        history.push("https://dolarapi.com".into());
        history.push_image("clip_1.png".into(), 1280, 720, 64_000);

        assert_eq!(history.search_filtered("", ClipboardFilter::All).len(), 3);
        assert_eq!(history.search_filtered("", ClipboardFilter::Text).len(), 2);
        assert_eq!(history.search_filtered("", ClipboardFilter::Images).len(), 1);
        assert_eq!(
            history.search_filtered("1280", ClipboardFilter::All).len(),
            1
        );
        assert_eq!(
            history.search_filtered("CARGO", ClipboardFilter::All).len(),
            1
        );
    }

    #[test]
    fn evicts_oldest_images_past_cap_and_returns_filenames() {
        let mut history = ClipboardHistory::default();
        for i in 0..=MAX_IMAGE_ENTRIES {
            let (changed, evicted) =
                history.push_image(format!("clip_{i}.png"), 100, 100, 1024);
            assert!(changed);
            if i == MAX_IMAGE_ENTRIES {
                assert_eq!(evicted, vec!["clip_0.png".to_owned()]);
            } else {
                assert!(evicted.is_empty());
            }
        }
    }
}
