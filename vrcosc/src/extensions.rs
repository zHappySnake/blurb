//! What can provide live info: the built-in sources, which can be turned off, and custom extensions, which are folders
//! with an `extension.json` and a `main.lua` in `vrcosc/extensions` in the config folder.
//!
//! Custom extensions are off until turned on. Each one that's on runs on its own thread, so a slow or broken one can't
//! hold up the app; `template::lookup` only reads the latest values. See [`crate::script`] for what they can do.

use crate::model::Settings;
use crate::script::Script;
use crate::template::{self, Source, VarInfo};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(100);
/// Wait for a pause in typing before running with changed settings.
const SETTLE: Duration = Duration::from_millis(800);
const LOG_LINES: usize = 50;
/// More than fits into the chatbox, so what's cut off there is still visible in the app.
const MAX_VALUE: usize = 500;

pub type Values = BTreeMap<String, String>;

#[derive(Deserialize, Clone, Debug, Default)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub version: String,
    /// The websites it may connect to.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// Seconds between updates.
    #[serde(default = "default_every")]
    pub every: f64,
    pub variables: Vec<Variable>,
    #[serde(default)]
    pub settings: Vec<Setting>,
}

fn default_every() -> f64 {
    5.0
}

#[derive(Deserialize, Clone, Debug)]
pub struct Variable {
    pub name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub description: String,
}

/// A text field in the app.
#[derive(Deserialize, Clone, Debug)]
pub struct Setting {
    pub key: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub default: String,
    #[serde(default)]
    pub hint: String,
    /// Hide what's typed, for example for an API key.
    #[serde(default)]
    pub secret: bool,
}

pub struct Extension {
    /// The folder's name.
    pub id: &'static str,
    pub dir: PathBuf,
    pub manifest: Manifest,
    pub variables: Vec<&'static VarInfo>,
    /// Why it can't be used.
    pub problem: Option<String>,
}

/// How a custom extension that's on is doing.
#[derive(Clone, Default)]
pub struct Report {
    /// It has finished an update, or failed to.
    pub ready: bool,
    pub error: Option<String>,
    pub log: VecDeque<String>,
}

struct Running {
    stop: Arc<AtomicBool>,
    values: Values,
    report: Report,
}

struct State {
    loaded: Vec<Arc<Extension>>,
    running: BTreeMap<&'static str, Running>,
    settings: BTreeMap<String, Values>,
}

static STATE: Mutex<State> = Mutex::new(State { loaded: Vec::new(), running: BTreeMap::new(), settings: BTreeMap::new() });
/// One bit for each built-in source that's off.
static OFF: AtomicU32 = AtomicU32::new(0);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn bit(source: Source) -> u32 {
    Source::ALL.iter().position(|&s| s == source).map_or(0, |i| 1 << i)
}

/// Whether a source is on. Its variables have no data otherwise.
pub fn on(source: Source) -> bool {
    #[cfg(test)]
    if tests::PRETEND_OFF.get() == Some(source) {
        return false;
    }
    match source {
        Source::Custom(id) => state().running.contains_key(id),
        _ => OFF.load(Ordering::Relaxed) & bit(source) == 0,
    }
}

/// Start and stop what the settings say. Called whenever they may have changed, and cheap when they didn't.
pub fn configure(settings: &Settings) {
    let off = Source::ALL.into_iter().filter(|&s| !settings.uses(s)).fold(0, |bits, s| bits | bit(s));
    OFF.store(off, Ordering::Relaxed);
    configure_custom(&settings.extensions, &settings.extension_settings);
}

fn configure_custom(on: &[String], settings: &BTreeMap<String, Values>) {
    let mut s = state();
    let State { loaded, running, settings: current } = &mut *s;
    if current != settings {
        current.clone_from(settings);
    }
    let wanted = |id: &str| on.iter().any(|o| o == id);
    running.retain(|id, r| {
        let keep = wanted(id);
        if !keep {
            r.stop.store(true, Ordering::Relaxed);
        }
        keep
    });
    for ext in loaded.iter().filter(|e| e.problem.is_none() && wanted(e.id)) {
        running.entry(ext.id).or_insert_with(|| {
            let stop = Arc::new(AtomicBool::new(false));
            let (ext, stopped) = (ext.clone(), stop.clone());
            let thread = std::thread::Builder::new().name(format!("ext {}", ext.id));
            thread.spawn(move || run(&ext, &stopped)).expect("spawn extension thread");
            Running { stop, values: Values::new(), report: Report::default() }
        });
    }
}

/// The custom extensions that were found, by name.
pub fn loaded() -> Vec<Arc<Extension>> {
    state().loaded.clone()
}

pub fn get(id: &str) -> Option<Arc<Extension>> {
    state().loaded.iter().find(|e| e.id == id).cloned()
}

pub fn find_variable(name: &str) -> Option<&'static VarInfo> {
    state().loaded.iter().flat_map(|e| &e.variables).copied().find(|v| v.name == name)
}

/// The latest value of a custom extension's variable. `None` until its first update.
pub fn value(id: &str, name: &str) -> Option<String> {
    let s = state();
    let r = s.running.get(id)?;
    r.report.ready.then(|| r.values.get(name).cloned().unwrap_or_default())
}

pub fn report(id: &str) -> Option<Report> {
    state().running.get(id).map(|r| r.report.clone())
}

pub fn folder() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("vrcosc").join("extensions"))
}

/// Read the extensions folder again and restart the ones that are on.
pub fn reload() {
    let found = folder().map(|f| scan(&f)).unwrap_or_default();
    let mut s = state();
    for r in s.running.values() {
        r.stop.store(true, Ordering::Relaxed);
    }
    s.running.clear();
    s.loaded = found;
}

fn scan(folder: &Path) -> Vec<Arc<Extension>> {
    let mut dirs: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    let mut names = BTreeSet::new();
    let mut found: Vec<_> = dirs.iter().filter_map(|dir| read(dir, &mut names)).map(Arc::new).collect();
    found.sort_by_key(|e| e.manifest.name.to_lowercase());
    found
}

/// `None` for folders that can't be meant as an extension. `taken` collects the variable names in use.
fn read(dir: &Path, taken: &mut BTreeSet<String>) -> Option<Extension> {
    let name = dir.file_name()?.to_str().filter(|n| !n.starts_with('.'))?;
    let id = intern(name);
    let manifest = std::fs::read_to_string(dir.join("extension.json"))
        .map_err(|e| format!("Can't read extension.json: {e}"))
        // Some editors on Windows put this mark at the start.
        .and_then(|text| serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("extension.json: {e}")))
        .and_then(|m| check(m, taken));
    Some(match manifest {
        Ok(manifest) => {
            taken.extend(manifest.variables.iter().map(|v| v.name.clone()));
            let variables = manifest.variables.iter().map(|v| variable(id, v)).collect();
            Extension { id, dir: dir.into(), manifest, variables, problem: None }
        }
        Err(problem) => {
            let manifest = Manifest { name: name.into(), ..Default::default() };
            Extension { id, dir: dir.into(), manifest, variables: Vec::new(), problem: Some(problem) }
        }
    })
}

fn check(mut m: Manifest, taken: &BTreeSet<String>) -> Result<Manifest, String> {
    if m.name.trim().is_empty() {
        return Err("extension.json: the name is empty".into());
    }
    if m.variables.is_empty() {
        return Err("extension.json: it needs at least one variable".into());
    }
    let mut own = BTreeSet::new();
    for v in &m.variables {
        let name = &v.name;
        if name.is_empty() || !name.chars().all(char::is_alphanumeric) {
            return Err(format!("extension.json: \u{201c}{name}\u{201d} can't be a variable name. Use only letters and digits"));
        }
        if template::built_in(name).is_some() || taken.contains(name) || !own.insert(name) {
            return Err(format!("There is already a variable called {name}"));
        }
    }
    m.every = if m.every.is_finite() { m.every.clamp(1.0, 86_400.0) } else { default_every() };
    Ok(m)
}

/// Variables are handed around as `'static`, like the built-in ones. What a reload leaves behind is tiny.
fn variable(id: &'static str, v: &Variable) -> &'static VarInfo {
    let label = if v.label.is_empty() { &v.name } else { &v.label };
    let (name, label, description) = (intern(&v.name), intern(label), intern(&v.description));
    Box::leak(Box::new(VarInfo { name, label, source: Source::Custom(id), description }))
}

/// Keep a text for as long as the app runs, once.
pub fn intern(text: &str) -> &'static str {
    static TEXTS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut texts = TEXTS.lock().unwrap();
    if let Some(known) = texts.get(text) {
        return known;
    }
    let kept: &'static str = Box::leak(text.into());
    texts.insert(kept);
    kept
}

/// What the extension's settings are now, with defaults for those nobody changed.
fn settings_of(ext: &Extension) -> Values {
    let s = state();
    let set = s.settings.get(ext.id);
    let value = |f: &Setting| set.and_then(|v| v.get(&f.key)).unwrap_or(&f.default).clone();
    ext.manifest.settings.iter().map(|f| (f.key.clone(), value(f))).collect()
}

/// Change what's shown for an extension, unless it was turned off or restarted meanwhile.
fn publish(ext: &Extension, stop: &Arc<AtomicBool>, change: impl FnOnce(&mut Running)) {
    if let Some(r) = state().running.get_mut(ext.id).filter(|r| Arc::ptr_eq(&r.stop, stop)) {
        change(r);
    }
}

fn run(ext: &Extension, stop: &Arc<AtomicBool>) {
    let stopped = || stop.load(Ordering::Relaxed);
    let mut script = None;
    while !stopped() {
        let started = Instant::now();
        let settings = settings_of(ext);
        let result = update(ext, stop, &mut script, &settings);
        publish(ext, stop, |r| {
            r.report.ready = true;
            match result {
                Ok(values) => {
                    r.report.error = None;
                    if let Some(values) = values {
                        r.values = values.into_iter().map(|(k, v)| (k, v.chars().take(MAX_VALUE).collect())).collect();
                    }
                }
                Err(e) => {
                    r.values.clear();
                    r.report.error = Some(e);
                }
            }
        });

        let mut latest = (settings.clone(), Instant::now());
        while !stopped() && started.elapsed().as_secs_f64() < ext.manifest.every {
            std::thread::sleep(TICK);
            let now = settings_of(ext);
            if now != latest.0 {
                latest = (now, Instant::now());
            }
            if latest.0 != settings && latest.1.elapsed() >= SETTLE {
                break;
            }
        }
    }
}

/// Run the script once, starting it first if needed. `Ok(None)` means nothing changed.
fn update(ext: &Extension, stop: &Arc<AtomicBool>, script: &mut Option<Script>, settings: &Values) -> Result<Option<Values>, String> {
    if script.is_none() {
        let code = std::fs::read_to_string(ext.dir.join("main.lua")).map_err(|e| format!("Can't read main.lua: {e}"))?;
        let log = {
            let (id, stop) = (ext.id, stop.clone());
            move |line: String| {
                if let Some(r) = state().running.get_mut(id).filter(|r| Arc::ptr_eq(&r.stop, &stop)) {
                    r.report.log.push_back(line);
                    if r.report.log.len() > LOG_LINES {
                        r.report.log.pop_front();
                    }
                }
            }
        };
        *script = Some(Script::start(&code, &ext.manifest.hosts, settings, stop.clone(), log)?);
    }
    let values = script.as_ref().unwrap().update(settings)?;
    if let Some(name) = values.iter().flat_map(|v| v.keys()).find(|k| !ext.manifest.variables.iter().any(|v| v.name == **k)) {
        return Err(format!("main.lua returned {name}, which isn't a variable in extension.json"));
    }
    Ok(values)
}

/// Make a new extension to start from, and return its folder.
pub fn create() -> std::io::Result<PathBuf> {
    create_in(&folder().ok_or(std::io::ErrorKind::NotFound)?)
}

fn create_in(folder: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    for n in 1.. {
        let end = if n == 1 { String::new() } else { n.to_string() };
        let dir = folder.join(format!("my-extension{end}"));
        match std::fs::create_dir(&dir) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            result => result?,
        }
        // Names have to be different from those of the ones that are there already.
        let manifest = include_str!("../../examples/extensions/dice/extension.json")
            .replace("\"Dice\"", &format!("\"MyExtension{end}\""))
            .replace("Dice roll", &format!("My extension{}", if n == 1 { String::new() } else { format!(" {n}") }));
        std::fs::write(dir.join("extension.json"), manifest)?;
        let code = include_str!("../../examples/extensions/dice/main.lua").replace("Dice =", &format!("MyExtension{end} ="));
        std::fs::write(dir.join("main.lua"), code)?;
        return Ok(dir);
    }
    unreachable!()
}

/// Show a folder in the system's file manager.
pub fn open_folder(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program).arg(path).spawn()?;
    // Collect it when it's done, so it doesn't stay behind as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::Cell;

    thread_local! {
        /// Tests share the real switches, so one that needs a source off says so just for its own thread.
        pub static PRETEND_OFF: Cell<Option<Source>> = const { Cell::new(None) };
    }

    /// A folder that's removed at the end.
    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("vrcosc-test-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn add(&self, id: &str, manifest: &str, code: &str) {
            let dir = self.0.join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("extension.json"), manifest).unwrap();
            std::fs::write(dir.join("main.lua"), code).unwrap();
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn wait_for(what: &str, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(10), "timed out: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn explains_what_is_wrong_with_a_manifest() {
        let temp = Temp::new("manifests");
        let one = |name: &str| format!(r#"{{"name":"X","variables":[{{"name":"{name}"}}]}}"#);
        temp.add("a-good", &one("Mine"), "");
        temp.add("b-same", &one("Mine"), "");
        temp.add("c-builtin", &one("Time"), "");
        temp.add("d-name", &one("Not good"), "");
        temp.add("e-broken", "{", "");
        temp.add("f-empty", r#"{"name":"X","variables":[]}"#, "");
        std::fs::create_dir(temp.0.join("g-nothing")).unwrap();
        std::fs::create_dir(temp.0.join(".git")).unwrap();
        let mut found = scan(&temp.0);
        found.sort_by_key(|e| e.id);
        assert_eq!(found.len(), 7);
        assert!(found[0].problem.is_none());
        assert_eq!(found[0].variables[0].label, "Mine");
        for (ext, part) in found[1..].iter().zip(["already", "already", "letters", "extension.json", "at least one", "read"]) {
            assert!(ext.problem.as_ref().unwrap().contains(part), "{:?}", ext.problem);
        }
    }

    #[test]
    fn new_ones_and_examples_work() {
        let temp = Temp::new("create");
        for _ in 0..2 {
            create_in(&temp.0).unwrap();
        }
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/extensions");
        assert_eq!(scan(&examples).len(), 2);
        for ext in scan(&temp.0).iter().chain(&scan(&examples)) {
            assert_eq!(ext.problem, None, "{}", ext.id);
            if ext.manifest.hosts.is_empty() {
                let values = update(ext, &Arc::default(), &mut None, &settings_of(ext)).unwrap().unwrap();
                assert!(!values[ext.variables[0].name].is_empty());
            }
        }
        let labels: BTreeSet<_> = scan(&temp.0).iter().map(|e| e.manifest.name.clone()).collect();
        assert_eq!(labels.len(), 2);
    }

    /// `cargo test live_example -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_example() {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/extensions");
        let ext = scan(&examples).into_iter().find(|e| e.id == "github-stars").unwrap();
        let values = update(&ext, &Arc::default(), &mut None, &settings_of(&ext)).unwrap().expect("GitHub answers");
        println!("{values:?}");
        assert!(values["GitHubStars"].parse::<u32>().is_ok());
    }

    /// The whole way from the folder to a message. The only test that uses the shared state for custom extensions.
    #[test]
    fn runs_what_is_on() {
        let temp = Temp::new("run");
        let manifest = r#"{"name":"Greeter","every":1,"variables":[{"name":"TestGreeting"},{"name":"TestNothing"}],
                           "settings":[{"key":"who","default":"you"}]}"#;
        temp.add("greeter", manifest, "function update() log('ran') return { TestGreeting = 'hi ' .. settings.who } end");
        temp.add("broken", r#"{"name":"Broken","every":1,"variables":[{"name":"TestBroken"}]}"#, "function update()\n error('oh no') end");
        state().loaded = scan(&temp.0);

        // Off: known, but without data.
        assert_eq!(template::sources("{{TestGreeting}}"), [Source::Custom("greeter")]);
        assert_eq!(template::render("a{{TestGreeting}}[[ {{TestGreeting}}!]]"), "a");

        let on = ["greeter".to_owned(), "broken".to_owned(), "gone".to_owned()];
        let mut settings = BTreeMap::new();
        configure_custom(&on, &settings);
        wait_for("greeting", || template::render("{{TestGreeting}}") == "hi you");
        assert_eq!(template::render("{{TestGreeting}}[[ {{TestNothing}}]]"), "hi you");
        assert_eq!(report("greeter").unwrap().log[0], "ran");
        wait_for("error", || report("broken").unwrap().error.is_some());
        assert_eq!(report("broken").unwrap().error.unwrap(), "main.lua:2: oh no");
        assert!(report("gone").is_none());

        settings.insert("greeter".into(), Values::from([("who".into(), "me".into())]));
        configure_custom(&on, &settings);
        wait_for("changed setting", || template::render("{{TestGreeting}}") == "hi me");

        configure_custom(&[], &settings);
        assert_eq!(template::render("{{TestGreeting}}"), "");
        assert!(report("greeter").is_none());
        state().loaded.clear();
        assert_eq!(template::render("{{TestGreeting}}"), "{{TestGreeting}}");
    }
}
