use crate::wide;
use std::{
    collections::BTreeMap,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows::{
    core::{BSTR, HSTRING, VARIANT},
    Win32::System::{Com::*, Wmi::*},
};
use windows_sys::Win32::{
    Devices::DeviceAndDriverInstallation::*,
    System::{Performance::*, Power::*, SystemInformation::GetLocalTime},
};
pub type Metric = Option<f64>;
type Values = BTreeMap<String, f64>;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    Battery,
    Charging,
    Ac,
    #[default]
    Unknown,
}
#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub struct Drive {
    pub index: u32,
    pub letter: String,
    pub name: String,
    pub active: Metric,
    pub read: Metric,
    pub write: Metric,
    pub port: Option<u32>,
    pub state: Option<u8>,
}
#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub struct Sample {
    #[serde(default)]
    pub restart: bool,
    // The interval ending here, separate from the instantaneous sensor readings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep: Option<crate::sleep::Estimate>,
    pub at: f64,
    pub stamp: String,
    pub mode: Mode,
    pub percent: Metric,
    pub remaining: Metric,
    pub capacity: Metric,
    pub discharge: Metric,
    pub charge: Metric,
    pub apu: Metric,
    pub cores: Metric,
    pub cpu: Metric,
    pub gpu: Metric,
    pub gpu_w: Metric,
    pub cycles: Option<u32>,
    pub design: Metric,
    pub disks: Vec<Drive>,
    #[serde(skip)]
    pub apps: Option<crate::activity::Batch>,
}
pub fn hz() -> f64 {
    static FREQ: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *FREQ.get_or_init(|| unsafe {
        let mut n = 0;
        QueryPerformanceFrequency(&mut n);
        n as f64
    })
}
pub fn now() -> f64 {
    let hz = hz();
    unsafe {
        let mut n = 0;
        QueryPerformanceCounter(&mut n);
        n as f64 / hz
    }
}
pub fn timestamp() -> String {
    let t = unsafe {
        let mut t = zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

fn watts(mw: f64) -> Metric {
    (mw > 0. && mw < 500000.).then_some(mw / 1000.)
}
fn percentage(n: f64) -> f64 {
    n.clamp(0., 100.)
}
fn battery(s: &mut Sample, b: SYSTEM_BATTERY_STATE) {
    if b.BatteryPresent == 0 {
        if b.AcOnLine != 0 {
            s.mode = Mode::Ac;
        }
        return;
    }
    let rate = if b.Rate == u32::MAX {
        None
    } else {
        watts((b.Rate as i32).unsigned_abs() as f64)
    };
    s.mode = if b.AcOnLine == 0 && b.Discharging != 0 {
        s.discharge = rate;
        Mode::Battery
    } else if b.Charging != 0 {
        s.charge = rate;
        Mode::Charging
    } else if b.AcOnLine != 0 {
        Mode::Ac
    } else {
        Mode::Unknown
    };
    if b.MaxCapacity > 0 && b.MaxCapacity < 500000 && b.RemainingCapacity <= b.MaxCapacity {
        s.capacity = Some(b.MaxCapacity as f64 / 1000.);
        s.remaining = Some(b.RemainingCapacity as f64 / 1000.);
        s.percent = Some(100. * b.RemainingCapacity as f64 / b.MaxCapacity as f64);
    }
}

struct Device {
    model: String,
    pnp: Vec<u16>,
    port: Option<u32>,
}
impl Device {
    fn state(&self) -> Option<u8> {
        self.port?;
        let (mut node, mut typ, mut size) = (0, 0, 64);
        let mut data = [0u32; 16];
        unsafe {
            if CM_Locate_DevNodeW(&mut node, self.pnp.as_ptr(), 0) != 0
                || CM_Get_DevNode_Registry_PropertyW(
                    node,
                    31,
                    &mut typ,
                    data.as_mut_ptr().cast(),
                    &mut size,
                    0,
                ) != 0
                || typ != 3
                || size < 8
                || data[0] > size
                || !(1..=4).contains(&data[1])
            {
                return None;
            }
        }
        Some((data[1] - 1) as u8)
    }
}
fn query(
    ns: &str,
    sql: &str,
    mut visit: impl FnMut(&IWbemClassObject),
) -> windows::core::Result<()> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let empty = BSTR::new();
        let server =
            locator.ConnectServer(&BSTR::from(ns), &empty, &empty, &empty, 0, &empty, None)?;
        CoSetProxyBlanket(
            &server,
            10,
            0,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        let rows = server.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(sql),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        loop {
            let mut item = [None];
            let mut count = 0;
            rows.Next(2000, &mut item, &mut count).ok()?;
            if count != 1 {
                break;
            }
            if let Some(obj) = item[0].as_ref() {
                visit(obj);
            }
        }
    }
    Ok(())
}
fn value(obj: &IWbemClassObject, key: &str) -> VARIANT {
    let mut v = VARIANT::new();
    unsafe {
        let _ = obj.Get(&HSTRING::from(key), 0, &mut v, None, None);
    }
    v
}
fn number(obj: &IWbemClassObject, key: &str) -> Option<u32> {
    u32::try_from(&value(obj, key)).ok()
}
fn string(obj: &IWbemClassObject, key: &str) -> String {
    BSTR::try_from(&value(obj, key))
        .map(|s| s.to_string().trim().to_owned())
        .unwrap_or_default()
}

struct Counter(isize);
impl Counter {
    fn new(q: isize, path: &str) -> Self {
        let mut h = 0;
        if q != 0 {
            unsafe {
                if PdhAddEnglishCounterW(q, wide(path).as_ptr(), 0, &mut h) != 0 {
                    h = 0;
                }
            }
        }
        Self(h)
    }
    fn values(&self, buf: &mut Vec<u64>) -> Values {
        let mut values = Values::new();
        if self.0 == 0 {
            return values;
        }
        unsafe {
            let (mut bytes, mut count) = (0u32, 0);
            let fmt = PDH_FMT_DOUBLE | 0x8000;
            if PdhGetFormattedCounterArrayW(self.0, fmt, &mut bytes, &mut count, null_mut())
                != PDH_MORE_DATA
            {
                return values;
            }
            // The array and its UTF-16 instance strings share an aligned PDH buffer.
            for _ in 0..3 {
                if bytes == 0 || bytes > 16 * 1024 * 1024 {
                    return values;
                }
                // All counters share one worker-local allocation. Only owned readings escape.
                buf.clear();
                buf.resize((bytes as usize).div_ceil(8), 0);
                let ptr = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
                let status = PdhGetFormattedCounterArrayW(self.0, fmt, &mut bytes, &mut count, ptr);
                if status == PDH_MORE_DATA {
                    continue;
                }
                let end = buf.as_ptr() as usize + buf.len() * 8;
                if status != 0
                    || (count as usize) > buf.len() * 8 / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()
                {
                    return values;
                }
                for row in std::slice::from_raw_parts(ptr, count as usize) {
                    let addr = row.szName as usize;
                    if row.FmtValue.CStatus > 1
                        || addr < ptr as usize
                        || addr >= end
                        || addr % 2 != 0
                    {
                        continue;
                    }
                    let n = row.FmtValue.Anonymous.doubleValue;
                    if !n.is_finite() {
                        continue;
                    }
                    let units = std::slice::from_raw_parts(row.szName, (end - addr) / 2);
                    if let Some(len) = units.iter().position(|&x| x == 0) {
                        values.insert(String::from_utf16_lossy(&units[..len]).to_lowercase(), n);
                    }
                }
                break;
            }
        }
        values
    }
}
struct Processes {
    cpu: Counter,
    io: Counter,
    start: f64,
}
impl Processes {
    fn new(q: isize, at: f64) -> Self {
        Self {
            cpu: Counter::new(q, r"\Process V2(*)\% Processor Time"),
            io: Counter::new(q, r"\Process V2(*)\IO Data Bytes/sec"),
            start: at,
        }
    }
    fn collect(
        &mut self,
        at: f64,
        gpu: &Values,
        scratch: &mut Vec<u64>,
    ) -> Option<crate::activity::Batch> {
        let start = std::mem::replace(&mut self.start, at);
        if at <= start {
            return None;
        }
        let count =
            unsafe { windows_sys::Win32::System::Threading::GetActiveProcessorCount(u16::MAX) };
        let rows = crate::activity::group(
            self.cpu.values(scratch),
            self.io.values(scratch),
            gpu,
            count,
        );
        Some(crate::activity::Batch {
            start,
            end: at,
            rows,
        })
    }
    fn remove(self) {
        for counter in [self.cpu, self.io] {
            if counter.0 != 0 {
                unsafe {
                    PdhRemoveCounter(counter.0);
                }
            }
        }
    }
}
pub struct Sensors {
    scratch: Vec<u64>,
    processes: Option<Processes>,
    q: isize,
    energy: Counter,
    meter: Counter,
    cpu: Counter,
    gpu: Counter,
    idle: Counter,
    read: Counter,
    write: Counter,
    devices: BTreeMap<u32, Device>,
    cycles: Option<u32>,
    design: Metric,
    com: bool,
}
impl Sensors {
    pub fn new() -> Self {
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
        let mut q = 0;
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut q) != 0 {
                q = 0;
            }
        }
        let add = |p| Counter::new(q, p);
        let mut s = Self {
            scratch: Vec::new(),
            processes: None,
            q,
            com,
            devices: BTreeMap::new(),
            cycles: None,
            design: None,
            energy: add(r"\Energy Meter(*)\Power"),
            meter: add(r"\Power Meter(*)\Power"),
            cpu: add(r"\Processor(_Total)\% Processor Time"),
            gpu: add(r"\GPU Engine(*)\Utilization Percentage"),
            idle: add(r"\PhysicalDisk(*)\% Idle Time"),
            read: add(r"\PhysicalDisk(*)\Disk Read Bytes/sec"),
            write: add(r"\PhysicalDisk(*)\Disk Write Bytes/sec"),
        };
        if q != 0 {
            unsafe {
                PdhCollectQueryData(q);
            }
        }
        if com {
            let _ = query(
                r"ROOT\CIMV2",
                "SELECT Index,Model,PNPDeviceID,SCSIPort FROM Win32_DiskDrive",
                |o| {
                    if let Some(i) = number(o, "Index") {
                        let pnp = string(o, "PNPDeviceID");
                        let port = if pnp.to_uppercase().starts_with(r"SCSI\DISK&VEN_NVME") {
                            number(o, "SCSIPort")
                        } else {
                            None
                        };
                        s.devices.insert(
                            i,
                            Device {
                                model: string(o, "Model"),
                                pnp: wide(&pnp),
                                port,
                            },
                        );
                    }
                },
            );
            let _ = query(
                r"ROOT\WMI",
                "SELECT CycleCount FROM BatteryCycleCount",
                |o| s.cycles = number(o, "CycleCount").filter(|c| *c < 100000),
            );
            let _ = query(
                r"ROOT\WMI",
                "SELECT DesignedCapacity FROM BatteryStaticData",
                |o| s.design = number(o, "DesignedCapacity").and_then(|n| watts(n as f64)),
            );
        }
        s
    }
    pub fn stop_processes(&mut self) {
        if let Some(p) = self.processes.take() {
            p.remove();
        }
    }
    pub fn sample(&mut self, active: bool) -> Sample {
        let mut s = Sample {
            at: now(),
            stamp: timestamp(),
            cycles: self.cycles,
            design: self.design,
            ..Default::default()
        };
        unsafe {
            let mut b: SYSTEM_BATTERY_STATE = zeroed();
            if CallNtPowerInformation(
                SystemBatteryState,
                null(),
                0,
                (&mut b as *mut SYSTEM_BATTERY_STATE).cast(),
                size_of::<SYSTEM_BATTERY_STATE>() as u32,
            ) == 0
            {
                battery(&mut s, b);
            }
            if active {
                self.processes
                    .get_or_insert_with(|| Processes::new(self.q, s.at));
            } else {
                self.stop_processes();
            }
            if self.q == 0 || PdhCollectQueryData(self.q) != 0 {
                return s;
            }
        }
        if s.mode == Mode::Battery && s.discharge.is_none() {
            s.discharge = self
                .meter
                .values(&mut self.scratch)
                .get("_total")
                .copied()
                .and_then(watts);
        }
        let en = self.energy.values(&mut self.scratch);
        s.apu = ["apu power", "rapl_package0_pkg"]
            .iter()
            .find_map(|k| en.get(*k).copied().and_then(watts));
        s.cores = watts(
            en.iter()
                .filter(|(k, _)| k.starts_with("rapl_package0_core") && k.ends_with("_core"))
                .map(|(_, n)| n)
                .sum(),
        );
        s.gpu_w = en.get("gpu power").copied().and_then(watts);
        s.cpu = self
            .cpu
            .values(&mut self.scratch)
            .get("_total")
            .copied()
            .map(percentage);
        let mut engines = Values::new();
        let gpu = self.gpu.values(&mut self.scratch);
        if let Some(p) = &mut self.processes {
            s.apps = p.collect(s.at, &gpu, &mut self.scratch);
        }
        for (k, v) in gpu {
            if let Some((_, name)) = k.split_once("_luid_") {
                *engines.entry(name.into()).or_default() += v;
            }
        }
        s.gpu = engines.into_values().reduce(f64::max).map(percentage);
        let read = self.read.values(&mut self.scratch);
        let write = self.write.values(&mut self.scratch);
        let idle = self.idle.values(&mut self.scratch);
        let mut found = BTreeMap::new();
        for key in read.keys().chain(write.keys()).chain(idle.keys()) {
            let mut parts = key.split_whitespace();
            if let Some(i) = parts.next().and_then(|s| s.parse::<u32>().ok()) {
                found.insert(i, key);
            }
        }
        for (&index, dev) in &self.devices {
            if !found.contains_key(&index) {
                s.disks.push(Drive {
                    index,
                    name: dev.model.clone(),
                    port: dev.port,
                    state: dev.state(),
                    letter: format!("#{index}"),
                    ..Default::default()
                });
            }
        }
        for (index, key) in found {
            let dev = self.devices.get(&index);
            let mut letter = key
                .split_whitespace()
                .skip(1)
                .collect::<Vec<_>>()
                .join(" ")
                .to_uppercase();
            if letter.is_empty() {
                letter = format!("#{index}");
            }
            s.disks.push(Drive {
                index,
                letter,
                name: dev
                    .map(|d| d.model.clone())
                    .unwrap_or_else(|| format!("Disk {index}")),
                read: read.get(key).map(|n| n / 1e6),
                write: write.get(key).map(|n| n / 1e6),
                active: idle.get(key).map(|n| percentage(100. - n)),
                port: dev.and_then(|d| d.port),
                state: dev.and_then(Device::state),
            });
        }
        s.disks.sort_by(|a, b| a.letter.cmp(&b.letter));
        // Avoid retaining a peak allocation after a short-lived surge in process count.
        if self.scratch.capacity() > 65536 {
            self.scratch = Vec::new();
        }
        s
    }
}
impl Drop for Sensors {
    fn drop(&mut self) {
        unsafe {
            if self.q != 0 {
                PdhCloseQuery(self.q);
            }
            if self.com {
                CoUninitialize();
            }
        }
    }
}
#[test]
fn charge_is_never_consumption() {
    unsafe {
        let mut b: SYSTEM_BATTERY_STATE = zeroed();
        b.BatteryPresent = 1;
        b.AcOnLine = 1;
        b.Charging = 1;
        b.Rate = 24000;
        let mut s = Sample::default();
        battery(&mut s, b);
        assert_eq!((s.charge, s.discharge), (Some(24.), None));
        b.AcOnLine = 0;
        b.Charging = 0;
        b.Discharging = 1;
        b.Rate = (-12500i32) as u32;
        let mut s = Sample::default();
        battery(&mut s, b);
        assert_eq!((s.discharge, s.charge), (Some(12.5), None));
        b.Rate = u32::MAX;
        let mut s = Sample::default();
        battery(&mut s, b);
        assert!(s.discharge.is_none());
    }
}

#[test]
#[ignore = "Live Windows device test (Process V2)"]
fn live_process_counters() {
    let mut sensor = Sensors::new();
    assert!(sensor.sample(false).apps.is_none());
    assert!(sensor.sample(true).apps.is_none());
    std::thread::sleep(std::time::Duration::from_secs(2));
    let b = sensor.sample(true).apps.unwrap();
    let populated = |i: usize| b.rows.values().filter(|r| r.values[i].is_some()).count();
    println!(
        "Groups {} CPU {} GPU {} I/O {}",
        b.rows.len(),
        populated(0),
        populated(1),
        populated(2)
    );
    assert!(populated(0) > 1 && populated(2) > 1);
    sensor.stop_processes();
    assert!(sensor.sample(true).apps.is_none());
    assert!(sensor.sample(false).apps.is_none());
    assert!(sensor.processes.is_none());
}
