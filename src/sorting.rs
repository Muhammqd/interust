//! Which folder a download goes to: one for everything, or one for each type of file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Type, then its file name endings. The type is also the folder's name.
pub const TYPES: [(&str, &str); 6] = [
    ("Videos", "mp4 mkv webm avi mov wmv flv m4v mpg mpeg 3gp ts"),
    ("Music", "mp3 m4a flac wav ogg opus aac wma aiff mid"),
    ("Pictures", "jpg jpeg png gif webp bmp svg ico tif tiff heic avif psd"),
    ("Documents", "pdf doc docx xls xlsx ppt pptx odt ods odp rtf txt csv epub mobi djvu md tex"),
    ("Programs", "exe msi msix appx apk dmg deb rpm appimage jar bat"),
    ("Compressed", "zip rar 7z tar gz tgz bz2 xz zst iso cab"),
];

/// The type by the name, else by what the server or page calls it (`video/mp4`, `image`).
pub fn kind_of(name: &str, hint: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let by_name = TYPES.iter().find(|(_, l)| !ext.is_empty() && l.split(' ').any(|x| x == ext));
    by_name.map(|t| t.0).or(match hint.split('/').next().unwrap_or("") {
        "video" => Some("Videos"),
        "audio" => Some("Music"),
        "image" => Some("Pictures"),
        _ if hint == "application/pdf" => Some("Documents"),
        _ => None,
    })
}

#[derive(Clone, Default)]
pub struct Dirs {
    /// the chosen folder; empty = the normal Downloads folder
    pub base: String,
    pub by_type: bool,
    /// types with a folder of their own choice
    pub own: HashMap<String, String>,
}

impl Dirs {
    /// The folder for a file, made if needed. `normal` is the Downloads folder, which is also
    /// used when a chosen folder is gone (an unplugged drive).
    pub fn folder(&self, name: &str, hint: &str, normal: &Path) -> PathBuf {
        let chosen = Path::new(&self.base);
        let base = if !self.base.is_empty() && chosen.is_dir() { chosen } else { normal };
        if !self.by_type {
            return base.into();
        }
        let Some(kind) = kind_of(name, hint) else { return base.into() };
        if let Some(d) = self.own.get(kind).map(Path::new).filter(|d| d.is_dir()) {
            return d.into();
        }
        let dir = base.join(kind);
        if std::fs::create_dir_all(&dir).is_ok() { dir } else { base.into() }
    }
}

/// The file name in an address, for showing until the server gives the real one.
pub fn name_in(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let path = path.split_once("://").map_or(path, |(_, r)| r);
    let last = path.rsplit('/').next().unwrap_or("");
    let (mut out, mut b) = (Vec::new(), last.bytes());
    while let Some(c) = b.next() {
        let hex = |x: Option<u8>| x.and_then(|x| (x as char).to_digit(16)).map(|d| d as u8);
        if c == b'%' {
            let rest = b.clone();
            if let (Some(h), Some(l)) = (hex(b.next()), hex(b.next())) {
                out.push(h << 4 | l);
                continue;
            }
            b = rest;
        }
        out.push(c);
    }
    let name = String::from_utf8_lossy(&out).trim().to_string();
    if name.is_empty() || !path.contains('/') { path.trim_end_matches('/').to_string() } else { name }
}

/// Whether `now` is in the hours `from`..`to` (minutes of the day; may pass midnight).
pub fn in_hours(now: u32, from: u32, to: u32) -> bool {
    match from.cmp(&to) {
        std::cmp::Ordering::Less => from <= now && now < to,
        std::cmp::Ordering::Greater => now >= from || now < to,
        std::cmp::Ordering::Equal => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_and_names() {
        assert_eq!(kind_of("Lecture 1.PDF", ""), Some("Documents"));
        assert_eq!(kind_of("clip", "video/mp4"), Some("Videos"));
        assert_eq!(kind_of("a.b/c", "text/html"), None);
        assert_eq!(name_in("https://a.com/x/%D9%88%D8%A7%D9%86%DB%95%201.pdf?k=1"), "وانە 1.pdf");
        assert_eq!(name_in("https://a.com/100%zz%4"), "100%zz%4");
        assert_eq!(name_in("https://a.com/"), "a.com");
    }

    #[test]
    fn folders() {
        let t = std::env::temp_dir().join(format!("rb-sort-{}", std::process::id()));
        let (normal, own) = (t.join("Downloads"), t.join("Films"));
        std::fs::create_dir_all(&normal).unwrap();
        std::fs::create_dir_all(&own).unwrap();
        let mut d = Dirs::default();
        assert_eq!(d.folder("a.pdf", "", &normal), normal);
        d.by_type = true;
        assert_eq!(d.folder("a.pdf", "", &normal), normal.join("Documents"));
        assert!(normal.join("Documents").is_dir());
        assert_eq!(d.folder("a.xyz", "", &normal), normal);
        d.own.insert("Videos".into(), own.to_string_lossy().into());
        assert_eq!(d.folder("a.mkv", "", &normal), own);
        d.base = "/no/such/drive".into();
        assert_eq!(d.folder("a.zip", "", &normal), normal.join("Compressed"));
        std::fs::remove_dir_all(t).unwrap();
    }

    #[test]
    fn hours() {
        assert!(in_hours(120, 60, 420) && !in_hours(420, 60, 420) && !in_hours(30, 60, 420));
        assert!(in_hours(1430, 1380, 360) && in_hours(10, 1380, 360) && !in_hours(720, 1380, 360));
    }
}
