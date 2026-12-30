// Runs in every website while ads are blocked: hides what is left of the ads and skips those of YouTube.
// (The rest of the blocking is blocklist.rs; page.js does the same for Windows.)
(function () {
  if (window.__interust) return;
  try { Object.defineProperty(window, '__interust', { value: 1 }); } catch (e) { return; }
  var css = '.adsbygoogle,ins.adsbygoogle,[id^="google_ads_"],[id^="div-gpt-ad"],[data-ad-slot],[data-ad-client],' +
    '.ad-slot,.adslot,iframe[src*="doubleclick.net"],iframe[src*="googlesyndication"],' +
    '#masthead-ad,ytd-ad-slot-renderer,ytm-promoted-sparkles-web-renderer,ytm-promoted-video-renderer,' +
    'ytm-companion-slot,ytm-paid-content-overlay-renderer,ad-slot-renderer{display:none!important}';
  function hide() {
    if (!document.documentElement) return setTimeout(hide, 20);
    var s = document.createElement('style');
    s.textContent = css;
    document.documentElement.appendChild(s);
  }
  hide();
  if (!/(^|\.)youtube\.com$/.test(location.hostname)) return;
  var ad = false, muted = false;
  setInterval(function () {
    var p = document.querySelector('.html5-video-player'), v = p && p.querySelector('video');
    if (!v) return;
    if (p.classList.contains('ad-showing')) {
      if (!ad) { ad = true; muted = v.muted; }
      v.muted = true;
      v.playbackRate = 16;
      if (isFinite(v.duration) && v.duration > 0) v.currentTime = v.duration;
      var b = document.querySelector('.ytp-skip-ad-button,.ytp-ad-skip-button,.ytp-ad-skip-button-modern');
      if (b) b.click();
    } else if (ad) {
      ad = false;
      v.muted = muted;
      v.playbackRate = 1;
    }
  }, 700);
})();
