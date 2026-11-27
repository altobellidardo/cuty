const MAX_HISTORY_ENTRIES: usize = 50;
const MAX_ENTRY_CHARS: usize = 4096;

/// Stores recent clipboard text entries (most recent first, deduplicated).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipboardHistory {
    entries: Vec<String>,
}

impl ClipboardHistory {
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Inserts a newly copied text entry at the top, deduplicating and capping length.
    /// Returns `true` if the history changed.
    pub fn push(&mut self, text: String) -> bool {
        if text.trim().is_empty() {
            return false;
        }

        let bounded: String = if text.chars().count() > MAX_ENTRY_CHARS {
            text.chars().take(MAX_ENTRY_CHARS).collect()
        } else {
            text
        };

        if self.entries.first().is_some_and(|first| first == &bounded) {
            return false;
        }

        self.entries.retain(|existing| existing != &bounded);
        self.entries.insert(0, bounded);
        self.entries.truncate(MAX_HISTORY_ENTRIES);
        true
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index < self.entries.len() {
            self.entries.remove(index);
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Returns `(original_index, text)` pairs matching `query` case-insensitively.
    pub fn search(&self, query: &str) -> Vec<(usize, &str)> {
        let trimmed = query.trim().to_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                trimmed.is_empty() || entry.to_lowercase().contains(&trimmed)
            })
            .map(|(idx, entry)| (idx, entry.as_str()))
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

    /// Serializes entries with escaped backslashes and newlines (one entry per line).
    pub fn to_storage(&self) -> String {
        self.entries
            .iter()
            .map(|entry| escape_entry(entry))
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
            let decoded = unescape_entry(line);
            if !decoded.trim().is_empty() {
                entries.push(decoded);
                if entries.len() >= MAX_HISTORY_ENTRIES {
                    break;
                }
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

        assert_eq!(history.entries(), &["first", "second"]);
    }

    #[test]
    fn roundtrips_multiline_snippets_and_backslashes() {
        let mut history = ClipboardHistory::default();
        history.push("C:\\Users\\Dardo\nfn main() {}".into());
        history.push("hello world".into());

        let parsed = ClipboardHistory::from_storage(&history.to_storage());
        assert_eq!(parsed, history);
    }

    #[test]
    fn searches_case_insensitively() {
        let mut history = ClipboardHistory::default();
        history.push("cargo run -p cuty-ui".into());
        history.push("https://dolarapi.com".into());

        let hits = history.search("CARGO");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].1, "cargo run -p cuty-ui");
    }
}
