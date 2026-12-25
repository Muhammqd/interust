// Collects the links or pictures of the page for "Download many links". __W__ is 'links' or 'images'.
(function () {
  var out = [], seen = {}, here = location.href.split('#')[0];
  function add(u, text, kind, width) {
    try { u = new URL(u, document.baseURI); } catch (e) { return; }
    u.hash = ''; u = u.href;
    if (!/^https?:/.test(u) || u === here || seen[u] || out.length >= 2000) return;
    seen[u] = 1; out.push([u, String(text || '').replace(/\s+/g, ' ').trim().slice(0, 120), kind, width || 0]);
  }
  if ('__W__' === 'images') {
    // a picture that links to a picture file is usually the small version of it
    document.querySelectorAll('a[href]').forEach(function (a) {
      if (/\.(jpe?g|png|gif|webp|avif|bmp|tiff?)$/i.test(a.pathname)) add(a.href, a.title || a.textContent, 'image', 9999);
    });
    document.querySelectorAll('img').forEach(function (i) { add(i.currentSrc || i.src, i.alt, 'image', i.naturalWidth); });
  } else {
    document.querySelectorAll('a[href]').forEach(function (a) { add(a.href, a.textContent || a.title, 'link'); });
    document.querySelectorAll('video[src],audio[src],video source[src],audio source[src]').forEach(function (m) {
      add(m.src, '', m.closest('video') ? 'video' : 'audio');
    });
  }
  window.ipc.postMessage('links:' + JSON.stringify({ page: location.href, what: '__W__', items: out }));
})();
