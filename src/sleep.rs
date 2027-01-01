//! A sleep interval belongs to the first reading after wake. Keeping its
//! duration and energy there also covers sleeps longer than the history window.
use crate::{
    data::GAP,
    sensors::{Mode, Sample},
};
use std::sync::atomic::{AtomicU64, Ordering};
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;
mod standby;

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Estimate {
    pub seconds: f64,
    pub wh: f64,
}

impl Estimate {
    pub fn watts(self) -> f64 {
        self.wh * 3600. / self.seconds
    }

    pub fn checked(end: &Sample, seconds: f64, wh: f64) -> Option<Self> {
        let estimate = Self { seconds, wh };
        let left = end.remaining?;
        let full = end.capacity?;
        (!end.restart
            && end.mode == Mode::Battery
            && end.charge.is_none()
            && seconds.is_finite()
            && seconds > GAP
            && (0.0..500.).contains(&wh)
            && (0.0..500.).contains(&full)
            && full > 0.
            && (0.0..=full).contains(&left)
            && wh <= full
            && estimate.watts() < 500.)
            .then_some(estimate)
    }
}

// Power broadcasts arrive on the UI thread, possibly while the sampler
// is blocked. An old pair cannot match a later gap.
static SUSPEND: AtomicU64 = AtomicU64::new(0);
static RESUME: AtomicU64 = AtomicU64::new(0);

pub fn suspended() {
    SUSPEND.store(crate::sensors::now().to_bits(), Ordering::Relaxed);
}
pub fn resumed() {
    RESUME.store(crate::sensors::now().to_bits(), Ordering::Relaxed);
}

#[derive(Default)]
pub struct Tracker(Option<Boundary>);

struct Boundary {
    at: f64,
    awake: Option<f64>,
    remaining: f64,
    capacity: f64,
}

impl Tracker {
    pub fn observe(&mut self, s: &mut Sample) {
        // Unlike the performance counter this clock excludes suspended time.
        // Read it on the existing sampling cadence, without another timer.
        let mut ticks = 0;
        let awake =
            (unsafe { QueryUnbiasedInterruptTime(&mut ticks) } != 0).then_some(ticks as f64 / 1e7);
        let down = f64::from_bits(SUSPEND.load(Ordering::Relaxed));
        let up = f64::from_bits(RESUME.load(Ordering::Relaxed));
        let report = self
            .0
            .as_ref()
            .filter(|prev| s.mode == Mode::Battery && s.at - prev.at > GAP)
            .and_then(|_| standby::recent());
        s.sleep = self.measure(s, awake, down, up, report);
    }

    #[cfg(test)]
    fn update(&mut self, s: &Sample, awake: Option<f64>, down: f64, up: f64) -> Option<Estimate> {
        self.measure(s, awake, down, up, None)
    }

    fn measure(
        &mut self,
        s: &Sample,
        awake: Option<f64>,
        down: f64,
        up: f64,
        report: Option<standby::Report>,
    ) -> Option<Estimate> {
        let previous = self.0.take();
        if s.mode != Mode::Battery || s.charge.is_some() {
            return None;
        }
        let remaining = s.remaining?;
        let capacity = s.capacity?;
        if !(0.0..=capacity).contains(&remaining) {
            return None;
        }
        self.0 = Some(Boundary {
            at: s.at,
            awake,
            remaining,
            capacity,
        });
        let prev = previous?;
        let seconds = s.at - prev.at;
        if seconds <= GAP || prev.capacity != capacity || remaining > prev.remaining {
            return None;
        }
        // A matched S0 session isolates actual sleep from screen-off time.
        // Windows sometimes refreshes the battery sensor after the wake event.
        if let Some(report) = report {
            match report {
                standby::Report::Excluded => return None,
                standby::Report::Battery(span) if matches_gap(seconds, span.seconds) => {
                    if span.wh > prev.remaining {
                        return None;
                    }
                    return Estimate::checked(s, span.seconds.min(seconds), span.wh);
                }
                _ => {}
            }
        }
        // Allow for sampling on either side of sleep, but reject ordinary
        // delays, pauses in a busy worker and gaps dominated by awake time.
        let margin = (seconds * 0.25).min(22.);
        let notified = down >= prev.at && up <= s.at && up - down >= seconds - margin;
        let slept = prev
            .awake
            .zip(awake)
            .is_some_and(|(a, b)| (0.0..=margin).contains(&(b - a)));
        if !notified && !slept {
            return None;
        }
        Estimate::checked(s, seconds, prev.remaining - remaining)
    }
}

pub fn matches_gap(gap: f64, sleep: f64) -> bool {
    gap > GAP && sleep <= gap + 0.1 && gap - sleep <= (gap * 0.25).min(22.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{stats, History, Series};

    fn battery(at: f64, remaining: f64) -> Sample {
        Sample {
            at,
            remaining: Some(remaining),
            capacity: Some(60.),
            mode: Mode::Battery,
            discharge: Some(12.),
            ..Default::default()
        }
    }

    #[test]
    fn windows_report_supersedes_stale_capacity_but_cannot_bridge_ordinary_gaps() {
        let mut tracker = Tracker::default();
        let span = Estimate {
            seconds: 1800.,
            wh: 0.3,
        };
        tracker.update(&battery(10., 42.), Some(10.), 0., 0.);
        let gap = tracker.measure(
            &battery(1820., 42.),
            Some(1820.),
            0.,
            0.,
            Some(standby::Report::Battery(span)),
        );
        assert_eq!(gap, Some(span));
        let stale = tracker.measure(
            &battery(2000., 41.9),
            Some(2000.),
            0.,
            0.,
            Some(standby::Report::Battery(span)),
        );
        assert!(stale.is_none());
        let screen_off = tracker.measure(
            &battery(2300., 41.8),
            Some(2002.),
            2001.,
            2299.,
            Some(standby::Report::Excluded),
        );
        assert!(screen_off.is_none());
    }

    #[test]
    fn clock_detects_sleep_without_a_broadcast_and_keeps_real_readings_separate() {
        let mut tracker = Tracker::default();
        let start = battery(10., 42.);
        let mut end = battery(1810., 41.7);
        assert!(tracker.update(&start, Some(10.), 0., 0.).is_none());
        end.sleep = tracker.update(&end, Some(17.), 0., 0.);
        assert!((end.sleep.unwrap().watts() - 0.6).abs() < 1e-10);
        let h = History::from([start, end, battery(1815., 41.68)]);
        let measured = stats(&h, Series::Draw, 3600., false);
        assert_eq!(measured.mean(), Some(12.));
        assert_eq!(measured.elapsed, 5.);
        assert!(crate::data::runtime(&h).is_none());
        assert!(tracker
            .update(h.back().unwrap(), Some(22.), 0., 0.)
            .is_none());
    }

    #[test]
    fn paired_notices_cover_standby_and_do_not_leak_into_later_gaps() {
        let mut tracker = Tracker::default();
        tracker.update(&battery(10., 43.), None, 0., 0.);
        let span = tracker
            .update(&battery(3610., 42.), None, 11., 3608.)
            .unwrap();
        assert_eq!(span.watts(), 1.);
        assert!(tracker
            .update(&battery(7200., 41.), None, 11., 3608.)
            .is_none());
    }

    #[test]
    fn reject_regular_stalls_short_samples_restarts_and_invalid_energy() {
        let mut tracker = Tracker::default();
        tracker.update(&battery(10., 42.), Some(10.), 0., 0.);
        assert!(tracker
            .update(&battery(100., 41.), Some(100.), 0., 0.)
            .is_none());
        assert!(tracker
            .update(&battery(110., 40.99), Some(100.), 101., 109.)
            .is_none());
        for s in [
            Sample {
                restart: true,
                ..battery(1210., 41.)
            },
            Sample {
                mode: Mode::Ac,
                ..battery(1210., 41.)
            },
            Sample {
                mode: Mode::Charging,
                ..battery(1210., 41.)
            },
            Sample {
                remaining: None,
                ..battery(1210., 41.)
            },
            Sample {
                capacity: Some(58.),
                ..battery(1210., 41.)
            },
            battery(1210., 43.),
            battery(1210., f64::NAN),
        ] {
            let mut t = Tracker::default();
            t.update(&battery(10., 42.), Some(10.), 0., 0.);
            assert!(t.update(&s, Some(12.), 0., 0.).is_none());
        }
    }

    #[test]
    fn no_measurable_drop_has_a_distinct_marker() {
        let mut t = Tracker::default();
        t.update(&battery(10., 42.), Some(10.), 0., 0.);
        assert_eq!(
            t.update(&battery(610., 42.), Some(11.), 0., 0.).unwrap().wh,
            0.
        );
    }
}
