use crate::translate::parse_json_string;
use crate::{calc, color, notes, timer};

/// Concise instant answer card fetched from DuckDuckGo / Wikipedia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstantAnswer {
    pub title: String,
    pub summary: String,
    pub url: String,
    pub source: &'static str,
    pub image_url: Option<String>,
}

/// Returns `true` when `query` is a natural search topic (3+ chars) that should trigger
/// a debounced Instant Answer lookup, skipping math, commands, paths, and translator prefixes.
pub fn should_query_instant_answer(query: &str) -> bool {
    let trimmed = query.trim();
    let char_count = trimmed.chars().count();
    if !(3..=120).contains(&char_count) {
        return false;
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("tr ")
        || lower.starts_with("translate ")
        || lower.starts_with("traducir ")
        || lower.starts_with("g ")
        || lower.starts_with("google ")
        || lower.starts_with("fx:")
        || notes::resolve_note_query(trimmed).is_some()
        || timer::parse_timer_query(trimmed).is_some()
        || calc::evaluate_expression(trimmed, true).is_some()
        || color::RgbColor::parse(trimmed).is_some()
    {
        return false;
    }

    if trimmed.contains("://")
        || trimmed.contains('\\')
        || trimmed.chars().all(|c| c.is_ascii_digit() || c.is_ascii_punctuation() || c.is_whitespace())
    {
        return false;
    }

    true
}

/// Parses a DuckDuckGo Instant Answer JSON payload into an [`InstantAnswer`].
pub fn parse_ddg_instant_json(json: &str) -> Option<InstantAnswer> {
    let abstract_text = extract_json_string_field(json, "AbstractText")?;
    let summary = abstract_text.trim();
    if summary.is_empty() {
        return None;
    }

    let title = extract_json_string_field(json, "Heading")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())?;
    let url = extract_json_string_field(json, "AbstractURL")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("https://duckduckgo.com/?q={}", crate::percent_encode(&title)));
    let source = if url.contains("wikipedia.org") {
        "Wikipedia"
    } else {
        "DuckDuckGo"
    };
    let image_url = extract_json_string_field(json, "Image")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .and_then(|s| {
            if s.starts_with("https://") {
                Some(s)
            } else if s.starts_with('/') {
                Some(format!("https://duckduckgo.com{s}"))
            } else {
                None
            }
        });

    Some(InstantAnswer {
        title,
        summary: truncate_summary(summary, 240),
        url,
        source,
        image_url,
    })
}

/// Parses the first canonical page title from Wikipedia's `action=opensearch` JSON array:
/// `["query", ["First Match", ...], ...]`.
pub fn parse_wikipedia_opensearch_title(json: &str) -> Option<String> {
    let bytes = json.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if bytes.get(i) != Some(&b'[') {
        return None;
    }
    i += 1;
    // Skip first element ("query" string)
    while i < bytes.len() && bytes[i] != b',' {
        if bytes[i] == b'"' {
            let (_, next) = parse_json_string(bytes, i)?;
            i = next;
        } else {
            i += 1;
        }
    }
    if bytes.get(i) != Some(&b',') {
        return None;
    }
    i += 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if bytes.get(i) != Some(&b'[') {
        return None;
    }
    i += 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if bytes.get(i) == Some(&b'"') {
        let (title, _) = parse_json_string(bytes, i)?;
        let trimmed = title.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    None
}

/// Parses a Wikipedia REST `/api/rest_v1/page/summary/<title>` JSON payload.
pub fn parse_wikipedia_summary_json(json: &str) -> Option<InstantAnswer> {
    if let Some(kind) = extract_json_string_field(json, "type")
        && kind == "disambiguation"
    {
        return None;
    }
    let title = extract_json_string_field(json, "title")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())?;
    let extract = extract_json_string_field(json, "extract")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())?;
    let url = extract_json_string_field(json, "page")
        .map(|s| s.trim().to_owned())
        .filter(|s| s.starts_with("http"))
        .unwrap_or_else(|| {
            format!(
                "https://en.wikipedia.org/wiki/{}",
                crate::percent_encode(&title.replace(' ', "_"))
            )
        });
    let image_url = json
        .find("\"thumbnail\"")
        .and_then(|idx| extract_json_string_field(&json[idx..], "source"))
        .map(|s| s.trim().to_owned())
        .filter(|s| s.starts_with("https://"));

    Some(InstantAnswer {
        title,
        summary: truncate_summary(&extract, 240),
        url,
        source: "Wikipedia",
        image_url,
    })
}

fn truncate_summary(text: &str, max_chars: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = clean.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", collected.trim_end())
    } else {
        collected
    }
}

/// Extracts the string value of `"<field>": "<value>"` from a JSON object without external crates.
fn extract_json_string_field(json: &str, field: &str) -> Option<String> {
    let bytes = json.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let (key, after_key) = parse_json_string(bytes, i)?;
            let mut j = after_key;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if bytes.get(j) == Some(&b':') {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if key == field && bytes.get(j) == Some(&b'"') {
                    let (val, _) = parse_json_string(bytes, j)?;
                    return Some(val);
                }
            }
            i = after_key;
        } else {
            i += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_non_topic_queries_from_instant_answer() {
        assert!(!should_query_instant_answer("ab"));
        assert!(!should_query_instant_answer("2+2"));
        assert!(!should_query_instant_answer("tr hola"));
        assert!(!should_query_instant_answer("note buy milk"));
        assert!(!should_query_instant_answer("timer 5m"));
        assert!(!should_query_instant_answer("https://example.com"));
        assert!(!should_query_instant_answer("#ff00aa"));
        assert!(should_query_instant_answer("messi"));
        assert!(should_query_instant_answer("rust programming"));
    }

    #[test]
    fn parses_ddg_and_wikipedia_json() {
        let ddg = r#"{"Heading":"Lionel Messi","AbstractText":"Lionel Andrés Messi is an Argentine footballer.","AbstractURL":"https://en.wikipedia.org/wiki/Lionel_Messi","Image":"/i/messi.jpg"}"#;
        let parsed = parse_ddg_instant_json(ddg).unwrap();
        assert_eq!(parsed.title, "Lionel Messi");
        assert_eq!(parsed.source, "Wikipedia");
        assert_eq!(
            parsed.image_url.as_deref(),
            Some("https://duckduckgo.com/i/messi.jpg")
        );

        let wiki = r#"{"type":"standard","title":"Rust (programming language)","thumbnail":{"source":"https://upload.wikimedia.org/rust.png"},"extract":"Rust is a general-purpose programming language.","content_urls":{"desktop":{"page":"https://en.wikipedia.org/wiki/Rust_(programming_language)"}}}"#;
        let parsed_wiki = parse_wikipedia_summary_json(wiki).unwrap();
        assert_eq!(parsed_wiki.title, "Rust (programming language)");
        assert_eq!(parsed_wiki.source, "Wikipedia");
        assert_eq!(
            parsed_wiki.image_url.as_deref(),
            Some("https://upload.wikimedia.org/rust.png")
        );

        let opensearch = r#"["lionel messi",["Lionel Messi","Lionel Messi (song)"]] "#;
        assert_eq!(
            parse_wikipedia_opensearch_title(opensearch).as_deref(),
            Some("Lionel Messi")
        );
        assert_eq!(parse_wikipedia_opensearch_title(r#"["xyz",[]]"#), None);
    }
}
