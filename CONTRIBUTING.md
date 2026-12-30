# Working on Blurb

| Folder | What it is |
|---|---|
| [`vrcosc/`](vrcosc/README.md) | The desktop app, in Rust with egui. Its README is the guide for users. The [source files](#source-files) are listed below |
| [`spotify-extension/`](spotify-extension/README.md) | Chrome extension that sends what's playing in the Spotify Web Player to the app |
| [`examples/extensions/`](examples/extensions) | Example extensions. [Making extensions](docs/extensions.md) explains how they work |
| `packaging/` | Installers and icons |

```
Spotify Web Player ──(content script)──► extension service worker
        ──HTTP POST 127.0.0.1:9123──► Blurb app ──OSC──► VRChat
```

The app is the server because a browser extension can't open a listening port.

## Issues and pull requests

- Found a bug or have an idea? [Open an issue](https://github.com/zHappySnake/vrcosctextthingymabob/issues/new/choose). For a bigger change, do that before you start on it.
- Report security problems [privately](.github/SECURITY.md).
- Keep a pull request to one change, and run the [tests](#test) first.
- Leave the version numbers alone. They change with a [release](#release).
- For a change people can see, add a screenshot in the light and the dark theme.
- If you change what something in the app is called, change it in the guide and the README too.

## Build

You need [Rust](https://rustup.rs). `rust-toolchain.toml` picks the version. On Linux, you also need `pkg-config` and the D-Bus development files (`dbus` on Arch, `libdbus-1-dev` on Debian and Ubuntu). Then, from the root of the repository:

```sh
cargo run --release
```

Blurb started from here uses the same messages and settings as an installed one. Close the installed one first, as only one of them can listen on port 9123.

The Spotify extension needs no build step. [Load the folder in Chrome](spotify-extension/README.md#install).

## Test

```sh
cargo test
node --test spotify-extension/tests/*.test.js
```

GitHub Actions runs both on every push.

## Add a variable

Add a `VarInfo` entry with its source to `VARIABLES` in `vrcosc/src/template.rs` and a match arm in `lookup`, `song_var` or `live_stat`. Then add it to the [list in the guide](vrcosc/README.md#variables).

## Source files

In `vrcosc/`:

| File | Purpose |
|---|---|
| `src/osc.rs` | OSC message encoder and UDP sender (no dependencies) |
| `src/model.rs` | Project, clips, settings, playback clock |
| `src/engine.rs` | Background OSC send loop |
| `src/extensions.rs` | Which extensions are on, and finding and running custom ones |
| `src/script.rs` | Lua sandbox for custom extensions |
| `src/condition.rs` | Conditions that hide a part of a message |
| `src/pieces.rs` | A message as lines of text and live info |
| `src/template.rs` | `{{Variable}}` and `[[optional]]` rendering, chatbox limits |
| `src/api.rs` | Local HTTP API for the browser extension |
| `src/emoji.rs` | Emoji groups and search |
| `src/heart.rs` | Bluetooth LE heart rate receiver |
| `src/slimevr.rs` | SlimeVR Server client for tracker count and battery |
| `src/headset.rs` | Headset battery and charging from SteamVR, WiVRn or Monado |
| `src/ytmdesktop.rs` | YTMDesktop companion server client |
| `src/music.rs` | Picks the current song from Spotify and YTMDesktop |
| `src/name.rs` | The app's name, and showing it in installs from before the rename |
| `src/update.rs` | Checks GitHub for a newer version |
| `src/whats_new.rs` | What changed in each version, shown after an update |
| `src/install.rs` | Downloads a release and replaces the app with it |
| `src/wayland_icon.rs` | Window icon on Wayland |
| `src/weather.rs` | Open-Meteo weather fetcher and cache |
| `src/sysstats.rs` | Background CPU / RAM / GPU sampler |
| `src/timeline.rs` | Timeline widget |
| `src/strip.rs` | Messages in order, as cards |
| `src/bubble.rs` | The message as a bubble that can be edited |
| `src/stage.rs` | The middle of the window: the bubble, its buttons and notes |
| `src/popup.rs` | Everything that opens from a button |
| `src/insert.rs` | The Insert list |
| `src/live.rs` | State, settings and values of each live info source |
| `src/settings.rs` | Settings pages and the bar at the top |
| `src/widgets.rs` | Buttons, fields, switches and other controls |
| `src/theme.rs` | Colours, fonts and style |
| `build.rs` | Icon of the Windows program |
| `src/app.rs` | Main window layout, shortcuts, undo, autosave |
| `fonts/` | Commissioner for the interface and Noto Sans for messages, cut down to Latin, Greek and Cyrillic (SIL Open Font License) |

## Release

1. Set the same version in `vrcosc/Cargo.toml` and `spotify-extension/manifest.json`, add what's new for users to the top of `NOTES` in `vrcosc/src/whats_new.rs` (a test checks this), run `cargo check` to update `Cargo.lock`, and commit.
2. Tag it and push the tag: `git tag v0.1.0 && git push origin v0.1.0`

GitHub Actions then tests and builds every platform and publishes the release. Each release also has `vrcosc-…` files. The app had that name up to v0.4.1, and the updater in those versions only finds files called that.

To try the builds without publishing, run the **Release** workflow by hand.
