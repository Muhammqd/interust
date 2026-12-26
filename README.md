# Interust

A fast web browser for Windows 10 and 11 (64-bit) that uses little memory.

**[Download Interust](../../releases/latest/download/Interust-Setup.exe)** and open the file. It installs for you only, so no administrator password is needed, and it keeps itself up to date.

- Written in Rust. Only websites use the web engine of Windows (WebView2), so with none open it needs very little memory
- Blocks ads, trackers, popups and redirects to ads
- Installs extensions from the Chrome Web Store
- Fast downloads in several parts, with a queue and a speed limit
- Page translation, volume boost, tab groups and a home page of your own
- Tabs can stay open next to the clock, or come back the next time

Windows may say that the publisher is unknown, because the setup has no paid certificate. Choose *More info*, then *Run anyway*.

## Build it yourself

Install [Rust](https://rustup.rs) and run `cargo run --release` in this folder. `make-setup.bat` makes the setup file. How the program works is described in [HANDOFF.md](HANDOFF.md).

## Licence

GPL-3.0-or-later, see [LICENSE](LICENSE). The work of others inside it is listed in [THIRD-PARTY.txt](installer/THIRD-PARTY.txt).
