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
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={chromium_version}&acceptformat=crx2,crx3&x=id%3D{id}%26uc"
    );
    let res = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(90))
        .build()
        .get(&url)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;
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

fn id_of_key(key: &[u8]) -> String {
    Sha256::digest(key)[..16]
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| (b'a' + n) as char)
        .collect()
}

/// Returns (public key matching `id`, zip bytes).
fn split_crx<'a>(crx: &'a [u8], id: &str) -> Result<(&'a [u8], &'a [u8]), String> {
    let bad = || "The downloaded file is not a valid extension package.".to_string();
    if crx.get(..4) != Some(b"Cr24".as_slice()) {
        return Err(bad());
    }
    let (keys, zip_at): (Vec<&[u8]>, usize) = match u32_at(crx, 4).ok_or_else(bad)? {
        2 => {
            let pk = u32_at(crx, 8).ok_or_else(bad)?;
            let sig = u32_at(crx, 12).ok_or_else(bad)?;
            let key = crx.get(16..16usize.saturating_add(pk)).ok_or_else(bad)?;
            (vec![key], 16usize.saturating_add(pk).saturating_add(sig))
        }
        3 => {
            let len = u32_at(crx, 8).ok_or_else(bad)?;
            let end = 12usize.saturating_add(len);
            let header = crx.get(12..end).ok_or_else(bad)?;
            let keys = fields(header)
                .into_iter()
                .filter(|(n, _)| *n == 2 || *n == 3) // RSA and ECDSA proofs
                .filter_map(|(_, proof)| fields(proof).into_iter().find(|(n, _)| *n == 1).map(|(_, k)| k))
                .collect();
            (keys, end)
        }
        _ => return Err(bad()),
    };
    let key = keys
        .into_iter()
        .find(|k| id_of_key(k) == id)
        .ok_or_else(|| "The package does not match the requested extension ID.".to_string())?;
    let zip = crx.get(zip_at..).ok_or_else(bad)?;
    Ok((key, zip))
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

    fn crx3(key: &[u8], files: &[(&str, &str)]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, c) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(c.as_bytes()).unwrap();
        }
        let zipped = z.finish().unwrap().into_inner();
        let proof = [pb(1, key), pb(2, &[7u8; 300])].concat();
        let header = [pb(2, &proof), pb(10000, &pb(1, &[0u8; 16]))].concat();
        [b"Cr24".to_vec(), 3u32.to_le_bytes().to_vec(), (header.len() as u32).to_le_bytes().to_vec(), header, zipped].concat()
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
        let key = b"fake public key";
        let id = id_of_key(key);
        let crx = crx3(key, &[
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
    fn rejects_wrong_package() {
        let crx = crx3(b"someone else", &[("manifest.json", "{}")]);
        assert!(unpack(&crx, &"a".repeat(32), &tmp("bad")).is_err());
        assert!(unpack(b"not a crx", &"a".repeat(32), &tmp("junk")).is_err());
    }
}
