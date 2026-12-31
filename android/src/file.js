// Files that a page makes itself (blob: addresses) lie only in the page. This remembers them, with their names,
// because many pages throw them away right after the tap; and hands one over when the user has said yes.
(function () {
  if (window.__interustBlob || /(^|\.)(youtube\.com|youtube-nocookie\.com|googlevideo\.com|challenges\.cloudflare\.com|hcaptcha\.com)$/.test(location.hostname)) return;
  var U = window.URL, files = new Map(), names = new Map(), later = window.setTimeout, B = window.Blob;
  if (!U || !U.createObjectURL || !B) return;
  var make = U.createObjectURL, drop = U.revokeObjectURL, A = window.HTMLAnchorElement && window.HTMLAnchorElement.prototype;
  function key(u) { return String(u).slice(0, 300); }
  U.createObjectURL = function (o) {
    var u = make.apply(this, arguments);
    if (o instanceof B) files.set(u, o);
    return u;
  };
  U.revokeObjectURL = function (u) {
    later(function () { files.delete(u); names.delete(key(u)); }, 60000);
    return drop.apply(this, arguments);
  };
  function note(a) {
    try { if (a && a.download && /^(blob|data):/.test(a.href)) names.set(key(a.href), a.download); } catch (e) {}
  }
  if (A) {
    var click = A.click, send = A.dispatchEvent;
    A.click = function () { note(this); return click.apply(this, arguments); };
    A.dispatchEvent = function () { note(this); return send.apply(this, arguments); };
    window.addEventListener('click', function (e) { note(e.target && e.target.closest && e.target.closest('a')); }, true);
  }
  function open_(name, f) { try { Object.defineProperty(window, name, { value: f }); } catch (e) {} }
  open_('__interustBlob', function (u) {
    var b = files.get(u);
    return { n: names.get(key(u)) || '', s: b ? b.size : 0, t: b ? b.type : '', b: b };
  });
})();
