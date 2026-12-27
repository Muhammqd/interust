//! The home page: where its things are, how they are drawn, and "Customize", where all of them can be moved.

use super::*;

/// How near something has to come to a line of its neighbours to be drawn to it.
const PULL: f32 = 5.0;
const HINT: &str = "Search the web or enter an address";

impl Native {
    /// The size of the page.
    fn page(&self) -> (f32, f32) {
        (self.look.w as f32, (self.look.h - top(&self.look) - bottom(&self.look)) as f32)
    }
    /// The same in pixels of a screen at 100 %, as the places are kept.
    fn page_units(&self) -> (f32, f32) {
        let (w, h) = self.page();
        (w / self.look.scale, h / self.look.scale)
    }

    fn words_style(&self, w: &homelook::Words) -> Style {
        let st = style(w.size as f32 * self.look.scale).center().wrap();
        if w.bold { st.bold() } else { st }
    }
    /// How large a text is, at 100 %.
    fn words_size(&self, w: &homelook::Words) -> (f32, f32) {
        let s = self.look.scale;
        let most = (self.page_units().0 - 16.0).clamp(60.0, 1000.0);
        let (a, b) = paint::measure(&w.text, self.words_style(w), most * s);
        ((a / s + 4.0).min(most), b / s)
    }
    /// The two halves of the name, when the user has not written another one.
    fn name_widths(&self) -> (Style, f32, f32) {
        let s = self.look.scale;
        let st = style(52.0 * s).bold().space(-1.0 * s);
        (st, paint::width("Inte", st), paint::width("rust", st))
    }

    /// Works out where everything is. `items`: what is further down in the list lies above.
    pub(super) fn arrange_home(&mut self) {
        let mut v: Vec<Item> = Vec::new();
        self.grid.clear();
        self.incog_r = None;
        if !self.look.home {
            self.items[1] = v;
            return;
        }
        let s = self.look.scale;
        let ((w, h), (aw, ah)) = (self.page(), self.page_units());
        let (own, ed) = (&self.own, self.editing);
        let new = |r: R, what: What| Item { r, what, cmd: Value::Null, tip: String::new(), mid: Value::Null, ctx: Vec::new() };
        let up = |r: R| R::new(r.x * s, r.y * s, r.w * s, r.h * s);

        // the row: all sites that were not moved out of it
        let per = (((760.0f32.min(aw - 48.0)) + 14.0) / (92.0 + 14.0)).floor().max(1.0) as usize;
        let mut cells: Vec<Option<usize>> = (0..self.sites.len()).filter(|i| self.sites[*i].at.is_none()).map(Some).collect();
        let add = own.shows("add") && self.sites.len() < crate::homepage::MAX_SITES;
        if add && !own.at.contains_key("add") {
            cells.push(None);
        }
        let n = cells.len();
        // (what was moved away leaves its room, or everything else would jump)
        let rows = n.div_ceil(per).max((n < self.sites.len() || add) as usize);
        let tiles = rows as f32 * 94.0 + rows.saturating_sub(1) as f32 * 14.0;

        // from the top: name, note, search box, sites, button
        let (name, search, cust) = (own.shows("title"), own.shows("search"), own.shows("custom"));
        let (nw, nh) = match &own.title {
            Some(t) => self.words_size(t),
            None => {
                let (_, a, b) = self.name_widths();
                ((a + b) / s, 69.0)
            }
        };
        let mut y = 24.0;
        let mut row = |on: bool, h: f32, gap: f32| {
            let at = y;
            if on {
                y += h + gap;
            }
            at
        };
        let y1 = row(name, nh, if self.f.incog { 16.0 } else { 26.0 });
        let y2 = row(self.f.incog, 42.0, 26.0);
        let y3 = row(search, 54.0, 32.0);
        let y4 = row(rows > 0, tiles, 18.0);
        let y5 = row(cust, 33.0, 0.0);
        self.home_h = (y + 24.0) * s;
        self.home_scroll = self.home_scroll.clamp(0.0, (self.home_h - h).max(0.0));
        let off = (((h - self.home_h) / 2.0).max(0.0) - self.home_scroll) / s;
        // a thing in the middle of its line, or where the user has put it
        let put = |key: &str, tw: f32, th: f32, y: f32| {
            let (x, y) = own.at.get(key).map_or(((aw - tw) / 2.0, off + y), |p| p.spot(tw, th, aw, ah));
            up(R::new(x, y, tw, th))
        };

        if self.f.incog {
            self.incog_r = Some(R::new((w - 520.0 * s) / 2.0, (off + y2) * s, 520.0 * s, 42.0 * s));
        }
        if name {
            v.push(new(put("title", nw, nh, y1), What::Title));
        }
        if search {
            v.push(new(put("search", 600.0f32.min(aw - 48.0), 54.0, y3), What::Search));
        }
        let site = |r: R, i: usize| {
            if ed {
                return new(r, What::Site(i));
            }
            let t = &self.sites[i];
            Item {
                r,
                what: What::Site(i),
                cmd: json!({"c": "nav", "q": t.url}),
                tip: t.url.clone(),
                mid: json!({"c": "open_behind", "url": t.url}),
                ctx: Vec::new(),
            }
        };
        // the last line of the row is in the middle, too
        let gw = n.min(per) as f32 * 106.0 - 14.0;
        let g = put("sites", gw.max(92.0), tiles, y4);
        for (k, cell) in cells.into_iter().enumerate() {
            let (line, colm) = (k / per, k % per);
            let in_line = if (line + 1) * per > n { n - line * per } else { per };
            let r = R::new(g.x + (g.w - (in_line as f32 * 106.0 - 14.0) * s) / 2.0 + colm as f32 * 106.0 * s, g.y + line as f32 * 108.0 * s, 92.0 * s, 94.0 * s);
            self.grid.push((cell, r));
            v.push(cell.map_or_else(|| new(r, What::Add), |i| site(r, i)));
        }
        if cust {
            let bw = paint::width("Customize", style(13.0 * s)) / s + 28.0;
            v.push(new(put("custom", bw, 33.0, y5), What::Cust));
        }
        if add && own.at.contains_key("add") {
            v.push(new(put("add", 92.0, 94.0, 0.0), What::Add));
        }
        for i in 0..self.sites.len() {
            if let Some(p) = self.sites[i].at {
                let (x, y) = p.spot(92.0, 94.0, aw, ah);
                v.push(site(up(R::new(x, y, 92.0, 94.0)), i));
            }
        }
        for t in &own.texts {
            let (tw, th) = self.words_size(t);
            let (x, y) = t.at.unwrap_or_default().spot(tw, th, aw, ah);
            v.push(new(up(R::new(x, y, tw, th)), What::Words(t.id)));
        }
        if ed {
            let mut more = Vec::new();
            for i in &v {
                let (what, cmd) = match (&i.what, self.key_of(&i.what)) {
                    (What::Site(n), _) => (What::Rm(*n), json!({"c": "home_del", "i": n})),
                    (_, Some(k)) => (What::Rx(k.clone()), json!({"c": "home_hide", "what": k})),
                    _ => continue,
                };
                // (of a text further to the right, or it would lie on the last letter)
                let dx = if matches!(i.what, What::Title | What::Words(_)) { 7.0 } else { 14.0 };
                let r = R::new((i.r.right() - dx * s).min(w - 24.0 * s), (i.r.y - 8.0 * s).max(2.0 * s), 22.0 * s, 22.0 * s);
                more.push(Item { r, what, cmd, tip: "Remove".into(), mid: Value::Null, ctx: Vec::new() });
            }
            if n > 1 {
                let bw = paint::width("Move all", style(11.0 * s)) + 20.0 * s;
                more.push(new(R::new(g.x + (g.w - bw) / 2.0, (g.y - 27.0 * s).max(2.0 * s), bw, 20.0 * s), What::MoveAll));
            }
            v.append(&mut more);
            self.arrange_panel(&mut v);
        }
        self.items[1] = v;
    }

    /// The bar with the buttons of "Customize": at the bottom, or at the top if it would lie on something there.
    fn arrange_panel(&self, v: &mut Vec<Item>) {
        let s = self.look.scale;
        let (w, h) = self.page();
        let own = &self.own;
        let mut b: Vec<(What, Value)> = Vec::new();
        if self.sites.len() < crate::homepage::MAX_SITES {
            b.push((What::AddSite, Value::Null));
        }
        if own.texts.len() < homelook::MAX_TEXTS {
            b.push((What::AddText, Value::Null));
        }
        if !own.hidden.is_empty() {
            b.push((What::BringBack, Value::Null));
        }
        b.push((What::WallSet, json!({"c": "wall_choose"})));
        if self.f.wallpaper {
            b.push((What::WallDel, json!({"c": "wallpaper"})));
        }
        if self.undo {
            b.push((What::Undo, json!({"c": "home_undo"})));
        }
        if *own != homelook::Look::default() || self.sites.iter().any(|s| s.at.is_some()) {
            b.push((What::Reset, json!({"c": "home_reset"})));
        }
        b.push((What::Done, Value::Null));
        let most = (w - 60.0 * s).max(120.0 * s);
        let mut lines: Vec<(f32, Vec<(What, Value, f32)>)> = vec![(0.0, Vec::new())];
        for (what, cmd) in b {
            let bw = paint::width(self.label(&what), style(13.0 * s)) + 28.0 * s;
            let l = lines.last_mut().unwrap();
            let l = if !l.1.is_empty() && l.0 + 8.0 * s + bw > most {
                lines.push((0.0, Vec::new()));
                lines.last_mut().unwrap()
            } else {
                l
            };
            l.0 += bw + if l.1.is_empty() { 0.0 } else { 8.0 * s };
            l.1.push((what, cmd, bw));
        }
        let text = paint::width(self.panel_text(), style(12.0 * s)).min(most);
        let pw = lines.iter().map(|l| l.0).fold(text, f32::max) + 28.0 * s;
        let ph = (14.0 + 18.0 + 10.0 + lines.len() as f32 * 41.0 - 8.0 + 14.0) * s;
        let at = |y: f32| R::new((w - pw) / 2.0, y, pw, ph);
        let free = |r: R| !v.iter().any(|i| i.r.meets(r));
        let (low, high) = (at(h - ph - 16.0 * s), at(16.0 * s));
        let r = match self.bar_at {
            Some((x, y)) => R::new(x.min(w - pw).max(0.0), y.min(h - ph).max(0.0), pw, ph),
            None if !free(low) && free(high) => high,
            None => low,
        };
        let new = |r: R, what: What, cmd: Value| Item { r, what, cmd, tip: String::new(), mid: Value::Null, ctx: Vec::new() };
        v.push(new(r, What::Panel, Value::Null));
        let mut y = r.y + 42.0 * s;
        for (lw, l) in lines {
            let mut x = r.x + (pw - lw) / 2.0;
            for (what, cmd, bw) in l {
                v.push(new(R::new(x, y, bw, 33.0 * s), what, cmd));
                x += bw + 8.0 * s;
            }
            y += 41.0 * s;
        }
    }
    fn panel_text(&self) -> &str {
        if self.home_err.is_empty() { "Drag anything to move it. Click a site or a text to change it." } else { &self.home_err }
    }
    fn label(&self, w: &What) -> &'static str {
        match w {
            What::AddSite => "Add site",
            What::AddText => "Add text",
            What::BringBack => "Bring back",
            What::WallSet if self.f.wallpaper => "Change wallpaper",
            What::WallSet => "Choose wallpaper",
            What::WallDel => "Remove wallpaper",
            What::Undo => "Undo",
            What::Reset => "Reset",
            What::Done => "Done",
            _ => "",
        }
    }

    // -------------------------------------------------------------- moving things

    /// The name under which the browser knows something that can be moved.
    pub(super) fn key_of(&self, w: &What) -> Option<String> {
        Some(match w {
            What::Site(n) => format!("s:{n}"),
            What::Words(id) => format!("t:{id}"),
            What::Title => "title".into(),
            What::Search => "search".into(),
            What::Add => "add".into(),
            What::Cust => "custom".into(),
            What::MoveAll => "sites".into(),
            What::Panel => "panel".into(),
            _ => return None,
        })
    }
    fn in_grid(&self, w: &What) -> bool {
        match w {
            What::Site(n) => self.grid.iter().any(|g| g.0 == Some(*n)),
            What::Add => self.grid.iter().any(|g| g.0.is_none()),
            _ => false,
        }
    }
    /// The place in the row at this point.
    fn grid_at(&self, x: f32, y: f32) -> Option<Option<usize>> {
        self.grid.iter().find(|g| g.1.inset(-self.sc(7.0)).has(x, y)).map(|g| g.0)
    }
    pub(super) fn take_hold(&mut self, i: usize, x: f32, y: f32) {
        let i = &self.items[1][i];
        let r = if i.what == What::MoveAll { self.grid.iter().map(|g| g.1).reduce(|a, b| a.join(b)).unwrap_or(i.r) } else { i.r };
        self.drag = Some(Drag { what: i.what.clone(), r, from: (x, y), now: (x, y), moved: false, at: r, lines: Vec::new() });
    }
    /// The mouse has moved with something in its hand.
    pub(super) fn carry(&mut self, x: f32, y: f32) {
        let s = self.look.scale;
        let (w, h) = self.page();
        let old = self.held_at();
        let Some(mut d) = self.drag.take() else { return };
        let (first, was) = (!d.moved, self.grid_at(d.now.0, d.now.1));
        d.now = (x, y);
        d.moved |= (x - d.from.0).abs() + (y - d.from.1).abs() > 5.0 * s;
        d.lines.clear();
        let edge = if d.what == What::Panel { 0.0 } else { 4.0 * s };
        let inside = |r: R| R::new(r.x.min(w - r.w - edge).max(edge), r.y.min(h - r.h - edge).max(edge), r.w, r.h);
        let mut r = inside(d.r.moved(x - d.from.0, y - d.from.1));
        // back into the row: there is nothing to line up with
        let back = matches!(d.what, What::Site(_)) && self.grid_at(x, y).is_some();
        if d.moved && !back && d.what != What::Panel {
            let all = d.what == What::MoveAll;
            let others: Vec<R> = self.items[1]
                .iter()
                .filter(|i| i.what != d.what && !matches!(i.what, What::Panel | What::MoveAll) && self.key_of(&i.what).is_some() && !(all && self.in_grid(&i.what)))
                .map(|i| i.r)
                .collect();
            // the middle of the page first, then the edges and the middles of the others
            let near = |now: [f32; 3], page: f32, of: &dyn Fn(&R) -> [f32; 3]| {
                let mut best: Option<(f32, f32)> = ((page / 2.0 - now[1]).abs() <= PULL * s).then_some((page / 2.0 - now[1], page / 2.0));
                for o in &others {
                    for (a, b) in of(o).into_iter().zip(now) {
                        if (a - b).abs() <= PULL * s && best.is_none_or(|b2| (a - b).abs() < b2.0.abs() - 0.01) {
                            best = Some((a - b, a));
                        }
                    }
                }
                best
            };
            let xs = |r: &R| [r.x, r.x + r.w / 2.0, r.right()];
            let ys = |r: &R| [r.y, r.y + r.h / 2.0, r.bottom()];
            let (dx, dy) = (near(xs(&r), w, &xs), near(ys(&r), h, &ys));
            r = inside(r.moved(dx.map_or(0.0, |d| d.0), dy.map_or(0.0, |d| d.0)));
            let on = |a: f32, b: f32| (a - b).abs() < 0.5;
            if let Some((_, at)) = dx {
                let (a, b) = others.iter().filter(|o| xs(o).iter().any(|v| on(*v, at))).fold((r.y, r.bottom()), |t, o| (t.0.min(o.y), t.1.max(o.bottom())));
                let (a, b) = if on(at, w / 2.0) { (0.0, h) } else { (a, b) };
                d.lines.push(R::new(at.round(), a, s.max(1.0).round(), b - a));
            }
            if let Some((_, at)) = dy {
                let (a, b) = others.iter().filter(|o| ys(o).iter().any(|v| on(*v, at))).fold((r.x, r.right()), |t, o| (t.0.min(o.x), t.1.max(o.right())));
                let (a, b) = if on(at, h / 2.0) { (0.0, w) } else { (a, b) };
                d.lines.push(R::new(a, at.round(), b - a, s.max(1.0).round()));
            }
        }
        d.at = r;
        // only what has changed is painted anew: the whole page many times a second is too much for some computers
        let whole = first || self.film.is_some() || was != self.grid_at(x, y);
        self.drag = Some(d);
        unsafe {
            if whole {
                let _ = InvalidateRect(self.home, None, false);
            } else {
                // (over the whole width, so that no line of text is cut in the middle)
                for r in old.into_iter().chain(self.held_at()) {
                    let _ = InvalidateRect(self.home, Some(&R::new(0.0, r.y, w, r.h).rect()), false);
                }
            }
        }
    }
    /// Where something is on the screen because it is being dragged, with the lines.
    fn held_at(&self) -> Vec<R> {
        let Some(d) = self.drag.as_ref().filter(|d| d.moved) else { return Vec::new() };
        let mut v = vec![self.bounds(&d.what, d.at)];
        v.extend(d.lines.iter().map(|l| l.inset(-1.0)));
        v
    }
    /// All that is painted for something: with the line around it, and the shadow behind letters.
    fn bounds(&self, w: &What, r: R) -> R {
        let r = r.inset(-6.0 * self.look.scale);
        if matches!(w, What::Title | What::Words(_)) { R::new(r.x - r.w * 0.32, r.y - r.h * 0.37, r.w * 1.64, r.h * 1.74) } else { r }
    }
    /// Let go of.
    pub(super) fn drop_it(&mut self, d: Drag, x: f32, y: f32) -> Vec<Do> {
        let s = self.look.scale;
        let (aw, ah) = self.page_units();
        let (at, Some(key)) = (d.at, self.key_of(&d.what)) else { return Vec::new() };
        let place = |at: Value| vec![Do::Send(json!({"c": "home_place", "what": key, "at": at}))];
        match (&d.what, self.grid_at(x, y)) {
            (What::Panel, _) => {
                self.bar_at = Some((at.x, at.y));
                self.arrange();
                Vec::new()
            }
            // onto another site, or to the end of the row
            (What::Site(n), Some(to)) if to == Some(*n) => Vec::new(),
            (What::Site(n), Some(to)) => vec![Do::Send(json!({"c": "home_move", "from": n, "to": to.unwrap_or(self.sites.len().saturating_sub(1))}))],
            (What::Add, Some(None)) => Vec::new(),
            (What::Add, Some(_)) => place(Value::Null),
            _ => place(json!(Place::of(at.x / s, at.y / s, at.w / s, at.h / s, aw, ah))),
        }
    }

    /// Opens or closes "Customize".
    pub(super) fn set_edit(&mut self, on: bool) -> Vec<Do> {
        self.leave_edit();
        self.editing = on;
        self.hot = None;
        self.down = None;
        if on {
            self.edit_no += 1;
        }
        self.arrange();
        unsafe {
            let _ = InvalidateRect(self.home, None, false);
        }
        self.edits_do();
        let mut out = vec![Do::Focus(self.home_focus())];
        if !on {
            out.push(Do::Send(json!({"c": "home_done"})));
        }
        out
    }
    /// Who gets the keyboard on the home page: the search box, if it is there.
    pub(super) fn home_focus(&self) -> HWND {
        if !self.editing && self.items[1].iter().any(|i| i.what == What::Search) { self.q } else { self.home }
    }

    /// The menu of the right mouse button.
    pub(super) fn home_ctx(&self, x: f32, y: f32) -> Vec<Value> {
        let s = self.look.scale;
        let hit = self.items[1].iter().rev().find(|i| i.r.has(x, y)).map(|i| &i.what);
        let mut m: Vec<Value> = Vec::new();
        let hide = |k: &str| json!({"c": "home_hide", "what": k});
        let usual = |m: &mut Vec<Value>, k: &str, moved: bool| {
            if moved {
                m.push(json!(["Back to its usual place", {"c": "home_place", "what": k, "at": null}]));
            }
        };
        match hit {
            Some(What::Site(i)) => {
                let t = &self.sites[*i];
                if !self.editing {
                    m = vec![
                        json!(["Open in new tab", {"c": "open_tab", "url": t.url, "incog": self.f.incog}]),
                        json!(["Open in incognito tab", {"c": "open_tab", "url": t.url, "incog": true}]),
                        json!("-"),
                        json!(["Copy address", {"c": "copy", "text": t.url}]),
                    ];
                }
                m.push(json!(["Change\u{2026}", {"form": i}]));
                if self.editing {
                    usual(&mut m, &format!("s:{i}"), t.at.is_some());
                }
                m.push(json!(["Remove from home page", {"c": "home_del", "i": i}]));
            }
            Some(w @ (What::Words(_) | What::Title)) => {
                let (k, own) = match w {
                    What::Words(id) => (format!("t:{id}"), id.to_string()),
                    _ => ("title".into(), "title".into()),
                };
                if self.editing || own != "title" {
                    m.push(json!(["Change\u{2026}", {"words": own}]));
                    if own == "title" {
                        usual(&mut m, "title", self.own.at.contains_key("title"));
                    }
                    m.push(json!(["Remove", hide(&k)]));
                }
            }
            Some(w @ (What::Search | What::Add | What::Cust | What::MoveAll)) if self.editing => {
                let k = self.key_of(w).unwrap_or_default();
                usual(&mut m, &k, self.own.at.contains_key(&k));
                if k != "sites" {
                    m.push(json!(["Remove", hide(&k)]));
                }
            }
            Some(What::Panel | What::AddSite | What::AddText | What::BringBack | What::WallSet | What::WallDel | What::Undo | What::Reset | What::Done | What::Rm(_) | What::Rx(_)) => return m,
            _ => {}
        }
        if !m.is_empty() {
            m.push(json!("-"));
        }
        if !self.editing {
            m.push(json!(["Customize home page", {"custom": true}]));
        }
        if self.sites.len() < crate::homepage::MAX_SITES {
            m.push(json!(["Add site\u{2026}", {"form": -1}]));
        }
        if self.own.texts.len() < homelook::MAX_TEXTS {
            m.push(json!(["Add text\u{2026}", {"words": "", "x": x / s, "y": y / s}]));
        }
        if matches!(m.last(), Some(v) if v == "-") {
            m.pop();
        }
        m
    }
    /// A free place for a new text.
    pub(super) fn free_place(&self) -> Place {
        let s = self.look.scale;
        let (aw, ah) = self.page_units();
        let (w, h) = (260.0f32.min(aw - 8.0), 32.0);
        // in the middle if there is room, otherwise beside it
        for dx in [0.0, -1.0, 1.0, -2.0, 2.0] {
            let (x, mut y) = ((aw - w) / 2.0 + dx * (w + 20.0), 40.0);
            while x >= 4.0 && x + w <= aw - 4.0 && y + h < ah - 8.0 {
                let r = R::new(x * s, y * s, w * s, h * s).inset(-8.0 * s);
                if !self.items[1].iter().any(|i| i.r.meets(r)) {
                    return Place::of(x, y, w, h, aw, ah);
                }
                y += 8.0;
            }
        }
        Place::of((aw - w) / 2.0, 24.0, w, h, aw, ah)
    }
    /// A place whose middle is at this point.
    pub(super) fn place_here(&self, x: f32, y: f32) -> Place {
        let (aw, ah) = self.page_units();
        Place::of(x - 20.0, y - 14.0, 40.0, 28.0, aw, ah)
    }

    // -------------------------------------------------------------- painting

    /// Tells the player how large the home page is.
    pub(super) fn film_look(&self) {
        if let Some(f) = self.film.as_ref().filter(|_| self.look.home) {
            let (w, h) = self.page();
            f.look(w.max(1.0) as usize, h.max(1.0) as usize, self.dim, self.t.bg);
        }
    }
    /// The parts of the home page where something lies over the wallpaper. They do not touch each other.
    fn over_areas(&self) -> Vec<RECT> {
        let s = self.look.scale;
        let (w, h) = self.page();
        let mut v: Vec<R> = self.items[1].iter().map(|i| self.bounds(&i.what, i.r)).collect();
        v.extend(self.held_at());
        v.extend(self.incog_r.map(|r| r.inset(-16.0 * s)));
        v.extend(self.note_at().map(|r| r.inset(-2.0 * s)));
        // whole points, or two parts could share one
        let mut v: Vec<R> = v.into_iter().map(|r| R::new(r.x.floor().max(0.0), r.y.floor().max(0.0), 0.0, 0.0).join(R::new(r.right().ceil().min(w), r.bottom().ceil().min(h), 0.0, 0.0))).filter(|r| r.x < w && r.y < h && r.right() > 0.0 && r.bottom() > 0.0).collect();
        // those that touch become one, and those where one is hardly larger than two
        'again: loop {
            for a in 0..v.len() {
                for b in a + 1..v.len() {
                    let j = v[a].join(v[b]);
                    if v[a].meets(v[b]) || j.w * j.h <= (v[a].w * v[a].h + v[b].w * v[b].h) * 1.4 {
                        v[a] = j;
                        v.swap_remove(b);
                        continue 'again;
                    }
                }
            }
            break;
        }
        v.iter().map(R::rect).collect()
    }
    /// What lies over the film has changed.
    pub(super) fn film_over(&self) {
        if let Some(f) = &self.film {
            f.over(self.over_areas().into_iter().filter_map(|a| paint::over(a, |c| self.draw_home_top(c))).collect());
        }
    }

    pub(super) fn draw_home(&mut self, c: &mut Canvas) {
        let (w, h) = self.page();
        if let Some(raw) = self.wall.as_ref() {
            let (pw, ph) = (w.max(1.0) as u32, h.max(1.0) as u32);
            if self.wall_fit.as_ref().map(|p| (p.width(), p.height())) != Some((pw, ph)) {
                let mut p = paint::picture(&raw.rgba, raw.w, raw.h, pw, ph, true);
                if let Some(p) = &mut p {
                    // a veil of the theme's background, so that the text is easy to read
                    let (k, b) = ((self.dim * 256.0) as u32, [self.t.bg.2 as u32, self.t.bg.1 as u32, self.t.bg.0 as u32]);
                    for px in p.data_mut().chunks_exact_mut(4) {
                        for (v, b) in px.iter_mut().zip(b) {
                            *v = ((*v as u32 * (256 - k) + b * k) >> 8) as u8;
                        }
                        px[3] = 255;
                    }
                }
                self.wall_fit = p;
            }
        }
        let t = &self.t;
        match &self.wall_fit {
            Some(p) if self.wall.is_some() => c.image(p, 0.0, 0.0, 0.0),
            _ => {
                let lights = [(w, h, w * 0.42, h * 0.62, turn(t.acc, -45.0), 0.34), (0.0, 0.0, w * 0.52, h * 0.34, t.acc, 0.22), (0.0, h * 0.3, w * 0.34, h * 0.95, t.acc, 0.34)];
                c.lights(t.bg, &lights);
            }
        }
        self.draw_home_top(c);
    }

    fn draw_home_top(&self, c: &mut Canvas) {
        let (t, s) = (&self.t, self.look.scale);
        let walled = self.wall.is_some() || self.film.is_some();
        if let Some(r) = self.incog_r {
            if walled {
                c.round4(R::new(r.x - 14.0 * s, r.y - 6.0 * s, r.w + 28.0 * s, r.h + 12.0 * s), [14.0 * s; 4], t.panel, 0.85);
            }
            let st = style(14.0 * s).center().wrap();
            c.text("You are in an incognito tab. Pages you visit here are not saved to history, and their cookies are discarded when the last incognito tab closes.", r, st, if walled { t.text } else { t.muted });
        }
        let held = self.drag.as_ref().filter(|d| d.moved);
        let row = held.is_some_and(|d| d.what == What::MoveAll);
        // the place in the row that something held would go to
        let to = held.filter(|d| matches!(d.what, What::Site(_)) || d.what == What::Add && !self.in_grid(&d.what)).and_then(|d| self.grid_at(d.now.0, d.now.1).map(|g| (g, d)));
        for i in &self.items[1] {
            let gone = held.is_some_and(|d| d.what == i.what);
            if held.is_some() && matches!(i.what, What::Rm(_) | What::Rx(_) | What::MoveAll) || row && self.in_grid(&i.what) {
                continue; // (in the way now, or drawn below)
            }
            if matches!(i.what, What::Panel) && held.is_some() {
                break; // the bar and all buttons on it are the last ones
            }
            if gone {
                if self.in_grid(&i.what) {
                    c.frame(i.r, 16.0 * s, 1.0 * s, t.muted, Some(3.0 * s));
                }
                continue;
            }
            let goal = to.as_ref().is_some_and(|(g, d)| self.in_grid(&i.what) && matches!((g, &i.what), (Some(a), What::Site(b)) if a == b) || g.is_none() && i.what == What::Add && d.what != What::Add);
            self.draw_thing(c, &i.what, i.r, walled, goal);
        }
        if let Some(r) = self.note_at() {
            c.above(r);
            c.round4(r, [14.0 * s; 4], t.panel, 0.9);
            c.text(&self.home_note, r, style(12.0 * s).center(), t.muted);
        }
        if let Some(d) = held {
            for l in &d.lines {
                c.above(*l);
                c.fill(*l, t.acc);
            }
            if d.what == What::Panel {
                // with its buttons
                let from = self.items[1].iter().position(|i| i.what == What::Panel).unwrap_or(usize::MAX);
                for i in self.items[1].iter().skip(from) {
                    self.draw_thing(c, &i.what, i.r.moved(d.at.x - d.r.x, d.at.y - d.r.y), walled, false);
                }
            } else if row {
                for i in self.items[1].iter().filter(|i| self.in_grid(&i.what)) {
                    self.draw_thing(c, &i.what, i.r.moved(d.at.x - d.r.x, d.at.y - d.r.y), walled, false);
                }
            } else {
                self.draw_thing(c, &d.what, d.at, walled, true);
            }
        }
    }

    /// One thing of the home page. `goal`: something held would go there, or it is held itself.
    fn draw_thing(&self, c: &mut Canvas, what: &What, mut r: R, walled: bool, goal: bool) {
        let (t, s, ed) = (&self.t, self.look.scale, self.editing);
        let hot = self.is_hot(Part::Home, what);
        if !c.sees(self.bounds(what, r)) {
            return;
        }
        c.above(r.inset(-5.0 * s));
        let lit = hot || goal;
        // while the page is changed: a line around what can be taken hold of
        let around = |c: &mut Canvas, r: R, round: f32| {
            if ed {
                c.frame(r, round * s, 1.0 * s, t.acc, (!lit).then_some(3.0 * s));
            }
        };
        let button = |c: &mut Canvas, l: &str, on: bool| {
            if on {
                c.round(r, 14.0 * s, t.acc);
            } else if hot || walled || ed {
                c.round(r, 14.0 * s, t.panel2);
            }
            let f = if on { t.acct } else if hot && ed { t.acc } else if hot || walled || ed { t.text } else { t.muted };
            c.text(l, r, style(13.0 * s).center(), f);
        };
        match what {
            What::Title | What::Words(_) => {
                let words = match what {
                    What::Words(id) => self.own.texts.iter().find(|w| w.id == *id),
                    _ => self.own.title.as_ref(),
                };
                if walled {
                    c.glow(r.x + r.w / 2.0, r.y + r.h / 2.0, r.w * 0.8, r.h * 0.85, t.bg, 0.28);
                }
                match words {
                    Some(w) => c.text(&w.text, r, self.words_style(w), hex(&w.color).unwrap_or(t.text)),
                    None => {
                        let (st, a, b) = self.name_widths();
                        c.text("Inte", R::new(r.x, r.y, a + 4.0 * s, r.h), st, t.text);
                        c.text("rust", R::new(r.x + a, r.y, b + 4.0 * s, r.h), st, t.acc);
                    }
                }
                around(c, r.inset(-3.0 * s), 9.0);
            }
            What::Search => {
                let on = !ed && unsafe { GetFocus() } == self.q;
                c.round(r, 27.0 * s, if on { t.panel } else { t.panel2 });
                if on {
                    c.frame(r, 27.0 * s, 1.0 * s, t.acc, None);
                }
                if ed {
                    // the real box is out of the way meanwhile
                    c.text(HINT, R::new(r.x + 27.0 * s, r.y, r.w - 54.0 * s, r.h), style(17.0 * s), t.muted);
                }
                around(c, r, 27.0);
            }
            What::Site(n) => {
                if hot && !ed {
                    r.y -= 3.0 * s;
                }
                self.draw_site(c, *n, r, lit || ed, ed && !lit);
            }
            What::Add => {
                if hot && !ed {
                    r.y -= 3.0 * s;
                }
                c.round(r, 16.0 * s, t.panel);
                c.frame(r, 16.0 * s, 1.0 * s, if lit || ed { t.acc } else { t.line }, (ed && !lit).then_some(3.0 * s));
                let p = R::new(r.x + (r.w - 38.0 * s) / 2.0, r.y + 15.0 * s, 38.0 * s, 38.0 * s);
                c.frame(p, 12.0 * s, 1.0 * s, t.muted, Some(3.0 * s));
                c.icon(PLUS, p.inset(10.0 * s), t.muted, Some(2.0));
                c.text("Add site", R::new(r.x + 7.0 * s, p.bottom() + 7.0 * s, r.w - 14.0 * s, 18.0 * s), style(12.0 * s).center(), t.muted);
            }
            What::Cust => {
                button(c, "Customize", false);
                around(c, r, 14.0);
            }
            What::Rm(_) | What::Rx(_) => {
                c.round(r, 11.0 * s, if hot { (0xea, 0x43, 0x35) } else { (0xd9, 0x30, 0x25) });
                c.icon(CROSS, r.inset(4.0 * s), (255, 255, 255), Some(2.4));
            }
            What::MoveAll => {
                c.round(r, 10.0 * s, if hot { t.acc } else { t.panel2 });
                c.text("Move all", r, style(11.0 * s).center(), if hot { t.acct } else { t.text });
            }
            What::Panel => {
                c.round(r, 18.0 * s, t.panel);
                c.frame(r, 18.0 * s, 1.0 * s, t.line, None);
                c.text(self.panel_text(), R::new(r.x + 14.0 * s, r.y + 14.0 * s, r.w - 28.0 * s, 18.0 * s), style(12.0 * s).center(), if self.home_err.is_empty() { t.muted } else { red(t) });
            }
            w => button(c, self.label(w), *w == What::Done),
        }
    }

    fn draw_site(&self, c: &mut Canvas, n: usize, r: R, on: bool, dash: bool) {
        let (t, s) = (&self.t, self.look.scale);
        let Some(x) = self.sites.get(n) else { return };
        c.round(r, 16.0 * s, t.panel);
        c.frame(r, 16.0 * s, 1.0 * s, if on { t.acc } else { t.line }, dash.then_some(3.0 * s));
        let p = R::new(r.x + (r.w - 38.0 * s) / 2.0, r.y + 15.0 * s, 38.0 * s, 38.0 * s);
        match &x.pic {
            Some(m) => c.image(m, p.x.round(), p.y.round(), 12.0 * s),
            None => form::letter(c, p, &x.letter, x.color, t, s),
        }
        c.text(&x.name, R::new(r.x + 7.0 * s, p.bottom() + 7.0 * s, r.w - 14.0 * s, 18.0 * s), style(12.0 * s).center(), t.muted);
    }

    /// Where the note at the bottom of the home page is, if there is one.
    fn note_at(&self) -> Option<R> {
        if self.home_note.is_empty() {
            return None;
        }
        let s = self.look.scale;
        let (w, h) = self.page();
        let tw = paint::width(&self.home_note, style(12.0 * s)) + 28.0 * s;
        let r = R::new((w - tw) / 2.0, h - 18.0 * s - 28.0 * s, tw, 28.0 * s);
        let bar = self.items[1].iter().find(|i| i.what == What::Panel).map(|i| i.r);
        Some(bar.filter(|b| b.meets(r)).map_or(r, |b| R::new(r.x, b.y - 36.0 * s, r.w, r.h)))
    }
}
