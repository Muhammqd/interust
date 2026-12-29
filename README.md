<p align="center"><img src=".github/images/icon.png" width="150" alt="The logo of Interust"></p>
<h1 align="center">Interust</h1>
<p align="center">A web browser for Windows that stays light on memory.</p>
<p align="center">
  <a href="../../releases/latest/download/Interust-Setup.exe"><img src=".github/images/download.png" height="46" alt="Download for Windows"></a>
</p>
<p align="center"><sub>Free. For Windows 10 and 11, 64-bit. Updates itself. Please read the <a href="#disclaimer">disclaimer</a> first.</sub><br><br></p>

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

## Install it

1. [Download the setup](../../releases/latest/download/Interust-Setup.exe) and open it. You do not need an administrator password.
2. Windows may say that the publisher is unknown, because the setup has no paid certificate. Choose *More info*, then *Run anyway*.
3. Pick a theme, or skip it, and start browsing.

What is new in each version is on the [releases page](../../releases).

## Good to know

**Which web engine does it use?** WebView2 from Microsoft, which is made from the same Chromium as Edge and Chrome.

**Does it collect anything about me?** No. Interust has no account and sends no statistics. Page translation goes through Google, and the warning about dangerous websites through Microsoft SmartScreen, as in Edge. You can turn both off in Settings.

**Is there a version for Mac, Linux or phones?** No, only for Windows.

**Something does not work?** [Write it down here](../../issues), with a picture if you can.

## Disclaimer

Please read this before you use Interust.

- **You use it at your own risk.** Interust is free and comes as it is, without any warranty. As far as the law allows, the people who make it are not responsible for any damage or loss that comes from using it, such as lost data, lost money or a problem with your computer or your accounts.
- **You are responsible for what you do with it.** That includes the websites you visit, the files you download, the extensions you install and what you post. Follow the laws of your country and the rules of the websites you use. Download only what you are allowed to.
- **Nothing blocks everything.** The ad blocker, the popup blocker and the warnings about dangerous websites can miss something or block too much. Keep Windows and your antivirus up to date, and think before you open a file or type a password.
- **Incognito does not make you anonymous.** Websites, your internet provider and the owner of your network can still see what you do.
- **Extensions and websites are made by others.** Nobody here has checked them. An extension can read what you see and type, so install only what you trust.
- **Saved passwords are only as safe as your Windows account.** They are locked for it, but a virus that already runs on your computer can get at them, like in every browser. Keep a copy of important passwords somewhere else, and use two-step sign-in where a website has it.
- **Keep a copy of what matters to you.** Bookmarks, tabs, settings and downloads can be lost through a mistake in the program or a broken update.
- **Interust is an independent project.** It does not belong to Microsoft, Google or any other company named here, and none of them supports it. The names belong to their owners.

The full legal text about warranty and liability is in sections 15 and 16 of the [licence](LICENSE).

## Build it yourself

Install [Rust](https://rustup.rs) and run `cargo run --release` in this folder. `make-setup.bat` makes the setup file. How the program works is described in [HANDOFF.md](HANDOFF.md).

## Licence

GPL-3.0-or-later, see [LICENSE](LICENSE). Downloads use the engine of [Mister Download Manager](https://github.com/anefzaoui/misterdownloadmanager). The work of others inside Interust is listed in [THIRD-PARTY.txt](installer/THIRD-PARTY.txt).
