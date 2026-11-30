/// Opens the native Windows folder picker dialog (`IFileOpenDialog` with `FOS_PICKFOLDERS`)
/// on a dedicated STA COM thread, returning the selected filesystem path or `None` if cancelled.
pub fn pick_folder_blocking() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        std::thread::spawn(pick_folder_sta).join().ok().flatten()
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

#[cfg(target_os = "windows")]
fn pick_folder_sta() -> Option<String> {
    use std::ffi::c_void;

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const FOS_PICKFOLDERS: u32 = 0x0000_0020;
    const FOS_FORCEFILESYSTEM: u32 = 0x0000_0040;
    const FOS_PATHMUSTEXIST: u32 = 0x0000_0800;
    const SIGDN_FILESYSPATH: u32 = 0x8005_8000;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // CLSID_FileOpenDialog = {DC1C5A9C-E88A-4DDE-A5A1-60F82A20AEF7}
    static CLSID_FILE_OPEN_DIALOG: Guid = Guid {
        data1: 0xDC1C_5A9C,
        data2: 0xE88A,
        data3: 0x4DDE,
        data4: [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7],
    };

    // IID_IFileOpenDialog = {D57C7288-D4AD-4768-BE02-9D969532D960}
    static IID_IFILE_OPEN_DIALOG: Guid = Guid {
        data1: 0xD57C_7288,
        data2: 0xD4AD,
        data3: 0x4768,
        data4: [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60],
    };

    #[repr(C)]
    struct ComObject {
        vtable: *const *const c_void,
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
        fn CoTaskMemFree(pv: *mut c_void);
    }

    // SAFETY: Dedicated STA thread; COM vtable slots match Windows SDK ShObjIdl_core.h.
    unsafe {
        let hr_init = CoInitializeEx(
            std::ptr::null_mut(),
            COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
        );

        let mut dialog_ptr: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &raw const CLSID_FILE_OPEN_DIALOG,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &raw const IID_IFILE_OPEN_DIALOG,
            &raw mut dialog_ptr,
        );
        if hr < 0 || dialog_ptr.is_null() {
            if hr_init >= 0 {
                CoUninitialize();
            }
            return None;
        }

        let dialog = dialog_ptr.cast::<ComObject>();
        let vtbl = (*dialog).vtable;

        // IUnknown::Release (slot 2)
        let release_dialog: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(*vtbl.add(2));
        // IModalWindow::Show (slot 3)
        let show: unsafe extern "system" fn(*mut c_void, isize) -> i32 =
            std::mem::transmute(*vtbl.add(3));
        // IFileDialog::SetOptions (slot 9) & GetOptions (slot 10)
        let set_options: unsafe extern "system" fn(*mut c_void, u32) -> i32 =
            std::mem::transmute(*vtbl.add(9));
        let get_options: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
            std::mem::transmute(*vtbl.add(10));
        // IFileDialog::SetTitle (slot 17)
        let set_title: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
            std::mem::transmute(*vtbl.add(17));
        // IFileDialog::GetResult (slot 20)
        let get_result: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            std::mem::transmute(*vtbl.add(20));

        let mut options: u32 = 0;
        if get_options(dialog_ptr, &raw mut options) >= 0 {
            let _ = set_options(
                dialog_ptr,
                options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST,
            );
        }

        let title: Vec<u16> = "Select Folder for Quicklink"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let _ = set_title(dialog_ptr, title.as_ptr());

        let mut selected: Option<String> = None;
        if show(dialog_ptr, 0) >= 0 {
            let mut item_ptr: *mut c_void = std::ptr::null_mut();
            if get_result(dialog_ptr, &raw mut item_ptr) >= 0 && !item_ptr.is_null() {
                let item = item_ptr.cast::<ComObject>();
                let item_vtbl = (*item).vtable;
                let release_item: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*item_vtbl.add(2));
                // IShellItem::GetDisplayName (slot 5)
                let get_display_name: unsafe extern "system" fn(
                    *mut c_void,
                    u32,
                    *mut *mut u16,
                ) -> i32 = std::mem::transmute(*item_vtbl.add(5));

                let mut name_ptr: *mut u16 = std::ptr::null_mut();
                if get_display_name(item_ptr, SIGDN_FILESYSPATH, &raw mut name_ptr) >= 0
                    && !name_ptr.is_null()
                {
                    let mut len = 0usize;
                    while *name_ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(name_ptr, len);
                    selected = Some(String::from_utf16_lossy(slice));
                    CoTaskMemFree(name_ptr.cast::<c_void>());
                }
                release_item(item_ptr);
            }
        }

        release_dialog(dialog_ptr);
        if hr_init >= 0 {
            CoUninitialize();
        }
        selected
    }
}
