mod finder;
use crate::trials::Issue;
use crate::{dashboard, web};
use crate::{data::*, sensors::*, shell::*, trace::Pipe, view::*, App};
use std::{
    cell::RefCell,
    collections::VecDeque,
    io::BufWriter,
    mem::zeroed,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{
            Controls::DRAWITEMSTRUCT,
            HiDpi::*,
            Input::KeyboardAndMouse::{GetFocus, VK_ESCAPE, VK_RETURN},
            Shell::{NIM_ADD, NIM_DELETE, NIM_MODIFY},
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: *const u16 = w!("LaptopPowerWindow");
const REFLOW: u32 = 180;
const STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;

const POLL: u32 = 51;
const DATA: u32 = 52;
const DISPLAY_CHANGED: u32 = 53;
const RELOAD: u32 = 54;
const RECREATE_TRAY: u32 = 55;
const CLOSE: u32 = 56;
const TRAY_RETRY: usize = 57;
const WAKE: u32 = 181;
type Journal = Arc<Mutex<crate::history::Journal>>;
thread_local! {
    static JOURNAL: RefCell<Option<Journal>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    static DEFERRED: RefCell<VecDeque<WPARAM>> = const { RefCell::new(VecDeque::new()) };
}

fn flush_readings() {
    JOURNAL.with_borrow(|slot| {
        if let Some(j) = slot {
            if let Ok(mut log) = j.lock() {
                log.flush();
            }
        }
    });
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if matches!(msg, WM_COMMAND | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX) {
        if let Some(result) = finder::notify(hwnd, msg, wp, lp, view_dark()) {
            return result;
        }
    }
    let send = |id: u32| {
        PostMessageW(hwnd, ACTION, id as usize, 0);
    };
    match msg {
        WM_PAINT => paint(hwnd),
        WM_QUERYENDSESSION => {
            flush_readings();
            return 1;
        }
        WM_ENDSESSION if wp != 0 => flush_readings(),
        WM_POWERBROADCAST if wp == PBT_APMSUSPEND as usize => {
            crate::sleep::suspended();
            flush_readings();
            return 1;
        }
        WM_POWERBROADCAST if wp == PBT_APMRESUMEAUTOMATIC as usize => {
            crate::sleep::resumed();
            send(WAKE);
            return 1;
        }
        WM_LBUTTONDOWN if web::fallback_active() => {
            let viewport =
                crate::viewport::Viewport::read(hwnd, window_scale(hwnd, GetDpiForWindow(hwnd)));
            if let Some((x, y)) = viewport.point(lp) {
                if (85..217).contains(&y) && (22..834).contains(&x) {
                    match (x - 22) / 206 {
                        0 => send(POWER_CARD),
                        3 => send(CHIP_CARD),
                        _ => (),
                    }
                }
                if (107..=807).contains(&x) && (175..=367).contains(&y) {
                    send(POINT_AT + (x - 107) as u32);
                }
            }
        }
        WM_ERASEBKGND => return 1,
        WM_DRAWITEM if lp != 0 => {
            draw_button(&*(lp as *const DRAWITEMSTRUCT));
            return 1;
        }
        WM_COMMAND if lp != 0 && wp >> 16 == 0 => send(wp as u32),
        TRAY => match lp as u32 {
            WM_LBUTTONUP => send(OPEN),
            WM_RBUTTONUP | WM_CONTEXTMENU => send(QUICK),
            _ => (),
        },
        WM_TIMER if wp == TRAY_RETRY => send(RECREATE_TRAY),
        WM_TIMER => send(wp as u32),
        WM_DISPLAYCHANGE => send(DISPLAY_CHANGED),
        WM_SETTINGCHANGE | WM_THEMECHANGED => send(RELOAD),
        WM_CLOSE => {
            EndMenu();
            send(CLOSE);
        }
        // A popup runs a nested message loop. Don't lose requests to
        // open or stop the resident program while that loop owns input.
        ACTION if wp as u32 == QUICK => {
            EndMenu();
        }
        ACTION if matches!(wp as u32, OPEN | HIDE | CLOSE | QUIT | RECREATE_TRAY) => {
            DEFERRED.with_borrow_mut(|pending| pending.push_back(wp));
            EndMenu();
        }
        WM_GETMINMAXINFO => {
            let m = &mut *(lp as *mut MINMAXINFO);
            let scale = window_scale(hwnd, GetDpiForWindow(hwnd)).min(108);
            let (w, h) = size((scale * 4 / 5).max(64));
            m.ptMinTrackSize = POINT { x: w, y: h };
            return 0;
        }
        WM_SIZE if wp == SIZE_MINIMIZED as usize => send(HIDE),
        WM_SIZE if web::active() => web::resize(hwnd),
        WM_SIZE => send(REFLOW),
        _ if msg != 0 && TASKBAR_CREATED.with(|&m| m == msg) => send(RECREATE_TRAY),
        WM_DPICHANGED => {
            let rect = &*(lp as *const RECT);
            let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
            SetWindowPos(
                hwnd,
                null_mut(),
                rect.left,
                rect.top,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            send(RELOAD);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

unsafe fn size(dpi: i32) -> (i32, i32) {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: px(WIDTH + crate::viewport::NAV, dpi),
        bottom: px(HEIGHT + crate::viewport::TOP, dpi),
    };
    AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi as u32);
    (r.right - r.left, r.bottom - r.top)
}
unsafe fn work(hwnd: HWND) -> RECT {
    let h = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
    let mut info: MONITORINFO = zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(h, &mut info);
    info.rcWork
}
unsafe fn window_scale(hwnd: HWND, dpi: u32) -> i32 {
    let area = work(hwnd);
    let max_x = (area.right - area.left - 24) * 96 / (WIDTH + crate::viewport::NAV);
    let max_y = (area.bottom - area.top - 96) * 96 / (HEIGHT + crate::viewport::TOP);
    (dpi as i32).min(max_x).min(max_y).max(72)
}

// The interval belongs to the worker. Native menus and modal file dialogs
// can run their own message loop without interrupting power sampling.
struct Worker {
    request: Sender<(u32, bool, bool)>,
    data: Receiver<(Sample, bool)>,
    stopped: Receiver<()>,
}
impl Worker {
    fn start(hwnd: HWND, e: &mut App) -> Self {
        let isolated = e.live_preview;
        let journal = if isolated {
            None
        } else {
            match crate::history::Journal::open(
                Prefs::path().parent().unwrap(),
                now(),
                crate::history::utc(),
            ) {
                Ok((log, history)) => {
                    e.recover(history);
                    Some(Arc::new(Mutex::new(log)))
                }
                Err(_) => {
                    e.storage_failed = true;
                    None
                }
            }
        };
        JOURNAL.with_borrow_mut(|slot| *slot = journal.clone());
        use std::time::{Duration, Instant};
        let (request, input) = mpsc::channel::<(u32, bool, bool)>();
        let (output, data) = mpsc::sync_channel(256);
        let addr = hwnd as usize;
        let (done, stopped) = mpsc::channel();
        std::thread::spawn(move || {
            // Dropping the sender also signals early returns and sensor errors.
            let _done = done;
            let mut sensors = Sensors::new();
            let mut sleep = crate::sleep::Tracker::default();
            let Ok((mut seconds, mut active, _)) = input.recv() else {
                return;
            };
            let mut last = Instant::now();
            let mut immediate = true;
            loop {
                if !immediate {
                    let wait = Duration::from_secs(seconds as u64).saturating_sub(last.elapsed());
                    match input.recv_timeout(wait) {
                        Ok((period, apps, now)) => {
                            immediate = now || (apps && !active);
                            if active && !apps {
                                sensors.stop_processes();
                            }
                            active = apps;
                            seconds = period;
                            continue;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => (),
                    }
                }
                immediate = false;
                last = Instant::now();
                let mut sample = sensors.sample(active);
                sleep.observe(&mut sample);
                let failed = !isolated
                    && journal.as_ref().is_none_or(|journal| {
                        let Ok(mut log) = journal.lock() else {
                            return true;
                        };
                        log.observe(&mut sample, crate::history::utc());
                        log.failed
                    });
                if output.send((sample, failed)).is_err() {
                    break;
                }
                unsafe {
                    PostMessageW(addr as HWND, ACTION, DATA as usize, 0);
                }
            }
        });
        Self {
            request,
            data,
            stopped,
        }
    }
    fn finish(self) {
        drop(self.request);
        drop(self.data);
        // A stalled device query must not prevent flushing previously observed samples.
        let _ = self.stopped.recv_timeout(std::time::Duration::from_secs(2));
        flush_readings();
        JOURNAL.with_borrow_mut(|slot| *slot = None);
    }
}
#[cfg(test)]
pub(crate) fn preview_sample(hwnd: HWND, app: &mut App) {
    assert!(app.live_preview && app.demo);
    let worker = Worker::start(hwnd, app);
    worker.request.send((5, false, true)).unwrap();
    let (sample, failed) = worker
        .data
        .recv_timeout(std::time::Duration::from_secs(12))
        .unwrap();
    app.storage_failed = failed;
    app.push(sample);
    assert!(JOURNAL.with_borrow(Option::is_none));
    worker.finish();
}

unsafe fn error(hwnd: HWND, l: Lang, msg: &str) {
    MessageBoxW(
        hwnd,
        wide(msg).as_ptr(),
        wide(l.title()).as_ptr(),
        MB_OK | MB_ICONWARNING,
    );
}
unsafe fn menu(hwnd: HWND, e: &App, id: u32) -> u32 {
    let l = e.prefs.lang;
    let t = |a, b| l.t(a, b);
    let menu = Menu::new();
    if id == SELECT {
        for (i, m) in Series::list(e.chart_last()).iter().enumerate() {
            menu.item(
                SERIES + i as u32,
                &m.name(l, e.chart_last()),
                *m == e.metric(),
            );
        }
    } else if id == DRIVE {
        for d in &e.last().disks {
            menu.item(
                DISK + d.index,
                &format!("{}   {}", d.letter, d.name),
                e.drive().is_some_and(|v| v.index == d.index),
            );
        }
    } else {
        menu.item(OPEN, t("Otevřít přehled", "Show overview"), false);
        menu.item(CHART, t("Historie", "History"), false);
        menu.item(
            EXPORT,
            t("Exportovat měření do CSV", "Export readings to CSV"),
            false,
        );
        menu.line();
        menu.item(
            STARTUP,
            t("Spouštět s Windows", "Start with Windows"),
            e.startup,
        );
        menu.item(
            MINIMIZE,
            t("Při zavření skrýt do lišty", "Close to tray"),
            e.prefs.hide,
        );
        menu.item(SETTINGS, t("Nastavení", "Settings"), false);
        menu.line();
        menu.item(QUIT, t("Ukončit", "Exit"), false);
    }
    menu.show(hwnd, (id != QUICK).then(|| GetDlgItem(hwnd, id as i32)))
}

fn question(hwnd: HWND, l: Lang, text: &str) -> bool {
    unsafe {
        MessageBoxW(
            hwnd,
            wide(text).as_ptr(),
            wide(l.title()).as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
        ) == IDYES
    }
}
fn test_action(hwnd: HWND, e: &mut App, id: u32) -> Result<(), Issue> {
    use crate::trials::{Source, Trial, LENGTHS};
    let l = e.prefs.lang;
    let t = |a, b| l.t(a, b);
    let anchor = || (!web::active()).then(|| unsafe { GetDlgItem(hwnd, id as i32) });
    if e.bench.locked {
        return Err(Issue::Unreadable);
    }
    let b = &mut e.bench;
    match id {
        TEST_LENGTH => {
            let m = Menu::new();
            for (i, n) in LENGTHS.iter().enumerate() {
                m.item(i as u32 + 1, &format!("{n} min"), b.duration == i);
            }
            let k = m.show(hwnd, anchor()) as usize;
            if k > 0 && k <= LENGTHS.len() {
                b.duration = k - 1;
                b.notice = None;
            }
        }
        TEST_GO if b.run.is_some() => {
            b.run = None;
            b.notice = Some(Issue::Cancelled);
        }
        TEST_GO => {
            let Some(s) = e.history.back() else {
                return Err(Issue::Missing);
            };
            let src = Source::from_sample(s).ok_or(Issue::Missing)?;
            let initial = format!("Test {}", s.stamp.get(11..19).unwrap_or_default());
            if let Some(name) = ask_name(hwnd, l, &initial) {
                let time = if e.demo { s.at } else { now() };
                b.start(name, src, time);
            }
        }
        TEST_RECENT | TEST_FILE => {
            let (mut value, initial) = if id == TEST_RECENT {
                let trial = Trial::measure(&e.history, b.seconds())?;
                let initial = format!("Test {}", trial.end.get(11..19).unwrap_or_default());
                (trial, initial)
            } else {
                let Some(path) = csv_dialog(hwnd, "LaptopPower", true) else {
                    return Ok(());
                };
                let file = match crate::recording::Recording::open(&path) {
                    Ok(file) => file,
                    Err(problem) => {
                        file_error(hwnd, l, problem);
                        return Ok(());
                    }
                };
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                (Trial::from_csv(&file.history)?, name)
            };
            if let Some(name) = ask_name(hwnd, l, &initial) {
                value.name = name;
                b.add(value)?;
            }
        }
        TEST_SWAP => b.update(|book| book.slots.swap(0, 1))?,
        TEST_A | TEST_B => {
            let slot = (id - TEST_A) as usize;
            let menu = Menu::new();
            let index = b.book.slots[slot];
            if index.is_some() {
                menu.item(1, t("Přejmenovat…", "Rename…"), false);
                menu.item(2, t("Odstranit test…", "Delete test…"), false);
                menu.line();
            }
            for (i, v) in b.book.entries.iter().enumerate().rev() {
                menu.item(
                    3 + i as u32,
                    &format!(
                        "{}   ·   {}   ·   {}",
                        v.name,
                        v.source.label(l),
                        v.caption()
                    ),
                    index == Some(i),
                );
            }
            match menu.show(hwnd, anchor()) {
                0 => (),
                1 => {
                    if let Some(i) = index {
                        if let Some(name) = ask_name(hwnd, l, &b.book.entries[i].name) {
                            b.update(|book| book.entries[i].name = name)?;
                        }
                    }
                }
                2 => {
                    if let Some(i) = index {
                        let prompt = format!(
                            "{} „{}“?",
                            t("Odstranit uložený test", "Delete saved test"),
                            b.book.entries[i].name
                        );
                        if question(hwnd, l, &prompt) {
                            b.update(|book| book.remove(slot))?;
                        }
                    }
                }
                n => b.update(|book| book.select(slot, (n - 3) as usize))?,
            }
        }
        _ => (),
    }
    Ok(())
}
fn file_error(hwnd: HWND, l: Lang, problem: crate::recording::Problem) {
    use crate::recording::Problem;
    let t = |a, b| l.t(a, b);
    let msg = match problem {
        Problem::Read => t(
            "Soubor nelze přečíst. Vyberte CSV v kódování UTF-8.",
            "Cannot read the file. Choose a UTF-8 CSV.",
        )
        .into(),
        Problem::Schema => t(
            "Vyberte CSV s měřením. Souhrny testů a stavů SSD nemají časovou osu.",
            "Choose a session CSV. Test and SSD summaries have no sample timeline.",
        )
        .into(),
        Problem::Row(n) => format!(
            "{} {n}.",
            t("Neplatné měření na řádku", "Invalid measurement on line")
        ),
        Problem::TooLarge => t(
            "Limit záznamu je 6 hodin, 20 000 vzorků a 16 MB.",
            "The limit is 6 hours, 20,000 samples and 16 MB.",
        )
        .into(),
    };
    unsafe {
        error(hwnd, l, &msg);
    }
}

fn export(path: PathBuf, e: &App, page: u32) -> std::io::Result<()> {
    use std::{fs, io::Write};
    let temp = path.with_extension(format!("csv.{}.tmp", std::process::id()));
    let file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| {
        let mut buf = BufWriter::new(file);
        if page == TESTS {
            e.bench.book.csv(&mut buf)?;
        } else if page == SSD {
            e.times.csv(e.last(), e.time(), &mut buf)?;
        } else {
            let source = if page == CHART && e.reviewing_previous {
                e.chart_history()
            } else {
                &e.history
            };
            csv(source, &mut buf)?;
        }
        buf.flush()?;
        buf.get_ref().sync_all()?;
        drop(buf);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
unsafe fn refresh_tray(hwnd: HWND, op: u32, e: &App, last: &mut String) {
    let tip = e.tip();
    if op == NIM_MODIFY && tip == *last {
        return;
    }
    if tray(hwnd, op, &tip) {
        *last = tip;
        KillTimer(hwnd, TRAY_RETRY);
    } else {
        last.clear();
        SetTimer(hwnd, TRAY_RETRY, 2000, None);
    }
}

unsafe fn render(hwnd: HWND, e: &App) {
    if web::active() {
        if web::ready() {
            web::send(dashboard::snapshot(e));
        }
        crate::view::caption(hwnd, e);
    } else if web::fallback_active() {
        refresh(hwnd, e, window_scale(hwnd, GetDpiForWindow(hwnd)));
    }
}

unsafe fn release_dashboard(hwnd: HWND) {
    web::close();
    discard_native(hwnd);
}

unsafe fn events(hwnd: HWND, e: &mut App, native_demo: bool) {
    let _apartment = web::Apartment::enter();
    let mut last_tip = String::new();
    let worker = (!e.demo || e.live_preview).then(|| Worker::start(hwnd, e));
    let schedule = |e: &App, immediate: bool| {
        if let Some(worker) = &worker {
            let visible = IsWindowVisible(hwnd) != 0;
            let _ = worker.request.send((
                e.prefs.seconds(visible),
                visible && e.page == APPS,
                immediate,
            ));
        }
    };
    if !e.demo {
        refresh_tray(hwnd, NIM_ADD, e, &mut last_tip);
    }
    schedule(e, true);
    let mut m: MSG = zeroed();
    let mut finder = None;
    'main: loop {
        if let Some(command) = DEFERRED.with_borrow_mut(VecDeque::pop_front) {
            m.hwnd = hwnd;
            m.message = ACTION;
            m.wParam = command;
        } else if GetMessageW(&mut m, null_mut(), 0, 0) <= 0 {
            break;
        }
        if let Some(action) = finder::Finder::<u32>::route(&mut finder, &m) {
            if let Some(id) = action {
                PostMessageW(hwnd, ACTION, id as usize, 0);
            }
            continue;
        }
        if web::fallback_active()
            && (finder::shortcut(&m)
                || (m.message == ACTION && m.hwnd == hwnd && m.wParam == FIND as usize))
        {
            finder = finder::Finder::open(hwnd, e.prefs.lang == Lang::Cs, commands(e));
            continue;
        }
        if m.message == ACTION && matches!(m.wParam as u32, HIDE | CLOSE | REFLOW | QUIT) {
            finder = None;
        }
        if m.message != ACTION || m.hwnd != hwnd {
            if web::active() && m.hwnd != hwnd {
                TranslateMessage(&m);
                DispatchMessageW(&m);
                continue;
            }
            if m.message == WM_KEYDOWN && m.wParam == VK_RETURN as usize {
                let focus = GetFocus();
                if !focus.is_null() && GetParent(focus) == hwnd {
                    PostMessageW(focus, BM_CLICK, 0, 0);
                    continue;
                }
            }
            if m.message == WM_KEYDOWN && m.wParam == VK_ESCAPE as usize {
                PostMessageW(hwnd, ACTION, HIDE as usize, 0);
                continue;
            }
            if IsDialogMessageW(hwnd, &m) == 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            continue;
        }
        let mut id = m.wParam as u32;
        let l = e.prefs.lang;
        let t = |a, b| l.t(a, b);
        if id == TO_CHART {
            e.close_recording();
            e.chart_metric(
                if e.home_chip
                    .unwrap_or(!matches!(e.last().mode, Mode::Battery | Mode::Charging))
                {
                    Series::Chip
                } else if e.last().mode == Mode::Charging {
                    Series::Charge
                } else {
                    Series::Draw
                },
            );
            id = CHART;
        }
        id = match id {
            TO_TESTS => TESTS,
            TO_APPS => APPS,
            _ => id,
        };
        let from_tray = id == QUICK;
        if matches!(id, QUICK | SETTINGS) && !e.demo {
            e.startup = startup();
        }
        if matches!(id, SELECT | DRIVE | QUICK) {
            id = menu(hwnd, e, id);
        }
        if id == web::TIMEOUT as u32 {
            web::expire(hwnd);
            continue;
        }
        if id == web::FAILED {
            if web::current(m.lParam as u64) {
                web::fail(hwnd);
            }
            continue;
        }
        if id == web::REFRESH {
            if IsWindowVisible(hwnd) != 0 {
                render(hwnd, e);
            }
            continue;
        }
        if id == REFLOW {
            if IsWindowVisible(hwnd) != 0 {
                render(hwnd, e);
            }
            continue;
        }
        let mut save = false;
        let mut sampled = false;
        let old_mode = e.last().mode;
        let storage_failed = e.storage_failed;
        let running_test = e.bench.run.is_some();
        match id {
            0 => continue,
            DATA => (),
            WAKE => {
                if now() - e.last().at > GAP {
                    schedule(e, true);
                }
                continue;
            }
            POLL => {
                let Some(pipe) = &mut e.pipe else {
                    continue;
                };
                let now = now();
                let last = e.history.back().unwrap_or(&e.empty);
                let result = pipe.poll(|line| e.times.event(line, last, now));
                if let Err(rc) = result {
                    e.pipe = None;
                    KillTimer(hwnd, POLL as usize);
                    e.times.stop(now);
                    error(
                        hwnd,
                        l,
                        &format!(
                            "{} ({rc})",
                            t(
                                "Měření StorPort se přerušilo.",
                                "StorPort tracking interrupted."
                            )
                        ),
                    );
                }
                if e.page != SSD {
                    continue;
                }
            }
            QUIT | CLOSE if e.bench.run.is_some() && (id == QUIT || !e.prefs.hide) && !e.demo => {
                if question(
                    hwnd,
                    l,
                    t(
                        "Ukončit aplikaci a zrušit probíhající test?",
                        "Exit and cancel the running test?",
                    ),
                ) {
                    break 'main;
                }
            }
            QUIT => break 'main,
            CLOSE if !e.prefs.hide || e.demo => break 'main,
            HIDE | CLOSE | TRAY_HIDE => {
                if !e.demo {
                    e.activity.clear();
                }
                if e.demo {
                    continue;
                }
                ShowWindow(hwnd, SW_HIDE);
                release_dashboard(hwnd);
                schedule(e, false);
                continue;
            }
            OPEN | HOME..=SETTINGS | APPS | TESTS => {
                let was_apps = e.page == APPS;
                if id != OPEN || from_tray {
                    e.page = if id == OPEN { HOME } else { id };
                }
                if (!e.demo || e.live_preview) && was_apps != (e.page == APPS) {
                    e.activity.clear();
                    if IsWindowVisible(hwnd) != 0 {
                        schedule(e, false);
                    }
                }
                if id == OPEN || from_tray {
                    let hidden = IsWindowVisible(hwnd) == 0;
                    if hidden && native_demo {
                        web::use_native();
                    } else if hidden {
                        let dir = Prefs::path().with_file_name(if e.demo {
                            "WebViewDemo"
                        } else {
                            "WebView"
                        });
                        web::open(hwnd, &dir, dashboard::html(), dashboard::command);
                    }
                    render(hwnd, e);
                    if IsIconic(hwnd) != 0 {
                        ShowWindow(hwnd, SW_RESTORE);
                    } else if IsWindowVisible(hwnd) == 0 {
                        ShowWindow(hwnd, SW_SHOW);
                    }
                    if IsWindowVisible(hwnd) == 0 {
                        ShowWindow(hwnd, SW_SHOWNORMAL);
                    }
                    SetForegroundWindow(hwnd);
                    if hidden {
                        schedule(e, !e.history.is_empty() && now() - e.last().at >= 2.);
                    }
                }
            }
            BY_CPU..=BY_IO => {
                e.activity.sort = (id - BY_CPU) as usize;
                e.activity.page = 0;
            }
            LIVE | AVERAGE => {
                e.activity.average = id == AVERAGE;
                e.activity.page = 0;
            }
            PREVIOUS => e.activity.page = e.activity.page.saturating_sub(1),
            FORWARD => e.activity.page += 1,
            TEST_LENGTH..=TEST_SWAP if e.page == TESTS => {
                if let Err(issue) = test_action(hwnd, e, id) {
                    e.bench.notice = Some(issue);
                }
                if id == TEST_GO && e.bench.run.is_some() {
                    schedule(e, true);
                }
            }
            COMPARE => {
                if e.reference.take().is_none() {
                    e.reference = Reference::new(&e.history);
                }
            }
            NEXT => {
                e.offset += 2;
                if e.offset >= e.last().disks.len() {
                    e.offset = 0;
                }
            }
            PREVIOUS_CHART if e.page == CHART && e.previous.is_some() => {
                e.file = e.previous.take();
                e.reviewing_previous = true;
                e.pin = None;
            }
            OPEN_FILE if e.page == CHART => {
                if let Some(path) = csv_dialog(hwnd, "LaptopPower", true) {
                    use crate::recording::Recording;
                    match Recording::open(&path) {
                        Ok(file) => {
                            e.close_recording();
                            e.file = Some(file);
                        }
                        Err(problem) => file_error(hwnd, l, problem),
                    }
                }
            }
            FULL => {
                if let Some(file) = &mut e.file {
                    e.pin = None;
                    file.range = RANGES.len();
                }
            }
            BACK_LIVE => e.close_recording(),
            POWER_CARD | CHIP_CARD if e.page == HOME => e.home_chip = Some(id == CHIP_CARD),
            RANGE..=22 if e.page == HOME => {
                e.prefs.range = (id - RANGE) as usize;
                save = true;
            }
            RANGE..=22 => {
                let range = (id - RANGE) as usize;
                e.pin = None;
                if let Some(f) = &mut e.file {
                    f.range = range;
                } else {
                    e.prefs.range = range;
                    save = true;
                }
            }
            SERIES..=999 => {
                if let Some(&m) = Series::list(e.chart_last()).get((id - SERIES) as usize) {
                    e.chart_metric(m);
                }
            }
            INSPECT | POINT_AT..=200700 if e.page == CHART => {
                if id == INSPECT && e.pin.is_some() {
                    e.pin = None;
                } else {
                    let selected = crate::recording::pick(
                        e.chart_history(),
                        e.metric(),
                        e.chart_seconds(),
                        (id >= POINT_AT).then(|| id - POINT_AT),
                    );
                    e.pin = selected;
                }
            }
            POINT_AT.. => continue,
            DISK.. => {
                e.disk = Some(id - DISK);
                e.fpage = 0;
            }
            RESET => {
                e.times.reset(e.time());
                e.fpage = 0;
            }
            F_NEXT => e.fpage += 1,
            TRACE if !e.demo => {
                if e.pipe.take().is_some() {
                    KillTimer(hwnd, POLL as usize);
                    e.times.stop(now());
                } else if e.drive().is_some_and(|d| d.port.is_some()) {
                    match Pipe::start(hwnd) {
                        Ok(pipe) => {
                            e.pipe = Some(pipe);
                            SetTimer(hwnd, POLL as usize, 1000, None);
                        }
                        Err(rc) => error(
                            hwnd,
                            l,
                            &format!(
                                "{} ({rc})",
                                t("Měření se nespustilo.", "Tracking did not start.")
                            ),
                        ),
                    }
                }
            }
            CS | EN => {
                e.prefs.lang = if id == CS { Lang::Cs } else { Lang::En };
                save = true;
            }
            THEME..=34 => {
                e.prefs.theme =
                    [Theme::Blue, Theme::Light, Theme::Dark, Theme::System][(id - THEME) as usize];
                save = true;
            }
            SPEED..=38 => {
                e.prefs.interval = (id - SPEED) as usize;
                save = true;
                schedule(e, false);
            }
            MINIMIZE => {
                e.prefs.hide = !e.prefs.hide;
                save = true;
            }
            STARTUP => {
                if e.demo || set_startup(!e.startup).is_ok() {
                    e.startup = !e.startup;
                } else {
                    error(
                        hwnd,
                        l,
                        t("Nelze změnit spouštění.", "Could not change startup."),
                    );
                }
            }
            EXPORT => {
                let page = if from_tray { HOME } else { e.page };
                let prefix = match page {
                    SSD => "SSD",
                    TESTS => "LaptopPower-Tests",
                    _ => "LaptopPower",
                };
                if let Some(path) = csv_dialog(hwnd, prefix, false) {
                    if export(path, e, page).is_err() {
                        error(hwnd,l,t("Soubor nelze uložit. Zkontrolujte přístup nebo zavřete otevřený soubor.","Could not save. Check permissions or close the file."));
                    }
                }
            }
            HELP | RESMON | HWINFO if !e.demo || e.live_preview => {
                let system =
                    PathBuf::from(std::env::var_os("WINDIR").unwrap_or_default()).join("System32");
                let path = match id {
                    RESMON => system.join("resmon.exe"),
                    HWINFO => crate::hwinfo(),
                    _ => system.join("notepad.exe"),
                };
                let args = if id == HELP {
                    let guide = std::env::current_exe()
                        .unwrap_or_default()
                        .with_file_name("User Guide.txt");
                    format!("\"{}\"", guide.display())
                } else {
                    String::new()
                };
                if !launch(hwnd, &path, &args) {
                    error(
                        hwnd,
                        l,
                        t("Nástroj nelze spustit.", "Could not open this tool."),
                    );
                }
            }
            RECREATE_TRAY if !e.demo => refresh_tray(hwnd, NIM_ADD, e, &mut last_tip),
            DISPLAY_CHANGED => {
                last_tip.clear();
                if IsZoomed(hwnd) != 0 || !MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL).is_null()
                {
                    if IsWindowVisible(hwnd) != 0 {
                        render(hwnd, e);
                    }
                    continue;
                }
                let scale = window_scale(hwnd, GetDpiForWindow(hwnd));
                let (w, h) = size(scale);
                let r = work(hwnd);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    (r.left + r.right - w) / 2,
                    (r.top + r.bottom - h) / 2,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            RELOAD => {
                crate::shell::invalidate_theme();
                window_icons(hwnd, GetDpiForWindow(hwnd));
                if !e.demo {
                    last_tip.clear();
                    refresh_tray(hwnd, NIM_MODIFY, e, &mut last_tip);
                }
            }
            _ => continue,
        }
        // A modal dialog may already have dispatched the worker's notification.
        // Drain any queued samples as soon as the user returns.
        if let Some(worker) = &worker {
            while let Ok((s, failed)) = worker.data.try_recv() {
                e.storage_failed = failed;
                e.push(s);
                sampled = true;
            }
            if sampled {
                if IsWindowVisible(hwnd) == 0 {
                    e.activity.clear();
                }
                if !e.demo {
                    refresh_tray(hwnd, NIM_MODIFY, e, &mut last_tip);
                }
            }
        }
        // A previous message may already have drained this sample.
        if id == DATA && !sampled {
            continue;
        }
        // Static panels need no data transfer on a routine measurement.
        if id == DATA
            && web::ready()
            && !running_test
            && old_mode == e.last().mode
            && storage_failed == e.storage_failed
            && (matches!(e.page, TESTS | SETTINGS) || (e.page == CHART && e.file.is_some()))
        {
            continue;
        }
        if save && !e.demo {
            if e.prefs.save().is_err() {
                error(
                    hwnd,
                    l,
                    t(
                        "Nastavení se nepodařilo uložit.",
                        "Settings could not be saved.",
                    ),
                );
            }
            refresh_tray(hwnd, NIM_MODIFY, e, &mut last_tip);
        }
        if IsWindowVisible(hwnd) != 0 {
            render(hwnd, e);
        }
    }
    if !e.demo {
        KillTimer(hwnd, TRAY_RETRY);
        tray(hwnd, NIM_DELETE, "");
    }
    e.pipe = None;
    if let Some(worker) = worker {
        worker.finish();
    }
    release_dashboard(hwnd);
    DestroyWindow(hwnd);
}
pub unsafe fn run(arg: &str) {
    let preview = matches!(arg, "--demo" | "--demo-native" | "--preview");
    let action = match arg {
        "--stop" | "--remove" => QUIT,
        "--tray" => 0,
        _ => OPEN,
    };
    let mut single = null_mut();
    if !preview {
        single = CreateMutexW(null(), 1, w!("Local\\LaptopPower_Main"));
        if single.is_null() {
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            for _ in 0..60 {
                let other = FindWindowW(CLASS, null());
                if !other.is_null() {
                    if action != 0 {
                        PostMessageW(other, ACTION, action as usize, 0);
                    }
                    break;
                }
                Sleep(50);
            }
            if action == QUIT {
                WaitForSingleObject(single, 8000);
            }
            CloseHandle(single);
            return;
        }
        if action == QUIT {
            CloseHandle(single);
            return;
        }
    }
    let mut app = if arg == "--preview" {
        App::preview()
    } else {
        App::new(preview)
    };
    let class = if preview {
        w!("LaptopPowerPreview")
    } else {
        CLASS
    };
    let instance = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(procedure);
    wc.hInstance = instance;
    wc.hIcon = icon(GetSystemMetricsForDpi(SM_CXICON, GetDpiForSystem()));
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.lpszClassName = class;
    if RegisterClassW(&wc) == 0 {
        return;
    }
    let (width, height) = size(window_scale(null_mut(), GetDpiForSystem()));
    let area = work(null_mut());
    let hwnd = CreateWindowExW(
        0,
        class,
        wide(app.prefs.lang.title()).as_ptr(),
        STYLE,
        area.left + (area.right - area.left - width) / 2,
        area.top + (area.bottom - area.top - height) / 2,
        width,
        height,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return;
    }

    window_icons(hwnd, GetDpiForWindow(hwnd));
    if action != 0 {
        PostMessageW(hwnd, ACTION, action as usize, 0);
    }
    events(hwnd, &mut app, arg == "--demo-native");
    if !preview {
        ReleaseMutex(single);
        CloseHandle(single);
    }
}

#[cfg(test)]
#[test]
fn hidden_surface_does_not_stack_native_controls() {
    unsafe {
        // A hidden top-level window still keeps WS_VISIBLE on its children.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("Surface test"),
            WS_POPUP,
            0,
            0,
            1050,
            760,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!hwnd.is_null());
        check_fallback_cycle(hwnd);
        DestroyWindow(hwnd);
    }
}

#[cfg(test)]
pub(crate) unsafe fn check_fallback_cycle(hwnd: HWND) {
    let search = || GetDlgItem(hwnd, FIND as i32);

    let e = App::new(true);
    // Display notifications can reach the resident app before its first open.
    render(hwnd, &e);
    assert!(
        search().is_null(),
        "hidden display refresh created a native overlay"
    );
    for _ in 0..2 {
        web::use_native();
        render(hwnd, &e);
        assert!(!search().is_null());
        release_dashboard(hwnd);
        render(hwnd, &e);
        assert!(search().is_null());
    }
}
