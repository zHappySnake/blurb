const API = "http://127.0.0.1:9123/v1";
// While a song plays, the Spotify tab reports every second.
const STALE_MS = 15000;
const $ = (id) => document.getElementById(id);

let app = null;

function clock(ms) {
  if (ms == null) return "";
  const s = Math.floor(ms / 1000);
  const [h, m] = [Math.floor(s / 3600), Math.floor(s / 60) % 60];
  const seconds = String(s % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${seconds}` : `${m}:${seconds}`;
}

/** What to say about the app: `ok`, `problem` or `todo`, a title and a detail. */
function appStatus(app, { error }, enabled) {
  if (!app) return ["todo", "Looking for Blurb", ""];
  if (!app.version) return ["problem", "Blurb isn’t running", "Open Blurb on this computer."];
  if (error && enabled) return ["problem", "Can’t send the song", error];
  return ["ok", "Connected to Blurb", `Version ${app.version}`];
}

function tabStatus({ spotifyTabId, ad, song, updatedAt }, now) {
  if (!spotifyTabId) return ["todo", "No Spotify tab", "Reload a Spotify tab that was open before the extension was added."];
  if (ad) return ["ok", "Ad playing", "Blurb shows no song during an ad."];
  if (!song) return ["ok", "No song playing", ""];
  if (!song.playing) return ["ok", "Song paused", ""];
  if (now - updatedAt > STALE_MS) return ["problem", "No update from the Spotify tab", "Reload the Spotify tab."];
  return ["ok", "Song playing", ""];
}

function show(el, [state, title, detail]) {
  el.dataset.state = state;
  el.querySelector("use").setAttribute("href", `#${state}`);
  el.querySelector("strong").textContent = title;
  el.querySelector("p").textContent = detail;
  el.querySelector("p").hidden = !detail;
}

async function render() {
  const s = await chrome.storage.session.get(null);
  const { enabled = true } = await chrome.storage.local.get("enabled");
  $("enabled").checked = enabled;

  show($("app"), appStatus(app, s, enabled));
  show($("tab"), tabStatus(s, Date.now()));
  $("open").hidden = Boolean(s.spotifyTabId);

  const song = enabled ? s.song : null;
  $("song").hidden = !song;
  $("noSong").hidden = Boolean(song);
  $("noSong").textContent = enabled ? "No song" : "Sending is off";
  if (song) {
    $("songTitle").textContent = song.title;
    $("songArtist").textContent = song.artists.join(", ");
    $("songNow").textContent = clock(song.position_ms);
    $("songEnd").textContent = clock(song.duration_ms);
    const done = song.duration_ms ? Math.min(song.position_ms / song.duration_ms, 1) : 0;
    $("songBar").style.width = `${done * 100}%`;
  }
  $("raw").textContent = song ? JSON.stringify(song, null, 2) : "No data";
}

async function checkApp() {
  try {
    const res = await fetch(`${API}/status`, { cache: "no-store" });
    app = await res.json();
  } catch {
    app = {};
  }
  await render();
}

$("enabled").addEventListener("change", (e) => chrome.storage.local.set({ enabled: e.target.checked }));
chrome.storage.onChanged.addListener(render);

render();
checkApp();
setInterval(checkApp, 3000);
