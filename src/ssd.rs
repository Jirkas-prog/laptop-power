use crate::{data::GAP, sensors::Sample};
use std::{
    collections::BTreeMap,
    io::{self, Write},
};
#[derive(Default, Clone)]
pub struct Clock {
    since: Option<f64>,
    pub state: Option<u8>,
    pub events: usize,
    spent: BTreeMap<Option<u8>, f64>,
}
impl Clock {
    fn change(&mut self, at: f64, state: Option<u8>, gap: bool) {
        if let Some(t) = self.since {
            if at < t {
                return;
            }
            *self
                .spent
                .entry(if gap { None } else { self.state })
                .or_default() += at - t;
        }
        self.since = Some(at);
        self.state = state;
        if state.is_some() {
            self.events += 1;
        }
    }
    fn reset(&mut self, t: f64, state: Option<u8>) {
        *self = Self {
            since: Some(t),
            state,
            ..Default::default()
        };
    }
    pub fn rows(&self, end: f64, d: bool) -> Vec<(Option<u8>, f64, f64)> {
        let mut v = self.spent.clone();
        if let Some(t) = self.since {
            *v.entry(self.state).or_default() += (end - t).max(0.);
        }
        for i in 0..if d { 4 } else { 0 } {
            v.entry(Some(i)).or_default();
        }
        let total: f64 = v.values().sum();
        let other = v.remove(&None).unwrap_or_default();
        v.into_iter()
            .chain([(None, other)])
            .map(|(s, t)| (s, t, if total > 0. { 100. * t / total } else { 0. }))
            .collect()
    }
}
#[derive(Default)]
pub struct Tracker {
    pub d: Clock,
    unit: Clock,
    controller: Clock,
}
impl Tracker {
    pub fn f(&self) -> &Clock {
        if self.controller.events > 0 {
            &self.controller
        } else {
            &self.unit
        }
    }
    pub fn adapter(&self) -> bool {
        self.controller.events > 0
    }
}
#[derive(Default)]
pub struct Times {
    pub disks: BTreeMap<u32, Tracker>,
    pub active: bool,
    pub lost: bool,
    pub end: f64,
}
impl Times {
    pub fn observe(&mut self, s: &Sample) {
        for disk in &s.disks {
            let tracker = self.disks.entry(disk.index).or_default();
            let gap = tracker.d.since.is_some_and(|t| s.at - t > GAP);
            tracker.d.change(s.at, disk.state, gap);
            if gap && self.active {
                for c in [&mut tracker.unit, &mut tracker.controller] {
                    c.change(s.at, None, true);
                }
            }
        }
    }
    pub fn reset(&mut self, t: f64) {
        for r in self.disks.values_mut() {
            r.d.reset(t, r.d.state);
            for c in [&mut r.unit, &mut r.controller] {
                c.reset(t, None);
            }
        }
        self.end = t;
        self.lost = false;
    }
    pub fn stop(&mut self, t: f64) {
        self.active = false;
        self.end = t;
    }
    pub fn event(&mut self, line: &str, s: &Sample, now: f64) {
        let mut parts = line.split_whitespace();
        let tag = parts.next();
        let Some(t) = parts
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v >= 0. && *v <= now + 1.)
        else {
            return;
        };
        match tag {
            Some("READY") => {
                self.active = true;
                self.lost = false;
                for r in self.disks.values_mut() {
                    r.unit.reset(t, None);
                    r.controller.reset(t, None);
                }
            }
            Some("GAP") => {
                self.lost = true;
                for r in self.disks.values_mut() {
                    r.unit.change(t, None, true);
                    r.controller.change(t, None, true);
                }
            }
            Some("F") if self.active => {
                let Some(port) = parts.next().and_then(|v| v.parse::<u32>().ok()) else {
                    return;
                };
                let source = parts.next();
                let Some(state) = parts
                    .next()
                    .and_then(|v| v.parse::<u8>().ok())
                    .filter(|n| *n < 32)
                else {
                    return;
                };
                for d in s.disks.iter().filter(|d| d.port == Some(port)) {
                    let r = self.disks.entry(d.index).or_default();
                    match source {
                        Some("C") => r.controller.change(t, Some(state), false),
                        Some("U") => r.unit.change(t, Some(state), false),
                        _ => (),
                    }
                }
            }
            _ => (),
        }
    }
    pub fn csv(&self, s: &Sample, at: f64, mut out: impl Write) -> io::Result<()> {
        writeln!(
            out,
            "\u{feff}Drive;Model;Source;State;Seconds;Percent;Observations\r"
        )?;
        for disk in &s.disks {
            let Some(r) = self.disks.get(&disk.index) else {
                continue;
            };
            let model = disk.name.replace('"', "\"\"");
            for (src, c) in [
                ("Device", &r.d),
                ("Controller", &r.controller),
                ("Unit", &r.unit),
            ] {
                let d = src == "Device";
                if !d && c.since.is_none() {
                    continue;
                }
                for (state, seconds, pct) in c.rows(if d || self.active { at } else { self.end }, d)
                {
                    let label = state
                        .map(|n| format!("{}{n}", if d { "D" } else { "F" }))
                        .unwrap_or_else(|| "Unknown".into());
                    writeln!(
                        out,
                        "{};\"{}\";{};{};{:.4};{:.3};{}\r",
                        disk.letter, model, src, label, seconds, pct, c.events
                    )?;
                }
            }
        }
        out.flush()
    }
}
#[test]
fn unknown_gaps_and_f_source() {
    use crate::sensors::Drive;
    let mut s = Sample {
        at: 4.,
        disks: vec![Drive {
            port: Some(2),
            state: Some(0),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut tr = Times::default();
    tr.observe(&s);
    s.at = 44.;
    tr.observe(&s);
    assert_eq!(
        tr.disks[&0].d.rows(54., true).last(),
        Some(&(None, 40., 80.))
    );
    for line in [
        "READY 44",
        "F 45 2 U 0",
        "F 46 2 C 3",
        "F 47 2 C 99",
        "F 48 8 C 0",
    ] {
        tr.event(line, &s, 49.);
    }
    assert_eq!(
        tr.disks[&0].f().rows(54., false),
        [(Some(3), 8., 80.), (None, 2., 20.)]
    );
    tr.event("GAP 54", &s, 55.);
    assert_eq!(tr.disks[&0].f().state, None);
    tr.reset(56.);
    tr.event("F 55 2 U 2", &s, 57.);
    assert_eq!(tr.disks[&0].f().events, 0);
}
