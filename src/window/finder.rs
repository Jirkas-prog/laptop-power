//! A short-lived command palette. Keep dispatching the regular event loop while searching.
use std::{mem::zeroed, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            Controls::{EM_SETLIMITTEXT, EM_SETMARGINS, EM_SETSEL},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

const FIELD: usize = 30601;
const RESULTS: usize = 30602;
const FILTER: u32 = WM_APP + 352;

fn fold(label: &str) -> String {
    label
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ň' => 'n',
            'ó' => 'o',
            'ř' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            _ => c,
        })
        .collect()
}
fn rank(label: &str, query: &str) -> Option<u8> {
    let key = fold(label);
    if key == query {
        Some(0)
    } else if key.starts_with(query) {
        Some(1)
    } else if query.split_whitespace().all(|word| key.contains(word)) {
        Some(2)
    } else {
        None
    }
}

pub fn shortcut(m: &MSG) -> bool {
    m.message == WM_KEYDOWN && m.wParam == 75 && unsafe { GetKeyState(VK_CONTROL as i32) < 0 }
}

pub unsafe fn notify(w: HWND, msg: u32, wp: usize, lp: isize, dark: bool) -> Option<isize> {
    if msg == WM_COMMAND && wp & 65535 == FIELD && wp >> 16 == EN_CHANGE as usize {
        PostMessageW(w, FILTER, 0, 0);
        return Some(0);
    }
    if matches!(msg, WM_CTLCOLORLISTBOX | WM_CTLCOLOREDIT)
        && matches!(GetDlgCtrlID(lp as HWND) as usize, FIELD | RESULTS)
    {
        let dc = wp as HDC;
        let bg = if dark { 0x221914 } else { 0xffffff };
        SetTextColor(dc, if dark { 0xfcf4f0 } else { 0x3f2212 });
        SetBkColor(dc, bg);
        SetDCBrushColor(dc, bg);
        return Some(GetStockObject(DC_BRUSH) as isize);
    }
    None
}

pub struct Finder<T> {
    edit: HWND,
    list: HWND,
    font: HFONT,
    rows: Vec<(String, T)>,
    visible: Vec<T>,
    cs: bool,
}
impl<T: Copy> Finder<T> {
    pub unsafe fn open(hwnd: HWND, cs: bool, rows: Vec<(String, T)>) -> Option<Self> {
        let mut r: RECT = zeroed();
        GetClientRect(hwnd, &mut r);
        let unit = (r.right / 8)
            .min(r.bottom / 7)
            .min(windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) as i32)
            .max(1);
        let px = |n: i32| (n * unit + 48) / 96;
        let x = (r.right - px(490)) / 2;
        let child = |class, style, y, h, id: usize| {
            CreateWindowExW(
                0,
                class,
                w!(""),
                WS_CHILD | WS_CLIPSIBLINGS | WS_BORDER | style,
                x,
                px(y),
                px(490),
                px(h),
                hwnd,
                id as _,
                null_mut(),
                std::ptr::null(),
            )
        };
        let edit = child(w!("EDIT"), ES_AUTOHSCROLL as u32, 16, 36, FIELD);
        let list = child(
            w!("LISTBOX"),
            WS_VSCROLL | LBS_NOINTEGRALHEIGHT as u32,
            52,
            268,
            RESULTS,
        );
        let font = CreateFontW(
            -px(17),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            CLEARTYPE_QUALITY as u32,
            0,
            w!("Segoe UI"),
        );
        let mut f = Self {
            list,
            edit,
            font,
            rows,
            visible: vec![],
            cs,
        };
        if edit.is_null() || list.is_null() {
            return None;
        }
        for child in [edit, list] {
            SendMessageW(child, WM_SETFONT, font as usize, 0);
            SetWindowPos(
                child,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
        }
        SendMessageW(edit, EM_SETLIMITTEXT, 100, 0);
        SendMessageW(edit, EM_SETMARGINS, 3, px(10) as isize * 65537);
        SendMessageW(
            edit,
            0x1501,
            1,
            if cs { w!("Hledat…") } else { w!("Search…") } as isize,
        );
        SendMessageW(list, LB_SETITEMHEIGHT, 0, px(29) as isize);
        f.filter();
        SetFocus(edit);
        Some(f)
    }
    unsafe fn filter(&mut self) {
        let mut buf = [0; 102];
        let n = GetWindowTextW(self.edit, buf.as_mut_ptr(), 102);
        let query = fold(String::from_utf16_lossy(&buf[..n as usize]).trim());
        self.visible.clear();
        SendMessageW(self.list, LB_RESETCONTENT, 0, 0);
        let add = |s: &str| {
            let text: Vec<u16> = format!("  {s}\0").encode_utf16().collect();
            SendMessageW(self.list, LB_ADDSTRING, 0, text.as_ptr() as isize)
        };
        let mut matches: Vec<_> = self
            .rows
            .iter()
            .filter_map(|(s, id)| Some((rank(s, &query)?, s, id)))
            .collect();
        matches.sort_by_key(|row| row.0);
        for (_, s, id) in matches {
            if add(s) >= 0 {
                self.visible.push(*id)
            }
        }
        if self.visible.is_empty() {
            add(if self.cs {
                "Žádná shoda"
            } else {
                "No results"
            });
        }
        SendMessageW(self.list, LB_SETCURSEL, 0, 0);
    }
    // Outer Option indicates a consumed message, inner Option a selection.
    pub unsafe fn route(state: &mut Option<Self>, m: &MSG) -> Option<Option<T>> {
        let f = state.as_mut()?;
        let inside = m.hwnd == f.edit || m.hwnd == f.list;
        if !inside
            && (matches!(
                m.message,
                WM_LBUTTONDOWN
                    | WM_NCLBUTTONDOWN
                    | WM_RBUTTONDOWN
                    | WM_CLOSE
                    | WM_KEYDOWN
                    | WM_SYSCOMMAND
            ) || !matches!(GetFocus(),h if h==f.edit || h==f.list))
        {
            *state = None;
            return None;
        }
        if m.message == FILTER {
            f.filter();
            return Some(None);
        }
        if !inside {
            return None;
        }
        let current = SendMessageW(f.list, LB_GETCURSEL, 0, 0);
        match (m.message, m.wParam) {
            (WM_KEYDOWN, 27) => *state = None,
            (WM_KEYDOWN, 13) | (WM_LBUTTONUP, _) if m.hwnd == f.list || m.message == WM_KEYDOWN => {
                if m.message == WM_LBUTTONUP {
                    DispatchMessageW(m);
                    let mut r: RECT = zeroed();
                    if current < 0
                        || SendMessageW(
                            f.list,
                            LB_GETITEMRECT,
                            current as usize,
                            &mut r as *mut _ as isize,
                        ) < 0
                        || !(r.top..r.bottom).contains(&((m.lParam >> 16) as i16 as i32))
                    {
                        return Some(None);
                    }
                }
                let id = f.visible.get(current as usize).copied();
                if id.is_none() {
                    return Some(None);
                }
                *state = None;
                return Some(id);
            }
            (WM_KEYDOWN, 38 | 40) => {
                let next = (current + if m.wParam == 40 { 1 } else { -1 })
                    .clamp(0, (f.visible.len() as isize - 1).max(0));
                SendMessageW(f.list, LB_SETCURSEL, next as usize, 0);
            }
            (WM_KEYDOWN, 65) if GetKeyState(VK_CONTROL as i32) < 0 => {
                SendMessageW(f.edit, EM_SETSEL, 0, -1);
            }
            _ => {
                TranslateMessage(m);
                DispatchMessageW(m);
            }
        }
        Some(None)
    }
}
impl<T> Drop for Finder<T> {
    fn drop(&mut self) {
        unsafe {
            if matches!(GetFocus(),h if h==self.edit || h==self.list) && !self.edit.is_null() {
                SetFocus(GetParent(self.edit));
            }
            for w in [self.edit, self.list] {
                if IsWindow(w) != 0 {
                    DestroyWindow(w);
                }
            }
            DeleteObject(self.font as _);
        }
    }
}
#[test]
fn exact_match_beats_suffix() {
    assert!(
        rank("Nastavení", "nastaveni").unwrap() < rank("Profily nastavení", "nastaveni").unwrap()
    );
    assert_eq!(rank("Profily rozložení", "ikony"), None);
}

#[test]
fn detects_czech_commands_without_accents() {
    assert_eq!(
        fold("Mřížka a viditelnost ikon"),
        "mrizka a viditelnost ikon"
    );
}
