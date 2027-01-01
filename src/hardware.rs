//! One on-demand sampler for the companion. Samples never enter Library or SQLite.
use super::*;
use std::{
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        Performance::*,
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};
fn cpu() -> Option<(u64, u64)> {
    let mut idle = FILETIME::default();
    let mut kernel = idle;
    let mut user = idle;
    let ticks = |v: FILETIME| (v.dwHighDateTime as u64) << 32 | v.dwLowDateTime as u64;
    (unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0)
        .then(|| (ticks(idle), ticks(kernel) + ticks(user)))
}
fn usage(prev: (u64, u64), current: (u64, u64)) -> Option<u64> {
    let total = current.1.checked_sub(prev.1)?;
    let idle = current.0.checked_sub(prev.0)?;
    if total == 0 || idle > total {
        return None;
    }
    Some(((total - idle) as f64 * 100. / total as f64).round() as u64)
}
struct Gpu {
    query: PDH_HQUERY,
    engine: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
impl Gpu {
    fn new() -> Option<Self> {
        let mut gpu = Self {
            query: null_mut(),
            engine: null_mut(),
            memory: null_mut(),
        };
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut gpu.query) != 0 {
                return None;
            }
            PdhAddEnglishCounterW(
                gpu.query,
                wide(r"\GPU Engine(*)\Utilization Percentage").as_ptr(),
                0,
                &mut gpu.engine,
            );
            PdhAddEnglishCounterW(
                gpu.query,
                wide(r"\GPU Adapter Memory(*)\Dedicated Usage").as_ptr(),
                0,
                &mut gpu.memory,
            );
            PdhCollectQueryData(gpu.query);
        }
        Some(gpu)
    }
    fn values(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
        let mut out = vec![];
        if counter.is_null() {
            return out;
        }
        let (mut size, mut count) = (0u32, 0u32);
        unsafe {
            if PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                null_mut(),
            ) != PDH_MORE_DATA
                || size == 0
                || size > 16_777_216
            {
                return out;
            }
            // Aligned space for the array and the UTF-16 strings following it.
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let first = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, first)
                != 0
                || count as usize * size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() > buf.len() * 8
            {
                return out;
            }
            for item in std::slice::from_raw_parts(first, count as usize) {
                let value = item.FmtValue.Anonymous.doubleValue;
                if item.FmtValue.CStatus > 1 || !value.is_finite() || value < 0. {
                    continue;
                }
                let addr = item.szName as usize;
                let end = buf.as_ptr() as usize + buf.len() * 8;
                if addr < first as usize || addr >= end || addr % 2 != 0 {
                    continue;
                }
                let words = std::slice::from_raw_parts(item.szName, ((end - addr) / 2).min(512));
                if let Some(n) = words.iter().position(|&x| x == 0) {
                    out.push((String::from_utf16_lossy(&words[..n]), value));
                }
            }
        }
        out
    }
    fn sample(&self) -> (Option<u64>, Option<u64>) {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return (None, None);
        }
        let mut engines = HashMap::new();
        for (name, value) in Self::values(self.engine) {
            if let Some((_, engine)) = name.split_once("_luid_") {
                *engines.entry(engine.to_string()).or_insert(0.0) += value
            }
        }
        let busiest = engines
            .into_values()
            .reduce(f64::max)
            .map(|v| v.min(100.).round() as u64);
        let mem = Self::values(self.memory);
        let bytes = (!mem.is_empty()).then(|| mem.iter().map(|(_, v)| v).sum::<f64>() as u64);
        (busiest, bytes)
    }
}
fn read_sample(before: Option<(u64, u64)>, gpu: &Option<Gpu>) -> (Value, Option<(u64, u64)>) {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let ram = unsafe { GlobalMemoryStatusEx(&mut m) } != 0;
    let current = cpu();
    let cpu_load = before.zip(current).and_then(|(a, b)| usage(a, b));
    let (gpu_load, vram) = gpu.as_ref().map(Gpu::sample).unwrap_or_default();
    (
        json!({"cpu":cpu_load,"gpu":gpu_load,"vram":vram,"used":ram.then(||m.ullTotalPhys.saturating_sub(m.ullAvailPhys)),"total":ram.then_some(m.ullTotalPhys),"at":now()}),
        current,
    )
}
pub fn sampler(proxy: Proxy) -> mpsc::SyncSender<()> {
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        while rx.recv().is_ok() {
            let gpu = Gpu::new();
            let mut before = None;
            loop {
                let (data, after) = read_sample(before, &gpu);
                before = after;
                if proxy
                    .send_event(EventMsg::Hardware(data.to_string()))
                    .is_err()
                {
                    return;
                }
                if rx.recv_timeout(Duration::from_secs(5)).is_err() {
                    break;
                }
            }
        }
    });
    tx
}
#[test]
fn cpu_load_includes_idle_in_kernel() {
    assert_eq!(usage((200, 600), (225, 700)), Some(75));
    assert_eq!(usage((0, 1), (0, 1)), None);
    assert_eq!(usage((2, 9), (0, 3)), None);
}
#[test]
fn native_sample() {
    let gpu = Gpu::new();
    let before = cpu();
    thread::sleep(Duration::from_millis(250));
    let (sample, _) = read_sample(before, &gpu);
    assert!(sample["total"].as_u64().unwrap() > 0);
    assert!(sample["cpu"].as_u64().unwrap() <= 100);
    println!(
        "GPU counter available: {}, dedicated memory: {}",
        sample["gpu"].is_number(),
        sample["vram"].is_number()
    );
}
