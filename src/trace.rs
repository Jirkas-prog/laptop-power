// The UI stays at normal integrity. Only a user-requested, real-time StorPort
// session runs in the helper. No event log or file paths cross the pipe.
use crate::{
    sensors::{hz, now},
    wide,
};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    mem::{size_of, zeroed},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    ptr::{null, null_mut},
    sync::{mpsc, OnceLock},
    time::Duration,
};
use windows_sys::{
    core::{w, GUID},
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::{Com::CoCreateGuid, Diagnostics::Etw::*, Pipes::*},
        UI::Shell::ShellExecuteW,
    },
};
fn name(id: &str) -> String {
    format!(r"\\.\pipe\LaptopPower-{id}")
}
pub struct Pipe {
    file: File,
    connected: bool,
    pending: String,
    deadline: f64,
}
impl Pipe {
    pub fn start(hwnd: HWND) -> Result<Self, u32> {
        unsafe {
            let mut guid: GUID = zeroed();
            if CoCreateGuid(&mut guid) != 0 {
                return Err(1);
            }
            let id = format!("{:032x}", std::mem::transmute::<GUID, u128>(guid));
            let pipe = CreateNamedPipeW(
                wide(&name(&id)).as_ptr(),
                PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                0,
                65536,
                0,
                null(),
            );
            if pipe == INVALID_HANDLE_VALUE {
                return Err(GetLastError());
            }
            let file = File::from_raw_handle(pipe);
            let path = std::env::current_exe().map_err(|_| 2u32)?;
            let result = ShellExecuteW(
                hwnd,
                w!("runas"),
                wide(&path.to_string_lossy()).as_ptr(),
                wide(&format!("--trace {id}")).as_ptr(),
                null(),
                0,
            ) as usize;
            if result <= 32 {
                return Err(result as u32);
            }
            Ok(Self {
                file,
                connected: false,
                pending: String::new(),
                deadline: now() + 20.,
            })
        }
    }
    pub fn poll(&mut self, mut accept: impl FnMut(&str)) -> Result<(), u32> {
        unsafe {
            let handle = self.file.as_raw_handle();
            if !self.connected {
                if ConnectNamedPipe(handle, null_mut()) == 0 {
                    match GetLastError() {
                        ERROR_PIPE_LISTENING if now() < self.deadline => return Ok(()),
                        ERROR_PIPE_CONNECTED => (),
                        e => return Err(e),
                    }
                }
                self.connected = true;
            }
            let mut len = 0;
            if PeekNamedPipe(handle, null_mut(), 0, null_mut(), &mut len, null_mut()) == 0 {
                return Err(GetLastError());
            }
            if len == 0 {
                return if now() > self.deadline {
                    Err(ERROR_TIMEOUT)
                } else {
                    Ok(())
                };
            }
            let mut bytes = vec![0; len.min(65536) as usize];
            let n = self.file.read(&mut bytes).map_err(|_| ERROR_BROKEN_PIPE)?;
            self.deadline = now() + 15.;
            self.pending.push_str(&String::from_utf8_lossy(&bytes[..n]));
            while let Some(end) = self.pending.find('\n') {
                let line = &self.pending[..end];
                if let Some(err) = line.strip_prefix("ERROR ") {
                    return Err(err.parse().unwrap_or(1));
                }
                accept(line);
                self.pending.drain(..=end);
            }
            if self.pending.len() > 256 {
                return Err(ERROR_INVALID_DATA);
            }
            Ok(())
        }
    }
}
const PROVIDER: GUID = GUID::from_u128(0xc4636a1e_7986_4646_bf10_7bc3b4a76e8e);
fn parse(id: u16, ptr: usize, data: &[u8]) -> Option<(u8, char, u8)> {
    // StorPort v1: completed changes and active notifications, never requests.
    let unit = match id {
        231 | 233 => true,
        242 | 244 => false,
        _ => return None,
    };
    let read = |at| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let offset = ptr + 4 + if unit { 3 } else { 0 };
    if read(offset)? != 0 || unit && data.get(ptr + 4..offset)? != [0, 0, 0] {
        return None;
    }
    let state = if matches!(id, 233 | 244) {
        0
    } else {
        read(offset + 4)?
    };
    if state >= 32 {
        return None;
    }
    Some((
        read(ptr)?.try_into().ok()?,
        if unit { 'U' } else { 'C' },
        state as u8,
    ))
}
static EVENTS: OnceLock<mpsc::Sender<String>> = OnceLock::new();
unsafe extern "system" fn receive(ptr: *mut EVENT_RECORD) {
    let Some(event) = ptr.as_ref() else {
        return;
    };
    let h = &event.EventHeader;
    let guid = h.ProviderId;
    if guid.data1 != PROVIDER.data1
        || guid.data2 != PROVIDER.data2
        || guid.data3 != PROVIDER.data3
        || guid.data4 != PROVIDER.data4
        || h.EventDescriptor.Version != 1
        || event.UserData.is_null()
    {
        return;
    }
    let bytes = std::slice::from_raw_parts(event.UserData.cast(), event.UserDataLength as usize);
    if let Some((port, source, state)) = parse(
        h.EventDescriptor.Id,
        if h.Flags & 0x20 != 0 { 4 } else { 8 },
        bytes,
    ) {
        if let Some(tx) = EVENTS.get() {
            let _ = tx.send(format!(
                "F {:.7} {port} {source} {state}",
                h.TimeStamp as f64 / hz()
            ));
        }
    }
}
#[repr(C)]
struct Properties {
    base: EVENT_TRACE_PROPERTIES,
    buffer: [u16; 256],
}
unsafe fn pump(file: &mut File, id: &str) -> u32 {
    let mut props: Properties = zeroed();
    props.base.Wnode.BufferSize = size_of::<Properties>() as u32;
    props.base.Wnode.ClientContext = 1;
    props.base.Wnode.Flags = 0x20000;
    props.base.BufferSize = 32;
    props.base.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    props.base.FlushTimer = 1;
    props.base.LoggerNameOffset = size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    let mut session = zeroed();
    let mut logger = wide(&format!("LaptopPower-{id}"));
    let rc = StartTraceW(&mut session, logger.as_ptr(), &mut props.base);
    if rc != 0 {
        return rc;
    }
    let mut log: EVENT_TRACE_LOGFILEW = zeroed();
    log.LoggerName = logger.as_mut_ptr();
    log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME
        | PROCESS_TRACE_MODE_EVENT_RECORD
        | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
    log.Anonymous2.EventRecordCallback = Some(receive);
    let handle = OpenTraceW(&mut log);
    let mut result = GetLastError();
    let mut thread = None;
    if handle.Value != u64::MAX {
        result = EnableTraceEx2(session, &PROVIDER, 1, 4, 0x100000000, 0, 3000, null());
        if result == 0 && writeln!(file, "READY {}", now()).is_ok() {
            let (tx, rx) = mpsc::channel();
            let _ = EVENTS.set(tx);
            thread = Some(std::thread::spawn(move || {
                ProcessTrace(&handle, 1, null(), null())
            }));
            let mut lost = 0;
            'outer: loop {
                std::thread::sleep(Duration::from_secs(1));
                if thread.as_ref().is_some_and(|t| t.is_finished()) {
                    result = ERROR_OPERATION_ABORTED;
                    break;
                }
                result = ControlTraceW(session, null(), &mut props.base, EVENT_TRACE_CONTROL_QUERY);
                if result != 0 {
                    break;
                }
                let count = props
                    .base
                    .EventsLost
                    .saturating_add(props.base.RealTimeBuffersLost);
                if count != lost {
                    lost = count;
                    if writeln!(file, "GAP {}", now()).is_err() {
                        break;
                    }
                }
                for event in rx.try_iter() {
                    if writeln!(file, "{event}").is_err() {
                        break 'outer;
                    }
                }
                if writeln!(file, "PING").is_err() {
                    break;
                }
            }
        }
    }
    ControlTraceW(session, null(), &mut props.base, EVENT_TRACE_CONTROL_STOP);
    if handle.Value != u64::MAX {
        CloseTrace(handle);
    }
    if let Some(t) = thread {
        let _ = t.join();
    }
    result
}
pub fn helper(id: &str) {
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return;
    }
    if let Ok(mut pipe) = OpenOptions::new()
        .write(true)
        .security_qos_flags(SECURITY_ANONYMOUS)
        .open(name(id))
    {
        let rc = unsafe { pump(&mut pipe, id) };
        if rc != 0 {
            let _ = writeln!(pipe, "ERROR {rc}");
        }
    }
}
#[test]
fn storport_v1() {
    let mut data = [0; 23];
    data[8] = 2;
    data[19] = 3;
    assert_eq!(parse(231, 8, &data), Some((2, 'U', 3)));
    assert_eq!(parse(233, 8, &data), Some((2, 'U', 0)));
    assert_eq!(parse(230, 8, &data), None);
    assert_eq!(parse(231, 8, &data[..20]), None);
    data[12] = 1;
    assert_eq!(parse(231, 8, &data), None);
    let mut data = [0; 16];
    data[4] = 1;
    data[12] = 4;
    assert_eq!(parse(242, 4, &data), Some((1, 'C', 4)));
    assert_eq!(parse(244, 4, &data), Some((1, 'C', 0)));
}
