# vrcosc

Show your own messages, the song you're listening to, the time and more in your VRChat chatbox. Write a few messages, click **Start sending**, and they take turns above your head.

**[Download for Windows, Linux and macOS](https://github.com/zHappySnake/vrcosctextthingymabob/releases/latest)**

![vrcosc playing three messages in turn: a greeting, the current song with a progress bar, and the time with CPU and GPU usage](docs/images/demo.gif)

## What it can show

- **Your own text**, with emoji
- **Music**: song, artist and a progress bar, from Spotify in Chrome or [YTMDesktop](vrcosc/README.md#ytmdesktop)
- **Time and date**, in any time zone
- **Weather** in your city
- **Heart rate**, from an [Apple Watch or a Bluetooth chest strap](vrcosc/README.md#heart-rate)
- **Battery** of your [SlimeVR trackers](vrcosc/README.md#slimevr-trackers) and [VR headset](vrcosc/README.md#headset-battery)
- **Your computer**: CPU, GPU and memory use
- **Anything else**, with [custom extensions](docs/extensions.md)

Turn on what you use under **Extensions**, then click **+** in a message and pick from **Live info…**, which shows each value as it is right now:

![The Add live info window open on the Music tab, listing the song, artist and progress bar with their current values](docs/images/live-info.png)

If you want messages to overlap or start at exact times, switch to the timeline under **Settings → Messages**:

![The timeline view, with messages on two layers and a playhead](docs/images/timeline.png)

## Install

Get the file for your system from the [latest release](https://github.com/zHappySnake/vrcosctextthingymabob/releases/latest):

| System | File to download | Then |
|---|---|---|
| Windows | `windows-x86_64` for most PCs, `windows-arm64` for ARM, `windows-x86` for 32-bit | Unzip it and run `install.exe` |
| Linux | `linux-x86_64` or `linux-arm64` | Extract it and run `./install.sh` |
| macOS 11 or newer | `macos-universal.dmg` | Open it and drag VRCOSC onto Applications |

**Windows or macOS shows a warning the first time.** The app isn't signed with a paid certificate. On Windows, click **More info**, then **Run anyway**. On macOS, allow it under **System Settings → Privacy & Security**.

Linux needs glibc 2.35 or newer and `libdbus`. Windows and Linux don't ask for administrator rights.

When a new version is out, an **Update** button appears in the app. One click installs it.

## Get started

1. In VRChat, open the Action Menu and turn on **Options → OSC → Enabled**.
2. Open vrcosc. A short tour helps you write your first message.
3. Click **Start sending**. To try your messages without anyone seeing them, click **Preview** instead.

The [full guide](vrcosc/README.md) covers everything else, including keyboard shortcuts and all the live info you can add.

### Show your Spotify song

This works with the Spotify **web player** in Chrome or another Chromium browser, not with the Spotify desktop app.

1. Download `vrcosc-spotify-extension` from the [latest release](https://github.com/zHappySnake/vrcosctextthingymabob/releases/latest) and unzip it.
2. Open `chrome://extensions`, turn on **Developer mode**, click **Load unpacked** and pick the unzipped folder.
3. With vrcosc running, open or reload [open.spotify.com](https://open.spotify.com) and play something.

## Common questions

**Nothing shows up in VRChat.** Turn OSC off and on again in the Action Menu, and close any other chatbox app. While sending, **Not showing up?** in the app lists more to check.

**Does it work with VRChat on a standalone Quest?** Run vrcosc on a computer on the same network, and enter the Quest's IP address under **Settings → VRChat**.

**Some emoji show as boxes.** VRChat's chatbox font doesn't have every emoji.

**My message is cut off.** VRChat allows 144 characters and 9 lines. The app crosses out the part that doesn't fit.

**How do I uninstall it?** On Windows, use Windows' settings like for any other app. On Linux, run `./uninstall.sh` from the download. On macOS, move the app to the Trash. On Windows and Linux, your messages and settings are kept.

## About

The code in this repository was mostly written by AI, but has been verified by a human.

To add your own live info, see [Making extensions](docs/extensions.md). To build it yourself or change it, see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

vrcosc is free software under the [GNU General Public License, version 3](LICENSE). The bundled Noto Sans fonts are under the [SIL Open Font License](vrcosc/fonts/OFL.txt).
