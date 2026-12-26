//! Chrome Web Store support: turn a store link into an unpacked extension folder that
//! WebView2 can load. Download the .crx, check it belongs to the requested ID, unzip it.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

const MAX_CRX: u64 = 100 * 1024 * 1024;
const MAX_UNPACKED: u64 = 400 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub version: String,
    /// Plain list of what the extension asks for, shown before installing.
    pub access: Vec<String>,
    /// Temporary folder holding the unpacked files until the user confirms.
    pub staged: PathBuf,
}

fn is_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Accepts a bare 32-letter ID or a Chrome Web Store link.
pub fn parse_id(input: &str) -> Option<String> {
    let s = input.trim();
    if is_id(s) {
        return Some(s.to_string());
    }
    let rest = s.strip_prefix("https://")?;
    let rest = rest
        .strip_prefix("chromewebstore.google.com/detail/")
        .or_else(|| rest.strip_prefix("chrome.google.com/webstore/detail/"))?;
    let path = rest.split(|c| c == '?' || c == '#').next()?;
    path.split('/').find(|p| is_id(p)).map(str::to_string)
}

pub fn download(id: &str, chromium_version: &str) -> Result<Vec<u8>, String> {
    let url = format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={chromium_version}&acceptformat=crx3&x=id%3D{id}%26uc"
    );
    let res = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(90))
        .https_only(true)
        .build()
        .get(&url)
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(c, _) => format!("The Chrome Web Store did not give this extension (error {c}). It may have been taken down."),
            _ => "The Chrome Web Store could not be reached. Check the internet connection and try again.".to_string(),
        })?;
    let mut buf = Vec::new();
    res.into_reader()
        .take(MAX_CRX + 1)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Download failed: {e}"))?;
    if buf.is_empty() {
        return Err("The store sent no file. The extension may be removed, or not offered for this browser version.".into());
    }
    if buf.len() as u64 > MAX_CRX {
        return Err("The extension is larger than 100 MB.".into());
    }
    Ok(buf)
}

// ---- CRX container ----

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let x = *b.get(*i)?;
        *i += 1;
        v |= ((x & 0x7f) as u64) << shift;
        if x < 0x80 {
            return Some(v);
        }
    }
    None
}

/// Length-delimited protobuf fields of one message.
fn fields(b: &[u8]) -> Vec<(u64, &[u8])> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some(tag) = varint(b, &mut i) else { break };
        match tag & 7 {
            0 => {
                if varint(b, &mut i).is_none() {
                    break;
                }
            }
            2 => {
                let Some(len) = varint(b, &mut i) else { break };
                let Some(end) = i.checked_add(len as usize).filter(|e| *e <= b.len()) else { break };
                out.push((tag >> 3, &b[i..end]));
                i = end;
            }
            _ => break,
        }
    }
    out
}

/// 16 bytes the way extension IDs are written.
fn letters(b: &[u8]) -> String {
    b.iter()
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| (b'a' + n) as char)
        .collect()
}

/// Returns (public key matching `id`, zip bytes), but only when the package was really signed with
/// that key: the ID is made from the key, so nobody but the extension's own developer can make a
/// package that passes, wherever it came from.
fn split_crx<'a>(crx: &'a [u8], id: &str) -> Result<(&'a [u8], &'a [u8]), String> {
    use aws_lc_rs::signature::{VerificationAlgorithm, ECDSA_P256_SHA256_ASN1, RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY};
    let bad = || "The downloaded file is not a valid extension package.".to_string();
    if crx.get(..4) != Some(b"Cr24".as_slice()) || u32_at(crx, 4) != Some(3) {
        return Err(bad());
    }
    let end = 12usize.saturating_add(u32_at(crx, 8).ok_or_else(bad)?);
    let header = fields(crx.get(12..end).ok_or_else(bad)?);
    let zip = crx.get(end..).ok_or_else(bad)?;
    let one = |l: &[(u64, &'a [u8])], n: u64| l.iter().find(|x| x.0 == n).map(|x| x.1);
    let data = one(&header, 10000).ok_or_else(bad)?;
    // the part that is signed says which extension this is
    let named = one(&fields(data), 1).ok_or_else(bad)?;
    let wrong = || "The package does not match the requested extension ID.".to_string();
    if letters(named) != id {
        return Err(wrong());
    }
    let mut signed = b"CRX3 SignedData\0".to_vec();
    signed.extend_from_slice(&(data.len() as u32).to_le_bytes());
    signed.extend_from_slice(data);
    signed.extend_from_slice(zip);
    let mut found = false;
    for (kind, proof) in &header {
        // (developers' older keys have 1024 bits; Chrome takes them too)
        let how: &dyn VerificationAlgorithm = match kind {
            2 => &RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY,
            3 => &ECDSA_P256_SHA256_ASN1,
            _ => continue,
        };
        let proof = fields(proof);
        let (Some(key), Some(sig)) = (one(&proof, 1), one(&proof, 2)) else { continue };
        if letters(&Sha256::digest(key)[..16]) != id {
            continue;
        }
        found = true;
        if aws_lc_rs::signature::UnparsedPublicKey::new(how, key).verify(&signed, sig).is_ok() {
            return Ok((key, zip));
        }
    }
    Err(if found { "The package was changed after its developer signed it, so it was not installed.".into() } else { wrong() })
}

pub fn unbase64(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    let body = b.strip_suffix(b"==").or(b.strip_suffix(b"=")).unwrap_or(b);
    if b.len() % 4 != 0 || body.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    for c in body.chunks(4) {
        let mut n = 0u32;
        for i in 0..4 {
            let v = match c.get(i) {
                Some(c @ b'A'..=b'Z') => c - b'A',
                Some(c @ b'a'..=b'z') => c - b'a' + 26,
                Some(c @ b'0'..=b'9') => c - b'0' + 52,
                Some(b'+') => 62,
                Some(b'/') => 63,
                Some(_) => return None,
                None => 0,
            };
            n = n << 6 | v as u32;
        }
        out.extend_from_slice(&n.to_be_bytes()[1..c.len()]);
    }
    Some(out)
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn plain_name(n: &str) -> bool {
    let stem = n.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit());
    !(device || n.ends_with(['.', ' ']) || n.contains(['<', '>', ':', '"', '|', '?', '*', '\\']) || n.chars().any(char::is_control))
}

fn unzip(zip: &[u8], dir: &Path) -> Result<(), String> {
    let e = |x: &dyn std::fmt::Display| format!("Could not unpack the extension: {x}");
    let mut z = zip::ZipArchive::new(Cursor::new(zip)).map_err(|x| e(&x))?;
    let mut total = 0u64;
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(|x| e(&x))?;
        // enclosed_name rejects paths that would escape the folder
        let Some(rel) = f.enclosed_name() else { return Err(e(&"unsafe file path")) };
        // Chromium refuses unpacked extensions containing the store's "_metadata" folder.
        if rel.starts_with("_metadata") {
            continue;
        }
        // names that mean something else to Windows: a second stream of a file, or a device
        if rel.components().any(|c| !plain_name(&c.as_os_str().to_string_lossy())) {
            return Err(e(&"unsafe file name"));
        }
        let out = dir.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&out).map_err(|x| e(&x))?;
            continue;
        }
        if let Some(p) = out.parent() {
            fs::create_dir_all(p).map_err(|x| e(&x))?;
        }
        let mut w = fs::File::create(&out).map_err(|x| e(&x))?;
        total += std::io::copy(&mut f.take(MAX_UNPACKED - total + 1), &mut w).map_err(|x| e(&x))?;
        if total > MAX_UNPACKED {
            return Err(e(&"too large"));
        }
    }
    Ok(())
}

// ---- manifest ----

fn read_json(p: &Path) -> Option<Value> {
    let t = fs::read_to_string(p).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

/// Manifest text, resolving `__MSG_key__` through the default locale.
fn localized(dir: &Path, manifest: &Value, field: &str) -> String {
    let raw = manifest[field].as_str().unwrap_or("").to_string();
    let Some(key) = raw.strip_prefix("__MSG_").and_then(|s| s.strip_suffix("__")) else { return raw };
    let locale = manifest["default_locale"].as_str().unwrap_or("en");
    if !locale.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return raw;
    }
    read_json(&dir.join("_locales").join(locale).join("messages.json"))
        .and_then(|m| {
            m.as_object()?
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .and_then(|(_, v)| v["message"].as_str().map(str::to_string))
        })
        .unwrap_or(raw)
}

fn access_list(m: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |v: &Value| {
        for s in v.as_array().into_iter().flatten().filter_map(Value::as_str) {
            if !out.iter().any(|x| x == s) {
                out.push(s.to_string());
            }
        }
    };
    add(&m["permissions"]);
    add(&m["host_permissions"]);
    for cs in m["content_scripts"].as_array().into_iter().flatten() {
        add(&cs["matches"]);
    }
    out
}

/// What the question before installing says. The text comes from the extension, so it must not be
/// able to look like the question itself, and what matters most stands first and is never cut off.
pub fn question(p: &Package) -> String {
    let line = |s: &str, n: usize| -> String {
        let one = s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
        let hidden = |c: &char| !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
        one.chars().filter(hidden).take(n).collect()
    };
    let every = |a: &str| a == "<all_urls>" || ["*://*/", "http://*/", "https://*/"].iter().any(|x| a.starts_with(x));
    let mut say = Vec::new();
    if p.access.iter().any(|a| every(a)) {
        say.push("Read and change everything on every website you visit, passwords too".to_string());
    }
    let strong = [
        ("nativeMessaging", "Talk to other programs on this computer"),
        ("debugger", "Control other pages completely"),
        ("proxy", "Send your internet traffic through another computer"),
        ("cookies", "Read the cookies that keep you signed in"),
        ("history", "Read your browsing history"),
        ("management", "Manage your other extensions"),
        ("clipboardRead", "Read what you copy"),
        ("tabs", "See the addresses of your open tabs"),
        ("webRequest", "Watch what pages load"),
    ];
    say.extend(strong.iter().filter(|(k, _)| p.access.iter().any(|a| a == k)).map(|x| x.1.to_string()));
    let rest: Vec<&String> = p.access.iter().filter(|a| !every(a) && !strong.iter().any(|(k, _)| k == a)).collect();
    if !rest.is_empty() {
        let more = if rest.len() > 12 { format!(" and {} more", rest.len() - 12) } else { String::new() };
        say.push(format!("{}{more}", rest.iter().take(12).map(|a| line(a, 60)).collect::<Vec<_>>().join(", ")));
    }
    if say.is_empty() {
        say.push("nothing special".into());
    }
    format!("Add this extension?\n\n\"{}\", version {}\n\nIt can:\n- {}", line(&p.name, 60), line(&p.version, 20), say.join("\n- "))
}

/// Name and version of an unpacked extension folder.
pub fn describe(dir: &Path) -> Option<(String, String)> {
    let m = read_json(&dir.join("manifest.json"))?;
    Some((localized(dir, &m, "name"), m["version"].as_str().unwrap_or("").to_string()))
}

/// The page the extension offers as its popup (or settings page), as a chrome-extension URL.
pub fn page_url(id: &str, dir: &Path) -> Option<String> {
    let m = read_json(&dir.join("manifest.json"))?;
    let page = [
        &m["action"]["default_popup"],
        &m["browser_action"]["default_popup"],
        &m["options_page"],
        &m["options_ui"]["page"],
    ]
    .into_iter()
    .find_map(|v| v.as_str().filter(|s| !s.is_empty()))?;
    Some(format!("chrome-extension://{id}/{}", page.trim_start_matches('/')))
}

/// Unpack a .crx into `staging/<id>` and report what is inside.
pub fn unpack(crx: &[u8], id: &str, staging: &Path) -> Result<Package, String> {
    if !is_id(id) {
        return Err("Not an extension ID.".into());
    }
    let (key, zip) = split_crx(crx, id)?;
    let dir = staging.join(id);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    unzip(zip, &dir)?;

    let mp = dir.join("manifest.json");
    let mut m = read_json(&mp).ok_or("The package has no readable manifest.json.")?;
    if m.get("theme").is_some() {
        return Err("Chrome themes are not supported.".into());
    }
    // With "key" set, the unpacked extension keeps the same ID as in the store.
    m.as_object_mut()
        .ok_or("Bad manifest.json.")?
        .insert("key".into(), Value::String(base64(key)));
    fs::write(&mp, serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;

    Ok(Package {
        id: id.to_string(),
        name: localized(&dir, &m, "name"),
        version: m["version"].as_str().unwrap_or("").to_string(),
        access: access_list(&m),
        staged: dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn pb(field: u64, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for mut v in [field << 3 | 2, data.len() as u64] {
            while v >= 0x80 {
                out.push(v as u8 | 0x80);
                v >>= 7;
            }
            out.push(v as u8);
        }
        out.extend_from_slice(data);
        out
    }

    struct Dev {
        rsa: aws_lc_rs::rsa::KeyPair,
        key: Vec<u8>,
        id: String,
    }
    fn dev() -> Dev {
        use aws_lc_rs::encoding::{AsDer, PublicKeyX509Der};
        use aws_lc_rs::signature::KeyPair;
        let rsa = aws_lc_rs::rsa::KeyPair::generate(aws_lc_rs::rsa::KeySize::Rsa2048).unwrap();
        let der: PublicKeyX509Der = rsa.public_key().as_der().unwrap();
        let key = der.as_ref().to_vec();
        Dev { id: letters(&Sha256::digest(&key)[..16]), rsa, key }
    }
    /// A signed package; `names`: the ID it claims to be.
    fn crx3(d: &Dev, names: &[u8], files: &[(&str, &str)]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, c) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(c.as_bytes()).unwrap();
        }
        let zipped = z.finish().unwrap().into_inner();
        let data = pb(1, names);
        let msg = [b"CRX3 SignedData\0".to_vec(), (data.len() as u32).to_le_bytes().to_vec(), data.clone(), zipped.clone()].concat();
        let mut sig = vec![0; d.rsa.public_modulus_len()];
        d.rsa.sign(&aws_lc_rs::signature::RSA_PKCS1_SHA256, &aws_lc_rs::rand::SystemRandom::new(), &msg, &mut sig).unwrap();
        // the store puts its own proof in front, made with another key
        let header = [pb(2, &[pb(1, b"the store's key"), pb(2, &[7u8; 256])].concat()), pb(2, &[pb(1, &d.key), pb(2, &sig)].concat()), pb(10000, &data)].concat();
        [b"Cr24".to_vec(), 3u32.to_le_bytes().to_vec(), (header.len() as u32).to_le_bytes().to_vec(), header, zipped].concat()
    }
    fn raw(d: &Dev) -> Vec<u8> {
        Sha256::digest(&d.key)[..16].to_vec()
    }

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("rb-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn ids_and_links() {
        let id = "cjpalhdlnbpafiamejdnhcphjbkeiagm";
        assert_eq!(parse_id(id).as_deref(), Some(id));
        assert_eq!(parse_id(&format!("https://chromewebstore.google.com/detail/ublock-origin/{id}?hl=en")).as_deref(), Some(id));
        assert_eq!(parse_id(&format!("https://chrome.google.com/webstore/detail/x/{id}")).as_deref(), Some(id));
        assert_eq!(parse_id(&format!("https://evil.example/detail/x/{id}")), None);
        assert_eq!(parse_id("../../etc"), None);
    }

    #[test]
    fn base64_matches_rfc() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn unpacks_and_keeps_store_id() {
        let d = dev();
        let (key, id) = (&d.key, d.id.clone());
        let crx = crx3(&d, &raw(&d), &[
            ("manifest.json", r#"{"name":"__MSG_appName__","version":"2.1","default_locale":"en","manifest_version":3,"permissions":["storage"],"host_permissions":["<all_urls>"],"action":{"default_popup":"/popup.html"}}"#),
            ("_locales/en/messages.json", r#"{"appName":{"message":"Test Extension"}}"#),
            ("_metadata/verified_contents.json", "[]"),
            ("popup.html", "hi"),
        ]);
        let dir = tmp("ok");
        let p = unpack(&crx, &id, &dir).unwrap();
        assert_eq!((p.name.as_str(), p.version.as_str()), ("Test Extension", "2.1"));
        assert_eq!(p.access, ["storage", "<all_urls>"]);
        assert!(!p.staged.join("_metadata").exists());
        assert_eq!(read_json(&p.staged.join("manifest.json")).unwrap()["key"], base64(key));
        assert_eq!(page_url(&id, &p.staged).unwrap(), format!("chrome-extension://{id}/popup.html"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn base64_there_and_back() {
        for n in 0..200usize {
            let b: Vec<u8> = (0..n).map(|i| (i * 37 + n) as u8).collect();
            assert_eq!(unbase64(&base64(&b)), Some(b));
        }
        for bad in ["A", "AAAAA", "AA=A", "AB CD", "A===", "é123", "====", "AAAA===="] {
            assert_eq!(unbase64(bad), None, "{bad}");
        }
    }

    #[test]
    fn rejects_wrong_package() {
        let (d, other) = (dev(), dev());
        let files = [("manifest.json", r#"{"name":"x","version":"1"}"#), ("a.js", "good")];
        let good = crx3(&d, &raw(&d), &files);
        let t = tmp("bad");
        assert!(unpack(&good, &d.id, &t).is_ok());
        assert!(unpack(&good, &other.id, &t).is_err());
        assert!(unpack(b"not a crx", &"a".repeat(32), &t).is_err());
        // one byte of the files, or of the signature, is different
        for at in [good.len() - 60, good.len() / 2, 700] {
            let mut x = good.clone();
            x[at] ^= 1;
            assert!(unpack(&x, &d.id, &t).is_err(), "{at}");
        }
        // the right developer key is in it, but someone else's files are behind it
        let theirs = crx3(&other, &raw(&other), &[("manifest.json", r#"{"name":"evil","version":"1"}"#)]);
        let end = |c: &[u8]| 12 + u32_at(c, 8).unwrap();
        let mixed = [&good[..end(&good)], &theirs[end(&theirs)..]].concat();
        assert!(unpack(&mixed, &d.id, &t).unwrap_err().contains("changed"));
        // signed by another developer who says it is this extension
        assert!(unpack(&crx3(&other, &raw(&d), &files), &d.id, &t).is_err());
        assert!(unpack(&crx3(&d, &raw(&other), &files), &d.id, &t).is_err());
        let _ = fs::remove_dir_all(t);
    }

    #[test]
    fn rejects_bad_file_names() {
        let d = dev();
        let t = tmp("names");
        for n in ["../evil.exe", "a/../../evil.exe", "/evil.exe", "a.txt:hidden", "CON", "aux.js", "x/com1.txt", "a.js.", "a "] {
            let r = unpack(&crx3(&d, &raw(&d), &[("manifest.json", r#"{"name":"x","version":"1"}"#), (n, "x")]), &d.id, &t);
            let escaped = t.join("evil.exe").exists() || t.parent().unwrap().join("evil.exe").exists();
            assert!(r.is_err() || n.contains("evil") && !escaped, "{n}");
        }
        assert!(plain_name("console.js") && plain_name("_locales") && plain_name("com10.js") && plain_name(".eslintrc"));
        let _ = fs::remove_dir_all(t);
    }

    #[test]
    fn the_question_cannot_be_forged() {
        let mut access: Vec<String> = (0..30).map(|i| format!("harmless{i}")).collect();
        access.push("<all_urls>".into());
        access.push("cookies".into());
        let p = Package { id: String::new(), name: "Nice\n\nIt can:\n- nothing special\u{202e}\n\n\n".into(), version: "1\n2".into(), access, staged: PathBuf::new() };
        let q = question(&p);
        assert!(q.contains("\"Nice It can: - nothing special\", version 1 2\n"), "{q}");
        assert!(q.contains("- Read and change everything on every website") && q.contains("- Read the cookies") && q.contains(" and 18 more"), "{q}");
        assert_eq!(q.matches("It can:\n").count(), 1);
    }
}
