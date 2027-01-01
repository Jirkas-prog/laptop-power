#![windows_subsystem = "windows"]
mod activity;
mod dashboard;
mod data;
mod history;
mod recording;
mod sensors;
mod shell;
mod sleep;
mod ssd;
mod storage;
mod trace;
mod trials;
mod view;
mod viewport;
mod web;
mod window;
use data::*;
use sensors::*;
use shell::wide;
use std::path::PathBuf;
use view::*;

fn hwinfo() -> PathBuf {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join(r"Programs\HWiNFO Portable\HWiNFO64.exe");
    if local.is_file() {
        return local;
    }
    PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default())
        .join(r"HWiNFO64\HWiNFO64.exe")
}
#[derive(Default)]
struct App {
    prefs: Prefs,
    startup: bool,
    page: u32,
    activity: activity::Activity,
    history: History,
    empty: Sample,
    selection: Option<Series>,
    home_chip: Option<bool>,
    file: Option<recording::Recording>,
    previous: Option<recording::Recording>,
    reviewing_previous: bool,
    restore_origin: Option<f64>,
    storage_failed: bool,
    pin: Option<f64>,
    offset: usize,
    reference: Option<Reference>,
    bench: trials::Bench,
    disk: Option<u32>,
    fpage: usize,
    times: ssd::Times,
    pipe: Option<trace::Pipe>,
    demo: bool,
    live_preview: bool,
}
impl App {
    fn preview() -> Self {
        Self {
            demo: true,
            live_preview: true,
            page: HOME,
            ..Default::default()
        }
    }
    fn new(demo: bool) -> Self {
        let mut a = Self {
            demo,
            page: HOME,
            ..Default::default()
        };
        if demo {
            a.simulate();
            a.recover(a.history.iter().take(91).cloned().collect());
            a.restore_origin = None;
            a.activity = activity::Activity::demo();
            for (end, name) in [(91, "Test 1"), (181, "Test 2")] {
                let samples = a.history.iter().take(end).cloned().collect();
                if let Ok(mut trial) = trials::Trial::measure(&samples, 300.) {
                    trial.name = name.into();
                    a.bench.book.add(trial);
                }
            }
        } else {
            a.prefs = Prefs::load();
            a.startup = shell::startup();
            a.bench = trials::Bench::load();
        }
        a
    }
    fn recover(&mut self, mut history: History) {
        let Some(first) = history.front().map(|s| s.at) else {
            return;
        };
        let last = history.back().unwrap();
        let selection = Series::list(last)
            .into_iter()
            .find(|m| history.iter().any(|s| m.read(s).is_some()))
            .unwrap_or_default();
        let name = last.stamp.clone();
        self.restore_origin = Some(first);
        for sample in &mut history {
            sample.at -= first;
        }
        self.previous = Some(recording::Recording {
            name,
            history,
            selection,
            range: RANGES.len(),
        });
    }
    fn close_recording(&mut self) {
        if self.reviewing_previous {
            self.previous = self.file.take();
            self.reviewing_previous = false;
        } else {
            self.file = None;
        }
        self.pin = None;
    }
    fn last(&self) -> &Sample {
        self.history.back().unwrap_or(&self.empty)
    }
    fn chart_history(&self) -> &History {
        self.file
            .as_ref()
            .map(|f| &f.history)
            .unwrap_or(&self.history)
    }
    fn chart_last(&self) -> &Sample {
        self.chart_history().back().unwrap_or(&self.empty)
    }
    fn chart_range(&self) -> usize {
        self.file
            .as_ref()
            .map(|f| f.range)
            .unwrap_or(self.prefs.range)
    }
    fn chart_seconds(&self) -> f64 {
        RANGES.get(self.chart_range()).copied().unwrap_or_else(|| {
            let sleep = self.chart_history().front().and_then(|s| s.sleep);
            (self.chart_last().at + sleep.map_or(0., |s| s.seconds.min(RANGES[3])))
                .clamp(1., RANGES[3] + GAP)
        })
    }
    fn chart_metric(&mut self, series: Series) {
        self.pin = None;
        if let Some(f) = &mut self.file {
            f.selection = series;
        } else {
            self.selection = Some(series);
        }
    }
    fn metric(&self) -> Series {
        if let Some(f) = &self.file {
            return f.selection;
        }
        let source = self
            .pin
            .and_then(|at| self.history.iter().find(|s| s.at == at))
            .unwrap_or_else(|| self.last());
        self.selection.unwrap_or(match source.mode {
            Mode::Battery => Series::Draw,
            Mode::Charging => Series::Charge,
            _ => Series::Chip,
        })
    }
    fn drive(&self) -> Option<&Drive> {
        let v = &self.last().disks;
        v.iter()
            .find(|d| Some(d.index) == self.disk)
            .or_else(|| v.first())
    }
    fn time(&self) -> f64 {
        if self.demo {
            self.last().at
        } else {
            now()
        }
    }
    fn tracing(&self) -> bool {
        self.pipe.is_some()
    }
    fn push(&mut self, mut s: Sample) {
        // Wait for a real sensor reading before showing values as live.
        if let Some(origin) = self.restore_origin.take() {
            if let Some(previous) = self
                .previous
                .as_ref()
                .or_else(|| self.file.as_ref().filter(|_| self.reviewing_previous))
            {
                for old in &previous.history {
                    let at = old.at + origin;
                    if at < s.at && s.at - at <= RANGES[3] + GAP {
                        let mut point = old.clone();
                        point.at = at;
                        self.history.push_back(point);
                    }
                }
            }
        }
        if let Some(b) = s.apps.take() {
            if self.page == APPS {
                self.activity.push(b);
            }
        }
        if self.offset >= s.disks.len() {
            self.offset = 0;
        }
        if self.file.is_none()
            && self
                .pin
                .is_some_and(|at| s.at - at > RANGES[self.prefs.range])
        {
            self.pin = None;
        }
        self.times.observe(&s);
        record(&mut self.history, s);
        self.bench.observe(&self.history);
    }
    fn tip(&self) -> String {
        let l = self.prefs.lang;
        let s = self.last();
        let mut lines = format!(
            "{}  ·  {}  {}\n{}  {}  ·  APU  {}",
            l.title(),
            l.mode(s),
            l.unit(s.percent, 0, "%"),
            if s.mode == Mode::Charging {
                l.t("Nabíjení", "Charge")
            } else {
                l.t("Odběr", "Draw")
            },
            l.unit(s.discharge.or(s.charge), 1, "W"),
            l.unit(s.apu, 1, "W")
        );
        if let Some(r) = &self.bench.run {
            lines.push_str(&format!(
                "\n{}  {:.0} / {:.0} s",
                l.t("Test", "Test"),
                (s.at - r.start).max(0.),
                r.duration
            ));
        } else if let Some(time) = runtime(&self.history) {
            lines.push_str(&format!("\n{}  {time}", l.t("Výdrž", "Runtime")));
        }
        lines.push('\n');
        for d in s.disks.iter().take(2) {
            lines.push_str(&format!("{} {}    ", d.letter, l.unit(d.active, 1, "%")));
        }
        if self.storage_failed {
            lines.push_str(l.t("\nHistorie se neukládá", "\nHistory is not being saved"));
        }
        lines
    }
    // Deterministic UI smoke data. Never touches sensors, the Run key or user settings.
    fn simulate(&mut self) {
        for i in 0..=180 {
            let x = i as f64;
            let load = 3.
                + 2. * (x * 0.23).sin()
                + 4. * (x * 0.1).cos().max(0.)
                + if i % 22 == 0 { 7. } else { 0. };
            let mut sample = Sample {
                at: x * 5.,
                stamp: format!("2026-01-02 12:{:02}:{:02}", i / 12, (i * 5) % 60),
                mode: Mode::Battery,
                percent: Some(76.),
                remaining: Some(45.6),
                capacity: Some(60.),
                design: Some(62.),
                cycles: Some(48),
                discharge: Some(6. + load),
                apu: Some(1.7 + load),
                cores: Some(1.11),
                cpu: Some(load * 6.7),
                gpu: Some(9.4),
                ..Default::default()
            };
            for (index, letter, model, active, read, write) in [
                (0, "C:", "NVMe SSD  •  1 TB", 18.4, 8.52, 1.31),
                (1, "D:", "NVMe SSD  •  2 TB", 0.6, 0.12, 0.03),
            ] {
                sample.disks.push(Drive {
                    index,
                    letter: letter.into(),
                    name: model.into(),
                    active: Some(active),
                    read: Some(read),
                    write: Some(write),
                    state: Some(if i % 10 < 6 { 0 } else { 3 }),
                    port: Some(index + 1),
                });
            }
            self.push(sample);
        }
    }
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let arg = args.get(1).map(String::as_str).unwrap_or_default();
    #[cfg(feature = "preview")]
    let arg = if matches!(arg, "--demo" | "--demo-native") {
        arg
    } else {
        "--preview"
    };
    if arg == "--trace" {
        if let Some(token) = args.get(2) {
            trace::helper(token);
        }
        return;
    }
    if arg == "--probe" {
        let mut sensor = Sensors::new();
        std::thread::sleep(std::time::Duration::from_secs(2));
        println!("{:#?}", sensor.sample(false));
        return;
    }
    if arg == "--remove" {
        let _ = shell::set_startup(false);
    }
    unsafe { window::run(arg) }
}
