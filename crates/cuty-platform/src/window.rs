pub fn configure_launcher_window() -> Option<isize> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const DWMWA_NCRENDERING_POLICY: u32 = 2;
        const DWMNCRP_DISABLED: u32 = 1;
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWCP_DONOTROUND: u32 = 1;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

        const GWL_EXSTYLE: i32 = -20;
        const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
        const WS_EX_APPWINDOW: isize = 0x0004_0000;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOZORDER: u32 = 0x0004;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const SWP_FRAMECHANGED: u32 = 0x0020;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetActiveWindow() -> isize;
            fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
            fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                u_flags: u32,
            ) -> i32;
        }

        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: isize,
                dw_attribute: u32,
                pv_attribute: *const c_void,
                cb_attribute: u32,
            ) -> i32;
        }

        // SAFETY: Only operates on the calling thread's own active HWND via `GetActiveWindow`.
        unsafe {
            let hwnd = GetActiveWindow();
            if hwnd == 0 {
                return None;
            }

            let nc_policy = DWMNCRP_DISABLED;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY,
                (&raw const nc_policy).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );

            let corner_pref = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner_pref).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );

            let border_color = DWMWA_COLOR_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&raw const border_color).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            );

            // Hide from Taskbar and Alt+Tab.
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let new_ex_style = (ex_style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex_style);
            let _ = SetWindowPos(
                hwnd,
                0,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );

            Some(hwnd)
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Compacts the process heap and hints Windows to trim unused pages from the working set.
/// Ideal when the launcher hides to the background so idle RAM drops to a few megabytes.
pub fn trim_process_memory() {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> isize;
            fn GetProcessHeap() -> isize;
            fn HeapCompact(h_heap: isize, dw_flags: u32) -> usize;
            fn SetProcessWorkingSetSizeEx(
                h_process: isize,
                dw_minimum_working_set_size: usize,
                dw_maximum_working_set_size: usize,
                flags: u32,
            ) -> i32;
        }

        // SAFETY: Standard Win32 hints on the current process and default process heap.
        unsafe {
            let heap = GetProcessHeap();
            if heap != 0 {
                let _ = HeapCompact(heap, 0);
            }
            let _ = SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0);
        }
    }
}

/// Hides the launcher window without terminating the background process.
pub fn hide_window(hwnd: isize) {
    #[cfg(target_os = "windows")]
    {
        if hwnd == 0 {
            return;
        }
        const SW_HIDE: i32 = 0;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        }

        // SAFETY: `hwnd` is our own launcher window handle.
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
    }
}

/// Shows the launcher window and brings it to the foreground with keyboard focus.
pub fn show_window(hwnd: isize) {
    #[cfg(target_os = "windows")]
    {
        if hwnd == 0 {
            return;
        }
        const SW_SHOW: i32 = 5;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
            fn SetForegroundWindow(hwnd: isize) -> i32;
        }

        // SAFETY: `hwnd` is our own launcher window handle.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd;
    }
}

/// Cloaks or uncloaks the window in DWM so it can render a fresh frame while invisible.
pub fn set_window_cloaked(hwnd: isize, cloaked: bool) {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        if hwnd == 0 {
            return;
        }
        const DWMWA_CLOAK: u32 = 13;

        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: isize,
                dw_attribute: u32,
                pv_attribute: *const c_void,
                cb_attribute: u32,
            ) -> i32;
        }

        let value: i32 = if cloaked { 1 } else { 0 };
        // SAFETY: `hwnd` is our own launcher window handle and `value` is a 4-byte BOOL.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CLOAK,
                (&raw const value).cast::<c_void>(),
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, cloaked);
    }
}


/// Resizes and re-centers the launcher window in logical pixels (accounting for Windows DPI).
pub fn resize_and_center_window(hwnd: isize, logical_w: f32, logical_h: f32) {
    #[cfg(target_os = "windows")]
    {
        if hwnd == 0 {
            return;
        }
        const SM_CXSCREEN: i32 = 0;
        const SM_CYSCREEN: i32 = 1;
        const SWP_NOZORDER: u32 = 0x0004;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const SWP_FRAMECHANGED: u32 = 0x0020;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetDpiForWindow(hwnd: isize) -> u32;
            fn GetSystemMetrics(n_index: i32) -> i32;
            fn SetWindowPos(
                hwnd: isize,
                hwnd_insert_after: isize,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                u_flags: u32,
            ) -> i32;
        }

        // SAFETY: Resizes our own launcher HWND using its current DPI scale.
        unsafe {
            let dpi = GetDpiForWindow(hwnd);
            let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
            let phys_w = (logical_w * scale).round() as i32;
            let phys_h = (logical_h * scale).round() as i32;
            let screen_w = GetSystemMetrics(SM_CXSCREEN);
            let screen_h = GetSystemMetrics(SM_CYSCREEN);
            let x = (screen_w - phys_w) / 2;
            let y = (screen_h - phys_h) / 2;
            let _ = SetWindowPos(
                hwnd,
                0,
                x,
                y,
                phys_w,
                phys_h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, logical_w, logical_h);
    }
}


#[cfg(target_os = "windows")]
static BACKDROP_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Shows, updates, or hides a click-through dimmed Win32 backdrop window positioned directly
/// behind `launcher_hwnd`. When `alpha == 0` or `launcher_hwnd == 0`, the backdrop is hidden.
pub fn sync_backdrop(launcher_hwnd: isize, alpha: u8) {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::sync::atomic::Ordering;

        const WS_POPUP: u32 = 0x8000_0000;
        const WS_EX_LAYERED: u32 = 0x0008_0000;
        const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
        const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
        const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
        const LWA_ALPHA: u32 = 0x0000_0002;
        const SW_HIDE: i32 = 0;
        const SWP_NOACTIVATE: u32 = 0x0010;
        const SWP_SHOWWINDOW: u32 = 0x0040;
        const SM_XVIRTUALSCREEN: i32 = 76;
        const SM_YVIRTUALSCREEN: i32 = 77;
        const SM_CXVIRTUALSCREEN: i32 = 78;
        const SM_CYVIRTUALSCREEN: i32 = 79;
        const BLACK_BRUSH: i32 = 4;

        #[repr(C)]
        struct WndClassW {
            style: u32,
            lpfn_wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
            cb_cls_extra: i32,
            cb_wnd_extra: i32,
            h_instance: isize,
            h_icon: isize,
            h_cursor: isize,
            hbr_background: isize,
            lpsz_menu_name: *const u16,
            lpsz_class_name: *const u16,
        }

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
        }

        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn GetStockObject(i: i32) -> isize;
        }

        #[link(name = "user32")]
        unsafe extern "system" {
            fn DefWindowProcW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize;
            fn RegisterClassW(lp_wnd_class: *const WndClassW) -> u16;
            fn CreateWindowExW(
                dw_ex_style: u32,
                lp_class_name: *const u16,
                lp_window_name: *const u16,
                dw_style: u32,
                x: i32,
                y: i32,
                n_width: i32,
                n_height: i32,
                h_wnd_parent: isize,
                h_menu: isize,
                h_instance: isize,
                lp_param: *const c_void,
            ) -> isize;
            fn SetLayeredWindowAttributes(
                hwnd: isize,
                cr_key: u32,
                b_alpha: u8,
                dw_flags: u32,
            ) -> i32;
            fn GetSystemMetrics(n_index: i32) -> i32;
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
        }

        // SAFETY: Creates and positions a click-through layered window owned by our process.
        unsafe {
            let mut hwnd = BACKDROP_HWND.load(Ordering::Acquire);

            if alpha == 0 || launcher_hwnd == 0 {
                if hwnd != 0 {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                return;
            }

            if hwnd == 0 {
                let h_instance = GetModuleHandleW(std::ptr::null());
                let class_name: Vec<u16> = "CutyDimBackdropClass"
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();

                let wc = WndClassW {
                    style: 0,
                    lpfn_wnd_proc: DefWindowProcW,
                    cb_cls_extra: 0,
                    cb_wnd_extra: 0,
                    h_instance,
                    h_icon: 0,
                    h_cursor: 0,
                    hbr_background: GetStockObject(BLACK_BRUSH),
                    lpsz_menu_name: std::ptr::null(),
                    lpsz_class_name: class_name.as_ptr(),
                };
                let _ = RegisterClassW(&raw const wc);

                hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                    class_name.as_ptr(),
                    class_name.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    h_instance,
                    std::ptr::null(),
                );
                if hwnd == 0 {
                    return;
                }
                BACKDROP_HWND.store(hwnd, Ordering::Release);
            }

            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);

            let _ = SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
            // Position directly behind `launcher_hwnd` in z-order without stealing focus.
            let _ = SetWindowPos(
                hwnd,
                launcher_hwnd,
                vx,
                vy,
                vw,
                vh,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (launcher_hwnd, alpha);
    }
}

/// Destroys the dimmed backdrop window cleanly on application exit.
pub fn cleanup_backdrop() {
    #[cfg(target_os = "windows")]
    {
        use std::sync::atomic::Ordering;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn DestroyWindow(hwnd: isize) -> i32;
        }

        let hwnd = BACKDROP_HWND.swap(0, Ordering::AcqRel);
        if hwnd != 0 {
            // SAFETY: Destroys our own backdrop HWND on exit.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}
