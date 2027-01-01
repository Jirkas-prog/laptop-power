use crate::{data::*, sensors::*, view::*, App};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

pub fn html() -> String {
    include_str!("ui/index.html")
        .replace("/*CARDS*/", include_str!("ui/cards.css"))
        .replace("/*BASE*/", include_str!("ui/cards.js"))
        .replace("/*POWER*/", include_str!("ui/power.js"))
        .replace(
            "ICON_BYTES",
            &STANDARD.encode(include_bytes!("../docs/power.png")),
        )
}

// Navigation and well-defined commands only. No shell strings or arbitrary WM_COMMAND.
pub fn command(raw: &str) -> Option<u32> {
    let id = raw.parse::<u32>().ok()?;
    match id {
        HOME..=COMPARE
        | RANGE..=22
        | TRACE
        | RESET
        | CS..=38
        | RESMON..=AVERAGE
        | OPEN_FILE
        | BACK_LIVE
        | FULL
        | TESTS..=PREVIOUS_CHART
        | SERIES..=150
        | DISK..=1999 => Some(id),
        _ => None,
    }
}
pub fn dark(e: &App) -> bool {
    e.prefs.theme == Theme::Dark || (e.prefs.theme == Theme::System && crate::shell::system_dark())
}

fn rounded(n: Metric) -> Metric {
    n.map(|v| (v * 1000.).round() / 1000.)
}

fn points(h: &History, seconds: f64, metric: Series, home: bool) -> Value {
    let Some(last) = h.back() else {
        return json!([]);
    };
    let start = last.at - seconds;
    let mut previous = None;
    let mut result = Vec::new();
    for s in h.iter().filter(|s| s.at >= start) {
        let gap = s.restart || previous.is_some_and(|t| s.at - t > GAP);
        previous = Some(s.at);
        let mut row = vec![
            json!(((s.at - last.at) * 1000.).round() / 1000.),
            json!(s.stamp),
            json!(gap),
            json!(rounded(metric.read(s))),
        ];
        if home {
            row.extend([
                json!(rounded(s.percent)),
                json!(rounded(s.remaining)),
                json!(rounded(s.apu)),
                json!(rounded(if s.mode == Mode::Battery {
                    s.discharge
                } else {
                    None
                })),
            ]);
        } else {
            row.extend([
                json!(rounded(s.cpu)),
                json!(rounded(s.gpu)),
                json!(rounded(s.apu)),
                json!(s.mode),
            ]);
        }
        if metric == Series::Draw {
            if let Some(span) = s.sleep {
                row.push(json!({"seconds":span.seconds, "wh":span.wh, "watts":span.watts()}));
            }
        }
        result.push(Value::Array(row));
    }
    Value::Array(result)
}
pub fn snapshot(e: &App) -> String {
    let l = e.prefs.lang;
    let s = e.last();
    let mut v = json!({"page":e.page, "dark":dark(e),"blue":e.prefs.theme==Theme::Blue,"cs":l==Lang::Cs,"demo":e.demo,"livePreview":e.live_preview,
        "mode":l.mode(s),"storage":!e.storage_failed,"interval":e.prefs.seconds(true),
        "review":e.reviewing_previous,"file":e.file.as_ref().map(|f| &f.name),"previous":e.previous.is_some()});
    match e.page {
        HOME | CHART => {
            let home = e.page == HOME;
            let source = if home { s } else { e.chart_last() };
            let history = if home { &e.history } else { e.chart_history() };
            let range = if home { e.prefs.range } else { e.chart_range() };
            let seconds = if home {
                RANGES[range]
            } else {
                e.chart_seconds()
            };
            let metric = if !home {
                e.metric()
            } else if s.mode == Mode::Charging {
                Series::Charge
            } else {
                Series::Draw
            };
            let series = Series::list(source);
            let avg = stats(history, metric, if home { 180. } else { seconds }, home);
            let baseline = if home { Reference::new(history) } else { None };
            v["data"] = json!({"sample":source,"canCompare":baseline.is_some(),"range":range,"seconds":seconds,"gap":GAP,
                "mode":l.mode(source),"metric":metric.name(l,source),"unit":metric.unit(),
                "metrics":series.iter().map(|m|m.name(l,source)).collect::<Vec<_>>(),
                "index":series.iter().position(|m|*m==metric),"points":points(history,seconds,metric,home),
                "elapsed":avg.elapsed,"mean":avg.mean(),"energy":avg.wh(),"low":avg.low,"peak":avg.peak,
                "runtime":if source.mode==Mode::Battery {runtime(history)} else {None}, "external":s.mode==Mode::Ac,"charging":s.mode==Mode::Charging,
                "base":e.reference.as_ref().map(|r|json!({"name":r.series.name(l,s),"watts":r.mean,"current":baseline.as_ref().filter(|b|b.series==r.series).map(|b|b.mean)}))});
        }
        TESTS => {
            let b = &e.bench;
            let slots = [0, 1].map(|i| {
                b.book
                    .get(i)
                    .map(|p| json!({"trial":p,"source":p.source.label(l),"caption":p.caption()}))
            });
            let diff = b
                .book
                .get(0)
                .zip(b.book.get(1))
                .and_then(|(a, b)| crate::trials::difference(a, b));
            v["data"] = json!({"slots":slots,"difference":diff.as_ref().map(|d|d.percent),"runtime":diff.and_then(|d|d.runtime),"locked":b.locked,"duration":b.seconds(),
             "notice":b.notice.map(|n|n.message(l)),"running":b.run.as_ref().map(|r|json!({"name":r.name,"left":(r.start+r.duration-e.time()).max(0.)}))});
        }
        APPS => {
            let a = &e.activity;
            let rows = a
                .ranked()
                .into_iter()
                .map(|(name, r)| json!([name, r.count, r.values]))
                .collect::<Vec<_>>();
            v["data"] =
                json!({"rows":rows,"sort":a.sort,"average":a.average,"duration":a.duration()});
        }
        SSD => {
            let tracker = e.drive().and_then(|d| e.times.disks.get(&d.index));
            let end = if e.times.active {
                e.time()
            } else {
                e.times.end
            };
            v["data"] = json!({"drives":s.disks,"selected":e.drive().map(|d|d.index),
             "trace":e.tracing(),"lost":e.times.lost,"adapter":tracker.is_some_and(|x|x.adapter()),
             "device":tracker.map(|x|x.d.rows(e.time(),true)),"functional":tracker.map(|x|x.f().rows(end,false))});
        }
        SETTINGS => {
            v["data"] =
                json!({"prefs":e.prefs,"startup":e.startup,"hardware":crate::hwinfo().is_file()})
        }
        _ => {}
    }
    v.to_string()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_is_bounded() {
        for s in [
            "1", "4", "50", "51", "52", "53", "55", "56", "95001", "200000", "open", "-1", "../../",
        ] {
            assert!(command(s).is_none());
        }
        assert_eq!(command("61"), Some(TESTS));
    }
    #[test]
    fn demo_pages_have_data_and_no_remote_dependencies() {
        let mut a = App::new(true);
        for page in [HOME, CHART, SSD, APPS, TESTS, SETTINGS] {
            a.page = page;
            let v: Value = serde_json::from_str(&snapshot(&a)).unwrap();
            assert!(v["data"].is_object());
        }
        let doc = html();
        assert!(doc.contains("default-src 'none'") && doc.len() < 1_000_000);
    }
    #[test]
    fn missing_samples_and_restarts_break_curves() {
        let h = History::from([
            Sample::default(),
            Sample {
                at: 4.,
                restart: true,
                ..Default::default()
            },
            Sample {
                at: 80.,
                ..Default::default()
            },
        ]);
        let v = points(&h, 180., Series::Draw, true);
        assert!(v[0][3].is_null() && v[1][2] == true && v[2][2] == true);
    }
}
