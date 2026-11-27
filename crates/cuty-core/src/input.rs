/// Single-line Unicode-safe text input state with movable cursor and selection range.
/// All indices (`cursor`, `anchor`) are measured in Unicode scalar values (`char` count).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextInput {
    text: String,
    cursor: usize,
    anchor: Option<usize>,
}

impl TextInput {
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

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.anchor = None;
    }

    pub fn set_text(&mut self, value: String) {
        self.cursor = value.chars().count();
        self.text = value;
        self.anchor = None;
    }

    /// Returns the sorted `(start, end)` character range if a non-empty selection exists.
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
        let start_b = self.char_to_byte(start);
        let end_b = self.char_to_byte(end);
        Some(&self.text[start_b..end_b])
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
        self.delete_selection();
        let byte_idx = self.char_to_byte(self.cursor);
        self.text.insert_str(byte_idx, s);
        self.cursor += s.chars().count();
        self.anchor = None;
        true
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
        while idx > 0 && chars[idx - 1].is_whitespace() {
            idx -= 1;
        }
        while idx > 0 && !chars[idx - 1].is_whitespace() {
            idx -= 1;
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

    pub fn move_home(&mut self, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = 0;
    }

    pub fn move_end(&mut self, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = self.char_len();
    }

    /// Splits the text for rendering:
    /// - If a selection is active: `(before, Some(selected), after)`
    /// - Otherwise: `(before_cursor, None, after_cursor)`
    pub fn render_parts(&self) -> (&str, Option<&str>, &str) {
        if let Some((start, end)) = self.selection_range() {
            let s = self.char_to_byte(start);
            let e = self.char_to_byte(end);
            (&self.text[..s], Some(&self.text[s..e]), &self.text[e..])
        } else {
            let c = self.char_to_byte(self.cursor);
            (&self.text[..c], None, &self.text[c..])
        }
    }

    fn delete_selection(&mut self) -> bool {
        let Some((start, end)) = self.selection_range() else {
            return false;
        };
        let start_b = self.char_to_byte(start);
        let end_b = self.char_to_byte(end);
        self.text.drain(start_b..end_b);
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
    fn supports_shift_home_selection_and_replacement() {
        let mut input = TextInput::default();
        input.insert_str("3 + 5");
        input.move_home(true);
        assert_eq!(input.selected_text(), Some("3 + 5"));

        input.insert_str("10 * 2");
        assert_eq!(input.text(), "10 * 2");
        assert_eq!(input.selected_text(), None);
        assert_eq!(input.cursor(), 6);
    }

    #[test]
    fn supports_arrow_navigation_middle_insert_and_delete() {
        let mut input = TextInput::default();
        input.insert_str("abde");
        input.move_left(false);
        input.move_left(false);
        input.insert_str("c");
        assert_eq!(input.text(), "abcde");

        input.delete();
        assert_eq!(input.text(), "abce");
    }

    #[test]
    fn supports_ctrl_a_and_ctrl_backspace_with_unicode() {
        let mut input = TextInput::default();
        input.insert_str("π + Ω");
        input.backspace_word();
        assert_eq!(input.text(), "π + ");

        input.select_all();
        assert_eq!(input.selected_text(), Some("π + "));
        input.backspace();
        assert!(input.is_empty());
    }
}
