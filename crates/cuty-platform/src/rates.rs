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

#[cfg(target_os = "windows")]
fn fetch_dolarapi_json() -> Result<String, String> {
    use std::ffi::c_void;

    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const INTERNET_DEFAULT_HTTPS_PORT: u16 = 443;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const MAX_RESPONSE_BYTES: usize = 64 * 1024;

    #[link(name = "winhttp")]
    unsafe extern "system" {
        fn WinHttpOpen(
            psz_agent_w: *const u16,
            dw_access_type: u32,
            psz_proxy_w: *const u16,
            psz_proxy_bypass_w: *const u16,
            dw_flags: u32,
        ) -> *mut c_void;
        fn WinHttpSetTimeouts(
            h_internet: *mut c_void,
            n_resolve_timeout: i32,
            n_connect_timeout: i32,
            n_send_timeout: i32,
            n_receive_timeout: i32,
        ) -> i32;
        fn WinHttpConnect(
            h_session: *mut c_void,
            pswz_server_name: *const u16,
            n_server_port: u16,
            dw_reserved: u32,
        ) -> *mut c_void;
        fn WinHttpOpenRequest(
            h_connect: *mut c_void,
            pwsz_verb: *const u16,
            pwsz_object_name: *const u16,
            pwsz_version: *const u16,
            pwsz_referrer: *const u16,
            ppwsz_accept_types: *const *const u16,
            dw_flags: u32,
        ) -> *mut c_void;
        fn WinHttpSendRequest(
            h_request: *mut c_void,
            lpsz_headers: *const u16,
            dw_headers_length: u32,
            lp_optional: *const c_void,
            dw_optional_length: u32,
            dw_total_length: u32,
            dw_context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(h_request: *mut c_void, lp_reserved: *mut c_void) -> i32;
        fn WinHttpQueryDataAvailable(
            h_request: *mut c_void,
            lpdw_number_of_bytes_available: *mut u32,
        ) -> i32;
        fn WinHttpReadData(
            h_request: *mut c_void,
            lp_buffer: *mut c_void,
            dw_number_of_bytes_to_read: u32,
            lpdw_number_of_bytes_read: *mut u32,
        ) -> i32;
        fn WinHttpCloseHandle(h_internet: *mut c_void) -> i32;
    }

    fn utf16_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let agent = utf16_nul("Cuty/0.1");
    let host = utf16_nul("dolarapi.com");
    let verb = utf16_nul("GET");
    let path = utf16_nul("/v1/dolares");

    // SAFETY: Standard WinHTTP synchronous HTTPS GET with strict handle cleanup and 64KB cap.
    unsafe {
        let h_session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if h_session.is_null() {
            return Err("WinHttpOpen failed".to_owned());
        }
        let _ = WinHttpSetTimeouts(h_session, 4000, 4000, 4000, 4000);

        let h_connect = WinHttpConnect(h_session, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0);
        if h_connect.is_null() {
            let _ = WinHttpCloseHandle(h_session);
            return Err("WinHttpConnect failed".to_owned());
        }

        let h_request = WinHttpOpenRequest(
            h_connect,
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_request.is_null() {
            let _ = WinHttpCloseHandle(h_connect);
            let _ = WinHttpCloseHandle(h_session);
            return Err("WinHttpOpenRequest failed".to_owned());
        }

        let mut body = Vec::new();
        let ok = WinHttpSendRequest(h_request, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(h_request, std::ptr::null_mut()) != 0;

        if ok {
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(h_request, &raw mut avail) == 0 || avail == 0 {
                    break;
                }
                let remaining = MAX_RESPONSE_BYTES.saturating_sub(body.len());
                if remaining == 0 {
                    break;
                }
                let to_read = (avail as usize).min(remaining);
                let old_len = body.len();
                body.resize(old_len + to_read, 0);

                let mut read: u32 = 0;
                if WinHttpReadData(
                    h_request,
                    body[old_len..].as_mut_ptr().cast::<c_void>(),
                    to_read as u32,
                    &raw mut read,
                ) == 0
                {
                    body.truncate(old_len);
                    break;
                }
                body.truncate(old_len + read as usize);
            }
        }

        let _ = WinHttpCloseHandle(h_request);
        let _ = WinHttpCloseHandle(h_connect);
        let _ = WinHttpCloseHandle(h_session);

        if ok && !body.is_empty() {
            String::from_utf8(body).map_err(|e| format!("Invalid UTF-8 response: {e}"))
        } else {
            Err("WinHTTP request failed".to_owned())
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn fetch_dolarapi_json() -> Result<String, String> {
    Err("WinHTTP fetch is only supported on Windows".to_owned())
}
