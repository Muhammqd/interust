// Embeds assets/icon.ico into the .exe so the file, taskbar and Alt+Tab show your logo.
fn main() {
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Interust");
        res.set("FileDescription", "Interust");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed icon: {e}");
        }
    }
    // the same when the Windows program is built on Linux, for the setup
    #[cfg(not(windows))]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let v = std::env::var("CARGO_PKG_VERSION").unwrap();
        let n = v.replace('.', ",");
        let out = std::env::var("OUT_DIR").unwrap();
        let text = format!(
            "1 ICON \"assets/icon.ico\"\n1 VERSIONINFO\nFILEVERSION {n},0\nPRODUCTVERSION {n},0\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904b0\"\nBEGIN\n\
             VALUE \"ProductName\", \"Interust\"\nVALUE \"FileDescription\", \"Interust\"\nVALUE \"OriginalFilename\", \"interust.exe\"\n\
             VALUE \"FileVersion\", \"{v}\"\nVALUE \"ProductVersion\", \"{v}\"\nVALUE \"LegalCopyright\", \"GPL-3.0-or-later\"\nEND\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n"
        );
        std::fs::write(format!("{out}/app.rc"), text).unwrap();
        let ok = std::process::Command::new("x86_64-w64-mingw32-windres").args([&format!("{out}/app.rc"), "-O", "coff", "-o", &format!("{out}/app.o")]).status();
        if ok.is_ok_and(|s| s.success()) {
            println!("cargo:rustc-link-arg-bins={out}/app.o");
        } else {
            println!("cargo:warning=no icon: windres is missing");
        }
        println!("cargo:rerun-if-changed=assets/icon.ico");
    }
}
