//! Asking Microsoft Translator on Windows; what is asked and what the answer means is in translate.rs.

use std::time::Duration;

use crate::translate::{ms_answer, ms_request};

/// Translate with the user's own Microsoft Translator key.
pub fn translate(key: &str, region: &str, to: &str, q: &[String]) -> Result<Vec<String>, String> {
    ask(&ms_request(to, q).0, key, region, q)
}

fn ask(url: &str, key: &str, region: &str, q: &[String]) -> Result<Vec<String>, String> {
    let mut req = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .https_only(!cfg!(test)) // the user's key goes with it
        .build()
        .post(url)
        .set("Content-Type", "application/json; charset=UTF-8")
        .set("Ocp-Apim-Subscription-Key", key);
    if !region.is_empty() {
        req = req.set("Ocp-Apim-Subscription-Region", region);
    }
    let (status, body) = match req.send_string(&ms_request("en", q).1) {
        Ok(r) => (r.status(), r.into_string().unwrap_or_default()),
        Err(ureq::Error::Status(c, _)) => (c, String::new()),
        Err(ureq::Error::Transport(_)) => (0, String::new()),
    };
    ms_answer(status, &body, q.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn microsoft_request() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/translate", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut got = String::new();
            let mut b = [0u8; 4096];
            while !got.contains("}]") {
                let n = s.read(&mut b).unwrap();
                got.push_str(&String::from_utf8_lossy(&b[..n]));
            }
            let body = r#"[{"translations":[{"text":"سڵاو","to":"ku"}]},{"translations":[{"text":"B","to":"ku"}]}]"#;
            write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}", body.len(), body).unwrap();
            got
        });
        let r = ask(&format!("{url}?to=ku"), "KEY", "westeurope", &["ä".into(), "b".into()]).unwrap();
        assert_eq!(r, ["سڵاو", "B"]);
        let got = h.join().unwrap();
        assert!(got.contains("to=ku") && got.contains("Ocp-Apim-Subscription-Region: westeurope"), "{got}");
        assert!(got.contains(r#"[{"Text":"ä"},{"Text":"b"}]"#), "{got}");
    }
}
