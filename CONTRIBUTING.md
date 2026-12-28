# Working on vrcosc

| Folder | What it is |
|---|---|
| [`vrcosc/`](vrcosc/README.md) | The desktop app (Rust + egui). Its README lists what each source file does |
| [`spotify-extension/`](spotify-extension/README.md) | Chrome extension that sends what's playing in the Spotify Web Player to the app |

```
Spotify Web Player ──(content script)──► extension service worker
        ──HTTP POST 127.0.0.1:9123──► vrcosc app ──OSC──► VRChat
```

The app is the server because a browser extension can't open a listening port.

## Build

```sh
cargo run --release   # from the repo root (Cargo workspace)
```

The extension needs no build step; see its README.

## Test

```sh
cargo test
node --test spotify-extension/tests/*.test.js
```

GitHub Actions runs both on every push.

## Release

1. Set the same version in `vrcosc/Cargo.toml` and `spotify-extension/manifest.json`, add what's new for users to the top of `NOTES` in `vrcosc/src/whats_new.rs` (a test checks this), run `cargo check` to update `Cargo.lock`, and commit.
2. Tag it and push the tag: `git tag v0.1.0 && git push origin v0.1.0`

GitHub Actions then tests and builds every platform and publishes the release. To try the builds without publishing, run the **Release** workflow by hand.
