//! The numbers of sliders and the times of the day in Settings.

/// A slider: from `min` to `max`. Between nothing (0) and `low` there is nothing to choose.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Range {
    pub key: &'static str,
    pub min: i64,
    pub max: i64,
    pub step: i64,
    pub low: i64,
    pub say: Say,
}
/// How its number is said.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Say {
    Percent,
    /// with what 0 means
    Mb(&'static str),
    Minutes,
}
impl Range {
    pub fn say(&self, v: i64) -> String {
        match self.say {
            Say::Percent => format!("{v}%"),
            Say::Mb(none) if v == 0 => none.into(),
            Say::Mb(_) => format!("{v} MB"),
            Say::Minutes if v == 0 => "Never".into(),
            Say::Minutes => format!("After {v} min"),
        }
    }
    /// How far along it is, 0 to 1.
    pub fn part(&self, v: i64) -> f32 {
        ((v - self.min) as f32 / (self.max - self.min) as f32).clamp(0.0, 1.0)
    }
    /// The number at that part of it.
    pub fn at(&self, part: f32) -> i64 {
        let v = self.min + (part.clamp(0.0, 1.0) * (self.max - self.min) as f32 / self.step as f32).round() as i64 * self.step;
        let v = v.min(self.max);
        if v >= self.low { v } else if v * 2 < self.low { 0 } else { self.low }
    }
    /// One step up or down.
    pub fn next(&self, v: i64, up: bool) -> i64 {
        let to = (v + if up { self.step } else { -self.step }).clamp(self.min, self.max);
        if to >= self.low { to } else if up { self.low } else { 0 }
    }
}

/// The speed limits to choose from, KB/s; 0 is none.
pub const LIMITS: [u64; 16] = [0, 50, 100, 250, 500, 750, 1000, 2000, 3000, 5000, 7500, 10_000, 15_000, 20_000, 50_000, 100_000];
/// `3.5 MB/s` for 3500.
pub fn speed(kb: u64) -> String {
    match kb {
        0 => "No limit".into(),
        1..=999 => format!("{kb} KB/s"),
        _ => format!("{} MB/s", (kb as f64 / 10.0).round() / 100.0),
    }
}
/// The KB/s that somebody means: `3`, `3.5 MB`, `800 kb/s`, `20 Mbps`. A number alone is MB/s. 0 is no limit.
pub fn speed_of(t: &str) -> Option<u64> {
    let t: String = t
        .chars()
        .map(|c| match c {
            '\u{660}'..='\u{669}' => (b'0' + (c as u32 - 0x660) as u8) as char,
            '\u{6f0}'..='\u{6f9}' => (b'0' + (c as u32 - 0x6f0) as u8) as char,
            ',' | '\u{66b}' => '.',
            c => c.to_ascii_lowercase(),
        })
        .filter(|c| !c.is_whitespace())
        .collect();
    let at = t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(t.len());
    let n: f64 = t[..at].parse().ok()?;
    let kb = match &t[at..] {
        "" | "m" | "mb" | "mb/s" | "mbyte" | "mbyte/s" => n * 1000.0,
        "k" | "kb" | "kb/s" | "kbyte" | "kbyte/s" => n,
        "g" | "gb" | "gb/s" => n * 1e6,
        // what the internet providers write: eight bits are one byte
        "mbps" | "mbit" | "mbit/s" | "mbits" => n * 125.0,
        "kbps" | "kbit" | "kbit/s" | "kbits" => n / 8.0,
        "gbps" | "gbit" | "gbit/s" => n * 125_000.0,
        _ => return None,
    };
    // (with less than 10 KB/s many servers give up)
    Some(if kb == 0.0 { 0 } else { kb.round().clamp(10.0, 1e6) as u64 })
}

/// The menu of speed limits. `go`: the command for one of them.
pub fn limits(now: u64, own: serde_json::Value, go: impl Fn(u64) -> serde_json::Value) -> Vec<serde_json::Value> {
    let mut l = LIMITS.to_vec();
    if !l.contains(&now) {
        l.push(now);
        l.sort();
    }
    let mut m: Vec<_> = l.into_iter().map(|kb| serde_json::json!([speed(kb), go(kb), kb == now])).collect();
    m.push("-".into());
    m.push(serde_json::json!(["Own speed\u{2026}", own]));
    m
}

/// `01:00` for 60 minutes.
pub fn clock(m: u64) -> String {
    format!("{:02}:{:02}", m / 60 % 24, m % 60)
}
/// The minutes of the day that somebody means: `1`, `01:30`, `130`, `1:30 pm`.
pub fn minutes(t: &str) -> Option<u64> {
    let t = t.trim().to_lowercase();
    let (body, pm) = match (t.strip_suffix("am"), t.strip_suffix("pm")) {
        (Some(b), _) => (b, Some(false)),
        (_, Some(b)) => (b, Some(true)),
        _ => (t.as_str(), None),
    };
    let body = body.trim();
    let (h, m) = match body.split_once([':', '.']) {
        Some((h, m)) => (h.trim(), m.trim()),
        None if body.len() > 2 && body.is_ascii() => body.split_at(body.len() - 2),
        None => (body, "0"),
    };
    if h.len() > 2 || m.len() > 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (mut h, m): (u64, u64) = (h.parse().ok()?, m.parse().ok()?);
    if let Some(pm) = pm {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + if pm { 12 } else { 0 };
    }
    (h < 24 && m < 60).then_some(h * 60 + m)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speeds() {
        for (t, kb) in [("3", 3000), ("3.5 MB", 3500), (" 3,5 mb/s ", 3500), ("800 KB/s", 800), ("800k", 800), ("20 Mbps", 2500), ("20mbit/s", 2500), ("1 Gbps", 125_000), ("\u{663}", 3000), ("0", 0), ("0.001", 10), ("1 KB", 10), ("9999999", 1_000_000), ("0.75", 750)] {
            assert_eq!(speed_of(t), Some(kb), "{t}");
        }
        for t in ["", "fast", "-3", "3 apples", "1.2.3", "mb", ".", "NaN", "inf", "1e9"] {
            assert_eq!(speed_of(t), None, "{t}");
        }
        assert_eq!([0, 750, 1000, 3500, 7500, 2550, 125_000].map(speed), ["No limit", "750 KB/s", "1 MB/s", "3.5 MB/s", "7.5 MB/s", "2.55 MB/s", "125 MB/s"]);
        for kb in LIMITS {
            assert!(kb == 0 || speed_of(&speed(kb)) == Some(kb));
        }
    }

    #[test]
    fn times() {
        for (t, m) in [("1", Some(60)), ("01:30", Some(90)), ("130", Some(90)), ("2345", Some(1425)), ("1:30 pm", Some(810)), ("12am", Some(0)), ("12 PM", Some(720)), ("7.15", Some(435)), ("0:00", Some(0)), ("24:00", None), ("1:75", None), ("13pm", None), ("", None), ("abc", None), ("é1", None), ("1:2:3", None), ("12345", None), ("-1", None)] {
            assert_eq!(minutes(t), m, "{t}");
        }
        assert!((0..1440).all(|m| minutes(&clock(m)) == Some(m)));
    }
    #[test]
    fn sliders() {
        let heap = Range { key: "heap_mb", min: 0, max: 2048, step: 64, low: 512, say: Say::Mb("Default") };
        assert_eq!((heap.next(0, true), heap.next(512, false), heap.next(512, true), heap.next(2048, true), heap.next(0, false)), (512, 0, 576, 2048, 0));
        assert_eq!((heap.at(0.0), heap.at(0.1), heap.at(0.2), heap.at(1.0), heap.at(9.0)), (0, 0, 512, 2048, 2048));
        let cpu = Range { key: "cpu_limit", min: 10, max: 100, step: 5, low: 0, say: Say::Percent };
        assert_eq!((cpu.at(0.0), cpu.at(1.0), cpu.next(10, false), cpu.say(50)), (10, 100, 10, "50%".to_string()));
        for v in (10..=100).step_by(5) {
            assert_eq!(cpu.at(cpu.part(v)), v);
        }
    }
}
