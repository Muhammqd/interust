//! For publishing (.github/workflows/publish.yml): makes and checks the signature of an update.
//! The secret key, 64 hex digits, comes in INTERUST_KEY.
//!   sign pub                        the public key that belongs to it
//!   sign release SETUP VERSION      writes update.json and update.json.sig next to the setup
//!   sign check JSON SIG             was this made with the same key?
use aws_lc_rs::{
    digest,
    signature::{self, Ed25519KeyPair, KeyPair},
};
use std::{env, fs, path::Path, process::exit};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    let s: Vec<char> = s.chars().filter(char::is_ascii_hexdigit).collect();
    s.chunks(2).filter_map(|c| u8::from_str_radix(&c.iter().collect::<String>(), 16).ok()).collect()
}

fn stop(why: &str) -> ! {
    eprintln!("{why}");
    exit(1)
}

fn main() {
    let a: Vec<String> = env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let seed = unhex(&env::var("INTERUST_KEY").unwrap_or_default());
    if seed.len() != 32 {
        stop("The secret INTERUST_KEY is missing or is not a key. Run publish.bat again.");
    }
    let key = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap_or_else(|_| stop("This is not a key."));
    match a[..] {
        ["pub"] => println!("{}", hex(key.public_key().as_ref())),
        ["release", setup, version] => {
            let b = fs::read(setup).unwrap_or_else(|e| stop(&format!("{setup}: {e}")));
            let news = fs::read_to_string("WHATSNEW.txt").unwrap_or_default();
            let mut l = news.lines();
            if l.next().map(str::trim) != Some(version) {
                stop(&format!("WHATSNEW.txt must begin with {version}"));
            }
            let notes = l.take_while(|x| !x.trim().is_empty()).collect::<Vec<_>>().join("\n");
            let sha = hex(digest::digest(&digest::SHA256, &b).as_ref());
            let json = serde_json::json!({"version": version, "notes": notes, "size": b.len(), "sha256": sha}).to_string();
            let dir = Path::new(setup).parent().unwrap_or(Path::new("."));
            fs::write(dir.join("update.json"), &json).unwrap_or_else(|e| stop(&e.to_string()));
            fs::write(dir.join("update.json.sig"), hex(key.sign(json.as_bytes()).as_ref())).unwrap_or_else(|e| stop(&e.to_string()));
            fs::write(dir.join("notes.txt"), &notes).unwrap_or_else(|e| stop(&e.to_string()));
        }
        ["check", json, sig] => {
            let (j, s) = (fs::read(json).unwrap_or_default(), unhex(&fs::read_to_string(sig).unwrap_or_default()));
            if signature::UnparsedPublicKey::new(&signature::ED25519, key.public_key().as_ref()).verify(&j, &s).is_err() {
                stop("This is not the secret key of the earlier versions: people who have them would never get this update. Put the old key back (publish.bat explains how).");
            }
        }
        _ => stop("See the top of examples/sign.rs"),
    }
}
