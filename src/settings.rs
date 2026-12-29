//! What is on the Settings screen and on the first-start setup. screens.rs shows them, and sends every
//! change to the browser as `{"c": "set", "k": .., "v": ..}`, which keeps and applies it.

use serde_json::{json, Value};

use crate::native::{red, Theme};
use crate::paint::{self, hex, style, Rgb, R};
use crate::screens::{Act, Build, El, FROM, K, KEY, REGION, TO};
use crate::sorting;
use crate::values::{self, Range, Say};

/// Name, background, text and accent.
pub const PRESETS: [(&str, &str, &str, &str); 7] = [
    ("Chrome Grey", "#202124", "#e8eaed", "#8ab4f8"),
    ("Midnight", "#0f1222", "#e6e9ff", "#7c5cff"),
    ("Ocean", "#0e1a24", "#e0f0ff", "#38bdf8"),
    ("Forest", "#14201a", "#e3f0e7", "#5fd18a"),
    ("Sunset", "#231a1a", "#f5e6e0", "#ff8a5b"),
    ("Rose", "#241520", "#f7e4ee", "#ff6fa8"),
    ("Light", "#f6f7f9", "#1f2328", "#1a73e8"),
];
pub const LANGS: [(&str, &str); 16] = [
    ("en", "English"), ("ar", "Arabic"), ("ckb", "Kurdish (Sorani)"), ("ku", "Kurdish (Kurmanji)"), ("fa", "Persian"), ("tr", "Turkish"), ("fr", "French"), ("es", "Spanish"),
    ("de", "German"), ("ru", "Russian"), ("hi", "Hindi"), ("pt", "Portuguese"), ("it", "Italian"), ("ja", "Japanese"), ("ko", "Korean"), ("zh-CN", "Chinese"),
];

pub fn set(k: &str, v: Value) -> Act {
    Act::Send(json!({"c": "set", "k": k, "v": v}))
}
fn theme(p: &(&str, &str, &str, &str)) -> Value {
    json!({"bg": p.1, "text": p.2, "accent": p.3})
}
fn same(p: &(&str, &str, &str, &str), t: &Value) -> bool {
    t["bg"] == p.1 && t["text"] == p.2 && t["accent"] == p.3
}
fn rgb(v: &Value) -> Rgb {
    v.as_str().and_then(hex).unwrap_or_default()
}

/// A word that is longer than the line (the name of a folder) may be broken anywhere.
fn breakable(t: &str, st: paint::Style, w: f32) -> String {
    t.split_inclusive(' ')
        .map(|x| if x.len() > 30 && paint::width(x, paint::Style { wrap: false, ..st }) > w { x.chars().flat_map(|c| [c, '\u{200b}']).collect() } else { x.to_string() })
        .collect()
}

/// Something at the right of a line: what it is, what it does, how wide and high it is.
struct Part(K, Act, f32, f32, String);

/// Everything the lines need.
struct Page<'a> {
    b: &'a mut Build,
    t: &'a Theme,
    /// the settings
    v: &'a Value,
    /// what was just pressed and says "Done" now
    done: &'a Option<Value>,
}
impl Page<'_> {
    fn k(&self, v: f32) -> f32 {
        (v * self.b.s).round()
    }
    fn on(&self, key: &str) -> bool {
        self.v[key] == true
    }
    fn num(&self, key: &str) -> i64 {
        self.v[key].as_i64().unwrap_or(0)
    }
    fn str(&self, key: &str) -> &str {
        self.v[key].as_str().unwrap_or("")
    }

    fn toggle(&self, key: &str) -> Part {
        let on = self.on(key);
        Part(K::Toggle(on), set(key, json!(!on)), self.k(42.0), self.k(24.0), String::new())
    }
    fn button(&self, label: &str, act: Act) -> Part {
        let w = (paint::width(label, style(13.0 * self.b.s)) + 30.0 * self.b.s).round();
        Part(K::Btn(label.into(), act != Act::None), act, w, self.k(34.0), String::new())
    }
    fn main(&self, label: &str, act: Act) -> Part {
        let mut p = self.button(label, act);
        p.2 += self.k(6.0);
        if let K::Btn(t, on) = p.0 {
            p.0 = K::Pri(t, on);
        }
        p
    }
    /// A button that says "Done" for a while after it was pressed.
    fn once(&self, label: &str, cmd: Value) -> Part {
        let w = self.button(label, Act::Close).2;
        let mut p = if *self.done == Some(cmd.clone()) { self.button("Done", Act::None) } else { self.button(label, Act::Once(cmd)) };
        p.2 = w;
        p
    }
    /// One of several; `off`: it cannot be chosen just now.
    fn select(&self, key: &'static str, l: &[(Value, &str)], off: bool) -> Part {
        let now = &self.v[key];
        let label = l.iter().find(|o| o.0 == *now).map_or_else(|| now.to_string().trim_matches('"').to_string(), |o| o.1.into());
        let st = style(13.0 * self.b.s);
        let w = l.iter().map(|o| paint::width(o.1, st)).fold(paint::width(&label, st), f32::max) + self.k(50.0);
        let menu = l.iter().map(|o| json!([o.1, {"c": "set", "k": key, "v": o.0}, o.0 == *now])).collect();
        Part(K::Select(label, !off), if off { Act::None } else { Act::Menu(menu) }, w.ceil(), self.k(34.0), String::new())
    }
    fn numbers(&self, key: &'static str, l: &[(i64, &str)], off: bool) -> Part {
        self.select(key, &l.iter().map(|(v, t)| (json!(v), *t)).collect::<Vec<_>>(), off)
    }
    /// The speed limit for all downloads.
    fn limit(&self) -> Part {
        let now = self.num("dl_limit_kb").max(0) as u64;
        let menu = values::limits(now, json!({"c": "limit_ask"}), |kb| json!({"c": "set", "k": "dl_limit_kb", "v": kb}));
        let (label, w) = (values::speed(now), paint::width("7.55 MB/s", style(13.0 * self.b.s)) + self.k(50.0));
        Part(K::Select(label, true), Act::Menu(menu), w.ceil(), self.k(34.0), String::new())
    }
    fn slider(&self, g: Range) -> Part {
        Part(K::Slider(g, self.num(g.key)), Act::Slide(g), self.k(340.0), self.k(28.0), String::new())
    }
    fn text(&self, id: usize, hint: &str, w: f32) -> Part {
        Part(K::Edit(id, hint.into()), Act::Focus(id), self.k(w), self.k(34.0), String::new())
    }
    fn colors(&self) -> Vec<Part> {
        let small = style(12.0 * self.b.s);
        let mut v = Vec::new();
        for (label, key) in [("Background", "bg"), ("Text", "text"), ("Accent", "accent")] {
            // (a little further from the colour before it than from its own)
            let more = if v.is_empty() { 1.0 } else { self.k(9.0) };
            v.push(Part(K::Text(label.into(), small.right(), self.t.muted), Act::None, paint::width(label, small).ceil() + more, self.k(28.0), String::new()));
            v.push(Part(K::Color(rgb(&self.v["theme"][key])), Act::Color(key), self.k(34.0), self.k(24.0), format!("{label}: {}", self.v["theme"][key].as_str().unwrap_or(""))));
        }
        v
    }

    fn sec(&mut self, name: &str) {
        self.b.y += self.k(28.0);
        let (s, t) = (self.b.s, self.t.acc);
        let h = self.k(17.0);
        self.b.put(R::new(self.b.x, self.b.y, self.b.w, h), K::Text(name.to_uppercase(), style(12.0 * s).bold().space(0.8 * s), t), Act::None);
        self.b.y += h;
    }
    fn row(&mut self, label: &str, what: &str, parts: Vec<Part>) {
        self.line(label, what, false, 0.0, parts);
    }
    /// The same, for what the web engine only takes at its start.
    fn late(&mut self, label: &str, what: &str, parts: Vec<Part>) {
        self.line(label, what, true, 0.0, parts);
    }
    fn under(&mut self, label: &str, what: &str, parts: Vec<Part>) {
        self.line(label, what, false, 22.0, parts);
    }
    fn line(&mut self, label: &str, what: &str, late: bool, indent: f32, parts: Vec<Part>) {
        let s = self.b.s;
        let (x0, w0) = (self.b.x + self.k(indent), self.b.w - self.k(indent));
        self.b.put(R::new(self.b.x, self.b.y, self.b.w, s.max(1.0).round()), K::Line, Act::None);
        self.b.y += self.k(14.0);
        let gap = self.k(8.0);
        let pw = parts.iter().map(|p| p.2).sum::<f32>() + gap * parts.len().saturating_sub(1) as f32;
        let beside = w0 - pw - if parts.is_empty() { 0.0 } else { self.k(20.0) };
        // in a narrow window what is at the right comes below
        let below = !parts.is_empty() && beside < self.k(200.0) && pw > self.k(60.0);
        let room = if below { w0 } else { beside.max(self.k(80.0)) };

        let (head, tag, small) = (style(14.0 * s).semi(), style(11.0 * s).semi(), style(12.0 * s).wrap());
        let top = self.b.v.len();
        let y0 = self.b.y;
        let lw = paint::width(label, head).ceil();
        let lh = if lw > room { paint::measure(label, head.wrap(), room).1.ceil() } else { self.k(19.0) };
        self.b.put(R::new(x0, y0, room.min(lw + 1.0), lh), K::Text(label.into(), if lw > room { head.wrap() } else { head }, self.t.text), Act::None);
        let mut y = y0 + lh;
        if late {
            let tw = paint::width("needs restart", tag).ceil() + 1.0;
            let r = if lw + self.k(7.0) + tw <= room {
                R::new(x0 + lw + self.k(7.0), y0 + self.k(1.0), tw, self.k(19.0))
            } else {
                y += self.k(16.0);
                R::new(x0, y - self.k(16.0), tw.min(room), self.k(16.0))
            };
            self.b.put(r, K::Text("needs restart".into(), tag, red(self.t)), Act::None);
        }
        if !what.is_empty() {
            let w = room.min(self.k(460.0));
            let what = &breakable(what, small, w);
            let h = paint::measure(what, small, w).1.ceil();
            self.b.put(R::new(x0, y + self.k(2.0), w, h), K::Text(what.into(), small, self.t.muted), Act::None);
            y += self.k(2.0) + h;
        }
        let th = y - y0;
        let ph = parts.iter().map(|p| p.3).fold(0.0f32, f32::max);
        if below {
            // from the left, and in the next line when there is no more room
            let (mut px, mut py, mut end) = (x0, y + self.k(10.0), 0.0f32);
            for Part(what, act, w, h, tip) in parts {
                let w = w.min(w0);
                if px > x0 && px + w > x0 + w0 {
                    (px, py) = (x0, py + ph + gap);
                }
                self.put(R::new(px, py + ((ph - h) / 2.0).round(), w, h), what, act, tip);
                px += w + gap;
                end = py + ph;
            }
            self.b.y = end + self.k(14.0);
            return;
        }
        let high = th.max(ph);
        let d = ((high - th) / 2.0).round();
        for e in &mut self.b.v[top..] {
            e.r.y += d;
        }
        let mut px = x0 + w0 - pw;
        for Part(what, act, w, h, tip) in parts {
            self.put(R::new(px.round(), y0 + ((high - h) / 2.0).round(), w, h), what, act, tip);
            px += w + gap;
        }
        self.b.y = y0 + high + self.k(14.0);
    }
    fn put(&mut self, r: R, k: K, act: Act, tip: String) {
        self.b.v.push(El { r, k, act, mid: Value::Null, ctx: Vec::new(), tip });
    }
    fn folder(&self, kind: &str) -> Vec<Part> {
        let own = if kind.is_empty() { !self.str("dl_dir").is_empty() } else { self.v["dl_dirs"][kind].as_str().is_some_and(|d| !d.is_empty()) };
        let cmd = |c: &str| Act::Send(if kind.is_empty() { json!({"c": c}) } else { json!({"c": c, "kind": kind}) });
        let mut v = Vec::new();
        if own {
            v.push(self.button("Use default", cmd("dl_dir_reset")));
        }
        v.push(self.button("Change\u{2026}", cmd("dl_dir_pick")));
        v
    }
}

/// `v`: the settings; `restart`: some of them wait for one; `up`: what is known about updates.
pub fn settings(b: &mut Build, t: &Theme, v: &Value, restart: bool, default: Option<bool>, up: &Value, done: &Option<Value>) {
    let mut p = Page { b, t, v, done };
    p.b.text("Settings", style(22.0).semi(), t.text, 0.0);
    if restart {
        p.b.y += p.k(14.0);
        let (b_, words) = (p.main("Restart now", Act::Send(json!({"c": "restart"}))), "Some changes need a restart to take effect.");
        let st = style(13.0 * p.b.s).wrap();
        let tw = (p.b.w - p.k(32.0) - b_.2 - p.k(14.0)).max(p.k(60.0));
        let h = (paint::measure(words, st, tw).1.ceil()).max(b_.3) + p.k(24.0);
        let r = R::new(p.b.x, p.b.y, p.b.w, h);
        p.put(r, K::Note, Act::None, String::new());
        p.put(R::new(r.x + p.k(16.0), r.y, tw, h), K::Text(words.into(), st, t.text), Act::None, String::new());
        p.put(R::new(r.right() - p.k(16.0) - b_.2, r.y + ((h - b_.3) / 2.0).round(), b_.2, b_.3), b_.0, b_.1, String::new());
        p.b.y += h;
    }

    p.sec("General");
    p.row("Search engine", "Used by the address bar and the new tab page", vec![p.numbers("engine", &[(0, "DuckDuckGo"), (1, "Google"), (2, "Bing"), (3, "Brave Search")], false)]);
    p.row("Suggestions while you type", "Shows pages from your history, your bookmarks and the home page below the address bar. They come from this computer; what you type is sent to nobody until you press Enter", vec![p.toggle("suggest")]);
    let what = match default {
        Some(true) => "Interust is your default browser: links in other programs open here",
        Some(false) => "Links in other programs open in another browser. The button opens the Windows settings, where you choose Interust",
        None => "For links in other programs. The button opens the Windows settings, where you choose Interust",
    };
    p.row("Default browser", what, vec![p.button(if default == Some(true) { "Windows settings" } else { "Make default\u{2026}" }, Act::Send(json!({"c": "default"})))]);
    let what = match p.num("on_close") {
        2 => "The tabs stay open, and downloads go on. It uses less memory there, but not none. Click its icon next to the clock to open it, or right-click to quit. The tabs also come back after you turn the computer off",
        1 => "Uses no memory while it is closed. The tab in front loads at the start, the others when you click them. Incognito tabs do not come back",
        _ => "All tabs are closed. The other choices keep them",
    };
    p.row("When you close the window", what, vec![p.numbers("on_close", &[(0, "Close Interust"), (1, "Close, and open the same tabs next time"), (2, "Keep running next to the clock")], false)]);
    p.row("Import from another browser", "Copies the bookmarks and the history of Chrome, Edge, Brave, Opera, Firefox and others on this computer", vec![p.button("Import\u{2026}", Act::Send(json!({"c": "panel", "name": "import"})))]);
    p.row("Clear browsing data", "Cookies, cache and site data from normal tabs", vec![p.once("Clear browsing data", json!({"c": "clear_data"}))]);
    p.row("First-start setup", "The welcome page where you choose a theme", vec![p.button("Open", Act::Send(json!({"c": "panel", "name": "setup"})))]);

    p.sec("Appearance");
    let d = p.k(30.0);
    let dots = PRESETS.iter().enumerate().map(|(i, x)| Part(K::Dot(i, same(x, &v["theme"])), set("theme", theme(x)), d, d, x.0.into())).collect();
    p.row("Theme presets", "Pick a ready-made colour scheme", dots);
    p.row("Custom colours", "Everything else is derived from these three", p.colors());
    p.row("Home page", "Move, remove and add icons and texts. On the home page, the Customize button and the right mouse button do the same", vec![p.button("Customize", Act::Send(json!({"c": "home_edit"})))]);
    let wall = p.on("wallpaper");
    let mut l = Vec::new();
    if wall {
        l.push(p.button("Remove", Act::Send(json!({"c": "wallpaper"}))));
    }
    let mut c = p.button(if wall { "Change\u{2026}" } else { "Choose\u{2026}" }, Act::Send(json!({"c": "wall_choose"})));
    c.4 = "Opens the home page, where you choose it".into();
    l.push(c);
    p.row("Wallpaper", "Your own picture, or a moving one (MP4, WebM or GIF), behind the home page. Pictures are made smaller to fit your screen", l);
    if wall {
        let (moves, made) = (p.str("wall_move").to_string(), p.str("wall_made").to_string());
        if !moves.is_empty() {
            p.row("Play the moving wallpaper", "It stops when Interust is minimized or another program is in front. Off: a still picture", vec![p.toggle("wall_play")]);
        }
        let now = format!("{}-{}", p.num("wall_q"), p.num("wall_fps"));
        let what = if moves.is_empty() {
            "Only for moving wallpapers. Yours is a still picture, which needs very little memory"
        } else if made == format!("x{now}") || made == format!("z{now}") {
            "Windows cannot read yours, so the web engine plays it, which needs more memory. An MP4 (H.264) works best"
        } else if made == now {
            "Lower needs less memory. 720p is a good choice. In use now"
        } else {
            "Lower needs less memory. 720p is a good choice. Being made ready. The home page shows how far it is"
        };
        let off = moves.is_empty() || moves == "image/webp";
        p.row("Wallpaper quality", what, vec![p.numbers("wall_q", &[(0, "Automatic (1080p)"), (1440, "1440p"), (720, "720p"), (480, "480p")], off)]);
        p.row("Wallpaper frames per second", "Fewer is easier on the graphics card and the battery, more is smoother", vec![p.numbers("wall_fps", &[(0, "Automatic (30 fps)"), (60, "60 fps"), (24, "24 fps"), (15, "15 fps")], off)]);
        p.row("Soften the wallpaper", "Lays the background colour of the theme over it, so that the text is easier to read", vec![p.slider(Range { key: "wall_dim", min: 0, max: 90, step: 5, low: 0, say: Say::Percent })]);
    }

    p.sec("Performance");
    let l = [("lean", "Lean (about 500 MB)"), ("balanced", "Balanced"), ("performance", "Performance")].map(|(n, t)| p.button(t, Act::Send(json!({"c": "profile", "name": n}))));
    p.row("Quick profile", "Lean uses the least memory: a 500 MB limit, a 768 MB page cap, 720p video and low memory mode. It needs a restart", l.into());
    p.row("YouTube quality cap", "Lower quality uses much less memory, CPU and GPU", vec![p.numbers("video_quality", &[(0, "Auto"), (1080, "1080p"), (720, "720p"), (480, "480p"), (360, "360p")], false)]);
    p.row("Memory limit", "The browser tries to stay under this. Over it, it frees memory, sleeps idle tabs and lowers video quality", vec![p.slider(Range { key: "ram_limit_mb", min: 0, max: 4000, step: 50, low: 0, say: Say::Mb("Off") })]);
    p.row("Automatic memory cleanup", "Frees page memory after you move between pages or videos (fixes YouTube memory creep)", vec![p.toggle("auto_cleanup")]);
    p.row("Sleep idle tabs", "Unloads background tabs you have not used for a while. Do not use if you listen to music in a background tab", vec![p.slider(Range { key: "discard_minutes", min: 0, max: 120, step: 5, low: 0, say: Say::Minutes })]);
    p.row("CPU limit", "Caps how much of your processor the web engine may use. Lower values can make video stutter", vec![p.slider(Range { key: "cpu_limit", min: 10, max: 100, step: 5, low: 0, say: Say::Percent })]);
    p.late("Page memory cap", "Maximum JavaScript memory per page (512 MB minimum, YouTube needs at least that). Lower uses less RAM but heavy sites may reload", vec![p.slider(Range { key: "heap_mb", min: 0, max: 2048, step: 64, low: 512, say: Say::Mb("Default") })]);
    p.row("Hard limit", "If a page stays over the memory limit after everything else, reload it (YouTube resumes where you were)", vec![p.toggle("hard_limit")]);
    p.late("GPU acceleration", "Smoother video and scrolling. Turn off only if you see glitches", vec![p.toggle("gpu")]);
    if p.on("gpu") {
        p.late("Safer graphics", "Keeps videos out of a separate screen layer that can make the screen flicker or go black on some computers, mostly laptops with two graphics chips or G-Sync", vec![p.toggle("calm_gpu")]);
    }
    p.late("Low memory mode", "Fewer helper processes and no page cache for the Back button", vec![p.toggle("low_memory")]);
    p.row("Free memory now", "Runs a cleanup immediately", vec![p.once("Free memory now", json!({"c": "cleanup_now"}))]);

    p.sec("Shields");
    p.late("Shields", "Master switch. You can also turn shields off for one site with the shield button in the address bar", vec![p.toggle("shields")]);
    p.late("Block ads", "Hides ads and blocks known ad servers. Also skips YouTube video ads", vec![p.toggle("block_ads")]);
    p.late("Block trackers", "Blocks known analytics and tracking servers", vec![p.toggle("block_trackers")]);
    p.row("Block scripts", "Third-party only is milder. All scripts breaks most modern sites. Applies to new tabs", vec![p.numbers("block_scripts", &[(0, "Off"), (1, "Third-party only"), (2, "All scripts")], false)]);
    p.row("Block fingerprinting", "Adds noise to canvas, audio and graphics data and hides hardware details. Applies to new tabs", vec![p.toggle("block_fingerprint")]);
    p.late("Cookies", "Third-party blocking stops cross-site tracking cookies. Applies to new tabs", vec![p.numbers("cookies", &[(0, "Allow all"), (1, "Block third-party"), (2, "Block all")], false)]);
    p.row("Clear cookies when closing", "Wipes cookies and site data the next time the browser starts", vec![p.toggle("clear_cookies_on_exit")]);
    p.late("Warn about dangerous websites and downloads", "Microsoft SmartScreen, the same as in Edge. To check them, Microsoft gets addresses you visit and details of files you download", vec![p.toggle("safe_sites")]);
    p.row("Block popups and redirects to ads", "Stops ads that open when you click something on a website. A short note at the top lets you open what was blocked", vec![p.toggle("block_popups")]);
    for site in v["popup_sites"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        p.under(site, "Popups are allowed on this site", vec![p.button("Remove", Act::Send(json!({"c": "popup_forget", "site": site})))]);
    }

    p.sec("Passwords");
    p.row("Save and fill in passwords", "Asks after you sign in to a website, and offers the saved ones when you click the box for signing in. Not saved from incognito tabs", vec![p.toggle("pw_on")]);
    p.row("Saved passwords", "See, search, copy, delete, import and export them. Windows keeps the file locked for your Windows account", vec![p.button("Open", Act::Send(json!({"c": "panel", "name": "passwords"})))]);

    p.sec("Downloads");
    let dir = p.str("dl_dir").to_string();
    p.row("Download folder", &format!("New downloads are saved in {}", if dir.is_empty() { "your Downloads folder" } else { &dir }), p.folder(""));
    p.row("Sort into folders", "Puts videos, music, pictures, documents, programs and compressed files in a folder of their own", vec![p.toggle("dl_sort")]);
    if p.on("dl_sort") {
        for (kind, _) in sorting::TYPES {
            let what = v["dl_dirs"][kind].as_str().filter(|d| !d.is_empty()).map_or_else(|| format!("In the \u{201c}{kind}\u{201d} folder inside the download folder"), String::from);
            p.under(kind, &what, p.folder(kind));
        }
    }
    p.row("Fast downloads", "Fetches files over 5 MB in several parts at once, tries again after a lost connection and can go on after a restart. Not used in incognito tabs", vec![p.toggle("dl_fast")]);
    p.row("Downloads at the same time", "The others wait for their turn. Only fast downloads are counted", vec![p.numbers("dl_max", &[(1, "1"), (2, "2"), (3, "3"), (4, "4 (normal)"), (8, "8"), (0, "Any number")], false)]);
    let mut l = Vec::new();
    if p.on("dl_sched") {
        let to = style(13.0 * p.b.s);
        l.push(p.text(FROM, "01:00", 74.0));
        l.push(Part(K::Text("to".into(), to, t.text), Act::None, paint::width("to", to) + 2.0, p.k(34.0), String::new()));
        l.push(p.text(TO, "07:00", 74.0));
    }
    l.push(p.toggle("dl_sched"));
    p.row("Hours for \u{201c}Download later\u{201d}", "Right-click a download, or use the link list, to save it for later. Interust must be open; it keeps the computer awake while something is waiting", l);
    p.row("Parts at once", "More can be faster, but some websites refuse it", vec![p.numbers("dl_conns", &[(2, "2"), (4, "4"), (8, "8 (normal)"), (16, "16")], false)]);
    p.row("Speed limit", "For all downloads together. Right-click one download to limit only that one. 1\u{a0}MB/s is 8\u{a0}Mbps of your internet speed", vec![p.limit()]);

    p.sec("Translation");
    p.row("Page translation", "Detects pages in another language and offers to translate them. Pages open through Google Translate, so Google sees them. The toolbar button works even when this is off. Select text first to translate only that text.", vec![p.numbers("translate", &[(0, "Off"), (1, "Ask me"), (2, "Translate automatically")], false)]);
    p.row("Translate into", "", vec![p.select("translate_to", &LANGS.map(|(v, t)| (json!(v), t)), false)]);
    p.row("Microsoft Translator key (optional)", "Translates inside the page, without Google. Page text is sent to Microsoft. The key is saved on this computer.", vec![p.text(KEY, "Key", 240.0)]);
    p.row("Microsoft Translator region", "For example westeurope. Leave empty for a Global resource.", vec![p.text(REGION, "Region", 240.0)]);

    p.sec("Updates");
    let (u, me) = (&up["u"], &up["me"]);
    let now = me["now"].as_str().unwrap_or(env!("CARGO_PKG_VERSION"));
    if me["can"] != true {
        p.row(&format!("Interust {now}"), "This copy was not installed with the setup from the download page, so it does not update itself", Vec::new());
    } else {
        let (s, new, notes) = (u["s"].as_str().unwrap_or(""), u["v"].as_str().unwrap_or(""), u["n"].as_str().unwrap_or(""));
        let what = match s {
            "checking" => "Looking for a new version\u{2026}".to_string(),
            "latest" => "This is the newest version".into(),
            "loading" => format!("Downloading version {new}, {}%", u["pct"]),
            "ready" => format!("Version {new} is ready. It is installed when you restart or close Interust"),
            "failed" if !notes.is_empty() => notes.into(),
            _ => "New versions come from GitHub".into(),
        };
        let c = match s {
            "ready" => p.main("Restart now", Act::Send(json!({"c": "restart"}))),
            "checking" | "loading" => p.button("Check now", Act::None),
            _ => p.button("Check now", Act::Send(json!({"c": "update_check"}))),
        };
        p.row(&format!("Interust {now}"), &what, vec![c]);
        p.row("Update automatically", "Looks for a new version once a day and downloads it in the background", vec![p.toggle("auto_update")]);
        let (of, news) = if s == "ready" { (new, notes) } else { (now, me["news"].as_str().unwrap_or("")) };
        if !news.trim().is_empty() {
            let news = news.trim().lines().map(|l| l.strip_prefix("- ").unwrap_or(l)).collect::<Vec<_>>().join("\n");
            p.row(&format!("What\u{2019}s new in {of}"), &news, Vec::new());
        }
    }
    p.b.text(&format!("Interust {now} \u{b7} Chromium engine (WebView2) \u{b7} fast downloads by Mister Download Manager\u{2019}s engine (GPL-3.0)"), style(13.0), t.muted, 0.0);
}

/// Bookmarks and history from another browser. `v`: which there are, and how far it is.
pub fn import(b: &mut Build, t: &Theme, v: &Value) {
    let mut p = Page { b, t, v, done: &None };
    p.b.text("Import from another browser", style(22.0).semi(), t.text, 6.0);
    p.b.text("Copies bookmarks and history into Interust. Nothing is changed in the other browser, and nothing is sent over the internet.", style(13.0), t.muted, 0.0);
    let (said, err, busy) = (p.str("said").to_string(), p.str("err").to_string(), v["busy"].as_u64());
    if !(said.is_empty() && err.is_empty()) {
        p.b.y += p.k(16.0);
        let st = style(14.0).semi();
        if err.is_empty() {
            p.b.text(&said, st, t.acc, 0.0);
        } else {
            p.b.text(&err, st, red(t), 0.0);
        }
        if v["undo"] == true {
            p.b.y += p.k(10.0);
            p.b.flow(vec![(K::Btn("Show bookmarks".into(), true), Act::Send(json!({"c": "panel", "name": "bookmarks"}))), (K::Btn("Undo".into(), true), Act::Send(json!({"c": "import_undo"})))], 34.0);
        }
    }
    p.sec("What to copy");
    for (i, name, what) in [(0, "Bookmarks", "With their folders. What you already have is not added twice"), (1, "History", "The newest pages, up to 4,500")] {
        let on = v["no"][i] != true;
        let part = Part(K::Toggle(on), if busy.is_some() { Act::None } else { Act::Send(json!({"c": "import_set", "i": i})) }, p.k(42.0), p.k(24.0), String::new());
        p.row(name, what, vec![part]);
    }
    p.sec("From");
    let none = v["no"] == json!([true, true]);
    let found = v["found"].as_array().cloned().unwrap_or_default();
    for (i, f) in found.iter().enumerate() {
        let now = busy == Some(i as u64);
        let label = if now { "Importing\u{2026}" } else { "Import" };
        let act = if busy.is_some() || none { Act::None } else { Act::Send(json!({"c": "import_go", "i": i})) };
        p.row(f[0].as_str().unwrap_or(""), f[1].as_str().unwrap_or(""), vec![p.main(label, act)]);
    }
    if found.is_empty() {
        p.b.y += p.k(12.0);
        p.b.text("No other browser was found on this computer.", style(14.0), t.text, 0.0);
    }
    p.sec("Passwords");
    p.row("From a file", "The other browser keeps its passwords locked for all other programs, but it can write them into a file for you. Export them there, then choose the file here", vec![p.main("Choose file\u{2026}", if busy.is_some() { Act::None } else { Act::Send(json!({"c": "pw_import"})) })]);
    how(&mut p);
}
/// How to get the file from the other browsers.
fn how(p: &mut Page) {
    let l = [
        ("Chrome", "Type chrome://password-manager/settings into its address bar, then choose Export passwords"),
        ("Edge", "Settings, Passwords and autofill, Microsoft Password Manager, then Export passwords"),
        ("Brave, Opera", "Settings, search for \u{201c}password\u{201d}, open the password manager, then Export passwords"),
        ("Firefox", "Type about:logins into its address bar, press the three dots, then Export passwords"),
    ];
    p.b.y += p.k(4.0);
    let (s, first) = (p.b.s, p.k(110.0));
    for (who, what) in l {
        let st = style(12.0 * s).wrap();
        let w = (p.b.w - first).min(p.k(640.0)).max(p.k(60.0));
        let h = paint::measure(what, st, w).1.ceil();
        p.b.put(R::new(p.b.x, p.b.y, first, h), K::Text(who.into(), style(12.0 * s).semi().wrap(), p.t.text), Act::None);
        p.b.put(R::new(p.b.x + first, p.b.y, w, h), K::Text(what.into(), st, p.t.muted), Act::None);
        p.b.y += h + p.k(8.0);
    }
}

/// The saved passwords.
pub fn passwords(b: &mut Build, t: &Theme, v: &Value) {
    let mut p = Page { b, t, v, done: &None };
    p.b.text("Passwords", style(22.0).semi(), t.text, 6.0);
    p.b.text("Kept only on this computer, in a file that Windows locks for your Windows account. To see or copy one, Windows asks whether it is you.", style(13.0), t.muted, 0.0);
    let (said, err, any) = (p.str("said").to_string(), p.str("err").to_string(), p.num("any"));
    let st = style(13.0).semi();
    if !err.is_empty() {
        p.b.y += p.k(14.0);
        p.b.text(&err, st, red(t), 0.0);
    } else if !said.is_empty() {
        p.b.y += p.k(14.0);
        p.b.text(&said, st, t.acc, 0.0);
    }
    if p.on("locked") {
        p.b.y += p.k(14.0);
        p.b.text("Windows does not open the saved passwords. This happens when the file comes from another computer or account, or when somebody else has set a new Windows password for you. The next one you save begins a new file; the old one stays beside it as passwords.old.", st, red(t), 0.0);
    }
    p.b.y += p.k(16.0);
    let send = |v: Value| Act::Send(v);
    let l = vec![
        (K::Pri("Import from a file\u{2026}".into(), true), send(json!({"c": "pw_import"}))),
        (K::Btn("Export\u{2026}".into(), any > 0), send(json!({"c": "pw_export"}))),
        (K::Btn("Delete all".into(), any > 0), Act::Ask(format!("Delete all {any} saved passwords? This cannot be undone."), json!({"c": "pw_del_all"}))),
    ];
    p.b.flow(l, 36.0);
    p.b.y += p.k(10.0);
    let r = R::new(p.b.x, p.b.y, p.k(420.0).min(p.b.w), p.k(36.0));
    p.b.put(r, K::Edit(0, "Search passwords".into()), Act::Focus(0));
    p.b.y += p.k(36.0 + 12.0);
    let l = v["list"].as_array().cloned().unwrap_or_default();
    for x in &l {
        let (site, name, user) = (x["site"].as_str().unwrap_or(""), x["name"].as_str().unwrap_or(""), x["user"].as_str().unwrap_or(""));
        let cmd = |c: &str| json!({"c": c, "site": site, "user": user});
        let shown = x["shown"].as_str();
        let r = R::new(p.b.x, p.b.y, p.b.w, p.k(56.0));
        let mut end = r.right() - p.k(8.0) - p.k(25.0);
        let cross = R::new(end, r.y + p.k(15.0), p.k(25.0), p.k(25.0));
        end -= p.k(8.0);
        let mut buttons = Vec::new();
        for (label, c) in [("Copy", "pw_copy"), if shown.is_some() { ("Hide", "pw_hide") } else { ("Show", "pw_show") }] {
            let w = (paint::width(label, style(12.0 * p.b.s)) + 22.0 * p.b.s).ceil();
            end -= w;
            buttons.push((R::new(end, r.y + p.k(13.0), w, p.k(30.0)), label, c));
            end -= p.k(4.0);
        }
        let who = if user.is_empty() { "(no user name)" } else { user };
        let what = shown.map_or_else(|| who.to_string(), |s| format!("{who}    Password:  {s}"));
        let ctx = vec![json!(["Open website", {"c": "open_tab", "url": site}]), json!(["Copy password", cmd("pw_copy")])];
        p.b.v.push(El { r, tip: shown.map(|_| what.clone()).unwrap_or_default(), k: K::Ext(name.into(), what, end - p.k(10.0)), act: Act::None, mid: Value::Null, ctx });
        for (r, label, c) in buttons.into_iter().rev() {
            p.b.put(r, K::CardBtn(label.into()), send(cmd(c)));
        }
        p.b.put(cross, K::X, Act::Ask(format!("Delete the saved password of {who} for {name}?"), cmd("pw_del")));
        p.b.put(R::new(r.x, r.bottom(), r.w, p.b.s.max(1.0).round()), K::Line, Act::None);
        p.b.y += r.h + p.b.s.max(1.0).round();
    }
    let say = if any == 0 { "No passwords yet. Sign in to a website and Interust asks whether to save it, or import a file from another browser." } else if l.is_empty() { "Nothing found." } else if p.on("more") { "There are more. Search to find the others." } else { "" };
    if !say.is_empty() {
        p.b.y += p.k(18.0);
        p.b.text(say, style(13.0), t.muted, 0.0);
    }
    if any == 0 {
        p.sec("From another browser");
        p.b.y += p.k(8.0);
        how(&mut p);
    }
    let never: Vec<&str> = v["never"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !never.is_empty() {
        p.sec("Never saved");
        for x in never {
            p.row(x.strip_prefix("https://").unwrap_or(x), "Interust does not ask on this website", vec![p.button("Ask again", Act::Send(json!({"c": "pw_ask_again", "site": x})))]);
        }
    }
}

/// The welcome page. `hh`: how high the window is, for the middle of it.
pub fn setup(b: &mut Build, t: &Theme, v: &Value, all: f32, hh: f32) {
    let s = b.s;
    let k = |v: f32| (v * s).round();
    b.w = (all - k(48.0)).min(k(680.0)).max(k(120.0));
    b.x = ((all - b.w) / 2.0).round();
    b.y = 0.0;
    b.text("Welcome to Interust", style(26.0).semi(), t.text, 8.0);
    b.text("Choose how the browser looks. You can change it later in Settings.", style(14.0), t.muted, 26.0);
    // as many beside each other as fit
    let gap = k(12.0);
    let n = (((b.w + gap) / (k(140.0) + gap)).floor() as usize).max(1);
    let (w, h) = (((b.w - gap * (n - 1) as f32) / n as f32).floor(), k(108.0));
    for (i, x) in PRESETS.iter().enumerate() {
        let r = R::new(b.x + (i % n) as f32 * (w + gap), b.y + (i / n) as f32 * (h + gap), w, h);
        b.put(r, K::Preset(i, same(x, &v["theme"])), set("theme", theme(x)));
    }
    b.y += PRESETS.len().div_ceil(n) as f32 * (h + gap) - gap + k(24.0);
    let p = Page { b, t, v, done: &None };
    let (own, small) = ("Your own colours", style(12.0 * s));
    let mut l = vec![Part(K::Text(own.into(), small, t.muted), Act::None, paint::width(own, small).ceil() + k(8.0), k(28.0), String::new())];
    l.extend(p.colors());
    let mut x = b.x;
    for Part(what, act, w, h, tip) in l {
        if x > b.x && x + w > b.x + b.w {
            (x, b.y) = (b.x, b.y + k(34.0));
        }
        b.v.push(El { r: R::new(x, b.y + ((k(28.0) - h) / 2.0).round(), w, h), k: what, act, mid: Value::Null, ctx: Vec::new(), tip });
        x += w + k(8.0);
    }
    b.y += k(28.0);
    b.y += k(28.0);
    b.flow(vec![(K::Pri("Start browsing".into(), true), Act::Send(json!({"c": "setup_done"}))), (K::Btn("Import from another browser\u{2026}".into(), true), Act::Send(json!({"c": "setup_import"}))), (K::Btn("Skip".into(), true), Act::Skip)], 38.0);
    let down = ((hh - b.y) / 2.0).max(k(24.0)).round();
    for e in &mut b.v {
        e.r.y += down;
    }
    b.y += down;
}
