/// Shows a floating live color preview pill (swatch + `#HEX`) following the cursor until
/// the user left-clicks to pick that pixel or presses `Esc` to cancel.
pub fn pick_screen_color_blocking() -> Option<(u8, u8, u8)> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::time::Duration;

        const VK_LBUTTON: i32 = 0x01;
        const VK_ESCAPE: i32 = 0x1B;
        const WS_POPUP: u32 = 0x8000_0000;
        const WS_EX_TOPMOST: u32 = 0x0000_0008;
        const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
        const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
        const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
        const SW_SHOWNOACTIVATE: i32 = 4;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOZORDER: u32 = 0x0004;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const TRANSPARENT_BK: i32 = 1;
        const PILL_W: i32 = 116;
        const PILL_H: i32 = 34;

        #[repr(C)]
        struct Point {
            x: i32,
            y: i32,
        }

        #[repr(C)]
        struct Rect {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
        }

        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetAsyncKeyState(v_key: i32) -> i16;
            fn GetCursorPos(lp_point: *mut Point) -> i32;
            fn GetDC(hwnd: isize) -> isize;
            fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
            fn CreateWindowExW(
                dw_ex_style: u32,
                lp_class_name: *const u16,
                lp_window_name: *const u16,
                dw_style: u32,
                x: i32,
                y: i32,
                n_width: i32,
                n_height: i32,
                hwnd_parent: isize,
                h_menu: isize,
                h_instance: isize,
                lp_param: *const c_void,
            ) -> isize;
            fn DestroyWindow(hwnd: isize) -> i32;
            fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                u_flags: u32,
            ) -> i32;
            fn FillRect(hdc: isize, lprc: *const Rect, hbr: isize) -> i32;
            fn FrameRect(hdc: isize, lprc: *const Rect, hbr: isize) -> i32;
        }

        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn GetPixel(hdc: isize, x: i32, y: i32) -> u32;
            fn CreateSolidBrush(color: u32) -> isize;
            fn DeleteObject(ho: isize) -> i32;
            fn SetBkMode(hdc: isize, mode: i32) -> i32;
            fn SetTextColor(hdc: isize, color: u32) -> u32;
            fn TextOutW(hdc: isize, x: i32, y: i32, lp_string: *const u16, c: i32) -> i32;
        }

        std::thread::sleep(Duration::from_millis(180));

        // SAFETY: Self-contained Win32 top-most preview pill with strict GDI/HWND cleanup.
        unsafe {
            while (GetAsyncKeyState(VK_LBUTTON) as u16 & 0x8000) != 0 {
                std::thread::sleep(Duration::from_millis(16));
            }

            let class_name: Vec<u16> = "STATIC".encode_utf16().chain(std::iter::once(0)).collect();
            let h_instance = GetModuleHandleW(std::ptr::null());
            let preview_hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                PILL_W,
                PILL_H,
                0,
                0,
                h_instance,
                std::ptr::null(),
            );
            if preview_hwnd != 0 {
                let _ = ShowWindow(preview_hwnd, SW_SHOWNOACTIVATE);
            }

            let bg_brush = CreateSolidBrush(0x001c_1717); // BGR for #17171c
            let border_brush = CreateSolidBrush(0x00f8_bd38); // BGR for #38bdf8
            let mut picked: Option<(u8, u8, u8)> = None;

            loop {
                if (GetAsyncKeyState(VK_ESCAPE) as u16 & 0x8000) != 0 {
                    break;
                }

                let mut pt = Point { x: 0, y: 0 };
                let mut current_rgb = (24u8, 24u8, 27u8);
                if GetCursorPos(&raw mut pt) != 0 {
                    let screen_dc = GetDC(0);
                    if screen_dc != 0 {
                        let colorref = GetPixel(screen_dc, pt.x, pt.y);
                        let _ = ReleaseDC(0, screen_dc);
                        if colorref != 0xFFFF_FFFF {
                            current_rgb = (
                                (colorref & 0xFF) as u8,
                                ((colorref >> 8) & 0xFF) as u8,
                                ((colorref >> 16) & 0xFF) as u8,
                            );
                        }
                    }

                    if preview_hwnd != 0 {
                        let _ = SetWindowPos(
                            preview_hwnd,
                            0,
                            pt.x + 18,
                            pt.y + 18,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                        let hdc = GetDC(preview_hwnd);
                        if hdc != 0 {
                            let full = Rect {
                                left: 0,
                                top: 0,
                                right: PILL_W,
                                bottom: PILL_H,
                            };
                            let _ = FillRect(hdc, &raw const full, bg_brush);
                            let _ = FrameRect(hdc, &raw const full, border_brush);

                            let swatch_color = (u32::from(current_rgb.2) << 16)
                                | (u32::from(current_rgb.1) << 8)
                                | u32::from(current_rgb.0);
                            let swatch_brush = CreateSolidBrush(swatch_color);
                            let swatch_rect = Rect {
                                left: 7,
                                top: 7,
                                right: 27,
                                bottom: 27,
                            };
                            let _ = FillRect(hdc, &raw const swatch_rect, swatch_brush);
                            let _ = DeleteObject(swatch_brush);

                            let hex = format!(
                                "#{:02X}{:02X}{:02X}",
                                current_rgb.0, current_rgb.1, current_rgb.2
                            );
                            let hex_w: Vec<u16> = hex.encode_utf16().collect();
                            let _ = SetBkMode(hdc, TRANSPARENT_BK);
                            let _ = SetTextColor(hdc, 0x00f5_f4f4);
                            let _ = TextOutW(hdc, 35, 9, hex_w.as_ptr(), hex_w.len() as i32);
                            let _ = ReleaseDC(preview_hwnd, hdc);
                        }
                    }
                }

                if (GetAsyncKeyState(VK_LBUTTON) as u16 & 0x8000) != 0 {
                    picked = Some(current_rgb);
                    break;
                }

                std::thread::sleep(Duration::from_millis(16));
            }

            let _ = DeleteObject(bg_brush);
            let _ = DeleteObject(border_brush);
            if preview_hwnd != 0 {
                let _ = DestroyWindow(preview_hwnd);
            }
            picked
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

