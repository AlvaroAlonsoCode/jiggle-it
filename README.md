<h1 align="center"><img src="assets/icon.png" width="40" align="texttop" alt=""> Jiggle It!</h1>

<p align="center">A small macOS menu bar app that moves the pointer while you're away, so your Mac doesn't go idle.</p>

<p align="center">
  <img src="assets/ui/idle-light.png" width="380" alt="Jiggle It! idle, in light mode: a start button above four cards, with picker wheels for Every, Distance and Stop after, and a Test button">
  &nbsp;&nbsp;
  <img src="assets/ui/running-dark.png" width="380" alt="Jiggle It! running, in dark mode: the button is green and shows the time left, and the options are dimmed">
</p>

The window uses the system's glass and blur, so its colours shift with whatever is behind it.

## What it does

- Waits until you've stopped using the mouse and keyboard, so it doesn't get in your way.
- Moves the way a hand would: along slight curves, at uneven speeds, over varying distances.
- Can stop by itself after a set time, with a countdown in the window.
- Follows light and dark mode.

## Install

1. Download the disk image from the [latest release](https://github.com/AlvaroAlonsoCode/Jiggle-It/releases/latest).
2. Open it and drag Jiggle It! onto Applications.
3. Open the app. macOS blocks it the first time, because it isn't notarized by Apple. To let it through, go to **System Settings → Privacy & Security** and click **Open Anyway**.

It runs on Apple silicon and Intel Macs. The glass needs macOS 26; older versions get plain buttons.

### Allow it to move the pointer

macOS blocks this until you turn Jiggle It! on in **System Settings → Privacy & Security → Accessibility**. The app shows a banner with a shortcut there until you do.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/ui/permission-dark.png">
    <img src="assets/ui/permission-light.png" width="380" alt="Jiggle It! showing the Accessibility access needed banner, with a button that opens System Settings">
  </picture>
</p>

## Use

Click the big button, press <kbd>⌃</kbd><kbd>⌥</kbd><kbd>J</kbd> from any app, or use the menu bar icon. The icon is filled in while Jiggle It! is running.

| Option | What it sets |
| --- | --- |
| **Every** | How long your Mac sits untouched before each move, from 5 to 600 seconds. Each wait varies by up to 40%. |
| **Distance** | How far the pointer goes, from 10 to 1000 px. Each move is between half and one and a half times this. |
| **Stop after** | Stops Jiggle It! after the time you choose, from 15 minutes to 24 hours in 15-minute steps. When it's off, Jiggle It! runs until you stop it. |
| **Test** | Moves the pointer once, right away. |

Scroll or drag a wheel to turn it, or click the value above or below. With the keyboard, press Tab to reach a wheel, then use the up and down arrows. The options are locked while Jiggle It! is running and go back to their defaults when you quit.

Closing the window leaves Jiggle It! in the menu bar. To quit, choose **Quit Jiggle It!** from its menu.

## Build it yourself

You need [Rust](https://rustup.rs) 1.95 or later.

```sh
git clone https://github.com/AlvaroAlonsoCode/Jiggle-It.git
cd Jiggle-It
./bundle.sh --install
open '/Applications/Jiggle It!.app'
```

This builds the app and copies it to `/Applications`, replacing any copy already there. Without `--install`, the app stays in `target/release/Jiggle It!.app`.

To publish a release, set the version in `Cargo.toml`, build once so `Cargo.lock` follows, commit, and push a matching tag, such as `v1.1.0`. GitHub Actions builds the disk image and adds it to the release.

### Keep the permission between builds

macOS ties the Accessibility permission to the app's signature. By default every changed build gets a new signature, so you have to allow Jiggle It! again. That goes for downloaded updates too.

To avoid that for your own builds, create a certificate once:

1. In Keychain Access, choose **Certificate Assistant → Create a Certificate**.
2. Name it `Jiggle Local Signing`, with identity type **Self-Signed Root** and certificate type **Code Signing**.

`bundle.sh` uses it automatically when it's there.

## Troubleshooting

- **The pointer doesn't move:** if Jiggle It! already looks allowed under Accessibility, that entry may belong to an older build. Remove it with **–**, add `/Applications/Jiggle It!.app` again, then reopen Jiggle It!
- **The shortcut does nothing:** another app may be using ⌃⌥J. The button and the menu still work.
- **Anything else:** each launch and move is logged to `~/Library/Logs/Jiggle It.log`.

## License

[MIT](LICENSE)
