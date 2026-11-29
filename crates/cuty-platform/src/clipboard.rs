/// Captures the full Windows virtual screen via `BitBlt` and places it on the clipboard as `CF_BITMAP`.
pub fn capture_screen_to_clipboard() -> Result<(i32, i32), String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const SM_XVIRTUALSCREEN: i32 = 76;
        const SM_YVIRTUALSCREEN: i32 = 77;
        const SM_CXVIRTUALSCREEN: i32 = 78;
        const SM_CYVIRTUALSCREEN: i32 = 79;
        const SRCCOPY: u32 = 0x00CC_0020;
        const CF_BITMAP: u32 = 2;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetSystemMetrics(n_index: i32) -> i32;
            fn GetDC(hwnd: isize) -> isize;
            fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
            fn OpenClipboard(hwnd_new_owner: isize) -> i32;
            fn EmptyClipboard() -> i32;
            fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
            fn CloseClipboard() -> i32;
        }

        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn CreateCompatibleDC(hdc: isize) -> isize;
            fn DeleteDC(hdc: isize) -> i32;
            fn CreateCompatibleBitmap(hdc: isize, cx: i32, cy: i32) -> isize;
            fn SelectObject(hdc: isize, h: isize) -> isize;
            fn DeleteObject(ho: isize) -> i32;
            fn BitBlt(
                hdc: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                hdc_src: isize,
                x1: i32,
                y1: i32,
                rop: u32,
            ) -> i32;
        }

        // SAFETY: Standard Win32 screen BitBlt into a compatible bitmap transferred to clipboard.
        // Once `SetClipboardData` succeeds, Windows owns `hbmp` and we must NOT delete it.
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            if vw <= 0 || vh <= 0 {
                return Err("Invalid virtual screen dimensions".to_owned());
            }

            let screen_dc = GetDC(0);
            if screen_dc == 0 {
                return Err("GetDC(0) failed".to_owned());
            }

            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc == 0 {
                let _ = ReleaseDC(0, screen_dc);
                return Err("CreateCompatibleDC failed".to_owned());
            }

            let hbmp = CreateCompatibleBitmap(screen_dc, vw, vh);
            if hbmp == 0 {
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(0, screen_dc);
                return Err("CreateCompatibleBitmap failed".to_owned());
            }

            let old_obj = SelectObject(mem_dc, hbmp);
            let blt_ok = BitBlt(mem_dc, 0, 0, vw, vh, screen_dc, vx, vy, SRCCOPY) != 0;
            let _ = SelectObject(mem_dc, old_obj);
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(0, screen_dc);

            if !blt_ok {
                let _ = DeleteObject(hbmp);
                return Err("BitBlt screen capture failed".to_owned());
            }

            if OpenClipboard(0) == 0 {
                let _ = DeleteObject(hbmp);
                return Err("Failed to open Windows clipboard".to_owned());
            }

            let _ = EmptyClipboard();
            let transferred = !SetClipboardData(CF_BITMAP, hbmp as *mut c_void).is_null();
            let _ = CloseClipboard();

            if transferred {
                Ok((vw, vh))
            } else {
                let _ = DeleteObject(hbmp);
                Err("SetClipboardData(CF_BITMAP) failed".to_owned())
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err("Screen capture is only supported on Windows".to_owned())
    }
}

/// Copies UTF-8 text to the Windows clipboard via `CF_UNICODETEXT` (zero extra crates).
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const CF_UNICODETEXT: u32 = 13;
        const GMEM_MOVEABLE: u32 = 0x0002;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn OpenClipboard(hwnd_new_owner: isize) -> i32;
            fn EmptyClipboard() -> i32;
            fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
            fn CloseClipboard() -> i32;
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
            fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
            fn GlobalUnlock(h_mem: *mut c_void) -> i32;
            fn GlobalFree(h_mem: *mut c_void) -> *mut c_void;
        }

        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let byte_len = wide.len() * std::mem::size_of::<u16>();

        // SAFETY: Standard Win32 clipboard protocol with GMEM_MOVEABLE UTF-16 buffer.
        unsafe {
            if OpenClipboard(0) == 0 {
                return Err("Could not open Windows clipboard".to_owned());
            }
            let _ = EmptyClipboard();

            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if hmem.is_null() {
                let _ = CloseClipboard();
                return Err("GlobalAlloc failed for clipboard".to_owned());
            }

            let ptr = GlobalLock(hmem).cast::<u16>();
            if ptr.is_null() {
                let _ = GlobalFree(hmem);
                let _ = CloseClipboard();
                return Err("GlobalLock failed for clipboard".to_owned());
            }

            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);

            if SetClipboardData(CF_UNICODETEXT, hmem).is_null() {
                let _ = GlobalFree(hmem);
                let _ = CloseClipboard();
                return Err("SetClipboardData failed".to_owned());
            }

            let _ = CloseClipboard();
            Ok(())
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        Err("Clipboard copy is only supported on Windows".to_owned())
    }
}

/// Reads UTF-8 text from the Windows clipboard via `CF_UNICODETEXT` (zero extra crates).
pub fn read_from_clipboard() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const CF_UNICODETEXT: u32 = 13;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn OpenClipboard(hwnd_new_owner: isize) -> i32;
            fn GetClipboardData(u_format: u32) -> *mut c_void;
            fn CloseClipboard() -> i32;
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
            fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        }

        // SAFETY: Standard Win32 clipboard read; locks global memory handle until UTF-16 is copied.
        unsafe {
            if OpenClipboard(0) == 0 {
                return None;
            }
            let hmem = GetClipboardData(CF_UNICODETEXT);
            let result = if !hmem.is_null() {
                let ptr = GlobalLock(hmem).cast::<u16>();
                if !ptr.is_null() {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 && len < 4096 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    let text = String::from_utf16_lossy(slice);
                    let _ = GlobalUnlock(hmem);
                    Some(text)
                } else {
                    None
                }
            } else {
                None
            };
            let _ = CloseClipboard();
            result
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

