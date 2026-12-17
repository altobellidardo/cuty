use std::fs;
use std::path::PathBuf;

use cuty_core::instant::{
    InstantAnswer, parse_ddg_instant_json, parse_wikipedia_opensearch_title,
    parse_wikipedia_summary_json,
};
use cuty_core::percent_encode;
use cuty_core::translate::detect_es_en_pair;

/// Instant Answer payload paired with an optional locally cached thumbnail image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedInstantAnswer {
    pub answer: InstantAnswer,
    pub image_path: Option<PathBuf>,
}

/// Fetches a concise instant answer card from DuckDuckGo Instant Answer, falling back
/// to Wikipedia's OpenSearch + REST summary endpoint over native `winhttp.dll` (supporting
/// single-word and multi-word queries in English and Spanish), and caches its thumbnail.
pub fn fetch_instant_answer(query: &str) -> Option<FetchedInstantAnswer> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }

    let ddg_path = format!(
        "/?q={}&format=json&no_html=1&skip_disambig=1",
        percent_encode(trimmed)
    );
    let mut answer = crate::http::https_get_text("api.duckduckgo.com", &ddg_path, 48 * 1024)
        .ok()
        .and_then(|json| parse_ddg_instant_json(&json));

    if answer.is_none() {
        let hosts = if detect_es_en_pair(trimmed).0 == "es" {
            ["es.wikipedia.org", "en.wikipedia.org"]
        } else {
            ["en.wikipedia.org", "es.wikipedia.org"]
        };

        for host in hosts {
            if let Some(found) = fetch_wikipedia_via_opensearch(host, trimmed) {
                answer = Some(found);
                break;
            }
        }
    }

    let answer = answer?;
    let image_path = answer
        .image_url
        .as_deref()
        .and_then(load_or_fetch_thumbnail);

    Some(FetchedInstantAnswer { answer, image_path })
}

fn fetch_wikipedia_via_opensearch(host: &str, query: &str) -> Option<InstantAnswer> {
    let search_path = format!(
        "/w/api.php?action=opensearch&search={}&limit=1&namespace=0&format=json",
        percent_encode(query)
    );
    let search_json = crate::http::https_get_text(host, &search_path, 16 * 1024).ok()?;
    let title = parse_wikipedia_opensearch_title(&search_json)?;
    let slug = title.replace(' ', "_");
    let encoded_slug = percent_encode(&slug).replace('+', "%20");
    let summary_path = format!("/api/rest_v1/page/summary/{encoded_slug}");
    let summary_json = crate::http::https_get_text(host, &summary_path, 48 * 1024).ok()?;
    parse_wikipedia_summary_json(&summary_json)
}

fn load_or_fetch_thumbnail(url: &str) -> Option<PathBuf> {
    let (host, path) = split_https_url(url)?;
    let cache_dir = std::env::var("APPDATA")
        .ok()
        .map(|dir| PathBuf::from(dir).join("cuty").join("icons"))?;
    let _ = fs::create_dir_all(&cache_dir);

    let hash = fnv1a_64(url);
    for ext in ["png", "jpg", "webp"] {
        let existing = cache_dir.join(format!("ia_{hash:016x}.{ext}"));
        if existing.exists() {
            return Some(existing);
        }
    }

    let bytes = crate::http::https_get_bytes(host, path, 256 * 1024).ok()?;
    let ext = detect_image_ext(&bytes)?;
    let out_path = cache_dir.join(format!("ia_{hash:016x}.{ext}"));
    fs::write(&out_path, &bytes).ok()?;
    Some(out_path)
}

fn split_https_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let (host, _) = rest.split_once('/')?;
    if host.is_empty() {
        return None;
    }
    Some((host, &rest[host.len()..]))
}

fn detect_image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() > 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        Some("png")
    } else if bytes.len() > 3 && &bytes[..3] == b"\xff\xd8\xff" {
        Some("jpg")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

fn fnv1a_64(input: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
