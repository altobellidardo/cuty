/// Snapshot of live Windows CPU, RAM, and top memory-consuming processes.
#[derive(Debug, Clone, Default)]
pub struct SystemSnapshot {
    pub cpu_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_percent: u32,
    pub top_processes: Vec<ProcessInfo>,
}

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub ram_mb: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CpuSample {
    pub idle: u64,
    pub total: u64,
}

/// Captures current CPU totals (for delta calculation), RAM usage, and top 6 processes by RAM.
pub fn sample_system(prev_cpu: Option<CpuSample>) -> (SystemSnapshot, CpuSample) {
    #[cfg(target_os = "windows")]
    {
        let current_cpu = read_cpu_sample();
        let cpu_percent = match prev_cpu {
            Some(prev) => {
                let d_total = current_cpu.total.saturating_sub(prev.total);
                let d_idle = current_cpu.idle.saturating_sub(prev.idle);
                if d_total > 0 {
                    ((d_total.saturating_sub(d_idle)) as f32 / d_total as f32 * 100.0)
                        .clamp(0.0, 100.0)
                } else {
                    0.0
                }
            }
            None => 0.0,
        };

        let (ram_used_gb, ram_total_gb, ram_percent) = read_memory_status();
        let top_processes = read_top_processes(12);

        (
            SystemSnapshot {
                cpu_percent,
                ram_used_gb,
                ram_total_gb,
                ram_percent,
                top_processes,
            },
            current_cpu,
        )
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = prev_cpu;
        (SystemSnapshot::default(), CpuSample::default())
    }
}

/// Terminates a user-space process by PID cleanly via Win32 `TerminateProcess`.
pub fn kill_process(pid: u32) -> Result<(), String> {
    if pid <= 4 {
        return Err("Refusing to terminate critical system PID".to_owned());
    }

    #[cfg(target_os = "windows")]
    {
        const PROCESS_TERMINATE: u32 = 0x0001;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
            fn TerminateProcess(h_process: isize, u_exit_code: u32) -> i32;
            fn CloseHandle(h_object: isize) -> i32;
        }

        // SAFETY: Standard Win32 process handle open/terminate/close with strict cleanup.
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if handle == 0 {
                return Err(format!("Cannot open PID {pid} (access denied)"));
            }
            let ok = TerminateProcess(handle, 1) != 0;
            let _ = CloseHandle(handle);
            if ok {
                Ok(())
            } else {
                Err(format!("Failed to terminate PID {pid}"))
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        Err("kill_process is only supported on Windows".to_owned())
    }
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct FileTime {
    low: u32,
    high: u32,
}

#[cfg(target_os = "windows")]
impl FileTime {
    fn as_u64(&self) -> u64 {
        (u64::from(self.high) << 32) | u64::from(self.low)
    }
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct MemoryStatusEx {
    dw_length: u32,
    dw_memory_load: u32,
    ull_total_phys: u64,
    ull_avail_phys: u64,
    ull_total_page_file: u64,
    ull_avail_page_file: u64,
    ull_total_virtual: u64,
    ull_avail_virtual: u64,
    ull_avail_extended_virtual: u64,
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct ProcessEntry32W {
    dw_size: u32,
    cnt_usage: u32,
    th32_process_id: u32,
    th32_default_heap_id: usize,
    th32_module_id: u32,
    cnt_threads: u32,
    th32_parent_process_id: u32,
    pc_pri_class_base: i32,
    dw_flags: u32,
    sz_exe_file: [u16; 260],
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
}

#[cfg(target_os = "windows")]
fn read_cpu_sample() -> CpuSample {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemTimes(
            lp_idle_time: *mut FileTime,
            lp_kernel_time: *mut FileTime,
            lp_user_time: *mut FileTime,
        ) -> i32;
    }

    let mut idle = FileTime { low: 0, high: 0 };
    let mut kernel = FileTime { low: 0, high: 0 };
    let mut user = FileTime { low: 0, high: 0 };

    // SAFETY: Stack-allocated FILETIME structs passed to GetSystemTimes.
    unsafe {
        if GetSystemTimes(&raw mut idle, &raw mut kernel, &raw mut user) == 0 {
            return CpuSample::default();
        }
    }

    let idle_v = idle.as_u64();
    let total_v = kernel.as_u64().saturating_add(user.as_u64());
    CpuSample {
        idle: idle_v,
        total: total_v,
    }
}

#[cfg(target_os = "windows")]
fn read_memory_status() -> (f32, f32, u32) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }

    let mut status = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };

    // SAFETY: `dw_length` is set to exact `sizeof(MEMORYSTATUSEX)`.
    unsafe {
        if GlobalMemoryStatusEx(&raw mut status) == 0 {
            return (0.0, 0.0, 0);
        }
    }

    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let total_gb = (status.ull_total_phys as f64 / GB) as f32;
    let used_gb = (status.ull_total_phys.saturating_sub(status.ull_avail_phys) as f64 / GB) as f32;
    (used_gb, total_gb, status.dw_memory_load)
}

#[cfg(target_os = "windows")]
fn read_top_processes(limit: usize) -> Vec<ProcessInfo> {
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const INVALID_HANDLE_VALUE: isize = -1;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> isize;
        fn Process32FirstW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(h_snapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
        fn K32GetProcessMemoryInfo(
            process: isize,
            ppsmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
        fn CloseHandle(h_object: isize) -> i32;
    }

    let mut list: Vec<ProcessInfo> = Vec::with_capacity(limit + 1);
    let mut min_top_ram: u64 = 0;

    // SAFETY: Standard Win32 Toolhelp32 process enumeration with strict handle cleanup.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == 0 || snap == INVALID_HANDLE_VALUE {
            return list;
        }

        let mut entry = std::mem::zeroed::<ProcessEntry32W>();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;

        if Process32FirstW(snap, &raw mut entry) != 0 {
            loop {
                let pid = entry.th32_process_id;
                if pid > 4 {
                    let hproc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if hproc != 0 {
                        let mut pmc = std::mem::zeroed::<ProcessMemoryCounters>();
                        pmc.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
                        if K32GetProcessMemoryInfo(hproc, &raw mut pmc, pmc.cb) != 0 {
                            let ram_mb = (pmc.working_set_size / (1024 * 1024)) as u64;
                            if ram_mb > 0 && (list.len() < limit || ram_mb > min_top_ram) {
                                let name_len = entry
                                    .sz_exe_file
                                    .iter()
                                    .position(|&c| c == 0)
                                    .unwrap_or(entry.sz_exe_file.len());
                                let name = String::from_utf16_lossy(&entry.sz_exe_file[..name_len]);
                                list.push(ProcessInfo { pid, name, ram_mb });
                                if list.len() > limit {
                                    list.sort_unstable_by(|a, b| {
                                        b.ram_mb.cmp(&a.ram_mb).then_with(|| a.name.cmp(&b.name))
                                    });
                                    list.truncate(limit);
                                    min_top_ram = list.last().map_or(0, |p| p.ram_mb);
                                }
                            }
                        }
                        let _ = CloseHandle(hproc);
                    }
                }

                if Process32NextW(snap, &raw mut entry) == 0 {
                    break;
                }
            }
        }

        let _ = CloseHandle(snap);
    }

    list.sort_unstable_by(|a, b| b.ram_mb.cmp(&a.ram_mb).then_with(|| a.name.cmp(&b.name)));
    list.truncate(limit);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_to_kill_system_pids() {
        assert!(kill_process(0).is_err());
        assert!(kill_process(4).is_err());
    }

    #[cfg(all(target_os = "windows", target_pointer_width = "64"))]
    #[test]
    fn win64_sysmon_struct_sizes_match() {
        assert_eq!(std::mem::size_of::<MemoryStatusEx>(), 64);
        assert_eq!(std::mem::size_of::<ProcessMemoryCounters>(), 72);
    }
}
