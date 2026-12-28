// Injected into every page and frame before the page's own scripts run.
(function () {
  try { if (window.__rbDone) return; Object.defineProperty(window, '__rbDone', { value: true }); } catch (e) { return; }

  // ---- config: baked in when the tab is created, refreshed live by the browser ----
  var C = __CFG__;

  // ---- talking to the browser ----
  // The browser hears only messages with this tab's secret word (bridge.rs), or every website could
  // close tabs, open windows and use the translation key. So the page must never get to see it: the
  // engine's own function is taken now, before the page can put another in its place, and it goes
  // nowhere else.
  var WORD = '__WORD__:', tell = null;
  try { var wv = window.chrome.webview; tell = wv.postMessage.bind(wv); } catch (e) {}
  function send(m) { try { if (tell) tell(WORD + m); } catch (e) {} }
  // What the browser calls in the page. Fixed, or a page could put its own function there and read
  // what it is given (such as the list of sites without shields).
  function open_(name, f) { try { Object.defineProperty(window, name, { value: f }); } catch (e) {} }
  open_('__rbSet', function (c) { C = c; refreshStyle(); });
  // For the memory cleanup. Pages get no hold of it: it helps attacks on the engine.
  var gc = window.gc; try { window.gc = undefined; } catch (e) {} // (it cannot be deleted)
  var gcAt = 0;
  open_('__rbGc', function () { var n = Date.now(); if (gc && n - gcAt > 1000) { gcAt = n; gc(); } });

  var isTop = false;
  try { isTop = (window.top === window); } catch (e) {}
  // the home page: not from a website, so nothing there needs hiding (and its pictures stay clean)
  var ownPage = isTop && !/^(https?|chrome-extension):$/.test(location.protocol);
  var host = location.hostname;
  var isYT = /(^|\.)(youtube\.com|youtube-nocookie\.com)$/.test(host);
  // Google/YouTube pages check the browser closely (bot and ad-blocker detection), so the
  // shield code that changes how the browser behaves stays off on them.
  var compat = /(^|\.)(youtube\.com|youtube-nocookie\.com|google\.com|googlevideo\.com|gstatic\.com|ytimg\.com|translate\.goog)$/.test(host);
  function on() { return !!(C && C.on && C.off.indexOf(host) < 0); }

  // ---- always on: shortcuts ----
  // Browser shortcuts. Reload/back/forward/find/print are left to the engine itself.
  function shortcut(e) {
    var k = (e.key || '').toLowerCase(), c = e.ctrlKey || e.metaKey, a = e.altKey, sh = e.shiftKey;
    if (k === 'f11') return 'fullscreen';
    if (k === 'f12' || (c && sh && k === 'i')) return 'devtools';
    if (k === 'f6' || (a && !c && k === 'd')) return 'url';
    if (c && !a && k === 'tab') return sh ? 'prevtab' : 'nexttab';
    if (c && !a && k === 'pagedown') return 'nexttab';
    if (c && !a && k === 'pageup') return 'prevtab';
    if (c && !a && !sh && /^[1-9]$/.test(k)) return 'tab' + k;
    if (c && sh && k === 't') return 'reopen';
    if (c && sh && k === 'n') return 'incog';
    if (c && sh && k === 'o') return 'bookmarks';
    if (c && !sh && !a) {
      if (k === 't') return 'newtab';
      if (k === 'w' || k === 'f4') return 'closetab';
      if (k === 'l') return 'url';
      if (k === 'h') return 'history';
      if (k === 'j') return 'downloads';
      if (k === 'd') return 'bookmark';
      if (k === 'b') return 'bookmarks';
      if (k === ',') return 'settings';
      if (k === '=' || k === '+') return 'zoomin';
      if (k === '-' || k === '_') return 'zoomout';
      if (k === '0') return 'zoomreset';
    }
    return null;
  }
  window.addEventListener('keydown', function (e) {
    if (!e.isTrusted) return; // pressed by a script, not by a person
    var c = shortcut(e);
    if (c) { e.preventDefault(); e.stopPropagation(); send('key:' + c); }
  }, true);

  window.addEventListener('click', function (e) { if (e.isTrusted) send('click'); }, true);

  // Ctrl + scroll wheel (and touchpad pinch) zooms the page.
  var wheelAt = 0;
  window.addEventListener('wheel', function (e) {
    if (!e.ctrlKey || !e.isTrusted) return;
    e.preventDefault();
    var n = Date.now();
    if (n - wheelAt < 90) return;
    wheelAt = n;
    send('key:' + (e.deltaY < 0 ? 'zoomin' : 'zoomout'));
  }, { passive: false, capture: true });

  // Extension pages get the shortcuts above, but no shields or translation.
  if (location.protocol === 'chrome-extension:') return;

  // ---- popup ads: tell the browser which link is really under the mouse ----
  // The browser opens windows to other websites only for these (see popups.rs). An invisible or
  // empty layer over the page is reported as a click on nothing.
  (function () {
    var downHost = null, downAt = 0, sent = 0;
    function hostOf(u) { try { return new URL(u, location.href).hostname; } catch (e) { return ''; } }
    function linkIn(path) {
      for (var i = 0; i < path.length; i++) {
        var n = path[i], t = n.localName;
        if ((t === 'a' || t === 'area') && n.href) return n;
      }
      return null;
    }
    function hrefOf(a) { var h = a.href; return String(h && h.baseVal !== undefined ? new URL(h.baseVal, location.href) : h); }
    function share(el) { // the part of the window an element covers
      var r = el.getBoundingClientRect(), w = Math.min(r.right, innerWidth) - Math.max(r.left, 0),
        h = Math.min(r.bottom, innerHeight) - Math.max(r.top, 0);
      return w > 0 && h > 0 ? w * h / (innerWidth * innerHeight) : 0;
    }
    function faint(el) {
      for (var n = el, i = 0; n && n.nodeType === 1 && i < 12; n = n.parentElement, i++) if (+getComputedStyle(n).opacity < 0.1) return true;
      return false;
    }
    function hasContent(el) {
      return !!(el.textContent || '').trim() || !!el.querySelector('img,svg,video,canvas,picture,iframe,object') ||
        /^(img|svg|video|canvas|input|textarea|select|button|audio|embed|object|option|path)$/.test(el.localName) ||
        getComputedStyle(el).backgroundImage !== 'none';
    }
    function report(l) {
      var m = JSON.stringify(l.slice(0, 8).map(function (u) { return String(u).slice(0, 3000); }));
      sent = Date.now();
      if (isTop) send('link:' + m); else try { window.top.postMessage({ __rbLink: m }, '*'); } catch (e) {}
    }
    window.addEventListener('pointerdown', function (e) {
      if (!e.isTrusted) return;
      var a = linkIn(e.composedPath());
      downHost = a ? hostOf(hrefOf(a)) : null; downAt = Date.now();
    }, true);
    function click(e) {
      if (!e.isTrusted || (e.type === 'auxclick' && e.button !== 1)) return;
      try {
        var path = e.composedPath().filter(function (n) { return n.nodeType === 1; }), el = path[0], a = linkIn(path);
        if (!el) return;
        var key = e.detail === 0; // Enter on a link that has the focus
        if (a) {
          var u = hrefOf(a), h = hostOf(u);
          var swapped = !key && Date.now() - downAt < 3000 && downHost !== null && downHost !== h && h !== host;
          var layer = !key && h !== host && (faint(a) || share(a) > (isTop ? 0.4 : 0.6) || (!hasContent(a) && !a.title && !a.getAttribute('aria-label')));
          if (/^https?:/.test(u) && !swapped && !layer) return report([u]);
          if (/^https?:/.test(u)) return report([]);
        }
        // a button that carries the address with it, e.g. onclick="window.open('https://...')"
        var found = [];
        path.slice(0, 5).forEach(function (n) {
          if (n === document.body || n === document.documentElement) return;
          for (var i = 0; i < n.attributes.length; i++) {
            var m = n.attributes[i].value.slice(0, 5000).match(/https?:\/\/[^\s"'<>\\)]+/g);
            if (m && !/^(src|srcset|style|poster)$/.test(n.attributes[i].name)) found = found.concat(m);
          }
        });
        if (found.length && !faint(el) && share(el) <= 0.4) return report(found);
        if (!key && (el === document.body || el === document.documentElement || ((share(el) > 0.3 || faint(el)) && !hasContent(el)))) report([]);
      } catch (x) {}
    }
    window.addEventListener('click', click, true);
    window.addEventListener('auxclick', click, true);
    // a form that opens its answer in a new window
    window.addEventListener('submit', function (e) {
      var b = e.submitter;
      if (e.isTrusted && b && Date.now() - downAt < 3000 && !faint(b)) report([b.formAction || e.target.action]);
    }, true);
    if (isTop) window.addEventListener('message', function (e) {
      var d = e.data;
      if (!d || typeof d !== 'object' || typeof d.__rbLink !== 'string') return;
      e.stopImmediatePropagation();
      if (d.__rbLink.length < 30000) send('link:' + d.__rbLink);
    }, true);

    // The browser opens allowed windows as tabs of its own, so window.open has nothing to give
    // back. Ad scripts then lock the page and try again on every click; a stand-in window lets
    // the page go on. Setting its address later asks for the window again.
    if (compat) return;
    function standIn(u) {
      var w = { closed: false, opener: null, name: '', length: 0, focus: function () {}, blur: function () {}, postMessage: function () {},
        close: function () { this.closed = true; }, moveTo: function () {}, resizeTo: function () {}, moveBy: function () {}, resizeBy: function () {},
        scrollTo: function () {}, stop: function () {}, print: function () {}, addEventListener: function () {}, removeEventListener: function () {} };
      var at = u || 'about:blank', go = function (v) { at = String(v); try { at = new URL(at, location.href).href; } catch (e) {} if (/^https?:/.test(at)) real(at); };
      var loc = { assign: go, replace: go, reload: function () {}, toString: function () { return at; } };
      Object.defineProperty(loc, 'href', { get: function () { return at; }, set: go });
      Object.defineProperty(w, 'location', { get: function () { return loc; }, set: go });
      w.document = document.implementation.createHTMLDocument('');
      w.document.write = w.document.writeln = w.document.open = w.document.close = function () {};
      w.window = w.self = w.top = w.parent = w;
      return w;
    }
    var native = window.open, real = function (u) { return native.call(window, u, '_blank'); };
    try {
      window.open = new Proxy(native, { apply: function (f, self, a) {
        var w = Reflect.apply(f, self, a);
        if (w || !on() || !C.pop || /\bnoopener\b|\bnoreferrer\b/.test(String(a[2] || ''))) return w;
        return standIn(a[0] ? String(a[0]) : '');
      } });
    } catch (e) {}
  })();

  // ---- volume boost: route the page's audio/video through a gain stage ----
  // An element that has been routed cannot be un-routed, so nothing is touched until a boost
  // is asked for, and only while the audio engine is running (otherwise it would go silent).
  (function () {
    var boost = 1, ctx = null, gain = null, limiter = null, limited = null, said = '';
    var tapped = new WeakSet(), failed = new WeakSet(), detached = [];
    // Players such as `new Audio()` never enter the document; remember them when they play.
    var oplay = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function () {
      if (!this.isConnected && detached.indexOf(this) < 0) {
        detached.push(this); if (detached.length > 20) detached.shift();
      }
      if (boost !== 1) setTimeout(apply, 0);
      return oplay.apply(this, arguments);
    };
    // Cross-site media without CORS plays as silence when routed, so it must be left alone.
    function safe(el) {
      var s = el.currentSrc || el.src;
      if (!s) return false;
      if (/^(blob|data):/.test(s) || el.crossOrigin !== null) return true;
      try { return new URL(s, location.href).origin === location.origin; } catch (e) { return false; }
    }
    function say(m) { if (m !== said) { said = m; if (isTop) send(m); else window.parent.postMessage({ __rbVolMsg: m }, '*'); } }
    function wire() {
      gain.gain.value = boost;
      var want = boost > 1;
      if (want === limited) return;
      limited = want; gain.disconnect();
      gain.connect(want ? limiter : ctx.destination);
    }
    function apply() {
      if (boost === 1 && !ctx) return;
      if (!ctx) {
        ctx = new AudioContext(); gain = ctx.createGain(); limiter = ctx.createDynamicsCompressor();
        limiter.threshold.value = -3; limiter.knee.value = 0; limiter.ratio.value = 20;
        limiter.attack.value = 0.002; limiter.release.value = 0.15;
        limiter.connect(ctx.destination);
        ctx.addEventListener('statechange', apply);
      }
      wire();
      if (ctx.state !== 'running') { ctx.resume().catch(function () {}); return; }
      var all = [].slice.call(document.querySelectorAll('video,audio')).concat(detached), no = 0, yes = 0;
      all.forEach(function (el) {
        if (tapped.has(el)) { yes++; return; }
        if (!(el.currentSrc || el.src)) return;
        if (failed.has(el) || !safe(el)) { if (!el.paused) no++; return; }
        try { ctx.createMediaElementSource(el).connect(gain); tapped.add(el); yes++; }
        catch (e) { failed.add(el); no++; }
      });
      if (yes) say('vol:ok'); else if (no) say('vol:no');
    }
    function toFrames() {
      for (var i = 0; i < window.frames.length; i++) { try { window.frames[i].postMessage({ __rbVol: boost }, '*'); } catch (e) {} }
    }
    function set(v) { boost = Math.min(6, Math.max(1, +v || 1)); said = ''; apply(); toFrames(); }
    open_('__rbVol', set);
    window.addEventListener('message', function (e) {
      var d = e.data;
      if (!d || typeof d !== 'object') return;
      if ('__rbVol' in d) {
        e.stopImmediatePropagation();
        if (!isTop && e.source === window.parent && +d.__rbVol !== boost) set(d.__rbVol);
      } else if (d.__rbVolMsg === 'vol:ok' || d.__rbVolMsg === 'vol:no') {
        e.stopImmediatePropagation(); say(d.__rbVolMsg);
      }
    }, true);
    document.addEventListener('playing', function () { if (boost !== 1) apply(); }, true);
    ['pointerdown', 'keydown'].forEach(function (n) {
      window.addEventListener(n, function () { if (ctx && ctx.state !== 'running') apply(); }, true);
    });
    setInterval(function () { if (boost !== 1) { apply(); toFrames(); } }, 1500);
  })();

  // ---- passwords ----
  // The page only tells where the box for signing in is, and what was typed into it. The browser decides by
  // the address that the engine reports which passwords belong here, shows them in a list of its own, and
  // gives one to the page only after the user chose it. Only the page itself, not frames in it.
  if (isTop && /^https?:$/.test(location.protocol) && window.origin === location.origin) (function () {
    var D = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value'), at = null, open = false, moved = false, timer = 0;
    var were = new WeakSet(); // boxes for passwords, also while the page shows what is in them
    function val(el) { return D.get.call(el); }
    function isPw(el) { if (el.type === 'password') were.add(el); return were.has(el); }
    function isText(el) { return el.localName === 'input' && /^(text|email|tel|)$/.test(el.type) && !were.has(el); }
    function seen(el) {
      if (!el.isConnected || el.disabled) return false;
      var r = el.getBoundingClientRect();
      if (r.width < 8 || r.height < 6 || getComputedStyle(el).visibility !== 'visible') return false;
      for (var n = el, i = 0; n && n.nodeType === 1 && i < 12; n = n.parentElement, i++) if (+getComputedStyle(n).opacity < 0.1) return false;
      return true;
    }
    function boxes(root) { return [].slice.call(root.querySelectorAll('input')); }
    var NAME = /user|login|e-?mail|identif|account|phone|\u0628\u0631\u064a\u062f|\u0645\u0633\u062a\u062e\u062f\u0645|\u0647\u0627\u062a\u0641/i;
    var said = new WeakMap(), have = false; // what the page said, where we changed it
    function auto(el) { return String((said.has(el) ? said.get(el) : el.getAttribute('autocomplete')) || '').toLowerCase(); }
    // does it look like a box for a user name?
    function named(el) {
      return isText(el) && (el.type === 'email' || /username/.test(auto(el)) || NAME.test([el.name, el.id, el.placeholder, el.getAttribute('aria-label')].join(' ')));
    }
    // the form around it, or the nearest part of the page that has a box for a password, and one for the name
    function around(el) {
      if (el.form) return boxes(el.form);
      var n = el, i = 0, l, first = null;
      for (; n && n.nodeType === 1 && i < 10; n = n.parentElement, i++) {
        if (!(l = boxes(n)).some(isPw)) continue;
        if (l.some(function (x) { return first ? named(x) && seen(x) : isText(x) && seen(x); })) return l;
        first = first || l;
      }
      return first || boxes(el.getRootNode());
    }
    // which box is for the name and which for the password
    function look(el) {
      var l = around(el), pws = l.filter(function (x) { return isPw(x) && seen(x); }), first = pws[0], user = null;
      l.forEach(function (x) { if (isText(x) && /username/.test(auto(x)) && (!user || seen(x))) user = x; });
      if (!user && first) l.slice(0, l.indexOf(first)).forEach(function (x) { if (isText(x) && seen(x) && !/one-time|cc-/.test(auto(x))) user = x; });
      if (!user && !first && isText(el)) user = el;
      return { user: user, pws: pws, all: l };
    }
    function wanted(el) {
      if (el.localName !== 'input' || el.readOnly || !seen(el)) return false;
      if (isPw(el)) return !/new-password/.test(auto(el)) && look(el).pws.length < 3;
      if (!isText(el)) return false;
      if (/username/.test(auto(el))) return true;
      var f = look(el);
      return f.pws.length === 1 ? f.user === el && !/new-password/.test(auto(f.pws[0])) : !f.pws.length && named(el);
    }
    function ask(el) {
      var r = el.getBoundingClientRect();
      at = el; moved = false;
      send('pwask:' + r.left + ',' + r.top + ',' + r.width + ',' + r.height + ',' + window.devicePixelRatio);
    }
    // There are passwords for this website: then the engine's own list of what was typed before must not
    // lie on ours.
    open_('__rbPwHere', function () { have = true; });
    window.addEventListener('pointerdown', function (e) {
      var el = e.composedPath()[0];
      if (!have || !e.isTrusted || !el || el.nodeType !== 1 || said.has(el) || !wanted(el) || !isText(el)) return;
      said.set(el, el.getAttribute('autocomplete'));
      el.setAttribute('autocomplete', 'off');
    }, true);
    function bye() { if (open) { open = false; send('pwbye'); } }
    open_('__rbPwList', function (v) { open = !!v; });
    window.addEventListener('click', function (e) {
      var el = e.composedPath()[0];
      if (!e.isTrusted || !el || el.nodeType !== 1) return;
      if (wanted(el)) ask(el); else bye();
      if (e.button === 0) pressed(e.composedPath());
    }, true);
    window.addEventListener('keydown', function (e) {
      var el = e.composedPath()[0], k = e.key;
      if (!e.isTrusted || !el || el.nodeType !== 1 || e.isComposing) return;
      if (open) {
        if (k === 'ArrowDown' || k === 'ArrowUp' || k === 'Escape' || (k === 'Enter' && moved)) {
          e.preventDefault(); e.stopImmediatePropagation();
          moved = true;
          send('pwkey:' + k);
          return;
        }
        if (!/^(Shift|Control|Alt|Meta)$/.test(k)) bye();
      } else if (k === 'ArrowDown' && !e.ctrlKey && !e.shiftKey && !e.altKey && el.localName === 'input' && !el.hasAttribute('list') && wanted(el)) ask(el);
      if (k === 'Enter' && el.localName === 'input') typed(el);
    }, true);
    ['scroll', 'resize', 'blur', 'pagehide', 'wheel'].forEach(function (n) {
      window.addEventListener(n, function (e) { if (n !== 'blur' || e.target === window || e.target === at) bye(); }, { capture: true, passive: true });
    });

    // ---- filling in, after the user chose
    function put(el, v) {
      if (!el || val(el) === v) return;
      try { el.focus({ preventScroll: true }); } catch (e) {}
      D.set.call(el, v);
      ['input', 'change'].forEach(function (n) {
        el.dispatchEvent(n === 'input' ? new InputEvent(n, { bubbles: true, composed: true, inputType: 'insertReplacementText' }) : new Event(n, { bubbles: true }));
      });
    }
    open_('__rbPw', function (user, pass) {
      open = false;
      var el = at && at.isConnected && seen(at) ? at : null;
      if (!el) { // from the button in the toolbar
        var l = boxes(document);
        el = l.filter(function (x) { return isPw(x) && seen(x); })[0] || l.filter(wanted)[0];
      }
      if (!el) return;
      var f = look(el), old = f.pws.filter(function (x) { return /current-password/.test(auto(x)); })[0];
      if (f.user && user && seen(f.user) && !f.user.readOnly) put(f.user, user);
      var pw = isPw(el) ? el : old || (f.pws.length < 3 ? f.pws[0] : null);
      if (pw && !/new-password/.test(auto(pw))) put(pw, pass);
      at = null;
    });

    // ---- what was typed, so that the browser can offer to keep it
    function anyPw() { return boxes(document).some(function (x) { return isPw(x) && seen(x); }); }
    // it counts as signed in when the box for the password is gone
    function watch(el) {
      clearInterval(timer);
      var n = 0;
      timer = setInterval(function () {
        if (++n > 40) return clearInterval(timer);
        if (!seen(el) && !anyPw()) { clearInterval(timer); send('pwok'); }
      }, 500);
    }
    function typed(el) {
      try {
        var f = look(el), l = f.pws.filter(function (x) { return val(x); }), pw = null;
        if (l.length === 1) pw = l[0];
        // a new account or another password: it is typed twice, after the old one
        else if (l.length > 1 && val(l[l.length - 1]) === val(l[l.length - 2])) pw = l[l.length - 1];
        else if (l.length === 2 && /current-password/.test(auto(l[0]))) pw = l[1];
        var user = f.user && val(f.user) || '';
        if (!user) f.all.forEach(function (x) { if (!user && isText(x) && !seen(x) && (/username/.test(auto(x)) || x.type === 'email' || /^(username|user|login|email|identifier|loginfmt)$/i.test(x.name))) user = val(x); });
        if (pw) {
          send('pwtry:' + JSON.stringify([user, val(pw)]));
          watch(pw);
        } else if (user && !f.pws.length) send('pwuser:' + user);
      } catch (x) {}
    }
    window.addEventListener('submit', function (e) {
      if (!e.isTrusted || !e.target.elements) return;
      var l = boxes(e.target), el = l.filter(isPw)[0] || l.filter(named)[0];
      if (el) typed(el);
    }, true);
    function pressed(path) {
      for (var i = 0; i < path.length && i < 6; i++) {
        var b = path[i];
        if (b.nodeType !== 1 || b.localName === 'a' || b.localName === 'label' || (b.localName === 'input' && !/^(submit|button|image)$/.test(b.type))) return;
        if (!/^(button|input)$/.test(b.localName) && b.getAttribute('role') !== 'button') continue;
        // not the eye that shows the password, and not "Forgot password?"
        var t = (b.localName === 'input' ? val(b) : b.textContent || '').trim();
        if (b.localName !== 'input' && (t.length < 2 || /show|hide|forg|reset|\u0625\u0638\u0647\u0627\u0631|\u0625\u062e\u0641\u0627\u0621|\u0646\u0633\u064a\u062a/i.test(t))) return;
        var l = b.form ? boxes(b.form) : null, el = null;
        if (!l) for (var n = b, j = 0; n && n.nodeType === 1 && j < 8 && !el; n = n.parentElement, j++) el = boxes(n).filter(function (x) { return seen(x) && val(x) && (isPw(x) || wanted(x)); }).sort(function (x, y) { return isPw(y) - isPw(x); })[0];
        else el = l.filter(function (x) { return isPw(x) && val(x); })[0] || l.filter(function (x) { return val(x) && wanted(x); })[0];
        if (el) typed(el);
        return;
      }
    }
    // The next page after signing in: is there a box for a password again? Then it did not work.
    open_('__rbPwSee', function () { setTimeout(function () { send(anyPw() ? 'pwno' : 'pwok'); }, 900); });
  })();

  // ---- Chrome Web Store: an install button of our own (the store's is for Chrome only) ----
  if (isTop && host === 'chromewebstore.google.com') {
    var addBtn = null;
    setInterval(function () {
      var onItem = /^\/detail\/(?:[^\/]+\/)?[a-p]{32}$/.test(location.pathname);
      if (!addBtn && document.body) {
        addBtn = document.createElement('button');
        addBtn.textContent = 'Add to Interust';
        addBtn.style.cssText = 'position:fixed;right:24px;bottom:24px;z-index:2147483647;border:0;border-radius:24px;' +
          'padding:14px 22px;background:#1a73e8;color:#fff;font:600 14px Segoe UI,system-ui,sans-serif;' +
          'box-shadow:0 4px 18px #0006;cursor:pointer';
        addBtn.addEventListener('click', function (e) {
          if (!e.isTrusted) return;
          send('crx:install');
          addBtn.textContent = 'Downloading\u2026';
          setTimeout(function () { addBtn.textContent = 'Add to Interust'; }, 5000);
        });
        document.body.appendChild(addBtn);
      }
      if (addBtn) addBtn.style.display = onItem ? 'block' : 'none';
    }, 500);
  }

  function onRoot(fn) {
    if (document.documentElement) { fn(document.documentElement); return; }
    var mo = new MutationObserver(function () {
      if (document.documentElement) { mo.disconnect(); fn(document.documentElement); }
    });
    mo.observe(document, { childList: true });
  }

  // ---- shields: request blocking inside the page ----
  function matchList(list, h) {
    for (var i = 0; i < list.length; i++) {
      var d = list[i];
      if (h === d || (h.length > d.length && h.slice(-d.length - 1) === '.' + d)) return true;
    }
    return false;
  }
  function blocked(u) {
    if (!on() || !u || compat) return false;
    try {
      var h = new URL(String(u), location.href).hostname;
      if (C.ads && matchList(C.adD, h)) return true;
      if (C.trk && matchList(C.trD, h)) return true;
    } catch (e) {}
    return false;
  }

  var of = window.fetch;
  if (of) {
    window.fetch = function (i) {
      var u = (typeof i === 'string') ? i : (i && i.url);
      if (blocked(u)) return Promise.reject(new TypeError('Failed to fetch'));
      return of.apply(this, arguments);
    };
  }
  var oo = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (m, u) {
    if (blocked(u)) arguments[1] = 'about:blank';
    return oo.apply(this, arguments);
  };
  if (navigator.sendBeacon) {
    var ob = navigator.sendBeacon.bind(navigator);
    navigator.sendBeacon = function (u) { return blocked(u) ? false : ob.apply(null, arguments); };
  }
  // A blocked element must still report failure, otherwise pages wait for it forever.
  function failEl(el) {
    setTimeout(function () { try { el.dispatchEvent(new Event('error')); } catch (e) {} }, 0);
  }
  function hookSrc(proto, prop) {
    try {
      var d = Object.getOwnPropertyDescriptor(proto, prop);
      if (!d || !d.set) return;
      Object.defineProperty(proto, prop, {
        get: d.get, enumerable: d.enumerable, configurable: true,
        set: function (v) { if (blocked(v)) { failEl(this); return; } d.set.call(this, v); }
      });
    } catch (e) {}
  }
  hookSrc(HTMLScriptElement.prototype, 'src');
  hookSrc(HTMLImageElement.prototype, 'src');
  hookSrc(HTMLIFrameElement.prototype, 'src');
  var oSA = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (n, v) {
    if ((n === 'src' || n === 'data-src') && /^(SCRIPT|IMG|IFRAME)$/.test(this.tagName) && blocked(v)) { failEl(this); return; }
    return oSA.apply(this, arguments);
  };

  // ---- shields: hide ad containers ----
  var styleEl = null;
  var AD_CSS = '.adsbygoogle,ins.adsbygoogle,[id^="google_ads_"],[id^="div-gpt-ad"],[data-ad-slot],[data-ad-client],' +
    '.ad-slot,.adslot,iframe[src*="doubleclick.net"],iframe[src*="googlesyndication"],' +
    '#masthead-ad,ytd-ad-slot-renderer,' +
    'ytd-banner-promo-renderer,ytd-promoted-sparkles-web-renderer,ytd-display-ad-renderer,' +
    'ytd-in-feed-ad-layout-renderer,ytd-companion-slot-renderer{display:none!important}';
  function refreshStyle() { if (styleEl) styleEl.disabled = !(on() && C.ads); }
  onRoot(function (root) {
    styleEl = document.createElement('style');
    styleEl.textContent = AD_CSS;
    root.appendChild(styleEl);
    refreshStyle();
  });

  // ---- YouTube: skip video ads ----
  if (/(^|\.)youtube\.com$/.test(host) && isTop) {
    var wasAd = false, savedMuted = false;
    setInterval(function () {
      if (!(on() && C.ads)) return;
      var p = document.querySelector('.html5-video-player');
      var v = p && p.querySelector('video');
      var ad = !!(p && p.classList.contains('ad-showing'));
      if (ad && v) {
        if (!wasAd) { savedMuted = v.muted; wasAd = true; }
        v.muted = true;
        v.playbackRate = 16;
        if (isFinite(v.duration) && v.duration > 0) v.currentTime = v.duration;
        var b = document.querySelector('.ytp-skip-ad-button,.ytp-ad-skip-button,.ytp-ad-skip-button-modern');
        if (b) b.click();
      } else if (wasAd && v) {
        wasAd = false; v.muted = savedMuted; v.playbackRate = 1;
      }
      var cl = document.querySelector('.ytp-ad-overlay-close-button');
      if (cl) cl.click();
    }, 700);

    // Video quality cap: lower quality means far less memory, CPU and GPU use.
    var QL = ['tiny', 'small', 'medium', 'large', 'hd720', 'hd1080', 'hd1440', 'hd2160', 'highres'];
    var QMAP = { 1080: 'hd1080', 720: 'hd720', 480: 'large', 360: 'medium' };
    var lean = 0;
    open_('__rbLean', function () { lean = 1; });
    setInterval(function () {
      var cap = (C && C.vq) | 0;
      if (lean && (!cap || cap > 480)) cap = 480;
      if (!cap) return;
      var p = document.getElementById('movie_player');
      if (!p || !p.getPlaybackQuality || !p.setPlaybackQualityRange) return;
      var target = QMAP[cap], cur = p.getPlaybackQuality();
      if (QL.indexOf(cur) > QL.indexOf(target)) {
        try {
          var av = p.getAvailableQualityLevels ? p.getAvailableQualityLevels() : [];
          if (!av.length || av.indexOf(target) >= 0) p.setPlaybackQualityRange(target, target);
        } catch (e) {}
      }
    }, 2000);
  }

  // ---- shields: block scripts (page-level policy) ----
  if (on() && C.scr > 0 && !compat) {
    var pol = C.scr === 2 ? "script-src 'none'" : "script-src 'self' 'unsafe-inline' 'unsafe-eval' blob: data:";
    var done = false;
    var mo2 = new MutationObserver(function () { put(); });
    var put = function () {
      if (done || !document.head) return;
      var m = document.createElement('meta');
      m.httpEquiv = 'Content-Security-Policy';
      m.content = pol;
      document.head.insertBefore(m, document.head.firstChild);
      done = true; mo2.disconnect();
    };
    mo2.observe(document, { childList: true, subtree: true });
    put();
  }

  // ---- shields: cookies ----
  if (on() && C.ck > 0 && !compat) {
    var third = false;
    if (!isTop) { try { third = (window.top.location.hostname !== host); } catch (e) { third = true; } }
    if (C.ck === 2 || third) {
      try {
        Object.defineProperty(document, 'cookie', { get: function () { return ''; }, set: function () {}, configurable: true });
      } catch (e) {}
    }
  }

  // ---- shields: fingerprint protection ----
  if (on() && (C.fp && !ownPage) && !compat) {
    var seed = (C.seed | 0) || 1234567;
    var rnd = function () { seed = (seed * 1664525 + 1013904223) | 0; return (seed >>> 0) / 4294967296; };
    var def = function (o, p, v) { try { Object.defineProperty(o, p, { get: function () { return v; }, configurable: true }); } catch (e) {} };
    def(navigator, 'hardwareConcurrency', 4);
    def(navigator, 'deviceMemory', 8);
    def(navigator, 'plugins', []);
    def(navigator, 'mimeTypes', []);

    try {
      var gid = CanvasRenderingContext2D.prototype.getImageData;
      var perturb = function (data) {
        for (var i = 0; i < data.length; i += 4 * 61) data[i] = (data[i] + ((rnd() * 3) | 0)) & 255;
      };
      CanvasRenderingContext2D.prototype.getImageData = function () {
        var d = gid.apply(this, arguments); perturb(d.data); return d;
      };
      var noisy = function (c) {
        try {
          var ctx = c.getContext && c.getContext('2d');
          if (!ctx || !c.width || !c.height || c.width * c.height > 4000000) return;
          var d = gid.call(ctx, 0, 0, c.width, c.height); perturb(d.data); ctx.putImageData(d, 0, 0);
        } catch (e) {}
      };
      var tdu = HTMLCanvasElement.prototype.toDataURL;
      HTMLCanvasElement.prototype.toDataURL = function () { noisy(this); return tdu.apply(this, arguments); };
      var tb = HTMLCanvasElement.prototype.toBlob;
      HTMLCanvasElement.prototype.toBlob = function () { noisy(this); return tb.apply(this, arguments); };
    } catch (e) {}

    ['WebGLRenderingContext', 'WebGL2RenderingContext'].forEach(function (n) {
      try {
        var P = window[n] && window[n].prototype; if (!P) return;
        var gp = P.getParameter;
        P.getParameter = function (p) {
          if (p === 37445) return 'Google Inc.';
          if (p === 37446) return 'ANGLE (Generic Renderer)';
          return gp.apply(this, arguments);
        };
      } catch (e) {}
    });

    try {
      var gcd = AudioBuffer.prototype.getChannelData;
      AudioBuffer.prototype.getChannelData = function () {
        var a = gcd.apply(this, arguments);
        if (!this.__rbn) { this.__rbn = 1; for (var i = 0; i < a.length; i += 100) a[i] += (rnd() - 0.5) * 1e-7; }
        return a;
      };
    } catch (e) {}
  }

  // ---- Brave Search: Enter must search ----
  // Its search box is a multi-line field, so if the page's own key handler does not run, Enter
  // (or anything else that inserts a line break) only adds a new line. Shift+Enter still does.
  if (host === 'search.brave.com') {
    var shiftHeld = false, enterAt = 0;
    window.addEventListener('keydown', function (e) {
      if (e.key === 'Shift') shiftHeld = true;
      if (e.key === 'Enter' && !e.isComposing) enterAt = Date.now();
    }, true);
    window.addEventListener('keyup', function (e) { if (e.key === 'Shift') shiftHeld = false; }, true);
    window.addEventListener('blur', function () { shiftHeld = false; });
    window.addEventListener('beforeinput', function (e) {
      if (e.inputType !== 'insertLineBreak' && e.inputType !== 'insertParagraph') return;
      var box = e.target, recent = Date.now() - enterAt < 1000;
      if (!box || box.tagName !== 'TEXTAREA' || box !== document.querySelector('textarea')) return;
      if (recent && shiftHeld) return;
      e.preventDefault();
      var q = box.value.trim();
      if (recent && q) {
        var m = /^\/(ask|images|news|videos)\b/.exec(location.pathname);
        location.href = '/' + (m ? m[1] : 'search') + '?q=' + encodeURIComponent(q);
      }
    }, true);
  }

  // ---- translation: with a Microsoft key (C.tk) the text is translated in place through Rust;
  // without one, Rust opens the page through Google's website translator ----
  if (isTop && host) {
    var NAMES = { en: 'English', ar: 'Arabic', fr: 'French', es: 'Spanish', de: 'German', tr: 'Turkish', ru: 'Russian',
      fa: 'Persian', ku: 'Kurdish (Kurmanji)', ckb: 'Kurdish (Sorani)', 'zh-CN': 'Chinese', zh: 'Chinese', hi: 'Hindi',
      pt: 'Portuguese', it: 'Italian', ja: 'Japanese', ko: 'Korean' };
    var base = function (l) { return String(l || '').toLowerCase().split(/[-_]/)[0]; };
    var guess = function () {
      var t = ((document.body && document.body.innerText) || '').slice(0, 2000), n = t.length || 1;
      var cnt = function (re) { var m = t.match(re); return m ? m.length : 0; };
      if (cnt(/[\u0600-\u06FF]/g) / n > 0.25) return 'ar';
      if (cnt(/[\u0400-\u04FF]/g) / n > 0.25) return 'ru';
      if (cnt(/[\u3040-\u30FF]/g) / n > 0.15) return 'ja';
      if (cnt(/[\u4E00-\u9FFF]/g) / n > 0.2) return 'zh-CN';
      if (cnt(/[\uAC00-\uD7AF]/g) / n > 0.2) return 'ko';
      if (cnt(/[\u0900-\u097F]/g) / n > 0.25) return 'hi';
      return '';
    };

    // The message bar is built without innerHTML or <style>, which strict sites forbid.
    var bar = null, barTimer = 0;
    var hideBar = function () { clearTimeout(barTimer); if (bar) { bar.remove(); bar = null; } };
    var showBar = function (text, buttons, ms) {
      hideBar();
      bar = document.createElement('div');
      bar.style.cssText = 'all:initial;position:fixed;top:12px;right:12px;z-index:2147483647';
      var b = document.createElement('div');
      b.style.cssText = 'display:flex;gap:10px;align-items:center;max-width:460px;background:#292a2d;color:#e8eaed;' +
        'font:13px Segoe UI,system-ui,sans-serif;padding:10px 14px;border-radius:12px;box-shadow:0 6px 24px #0008;' +
        'border:1px solid #3c4043;direction:ltr';
      var s = document.createElement('span'); s.textContent = text; b.appendChild(s);
      (buttons || []).forEach(function (x, i) {
        var e = document.createElement('button');
        e.textContent = x[0];
        e.style.cssText = 'border:0;border-radius:8px;padding:7px 12px;cursor:pointer;font:inherit;white-space:nowrap;' +
          (i ? 'background:#35363a;color:#e8eaed' : 'background:#8ab4f8;color:#202124;font-weight:600');
        e.onclick = x[1]; b.appendChild(e);
      });
      bar.attachShadow({ mode: 'closed' }).appendChild(b);
      document.documentElement.appendChild(bar);
      if (ms) barTimer = setTimeout(hideBar, ms);
    };

    var active = false, target = '', page = Math.random().toString(36).slice(2), seq = 0;
    var done = new Map();     // text node -> { src, out }
    var cache = new Map();    // source text -> translation, for the current target
    var waiting = new Map();  // source text -> [nodes], not sent yet
    var flying = new Map();   // request id -> { q, nodes, tries }
    var watcher = null, scanTimer = 0, finished = 0, total = 0, sheet = null;
    var SKIP = 'script,style,noscript,textarea,input,select,code,pre,kbd,svg,math,[translate="no"],.notranslate,[contenteditable=""],[contenteditable="true"]';
    var entity = { '&amp;': '&', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#39;': "'" };

    var put = function (node, src, out) {
      if (!active || node.nodeValue.trim() !== src) return; // changed meanwhile
      if (!/&/.test(src)) out = out.replace(/&(amp|lt|gt|quot|#39);/g, function (m) { return entity[m]; });
      var full = node.nodeValue, a = full.match(/^\s*/)[0], z = full.match(/\s*$/)[0];
      done.set(node, { src: full, out: a + out + z });
      node.nodeValue = a + out + z;
      if (node.parentElement) node.parentElement.setAttribute('data-rb-tr', '');
    };
    var scan = function () {
      scanTimer = 0;
      if (!active || !document.body) return;
      done.forEach(function (v, n) { if (!n.isConnected) done.delete(n); });
      var w = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
        acceptNode: function (n) {
          if (n.nodeType === 1) return n.matches(SKIP) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_SKIP;
          return NodeFilter.FILTER_ACCEPT;
        }
      });
      for (var n; (n = w.nextNode());) {
        var s = n.nodeValue.trim(), d = done.get(n);
        if (d && d.out === n.nodeValue) continue;
        if (!s || s.length > 5000 || !/\p{L}/u.test(s)) continue;
        if (cache.has(s)) { put(n, s, cache.get(s)); continue; }
        var list = waiting.get(s);
        if (list) { if (list.indexOf(n) < 0) list.push(n); continue; }
        var busy = false;
        flying.forEach(function (f) { var i = f.q.indexOf(s); if (i >= 0) { busy = true; if (f.nodes[i].indexOf(n) < 0) f.nodes[i].push(n); } });
        if (!busy) { waiting.set(s, [n]); total++; }
      }
      pump();
    };
    var later = function () { if (active && !scanTimer) scanTimer = setTimeout(scan, 600); };
    var post = function (r) { send('tr:' + JSON.stringify({ r: r, q: flying.get(r).q })); };
    var pump = function () {
      while (active && flying.size < 3 && waiting.size) {
        var q = [], nodes = [], chars = 0;
        waiting.forEach(function (list, s) {
          if (q.length >= 60 || (q.length && chars + s.length > 5000)) return;
          q.push(s); nodes.push(list); chars += s.length;
        });
        q.forEach(function (s) { waiting.delete(s); });
        var r = page + (++seq);
        flying.set(r, { q: q, nodes: nodes, tries: 0 });
        post(r);
      }
      if (!active || !total) return;
      if (flying.size) showBar('Translating to ' + (NAMES[target] || target) + '\u2026 ' + Math.floor(100 * finished / total) + '%', [['Stop', original]]);
      else { showBar('Translated to ' + (NAMES[target] || target), [['Show original', original], ['Close', hideBar]], 6000); total = finished = 0; }
    };
    open_('__rbTrDone', function (r, out, err) {
      var f = flying.get(r);
      if (!f) return;
      if (err === 'busy' && f.tries++ < 20) { setTimeout(function () { if (flying.has(r)) post(r); }, 1500); return; }
      if (!out) {
        original();
        showBar('Translation failed. ' + err, (APP ? [] : [['Use Google instead', function () { hideBar(); send('trpage:'); }]]).concat([['Try again', start], ['Close', hideBar]]));
        return;
      }
      flying.delete(r);
      f.q.forEach(function (s, i) {
        cache.set(s, out[i]); finished++;
        f.nodes[i].forEach(function (n) { put(n, s, out[i]); });
      });
      pump();
    });
    var original = function () {
      active = false;
      if (watcher) watcher.disconnect();
      waiting.clear(); flying.clear(); total = finished = 0;
      done.forEach(function (v, n) {
        if (n.nodeValue === v.out) n.nodeValue = v.src;
        if (n.parentElement) n.parentElement.removeAttribute('data-rb-tr');
      });
      done.clear(); hideBar();
    };
    var start = function () {
      if (active || !document.body) return;
      if (target !== C.tl) { cache.clear(); target = C.tl; }
      active = true;
      if (!sheet) {
        try { // let each piece of text follow its own direction (Arabic, Kurdish, Persian)
          sheet = new CSSStyleSheet(); sheet.replaceSync('[data-rb-tr]{unicode-bidi:plaintext}');
          document.adoptedStyleSheets = [].concat([].slice.call(document.adoptedStyleSheets || []), [sheet]);
        } catch (e) {}
      }
      if (!watcher) watcher = new MutationObserver(later);
      watcher.observe(document.body, { childList: true, subtree: true, characterData: true });
      scan();
      if (!total && !done.size) { original(); showBar('There is no text to translate on this page.', null, 4000); }
    };
    // Sites that are really apps: Google's website translator only shows their empty frame.
    var APP = /(^|\.)(youtube\.com|google\.com|facebook\.com|messenger\.com|instagram\.com|x\.com|twitter\.com|tiktok\.com|whatsapp\.com|telegram\.org|discord\.com|netflix\.com|linkedin\.com|chatgpt\.com|claude\.ai)$/.test(host);
    var YT_HAS = /^(en|ar|fa|tr|fr|es|de|ru|hi|pt|it|ja|ko|zh-CN)$/; // YouTube has no Kurdish
    var appHelp = function () {
      var name = NAMES[C.tl] || C.tl, b = [], text;
      if (isYT && YT_HAS.test(C.tl)) {
        if (base(document.documentElement.lang) !== base(C.tl)) {
          var u = new URL(location.href);
          u.searchParams.set('hl', C.tl); u.searchParams.set('persist_hl', '1');
          location.href = u.href; return;
        }
        text = 'YouTube is already in ' + name + '. To translate video titles and comments too, add a Microsoft Translator key in Settings.';
      } else text = 'Google cannot translate this site as a page. For ' + name + ' here, add a free Microsoft Translator key in Settings, or select some text and press the button again.';
      showBar(text, [['Open Settings', function () { hideBar(); send('key:settings'); }], ['Close', hideBar]]);
    };
    // A translated page that is still empty after a while will not load any more.
    if (/\.translate\.goog$/.test(host)) {
      window.addEventListener('load', function () {
        setTimeout(function () {
          var n = 0, w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
          for (var t; (t = w.nextNode()) && n < 150;) {
            var p = t.parentElement;
            if (p && !p.closest('script,style,noscript,template,#gt-nvframe') && p.getClientRects().length) n += t.nodeValue.trim().length;
          }
          if (n < 150) showBar('This page does not seem to work in Google Translate.', [['Show original', function () { hideBar(); send('trback'); }], ['Close', hideBar]]);
        }, 8000);
      });
    }
    // toolbar button
    open_('__rbTr', function () {
      if (active) { original(); return; }
      if (C.tk) { start(); return; }
      var sel = '';
      try { sel = String(window.getSelection()).trim(); } catch (e) {}
      if (APP && !sel) { appHelp(); return; }
      send('trpage:' + sel.slice(0, 1500));
    });

    var check = function () {
      if (active || !C || !(C.tr > 0) || (APP && !C.tk) || /\.translate\.goog$/.test(host) || /(^|\.)google\./.test(host)) return;
      var l = base(document.documentElement.getAttribute('lang')), g = guess();
      // Trust the script on screen over a wrong lang attribute
      if (g && !(g === 'ar' && /^(ar|fa|ku|ckb|ur|ps|ug)$/.test(l))) l = g;
      if (!l || base(l) === base(C.tl)) return;
      if (C.tr === 2) { if (C.tk) start(); else send('trauto'); return; }
      try { if (sessionStorage.getItem('__rbNoTr')) return; } catch (e) {}
      showBar('Translate this page' + (NAMES[l] ? ' from ' + NAMES[l] : '') + ' to ' + (NAMES[C.tl] || C.tl) + '?', [
        ['Translate', function () { hideBar(); if (C.tk) start(); else send('trpage:'); }],
        ['No thanks', function () { hideBar(); try { sessionStorage.setItem('__rbNoTr', '1'); } catch (e) {} }]
      ]);
    };
    if (document.readyState === 'complete') setTimeout(check, 700);
    else window.addEventListener('load', function () { setTimeout(check, 700); });
  }
})();
