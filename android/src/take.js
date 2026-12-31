// Runs when the user has said yes: gives this one file to Interust, piece by piece. (`word` belongs to this file only.)
(function (url, word) {
  var ask = window.prompt;
  function say(m) { try { return ask.call(window, 'interust:file', word + ':' + m); } catch (e) { return 'stop'; } }
  function give(b) {
    var at = 0, step = 393216;
    (function next() {
      if (at >= b.size) return say('end:' + b.size);
      var r = new FileReader();
      r.onload = function () {
        at += step;
        if (say('part:' + r.result.slice(r.result.indexOf(',') + 1)) !== 'stop') next();
      };
      r.onerror = function () { say('no'); };
      r.readAsDataURL(b.slice(at, at + step));
    })();
  }
  var kept = window.__interustBlob && window.__interustBlob(url).b;
  if (kept) return give(kept);
  var x = new XMLHttpRequest();
  x.responseType = 'blob';
  x.onload = function () { x.response && x.response.size ? give(x.response) : say('no'); };
  x.onerror = function () { say('no'); };
  try { x.open('GET', url); x.send(); } catch (e) { say('no'); }
})(__URL__, __WORD__);
