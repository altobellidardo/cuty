use crate::{ItemAction, LauncherItem};

/// A simple Markdown note persisted as an individual `.md` file in `%APPDATA%\cuty\notes\`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    /// Optional title; when empty, [`Note::display_title`] derives a preview from the first line.
    pub title: String,
    pub body: String,
    pub pinned: bool,
    pub updated_at: u64,
}

impl Note {
    /// Returns the explicit title if non-empty, otherwise the first non-empty line of the body
    /// (truncated cleanly), or `"Untitled Note"` when completely blank.
    pub fn display_title(&self) -> String {
        let explicit = self.title.trim();
        if !explicit.is_empty() {
            return truncate_chars(explicit, 36);
        }
        for line in self.body.lines() {
            let trimmed = line.trim().trim_start_matches('#').trim();
            if !trimmed.is_empty() {
                return truncate_chars(trimmed, 36);
            }
        }
        "Untitled Note".to_owned()
    }

    /// Returns a short secondary preview snippet for the sidebar list.
    pub fn preview_line(&self) -> String {
        let has_explicit_title = !self.title.trim().is_empty();
        let mut skipped_first = false;
        for line in self.body.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !has_explicit_title && !skipped_first {
                skipped_first = true;
                continue;
            }
            return truncate_chars(trimmed, 42);
        }
        if self.body.trim().is_empty() {
            "Empty note".to_owned()
        } else {
            String::new()
        }
    }

    /// Formats the note text for copying to the clipboard.
    pub fn clipboard_text(&self) -> String {
        let title = self.title.trim();
        if title.is_empty() {
            self.body.clone()
        } else if self.body.trim().is_empty() {
            title.to_owned()
        } else {
            format!("{title}\n\n{}", self.body)
        }
    }

    /// Serializes the note to portable Markdown.
    /// Writes minimal YAML frontmatter only when `title` or `pinned` is set.
    pub fn to_markdown(&self) -> String {
        let title = self.title.trim();
        if title.is_empty() && !self.pinned {
            return self.body.clone();
        }
        let mut out = String::from("---\n");
        if !title.is_empty() {
            let escaped = title.replace('\\', "\\\\").replace('"', "\\\"");
            out.push_str(&format!("title: \"{escaped}\"\n"));
        }
        if self.pinned {
            out.push_str("pinned: true\n");
        }
        out.push_str("---\n");
        out.push_str(&self.body);
        out
    }

    /// Parses a `.md` file into a [`Note`], gracefully handling files with or without frontmatter.
    pub fn from_markdown(id: String, content: &str, updated_at: u64) -> Self {
        let normalized = content.replace("\r\n", "\n");
        let mut title = String::new();
        let mut pinned = false;
        let mut body = normalized.as_str();

        if let Some(after_open) = normalized.strip_prefix("---\n")
            && let Some(close_idx) = after_open.find("\n---\n")
        {
            let header = &after_open[..close_idx];
            for line in header.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("title:") {
                    title = unquote_yaml(rest.trim());
                } else if let Some(rest) = trimmed.strip_prefix("pinned:") {
                    pinned = rest.trim().eq_ignore_ascii_case("true");
                }
            }
            body = &after_open[close_idx + 5..];
        } else if let Some(after_open) = normalized.strip_prefix("---\n")
            && let Some(header) = after_open.strip_suffix("\n---")
        {
            for line in header.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("title:") {
                    title = unquote_yaml(rest.trim());
                } else if let Some(rest) = trimmed.strip_prefix("pinned:") {
                    pinned = rest.trim().eq_ignore_ascii_case("true");
                }
            }
            body = "";
        }

        Self {
            id,
            title,
            body: body.to_owned(),
            pinned,
            updated_at,
        }
    }
}

fn unquote_yaml(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        raw[1..raw.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        raw[1..raw.len() - 1].to_owned()
    } else {
        raw.to_owned()
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", collected.trim_end())
    } else {
        collected
    }
}

/// Resolves quick-capture queries like `note comprar café` or `nota revisar PR` directly in the launcher.
pub fn resolve_note_query(query: &str) -> Option<LauncherItem> {
    let trimmed = query.trim();
    let (prefix, rest) = trimmed.split_once(char::is_whitespace)?;
    if !prefix.eq_ignore_ascii_case("note") && !prefix.eq_ignore_ascii_case("nota") {
        return None;
    }
    let body = rest.trim();
    if body.is_empty() {
        return None;
    }

    Some(LauncherItem {
        id: "note:quick".to_owned(),
        title: format!("Quick Note: {}", truncate_chars(body, 48)),
        subtitle: "Save to Notes · Enter".to_owned(),
        aliases: Vec::new(),
        action: ItemAction::CreateQuickNote(body.to_owned()),
    })
}

/// Unicode-safe multiline text editor state with movable cursor and selection range.
/// All indices (`cursor`, `anchor`) are measured in Unicode scalar values (`char` count).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextArea {
    text: String,
    cursor: usize,
    anchor: Option<usize>,
}

impl TextArea {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn set_text(&mut self, value: String) {
        let normalized = value.replace("\r\n", "\n").replace('\r', "\n");
        self.cursor = normalized.chars().count();
        self.text = normalized;
        self.anchor = None;
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.anchor = None;
    }

    pub fn selection_range(&self) -> Option<(usize, usize)> {
        let anchor = self.anchor?;
        if anchor == self.cursor {
            None
        } else if anchor < self.cursor {
            Some((anchor, self.cursor))
        } else {
            Some((self.cursor, anchor))
        }
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (start, end) = self.selection_range()?;
        let s = self.char_to_byte(start);
        let e = self.char_to_byte(end);
        Some(&self.text[s..e])
    }

    pub fn select_all(&mut self) {
        let len = self.char_len();
        if len > 0 {
            self.anchor = Some(0);
            self.cursor = len;
        }
    }

    pub fn insert_str(&mut self, s: &str) -> bool {
        if s.is_empty() {
            return false;
        }
        let normalized = s.replace("\r\n", "\n").replace('\r', "\n");
        self.delete_selection();
        let byte_idx = self.char_to_byte(self.cursor);
        self.text.insert_str(byte_idx, &normalized);
        self.cursor += normalized.chars().count();
        self.anchor = None;
        true
    }

    pub fn insert_newline(&mut self) -> bool {
        self.insert_str("\n")
    }

    pub fn backspace(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.cursor == 0 {
            return false;
        }
        let end_b = self.char_to_byte(self.cursor);
        let start_b = self.char_to_byte(self.cursor - 1);
        self.text.drain(start_b..end_b);
        self.cursor -= 1;
        true
    }

    pub fn backspace_word(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.cursor == 0 {
            return false;
        }
        let chars: Vec<char> = self.text.chars().collect();
        let mut idx = self.cursor;
        if chars[idx - 1] == '\n' {
            idx -= 1;
        } else {
            while idx > 0 && chars[idx - 1] != '\n' && chars[idx - 1].is_whitespace() {
                idx -= 1;
            }
            while idx > 0 && !chars[idx - 1].is_whitespace() {
                idx -= 1;
            }
        }
        let start_b = self.char_to_byte(idx);
        let end_b = self.char_to_byte(self.cursor);
        self.text.drain(start_b..end_b);
        self.cursor = idx;
        true
    }

    pub fn delete(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        let len = self.char_len();
        if self.cursor >= len {
            return false;
        }
        let start_b = self.char_to_byte(self.cursor);
        let end_b = self.char_to_byte(self.cursor + 1);
        self.text.drain(start_b..end_b);
        true
    }

    pub fn move_left(&mut self, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
            self.cursor = self.cursor.saturating_sub(1);
        } else if let Some((start, _)) = self.selection_range() {
            self.cursor = start;
            self.anchor = None;
        } else {
            self.cursor = self.cursor.saturating_sub(1);
            self.anchor = None;
        }
    }

    pub fn move_right(&mut self, extend: bool) {
        let len = self.char_len();
        if extend {
            self.anchor.get_or_insert(self.cursor);
            self.cursor = (self.cursor + 1).min(len);
        } else if let Some((_, end)) = self.selection_range() {
            self.cursor = end;
            self.anchor = None;
        } else {
            self.cursor = (self.cursor + 1).min(len);
            self.anchor = None;
        }
    }

    pub fn move_line_start(&mut self, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        let lines = self.line_ranges();
        let (line_idx, _) = self.cursor_line_col_from(&lines);
        self.cursor = lines[line_idx].0;
    }

    pub fn move_line_end(&mut self, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        let lines = self.line_ranges();
        let (line_idx, _) = self.cursor_line_col_from(&lines);
        self.cursor = lines[line_idx].1;
    }

    pub fn move_up(&mut self, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        let lines = self.line_ranges();
        let (line_idx, col) = self.cursor_line_col_from(&lines);
        if line_idx == 0 {
            self.cursor = 0;
        } else {
            let (prev_start, prev_end) = lines[line_idx - 1];
            let prev_len = prev_end - prev_start;
            self.cursor = prev_start + col.min(prev_len);
        }
    }

    pub fn move_down(&mut self, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        let lines = self.line_ranges();
        let (line_idx, col) = self.cursor_line_col_from(&lines);
        if line_idx + 1 >= lines.len() {
            self.cursor = self.char_len();
        } else {
            let (next_start, next_end) = lines[line_idx + 1];
            let next_len = next_end - next_start;
            self.cursor = next_start + col.min(next_len);
        }
    }

    /// Returns `(line_index, column_index)` of the active cursor (0-based).
    pub fn cursor_line_col(&self) -> (usize, usize) {
        let lines = self.line_ranges();
        self.cursor_line_col_from(&lines)
    }

    /// Returns `(start_char, end_char)` (exclusive of `\n`) for every logical line.
    pub fn line_ranges(&self) -> Vec<(usize, usize)> {
        let mut ranges = Vec::new();
        let mut line_start = 0usize;
        let mut count = 0usize;
        for (idx, ch) in self.text.chars().enumerate() {
            count = idx + 1;
            if ch == '\n' {
                ranges.push((line_start, idx));
                line_start = idx + 1;
            }
        }
        ranges.push((line_start, count));
        ranges
    }

    pub fn line_count(&self) -> usize {
        self.line_ranges().len()
    }

    fn cursor_line_col_from(&self, lines: &[(usize, usize)]) -> (usize, usize) {
        for (line_idx, &(start, end)) in lines.iter().enumerate() {
            if self.cursor >= start && self.cursor <= end {
                return (line_idx, self.cursor - start);
            }
        }
        let last = lines.len().saturating_sub(1);
        (last, lines[last].1 - lines[last].0)
    }

    fn delete_selection(&mut self) -> bool {
        let Some((start, end)) = self.selection_range() else {
            return false;
        };
        let s = self.char_to_byte(start);
        let e = self.char_to_byte(end);
        self.text.drain(s..e);
        self.cursor = start;
        self.anchor = None;
        true
    }

    fn char_to_byte(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map(|(byte_idx, _)| byte_idx)
            .unwrap_or(self.text.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_markdown_roundtrip_with_and_without_frontmatter() {
        let plain = Note {
            id: "note-1".into(),
            title: String::new(),
            body: "Comprar café\nRevisar PR".into(),
            pinned: false,
            updated_at: 100,
        };
        let md_plain = plain.to_markdown();
        assert_eq!(md_plain, "Comprar café\nRevisar PR");
        assert_eq!(Note::from_markdown("note-1".into(), &md_plain, 100), plain);
        assert_eq!(plain.display_title(), "Comprar café");
        assert_eq!(plain.preview_line(), "Revisar PR");

        let titled = Note {
            id: "note-2".into(),
            title: "Ideas \"Cuty\"".into(),
            body: "- Notas\n- Quicklinks".into(),
            pinned: true,
            updated_at: 200,
        };
        let md_titled = titled.to_markdown();
        assert!(md_titled.starts_with("---\n"));
        assert_eq!(Note::from_markdown("note-2".into(), &md_titled, 200), titled);
        assert_eq!(titled.display_title(), "Ideas \"Cuty\"");
    }

    #[test]
    fn textarea_supports_multiline_navigation_and_selection() {
        let mut area = TextArea::default();
        area.insert_str("Primera línea");
        area.insert_newline();
        area.insert_str("Segunda");
        assert_eq!(area.line_count(), 2);
        assert_eq!(area.cursor_line_col(), (1, 7));

        area.move_up(false);
        assert_eq!(area.cursor_line_col(), (0, 7));

        area.move_line_start(true);
        assert_eq!(area.selected_text(), Some("Primera"));

        area.insert_str("1ra");
        assert_eq!(area.text(), "1ra línea\nSegunda");
    }

    #[test]
    fn resolves_quick_note_capture_in_english_and_spanish() {
        let en = resolve_note_query("note buy coffee").expect("should match");
        assert_eq!(en.action, ItemAction::CreateQuickNote("buy coffee".into()));

        let es = resolve_note_query("nota revisar deploy").expect("should match");
        assert_eq!(
            es.action,
            ItemAction::CreateQuickNote("revisar deploy".into())
        );

        assert!(resolve_note_query("note   ").is_none());
        assert!(resolve_note_query("notepad").is_none());
    }
}
