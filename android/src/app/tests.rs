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
    /// As if this was tapped, wherever it is.
    fn deed(&mut self, a: Act) -> Value {
        let was = self.0.scene();
        self.0.tap(a);
        self.0.stage(was);
        self.e(json!({"c": "x"}))
    }
    /// Time goes by until nothing moves any more; it may not take long.
    fn rest(&mut self) -> Value {
        let mut ms = self.0.frame + 16.0;
        for _ in 0..400 {
            let r = self.e(json!({"c": "frame", "t": ms}));
            sound(&self.0.draw());
            if r["frame"] != true {
                return r;
            }
            ms += 16.0;
        }
        panic!("it never rests: {:?} {:?}", self.0.over, self.0.sheet);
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
        v["acts"].as_array().unwrap().iter().filter(|a| !["snap", "later", "logo", "mem", "idle", "aside", "chip"].contains(&a["a"].as_str().unwrap())).map(|a| format!("{} {}", a["a"].as_str().unwrap(), a["url"].as_str().unwrap_or(&a["id"].to_string()))).collect()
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
    t.0.scroll = 0.0;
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
    // (the page is seen until the home page has come up over it)
    assert!(r["web"] == 1 && r["frame"] == true && T::acts(&r).is_empty());
    assert_eq!(t.rest()["web"], 0);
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
    // (it gives way a bit, and comes back)
    assert!((-30.0..0.0).contains(&t.0.scroll));
    t.rest();
    assert_eq!((t.0.scroll, t.0.speed), (0.0, 0.0));
    // without animations it just stops
    t.0.motion.still = true;
    (t.0.scroll, t.0.speed) = (5.0, -3.0);
    t.rest();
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
            0 => {
                t.0.set.layout = r(6) as u8;
                json!({"c": "size", "w": r(1000), "h": r(1000), "kb": r(2) == 0})
            }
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
        sound(&t.0.draw());
        if i % 40 == 0 {
            t.e(json!({"c": "touch", "k": "cancel", "x": px, "y": py, "t": ms}));
            t.rest();
            let m = &t.0.motion;
            assert!(m.under.is_empty() && m.above.is_empty() && m.sheet.is_empty() && t.0.draw().len() < 60_000, "nothing is kept");
        }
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
/// Reads what was painted like Paper.java: all is whole, and what is opened is closed again.
fn sound(b: &[u8]) {
    let (mut i, mut open) = (0, 0i32);
    let text = |i: &mut usize| *i += 2 + u16::from_le_bytes([b[*i], b[*i + 1]]) as usize;
    while i < b.len() {
        let op = b[i];
        i += 1;
        match op {
            1 => i += 24,
            2 => i += 28,
            3 => { i += 25; text(&mut i) }
            4 => { i += 20; for _ in 0..2 { i += 4; text(&mut i) } }
            5 => {
                i += 20;
                let n = u16::from_le_bytes([b[i], b[i + 1]]);
                i += 2;
                for _ in 0..n {
                    i += 1 + match b[i] { b'M' | b'L' => 8, b'C' => 24, _ => 0 };
                }
            }
            6 => i += 16 + 4 + 32,
            7 => { i += 16; open += 1 }
            8 => open -= 1,
            9 => { i += 24; text(&mut i) }
            11 => { i += 24; text(&mut i) }
            12 => { i += 8; open += 1 }
            13 => { i += 12; open += 1 }
            14 => { i += 4; open += 1 }
            _ => panic!("op {op}"),
        }
        assert!(open >= 0);
    }
    assert!(i == b.len() && open == 0, "{i} {} {open}", b.len());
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
    // a quarter of an hour later it does, also while one reads
    t.e(word("0.4.0", ""));
    t.0.news_ago(16 * 60);
    assert!(has(&t.e(json!({"c": "resume"})), "news"));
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
    // update: Interust loads it itself, and the banner says how far it is
    let link = "https://x.org/Interust.apk";
    let id = loads(&mut t, link);
    assert!(t.0.news_shown() && t.0.downs[0].name == "Interust 0.4.2.apk" && t.0.note.is_none());
    t.e(json!({"c": "got", "id": id, "got": 400, "size": 1000, "file": "content://dl/1"}));
    assert_eq!(t.0.news_far(), (400, 1000));
    // what comes from GitHub meanwhile does not disturb it
    t.e(word("0.4.2", "x"));
    assert!(t.0.news_is(id));
    // the connection breaks down: it can go on
    t.e(json!({"c": "lost", "id": id, "got": 500, "size": 1000, "why": "No connection", "file": "content://dl/1"}));
    assert!(t.0.news_shown() && !t.0.news_is(id));
    assert_eq!(loads(&mut t, link), id);
    // done: it is checked, and only then offered
    let r = t.e(json!({"c": "saved", "id": id, "got": 1000, "size": 1000, "file": "content://dl/1"}));
    let c = r["acts"].as_array().unwrap().iter().find(|a| a["a"] == "check").unwrap();
    assert!(c["file"] == "content://dl/1" && c["size"] == 1000 && c["sha"] == "ab".repeat(32) && !t.0.note.as_ref().is_some_and(|n| n.text.contains("downloaded")));
    t.e(json!({"c": "news", "k": "checked", "ok": true}));
    settled(&mut t);
    let r = t.tap(Act::NewsGo);
    let a = r["acts"].as_array().unwrap().iter().find(|a| a["a"] == "install").unwrap();
    assert!(a["file"] == "content://dl/1" && a["name"] == "Interust 0.4.2.apk" && !has(&r, "fetch"));
    // back without having installed it: it is still offered; also after a new start, without loading it again
    t.e(json!({"c": "pause"}));
    t.e(json!({"c": "resume"}));
    assert!(t.0.news_shown());
    let mut t = t.again();
    (t.0.version, t.0.news.base) = ("0.4.0".into(), "https://x.org".into());
    assert!(has(&t.e(word("0.4.2", "x")), "check") && !t.0.news_shown());
    t.e(json!({"c": "news", "k": "checked", "ok": true}));
    assert!(t.0.news_shown());
    // the user has deleted the file: found so, it is just offered anew
    let mut t = t.again();
    (t.0.version, t.0.news.base) = ("0.4.0".into(), "https://x.org".into());
    t.e(word("0.4.2", "x"));
    let r = t.e(json!({"c": "news", "k": "checked", "ok": false}));
    assert!(t.0.news_shown() && t.0.downs.is_empty() && !has(&r, "fetch") && t.0.note.is_none());
    // it did not come through whole: gone, and it says so
    let id = loads(&mut t, link);
    t.e(json!({"c": "saved", "id": id, "got": 1000, "size": 1000, "file": "content://dl/2"}));
    let r = t.e(json!({"c": "news", "k": "checked", "ok": false}));
    assert!(has(&r, "trash") && t.0.downs.is_empty() && t.0.note.is_some());
    // stopped at the top, or paused in the list
    settled(&mut t);
    let id = loads(&mut t, link);
    assert!(has(&t.tap(Act::NewsStop), "trash") && t.0.downs.is_empty() && !t.0.news_shown());
    t.0.tap(Act::NewsLook);
    let _ = id;
    let id = loads(&mut t, link);
    t.0.tap(Act::DownStop(id));
    t.e(json!({"c": "x"}));
    assert!(!t.0.news_is(id));
    // an even newer one: the half of the old one goes
    t.e(word("0.4.3", "x"));
    let r = t.tap(Act::NewsGo);
    assert!(has(&r, "trash") && has(&r, "fetch") && t.0.downs.len() == 1 && t.0.downs[0].name == "Interust 0.4.3.apk");
}
/// Taps Update; the number of the download.
fn loads(t: &mut T, link: &str) -> u64 {
    let r = t.tap(Act::NewsGo);
    let a = r["acts"].as_array().unwrap().iter().find(|a| a["a"] == "fetch").unwrap();
    assert_eq!(a["url"], link);
    a["id"].as_u64().unwrap()
}
#[test]
fn the_file_of_an_update_goes_when_it_is_installed() {
    let mut t = T::new("updclean");
    t.0.news.base = "https://x.org".into();
    let d = |id, name: &str, url: &str| Down { id, name: name.into(), url: url.into(), how: How::Done, file: format!("content://dl/{id}"), ..Default::default() };
    t.0.downs = vec![d(1, "Interust 0.4.2.apk", "https://x.org/Interust.apk"), d(2, "Interust.apk", "https://x.org/Interust.apk"), d(3, "Interust 1.apk", "https://y.org/a.apk")];
    t.0.news_cleared();
    let r = t.e(json!({"c": "x"}));
    assert_eq!(T::acts(&r), ["trash 1"]);
    assert_eq!(t.0.downs.iter().map(|d| d.id).collect::<Vec<_>>(), [2, 3]);
}

#[test]
fn nothing_wrong_is_taken_for_a_new_version() {
    let mut t = renewing("oldnews", "0.4.0");
    for v in ["0.4.0", "0.3.9", "", "1", "0.4.1.2", "x.y.z"] {
        t.e(word(v, ""));
        assert!(!t.0.news_shown(), "{v}");
    }
    for s in ["", "[]", "<html>", r#"{"version":9}"#, r#"{"notes":"9.0.0"}"#] {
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

#[test]
fn the_bars_go_where_the_user_wants_them() {
    for l in 0..4u8 {
        let mut t = T::new(&format!("bars{l}"));
        // chosen in the settings
        t.tap(Act::Menu);
        t.tap(Act::Go(Over::Settings));
        let y = t.0.lines.iter().find(|x| x.2 == Line::Layout).unwrap().0;
        t.0.scroll = y - 100.0;
        let r = t.tap(Act::Choose(Set::Layout, l as usize));
        assert!(t.0.set.layout == l && r["set"].is_object());
        t.e(json!({"c": "back"}));
        // home page: tabs and menu are there
        for a in [Act::Tabs, Act::Menu] {
            let y = t.at(&a).y;
            assert!(if l == 0 { y < BAR } else { y >= 780.0 - FLOAT }, "{l} {y}");
        }
        // and a bar to search, where the layout has it
        let bars: Vec<R> = t.0.view().1.into_iter().filter(|h| h.1 == Act::Address).map(|h| h.0).collect();
        assert_eq!(bars.len(), 2, "{l}");
        assert!(bars.iter().any(|b| if matches!(l, 0 | 3) { b.y < BAR } else { b.y > 780.0 - LOW - LOW_BAR }), "{l}");
        t.tap(Act::Address);
        let y = t.0.field().unwrap().0.y;
        assert!(if matches!(l, 0 | 3) { y < BAR } else { y > 780.0 - BAR }, "{l} {y}");
        t.e(json!({"c": "typed", "t": "you"}));
        assert!(!t.0.rows.is_empty());
        let (row, b) = (t.at(&Act::Row(0)), t.0.field().unwrap().0);
        assert!(row.y >= 0.0 && (row.y >= b.y + b.h || row.y + row.h <= b.y), "{l}");
        t.e(json!({"c": "back"}));
        // many websites on a small phone: no bar lies on them
        let few = t.0.sites.clone();
        while t.0.sites.len() < MOST_SITES {
            t.0.sites.push(few[0].clone());
        }
        t.e(json!({"c": "size", "w": 360.0, "h": 600.0, "kb": false}));
        let last = t.at(&Act::Site(MOST_SITES - 1));
        assert!(last.y + last.h <= 600.0 - t.0.low() + 0.5, "{l} {last:?}");
        t.0.sites = few;
        t.e(json!({"c": "size", "w": 384.0, "h": 780.0, "kb": false}));
        t.tap(Act::Site(0));
        let r = t.e(json!({"c": "x"}));
        let (top, low) = (r["top"].as_f64().unwrap() as f32, r["low"].as_f64().unwrap() as f32);
        assert_eq!((top, low), [(BAR, 0.0), (0.0, FLOAT), (0.0, LOW + LOW_BAR), (BAR, LOW)][l as usize]);
        t.page("https://a.org/x", "A");
        // nothing of ours lies on the website, and no button on another
        let hits = t.0.view().1;
        assert!(hits.iter().all(|h| h.0.y + h.0.h <= top + 0.01 || h.0.y >= 780.0 - low - 0.01), "{l}: {hits:?}");
        assert_eq!(t.e(json!({"c": "touch", "k": "down", "x": 190, "y": top + 5.0, "t": 0}))["take"], false);
        assert_eq!(t.e(json!({"c": "touch", "k": "down", "x": 190, "y": 780.0 - low - 5.0, "t": 0}))["take"], false);
        // the address, the tabs, the menu, back and home are all to be had
        t.tap(Act::Address);
        assert_eq!(t.0.over, Over::Typing);
        t.e(json!({"c": "back"}));
        t.tap(Act::Tabs);
        t.e(json!({"c": "back"}));
        t.tap(Act::Menu);
        t.tap(Act::Find);
        let r = t.e(json!({"c": "x"}));
        assert_eq!((r["top"].as_f64(), r["low"].as_f64()), (Some(BAR as f64), Some(0.0)));
        t.tap(Act::Close);
        if l > 0 {
            t.tap(Act::Back);
            assert!(t.0.tab().home);
            t.tap(Act::Site(0));
            t.page("https://a.org/x", "A");
        }
        // what comes at the lower edge lies above the bars
        t.0.say("x", Some(("Edit", Act::New)));
        assert!(t.at(&Act::New).y + 52.0 <= 780.0 - low);
        t.0.note = None;
        // while typing on a website there is no bar at the lower edge
        let r = t.e(json!({"c": "size", "w": 384.0, "h": 480.0, "kb": true}));
        assert_eq!(r["low"].as_f64(), Some(0.0));
        assert!(t.0.view().1.iter().all(|h| h.0.y < BAR && top > 0.0));
        // on its side: one bar
        let r = t.e(json!({"c": "size", "w": 780.0, "h": 360.0, "kb": false}));
        assert!(r["top"].as_f64().unwrap() + r["low"].as_f64().unwrap() <= FLOAT as f64);
        t.tap(Act::Tabs);
        t.e(json!({"c": "back"}));
        t.tap(Act::Menu);
        t.0.tap(Act::Home);
        assert!(t.0.tab().home);
        // it is still so after a new start
        assert_eq!(t.again().0.set.layout, l);
    }
}

#[test]
fn it_looks_each_time_it_is_opened() {
    let t = T::new("opened");
    fs::write(t.1.join("update.json"), json!({"ran": env!("CARGO_PKG_VERSION"), "looked": now() - 5}).to_string()).unwrap();
    let mut a = T(App::new(t.1.clone(), false), t.1.clone());
    a.e(json!({"c": "size", "w": 384.0, "h": 780.0}));
    a.0.version = "0.4.0".into();
    a.0.news.kept_from(&t.1);
    a.0.news.base = "https://x.org".into();
    a.0.news_opened();
    let r = a.e(json!({"c": "x"}));
    assert!(has(&r, "news"), "{r}");
    // no internet yet: soon once more, but not without end
    let mut n = 0;
    while has(&a.e(json!({"c": "news", "k": "none"})), "later") {
        n += 1;
        assert!(a.0.note.is_none() && n < 9);
        a.0.news_ago(30);
        assert!(has(&a.e(json!({"c": "later", "n": 0})), "news"), "{n}");
    }
    assert_eq!(n, 4);
    // and when it is there, the banner comes by itself
    a.0.news_ago(30);
    assert!(has(&a.e(json!({"c": "resume"})), "news"));
    a.e(word("0.4.1", "- x"));
    assert!(a.0.news_shown());
    std::mem::forget(a);
}

#[test]
fn the_app_may_not_install_apps() {
    // Google Play Protect blocks apps from outside the Play Store that ask for it
    let m = include_str!("../../AndroidManifest.xml");
    let asked: Vec<_> = m.lines().filter(|l| l.contains("<uses-permission")).collect();
    assert!(asked.len() == 4 && asked.iter().all(|l| !l.contains("PACKAGES")), "{asked:?}");
    for j in [include_str!("../../java/io/github/muhammqd/interust/Main.java"), include_str!("../../java/io/github/muhammqd/interust/Renew.java")] {
        assert!(!j.contains("PackageInstaller"));
    }
}

/// Three tabs: a.org, b.org, c.org (1, 2, 3).
fn three(name: &str) -> T {
    let mut t = T::new(name);
    for (i, h) in ["a", "b", "c"].iter().enumerate() {
        if i > 0 {
            t.tap(Act::Tabs);
            t.tap(Act::New);
        }
        t.tap(Act::Address);
        t.e(json!({"c": "go", "t": format!("{h}.org")}));
        t.page(&format!("https://{h}.org/"), &h.to_uppercase());
    }
    t.tap(Act::Tabs);
    t.0.scroll = 0.0;
    t
}
fn rest(t: &mut T, a: Act) -> Value {
    let r = t.at(&a);
    assert_eq!(t.e(json!({"c": "touch", "k": "down", "x": r.x + 60.0, "y": r.y + r.h / 2.0, "t": 0}))["hold"], true);
    let v = t.e(json!({"c": "hold"}));
    t.e(json!({"c": "touch", "k": "up", "x": r.x + 60.0, "y": r.y + r.h / 2.0, "t": 600}));
    v
}
/// Holds this tab, carries it to a place, and says what would happen there.
fn carry(t: &mut T, id: u64, x: f32, y: f32) -> crate::groups::Aim {
    let r = t.at(&Act::Tab(id));
    t.e(json!({"c": "touch", "k": "down", "x": r.x + 60.0, "y": r.y + 90.0, "t": 0}));
    assert!(has(&t.e(json!({"c": "hold"})), "buzz"));
    for i in 1..=10 {
        let f = i as f32 / 10.0;
        let v = t.e(json!({"c": "touch", "k": "move", "x": (r.x + 60.0) * (1.0 - f) + x * f, "y": (r.y + 90.0) * (1.0 - f) + y * f, "t": 500 + i * 8}));
        assert!(v["take"] == true && v["hold"] == false);
    }
    t.0.aim()
}
fn lets_go(t: &mut T) -> Value {
    let d = t.0.drag.unwrap();
    t.e(json!({"c": "touch", "k": "up", "x": d.x, "y": d.y, "t": 900}))
}
fn ids(t: &T) -> Vec<u64> {
    t.0.tabs.iter().map(|t| t.id).collect()
}

#[test]
fn tabs_in_groups() {
    let mut t = three("groups");
    // a finger rests on a tab; there is no group yet, so it is a new one
    let r = rest(&mut t, Act::Tab(1));
    assert!(has(&r, "buzz") && t.0.sheet == Sheet::Tab(1));
    let r = t.tap(Act::TabInto(1));
    assert_eq!(r["acts"][0]["id"], "group:new:1");
    t.e(json!({"c": "form", "id": "group:new:1", "v": ["  Lab work \n"]}));
    assert_eq!((t.0.groups[0].name.as_str(), ids(&t), t.0.tab().id), ("Lab work", vec![2, 3, 1], 3));
    // the next one can go into it
    rest(&mut t, Act::Tab(2));
    t.tap(Act::TabInto(2));
    assert_eq!(t.0.sheet, Sheet::Into(2));
    let g = t.0.groups[0].id;
    t.tap(Act::GroupPut(2, g));
    assert_eq!((ids(&t), t.0.tab().id), (vec![3, 1, 2], 3));
    // folded up its tabs are not there, but they can still be reached with a swipe
    let was = t.at(&Act::Tab(1));
    t.tap(Act::GroupFold(g));
    assert!(t.0.groups[0].folded && !t.0.view().1.iter().any(|h| h.1 == Act::Tab(1)) && was.w > 100.0);
    // a new tab in it: it is open again, and the tab is in front
    t.tap(Act::GroupMenu(g));
    t.tap(Act::GroupTab(g));
    assert!(!t.0.groups[0].folded && t.0.tab().group == g && t.0.over == Over::None && ids(&t) == [3, 1, 2, 4]);
    t.tap(Act::Address);
    t.e(json!({"c": "go", "t": "d.org"}));
    t.page("https://d.org/", "D");
    // what a page opens stays with it
    t.e(json!({"c": "link", "url": "https://e.org/", "img": ""}));
    t.tap(Act::LinkTab);
    assert!(t.0.tab().group == g && t.0.tabs.len() == 5);
    t.page("https://e.org/", "E");
    let id = t.0.tab().id;
    let new = t.e(json!({"c": "popup", "id": id, "link": "https://f.org/"}))["id"].as_u64().unwrap();
    t.e(json!({"c": "leads", "id": new, "url": "https://f.org/", "link": "https://f.org/"}));
    assert!(t.0.tab().id == new && t.0.tab().group == g);
    // name and colour
    t.tap(Act::Tabs);
    t.0.scroll = 0.0;
    t.tap(Act::GroupMenu(g));
    assert_eq!(t.tap(Act::GroupName(g))["acts"][0]["l"][0][1], "Lab work");
    t.e(json!({"c": "form", "id": format!("group:name:{g}"), "v": ["Study"]}));
    t.e(json!({"c": "form", "id": format!("group:name:{g}"), "v": ["  "]}));
    t.tap(Act::GroupMenu(g));
    t.tap(Act::GroupTint(g));
    t.tap(Act::GroupPaint(g, 4));
    // a second one gets a colour of its own
    rest(&mut t, Act::Tab(3));
    t.tap(Act::TabInto(3));
    t.tap(Act::GroupNew(3));
    t.e(json!({"c": "form", "id": "group:new:3", "v": [""]}));
    assert_eq!((t.0.groups[1].name.as_str(), t.0.groups[1].color, ids(&t)[0]), ("Group", 0, 1));
    // all is there again
    t.0.tap(Act::GroupFold(t.0.groups[1].id));
    let mut t = t.again();
    let l: Vec<_> = t.0.tabs.iter().map(|x| (x.url.clone(), x.group)).collect();
    assert_eq!(t.0.groups.iter().map(|x| (x.name.as_str(), x.color, x.folded)).collect::<Vec<_>>(), [("Study", 4, false), ("Group", 0, true)]);
    assert!(l.len() == 6 && l[0].1 == t.0.groups[0].id && l[5] == ("https://c.org/".into(), t.0.groups[1].id), "{l:?}");
    // taken apart, closed
    t.tap(Act::Tabs);
    let (g1, g2) = (t.0.groups[0].id, t.0.groups[1].id);
    t.0.tap(Act::GroupClose(g2));
    assert!(t.0.groups.len() == 1 && t.0.tabs.len() == 5);
    t.0.scroll = 0.0;
    t.tap(Act::GroupMenu(g1));
    t.tap(Act::GroupApart(g1));
    assert!(t.0.groups.is_empty() && t.0.tabs.len() == 5 && t.0.tabs.iter().all(|x| x.group == 0));
}

#[test]
fn a_group_ends_with_its_last_tab() {
    let mut t = three("grouplast");
    t.0.tap(Act::GroupNew(2));
    t.e(json!({"c": "form", "id": "group:new:2", "v": ["X"]}));
    // the name comes for a tab that is gone
    t.e(json!({"c": "form", "id": "group:new:77", "v": ["Y"]}));
    assert_eq!(t.0.groups.len(), 1);
    rest(&mut t, Act::Tab(2));
    t.tap(Act::GroupPut(2, 0));
    assert!(t.0.groups.is_empty() && t.0.over == Over::Tabs);
    t.0.tap(Act::GroupNew(2));
    t.e(json!({"c": "form", "id": "group:new:2", "v": ["X"]}));
    t.tap(Act::Shut(2));
    assert!(t.0.groups.is_empty());
    // a list of an older version, and one with nonsense
    for s in [r#"{"tabs":[["https://a.org/","A"],["https://b.org/","B"]],"active":1}"#, r#"{"tabs":[["https://a.org/","A"],["https://b.org/","B"]],"active":1,"groups":[{"id":0},{"id":9}],"of":[4]}"#] {
        fs::write(t.1.join("tabs.json"), s).unwrap();
        let a = App::new(t.1.clone(), false);
        assert!(a.tabs.len() == 2 && a.tab().url == "https://b.org/" && a.groups.is_empty() && a.tabs.iter().all(|t| t.group == 0));
    }
}

#[test]
fn many_groups_fit_everywhere() {
    let mut t = three("manygroups");
    for i in 0..30 {
        t.0.tap(Act::New);
        let id = t.0.tab().id;
        t.0.group_form(&format!("new:{id}"), &format!("A long name for number {i}"));
    }
    t.0.tap(Act::Tabs);
    for (w, h) in [(384.0, 780.0), (780.0, 350.0), (300.0, 500.0), (900.0, 1200.0)] {
        t.e(json!({"c": "size", "w": w, "h": h}));
        t.0.scroll = 1e9;
        t.0.settle();
        t.at(&Act::Reopen);
        for s in [Sheet::Tab(1), Sheet::Into(1), Sheet::Group(t.0.groups[3].id), Sheet::Tint(t.0.groups[3].id), Sheet::Group(999), Sheet::Tab(999), Sheet::Tint(999), Sheet::Into(999)] {
            t.0.sheet = s;
            t.0.draw();
            t.0.sheet = Sheet::None;
        }
    }
}

#[test]
fn privacy() {
    let mut t = T::new("privacy");
    // as it was before there were these settings: no cookies of strangers
    let r = t.e(json!({"c": "dark", "on": true}));
    assert!(r["set"]["cookies"] == 1 && r["set"]["safe"] == true && r["set"]["parts"] == true && r["set"]["early"].as_str().unwrap().contains(r#""scr":0"#));
    let early = r["set"]["early"].clone();
    assert_eq!(t.e(json!({"c": "dark", "on": true}))["set"]["early"], early); // else the pages would get a new one each time
    t.tap(Act::Menu);
    t.tap(Act::Go(Over::Settings));
    let line = |t: &mut T, s: Set| {
        t.0.scroll = t.0.lines.iter().find(|l| l.2 == Line::Set(s)).unwrap().0 - 200.0;
        t.0.settle();
        t.tap(Act::Set(s))
    };
    line(&mut t, Set::Cookies);
    assert_eq!(t.tap(Act::Choose(Set::Cookies, 2))["set"]["cookies"], 2);
    line(&mut t, Set::Scripts);
    assert!(t.tap(Act::Choose(Set::Scripts, 1))["set"]["early"].as_str().unwrap().contains(r#""scr":1"#));
    line(&mut t, Set::Print);
    line(&mut t, Set::Scripts);
    assert!(!t.tap(Act::Choose(Set::Scripts, 0))["set"]["early"].as_str().unwrap().contains("getChannelData"));
    assert_eq!(line(&mut t, Set::Safe)["set"]["safe"], false);
    assert_eq!(line(&mut t, Set::Parts)["set"]["parts"], false);
    line(&mut t, Set::Clean);
    assert!(t.0.set.forget);
    // a page is open; Interust is closed
    t.e(json!({"c": "back"}));
    t.tap(Act::Address);
    t.e(json!({"c": "go", "t": "a.org"}));
    let mut t = t.again();
    // Android had only put it aside: nothing is forgotten
    t.0.windows_gone();
    let r = t.e(json!({"c": "start", "fresh": false}));
    assert!(!has(&r, "wipe") && has(&r, "open"));
    // now it was closed: nothing opens before the cookies are gone
    t.0.windows_gone();
    let r = t.e(json!({"c": "start", "fresh": true}));
    assert!(has(&r, "wipe") && !has(&r, "open") && r["web"] != 0, "{r}");
    let r = t.e(json!({"c": "size", "w": 384.0, "h": 780.0}));
    assert!(!has(&r, "open"));
    let r = t.e(json!({"c": "washed"}));
    assert_eq!(T::acts(&r), ["open https://a.org"]);
    assert!(!has(&t.e(json!({"c": "washed"})), "open"));
}

#[test]
fn a_download_in_pieces_goes_on() {
    let mut t = T::new("pieces");
    t.e(json!({"c": "offer", "url": "https://a.org/f.zip", "name": "f.zip", "type": "", "size": 100, "page": "https://a.org/"}));
    t.tap(Act::Save);
    t.e(json!({"c": "got", "id": 1, "got": 40, "size": 100, "file": "content://1", "todo": [[10, 50], [80, 100]]}));
    t.e(json!({"c": "pause"}));
    let mut t = t.again();
    assert_eq!((t.0.downs[0].how, t.0.downs[0].todo.clone()), (How::Waits, vec![(10, 50), (80, 100)]));
    t.0.tap(Act::Go(Over::Downs));
    let r = t.tap(Act::DownGo(1));
    let a = r["acts"].as_array().unwrap().iter().find(|a| a["a"] == "fetch").unwrap();
    assert_eq!((&a["todo"], &a["from"]), (&json!([[10, 50], [80, 100]]), &json!(40)));
    t.e(json!({"c": "saved", "id": 1, "got": 100, "size": 100, "file": "content://1", "todo": []}));
    assert!(t.0.downs[0].todo.is_empty() && t.0.downs[0].how == How::Done);
}

#[test]
fn a_file_from_a_link() {
    let mut t = T::new("link");
    t.tap(Act::Menu);
    t.tap(Act::Go(Over::Downs));
    let r = t.tap(Act::LinkSave);
    assert!(r["acts"][0]["id"] == "link" && r["acts"][0]["yes"] == "Download");
    let mut put = |s: &str| {
        let r = t.e(json!({"c": "form", "id": "link", "v": [s]}));
        (T::acts(&r), t.0.note.as_ref().unwrap().text.clone())
    };
    assert_eq!(put(" files.org/a.pdf ").0, ["peek https://files.org/a.pdf"]);
    for s in ["", "two words", "javascript:alert(1)", "file:///etc/passwd", "https://a.org/x y"] {
        assert_eq!(put(s), (vec![], "That is not a link".into()), "{s}");
    }
    for s in ["https://www.youtube.com/watch?v=1", "youtu.be/abc", "https://m.youtube.com/shorts/x"] {
        assert_eq!(put(s), (vec![], "YouTube does not allow downloads".into()));
    }
    // it is a page; it can be opened
    t.e(json!({"c": "nofile", "url": "https://files.org/a", "page": true}));
    t.tap(Act::OpenTab("https://files.org/a".into()));
    assert_eq!(t.0.tab().url, "https://files.org/a");
    // it is a file: it is asked where the user is
    t.0.tap(Act::Go(Over::Downs));
    t.e(json!({"c": "offer", "url": "https://files.org/a.pdf", "name": "a.pdf", "type": "application/pdf", "size": 9, "page": "https://files.org/a.pdf"}));
    assert_eq!(t.0.over, Over::Downs);
    t.tap(Act::Save);
    assert!(t.0.downs.len() == 1 && t.0.lines.len() == 1 && matches!(t.0.lines[0].2, Line::Down(1)));
}

#[test]
fn memory_comes_back() {
    let mut t = three("memory");
    let timer = |v: &Value| v["acts"].as_array().unwrap().iter().find(|a| a["a"] == "idle").map(|a| (a["n"].as_u64().unwrap(), a["ms"].as_u64().unwrap()));
    t.tap(Act::Tab(3));
    // only another app for a moment: the page in front stays for long, the others go
    let (n, ms) = timer(&t.e(json!({"c": "pause"}))).unwrap();
    assert_eq!(ms, 300_000);
    assert!(timer(&t.e(json!({"c": "resume"}))).is_none());
    assert!(T::acts(&t.e(json!({"c": "idle", "n": n}))).is_empty(), "the user was faster");
    let (n, _) = timer(&t.e(json!({"c": "pause"}))).unwrap();
    let r = t.e(json!({"c": "idle", "n": n}));
    assert!(T::acts(&r)[..2] == ["sleep 1", "sleep 2"] && has(&r, "lean") && !has(&r, "exit") && t.0.tab().awake);
    // Android takes the page while nobody looks: it opens when somebody does, however often
    for _ in 0..3 {
        assert!(!has(&t.e(json!({"c": "gone", "id": 3})), "open"));
        assert!(has(&t.e(json!({"c": "resume"})), "open") && !t.0.tab().home);
        t.e(json!({"c": "pause"}));
    }
    t.e(json!({"c": "resume"}));
    // the home page: after a minute all go, but one can go back
    let (n, ms) = timer(&t.tap(Act::Home)).unwrap();
    assert_eq!(ms, 60_000);
    let r = t.e(json!({"c": "idle", "n": n}));
    assert!(T::acts(&r)[0] == "sleep 3" && has(&r, "lean") && !has(&r, "exit"));
    assert!(has(&t.e(json!({"c": "back"})), "open"));
    // nobody sees anything of it: it ends, but not while something is downloaded
    t.tap(Act::Home);
    t.0.downs.push(Down { id: 1, how: How::Runs, ..Default::default() });
    let (n, _) = timer(&t.e(json!({"c": "pause"}))).unwrap();
    assert!(!has(&t.e(json!({"c": "idle", "n": n})), "exit"));
    t.0.downs.clear();
    t.e(json!({"c": "resume"}));
    let (n, _) = timer(&t.e(json!({"c": "pause"}))).unwrap();
    let r = t.e(json!({"c": "idle", "n": n}));
    assert_eq!(r["acts"].as_array().unwrap().last().unwrap(), &json!({"a": "exit", "ids": [1, 2, 3]}));
    // the page that lay behind the home page still does
    let mut n = t.again();
    assert!(n.0.tab().home && n.0.tab().url == "https://c.org/" && !n.0.tabs[0].home);
    assert_eq!(T::acts(&n.e(json!({"c": "back"}))), ["open https://c.org/"]);
    // without a page there is nothing to do
    let mut t = T::new("memory2");
    assert!(timer(&t.e(json!({"c": "pause"}))).is_none());
    // what it consists of
    t.e(json!({"c": "resume"}));
    t.e(json!({"c": "mem", "own": 177, "free": 3000, "stopped": 0, "of": [["Web engine and data", 60], ["Drawing", 50]]}));
    t.tap(Act::Menu);
    t.tap(Act::Memory);
    assert_eq!((t.0.sheet.clone(), t.0.mem_of.len()), (Sheet::Memory, 2));
    assert!(has(&t.tap(Act::Lean), "lean") && t.0.sheet == Sheet::Memory);
}

#[test]
fn a_tab_for_a_file_is_not_left_empty() {
    let mut t = T::new("filetab");
    t.tap(Act::Address);
    t.e(json!({"c": "go", "t": "https://a.org/f.apk"}));
    let r = t.e(json!({"c": "offer", "url": "https://a.org/f.apk", "name": "f.apk", "type": "", "size": 5, "page": "https://a.org/f.apk"}));
    assert!(has(&r, "close") && t.0.tab().home && r["web"] == 0 && matches!(t.0.sheet, Sheet::Save(_)));
    // but a page from which a file is loaded stays
    t.tap(Act::Close);
    t.0.open("https://a.org/");
    t.page("https://a.org/", "A");
    t.e(json!({"c": "offer", "url": "https://a.org/f.apk", "name": "f.apk", "type": "", "size": 5, "page": "https://a.org/"}));
    assert!(!t.0.tab().home);
}

#[test]
fn a_finger_trembles() {
    let mut t = three("tremble");
    let r = t.at(&Act::Tab(1));
    let (x, y) = (r.x + 60.0, r.y + 90.0);
    let mut go = |k: &str, x: f32, y: f32, ms: u32| t.e(json!({"c": "touch", "k": k, "x": x, "y": y, "t": ms}))["hold"].clone();
    assert_eq!(go("down", x, y, 0), true);
    for i in 0..40u32 {
        assert_eq!(go("move", x + (i % 5) as f32 - 2.0, y + (i % 7) as f32 - 3.0, i * 8), true, "it still rests");
    }
    // now it goes away: it is a list that rolls, and stays one
    assert_eq!(go("move", x, y - 30.0, 330), false);
    assert_eq!(go("move", x, y, 340), false);
    go("up", x, y, 350);
    t.e(json!({"c": "hold"}));
    assert_eq!(t.0.sheet, Sheet::None);
    // the button at the top does it for the tab in front
    let r = t.tap(Act::TabInto(3));
    assert_eq!(r["acts"][0]["id"], "group:new:3");
}

#[test]
fn tabs_are_carried() {
    use crate::groups::Aim;
    let mut t = three("carry");
    let mid = |t: &T, a: Act| { let r = t.at(&a); (r.x + r.w / 2.0, r.y + r.h / 2.0) };
    // onto another tab: a new group of the two, which asks for its name
    let (x, y) = mid(&t, Act::Tab(2));
    assert_eq!(carry(&mut t, 1, x, y), Aim::With(2));
    let r = lets_go(&mut t);
    let g = t.0.groups[0].id;
    assert!(ids(&t) == [3, 2, 1] && t.0.tabs[1].group == g && t.0.tabs[2].group == g && t.0.tab().id == 3 && t.0.over == Over::Tabs);
    assert_eq!(r["acts"][0]["id"], format!("group:name:{g}"));
    t.e(json!({"c": "form", "id": format!("group:name:{g}"), "v": ["Uni"]}));
    // onto the line of the group
    let head = t.at(&Act::GroupFold(g));
    assert_eq!(carry(&mut t, 3, head.x + 90.0, head.y + 20.0), Aim::Group(g));
    lets_go(&mut t);
    assert!(ids(&t) == [2, 1, 3] && t.0.tabs.iter().all(|t| t.group == g));
    // to another place in it: before the first one
    t.0.scroll = 0.0;
    let r = t.at(&Act::Tab(2));
    assert_eq!(carry(&mut t, 3, r.x + 10.0, r.y + 90.0), Aim::Beside(2, false));
    lets_go(&mut t);
    assert_eq!((ids(&t), t.0.tab().id), (vec![3, 2, 1], 3));
    // out of it, at the lower edge
    let (w, h) = (t.0.w, t.0.h);
    assert_eq!(carry(&mut t, 2, w / 2.0, h - 20.0), Aim::Out);
    lets_go(&mut t);
    assert!(ids(&t) == [2, 3, 1] && t.0.tabs[0].group == 0);
    // into the free place next to the last one of a group: with a third tab there is one
    t.0.scroll = 0.0;
    t.e(json!({"c": "x"}));
    t.0.tap(Act::GroupPut(1, 0));
    t.0.scroll = 0.0;
    let r = t.at(&Act::Tab(3));
    assert_eq!(carry(&mut t, 1, w - 40.0, r.y + 60.0), Aim::Group(g));
    lets_go(&mut t);
    assert_eq!(t.0.tabs.iter().filter(|x| x.group == g).map(|x| x.id).collect::<Vec<_>>(), [3, 1]);
    // to the place next to one without a group
    let r = t.at(&Act::Tab(2));
    assert_eq!(carry(&mut t, 1, r.x + r.w - 5.0, r.y + 60.0), Aim::Beside(2, true));
    lets_go(&mut t);
    assert!(ids(&t) == [2, 1, 3] && t.0.tabs[1].group == 0);
    // into a folded one
    t.0.tap(Act::GroupFold(g));
    let head = t.at(&Act::GroupFold(g));
    assert_eq!(carry(&mut t, 1, head.x + 90.0, head.y + 20.0), Aim::Group(g));
    lets_go(&mut t);
    assert_eq!(ids(&t), [2, 3, 1]);
}

#[test]
fn a_carried_tab_that_goes_nowhere() {
    let mut t = three("nowhere");
    // held and let go: its menu
    let r = t.at(&Act::Tab(1));
    t.e(json!({"c": "touch", "k": "down", "x": r.x + 60.0, "y": r.y + 90.0, "t": 0}));
    t.e(json!({"c": "hold"}));
    t.e(json!({"c": "touch", "k": "move", "x": r.x + 62.0, "y": r.y + 88.0, "t": 500}));
    assert_eq!(t.0.sheet, Sheet::None);
    t.e(json!({"c": "touch", "k": "up", "x": r.x + 62.0, "y": r.y + 88.0, "t": 600}));
    assert_eq!(t.0.sheet, Sheet::Tab(1));
    t.tap(Act::Close);
    // back where it was, on the bar, on itself; Android takes the finger away; the tab closes meanwhile; "back"
    for how in 0..6 {
        carry(&mut t, 1, if how == 0 { r.x + 90.0 } else { 200.0 }, if how == 0 { r.y + 120.0 } else { 20.0 });
        match how {
            2 => { t.e(json!({"c": "touch", "k": "cancel", "x": 0, "y": 0, "t": 1})); }
            3 => { t.e(json!({"c": "back"})); t.0.tap(Act::Tabs); }
            4 => { t.0.windows_gone(); t.0.tap(Act::Tabs); }
            5 => { t.0.shut(1); lets_go(&mut t); }
            _ => { lets_go(&mut t); }
        }
        t.0.scroll = 0.0;
        assert!(t.0.drag.is_none() && t.0.groups.is_empty() && t.0.sheet == Sheet::None && t.0.over == Over::Tabs, "{how}");
        assert_eq!(ids(&t), if how == 5 { vec![2, 3] } else { vec![1, 2, 3] });
    }
}

#[test]
fn the_list_rolls_while_a_tab_is_carried() {
    let mut t = three("rolls");
    for _ in 0..9 {
        t.0.tap(Act::New);
    }
    t.0.group_form("new:12", "Far");
    t.0.tap(Act::Tabs);
    t.0.scroll = 0.0;
    let h = t.0.h;
    carry(&mut t, 1, 100.0, h - 75.0);
    let mut ms = 1e6;
    while t.e(json!({"c": "frame", "t": ms}))["frame"] == true {
        ms += 16.0;
        assert!(ms < 1.1e6, "it ends at the end");
    }
    assert!(t.0.scroll > 500.0);
    // the group at the end can be reached now
    let head = t.at(&Act::GroupFold(1));
    t.e(json!({"c": "touch", "k": "move", "x": 100.0, "y": head.y + 20.0, "t": 9}));
    lets_go(&mut t);
    assert_eq!(t.0.tabs.iter().filter(|x| x.group == 1).count(), 2);
}

/// Writes down what is painted, to measure it elsewhere.
#[test]
fn screens_to_measure() {
    let Ok(to) = std::env::var("INTERUST_DRAW") else { return };
    let mut t = T::new("measure");
    let out = |t: &mut T, n: &str| {
        let mut ms = 9e9;
        while t.e(json!({"c": "frame", "t": ms}))["frame"] == true {
            ms += 16.0;
        }
        fs::write(format!("{to}/{n}"), t.0.draw()).unwrap();
    };
    t.0.sites.truncate(4);
    out(&mut t, "1home");
    t.tap(Act::Menu);
    out(&mut t, "2menu");
    t.tap(Act::Go(Over::Settings));
    out(&mut t, "3settings");
    t.0.tap(Act::Tabs);
    out(&mut t, "4tabs");
}

#[test]
fn downloads_wait_for_the_night() {
    let mut t = T::new("night");
    // 15:00 here, whatever the clock of this computer says
    let at = |t: &mut T, h: i64| t.0.zone = h * 60 - (now() as i64 / 60).rem_euclid(1440);
    at(&mut t, 15);
    assert!(!t.0.night());
    t.e(json!({"c": "offer", "url": "https://a.org/f.zip", "name": "f.zip", "type": "", "size": 100, "page": "https://a.org/"}));
    let r = t.tap(Act::SaveLater);
    let plan = |v: &Value| v["acts"].as_array().unwrap().iter().filter(|a| a["a"] == "night").map(|a| a["ms"].as_u64().unwrap()).next_back();
    let ms = plan(&r).unwrap();
    assert!(!has(&r, "fetch") && (ms / 60_000).abs_diff(600) < 2, "ten hours until one o'clock, not {ms}");
    assert!(t.0.downs[0].how == How::Later && t.0.note.as_ref().unwrap().text.contains("1:00"));
    for i in 2..=5 {
        t.0.downs.push(Down { id: i, url: format!("https://a.org/{i}"), name: format!("{i}.zip"), how: How::Later, later: true, ..Default::default() });
    }
    // Android wakes us a bit too early, then in time: three at once
    assert!(!has(&t.e(json!({"c": "night"})), "fetch"));
    at(&mut t, 2);
    let r = t.e(json!({"c": "night"}));
    assert!(T::acts(&r).iter().filter(|a| a.starts_with("fetch")).count() == 3 && plan(&r) == Some(900_000));
    // one is done: the next one
    assert!(has(&t.e(json!({"c": "saved", "id": 1, "got": 100, "size": 100, "file": "content://1"})), "fetch"));
    // no internet for a moment: not lost, and not at once again
    let r = t.e(json!({"c": "lost", "id": 2, "got": 5, "size": 100, "why": "No connection", "file": "content://2"}));
    assert!(t.0.downs[1].how == How::Later && !has(&r, "fetch") && plan(&r).unwrap() >= 900_000);
    // something else is wrong: that one is over
    t.e(json!({"c": "lost", "id": 3, "got": 5, "size": 100, "why": "The website refused it (403)", "file": "content://3"}));
    assert_eq!(t.0.downs[2].how, How::Failed);
    // Android wants us to rest: soon again
    let r = t.e(json!({"c": "nightstop"}));
    assert!(has(&r, "hold") && plan(&r) == Some(60_000) && t.0.downs.iter().all(|d| d.how != How::Runs));
    t.e(json!({"c": "night"}));
    // the hours are over in the middle of it
    at(&mut t, 7);
    let r = t.e(json!({"c": "got", "id": 4, "got": 50, "size": 100}));
    assert!(has(&r, "hold") && (plan(&r).unwrap() / 60_000).abs_diff(18 * 60) < 2 && t.0.downs[3].how == How::Later);
    // but one that the user started himself goes on
    let i = t.0.downs[3].id;
    t.0.tap(Act::DownGo(i));
    assert!(!has(&t.e(json!({"c": "got", "id": i, "got": 60, "size": 100})), "hold") && t.0.downs[3].how == How::Runs);
    // it is all there after a new start; and over midnight
    let mut t = t.again();
    assert!(t.0.downs[1].how == How::Later && t.0.downs[3].how == How::Waits);
    t.0.set.night = (22, 5);
    for (h, on) in [(21, false), (22, true), (0, true), (4, true), (5, false)] {
        at(&mut t, h);
        assert_eq!(t.0.night(), on, "{h}");
    }
}

#[test]
fn the_folder_for_downloads() {
    let mut t = T::new("folder");
    for (id, name) in [("primary:Study/Files", "Study/Files"), ("1A2B-3C4D:Films", "Memory card, Films"), ("primary:", "The whole disk")] {
        t.e(json!({"c": "dir", "uri": "content://x/tree/1", "name": id}));
        assert_eq!(t.0.set.dir_name, name);
    }
    t.e(json!({"c": "dir", "uri": "file:///data", "name": "x"}));
    assert_eq!(t.0.set.dir, "content://x/tree/1");
    let dir = |t: &mut T, url: &str| {
        t.0.downs = vec![Down { id: 1, url: url.into(), name: "f".into(), ..Default::default() }];
        t.0.tap(Act::DownGo(1));
        let r = t.e(json!({"c": "x"}));
        r["acts"].as_array().unwrap().iter().find(|a| a["a"] == "fetch").unwrap()["dir"].clone()
    };
    assert_eq!(dir(&mut t, "https://a.org/f"), "content://x/tree/1");
    assert_eq!(dir(&mut t, "https://github.com/a/b/releases/download/android-test/Interust.apk"), ""); // where Install finds it
    t.0.sheet = Sheet::Pick(Set::Folder);
    t.0.tap(Act::Choose(Set::Folder, 0));
    assert_eq!(dir(&mut t, "https://a.org/f"), "");
}

#[test]
fn own_colours_can_always_be_read() {
    use crate::pen::{contrast, from_code, hsv, rgb, Theme};
    let mut c = Vec::new();
    for r in [0u8, 40, 90, 128, 200, 255] {
        for g in [0u8, 60, 128, 255] {
            for b in [0u8, 128, 255] {
                c.push((r, g, b));
                let back = rgb(hsv((r, g, b)));
                assert!(back.0.abs_diff(r) < 2 && back.1.abs_diff(g) < 2 && back.2.abs_diff(b) < 2, "{r} {g} {b} {back:?}");
            }
        }
    }
    for bg in &c {
        for (text, acc) in [((0, 0, 0), (0, 0, 0)), ((255, 255, 255), (255, 255, 255)), (*bg, *bg), ((128, 128, 128), (90, 60, 128))] {
            let t = Theme::own(*bg, text, acc);
            assert!(contrast(t.text, t.bg) >= 3.0 && contrast(t.text, t.panel2) > 2.3 && contrast(t.ink, t.acc) > 4.0 && contrast(t.acc, t.bg) > 1.25, "{bg:?} {text:?} {t:?}");
        }
    }
    assert!(from_code("#7c5cff") == Some((0x7c, 0x5c, 0xff)) && from_code("fff") == Some((255, 255, 255)) && from_code("7c5cf").is_none() && from_code("#12345g").is_none() && from_code("+12345").is_none());
}

#[test]
fn asks_to_be_the_default_browser() {
    let usual = |own: bool, who: &str| json!({"c": "usual", "own": own, "who": who});
    let mut t = T::new("usual");
    assert!(!t.0.usual_shown(), "Android has said nothing yet");
    t.e(usual(true, ""));
    assert!(!t.0.usual_shown() && t.0.usual_say().contains("open in Interust"));
    assert_eq!(t.e(usual(false, "Chrome"))["frame"], true);
    assert!(t.0.usual_shown() && t.0.usual_say().contains("Chrome"));
    // yes: Android asks, and the banner is gone meanwhile
    assert!(has(&t.tap(Act::UsualYes), "default") && !t.0.usual_shown());
    t.e(usual(true, ""));
    assert!(t.0.note.as_ref().unwrap().text.contains("now open in Interust") && !t.0.usual_shown());
    // taken away again: it asks; "Not now" holds for two weeks and over a new start
    t.e(usual(false, "Chrome"));
    t.tap(Act::UsualNo);
    assert!(!t.0.usual_shown());
    let mut t = t.again();
    t.e(json!({"c": "start"}));
    t.e(usual(false, "Chrome"));
    assert!(!t.0.usual_shown());
    let later = |t: &mut T| {
        let p = t.1.join("usual.json");
        let mut k: Value = serde_json::from_slice(&fs::read(&p).unwrap()).unwrap();
        k["until"] = json!(now() - 5);
        fs::write(&p, k.to_string()).unwrap();
        t.0.usual_start();
    };
    later(&mut t);
    assert!(t.0.usual_shown());
    // yes, but then no in the question of Android: that is the second no, so never again
    t.tap(Act::UsualYes);
    t.e(usual(false, "Chrome"));
    later(&mut t);
    assert!(!t.0.usual_shown() && t.0.note.is_none());
    // the settings always work, and count as no "no"
    t.0.tap(Act::Set(Set::Default));
    assert!(has(&t.e(json!({"c": "x"})), "default"));
    // only on the home page, and a new version goes first
    let mut t = T::new("usual2");
    t.e(usual(false, ""));
    t.tap(Act::Site(0));
    assert!(!t.0.usual_shown());
    t.0.tap(Act::Home);
    assert!(t.0.usual_shown());
    t.0.version = "0.4.0".into();
    t.0.news.base = "https://x.org".into();
    t.0.news_opened();
    t.e(word("99.0.0", "- x"));
    assert!(t.0.news_shown() && !t.0.usual_shown());
    // incognito never asks
    let mut p = T(App::new(t.1.clone(), true), t.1.clone());
    p.e(json!({"c": "start"}));
    p.e(usual(false, "Chrome"));
    assert!(!p.0.usual_shown());
    std::mem::forget(p);
}

#[test]
fn takes_what_other_apps_share() {
    let open = |text: &str| {
        let mut t = T::new("share");
        let r = t.e(json!({"c": "shared", "t": text}));
        assert_eq!(has(&r, "open"), !t.0.tab().home, "{text:.30} {r}");
        let x = t.0.tab();
        (x.url.clone(), x.home)
    };
    for (text, url) in [
        ("https://a.org/x", "https://a.org/x"),
        ("Look at this: https://a.org/x?y=1&z=2.", "https://a.org/x?y=1&z=2"),
        ("A title\nHTTPS://a.org/B", "HTTPS://a.org/B"),
        ("(see http://a.org/x)", "http://a.org/x"),
        ("https://en.wikipedia.org/wiki/Rust_(fungus)", "https://en.wikipedia.org/wiki/Rust_(fungus)"),
        ("\u{201c}https://a.org\u{201d}", "https://a.org"),
        ("\u{645}\u{631}\u{62d}\u{628}\u{627} https://a.org/\u{645}", "https://a.org/\u{645}"),
    ] {
        assert_eq!(open(text), (url.into(), false), "{text}");
    }
    for text in ["rust fungus", "intent://x#Intent;end", "  \u{130}stanbul  https:// x", &"word ".repeat(2000)] {
        let (u, _) = open(text);
        assert!(u.starts_with("https://") && u.contains("q="), "{text:.30} {u:.90}");
        assert!(u.len() < 2500);
    }
    assert!(open("  \n ").1, "nothing: the home page stays");
}

#[test]
fn other_apps_find_the_browser() {
    let m: String = include_str!("../../AndroidManifest.xml").split_whitespace().collect::<Vec<_>>().join(" ");
    let l: Vec<_> = m.split("<intent-filter").skip(1).map(|x| x.split("</intent-filter>").next().unwrap()).collect();
    // what Android demands of a browser: every address of http and https, and no host, path or kind named
    assert!(l.iter().any(|f| f.contains("action.VIEW") && f.contains("category.BROWSABLE") && f.contains("category.DEFAULT") && f.contains("\"http\"") && f.contains("\"https\"") && !f.contains("host") && !f.contains("mimeType")));
    assert!(l.iter().any(|f| f.contains("action.SEND") && f.contains("text/plain")));
}

#[test]
fn screens_and_sheets_come_and_go() {
    let mut t = T::new("moves");
    t.rest();
    // a sheet comes up, and is pulled down again
    t.tap(Act::Menu);
    assert!(t.0.motion.rise < 1.0);
    t.rest();
    let touch = |t: &mut T, k: &str, y: f32, ms: f64| t.e(json!({"c": "touch", "k": k, "x": 190.0, "y": y, "t": ms}));
    touch(&mut t, "down", 600.0, 0.0);
    touch(&mut t, "move", 630.0, 100.0);
    assert!((15.0..25.0).contains(&t.0.motion.pull));
    touch(&mut t, "up", 630.0, 400.0);
    t.rest();
    assert!(t.0.sheet == Sheet::Menu && t.0.motion.pull == 0.0, "not far enough: it goes back");
    touch(&mut t, "down", 600.0, 1000.0);
    touch(&mut t, "move", 680.0, 1100.0);
    touch(&mut t, "move", 750.0, 1200.0);
    let r = touch(&mut t, "up", 750.0, 1400.0);
    assert!(t.0.sheet == Sheet::None && r["frame"] == true && !t.0.motion.sheet.is_empty());
    t.rest();
    // quick and short is enough, too
    t.tap(Act::Menu);
    t.rest();
    touch(&mut t, "down", 600.0, 2000.0);
    touch(&mut t, "move", 620.0, 2010.0);
    touch(&mut t, "move", 640.0, 2020.0);
    touch(&mut t, "up", 640.0, 2022.0);
    assert!(t.0.sheet == Sheet::None);
    // over a website: it is seen until the list has come, and at once when the list goes
    t.tap(Act::Site(1));
    t.page("https://www.wikipedia.org/", "W");
    t.rest();
    assert_eq!(t.deed(Act::Go(Over::Settings))["web"], 1);
    assert_eq!(t.rest()["web"], 0);
    let r = t.e(json!({"c": "back"}));
    assert!(r["web"] == 1 && r["frame"] == true);
    t.rest();
    // a switch turns
    t.deed(Act::Go(Over::Settings));
    t.rest();
    t.tap(Act::Set(Set::Suggest));
    assert!(t.0.motion.flip == Some((Act::Set(Set::Suggest), true)) && !t.0.set.suggest);
    t.rest();
    // the others move up when a tab is closed
    t.deed(Act::Close);
    t.tap(Act::Tabs);
    t.deed(Act::New);
    t.deed(Act::New);
    t.e(json!({"c": "x"}));
    t.deed(Act::Tabs);
    t.rest();
    let id = t.0.tabs[0].id;
    t.tap(Act::Shut(id));
    assert!(t.0.motion.slip < 1.0 && t.0.motion.cards.len() == 3);
    t.rest();
    // the picture of a page is copied from the screen only when nothing lies over it there
    let plain = |r: &Value| r["acts"].as_array().unwrap().iter().find(|a| a["a"] == "snap").map(|a| a["plain"] == true);
    t.deed(Act::Close);
    t.deed(Act::Site(2));
    t.rest();
    assert_eq!(plain(&t.deed(Act::Tabs)), Some(true));
    t.deed(Act::Close);
    t.rest();
    t.deed(Act::Menu);
    t.rest();
    assert_eq!(plain(&t.deed(Act::New)), Some(false));
    // a phone that is set to do without all that
    t.0.motion.still = true;
    for a in [Act::Close, Act::Menu, Act::Go(Over::Settings), Act::Set(Set::Suggest), Act::Close] {
        assert_eq!(t.deed(a.clone())["frame"], false, "{a:?}");
    }
}

#[test]
fn a_page_behind_another_goes_to_sleep() {
    let mut t = T::new("aside");
    t.tap(Act::Site(0));
    let r = t.e(json!({"c": "link", "url": "https://a.org/"}));
    let _ = r;
    t.0.open_tab("https://a.org/");
    let r = t.e(json!({"c": "x"}));
    assert!(has(&r, "aside") && !has(&t.e(json!({"c": "x"})), "aside"));
    assert!(!has(&t.e(json!({"c": "aside"})), "sleep"), "it was read a moment ago");
    let old = t.0.tabs[0].id;
    t.0.tabs[0].left -= ASIDE + 1;
    let r = t.e(json!({"c": "aside"}));
    assert!(has(&r, "sleep") && !t.0.tabs[0].awake && t.0.tab().awake, "{r} {old}");
    // the lists are drawn with the graphics chip; the home page gives it back
    let mut t = T::new("chip");
    assert!(!has(&t.tap(Act::Menu), "chip"));
    t.0.tap(Act::Go(Over::Settings));
    let r = t.e(json!({"c": "x"}));
    assert!(has(&r, "chip") && !has(&t.e(json!({"c": "x"})), "chip"));
    let r = t.e(json!({"c": "back"}));
    let n = r["acts"].as_array().unwrap().iter().find(|a| a["a"] == "idle").unwrap()["n"].clone();
    let r = t.e(json!({"c": "idle", "n": n}));
    assert!(r["acts"].as_array().unwrap().iter().any(|a| a["a"] == "lean" && a["soft"] == true), "{r}");
    t.0.tap(Act::Tabs);
    assert!(has(&t.e(json!({"c": "x"})), "chip"));
}

#[test]
fn asks_for_videos_that_the_phone_plays_itself() {
    let mut t = T::new("slow");
    let r = t.e(json!({"c": "slow", "l": ["av01"]}));
    assert!(r["set"]["early"].as_str().unwrap().contains(r#"["av01"]"#));
    assert!(t.e(json!({"c": "slow", "l": ["av01"]}))["set"].is_null(), "nothing new");
    let mut t = t.again();
    assert!(t.e(json!({"c": "start"}))["set"]["early"].as_str().unwrap().contains("av01"), "known from the first page on");
    let r = t.e(json!({"c": "slow", "l": []}));
    assert!(!r["set"]["early"].as_str().unwrap().contains("isTypeSupported"));
}
