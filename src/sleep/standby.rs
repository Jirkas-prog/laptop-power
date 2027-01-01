//! One local Kernel-Power wake report per gap on battery. No subscription.
use super::Estimate;
use windows_sys::{core::w, Win32::System::EventLog::*};

pub(super) enum Report {
    Battery(Estimate),
    Excluded,
}

pub(super) fn recent() -> Option<Report> {
    let xml = latest(concat!(
        "*[System[Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID=507 ",
        "and TimeCreated[timediff(@SystemTime) >= 0 and timediff(@SystemTime) <= 15000]]]"
    ))?;
    parse(&xml)
}

// Render one bounded system-generated XML fragment. Read only named
// scalar fields, never localized messages or an entire event log.
fn latest(query: &str) -> Option<String> {
    let mut buffer = [0u16; 8192];
    let mut used = 0;
    let query = crate::wide(query);
    unsafe {
        let results = EvtQuery(
            0,
            w!("System"),
            query.as_ptr(),
            EvtQueryChannelPath | EvtQueryReverseDirection,
        );
        if results == 0 {
            return None;
        }
        let mut event = 0;
        let mut count = 0;
        let found = EvtNext(results, 1, &mut event, 100, 0, &mut count);
        if found == 0 || count == 0 {
            EvtClose(results);
            return None;
        }
        let rendered = EvtRender(
            0,
            event,
            EvtRenderEventXml,
            std::mem::size_of_val(&buffer) as u32,
            buffer.as_mut_ptr().cast(),
            &mut used,
            &mut count,
        );
        EvtClose(event);
        EvtClose(results);
        if rendered == 0 {
            return None;
        }
    }
    let text = buffer.get(..used as usize / 2)?;
    String::from_utf16(text.strip_suffix(&[0]).unwrap_or(text)).ok()
}

fn parse(xml: &str) -> Option<Report> {
    let field = |key: &str| {
        let part = xml
            .split_once(&format!("Name='{key}'>"))
            .or_else(|| xml.split_once(&format!("Name=\"{key}\">")))?;
        Some(part.1.split_once('<')?.0)
    };
    match (field("SleepEntered")?, field("PowerStateAc")?) {
        ("false", _) | (_, "true") => return Some(Report::Excluded),
        ("true", "false") => {}
        _ => return None,
    }
    let number = |name| field(name)?.parse::<u64>().ok();
    let start = number("SleepEnergyCapacityAtStart")?;
    let end = number("SleepEnergyCapacityAtEnd")?;
    let full = number("SleepFullEnergyCapacityAtStart")?;
    if start == 0
        || start > full
        || full >= 500000
        || end > start
        || full != number("SleepFullEnergyCapacityAtEnd")?
    {
        return Some(Report::Excluded);
    }
    Some(Report::Battery(Estimate {
        seconds: number("SleepDurationInUs")? as f64 / 1e6,
        wh: (start - end) as f64 / 1000.,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn use_sleep_only_and_reject_screen_off_and_ac() {
        let xml = r#"<EventData><Data Name='PowerStateAc'>false</Data><Data Name="SleepEntered">true</Data>
          <Data Name='SleepEnergyCapacityAtStart'>40000</Data><Data Name='SleepEnergyCapacityAtEnd'>39600</Data>
          <Data Name='SleepFullEnergyCapacityAtStart'>60000</Data><Data Name='SleepFullEnergyCapacityAtEnd'>60000</Data>
          <Data Name='DurationInUs'>8000000000</Data><Data Name='SleepDurationInUs'>3600000000</Data></EventData>"#;
        let Some(Report::Battery(s)) = parse(xml) else {
            panic!()
        };
        assert_eq!(s.watts(), 0.4);
        assert!(matches!(
            parse(&xml.replace("false", "true")),
            Some(Report::Excluded)
        ));
        assert!(matches!(
            parse(&xml.replace("true", "false")),
            Some(Report::Excluded)
        ));
        assert!(parse("<Event/>").is_none());
    }

    #[test]
    #[ignore = "Requires a recent Windows Modern Standby battery session over one hour"]
    fn local_standby_report() {
        let xml = latest(concat!(
            "*[System[Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID=507 ",
            "and TimeCreated[timediff(@SystemTime) >= 0 and timediff(@SystemTime) <= 604800000]] ",
            "and EventData[Data[@Name='SleepDurationInUs'] > 3600000000 ",
            "and Data[@Name='PowerStateAc']='false' and Data[@Name='SleepEntered']='true']]"
        ))
        .expect("No matching battery session");
        let Some(Report::Battery(s)) = parse(&xml) else {
            panic!("missing battery fields")
        };
        assert!(s.seconds > 3600. && s.watts().is_finite());
        println!(
            "Sleep {:.0} s, {:.3} Wh, {:.3} W",
            s.seconds,
            s.wh,
            s.watts()
        );
    }
}
