/// A decoded QR code found on screen, tagged with its approximate screen region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedQr {
    pub content: String,
    pub region_label: String,
}

/// Captures the visible Windows virtual screen and decodes all visible QR codes locally.
pub fn scan_screen_qr_codes() -> Result<Vec<DetectedQr>, String> {
    #[cfg(target_os = "windows")]
    {
        let (width, height, luma) = capture_screen_luma()?;
        Ok(decode_qr_from_luma(width, height, &luma))
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err("Screen QR scanning is only supported on Windows".to_owned())
    }
}

/// Decodes all unique QR code payloads from an 8-bit grayscale buffer, annotated with screen region.
pub fn decode_qr_from_luma(width: usize, height: usize, luma: &[u8]) -> Vec<DetectedQr> {
    if width == 0 || height == 0 || luma.len() < width * height {
        return Vec::new();
    }

    let mut prepared =
        rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| luma[y * width + x]);
    let grids = prepared.detect_grids();

    let mut results: Vec<DetectedQr> = Vec::new();
    for grid in grids {
        let bounds = grid.bounds;
        let cx = (bounds[0].x + bounds[1].x + bounds[2].x + bounds[3].x) as f32 / 4.0;
        let cy = (bounds[0].y + bounds[1].y + bounds[2].y + bounds[3].y) as f32 / 4.0;
        let region = describe_region(cx, cy, width as f32, height as f32);

        if let Ok((_, content)) = grid.decode() {
            let trimmed = content.trim().to_owned();
            if !trimmed.is_empty() && !results.iter().any(|r| r.content == trimmed) {
                results.push(DetectedQr {
                    content: trimmed,
                    region_label: region,
                });
            }
        }
    }
    results
}

fn describe_region(cx: f32, cy: f32, width: f32, height: f32) -> String {
    let rx = (cx / width.max(1.0)).clamp(0.0, 1.0);
    let ry = (cy / height.max(1.0)).clamp(0.0, 1.0);

    let v = if ry < 0.33 {
        "Top"
    } else if ry > 0.67 {
        "Bottom"
    } else {
        "Middle"
    };

    let h = if rx < 0.33 {
        "Left"
    } else if rx > 0.67 {
        "Right"
    } else {
        "Center"
    };

    if v == "Middle" && h == "Center" {
        "Center".to_owned()
    } else {
        format!("{v}-{h}")
    }
}

#[cfg(target_os = "windows")]
fn capture_screen_luma() -> Result<(usize, usize, Vec<u8>), String> {
    use std::ffi::c_void;

    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const SRCCOPY: u32 = 0x00CC_0020;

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
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn DeleteDC(hdc: isize) -> i32;
        fn CreateDIBSection(
            hdc: isize,
            pbmi: *const BitmapInfoHeader,
            usage: u32,
            ppv_bits: *mut *mut c_void,
            h_section: isize,
            offset: u32,
        ) -> isize;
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

    // SAFETY: Standard Win32 screen BitBlt into a top-down 32-bit DIB with strict cleanup.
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

        let bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: vw,
            bi_height: -vh,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: BI_RGB,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(mem_dc, &raw const bmi, DIB_RGB_COLORS, &raw mut bits, 0, 0);
        if hbmp == 0 || bits.is_null() {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(0, screen_dc);
            return Err("CreateDIBSection failed".to_owned());
        }

        let old_obj = SelectObject(mem_dc, hbmp);
        let ok = BitBlt(mem_dc, 0, 0, vw, vh, screen_dc, vx, vy, SRCCOPY) != 0;

        let result = if ok {
            let pixel_count = (vw as usize) * (vh as usize);
            let bgra = std::slice::from_raw_parts(bits.cast::<u8>(), pixel_count * 4);
            let mut luma = Vec::with_capacity(pixel_count);
            for px in bgra.as_chunks::<4>().0 {
                let y = ((u32::from(px[2]) * 77 + u32::from(px[1]) * 150 + u32::from(px[0]) * 29)
                    >> 8) as u8;
                luma.push(y);
            }
            Ok((vw as usize, vh as usize, luma))
        } else {
            Err("BitBlt screen capture failed".to_owned())
        };

        let _ = SelectObject(mem_dc, old_obj);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(0, screen_dc);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_image_returns_no_qr_codes() {
        let blank = vec![255u8; 64 * 64];
        assert!(decode_qr_from_luma(64, 64, &blank).is_empty());
    }

    #[test]
    fn describes_screen_quadrants_accurately() {
        assert_eq!(describe_region(100.0, 100.0, 1920.0, 1080.0), "Top-Left");
        assert_eq!(describe_region(960.0, 540.0, 1920.0, 1080.0), "Center");
        assert_eq!(
            describe_region(1800.0, 950.0, 1920.0, 1080.0),
            "Bottom-Right"
        );
    }
}
