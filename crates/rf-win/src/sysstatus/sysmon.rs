//! System resource usage for the dock's right island: CPU %, RAM % (used / total GB), and GPU % (with VRAM and temperature when an
//! NVIDIA GPU with `nvml.dll` is present, falling back to Windows PDH `\GPU Engine(*engtype_3D)\Utilization Percentage` for AMD /
//! Intel GPUs).
//!
//! No thread of its own: the caller holds a [`Sampler`] on a worker thread and calls [`Sampler::sample`] every ~1.5 s while the dock
//! is visible on screen. Every call is a few microseconds and never touches the UI thread.

use std::ffi::{CStr, c_char, c_void};
use std::sync::{Mutex, OnceLock};

/// A point-in-time snapshot of system resource usage.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// Overall CPU utilization (0..=100).
    pub cpu_pct: u8,
    /// Logical CPU core count.
    pub cpu_cores: usize,
    /// Physical memory utilization (0..=100).
    pub ram_pct: u8,
    /// Physical memory used, in GiB.
    pub ram_used_gb: f32,
    /// Total installed physical memory, in GiB.
    pub ram_total_gb: f32,
    /// Primary GPU compute/3D utilization (0..=100), if available.
    pub gpu_pct: Option<u8>,
    /// Primary GPU temperature in °C (NVIDIA NVML), if available.
    pub gpu_temp_c: Option<u32>,
    /// Primary GPU VRAM used in GiB (NVIDIA NVML), if available.
    pub gpu_vram_used_gb: Option<f32>,
    /// Primary GPU total VRAM in GiB (NVIDIA NVML), if available.
    pub gpu_vram_total_gb: Option<f32>,
    /// Primary GPU display name (NVIDIA NVML), if available.
    pub gpu_name: Option<String>,
}

impl Snapshot {
    /// Single-line summary suitable for a dock hover tooltip.
    pub fn tooltip(&self) -> String {
        let mut parts = Vec::with_capacity(3);
        parts.push(format!("CPU {}% ({} cores)", self.cpu_pct, self.cpu_cores));
        if let Some(gpu) = self.gpu_pct {
            let mut detail = Vec::new();
            if let Some(t) = self.gpu_temp_c {
                detail.push(format!("{t}°C"));
            }
            if let (Some(u), Some(tot)) = (self.gpu_vram_used_gb, self.gpu_vram_total_gb) {
                detail.push(format!("{u:.1}/{tot:.1} GB"));
            }
            if detail.is_empty() {
                parts.push(format!("GPU {gpu}%"));
            } else {
                parts.push(format!("GPU {gpu}% ({})", detail.join(", ")));
            }
        }
        parts.push(format!("RAM {}% ({:.1}/{:.1} GB)", self.ram_pct, self.ram_used_gb, self.ram_total_gb));
        parts.join("  •  ")
    }
}

/// Pure CPU utilization calculation from two consecutive `(idle, kernel, user)` 100-ns counters.
/// On Windows, `kernel` includes `idle`, so total time is `d_kernel + d_user` and busy time is `total - d_idle`.
pub fn cpu_percent_from_deltas(prev: (u64, u64, u64), now: (u64, u64, u64)) -> u8 {
    let d_idle = now.0.saturating_sub(prev.0);
    let d_kernel = now.1.saturating_sub(prev.1);
    let d_user = now.2.saturating_sub(prev.2);
    let total = d_kernel.saturating_add(d_user);
    if total == 0 {
        return 0;
    }
    let busy = total.saturating_sub(d_idle);
    ((busy.saturating_mul(100) + total / 2) / total).min(100) as u8
}

/// Stateful sampler that tracks the previous CPU counters and reuses GPU handles across polls.
pub struct Sampler {
    prev_cpu: Option<(u64, u64, u64)>,
    cores: usize,
    #[cfg(windows)]
    pdh: Option<PdhGpu>,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Self {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        #[cfg(windows)]
        let prev_cpu = read_cpu_times();
        #[cfg(not(windows))]
        let prev_cpu = None;
        #[cfg(windows)]
        let pdh = if nvml().is_none() { PdhGpu::open() } else { None };
        Self {
            prev_cpu,
            cores,
            #[cfg(windows)]
            pdh,
        }
    }

    /// Reads the latest CPU, RAM, and GPU usage.
    pub fn sample(&mut self) -> Snapshot {
        #[cfg(windows)]
        {
            let cpu_pct = match (self.prev_cpu, read_cpu_times()) {
                (Some(prev), Some(now)) => {
                    self.prev_cpu = Some(now);
                    cpu_percent_from_deltas(prev, now)
                }
                (None, Some(now)) => {
                    self.prev_cpu = Some(now);
                    0
                }
                _ => 0,
            };

            let (ram_pct, ram_used_gb, ram_total_gb) = read_ram();

            let (gpu_pct, gpu_temp_c, gpu_vram_used_gb, gpu_vram_total_gb, gpu_name) = if let Some(n) = nvml() {
                n.read()
            } else if let Some(pdh) = self.pdh.as_mut() {
                (pdh.read(), None, None, None, None)
            } else {
                (None, None, None, None, None)
            };

            Snapshot {
                cpu_pct,
                cpu_cores: self.cores,
                ram_pct,
                ram_used_gb,
                ram_total_gb,
                gpu_pct,
                gpu_temp_c,
                gpu_vram_used_gb,
                gpu_vram_total_gb,
                gpu_name,
            }
        }
        #[cfg(not(windows))]
        {
            Snapshot {
                cpu_pct: 0,
                cpu_cores: self.cores,
                ram_pct: 0,
                ram_used_gb: 0.0,
                ram_total_gb: 0.0,
                gpu_pct: None,
                gpu_temp_c: None,
                gpu_vram_used_gb: None,
                gpu_vram_total_gb: None,
                gpu_name: None,
            }
        }
    }
}

#[cfg(windows)]
fn filetime_u64(ft: windows::Win32::Foundation::FILETIME) -> u64 {
    (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
}

#[cfg(windows)]
fn read_cpu_times() -> Option<(u64, u64, u64)> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetSystemTimes;
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    Some((filetime_u64(idle), filetime_u64(kernel), filetime_u64(user)))
}

#[cfg(windows)]
fn read_ram() -> (u8, f32, f32) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut ms = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut ms) }.is_err() {
        return (0, 0.0, 0.0);
    }
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let total = ms.ullTotalPhys as f64 / GIB;
    let used = ms.ullTotalPhys.saturating_sub(ms.ullAvailPhys) as f64 / GIB;
    let pct = ms.dwMemoryLoad.min(100) as u8;
    (pct, used as f32, total as f32)
}

// ---------------------------------------------------------------- NVIDIA NVML (dynamic, zero link dependency)

#[cfg(windows)]
#[repr(C)]
struct NvmlUtilization {
    gpu: u32,
    memory: u32,
}

#[cfg(windows)]
#[repr(C)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

#[cfg(windows)]
type NvmlInitFn = unsafe extern "C" fn() -> i32;
#[cfg(windows)]
type NvmlGetHandleFn = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
#[cfg(windows)]
type NvmlGetNameFn = unsafe extern "C" fn(*mut c_void, *mut c_char, u32) -> i32;
#[cfg(windows)]
type NvmlGetUtilFn = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> i32;
#[cfg(windows)]
type NvmlGetMemFn = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> i32;
#[cfg(windows)]
type NvmlGetTempFn = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;

#[cfg(windows)]
struct Nvml {
    device: *mut c_void,
    name: Option<String>,
    get_util: NvmlGetUtilFn,
    get_mem: Option<NvmlGetMemFn>,
    get_temp: Option<NvmlGetTempFn>,
}

// NVML handles and function pointers are safe to invoke sequentially behind our Mutex.
#[cfg(windows)]
unsafe impl Send for Nvml {}
#[cfg(windows)]
unsafe impl Sync for Nvml {}

#[cfg(windows)]
impl Nvml {
    fn load() -> Option<Self> {
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        use windows::core::{PCSTR, w};

        let module = unsafe { LoadLibraryW(w!("nvml.dll")) }
            .or_else(|_| unsafe { LoadLibraryW(w!(r"C:\Windows\System32\nvml.dll")) })
            .ok()?;

        unsafe {
            let init: NvmlInitFn = std::mem::transmute(GetProcAddress(module, PCSTR(c"nvmlInit_v2".as_ptr().cast()))?);
            if init() != 0 {
                return None;
            }
            let get_handle: NvmlGetHandleFn = std::mem::transmute(GetProcAddress(module, PCSTR(c"nvmlDeviceGetHandleByIndex_v2".as_ptr().cast()))?);
            let mut device: *mut c_void = std::ptr::null_mut();
            if get_handle(0, &mut device) != 0 || device.is_null() {
                return None;
            }
            let get_util: NvmlGetUtilFn = std::mem::transmute(GetProcAddress(module, PCSTR(c"nvmlDeviceGetUtilizationRates".as_ptr().cast()))?);
            let get_mem: Option<NvmlGetMemFn> = GetProcAddress(module, PCSTR(c"nvmlDeviceGetMemoryInfo".as_ptr().cast())).map(|f| std::mem::transmute(f));
            let get_temp: Option<NvmlGetTempFn> = GetProcAddress(module, PCSTR(c"nvmlDeviceGetTemperature".as_ptr().cast())).map(|f| std::mem::transmute(f));

            let name = GetProcAddress(module, PCSTR(c"nvmlDeviceGetName".as_ptr().cast())).and_then(|f| {
                let get_name: NvmlGetNameFn = std::mem::transmute(f);
                let mut buf = [0 as c_char; 96];
                if get_name(device, buf.as_mut_ptr(), buf.len() as u32) == 0 {
                    let s = CStr::from_ptr(buf.as_ptr()).to_string_lossy().trim().to_string();
                    (!s.is_empty()).then_some(s)
                } else {
                    None
                }
            });

            Some(Self { device, name, get_util, get_mem, get_temp })
        }
    }

    fn read(&self) -> (Option<u8>, Option<u32>, Option<f32>, Option<f32>, Option<String>) {
        let mut util = NvmlUtilization { gpu: 0, memory: 0 };
        let gpu_pct = if unsafe { (self.get_util)(self.device, &mut util) } == 0 {
            Some(util.gpu.min(100) as u8)
        } else {
            None
        };
        let (vram_used, vram_total) = if let Some(f) = self.get_mem {
            let mut mem = NvmlMemory { total: 0, free: 0, used: 0 };
            if unsafe { f(self.device, &mut mem) } == 0 && mem.total > 0 {
                const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
                (Some((mem.used as f64 / GIB) as f32), Some((mem.total as f64 / GIB) as f32))
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
        let temp_c = self.get_temp.and_then(|f| {
            let mut t = 0u32;
            (unsafe { f(self.device, 0, &mut t) } == 0).then_some(t)
        });
        (gpu_pct, temp_c, vram_used, vram_total, self.name.clone())
    }
}

#[cfg(windows)]
struct NvmlGuard(Mutex<Nvml>);

#[cfg(windows)]
impl NvmlGuard {
    fn read(&self) -> (Option<u8>, Option<u32>, Option<f32>, Option<f32>, Option<String>) {
        self.0.lock().map(|g| g.read()).unwrap_or((None, None, None, None, None))
    }
}

#[cfg(windows)]
fn nvml() -> Option<&'static NvmlGuard> {
    static NVML: OnceLock<Option<NvmlGuard>> = OnceLock::new();
    NVML.get_or_init(|| Nvml::load().map(|n| NvmlGuard(Mutex::new(n)))).as_ref()
}

// ---------------------------------------------------------------- Windows PDH GPU fallback (AMD / Intel / generic)

#[cfg(windows)]
struct PdhGpu {
    query: windows::Win32::System::Performance::PDH_HQUERY,
    counter: windows::Win32::System::Performance::PDH_HCOUNTER,
}

#[cfg(windows)]
unsafe impl Send for PdhGpu {}

#[cfg(windows)]
impl PdhGpu {
    fn open() -> Option<Self> {
        use windows::Win32::System::Performance::{PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhOpenQueryW};
        use windows::core::w;
        let mut query = Default::default();
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != 0 {
            return None;
        }
        let mut counter = Default::default();
        if unsafe { PdhAddEnglishCounterW(query, w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage"), 0, &mut counter) } != 0 {
            let _ = unsafe { PdhCloseQuery(query) };
            return None;
        }
        let _ = unsafe { PdhCollectQueryData(query) };
        Some(Self { query, counter })
    }

    fn read(&mut self) -> Option<u8> {
        use windows::Win32::System::Performance::{PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PdhCollectQueryData, PdhGetFormattedCounterArrayW};
        const PDH_MORE_DATA: u32 = 0x8000_07D2;
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let (mut buf_size, mut count) = (0u32, 0u32);
        let status = unsafe { PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut buf_size, &mut count, None) };
        if status != PDH_MORE_DATA || buf_size == 0 || count == 0 {
            return Some(0);
        }
        let mut raw = vec![0u8; buf_size as usize];
        let items_ptr = raw.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if unsafe { PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut buf_size, &mut count, Some(items_ptr)) } != 0 {
            return None;
        }
        let items = unsafe { std::slice::from_raw_parts(items_ptr, count as usize) };
        let mut sum = 0.0f64;
        for item in items {
            if item.FmtValue.CStatus == 0 {
                let v = unsafe { item.FmtValue.Anonymous.doubleValue };
                if v.is_finite() && v > 0.0 {
                    sum += v;
                }
            }
        }
        Some(sum.round().clamp(0.0, 100.0) as u8)
    }
}

#[cfg(windows)]
impl Drop for PdhGpu {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::System::Performance::PdhCloseQuery(self.query) };
    }
}

#[cfg(test)]
mod tests {
    use super::{Snapshot, cpu_percent_from_deltas};

    #[test]
    fn cpu_percent_handles_idle_full_and_half_load() {
        // kernel includes idle: 100% idle -> d_idle == d_kernel, d_user == 0 -> 0%
        assert_eq!(cpu_percent_from_deltas((100, 100, 0), (200, 200, 0)), 0);
        // 50% busy: d_idle=50, d_kernel=60, d_user=40 -> total=100, busy=50 -> 50%
        assert_eq!(cpu_percent_from_deltas((0, 0, 0), (50, 60, 40)), 50);
        // 100% busy: d_idle=0, d_kernel=20, d_user=80 -> 100%
        assert_eq!(cpu_percent_from_deltas((10, 20, 30), (10, 40, 110)), 100);
        // zero delta -> 0% without panic
        assert_eq!(cpu_percent_from_deltas((10, 20, 30), (10, 20, 30)), 0);
    }

    #[test]
    fn tooltip_formats_all_metrics() {
        let snap = Snapshot {
            cpu_pct: 18,
            cpu_cores: 12,
            ram_pct: 54,
            ram_used_gb: 17.3,
            ram_total_gb: 32.0,
            gpu_pct: Some(32),
            gpu_temp_c: Some(46),
            gpu_vram_used_gb: Some(3.1),
            gpu_vram_total_gb: Some(12.0),
            gpu_name: Some("NVIDIA GeForce RTX 3060".into()),
        };
        let tip = snap.tooltip();
        assert!(tip.contains("CPU 18%"));
        assert!(tip.contains("GPU 32%"));
        assert!(tip.contains("46°C"));
        assert!(tip.contains("RAM 54%"));
    }
}
