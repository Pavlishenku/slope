pub fn local_seconds() -> i64 {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    #[cfg(windows)]
    {
        if let Some(offset) = windows::local_offset() {
            return t + offset;
        }
    }
    #[cfg(unix)]
    {
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        let tt = t as libc::time_t;
        if !unsafe { libc::localtime_r(&tt, &mut tm) }.is_null() {
            return t + tm.tm_gmtoff as i64;
        }
    }
    t
}

pub fn time_of_day() -> u32 {
    local_seconds().rem_euclid(86_400) as u32
}

pub fn note_date(lang: crate::core::i18n::Lang) -> String {
    use crate::core::export::{civil_from_unix, format_date};
    format_date(civil_from_unix(local_seconds()), lang)
}

#[cfg(windows)]
mod windows {

    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(t: *mut SystemTime);
        fn GetSystemTime(t: *mut SystemTime);
    }

    fn seconds(t: &SystemTime) -> i64 {
        let days = super::days_from_civil(i64::from(t.year), u32::from(t.month), u32::from(t.day));
        days * 86_400 + i64::from(t.hour) * 3600 + i64::from(t.minute) * 60 + i64::from(t.second)
    }

    pub fn local_offset() -> Option<i64> {
        let (mut local, mut utc) = (SystemTime::default(), SystemTime::default());

        unsafe {
            GetSystemTime(&mut utc);
            GetLocalTime(&mut local);
        }
        if utc.year == 0 || local.year == 0 {
            return None;
        }
        let d = seconds(&local) - seconds(&utc);
        Some((d as f64 / 60.0).round() as i64 * 60)
    }
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
