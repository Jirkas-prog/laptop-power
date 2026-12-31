// Saved experiments contain summaries and timed power readings, separate from
// the rolling session, process counters and the quick three-minute comparison.
use crate::{
    data::{stats, History, Lang, Prefs, Series, GAP},
    sensors::{Metric, Mode, Sample},
};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const LENGTHS: [u32; 6] = [1, 3, 5, 15, 30, 60];
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Source {
    Battery,
    External,
}
impl Source {
    pub fn from_sample(s: &Sample) -> Option<Self> {
        match s.mode {
            Mode::Battery => Some(Self::Battery),
            Mode::Ac | Mode::Charging => Some(Self::External),
            Mode::Unknown => None,
        }
    }
    fn series(self) -> Series {
        match self {
            Self::Battery => Series::Draw,
            Self::External => Series::Chip,
        }
    }
    pub fn label(self, l: Lang) -> &'static str {
        match self {
            Self::Battery => l.t("Odběr z baterie", "Battery draw"),
            Self::External => l.t("Příkon čipu", "Chip power"),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Trial {
    pub name: String,
    pub end: String,
    pub source: Source,
    pub seconds: f64,
    pub watts: f64,
    pub chip: Metric,
    pub cores: Metric,
    pub cpu: Metric,
    pub gpu: Metric,
    pub capacity: Metric,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    // Elapsed milliseconds from the requested start and measured watts.
    pub samples: Vec<(u32, f64)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Issue {
    Short,
    Mixed,
    Gap,
    Missing,
    Storage,
    Unreadable,
    Cancelled,
    Done,
}
impl Issue {
    pub fn message(self, l: Lang) -> &'static str {
        match self {
            Self::Short => l.t(
                "Záznam je příliš krátký. Pro CSV je potřeba alespoň 30 s.",
                "Recording too short. CSV tests require at least 30 seconds.",
            ),
            Self::Mixed => l.t(
                "Během měření se změnil zdroj napájení. Test nebyl uložen.",
                "Power source changed during the test. No result was saved.",
            ),
            Self::Gap => l.t(
                "Měření přerušil restart nebo mezera delší než 16 s.",
                "A restart or a gap over 16 seconds interrupted the test.",
            ),
            Self::Missing => l.t(
                "Chybí souvislé údaje o příkonu. Test nebyl uložen.",
                "Continuous power readings required. No result was saved.",
            ),
            Self::Storage => l.t(
                "Testy se nepodařilo uložit. Zkontrolujte přístup ke složce.",
                "Could not save tests. Check folder access.",
            ),
            Self::Unreadable => l.t(
                "Soubor tests.json nelze přečíst. Původní data zůstala zachována.",
                "Cannot read tests.json. The original data was preserved.",
            ),
            Self::Cancelled => l.t("Měření bylo zrušeno.", "Test cancelled."),
            Self::Done => l.t("Výsledek uložen.", "Result saved."),
        }
    }
}
pub fn clean_name(name: &str) -> String {
    name.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(48)
        .collect::<String>()
        .trim()
        .to_owned()
}
impl Trial {
    pub fn measure(h: &History, seconds: f64) -> Result<Self, Issue> {
        let last = h.back().ok_or(Issue::Short)?;
        if !seconds.is_finite() || seconds < 30. || last.at - h[0].at + 1e-6 < seconds {
            return Err(Issue::Short);
        }
        let source = Source::from_sample(last).ok_or(Issue::Missing)?;
        let mut next = last.at;
        for s in h.iter().rev() {
            if Source::from_sample(s).ok_or(Issue::Missing)? != source {
                return Err(Issue::Mixed);
            }
            if next - s.at > GAP {
                return Err(Issue::Gap);
            }
            next = s.at;
            if last.at - s.at >= seconds {
                break;
            }
            if s.restart {
                return Err(Issue::Gap);
            }
        }
        let mean = |series| {
            let v = stats(h, series, seconds, true);
            if v.elapsed + 1e-6 >= seconds {
                v.mean()
            } else {
                None
            }
        };
        let watts = mean(source.series())
            .filter(|v| *v > 0.)
            .ok_or(Issue::Missing)?;
        Ok(Self {
            name: last.stamp.clone(),
            end: last.stamp.clone(),
            seconds,
            source,
            watts,
            capacity: last.capacity,
            samples: h
                .iter()
                .filter(|s| s.at >= last.at - seconds)
                .filter_map(|s| {
                    source
                        .series()
                        .read(s)
                        .map(|w| (((s.at - (last.at - seconds)) * 1000.).round() as u32, w))
                })
                .collect(),
            chip: mean(Series::Chip),
            cores: mean(Series::CpuCores),
            cpu: mean(Series::Cpu).map(|p| p.clamp(0., 100.)),
            gpu: mean(Series::Gpu).map(|p| p.clamp(0., 100.)),
        })
    }
    pub fn from_csv(h: &History) -> Result<Self, Issue> {
        let last = h.back().ok_or(Issue::Short)?;
        Self::measure(h, last.at - h[0].at)
    }
    fn valid(&self) -> bool {
        !self.name.is_empty()
            && self.name == clean_name(&self.name)
            && self.end.len() == 19
            && self.end.is_ascii()
            && self.end.chars().enumerate().all(|(i, c)| match i {
                4 | 7 => c == '-',
                10 => c == ' ',
                13 | 16 => c == ':',
                _ => c.is_ascii_digit(),
            })
            && (30.0..=21617.).contains(&self.seconds)
            && self.samples.len() <= 20000
            && self.samples.windows(2).all(|p| p[0].0 <= p[1].0)
            && self.samples.iter().all(|(at, w)| {
                *at <= (self.seconds * 1000.).round() as u32 && (0.0..=1000.).contains(w)
            })
            && self.watts > 0.
            && self.watts <= 1000.
            && [self.chip, self.cores, self.capacity]
                .into_iter()
                .flatten()
                .all(|v| (0.0..=1000.).contains(&v))
            && [self.cpu, self.gpu]
                .into_iter()
                .flatten()
                .all(|v| (0.0..=100.).contains(&v))
    }
    pub fn energy(&self) -> f64 {
        self.watts * self.seconds / 3600.
    }
    pub fn caption(&self) -> String {
        let t = self.seconds.round() as u32;
        let length = if t % 60 == 0 {
            format!("{} min", t / 60)
        } else {
            format!("{}:{:02}", t / 60, t % 60)
        };
        format!("{} · {length}", self.end.get(..16).unwrap_or_default())
    }
}
pub struct Diff {
    pub percent: f64,
    pub runtime: Option<(f64, i32, i32)>,
}
pub fn difference(a: &Trial, b: &Trial) -> Option<Diff> {
    if a.source != b.source {
        return None;
    }
    let runtime = if a.source == Source::Battery && a.watts >= 0.25 && b.watts >= 0.25 {
        b.capacity.or(a.capacity).filter(|c| *c > 0.).map(|wh| {
            let minutes = |w: f64| (60. * wh / w).round() as i32;
            (wh, minutes(a.watts), minutes(b.watts))
        })
    } else {
        None
    };
    Some(Diff {
        percent: 100. * (b.watts - a.watts) / a.watts,
        runtime,
    })
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Library {
    pub entries: Vec<Trial>,
    pub slots: [Option<usize>; 2],
}
impl Library {
    pub fn get(&self, slot: usize) -> Option<&Trial> {
        self.entries.get(self.slots[slot]?)
    }
    pub fn add(&mut self, trial: Trial) {
        let index = self.entries.len();
        self.entries.push(trial);
        let target = usize::from(self.slots[0].is_some());
        self.slots[target] = Some(index);
    }
    pub fn select(&mut self, slot: usize, index: usize) {
        if index >= self.entries.len() {
            return;
        }
        if self.slots[1 - slot] == Some(index) {
            self.slots.swap(0, 1);
        } else {
            self.slots[slot] = Some(index);
        }
    }
    pub fn remove(&mut self, slot: usize) {
        if let Some(i) = self.slots[slot].take() {
            self.entries.remove(i);
            let other = &mut self.slots[1 - slot];
            if let Some(index) = other.as_mut().filter(|n| **n > i) {
                *index -= 1;
            }
        }
    }
    fn load(path: &Path) -> Result<Self, Issue> {
        crate::storage::load(path, |obj: &Self| {
            obj.slots.iter().flatten().all(|i| *i < obj.entries.len())
                && obj.entries.iter().all(Trial::valid)
                && (obj.slots[0].is_none() || obj.slots[0] != obj.slots[1])
        })
        .map(Option::unwrap_or_default)
        .map_err(|_| Issue::Unreadable)
    }
    fn store(&self, path: &Path) -> io::Result<()> {
        if !self.entries.iter().all(Trial::valid) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        crate::storage::save(path, self)
    }
    pub fn csv(&self, mut out: impl Write) -> io::Result<()> {
        writeln!(out,"\u{feff}Slot;Test;End;Source;Duration_s;Mean_W;Energy_Wh;Chip_W;Cores_W;CPU_pct;GPU_pct;Full_Wh\r")?;
        for (i, t) in self.entries.iter().enumerate() {
            let slot = if self.slots[0] == Some(i) {
                "A"
            } else if self.slots[1] == Some(i) {
                "B"
            } else {
                ""
            };
            let mut name = t.name.replace('"', "\"\"");
            if name.trim_start().starts_with(['=', '+', '-', '@']) {
                name.insert(0, '\'');
            }
            let source = if t.source == Source::Battery {
                "Battery_draw"
            } else {
                "Chip_on_AC"
            };
            write!(
                out,
                "{slot};\"{name}\";{};{source};{:.3};{:.4};{:.5}",
                t.end,
                t.seconds,
                t.watts,
                t.energy()
            )?;
            for n in [t.chip, t.cores, t.cpu, t.gpu, t.capacity] {
                write!(out, ";")?;
                if let Some(v) = n {
                    write!(out, "{v:.4}")?;
                }
            }
            writeln!(out, "\r")?;
        }
        out.flush()
    }
}
pub struct Run {
    pub name: String,
    pub source: Source,
    pub start: f64,
    pub duration: f64,
}
pub struct Bench {
    pub book: Library,
    pub duration: usize,
    pub run: Option<Run>,
    pub notice: Option<Issue>,
    path: Option<PathBuf>,
    pub locked: bool,
}
impl Default for Bench {
    fn default() -> Self {
        Self {
            book: Library::default(),
            duration: 1,
            run: None,
            notice: None,
            path: None,
            locked: false,
        }
    }
}
impl Bench {
    pub fn load() -> Self {
        Self::at(Prefs::path().with_file_name("tests.json"))
    }
    fn at(path: PathBuf) -> Self {
        match Library::load(&path) {
            Ok(book) => Self {
                book,
                path: Some(path),
                ..Self::default()
            },
            Err(e) => Self {
                locked: true,
                notice: Some(e),
                ..Self::default()
            },
        }
    }
    pub fn seconds(&self) -> f64 {
        (LENGTHS[self.duration] * 60) as f64
    }
    pub fn update(&mut self, action: impl FnOnce(&mut Library)) -> Result<(), Issue> {
        if self.locked {
            return Err(Issue::Unreadable);
        }
        let mut next = self.book.clone();
        action(&mut next);
        if let Some(path) = &self.path {
            next.store(path).map_err(|_| Issue::Storage)?;
        }
        self.book = next;
        self.notice = None;
        Ok(())
    }
    pub fn add(&mut self, t: Trial) -> Result<(), Issue> {
        self.update(|book| book.add(t))?;
        self.notice = Some(Issue::Done);
        Ok(())
    }
    pub fn start(&mut self, name: String, source: Source, start: f64) {
        self.notice = None;
        self.run = Some(Run {
            name,
            source,
            start,
            duration: self.seconds(),
        });
    }
    pub fn observe(&mut self, h: &History) {
        let (Some(run), Some(last)) = (&self.run, h.back()) else {
            return;
        };
        if last.at < run.start {
            return;
        }
        let issue = if Source::from_sample(last) != Some(run.source) {
            Some(Issue::Mixed)
        } else if h
            .iter()
            .rev()
            .nth(1)
            .is_some_and(|s| last.at - s.at.max(run.start) > GAP)
        {
            Some(Issue::Gap)
        } else if run.source.series().read(last).is_none() {
            Some(Issue::Missing)
        } else {
            None
        };
        if let Some(issue) = issue {
            self.run = None;
            self.notice = Some(issue);
            return;
        }
        if last.at - run.start < run.duration {
            return;
        }
        let run = self.run.take().unwrap();
        let result = Trial::measure(h, run.duration).and_then(|mut t| {
            t.name = run.name;
            self.add(t)
        });
        if let Err(issue) = result {
            self.notice = Some(issue);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn session() -> History {
        (0..=60)
            .map(|i| Sample {
                at: i as f64 * 5.,
                stamp: format!("2026-12-29 12:{:02}:{:02}", i / 12, i * 5 % 60),
                mode: Mode::Battery,
                discharge: Some(10.),
                cpu: Some(20.),
                apu: Some(4.),
                capacity: Some(60.),
                ..Default::default()
            })
            .collect()
    }
    #[test]
    fn test_keeps_all_sample_times_and_short_peaks() {
        let mut h = session();
        for i in 61..=600 {
            let mut sample = h.back().unwrap().clone();
            sample.at = i as f64 * 5.;
            h.push_back(sample);
        }
        h[444].discharge = Some(27.5);
        let a = Trial::measure(&h, 3000.).unwrap();
        let b: Trial = serde_json::from_slice(&serde_json::to_vec(&a).unwrap()).unwrap();
        assert_eq!(b.samples.len(), 601);
        assert_eq!(b.samples[444], (2220000, 27.5));
        assert_eq!(b.samples.last(), Some(&(3000000, 10.)));
        assert!(b.valid());
    }
    #[test]
    fn battery_effect_uses_one_capacity() {
        let a = Trial::measure(&session(), 180.).unwrap();
        let mut b = a.clone();
        b.capacity = Some(54.);
        b.watts = 9.;
        let d = difference(&a, &b).unwrap();
        assert_eq!(d.percent, -10.);
        assert_eq!(d.runtime, Some((54., 324, 360)));
        assert_eq!(a.energy(), 0.5);
        b.source = Source::External;
        assert!(difference(&a, &b).is_none());
        assert!(difference(&b, &b).unwrap().runtime.is_none());
    }
    #[test]
    fn plugged_in_excludes_charging() {
        let mut h = session();
        for s in &mut h {
            s.discharge = None;
            s.mode = Mode::Charging;
            s.charge = Some(22.);
        }
        h.back_mut().unwrap().mode = Mode::Ac;
        h.back_mut().unwrap().charge = None;
        let t = Trial::from_csv(&h).unwrap();
        assert_eq!(t.watts, 4.);
        assert_eq!(t.source, Source::External);
        h[40].apu = None;
        assert_eq!(Trial::measure(&h, 180.).unwrap_err(), Issue::Missing);
    }
    #[test]
    fn source_and_gaps_are_checked_inside_the_selected_window() {
        let mut h = session();
        h[5].mode = Mode::Charging;
        assert_eq!(Trial::from_csv(&h).unwrap_err(), Issue::Mixed);
        assert!(Trial::measure(&h, 180.).is_ok());
        h.drain(45..49);
        assert_eq!(Trial::measure(&h, 180.).unwrap_err(), Issue::Gap);
        assert_eq!(Trial::measure(&h, 20.).unwrap_err(), Issue::Short);
    }
    #[test]
    fn timer_finishes_once_and_detects_unplug() {
        let mut b = Bench::default();
        let mut h = session();
        let last = h.pop_back().unwrap();
        b.start("Low brightness".into(), Source::Battery, 120.);
        b.observe(&h);
        assert!(b.run.is_some());
        h.push_back(last);
        b.observe(&h);
        b.observe(&h);
        assert!(b.run.is_none());
        assert_eq!(b.book.entries.len(), 1);
        assert_eq!(b.book.get(0).unwrap().name, "Low brightness");
        b.start("New".into(), Source::External, 300.);
        b.observe(&h);
        assert_eq!(b.notice, Some(Issue::Mixed));
        assert_eq!(b.book.entries.len(), 1);
    }
    #[test]
    fn persisted_slots_rename_and_delete() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!(
            "lp-test-{}-{}",
            std::process::id(),
            crate::sensors::now()
        ));
        let path = dir.join("tests.json");
        assert!(!path.exists());
        let mut b = Bench::at(path.clone());
        let mut t = Trial::from_csv(&session()).unwrap();
        t.name = "Práce".into();
        b.add(t.clone()).unwrap();
        t.name = "Video".into();
        b.add(t.clone()).unwrap();
        t.name = "Klid".into();
        b.add(t).unwrap();
        b.update(|book| book.select(0, 2)).unwrap();
        let mut b = Bench::at(path.clone());
        assert_eq!(b.book.get(0).unwrap().name, "Klid");
        assert_eq!(b.book.get(1).unwrap().name, "Práce");
        b.update(|book| {
            book.remove(1);
            book.entries[1].name = "Hra".into();
        })
        .unwrap();
        let mut b = Bench::at(path.clone());
        assert_eq!(b.book.get(0).unwrap().name, "Hra");
        assert!(b.book.get(1).is_none());
        fs::write(&path, "unreadable").unwrap();
        b = Bench::at(path.clone());
        assert_eq!(b.book.get(0).unwrap().name, "Hra");
        assert_eq!(fs::read_to_string(&path).unwrap(), "unreadable");
        fs::remove_file(dir.join("state.redb")).unwrap();
        b = Bench::at(path.clone());
        assert_eq!(b.update(|_| {}), Err(Issue::Unreadable));
        assert_eq!(fs::read_to_string(&path).unwrap(), "unreadable");
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn export_escapes_names() {
        let mut t = Trial::from_csv(&session()).unwrap();
        t.name = "=1+1;\"test\"".into();
        let mut b = Library::default();
        b.add(t);
        let mut csv = Vec::new();
        b.csv(&mut csv).unwrap();
        assert!(String::from_utf8(csv)
            .unwrap()
            .contains("A;\"'=1+1;\"\"test\"\"\";"));
    }
}

#[test]
#[ignore = "One-minute live Windows timer test"]
fn live_timed_comparison() {
    use crate::sensors::Sensors;
    let mut device = Sensors::new();
    let mut bench = Bench {
        duration: 0,
        ..Default::default()
    };
    let mut history = History::new();
    let pause = || std::thread::sleep(std::time::Duration::from_secs(5));
    device.sample(false);
    pause();
    let initial = device.sample(false);
    let source = Source::from_sample(&initial).expect("A known source is required");
    bench.start("Live QA".into(), source, initial.at);
    history.push_back(initial);
    for _ in 0..14 {
        pause();
        history.push_back(device.sample(false));
        bench.observe(&history);
        if bench.run.is_none() {
            break;
        }
    }
    assert_eq!(bench.notice, Some(Issue::Done));
    let trial = bench.book.get(0).unwrap();
    assert_eq!(trial.seconds, 60.);
    assert!(trial.watts > 0.);
    println!(
        "One minute on {:?} with {} samples. Average {:.2} W. Energy {:.4} Wh.",
        trial.source,
        history.len(),
        trial.watts,
        trial.energy()
    );
}
