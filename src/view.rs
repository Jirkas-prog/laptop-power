use std::{cell::RefCell, mem::zeroed, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::{Controls::*, WindowsAndMessaging::*},
    },
};

use crate::{
    data::*,
    sensors::*,
    shell::{system_dark, wide},
    App,
};
pub const WIDTH: i32 = 856;
pub const HEIGHT: i32 = 640;
pub const HOME: u32 = 10;
pub const CHART: u32 = 11;
pub const SSD: u32 = 12;
pub const SETTINGS: u32 = 13;
pub const EXPORT: u32 = 14;
pub const HELP: u32 = 15;
pub const COMPARE: u32 = 16;
pub const NEXT: u32 = 17;
pub const SELECT: u32 = 18;
pub const RANGE: u32 = 19;
pub const DRIVE: u32 = 23;
pub const TRACE: u32 = 24;
pub const RESET: u32 = 25;
pub const F_NEXT: u32 = 26;
pub const CS: u32 = 27;
pub const EN: u32 = 28;
pub const STARTUP: u32 = 29;
pub const MINIMIZE: u32 = 30;
pub const THEME: u32 = 31;
pub const SPEED: u32 = 35;
pub const RESMON: u32 = 39;
pub const HWINFO: u32 = 40;
pub const TRAY_HIDE: u32 = 41;
pub const APPS: u32 = 42;
pub const BY_CPU: u32 = 43;
pub const BY_GPU: u32 = 44;
pub const BY_IO: u32 = 45;
pub const LIVE: u32 = 46;
pub const AVERAGE: u32 = 47;
pub const PREVIOUS: u32 = 48;
pub const FORWARD: u32 = 49;
pub const PREVIOUS_CHART: u32 = 69;
pub const OPEN_FILE: u32 = 57;
pub const BACK_LIVE: u32 = 58;
pub const INSPECT: u32 = 59;
pub const FULL: u32 = 60;
pub const TESTS: u32 = 61;
pub const TEST_LENGTH: u32 = 62;
pub const TEST_GO: u32 = 63;
pub const TEST_RECENT: u32 = 64;
pub const TEST_FILE: u32 = 65;
pub const TEST_A: u32 = 66;
pub const TEST_B: u32 = 67;
pub const TEST_SWAP: u32 = 68;
pub const POINT_AT: u32 = 200000;
pub const SERIES: u32 = 100;
pub const DISK: u32 = 1000;
type Color = u32;
type Area = [i32; 4];
#[derive(Clone, Copy)]
struct Palette {
    bg: Color,
    blue: bool,
    header: Color,
    pressed: Color,
    indicator: Color,
    card: Color,
    ink: Color,
    muted: Color,
    line: Color,
    accent: Color,
    tint: Color,
    link: Color,
    dark: bool,
}
impl Palette {
    fn new(theme: Theme) -> Self {
        Self::resolve(theme, theme == Theme::System && system_dark())
    }
    fn resolve(theme: Theme, system: bool) -> Self {
        let dark = theme == Theme::Dark || (theme == Theme::System && system);
        if dark {
            Self {
                blue: true,
                header: 0x091d40,
                pressed: 0x205791,
                indicator: 0x8bc4ff,
                bg: 0x101621,
                card: 0x192333,
                ink: 0xf2f6ff,
                muted: 0xbdcde4,
                line: 0x435875,
                accent: 0x154989,
                tint: 0x233f60,
                link: 0x9fceff,
                dark,
            }
        } else {
            Self {
                blue: theme != Theme::Light,
                header: 0x0e459c,
                pressed: 0x104ca4,
                indicator: 0x155fd2,
                bg: if theme != Theme::Light {
                    0xe9f2ff
                } else {
                    0xf1f5fb
                },
                card: 0xffffff,
                ink: 0x112746,
                muted: 0x485f7e,
                line: 0xd6e0ef,
                accent: 0x155fd2,
                tint: 0xe6efff,
                link: 0x1157bb,
                dark,
            }
        }
    }
}

enum Item {
    Brand(Area),
    Line(Vec<(i32, i32)>, Color),
    Box(Area, i32, Color, Color),
    Label(Area, String, i32, i32, Color, u32),
}
#[derive(Clone, Copy)]
enum Style {
    Tab(bool),
    Primary,
    Normal,
    Disabled,
    Select,
    Quiet,
    Choice(bool),
    Switch(bool),
}
struct Button {
    id: u32,
    area: Area,
    caption: String,
    style: Style,
}
struct Frame {
    scale: i32,
    p: Palette,
    items: Vec<Item>,
    buttons: Vec<Button>,
}
thread_local! {static FRAME:RefCell<Option<Frame>>=const{RefCell::new(None)};}

impl Frame {
    fn panel(&mut self, area: Area) {
        self.items
            .push(Item::Box(area, 14, self.p.card, self.p.line));
    }
    fn fill(&mut self, area: Area, r: i32, color: Color) {
        self.items.push(Item::Box(area, r, color, color));
    }
    fn label(&mut self, area: Area, s: impl Into<String>, size: i32, weight: i32, color: Color) {
        self.items
            .push(Item::Label(area, s.into(), size, weight, color, DT_LEFT));
    }
    fn right(&mut self, area: Area, s: impl Into<String>, size: i32, color: Color) {
        self.items
            .push(Item::Label(area, s.into(), size, 500, color, DT_RIGHT));
    }
    fn button(&mut self, id: u32, area: Area, caption: impl Into<String>, style: Style) {
        self.buttons.push(Button {
            id,
            area,
            caption: caption.into(),
            style,
        });
    }

    fn compose(e: &App, scale: i32) -> Self {
        let p = Palette::new(e.prefs.theme);
        let mut f = Self {
            scale,
            p,
            items: Vec::new(),
            buttons: Vec::new(),
        };
        let l = e.prefs.lang;
        let t = |a, b| l.t(a, b);
        let s = e.last();
        f.fill([0, 0, WIDTH, HEIGHT], 0, p.bg);
        f.fill([0, 0, WIDTH, 76], 0, if p.blue { p.header } else { p.card });
        f.items.push(Item::Brand([23, 16, 44, 44]));
        f.label(
            [75, 13, 229, 31],
            l.title(),
            if l == Lang::Cs { 20 } else { 22 },
            700,
            if p.blue { 0xffffff } else { p.ink },
        );
        f.label(
            [76, 43, 222, 20],
            if e.demo {
                concat!("DEMO    /    ", env!("CARGO_PKG_VERSION"))
            } else {
                t("Měření v reálném čase", "Live power monitor")
            },
            13,
            400,
            if p.blue { 0xcadfff } else { p.muted },
        );
        for (i, title) in [
            t("Přehled", "Overview"),
            t("Aplikace", "Apps"),
            t("Historie", "History"),
            t("Testy", "Compare"),
            "SSD",
            t("Nastavení", "Settings"),
        ]
        .iter()
        .enumerate()
        {
            let id = [HOME, APPS, CHART, TESTS, SSD, SETTINGS][i];
            f.button(
                id,
                {
                    let (x, w) = [
                        (293, 87),
                        (383, 86),
                        (472, 88),
                        (563, 94),
                        (660, 66),
                        (729, 105),
                    ][i];
                    [x, 18, w, 40]
                },
                *title,
                Style::Tab(id == e.page),
            );
        }
        match e.page {
            APPS => f.activity(e),
            CHART => f.chart(e),
            TESTS => f.tests(e),
            SETTINGS => f.settings(e),
            SSD => f.ssd(e),
            _ => f.home(e),
        }
        f.panel([22, 566, 812, 54]);
        let opened = e.file.as_ref().filter(|_| e.page == CHART);
        let fresh = !s.stamp.is_empty();
        f.fill(
            [42, 589, 9, 9],
            5,
            if e.storage_failed {
                if p.dark {
                    0xffb169
                } else {
                    0xb04700
                }
            } else if opened.is_some() {
                p.link
            } else if fresh {
                if p.dark {
                    0x4bd8af
                } else {
                    0x008468
                }
            } else {
                p.muted
            },
        );
        let status = if e.storage_failed {
            t("Historie se neukládá", "History is not being saved").into()
        } else if let Some(run) = &e.bench.run {
            format!(
                "Test   {:.0} / {:.0} s   ·   {}",
                (e.time() - run.start).clamp(0., run.duration),
                run.duration,
                run.name
            )
        } else if e.page == TESTS
            && e.bench.notice.is_some_and(|n| {
                matches!(
                    n,
                    crate::trials::Issue::Done | crate::trials::Issue::Cancelled
                )
            })
        {
            e.bench.notice.unwrap().message(l).into()
        } else if let Some(recording) = opened {
            if e.reviewing_previous {
                format!("{} · {}", t("Minule", "Previous"), recording.name)
            } else {
                format!("CSV   ·   {}", recording.name)
            }
        } else if fresh {
            format!(
                "{}   ·   {} s   ·   {} {}",
                s.stamp.get(11..).unwrap_or_default(),
                e.prefs.seconds(true),
                e.history.len(),
                match e.history.len() {
                    1 => t("vzorek", "sample"),
                    2..=4 => t("vzorky", "samples"),
                    _ => t("vzorků", "samples"),
                }
            )
        } else {
            t("Načítám senzory…", "Reading sensors…").into()
        };
        f.label([61, 576, 286, 34], status, 14, 500, p.muted);
        f.button(
            HELP,
            [350, 576, 108, 34],
            t("Návod (EN)", "User guide"),
            Style::Quiet,
        );
        if e.page == CHART && e.reviewing_previous {
            f.button(
                EXPORT,
                [466, 576, 153, 34],
                t("Exportovat CSV", "Export CSV"),
                Style::Normal,
            );
        } else if e.page == CHART && e.previous.is_some() && opened.is_none() {
            f.button(
                PREVIOUS_CHART,
                [466, 576, 165, 34],
                t("Minulý graf", "Previous chart"),
                Style::Normal,
            );
        } else {
            f.button(
                TRAY_HIDE,
                [466, 576, if opened.is_some() { 153 } else { 165 }, 34],
                t("Skrýt do lišty", "Hide to tray"),
                Style::Normal,
            );
        }
        if opened.is_some() {
            f.button(
                BACK_LIVE,
                [628, 576, 189, 34],
                t("Zpět na živá data", "Back to live"),
                Style::Primary,
            );
        } else {
            f.button(
                EXPORT,
                [642, 576, 175, 34],
                if e.page == TESTS {
                    t("Export testů", "Export tests")
                } else if e.page == APPS {
                    t("Export měření", "Export readings")
                } else if e.page == SSD {
                    t("Export SSD do CSV", "Export SSD CSV")
                } else {
                    t("Exportovat CSV", "Export CSV")
                },
                if (e.page == TESTS && !e.bench.book.entries.is_empty())
                    || (e.page != TESTS && fresh)
                {
                    Style::Primary
                } else {
                    Style::Disabled
                },
            );
        }
        f
    }
    fn bar(&mut self, area: Area, v: Metric, color: Color) {
        let [x, y, w, h] = area;
        self.fill(area, h / 2, self.p.tint);
        let used = (w as f64 * v.unwrap_or_default().clamp(0., 100.) / 100.).round() as i32;
        if used > 0 {
            self.fill([x, y, used, h], h / 2, color);
        }
    }
    fn home(&mut self, e: &App) {
        let p = self.p;
        let l = e.prefs.lang;
        let t = |a, b| l.t(a, b);
        let s = e.last();
        let blue = if p.dark { 0x10386d } else { 0x1059bf };
        let pale = 0xd7e9ff;
        let white = 0xffffff;
        self.fill([22, 96, 405, 188], 14, blue);
        self.label([44, 110, 180, 25], l.mode(s), 16, 600, white);
        self.right(
            [221, 110, 184, 25],
            format!(
                "{}  /  {}",
                l.num(s.remaining, 1),
                l.unit(s.capacity, 1, "Wh")
            ),
            15,
            pale,
        );
        self.label(
            [43, 135, 156, 62],
            l.unit(s.percent, 0, "%"),
            43,
            700,
            white,
        );
        self.right(
            [196, 137, 209, 40],
            l.unit(s.discharge.or(s.charge), 2, "W"),
            29,
            white,
        );
        self.right(
            [184, 176, 221, 22],
            match s.mode {
                Mode::Battery => t("Odběr z baterie", "Battery draw"),
                Mode::Charging => t("Výkon nabíjení", "Charging power"),
                _ => t("Odběr ze sítě neznámý", "AC draw unavailable"),
            },
            14,
            pale,
        );
        self.fill(
            [45, 209, 359, 9],
            5,
            if p.dark { 0x335889 } else { 0x2466b5 },
        );
        if let Some(percent) = s.percent {
            self.fill([45, 209, (3.59 * percent).round() as i32, 9], 5, 0x9fe5ff);
        }
        let hint = match s.mode {
            Mode::Battery => runtime(&e.history)
                .map(|d| {
                    format!(
                        "{}  {d}     ·     {}  {}",
                        t("Výdrž", "Runtime"),
                        t("Průměr", "Mean"),
                        l.unit(stats(&e.history, Series::Draw, 180., true).mean(), 1, "W")
                    )
                })
                .unwrap_or_else(|| {
                    t(
                        "Odhad výdrže po 30 s souvislého měření",
                        "Runtime needs 30 s of continuous readings",
                    )
                    .into()
                }),
            Mode::Charging => t(
                "Nabíjení se nepočítá do spotřeby.",
                "Charge power is excluded from battery draw.",
            )
            .into(),
            Mode::Ac => t(
                "Odběr notebooku lze měřit na baterii.",
                "Unplug to measure total battery draw.",
            )
            .into(),
            _ => t("Čekám na údaje o baterii…", "Waiting for battery data…").into(),
        };
        self.label([45, 232, 364, 31], hint, 15, 500, white);
        self.panel([441, 96, 393, 188]);
        self.label(
            [463, 111, 200, 34],
            t("Příkon čipu", "Chip power"),
            20,
            650,
            p.ink,
        );
        self.right([662, 107, 150, 40], l.unit(s.apu, 2, "W"), 26, p.link);
        self.label(
            [464, 145, 346, 26],
            format!(
                "{}   {}    ·    GPU   {}",
                t("Jádra CPU", "CPU cores"),
                l.unit(s.cores, 2, "W"),
                l.unit(s.gpu_w, 2, "W")
            ),
            14,
            400,
            p.muted,
        );
        for (i, (name, n)) in [("CPU", s.cpu), ("GPU", s.gpu)].iter().enumerate() {
            let y = 183 + i as i32 * 42;
            self.label([464, y, 52, 30], *name, 15, 600, p.ink);
            self.bar(
                [518, y + 11, 213, 8],
                *n,
                if i == 0 {
                    p.indicator
                } else {
                    if p.dark {
                        0x5ddde9
                    } else {
                        0x007e98
                    }
                },
            );
            self.right([731, y, 80, 30], l.unit(*n, 1, "%"), 15, p.ink);
        }
        self.panel([22, 298, 812, 146]);
        self.label([44, 311, 230, 30], t("Disky", "Drives"), 20, 650, p.ink);
        if s.disks.len() > 2 {
            self.button(NEXT, [244, 308, 90, 31], t("Další", "Next"), Style::Normal);
        }
        for (x, w, title) in [
            (357, 178, t("Aktivita", "Activity")),
            (541, 128, t("Čtení", "Read")),
            (682, 129, t("Zápis", "Write")),
        ] {
            self.right([x, 312, w, 30], title, 14, p.muted);
        }
        if s.disks.is_empty() {
            self.label(
                [44, 363, 688, 36],
                t("Čekám na data disků…", "Waiting for disk counters…"),
                15,
                400,
                p.muted,
            );
        }
        for (i, d) in s.disks.iter().skip(e.offset).take(2).enumerate() {
            let y = 349 + 42 * i as i32;
            self.fill([43, y, 54, 31], 7, p.tint);
            self.label([56, y, 40, 31], &d.letter, 16, 700, p.link);
            self.label([110, y, 239, 31], &d.name, 15, 600, p.ink);
            self.bar([357, y + 12, 100, 7], d.active, p.indicator);
            self.right([458, y, 77, 31], l.unit(d.active, 1, "%"), 15, p.ink);
            self.right([542, y, 127, 31], l.unit(d.read, 2, "MB/s"), 15, p.ink);
            self.right([681, y, 130, 31], l.unit(d.write, 2, "MB/s"), 15, p.ink);
        }
        self.panel([22, 458, 812, 94]);
        let current = Reference::new(&e.history);
        let metric = if s.mode == Mode::Battery {
            Series::Draw
        } else {
            Series::Chip
        };
        let label = metric.name(l, s);
        let sec = stats(&e.history, metric, 180., true).elapsed;
        let (heading, detail) = if let Some(r) = &e.reference {
            let name = r.series.name(l, s);
            let info = if let Some(n) = current
                .as_ref()
                .filter(|n| n.series == r.series && n.at - r.at >= 180.)
            {
                let mut deltas = vec![format!("Δ  {} W", l.num(Some(n.mean - r.mean), 2))];
                if r.series == Series::Draw {
                    deltas.push(format!(
                        "APU  {} W",
                        l.num(n.chip.zip(r.chip).map(|(b, a)| b - a), 2)
                    ));
                }
                for (drive, a) in &r.disks {
                    if let Some(b) = n
                        .disks
                        .iter()
                        .find(|(d, _)| d == drive)
                        .and_then(|(_, v)| *v)
                    {
                        deltas.push(format!(
                            "{drive}  {} {}",
                            l.num(a.map(|a| b - a), 1),
                            t("p. b.", "pp")
                        ));
                    }
                }
                deltas.join("     ·     ")
            } else if r.series != metric {
                t(
                    "Změnil se zdroj napájení. Obnovte původní režim.",
                    "Power source changed. Restore the original mode.",
                )
                .into()
            } else {
                format!(
                    "{}   {:.0} / 180 s",
                    t("Druhé měření", "Second reading"),
                    sec.min((s.at - r.at).max(0.))
                )
            };
            (
                format!(
                    "{name}    A   {}     B   {}",
                    l.unit(Some(r.mean), 2, "W"),
                    l.unit(
                        current
                            .as_ref()
                            .filter(|n| n.series == r.series && n.at - r.at >= 180.)
                            .map(|n| n.mean),
                        2,
                        "W"
                    )
                ),
                info,
            )
        } else {
            (
                format!(
                    "{}   ·   {label}",
                    t("Porovnání za 3 min", "3-minute comparison")
                ),
                current
                    .as_ref()
                    .map(|r| {
                        format!(
                            "{}   {}    ·    {}",
                            t("Průměr", "Average"),
                            l.unit(Some(r.mean), 2, "W"),
                            t(
                                "Uložte výchozí hodnotu a změňte zátěž.",
                                "Save the baseline and change the workload."
                            )
                        )
                    })
                    .unwrap_or_else(|| {
                        format!(
                            "{}   {:.0} / 180 s",
                            t("Souvislé měření", "Continuous sampling"),
                            sec
                        )
                    }),
            )
        };
        self.label([44, 471, 570, 32], heading, 18, 600, p.ink);
        self.label([44, 505, 580, 27], detail, 14, 400, p.muted);
        self.button(
            COMPARE,
            [629, 485, 182, 40],
            if e.reference.is_some() {
                t("Zrušit porovnání", "Clear baseline")
            } else {
                t("Uložit výchozí stav", "Save baseline")
            },
            if current.is_some() || e.reference.is_some() {
                Style::Normal
            } else {
                Style::Disabled
            },
        );
    }

    fn chart(&mut self, e: &App) {
        let l = e.prefs.lang;
        let p = self.p;
        let t = |a, b| l.t(a, b);
        let h = e.chart_history();
        let s = e.chart_last();
        let metric = e.metric();
        let unit = metric.unit();
        let seconds = e.chart_seconds();
        let stat = stats(h, metric, seconds, false);
        self.panel([22, 96, 812, 314]);
        let file = e.file.is_some();
        if file {
            self.button(
                FULL,
                [408, 114, 63, 38],
                t("Vše", "All"),
                Style::Choice(e.chart_range() == RANGES.len()),
            );
        }
        self.button(
            SELECT,
            [44, 114, if file { 215 } else { 245 }, 38],
            metric.name(l, s),
            Style::Select,
        );
        self.button(
            OPEN_FILE,
            if file {
                [270, 114, 128, 38]
            } else {
                [301, 114, 155, 38]
            },
            if e.file.is_some() {
                t("Jiný soubor…", "Change file…")
            } else {
                t("Otevřít CSV", "Open CSV")
            },
            Style::Normal,
        );
        for (i, key) in ["3 min", "15 min", "1 h", "6 h"].iter().enumerate() {
            self.button(
                RANGE + i as u32,
                [477 + i as i32 * 85, 114, 79, 38],
                *key,
                Style::Choice(e.chart_range() == i),
            );
        }
        let top = (stat.peak.unwrap_or(1.) / 4.).ceil().max(1.) * 4.;
        for i in 0..=4 {
            let y = 179 + i * 46;
            self.right(
                [32, y - 12, 63, 24],
                l.num(Some(top * (4 - i) as f64 / 4.), 0),
                13,
                p.muted,
            );
            self.fill([107, y, 700, 1], 0, p.line);
        }
        self.label([44, 365, 45, 30], unit, 14, 600, p.muted);
        for i in 0..=4 {
            let m = (4 - i) as f64 * seconds / 4.;
            let secs = m.round() as i32;
            let label = if i == 4 {
                if e.file.is_some() {
                    t("Konec", "End").into()
                } else {
                    t("Teď", "Now").into()
                }
            } else if m < 1. {
                format!("−{} s", l.num(Some(m), 2))
            } else if secs % 3600 == 0 {
                format!("−{} h", secs / 3600)
            } else if secs % 60 == 0 {
                format!("−{} min", secs / 60)
            } else {
                format!("−{}:{:02}", secs / 60, secs % 60)
            };
            let x = 107 + 175 * i;
            self.items.push(Item::Label(
                [x - 49, 366, 98, 29],
                label,
                13,
                400,
                p.muted,
                DT_CENTER,
            ));
        }
        let mut line = Vec::new();
        let mut prev = None;
        let color = p.indicator;
        for v in h.iter().filter(|v| s.at - v.at <= seconds) {
            let n = metric.read(v);
            if (v.restart || n.is_none() || prev.is_some_and(|at: f64| v.at - at > GAP))
                && !line.is_empty()
            {
                self.items
                    .push(Item::Line(std::mem::take(&mut line), color));
            }
            if let Some(value) = n {
                let x = 807 - ((s.at - v.at) * 700. / seconds).round() as i32;
                let y = 363 - (184. * value / top).round() as i32;
                line.push((x, y));
            }
            prev = Some(v.at);
        }
        if let Some(&(x, y)) = line.last() {
            self.fill([x - 4, y - 4, 9, 9], 5, color);
        }
        self.items.push(Item::Line(line, color));
        let pin = e.pin.and_then(|at| {
            h.iter()
                .find(|r| r.at == at && s.at - at <= seconds && metric.read(r).is_some())
        });
        if let Some(pt) = pin {
            let value = metric.read(pt).unwrap();
            let x = 807 - ((s.at - pt.at) * 700. / seconds).round() as i32;
            let y = 363 - (184. * value / top).round() as i32;
            let mark = if p.dark { 0xffb25b } else { 0xb64c00 };
            self.fill([x, 179, 2, 185], 0, mark);
            self.fill([x - 6, y - 6, 13, 13], 7, p.card);
            self.fill([x - 4, y - 4, 9, 9], 5, mark);
            let lx = if x > 582 { x - 213 } else { x + 11 };
            let ly = if y < 267 { y + 8 } else { y - 45 };
            self.fill(
                [lx, ly, 201, 35],
                7,
                if p.dark { 0x34537b } else { 0x103e7e },
            );
            self.label(
                [lx + 11, ly, 184, 35],
                format!(
                    "{}   ·   {}",
                    pt.stamp.get(11..19).unwrap_or_default(),
                    l.unit(Some(value), 2, unit)
                ),
                15,
                600,
                0xffffff,
            );
        }
        if stat.peak.is_none() {
            self.fill([212, 248, 492, 44], 9, p.tint);
            self.label(
                [232, 248, 461, 44],
                t(
                    "Pro tuto veličinu zatím nejsou žádné údaje.",
                    "No readings for this metric in the selected range.",
                ),
                16,
                500,
                p.link,
            );
        }
        self.panel([22, 424, 812, 128]);
        let extra = if unit == "W" {
            (t("Energie", "Energy"), l.unit(stat.wh(), 3, "Wh"))
        } else {
            (
                if e.file.is_some() {
                    t("Poslední", "Last")
                } else {
                    t("Nyní", "Current")
                },
                l.unit(metric.read(s), 1, "%"),
            )
        };
        for (i, (name, value)) in [
            (t("Průměr", "Average"), l.unit(stat.mean(), 2, unit)),
            ("Minimum", l.unit(stat.low, 2, unit)),
            ("Maximum", l.unit(stat.peak, 2, unit)),
            extra,
        ]
        .into_iter()
        .enumerate()
        {
            let x = 45 + i as i32 * 196;
            self.label([x, 436, 180, 22], name, 14, 500, p.muted);
            self.label(
                [x, 460, 181, 33],
                value,
                23,
                650,
                if i == 0 { p.link } else { p.ink },
            );
        }
        self.fill([44, 505, 765, 1], 0, p.line);
        self.button(
            INSPECT,
            [647, 512, 166, 32],
            if pin.is_some() {
                t("Zrušit výběr", "Clear selection")
            } else {
                t("Najít maximum", "Find peak")
            },
            if stat.peak.is_some() {
                Style::Normal
            } else {
                Style::Disabled
            },
        );
        let note = if let Some(pt) = pin {
            format!(
                "{}   ·   {}   ·   CPU {}   ·   GPU {}   ·   {} {}",
                pt.stamp,
                l.mode(pt),
                l.unit(pt.cpu, 1, "%"),
                l.unit(pt.gpu, 1, "%"),
                t("Čip", "Chip"),
                l.unit(pt.apu, 1, "W")
            )
        } else if e.file.is_some() {
            format!(
                "{}  ·  {} {}  ·  {}  {:.0} s",
                s.stamp,
                h.len(),
                t("vzorků", "samples"),
                t("Změřeno", "Observed"),
                stat.elapsed
            )
        } else {
            format!(
                "{} {:.0} s   ·   {}  {}   ·   {}  {}   ·   {}  {}",
                t("Změřeno", "Observed"),
                stat.elapsed,
                t("Cykly", "Cycles"),
                s.cycles.map(|n| n.to_string()).unwrap_or("—".into()),
                t("Plná kapacita", "Full capacity"),
                l.unit(s.capacity, 1, "Wh"),
                t("Jmenovitá", "Design"),
                l.unit(s.design, 1, "Wh")
            )
        };
        self.label([44, 511, 597, 33], note, 14, 500, p.muted);
    }

    fn tests(&mut self, e: &App) {
        use crate::trials::{difference, Issue, Source, Trial, LENGTHS};
        let p = self.p;
        let l = e.prefs.lang;
        let t = |a, b| l.t(a, b);
        let b = &e.bench;
        let s = e.last();
        let a = b.book.get(0);
        let other = b.book.get(1);
        let ok = if p.dark { 0x60debf } else { 0x007963 };
        let warn = if p.dark { 0xffbc8c } else { 0xb04718 };
        self.panel([22, 96, 812, 90]);
        if let Some(run) = &b.run {
            let elapsed = (e.time() - run.start).clamp(0., run.duration);
            self.label([43, 106, 389, 31], &run.name, 18, 650, p.ink);
            self.right(
                [432, 106, 176, 31],
                format!("{elapsed:.0} / {:.0} s", run.duration),
                16,
                p.link,
            );
            self.bar(
                [44, 143, 562, 7],
                Some(100. * elapsed / run.duration),
                p.indicator,
            );
            self.label(
                [44, 151, 572, 26],
                t(
                    "Po dokončení se výsledek uloží i při měření v liště.",
                    "The result saves automatically, even in the tray.",
                ),
                14,
                400,
                p.muted,
            );
            self.button(
                TEST_GO,
                [634, 121, 177, 40],
                t("Zrušit test", "Cancel test"),
                Style::Normal,
            );
        } else {
            let source = Source::from_sample(s);
            let minutes = LENGTHS[b.duration];
            self.label(
                [43, 110, 199, 31],
                t("Nový test", "New test"),
                20,
                650,
                p.ink,
            );
            self.label(
                [44, 142, 201, 30],
                source
                    .map(|src| src.label(l))
                    .unwrap_or(t("Čekám na data", "Waiting for data")),
                14,
                500,
                p.muted,
            );
            self.button(
                TEST_LENGTH,
                [228, 121, 103, 40],
                format!("{minutes} min"),
                Style::Select,
            );
            self.button(
                TEST_GO,
                [340, 121, 142, 40],
                t("Spustit test", "Start test"),
                if !b.locked && source.is_some() && s.discharge.or(s.apu).is_some() {
                    Style::Primary
                } else {
                    Style::Disabled
                },
            );
            self.button(
                TEST_RECENT,
                [492, 121, 164, 40],
                format!("{} {minutes} min", t("Poslední", "Save last")),
                if !b.locked && Trial::measure(&e.history, b.seconds()).is_ok() {
                    Style::Normal
                } else {
                    Style::Disabled
                },
            );
            self.button(
                TEST_FILE,
                [666, 121, 145, 40],
                t("Přidat CSV", "Add CSV"),
                if b.locked {
                    Style::Disabled
                } else {
                    Style::Normal
                },
            );
        }
        self.panel([22, 199, 812, 246]);
        self.label([44, 211, 137, 28], t("Výsledky", "Results"), 18, 650, p.ink);
        self.label(
            [44, 239, 142, 24],
            format!("{}   {}", t("Uloženo", "Saved"), b.book.entries.len()),
            14,
            400,
            p.muted,
        );
        for (i, item) in [a, other].into_iter().enumerate() {
            let x = 193 + 238 * i as i32;
            self.fill([x, 218, 29, 30], 8, p.tint);
            self.label(
                [x + 9, 218, 24, 30],
                if i == 0 { "A" } else { "B" },
                16,
                700,
                p.link,
            );
            self.button(
                TEST_A + i as u32,
                [x + 36, 214, 192, 38],
                item.map(|v| v.name.as_str())
                    .unwrap_or(t("Vybrat test", "Select test")),
                if b.book.entries.is_empty() {
                    Style::Disabled
                } else {
                    Style::Select
                },
            );
            if let Some(trial) = item {
                self.right([x - 1, 252, 226, 24], trial.caption(), 13, p.muted);
            }
        }
        let paired = a.zip(other);
        let diff = paired.and_then(|(a, b)| difference(a, b));
        if paired.is_some() {
            self.button(
                TEST_SWAP,
                [679, 214, 133, 38],
                t("Prohodit", "Swap A / B"),
                Style::Normal,
            );
            self.right(
                [662, 252, 147, 24],
                t("Rozdíl   B − A", "Change   B − A"),
                13,
                p.muted,
            );
        }
        self.fill([43, 279, 768, 1], 0, p.line);
        if b.book.entries.is_empty() {
            for (i, (heading, note)) in [
                (
                    t("Změřte původní stav", "Measure the baseline"),
                    t(
                        "Vyberte délku testu a pojmenujte ho třeba „Jas 80 %“.",
                        "Choose the duration and give it a name such as “Brightness 80%”.",
                    ),
                ),
                (
                    t("Změňte jednu věc", "Change one setting"),
                    t(
                        "Upravte jas nebo režim napájení a zopakujte stejnou práci.",
                        "Adjust brightness or power mode and repeat the same task.",
                    ),
                ),
                (
                    t("Porovnejte A a B", "Compare A and B"),
                    t(
                        "Uložené testy zůstanou dostupné i po ukončení aplikace.",
                        "Saved tests remain available after you restart the app.",
                    ),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 292 + i as i32 * 48;
                self.fill([44, y, 31, 31], 9, p.tint);
                self.label([54, y, 20, 31], format!("{}", i + 1), 15, 700, p.link);
                self.label([87, y, 207, 31], heading, 15, 600, p.ink);
                self.label([296, y, 512, 31], note, 14, 400, p.muted);
            }
        } else {
            let battery = a.or(other).is_some_and(|v| v.source == Source::Battery);
            let mismatch = paired.is_some() && diff.is_none();
            let kind = if mismatch {
                t("Baterie / čip", "Battery / chip")
            } else if battery {
                t("Odběr z baterie", "Battery draw")
            } else {
                t("Příkon čipu", "Chip power")
            };
            let secondary = if battery && !mismatch {
                t("Příkon čipu", "Chip power")
            } else {
                t("Jádra CPU", "CPU cores")
            };
            for (i, label) in [kind, secondary, "CPU", "GPU"].into_iter().enumerate() {
                let read = |test: &Trial| match i {
                    0 => Some(test.watts),
                    1 if battery && !mismatch => test.chip,
                    1 => test.cores,
                    2 => test.cpu,
                    _ => test.gpu,
                };
                let y = 286 + 37 * i as i32;
                let unit = if i < 2 { "W" } else { "%" };
                let places = if i < 2 { 2 } else { 1 };
                let x = a.and_then(read);
                let z = other.and_then(read);
                self.label(
                    [44, y, 165, 36],
                    label,
                    15,
                    if i == 0 { 650 } else { 500 },
                    p.ink,
                );
                for (j, val) in [x, z].into_iter().enumerate() {
                    self.right(
                        [209 + j as i32 * 238, y, 207, 36],
                        l.unit(val, places, unit),
                        if i == 0 { 21 } else { 16 },
                        if i == 0 { p.link } else { p.ink },
                    );
                }
                let delta = if mismatch {
                    None
                } else {
                    z.zip(x).map(|(z, x)| z - x)
                };
                let text = delta
                    .map(|d| {
                        format!(
                            "{}{}",
                            if d > 0. { "+" } else { "" },
                            l.unit(Some(d), places, if i < 2 { "W" } else { t("p. b.", "pp") })
                        )
                    })
                    .unwrap_or_else(|| "—".into());
                self.right(
                    [663, y, 146, 36],
                    text,
                    16,
                    match delta {
                        Some(d) if i == 0 && d < -0.005 => ok,
                        Some(d) if i == 0 && d > 0.005 => warn,
                        _ => p.muted,
                    },
                );
            }
        }
        self.panel([22, 458, 812, 94]);
        let (heading,detail,color)=match (paired,diff){
        (Some((a,b)),Some(d))=>{
            let title=format!("{}    {}  {}    ·    {}{}",t("Test B","Test B"),a.source.label(l),l.unit(Some(b.watts),2,"W"),if d.percent>=0.05{"+"}else{""},l.unit(Some(d.percent),1,"%"));
            let note=if let Some((wh,x,y))=d.runtime{
                let duration=|m:i32|format!("{} h {:02} min",m/60,m%60);
                format!("{} {}     ·     A  {}     →     B  {}     ({:+} min)",t("Odhad výdrže při","Runtime estimate at"),l.unit(Some(wh),1,"Wh"),duration(x),duration(y),y-x)
            }else if a.source==Source::External{
                t("Na adaptéru se porovnává příkon čipu. Výdrž lze odhadnout při provozu na baterii.","On AC, the comparison uses chip power. Battery tests can estimate runtime.").into()
            }else{
                format!("{}   A  {}    ·    B  {}",t("Energie za dobu testu","Energy over each test"),l.unit(Some(a.energy()),3,"Wh"),l.unit(Some(b.energy()),3,"Wh"))
            };
            (title,note,if d.percent< -0.05{ok}else if d.percent>=0.05{warn}else{p.link})
        }
        (Some((a,b)),None)=>(t("Různé zdroje napájení","Different power sources").to_string(),format!("A   {}    ·    B   {}    ·    {}",a.source.label(l),b.source.label(l),t("Vyberte dva testy se stejným zdrojem.","Choose two tests with the same source.")),warn),
        _ if b.book.entries.is_empty()=>(t("Máte starší měření?","Have a previous measurement?").into(),t("Přidejte CSV se souvislým měřením z baterie nebo ze sítě dlouhým alespoň 30 s.","Add a CSV with at least 30 seconds of continuous readings on a single power source.").into(),p.link),
        _=>(t("Vyberte druhý test","Choose a second test").into(),t("Spusťte další test nebo přidejte CSV. V nabídce A nebo B můžete test přejmenovat či odstranit.","Run another test or add a CSV. Use the A or B menu to rename or delete a saved test.").into(),p.link)
    };
        self.label([44, 469, 765, 34], heading, 19, 650, color);
        self.label([44, 504, 766, 29], detail, 15, 400, p.muted);
        if let Some(issue) = b
            .notice
            .filter(|n| !matches!(n, Issue::Done | Issue::Cancelled))
        {
            self.fill([25, 463, 805, 83], 11, p.card);
            self.label(
                [44, 470, 760, 33],
                t("Test nelze uložit", "Cannot save this test"),
                18,
                650,
                warn,
            );
            self.label([44, 505, 762, 30], issue.message(l), 15, 400, p.muted);
        }
    }
    fn activity(&mut self, e: &App) {
        use crate::activity::PAGE_SIZE;
        let a = &e.activity;
        let l = e.prefs.lang;
        let p = self.p;
        let t = |a, b| l.t(a, b);
        let list = a.ranked();
        let pages = list.len().div_ceil(PAGE_SIZE).max(1);
        let page = a.page.min(pages - 1);
        self.panel([22, 96, 812, 456]);
        self.label(
            [43, 109, 337, 32],
            t("Zátěž podle aplikace", "Activity by app"),
            20,
            650,
            p.ink,
        );
        let sec = a.duration();
        let status = if sec > 0. {
            format!(
                "{}  ·  {}  {:.0} s",
                t("Seřazeno podle zátěže", "Highest usage first"),
                t("Změřeno", "Observed"),
                sec
            )
        } else {
            t(
                "První hodnoty po dvou vzorcích",
                "Readings start after two samples",
            )
            .into()
        };
        self.label([44, 139, 407, 23], status, 14, 400, p.muted);
        self.button(
            LIVE,
            [486, 116, 137, 37],
            t("Aktuálně", "Current"),
            Style::Choice(!a.average),
        );
        self.button(
            AVERAGE,
            [631, 116, 180, 37],
            t("Průměr za 1 min", "1-minute average"),
            Style::Choice(a.average),
        );
        self.label(
            [45, 174, 265, 33],
            t("Program", "Program"),
            15,
            600,
            p.muted,
        );
        self.right([267, 174, 89, 33], t("Procesy", "Processes"), 14, p.muted);
        for (i, (id, name)) in [(BY_CPU, "CPU"), (BY_GPU, "GPU"), (BY_IO, "I/O  ·  MB/s")]
            .into_iter()
            .enumerate()
        {
            let selected = a.sort == i;
            self.button(
                id,
                [381 + i as i32 * 146, 174, 138, 33],
                if selected {
                    format!("{name}    ↓")
                } else {
                    name.into()
                },
                Style::Choice(selected),
            );
        }
        let peak = list
            .first()
            .and_then(|(_, row)| row.values[2])
            .unwrap_or_default()
            .max(0.01);
        if list.is_empty() {
            self.fill([186, 314, 484, 54], 9, p.tint);
            self.label(
                [207, 314, 454, 54],
                if sec == 0. {
                    t(
                        "Načítám údaje o běžících aplikacích…",
                        "Reading activity from running apps…",
                    )
                } else {
                    t(
                        "Čítače Process V2 nejsou k dispozici.",
                        "The Process V2 counters are unavailable.",
                    )
                },
                16,
                500,
                p.link,
            );
        }
        for (i, (name, row)) in list
            .iter()
            .skip(page * PAGE_SIZE)
            .take(PAGE_SIZE)
            .enumerate()
        {
            let y = 216 + i as i32 * 41;
            if i > 0 {
                self.fill([44, y - 3, 766, 1], 0, p.line);
            }
            self.label([45, y, 250, 34], *name, 15, 600, p.ink);
            self.right([299, y, 57, 34], row.count.to_string(), 15, p.muted);
            for (k, v) in row.values.iter().copied().enumerate() {
                let x = 381 + k as i32 * 146;
                if v.is_some() {
                    self.bar(
                        [x + 4, y + 14, 58, 7],
                        if k == 2 {
                            v.map(|n| 100. * n / peak)
                        } else {
                            v
                        },
                        if k == a.sort {
                            p.indicator
                        } else {
                            if p.dark {
                                0x5ddde9
                            } else {
                                0x007e98
                            }
                        },
                    );
                }
                self.right(
                    [x + 62, y, 71, 34],
                    if k == 2 {
                        l.num(v, 2)
                    } else {
                        l.unit(v, 1, "%")
                    },
                    14,
                    if k == a.sort { p.link } else { p.ink },
                );
            }
        }
        self.fill([44, 463, 766, 1], 0, p.line);
        self.label(
            [44, 473, 559, 26],
            t(
                "I/O zahrnuje soubory, síť i zařízení. Údaje nevyjadřují příkon ve W.",
                "I/O includes files, network and devices. Usage does not measure watts.",
            ),
            14,
            500,
            p.muted,
        );
        self.label(
            [44, 499, 559, 26],
            t(
                "Názvy programů zůstávají jen v této záložce.",
                "App names stay on this tab and are excluded from CSV.",
            ),
            14,
            400,
            p.muted,
        );
        self.button(
            PREVIOUS,
            [613, 482, 46, 36],
            "‹",
            if page > 0 {
                Style::Normal
            } else {
                Style::Disabled
            },
        );
        self.items.push(Item::Label(
            [659, 482, 106, 36],
            format!("{}  /  {pages}", page + 1),
            14,
            600,
            p.ink,
            DT_CENTER,
        ));
        self.button(
            FORWARD,
            [765, 482, 46, 36],
            "›",
            if page + 1 < pages {
                Style::Normal
            } else {
                Style::Disabled
            },
        );
    }
    fn settings(&mut self, e: &App) {
        let l = e.prefs.lang;
        let t = |a, b| l.t(a, b);
        let p = self.p;
        self.panel([22, 96, 812, 341]);
        let options = [
            (
                t("Jazyk", "Language"),
                t("Změna se projeví ihned.", "Applies immediately."),
            ),
            (
                t("Vzhled", "Appearance"),
                t("Barvy okna a grafů", "Window and chart colors"),
            ),
            (
                t("Interval měření", "Sampling interval"),
                t(
                    "Auto měří po 5 s, na pozadí po 10 s.",
                    "Auto uses 5 s here and 10 s in the tray.",
                ),
            ),
            (
                t("Spouštět s Windows", "Start with Windows"),
                t(
                    "Po přihlášení měřit na pozadí.",
                    "Monitor in the tray after sign-in.",
                ),
            ),
            (
                t("Při zavření skrýt do lišty", "Close to tray"),
                t(
                    "Měření poběží i po zavření okna.",
                    "Keep measuring when the window closes.",
                ),
            ),
        ];
        for (i, (name, note)) in options.into_iter().enumerate() {
            let y = 108 + i as i32 * 65;
            self.label([44, y, 342, 28], name, 17, 600, p.ink);
            self.label([44, y + 27, 353, 24], note, 14, 400, p.muted);
            if i != 4 {
                self.fill([44, y + 57, 766, 1], 0, p.line);
            }
            if i >= 3 {
                let on = if i == 3 { e.startup } else { e.prefs.hide };
                self.button(
                    if i == 3 { STARTUP } else { MINIMIZE },
                    [624, y + 5, 181, 40],
                    if on {
                        t("Zapnuto", "On")
                    } else {
                        t("Vypnuto", "Off")
                    },
                    Style::Switch(on),
                );
            }
        }
        self.button(
            CS,
            [602, 113, 100, 39],
            "Čeština",
            Style::Choice(l == Lang::Cs),
        );
        self.button(
            EN,
            [709, 113, 100, 39],
            "English",
            Style::Choice(l == Lang::En),
        );
        for (i, (name, theme)) in [
            (t("Modrá", "Blue"), Theme::Blue),
            (t("Světlá", "Light"), Theme::Light),
            (t("Tmavá", "Dark"), Theme::Dark),
            (t("Systém", "System"), Theme::System),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 389 + i as i32 * 107;
            self.button(
                THEME + i as u32,
                [x, 178, 99, 39],
                name,
                Style::Choice(e.prefs.theme == theme),
            );
            self.button(
                SPEED + i as u32,
                [x, 243, 99, 39],
                ["Auto", "2 s", "5 s", "10 s"][i],
                Style::Choice(e.prefs.interval == i),
            );
        }
        self.panel([22, 451, 812, 101]);
        self.label(
            [44, 469, 310, 30],
            t("Další nástroje", "More tools"),
            19,
            650,
            p.ink,
        );
        self.label(
            [44, 502, 379, 26],
            t(
                concat!(
                    "Laptop Power ",
                    env!("CARGO_PKG_VERSION"),
                    "   ·   Historie zůstává v paměti."
                ),
                concat!(
                    "Laptop Power ",
                    env!("CARGO_PKG_VERSION"),
                    "   ·   History stays in memory."
                ),
            ),
            14,
            400,
            p.muted,
        );
        self.button(
            RESMON,
            [419, 481, 215, 40],
            t("Sledování prostředků", "Resource Monitor"),
            Style::Normal,
        );
        self.button(
            HWINFO,
            [646, 481, 164, 40],
            "HWiNFO64",
            if crate::hwinfo().is_file() {
                Style::Normal
            } else {
                Style::Disabled
            },
        );
    }
    fn ssd(&mut self, e: &App) {
        let l = e.prefs.lang;
        let t = |a, b| l.t(a, b);
        let p = self.p;
        self.panel([22, 96, 812, 78]);
        let d = e.drive();
        self.button(
            DRIVE,
            [43, 115, 399, 40],
            d.map(|d| format!("{}    {}", d.letter, d.name))
                .unwrap_or_else(|| t("Čekám na disk", "Waiting for drive").into()),
            Style::Select,
        );
        self.button(
            RESET,
            [459, 115, 128, 40],
            t("Vynulovat", "Reset timers"),
            Style::Normal,
        );
        self.button(
            TRACE,
            [599, 115, 212, 40],
            if e.tracing() {
                t("Zastavit měření F", "Stop F tracking")
            } else {
                t("Měřit F jako správce", "Start F as admin")
            },
            if !e.demo && (e.tracing() || d.is_some_and(|d| d.port.is_some())) {
                Style::Primary
            } else {
                Style::Disabled
            },
        );
        let now = e.time();
        for (device, x) in [(true, 22), (false, 435)] {
            self.panel([x, 188, 399, 293]);
            let Some(r) = d.and_then(|d| e.times.disks.get(&d.index)) else {
                continue;
            };
            let prefix = if device { "D" } else { "F" };
            let c = if device { &r.d } else { r.f() };
            let title = if device {
                t("Zařízení", "Device")
            } else if r.adapter() {
                t("Řadič", "Controller")
            } else {
                t("Funkční stavy", "Functional states")
            };
            self.label([x + 21, 202, 240, 31], title, 19, 650, p.ink);
            self.right(
                [x + 241, 201, 133, 33],
                if !device && !e.times.active {
                    "—".into()
                } else {
                    c.state
                        .map(|n| format!("{prefix}{n}"))
                        .unwrap_or("—".into())
                },
                21,
                p.link,
            );
            let rows = c.rows(
                if device || e.times.active {
                    now
                } else {
                    e.times.end
                },
                device,
            );
            let skip = if device {
                0
            } else {
                (e.fpage % rows.len().div_ceil(5)) * 5
            };
            if !device && c.events == 0 {
                self.label(
                    [x + 21, 280, 356, 32],
                    if e.times.active {
                        t("Čekám na událost StorPort", "Waiting for a StorPort event")
                    } else {
                        t("Volitelné měření", "Optional tracking")
                    },
                    18,
                    600,
                    p.ink,
                );
                self.label(
                    [x + 21, 321, 355, 30],
                    t(
                        "Sleduje přechody mezi stavy F.",
                        "Tracks transitions between F states.",
                    ),
                    15,
                    400,
                    p.muted,
                );
                self.label(
                    [x + 21, 350, 355, 30],
                    t(
                        "Některé řadiče je nehlásí.",
                        "Some controllers report no events.",
                    ),
                    15,
                    400,
                    p.muted,
                );
            } else {
                for (i, &(state, sec, pct)) in rows.iter().skip(skip).take(5).enumerate() {
                    let y = 247 + i as i32 * 36;
                    self.label(
                        [x + 21, y, 90, 30],
                        state
                            .map(|n| format!("{prefix}{n}"))
                            .unwrap_or_else(|| t("Neznámý", "Unknown").into()),
                        15,
                        600,
                        p.ink,
                    );
                    self.bar(
                        [x + 107, y + 11, 97, 8],
                        Some(pct),
                        if device {
                            p.indicator
                        } else {
                            if p.dark {
                                0x5ddde9
                            } else {
                                0x007e98
                            }
                        },
                    );
                    self.right([x + 204, y, 93, 30], l.unit(Some(sec), 1, "s"), 14, p.ink);
                    self.right([x + 298, y, 78, 30], l.unit(Some(pct), 1, "%"), 14, p.ink);
                }
            }
            self.label(
                [x + 21, 435, 270, 31],
                format!(
                    "{}    {}",
                    if device {
                        t("Vzorky", "Samples")
                    } else {
                        t("Události", "Events")
                    },
                    c.events
                ),
                14,
                500,
                p.muted,
            );
            if !device && rows.len() > 5 {
                self.button(
                    F_NEXT,
                    [x + 277, 434, 100, 31],
                    t("Další", "Next"),
                    Style::Normal,
                );
            }
        }
        self.label([37,492,776,26],t("D0 je aktivní stav zařízení. D3 je úsporný stav. Režimy F hlásí řadič nebo disk.","D0 is the active device state. D3 is low power. F states come from the controller or drive."),15,500,p.ink);
        self.label(
            [37, 518, 776, 29],
            if e.times.lost {
                t(
                    "Výpadek událostí se započítal do neznámého času.",
                    "Lost events count as unknown time.",
                )
            } else {
                t(
                    "Čas v režimu ani aktivita disku neurčují jeho spotřebu ve wattech.",
                    "Neither state duration nor disk activity measures SSD power in watts.",
                )
            },
            14,
            400,
            p.muted,
        );
    }
}

fn bgr(c: Color) -> u32 {
    c.swap_bytes() >> 8
}
pub fn px(v: i32, dpi: i32) -> i32 {
    (v * dpi + 48) / 96
}

struct Canvas {
    dc: HDC,
    dpi: i32,
}
impl Canvas {
    unsafe fn draw(&self, item: &Item) {
        let dc = self.dc;
        let a = match item {
            Item::Brand(a) | Item::Box(a, ..) | Item::Label(a, ..) => a,
            Item::Line(points, color) => {
                let pen = CreatePen(PS_SOLID, px(2, self.dpi), bgr(*color));
                let old = SelectObject(dc, pen);
                for (i, &(x, y)) in points.iter().enumerate() {
                    let (x, y) = (px(x, self.dpi), px(y, self.dpi));
                    if i == 0 {
                        MoveToEx(dc, x, y, null_mut());
                        if points.len() == 1 {
                            LineTo(dc, x + 1, y + 1);
                        }
                    } else {
                        LineTo(dc, x, y);
                    }
                }
                SelectObject(dc, old);
                DeleteObject(pen);
                return;
            }
        };
        let [x, y, w, h] = a.map(|v| px(v, self.dpi));
        let mut r = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        match item {
            Item::Brand(_) => {
                DrawIconEx(
                    dc,
                    x,
                    y,
                    crate::shell::icon(w),
                    w,
                    h,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
            Item::Line(..) => unreachable!(),
            Item::Box(_, radius, fill, line) => {
                let brush = GetStockObject(DC_BRUSH);
                let old = SelectObject(dc, brush);
                let pen = SelectObject(dc, GetStockObject(DC_PEN));
                SetDCBrushColor(dc, bgr(*fill));
                SetDCPenColor(dc, bgr(*line));
                let diameter = px(2 * radius, self.dpi);
                if diameter > 0 {
                    RoundRect(dc, x, y, x + w, y + h, diameter, diameter);
                } else {
                    FillRect(dc, &r, brush);
                }
                SelectObject(dc, old);
                SelectObject(dc, pen);
            }
            Item::Label(_, s, size, weight, color, align) => {
                let font = make_font(*size, *weight, self.dpi);
                let old = SelectObject(dc, font);
                SetTextColor(dc, bgr(*color));
                SetBkMode(dc, TRANSPARENT as i32);
                DrawTextW(
                    dc,
                    wide(s).as_ptr(),
                    -1,
                    &mut r,
                    *align | DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
                );
                SelectObject(dc, old);
                DeleteObject(font);
            }
        }
    }

    unsafe fn button(&self, b: &Button, p: Palette, state: u32) {
        let [_, _, w, h] = b.area;
        let area = [0, 0, w, h];
        let (mut bg, mut border, color) = match b.style {
            Style::Disabled => (p.bg, p.bg, p.muted),
            Style::Primary | Style::Choice(true) => {
                (p.accent, if p.dark { 0x669dd8 } else { p.accent }, 0xffffff)
            }
            Style::Tab(true) if p.dark => (p.tint, p.indicator, p.ink),
            Style::Tab(true) if p.blue => (p.card, p.card, p.link),
            Style::Tab(false) if p.blue => (p.header, p.header, 0xe6f2ff),
            Style::Tab(true) => (p.tint, p.tint, p.link),
            Style::Tab(false) => (p.card, p.card, p.muted),
            Style::Select | Style::Normal | Style::Choice(false) => (p.card, p.line, p.ink),
            Style::Quiet | Style::Switch(_) => (p.card, p.card, p.link),
        };
        if state & ODS_SELECTED != 0 {
            bg = if bg == p.accent || (p.blue && matches!(b.style, Style::Tab(false))) {
                p.pressed
            } else {
                p.tint
            };
        }
        if state & ODS_FOCUS != 0 && state & ODS_NOFOCUSRECT == 0 {
            border = if bg == p.accent || bg == p.header || bg == p.pressed {
                0xffffff
            } else {
                p.link
            };
        }
        let background = if p.blue && matches!(b.style, Style::Tab(_)) {
            p.header
        } else {
            p.card
        };
        self.draw(&Item::Box(area, 0, background, background));
        self.draw(&Item::Box(area, 8, bg, border));
        let (text_area, align) = match b.style {
            Style::Select => {
                self.draw(&Item::Label(
                    [w - 37, 0, 29, h],
                    "⌄".into(),
                    21,
                    600,
                    p.muted,
                    DT_CENTER,
                ));
                ([14, 0, w - 55, h], DT_LEFT)
            }
            Style::Switch(on) => {
                let track = if on {
                    p.indicator
                } else if p.dark {
                    0x61728a
                } else {
                    p.muted
                };
                let dot = if p.dark && on { p.header } else { 0xffffff };
                self.draw(&Item::Box([w - 46, 8, 46, 24], 12, track, track));
                self.draw(&Item::Box(
                    [w - if on { 21 } else { 43 }, 11, 18, 18],
                    9,
                    dot,
                    dot,
                ));
                ([0, 0, w - 60, h], DT_RIGHT)
            }
            _ => (area, DT_CENTER),
        };
        self.draw(&Item::Label(
            text_area,
            b.caption.clone(),
            15,
            600,
            color,
            align,
        ));
    }
}

unsafe fn make_font(size: i32, weight: i32, scale: i32) -> HFONT {
    CreateFontW(
        -px(size, scale),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        w!("Segoe UI"),
    )
}

pub unsafe fn paint(hwnd: HWND) {
    let mut ps = zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    FRAME.with_borrow(|cell| {
        if let Some(f) = cell {
            let mem = CreateCompatibleDC(dc);
            let (w, h) = (px(WIDTH, f.scale), px(HEIGHT, f.scale));
            let bmp = CreateCompatibleBitmap(dc, w, h);
            let old = SelectObject(mem, bmp);
            let canvas = Canvas {
                dc: mem,
                dpi: f.scale,
            };
            for item in &f.items {
                canvas.draw(item);
            }
            BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
    });
    EndPaint(hwnd, &ps);
}

pub unsafe fn draw_button(draw: &DRAWITEMSTRUCT) {
    FRAME.with_borrow(|cell| {
        if let Some(f) = cell {
            if let Some(b) = f.buttons.iter().find(|b| b.id == draw.CtlID) {
                Canvas {
                    dc: draw.hDC,
                    dpi: f.scale,
                }
                .button(b, f.p, draw.itemState);
            }
        }
    });
}
pub unsafe fn refresh(hwnd: HWND, e: &App, dpi: i32) {
    let frame = Frame::compose(e, dpi);
    let dark = frame.p.dark as i32;
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        (&dark as *const i32).cast(),
        4,
    );
    let title = e.prefs.lang.title();
    SetWindowTextW(hwnd, wide(title).as_ptr());
    FRAME.with(|cell| {
        cell.replace(Some(frame));
    });
    FRAME.with_borrow(|cell| {
        let f = cell.as_ref().unwrap();
        for id in (HOME..=FORWARD).chain(OPEN_FILE..=PREVIOUS_CHART) {
            let mut ctl = GetDlgItem(hwnd, id as i32);
            if let Some(b) = f.buttons.iter().find(|b| b.id == id) {
                let [x, y, w, h] = b.area.map(|v| px(v, dpi));
                let label = wide(&b.caption);
                if ctl.is_null() {
                    ctl = CreateWindowExW(
                        0,
                        w!("BUTTON"),
                        label.as_ptr(),
                        WS_CHILD | WS_TABSTOP | BS_OWNERDRAW as u32,
                        x,
                        y,
                        w,
                        h,
                        hwnd,
                        id as usize as _,
                        null_mut(),
                        std::ptr::null(),
                    );
                } else {
                    MoveWindow(ctl, x, y, w, h, 0);
                    SetWindowTextW(ctl, label.as_ptr());
                }
                windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                    ctl,
                    (!matches!(b.style, Style::Disabled)) as i32,
                );
                ShowWindow(ctl, SW_SHOWNA);
                InvalidateRect(ctl, std::ptr::null(), 0);
            } else if !ctl.is_null() {
                ShowWindow(ctl, SW_HIDE);
            }
        }
    });
    InvalidateRect(hwnd, std::ptr::null(), 0);
}

#[cfg(test)]
mod palette_tests {
    use super::*;
    fn luminance(c: Color) -> f64 {
        let channel = |shift: u32| {
            let v = ((c >> shift) & 255) as f64 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }
    fn check(a: Color, b: Color, min: f64) {
        let (x, y) = (luminance(a), luminance(b));
        let ratio = (x.max(y) + 0.05) / (x.min(y) + 0.05);
        assert!(ratio >= min, "{a:06x} on {b:06x} has contrast {ratio}");
    }
    #[test]
    fn follows_system_and_keeps_saved_overrides_readable() {
        assert_eq!(Theme::default(), Theme::System);
        for system in [true, false] {
            for theme in [Theme::System, Theme::Blue, Theme::Light, Theme::Dark] {
                let p = Palette::resolve(theme, system);
                assert_eq!(
                    p.dark,
                    theme == Theme::Dark || (theme == Theme::System && system)
                );
                for bg in [p.card, p.bg, p.tint] {
                    for ink in [p.ink, p.link, p.muted] {
                        check(ink, bg, 4.5);
                    }
                }
                check(0xffffff, p.accent, 4.5);
                check(0xe6f2ff, p.pressed, 4.5);
                check(0xcadfff, p.header, 4.5);
                check(p.indicator, p.tint, 3.0);
            }
        }
    }
}
