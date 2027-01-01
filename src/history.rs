//! Rolling, private sensor history. A transaction writes only the next batch
//! and removes expired batches. One writer, no timer or auxiliary process.
use crate::{
    data::{record, History, GAP},
    sensors::Sample,
};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, fs, path::Path, time::SystemTime};

const READINGS: TableDefinition<u64, &[u8]> = TableDefinition::new("measurements_v1");
const PERIOD: f64 = 30.;
const RETENTION: f64 = 21600. + GAP;
const MAX_PENDING: usize = 180;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Serialize, Deserialize)]
struct Batch {
    // UTC connects separate boots. Intervals within each run use the performance counter.
    utc: f64,
    points: VecDeque<Sample>,
}

pub struct Journal {
    db: Database,
    offset: f64,
    pending: Batch,
    ends: VecDeque<(u64, f64)>,
    last_attempt: Option<f64>,
    first: bool,
    pub failed: bool,
}

pub fn utc() -> f64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

impl Journal {
    pub fn open(dir: &Path, now: f64, wall: f64) -> Result<(Self, History)> {
        fs::create_dir_all(dir)?;
        let db = Database::builder()
            .set_cache_size(1024 * 1024)
            .create(dir.join("readings.redb"))?;
        let read = db.begin_read()?;
        let mut history = History::new();
        let mut ends = VecDeque::new();
        let mut offset = 0.;
        match read.open_table(READINGS) {
            Ok(table) => {
                for row in table.iter()? {
                    let (key, value) = row?;
                    let batch: Batch = serde_json::from_slice(value.value())?;
                    if batch.points.is_empty() || batch.points.len() > MAX_PENDING {
                        return Err("invalid measurement batch".into());
                    }
                    for sample in batch.points {
                        if !sample.at.is_finite()
                            || history.back().is_some_and(|s| sample.at <= s.at)
                        {
                            return Err("invalid measurement time".into());
                        }
                        record(&mut history, sample);
                    }
                    let end = history.back().unwrap().at;
                    ends.push_back((key.value(), end));
                    // A backwards wall clock must never reorder readings. The explicit
                    // restart marker prevents integration across even very short gaps.
                    offset = end + (wall - batch.utc).max(0.001) - now;
                }
            }
            Err(redb::TableError::TableDoesNotExist(_)) => (),
            Err(e) => return Err(e.into()),
        }
        for sample in &mut history {
            sample.at -= offset;
        }
        Ok((
            Self {
                db,
                offset,
                ends,
                pending: Batch {
                    utc: wall,
                    points: VecDeque::new(),
                },
                last_attempt: None,
                first: true,
                failed: false,
            },
            history,
        ))
    }

    pub fn observe(&mut self, sample: &mut Sample, wall: f64) {
        sample.restart = self.first && !self.ends.is_empty();
        self.first = false;
        // Never clone process counters into the persistence queue.
        let apps = sample.apps.take();
        let mut point = sample.clone();
        sample.apps = apps;
        point.at += self.offset;
        if self.pending.points.len() >= MAX_PENDING {
            self.pending.points.pop_front();
        }
        self.pending.points.push_back(point);
        self.pending.utc = wall;
        if self.last_attempt.is_none_or(|t| sample.at - t >= PERIOD) {
            self.last_attempt = Some(sample.at);
            self.flush();
        }
    }

    pub fn flush(&mut self) {
        if !self.pending.points.is_empty() {
            self.failed = self.commit().is_err();
        }
    }
    fn commit(&mut self) -> Result<()> {
        let end = self.pending.points.back().unwrap().at;
        let key = self
            .ends
            .back()
            .map_or(Some(1), |(id, _)| id.checked_add(1))
            .ok_or("measurement key overflow")?;
        let expired = self
            .ends
            .iter()
            .take_while(|(_, t)| end - t > RETENTION)
            .count();
        let bytes = serde_json::to_vec(&self.pending)?;
        let write = self.db.begin_write()?;
        {
            let mut table = write.open_table(READINGS)?;
            table.insert(key, bytes.as_slice())?;
            for (id, _) in self.ends.iter().take(expired) {
                table.remove(*id)?;
            }
        }
        write.commit()?;
        self.ends.drain(..expired);
        self.ends.push_back((key, end));
        self.pending.points.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::{csv, stats, Series},
        recording::Recording,
        sensors::{Drive, Mode},
        trials::{Issue, Trial},
    };
    use std::{path::PathBuf, process::Command};

    fn test_dir() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "lp-journal-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        path
    }
    fn sample(at: f64) -> Sample {
        Sample {
            at,
            stamp: "2026-01-03 04:05:06".into(),
            mode: Mode::Battery,
            discharge: Some(9.),
            remaining: Some(44.),
            disks: vec![Drive {
                index: 1,
                letter: "D:".into(),
                active: Some(25.),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn sleep_survives_retention_reopen_and_csv_without_fake_samples() {
        let dir = test_dir();
        let (mut writer, _) = Journal::open(&dir, 0., 0.).unwrap();
        let mut start = sample(10.);
        start.capacity = Some(60.);
        writer.observe(&mut start, 10.);
        let mut end = sample(28810.);
        end.capacity = Some(60.);
        end.remaining = Some(40.);
        end.sleep = crate::sleep::Estimate::checked(&end, 28800., 4.);
        writer.observe(&mut end, 28810.);
        drop(writer);
        let (db, history) = Journal::open(&dir, 0., 28812.).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].sleep.unwrap().watts(), 0.5);
        let path = dir.join("session.csv");
        csv(&history, fs::File::create(&path).unwrap()).unwrap();
        let file = Recording::open(&path).unwrap();
        assert_eq!(file.history[0].sleep, end.sleep);
        assert_eq!(file.history[0].discharge, Some(9.));
        drop(db);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn flush_reboot_and_csv_preserve_discontinuities() {
        let dir = test_dir();
        let (mut writer, empty) = Journal::open(&dir, 900., 1000.).unwrap();
        assert!(empty.is_empty());
        for i in 0..=4 {
            let at = i as f64 * 5.;
            writer.observe(&mut sample(900. + at), 1000. + at);
        }
        assert_eq!(writer.ends.len(), 1);
        writer.flush();
        assert!(!writer.failed);
        drop(writer);
        let (mut writer, mut h) = Journal::open(&dir, 5., 1022.).unwrap();
        assert_eq!(h.len(), 5);
        assert_eq!(h.back().unwrap().at, 3.);
        assert_eq!(h[0].disks[0].active, Some(25.));
        for i in 0..=4 {
            let at = i as f64 * 5.;
            let mut s = sample(5. + at);
            writer.observe(&mut s, 1022. + at);
            record(&mut h, s);
        }
        writer.flush();
        drop(writer);
        assert!(h[5].restart);
        assert_eq!(stats(&h, Series::Draw, 180., false).elapsed, 40.);
        assert_eq!(stats(&h, Series::Draw, 180., true).elapsed, 20.);
        assert_eq!(Trial::measure(&h, 30.).unwrap_err(), Issue::Gap);
        let path = dir.join("session.csv");
        csv(&h, fs::File::create(&path).unwrap()).unwrap();
        let file = Recording::open(&path).unwrap();
        assert_eq!(stats(&file.history, Series::Draw, 180., false).elapsed, 40.);
        let (db, h) = Journal::open(&dir, 2., 999.).unwrap(); // system clock moved back
        assert!(h.back().unwrap().at < 2.);
        assert_eq!(h.len(), 10);
        assert!(h[5].restart);
        drop(db);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn bounded_graph_and_previous_after_long_shutdown() {
        let dir = test_dir();
        let (mut log, _) = Journal::open(&dir, 0., 0.).unwrap();
        for t in [1., 5., 15., 31., 45., 21618.] {
            log.observe(&mut sample(t), t);
        }
        assert!(!log.failed);
        assert_eq!(log.ends.len(), 2);
        drop(log);
        let (log, h) = Journal::open(&dir, crate::sensors::now(), 87000.).unwrap();
        assert_eq!(h.len(), 5);
        let mut app = crate::App::default();
        app.recover(h);
        assert!(app.history.is_empty());
        let previous = app.previous.as_ref().unwrap();
        assert_eq!(previous.history.len(), 5);
        assert_eq!(previous.history[0].at, 0.);
        assert_eq!(previous.history.back().unwrap().at, 21613.);
        drop(log);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn restoring_live_data_waits_for_current_sensors() {
        let mut app = crate::App::default();
        app.recover([sample(-6.), sample(-1.)].into());
        assert!(app.history.is_empty());
        let mut s = sample(1.);
        s.restart = true;
        app.push(s);
        assert_eq!(app.history.len(), 3);
        assert_eq!(app.last().at, 1.);
        assert_eq!(stats(&app.history, Series::Draw, 180., true).elapsed, 0.);
        app.file = app.previous.take();
        app.reviewing_previous = true;
        app.push(sample(6.));
        assert_eq!(app.chart_history().len(), 2);
        app.close_recording();
        assert_eq!(app.chart_history().len(), 4);
        assert!(app.previous.is_some());
    }

    #[test]
    #[ignore = "Volume test with more than 700 durable disk transactions"]
    fn full_window() {
        let dir = test_dir();
        let (mut writer, _) = Journal::open(&dir, 0., 0.).unwrap();
        for t in (0..=21900).step_by(2) {
            let at = t as f64;
            writer.observe(&mut sample(at), at);
        }
        writer.flush();
        assert!(!writer.failed);
        assert!(writer.ends.len() <= 722);
        drop(writer);
        let size = fs::metadata(dir.join("readings.redb")).unwrap().len();
        let start = std::time::Instant::now();
        let (writer, h) = Journal::open(&dir, 10., 21910.).unwrap();
        println!(
            "reopened {} samples in {:?}, {} bytes",
            h.len(),
            start.elapsed(),
            size
        );
        assert_eq!(h.len(), 10809);
        assert_eq!(stats(&h, Series::Draw, 21600., false).elapsed, 21600.);
        drop(writer);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn abrupt_process_exit() {
        const CHILD: &str = "LAPTOP_POWER_JOURNAL_CHILD";
        if let Some(path) = std::env::var_os(CHILD) {
            let (mut writer, _) = Journal::open(Path::new(&path), 0., 0.).unwrap();
            for at in [0., 10., 20., 30., 40., 50.] {
                let mut s = sample(at);
                let mut apps = crate::activity::Batch::default();
                apps.rows.insert("private_exe".into(), Default::default());
                s.apps = Some(apps);
                writer.observe(&mut s, at);
                assert!(s.apps.is_some());
            }
            assert!(!writer.failed);
            // Exit without destructors, leaving the last batch solely in memory.
            std::process::exit(0);
        }
        let dir = test_dir();
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "history::tests::abrupt_process_exit"])
            .env(CHILD, &dir)
            .status()
            .unwrap();
        assert!(status.success());
        let (writer, h) = Journal::open(&dir, 0., 60.).unwrap();
        assert_eq!(h.len(), 4);
        assert!(h.iter().all(|s| s.apps.is_none()));
        assert_eq!(h.back().unwrap().at, -30.);
        drop(writer);
        let bytes = fs::read(dir.join("readings.redb")).unwrap();
        assert!(!bytes.windows(11).any(|s| s == b"private_exe"));
        fs::remove_dir_all(dir).unwrap();
    }
}
