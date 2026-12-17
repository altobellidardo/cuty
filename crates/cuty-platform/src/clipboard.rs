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

/// Content captured from the Windows clipboard (either UTF-8 text or RGBA image pixels).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardCapture {
    Text(String),
    Image {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        hash: u64,
    },
}

/// Reads either UTF-8 text (`CF_UNICODETEXT`) or an image (`CF_BITMAP` / `CF_DIB`)
/// from the Windows clipboard.
pub fn read_clipboard_content() -> Option<ClipboardCapture> {
    if let Some(text) = read_from_clipboard() {
        return Some(ClipboardCapture::Text(text));
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const CF_BITMAP: u32 = 2;
        const BI_RGB: u32 = 0;
        const DIB_RGB_COLORS: u32 = 0;
        const MAX_DIM: i32 = 8192;

        #[repr(C)]
        struct Bitmap {
            bm_type: i32,
            bm_width: i32,
            bm_height: i32,
            bm_width_bytes: i32,
            bm_planes: u16,
            bm_bits_pixel: u16,
            bm_bits: *mut c_void,
        }

        #[repr(C)]
        struct BitmapInfoHeader {
            bi_size: u32,
            bi_width: i32,
            bi_height: i32,
            bi_planes: u16,
            bi_bit_count: u16,
            bi_compression: u32,
            bi_size_image: u32,
            bi_x_pels_per_meter: i32,
            bi_y_pels_per_meter: i32,
            bi_clr_used: u32,
            bi_clr_important: u32,
        }

        #[link(name = "user32")]
        unsafe extern "system" {
            fn IsClipboardFormatAvailable(format: u32) -> i32;
            fn OpenClipboard(hwnd_new_owner: isize) -> i32;
            fn GetClipboardData(u_format: u32) -> *mut c_void;
            fn CloseClipboard() -> i32;
            fn GetDC(hwnd: isize) -> isize;
            fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
        }

        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn GetObjectW(h: isize, c: i32, pv: *mut c_void) -> i32;
            fn GetDIBits(
                hdc: isize,
                hbm: isize,
                start: u32,
                c_lines: u32,
                lpv_bits: *mut c_void,
                lpbmi: *mut BitmapInfoHeader,
                usage: u32,
            ) -> i32;
        }

        // SAFETY: Standard Win32 clipboard + GetDIBits read of CF_BITMAP into a top-down 32-bit BGRA buffer.
        unsafe {
            if IsClipboardFormatAvailable(CF_BITMAP) == 0 {
                return None;
            }
            if OpenClipboard(0) == 0 {
                return None;
            }

            let hbmp = GetClipboardData(CF_BITMAP) as isize;
            let mut result = None;
            if hbmp != 0 {
                let mut bmp = std::mem::zeroed::<Bitmap>();
                if GetObjectW(
                    hbmp,
                    std::mem::size_of::<Bitmap>() as i32,
                    (&raw mut bmp).cast::<c_void>(),
                ) != 0
                    && bmp.bm_width > 0
                    && bmp.bm_height > 0
                    && bmp.bm_width <= MAX_DIM
                    && bmp.bm_height <= MAX_DIM
                {
                    let w = bmp.bm_width as u32;
                    let h = bmp.bm_height as u32;
                    let pixel_bytes = (w as usize) * (h as usize) * 4;
                    let mut bgra = vec![0u8; pixel_bytes];
                    let mut bmi = BitmapInfoHeader {
                        bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                        bi_width: bmp.bm_width,
                        bi_height: -bmp.bm_height, // top-down
                        bi_planes: 1,
                        bi_bit_count: 32,
                        bi_compression: BI_RGB,
                        bi_size_image: 0,
                        bi_x_pels_per_meter: 0,
                        bi_y_pels_per_meter: 0,
                        bi_clr_used: 0,
                        bi_clr_important: 0,
                    };

                    let hdc = GetDC(0);
                    if hdc != 0 {
                        let lines = GetDIBits(
                            hdc,
                            hbmp,
                            0,
                            h,
                            bgra.as_mut_ptr().cast::<c_void>(),
                            &raw mut bmi,
                            DIB_RGB_COLORS,
                        );
                        let _ = ReleaseDC(0, hdc);
                        if lines > 0 {
                            let mut rgba = vec![0u8; pixel_bytes];
                            let mut any_alpha = false;
                            for (src, dst) in
                                bgra.as_chunks::<4>().0.iter().zip(rgba.as_chunks_mut::<4>().0.iter_mut())
                            {
                                dst[0] = src[2];
                                dst[1] = src[1];
                                dst[2] = src[0];
                                dst[3] = src[3];
                                if src[3] != 0 {
                                    any_alpha = true;
                                }
                            }
                            if !any_alpha {
                                for px in rgba.as_chunks_mut::<4>().0 {
                                    px[3] = 255;
                                }
                            }

                            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
                            for &b in &w.to_le_bytes() {
                                hash ^= u64::from(b);
                                hash = hash.wrapping_mul(0x0100_0000_01b3);
                            }
                            for &b in &h.to_le_bytes() {
                                hash ^= u64::from(b);
                                hash = hash.wrapping_mul(0x0100_0000_01b3);
                            }
                            for &b in &rgba {
                                hash ^= u64::from(b);
                                hash = hash.wrapping_mul(0x0100_0000_01b3);
                            }

                            result = Some(ClipboardCapture::Image {
                                width: w,
                                height: h,
                                rgba,
                                hash,
                            });
                        }
                    }
                }
            }
            let _ = CloseClipboard();
            result
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Restores a cached PNG image file onto the Windows clipboard as `CF_DIB`.
pub fn copy_image_to_clipboard(path: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const CF_DIB: u32 = 8;
        const BI_RGB: u32 = 0;
        const GMEM_MOVEABLE: u32 = 0x0002;

        #[repr(C)]
        struct BitmapInfoHeader {
            bi_size: u32,
            bi_width: i32,
            bi_height: i32,
            bi_planes: u16,
            bi_bit_count: u16,
            bi_compression: u32,
            bi_size_image: u32,
            bi_x_pels_per_meter: i32,
            bi_y_pels_per_meter: i32,
            bi_clr_used: u32,
            bi_clr_important: u32,
        }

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

        let (width, height, rgba) = crate::icons::read_uncompressed_rgba_png(path)
            .ok_or_else(|| "Failed to decode cached clipboard image".to_owned())?;
        let header_size = std::mem::size_of::<BitmapInfoHeader>();
        let pixel_bytes = rgba.len();
        let total_bytes = header_size + pixel_bytes;

        // SAFETY: Standard Win32 CF_DIB clipboard transfer using GMEM_MOVEABLE.
        unsafe {
            if OpenClipboard(0) == 0 {
                return Err("Could not open Windows clipboard".to_owned());
            }
            let _ = EmptyClipboard();

            let hmem = GlobalAlloc(GMEM_MOVEABLE, total_bytes);
            if hmem.is_null() {
                let _ = CloseClipboard();
                return Err("GlobalAlloc failed for clipboard image".to_owned());
            }

            let ptr = GlobalLock(hmem).cast::<u8>();
            if ptr.is_null() {
                let _ = GlobalFree(hmem);
                let _ = CloseClipboard();
                return Err("GlobalLock failed for clipboard image".to_owned());
            }

            let bmi = BitmapInfoHeader {
                bi_size: header_size as u32,
                bi_width: width as i32,
                bi_height: -(height as i32), // top-down
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: pixel_bytes as u32,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            };
            std::ptr::copy_nonoverlapping(
                (&raw const bmi).cast::<u8>(),
                ptr,
                header_size,
            );

            let dst_pixels = std::slice::from_raw_parts_mut(ptr.add(header_size), pixel_bytes);
            for (src, dst) in rgba
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst_pixels.as_chunks_mut::<4>().0.iter_mut())
            {
                dst[0] = src[2]; // B
                dst[1] = src[1]; // G
                dst[2] = src[0]; // R
                dst[3] = src[3]; // A
            }

            let _ = GlobalUnlock(hmem);
            if SetClipboardData(CF_DIB, hmem).is_null() {
                let _ = GlobalFree(hmem);
                let _ = CloseClipboard();
                return Err("SetClipboardData(CF_DIB) failed".to_owned());
            }
            let _ = CloseClipboard();
            Ok(())
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err("Clipboard image copy is only supported on Windows".to_owned())
    }
}

