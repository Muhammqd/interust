<p align="center"><img src=".github/images/icon.png" width="150" alt="The logo of Interust"></p>
<h1 align="center">Interust</h1>
<p align="center">A web browser for Windows and Android that stays light on memory.</p>
<p align="center">
  <a href="../../releases/latest/download/Interust-Setup.exe"><img src=".github/images/download.png" height="46" alt="Download for Windows"></a>
  &nbsp;
  <a href="../../releases/download/android-test/Interust.apk"><img src=".github/images/download-android.png" height="46" alt="Download for Android"></a>
</p>
<p align="center"><sub>Free. For Windows 10 and 11, 64-bit, and for phones with Android 8 or newer. Please read the <a href="#disclaimer">disclaimer</a> first.</sub><br><br></p>

<p align="center">
  <img src=".github/images/home.webp" alt="The home page of Interust: a search box and your own sites">
</p>

## Light on memory

Interust itself is one small program, written in Rust. Only websites need the web engine, so while none is open, the engine is not running at all. Go back to the home page and its memory is given back after a few seconds.

The number in the toolbar always shows how much memory Interust uses. You can set a limit, let unused tabs sleep and lower the quality of YouTube videos.

## What it can do

- **Blocks ads and trackers.** Popups and pages that send you to an ad are stopped, too.
- **Installs extensions from the Chrome Web Store.** Not every one works, because there are no extension buttons in the toolbar.
- **Downloads fast.** Big files come in several parts at once, and go on after a lost connection or a restart.
- **Translates pages** into 16 languages, among them Arabic and Kurdish.
- **Makes quiet videos louder** with a volume boost.
- **Suggests pages while you type**, from your own history and bookmarks. What you type is sent to nobody before you press Enter.
- **Takes your bookmarks and history along.** One click copies them from Chrome, Edge, Brave, Opera, Firefox and others.
- **Saves your passwords.** It asks after you sign in, and fills them in only on the website they belong to, when you choose to. They stay on your computer, locked by Windows. You can import them from other browsers.
- **Can be your default browser.** Links in other programs then open in Interust. The button for it is in Settings.
- **Keeps your tabs.** Group them, let them stay open next to the clock, or have them back at the next start.

<p align="center"><img src=".github/images/downloads.webp" alt="The list of downloads"></p>

## Make it yours

Pick a theme or your own three colours, and put a picture or a moving wallpaper behind the home page. Press *Customize* there to drag everything to where you want it, take away what you do not need, and add your own sites and texts.

<p align="center"><img src=".github/images/themes.webp" alt="The home page in four themes"></p>

## On your phone

Interust for Android has the same home page, and most of what the Windows version can do:

- **Blocks ads, trackers and popups**, with a list of more than 100,000 ad servers.
- **Puts the bars where you want them.** At the top, or at the lower edge where your thumb reaches them.
- **Downloads** can be paused, continued, cancelled and limited in speed.
- **Tab groups**, with a name and a colour, so that many tabs stay in order.
- **Loads large files in several parts at once**, and goes on where it stopped, in the folder and at the hours that you choose.
- **Saves your passwords**, locked by your phone. To see one, you need your fingerprint or PIN.
- **Translates pages**, has incognito tabs, bookmarks, history, a wallpaper and a light and a dark look.
- **Tells you when there is a new version**, and you choose whether to update.

Extensions work only in the Windows version.

<p align="center"><img src=".github/images/android.webp" alt="Interust on a phone: the home page, the settings with four layouts, and the saved passwords"></p>

## Install it

### On Windows

1. [Download the setup](../../releases/latest/download/Interust-Setup.exe) and open it. You do not need an administrator password.
2. Windows may say that the publisher is unknown, because the setup has no paid certificate. Choose *More info*, then *Run anyway*.
3. Pick a theme, or skip it, and start browsing. Interust updates itself.

### On Android

1. On your phone, [download Interust.apk](../../releases/download/android-test/Interust.apk) and open it.
2. Android asks whether your browser may install apps, because Interust does not come from the Play Store. Allow it, go back and choose *Install*.
3. To open links from other apps in it, make it your default browser in its settings.

What is new in each version is on the [releases page](../../releases).

## Good to know

**Which web engine does it use?** On Windows, WebView2 from Microsoft, which is made from the same Chromium as Edge and Chrome. On Android, the WebView of your phone, which is made from Chromium, too.

**Does it collect anything about me?** No. Interust has no account and sends no statistics. Page translation goes through Google, and the warning about dangerous websites through Microsoft SmartScreen, as in Edge. You can turn both off in Settings. To find new versions, it looks at this page on GitHub.

**Is there a version for Mac, Linux or iPhone?** No, only for Windows and Android.

**Something does not work?** [Write it down here](../../issues), with a picture if you can.

## Disclaimer

Please read this before you use Interust.

- **You use it at your own risk.** Interust is free and comes as it is, without any warranty. As far as the law allows, the people who make it are not responsible for any damage or loss that comes from using it, such as lost data, lost money or a problem with your computer, your phone or your accounts.
- **You are responsible for what you do with it.** That includes the websites you visit, the files you download, the extensions you install and what you post. Follow the laws of your country and the rules of the websites you use. Download only what you are allowed to.
- **Nothing blocks everything.** The ad blocker, the popup blocker and the warnings about dangerous websites can miss something or block too much. Keep Windows and your antivirus up to date, and think before you open a file or type a password.
- **Incognito does not make you anonymous.** Websites, your internet provider and the owner of your network can still see what you do.
- **Extensions and websites are made by others.** Nobody here has checked them. An extension can read what you see and type, so install only what you trust.
- **Saved passwords are only as safe as your Windows account or your phone.** They are locked there, but a virus that already runs on it can get at them, like in every browser. Keep a copy of important passwords somewhere else, and use two-step sign-in where a website has it.
- **Keep a copy of what matters to you.** Bookmarks, tabs, settings and downloads can be lost through a mistake in the program or a broken update.
- **Interust is an independent project.** It does not belong to Microsoft, Google or any other company named here, and none of them supports it. The names belong to their owners.

The full legal text about warranty and liability is in sections 15 and 16 of the [licence](LICENSE).

## Build it yourself

Install [Rust](https://rustup.rs) and run `cargo run --release` in this folder. `make-setup.bat` makes the setup file, `android/build.sh` the app for Android. How the program works is described in [HANDOFF.md](HANDOFF.md).

## Licence

GPL-3.0-or-later, see [LICENSE](LICENSE). Downloads use the engine of [Mister Download Manager](https://github.com/anefzaoui/misterdownloadmanager). The work of others inside Interust is listed in [THIRD-PARTY.txt](installer/THIRD-PARTY.txt).
