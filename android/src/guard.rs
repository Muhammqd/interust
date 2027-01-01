//! What websites may not find out: the settings under "Privacy" that need a script in the page. The part about
//! recognizing the phone is the one of Interust for Windows, taken out of page.js.

use serde_json::json;

/// All that runs before a page: what it may not find out, and the part that remembers files that the page makes itself.
/// `slow`: kinds of video that this phone can only play by computing every picture.
/// `scripts`: 0 all may run, 1 not those of strangers, 2 none. `seed`: how the answers are blurred.
pub fn script(print: bool, scripts: u8, off: &[String], seed: u32, slow: &[String]) -> String {
    let file = include_str!("file.js").to_string() + &if slow.is_empty() { String::new() } else { include_str!("video.js").replace("__SLOW__", &json!(slow).to_string()) };
    if !print && scripts == 0 {
        return file;
    }
    const PAGE: &str = include_str!("../../assets/page.js");
    let from = PAGE.find("  // ---- shields: fingerprint protection ----").unwrap_or(0);
    let to = PAGE.find("  // ---- Brave Search: Enter must search ----").unwrap_or(from);
    let set = json!({"fp": print, "scr": scripts, "off": off, "seed": seed & 0x3fff_ffff | 1});
    include_str!("guard.js").replace("/*FINGERPRINT*/", &PAGE[from..to]).replace("__CFG__", &set.to_string()) + "\n" + &file
}

/// Takes a file out of the page that has made it.
pub fn take(url: &str, word: &str) -> String {
    include_str!("take.js").replace("__URL__", &json!(url).to_string()).replace("__WORD__", &json!(word).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_of_the_page_fits() {
        assert!(script(false, 0, &[], 5, &[]).contains("createObjectURL") && !script(false, 0, &[], 5, &[]).contains("getChannelData"));
        assert!(!script(false, 0, &[], 5, &[]).contains("isTypeSupported") && script(false, 0, &[], 5, &["av01".into()]).contains(r#"["av01"]"#));
        let s = script(true, 1, &["a.example".into()], 5, &[]);
        assert!(s.contains("getChannelData") && s.contains(r#""off":["a.example"]"#) && !s.contains("__CFG__") && !s.contains("FINGERPRINT") && !s.contains("Brave"));
        assert_eq!(s.matches('{').count(), s.matches('}').count());
        if let Ok(p) = std::env::var("INTERUST_JS") {
            for (i, c) in [(true, 0), (true, 1), (false, 2)].iter().enumerate() {
                std::fs::write(format!("{p}.guard{i}"), script(c.0, c.1, &["off.example".into()], 99, &[])).unwrap();
            }
            std::fs::write(format!("{p}.video"), script(true, 0, &[], 99, &["av01".into()])).unwrap();
            std::fs::write(format!("{p}.take"), take("@URL@", "word")).unwrap();
        }
    }
}
