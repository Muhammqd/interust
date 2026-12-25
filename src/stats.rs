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

#[cfg(test)]
mod tests {
    use super::*;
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
