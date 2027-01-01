//! Window-scoped, offline WebView2 host. It owns no measurement state.
use crate::shell::ACTION;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::*,
        UI::WindowsAndMessaging::*,
    },
};

#[cfg(test)]
mod tests;

pub const REFRESH: u32 = 95001;
pub const TIMEOUT: usize = 95002;
pub const FAILED: u32 = 95003;
pub fn expire(hwnd: Handle) {
    if active() && !ready() {
        fallback(HWND(hwnd), TICKET.get());
    }
}
pub fn fail(hwnd: Handle) {
    if active() {
        fallback(HWND(hwnd), TICKET.get());
    }
}
type Result<T> = windows::core::Result<T>;
type Handle = windows_sys::Win32::Foundation::HWND;

#[derive(Default)]
enum Surface {
    #[default]
    Closed,
    Starting,
    Loading(ICoreWebView2Controller),
    Ready(ICoreWebView2Controller),
    Fallback,
}

thread_local! {
    static VIEW: RefCell<Surface> = const { RefCell::new(Surface::Closed) };
    static PARENT: Cell<Option<HWND>> = const { Cell::new(None) };
    static TICKET: Cell<u64> = const { Cell::new(0) };
}
pub fn current(ticket: u64) -> bool {
    TICKET.get() == ticket
}
fn wake(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(
            hwnd,
            ACTION,
            windows::Win32::Foundation::WPARAM(REFRESH as usize),
            windows::Win32::Foundation::LPARAM(0),
        );
    }
}
pub fn active() -> bool {
    VIEW.with_borrow(|v| !matches!(v, Surface::Closed | Surface::Fallback))
}
pub fn fallback_active() -> bool {
    VIEW.with_borrow(|v| matches!(v, Surface::Fallback))
}
pub fn ready() -> bool {
    VIEW.with_borrow(|v| matches!(v, Surface::Ready(_)))
}
fn controller() -> Option<ICoreWebView2Controller> {
    VIEW.with_borrow(|v| match v {
        Surface::Ready(c) | Surface::Loading(c) => Some(c.clone()),
        _ => None,
    })
}
pub fn resize(hwnd: Handle) {
    if let Some(c) = controller() {
        unsafe {
            let mut r = RECT::default();
            if GetClientRect(HWND(hwnd), &mut r).is_ok() && r.right > 0 && r.bottom > 0 {
                let _ = c.SetBounds(r);
            }
        }
    }
}
pub fn close() {
    TICKET.set(TICKET.get().wrapping_add(1));
    if let Some(hwnd) = PARENT.take() {
        unsafe {
            let _ = KillTimer(hwnd, TIMEOUT);
        }
    }
    let old = VIEW.replace(Surface::Closed);
    if let Surface::Ready(c) | Surface::Loading(c) = old {
        unsafe {
            let _ = c.Close();
        }
    }
}
pub fn use_native() {
    close();
    VIEW.set(Surface::Fallback);
}
fn fallback(hwnd: HWND, ticket: u64) {
    if current(ticket) {
        use_native();
        wake(hwnd);
    }
}
pub fn send(message: String) {
    if !ready() {
        return;
    }
    if let Some(c) = controller() {
        unsafe {
            if let Ok(w) = c.CoreWebView2() {
                let _ = w.PostWebMessageAsJson(&HSTRING::from(message));
            }
        }
    }
}
pub fn open(
    hwnd: Handle,
    dir: &std::path::Path,
    document: String,
    command: fn(&str) -> Option<u32>,
) {
    if !VIEW.with_borrow(|v| matches!(v, Surface::Closed)) {
        return;
    }
    VIEW.set(Surface::Starting);
    let id = TICKET.get().wrapping_add(1);
    TICKET.set(id);
    let hwnd = HWND(hwnd);
    PARENT.set(Some(hwnd));
    unsafe {
        SetTimer(hwnd, TIMEOUT, 12000, None);
    }
    let path = HSTRING::from(dir.as_os_str());
    unsafe {
        let h = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, env| {
            if !current(id) {
                return Ok(());
            }
            let Some(env) = env.filter(|_| r.is_ok()) else {
                fallback(hwnd, id);
                return Ok(());
            };
            let h = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, c| {
                let Some(c) = c.filter(|_| r.is_ok()) else {
                    fallback(hwnd, id);
                    return Ok(());
                };
                if !current(id) {
                    let _ = c.Close();
                    return Ok(());
                }
                VIEW.set(Surface::Loading(c.clone()));
                if attach(hwnd, id, &c, document, command).is_err() {
                    fallback(hwnd, id)
                }
                Ok(())
            }));
            if env.CreateCoreWebView2Controller(hwnd, &h).is_err() {
                fallback(hwnd, id)
            }
            Ok(())
        }));
        if CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &path, None, &h).is_err() {
            fallback(hwnd, id)
        }
    }
}
unsafe fn attach(
    hwnd: HWND,
    id: u64,
    c: &ICoreWebView2Controller,
    document: String,
    command: fn(&str) -> Option<u32>,
) -> Result<()> {
    let w = c.CoreWebView2()?;
    let prefs = w.Settings()?;
    prefs.SetIsStatusBarEnabled(false)?;
    prefs.SetAreDefaultContextMenusEnabled(false)?;
    prefs.SetAreDevToolsEnabled(false)?;
    prefs.SetAreHostObjectsAllowed(false)?;
    prefs.SetIsZoomControlEnabled(false)?;
    prefs.SetAreDefaultScriptDialogsEnabled(false)?;
    let mut token = Default::default();
    let first = Rc::new(Cell::new(true));
    w.add_NavigationStarting(
        &NavigationStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(a) = args {
                let mut p = PWSTR::null();
                a.Uri(&mut p)?;
                let url = take_pwstr(p);
                let initial = first.replace(false)
                    && (url == "about:blank" || url.starts_with("data:text/html"));
                a.SetCancel(!initial)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    w.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
            if let Some(a) = args {
                a.SetHandled(true)?
            }
            Ok(())
        })),
        &mut token,
    )?;
    w.add_ProcessFailed(
        &ProcessFailedEventHandler::create(Box::new(move |_, args| {
            if current(id) {
                if let Some(a) = args {
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    a.ProcessFailedKind(&mut kind)?;
                    if matches!(
                        kind,
                        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                            | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                    ) {
                        let _ = PostMessageW(
                            hwnd,
                            ACTION,
                            windows::Win32::Foundation::WPARAM(FAILED as usize),
                            windows::Win32::Foundation::LPARAM(id as isize),
                        );
                    }
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    w.add_WebMessageReceived(
        &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if !current(id) {
                return Ok(());
            }
            if let Some(a) = args {
                let mut p = PWSTR::null();
                a.Source(&mut p)?;
                if take_pwstr(p) != "about:blank" {
                    return Ok(());
                }
                let mut text = PWSTR::null();
                a.WebMessageAsJson(&mut text)?;
                let raw = take_pwstr(text);
                if raw.len() > 100 {
                    return Ok(());
                }
                if let Ok(s) = serde_json::from_str::<String>(&raw) {
                    if s == "ready" && !ready() {
                        if let Some(ctrl) = controller() {
                            let _ = KillTimer(hwnd, TIMEOUT);
                            VIEW.set(Surface::Ready(ctrl));
                            wake(hwnd);
                        }
                    } else if s == "failed" {
                        let _ = PostMessageW(
                            hwnd,
                            ACTION,
                            windows::Win32::Foundation::WPARAM(FAILED as usize),
                            windows::Win32::Foundation::LPARAM(id as isize),
                        );
                    } else if ready() {
                        if let Some(action) = command(&s) {
                            let _ = PostMessageW(
                                hwnd,
                                ACTION,
                                windows::Win32::Foundation::WPARAM(action as usize),
                                windows::Win32::Foundation::LPARAM(0),
                            );
                        }
                    }
                }
            }
            Ok(())
        })),
        &mut token,
    )?;
    resize(hwnd.0);
    c.SetIsVisible(true)?;
    w.NavigateToString(&HSTRING::from(document))
}

pub struct Apartment(bool);
impl Apartment {
    pub fn enter() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() })
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        close();
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
