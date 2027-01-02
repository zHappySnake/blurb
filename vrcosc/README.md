# Blurb guide

Blurb shows messages in the VRChat chatbox, one after another or at exact times. To install it, see the [install steps](https://github.com/zHappySnake/blurb#install).

**Contents**

- [Installing and uninstalling](#installing-and-uninstalling)
- [Using it](#using-it): writing messages, [keys](#keys), [Timing](#timing), [your files](#your-files)
- [Extensions](#extensions): the sources of live info
- [Updates](#updates)
- [How sending works](#how-sending-works)
- [Variables](#variables): all live info by name
- [Optional text](#optional-text): hiding lines that are empty, or on a condition
- Setting up: [heart rate](#heart-rate), [SlimeVR trackers](#slimevr-trackers), [headset battery](#headset-battery), [YTMDesktop](#ytmdesktop)
- [What Blurb connects to](#what-blurb-connects-to)
- [Local API](#local-api)
- [Licenses](#licenses)

## Installing and uninstalling

The [install steps](https://github.com/zHappySnake/blurb#install) cover most computers. For others, pick the [download](https://github.com/zHappySnake/blurb/releases/latest) by its name:

| System | File name contains | Needs |
|---|---|---|
| Windows | `windows-x86_64` for most PCs, `windows-arm64` for ARM, `windows-x86` for 32-bit | |
| Linux | `linux-x86_64` for most PCs, `linux-arm64` for ARM | glibc 2.35 or newer and `libdbus` |
| macOS | `macos-universal` for Intel and Apple Silicon | macOS 11 or newer |

Installing on Windows and Linux doesn't need administrator rights.

To uninstall Blurb:

- **Windows:** uninstall it in Windows' settings, like any other app.
- **Linux:** run `./uninstall.sh` from the download.
- **macOS:** move the app to the Trash.

On Windows and Linux, uninstalling keeps [your messages and settings](#your-files).

## Using it

First, turn on OSC in VRChat: open the Action Menu, then **Options → OSC → Enabled**.

The bubble in the middle is the message, as it looks in VRChat. Click it and type. **Enter** starts a new line. Below it are your messages, which play one after another and then again from the start.

- **Start sending** shows your messages in VRChat. **Preview** plays them in Blurb only. While messages play, the window follows them; **Edit message** stops following.
- If nothing appears in VRChat while sending, **Check connection** lists what to check.
- **Insert** adds live info, emoji or a new line. Live info has the time, your song, the weather and more, with their current values. Adding live info turns its source on.
- Click live info in the bubble to change what it shows, its time zone or city, or to remove it. Drag it to move it. **Backspace** right after it removes it too.
- **⋯** beside a line has its options: hide it, move it or remove it. See [Optional text](#optional-text).
- **Show for** sets how long the message shows, a pause before it and when it starts.
- **⋯** below the bubble duplicates, moves or deletes the message.
- Drag a message at the bottom to move it. An empty message is a pause.
- VRChat allows 144 characters and 9 lines. Blurb crosses out the part that doesn't fit.
- Stopping or closing Blurb clears the bubble in VRChat.
- **Settings → Help** has the light and dark theme.
- VRChat's chatbox font doesn't have every emoji, so some may show as boxes in game.

![The Insert list open above a message, with live info and its current values](https://raw.githubusercontent.com/zHappySnake/blurb/master/docs/images/live-info.png)

### Keys

| Key | Does |
|---|---|
| **Space** | Start or stop sending, outside text fields |
| **Ctrl+Enter** | Start or stop sending |
| **Ctrl+K** | Insert live info, emoji or a new line |
| **Enter**, **Esc** | Edit the selected message, leave the text |
| **Left**, **Right** | Select another message |
| **Alt+Left**, **Alt+Right** | Move the message. In Timing: by 0.25 s, with **Shift** by 0.05 s |
| **Alt+Up**, **Alt+Down** | In Timing: move the message to another layer |
| **Ctrl+N**, **Ctrl+D**, **Delete** | Add, duplicate, delete a message |
| **Ctrl+Z**, **Ctrl+Shift+Z** | Undo, redo |
| **Home** | Go to the first message |

The arrow keys and **Enter** work while a message at the bottom has a dark or light outline around it. Press **Esc** in the text to get there. On macOS, use **Cmd** instead of **Ctrl**, and **Option** instead of **Alt**.

### Timing

For messages that overlap and exact times, switch from **Order** to **Timing** at the bottom.

![Messages on two layers in the Timing view](https://raw.githubusercontent.com/zHappySnake/blurb/master/docs/images/timeline.png)

- **Click** empty space to add a message. **Drag** a message to move it, or drag its **edges** to change how long it shows.
- Messages sit on **layers**. Higher ones cover the ones below, which are shaded where they're hidden. Drag a message onto the row at the top for a new layer. When the layers don't all fit, **scroll** to see the rest. A message with nothing to say, for example because all its [optional text](#optional-text) is hidden, covers nothing.
- Drag the **ruler** to scrub. Drag the **marker at the end**, or change **Repeat after**, to set when the messages start over.
- **Ctrl+scroll** zooms, **scroll** pans while zoomed in (**Shift+scroll** when there are more layers than fit), and **Show all** zooms back out. Hold **Shift** while dragging to turn off 0.25 s snapping.
- **Messages → Remove pauses and overlaps** puts everything back in a simple order.

### Your files

Blurb saves messages and settings by itself, in `project.json`:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\blurb` |
| Linux | `~/.config/blurb` |
| macOS | `~/Library/Application Support/blurb` |

If you used the app when it was called vrcosc, the folder is still called `vrcosc`. To move your messages to another computer, copy the folder.

## Extensions

Live info comes from sources. **Time**, **Weather**, **Music**, **Heart rate**, **Trackers**, **Headset** and **Computer** are built in, and extensions add more. **Settings → Live info** turns sources on and off. Click one to set it up and see its current values.

- One that's off does nothing in the background, and its live info stays empty in your messages. Blurb says so below the bubble, and **Turn on** brings it back.
- **Insert** finds live info from all the built-in ones, and picking something from one turns it on.
- To add an extension, put its folder into the extensions folder (**Open folder**), click **Reload extensions** and switch it on. Click the extension to see which websites it connects to and its log.
- To write your own, see [Making extensions](https://github.com/zHappySnake/blurb/blob/master/docs/extensions.md).

## Updates

Blurb used to be called vrcosc. Version 0.4.1 and older can't install Blurb by themselves. Download it from [Releases](https://github.com/zHappySnake/blurb/releases/latest) and [install it](https://github.com/zHappySnake/blurb#install). Your [settings](#your-files) are kept, in the `vrcosc` folder instead of `blurb`.

The app asks GitHub for the newest release when it starts and then once a day. If there is a newer version, an **Update** button appears at the top. One click downloads it, puts it in place of the version you have, and restarts the app.

- The download is checked against the checksum GitHub lists for it. If anything fails, the version you have stays as it was.
- The app needs permission to replace its own file. If it's in a system folder, download the new version yourself.
- After an update, **What’s new** at the top opens the list of changes. It's under **Settings → Updates** too.
- On macOS, the app has to be in Applications or another folder, not opened from the `.dmg`.
- The Chrome extension isn't updated with it. Get that from the [releases page](https://github.com/zHappySnake/blurb/releases).

**Settings → Updates** shows your version, checks right away, and turns the automatic check off.

## How sending works

- `/chatbox/input <text> True <notify>` goes out whenever the visible text changes. Messages are throttled to one every *Wait between updates* (default 1.5 s) because VRChat rate-limits the chatbox, so a message shows for at least 1.5 s.
- The current text is re-sent at the *Repeat text every* interval (default 10 s) so the bubble doesn't fade.
- Text is cut to VRChat's limits of 144 characters and 9 lines, after variables are filled in.
- Sending runs on a background thread, so it keeps working while the window is minimized.

## Variables

You don't need these names in the app, where each one has a readable name. They're how messages are saved, and typing or pasting `{{Name}}` works too. Stats are sampled once a second in the background.

| Variable | Example | Notes |
|---|---|---|
| `{{Time}}`, `{{Time12}}` | `14:05`, `2:05 PM` | Add a zone for another time zone: `{{Time\|Europe/Berlin}}` |
| `{{Date}}`, `{{Weekday}}` | `2026-11-29`, `Sunday` | Also accept `\|Zone` |
| `{{Weather}}`, `{{WeatherIcon}}`, `{{Condition}}` | `Overcast, 7°C`, `☁️`, `Overcast` | Set a location under **Settings → Live info → Weather**, or pick one per variable: `{{Temp\|Tokyo}}` |
| `{{Temp}}`, `{{FeelsLike}}`, `{{TempHigh}}`, `{{TempLow}}` | `7°C`, `4°C`, `7°C`, `1°C` | °C or °F, set in the Weather settings |
| `{{Humidity}}`, `{{Wind}}` | `86`, `6 km/h` | Humidity in % |
| `{{Sunrise}}`, `{{Sunset}}`, `{{WeatherPlace}}` | `07:57`, `15:54`, `Berlin, Germany` | Sun times are local to that place |
| `{{Heartbeat}}` | `72` | Heart rate in bpm. See [Heart rate](#heart-rate) |
| `{{TrackerBattery}}` | `78` | Average charge of your active SlimeVR trackers in %. See [SlimeVR trackers](#slimevr-trackers) |
| `{{TrackersActive}}`, `{{TrackersTotal}}` | `5`, `6` | SlimeVR trackers sending data, and all seen since the server started |
| `{{HMDBattery}}` | `64` | Charge of your VR headset in %. See [Headset battery](#headset-battery) |
| `{{HMDCharging}}` | `Yes` | Whether your VR headset is charging, `Yes` or `No`. Change what it says under **Settings → Live info → Headset** |
| `{{Uptime}}` | `3h 12m` | Time since boot |
| `{{CPU}}`, `{{CPUTemp}}`, `{{CPUName}}` | `23`, `54`, `AMD Ryzen 5 5600X…` | Usage in %, temperature in °C |
| `{{RAMUsed}}`, `{{RAMFree}}`, `{{RAMTotal}}`, `{{RAMPercent}}` | `12.3`, `19.0`, `31.3`, `39` | GB, except `Percent` |
| `{{SwapUsed}}`, `{{SwapTotal}}`, `{{SwapPercent}}` | `0.5`, `8.0`, `6` | GB, except `Percent` |
| `{{GPU}}`, `{{GPUName}}` | `87`, `NVIDIA GeForce RTX 3060 Ti` | Usage in % |
| `{{CurrentSong}}` | `Rick Astley – Never Gonna Give You Up` | Needs the [Spotify extension](https://github.com/zHappySnake/blurb/blob/master/spotify-extension/README.md) or [YTMDesktop](#ytmdesktop). Song variables are empty when nothing plays |
| `{{Song}}`, `{{Artist}}`, `{{Album}}` | | |
| `{{SongElapsed}}`, `{{SongLength}}`, `{{SongRemaining}}` | `1:23`, `3:45`, `2:22` | |
| `{{SongProgress}}`, `{{SongBar}}`, `{{SongStatus}}` | `37`, `━━━●──────`, `▶` | `{{SongBar\|20}}` for a longer bar (2 to 40). Change the symbols, also to emoji, under **Settings → Live info → Music** |
| `{{VRAMUsed}}`, `{{VRAMFree}}`, `{{VRAMTotal}}`, `{{VRAMPercent}}` | `5.1`, `2.9`, `8.0`, `64` | GB, except `Percent` |

Numbers have no units, to save chatbox characters. Write them yourself, for example `CPU {{CPU}}% · RAM {{RAMUsed}}/{{RAMTotal}} GB`.

- Time zones use IANA names such as `Europe/Berlin`, `America/New_York` or `UTC`. A misspelled zone stays as written so you can spot it.
- Weather comes from [Open-Meteo](https://open-meteo.com) (free, no key) and refreshes every 10 minutes. A location can be a city (`Berlin`), a city with a country or region to tell places apart (`Paris, US`, `Springfield, Illinois`), or coordinates (`52.52, 13.41`). Weather variables show `…` while loading and `N/A` if the place isn't found; **Settings → Live info → Weather** says why.
- With more than one GPU, the GPU stats use the one with the most VRAM. NVIDIA needs the proprietary driver (NVML); AMD works out of the box.
- A stat your system doesn't report, like a missing temperature sensor, shows `N/A`.

An unknown variable is sent as written.

## Optional text

Click **⋯** beside a line to choose when to hide that line:

- **When empty**: for example, no song is playing.
- **On a condition**: when some live info is above, below or the same as something, contains it, or has something to show or not. For example, hide the CPU use if it's below 50, or a message if the time is after 22:00. It hides while there's nothing to show too.

To hide just one piece of live info, click it and open **Hide separately**. Text you set before and after it there hides too. **Hide line when empty** sets it for you when something has no data.

This is saved with `[[` and `]]` around the part. That also works for several pieces within a line, which show up as one outlined piece. `[[❤️ {{Heartbeat}} bpm]]` shows `❤️ 72 bpm`, or nothing at all without a heart rate. A condition comes first: `[[hide if CPU below "50": CPU {{CPU}}%]]`. Instead of `below` there's `above`, `is`, `is not`, `contains` and `lacks`, and without a value `is empty:` and `is filled:`.

- Comparing works with numbers, times, dates and durations like `3h 12m`. Text is compared without looking at upper and lower case. Info without data is never above, below or the same as anything.
- No data means the variable is empty, `N/A` or still loading (`…`). A `0` counts as data.
- With several variables in one section, all of them need data. Use a section for each to hide them separately: `[[❤️ {{Heartbeat}}]][[ 🔋 {{TrackerBattery}}%]]`.
- A line that only had hidden sections is removed, so no gap is left.
- Sections can span lines but can't be nested. Brackets without a known variable inside or a condition stay as written.

## Heart rate

`{{Heartbeat}}` shows your live heart rate over Bluetooth LE, for example `❤️ {{Heartbeat}} bpm`. With an Apple Watch, use the HeartCast app:

1. Make sure Bluetooth is running on this computer. On Linux: `sudo systemctl enable --now bluetooth` (needs `bluez`).
2. Open HeartCast on the watch and the iPhone and start broadcasting. Keep it open on the iPhone.
3. Turn on **Heart rate** under **Settings → Live info**, which also shows how the connection is doing. Bluetooth is only used while it's on. The app connects by itself, and reconnects if the signal drops.

The app uses the standard Bluetooth Heart Rate service (`0x180D`), so chest straps and other broadcaster apps work too. It connects to the first sensor it finds. Without a reading for 30 seconds the variable shows `N/A`.

## SlimeVR trackers

Start SlimeVR Server on this computer; the app finds it by itself. For example, `🔋 {{TrackerBattery}}% · {{TrackersActive}}/{{TrackersTotal}} trackers` shows `🔋 78% · 5/6 trackers`.

- An extension counts as its own tracker, as in SlimeVR, but shares its main tracker's battery in the average.
- A tracker that is asleep, switched off or out of range isn't active. It stays in the total until SlimeVR Server restarts. One that hasn't been switched on since the server started isn't in the total yet.
- SteamVR headsets, controllers and Vive trackers aren't counted.
- The variables show `N/A` while SlimeVR Server isn't running. `{{TrackerBattery}}` also does when no active tracker reports its charge.

## Headset battery

Start your VR runtime on this computer; the app finds it by itself. For example, `[[🥽 {{HMDBattery}}%]]` shows `🥽 64%`, or nothing outside VR.

`{{HMDCharging}}` is `Yes` or `No`. Under **Settings → Live info → Headset** you can choose your own text for each, or leave one empty to show nothing. Conditions always compare with `Yes` and `No`, whatever the text is. To show a different emoji while charging, use it in a condition: `[[hide if HMDCharging is "No": ⚡ {{HMDBattery}}%]][[hide if HMDCharging is "Yes": 🥽 {{HMDBattery}}%]]`.

- **SteamVR** works on Windows and on 64-bit Intel/AMD Linux. **WiVRn** and **Monado** work on Linux, if they are the active OpenXR runtime.
- The app never starts a runtime.
- The variables show `N/A` while none is running, and for headsets that don't report a battery, such as wired ones. `{{HMDCharging}}` also does if the headset only reports its charge.

## YTMDesktop

Song variables also work with [YTMDesktop](https://ytmdesktop.app), the YouTube Music desktop app:

1. In YTMDesktop's settings, under **Integrations**, turn on **Companion server** and **Enable companion authorization**.
2. Under **Settings → Live info → Music**, turn it on and click **Connect YTMDesktop**.
3. YTMDesktop asks whether to allow it. Check that both show the same code, and allow it within 30 seconds.

You only do this once; after that it connects by itself. The access token is stored as `ytmdesktop-token` in the [folder with your files](#your-files). **Disconnect YTMDesktop** deletes it; to revoke it as well, remove Blurb from **Authorized companions** in YTMDesktop.

**Settings → Live info → Music** also sets where the song comes from: only Spotify, only YTMDesktop, or whichever is playing. With the last one, Spotify is shown if both are.

## What Blurb connects to

There's no account, and Blurb doesn't collect usage statistics. Your messages go to VRChat only, at the address under **Settings → VRChat**. Apart from that, Blurb contacts:

- **GitHub**, to look for a new version when it starts and once a day. You can turn that off under **Settings → Updates**.
- **[Open-Meteo](https://open-meteo.com)**, with the city you enter, for the weather.
- **Websites listed by a custom extension**, once you turn the extension on. Its page shows the list.

Music, heart rate, trackers, headset and computer stats are read on your computer.

## Local API

The app listens on `127.0.0.1:9123` for the browser extension. It only accepts requests from browser extensions or local tools, never from web pages.

| Request | Does |
|---|---|
| `POST /v1/spotify` (JSON) | Set the current song: `title`, `artists`, `album`, `duration_ms`, `position_ms`, `playing`, `url` |
| `DELETE /v1/spotify` | Clear the song |
| `GET /v1/spotify` | Current song, with the position moved forward to now |
| `GET /v1/status` | Health check |

A song the extension stops updating is dropped after 90 seconds. **Settings → Live info → Music** shows the current song.

## Licenses

Blurb is free software under the [GNU General Public License, version 3](https://github.com/zHappySnake/blurb/blob/master/LICENSE). The bundled Commissioner and Noto Sans fonts are under the SIL Open Font License ([Commissioner](https://github.com/zHappySnake/blurb/blob/master/vrcosc/fonts/Commissioner-OFL.txt), [Noto Sans](https://github.com/zHappySnake/blurb/blob/master/vrcosc/fonts/NotoSans-OFL.txt)).
