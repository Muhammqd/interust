# Interust - project handoff

(Called "Rust Browser" until Dec 2026.)

A Windows desktop web browser written in Rust. It embeds the Chromium engine through WebView2
(`wry` 0.47 + `tao` 0.30). Everything is built and tested on Windows with `cargo run --release`.
(An earlier experiment with the Servo engine was abandoned: heavy build tools, poor site
compatibility, no video.)

## Build
- Needs: Rust (stable), Visual Studio Build Tools (C++), WebView2 runtime (already in Windows 10/11).
- `cargo run --release` from this folder. Close any running copy first, otherwise the build fails with
  "failed to remove file ... Access is denied".
- Keep the project path free of spaces if possible.
- `build.rs` embeds `assets/icon.ico` into the .exe (crate `winres`).

## Files
- `src/main.rs`  - all Rust logic (struct `Browser`, settings, events, extensions, zoom, shields, memory/CPU control).
- `src/lists.rs` - built-in ad and tracker domain lists.
- `src/webstore.rs` - Web Store link parsing, .crx download/verify/unpack (platform independent, unit tested).
- `src/chrome_ext.rs` - WebView2 extension API wrapper.
- `assets/ui.html` - (gone since 0.23.0) the browser interface as a web page. Now `native.rs` (toolbar, home page) and `screens.rs`/`settings.rs` (big screens).
- `assets/start.html` - new-tab page (theme variables are substituted by Rust).
- `assets/page.js` - script injected into every page and frame before page scripts run: shields (request blocking,
  fingerprint protection, cookie/script blocking), YouTube ad skipping and quality cap, translation bar,
  keyboard shortcuts, Ctrl+wheel zoom, SPA URL tracking, fullscreen reporting.
- `assets/icon.ico`, `assets/icon64.rgba` - app icon (64x64 raw RGBA is used for the window icon).

## Architecture
- One full-window WebView hosts `ui.html`. Each tab is a separate child WebView placed on top of it
  (below the 90 px toolbar area). Panels (settings, history, ...) hide the active tab and are drawn by the UI view.
- The window has NO native title bar (`with_decorations(false)`). The UI draws minimize/maximize/close and the
  empty tab-strip area drags the window (`drag_window`).
- UI -> Rust: `window.ipc.postMessage(JSON)`, handled in `Browser::handle_ui` (field `c` is the command).
- Rust -> UI: `evaluate_script("rb.state(json)")`, `rb.lists(json)`, `rb.mem(mb)`.
- Pages -> Rust: tiny string messages (`fs:1`, `key:<cmd>`, `url:<href>`), whitelisted in Rust. NOTE: any page can
  send these (a known limitation).
- A 5-second tick thread drives memory measurement, cleanup, CPU limiting and saving.
- Settings are baked into each tab's init script when the tab is created, and refreshed after load (`cfg_ver`).
  Fingerprint, cookie and script blocking only apply to tabs opened after a change.
- Chromium flags are built once at startup in `build_args()` (GPU, low memory, JS heap cap, host-resolver rules
  that block ad/tracker domains). Changing them needs a restart (the UI shows a "Restart now" banner).

## Features
Tabs, tab groups, incognito, downloads, history, bookmarks, per-site zoom, browser shortcuts (Ctrl+T/W/Shift+T/L/D/H/J/B,
Ctrl+Tab, Ctrl+1..9, Alt+arrows, F11, F12, Ctrl +/-/0), Brave-style shields with per-site toggle, auto translation
(Google Translate, see `src/translate.rs`), custom theme colours, performance controls (memory limit slider, CPU core limit,
JS heap cap, idle-tab sleeping, GPU switch, "Lean/Balanced/Performance" profiles, YouTube quality cap),
and a simple extension system.

Extensions = folders in `%APPDATA%\Interust\extensions\<id>\` with `manifest.json` (+ .js/.css). They are
injected as separate init scripts per tab (CSS through adoptedStyleSheets so page CSP cannot block it).

Chrome Web Store extensions are a second, separate system (`src/webstore.rs`, `src/chrome_ext.rs`): an "Add to
Interust" button on store pages (or paste a link in the Extensions panel) downloads the .crx, checks it matches the ID,
unpacks it to `%APPDATA%\Interust\chrome-extensions\<id>\` and loads it with WebView2's `AddBrowserExtension`.
Limits: WebView2 has no toolbar icons/popups (the panel's Open button shows the popup page in a tab, which may not work
for popups that act on "the current tab"), some chrome.* APIs are unsupported, no themes, no auto-update (install again
to update). Needs a recent WebView2 runtime.

User data lives in `%APPDATA%\Interust\`: settings.json, history.json, bookmarks.json, zoom.json, extensions\.

## Status
- Everything up to the memory/CPU sliders, RAM meter fix and top tab strip layout was compiled and run by the owner.
- The LAST batch (borderless window + custom window controls, F11, zoom, the shortcut set, extensions panel,
  `rfd` file dialogs) was only syntax-checked, never compiled. Expect small compile fixes.
- Memory meter uses private working set (`GetProcessMemoryInfo`, same as Task Manager). Trimming uses
  `SetProcessWorkingSetSizeEx`. API names in the `windows` crate (0.58) differ from the docs in places.

## Open problem: YouTube video stuck on a black player
Symptom: opening a video from the YouTube home page leaves a black player and a stuck red progress bar; it works
after a refresh. Tried so far: blocked elements now fire an `error` event, YouTube/Google hosts are exempt from request
blocking, fingerprint, cookie and script shields (`compat` in page.js), JS heap cap floor of 512 MB, removed
`--enable-low-end-device-mode`. Result of the last change is unknown. Next diagnostics, in order (1 and 2 are covered by the NO_DNS_BLOCK change above, but still worth testing):
1. Shield button off for youtube.com, reload.
2. Settings > Shields: turn off Block ads and Block trackers, restart (this removes the host-resolver DNS blocks).
3. Remove `--js-flags` / `--renderer-process-limit` in `build_args`.
4. Disable the YouTube ad skipper and quality cap blocks in page.js.

## Session log (continuation, Dec 2026)
First pass, before a Windows type-check was set up:
- Read all of `main.rs` against the wry 0.47 / tao 0.30 / windows 0.58 APIs; found no definite compile errors in the
  never-compiled batch. `page.js` and the `ui.html` script pass `node --check`; every command `ui.html` sends has a handler.
- YouTube black player, most likely cause fixed: Google ad/analytics domains (`doubleclick.net`, `googlesyndication.com`,
  `googleadservices.com`, `2mdn.net`, `google-analytics.com`, `googletagmanager.com`, ...) were blocked at DNS level
  (`--host-resolver-rules`), which cannot be turned off per site. YouTube's player treats those failed lookups as an ad
  blocker and stalls. They are now listed in `lists::NO_DNS_BLOCK` and skipped in `push_rules`; the in-page shield still
  blocks them on other sites. Needs the owner's test (a restart is needed for the flag change).
- "Restart now" used `.arg()` with embedded quotes, which Rust escapes as `\"` (cmd.exe cannot parse that). Now `raw_arg`.
- If YouTube is still black after this: do diagnostics 3 and 4 below.

- Added Chrome Web Store extension support (see Features). The whole project passes `cargo check` for
  x86_64-pc-windows-gnu, including the earlier never-compiled batch; the .crx code has unit tests (`cargo test`).
  Nothing has been RUN on Windows yet: test store download, install, enable/disable, remove, and restart persistence.

- Owner tested a volume booster extension: it installed but did nothing. Such extensions use `chrome.tabCapture`, which
  Chrome allows only after a click on a real toolbar icon; WebView2 has none, so they can never work. The install dialog
  now warns about `tabCapture`, and volume boost is built in: toolbar speaker button (100-600%, per tab), command `vol`,
  `__rbVol` in page.js (MediaElementSource -> gain -> limiter). Cross-site media without CORS is left alone (routing it
  would silence it) and the toolbar says so. Tested in Chromium on Linux with test tones, not on Windows or real YouTube.

- Translation, third version. The old Google widget was blocked by CSP; Google's free `translate_a/t` address then refused the
  owner's connection, so it was removed. Now (`src/translate.rs`): without a key the tab opens Google's public website
  translator (`translate.google.com/translate?u=` -> `*.translate.goog`); the toolbar button there returns to the original.
  Selected text opens in Google Translate in a new tab. With a Microsoft Translator key (Settings, official v3 API) text is
  translated in place (IPC `tr:` -> `__rbTrDone`). Checked on the owner's PC in Claude's built-in browser: one page translated
  to Arabic, the next showed Google's CAPTCHA (his IP is sometimes flagged). Microsoft path tested with a fake server only.
- Brave Search: plain Enter added a new line in the search box instead of searching (owner report). Root cause unknown (it
  works in stock Chromium, so one of our injected scripts or an extension may break Brave's handler). page.js now has a
  `beforeinput` fallback that searches on Enter and cancels line breaks that were not typed with Shift+Enter.

- Renamed to Interust (crate and exe `interust`). `data_dir()` moves the old `%APPDATA%\rust-browser` folder; the WebView2 profile
  is now fixed at `%LOCALAPPDATA%\Interust\WebView2` (env var set in `use_fixed_profile`), before it was next to the .exe.
  Store extensions missing from the profile are loaded again at startup.
- App-like sites (`APP` in page.js: YouTube, Facebook, ...) stay empty in Google's website translator (owner's screenshot), so
  they are never sent there. YouTube uses its own `hl=` language; otherwise a bar points to the Microsoft key. Any other
  translated page still empty 8 s after loading offers "Show original".

- Home page sites are editable (`src/homepage.rs`, `home.json`): add, edit, drag, remove; icon = site logo (fetched by Rust, stored
  as a data URL), letter/emoji with colour, or own picture. Page -> Rust message `home:<json>`, accepted only from the start page.
- Bookmarks/history/downloads/extensions/settings are in a three-dots menu: a 46 px row (`#menu` in ui.html, `MENU_H`) under the
  toolbar; `content_bounds` moves the page down while it is open. A first version used a separate popup webview that closed on
  blur; the owner reported it never opened (probably closed itself at once), so do not go back to that. Tab webviews cover
  anything the UI view draws below 90 px, so the tab-group popup (`#gmenu`) is probably cut off too.

- Download folder setting: `dl_dir`, applied in the DownloadStarting handler (falls back to Downloads if the folder is gone).
- `src/wvext.rs`: WebView2 features wry lacks. (1) Right-click: our items are inserted in WebView2's native menu, so it draws above
  the page. Page items come from `page_items`; in the toolbar view elements carry a `ctx` function and a right mousedown sends
  `ctx:<json>`, read when the menu opens. Chosen items run as normal `handle_ui` commands. (2) Downloads: own DownloadStarting
  handler (wry's is not used), progress/pause/resume/cancel, 60 px bar at the bottom (`#shelf`, `SHELF_H`), closes itself 10 s after
  everything is done. Checked in Chromium (UI) and by type-check only; the WebView2 calls are UNTESTED on Windows.

## Fast downloads (Mister Download Manager's engine, stage 1, Dec 2026)
- LICENCE: `vendor/mdm-engine` is GPL-3.0-or-later (github.com/anefzaoui/misterdownloadmanager, commit c5dd9cf), so Interust as
  a whole is GPL-3.0-or-later. Anyone who gets the program must be able to get its source. The owner agreed to this.
- `src/dlhelper.rs`: the helper process (`interust.exe --dl-helper`), JSON lines over stdin/stdout. `src/engine.rs`: starts it and
  talks to it. It runs only while something downloads (closed on the 5 s tick), because the engine does not give memory back.
- Hand-over: WebView2 starts every download. For files over 5 MB (normal tabs, http/https, known size) `wvext::Offer` goes to
  the helper with the cookies; WebView2 keeps downloading until the helper says `accept` (same size, ranges work, bytes
  arrive), then `give_up`. On `reject` WebView2 just goes on.
- Unfinished files: `name.mdm.part` + `name.mdm.json` beside the target; list in `downloads.json` (no cookies).
- "Get new link": opens the page; the next download of the same size is checked against the half file (`Mode::Refresh`).
- Tested: 13 scenarios with the engine repo's `labserver`, on Linux and with the Windows .exe under Wine. NOT tested: the
  WebView2 side (offer, cookies, give_up) on real Windows.
- Agreed next stages: 2 = folders by file type, queue/scheduler, many links, statistics; 3 = video (yt-dlp, ffmpeg);
  4 = torrents (off by default; measure memory first). Low memory matters most to the owner.

## Stage 2 (version 0.8, Dec 2026): sorting, queue, many links, statistics
- `src/sorting.rs`: file types and folders (`Dirs`). `src/stats.rs`: `stats.json`. `src/system.rs`: clock, keep awake, shutdown.
- Queue: state `queued`; `pump()` starts waiting downloads up to `dl_max` (helper downloads only). `later` = only in the hours
  `dl_from`..`dl_to`. Runs on the 5 s tick and whenever a download stops. After a restart, `later` items stay queued, others are paused.
- "When everything finishes" is never saved; 60 s countdown in the bottom bar with Cancel.
- Many links: `assets/grab.js` runs in the tab on request and answers `links:<json>` (only the asked tab is heard); list in the UI
  (`rb.G`); `add_links` makes `fresh` downloads, which the helper starts with `Mode::Direct` (the server names the file).
- `push_dl` sends at most 3 cards unless the Downloads page is open, to keep long lists light.
- Tested: helper (7 new scenarios, Linux and the Windows .exe under Wine), UI in Chromium, unit tests. NOT run on real Windows: queue
  timing, schedule, keep awake, shutdown, folder sorting through WebView2, page grabbing.

## Version 0.10 (Dec 2026): first-start setup; video downloads removed
- 0.9 had video downloads with yt-dlp and ffmpeg. The user asked to remove them; the sources are in interust-0.9.1.zip.
  `load_dls` clears what they left: list entries with `video`, their hidden `.interust-video-*` folders, and `<data>/tools`.
- Setup: panel "setup" (`renderSetup` in ui.html, `body.setup` hides tabs and toolbar), shown while `setup_done` is false, also from
  Settings. One page: the theme, applied at once; Skip brings the old one back. (A Google sign-in step was removed in 0.10.2 at the
  user's request.)
- 0.10.1: `rb.lists` (sent at start by the extension check) redrew the open panel and emptied the setup page. Panels drawn outside
  `renderList` (settings, setup) must be left out there.
- A theme change now also reaches open new tab pages (`__rbTheme`).

## Version 0.13: closing without losing tabs
- `on_close`: 0 quit, 1 quit and reopen the tabs, 2 stay next to the clock (tabs are also written down). `close_window` -> `to_tray` or
  `quit`; everything that ends the browser by the user's wish goes through `quit`.
- `session.json`: normal tabs, groups, the one in front; written by the 5 s tick when changed. `open_session` loads only the front tab,
  `restore_one` adds the others asleep (`discarded`, about:blank), one per event. `once`: for "Restart now", whatever the setting.
- `src/tray.rs`: icon by Shell_NotifyIcon, clicks through a subclass of the window. `only_one` (mutex): a second start shows the
  window of the first. A restart passes `--again` and waits for the old process.
- Tested in Wine: icon, clicks, second start, restart. Not tested: the whole browser going to the tray and back, restoring real tabs.
- Scroll bars of Interust's own pages are drawn in the theme's colours; websites keep theirs.

## Version 0.12.1: the setup is made on the user's PC
- The Claude app does not let him download .exe files. `make-setup.bat` builds with crt-static (own folder `target/setup`), collects the
  files and runs NSIS (official NSIS makes 32-bit setups; that is fine). `installer/THIRD-PARTY.txt` is written beforehand by licenses.py:
  run it again when dependencies change.

## Version 0.12: setup program
- `installer/interust.nsi` (NSIS) makes `Interust-Setup.exe`: for one user, no administrator, `%LOCALAPPDATA%\Programs\Interust`; Start menu,
  desktop (finish page), update over an old version, uninstall (asks before deleting the user's data; default no).
- It carries the source code and all licences, which GPL-3.0 and the libraries ask for (`installer/licenses.py` writes the list).
- No WebView2 on the computer: `get_webview2` offers Microsoft's installer at the start.
- The program in the setup was cross-built on Linux (windows-gnu, std with panic_unwind): needs `WebView2Loader.dll` beside it, but no
  VCRUNTIME140.dll. A build with the MSVC tools is the other way round.
- Not signed: SmartScreen warns.

## Version 0.11.2: new tab page
- Date and time removed. `body::before` draws still colour fades: left edge and top left in `--acc`, bottom right in a hue beside it.

## Version 0.11.1: no console window
- Release builds use the "windows" subsystem; debug builds keep the console. With no console, a failed start shows a message box and a
  crash is written to `<data>/crash.txt`. New console programs must be started with `creation_flags(0x0800_0000)`.

## Version 0.11 (Dec 2026): memory
- The user saw 120 MB idle and thought it had grown. Measured in Chromium (Linux): the UI and new tab page of 0.5, 0.8 and 0.10.2 cost
  the same (194-196 MB there, noise 2 MB). An extension process is about 9 MB while awake.
- Spare renderer switched off in `build_args` (about 5 MB there). `--renderer-process-limit=1` was worse (+12 MB). Other switches: noise.
- `wvext::set_low` (MemoryUsageTargetLevel): tabs that are not in front, and everything while the window is minimized. Not measured.
- Memory page (click the number): `push_parts` sorts the processes by their command line (`part_of`).
- `measure` asks Windows only for parents and memory now, not for every detail of every program.

## wry 0.47 notes (API differences that caused compile errors)
- `with_custom_protocol` handlers take `(webview_id, request)` (two arguments). It is no longer used.
- `with_new_window_req_handler` returns `bool`.
- `SetProcessWorkingSetSize` is only available as `SetProcessWorkingSetSizeEx` in `windows` 0.58.

## Ideas not done yet
Bookmarks bar, tab search, reader mode, sync, real network-level blocking with
`WebResourceRequested` (needs the `webview2-com` crate), session restore, find bar UI.

## Version 0.14: popups and redirects to ads

- Before: only a second popup within 1.5 s was stopped, so the ad of every click opened.
- `src/popups.rs` decides. A window to another website opens only when a real link (or a button that carries
  the address) to it was just clicked, for the large sign-in/payment sites in `GOOD`, or when the user allows
  the site (`popup_sites` in settings). Known ad servers never open: `lists.rs` + `assets/popup-domains.txt`.
- `page.js` ("popup ads") sends `link:[addresses]` for each click, `link:[]` for a click on nothing or on an
  invisible/empty layer; frames pass it on through the top page. The popup can arrive before this message,
  so `wait_popup` waits 250 ms. `window.open` gives the page a stand-in window (not on Google/YouTube).
- Redirects of the tab itself (`with_navigation_handler`): stopped when the address is a known ad server, or
  when the jump to another site comes within 3 s of the page opening its own next page in a new tab or of a
  click on nothing. Other redirects (log-in, payment, download servers) are left alone.
- A new tab that turns into an ad within 8 s is closed and the page it came from is shown again.
- Notice: `rb.blocked` in ui.html, with Open / Always allow here. Settings > Shields lists the allowed sites.
- The list is HaGeZi's Pop-Up Ads (GPL-3.0, 24 Dec 2026). To refresh: download
  `wildcard/popupads-onlydomains.txt` from github.com/hagezi/dns-blocklists, drop the `#` lines, `LC_ALL=C sort -u`.
  It is searched inside the exe (1.3 MB) and never sent to pages.
- Tested: rules in Rust, and 26 made-up pages in Chromium with every decision made by the Rust code. Not run on
  Windows with real sites.

## Version 0.15: updates

- `src/update.rs`: 30 s after the start and then once a day, a short-lived thread reads `update.json` and its Ed25519
  signature from the newest GitHub release, downloads the setup, checks size and SHA-256 and shows "Interust X is
  ready". Restart now: `install(r, true)`, tabs come back as with every restart. Later: installed in `quit()`.
- The setup is started with `/S /UPDATE [/START] /D=folder`. It waits up to a minute for Interust to close.
- `INTERUST_REPO` and `INTERUST_PUBKEY` are put into the program only when GitHub builds it. A copy built at home, or
  one without `uninstall.exe` beside it, does not update itself.
- `.github/workflows/publish.yml` runs on every push to `main`: when the version in Cargo.toml has no release yet, it
  runs `make-setup.bat ci`, signs with `installer/sign.sh` and makes the release (three jobs since 0.17). It stops when the secret key is not
  the one of the release before. The key (secret `INTERUST_KEY`) is given only to the finished signing tool.
- `publish.bat` / `publish.ps1`, for the user: installs git and gh, signs in, makes the page and the key
  (`Documents\Interust secret key.txt`), sends only the files named in the script, waits for the result.
- For each version: Cargo.toml, Cargo.lock and the top of WHATSNEW.txt (its first line is the version; the lines up to
  the first empty one are shown to users). Zip the dot files too.
- Tested: update.rs against a small server (wrong key, changed file, older version, no internet); a whole update from
  0.15 to 0.16 in Wine with the real setup script and a stand-in for the browser; publish.ps1 against a pretend
  GitHub. Not run yet: the workflow on GitHub, and an update of the real browser on Windows.

## Version 0.16: wallpaper

- Home page > Customize > Choose wallpaper, or Settings > Appearance. `wallFile` (the same lines in start.html and ui.html)
  shrinks the picture to the size of the screen (at most 2560x1600) and makes a WebP data: URL.
- Kept in `wallpaper.txt` in the data folder, checked by `homepage::is_wallpaper`. The home page asks for it with
  `home:wall?` and gets `__rbWall(data, dim)`; Rust keeps no copy. The page turns it into a blob. A picture for a
  1920x1080 screen takes about 8 to 10 MB while a home page is open, nothing on websites.
- `ownPage` in page.js: no fingerprint noise on the home page, it made speckles in the wallpaper.

## Version 0.17.1: security review (25 Dec 2026)

What was found, and the fix. Keep these rules when changing the code.
- **A website could end the program**: wry's ipc handler unwraps `http::Uri`, which refuses blob:, data:, file:///C:/ and
  addresses over 64 KB. Messages now come through `wvext::on_message`. Never use `with_ipc_handler`.
- **A website could give orders** (close tabs, open panels, use the Microsoft key): `bridge.rs` takes only messages with
  the secret word that page.js has for that tab. In page.js: only `send()`, never let the word reach a function that the
  page can replace, check `isTrusted`, and make everything the browser calls with `open_()`. The home page has a word of
  its own. `links:` needs none, it is an answer to one question of ours.
- **Another page could open in the toolbar's view** (a link dropped on it) and steer everything: its navigation is
  closed once our page has loaded, drops are off, and messages from any real address are ignored.
- **Wrong address in the address bar**: it showed where a page was going, even if that never came. Now `SourceChanged`
  decides, and names in front of an address (`https://bank.com@evil.com`) are cut off.
- **SmartScreen was off** (wry's default flags). Now on, setting `safe_sites`.
- **User scripts** ran on other sites when the address contained the pattern: `bridge::fits` and `fits` in EXT_TEMPLATE.
- **Store extensions**: the CRX3 signature is checked, bad file names are refused, `webstore::question` cannot be forged.
- **Publishing**: the build with all libraries has neither the key nor write access; actions are pinned to a commit.
- Libraries: zip 9, rquickjs 0.15 (7 advisories before, none after; run `cargo audit` now and then).
- Smaller: `gc()` is hidden from pages, back/forward/reload go through the engine, titles are cut to 300 characters, file
  names are always quoted for explorer, Microsoft's WebView2 setup runs from a new folder.
- Known and left: `gc()` is still there in web workers (`--expose-gc`); a page can say it was a link click to get past
  the popup blocker through a frame (`__rbLink`); the Microsoft Translator key is plain text in settings.json; the setup
  has no Windows publisher certificate.
- Tested: rules in Rust with 600,000 broken inputs, a hostile page in Chromium that tries to forge messages and steal the
  word, the Linux jobs of the workflow with a pretend gh. Not run on Windows.

## Version 0.17.1: black screen (Windows' window manager crashes)

- Reported on a Lenovo LOQ (i7-13650HX with its own graphics, RTX 4060, G-Sync monitor): dwm crashes at the start, while
  downloading and in long videos, again as soon as Interust has the focus. Cause not proven yet.
- Changed: `tame_pids` keeps the graphics process out of the memory trimming and the CPU limit; the download bar is drawn
  once a second and without a moving transition (it made the whole toolbar view redraw at the monitor's rate for as long as
  a download ran); `calm_gpu` (default on) turns the engine's video overlays off.
- `engine-log.txt` in the data folder: every time a process of the web engine ends by itself.
- `check-graphics.bat` (+ .ps1) only reads: graphics chips, drivers, overlay settings and errors of the last 7 days.

## Version 0.18.1: moving wallpapers

- `wallFile` (the same in start.html and ui.html) recognises MP4, WebM, GIF and animated WebP by their first bytes, takes a
  still picture of them and sends the file in pieces of 3 MB (`home:wallp<n>:` / `wallpart`), then `home:wallm=kind|size|still`.
  At most 40 MB (video) or 15 MB (GIF), at most 2560x1440. Rust checks order, size and first bytes, keeps `wallpaper.bin`.
- The home page shows the still picture first, asks for the pieces with `wallv?id:n` 0.4 s later and makes a blob of them.
  Not SetVirtualHostNameToFolderMapping: Microsoft says media are very slow to load that way.
- It plays only while the page is visible, Interust is the program in front (`front.rs`; not tao's `Focused(false)`,
  which also comes when a click moves the keyboard into the page); not at all with Windows' battery saver. 20 s after the page is hidden everything is let go.
- (An earlier note here said about 95 MB more while playing. That was measured with a far too simple clip and was wrong; see 0.18.2.)

## Version 0.18.2: the memory of the wallpaper

He showed 560 MB with a wallpaper and 229 MB without.
- Home pages now read the wallpaper from the disk themselves: `http://interust-wall.localhost/<word>/still` and `/move`, answered by `homepage::wall_file` through wry's custom protocol. `<word>` is new at every start (`wall_word`); without it the answer is 404, so a website learns nothing. A video is handed out in parts of at most 1 MB (`PART`, 206 answers), so it is never in memory as a whole.
- If the page cannot reach that address it says `wall!`, and the picture is sent as before (`wall_sent`); a video that fails falls back to `wallv?` pieces.
- The still picture is the background of `body`, with the veil painted into it: one layer. While a video plays, `body.film` takes that background away (it must be `none`: a colour on `body` would cover the video, which lies at z-index -2).
- After choosing or removing, every open home page is replaced by a new one (`renew_home`): the old one is closed FIRST (`wvext::close`), or the engine may put the new page into the same process. Only the end of the process gives back what unpacking took.
- Choosing happens only on the home page. Settings opens it (`wall_choose`): the toolbar's page lives as long as Interust and would keep that memory.
- Measured in Linux Chromium, whole browser, above a home page without wallpaper (old -> new): picture +38 -> +9 MB; 1080p30 WebM +320 -> +102; 720p30 WebM -> +46; 1080p60 MP4 of 26 MB +340 -> +151; 1440p60 MP4 +416 -> +200; GIF 720p of 12 MB +309 -> +167; removed +265 -> +3. Not measured on Windows.
- The pages themselves did not grow since 0.16 (home page 243-249 MB, toolbar 234-235 MB in the same measure).

## Version 0.18.3: quality and frames per second of a moving wallpaper

- Settings `wall_q` (0, 1080, 720, 480: the shorter side) and `wall_fps` (0, 60, 30, 24, 15). The chosen file stays as it is in `wallpaper.bin`; the lighter one is `wallpaper.small`, and `wall_made` says for which "q-fps" it was made ("!q-fps": not needed, or not possible). `wall_film()` in main.rs decides which plays.
- The home page makes it (`make` in start.html): it films the wallpaper once while it plays (canvas, MediaRecorder, VP9), sends the pieces as `wallp<n>:` and then `walls=id|key|size|focus`; `small_wallpaper` checks it and puts a fresh page in place. Not while something is typed or edited there. It pauses with the wallpaper.
- `clock()` counts the pictures in the film. Under 85% of what it should have, it is filmed again at half the speed (down to a quarter or less), and TimecodeScale in the file is set to match, so slow computers get a smooth film too.
- Pictures of a video go by `VideoFrame.copyTo` and putImageData: drawImage kept copies of them (peak 1100 MB, now 684 MB with a 1440p60 original).
- A large GIF becomes a video in any case (`gif()` reads it; compared with PIL: the same pixels). A moving WebP cannot be read that way and stays as it is.
- Measured in Linux Chromium, above a home page without wallpaper, 1440p60 MP4: original +200, 1080p 30 fps +78, 720p 30 fps +44, 480p 24 fps +23 MB. GIF 720p of 12 MB: +167 -> +38 MB. Frames per second change little in memory (720p 30 -> 15: 6 MB), but less is decoded and drawn.
- Not tested on Windows: MediaRecorder and VideoFrame in WebView2.

## Version 0.18.4: full screen from a maximized window

His picture: a full screen video that ended 48 pixels above the edge of the screen, with an old window frame in the strip.
Windows still calls the window maximized in full screen, and tao 0.30 then keeps the inside clear of the taskbar
(WM_NCCALCSIZE, rcWork). `frame.rs` answers that message first while full screen is on (`frame::full`, told before
`set_fullscreen`). Seen and checked with the real tao in Wine with a 48 pixel "taskbar": inside 1920x1032 before,
1920x1080 now; also for F11, after minimizing, and back to maximized and normal.

## Version 0.19.0 (test): the toolbar and the home page in Rust

A copy of 0.18.4 in a folder of its own (`interust-rust`), with its own data folder, mutex and window title (`APP` in main.rs), so that both can run side by side.

- `native.rs`: toolbar, tabs, three-dots row, notes, download bar, home page. Three child windows (bar, home, shelf). They speak the language of ui.html: `native::call("state", ...)` where `rb.state(...)` was, and they send the same `{"c": ...}` commands as `UserEvent::Ui`. `arrange()` works out where everything is, `draw_*` paints it, `press/release` find what was clicked. Both text boxes are ordinary Windows EDIT controls, so selecting, undo and right-to-left work by themselves.
- `paint.rs`: shapes by tiny-skia, text by DirectWrite (IDWriteTextLayout with a renderer of its own). Pictures are made only while painting. One IDWriteBitmapRenderTarget is kept and made small after use: a new one for each painting leaked in Wine.
- `menu.rs`: right-click menus and the box that asks for a group's name. `pics.rs`: logos and still wallpaper (WebP: image-webp, SVG: resvg, the rest: WIC).
- main.rs: `Tab.webview` is a `View` that may be empty; `Tab.home` says what a tab without a website shows (Own / Web); `from_home`: Back leads to the home page; `pending`: a new page is shown only when it has something to show. `open_page` gives the tab a new number, so that late messages of the old page do not count. The last page that is closed becomes `helper` for two minutes (sign-ins of the session), then the engine ends (`rest`).
- ui.html is only the big screens now (`body.only`), made by `open_ui` when needed and dropped 20 seconds after use. start.html is used for moving wallpapers and for changing the home page (`__rbEdit`, answers `home:done`).
- Tested in Wine with a stand-in for the web engine (pages are coloured windows). NOT tested with the real WebView2.

## Version 0.19.1 (test): moving wallpapers without the web engine
He showed 496 MB, then 165 MB, with a moving wallpaper on the Rust home page: the engine was started for it.
- `film.rs`: the player. `wallpaper.film` is a row of JPEGs with their times (format at the top of the file); one thread reads one picture at a time from the disk, unpacks it (zune-jpeg), scales it over the page, lays the veil and what lies above over it (`paint::over`: the parts painted on black and on white give the transparency) and tells the home window (`FILM`), which only copies it to the screen. It stops while Interust is not in front or minimized, and ends when the home page is not seen.
- Made once by start.html (`make`, `gifFilm`): every picture goes over at once as `film<n>:<ms>:<base64>` into `film.part`, at the end `filmd=id|key|count|ms` (count 0: not possible). `film_piece` and `film_made` check order, JPEG start and total size (400 MB; the page lowers quality and size of long videos). A computer that is too slow plays the video slower and begins again. Two home pages at once: the later one wins, the other begins anew.
- `film_ready` / `web_home`: with a whole film for the present "q-fps" the home page is ours; without one it is a web page that makes it. `wall_made`: "q-fps", or "xq-fps" if it could not be made (then the engine plays it). 0 stands for 1080p and 30 fps. Moving WebP: always the engine.
- `visited`: if no website was opened since the engine began, it ends at once instead of after two minutes.
- `wallpaper.small`, `walls=` and MediaRecorder are gone (the normal version still has them).

## Version 0.19.2 (test): Customize in Rust, films without the web engine
His words: the logos on the home page are missing, and Customize "takes us to a different site, it loads".
- Logos: `Canvas::image` with round corners moved the picture twice when only a part of the window was painted (`fill_path` applies the transform to the shader too), so only a corner of it was seen. This hit every logo over a film, and any logo after hovering.
- Customize is a state of the home page (`editing` in native.rs: x buttons `Rm`, dragging `drag` -> `home_move`, `WallSet`, `WallDel`). It ends with Done, Esc, another tab, or when the home page is left. `form.rs`: the box for a site; it answers `home_set`. `pics::square` makes the icon from the user's picture, `pics::new_wallpaper` the still wallpaper (turned as the camera says, no larger than the screen).
- `maker.rs`: `interust --make-film ...`, a process of its own below normal priority, makes the film: videos by Media Foundation (NV12, else RGB32), GIF by `gif`, WebP by `image-webp`; JPEG by `jpeg-encoder`. Its memory goes back at the end and a bad file or codec cannot take the browser along; 30 seconds without a word and it is ended.
- main.rs: `choose_wallpaper` -> `take_wallpaper` -> `make_film` -> `on_film`. The old wallpaper stays until the new one is complete. `check_film` starts one at the start of Interust and after a change of quality; until then the film from before plays on. `source.*` and `film.part` are only there meanwhile.
- `wall_made`: "q-fps" made; "xq-fps" Windows could not read it, so the home page is a web page that tries (start.html, as in 0.19.1); "zq-fps" that did not work either, so the engine plays it as it is. If it cannot be played at all the page says `wallbad` and it is taken away.
- Turned videos (held upright with a phone) go to the web engine.

## Version 0.19.3 (test): memory after going back to the home page
He showed 84 MB on the home page after a search and Back.
- Cause: `go_active("back")` kept the page behind the home page for Forward, without an end, so the engine never ended.
- Now `Tab::left`/`fwd`: the page is muted and waits `WAIT` (6 s) for Forward, then `rest` closes it; Forward later opens the address again. The last page waits another `WAIT` as `helper` (it was two minutes), then the engine ends.
- `wvext::session_cookies`/`give_cookies`: cookies that end with the engine are kept in memory (`kept`, never on the disk, never from incognito) and given to the next engine before its first website, which is why that page is made without an address (`later`).
- `engine_over` -> `tidy` -> `give_back`: empties the heaps of our own process once after the engine has ended.

## Version 0.20.0 (test): step 1 of the big screens in Rust
The order agreed with him: 1. History, Bookmarks, Memory, Statistics; 2. Downloads and Add links; 3. Settings and the first setup; 4. Extensions. He gets a test version after each step.
- `screens.rs`: one child window in the place of the page (`show`), for all screens. `build` makes a list of parts (`El`: place, kind, what it does) from `data`; scrolling, keyboard, mouse, menus and painting are shared. A new screen needs its name in `knows`, a branch in `build`, and its data from main.rs (`push_lists`, `push_parts`).
- main.rs: `panel_ours()` is true for them. `toggle_panel` does not start the engine then, `panel_away` is false at once, `focus_page` gives them the keyboard, and `rest` ends a web page of the other screens that is still there.
- Shared with native.rs: `key` (shortcuts, Esc), `word_back`, `edit_menu`, `popup`, `at_edge`, `hint`.
- The dates are made in stats.rs (`last_days`, `when`, `long_date`), the clock as set in Windows (`system::clock`).
- Their web versions were taken out of ui.html.

## Version 0.21.0 (test): step 2, Downloads and Add links in Rust
- `src/links.rs`: the list of "Download many links" and what is read from pasted text (was `rb.G`, `readLinks` in ui.html), with unit tests. `src/screens.rs`: new kinds of parts (`Pri, Select, Chip, Edit, Card, CardBtn, Link`), actions (`Focus, Menu, Links`) and two text boxes (`edits`: 0 search, 1 pasted links).
- A download looks the same in the bar and in the list: `native::draw_card/card_text/card_buttons/card_ctx`.
- New numbers go through `Screen::patch`: only the cards that changed are painted; anything else that changes builds the list anew.
- `push_dl` sends the list only while Downloads is open. ui.html has neither page any more; `rb.types` stays for Settings.
- `system::downloads_dir()`: the folder without asking the engine. Starting a download still starts the engine for a moment (cookies, user agent). `need_engine` gives the kept session cookies to the helper page too, and they stay due for the first website.

## Version 0.22.0 (test): step 3, Settings and the first setup in Rust
- `src/settings.rs`: what is on both screens, line by line (`Page::row/late/under`, `Part` = what is at the right). `src/values.rs`: numbers of sliders and times of the day, with unit tests. Presets and languages are in settings.rs.
- `src/screens.rs`: new parts `Toggle, Slider, Dot, Preset, Color, Note`; actions `Once` ("Done" for 4 s), `Slide, Color, Skip`; six text boxes (`KEY, REGION, FROM, TO`), kept by `keep()` with Enter, when left, and when the screen closes. `vals` is what is saved, so that a new state never overwrites what is being typed.
- A slider that is held repaints only itself and is kept when let go. `Range::low`: the page cap is 0 or at least 512.
- `call("state")` keeps the settings only while one of the two is open, `call("update")` what is known about updates (`push_update`, also on opening).
- `was`: the theme before the setup; Skip brings it back. Esc leaves the setup, too.
- Menus: a `true`/`false` at the third place of an item gives it a tick or room for one (menu.rs `ticks`).
- ui.html is only Extensions now.

## Version 0.23.0 (test): step 4, Extensions in Rust; ui.html is gone
- `Screen::build_extensions`, part `Ext`, actions `Ask` (yes/no, No is ready) and `Store`, text box `STORE`.
- Taken out of main.rs: the web view of the screens (`open_ui`, `ui_js`, `UI_THERE`, `panel_bounds`...). Only websites, the engine's fallback for wallpapers (start.html) and `helper` are web views now, and none of them may send commands of the toolbar any more except the few words in bridge.rs.
- `settings.crx_off`/`crx_seen`: which store extensions are off, as WebView2 last said (`CrxState`), so that the list opens without the engine. Only the very first time it is asked. `crx_want`: what was just switched, shown until the engine says the same (at most 8 s).
- Switching starts the engine for a moment (`need_engine`), because only the profile knows. `set_enabled` answers whether the profile knows the extension; if not, `CrxMissing` adds the folder again.

## The GitHub page
- README.md and `.github/images`. `update-page.bat` sends only these two (publish.ps1 `-Page`) and sets the short text, link and topics; the workflow starts, sees no new version and stops.
- The pictures are of the real program with made-up sites and files.

## Version 0.24.0: the Rust version is the normal Interust
- The test project (`interust-rust`, 0.19 to 0.23, never published) became the normal one: name `interust`, data in `%APPDATA%\Interust` and `%LOCALAPPDATA%\Interust\WebView2`, window title, mutex and tray as before, so an update from 0.18.4 keeps everything. The 0.18.4 `wallpaper.small` is deleted; a moving wallpaper is made ready anew at the first start.
- WHATSNEW: the notes of the test versions are put together under 0.24.0, because the first paragraph is what people see.
- maker.rs `media`: mfplat.dll and mfreadwrite.dll are looked up when needed. The "N" editions of Windows do not have them, and with ordinary imports Interust would not start there at all. The web engine plays moving wallpapers on them.

## Version 0.25.0: a home page that can be arranged freely, and the default browser
His words: "can we make the homepage customizable to move the icons and writings to anywhere remove them and add them" and "set the browser in the default apps ... i open an http or any link ... to open the link in interust".
- `homelook.rs`: what is kept in `home-look.json` (`Look`: `hidden`, `at` = moved parts, `title`, `texts`) and `Place`: an anchor for each direction (-1 left/top, 0 middle, 1 right/bottom) and the distance in pixels at 100 %, so a layout fits every window and screen. A site that was taken out of the row has its `at` in `home.json`.
- `native_home.rs` (a part of native.rs): `arrange_home` puts everything in its place; items further down in the list lie above, `at()` looks from the end. What was moved away leaves its room, so nothing else jumps. In "Customize" everything has a key (`key_of`: `title`, `search`, `s:<n>`, `t:<id>`, `sites` = the whole row, `panel` = the bar) and is dragged with `take_hold`, `carry` (draws to lines of the others, repaints only strips) and `drop_it`. The search box (an EDIT control) is hidden meanwhile and only painted.
- Commands: `home_place`, `home_hide`, `home_show`, `home_words`, `home_reset`, `home_undo`, `home_done`, `home_edit` (from Settings, opens "Customize" anywhere). `home_before` keeps up to 15 steps for Undo, only while "Customize" is open.
- `form.rs` has two kinds now: a site, and a text (`open_words`; Enter saves, Shift+Enter is a new line).
- No search box on the page: what is typed goes to the address box (`WM_CHAR` in `part_proc`).
- `paint.rs`: `Canvas::above(r)` puts the text so far on the picture before something is painted over it. `film.rs` takes several parts that lie over the film, only where there is something (`over_areas`).
- start.html (only for wallpapers that Windows cannot read) shows the same layout but cannot change it. Its Customize says `edit`: `home_own` puts our own page in its place until Done.
- `opener.rs`: the default browser. `entries()` is what Windows has to know (below HKCU; the setup writes the same, a unit test compares them). Interust writes it itself only when "Make default" in Settings is pressed, so a test copy does not take over from an installed one. Windows lets only the user choose, so the button opens the Windows settings.
- A link comes as `interust.exe --open "<link>"`. All after `--open` is one link, so it cannot carry other orders. `clean()` lets through http, https and pages of this computer (htm, html, xht, xhtml, pdf, svg; not from the network). If Interust runs already, the link goes over with WM_COPYDATA to a hidden window (`InterustLinks`), is checked there again and opens as a new tab (`on_link`). At a first start for a link the setup page waits for the next time.
- Not tested here: the real Windows settings page and a real click on a link in another program under Windows. In Wine the registry entries, starting with a link, handing over (also five at once, from the tray, minimized) and the setup were tested.

## Version 0.26.0: bookmarks and history from other browsers (step 1; saved passwords are step 2)
- `import.rs`: `find()` looks for browsers and their profiles in the usual folders. `read()` copies the database to a folder of its own in TEMP (with `-wal` and `-journal`), reads it with `winsqlite3.dll` (a part of Windows, loaded only for this) and deletes the copy. Bookmarks of Chrome and its relatives are a JSON file; Firefox has all in `places.sqlite`. Only http and https come through.
- It runs in a thread (`import_go`) and ends in `UserEvent::Imported` (`imported`). Only what is new is added; the history is filled up to 4,500 pages at most, so nothing of ours is pushed out (5,000 are kept now). `self.import` holds what was added for "Undo" and is emptied when the screen is left (`tick`).
- Bookmarks have a `folder` ("School / Biology"). There is no way yet to make a new folder by hand, only to move bookmarks between those that exist.
- The search in History and Bookmarks is done by main.rs (`find`, `fold`), which sends at most 500 lines per list. With everything sent to the screen, long lists needed 50 MB more. For the same reason the right-click menu of a line is put together only when it is asked for (`Screen::ctx`).
- Saved passwords are not read on purpose: Chrome and Edge lock them to their own program, and only malware goes around that. Agreed plan for step 2: a small password manager (encrypted with DPAPI) and the import of the CSV file that the other browser exports. (Done in 0.27.0.)
- Tested in Wine with the real history file of a Chromium, a made-up Firefox file with everything still in `-wal`, 200,000 pages, locked and broken files. Not tested: real Chrome, Edge and Firefox under Windows, and the winsqlite3.dll of Windows itself (a build of the same SQLite stood in).

## Version 0.26.1: downloads that stood still
His report: Interust-Setup.exe (9.6 MB) from GitHub was complete in the folder, but the card stayed at "9.6 MB of 9.6 MB", or the bar stood still until Pause and Resume.
- Cause: WebView2 sometimes sends no more `BytesReceivedChanged` and `StateChanged`, and its state stays "in progress" although the file has its final name (WebView2Feedback #5857, #5638, #4435; open at Microsoft). `Pause` made us read the numbers again, that is why the bar moved.
- `dlwatch.rs` now owns the engine's download operations. A timer asks every 400 ms while one of them runs, and `Disk` looks at the file: it gets its real name only at the very end, so a file of that name and size means "done"; before that the size of the ".crdownload" file moves the bar when the engine is silent.
- When engine and helper both finish the same file, `unwanted` makes sure that only one stays.
- Tested in Wine with an imitation of such a silent download (`testop.rs`, only in my tests), also together with the real helper. The real bug cannot be made to happen here.

## Version 0.27.0: saved passwords (step 2), and tabs that slid under the plus
- `passwords.rs`: the store (`Vault`), the rule where a password may be offered (`fits`), reading and writing CSV. One file, `passwords.bin`, locked with DPAPI (CryptProtectData, this Windows user). In memory only addresses and user names; the file is opened for each password that is needed, and the text is wiped (`Secret`). A file that Windows does not open is never overwritten: it becomes `passwords.old`.
- `fits`: exactly the same scheme, host and port, or, only on https, the usual other names of one website (www., m., login. ...), never on services where everybody gets a name (`popups::shared`). An address saved with https is never offered on http.
- `page.js`, "passwords": tells only where the box is (`pwask`), what was typed (`pwtry`) and whether the box is gone (`pwok`). Only trusted events, only the top page (WebView2 gives messages of frames to another object), never in a sandboxed page. It never learns which passwords there are.
- `signin.rs`: the address comes from the engine (`Source` of the message). Before filling in, `webview.url()` is checked again, and the script itself begins with `location.origin===`. Nothing is saved from incognito tabs. `fillbox.rs`: the list below the box; it never takes the keyboard (WS_EX_NOACTIVATE), the page sends the arrow keys.
- `owner.rs`: Windows Hello (UserConsentVerifier) before a password is shown, copied or exported, good for two minutes; without PIN/finger/face only a question. Copied passwords are kept out of the clipboard history and removed after a minute.
- Not done: sign-in boxes in frames of other websites, adding a password by hand, suggesting strong passwords, passkeys.
- Tabs: `draw_bar` paints the strip first, then covers what is beyond `tabs_end()`, then the rest; `at()` gives clicks beyond it to the buttons.
- Tests: unit tests in `passwords.rs`; the page part with real Chromium on 17 kinds of sign-in pages; the rest with the stand-in engine under Wine. Not tested: Windows Hello, real WebView2.

## Version 0.27.1: more speed limits
- `values.rs`: `LIMITS`, `speed`, `speed_of` (understands MB, KB and Mbps), `limits` (one menu for Settings and for a single download). "Own speed" uses the small question of the menus (`limit_ask`, answer `limit_own`); a text that is no speed asks again.

## Version 0.27.3: the speed limit, done properly (0.27.2 was withdrawn)
- 0.27.2 held downloads of the web engine with quick Pause()/Resume(). On his computer files ended after 1 to 10 MB with "Done", or stood still. While nothing is read some servers hang up, and Chromium then calls a file without strong validators complete. Do not try that again. Network.emulateNetworkConditions is no way either: any change while a download runs sets it free (tried).
- Only the helper keeps a limit. With one set it now also takes files that the website sends in one piece (`capped`, `ONE_PIECE` in dlhelper.rs), and works even when "Fast downloads" is off (one connection).
- `Download::one`: such a file cannot be continued. Pause = `Cmd::Hold` (one byte per second, the connection stays); if it breaks, the download fails with a note and "Try again" begins anew (`dl_start`).
- The helper refused (one connection per user, one-time links): the engine goes on without a limit, the card says "limit not possible" (`free`), "Restart with limit" (`solo`) ends the engine's download and starts the helper alone.
- `dlwatch::cut_off`: finished with fewer bytes than announced is a failure, whatever the engine says.
- Tests: /tmp/hs (servers: ranges, none, hangs up after 5 s, one connection, forbidden) and w7.py.

## Version 0.27.4: a speed limit for downloads of the web engine (taken.rs)
- His websites refuse the helper always (probably by its TLS handshake), so 0.27.3 said "limit not possible" and "Restart with limit" failed.
- While `dl_limit_kb` > 0 every page has DevTools `Fetch.enable` for Document answers (`arm`). An answer that is a file (`Paused::file`: attachment or a kind no browser shows, size known, at least 256 KB) is taken with `Fetch.takeResponseBodyAsStream` and read with `IO.read` as fast as the limit allows (`next`/`piece`, a 15 ms timer). The connection never rests. Everything else gets `Fetch.continueRequest`.
- The stream dies when its request ends, so also when the page is left. First the helper gets its chance (offer as always); if it refuses, a hidden page of our own (`carriers`, `dl_alone`) asks for the same file with the same referrer; when it gets it (same size), the user's page is let go. If not (one-time link, one connection), the file stays with its page (`stays`). If that is left, the hidden page tries once more from the beginning.
- A tab that is closed while a file comes through it lives on hidden (`retire`).
- A page must be watched before it opens its first address: `make_webview` opens it with `Line::go` after `Fetch.enable` when there is a limit.
- Tests with a REAL Chromium: /tmp/st (srv.py: website for browsers only; relay.js: Chromium behind the test build; line.rs), w9.py, w10.py, w11.py. Any later change here must be tested this way, not with a stand-in.

## Version 0.28.0: suggestions in the address bar
- `guess.rs` (pure, with unit tests): `best(typed, pages, now)` ranks history, home page sites and bookmarks. Every word has to fit (beginning of the address > of a word in the host > of the title > in the middle, the last only from three letters on). Then visits, how fresh, bookmark/home page, front page. A website whose host begins with the one typed word gets a row of its own even if only its sub-pages were visited. At most three rows of one host first. Addresses with a user name in them never show. Nothing is kept: about 4 ms for 5,000 entries, optimized.
- `guesslist.rs`: the window below the box (same way as fillbox.rs, never takes the keyboard). `native.rs`: `typed` asks after each change of the text (`{"c":"guess"}`), main.rs `guess` answers with `native::guesses`; an answer counts only while exactly that text is still wanted (`Native::guess`), so a late one cannot open the list after Enter.
- On purpose: Enter alone always does what was typed; nothing is filled into the box by itself. No suggestions from a search engine, because that would send every letter to it.
- Row 0 is what was typed. If nothing else fits, there is no list. The cross and Shift+Delete send `guess_del` (all visits of that page).
- Test: /tmp/nt/q1.py.

## Interust for Android 0.1.0 (folder android/), a first test version
- He wants: low memory, about 70 % Rust, and to test on his Galaxy S24 Ultra. Order agreed: 1 basic browser (this one), 2 bookmarks, history, incognito, ad blocking, default browser, 3 downloads with the limit, passwords, 4 wallpaper, translator, updates.
- **Shared with Windows**: `src/shared.rs` (addresses, history, search engines), `src/guess.rs` (suggestions, with `rows`), `src/icons.rs` (icons and the reader of their paths). They must stay free of Windows and Android. `android/src/lib.rs` takes them in by `#[path]`.
- **Rust** (`android/src`): `app.rs` is the browser: tabs, bar, home page, menu, touch, rolling lists. `view()` paints and says at once what can be tapped. `pen.rs` writes the picture as a list of bytes in dp. `lib.rs`: `event` (JSON in, JSON out) and `draw`; a panic ends there.
- **Java** (`android/java`, instead of Kotlin: no Kotlin library in the app, and it can be compiled here): `Main` carries out the answers (WebViews, the EditText, keyboard, other apps), `Paper` paints the list and passes on the finger. It decides nothing. Events that come while an answer is carried out wait in `waiting`.
- Memory: no WebView before the first website; `AWAKE` = 3 pages stay in memory, the others sleep (saveState) and wake when looked at. Websites run in a process of Android's own whose memory no app may read, so the menu says "Interust itself".
- Only http and https are opened. Other addresses (mailto:, intent:) ask first; components, selectors and permissions of an intent: are taken away. Popups without a tap are refused.
- **Build**: `android/build.sh` with the SDK's own tools (aapt2, javac, d8, zipalign), no Gradle, no libraries. `.github/workflows/android.yml` runs it for the branch `android` and puts Interust.apk at the prerelease `android-test`. `publish-android.bat` (publish.ps1 -Android) sends the whole folder to that branch by force; `main`, and so the Windows version, is not touched. A prerelease is never "latest", so the Windows updater does not see it.
- **Signature**: `key.py` makes the key and the certificate out of INTERUST_KEY, each time the same bytes (RFC 6979), so later versions install over earlier ones and there is no second secret. Never change its text "Interust for Android, signature of the app, 1", its dates or its name.
- targetSdk 34 on purpose: from 35 on Android draws the window under the status bar and the keyboard has to be handled by hand.
- Tests: `cargo test` in android/. In /tmp/and: `local.sh` (a whole APK with Ubuntu's android-sdk-platform-23, aapt2, dx), `fake/` + `try.sh` (the real Java and Rust on a small stand-in for Android, with pictures). NOT tested: a real Android, the .so made with the NDK, the GitHub build.
- Known gaps: no downloads, no Google sign-in (Google refuses WebView), no location, camera or microphone, no TalkBack.

## Interust for Android 0.2.0
- He said of 0.1.0: "meh, nothing impressing", and wants **everything the Windows version has, except extensions**.
- **There now**: ad, tracker and popup blocking, bookmarks with folders, history, incognito, default browser, downloads (pause, go on, limit), own sites with logos, wallpaper (picture), settings, light and dark, six colours, find on page, desktop site, size of the text, tabs as cards with pictures, swiping a tab away, swiping the address bar to change tabs, sheets and small animations.
- **Still missing compared with Windows** (his wish, in this order): moving wallpaper, bringing data over from the PC (or a backup file), tab groups, volume boost, YouTube quality cap, script/fingerprint/cookie shields, sorting downloads into folders, several parts at once, downloading at night, memory settings, blob: downloads.
- **New shared files**: `src/blocklist.rs` with `assets/ad-domains.txt` (HaGeZi Multi LIGHT, GPL-3.0; to renew: take the comments out, `LC_ALL=C sort -u`), `src/siteicon.rs`; `popups.rs`, `lists.rs` and `values.rs` are used by Android as they are. Windows does not use blocklist.rs yet: it needs WebResourceRequested there, which costs time for each request; measure first.
- **Blocking**: `Page.shouldInterceptRequest` asks `Core.stops` from Android's own threads (lock `BLOCK` in lib.rs, apart from `APP`; about 2 microseconds). YouTube and Google are left alone, `src/phone.js` skips YouTube's ads instead.
- **Popups**: a new window gets a WebView that nobody sees (`hidden` on both sides) until its first address is known (`leads`), then popups.rs decides. Empty after 2.5 s: it is shown.
- **Incognito** is `Secret`, an activity in a process of its own (`:secret`) with its own WebView folder (`setDataDirectorySuffix`), which is deleted at the start and at the end; then the process ends. It reads bookmarks and settings and writes nothing.
- **Downloads**: `Fetch` (one thread each, HttpURLConnection, MediaStore with is_pending), `Fetch.Pace` for the limit of all together, `Keep` is the foreground service. The list is in app.rs. A paused thread may still hang in a read, so it checks `stop` before each write; a new one may be on the same file already.
- **Pictures**: `Shelf` (pictures of tabs in memory, at most 12; logos in files/logos; wall.jpg). pen.rs names them (`tab:5`, `logo:github.com`, `wall:3`).
- Tests: `/tmp/and/try.sh Try|Hidden|Load` (Load needs `/tmp/and/srv/s.py`). Texts are found by what Paper draws.

## Interust for Android 0.3.0
- He said of 0.2.0: ad blocker, downloads, incognito and settings are good. He wanted passwords, and **cancelling a download**.
- **Cancel**: X beside pause, `Act::DownCancel` -> `trash` -> `Fetch.cancel`. A thread still at work gets `discard` and deletes its own file at the end, since Rust may not know the file yet.
- **Passwords**: `android/src/keys.rs` is what `signin.rs` is on Windows. `src/passwords.rs` (vault, CSV) is shared; Android gives it `LOCK` (lib.rs -> `Core.shut/open` -> `Safe.java`): a key in AndroidKeyStore locks a new second key each time, that one locks the file (AES-GCM). File: files/passwords.bin. If it does not open, it is tried again, and never overwritten without a copy (.old).
- **In the page**: `keys::script()` cuts the password part out of `assets/page.js` and changes three places for phones (the unit test `the_part_of_the_page_fits` fails if page.js no longer fits). It speaks through `window.prompt('interust:pw', ...)`, caught in `onJsPrompt`. Main frame only, and the address is what WebView reports. A password is given only after a tap, with the address checked in Rust, in Java (`at`) and in the page.
- **Showing and copying** needs the phone's lock (request 4, two minutes of grace, gone when leaving). FLAG_SECURE while one is shown; it is taken off only after coming back, because Android takes its picture for the list of apps while we go. Clipboard: marked sensitive, emptied after a minute.
- Incognito can fill in, but keeps nothing and has no list. "Delete all browsing data" leaves passwords.
- Tests: `/tmp/and/try.sh Pass`; page part in Chromium: `INTERUST_JS=/tmp/vt/phone-pw.js cargo test`, then `node /tmp/vt/pwphone.js`. Not tested: a real phone's key store and fingerprint.

## Interust for Android 0.4.0
- He said of 0.3.0: "it fully works". Asked for updates that **come down from the top with Update or Later**, and the translator. Next in the plan he agreed to: backup file from the PC (needs Windows 0.29.0), moving wallpaper; then tab groups, volume boost, YouTube quality, several parts at once, sorting downloads, privacy settings.
- **Every new version**: number in `android/Cargo.toml` (and Cargo.lock) and in the first line of `android/WHATSNEW.txt` with what is new below. publish.ps1, a unit test and `android/news.py` all refuse if they differ. The first note is shown in the banner.
- **Updates**: `android/src/news.rs` (when to look, banner, Later = 24 hours, kept in update.json), `Renew.java` (loads, SHA-256, same package and same signature as the running app, higher number, then PackageInstaller; Android asks the user). GitHub puts `android.json` beside Interust.apk at the release android-test. The address is built in by the workflow (INTERUST_REPO); a copy built elsewhere asks nobody. 0.3.0 and older do not know about it.
- **Translator**: `android/src/tongue.rs`; the part in the page is cut out of page.js like the passwords. `src/translate.rs` is now shared and pure; asking Microsoft on Windows is in `src/translate_ms.rs`, on Android in `Main.tongue`. A page can forge messages, so: the offer is painted by Interust with fixed words, the user's key is used only for a website where Translate was tapped (or Always), at most 300,000 letters each time, and text goes into a new tab only right after a tap. The key is locked like the passwords (translator.bin).
- Tests: `try.sh Newer` with `INTERUST_REPO=http://127.0.0.1:8955/upd`, `/tmp/vt/trphone.js`. Not tested: Android's real installer, Google's and Microsoft's real servers from the phone.

## Interust for Windows 0.29.0
- He wanted the update message of the phone on the PC, too. `src/banner.rs`: a layered popup window that comes down from the toolbar (`native::news`, `native::moved`), with up to three lines of what is new, Later and Update. It replaces the small text beside the address box. It follows the window, is hidden in full screen, minimised and in the tray (it looks every 400 ms while it is there), and does not exist without a new version.
- Update = `restart` (the setup is downloaded already). Later = installed when Interust closes; somebody who never closes it is asked again after 20 hours.
- 0.28.0 and older still show the small text for the update to 0.29.0; the banner is seen first with the version after it.
- The Dwm calls for round corners only work since Windows 11; on Windows 10 it has square corners and an edge of its own. Not tested here: real Windows 11 look, over a real WebView2 page (the suggestions list, the same kind of window, works there).
- Not in it yet: "Make a backup" for the phone.
- Tests: v1.py, v2.py.
- The first build of Android 0.4.0 failed at GitHub: the tests run there with INTERUST_REPO set. Before sending a zip, run the steps of android.yml with the same env (`INTERUST_REPO=Muhammqd/interust cargo test --locked`).

## Interust for Android 0.5.0 and the project page
- He dropped the transfer from the PC and the moving wallpaper ("forget about these two") and asked for a choice of layouts like Safari's on the iPhone, and for Android on the GitHub page.
- **Layouts** (`Set::Layout`, 0 Classic = as before, 1 Compact, 2 Bottom, 3 Top): `App::edges()` says how much room the bars take above and below a website, `App::low()` how high strips and notes have to lie, `look.rs bar()` paints them. On its side a phone has one bar only. While the keyboard is there (`kb` in "size", from the window insets) the lower bars are away. Find on page is always at the top.
- **Releases**: android.yml deletes the release android-test and makes it new each time, so it is at the top of the list, no longer a "prerelease", and never "latest" (Windows takes its updates from latest; publish.yml says --latest). The address stays the same: app, README and older versions use it. It also adds a link to the release page of the newest Windows version.
- **README** has both downloads. publish-android.bat now also renews the project page on "main" (Update-Page in publish.ps1), like update-page.bat.
- Tests: `try.sh Bars`; the release steps with a pretend `gh` in /tmp/ps/g.

## Interust for Android 0.5.1
- What he found in 0.5.0 on his phone (a Samsung with Android's three buttons): updating worked, but the banner came only after "Look for a new version", because it looked at most every 6 hours. Now: each time it is opened, after 15 minutes while it is in use (coming back, a page loaded), and up to 4 times more if there is no internet yet. "Later" is still 24 hours.
- He wants a search bar **on the home page, too, in every layout** (as on the PC, where the address box is always there). The one in the middle stays.
- Compact = round button, bar with the number of tabs in it, round button (`glass`), on a ground in the colour of Android's own bar. The bars take their room from the website and never lie on it, because many websites have buttons at their lower edge.
- With Compact and Bottom the address is typed at the lower edge (`types_low`), the suggestions lie right above it.
- `rims()`: the colours behind the clock and Android's buttons change with what lies beside them.
- `Shelf.seen`: logos that are nearly black (GitHub) get a light ground.

## Interust for Android 0.5.2
- On his phone Google Play Protect stopped the update to 0.5.1: "Harmful app blocked". Cause, as others found by testing (Gr33ndev/OpenAmpere pull 611 and more): an app from outside the Play Store with REQUEST_INSTALL_PACKAGES (or UPDATE_PACKAGES_WITHOUT_USER_ACTION) is blocked. **Never ask for these again**; the unit test `the_app_may_not_install_apps` watches it. PackageInstaller, the receiver and the own download of updates are gone.
- Update now: `Main.elsewhere` gives the link to another browser (Chrome, Samsung Internet, ...), which downloads it; the user taps Open there. Back in Interust it says how to finish. Downloaded .apk files are opened from the phone's app for files, not by Interust.
- android.json still has size and sha256, because 0.4.0 to 0.5.1 need them.
- If it is still blocked: appeal at https://support.google.com/googleplay/android-developer/contact/protectappeals (he has to send it himself). In 2027 Google wants every developer to register: free for up to 50 devices, otherwise 25 dollars and an ID.

## Interust for Android 0.6.0
- He chose from a list: faster downloads, the privacy settings of the PC version, tab groups. (Not wanted: volume boost, YouTube quality limit, sorted downloads.) He also asked for a YouTube downloader by link; that was declined (against YouTube's rules, breaks often, would put the app at risk), and a download from a link to a normal file is there instead: + in Downloads, `Act::LinkSave`, act `peek`, event `nofile`.
- **Downloads in parts** (Fetch.java): the first connection is the same as always. If the file is over 5 MB, the server says it can send ranges, and there is no limit below 4 MB/s, up to 3 helpers join; each takes half of the largest missing piece (`Gap`), at least 2 MB. All writing goes under the lock `gaps`. A helper that is refused, or gets another ETag or size, ends all helpers of this download; the first connection takes over what is left. What is missing is kept as `todo` in downloads.json ([[from, to], ...]; empty: just all from `got` on).
- **Privacy**: `cookies` 1 is what Android did before (none of other websites). `src/guard.js` + the fingerprint part of page.js run in every frame before the page's own scripts, through `Early.java`: it speaks to the web engine like Google's androidx.webkit does (addDocumentStartJavaScript), but without that library. A web engine without it gets the script at the start of the page, only in the main frame. Exempt: Google, YouTube, Cloudflare's and hCaptcha's checks, and websites where blocking is off (also for frames inside them).
- "Forget cookies when closed": `onCreate` without a saved state means that the user closed it (`fresh`). Then the cookies go first and pages open after `washed` (or after 3 seconds). CookieManager is not touched before there is a page, because it starts the web engine.
- **Tab groups** (groups.rs): `App.tabs` always lies in the order in which it is shown: first those without a group (`arrange`, after each event). tabs.json got `groups` and `of`; older files can still be read.
- Tests: 70 unit tests; Load (server with ranges, refusals, cuts, another file), Six (all of this on the stand-in), and guard.js in a real Chromium. Not tested here: a real phone.

## Interust for Android 0.6.1
- He did not want Chrome in the update ("Why would i need chrome??"; its download had also stopped with "failed"). Update now loads Interust.apk with Interust's own downloads (`news_load`), as "Interust <version>.apk" in the Downloads folder, with the progress in the banner; then the size and SHA-256 from android.json are checked (`Main.check`); then the banner offers Install.
- Install opens the phone's Downloads folder (`Main.install`: VIEW_DOWNLOADS, else Samsung's My Files) and the user taps the file. The installer cannot be opened by Interust: Android refuses that to apps that do not ask for REQUEST_INSTALL_PACKAGES, and with that right Play Protect blocks Interust (see 0.5.2).
- Downloaded but not installed: found again at the next start. Installed: the first start of the new version deletes the file.
- Android 8 and 9: other apps cannot see the folder of Interust, so there the link still goes to another browser (`elsewhere`).

## Interust for Android 0.6.2
- His phone showed 177 MB on the home page. That number is the PSS of Interust's own process (`Debug.MemoryInfo`), websites not included. The web engine runs partly in there; Google's documentation says its caches and libraries stay until the process ends, also after `destroy()`. Not measured here (no real Android): how much each part takes. For that the line in the menu can be tapped now (`Sheet::Memory`), it shows the parts as Android counts them.
- `calms`/`rest`: a minute after the home page is in front all pages sleep (5 minutes in another app: all but the one in front). `Main.idle` waits as long as music plays. Then `lean`: the engine gets a memory warning (Application.onTrimMemory), gc, `Core.purge` (mallopt).
- In the background with the home page in front and no download: `Main.exit` ends the process. The back lists of sleeping tabs go to files/asleep and are read once at the next start (only if Android restores the window). tabs.json has `home` now: the page behind the home page is kept.
- Pages are not opened while Interust is in the background (`away`), and hidden ones may be taken by Android first (setRendererPriorityPolicy).
- Drawing: screens come up without a layer of the size of the screen; `pen.pale` needs a box.
- A tab that was opened only for a download goes back to the home page.
- Test: Lean (run it a second time with AGAIN=1: the new start).

## Interust for Android 0.6.3
- Holding (tabs, groups, bookmarks, downloads, icons of the home page) did not work on his phone: `Main.touch` started the timer anew with each movement, and a real finger always moves a little. Now it runs from the moment the finger comes down until Rust says that it went away (`hold` in the answer to each touch).
- The stand-in had hidden it: `Try.hold` held the finger perfectly still, and its clock did not add up short waits. Both are corrected; with the old timer Six fails now.
- The tab screen has a button for groups at the top, for the tab that is in front.

## Interust for Android 0.6.4
- He wanted to drag tabs into groups. A tab that is held is carried (`Drag`, groups.rs): `aim` says what lies under it (a group, a place beside a tab, a tab for a new group, the strip at the lower edge: out), `drop_tab` does it, `drag_rolls` rolls the list at its edges. Held and let go without moving: the menu of the tab, as before.

## Interust for Android 0.7.0
- **Memory of drawing.** His phone right after the start: 101 MB, 81 of them "Drawing" (summary.graphics). Measured with Skia itself (`INTERUST_DRAW=dir cargo test screens_to_measure` writes the display lists; painted with skia-python on EGL, all GL allocations counted): what we paint needs about 5 MB. The rest are the buffers of an accelerated window and the driver. So the window has no hardware acceleration (manifest: `hardwareAccelerated="false"`) until a page opens.
- `Main.swap/rebuild`: Android reads FLAG_HARDWARE_ACCELERATED only in WindowManager.addView (AOSP: ViewRootImpl.enableHardwareAcceleration). `recreate()` does NOT help: it keeps the window (preserveWindow). So the decor view is taken out and added again, with a plain cover window in front for a moment. If a page is the first thing to show, the flag is set before the window exists. If adding fails: `recreate()`. Pages that wait for it are in `opens`.
- Back without the chip: `rest()` a minute after the home page is in front, `lean {soft}`. HWUI destroys its context 10 seconds after the last accelerated window (AOSP: CacheManager, contextTimeout). While a website is open the chip is needed; that memory stays.
- Without the chip the soft light of the home page is slow (about 14 ms of 23 here), so while something moves Paper uses a picture of it (`moves`, op 6).
- NOT measured on a real phone yet: how much it is now, and whether the change of the window can be seen. If it flickers: the times in `swap` (34, 300) and `rebuild` (90).
- **Folder**: ACTION_OPEN_DOCUMENT_TREE, `set.dir`; Fetch creates "name.part" there and renames it at the end. Updates always go to Downloads.
- **Download later** (night.rs, Night.java): How::Later, hours in `set.night`. JobScheduler without a network condition (that would need another permission); three at once; Android ends a job after some minutes: `nightstop`, a minute later again. Event "boot" makes the App without a window, `Main.bare` does the acts then. A restart of the phone forgets the job until Interust is opened.
- **Own colours** (tint.rs, `Theme::own`): three colours like on Windows, theme 3. Text that could not be read is replaced.
- **Files a page makes itself** (file.js, take.js, `Main.made/inside/piece`, `Fetch.begin/put/end`): blob: and data:. file.js always runs before the page (not on YouTube): it remembers the files and their names, since pages throw them away after the tap. They come through window.prompt in pieces, with a word that belongs to one file.
- Tests: 81 unit tests; More, Dark (no window), blob.js in a real Chromium.

## Interust for Windows 0.29.1
- Signing in to Reddit with Google ended in a white page (accounts.google.com/gsi/transform). Every window that a page asked for was refused in the engine, and its address opened in a tab of its own. Such a page has no `window.opener`, so it could neither give its result back nor close itself.
- Now the tab takes the place of the window (`wvext::Ask`, NewWindowRequested with a deferral, `SetNewWindow`). WebView2 demands: the same environment object and profile as the page that asks, never navigated before, handlers and settings first. So `make_webview(.., ask)` makes the page without an address, joins it near the end, and the engine opens the address when the Ask is dropped. If joining fails, the address is opened as before.
- `vendor/wry` is wry 0.47.2 with two changes marked "(Interust)": `with_environment` (newer wry has it, too), and `window.close()` no longer destroys the container window.
- popups.rs decides as before. Listed ads are refused at once (`popups::never`), without a deferral. A window of unknown origin waits 250 ms; then the page gets none and there are 250 ms more, because the page may stand still while its window is pending.
- `window.close()`: `page_over` closes the tab only if a page opened it, and goes back to that page. `Tab.tied`: the two pages need each other, so neither is put to sleep (at most 30 minutes after the last use).
- Not in it: windows that are opened empty (about:blank) and get their address later are still refused, as before. "Open" in the note about a blocked popup opens it without the connection.
- Tests: g1.py (stand-in engine), gsi.js (the steps of Google's sign-in in a real Chromium with page.js, and the old way for comparison). NOT tested: a real WebView2 and a real Google account.

## Interust for Android 0.7.1
- "When I press on any link I don't get my browser as an option": since Android 12 a tapped link goes straight to the default browser, without a list. The manifest was right already; what was missing was an easy way to become the default (the setting only opened Android's list of default apps).
- `usual.rs`: a banner on the home page asks once more or less ("Not now": again after 14 days, twice at most; never in incognito, never together with the banner of a new version). Yes, and the setting: `Main.usual()` asks Android for the role BROWSER (by reflection, since the android.jar here is old). Android answers at once after two times no, so an answer within 600 ms leads to the list of default apps. Android 8 and 9: always the list.
- `tellUsual()` says at every resume who opens links now; the settings show it.
- Share (ACTION_SEND, text/plain): `App::shared` opens the first link in the text or searches for it. A VIEW filter with a kind (text/html, ...) is new, too.
- Tests: Usual.java (stand-in phone), unit tests. NOT tested: the real question of Android, a real Samsung phone.

## Interust for Android 0.8.0
The user's phone showed 1 h 8 min of processor time in 1 h 3 min with the screen on. That number counts all of the app, the websites with it. What could be found here, without a real phone:
- Videos: the web engine says yes to AV1 and VP9 even if the phone has no part that plays them; then the processor computes every picture. `Video.java` asks Android which kinds have such a part, `video.js` (in the early script) answers no for the others. Known after the first page, kept in slow.json.
- Pages behind another one go to sleep after 15 minutes (`aside`), all pages stand still 20 s after Interust is left (`halt`, pauseTimers), both not while something plays. `halted` is static: the web engine keeps that for the whole program.
- `Paper.look()` paints only if the list of Rust differs from the last one. Whoever changes a picture under the same name calls `paper.invalidate()` itself.
- Pictures of tabs come from the screen (PixelCopy) instead of painting the page anew; only if nothing lies over it (`motion.plain`).
- "Save battery": 60 pictures a second on websites. The memory list shows the processor time of the main program (not that of the websites): ask for it if the battery is still a topic.
Movement: `motion.rs`. `App::event` takes a `scene` before and a `stage` after; what goes is painted from `motion.last` for a moment. Everything comes to rest (the tests check that after odd events, too). New commands of the pen: 13 grow (not without the graphics chip), 14 faint (no layer). Phones without animations (ANIMATOR_DURATION_SCALE 0) get none.
The window gets the graphics chip already for lists (`chip`), behind a cover that shows the same picture and fades; a minute on the home page gives it back.
Tests: Move.java, /tmp/vt/video.js, unit tests. NOT tested: a real phone, how much battery it saves.
