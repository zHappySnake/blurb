// Runs the extension's scripts against stubbed browser APIs: node --test spotify-extension/tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.join(__dirname, "..");
const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
const plain = (value) => JSON.parse(JSON.stringify(value));
const settle = () => new Promise((resolve) => setImmediate(resolve));

test("manifest only points at files that exist", () => {
  const m = JSON.parse(read("manifest.json"));
  const scripts = m.content_scripts.flatMap((c) => c.js);
  const icons = [...Object.values(m.icons), ...Object.values(m.action.default_icon)];
  const files = [m.background.service_worker, m.action.default_popup, ...scripts, ...icons];
  files.push(...[...read("popup.html").matchAll(/(?:src|link rel="stylesheet" href)="([^"]+)"/g)].map((x) => x[1]));
  files.push(...[...read("popup.css").matchAll(/url\(([^)]+)\)/g)].map((x) => x[1]));
  for (const f of files) assert.ok(fs.existsSync(path.join(ROOT, f)), f);
});

// --- content.js ---

const id = (name) => `[data-testid="${name}"]`;
const el = (textContent, extra = {}) => ({
  textContent,
  closest: () => null,
  querySelector: () => null,
  querySelectorAll: () => [],
  getAttribute: () => null,
  ...extra,
});

/** Run content.js once against a fake page and return the messages it sent. */
function runContent({ elements = {}, media = null }) {
  const sent = [];
  // Selector lists match if any one of their parts does.
  const find = (sel) => sel.split(", ").map((s) => elements[s]).find(Boolean) ?? null;
  vm.runInNewContext(read("content.js"), {
    URL,
    location: { origin: "https://open.spotify.com" },
    document: {
      documentElement: { dataset: media ? { vrcoscMedia: JSON.stringify(media) } : {} },
      querySelector: find,
      querySelectorAll: () => [],
    },
    chrome: { runtime: { sendMessage: async (msg) => void sent.push(plain(msg)) } },
    setInterval: () => 1,
    clearInterval: () => {},
  });
  return sent;
}

function playerBar({ position = "1:23", duration = "3:45", range = null } = {}) {
  const link = { getAttribute: () => "/track/abc" };
  const title = el("Song Title", { closest: () => link });
  const elements = {
    [id("now-playing-widget-v2")]: el("", { querySelector: () => title }),
    [id("now-playing-widget-v2-byline")]: el("A, B", { querySelectorAll: () => [el("A"), el("B"), el("A")] }),
    [id("playback-position")]: el(position),
    [id("playback-duration")]: el(duration),
  };
  if (range) elements[`${id("playback-progressbar")} input[type="range"]`] = range;
  return elements;
}

test("reads the song from the player bar", () => {
  const sent = runContent({ elements: playerBar(), media: { album: "Album", state: "playing" } });
  assert.deepEqual(sent, [
    {
      type: "song",
      song: {
        title: "Song Title",
        artists: ["A", "B"],
        album: "Album",
        position_ms: 83000,
        duration_ms: 225000,
        playing: true,
        url: "https://open.spotify.com/track/abc",
      },
    },
  ]);
});

test("works out the length when the label shows remaining time", () => {
  const [{ song }] = runContent({ elements: playerBar({ position: "1:00:00", duration: "-2:30" }) });
  assert.equal(song.position_ms, 3600000);
  assert.equal(song.duration_ms, 3750000);
});

test("prefers the exact length from the slider", () => {
  const [{ song }] = runContent({ elements: playerBar({ range: { max: "225400", value: "80000" } }) });
  assert.equal(song.duration_ms, 225400);
});

test("falls back to mediaSession", () => {
  const [{ song }] = runContent({ media: { title: "T", artist: "X", album: "", state: "paused" } });
  assert.equal(song.title, "T");
  assert.deepEqual(song.artists, ["X"]);
  assert.equal(song.album, null);
  assert.equal(song.playing, false);
});

test("clears the song during ads and stays quiet with nothing playing", () => {
  const elements = { ...playerBar(), [id("ad-countdown-timer")]: el("0:15") };
  assert.deepEqual(runContent({ elements }), [{ type: "clear", reason: "ad" }]);
  assert.deepEqual(runContent({}), []);
});

// --- background.js ---

function runBackground({ enabled, fetchImpl = async () => ({ ok: true }) } = {}) {
  const listeners = {};
  const on = (name) => ({ addListener: (fn) => (listeners[name] = fn) });
  const area = (data) => ({
    data,
    get: async (key) => (data[key] === undefined ? {} : { [key]: data[key] }),
    set: async (patch) => void Object.assign(data, patch),
    remove: async (key) => void delete data[key],
  });
  const session = area({});
  const requests = [];
  vm.runInNewContext(read("background.js"), {
    fetch: async (url, init) => {
      requests.push({ url, method: init.method, body: init.body && JSON.parse(init.body) });
      return fetchImpl();
    },
    chrome: {
      runtime: { id: "ext", onMessage: on("message") },
      tabs: { onRemoved: on("removed") },
      storage: { local: area({ enabled }), session, onChanged: on("changed") },
    },
  });
  return { listeners, requests, session: session.data };
}

const fromTab = { id: "ext", tab: { id: 7 } };
const SPOTIFY = "http://127.0.0.1:9123/v1/spotify";

test("forwards songs and clears to the app", async () => {
  const { listeners, requests, session } = runBackground();
  listeners.message({ type: "song", song: { title: "T" } }, fromTab);
  await settle();
  listeners.message({ type: "clear", reason: "ad" }, fromTab);
  await settle();
  assert.deepEqual(requests, [
    { url: SPOTIFY, method: "POST", body: { title: "T" } },
    { url: SPOTIFY, method: "DELETE", body: undefined },
  ]);
  assert.equal(session.ok, true);
  assert.equal(session.ad, true);
});

test("sends nothing when switched off or for messages from elsewhere", async () => {
  const off = runBackground({ enabled: false });
  off.listeners.message({ type: "song", song: { title: "T" } }, fromTab);
  const other = runBackground();
  other.listeners.message({ type: "song", song: { title: "T" } }, { id: "someone-else", tab: { id: 1 } });
  await settle();
  assert.deepEqual(off.requests, []);
  assert.deepEqual(other.requests, []);
});

test("closing the Spotify tab clears the song, other tabs don't", async () => {
  const { listeners, requests } = runBackground();
  listeners.message({ type: "song", song: { title: "T" } }, fromTab);
  await settle();
  await listeners.removed(99);
  assert.equal(requests.length, 1);
  await listeners.removed(7);
  assert.equal(requests.at(-1).method, "DELETE");
});

test("reports when the app isn't reachable", async () => {
  const { listeners, session } = runBackground({
    fetchImpl: async () => {
      throw new Error("Failed to fetch");
    },
  });
  listeners.message({ type: "song", song: { title: "T" } }, fromTab);
  await settle();
  assert.equal(session.ok, false);
  assert.equal(session.error, "Failed to fetch");
});

// --- popup.js ---

/** Run popup.js once and return its elements by id. */
async function runPopup({ session = {}, local = {}, version = "1.2.3" } = {}) {
  const elements = {};
  const make = () => {
    const parts = {};
    return {
      dataset: {},
      style: {},
      setAttribute() {},
      addEventListener() {},
      querySelector: (sel) => (parts[sel] ??= make()),
    };
  };
  const area = (data) => ({ get: async () => data, set: async () => {} });
  vm.runInNewContext(read("popup.js"), {
    document: { getElementById: (name) => (elements[name] ??= make()) },
    chrome: { storage: { session: area(session), local: area(local), onChanged: { addListener() {} } } },
    fetch: async () => {
      if (!version) throw new Error("refused");
      return { json: async () => ({ version }) };
    },
    setInterval: () => 1,
  });
  for (let i = 0; i < 5; i++) await settle();
  const status = (name) => [elements[name].dataset.state, elements[name].querySelector("strong").textContent];
  return { elements, app: status("app"), tab: status("tab") };
}

const SONG = { title: "Title", artists: ["A", "B"], position_ms: 30000, duration_ms: 120000, playing: true };

test("popup shows the song", async () => {
  const { elements, app, tab } = await runPopup({ session: { spotifyTabId: 1, song: SONG, updatedAt: Date.now() } });
  assert.deepEqual([app, tab], [["ok", "Connected to Blurb"], ["ok", "Song playing"]]);
  assert.equal(elements.songArtist.textContent, "A, B");
  assert.deepEqual([elements.songNow.textContent, elements.songEnd.textContent], ["0:30", "2:00"]);
  assert.equal(elements.songBar.style.width, "25%");
  assert.ok(!elements.song.hidden && elements.noSong.hidden && elements.open.hidden);
});

test("popup says what's wrong", async () => {
  const closed = await runPopup({ version: null });
  assert.deepEqual([closed.app, closed.tab], [["problem", "Blurb isn’t running"], ["todo", "No Spotify tab"]]);
  assert.ok(!closed.elements.open.hidden);

  const old = { spotifyTabId: 1, song: SONG, updatedAt: Date.now() - 60000 };
  assert.deepEqual((await runPopup({ session: old })).tab, ["problem", "No update from the Spotify tab"]);
  // A paused song is only reported now and then.
  assert.deepEqual((await runPopup({ session: { ...old, song: { ...SONG, playing: false } } })).tab, ["ok", "Song paused"]);

  const failed = { ...old, error: "HTTP 500" };
  assert.deepEqual((await runPopup({ session: failed })).app, ["problem", "Can’t send the song"]);
  const off = await runPopup({ session: failed, local: { enabled: false } });
  assert.deepEqual(off.app, ["ok", "Connected to Blurb"]);
  assert.ok(off.elements.song.hidden);
});
