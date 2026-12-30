use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Registry::*},
    UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub const TRAY: u32 = WM_APP + 1;
pub const ACTION: u32 = WM_APP + 2;
pub const OPEN: u32 = 1;
pub const QUICK: u32 = 2;
pub const HIDE: u32 = 3;
pub const QUIT: u32 = 4;
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "LaptopPower";

fn read_value(key: &str, name: &str, kind: u32, data: &mut [u16]) -> Option<usize> {
    let mut size = std::mem::size_of_val(data) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            kind,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (rc == ERROR_SUCCESS).then_some(size as usize / 2)
}
thread_local! { static SYSTEM_DARK: std::cell::Cell<Option<bool>>=const{std::cell::Cell::new(None)}; }
pub fn invalidate_theme() {
    SYSTEM_DARK.set(None)
}
pub fn system_dark() -> bool {
    if let Some(value) = SYSTEM_DARK.get() {
        return value;
    }
    let value = read_theme();
    SYSTEM_DARK.set(Some(value));
    value
}
fn read_theme() -> bool {
    let mut v = [0u16; 2];
    read_value(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
        RRF_RT_REG_DWORD,
        &mut v,
    )
    .is_some()
        && v == [0, 0]
}
fn startup_command() -> Result<String, ()> {
    let exe = std::env::current_exe().map_err(|_| ())?;
    Ok(format!("\"{}\" --tray", exe.display()))
}
pub fn startup() -> bool {
    let mut buffer = [0u16; 1024];
    let Some(n) = read_value(RUN, RUN_NAME, RRF_RT_REG_SZ, &mut buffer) else {
        return false;
    };
    let value = String::from_utf16_lossy(&buffer[..n]);
    startup_command().is_ok_and(|cmd| value.trim_end_matches('\0').eq_ignore_ascii_case(&cmd))
}
fn set_value(key: &str, name: &str, s: &str) -> Result<(), ()> {
    let value = wide(s);
    let rc = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(());
    }
    Ok(())
}
pub fn set_startup(enabled: bool) -> Result<(), ()> {
    if enabled {
        set_value(RUN, RUN_NAME, &startup_command()?)
    } else {
        let rc = unsafe {
            RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                wide(RUN).as_ptr(),
                wide(RUN_NAME).as_ptr(),
            )
        };
        if rc != ERROR_SUCCESS && rc != ERROR_FILE_NOT_FOUND {
            return Err(());
        }
        Ok(())
    }
}

struct Icon(HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.0);
        }
    }
}

pub fn icon(pixels: i32) -> HICON {
    use std::{cell::RefCell, collections::BTreeMap};
    thread_local! {
        static CACHE:RefCell<BTreeMap<i32, Icon>>=const{RefCell::new(BTreeMap::new())};
    }
    CACHE.with_borrow_mut(|icons| unsafe {
        if let Some(icon) = icons.get(&pixels) {
            return icon.0;
        }
        let module = GetModuleHandleW(null());
        let handle = LoadImageW(
            module,
            1usize as _,
            IMAGE_ICON,
            pixels,
            pixels,
            LR_DEFAULTCOLOR,
        );
        if handle.is_null() {
            return LoadIconW(module, 1usize as _);
        }
        icons.insert(pixels, Icon(handle));
        handle
    })
}

pub fn window_icons(hwnd: HWND, dpi: u32) {
    unsafe {
        for (role, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let size = GetSystemMetricsForDpi(metric, dpi);
            SendMessageW(hwnd, WM_SETICON, role as usize, icon(size) as isize);
        }
    }
}

pub fn tray(hwnd: HWND, op: u32, tip: &str) -> bool {
    unsafe {
        let mut data: NOTIFYICONDATAW = zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_TIP | NIF_ICON;
        data.uCallbackMessage = TRAY;
        let taskbar = FindWindowW(windows_sys::core::w!("Shell_TrayWnd"), null());
        let dpi = if taskbar.is_null() {
            GetDpiForSystem()
        } else {
            GetDpiForWindow(taskbar)
        };
        data.hIcon = icon(GetSystemMetricsForDpi(SM_CXSMICON, dpi));
        for (c, u) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *c = u;
        }
        if Shell_NotifyIconW(op, &data) != 0 {
            return true;
        }
        // Explorer can restart or restore the same icon during sign-in.
        let retry = match op {
            NIM_ADD => NIM_MODIFY,
            NIM_MODIFY => NIM_ADD,
            _ => return false,
        };
        Shell_NotifyIconW(retry, &data) != 0
    }
}

pub struct Menu(HMENU);
impl Menu {
    pub fn new() -> Self {
        Self(unsafe { CreatePopupMenu() })
    }
    pub fn item(&self, id: u32, label: &str, checked: bool) {
        let flags = if checked {
            MF_CHECKED
        } else if id == 0 {
            MF_GRAYED
        } else {
            MF_STRING
        };
        unsafe {
            AppendMenuW(
                self.0,
                flags,
                id as usize,
                wide(&label.replace('&', "&&")).as_ptr(),
            );
        }
    }
    pub fn line(&self) {
        unsafe {
            AppendMenuW(self.0, MF_SEPARATOR, 0, null());
        }
    }
    pub fn show(&self, hwnd: HWND, anchor: Option<HWND>) -> u32 {
        unsafe {
            let mut p: POINT = zeroed();
            if let Some(control) = anchor {
                let mut r = zeroed();
                GetWindowRect(control, &mut r);
                p.x = r.left;
                p.y = r.bottom;
            } else {
                GetCursorPos(&mut p);
            }
            SetForegroundWindow(hwnd);
            let id = TrackPopupMenu(
                self.0,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_WORKAREA,
                p.x,
                p.y,
                0,
                hwnd,
                null(),
            );
            PostMessageW(hwnd, WM_NULL, 0, 0);
            id as u32
        }
    }
}
impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.0);
        }
    }
}
pub fn csv_dialog(hwnd: HWND, prefix: &str, open: bool) -> Option<std::path::PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let name = format!(
        "{}-{}.csv",
        prefix,
        crate::sensors::timestamp()
            .replace(':', "-")
            .replace(' ', "_")
    );
    let mut file = if open { Vec::new() } else { wide(&name) };
    file.resize(32768, 0);
    let filter = wide("CSV (*.csv)\0*.csv\0");
    unsafe {
        let mut of: OPENFILENAMEW = zeroed();
        of.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        of.hwndOwner = hwnd;
        of.lpstrFilter = filter.as_ptr();
        of.lpstrFile = file.as_mut_ptr();
        of.nMaxFile = file.len() as u32;
        of.lpstrDefExt = windows_sys::core::w!("csv");
        of.Flags = OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_EXPLORER;
        let accepted = if open {
            of.Flags = OFN_FILEMUSTEXIST
                | OFN_NOCHANGEDIR
                | OFN_PATHMUSTEXIST
                | OFN_EXPLORER
                | OFN_HIDEREADONLY;
            GetOpenFileNameW(&mut of)
        } else {
            GetSaveFileNameW(&mut of)
        };
        if accepted == 0 {
            return None;
        }
    }
    use std::os::windows::ffi::OsStringExt;
    Some(std::ffi::OsString::from_wide(&file[..file.iter().position(|&n| n == 0)?]).into())
}
pub fn launch(hwnd: HWND, exe: &std::path::Path, args: &str) -> bool {
    exe.is_file()
        && unsafe {
            ShellExecuteW(
                hwnd,
                null(),
                wide(&exe.to_string_lossy()).as_ptr(),
                wide(args).as_ptr(),
                null(),
                SW_SHOWNORMAL,
            ) as usize
                > 32
        }
}

struct NamePrompt {
    lang: crate::data::Lang,
    text: String,
}
unsafe extern "system" fn name_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    if msg == WM_INITDIALOG {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, lp);
        let prompt = &*(lp as *const NamePrompt);
        let l = prompt.lang;
        SetWindowTextW(hwnd, wide(l.title()).as_ptr());
        SetDlgItemTextW(hwnd, 100, wide(l.t("Název testu", "Test name")).as_ptr());
        SetDlgItemTextW(hwnd, 1, wide(l.t("Uložit", "Save")).as_ptr());
        SetDlgItemTextW(hwnd, 2, wide(l.t("Zrušit", "Cancel")).as_ptr());
        SendDlgItemMessageW(
            hwnd,
            101,
            windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT,
            48,
            0,
        );
        SetDlgItemTextW(hwnd, 101, wide(&prompt.text).as_ptr());
        return 1;
    }
    if msg == WM_CLOSE || msg == WM_COMMAND && wp as u16 == 2 {
        EndDialog(hwnd, 2);
        return 1;
    }
    if msg == WM_COMMAND && wp as u16 == 1 {
        let mut text = [0u16; 64];
        let n = GetDlgItemTextW(hwnd, 101, text.as_mut_ptr(), 64) as usize;
        let name = crate::trials::clean_name(&String::from_utf16_lossy(&text[..n]));
        if name.is_empty() {
            return 1;
        }
        let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NamePrompt;
        if let Some(prompt) = data.as_mut() {
            prompt.text = name;
        }
        EndDialog(hwnd, 1);
        return 1;
    }
    0
}
pub fn ask_name(hwnd: HWND, lang: crate::data::Lang, initial: &str) -> Option<String> {
    let mut prompt = NamePrompt {
        lang,
        text: crate::trials::clean_name(initial),
    };
    // DialogBoxParamW blocks until the prompt closes. The stack object is
    // valid for all callbacks and is never retained by the parent window.
    let result = unsafe {
        DialogBoxParamW(
            GetModuleHandleW(null()),
            101usize as _,
            hwnd,
            Some(name_proc),
            (&mut prompt as *mut NamePrompt) as isize,
        )
    };
    (result == 1).then_some(prompt.text)
}
