/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Plugins that change PsyNet replies on their way to the game.
//!
//! Each `.js` file in the plugins folder names the messages it wants with
//! `rlim.proxy.on("Shops/*", body => body)` and gets only those bodies. Login
//! messages, bodies holding credentials, and headers are never passed on.

use rquickjs::{CatchResultExt, Context, Function, Object, Runtime};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

const MEMORY_LIMIT: usize = 64 * 1024 * 1024;
const STACK_LIMIT: usize = 512 * 1024;
const LOAD_LIMIT_MS: u64 = 1000;
const CALL_LIMIT_MS: u64 = 150;
const REPLY_WAIT: Duration = Duration::from_millis(600);
const BODY_MAX: usize = 4 * 1024 * 1024;
const TIMEOUTS_MAX: u32 = 3;
/// The name plugins use for the startup config, which is not a PsyNet service.
pub const CONFIG: &str = "config";

const BLOCKED_SERVICES: [&str; 6] = ["auth", "login", "token", "session", "account", "password"];
const SECRET_KEYS: [&str; 9] =
    ["token", "ticket", "password", "secret", "credential", "sessionid", "hmackey", "encryptionkey", "authcode"];

const PRELUDE: &str = r#"
(() => {
  const list = [];
  const text = a => a.map(v => typeof v === 'string' ? v : JSON.stringify(v)).join(' ');
  const log = globalThis.__log; delete globalThis.__log;
  globalThis.console = { log: (...a) => log(text(a)), info: (...a) => log(text(a)), warn: (...a) => log(text(a)), error: (...a) => log(text(a)) };
  const clean = s => s.trim().toLowerCase().replace(/\s+v\d+$/, '');
  const hits = (want, name) => want.endsWith('*') ? name.startsWith(want.slice(0, -1)) : want === name;
  globalThis.rlim = Object.freeze({ proxy: Object.freeze({ on(service, fn) {
    if (typeof service !== 'string' || typeof fn !== 'function') throw new TypeError('rlim.proxy.on needs a service name and a function');
    const want = clean(service);
    if (want !== 'config' && !/^[a-z0-9_]+\/./.test(want)) throw new Error('Name a service, such as "Shops/GetShopCatalogue" or "Shops/*"');
    list.push([want, fn]);
  } }) });
  Object.defineProperty(globalThis, '__wants', { value: () => list.map(x => x[0]) });
  Object.defineProperty(globalThis, '__run', { value: (service, json) => {
    const name = clean(service);
    let body = JSON.parse(json), changed = false;
    for (const [want, fn] of list) {
      if (!hits(want, name)) continue;
      const next = fn(body, service);
      if (next !== undefined && next !== null) {
        if (typeof next !== 'object') throw new TypeError('A handler must return the body or nothing');
        body = next; changed = true;
      }
    }
    return changed ? JSON.stringify(body) : null;
  } });
})();
"#;

#[derive(Clone, serde::Serialize)]
pub struct ProxyPlugin {
    pub file: String,
    pub services: Vec<String>,
    pub error: Option<String>,
}

struct Job {
    service: String,
    body: String,
    reply: tokio::sync::oneshot::Sender<Option<String>>,
}

struct Host {
    jobs: mpsc::Sender<Job>,
    wants: Vec<String>,
}

static HOST: RwLock<Option<Host>> = RwLock::new(None);
static STATUS: Mutex<Vec<ProxyPlugin>> = Mutex::new(Vec::new());
static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);

struct Plugin {
    file: String,
    // Fields drop in order: the context has to go before its runtime.
    context: Context,
    _runtime: Runtime,
    clock: Arc<AtomicU64>,
    wants: Vec<String>,
    timeouts: u32,
}

fn now_ms() -> u64 {
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    START.elapsed().as_millis() as u64
}

fn clean_service(service: &str) -> String {
    let s = service.trim().to_ascii_lowercase();
    match s.rsplit_once(' ') {
        Some((name, v)) if v.strip_prefix('v').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) => {
            name.trim_end().to_string()
        }
        _ => s,
    }
}

fn wants(want: &str, service: &str) -> bool {
    match want.strip_suffix('*') {
        Some(prefix) => service.starts_with(prefix),
        None => want == service,
    }
}

fn blocked_service(service: &str) -> bool {
    BLOCKED_SERVICES.iter().any(|b| service.contains(b))
}

/// Whether any key, at any depth and inside JSON kept as text, names a credential.
fn has_secret(v: &serde_json::Value, depth: usize) -> bool {
    if depth > 32 {
        return true;
    }
    match v {
        serde_json::Value::Object(m) => m.iter().any(|(k, v)| {
            let k = k.to_ascii_lowercase().replace(['_', '-'], "");
            SECRET_KEYS.iter().any(|s| k.contains(s)) || has_secret(v, depth + 1)
        }),
        serde_json::Value::Array(a) => a.iter().any(|v| has_secret(v, depth + 1)),
        serde_json::Value::String(s) if s.trim_start().starts_with(['{', '[']) => {
            serde_json::from_str(s).is_ok_and(|v| has_secret(&v, depth + 1))
        }
        _ => false,
    }
}

fn collect_urls(v: &serde_json::Value, out: &mut std::collections::HashSet<String>) {
    match v {
        serde_json::Value::Object(m) => m.values().for_each(|v| collect_urls(v, out)),
        serde_json::Value::Array(a) => a.iter().for_each(|v| collect_urls(v, out)),
        serde_json::Value::String(s) if s.contains("://") => {
            out.insert(s.clone());
        }
        _ => {}
    }
}

/// The startup config decides which servers the game signs in to, so a plugin
/// may not bring in an address that was not there.
fn adds_url(before: &serde_json::Value, after: &serde_json::Value) -> bool {
    let (mut a, mut b) = Default::default();
    collect_urls(before, &mut a);
    collect_urls(after, &mut b);
    !b.is_subset(&a)
}

impl Plugin {
    fn load(path: &Path) -> Result<Self, String> {
        let file = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let code = std::fs::read_to_string(path).map_err(|e| format!("Could not read it: {e}"))?;
        let runtime = Runtime::new().map_err(|e| e.to_string())?;
        runtime.set_memory_limit(MEMORY_LIMIT);
        runtime.set_max_stack_size(STACK_LIMIT);
        let clock = Arc::new(AtomicU64::new(now_ms() + LOAD_LIMIT_MS));
        let end = clock.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || now_ms() > end.load(Ordering::Relaxed))));
        let context = Context::full(&runtime).map_err(|e| e.to_string())?;
        let name = file.clone();
        let wants = context.with(|ctx| -> Result<Vec<String>, String> {
            let globals: Object = ctx.globals();
            let log = Function::new(ctx.clone(), move |msg: String| {
                let msg: String = msg.chars().take(500).collect();
                crate::applog::event(&format!("plugin {name}: {msg}"));
            })
            .map_err(|e| e.to_string())?;
            globals.set("__log", log).map_err(|e| e.to_string())?;
            ctx.eval::<(), _>(PRELUDE).catch(&ctx).map_err(|e| e.to_string())?;
            ctx.eval::<(), _>(code).catch(&ctx).map_err(|e| e.to_string())?;
            let list: Function = globals.get("__wants").map_err(|e| e.to_string())?;
            list.call::<_, Vec<String>>(()).catch(&ctx).map_err(|e| e.to_string())
        })?;
        if let Some(bad) = wants.iter().find(|w| blocked_service(w)) {
            return Err(format!("\"{bad}\" is a sign-in message, which plugins cannot read"));
        }
        Ok(Self { file, context, _runtime: runtime, clock, wants, timeouts: 0 })
    }

    fn run(&mut self, service: &str, body: &str) -> Result<Option<String>, String> {
        let start = now_ms();
        self.clock.store(start + CALL_LIMIT_MS, Ordering::Relaxed);
        let out = self.context.with(|ctx| {
            let run: Function = ctx.globals().get("__run").map_err(|e| e.to_string())?;
            run.call::<_, Option<String>>((service, body)).catch(&ctx).map_err(|e| e.to_string())
        });
        if out.is_err() && now_ms() > start + CALL_LIMIT_MS {
            self.timeouts += 1;
            return Err(format!("took longer than {CALL_LIMIT_MS} ms"));
        }
        out
    }
}

/// Pass a body through every plugin that asked for it. `None` when unchanged.
fn run_plugins(plugins: &mut [Plugin], service: &str, body: &str) -> Option<String> {
    let mut current: Option<String> = None;
    for p in plugins.iter_mut().filter(|p| p.timeouts < TIMEOUTS_MAX && p.wants.iter().any(|w| wants(w, service))) {
        let input = current.as_deref().unwrap_or(body);
        match p.run(service, input) {
            Ok(Some(next)) => {
                let parsed = serde_json::from_str::<serde_json::Value>(&next);
                let refused = match (&parsed, service == CONFIG) {
                    (Err(_), _) => Some("the result is not valid JSON"),
                    (Ok(after), true) => serde_json::from_str(input)
                        .map_or(true, |before| adds_url(&before, after))
                        .then_some("plugins cannot add web addresses to the startup config"),
                    _ => None,
                };
                if let Some(why) = refused {
                    crate::applog::event(&format!("plugin {}: change to {service} not used, {why}", p.file));
                    continue;
                }
                crate::applog::event(&format!("plugin {}: changed {service}", p.file));
                current = Some(next);
            }
            Ok(None) => {}
            Err(e) => {
                crate::applog::event(&format!("plugin {}: {service} failed, {e}", p.file));
                if p.timeouts >= TIMEOUTS_MAX {
                    crate::applog::event(&format!("plugin {}: turned off until reload, too slow", p.file));
                }
            }
        }
    }
    current
}

/// Load every plugin in `folder`, replacing the ones already running.
pub fn load(folder: &Path) -> Vec<ProxyPlugin> {
    if let Ok(mut f) = FOLDER.lock() {
        *f = Some(folder.to_path_buf());
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("js"))).collect())
        .unwrap_or_default();
    files.sort();
    let (mut status, mut host) = (Vec::new(), None);
    if !files.is_empty() {
        let (jobs, queue) = mpsc::channel::<Job>();
        let (ready, loaded) = mpsc::channel();
        // A script engine stays on the thread that made it.
        let started = std::thread::Builder::new().name("proxy-plugins".into()).stack_size(4 * 1024 * 1024).spawn(move || {
            let (mut plugins, mut status) = (Vec::new(), Vec::new());
            for path in files {
                let file = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                match Plugin::load(&path) {
                    Ok(p) => {
                        crate::applog::event(&format!("plugin {file}: loaded, listens to {}", p.wants.join(", ")));
                        status.push(ProxyPlugin { file, services: p.wants.clone(), error: None });
                        plugins.push(p);
                    }
                    Err(e) => {
                        crate::applog::event(&format!("plugin {file}: not loaded, {e}"));
                        status.push(ProxyPlugin { file, services: Vec::new(), error: Some(e) });
                    }
                }
            }
            let _ = ready.send(status);
            for job in queue {
                if !job.reply.is_closed() {
                    let _ = job.reply.send(run_plugins(&mut plugins, &job.service, &job.body));
                }
            }
        });
        if started.is_ok() {
            status = loaded.recv().unwrap_or_default();
            let wants: Vec<String> = status.iter().flat_map(|p| p.services.clone()).collect();
            if !wants.is_empty() {
                host = Some(Host { jobs, wants });
            }
        }
    }
    if let Ok(mut h) = HOST.write() {
        *h = host;
    }
    if let Ok(mut s) = STATUS.lock() {
        *s = status.clone();
    }
    status
}

/// Let plugins change a reply on its way to the game. `None` leaves it alone.
pub async fn apply(service: &str, body: &[u8]) -> Option<Vec<u8>> {
    let service = clean_service(service);
    let jobs = {
        let host = HOST.read().ok()?;
        let host = host.as_ref()?;
        if service.is_empty() || blocked_service(&service) || !host.wants.iter().any(|w| wants(w, &service)) {
            return None;
        }
        host.jobs.clone()
    };
    if body.len() > BODY_MAX {
        return None;
    }
    let text = std::str::from_utf8(body).ok()?;
    let parsed: serde_json::Value = serde_json::from_str(text).ok()?;
    // The startup config lists feature switches with names like these, not credentials.
    if service != CONFIG && has_secret(&parsed, 0) {
        crate::applog::event(&format!("plugins: {service} holds credentials, not passed on"));
        return None;
    }
    let (reply, answer) = tokio::sync::oneshot::channel();
    jobs.send(Job { service, body: text.to_string(), reply }).ok()?;
    tokio::time::timeout(REPLY_WAIT, answer).await.ok()?.ok()?.map(String::into_bytes)
}

#[tauri::command]
pub fn proxy_plugins_list() -> Vec<ProxyPlugin> {
    STATUS.lock().map(|s| s.clone()).unwrap_or_default()
}

#[tauri::command]
pub async fn proxy_plugins_reload() -> Result<Vec<ProxyPlugin>, String> {
    let folder = FOLDER.lock().ok().and_then(|f| f.clone()).ok_or("The plugins folder is not set up yet")?;
    std::fs::create_dir_all(&folder).map_err(|e| format!("Could not create {}: {e}", folder.display()))?;
    Ok(load(&folder))
}

#[cfg(test)]
#[path = "../local_tests/proxy_plugins/tests.rs"]
mod tests;
