use std::collections::HashSet;

use crate::{ItemAction, LauncherItem, percent_encode};

/// Kind of user-defined quicklink.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuicklinkKind {
    #[default]
    Folder,
    Link,
}

impl QuicklinkKind {
    pub const ALL: [Self; 2] = [Self::Folder, Self::Link];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Link => "link",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Folder => "Folder",
            Self::Link => "Link",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "link" | "url" | "web" => Self::Link,
            _ => Self::Folder,
        }
    }
}

/// A customizable folder or web link shortcut searchable by name and optional aliases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quicklink {
    pub id: String,
    pub kind: QuicklinkKind,
    pub name: String,
    pub target: String,
    pub aliases: Vec<String>,
}

impl Quicklink {
    /// Returns `true` when this is a web link containing a `{query}` placeholder.
    pub fn has_query_placeholder(&self) -> bool {
        self.kind == QuicklinkKind::Link && self.target.contains("{query}")
    }

    /// Returns the site's root origin URL (`<scheme>://<authority>`) for fallback when no query is given.
    pub fn home_url(&self) -> String {
        quicklink_home_url(&self.target)
    }

    /// Expands `{query}` with RFC-3986 percent-encoding, or falls back to [`Self::home_url`] if empty.
    pub fn expand_query_url(&self, query: &str) -> String {
        expand_quicklink_url(&self.target, query)
    }

    /// Converts this quicklink into a searchable [`LauncherItem`].
    /// Aliases are attached for search matching but intentionally omitted from the visible subtitle.
    pub fn to_launcher_item(&self) -> LauncherItem {
        match self.kind {
            QuicklinkKind::Folder => LauncherItem {
                id: self.id.clone(),
                title: self.name.clone(),
                subtitle: "Folder".to_owned(),
                aliases: self.aliases.clone(),
                action: ItemAction::Launch(self.target.clone()),
            },
            QuicklinkKind::Link if self.has_query_placeholder() => LauncherItem {
                id: self.id.clone(),
                title: self.name.clone(),
                subtitle: format!("{} · {{query}}", link_subtitle(&self.target)),
                aliases: self.aliases.clone(),
                action: ItemAction::PromptQuicklinkQuery {
                    id: self.id.clone(),
                    name: self.name.clone(),
                    template: self.target.clone(),
                },
            },
            QuicklinkKind::Link => LauncherItem {
                id: self.id.clone(),
                title: self.name.clone(),
                subtitle: link_subtitle(&self.target),
                aliases: self.aliases.clone(),
                action: ItemAction::OpenUrl(self.target.clone()),
            },
        }
    }
}

/// Extracts `<scheme>://<authority>` from a quicklink URL template (e.g. `https://www.youtube.com`).
pub fn quicklink_home_url(template: &str) -> String {
    let trimmed = template.trim();
    if let Some(scheme_end) = trimmed.find("://") {
        let after_scheme = &trimmed[scheme_end + 3..];
        let authority = after_scheme
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .trim();
        if !authority.is_empty() {
            return format!("{}://{authority}", &trimmed[..scheme_end]);
        }
    }
    trimmed.to_owned()
}

/// Expands a `{query}` URL template using RFC-3986 percent-encoding.
/// When `query` is empty/whitespace, falls back to [`quicklink_home_url`].
pub fn expand_quicklink_url(template: &str, query: &str) -> String {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return quicklink_home_url(template);
    }
    let encoded = percent_encode(trimmed);
    template.replace("{query}", &encoded)
}

/// Generates a unique quicklink id that does not collide with any existing id.
pub fn next_quicklink_id(existing: &[Quicklink]) -> String {
    let used: HashSet<&str> = existing.iter().map(|q| q.id.as_str()).collect();
    let mut n: usize = 1;
    loop {
        let candidate = format!("ql:{n}");
        if !used.contains(candidate.as_str()) {
            return candidate;
        }
        n += 1;
    }
}

/// Computes the default display name for a folder path or web URL.
///
/// - For folders: the final directory segment (e.g. `C:\Users\Dardo\projects` -> `projects`).
/// - For links: the host/domain without `www.` (e.g. `https://github.com/org` -> `github.com`).
pub fn default_name_for_target(kind: QuicklinkKind, target: &str) -> String {
    let trimmed = target.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() {
        return String::new();
    }

    match kind {
        QuicklinkKind::Folder => {
            let cleaned = trimmed.trim_end_matches(['\\', '/']);
            if cleaned.is_empty() {
                return trimmed.to_owned();
            }
            cleaned
                .rsplit(['\\', '/'])
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or(cleaned)
                .to_owned()
        }
        QuicklinkKind::Link => extract_url_host(trimmed),
    }
}

/// Normalizes and validates a quicklink target path or URL.
pub fn normalize_target(kind: QuicklinkKind, raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'').trim();
    if trimmed.is_empty() {
        return Err(match kind {
            QuicklinkKind::Folder => "Folder path cannot be empty".to_owned(),
            QuicklinkKind::Link => "URL cannot be empty".to_owned(),
        });
    }
    if trimmed.contains('\0') {
        return Err("Target contains an invalid character".to_owned());
    }

    match kind {
        QuicklinkKind::Folder => Ok(trimmed.to_owned()),
        QuicklinkKind::Link => normalize_url(trimmed),
    }
}

/// Normalizes a web URL to `http://` or `https://`.
/// Auto-prepends `http://` for `localhost` / `127.0.0.1` / `[::1]` and `https://` otherwise.
pub fn normalize_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL cannot be empty".to_owned());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("URL cannot contain spaces".to_owned());
    }

    let lower = trimmed.to_ascii_lowercase();
    let normalized = if lower.starts_with("https://") || lower.starts_with("http://") {
        trimmed.to_owned()
    } else if trimmed.contains("://") {
        return Err("Only http:// and https:// URLs are supported".to_owned());
    } else if is_local_host(&lower) {
        format!("http://{trimmed}")
    } else {
        format!("https://{trimmed}")
    };

    let host = extract_url_host(&normalized);
    if host.is_empty() {
        return Err("URL must include a valid host".to_owned());
    }
    Ok(normalized)
}

fn is_local_host(lower: &str) -> bool {
    for prefix in ["localhost", "127.0.0.1", "[::1]"] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && (rest.is_empty() || rest.starts_with(':') || rest.starts_with('/'))
        {
            return true;
        }
    }
    false
}

/// Returns the clean host/domain label shown as subtitle for a web quicklink.
pub fn link_subtitle(url: &str) -> String {
    let host = extract_url_host(url);
    if host.is_empty() {
        "Link".to_owned()
    } else {
        host
    }
}

fn extract_url_host(url: &str) -> String {
    let without_scheme = if let Some(idx) = url.find("://") {
        &url[idx + 3..]
    } else {
        url
    };
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim();
    let host = authority
        .strip_prefix("www.")
        .or_else(|| authority.strip_prefix("WWW."))
        .unwrap_or(authority);
    host.to_owned()
}

/// Parses a comma-separated list of aliases, trimming whitespace and deduplicating case-insensitively.
pub fn parse_aliases(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for part in raw.split(',') {
        let alias = part.trim();
        if alias.is_empty() {
            continue;
        }
        let key = alias.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(alias.to_owned());
        }
    }
    out
}

/// Formats a slice of aliases as a comma-separated string for form editing.
pub fn format_aliases(aliases: &[String]) -> String {
    aliases.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_folder_name_to_last_directory_segment() {
        assert_eq!(
            default_name_for_target(QuicklinkKind::Folder, r"C:\Users\Dardo\Documents\projects"),
            "projects"
        );
        assert_eq!(
            default_name_for_target(QuicklinkKind::Folder, r"C:\Users\Dardo\Documents\projects\"),
            "projects"
        );
        assert_eq!(
            default_name_for_target(QuicklinkKind::Folder, "C:/work/rust/cuty/"),
            "cuty"
        );
    }

    #[test]
    fn defaults_link_name_to_clean_host() {
        assert_eq!(
            default_name_for_target(QuicklinkKind::Link, "https://www.github.com/dardo/cuty"),
            "github.com"
        );
        assert_eq!(
            default_name_for_target(QuicklinkKind::Link, "localhost:3000/dashboard"),
            "localhost:3000"
        );
    }

    #[test]
    fn normalizes_urls_with_https_and_localhost_http() {
        assert_eq!(
            normalize_target(QuicklinkKind::Link, "github.com/dardo").unwrap(),
            "https://github.com/dardo"
        );
        assert_eq!(
            normalize_target(QuicklinkKind::Link, "localhost:5173").unwrap(),
            "http://localhost:5173"
        );
        assert_eq!(
            normalize_target(QuicklinkKind::Link, "http://example.com").unwrap(),
            "http://example.com"
        );
        assert!(normalize_target(QuicklinkKind::Link, "ftp://example.com").is_err());
        assert!(normalize_target(QuicklinkKind::Link, "not a url").is_err());
    }

    #[test]
    fn parses_and_deduplicates_comma_separated_aliases() {
        assert_eq!(
            parse_aliases(" proj, code , PROJ, , dev "),
            vec!["proj", "code", "dev"]
        );
    }

    #[test]
    fn expands_query_placeholder_and_falls_back_to_home_url() {
        let ql = Quicklink {
            id: "ql:1".into(),
            kind: QuicklinkKind::Link,
            name: "YouTube".into(),
            target: "https://www.youtube.com/results?search_query={query}".into(),
            aliases: vec!["yt".into()],
        };
        assert!(ql.has_query_placeholder());
        assert_eq!(ql.home_url(), "https://www.youtube.com");
        assert_eq!(
            ql.expand_query_url("lofi & rust"),
            "https://www.youtube.com/results?search_query=lofi+%26+rust"
        );
        assert_eq!(ql.expand_query_url("   "), "https://www.youtube.com");
    }
}
