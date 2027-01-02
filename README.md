<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="packaging/icons/svg/blurb-horizontal-white.svg">
    <img src="packaging/icons/svg/blurb-horizontal-ink.svg" alt="Blurb" height="64">
  </picture>
</h1>

Blurb is a free app that shows messages in your VRChat chatbox: your own text, the song you're listening to, the time and more. Write a few messages, and they take turns above your head.

**[Download for Windows, Linux and macOS](https://github.com/zHappySnake/blurb/releases/latest)**

![Blurb playing three messages in turn: a greeting, the current song with a progress bar, and the time with CPU and memory usage](docs/images/demo.gif)

## What it can show

- Your own text and emoji
- The song you're playing on Spotify or YouTube Music
- Time, date and weather
- Your heart rate, from an Apple Watch or a chest strap
- The battery of your VR headset and SlimeVR trackers
- CPU, GPU and memory use

## Install

Download the file for your system from the [latest release](https://github.com/zHappySnake/blurb/releases/latest):

- **Windows:** `windows-x86_64` fits most PCs. Unzip it and run `install.exe`. If Windows shows a warning, click **More info**, then **Run anyway**.
- **macOS:** `macos-universal`. Open it and drag Blurb onto Applications. If macOS blocks Blurb, allow it under **System Settings → Privacy & Security**.
- **Linux:** `linux-x86_64` fits most PCs. Extract it and run `./install.sh`.

The warnings appear because Blurb isn't signed with a paid certificate. The guide has [other processors, system requirements and uninstalling](vrcosc/README.md#installing-and-uninstalling).

## Get started

1. In VRChat, open the Action Menu and turn on **Options → OSC → Enabled**.
2. Open Blurb and type a message into the bubble. **Insert** adds the time, your song and other live info.
3. Click **Start sending**.

### Show your Spotify song

You need Spotify's **web player** in Chrome or another Chromium browser. The Spotify desktop app doesn't work.

1. Download `blurb-spotify-extension` from the [latest release](https://github.com/zHappySnake/blurb/releases/latest) and unzip it.
2. Open `chrome://extensions`, turn on **Developer mode**, click **Load unpacked** and pick the unzipped folder.
3. With Blurb running, open or reload [open.spotify.com](https://open.spotify.com) and play something.

If the song doesn't show, click the extension's icon to see what isn't connected.

For YouTube Music, [connect YTMDesktop](vrcosc/README.md#ytmdesktop). The guide also covers [heart rate](vrcosc/README.md#heart-rate), [trackers](vrcosc/README.md#slimevr-trackers) and [headsets](vrcosc/README.md#headset-battery).

## Common questions

**Nothing shows up in VRChat.** Turn OSC off and on again in the Action Menu, and close any other chatbox app. While sending, **Check connection** lists more to check.

**Does it work with VRChat on a standalone Quest?** Yes, with Blurb on a computer on the same network. Enter the Quest's IP address under **Settings → VRChat**.

**Does Blurb collect my data?** No. There's no account and no usage statistics. The guide lists [what Blurb connects to](vrcosc/README.md#what-blurb-connects-to).

## More

- [Full guide](vrcosc/README.md): every feature, keyboard shortcuts and setup
- [Report a bug or suggest something](https://github.com/zHappySnake/blurb/issues/new/choose)
- [Make an extension](docs/extensions.md) or [work on Blurb](CONTRIBUTING.md)

Blurb is free software under the [GPL-3.0](LICENSE). Its code was mostly written by AI and verified by a human.
