//! Runs a custom extension's Lua code, shut in: no files, programs or other extensions, a limit on memory and work,
//! and web requests only to the hosts in its `extension.json`.

use crate::extensions::Values;
use mlua::{chunk::ChunkMode, Function, HookTriggers, Lua, LuaOptions, LuaSerdeExt, LuaString, StdLib, Table, Value, VmState};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use ureq::http::Uri;

const MEMORY: usize = 32 * 1024 * 1024;
/// The hook runs after this many Lua instructions.
const STEP: u32 = 10_000;
/// How often it may run in one update, which is a second or so of work.
const MAX_STEPS: u32 = 10_000;

const MAX_REQUESTS: u32 = 10;
const MAX_REDIRECTS: usize = 5;
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_BODY: u64 = 1024 * 1024;
const MAX_LOG_LINE: usize = 300;

/// Takes away what could get out or run without end, before the extension's code is loaded.
const PRELUDE: &str = r#"
local over = ...
os = { time = os.time, date = os.date, clock = os.clock }
load, loadfile, dofile, collectgarbage, string.dump = nil

-- Otherwise a script could keep going by catching the error that ends it.
local pcall_, xpcall_, error_, pack, unpack = pcall, xpcall, error, table.pack, table.unpack
local function checked(...)
    if over() then error_("it took too long", 0) end
    return ...
end
function pcall(...) return checked(pcall_(...)) end
function xpcall(...) return checked(xpcall_(...)) end

-- The limits don't apply to finalizers.
local setmetatable_, rawget_, type_ = setmetatable, rawget, type
function setmetatable(t, m)
    if type_(m) == "table" and rawget_(m, "__gc") ~= nil then error_("__gc isn't supported", 2) end
    return setmetatable_(t, m)
end
"#;

/// What the current update has used up.
#[derive(Default)]
struct Used {
    steps: AtomicU32,
    requests: AtomicU32,
}

pub struct Script {
    lua: Lua,
    used: Arc<Used>,
}

impl Script {
    /// Load the code and run what's outside of functions. `stop` ends it early.
    pub fn start(
        code: &str,
        hosts: &[String],
        settings: &Values,
        stop: Arc<AtomicBool>,
        log: impl Fn(String) + Send + 'static,
    ) -> Result<Self, String> {
        let used = Arc::new(Used::default());
        let start = || -> mlua::Result<Lua> {
            let libs = StdLib::TABLE | StdLib::STRING | StdLib::UTF8 | StdLib::MATH | StdLib::OS;
            let lua = Lua::new_with(libs, LuaOptions::default())?;
            lua.set_memory_limit(MEMORY)?;
            let over = {
                let used = used.clone();
                move || stop.load(Ordering::Relaxed) || used.steps.load(Ordering::Relaxed) >= MAX_STEPS
            };
            let ended = over.clone();
            lua.load(PRELUDE).call::<()>(lua.create_function(move |_, ()| Ok(ended()))?)?;
            let steps = used.clone();
            lua.set_hook(HookTriggers::new().every_nth_instruction(STEP), move |_, _| {
                steps.steps.fetch_add(1, Ordering::Relaxed);
                if over() { Err(mlua::Error::runtime("it took too long")) } else { Ok(VmState::Continue) }
            })?;
            add_functions(&lua, hosts, used.clone(), log)?;
            lua.globals().set("settings", lua.create_table_from(settings.iter().map(|(k, v)| (k.as_str(), v.as_str())))?)?;
            lua.load(code).set_name("@main.lua").set_mode(ChunkMode::Text).exec()?;
            Ok(lua)
        };
        let lua = start().map_err(explain)?;
        Ok(Self { lua, used })
    }

    /// Call `update()`. `None` if it returns nothing, which leaves everything as it was.
    pub fn update(&self, settings: &Values) -> Result<Option<Values>, String> {
        self.used.steps.store(0, Ordering::Relaxed);
        self.used.requests.store(0, Ordering::Relaxed);
        let globals = self.lua.globals();
        let table = self.lua.create_table_from(settings.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        table.and_then(|t| globals.set("settings", t)).map_err(explain)?;
        let Ok(Some(update)) = globals.get::<Option<Function>>("update") else {
            return Err("main.lua has no function called update".into());
        };
        match update.call::<Value>(()).map_err(explain)? {
            Value::Nil => Ok(None),
            Value::Table(t) => values(&t).map(Some),
            other => Err(format!("update() has to return a table, not a {}", other.type_name())),
        }
    }
}

fn values(table: &Table) -> Result<Values, String> {
    let mut out = Values::new();
    for pair in table.pairs::<Value, Value>() {
        let (key, value) = pair.map_err(explain)?;
        let Value::String(key) = key else { return Err("update() has to return a table like { Name = value }".into()) };
        let key = key.to_string_lossy();
        let text = match &value {
            Value::String(s) => s.to_string_lossy().replace('\r', ""),
            Value::Integer(_) | Value::Number(_) => value.to_string().map_err(explain)?,
            // Lets a script write `Name = ready and text`.
            Value::Boolean(false) => continue,
            other => return Err(format!("{key} has to be text or a number, not a {}", other.type_name())),
        };
        out.insert(key, text);
    }
    Ok(out)
}

/// Just the message, without the list of calls that led there.
fn explain(e: mlua::Error) -> String {
    let e = match &e {
        mlua::Error::CallbackError { cause, .. } => cause.to_string(),
        e => e.to_string(),
    };
    let line = e.lines().find(|l| !l.trim().is_empty()).unwrap_or("unknown error");
    line.trim_start_matches("runtime error: ").trim_start_matches("syntax error: ").to_owned()
}

fn add_functions(lua: &Lua, hosts: &[String], used: Arc<Used>, log: impl Fn(String) + Send + 'static) -> mlua::Result<()> {
    let globals = lua.globals();

    let tostring: Function = globals.get("tostring")?;
    let write = lua.create_function(move |_, args: mlua::Variadic<Value>| {
        let mut words = Vec::new();
        for arg in args {
            words.push(tostring.call::<LuaString>(arg)?.to_string_lossy());
        }
        log(words.join(" ").chars().take(MAX_LOG_LINE).collect());
        Ok(())
    })?;
    globals.set("log", write.clone())?;
    globals.set("print", write)?;

    let json = lua.create_table()?;
    json.set("decode", lua.create_function(|lua, text: LuaString| {
        match serde_json::from_slice::<serde_json::Value>(&text.as_bytes()) {
            Ok(value) => {
                let options = mlua::serde::SerializeOptions::new().serialize_none_to_null(false).serialize_unit_to_null(false);
                Ok((lua.to_value_with(&value, options)?, None))
            }
            Err(e) => Ok((Value::Nil, Some(e.to_string()))),
        }
    })?)?;
    json.set("encode", lua.create_function(|lua, value: Value| {
        let value: serde_json::Value = lua.from_value(value)?;
        serde_json::to_string(&value).map_err(mlua::Error::external)
    })?)?;
    globals.set("json", json)?;

    let web = Arc::new(Web { hosts: hosts.to_vec(), used });
    let http = lua.create_table()?;
    let get = web.clone();
    http.set("get", lua.create_function(move |lua, (url, headers): (String, Option<Table>)| {
        answer(lua, get.request(url, headers_from(headers)?, None))
    })?)?;
    http.set("post", lua.create_function(move |lua, (url, body, headers): (String, LuaString, Option<Table>)| {
        answer(lua, web.request(url, headers_from(headers)?, Some(body.as_bytes().to_vec())))
    })?)?;
    globals.set("http", http)
}

fn headers_from(table: Option<Table>) -> mlua::Result<Vec<(String, String)>> {
    table.map_or(Ok(Vec::new()), |t| t.pairs().collect())
}

/// The way Lua reports failures: `nil` and the reason.
fn answer(lua: &Lua, result: Result<Vec<u8>, String>) -> mlua::Result<(Option<LuaString>, Option<String>)> {
    Ok(match result {
        Ok(body) => (Some(lua.create_string(body)?), None),
        Err(e) => (None, Some(e)),
    })
}

struct Web {
    hosts: Vec<String>,
    used: Arc<Used>,
}

impl Web {
    fn check(&self, url: &str) -> Result<Uri, String> {
        let uri: Uri = url.parse().map_err(|_| format!("{url} isn't a web address"))?;
        if !matches!(uri.scheme_str(), Some("http" | "https")) {
            return Err(format!("{url} has to start with https:// or http://"));
        }
        let host = uri.host().unwrap_or_default();
        if !self.hosts.iter().any(|h| h.eq_ignore_ascii_case(host)) {
            return Err(format!("{host} isn't under \"hosts\" in extension.json"));
        }
        Ok(uri)
    }

    /// GET, or POST with a body.
    fn request(&self, url: String, mut headers: Vec<(String, String)>, body: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
        if self.used.requests.fetch_add(1, Ordering::Relaxed) >= MAX_REQUESTS {
            return Err(format!("only {MAX_REQUESTS} web requests are allowed in one update"));
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            // Followed below, as each step has to be an allowed host.
            .max_redirects(0)
            .user_agent(concat!("vrcosc/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let mut uri = self.check(&url)?;
        for _ in 0..=MAX_REDIRECTS {
            let response = match &body {
                None => headers.iter().fold(agent.get(&uri), |r, (k, v)| r.header(k, v)).call(),
                Some(body) => headers.iter().fold(agent.post(&uri), |r, (k, v)| r.header(k, v)).send(&body[..]),
            };
            let mut response = response.map_err(|e| e.to_string())?;
            let status = response.status().as_u16();
            let to = response.headers().get("location").and_then(|l| l.to_str().ok());
            if let (301 | 302 | 303 | 307 | 308, None, Some(to)) = (status, &body, to) {
                let next = self.check(&resolve(&uri, to))?;
                // They may hold a key that's only meant for the first one.
                if next.authority() != uri.authority() || next.scheme() != uri.scheme() {
                    headers.clear();
                }
                uri = next;
                continue;
            }
            if !(200..300).contains(&status) {
                return Err(format!("the website answered with error {status}"));
            }
            return response.body_mut().with_config().limit(MAX_BODY).read_to_vec().map_err(|e| e.to_string());
        }
        Err("too many redirects".into())
    }
}

/// Where a redirect goes, which can be given without the host.
fn resolve(from: &Uri, to: &str) -> String {
    let scheme = from.scheme_str().unwrap_or("https");
    let host = from.authority().map_or("", |a| a.as_str());
    if to.contains("://") {
        to.to_owned()
    } else if to.starts_with("//") {
        format!("{scheme}:{to}")
    } else if to.starts_with('/') {
        format!("{scheme}://{host}{to}")
    } else {
        let folder = from.path().rsplit_once('/').map_or("", |(folder, _)| folder);
        format!("{scheme}://{host}{folder}/{to}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::time::Instant;

    fn start(code: &str) -> Result<Script, String> {
        Script::start(code, &["127.0.0.1".into()], &Values::new(), Arc::default(), |_| {})
    }

    /// The value of `X` after one update.
    fn eval(code: &str) -> Result<String, String> {
        let script = start(&format!("function update() {code} end"))?;
        Ok(script.update(&Values::new())?.and_then(|mut v| v.remove("X")).unwrap_or_default())
    }

    #[test]
    fn converts_values() {
        assert_eq!(eval("return { X = 'é' }").unwrap(), "é");
        assert_eq!(eval("return { X = 3 }").unwrap(), "3");
        assert_eq!(eval("return { X = 1.5 }").unwrap(), "1.5");
        assert_eq!(eval("return { X = false }").unwrap(), "");
        assert_eq!(eval("").unwrap(), "");
        assert!(eval("return { X = {} }").unwrap_err().contains("text or a number"));
        assert!(eval("return { 'a' }").unwrap_err().contains("Name = value"));
        assert!(eval("return 5").unwrap_err().contains("a table"));
        assert!(start("x = 1").unwrap().update(&Values::new()).unwrap_err().contains("called update"));
    }

    #[test]
    fn keeps_variables_between_updates() {
        let script = start("n = 0 function update() n = n + 1 return { X = n } end").unwrap();
        script.update(&Values::new()).unwrap();
        assert_eq!(script.update(&Values::new()).unwrap().unwrap()["X"], "2");
    }

    #[test]
    fn reads_and_writes_json() {
        assert_eq!(eval(r#"return { X = json.decode('{"a":[1,{"b":"c"}],"n":null}').a[2].b }"#).unwrap(), "c");
        assert_eq!(eval(r#"return { X = json.decode('{"n":null}').n == nil and "nil" }"#).unwrap(), "nil");
        assert_eq!(eval("local v, e = json.decode('{') return { X = v == nil and e and 'failed' }").unwrap(), "failed");
        assert_eq!(eval("return { X = json.encode({ a = { 1, 2 } }) }").unwrap(), r#"{"a":[1,2]}"#);
    }

    #[test]
    fn has_no_way_out() {
        for name in ["io", "require", "package", "debug", "load", "loadfile", "dofile", "coroutine", "os.execute", "os.remove", "os.getenv", "string.dump"] {
            assert_eq!(eval(&format!("return {{ X = type({name}) }}")).unwrap(), "nil", "{name}");
        }
        assert_ne!(eval("return { X = os.date('%Y') }").unwrap(), "");
        // Precompiled code could break Lua's own checks.
        assert!(start("\x1bLua").is_err());
        assert!(eval("setmetatable({}, { __gc = function() end })").is_err());
    }

    #[test]
    fn stops_what_runs_too_long() {
        let begin = Instant::now();
        assert!(eval("while true do end").unwrap_err().contains("too long"));
        assert!(eval("while true do pcall(function() while true do end end) end").unwrap_err().contains("too long"));
        assert!(eval("local t = {} while true do t[#t + 1] = ('x'):rep(1000000) .. #t end").unwrap_err().contains("memory"));
        assert!(begin.elapsed() < Duration::from_secs(60));
        // The next update starts fresh.
        let script = start("function update() if not again then again = true while true do end end return { X = 'ok' } end").unwrap();
        assert!(script.update(&Values::new()).is_err());
        assert_eq!(script.update(&Values::new()).unwrap().unwrap()["X"], "ok");
    }

    #[test]
    fn stops_when_turned_off() {
        let stop = Arc::new(AtomicBool::new(true));
        let result = Script::start("while true do end", &[], &Values::new(), stop, |_| {});
        assert!(result.is_err());
    }

    #[test]
    fn reaches_only_listed_hosts() {
        let web = Web { hosts: vec!["Example.com".into()], used: Arc::default() };
        assert!(web.check("https://example.com/a?b=c").is_ok());
        for url in ["https://evil.com", "https://example.com@evil.com/", "https://example.com.evil.com", "https://sub.example.com", "file:///etc/passwd", "ftp://example.com", "example.com", ""] {
            assert!(web.check(url).is_err(), "{url}");
        }
        let from = "https://example.com/a/b?c".parse().unwrap();
        assert_eq!(resolve(&from, "/x"), "https://example.com/x");
        assert_eq!(resolve(&from, "x"), "https://example.com/a/x");
        assert_eq!(resolve(&from, "//evil.com/x"), "https://evil.com/x");
        assert_eq!(resolve(&from, "http://evil.com"), "http://evil.com");
    }

    #[test]
    fn fetches_and_checks_redirects() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                let first = lines.next().unwrap_or_default();
                let key = lines.take_while(|l| !l.is_empty()).any(|l| l.eq_ignore_ascii_case("x-key: secret"));
                let (status, location, body) = match first.split(' ').nth(1).unwrap_or_default() {
                    "/ok" => (200, "", if key { "with key" } else { "hello" }),
                    "/near" => (302, "/ok", ""),
                    "/away" => (302, "http://localhost/ok", ""),
                    "/loop" => (302, "/loop", ""),
                    _ => (404, "", ""),
                };
                let length = body.len();
                let _ = write!(stream, "HTTP/1.1 {status} X\r\nLocation: {location}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}");
            }
        });
        let get = |path: &str, rest: &str| {
            eval(&format!("local b, e = http.get('http://127.0.0.1:{port}{path}'{rest}) return {{ X = b or e }}")).unwrap()
        };
        assert_eq!(get("/ok", ""), "hello");
        assert_eq!(get("/near", ", { ['X-Key'] = 'secret' }"), "with key");
        assert!(get("/away", "").contains("localhost isn't under"));
        assert!(get("/loop", "").contains("too many"));
        assert!(get("/gone", "").contains("404"));
        let many = format!("local e for i = 1, 11 do _, e = http.get('http://127.0.0.1:{port}/ok') end return {{ X = e }}");
        assert!(eval(&many).unwrap().contains("only 10"));
    }
}
