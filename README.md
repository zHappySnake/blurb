<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="packaging/icons/svg/blurb-horizontal-white.svg">
    <img src="packaging/icons/svg/blurb-horizontal-ink.svg" alt="Blurb" height="64">
  </picture>
</h1>

Blurb is a free app that shows messages in your VRChat chatbox: your own text, the song you're listening to, the time and more. Write a few messages, click **Start sending**, and they take turns above your head.

**[Download for Windows, Linux and macOS](https://github.com/zHappySnake/vrcosctextthingymabob/releases/latest)** · [Install](#install) · [Get started](#get-started) · [Common questions](#common-questions) · [Full guide](vrcosc/README.md)

![Blurb playing three messages in turn: a greeting, the current song with a progress bar, and the time with CPU and memory usage](docs/images/demo.gif)

## What it can show

- **Your own text**, with emoji
- **Music**: song, artist and a progress bar, from Spotify in Chrome or [YTMDesktop](vrcosc/README.md#ytmdesktop)
- **Time and date**, in any time zone
- **Weather** in your city
- **Heart rate**, from an [Apple Watch or a Bluetooth chest strap](vrcosc/README.md#heart-rate)
- **Battery** of your [SlimeVR trackers](vrcosc/README.md#slimevr-trackers) and [VR headset](vrcosc/README.md#headset-battery)
- **Your computer**: CPU, GPU and memory use
- **Anything else**, with [custom extensions](docs/extensions.md)

Click **Insert** to add live info or emoji to a message. The list shows the current values:

![The Insert list open above a message, with live info and its current values](docs/images/live-info.png)

If you want messages to overlap or start at exact times, switch from **Order** to **Timing**:

![Messages on two layers in the Timing view](docs/images/timeline.png)

## Install

Get the file for your system from the [latest release](https://github.com/zHappySnake/vrcosctextthingymabob/releases/latest):

| System | File name contains | Then |
|---|---|---|
| Windows | `windows-x86_64` for most PCs, `windows-arm64` for ARM, `windows-x86` for 32-bit | Unzip it and run `install.exe` |
| Linux | `linux-x86_64` or `linux-arm64` | Extract it and run `./install.sh` |
| macOS 11 or newer | `macos-universal` | Open it and drag Blurb onto Applications |

Pick a file that starts with `blurb-`. The ones that start with `vrcosc-` are for updating versions from before the app was renamed.

- **Windows or macOS shows a warning the first time.** The app isn't signed with a paid certificate. On Windows, click **More info**, then **Run anyway**. On macOS, allow it under **System Settings → Privacy & Security**.
- Linux needs glibc 2.35 or newer and `libdbus`.
- Windows and Linux don't ask for administrator rights.

When a new version is out, an **Update** button appears in the app. Clicking it installs the new version and restarts Blurb.

## Get started

1. In VRChat, open the Action Menu and turn on **Options → OSC → Enabled**.
2. Open Blurb and type a message into the bubble, or pick one of the examples below it.
3. Click **Start sending**. To try your messages without anyone seeing them, click **Preview** instead.

The [full guide](vrcosc/README.md) has the keyboard shortcuts, all the live info, and how to set up a heart rate sensor, trackers and a headset.

### Show your Spotify song

This works with the Spotify **web player** in Chrome or another Chromium browser, not with the Spotify desktop app.

1. Download `blurb-spotify-extension` from the [latest release](https://github.com/zHappySnake/vrcosctextthingymabob/releases/latest) and unzip it.
2. Open `chrome://extensions`, turn on **Developer mode**, click **Load unpacked** and pick the unzipped folder.
3. With Blurb running, open or reload [open.spotify.com](https://open.spotify.com) and play something.

## Common questions

**Nothing shows up in VRChat.** Turn OSC off and on again in the Action Menu, and close any other chatbox app. **Check connection**, next to **Stop sending**, lists more to check and sends a test message.

**Does it work with VRChat on a standalone Quest?** Run Blurb on a computer on the same network, and enter the Quest's IP address under **Settings → VRChat**.

**The song doesn't show.** Click the icon of the Chrome extension. It says whether Blurb and the Spotify tab are connected.

**Some emoji show as boxes.** VRChat's chatbox font doesn't have every emoji.

**My message is cut off.** VRChat allows 144 characters and 9 lines. The app crosses out the part that doesn't fit.

**How do I uninstall it?** On Windows, use Windows' settings like for any other app. On Linux, run `./uninstall.sh` from the download. On macOS, move the app to the Trash. On Windows and Linux, your messages and settings are kept.

## What Blurb connects to

There's no account, and Blurb doesn't collect usage statistics. Your messages go to VRChat only, at the address under **Settings → VRChat**. Apart from that, Blurb contacts:

- **GitHub**, to look for a new version when it starts and once a day. You can turn that off under **Settings → Updates**.
- **[Open-Meteo](https://open-meteo.com)**, with the city you enter, for the weather.
- **Websites listed by a custom extension**, once you turn the extension on. Its page shows the list.

Music, heart rate, trackers, headset and computer stats are read on your computer.

## Help and contributing

[Report a bug or suggest something](https://github.com/zHappySnake/vrcosctextthingymabob/issues/new/choose). To build Blurb or change it, see [CONTRIBUTING.md](CONTRIBUTING.md). To add your own live info, see [Making extensions](docs/extensions.md).

The code in this repository was mostly written by AI, but has been verified by a human.

## License

Blurb is free software under the [GNU General Public License, version 3](LICENSE). The bundled Commissioner and Noto Sans fonts are under the SIL Open Font License ([Commissioner](vrcosc/fonts/Commissioner-OFL.txt), [Noto Sans](vrcosc/fonts/NotoSans-OFL.txt)).
