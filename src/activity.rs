// Process V2 uses name:PID instances. Keep identities only in this short-lived
// view, never in the main history, saved settings or measurement export.
use crate::{data::GAP, sensors::Metric};
use std::collections::{BTreeMap, VecDeque};

pub type Counters = BTreeMap<String, f64>;
#[derive(Default, Debug, Clone)]
pub struct Row {
    pub count: usize,
    pub values: [Metric; 3],
}
pub type Rows = BTreeMap<String, Row>;
#[derive(Default, Debug, Clone)]
pub struct Batch {
    pub start: f64,
    pub end: f64,
    pub rows: Rows,
}
fn add(field: &mut Metric, n: f64) {
    *field = Some(field.unwrap_or_default() + n.max(0.));
}

pub fn group(cpu: Counters, io: Counters, gpu: &Counters, processors: u32) -> Rows {
    let mut ids = BTreeMap::new();
    let mut rows = Rows::new();
    for (column, map) in [cpu, io].into_iter().enumerate() {
        for (instance, value) in map {
            let Some((exe, suffix)) = instance.rsplit_once(':') else {
                continue;
            };
            let Ok(pid) = suffix.parse::<u32>() else {
                continue;
            };
            if pid == 0 || exe.is_empty() || exe == "_total" {
                continue;
            }
            let row = rows.entry(exe.to_string()).or_default();
            if ids.insert(pid, exe.to_owned()).is_none() {
                row.count += 1;
            }
            add(
                &mut row.values[column * 2],
                if column == 0 {
                    value / processors.max(1) as f64
                } else {
                    value / 1e6
                },
            );
        }
    }
    let mut engines = BTreeMap::<(&str, &str), f64>::new();
    for (instance, n) in gpu {
        let Some((pid, engine)) = instance
            .strip_prefix("pid_")
            .and_then(|v| v.split_once("_luid_"))
        else {
            continue;
        };
        let Some(exe) = pid.parse::<u32>().ok().and_then(|pid| ids.get(&pid)) else {
            continue;
        };
        *engines.entry((exe, engine)).or_default() += n.max(0.);
    }
    // Combine all processes of the same program on a shared engine,
    // then pick its busiest engine. Independent engines can run in parallel.
    for ((name, _), load) in engines {
        let row = rows.get_mut(name).unwrap();
        row.values[1] = Some(load.max(row.values[1].unwrap_or_default()).min(100.));
    }
    for row in rows.values_mut() {
        row.values[0] = row.values[0].map(|n| n.min(100.));
    }
    rows
}
#[derive(Default)]
pub struct Activity {
    batches: VecDeque<Batch>,
    pub sort: usize,
    pub average: bool,
    pub page: usize,
}
pub const PAGE_SIZE: usize = 6;
impl Activity {
    pub fn clear(&mut self) {
        self.batches.clear();
        self.page = 0;
    }
    pub fn push(&mut self, b: Batch) {
        if b.end <= b.start || b.end - b.start > GAP {
            self.clear();
            return;
        }
        if self
            .batches
            .back()
            .is_some_and(|last| (last.end - b.start).abs() > 0.01)
        {
            self.clear();
        }
        while self
            .batches
            .front()
            .is_some_and(|first| b.end - first.end >= 60.)
        {
            self.batches.pop_front();
        }
        self.batches.push_back(b);
    }
    pub fn duration(&self) -> f64 {
        let Some(b) = self.batches.back() else {
            return 0.;
        };
        if self.average {
            (b.end - self.batches[0].start).min(60.)
        } else {
            b.end - b.start
        }
    }
    // Report the latest list of running applications, weighting only available
    // observations for each individual counter.
    pub fn ranked(&self) -> Vec<(&str, Row)> {
        let Some(last) = self.batches.back() else {
            return Vec::new();
        };
        let mut items = Vec::new();
        for (name, row) in &last.rows {
            let mut r = row.clone();
            if self.average {
                let mut weight = [0.; 3];
                let mut sum = [0.; 3];
                for b in &self.batches {
                    let Some(v) = b.rows.get(name) else {
                        continue;
                    };
                    let dt = b.end - b.start.max(last.end - 60.);
                    for (i, n) in v.values.iter().enumerate() {
                        if let Some(value) = n {
                            sum[i] += value * dt;
                            weight[i] += dt;
                        }
                    }
                }
                r.values = std::array::from_fn(|i| {
                    if weight[i] > 0. {
                        Some(sum[i] / weight[i])
                    } else {
                        None
                    }
                });
            }
            items.push((name.as_str(), r));
        }
        let score = |r: &Row| r.values[self.sort].unwrap_or(-1.);
        items.sort_by(|(a, x), (b, y)| score(y).total_cmp(&score(x)).then_with(|| a.cmp(b)));
        items
    }
    pub fn demo() -> Self {
        let mut a = Self::default();
        for i in 0..12 {
            let mut rows = Rows::new();
            for (name, count, cpu, gpu, io) in [
                ("browser", 8, 15.2, Some(12.1), 0.18),
                ("video-editor", 3, 9.7, Some(32.8), 6.43),
                ("explorer", 1, 2.1, Some(1.0), 0.01),
                ("sync", 2, 3.8, None, 1.58),
                ("notes", 1, 0.7, Some(0.2), 0.),
                ("laptoppower", 1, 0.2, Some(0.1), 0.),
                ("music", 1, 0.9, None, 0.14),
                ("terminal", 2, 0.3, None, 0.01),
            ] {
                rows.insert(
                    name.to_owned(),
                    Row {
                        count,
                        values: [Some(cpu * (0.78 + 0.02 * i as f64)), gpu, Some(io)],
                    },
                );
            }
            a.push(Batch {
                start: i as f64 * 5.,
                end: (i + 1) as f64 * 5.,
                rows,
            });
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_engines_and_multi_process() {
        let map = |a: &[(&str, f64)]| a.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let r = group(
            map(&[
                ("idle:0", 80.),
                ("app:14", 40.),
                ("app:18", 24.),
                ("_total", 999.),
            ]),
            map(&[("app:14", 1e6), ("app:18", 1.5e6)]),
            &map(&[
                ("pid_14_luid_0_eng_0", 22.),
                ("pid_18_luid_0_eng_0", 19.),
                ("pid_18_luid_0_eng_1", 30.),
                ("pid_1_luid_0_eng_2", 77.),
            ]),
            4,
        );
        assert_eq!(r.len(), 1);
        assert_eq!(r["app"].count, 2);
        assert_eq!(r["app"].values, [Some(16.), Some(41.), Some(2.5)]);
    }
    #[test]
    fn rolling_window_respects_gaps_and_missing_values() {
        let mut a = Activity {
            average: true,
            ..Default::default()
        };
        for i in 0..7 {
            let start = 10. * i as f64;
            let r = Row {
                count: 1,
                values: [Some(start), None, if i == 3 { Some(4.) } else { None }],
            };
            a.push(Batch {
                start,
                end: start + 10.,
                rows: Rows::from([("app".into(), r)]),
            });
        }
        assert_eq!(a.duration(), 60.);
        assert_eq!(a.ranked()[0].1.values, [Some(35.), None, Some(4.)]);
        a.push(Batch {
            start: 70.,
            end: 104.,
            ..Default::default()
        });
        assert!(a.ranked().is_empty());
    }
    #[test]
    fn ranking_by_different_metrics() {
        let mut a = Activity::demo();
        assert_eq!(a.ranked()[0].0, "browser");
        a.sort = 1;
        assert_eq!(a.ranked()[0].0, "video-editor");
        a.sort = 2;
        assert_eq!(a.ranked()[0].0, "video-editor");
    }
}
