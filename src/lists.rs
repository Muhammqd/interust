// Built-in block lists. Used twice: (1) as Chromium host-resolver rules at startup
// (real network blocking), and (2) inside pages by the shield script.

pub const AD_DOMAINS: &[&str] = &[
    "doubleclick.net", "googlesyndication.com", "googleadservices.com", "adservice.google.com",
    "2mdn.net", "adnxs.com", "adsrvr.org", "advertising.com", "adform.net", "amazon-adsystem.com",
    "criteo.com", "criteo.net", "taboola.com", "outbrain.com", "revcontent.com", "mgid.com",
    "rubiconproject.com", "pubmatic.com", "openx.net", "casalemedia.com", "indexww.com",
    "smartadserver.com", "33across.com", "sharethrough.com", "teads.tv", "yieldmo.com", "media.net",
    "bidswitch.net", "contextweb.com", "lijit.com", "sovrn.com", "adcolony.com", "applovin.com",
    "moatads.com", "adsafeprotected.com", "serving-sys.com", "zedo.com", "popads.net",
    "propellerads.com", "popcash.net", "exoclick.com", "juicyads.com", "trafficjunky.com",
    "adskeeper.com", "adsterra.com", "richpush.co", "ad-maven.com", "admaven.com", "onclickads.net",
    "yandexadexchange.net", "adtng.com", "tsyndicate.com", "clickadu.com", "hilltopads.net",
    // popup networks (the full list is in assets/popup-domains.txt, see popups.rs)
    "effectivegatecpm.com", "highperformanceformat.com", "profitablegatecpm.com", "popmyads.com", "propeller-tracking.com",
    "onclickalgo.com", "onclickgenius.com", "onclkds.com", "adcash.com", "trafficstars.com",
    "galaksion.com", "bidvertiser.com", "revenuehits.com", "onclicksuper.com", "highrevenuegate.com",
    "highcpmgate.com", "exosrv.com", "magsrv.com", "realsrv.com", "tapioni.com",
    "clickaine.com", "dolohen.com", "a-ads.com", "popunderjs.com", "exdynsrv.com",
    "adspyglass.com", "ero-advertising.com", "plugrush.com", "trafficfactory.biz",
];

/// Domains that are left out of the network-level (host-resolver) block, because YouTube's own
/// player requests them and stalls on a black player when the DNS lookup fails (it treats the
/// failure as an ad blocker). They are still blocked inside other sites by the in-page shield
/// (fetch/XHR/script/img/iframe hooks), which is skipped on YouTube/Google hosts (`compat`).
pub const NO_DNS_BLOCK: &[&str] = &[
    "doubleclick.net", "googlesyndication.com", "googleadservices.com", "adservice.google.com",
    "2mdn.net", "google-analytics.com", "googletagmanager.com", "googletagservices.com",
    "analytics.google.com",
];

pub const TRACKER_DOMAINS: &[&str] = &[
    "google-analytics.com", "googletagmanager.com", "googletagservices.com", "analytics.google.com",
    "hotjar.com", "mouseflow.com", "fullstory.com", "crazyegg.com", "mixpanel.com", "segment.io",
    "segment.com", "amplitude.com", "heapanalytics.com", "scorecardresearch.com", "quantserve.com",
    "chartbeat.com", "chartbeat.net", "omtrdc.net", "demdex.net", "krxd.net", "bluekai.com",
    "px.ads.linkedin.com", "snap.licdn.com", "analytics.tiktok.com", "analytics.twitter.com",
    "static.ads-twitter.com", "ads-twitter.com", "bat.bing.com", "clarity.ms", "tr.snapchat.com",
    "analytics.yahoo.com", "mc.yandex.ru", "statcounter.com", "optimizely.com",
    "visualwebsiteoptimizer.com", "nr-data.net", "ads.linkedin.com", "pixel.facebook.com",
    "an.facebook.com", "connect.facebook.net", "adsymptotic.com", "rlcdn.com", "tapad.com",
    "mathtag.com", "agkn.com", "exelator.com", "eyeota.net", "everesttech.net", "bounceexchange.com",
    "appsflyer.com", "adjust.com", "kochava.com", "fingerprintjs.com", "fpjs.io",
];
