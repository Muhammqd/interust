//! Download statistics, kept on this computer only (stats.json). Incognito is never counted.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq)]
pub struct Sum {
    pub bytes: u64,
    pub files: u64,
}
impl Sum {
    fn add(&mut self, bytes: u64) {
        self.bytes += bytes;
        self.files += 1;
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Stats {
    pub since: String,
    pub all: Sum,
    pub failed: u64,
    /// bytes and seconds measured while downloading, for the average speed
    pub moved: u64,
    pub secs: f64,
    /// by day, `2026-12-23`
    pub days: BTreeMap<String, Sum>,
    pub sites: HashMap<String, Sum>,
    #[serde(skip)]
    pub dirty: bool,
}

const DAYS: usize = 60;
const SITES: usize = 100;

impl Stats {
    pub fn done(&mut self, day: &str, site: &str, bytes: u64, moved: u64, secs: f64) {
        self.begin(day);
        self.all.add(bytes);
        self.days.entry(day.into()).or_default().add(bytes);
        while self.days.len() > DAYS {
            self.days.pop_first();
        }
        let site = site.strip_prefix("www.").unwrap_or(site);
        self.sites.entry(site.into()).or_default().add(bytes);
        if self.sites.len() > SITES {
            // forget the smallest, but not the one just added
            if let Some(s) = self.sites.iter().filter(|(k, _)| *k != site).min_by_key(|(_, v)| v.bytes).map(|(k, _)| k.clone()) {
                self.sites.remove(&s);
            }
        }
        if secs > 0.5 {
            self.moved += moved;
            self.secs += secs;
        }
    }
    pub fn fail(&mut self, day: &str) {
        self.begin(day);
        self.failed += 1;
    }
    fn begin(&mut self, day: &str) {
        self.dirty = true;
        if self.since.is_empty() {
            self.since = day.into();
        }
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WEEK: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];

/// Days since 1970-01-01, and back.
fn day_no(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
fn date_of(n: i64) -> (i64, i64, i64) {
    let z = n + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}
/// `2026-12-23`
fn read(day: &str) -> Option<(i64, i64, i64)> {
    let mut p = day.splitn(3, '-').map(|x| x.parse::<i64>().ok());
    let d = (p.next()??, p.next()??, p.next()??);
    ((1..=12).contains(&d.1) && (1..=31).contains(&d.2)).then_some(d)
}

pub struct Day {
    /// as in `Stats::days`
    pub key: String,
    /// `Wed, Dec 23`
    pub label: String,
    pub day: i64,
    pub month: &'static str,
}
/// The last `n` days up to `today`.
pub fn last_days(today: &str, n: i64) -> Vec<Day> {
    let Some((y, m, d)) = read(today) else { return Vec::new() };
    let last = day_no(y, m, d);
    (last - n + 1..=last)
        .map(|k| {
            let (y, m, d) = date_of(k);
            let month = &MONTHS[m as usize - 1][..3];
            Day { key: format!("{y:04}-{m:02}-{d:02}"), label: format!("{}, {month} {d}", WEEK[k.rem_euclid(7) as usize]), day: d, month }
        })
        .collect()
}
/// `December 23, 2026`
pub fn long_date(day: &str) -> String {
    read(day).map_or(day.to_string(), |(y, m, d)| format!("{} {d}, {y}", MONTHS[m as usize - 1]))
}
/// `Dec 23, 14:05`, from seconds since 1970.
/// 12,345
pub fn thousands(n: u64) -> String {
    let t = n.to_string();
    let mut o = String::new();
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i) % 3 == 0 {
            o.push(',');
        }
        o.push(c);
    }
    o
}

pub fn when(t: u64) -> String {
    let (m, d, h, min) = crate::system::local(t);
    format!("{} {d}, {}", &MONTHS[(m.clamp(1, 12) - 1) as usize][..3], crate::system::clock(h, min))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers() {
        assert_eq!([0, 7, 999, 1000, 12_345, 1_000_000].map(thousands), ["0", "7", "999", "1,000", "12,345", "1,000,000"]);
    }
    #[test]
    fn days() {
        for n in -800_000..800_000 {
            let (y, m, d) = date_of(n);
            assert_eq!(day_no(y, m, d), n);
        }
        assert_eq!((date_of(0), day_no(2000, 3, 1)), ((1970, 1, 1), 11_017));
        let l = last_days("2028-03-02", 14);
        assert_eq!((l.len(), l[0].key.as_str(), l[11].key.as_str(), l[13].label.as_str()), (14, "2028-02-18", "2028-02-29", "Thu, Mar 2"));
        assert_eq!(last_days("2026-12-26", 1)[0].label, "Sat, Dec 26");
        assert_eq!(long_date("2026-12-05"), "December 5, 2026");
        assert!(last_days("nonsense", 14).is_empty() && long_date("") == "");
    }

    #[test]
    fn counts_and_forgets() {
        let mut s = Stats::default();
        for i in 0..150u64 {
            s.done(&format!("2026-{:02}-{:02}", i / 28 + 1, i % 28 + 1), &format!("www.s{i}.com"), i, i, 1.0);
        }
        s.fail("x");
        assert_eq!((s.all.files, s.failed, s.days.len(), s.sites.len(), s.since.as_str()), (150, 1, DAYS, SITES, "2026-01-01"));
        assert!(s.sites.contains_key("s149.com") && !s.sites.contains_key("s0.com"));
    }
}
