// Read the two historical session schemas and the current export. Only
// application-produced, unquoted numeric tables are accepted.
use crate::{
    data::{History, Series, RANGES},
    sensors::{Drive, Metric, Mode, Sample},
};
use std::{io::Read, path::Path};
use windows_sys::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::Time::SystemTimeToFileTime,
};

pub struct Recording {
    pub name: String,
    pub history: History,
    pub selection: Series,
    pub range: usize,
}
#[derive(Debug, PartialEq)]
pub enum Problem {
    Read,
    Schema,
    TooLarge,
    Row(usize),
}
const LIMIT: u64 = 16 * 1024 * 1024;
const BASE: &str = "Cas;Baterie_W;APU_W;Jadra_W;CPU_pct;GPU_pct;Zbyva_Wh";
const EXTRA: &str = ";Mode;Charge_W;Full_Wh;Level_pct;GPU_W;Cycles;Design_Wh";

fn digits(s: &str) -> Option<u16> {
    if !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}
fn time(s: &str) -> Option<f64> {
    if !s.is_ascii() || s.len() < 19 || s.len() > 40 {
        return None;
    }
    for (i, c) in [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')] {
        if s.as_bytes()[i] != c {
            return None;
        }
    }
    let st = SYSTEMTIME {
        wYear: digits(&s[..4])?,
        wMonth: digits(&s[5..7])?,
        wDayOfWeek: 0,
        wDay: digits(&s[8..10])?,
        wHour: digits(&s[11..13])?,
        wMinute: digits(&s[14..16])?,
        wSecond: digits(&s[17..19])?,
        wMilliseconds: 0,
    };
    let mut ft = FILETIME {
        dwHighDateTime: 0,
        dwLowDateTime: 0,
    };
    if unsafe { SystemTimeToFileTime(&st, &mut ft) } == 0 {
        return None;
    }
    let mut value = (((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64) as f64 / 1e7;
    let mut tail = &s[19..];
    if let Some(frac) = tail.strip_prefix('.') {
        let width = frac.bytes().take_while(|c| c.is_ascii_digit()).count();
        if !(1..=9).contains(&width) {
            return None;
        }
        value += frac[..width].parse::<u32>().ok()? as f64 / 10f64.powi(width as i32);
        tail = &frac[width..];
    }
    if !tail.is_empty() && tail != "Z" {
        if tail.len() != 6 || tail.as_bytes()[3] != b':' {
            return None;
        }
        let h = digits(&tail[1..3])?;
        let m = digits(&tail[4..])?;
        if h > 14 || m > 59 {
            return None;
        }
        let sign = match tail.as_bytes()[0] {
            b'+' => 1.,
            b'-' => -1.,
            _ => return None,
        };
        value -= sign * (3600. * h as f64 + 60. * m as f64);
    }
    Some(value)
}

fn num(s: &str, limit: f64) -> Option<Metric> {
    if s.is_empty() {
        return Some(None);
    }
    let n = s.parse::<f64>().ok()?;
    (n.is_finite() && (0.0..=limit).contains(&n)).then_some(Some(n))
}
struct Schema {
    drives: Vec<String>,
    extended: bool,
    elapsed: bool,
    breaks: bool,
    sleep: bool,
}
impl Schema {
    fn read(header: &str) -> Option<Self> {
        let rest = header.trim_start_matches('\u{feff}').strip_prefix(BASE)?;
        let sleep = rest.ends_with(";Sleep_s;Sleep_Wh");
        let rest = rest.strip_suffix(";Sleep_s;Sleep_Wh").unwrap_or(rest);
        let breaks = rest.ends_with(";Restart");
        let rest = rest.strip_suffix(";Restart").unwrap_or(rest);
        let elapsed = rest.ends_with(";Elapsed_s");
        if (breaks || sleep) && !elapsed {
            return None;
        }
        let rest = rest.strip_suffix(";Elapsed_s").unwrap_or(rest);
        let extended = rest.ends_with(EXTRA);
        if elapsed && !extended {
            return None;
        }
        let mut names = rest.strip_suffix(EXTRA).unwrap_or(rest);
        let mut drives = Vec::new();
        while !names.is_empty() {
            let (prefix, _) = names.strip_prefix(';')?.split_once('_')?;
            if prefix.is_empty()
                || prefix.len() > 26
                || !prefix.bytes().all(|c| c.is_ascii_alphanumeric())
                || drives.len() >= 32
            {
                return None;
            }
            let fields = format!(";{prefix}_aktivita_pct;{prefix}_cteni_MBs;{prefix}_zapis_MBs");
            names = names.strip_prefix(&fields)?;
            drives.push(if prefix.starts_with("Disk") {
                prefix.to_owned()
            } else {
                format!("{prefix}:")
            });
        }
        Some(Self {
            drives,
            extended,
            elapsed,
            breaks,
            sleep,
        })
    }
    fn row(&self, line: &str) -> Option<Sample> {
        let mut cells = line.split(';');
        let stamp = cells.next()?;
        let at = time(stamp)?;
        let mut sample = Sample {
            stamp: stamp[..19].replace('T', " "),
            at,
            discharge: num(cells.next()?, 1000.)?,
            apu: num(cells.next()?, 1000.)?,
            cores: num(cells.next()?, 1000.)?,
            cpu: num(cells.next()?, 100.)?,
            gpu: num(cells.next()?, 100.)?,
            remaining: num(cells.next()?, 1000.)?,
            ..Default::default()
        };
        for (i, letter) in self.drives.iter().enumerate() {
            sample.disks.push(Drive {
                index: i as u32,
                letter: letter.clone(),
                active: num(cells.next()?, 100.)?,
                read: num(cells.next()?, 1e7)?,
                write: num(cells.next()?, 1e7)?,
                ..Default::default()
            });
        }
        if self.extended {
            sample.mode = match cells.next()? {
                "Battery" => Mode::Battery,
                "Charging" => Mode::Charging,
                "Ac" => Mode::Ac,
                "Unknown" => Mode::Unknown,
                _ => return None,
            };
            sample.charge = num(cells.next()?, 1000.)?;
            sample.capacity = num(cells.next()?, 1000.)?;
            sample.percent = num(cells.next()?, 100.)?;
            sample.gpu_w = num(cells.next()?, 1000.)?;
            sample.cycles = match cells.next()? {
                "" => None,
                x => Some(x.parse().ok()?),
            };
            sample.design = num(cells.next()?, 1000.)?;
            if sample.charge.is_some() && sample.mode != Mode::Charging
                || sample.discharge.is_some() && sample.mode != Mode::Battery
            {
                return None;
            }
            if self.elapsed {
                sample.at = num(cells.next()?, 86400.)??;
                if self.breaks {
                    sample.restart = match cells.next()? {
                        "1" => true,
                        "0" => false,
                        _ => return None,
                    };
                }
                if self.sleep {
                    sample.sleep = match (cells.next()?, cells.next()?) {
                        ("", "") => None,
                        (secs, wh) => Some(crate::sleep::Estimate::checked(
                            &sample,
                            num(secs, 31536000.)??,
                            num(wh, 500.)??,
                        )?),
                    };
                }
            }
        } else if sample.discharge.is_some() {
            sample.mode = Mode::Battery;
        }
        if cells.next().is_some() {
            return None;
        }
        Some(sample)
    }
}

impl Recording {
    pub fn open(path: &Path) -> Result<Self, Problem> {
        let mut text = String::new();
        let file = std::fs::File::open(path).map_err(|_| Problem::Read)?;
        if file.metadata().map_err(|_| Problem::Read)?.len() > LIMIT {
            return Err(Problem::TooLarge);
        }
        file.take(LIMIT + 1)
            .read_to_string(&mut text)
            .map_err(|_| Problem::Read)?;
        if text.len() as u64 > LIMIT {
            return Err(Problem::TooLarge);
        }
        Self::parse(
            &text,
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
        )
    }
    fn parse(input: &str, name: String) -> Result<Self, Problem> {
        let mut lines = input.lines();
        let schema = Schema::read(lines.next().ok_or(Problem::Schema)?).ok_or(Problem::Schema)?;
        let mut history = History::new();
        let mut origin = None;
        for (i, line) in lines.enumerate() {
            if history.len() >= 20000 {
                return Err(Problem::TooLarge);
            }
            let mut s = schema.row(line).ok_or(Problem::Row(i + 2))?;
            s.at -= *origin.get_or_insert(s.at);
            if s.at > 21616.01 {
                return Err(Problem::TooLarge);
            }
            if let Some(prev) = history.back() {
                if let Some(span) = s.sleep {
                    if prev.mode != Mode::Battery
                        || prev.capacity != s.capacity
                        || !crate::sleep::matches_gap(s.at - prev.at, span.seconds)
                        || prev
                            .remaining
                            .zip(s.remaining)
                            .is_none_or(|(a, b)| a < b || a < span.wh)
                    {
                        return Err(Problem::Row(i + 2));
                    }
                }
                if s.at < prev.at {
                    return Err(Problem::Row(i + 2));
                }
                // Older versions exported timestamps at whole-second precision.
                // Keep the last reading for duplicate times, without inventing time.
                if s.at == prev.at {
                    if prev.sleep.is_some() {
                        return Err(Problem::Row(i + 2));
                    }
                    history.pop_back();
                }
            }
            history.push_back(s);
        }
        let last = history.back().ok_or(Problem::Schema)?;
        let selection = Series::list(last)
            .into_iter()
            .find(|m| history.iter().any(|s| m.read(s).is_some()))
            .ok_or(Problem::Schema)?;
        let range = RANGES.len();
        Ok(Self {
            name,
            history,
            selection,
            range,
        })
    }
}
pub fn pick(history: &History, metric: Series, seconds: f64, column: Option<u32>) -> Option<f64> {
    let end = history.back()?.at;
    let target = column.map(|x| end - seconds * (700. - x.min(700) as f64) / 700.);
    let visible = history
        .iter()
        .filter(|s| end - s.at <= seconds && metric.read(s).is_some());
    if let Some(at) = target {
        let near = visible.min_by(|a, b| (a.at - at).abs().total_cmp(&(b.at - at).abs()))?;
        ((near.at - at).abs() <= 8.0_f64.max(seconds / 700.)).then_some(near.at)
    } else {
        visible
            .max_by(|a, b| metric.read(a).unwrap().total_cmp(&metric.read(b).unwrap()))
            .map(|s| s.at)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{csv, stats};
    const OLD: &str = "2026-12-28T16:58:21.8017630+01:00;16.08;6.33;2.94;13.8;2.9;59.85";
    #[test]
    fn legacy_and_offsets() {
        let input =
            format!("\u{feff}{BASE}\r\n{OLD}\r\n2026-12-28T15:58:26.801763Z;10;5;1;10;2;59\r\n");
        let r = Recording::parse(&input, String::new()).unwrap();
        assert_eq!(r.history.len(), 2);
        assert_eq!(r.range, RANGES.len());
        assert!((stats(&r.history, Series::Draw, 180., false).sum - 65.2).abs() < 0.001);
        assert_eq!(pick(&r.history, r.selection, 180., None), Some(0.));
        assert_eq!(pick(&r.history, r.selection, 180., Some(700)), Some(5.));
        assert_eq!(pick(&r.history, r.selection, 180., Some(0)), None);
    }
    #[test]
    fn reject_corrupt_and_wrong_kind() {
        for s in [
            "Drive;Source;Percent\n".into(),
            format!("{BASE}\n{}", OLD.replace("16.08", "NaN")),
            format!("{BASE}\n{}", OLD.replace("12-28", "02-31")),
            format!("{BASE}\n{OLD}\n{}", OLD.replace("16:58", "15:58")),
            format!("{BASE}\n{OLD}\n{}", OLD.replace("12-28", "12-29")),
        ] {
            assert!(Recording::parse(&s, String::new()).is_err());
        }
    }
    #[test]
    fn imported_charging_stays_separate() {
        let input =
            format!("{BASE}{EXTRA}\n2026-10-28T16:58:21;;4;2;2;3;31;Charging;15;60;51;;6;60\n");
        let r = Recording::parse(&input, String::new()).unwrap();
        assert_eq!(r.selection, Series::Charge);
        assert_eq!(r.history[0].discharge, None);
        assert_eq!(r.history[0].charge, Some(15.));
    }
    #[test]
    fn sleep_columns_validate_time_energy_and_boundaries() {
        let mut h = History::new();
        for (at, wh) in [(0., 42.), (1800., 41.7)] {
            h.push_back(Sample {
                stamp: "2026-12-28 16:58:21".into(),
                at,
                mode: Mode::Battery,
                capacity: Some(60.),
                remaining: Some(wh),
                discharge: Some(10.),
                ..Default::default()
            });
        }
        h[1].sleep = crate::sleep::Estimate::checked(&h[1], 1800., 0.3);
        let mut bytes = Vec::new();
        csv(&h, &mut bytes).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        let recording = Recording::parse(&text, String::new()).unwrap();
        assert_eq!(recording.history[1].sleep, h[1].sleep);
        assert!(recording.history[0].sleep.is_none());
        for invalid in [";1200;0.3000", ";1800;43", ";1800;NaN", ";0;0", ";1800;"] {
            let bad = text.replace(";1800.000000;0.3000", invalid);
            assert!(Recording::parse(&bad, String::new()).is_err());
        }
    }
    #[test]
    fn export_round_trip_preserves_subseconds_and_discards_apps() {
        let mut h = History::new();
        for at in [8.125, 8.5, 12.875] {
            let mut s = Sample {
                stamp: "2026-12-28 16:58:21".into(),
                at,
                mode: Mode::Battery,
                discharge: Some(9.),
                ..Default::default()
            };
            s.disks.push(Drive {
                letter: "C:".into(),
                active: Some(3.),
                ..Default::default()
            });
            s.apps = Some(crate::activity::Batch::default());
            s.apps
                .as_mut()
                .unwrap()
                .rows
                .insert("private_exe".into(), Default::default());
            h.push_back(s);
        }
        let mut out = Vec::new();
        csv(&h, &mut out).unwrap();
        let input = String::from_utf8(out).unwrap();
        assert!(!input.contains("private_exe"));
        let r = Recording::parse(&input, String::new()).unwrap();
        assert_eq!(r.history.len(), 3);
        assert_eq!(r.history[2].at, 4.75);
        assert_eq!(r.history[2].disks[0].active, Some(3.));
    }
}
