//! How warm and busy the computer is: performance counters, the graphics
//! kernel, and LibreHardwareMonitor for the processor's temperature.

use std::collections::HashMap;
use std::mem;
use std::net::{Ipv4Addr, SocketAddr};
use std::ptr;
use std::time::{Duration, Instant};

use windows_sys::Wdk::Graphics::Direct3D::{
    D3DKMT_ADAPTER_PERFDATA, D3DKMT_ADAPTERINFO, D3DKMT_CLOSEADAPTER, D3DKMT_ENUMADAPTERS2,
    D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo,
    KMTQAITYPE_ADAPTERPERFDATA,
};
use windows_sys::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
    PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows_sys::core::w;

use crate::platform::hardware_monitor::{self, Temperatures};
use crate::platform::{Chip, Vitals};

pub const CPU_TEMPERATURE_HELP: &str = "Windows does not tell this processor's temperature. \
    Start LibreHardwareMonitor as administrator and choose Options > Remote Web Server > Run.";

/// Where LibreHardwareMonitor answers unless told otherwise.
const MONITOR: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST), 8085);
/// How long to leave it alone after it did not answer.
const MONITOR_RETRY: Duration = Duration::from_secs(10);
const KELVIN: f64 = 273.15;

pub struct Sensors {
    counters: Option<Counters>,
    monitor_failed: Option<Instant>,
}

impl Sensors {
    pub fn new() -> Self {
        Self {
            counters: Counters::open(),
            monitor_failed: None,
        }
    }

    pub fn read(&mut self) -> Vitals {
        let monitor = self.monitor();
        let (cpu_load, gpu_load, zone) = match &self.counters {
            Some(counters) => counters.read(),
            None => (None, None, None),
        };
        Vitals {
            cpu: Chip {
                temperature: monitor.cpu.or(zone),
                load: cpu_load,
            },
            gpu: Chip {
                temperature: gpu_temperature().or(monitor.gpu),
                load: gpu_load,
            },
        }
    }

    fn monitor(&mut self) -> Temperatures {
        if self
            .monitor_failed
            .is_some_and(|at| at.elapsed() < MONITOR_RETRY)
        {
            return Temperatures::default();
        }
        let read = hardware_monitor::read(MONITOR);
        self.monitor_failed = read.is_none().then(Instant::now);
        read.unwrap_or_default()
    }
}

/// Windows performance counters.
struct Counters {
    query: PDH_HQUERY,
    cpu: PDH_HCOUNTER,
    gpu: PDH_HCOUNTER,
    zones: PDH_HCOUNTER,
}

// SAFETY: only the handles keep this from being `Send` by itself. They belong to
// this value alone, and PDH does not tie them to a thread.
unsafe impl Send for Counters {}

impl Counters {
    fn open() -> Option<Self> {
        // SAFETY: the paths are constant strings, and the handles are written
        // before they are used. A counter that does not exist stays null.
        unsafe {
            let mut query = ptr::null_mut();
            if PdhOpenQueryW(ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            let add = |path| {
                let mut counter = ptr::null_mut();
                PdhAddEnglishCounterW(query, path, 0, &mut counter);
                counter
            };
            let this = Self {
                query,
                cpu: add(w!("\\Processor(_Total)\\% Processor Time")),
                gpu: add(w!("\\GPU Engine(*)\\Utilization Percentage")),
                zones: add(w!("\\Thermal Zone Information(*)\\Temperature")),
            };
            // Loads are measured between two looks: this is the first.
            PdhCollectQueryData(query);
            Some(this)
        }
    }

    /// The processor's load, the graphics card's, and the warmest thermal zone.
    fn read(&self) -> (Option<f32>, Option<f32>, Option<f32>) {
        // SAFETY: the query is open for as long as `self` lives.
        unsafe { PdhCollectQueryData(self.query) };
        let cpu = values(self.cpu).first().map(|(_, load)| *load as f32);
        let zone = values(self.zones).iter().map(|(_, k)| *k).reduce(f64::max);
        // A zone nobody measures reads absolute zero.
        let zone = zone.map(|k| (k - KELVIN) as f32).filter(|&t| t > 0.0);
        (cpu, busiest(&values(self.gpu)), zone)
    }
}

impl Drop for Counters {
    fn drop(&mut self) {
        // SAFETY: closes the query opened above, and its counters with it.
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// Each instance of a counter with its value; empty for a null counter.
fn values(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
    if counter.is_null() {
        return Vec::new();
    }
    let (mut bytes, mut count) = (0, 0);
    // SAFETY: the first call only asks for the size. The buffer is made of items,
    // so it is aligned for them, and is at least `bytes` long; the names point
    // into it and are read while it is alive.
    unsafe {
        let mut get = |items| {
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, items)
        };
        if get(ptr::null_mut()) != PDH_MORE_DATA {
            return Vec::new();
        }
        let size = mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        let mut items =
            vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); (bytes as usize).div_ceil(size)];
        if PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut bytes,
            &mut count,
            items.as_mut_ptr(),
        ) != 0
        {
            return Vec::new();
        }
        items[..count as usize]
            .iter()
            .filter(|item| {
                [PDH_CSTATUS_VALID_DATA, PDH_CSTATUS_NEW_DATA].contains(&item.FmtValue.CStatus)
            })
            .map(|item| (text(item.szName), item.FmtValue.Anonymous.doubleValue))
            .collect()
    }
}

/// # Safety
/// `text` points at a string that ends with a zero.
unsafe fn text(text: *const u16) -> String {
    // SAFETY: as promised by the caller, every unit up to the zero can be read.
    unsafe {
        let length = (0..).take_while(|&i| *text.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
    }
}

/// The load of the busiest part of the graphics cards, as in Task Manager. The
/// counter has one instance for each program and part, such as
/// `pid_4_luid_0x0_0x1_phys_0_eng_3_engtype_3D`.
fn busiest(engines: &[(String, f64)]) -> Option<f32> {
    let mut loads: HashMap<&str, f64> = HashMap::new();
    for (name, load) in engines {
        let part = name.find("luid").map_or(&name[..], |at| &name[at..]);
        *loads.entry(part).or_default() += load;
    }
    let load = loads.into_values().reduce(f64::max)?;
    Some(load.clamp(0.0, 100.0) as f32)
}

/// The warmest graphics card, from the place Task Manager reads it.
fn gpu_temperature() -> Option<f32> {
    // SAFETY: the first call only asks how many adapters there are; the second
    // gets a buffer for that many. Each query points at a structure of the size it
    // states, and every adapter handle is closed once.
    unsafe {
        let mut list = D3DKMT_ENUMADAPTERS2::default();
        if D3DKMTEnumAdapters2(&mut list) != 0 {
            return None;
        }
        let mut adapters = vec![D3DKMT_ADAPTERINFO::default(); list.NumAdapters as usize];
        list.pAdapters = adapters.as_mut_ptr();
        if D3DKMTEnumAdapters2(&mut list) != 0 {
            return None;
        }
        adapters.truncate(list.NumAdapters as usize);
        let temperature = |adapter: &D3DKMT_ADAPTERINFO| {
            let mut data = D3DKMT_ADAPTER_PERFDATA::default();
            let mut query = D3DKMT_QUERYADAPTERINFO {
                hAdapter: adapter.hAdapter,
                Type: KMTQAITYPE_ADAPTERPERFDATA,
                pPrivateDriverData: (&raw mut data).cast(),
                PrivateDriverDataSize: mem::size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
            };
            let known = D3DKMTQueryAdapterInfo(&mut query) == 0;
            D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
                hAdapter: adapter.hAdapter,
            });
            // In tenths of a degree; virtual adapters say 0.
            (known && data.Temperature > 0).then(|| data.Temperature as f32 / 10.0)
        };
        adapters.iter().filter_map(temperature).reduce(f32::max)
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    /// Only asks Windows, and not LibreHardwareMonitor, which would take the network.
    #[test]
    fn reads_loads_and_temperatures() {
        let counters = Counters::open().unwrap();
        thread::sleep(Duration::from_millis(300));
        let (cpu, gpu, zone) = counters.read();
        println!("loads: processor {cpu:?}, graphics card {gpu:?}");
        println!(
            "degrees: zone {zone:?}, graphics card {:?}",
            gpu_temperature()
        );
        let is_percent = |load: f32| (0.0..=100.0).contains(&load);
        assert!(cpu.is_some_and(is_percent));
        assert!(gpu.is_none_or(is_percent));
        for degrees in [zone, gpu_temperature()].into_iter().flatten() {
            assert!((1.0..150.0).contains(&degrees), "{degrees}");
        }
    }

    #[test]
    fn adds_up_programs_and_takes_the_busiest_part() {
        let engine = |name: &str, load| (name.to_owned(), load);
        let engines = [
            engine("pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 20.0),
            engine("pid_2_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 15.0),
            engine("pid_2_luid_0x0_0x1_phys_0_eng_5_engtype_Copy", 30.0),
        ];
        assert_eq!(busiest(&engines), Some(35.0));
        assert_eq!(busiest(&[]), None);
    }
}
