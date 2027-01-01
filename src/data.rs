use crate::sensors::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    io::{self, Write},
    path::PathBuf,
};
#[derive(Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, Debug)]
pub enum Lang {
    #[default]
    Cs,
    En,
}
impl Lang {
    pub fn t<'a>(self, cs: &'a str, en: &'a str) -> &'a str {
        if self == Lang::Cs {
            cs
        } else {
            en
        }
    }
    pub fn title(self) -> &'static str {
        self.t("Spotřeba notebooku", "Laptop Power")
    }
    pub fn num(self, n: Metric, d: usize) -> String {
        n.map(|v| {
            let s = format!("{v:.d$}");
            if self == Lang::Cs {
                s.replace('.', ",")
            } else {
                s
            }
        })
        .unwrap_or_else(|| "—".into())
    }
    pub fn unit(self, n: Metric, d: usize, u: &str) -> String {
        if n.is_none() {
            return "—".into();
        }
        format!("{} {u}", self.num(n, d))
    }
    pub fn mode(self, s: &Sample) -> &'static str {
        match s.mode {
            Mode::Battery => self.t("Na baterii", "On battery"),
            Mode::Charging => self.t("Nabíjení", "Charging"),
            Mode::Ac => self.t("Ze sítě", "Plugged in"),
            Mode::Unknown => self.t("Bez údajů", "Unavailable"),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, Debug)]
pub enum Theme {
    #[default]
    System,
    Blue,
    Light,
    Dark,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub lang: Lang,
    pub theme: Theme,
    pub hide: bool,
    pub interval: usize,
    pub range: usize,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            lang: Lang::default(),
            theme: Theme::default(),
            hide: true,
            interval: 0,
            range: 0,
        }
    }
}
impl Prefs {
    pub(crate) fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
            .join("LaptopPower")
            .join("settings.json")
    }
    pub fn load() -> Self {
        let mut p: Self = crate::storage::load(&Self::path(), |_| true)
            .ok()
            .flatten()
            .unwrap_or_default();
        p.interval = p.interval.min(3);
        p.range = p.range.min(3);
        p
    }
    pub fn save(&self) -> io::Result<()> {
        crate::storage::save(&Self::path(), self)
    }
    pub fn seconds(&self, visible: bool) -> u32 {
        [if visible { 5 } else { 10 }, 2, 5, 10][self.interval]
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Series {
    #[default]
    Draw,
    Charge,
    Chip,
    CpuCores,
    Cpu,
    Gpu,
    Disk(u32),
}
impl Series {
    pub fn read(self, s: &Sample) -> Metric {
        match self {
            Self::Draw => s.discharge,
            Self::Charge => s.charge,
            Self::Chip => s.apu,
            Self::CpuCores => s.cores,
            Self::Cpu => s.cpu,
            Self::Gpu => s.gpu,
            Self::Disk(i) => s.disks.iter().find(|d| d.index == i)?.active,
        }
    }
    pub fn unit(self) -> &'static str {
        match self {
            Self::Cpu | Self::Gpu | Self::Disk(_) => "%",
            _ => "W",
        }
    }
    pub fn name(self, l: Lang, s: &Sample) -> String {
        match self {
            Self::Draw => l.t("Odběr z baterie", "Battery draw"),
            Self::Charge => l.t("Nabíjení", "Charging power"),
            Self::Chip => l.t("Příkon čipu", "Chip power"),
            Self::CpuCores => l.t("Příkon jader CPU", "CPU core power"),
            Self::Cpu => l.t("Vytížení CPU", "CPU usage"),
            Self::Gpu => l.t("Vytížení GPU", "GPU usage"),
            Self::Disk(i) => {
                return format!(
                    "{}  {}",
                    l.t("Aktivita", "Activity"),
                    s.disks
                        .iter()
                        .find(|d| d.index == i)
                        .map(|d| d.letter.clone())
                        .unwrap_or_else(|| format!("#{i}"))
                )
            }
        }
        .into()
    }
    pub fn list(s: &Sample) -> Vec<Self> {
        [
            Self::Draw,
            Self::Charge,
            Self::Chip,
            Self::CpuCores,
            Self::Cpu,
            Self::Gpu,
        ]
        .into_iter()
        .chain(s.disks.iter().map(|d| Self::Disk(d.index)))
        .collect()
    }
}
pub const RANGES: [f64; 4] = [180., 900., 3600., 21600.];
pub const GAP: f64 = 16.;
pub type History = VecDeque<Sample>;
pub fn record(h: &mut History, s: Sample) {
    while h.front().is_some_and(|p| s.at - p.at > 21600. + GAP) {
        h.pop_front();
    }
    h.push_back(s)
}
#[derive(Default, Clone, Copy)]
pub struct Stats {
    pub sum: f64,
    pub elapsed: f64,
    pub peak: Metric,
    pub low: Metric,
}
impl Stats {
    pub fn mean(self) -> Metric {
        if self.elapsed > 0. {
            Some(self.sum / self.elapsed)
        } else {
            None
        }
    }
    pub fn wh(self) -> Metric {
        (self.elapsed > 0.).then_some(self.sum / 3600.)
    }
}
// Integrate only observed intervals. For runtime, use the contiguous discharge tail.
pub fn stats(h: &History, metric: Series, seconds: f64, continuous: bool) -> Stats {
    let mut res = Stats::default();
    let Some(last) = h.back() else {
        return res;
    };
    let start = last.at - seconds;
    let mut prev = None;
    for s in h.iter().rev() {
        if continuous && (s.mode == Mode::Battery) != (last.mode == Mode::Battery) {
            break;
        }
        let value = metric.read(s);
        if let Some((end, Some(b))) = prev {
            if let Some(a) = value.filter(|_| end > s.at && end - s.at <= GAP) {
                let dt = end - s.at.max(start);
                let left = b + (a - b) * dt / (end - s.at);
                res.elapsed += dt;
                res.sum += dt * (left + b) * 0.5;
                // The clipped boundary contributes to energy, but is not a recorded sample.
            } else if continuous {
                break;
            }
        } else if continuous && value.is_none() {
            break;
        }
        if let Some(v) = value.filter(|_| s.at >= start) {
            res.low = Some(res.low.unwrap_or(v).min(v));
            res.peak = Some(res.peak.unwrap_or(v).max(v));
        }
        if s.at <= start || (continuous && s.restart) {
            break;
        }
        prev = (!s.restart).then_some((s.at, value));
    }
    res
}
pub fn runtime(h: &History) -> Option<String> {
    let d = stats(h, Series::Draw, 180., true);
    if d.elapsed < 30. {
        return None;
    }
    let minutes = (60. * h.back()?.remaining? / d.mean()?.max(0.01)).round() as u32;
    Some(format!("{} h {:02} min", minutes / 60, minutes % 60))
}
#[derive(Clone)]
pub struct Reference {
    pub at: f64,
    pub series: Series,
    pub mean: f64,
    pub chip: Metric,
    pub disks: Vec<(String, Metric)>,
}
impl Reference {
    pub fn new(h: &History) -> Option<Self> {
        let last = h.back()?;
        let series = if last.mode == Mode::Battery {
            Series::Draw
        } else {
            Series::Chip
        };
        let stat = stats(h, series, 180., true);
        if stat.elapsed < 179.99 {
            return None;
        }
        let full_average = |series| {
            let v = stats(h, series, 180., true);
            if v.elapsed >= 179.99 {
                v.mean()
            } else {
                None
            }
        };
        Some(Self {
            at: last.at,
            series,
            mean: stat.mean()?,
            chip: full_average(Series::Chip),
            disks: last
                .disks
                .iter()
                .map(|d| (d.letter.clone(), full_average(Series::Disk(d.index))))
                .collect(),
        })
    }
}
pub fn csv(h: &History, mut out: impl Write) -> io::Result<()> {
    let breaks = h.iter().any(|s| s.restart);
    let sleep = h.iter().any(|s| s.sleep.is_some());
    let mut ids = std::collections::BTreeMap::new();
    for s in h {
        for d in &s.disks {
            ids.insert(d.index, d.letter.clone());
        }
    }
    let mut columns = ids.into_iter().collect::<Vec<_>>();
    columns.sort_by_key(|(_, name)| name.clone());
    write!(
        out,
        "\u{feff}Cas;Baterie_W;APU_W;Jadra_W;CPU_pct;GPU_pct;Zbyva_Wh"
    )?;
    for (id, name) in &columns {
        let prefix = name
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .collect::<String>();
        let prefix = if prefix.is_empty() {
            format!("Disk{id}")
        } else {
            prefix
        };
        write!(
            out,
            ";{prefix}_aktivita_pct;{prefix}_cteni_MBs;{prefix}_zapis_MBs"
        )?;
    }
    writeln!(
        out,
        ";Mode;Charge_W;Full_Wh;Level_pct;GPU_W;Cycles;Design_Wh;Elapsed_s{}{}\r",
        if breaks { ";Restart" } else { "" },
        if sleep { ";Sleep_s;Sleep_Wh" } else { "" }
    )?;
    let val = |v: Metric| v.map(|n| format!("{n:.4}")).unwrap_or_default();
    for s in h {
        write!(out, "{}", s.stamp.replace(' ', "T"))?;
        for v in [s.discharge, s.apu, s.cores, s.cpu, s.gpu, s.remaining] {
            write!(out, ";{}", val(v))?;
        }
        for (i, _) in &columns {
            if let Some(d) = s.disks.iter().find(|d| d.index == *i) {
                for v in [d.active, d.read, d.write] {
                    write!(out, ";{}", val(v))?;
                }
            } else {
                write!(out, ";;;")?;
            }
        }
        write!(
            out,
            ";{:?};{};{};{};{};{};{};{:.6}{}",
            s.mode,
            val(s.charge),
            val(s.capacity),
            val(s.percent),
            val(s.gpu_w),
            s.cycles.map(|n| n.to_string()).unwrap_or_default(),
            val(s.design),
            s.at - h[0].at,
            if !breaks {
                ""
            } else if s.restart {
                ";1"
            } else {
                ";0"
            }
        )?;
        if sleep {
            if let Some(span) = s.sleep {
                write!(out, ";{:.6};{:.4}", span.seconds, span.wh)?;
            } else {
                write!(out, ";;")?;
            }
        }
        writeln!(out, "\r")?;
    }
    out.flush()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn at(t: f64, v: f64) -> Sample {
        Sample {
            at: t,
            discharge: Some(v),
            remaining: Some(40.),
            mode: Mode::Battery,
            ..Default::default()
        }
    }
    #[test]
    fn weighted_and_clipped() {
        let h = History::from([at(0., 2.), at(10., 12.), at(12., 12.)]);
        let d = stats(&h, Series::Draw, 6., false);
        assert_eq!(d.low, Some(12.));
        assert_eq!(d.sum, 64.);
        assert_eq!(d.elapsed, 6.);
    }
    #[test]
    fn gap_and_runtime() {
        let mut h = History::from([at(0., 10.), at(10., 10.), at(20., 10.), at(30., 10.)]);
        assert_eq!(runtime(&h).as_deref(), Some("4 h 00 min"));
        record(&mut h, at(108., 42.));
        assert_eq!(runtime(&h), None);
        assert_eq!(stats(&h, Series::Draw, 180., false).sum, 300.);
    }
    #[test]
    fn reference_requires_coverage() {
        let mut h = History::new();
        for i in 0..18 {
            record(&mut h, at(i as f64 * 10., 12.));
        }
        assert!(Reference::new(&h).is_none());
        record(&mut h, at(180., 12.));
        assert_eq!(Reference::new(&h).unwrap().mean, 12.);
        record(
            &mut h,
            Sample {
                at: 185.,
                charge: Some(30.),
                mode: Mode::Charging,
                ..Default::default()
            },
        );
        assert!(Reference::new(&h).is_none());
        assert_eq!(runtime(&h), None);
    }
    #[test]
    fn changing_source_restarts_baseline() {
        let mut h = History::new();
        for i in 0..=18 {
            let mut s = at(i as f64 * 10., 9.);
            s.apu = Some(4.);
            record(&mut h, s);
        }
        record(
            &mut h,
            Sample {
                at: 185.,
                apu: Some(7.),
                mode: Mode::Ac,
                ..Default::default()
            },
        );
        assert!(Reference::new(&h).is_none());
        assert_eq!(stats(&h, Series::Chip, 180., false).elapsed, 180.);
    }
    #[test]
    fn csv_has_stable_columns_and_blanks() {
        let mut s = at(10., 10.);
        s.disks.push(Drive {
            index: 1,
            letter: "C:".into(),
            ..Default::default()
        });
        let mut out = Vec::new();
        csv(&History::from([s, Sample::default()]), &mut out).unwrap();
        let t = String::from_utf8(out).unwrap();
        assert!(t.contains("C_aktivita_pct"));
        assert!(t.contains(";Unknown;;;;;;"));
        assert!(t.lines().all(|l| l.split(';').count() == 18));
    }
    #[test]
    fn bilingual_settings() {
        let p = Prefs {
            lang: Lang::En,
            theme: Theme::Dark,
            hide: true,
            ..Default::default()
        };
        assert_eq!(
            serde_json::from_str::<Prefs>(&serde_json::to_string(&p).unwrap()).unwrap(),
            p
        );
        assert_eq!(Lang::Cs.unit(Some(1.5), 1, "W"), "1,5 W");
    }
}
