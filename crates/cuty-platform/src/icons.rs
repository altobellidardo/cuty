use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const ICON_SIZE: usize = 32;

/// Extracts and caches 32x32 PNG icons for the given `(item_id, target)` pairs into
/// `%APPDATA%\cuty\icons\`. Already-cached PNGs are reused without calling Win32 APIs.
pub fn load_or_extract_icons(targets: &[(String, String)]) -> HashMap<String, PathBuf> {
    let Some(cache_dir) = icons_cache_dir() else {
        return HashMap::new();
    };
    let _ = fs::create_dir_all(&cache_dir);

    let mut result = HashMap::with_capacity(targets.len());

    for (item_id, target) in targets {
        let Some(lookup_path) = resolve_icon_source_path(target) else {
            continue;
        };

        let hash = fnv1a_64(&lookup_path);
        let png_path = cache_dir.join(format!("v2_{hash:016x}.png"));

        if png_path.exists() {
            result.insert(item_id.clone(), png_path);
            continue;
        }

        if let Some(rgba) = extract_icon_rgba(&lookup_path)
            && write_uncompressed_rgba_png(&png_path, ICON_SIZE as u32, ICON_SIZE as u32, &rgba)
                .is_ok()
        {
            result.insert(item_id.clone(), png_path);
        }
    }

    result
}

fn icons_cache_dir() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|dir| PathBuf::from(dir).join("cuty").join("icons"))
}

fn resolve_icon_source_path(target: &str) -> Option<String> {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_owned());
    match target {
        "notepad" => Some(format!("{windir}\\System32\\notepad.exe")),
        "cmd" => Some(format!("{windir}\\System32\\cmd.exe")),
        "powershell" => Some(format!(
            "{windir}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"
        )),
        "explorer" => Some(format!("{windir}\\explorer.exe")),
        "taskmgr" => Some(format!("{windir}\\System32\\Taskmgr.exe")),
        "calc" => Some(format!("{windir}\\System32\\calc.exe")),
        "ms-settings:" => Some(format!("{windir}\\System32\\control.exe")),
        "wt" => {
            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                let wt_alias = PathBuf::from(local_app_data)
                    .join("Microsoft")
                    .join("WindowsApps")
                    .join("wt.exe");
                if wt_alias.exists() {
                    return Some(wt_alias.to_string_lossy().into_owned());
                }
            }
            Some(format!("{windir}\\System32\\cmd.exe"))
        }
        "mspaint" => {
            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                let alias = PathBuf::from(local_app_data)
                    .join("Microsoft")
                    .join("WindowsApps")
                    .join("mspaint.exe");
                if alias.exists() {
                    return Some(alias.to_string_lossy().into_owned());
                }
            }
            let legacy = format!("{windir}\\System32\\mspaint.exe");
            Path::new(&legacy).exists().then_some(legacy)
        }
        other if Path::new(other).exists() => Some(other.to_owned()),
        _ => None,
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

#[cfg(target_os = "windows")]
fn extract_icon_rgba(path: &str) -> Option<Vec<u8>> {
    use std::ffi::c_void;

    const SHGFI_SYSICONINDEX: u32 = 0x0000_4000;
    const SHGFI_LARGEICON: u32 = 0x0000_0000;
    const ILD_TRANSPARENT: u32 = 0x0000_0001;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const DI_NORMAL: u32 = 0x0003;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const COINIT_DISABLE_OLE1DDE: u32 = 0x4;

    #[repr(C)]
    struct ShFileInfoW {
        h_icon: isize,
        i_icon: i32,
        dw_attributes: u32,
        sz_display_name: [u16; 260],
        sz_type_name: [u16; 80],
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

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetFileInfoW(
            psz_path: *const u16,
            dw_file_attributes: u32,
            psfi: *mut ShFileInfoW,
            cb_file_info: u32,
            u_flags: u32,
        ) -> usize;
    }

    #[link(name = "comctl32")]
    unsafe extern "system" {
        fn ImageList_GetIcon(himl: isize, i: i32, flags: u32) -> isize;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn DestroyIcon(h_icon: isize) -> i32;
        fn DrawIconEx(
            hdc: isize,
            x_left: i32,
            y_top: i32,
            h_icon: isize,
            cx_width: i32,
            cy_width: i32,
            i_step_if_ani_cur: u32,
            hbr_flicker_free_draw: isize,
            di_flags: u32,
        ) -> i32;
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
    }

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: Standard Win32 SHGetFileInfoW + CreateDIBSection + DrawIconEx with strict cleanup.
    unsafe {
        let hr = CoInitializeEx(
            std::ptr::null_mut(),
            COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
        );

        // `SHGFI_SYSICONINDEX` + `ImageList_GetIcon(..., ILD_TRANSPARENT)` fetches the pure app
        // icon from the system image list WITHOUT Windows' `.lnk` shortcut arrow overlay.
        let mut shfi = std::mem::zeroed::<ShFileInfoW>();
        let himl = SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &raw mut shfi,
            std::mem::size_of::<ShFileInfoW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_LARGEICON,
        ) as isize;

        let h_icon = if himl != 0 {
            ImageList_GetIcon(himl, shfi.i_icon, ILD_TRANSPARENT)
        } else {
            0
        };

        let result = if h_icon != 0 {
            let hdc = CreateCompatibleDC(0);
            let mut rgba_out = None;

            if hdc != 0 {
                let bmi = BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: ICON_SIZE as i32,
                    bi_height: -(ICON_SIZE as i32), // top-down DIB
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
                let hbmp = CreateDIBSection(hdc, &raw const bmi, DIB_RGB_COLORS, &raw mut bits, 0, 0);

                if hbmp != 0 && !bits.is_null() {
                    let old_obj = SelectObject(hdc, hbmp);
                    let byte_len = ICON_SIZE * ICON_SIZE * 4;
                    std::ptr::write_bytes(bits.cast::<u8>(), 0, byte_len);

                    if DrawIconEx(
                        hdc,
                        0,
                        0,
                        h_icon,
                        ICON_SIZE as i32,
                        ICON_SIZE as i32,
                        0,
                        0,
                        DI_NORMAL,
                    ) != 0
                    {
                        let bgra = std::slice::from_raw_parts(bits.cast::<u8>(), byte_len);
                        let mut rgba = vec![0u8; byte_len];
                        let mut any_alpha = false;
                        let mut any_color = false;

                        for (src, dst) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
                            dst[0] = src[2]; // R
                            dst[1] = src[1]; // G
                            dst[2] = src[0]; // B
                            dst[3] = src[3]; // A
                            if src[3] != 0 {
                                any_alpha = true;
                            }
                            if src[0] != 0 || src[1] != 0 || src[2] != 0 {
                                any_color = true;
                            }
                        }

                        // Some legacy Win32 icons leave alpha=0 on opaque pixels; fix them cleanly.
                        if !any_alpha && any_color {
                            for px in rgba.chunks_exact_mut(4) {
                                if px[0] != 0 || px[1] != 0 || px[2] != 0 {
                                    px[3] = 255;
                                }
                            }
                        }

                        if any_alpha || any_color {
                            rgba_out = Some(rgba);
                        }
                    }

                    let _ = SelectObject(hdc, old_obj);
                    let _ = DeleteObject(hbmp);
                }

                let _ = DeleteDC(hdc);
            }

            let _ = DestroyIcon(h_icon);
            rgba_out
        } else {
            None
        };

        if hr >= 0 {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(target_os = "windows"))]
fn extract_icon_rgba(_path: &str) -> Option<Vec<u8>> {
    None
}

/// Writes a valid 32-bit RGBA PNG using uncompressed zlib stored blocks (zero external crates).
fn write_uncompressed_rgba_png(
    path: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> std::io::Result<()> {
    let row_bytes = (width as usize) * 4;
    let raw_len = (height as usize) * (1 + row_bytes);
    let mut raw = Vec::with_capacity(raw_len);
    for y in 0..(height as usize) {
        raw.push(0); // PNG filter type 0 (None)
        let start = y * row_bytes;
        raw.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    // Wrap raw scanlines in a valid zlib stream (stored/uncompressed block).
    let mut zlib = Vec::with_capacity(raw.len() + 11);
    zlib.push(0x78); // CMF: deflate, 32K window
    zlib.push(0x01); // FLG: check bits
    let len = raw.len() as u16;
    let nlen = !len;
    zlib.push(0x01); // BFINAL=1, BTYPE=00 (uncompressed)
    zlib.extend_from_slice(&len.to_le_bytes());
    zlib.extend_from_slice(&nlen.to_le_bytes());
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // color type RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    push_png_chunk(&mut png, b"IHDR", &ihdr);
    push_png_chunk(&mut png, b"IDAT", &zlib);
    push_png_chunk(&mut png, b"IEND", &[]);

    fs::write(path, png)
}

fn push_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let crc = crc32(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in data {
        s1 = (s1 + u32::from(b)) % MOD;
        s2 = (s2 + s1) % MOD;
    }
    (s2 << 16) | s1
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_valid_png_signature_and_chunks() {
        let dir = std::env::temp_dir();
        let path = dir.join("cuty_test_icon.png");
        let rgba = vec![255u8; 4 * 4 * 4];
        write_uncompressed_rgba_png(&path, 4, 4, &rgba).expect("write png");

        let bytes = fs::read(&path).expect("read png");
        let _ = fs::remove_file(&path);
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&bytes[12..16], b"IHDR");
    }
}
