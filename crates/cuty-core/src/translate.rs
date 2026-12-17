/// Result of a quick ES ↔ EN translation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationResult {
    pub source: String,
    pub translated: String,
    pub from_lang: &'static str,
    pub to_lang: &'static str,
}

/// Extracts the text to translate from `tr <text>`, `translate <text>`, or `traducir <text>`.
pub fn parse_translate_query(query: &str) -> Option<&str> {
    let trimmed = query.trim();
    let lower = trimmed.to_ascii_lowercase();
    for prefix in ["tr ", "translate ", "traducir "] {
        if lower.starts_with(prefix) {
            let rest = trimmed[prefix.len()..].trim();
            if !rest.is_empty() {
                return Some(rest);
            }
        }
    }
    None
}

/// Detects whether `text` is Spanish or English and returns `(source_lang, target_lang)`.
pub fn detect_es_en_pair(text: &str) -> (&'static str, &'static str) {
    if text.chars().any(|c| {
        matches!(
            c,
            'á' | 'é'
                | 'í'
                | 'ó'
                | 'ú'
                | 'ü'
                | 'ñ'
                | '¿'
                | '¡'
                | 'Á'
                | 'É'
                | 'Í'
                | 'Ó'
                | 'Ú'
                | 'Ü'
                | 'Ñ'
        )
    }) {
        return ("es", "en");
    }

    const ES_WORDS: &[&str] = &[
        "el", "la", "los", "las", "un", "una", "unos", "unas", "de", "del", "en", "y", "o", "que",
        "es", "son", "para", "por", "con", "sin", "como", "pero", "mas", "muy", "hola", "gracias",
        "quiero", "tengo", "estoy", "hacer", "donde", "cuando", "porque", "buenos", "dias",
        "tardes", "noches", "mi", "tu", "su", "nos", "me", "te", "se", "lo", "le", "hay", "todo",
        "bien", "mal", "casa", "tiempo", "hoy", "manana", "ayer", "sobre", "entre", "hasta",
        "desde", "puede", "puedo", "esta", "este", "esto", "esa", "ese", "eso",
    ];
    const EN_WORDS: &[&str] = &[
        "the", "a", "an", "is", "are", "was", "were", "be", "been", "to", "of", "and", "or", "in",
        "on", "at", "for", "with", "by", "from", "that", "this", "these", "those", "it", "its",
        "i", "you", "he", "she", "we", "they", "my", "your", "our", "their", "have", "has", "had",
        "do", "does", "did", "will", "would", "can", "could", "should", "what", "where", "when",
        "why", "how", "hello", "hi", "thanks", "thank", "please", "good", "morning", "night",
        "time", "today", "tomorrow", "yesterday", "about", "between", "until",
    ];

    let mut es_score = 0i32;
    let mut en_score = 0i32;
    for raw in text.split(|c: char| !c.is_alphanumeric()) {
        if raw.is_empty() {
            continue;
        }
        let word = raw.to_ascii_lowercase();
        if ES_WORDS.contains(&word.as_str()) {
            es_score += 1;
        }
        if EN_WORDS.contains(&word.as_str()) {
            en_score += 1;
        }
    }

    if es_score > en_score {
        ("es", "en")
    } else {
        ("en", "es")
    }
}

/// Parses the nested JSON array returned by `translate.googleapis.com/translate_a/single`.
pub fn parse_google_translate_json(json: &str) -> Option<String> {
    let bytes = json.as_bytes();
    let mut i = skip_ws(bytes, 0);
    if bytes.get(i) != Some(&b'[') {
        return None;
    }
    i = skip_ws(bytes, i + 1);
    if bytes.get(i) != Some(&b'[') {
        return None;
    }
    i += 1;

    let mut result = String::new();
    loop {
        i = skip_ws(bytes, i);
        match bytes.get(i) {
            Some(&b']') | None => break,
            Some(&b',') => {
                i += 1;
                continue;
            }
            Some(&b'[') => {
                i = skip_ws(bytes, i + 1);
                if bytes.get(i) == Some(&b'"') {
                    let (segment, next_i) = parse_json_string(bytes, i)?;
                    result.push_str(&segment);
                    i = skip_to_closing_bracket(bytes, next_i)?;
                } else {
                    i = skip_to_closing_bracket(bytes, i)?;
                }
            }
            Some(_) => {
                i += 1;
            }
        }
    }

    let trimmed = result.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn skip_to_closing_bracket(bytes: &[u8], mut i: usize) -> Option<usize> {
    let mut depth = 1usize;
    let mut in_str = false;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

pub(crate) fn parse_json_string(bytes: &[u8], start_quote: usize) -> Option<(String, usize)> {
    if bytes.get(start_quote) != Some(&b'"') {
        return None;
    }
    let mut i = start_quote + 1;
    let mut out = String::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            return Some((out, i + 1));
        }
        if b == b'\\' {
            i += 1;
            let esc = *bytes.get(i)?;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    let hex_bytes = bytes.get(i + 1..i + 5)?;
                    let hex_str = std::str::from_utf8(hex_bytes).ok()?;
                    let code = u32::from_str_radix(hex_str, 16).ok()?;
                    if let Some(ch) = char::from_u32(code) {
                        out.push(ch);
                    }
                    i += 4;
                }
                other => out.push(other as char),
            }
            i += 1;
        } else {
            let rest = std::str::from_utf8(&bytes[i..]).ok()?;
            let ch = rest.chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_translate_prefixes() {
        assert_eq!(parse_translate_query("tr hola mundo"), Some("hola mundo"));
        assert_eq!(
            parse_translate_query("TR  good morning "),
            Some("good morning")
        );
        assert_eq!(parse_translate_query("tr   "), None);
        assert_eq!(parse_translate_query("terminal"), None);
    }

    #[test]
    fn detects_spanish_and_english_reliably() {
        assert_eq!(detect_es_en_pair("¿Cómo estás hoy?"), ("es", "en"));
        assert_eq!(detect_es_en_pair("el perro esta en la casa"), ("es", "en"));
        assert_eq!(detect_es_en_pair("the quick brown fox"), ("en", "es"));
        assert_eq!(detect_es_en_pair("good morning my friend"), ("en", "es"));
    }

    #[test]
    fn parses_google_translate_segments() {
        let payload = r#"[[["Hola ","Hello ",null,null,10],["mundo","world",null,null,10]],null,"en"]"#;
        assert_eq!(
            parse_google_translate_json(payload).as_deref(),
            Some("Hola mundo")
        );
    }
}
