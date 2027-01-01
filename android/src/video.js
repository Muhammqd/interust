
// Websites ask which kinds of video the browser can play, and like to take the newest. If the phone has no part that
// plays that kind, the processor has to compute every picture, and the battery pays for it. So the answer is no, and
// they send another kind that every phone plays by itself.
(function () {
  var no = __SLOW__, H = window.HTMLMediaElement;
  // (there it is about telling people from machines, and nobody plays a video)
  if (/(^|\.)(accounts\.google\.com|challenges\.cloudflare\.com|hcaptcha\.com)$/.test(location.hostname)) return;
  function slow(t) {
    t = String(t).toLowerCase();
    return no.some(function (k) { return t.indexOf(k + '.') >= 0 || (k === 'vp09' && /codecs="?vp9/.test(t)); });
  }
  function put(o, name, answer) {
    var was = o && o[name];
    if (typeof was !== 'function') return;
    try { Object.defineProperty(o, name, { configurable: true, writable: true, enumerable: true, value: { f: function (t) { return slow(t) ? answer : was.apply(this, arguments); } }.f }); } catch (e) {}
  }
  put(window.MediaSource, 'isTypeSupported', false);
  put(H && H.prototype, 'canPlayType', '');
  var M = window.MediaCapabilities && MediaCapabilities.prototype, was = M && M.decodingInfo;
  if (was) M.decodingInfo = function (c) {
    if (c && c.video && slow(c.video.contentType)) return Promise.resolve({ supported: false, smooth: false, powerEfficient: false });
    return was.apply(this, arguments);
  };
})();
