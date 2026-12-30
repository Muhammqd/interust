use super::*;

struct T(App, PathBuf);
impl T {
    fn new(name: &str) -> T {
        let d = std::env::temp_dir().join(format!("interust-android-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let mut t = T(App::new(d.clone(), false), d);
        t.e(json!({"c": "start", "logos": ["youtube.com", "wikipedia.org", "github.com", "reddit.com"]}));
        t.e(json!({"c": "size", "w": 384.0, "h": 780.0}));
        t
    }
    /// Closed and opened again.
    fn again(mut self) -> T {
        self.e(json!({"c": "pause"}));
        let mut t = T(App::new(self.1.clone(), false), self.1.clone());
        t.e(json!({"c": "size", "w": 384.0, "h": 780.0}));
        std::mem::forget(self); // its files are still needed
        t
    }
    fn e(&mut self, v: Value) -> Value {
        let r = self.0.event(&v);
        self.0.draw();
        r
    }
    fn at(&self, a: &Act) -> R {
        self.0.view().1.into_iter().rev().find(|h| h.1 == *a).unwrap_or_else(|| panic!("{a:?} is not there")).0
    }
    fn tap(&mut self, a: Act) -> Value {
        let r = self.at(&a);
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        assert_eq!(self.0.view().1.into_iter().rev().find(|h| h.0.has(x, y)).unwrap().1, a, "something lies over it");
        let mut ms = 9e9; // (what comes up is up)
        while self.e(json!({"c": "frame", "t": ms}))["frame"] == true {
            ms += 16.0;
        }
        assert_eq!(self.e(json!({"c": "touch", "k": "down", "x": x, "y": y, "t": 0}))["take"], true);
        self.e(json!({"c": "touch", "k": "up", "x": x, "y": y, "t": 50}))
    }
    fn acts(v: &Value) -> Vec<String> {
        v["acts"].as_array().unwrap().iter().filter(|a| !["snap", "later", "logo", "mem"].contains(&a["a"].as_str().unwrap())).map(|a| format!("{} {}", a["a"].as_str().unwrap(), a["url"].as_str().unwrap_or(&a["id"].to_string()))).collect()
    }
    /// What Android would say while a page opens.
    fn page(&mut self, url: &str, title: &str) {
        let id = self.0.tab().id;
        self.e(json!({"c": "url", "id": id, "url": url, "back": false, "fwd": false}));
        self.e(json!({"c": "done", "id": id}));
        self.e(json!({"c": "title", "id": id, "t": title}));
    }
}
impl Drop for T {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.1);
    }
}

#[test]
fn search_and_go() {
    let mut t = T::new("go");
    let r = t.tap(Act::Address);
    assert!(r["edit"]["r"][2].as_f64().unwrap() > 200.0 && r["web"] == 0 && T::acts(&r) == ["type null"]);
    let r = t.e(json!({"c": "go", "t": "two words"}));
    assert_eq!(T::acts(&r), ["open https://duckduckgo.com/?q=two+words"]);
    assert_eq!((r["web"].as_u64(), r["top"].as_f64()), (Some(1), Some(56.0)));
    t.tap(Act::Address);
    let r = t.e(json!({"c": "go", "t": "example.com"}));
    assert_eq!(T::acts(&r), ["load https://example.com"]);
    // nothing but websites
    for (a, b) in [("file:///etc/passwd", "file"), ("javascript://%0aalert(1)", "javascript"), ("chrome-extension://x", "chrome-extension"), ("content://x", "content"), ("intent://x", "intent")] {
        t.tap(Act::Address);
        let a = T::acts(&t.e(json!({"c": "go", "t": a})));
        assert!(a[0].starts_with("load https://duckduckgo.com/?q=") && a[0].contains(b), "{a:?}");
    }
    t.tap(Act::Address);
    assert!(T::acts(&t.e(json!({"c": "go", "t": "  "}))).is_empty());
}

#[test]
fn suggestions() {
    let mut t = T::new("guess");
    t.tap(Act::Site(0));
    t.page("https://www.youtube.com/watch?v=1", "A song");
    t.tap(Act::Address);
    t.e(json!({"c": "typed", "t": "you"}));
    assert!(t.0.rows.len() >= 3 && t.0.rows[1]["go"] == "https://www.youtube.com/");
    let r = t.tap(Act::Row(1));
    assert_eq!(T::acts(&r), ["load https://www.youtube.com/"]);
    t.tap(Act::Address);
    t.e(json!({"c": "typed", "t": "you"}));
    assert_eq!(T::acts(&t.tap(Act::Empty)), ["type null"]);
    assert!(t.0.rows.is_empty());
    // a late letter opens nothing
    t.e(json!({"c": "back"}));
    t.e(json!({"c": "typed", "t": "x"}));
    assert_eq!((t.0.over.clone(), t.0.rows.len()), (Over::None, 0));
}

#[test]
fn tabs_sleep_and_wake() {
    let mut t = T::new("sleep");
    let mut asleep = Vec::new();
    for i in 0..6 {
        if i > 0 {
            t.tap(Act::Tabs);
            t.tap(Act::New);
        }
        t.tap(Act::Address);
        let r = t.e(json!({"c": "go", "t": format!("site{i}.org")}));
        t.page(&format!("https://site{i}.org/"), "S");
        asleep.extend(T::acts(&r).into_iter().filter(|a| a.starts_with("sleep")));
    }
    assert_eq!(asleep, ["sleep 1", "sleep 2", "sleep 3"]);
    t.tap(Act::Tabs);
    let r = t.tap(Act::Tab(1));
    assert_eq!(T::acts(&r), ["open https://site0.org/", "sleep 4"]);
    assert_eq!(T::acts(&t.e(json!({"c": "trim"}))), ["sleep 5", "sleep 6"]);
    // closing
    t.tap(Act::Tabs);
    assert_eq!(T::acts(&t.tap(Act::Shut(2))), ["close 2"]);
    assert_eq!(T::acts(&t.tap(Act::Shut(1))), ["close 1", "open https://site2.org/"]);
    for id in [3, 4, 5, 6] {
        t.tap(Act::Shut(id));
    }
    assert!(t.0.over == Over::Tabs || t.0.over == Over::None && t.0.tabs.len() == 1 && t.0.tab().home);
}

#[test]
fn going_back() {
    let mut t = T::new("back");
    t.tap(Act::Site(1));
    t.page("https://www.wikipedia.org/", "W");
    t.e(json!({"c": "url", "id": 1, "url": "https://en.wikipedia.org/", "back": true, "fwd": false}));
    assert_eq!(T::acts(&t.e(json!({"c": "back"}))), ["back 1"]);
    t.e(json!({"c": "url", "id": 1, "url": "https://www.wikipedia.org/", "back": false, "fwd": true}));
    // the home page lies in front of the page
    let r = t.tap(Act::Home);
    assert!(r["web"] == 0 && T::acts(&r).is_empty());
    assert_eq!(t.e(json!({"c": "back"}))["web"], 1);
    // a link in a new tab, and back from there
    t.e(json!({"c": "link", "url": "https://a.org/"}));
    let r = t.tap(Act::LinkTab);
    assert_eq!((T::acts(&r), r["web"].as_u64()), (vec!["open https://a.org/".into()], Some(2)));
    let r = t.e(json!({"c": "back"}));
    assert_eq!((T::acts(&r), r["web"].as_u64()), (vec!["close 2".into()], Some(1)));
    // over at last
    assert_eq!(T::acts(&t.e(json!({"c": "back"}))), ["close 1"]);
    assert!(t.0.tab().home);
    assert_eq!(T::acts(&t.e(json!({"c": "back"}))), ["leave null"]);
}

#[test]
fn popups_and_other_apps() {
    let mut t = T::new("popup");
    t.tap(Act::Site(2));
    t.page("https://films.example/1", "Film");
    // a link that was really tapped opens in a tab of its own
    let r = t.e(json!({"c": "popup", "id": 1, "link": "https://other.example/x"}));
    assert_eq!((r["id"].as_u64(), r["web"].as_u64()), (Some(2), Some(1)));
    assert_eq!(t.e(json!({"c": "leads", "id": 2, "url": "https://other.example/x"}))["web"], 2);
    let r = t.e(json!({"c": "close", "id": 2}));
    assert_eq!((r["web"].as_u64(), T::acts(&r)), (Some(1), vec!["close 2".into()]));
    // an ad does not, and neither does a window that no link was tapped for
    for u in ["https://popads.net/x", "https://unknown.example/x"] {
        let id = t.e(json!({"c": "popup", "id": 1, "link": ""}))["id"].as_u64().unwrap();
        let r = t.e(json!({"c": "leads", "id": id, "url": u}));
        assert_eq!((r["web"].as_u64(), T::acts(&r)), (Some(1), vec![format!("close {id}")]), "{u}");
        assert_eq!(t.0.note.as_ref().unwrap().text, "Popup blocked");
    }
    // the user can still have it, once or always
    let show = t.0.note.as_ref().unwrap().more.clone().unwrap().1;
    t.tap(show);
    assert_eq!(T::acts(&t.tap(Act::PopupAlways)), ["open https://unknown.example/x"]);
    assert_eq!(t.0.set.allowed, ["films.example"]);
    t.e(json!({"c": "back"}));
    let id = t.e(json!({"c": "popup", "id": 1, "link": ""}))["id"].as_u64().unwrap();
    assert_eq!(t.e(json!({"c": "leads", "id": id, "url": "https://unknown.example/y"}))["web"].as_u64(), Some(id));
    t.e(json!({"c": "close", "id": id}));
    // a page that wants to go to an ad; a link may be followed
    assert_eq!(t.e(json!({"c": "nav", "id": 1, "url": "https://films.example/2", "link": ""}))["stop"], false);
    t.0.set.allowed.clear();
    t.0.apply();
    assert_eq!(t.e(json!({"c": "nav", "id": 1, "url": "https://popads.net/x", "link": ""}))["stop"], true);
    assert_eq!(t.e(json!({"c": "nav", "id": 1, "url": "https://news.example/x", "link": "https://news.example/x"}))["stop"], false);
    // other apps
    t.e(json!({"c": "outside", "url": "mailto:a@b.c"}));
    assert_eq!(T::acts(&t.tap(Act::Yes)), ["outside mailto:a@b.c"]);
    t.e(json!({"c": "outside", "url": "tel:1"}));
    assert!(t.0.sheet != Sheet::None && T::acts(&t.e(json!({"c": "back"}))).is_empty() && t.0.sheet == Sheet::None);
    // no menu for links that are none
    t.e(json!({"c": "link", "url": "javascript:x"}));
    assert_eq!(t.0.sheet, Sheet::None);
}

#[test]
fn bookmarks_and_history() {
    let mut t = T::new("marks");
    for (u, n) in [("https://a.org/", "Cell biology"), ("https://b.org/", "زانکۆ"), ("https://c.org/", "News")] {
        t.tap(Act::Address);
        t.e(json!({"c": "go", "t": u}));
        t.page(u, n);
    }
    t.tap(Act::Menu);
    t.tap(Act::Star);
    assert!(t.0.starred() && t.0.marks[0].title == "News");
    t.tap(Act::EditMark("https://c.org/".into()));
    t.e(json!({"c": "form", "id": "mark:https://c.org/", "v": ["Daily news", "c.org/today", " School/ Bio "]}));
    assert_eq!((t.0.marks[0].title.as_str(), t.0.marks[0].url.as_str(), t.0.marks[0].folder.as_str()), ("Daily news", "https://c.org/today", "School / Bio"));
    t.tap(Act::Menu);
    t.tap(Act::Go(Over::Marks));
    assert_eq!(t.0.lines.iter().map(|l| l.2.clone()).collect::<Vec<_>>(), [Line::Head("School / Bio".into()), Line::Mark(0)]);
    t.e(json!({"c": "back"}));
    t.tap(Act::Menu);
    let r = t.tap(Act::Go(Over::History));
    assert!(r["edit"]["hint"] == "Search" && t.0.lines.len() == 4 && t.0.lines[0].2 == Line::Head("Today".into()));
    t.e(json!({"c": "typed", "t": "bio"}));
    assert_eq!(t.0.lines.len(), 2);
    assert_eq!(T::acts(&t.tap(Act::Open("https://a.org/".into()))), ["load https://a.org/"]);
    t.tap(Act::Menu);
    t.tap(Act::Go(Over::History));
    t.tap(Act::DropVisit(0));
    assert!(t.0.history.iter().all(|h| h.url != "https://a.org/"));
    t.tap(Act::Set(Set::ClearHistory));
    t.tap(Act::Yes);
    assert!(t.0.history.is_empty() && t.0.lines[0].2 == Line::Empty("Pages you open will be listed here."));
    let t = t.again();
    assert!(t.0.history.is_empty() && t.0.marks.len() == 1);
}

#[test]
fn the_home_page_is_the_users() {
    let mut t = T::new("sites");
    let r = t.tap(Act::AddSite);
    assert_eq!(T::acts(&r), ["form \"site:\""]);
    t.e(json!({"c": "form", "id": "site:", "v": ["", "koya.edu.iq", ""]}));
    assert_eq!(t.0.sites[4], Site { name: "koya.edu.iq".into(), url: "https://koya.edu.iq".into() });
    t.e(json!({"c": "form", "id": "site:", "v": ["Bad", "javascript:alert(1)", ""]}));
    assert_eq!(t.0.sites.len(), 5);
    // held with the finger
    let r = t.at(&Act::Site(4));
    t.e(json!({"c": "touch", "k": "down", "x": r.x + 9.0, "y": r.y + 9.0, "t": 0}));
    t.e(json!({"c": "hold"}));
    assert_eq!(t.0.sheet, Sheet::Site(4));
    assert_eq!(t.e(json!({"c": "touch", "k": "up", "x": 1.0, "y": 1.0, "t": 600}))["take"], false);
    t.tap(Act::MoveSite(4, -1));
    assert_eq!((t.0.sites[3].name.as_str(), t.0.sheet.clone()), ("koya.edu.iq", Sheet::Site(3)));
    t.tap(Act::DropSite(3));
    for i in 0..20 {
        t.e(json!({"c": "form", "id": "site:", "v": ["", format!("s{i}.org")]}));
    }
    assert_eq!(t.0.sites.len(), MOST_SITES);
    let t = t.again();
    assert_eq!(t.0.sites.len(), MOST_SITES);
}

#[test]
fn settings_hold() {
    let mut t = T::new("set");
    t.tap(Act::Menu);
    t.tap(Act::Go(Over::Settings));
    t.tap(Act::Set(Set::Engine));
    t.tap(Act::Choose(Set::Engine, 1));
    t.tap(Act::Set(Set::Theme));
    let r = t.tap(Act::Choose(Set::Theme, 2));
    assert!(r["set"]["light"] == true && t.0.theme().light);
    let all: Vec<Set> = t.0.lines.iter().filter_map(|l| if let Line::Set(s) = l.2 { Some(s) } else { None }).collect();
    for s in [Set::Suggest, Set::Ads, Set::Popups, Set::Desktop] {
        assert!(all.contains(&s));
        t.0.tap(Act::Set(s));
    }
    t.e(json!({"c": "back"}));
    t.tap(Act::Address);
    t.e(json!({"c": "typed", "t": "you"}));
    assert!(t.0.rows.is_empty());
    assert!(T::acts(&t.e(json!({"c": "go", "t": "a b"})))[0].starts_with("open https://www.google.com/search?q=a+b"));
    let t = t.again();
    assert!(t.0.set.engine == 1 && !t.0.set.ads && t.0.set.desktop);
}

#[test]
fn downloads() {
    let mut t = T::new("downs");
    t.tap(Act::Site(0));
    t.e(json!({"c": "offer", "url": "https://x.org/f", "name": "../../a:b\u{202e}.zip", "size": 1000, "type": "application/zip", "page": "https://x.org/"}));
    assert_eq!(T::acts(&t.tap(Act::Save)), ["fetch https://x.org/f"]);
    assert_eq!(t.0.downs[0].name, "_.._a_b_.zip");
    t.e(json!({"c": "got", "id": 1, "got": 400, "size": 1000, "speed": 50, "file": "content://1"}));
    t.tap(Act::Menu);
    t.tap(Act::Go(Over::Downs));
    assert_eq!(T::acts(&t.tap(Act::DownStop(1))), ["hold 1"]);
    t.e(json!({"c": "lost", "id": 1, "why": "stopped"}));
    assert_eq!(t.0.downs[0].how, How::Waits); // its last word does not make it a failure
    let r = t.0.event(&json!({"c": "x"}));
    drop(r);
    let r = t.tap(Act::DownGo(1));
    assert_eq!((r["acts"][0]["from"].as_u64(), r["acts"][0]["file"].as_str()), (Some(400), Some("content://1")));
    let mut t = t.again();
    assert_eq!((t.0.downs[0].how, t.0.downs[0].got), (How::Waits, 400));
    t.tap(Act::Menu);
    t.tap(Act::Go(Over::Downs));
    t.tap(Act::DownGo(1));
    t.e(json!({"c": "lost", "id": 1, "why": "No connection"}));
    assert_eq!((t.0.downs[0].how, t.0.downs[0].why.as_str()), (How::Failed, "No connection"));
    t.tap(Act::DownGo(1));
    t.e(json!({"c": "saved", "id": 1, "got": 1000, "size": 1000}));
    assert_eq!(t.0.downs[0].how, How::Done);
    t.tap(Act::DownMenu(1));
    assert_eq!(T::acts(&t.tap(Act::DownDrop(1, true))), ["trash 1"]);
    assert!(t.0.downs.is_empty());
    // only from websites
    t.e(json!({"c": "offer", "url": "blob:https://x", "name": "a"}));
    assert_eq!(t.0.sheet, Sheet::None);
}

#[test]
fn incognito_writes_nothing() {
    let t0 = T::new("private");
    fs::write(t0.1.join("bookmarks.json"), r#"[{"url":"https://a.org/","title":"A"}]"#).unwrap();
    let mut t = T(App::new(t0.1.clone(), true), t0.1.clone());
    t.e(json!({"c": "size", "w": 384.0, "h": 780.0}));
    let before: Vec<_> = fs::read_dir(&t.1).unwrap().flatten().map(|f| f.file_name()).collect();
    assert_eq!(t.0.marks.len(), 1);
    t.tap(Act::Address);
    t.e(json!({"c": "go", "t": "secret.org"}));
    t.page("https://secret.org/", "Secret");
    t.0.tap(Act::Star);
    t.e(json!({"c": "pause"}));
    assert!(t.0.history.is_empty());
    let after: Vec<_> = fs::read_dir(&t.1).unwrap().flatten().map(|f| f.file_name()).collect();
    assert_eq!(before, after);
    t.tap(Act::Tabs);
    let id = t.0.tab().id;
    assert_eq!(T::acts(&t.tap(Act::Shut(id))), [format!("close {id}"), "end null".into()]);
    std::mem::forget(t);
}

#[test]
fn find_and_desktop_and_swipes() {
    let mut t = T::new("find");
    t.tap(Act::Site(1));
    t.tap(Act::Menu);
    t.tap(Act::Find);
    assert_eq!(T::acts(&t.e(json!({"c": "typed", "t": "cell"}))), ["find 1"]);
    let r = t.e(json!({"c": "found", "i": 2, "n": 7}));
    assert!(r["web"] == 1 && r["edit"]["text"] == "cell" && t.0.find == Some(("cell".into(), 2, 7)));
    assert_eq!(T::acts(&t.tap(Act::FindNext(false))), ["findnext 1"]);
    t.e(json!({"c": "back"}));
    assert!(t.0.find.is_none());
    t.tap(Act::Menu);
    assert_eq!(T::acts(&t.tap(Act::Desktop)), ["desktop 1"]);
    t.tap(Act::Tabs);
    t.tap(Act::New);
    t.tap(Act::Site(0));
    // pushed along the address bar: the tab before
    let mut push = |a: Act, by: f32| {
        let r = t.at(&a);
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        for (k, d) in [("down", 0.0), ("move", by / 3.0), ("move", by), ("up", by)] {
            t.e(json!({"c": "touch", "k": k, "x": x + d, "y": y, "t": 1}));
        }
        (t.0.active, t.0.tabs.len(), t.0.over)
    };
    assert_eq!(push(Act::Address, 90.0), (0, 2, Over::None));
    assert_eq!(push(Act::Address, -90.0), (1, 2, Over::None));
    push(Act::Tabs, 0.0);
    assert_eq!(push(Act::Tab(1), 120.0).1, 1);
    // an app opened this one; back goes there
    t.e(json!({"c": "visit", "url": "https://w.org/", "app": true}));
    assert!(T::acts(&t.e(json!({"c": "back"}))).contains(&"leave null".to_string()) && t.0.tabs.len() == 1);
    // an empty tab is used for it
    let id = t.0.tab().id;
    t.tap(Act::Tabs);
    t.tap(Act::New);
    let n = t.0.tabs.len();
    t.e(json!({"c": "visit", "url": "https://w.org/", "app": true}));
    assert!(t.0.tabs.len() == n && t.0.tab().id != id);
}

#[test]
fn days_have_names() {
    assert_eq!((day_name(20000, 20000), day_name(19999, 20000)), ("Today".into(), "Yesterday".into()));
    assert_eq!((day_name(19990, 20000), day_name(19000, 20000)), ("24 September".into(), "8 January 2022".into()));
}

#[test]
fn a_page_breaks_down() {
    let mut t = T::new("gone");
    t.tap(Act::Site(0));
    assert_eq!(T::acts(&t.e(json!({"c": "gone", "id": 1}))), ["open https://www.youtube.com/"]);
    let r = t.e(json!({"c": "gone", "id": 1}));
    assert!(T::acts(&r).is_empty() && r["web"] == 0 && t.0.tab().home);
}

#[test]
fn all_is_there_again() {
    let mut t = T::new("kept");
    t.tap(Act::Site(2));
    t.page("https://github.com/", "GitHub");
    t.tap(Act::Tabs);
    t.tap(Act::New);
    let mut t = t.again();
    assert_eq!((t.0.tabs.len(), t.0.active, t.0.tab().home, t.0.history.len()), (2, 1, true, 1));
    assert_eq!(t.0.history[0].title, "GitHub");
    // nothing was opened yet: no web engine, no memory
    assert!(t.0.tabs.iter().all(|t| !t.awake));
    t.tap(Act::Tabs);
    assert_eq!(T::acts(&t.tap(Act::Tab(1))), ["open https://github.com/"]);
    // Android closed only the window
    t.0.windows_gone();
    assert_eq!(T::acts(&t.e(json!({"c": "size", "w": 384.0, "h": 780.0}))), ["open https://github.com/"]);
    // broken files are no reason to stop
    fs::write(t.1.join("tabs.json"), "{\"tabs\":[[\"javascript:1\",\"\"]],\"active\":99}").unwrap();
    fs::write(t.1.join("history.json"), "[").unwrap();
    let a = App::new(t.1.clone(), false);
    assert!(a.tabs.len() == 1 && a.tab().home && a.history.is_empty());
}

#[test]
fn lists_roll() {
    let mut t = T::new("roll");
    for _ in 0..40 {
        t.tap(Act::Tabs);
        t.tap(Act::New);
    }
    t.tap(Act::Tabs);
    let end = t.0.most.get();
    assert!((t.0.scroll - end).abs() < 1.0 && end > 1000.0, "{} {end}", t.0.scroll);
    let mut touch = |k: &str, y: f32, ms: f64| t.e(json!({"c": "touch", "k": k, "x": 100.0, "y": y, "t": ms}));
    touch("down", 300.0, 0.0);
    for i in 1..=10 {
        touch("move", 300.0 + 20.0 * i as f32, 8.0 * i as f64);
    }
    let r = touch("up", 500.0, 88.0);
    assert_eq!(r["frame"], true);
    let at = t.0.scroll;
    let (mut ms, mut n) = (100.0, 0);
    while t.e(json!({"c": "frame", "t": ms}))["frame"] == true {
        (ms, n) = (ms + 8.3, n + 1);
        assert!(n < 1000);
    }
    assert!(t.0.scroll < at - 200.0 && t.0.scroll >= 0.0 && n > 30, "{} from {at} in {n}", t.0.scroll);
    assert_eq!(t.0.over, Over::Tabs); // nothing was tapped
    // to the very top it stops there
    t.0.scroll = 5.0;
    t.0.speed = -3.0;
    t.e(json!({"c": "frame", "t": ms + 8.0}));
    assert_eq!((t.0.scroll, t.0.speed), (0.0, 0.0));
}

#[test]
fn every_size_and_every_odd_event() {
    let mut t = T::new("odd");
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let mut r = move |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % n
    };
    let words = ["", "you", "ا کۆیە", "\u{202e}x", "https://a.b/ä?ö#ü", "😀😀", "file:///", "a.b", "https://", "::", "http://[::1]:8/"];
    for i in 0..40_000 {
        let id = r(12);
        let w = words[r(words.len() as u64) as usize];
        let (px, py, ms) = (r(500) as f64 - 20.0, r(900) as f64 - 20.0, i as f64 * 7.0);
        let v = match r(20) {
            0 => json!({"c": "size", "w": r(1000), "h": r(1000)}),
            1..=5 => json!({"c": "touch", "k": "down", "x": px, "y": py, "t": ms}),
            6 | 7 => json!({"c": "touch", "k": "move", "x": px, "y": py, "t": ms}),
            8..=11 => json!({"c": "touch", "k": "up", "x": px, "y": py, "t": ms}),
            12 => json!({"c": "url", "id": id, "url": w, "back": r(2) == 0, "fwd": r(2) == 0}),
            13 => json!({"c": "title", "id": id, "t": w}),
            14 => json!({"c": (["popup", "gone", "close", "link", "outside", "trim", "leads", "nav", "offer", "visit", "hold", "saved", "lost", "form", "later", "dark"][r(16) as usize]), "id": id, "url": w}),
            15 => json!({"c": "typed", "t": w}),
            16 => json!({"c": "go", "t": w}),
            17 => json!({"c": "back"}),
            18 => json!({"c": "frame", "t": ms}),
            _ => json!({"c": "load", "id": id, "p": r(200), "url": 5}),
        };
        let a = t.0.event(&v);
        t.0.draw();
        assert!(t.0.active < t.0.tabs.len());
        assert!(t.0.tabs.iter().filter(|t| t.awake).count() <= AWAKE + 1);
        // only websites are ever opened
        for x in a["acts"].as_array().unwrap() {
            if ["open", "load"].contains(&x["a"].as_str().unwrap()) {
                assert!(web(x["url"].as_str().unwrap()), "{x}");
            }
        }
        if t.0.tabs.len() > 60 {
            t.0.tabs.truncate(1);
            t.0.active = 0;
        }
    }
}

fn said(t: &mut T, url: &str, m: &str) -> Value {
    let id = t.0.tab().id;
    t.e(json!({"c": "pw", "id": id, "url": url, "from": url, "m": m}))
}
fn scripts(v: &Value) -> Vec<String> {
    v["acts"].as_array().unwrap().iter().filter(|a| a["a"] == "run").map(|a| a["js"].as_str().unwrap().to_string()).collect()
}
fn has(v: &Value, a: &str) -> bool {
    v["acts"].as_array().unwrap().iter().any(|x| x["a"] == a)
}

#[test]
fn passwords_come_and_go() {
    let mut t = T::new("keys");
    t.tap(Act::Site(0));
    let (login, site) = ("https://shop.org/login", "https://shop.org".to_string());
    t.page(login, "Shop");
    said(&mut t, login, "pwask:1,2,3,4,1");
    assert!(t.0.key_offer().is_none());
    // signing in: asked only after it worked
    said(&mut t, login, r#"pwtry:["ali","s\"e</script>\\c"]"#);
    assert!(t.0.key_ask().is_none());
    t.page("https://shop.org/", "Shop");
    assert!(t.0.key_ask().is_none());
    said(&mut t, "https://shop.org/", "pwok");
    assert_eq!(t.0.key_ask().unwrap().user, "ali");
    t.tap(Act::KeySave);
    assert_eq!(t.0.keys.vault.all().len(), 1);
    assert!(!String::from_utf8_lossy(&fs::read(t.1.join("settings.json")).unwrap_or_default()).contains("ali"));
    // the same once more: no question
    said(&mut t, login, r#"pwtry:["ali","s\"e</script>\\c"]"#);
    said(&mut t, login, "pwok");
    assert!(t.0.key_ask().is_none());
    // it is offered there, and given only when tapped
    let mut t = t.again();
    t.0.over = Over::None;
    if t.0.tab().home {
        t.tap(Act::Site(0));
    }
    t.page(login, "Shop");
    assert!(scripts(&said(&mut t, login, "pwask:1,2,3,4,1")).iter().all(|s| !s.contains("ali")));
    let r = t.tap(Act::KeyFill(0));
    let s = scripts(&r);
    assert!(s[0].starts_with(r#"location.origin==="https://shop.org"&&"#) && s[0].contains(r#"__rbPw("ali","s\"e</script>\\c")"#), "{s:?}");
    assert!(r["acts"].as_array().unwrap().iter().any(|a| a["a"] == "run" && a["at"] == "https://shop.org"));
    assert!(t.0.key_offer().is_none());
    // elsewhere, in a frame, or after the page went on: nothing
    said(&mut t, "https://shop.org.evil.com/", "pwask:1");
    assert!(t.0.key_offer().is_none());
    let id = t.0.tab().id;
    t.e(json!({"c": "pw", "id": id, "url": login, "from": "https://evil.com/", "m": "pwask:1"}));
    assert!(t.0.key_offer().is_none());
    said(&mut t, login, "pwask:1");
    assert!(t.0.key_offer().is_some());
    t.e(json!({"c": "url", "id": id, "url": "https://evil.com/", "back": true, "fwd": false}));
    assert!(t.0.key_offer().is_none());
    assert!({ t.0.tap(Act::KeyFill(0)); scripts(&t.e(json!({"c": "x"}))).is_empty() });
    // another password: change it; a wrong one is not kept
    t.page(login, "Shop");
    said(&mut t, login, r#"pwtry:["ali","new"]"#);
    said(&mut t, login, "pwok");
    assert!(t.0.key_ask().unwrap().change);
    t.tap(Act::KeyNo);
    assert_eq!(t.0.keys.vault.get(&site, "ali").unwrap().text(), "s\"e</script>\\c");
    // never here
    said(&mut t, login, r#"pwtry:["bob","x"]"#);
    said(&mut t, login, "pwok");
    t.tap(Act::KeyNever);
    said(&mut t, login, r#"pwtry:["bob","x"]"#);
    said(&mut t, login, "pwok");
    assert!(t.0.key_ask().is_none());
    // turned off: nothing at all
    t.0.set.keys = false;
    said(&mut t, login, "pwask:1");
    assert!(t.0.key_offer().is_none());
}

#[test]
fn passwords_are_shown_to_the_owner_only() {
    let mut t = T::new("keylist");
    let r = t.0.keys_file(b"name,url,username,password\nA,https://a.org/x,ali,one\nB,https://b.org,,two\nC,android://x,me,three\n");
    assert!(!r.to_string().contains("one"));
    assert_eq!(t.0.sheet, Sheet::Import);
    assert!(t.0.keys.vault.all().is_empty());
    t.tap(Act::KeyImport(false));
    assert_eq!((t.0.sheet.clone(), t.0.keys.vault.all().len()), (Sheet::Imported(2), 2));
    assert!(has(&t.tap(Act::KeyTrash), "trashdoc"));
    t.tap(Act::Menu);
    t.tap(Act::Go(Over::Keys));
    let ali = || ("https://a.org".to_string(), "ali".to_string());
    t.tap(Act::KeyMenu(ali().0, ali().1));
    let r = t.tap(Act::KeyShow(ali().0, ali().1));
    assert!(has(&r, "owner") && t.0.keys.shown.is_none());
    // not the owner
    t.e(json!({"c": "pause"}));
    t.e(json!({"c": "owner", "ok": false}));
    assert!(t.0.keys.shown.is_none());
    t.e(json!({"c": "resume"}));
    // the owner
    t.0.sheet = Sheet::Key(ali().0, ali().1);
    t.tap(Act::KeyShow(ali().0, ali().1));
    t.e(json!({"c": "pause"}));
    let r = t.e(json!({"c": "owner", "ok": true}));
    assert!(has(&r, "guard"));
    t.e(json!({"c": "resume"}));
    assert_eq!(t.0.keys.shown.as_ref().unwrap().2.text(), "one");
    // copying needs no second question now; leaving hides it, and asks again
    assert!(has(&t.tap(Act::KeyCopy(ali().0, ali().1)), "copykey"));
    t.0.sheet = Sheet::Key(ali().0, ali().1);
    t.tap(Act::KeyShow(ali().0, ali().1));
    assert!(t.0.keys.shown.is_some());
    let r = t.e(json!({"c": "pause"}));
    assert!(t.0.keys.shown.is_none() && !has(&r, "guard"));
    let r = t.e(json!({"c": "resume"}));
    assert!(r["acts"].as_array().unwrap().iter().any(|a| a["a"] == "guard" && a["on"] == false));
    t.0.sheet = Sheet::Key(ali().0, ali().1);
    assert!(has(&t.tap(Act::KeyShow(ali().0, ali().1)), "owner"));
    // no lock on the phone: never
    t.e(json!({"c": "owner", "ok": false, "none": true}));
    assert!(t.0.keys.shown.is_none() && t.0.note.is_some());
    // the same file again
    t.0.keys_file(b"url,username,password\nhttps://a.org/x,ali,other\nhttps://b.org,,two\n");
    assert_eq!(t.0.keys.import.as_ref().map(|i| (i.1.new, i.1.other, i.1.same)), Some((0, 1, 1)));
    t.tap(Act::KeyImport(true));
    assert_eq!(t.0.keys.vault.get("https://a.org", "ali").unwrap().text(), "other");
    t.0.sheet = Sheet::Key(ali().0, ali().1);
    t.tap(Act::KeyDrop(ali().0, ali().1));
    assert_eq!(t.0.keys.vault.all().len(), 1);
    t.0.keys_file(b"\x00\xffnothing");
    assert_eq!(t.0.sheet, Sheet::None);
}

#[test]
fn incognito_keeps_no_password() {
    let t0 = T::new("keypriv");
    let mut t = T(App::new(t0.1.clone(), true), t0.1.clone());
    t.e(json!({"c": "size", "w": 384.0, "h": 780.0}));
    t.tap(Act::Address);
    t.e(json!({"c": "go", "t": "a.org"}));
    t.page("https://a.org/", "A");
    said(&mut t, "https://a.org/", r#"pwtry:["ali","one"]"#);
    said(&mut t, "https://a.org/", "pwok");
    assert!(t.0.key_ask().is_none() && t.0.keys.vault.all().is_empty());
    std::mem::forget(t);
}

#[test]
fn a_download_can_be_cancelled() {
    let mut t = T::new("cancel");
    t.tap(Act::Site(0));
    for i in 0..2 {
        t.e(json!({"c": "offer", "url": format!("https://x.org/f{i}"), "name": "a.zip", "size": 1000, "type": "application/zip", "page": "https://x.org/"}));
        t.tap(Act::Save);
    }
    t.tap(Act::Menu);
    t.tap(Act::Go(Over::Downs));
    let r = t.tap(Act::DownCancel(2));
    assert!(has(&r, "trash"));
    t.e(json!({"c": "got", "id": 2, "got": 400, "size": 1000, "speed": 50, "file": "content://2"})); // a late word
    assert_eq!(t.0.downs.len(), 1);
    t.tap(Act::DownStop(1));
    t.tap(Act::DownCancel(1)); // also while it waits
    assert!(t.0.downs.is_empty());
}

#[test]
fn the_part_of_the_page_fits() {
    let s = crate::keys::script();
    for x in ["busy = true", "if (!busy &&", "['pagehide']", "pwask", "__rbPwSee"] {
        assert!(s.contains(x), "{x}");
    }
    assert!(!s.contains("chromewebstore") && !s.contains("'wheel'"));
    if let Ok(f) = std::env::var("INTERUST_JS") {
        fs::write(f, s).unwrap();
    }
}

fn word(v: &str, notes: &str) -> Value {
    json!({"c": "news", "k": "json", "t": json!({"version": v, "notes": notes, "size": 1000, "sha256": "ab".repeat(32)}).to_string()})
}
fn renewing(name: &str, version: &str) -> T {
    let mut t = T::new(name);
    t.0.version = version.into();
    t.0.news.base = "https://github.com/a/b/releases/download/android-test".into();
    t
}
fn settled(t: &mut T) {
    let mut ms = 1e10;
    while t.e(json!({"c": "frame", "t": ms}))["frame"] == true {
        ms += 16.0;
    }
}

#[test]
fn a_new_version_comes_down_from_the_top() {
    let mut t = renewing("news", "0.4.0");
    assert!(!t.0.news_shown());
    // looks by itself when it comes to the front, but not each time
    let r = t.e(json!({"c": "resume"}));
    assert_eq!(T::acts(&r), ["news https://github.com/a/b/releases/download/android-test/android.json"]);
    assert!(!has(&t.e(json!({"c": "resume"})), "news"));
    let r = t.e(word("0.4.1", "- New: tab groups\n- Fixes"));
    assert!(t.0.news_shown() && r["frame"] == true);
    // it slides
    let y = |t: &T| t.0.news.drop;
    assert_eq!(y(&t), 0.0);
    settled(&mut t);
    assert_eq!(y(&t), 1.0);
    assert!(t.at(&Act::NewsGo).y > BAR);
    // later: gone, also after a new start, but not for ever and not for the next one
    t.tap(Act::NewsLater);
    assert!(!t.0.news_shown());
    let mut t = t.again();
    t.0.version = "0.4.0".into();
    t.0.news.base = "https://x.org".into();
    t.0.news_start();
    t.0.news.base = "https://x.org".into();
    t.e(word("0.4.1", "x"));
    assert!(!t.0.news_shown());
    t.e(word("0.4.2", "x"));
    assert!(t.0.news_shown());
    // on websites, too, but not over lists and sheets
    t.tap(Act::Site(0));
    assert!(t.0.news_shown());
    t.tap(Act::Menu);
    assert!(!t.0.news_shown());
    t.0.tap(Act::Close);
    // update
    let r = t.tap(Act::NewsGo);
    let a = r["acts"].as_array().unwrap().iter().find(|a| a["a"] == "update").unwrap();
    assert_eq!((a["url"].as_str(), a["size"].as_u64(), a["sha"].as_str().map(str::len)), (Some("https://x.org/Interust.apk"), Some(1000), Some(64)));
    t.e(json!({"c": "news", "k": "got", "p": 40}));
    assert!(t.0.news_shown() && t.0.news.step == crate::news::Step::Loads(40));
    assert!(!t.0.view().1.iter().any(|h| h.1 == Act::NewsGo)); // not twice
    // Android asks; the user says no: then it is like "later"
    t.e(json!({"c": "news", "k": "asks"}));
    assert!(!t.0.news_shown());
    t.e(json!({"c": "news", "k": "no"}));
    assert!(!t.0.news_shown());
    // it can still be done in the settings
    t.0.tap(Act::NewsLook);
    assert_eq!(t.0.sheet, Sheet::News);
    t.tap(Act::NewsGo);
    // a mistake is told, and does not stay
    t.e(json!({"c": "news", "k": "failed", "why": "The connection was lost"}));
    assert_eq!(t.0.note.as_ref().map(|n| n.text.as_str()), Some("The connection was lost"));
    t.tap(Act::NewsGo);
    assert_eq!(t.0.news.step, crate::news::Step::Loads(0));
    // Android's question was closed without an answer
    t.e(json!({"c": "news", "k": "asks"}));
    t.e(json!({"c": "pause"}));
    t.e(json!({"c": "resume"}));
    t.e(json!({"c": "later", "n": 0}));
    assert_eq!(t.0.news.step, crate::news::Step::Out);
}

#[test]
fn nothing_wrong_is_taken_for_a_new_version() {
    let mut t = renewing("oldnews", "0.4.0");
    for v in ["0.4.0", "0.3.9", "", "1", "0.4.1.2", "x.y.z"] {
        t.e(word(v, ""));
        assert!(!t.0.news_shown(), "{v}");
    }
    for s in ["", "[]", "<html>", r#"{"version":"9.0.0","size":0,"sha256":""}"#, r#"{"version":"9.0.0","size":99999999999,"sha256":"00"}"#] {
        t.e(json!({"c": "news", "k": "json", "t": s}));
        assert!(!t.0.news_shown(), "{s}");
    }
    // turned off: it does not ask by itself, but when tapped
    t.0.set.updates = false;
    t.0.news = Default::default();
    t.0.news.base = "https://x.org".into();
    assert!(!has(&t.e(json!({"c": "resume"})), "news"));
    t.0.tap(Act::NewsLook);
    assert!(has(&t.e(json!({"c": "x"})), "news"));
    t.e(json!({"c": "news", "k": "none"}));
    assert!(t.0.note.is_some());
    // a copy built at home, and incognito: nobody is asked
    let mut t = T::new("home");
    assert!(!has(&t.e(json!({"c": "resume"})), "news"));
    assert!(!t.0.news_possible());
    let mut p = T(App::new(t.1.clone(), true), t.1.clone());
    p.0.news.base = "https://x.org".into();
    assert!(!has(&p.e(json!({"c": "resume"})), "news"));
    std::mem::forget(p);
}

#[test]
fn it_says_once_that_it_is_new() {
    let t = T::new("ran");
    fs::write(t.1.join("update.json"), r#"{"ran":"0.3.9"}"#).unwrap();
    let mut a = T(App::new(t.1.clone(), false), t.1.clone());
    let start = json!({"c": "start", "version": "0.4.0"});
    a.e(json!({"c": "size", "w": 384.0, "h": 780.0}));
    assert!(has(&a.e(start.clone()), "updateclean"));
    assert!(a.0.note.as_ref().unwrap().text.contains("0.4.0"));
    a.tap(Act::NewsRead);
    a.tap(Act::Close);
    let mut b = T(App::new(t.1.clone(), false), t.1.clone());
    b.e(start);
    assert!(b.0.note.is_none());
    std::mem::forget((a, b));
}

fn tr(t: &mut T, url: &str, m: &str) -> Value {
    let id = t.0.tab().id;
    t.e(json!({"c": "tr", "id": id, "url": url, "from": url, "m": m}))
}

#[test]
fn pages_are_translated() {
    let mut t = T::new("tongue");
    t.tap(Act::Site(0));
    let u = "https://de.wiki.org/a?b=1";
    t.page(u, "A");
    tr(&mut t, u, "troffer:de");
    assert_eq!(t.0.tr_offer(), Some(("German", "English")));
    let r = t.tap(Act::Translate);
    assert!(scripts(&r)[0].contains("__rbTr()") && t.0.tr_offer().is_none());
    // without a key: Google
    let r = tr(&mut t, u, "trpage:");
    assert_eq!(T::acts(&r), ["load https://translate.google.com/translate?sl=auto&tl=en&u=https%3A%2F%2Fde.wiki.org%2Fa%3Fb%3D1"]);
    let g = "https://de-wiki-org.translate.goog/a?b=1&_x_tr_sl=auto&_x_tr_tl=en";
    t.page(g, "A");
    assert!(t.0.tr_is());
    tr(&mut t, g, "troffer:de");
    assert!(t.0.tr_offer().is_none());
    // and back; then it is not offered at once again
    t.tap(Act::Menu);
    assert_eq!(T::acts(&t.tap(Act::Translate)), [format!("load {u}")]);
    t.page(u, "A");
    tr(&mut t, u, "troffer:de");
    assert!(t.0.tr_offer().is_none());
    // "no" holds for the website; another one is offered
    t.page("https://fr.org/", "F");
    tr(&mut t, "https://fr.org/", "troffer:fr<b>x");
    assert_eq!(t.0.tr_offer(), Some(("", "English")));
    t.tap(Act::TranslateNo);
    tr(&mut t, "https://fr.org/", "troffer:fr");
    assert!(t.0.tr_offer().is_none());
    // a page cannot open tabs or the settings by itself, nor speak for another one
    let n = t.0.tabs.len();
    tr(&mut t, "https://fr.org/", "trpage:some text");
    tr(&mut t, "https://fr.org/", "key:settings");
    let id = t.0.tab().id;
    let r = t.e(json!({"c": "tr", "id": id, "url": "https://fr.org/", "from": "https://evil.org/", "m": "trpage:"}));
    assert!(t.0.tabs.len() == n && t.0.over == Over::None && T::acts(&r).is_empty());
    // but after a tap the marked text goes into a new one
    t.0.tap(Act::Translate);
    tr(&mut t, "https://fr.org/", "trpage:bonjour");
    assert!(t.0.tabs.len() == n + 1 && t.0.tab().url.ends_with("&op=translate&text=bonjour"));
    // always: once for each page, so that "Original" stays
    t.0.set.translate = 2;
    t.page("https://es.org/", "S");
    assert!(has(&tr(&mut t, "https://es.org/", "trauto"), "load"));
    t.page("https://es.org/", "S");
    assert!(!has(&tr(&mut t, "https://es.org/", "trauto"), "load"));
    // the language of the phone, unless another was chosen
    t.0.lang = "ckb".into();
    assert_eq!(t.0.tongue(), "ckb");
    t.0.lang = "xx".into();
    assert_eq!(t.0.tongue(), "en");
}

#[test]
fn the_users_key_is_used_only_after_a_tap() {
    let mut t = T::new("trkey");
    t.tap(Act::Site(0));
    let u = "https://de.org/";
    t.page(u, "A");
    t.e(json!({"c": "form", "id": "trkey", "v": ["abc123", "westeurope"]}));
    assert!(t.0.set.tongue_key);
    for f in ["settings.json", "translator.bin"] {
        let s = String::from_utf8_lossy(&fs::read(t.1.join(f)).unwrap()).to_string();
        assert!(f != "settings.json" || !s.contains("abc123"));
    }
    let ask = r#"tr:{"r":"p1","q":["Hallo","Welt"]}"#;
    assert!(!has(&tr(&mut t, u, ask), "tongue")); // nobody tapped
    t.0.tap(Act::Translate);
    let r = tr(&mut t, u, ask);
    let a = r["acts"].as_array().unwrap().iter().find(|a| a["a"] == "tongue").unwrap().clone();
    assert_eq!((a["key"].as_str(), a["region"].as_str()), (Some("abc123"), Some("westeurope")));
    assert!(a["url"].as_str().unwrap().starts_with("https://api.cognitive.microsofttranslator.com/translate?"));
    let r = t.e(json!({"c": "trans", "n": a["n"], "code": 200, "body": r#"[{"translations":[{"text":"Hello"}]},{"translations":[{"text":"</script>\"World"}]}]"#}));
    assert_eq!(scripts(&r), [r#"window.__rbTrDone&&window.__rbTrDone("p1",["Hello","</script>\"World"],null)"#]);
    assert!(!r.to_string().contains("abc123"));
    // the answer comes once; a wrong key is told
    assert!(scripts(&t.e(json!({"c": "trans", "n": a["n"], "code": 200, "body": "[]"}))).is_empty());
    let r = tr(&mut t, u, ask);
    let n = r["acts"].as_array().unwrap().iter().find(|a| a["a"] == "tongue").unwrap()["n"].clone();
    assert!(scripts(&t.e(json!({"c": "trans", "n": n, "code": 401, "body": ""})))[0].contains("did not accept the key"));
    // not without end
    let long = format!("tr:{}", json!({"r": "p", "q": ["x".repeat(11_000)]}));
    let mut n = 0;
    while let Some(a) = tr(&mut t, u, &long)["acts"].as_array().unwrap().iter().find(|a| a["a"] == "tongue") {
        n += 1;
        t.e(json!({"c": "trans", "n": a["n"], "code": 0, "body": ""}));
        assert!(n < 100);
    }
    assert!((20..30).contains(&n), "{n}");
    // another website has to be tapped again; and the key can be taken out
    t.page("https://b.org/", "B");
    assert!(!has(&tr(&mut t, "https://b.org/", ask), "tongue"));
    t.e(json!({"c": "form", "id": "trkey", "v": ["", ""]}));
    assert!(!t.0.set.tongue_key && !t.1.join("translator.bin").exists());
}

#[test]
fn the_translator_part_fits() {
    let s = crate::tongue::script(&json!({"tr": 1, "tl": "en", "tk": false}));
    for x in ["troffer:", "top:8px;left:8px;right:8px;", "flex-wrap:wrap", "font:14px", "__rbTrDone"] {
        assert!(s.contains(x), "{x}");
    }
    assert!(!s.contains("Translate this page'") && !s.contains("max-width:460px"));
    if let Ok(f) = std::env::var("INTERUST_JS") {
        fs::write(f + ".tr", s).unwrap();
    }
}
