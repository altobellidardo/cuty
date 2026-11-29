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

