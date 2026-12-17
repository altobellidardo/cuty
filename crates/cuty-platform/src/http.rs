#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;

    const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
    const INTERNET_DEFAULT_HTTPS_PORT: u16 = 443;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
    const DEFAULT_TIMEOUT_MS: i32 = 4000;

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

    struct WinHttpHandle(*mut c_void);

    impl WinHttpHandle {
        fn new(raw: *mut c_void, err: &str) -> Result<Self, String> {
            if raw.is_null() {
                Err(err.to_owned())
            } else {
                Ok(Self(raw))
            }
        }
    }

    impl Drop for WinHttpHandle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` is a valid non-null WinHTTP handle owned by this wrapper.
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    fn utf16_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn https_get_bytes(host: &str, path: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
        if host.contains('\0') || path.contains('\0') {
            return Err("Invalid NUL byte in HTTP target".to_owned());
        }

        let agent = utf16_nul("Cuty/0.1");
        let host_w = utf16_nul(host);
        let verb_w = utf16_nul("GET");
        let path_w = utf16_nul(path);

        // SAFETY: Standard WinHTTP synchronous HTTPS GET with RAII handle cleanup and byte cap.
        unsafe {
            let session = WinHttpHandle::new(
                WinHttpOpen(
                    agent.as_ptr(),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                ),
                "WinHttpOpen failed",
            )?;
            let _ = WinHttpSetTimeouts(
                session.0,
                DEFAULT_TIMEOUT_MS,
                DEFAULT_TIMEOUT_MS,
                DEFAULT_TIMEOUT_MS,
                DEFAULT_TIMEOUT_MS,
            );

            let connect = WinHttpHandle::new(
                WinHttpConnect(session.0, host_w.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0),
                "WinHttpConnect failed",
            )?;

            let request = WinHttpHandle::new(
                WinHttpOpenRequest(
                    connect.0,
                    verb_w.as_ptr(),
                    path_w.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    WINHTTP_FLAG_SECURE,
                ),
                "WinHttpOpenRequest failed",
            )?;

            let ok = WinHttpSendRequest(
                request.0,
                std::ptr::null(),
                0,
                std::ptr::null(),
                0,
                0,
                0,
            ) != 0
                && WinHttpReceiveResponse(request.0, std::ptr::null_mut()) != 0;

            if !ok {
                return Err("WinHTTP request failed".to_owned());
            }

            let mut body = Vec::new();
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(request.0, &raw mut avail) == 0 || avail == 0 {
                    break;
                }
                let remaining = max_bytes.saturating_sub(body.len());
                if remaining == 0 {
                    break;
                }
                let to_read = (avail as usize).min(remaining);
                let old_len = body.len();
                body.resize(old_len + to_read, 0);

                let mut read: u32 = 0;
                if WinHttpReadData(
                    request.0,
                    body[old_len..].as_mut_ptr().cast::<c_void>(),
                    to_read as u32,
                    &raw mut read,
                ) == 0
                {
                    body.truncate(old_len);
                    break;
                }
                body.truncate(old_len + read as usize);
                if read == 0 {
                    break;
                }
            }

            if body.is_empty() {
                Err("Empty WinHTTP response".to_owned())
            } else {
                Ok(body)
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn https_get_bytes(_host: &str, _path: &str, _max_bytes: usize) -> Result<Vec<u8>, String> {
        Err("WinHTTP fetch is only supported on Windows".to_owned())
    }
}

/// Performs a synchronous HTTPS GET request via native `winhttp.dll` and returns the raw body
/// capped at `max_bytes`.
pub fn https_get_bytes(host: &str, path: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    imp::https_get_bytes(host, path, max_bytes)
}

/// Performs a synchronous HTTPS GET request via native `winhttp.dll` and decodes the body as UTF-8.
pub fn https_get_text(host: &str, path: &str, max_bytes: usize) -> Result<String, String> {
    let bytes = https_get_bytes(host, path, max_bytes)?;
    String::from_utf8(bytes).map_err(|e| format!("Invalid UTF-8 response: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn rejects_nul_bytes_in_http_target() {
        assert!(https_get_bytes("example\0.com", "/", 1024).is_err());
        assert!(https_get_text("example.com", "/\0path", 1024).is_err());
    }
}
