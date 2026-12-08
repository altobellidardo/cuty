/// Current master audio output state from Windows Core Audio (`IAudioEndpointVolume`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioMuteState {
    pub muted: bool,
    pub volume_percent: u8,
}

/// Reads the current master audio mute state and volume percentage (`0..=100`).
pub fn get_audio_mute_state() -> Option<AudioMuteState> {
    #[cfg(target_os = "windows")]
    {
        query_or_set_master_mute(None)
    }

    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Sets the master audio mute state and returns the updated [`AudioMuteState`].
/// Falls back to `VK_VOLUME_MUTE` if Core Audio COM is unavailable.
pub fn set_audio_mute(muted: bool) -> Option<AudioMuteState> {
    #[cfg(target_os = "windows")]
    {
        if let Some(updated) = query_or_set_master_mute(Some(muted)) {
            return Some(updated);
        }
        toggle_mute();
        query_or_set_master_mute(None)
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = muted;
        None
    }
}

#[cfg(target_os = "windows")]
fn query_or_set_master_mute(target_mute: Option<bool>) -> Option<AudioMuteState> {
    use std::ffi::c_void;

    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_ALL: u32 = 0x17;
    const E_RENDER: u32 = 0;
    const E_CONSOLE: u32 = 0;

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // CLSID_MMDeviceEnumerator = {BCDE0395-E52F-467C-8E3D-C4579291692E}
    static CLSID_MM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xBCDE_0395,
        data2: 0xE52F,
        data3: 0x467C,
        data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
    };

    // IID_IMMDeviceEnumerator = {A95664D2-9614-4F35-A746-DE8DB63617E6}
    static IID_IMM_DEVICE_ENUMERATOR: Guid = Guid {
        data1: 0xA956_64D2,
        data2: 0x9614,
        data3: 0x4F35,
        data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
    };

    // IID_IAudioEndpointVolume = {5CDF2C82-841E-4546-9722-0CF74078229A}
    static IID_IAUDIO_ENDPOINT_VOLUME: Guid = Guid {
        data1: 0x5CDF_2C82,
        data2: 0x841E,
        data3: 0x4546,
        data4: [0x97, 0x22, 0x0C, 0xF7, 0x40, 0x78, 0x22, 0x9A],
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
    }

    // SAFETY: Standard Windows Core Audio COM vtable calls with strict Release/CoUninitialize cleanup.
    unsafe {
        let hr_init = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);

        let mut enum_ptr: *mut c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &raw const CLSID_MM_DEVICE_ENUMERATOR,
            std::ptr::null_mut(),
            CLSCTX_ALL,
            &raw const IID_IMM_DEVICE_ENUMERATOR,
            &raw mut enum_ptr,
        );
        if hr < 0 || enum_ptr.is_null() {
            if hr_init >= 0 {
                CoUninitialize();
            }
            return None;
        }

        let enum_vtbl = (*enum_ptr.cast::<ComObject>()).vtable;
        let release_enum: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(*enum_vtbl.add(2));
        // IMMDeviceEnumerator::GetDefaultAudioEndpoint (slot 4)
        let get_default: unsafe extern "system" fn(
            *mut c_void,
            u32,
            u32,
            *mut *mut c_void,
        ) -> i32 = std::mem::transmute(*enum_vtbl.add(4));

        let mut dev_ptr: *mut c_void = std::ptr::null_mut();
        let mut result = None;

        if get_default(enum_ptr, E_RENDER, E_CONSOLE, &raw mut dev_ptr) >= 0 && !dev_ptr.is_null() {
            let dev_vtbl = (*dev_ptr.cast::<ComObject>()).vtable;
            let release_dev: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*dev_vtbl.add(2));
            // IMMDevice::Activate (slot 3)
            let activate: unsafe extern "system" fn(
                *mut c_void,
                *const Guid,
                u32,
                *mut c_void,
                *mut *mut c_void,
            ) -> i32 = std::mem::transmute(*dev_vtbl.add(3));

            let mut vol_ptr: *mut c_void = std::ptr::null_mut();
            if activate(
                dev_ptr,
                &raw const IID_IAUDIO_ENDPOINT_VOLUME,
                CLSCTX_ALL,
                std::ptr::null_mut(),
                &raw mut vol_ptr,
            ) >= 0
                && !vol_ptr.is_null()
            {
                let vol_vtbl = (*vol_ptr.cast::<ComObject>()).vtable;
                let release_vol: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(*vol_vtbl.add(2));
                // IAudioEndpointVolume::GetMasterVolumeLevelScalar (slot 9)
                let get_scalar: unsafe extern "system" fn(*mut c_void, *mut f32) -> i32 =
                    std::mem::transmute(*vol_vtbl.add(9));
                // IAudioEndpointVolume::SetMute (slot 14)
                let set_mute: unsafe extern "system" fn(*mut c_void, i32, *const Guid) -> i32 =
                    std::mem::transmute(*vol_vtbl.add(14));
                // IAudioEndpointVolume::GetMute (slot 15)
                let get_mute: unsafe extern "system" fn(*mut c_void, *mut i32) -> i32 =
                    std::mem::transmute(*vol_vtbl.add(15));

                if let Some(m) = target_mute {
                    let _ = set_mute(vol_ptr, i32::from(m), std::ptr::null());
                }

                let mut is_muted: i32 = 0;
                if get_mute(vol_ptr, &raw mut is_muted) >= 0 {
                    let mut scalar: f32 = 0.0;
                    let _ = get_scalar(vol_ptr, &raw mut scalar);
                    let pct = (scalar.clamp(0.0, 1.0) * 100.0).round() as u8;
                    result = Some(AudioMuteState {
                        muted: is_muted != 0,
                        volume_percent: pct,
                    });
                }

                release_vol(vol_ptr);
            }

            release_dev(dev_ptr);
        }

        release_enum(enum_ptr);
        if hr_init >= 0 {
            CoUninitialize();
        }
        result
    }
}

/// Toggles system master audio mute/unmute via native Win32 `VK_VOLUME_MUTE`.
pub fn toggle_mute() {
    #[cfg(target_os = "windows")]
    {
        const VK_VOLUME_MUTE: u8 = 0xAD;
        const KEYEVENTF_KEYUP: u32 = 0x0002;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn keybd_event(b_vk: u8, b_scan: u8, dw_flags: u32, dw_extra_info: usize);
        }

        // SAFETY: Standard Win32 media-key synthesis for system mute toggle.
        unsafe {
            keybd_event(VK_VOLUME_MUTE, 0, 0, 0);
            keybd_event(VK_VOLUME_MUTE, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

/// Plays the built-in Windows alarm chime (`%WINDIR%\Media\Alarm01.wav`) asynchronously
/// when a countdown timer completes, falling back to a system beep if the file is missing.
pub fn play_timer_alert() {
    #[cfg(target_os = "windows")]
    {
        use std::path::PathBuf;

        const SND_ASYNC: u32 = 0x0001;
        const SND_NODEFAULT: u32 = 0x0002;
        const SND_LOOP: u32 = 0x0008;
        const SND_FILENAME: u32 = 0x0002_0000;
        const MB_ICONINFORMATION: u32 = 0x0000_0040;

        #[link(name = "winmm")]
        unsafe extern "system" {
            fn PlaySoundW(psz_sound: *const u16, hmod: isize, fdw_sound: u32) -> i32;
        }

        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBeep(u_type: u32) -> i32;
        }

        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_owned());
        let candidates = [
            PathBuf::from(&windir).join("Media").join("Alarm01.wav"),
            PathBuf::from(&windir)
                .join("Media")
                .join("Windows Notify Calendar.wav"),
        ];

        for path in &candidates {
            if path.exists() {
                let wide: Vec<u16> = path
                    .to_string_lossy()
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                // SAFETY: `wide` is NUL-terminated UTF-16; `SND_ASYNC | SND_LOOP` loops until `stop_timer_alert`.
                unsafe {
                    if PlaySoundW(
                        wide.as_ptr(),
                        0,
                        SND_FILENAME | SND_ASYNC | SND_LOOP | SND_NODEFAULT,
                    ) != 0
                    {
                        return;
                    }
                }
            }
        }

        // SAFETY: Standard Win32 fallback chime when media files are unavailable.
        unsafe {
            let _ = MessageBeep(MB_ICONINFORMATION);
        }
    }
}

/// Stops any currently playing asynchronous timer alarm sound.
pub fn stop_timer_alert() {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "winmm")]
        unsafe extern "system" {
            fn PlaySoundW(psz_sound: *const u16, hmod: isize, fdw_sound: u32) -> i32;
        }

        // SAFETY: Passing NULL stops any active asynchronous sound started by this process.
        unsafe {
            let _ = PlaySoundW(std::ptr::null(), 0, 0);
        }
    }
}

/// Current state of the Windows Bluetooth radio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BluetoothState {
    On,
    Off,
    Unavailable,
}

#[cfg(target_os = "windows")]
fn run_bluetooth_radio_script(target_state: Option<bool>) -> Result<BluetoothState, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let action_block = match target_state {
        None => r#"Write-Output $bt.State"#,
        Some(true) => {
            r#"
    $res = Await ($bt.SetStateAsync([Windows.Devices.Radios.RadioState]::On)) ([Windows.Devices.Radios.RadioAccessStatus])
    if ($res -ne 'Allowed') { Write-Output "DENIED"; exit 0 }
    Write-Output "On"
"#
        }
        Some(false) => {
            r#"
    $res = Await ($bt.SetStateAsync([Windows.Devices.Radios.RadioState]::Off)) ([Windows.Devices.Radios.RadioAccessStatus])
    if ($res -ne 'Allowed') { Write-Output "DENIED"; exit 0 }
    Write-Output "Off"
"#
        }
    };

    let script = format!(
        r#"
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
function Await($WinRtTask, $ResultType) {{
    $netTask = $asTask.MakeGenericMethod($ResultType).Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
}}
[Windows.Devices.Radios.Radio,Windows.System.Devices,ContentType=WindowsRuntime] | Out-Null
[Windows.Devices.Radios.RadioAccessStatus,Windows.System.Devices,ContentType=WindowsRuntime] | Out-Null
[Windows.Devices.Radios.RadioState,Windows.System.Devices,ContentType=WindowsRuntime] | Out-Null
Await ([Windows.Devices.Radios.Radio]::RequestAccessAsync()) ([Windows.Devices.Radios.RadioAccessStatus]) | Out-Null
$radios = Await ([Windows.Devices.Radios.Radio]::GetRadiosAsync()) ([System.Collections.Generic.IReadOnlyList[Windows.Devices.Radios.Radio]])
$bt = $radios | Where-Object {{ $_.Kind -eq 'Bluetooth' }} | Select-Object -First 1
if (-not $bt) {{
    Write-Output "Unavailable"
}} else {{
    {action_block}
}}
"#
    );

    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to query Bluetooth radio: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let token = stdout
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");

    match token {
        "On" => Ok(BluetoothState::On),
        "Off" => Ok(BluetoothState::Off),
        "Unavailable" => Ok(BluetoothState::Unavailable),
        "DENIED" => Err("Windows denied access to change Bluetooth state".to_owned()),
        other => Err(if other.is_empty() {
            "Could not read Bluetooth radio state".to_owned()
        } else {
            format!("Unexpected Bluetooth radio state: {other}")
        }),
    }
}

/// Queries the current Windows Bluetooth radio state (`On`, `Off`, or `Unavailable`).
pub fn get_bluetooth_state() -> Result<BluetoothState, String> {
    #[cfg(target_os = "windows")]
    {
        run_bluetooth_radio_script(None)
    }

    #[cfg(not(target_os = "windows"))]
    {
        Ok(BluetoothState::Unavailable)
    }
}

/// Sets the Windows Bluetooth radio explicitly on or off and returns the confirmed state.
pub fn set_bluetooth_state(turn_on: bool) -> Result<BluetoothState, String> {
    #[cfg(target_os = "windows")]
    {
        run_bluetooth_radio_script(Some(turn_on))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = turn_on;
        Ok(BluetoothState::Unavailable)
    }
}

