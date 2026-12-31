// Runs in every page, and in every page inside it, before the page's own scripts.
(function () {
  try { if (window.__interustGuard) return; Object.defineProperty(window, '__interustGuard', { value: 1 }); } catch (e) { return; }
  var C = __CFG__, host = location.hostname, all = [host];
  // the website that a page lies in counts, too: where blocking is off, it is off for all of it
  try { for (var i = 0, o = location.ancestorOrigins; i < o.length; i++) all.push(new URL(o[i]).hostname); } catch (e) {}
  for (var j = 0; j < all.length; j++) if (C.off.indexOf(all[j]) >= 0) return;
  // They look closely at the browser, to tell people from machines: changed answers would lock the user out.
  if (/(^|\.)(youtube\.com|youtube-nocookie\.com|google\.com|googlevideo\.com|gstatic\.com|ytimg\.com|translate\.goog|challenges\.cloudflare\.com|hcaptcha\.com)$/.test(host)) return;

  if (C.scr > 0) {
    // its own servers are its own business: www.example.com and static.example.com
    var p = host.split('.'), n = p.length, own = '';
    if (n > 1 && !/^[\d.]+$/.test(host)) {
      var k = n > 2 && p[n - 1].length === 2 && /^(co|com|net|org|gov|edu|ac)$/.test(p[n - 2]) ? 3 : 2;
      own = ' *.' + p.slice(-k).join('.');
    }
    var rule = C.scr === 2 ? "script-src 'none'" : "script-src 'self'" + own + " 'unsafe-inline' 'unsafe-eval' blob: data:";
    var done = false, look = new MutationObserver(function () { put(); });
    var put = function () {
      if (done || !document.head) return;
      var m = document.createElement('meta');
      m.httpEquiv = 'Content-Security-Policy';
      m.content = rule;
      document.head.insertBefore(m, document.head.firstChild);
      done = true;
      look.disconnect();
    };
    look.observe(document, { childList: true, subtree: true });
    put();
  }

  var ownPage = false, compat = false;
  function on() { return true; }
/*FINGERPRINT*/
})();
