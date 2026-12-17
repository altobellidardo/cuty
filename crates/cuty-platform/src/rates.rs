use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use cuty_core::currency::DollarRates;

const CACHE_TTL_SECS: u64 = 15 * 60;

/// Loads cached Argentina USD rates from `%APPDATA%\cuty\rates.tsv` (instant, offline-safe).
pub fn load_cached_rates() -> Option<DollarRates> {
    let path = rates_cache_path()?;
    let content = fs::read_to_string(path).ok()?;
    DollarRates::from_tsv(&content)
}

/// Refreshes rates from `https://dolarapi.com/v1/dolares` if the cache is missing or older
/// than 15 minutes. Returns the freshest available rates (or `None` if completely offline).
pub fn refresh_rates_if_stale() -> Option<DollarRates> {
    let now = now_epoch_secs();
    let cached = load_cached_rates();

    if let Some(ref rates) = cached
        && now.saturating_sub(rates.updated_at_epoch) < CACHE_TTL_SECS
    {
        return cached;
    }

    match fetch_dolarapi_json() {
        Ok(json) => {
            if let Some(fresh) = DollarRates::parse_dolarapi_json(&json, now) {
                save_cached_rates(&fresh);
                return Some(fresh);
            }
            cached
        }
        Err(_) => cached,
    }
}

fn save_cached_rates(rates: &DollarRates) {
    let Some(path) = rates_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, rates.to_tsv());
}

fn rates_cache_path() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|dir| PathBuf::from(dir).join("cuty").join("rates.tsv"))
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn fetch_dolarapi_json() -> Result<String, String> {
    const MAX_RESPONSE_BYTES: usize = 64 * 1024;
    crate::http::https_get_text("dolarapi.com", "/v1/dolares", MAX_RESPONSE_BYTES)
}
