/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Everything on Linux that needs root, behind one small, constrained helper.
//!
//! Rocket League is redirected to the local proxy through `/etc/hosts`, the
//! proxy needs ports 80/443, and the game must trust the proxy's certificate.
//! All three need root, and all three must be undone when the app closes (or
//! dies), or the game cannot go online without VelocityRL.
//!
//! Instead of running shell snippets built from files in `/tmp` as root, the
//! app starts *itself* once as root (`pkexec velocity-rl --root-helper <pid>`)
//! and talks to it over a pipe. The helper
//!
//!  * only ever accepts three kinds of request (see [`serve`]),
//!  * only maps the fixed list of host names the app uses to 127.0.0.1,
//!  * installs only the certificate compiled into the binary,
//!  * touches no file that a normal user can write to, and
//!  * undoes its changes when the app exits, crashes or is killed.
//!
//! One authorisation prompt covers the whole session.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::Duration;

pub const HELPER_FLAG: &str = "--root-helper";
pub const HOSTS_PATH: &str = "/etc/hosts";
pub const SYSCTL_DROPIN: &str = "/etc/sysctl.d/50-velocityrl.conf";
const PORT_SYSCTL_FILE: &str = "/proc/sys/net/ipv4/ip_unprivileged_port_start";
/// The proxy listens on 443 (HTTPS) and 80 (certificate revocation list), so
/// ports from 80 up must be bindable without root.
pub const PORT_START: u32 = 80;
const CA_FILE_NAME: &str = "velocityrl_ca.crt";
/// Marks the lines this app adds to /etc/hosts.
const HOSTS_TAG: &str = "# VelocityRL";

/// Take the CA back out of the system's trust store when the app closes. The
/// certificate is only needed while the proxy is running; leaving a root
/// certificate behind for good would be a standing risk.
const REMOVE_CA_ON_EXIT: bool = true;

// ---------------------------------------------------------------------------
// /etc/hosts text handling (pure)
// ---------------------------------------------------------------------------

fn is_managed_host(h: &str) -> bool {
    crate::psynet::HOSTS_MANAGED_MARKERS.iter().any(|m| m.eq_ignore_ascii_case(h))
}

/// What to do with one hosts line when removing this app's entries.
/// `None` drops the line; `Some` keeps it (edited if it mixed in other names).
pub fn strip_managed_line(line: &str) -> Option<String> {
    let (body, comment) = match line.find('#') {
        Some(i) => (&line[..i], &line[i..]),
        None => (line, ""),
    };
    let mut toks = body.split_whitespace();
    let Some(ip) = toks.next() else { return Some(line.to_string()) };
    let hosts: Vec<&str> = toks.collect();
    if !hosts.iter().any(|h| is_managed_host(h)) {
        return Some(line.to_string());
    }
    let ours = comment.trim_start_matches('#').trim() == "VelocityRL";
    // Only loopback mappings (what this app writes) are ever removed; a
    // user's own entry for the same name elsewhere is left alone.
    if ip != "127.0.0.1" && !ours {
        return Some(line.to_string());
    }
    let kept: Vec<&str> = hosts.into_iter().filter(|h| !is_managed_host(h)).collect();
    if kept.is_empty() {
        None
    } else if comment.is_empty() {
        Some(format!("{ip} {}", kept.join(" ")))
    } else {
        Some(format!("{ip} {} {comment}", kept.join(" ")))
    }
}

/// The hosts file with this app's entries removed and `hosts` mapped to loopback.
/// Every other line is kept exactly as it was.
pub fn render_hosts(current: &str, hosts: &[String]) -> String {
    let mut out = String::with_capacity(current.len() + hosts.len() * 48);
    for line in current.lines() {
        if let Some(l) = strip_managed_line(line) {
            out.push_str(&l);
            out.push('\n');
        }
    }
    for h in hosts {
        out.push_str(&format!("127.0.0.1 {h} {HOSTS_TAG}\n"));
    }
    out
}

/// Only names the app really uses may be pointed at loopback.
pub fn validate_hosts(names: &[&str]) -> Result<Vec<String>, String> {
    if names.len() > 8 {
        return Err("too many host names".into());
    }
    let mut out: Vec<String> = Vec::new();
    for n in names {
        if !is_managed_host(n) {
            return Err(format!("host name not allowed: {n}"));
        }
        let lower = n.to_ascii_lowercase();
        if !out.contains(&lower) {
            out.push(lower);
        }
    }
    Ok(out)
}

/// Rewrite the file in place. A rename would give the file a new SELinux
/// label (breaking services that read it) and fails on bind-mounted hosts
/// files, so the existing file is overwritten instead.
fn write_in_place(path: &Path, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o644).open(path)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()
}

fn apply_hosts_file(path: &Path, hosts: &[String]) -> Result<(), String> {
    let current = match std::fs::read(path) {
        Ok(b) => crate::psynet::decode_hosts_bytes(&b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let new_text = render_hosts(&current, hosts);
    if new_text == current {
        return Ok(());
    }
    write_in_place(path, &new_text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

// ---------------------------------------------------------------------------
// Certificate trust store
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Updater {
    UpdateCaTrust,
    UpdateCaCertificates,
}

/// (anchor directory, command that rebuilds the trust store from it)
const ANCHORS: [(&str, Updater); 4] = [
    ("/etc/ca-certificates/trust-source/anchors", Updater::UpdateCaTrust), // Arch, SteamOS
    ("/etc/pki/ca-trust/source/anchors", Updater::UpdateCaTrust),          // Fedora, Bazzite, RHEL
    ("/usr/local/share/ca-certificates", Updater::UpdateCaCertificates),   // Debian, Ubuntu
    ("/etc/pki/trust/anchors", Updater::UpdateCaCertificates),             // openSUSE
];

/// Combined certificate bundles the trust store is rebuilt into.
const BUNDLES: [&str; 5] = [
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/etc/ca-certificates/extracted/tls-ca-bundle.pem",
    "/etc/ssl/ca-bundle.pem",
];

fn updater_command(u: Updater) -> &'static str {
    match u {
        Updater::UpdateCaTrust => "update-ca-trust",
        Updater::UpdateCaCertificates => "update-ca-certificates",
    }
}

fn command_exists(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| {
            std::env::split_paths(&paths)
                .chain(["/usr/sbin", "/sbin", "/usr/bin", "/bin"].iter().map(PathBuf::from))
                .any(|d| d.join(name).is_file())
        })
        .unwrap_or(false)
}

/// The base64 of a PEM certificate with all whitespace removed.
pub fn pem_body(pem: &[u8]) -> String {
    let text = String::from_utf8_lossy(pem);
    let mut body = String::new();
    let mut inside = false;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with("-----BEGIN") {
            inside = true;
        } else if l.starts_with("-----END") {
            break;
        } else if inside {
            body.extend(l.chars().filter(|c| !c.is_whitespace()));
        }
    }
    body
}

/// True when `bundle` (any PEM bundle) holds the certificate with this body.
pub fn bundle_contains(bundle: &str, body: &str) -> bool {
    !body.is_empty() && bundle.chars().filter(|c| !c.is_whitespace()).collect::<String>().contains(body)
}

/// Is exactly this certificate trusted system-wide? (Checked by content, not by
/// file name, so a stale certificate left by an older version does not count.)
pub fn ca_trusted(ca_pem: &[u8]) -> bool {
    let body = pem_body(ca_pem);
    if body.is_empty() {
        return false;
    }
    BUNDLES
        .iter()
        .filter_map(|b| std::fs::read_to_string(b).ok())
        .any(|text| bundle_contains(&text, &body))
}

fn run_quiet(cmd: &str, args: &[&str]) -> bool {
    Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Install the certificate into the system trust store (needs root).
pub fn install_ca_system(ca_pem: &[u8]) -> Result<(), String> {
    if ca_trusted(ca_pem) {
        return Ok(());
    }
    let mut done = false;
    for (dir, updater) in ANCHORS {
        if !Path::new(dir).is_dir() || !command_exists(updater_command(updater)) {
            continue;
        }
        let target = Path::new(dir).join(CA_FILE_NAME);
        std::fs::write(&target, ca_pem).map_err(|e| format!("cannot write {}: {e}", target.display()))?;
        if !run_quiet(updater_command(updater), &[]) {
            let _ = std::fs::remove_file(&target);
            return Err(format!("{} failed", updater_command(updater)));
        }
        done = true;
        break;
    }
    if !done {
        // p11-kit based systems without a known anchor directory.
        let tmp = private_temp_file("ca", ca_pem)?;
        let ok = run_quiet("trust", &["anchor", "--store", &tmp.to_string_lossy()]);
        let _ = std::fs::remove_file(&tmp);
        if !ok {
            return Err("this system has no supported certificate store (tried update-ca-trust, update-ca-certificates, trust)".into());
        }
    }
    if ca_trusted(ca_pem) {
        Ok(())
    } else {
        Err("the certificate was installed but is not in the system trust bundle".into())
    }
}

/// Take the certificate out of the system trust store again (needs root).
pub fn remove_ca_system(ca_pem: &[u8]) -> Result<(), String> {
    for (dir, updater) in ANCHORS {
        let target = Path::new(dir).join(CA_FILE_NAME);
        if target.is_file() {
            std::fs::remove_file(&target).map_err(|e| format!("cannot remove {}: {e}", target.display()))?;
            if command_exists(updater_command(updater)) {
                run_quiet(updater_command(updater), &[]);
            }
        }
    }
    if ca_trusted(ca_pem) && command_exists("trust") {
        if let Ok(tmp) = private_temp_file("ca-remove", ca_pem) {
            run_quiet("trust", &["anchor", "--remove", &tmp.to_string_lossy()]);
            let _ = std::fs::remove_file(&tmp);
        }
    }
    if ca_trusted(ca_pem) {
        Err("the certificate is still in the system trust bundle".into())
    } else {
        Ok(())
    }
}

/// A new file nobody else can have created first (root only, `/run` is not
/// writable by users). Never use a predictable name in a shared directory.
fn private_temp_file(tag: &str, data: &[u8]) -> Result<PathBuf, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let base = if Path::new("/run").is_dir() { PathBuf::from("/run") } else { std::env::temp_dir() };
    let path = base.join(format!("velocityrl-{tag}-{}.crt", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    f.write_all(data).map_err(|e| e.to_string())?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// Unprivileged ports
// ---------------------------------------------------------------------------

fn read_port_start() -> Option<u32> {
    std::fs::read_to_string(PORT_SYSCTL_FILE).ok()?.trim().parse().ok()
}

/// Lower the lowest port a normal user may bind to `PORT_START`, for now only.
/// Returns the previous value when it was changed.
pub fn lower_port_start() -> Result<Option<u32>, String> {
    let Some(cur) = read_port_start() else { return Ok(None) };
    if cur <= PORT_START {
        return Ok(None);
    }
    if std::fs::write(PORT_SYSCTL_FILE, PORT_START.to_string()).is_err()
        && !run_quiet("sysctl", &["-w", &format!("net.ipv4.ip_unprivileged_port_start={PORT_START}")])
    {
        return Err("cannot change net.ipv4.ip_unprivileged_port_start".into());
    }
    Ok(Some(cur))
}

/// Undo [`lower_port_start`], but only if nobody changed the value since.
pub fn restore_port_start(previous: u32) {
    if read_port_start() == Some(PORT_START) {
        let _ = std::fs::write(PORT_SYSCTL_FILE, previous.to_string());
    }
}

/// Can this process listen on a loopback port? (`false` only for a permission
/// problem; a port that is merely busy is somebody else's business.)
pub fn can_bind_loopback(port: u16) -> bool {
    !matches!(
        std::net::TcpListener::bind(("127.0.0.1", port)),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied
    )
}

// ---------------------------------------------------------------------------
// The root side: request loop
// ---------------------------------------------------------------------------

/// What the helper can do. A trait so the loop can be tested without root.
pub trait RootOps {
    fn apply_hosts(&mut self, hosts: &[String]) -> Result<(), String>;
    fn install_ca(&mut self) -> Result<(), String>;
    fn lower_ports(&mut self) -> Result<(), String>;
    /// Undo everything this session changed.
    fn cleanup(&mut self);
    fn parent_alive(&self) -> bool;
}

/// Requests, one per line:
///
/// * `HOSTS [name ...]` — map exactly these names to 127.0.0.1 (none: remove all)
/// * `CA`               — trust the bundled certificate
/// * `PORTS`            — let normal users listen on ports 80 and up
/// * `QUIT`             — undo everything and exit
///
/// Every request is answered with `OK` or `ERR <reason>`.
pub fn handle_request(ops: &mut dyn RootOps, line: &str) -> (String, bool) {
    let mut parts = line.split_whitespace();
    let reply = |r: Result<(), String>| match r {
        Ok(()) => "OK".to_string(),
        Err(e) => format!("ERR {}", e.replace('\n', " ")),
    };
    match parts.next() {
        Some("HOSTS") => {
            let names: Vec<&str> = parts.collect();
            match validate_hosts(&names) {
                Ok(valid) => (reply(ops.apply_hosts(&valid)), false),
                Err(e) => (format!("ERR {e}"), false),
            }
        }
        Some("CA") => (reply(ops.install_ca()), false),
        Some("PORTS") => (reply(ops.lower_ports()), false),
        Some("QUIT") => ("OK".to_string(), true),
        _ => ("ERR unknown request".to_string(), false),
    }
}

/// Serve requests until `QUIT`, end of input, the app dying, or `stop`; then undo.
pub fn serve<R, W>(ops: &mut dyn RootOps, input: R, out: &mut W, stop: &AtomicBool)
where
    R: BufRead + Send + 'static,
    W: Write,
{
    let (tx, rx) = mpsc::channel::<Option<String>>();
    std::thread::spawn(move || {
        for line in input.lines() {
            match line {
                Ok(l) => {
                    if tx.send(Some(l)).is_err() {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = tx.send(None);
    });
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(Some(line)) => {
                let (reply, quit) = handle_request(ops, &line);
                let _ = writeln!(out, "{reply}");
                let _ = out.flush();
                if quit {
                    break;
                }
            }
            Ok(None) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {
                if !ops.parent_alive() {
                    break;
                }
            }
        }
    }
    ops.cleanup();
}

/// The real thing: changes the system.
struct SystemOps {
    hosts_path: PathBuf,
    ca_pem: &'static [u8],
    parent: (u32, Option<u64>),
    hosts_touched: bool,
    ca_added_by_us: bool,
    previous_port_start: Option<u32>,
}

impl RootOps for SystemOps {
    fn apply_hosts(&mut self, hosts: &[String]) -> Result<(), String> {
        apply_hosts_file(&self.hosts_path, hosts)?;
        self.hosts_touched = true;
        let _ = crate::winprobe::flush_dns_cache();
        Ok(())
    }

    fn install_ca(&mut self) -> Result<(), String> {
        let was_trusted = ca_trusted(self.ca_pem);
        install_ca_system(self.ca_pem)?;
        if !was_trusted {
            self.ca_added_by_us = true;
        }
        Ok(())
    }

    fn lower_ports(&mut self) -> Result<(), String> {
        if let Some(prev) = lower_port_start()? {
            self.previous_port_start.get_or_insert(prev);
        }
        Ok(())
    }

    fn cleanup(&mut self) {
        if self.hosts_touched {
            let _ = apply_hosts_file(&self.hosts_path, &[]);
            let _ = crate::winprobe::flush_dns_cache();
        }
        if let Some(prev) = self.previous_port_start.take() {
            restore_port_start(prev);
        }
        if REMOVE_CA_ON_EXIT && self.ca_added_by_us {
            let _ = remove_ca_system(self.ca_pem);
        }
    }

    fn parent_alive(&self) -> bool {
        crate::linux_env::process_alive(self.parent.0, self.parent.1)
    }
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_sig: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

/// Entry point of `velocity-rl --root-helper <app pid>`. Returns the exit code.
pub fn helper_main(args: &[String]) -> i32 {
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("ERR the helper must run as root");
        return 2;
    }
    let Some(pid) = args
        .iter()
        .position(|a| a == HELPER_FLAG)
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&p| p > 1)
    else {
        eprintln!("ERR usage: velocity-rl {HELPER_FLAG} <app pid>");
        return 2;
    };
    let start = crate::linux_env::process_start_ticks(pid);
    if start.is_none() {
        eprintln!("ERR app process {pid} is not running");
        return 2;
    }
    unsafe {
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::signal(sig, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t);
        }
    }
    let mut ops = SystemOps {
        hosts_path: PathBuf::from(HOSTS_PATH),
        ca_pem: crate::proxy::ca_cert_bytes(),
        parent: (pid, start),
        hosts_touched: false,
        ca_added_by_us: false,
        previous_port_start: None,
    };
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let _ = writeln!(out, "READY");
    let _ = out.flush();
    serve(&mut ops, BufReader::new(std::io::stdin()), &mut out, &STOP);
    0
}

// ---------------------------------------------------------------------------
// The app side: starting the helper and talking to it
// ---------------------------------------------------------------------------

struct Helper {
    child: Child,
    stdin: ChildStdin,
    replies: Receiver<String>,
}

static HELPER: Mutex<Option<Helper>> = Mutex::new(None);
/// Set when the app is closing: no new helper is started, and one that is still
/// waiting for the password is shut down the moment it appears.
static CLOSING: AtomicBool = AtomicBool::new(false);

/// The program to run as root. An AppImage's own mount is invisible to root,
/// so its file is run instead.
fn helper_program() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("APPIMAGE").map(PathBuf::from) {
        if p.is_file() {
            return Ok(p);
        }
    }
    std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .chain(["/usr/bin", "/bin"].iter().map(PathBuf::from))
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    })
}

/// Why starting through pkexec failed, in words a user can act on.
pub fn explain_pkexec_exit(code: Option<i32>) -> String {
    match code {
        Some(126) => "Authorization was cancelled. VelocityRL needs it once per session to point Rocket League at its local proxy.".into(),
        Some(127) => "Authorization failed (wrong password, or this account is not allowed to administer the system).".into(),
        Some(c) => format!("The privileged helper exited with code {c}."),
        None => "The privileged helper was stopped.".into(),
    }
}

fn spawn_helper() -> Result<Helper, String> {
    let exe = helper_program()?;
    let me = std::process::id().to_string();
    let mut cmd = if crate::winprobe::is_elevated() {
        Command::new(&exe)
    } else {
        let pkexec = find_in_path("pkexec").ok_or_else(|| {
            "pkexec (polkit) was not found. Install polkit, or run once: sudo velocity-rl".to_string()
        })?;
        let mut c = Command::new(pkexec);
        c.arg(&exe);
        c
    };
    cmd.arg(HELPER_FLAG).arg(&me).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    let mut child = cmd.spawn().map_err(|e| format!("cannot start the privileged helper: {e}"))?;
    let stdin = child.stdin.take().ok_or("helper has no stdin")?;
    let stdout = child.stdout.take().ok_or("helper has no stdout")?;
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    // The password prompt is on screen for as long as the user takes.
    match rx.recv_timeout(Duration::from_secs(300)) {
        Ok(l) if l.trim() == "READY" => Ok(Helper { child, stdin, replies: rx }),
        Ok(other) => {
            let _ = child.kill();
            Err(format!("unexpected answer from the privileged helper: {other}"))
        }
        Err(_) => {
            let code = child.wait().ok().and_then(|s| s.code());
            Err(explain_pkexec_exit(code))
        }
    }
}

fn ask(h: &mut Helper, request: &str, wait: Duration) -> Result<(), String> {
    writeln!(h.stdin, "{request}").and_then(|_| h.stdin.flush()).map_err(|_| "the privileged helper has exited".to_string())?;
    match h.replies.recv_timeout(wait) {
        Ok(r) if r.trim() == "OK" => Ok(()),
        Ok(r) => Err(r.trim().strip_prefix("ERR ").unwrap_or(r.trim()).to_string()),
        Err(_) => Err("the privileged helper did not answer".to_string()),
    }
}

/// Start the helper if it is not running, then send one request.
fn request(line: &str, wait: Duration) -> Result<(), String> {
    if CLOSING.load(Ordering::SeqCst) {
        return Err("VelocityRL is closing".into());
    }
    let mut guard = HELPER.lock().map_err(|_| "helper lock poisoned".to_string())?;
    if let Some(h) = guard.as_mut() {
        if matches!(h.child.try_wait(), Ok(Some(_))) {
            *guard = None;
        }
    }
    if guard.is_none() {
        crate::applog::event("linux: starting the privileged helper (one authorization prompt)");
        let helper = spawn_helper()?;
        if CLOSING.load(Ordering::SeqCst) {
            // The app was closed while the password prompt was open.
            quit_helper(helper);
            return Err("VelocityRL is closing".into());
        }
        *guard = Some(helper);
    }
    let result = ask(guard.as_mut().expect("just set"), line, wait);
    if matches!(&result, Err(e) if e.contains("has exited")) {
        *guard = None;
    }
    result
}

/// Remove this app's /etc/hosts entries directly (when this process is root itself).
pub fn revert_hosts_as_root() -> Result<(), String> {
    apply_hosts_file(Path::new(HOSTS_PATH), &[])?;
    let _ = crate::winprobe::flush_dns_cache();
    Ok(())
}

/// Is a helper up and answering? Never waits: while one is still being
/// started (password prompt open) the answer is simply no.
pub fn helper_running() -> bool {
    match HELPER.try_lock() {
        Ok(mut g) => g.as_mut().map(|h| matches!(h.child.try_wait(), Ok(None))).unwrap_or(false),
        Err(_) => false,
    }
}

/// Make normal users able to listen on 80 and 443 (for this session).
pub fn request_ports() -> Result<(), String> {
    request("PORTS", Duration::from_secs(30))
}

/// Trust the bundled certificate system-wide (for this session).
pub fn request_ca() -> Result<(), String> {
    request("CA", Duration::from_secs(90))
}

/// Point exactly these names at loopback; an empty list removes the entries.
pub fn request_hosts(hosts: &[&str]) -> Result<(), String> {
    request(&format!("HOSTS {}", hosts.join(" ")), Duration::from_secs(30))
}

fn quit_helper(mut h: Helper) {
    let _ = writeln!(h.stdin, "QUIT");
    let _ = h.stdin.flush();
    drop(h.stdin);
    std::thread::spawn(move || {
        let _ = h.child.wait();
    });
}

/// Ask the helper to undo everything and exit (at app exit). Not waited for:
/// removing a certificate can take seconds, and the app is closing. Never
/// blocks, even if a helper is still waiting for the password.
pub fn shutdown_helper() {
    CLOSING.store(true, Ordering::SeqCst);
    if let Ok(mut guard) = HELPER.try_lock() {
        if let Some(h) = guard.take() {
            quit_helper(h);
        }
    }
}

// ---------------------------------------------------------------------------
// One-shot command line modes
// ---------------------------------------------------------------------------

/// `velocity-rl --setup` (as root): make the system ready once and keep it so,
/// without the per-session prompts for ports and certificate.
pub fn cli_setup() -> i32 {
    let mut failed = false;
    println!("[*] Letting normal users listen on ports 80 and 443...");
    match persist_port_start() {
        Ok(()) => println!("    [ok] {SYSCTL_DROPIN}"),
        Err(e) => {
            failed = true;
            println!("    [!!] {e}");
        }
    }
    println!("[*] Trusting the VelocityRL certificate...");
    match install_ca_system(crate::proxy::ca_cert_bytes()) {
        Ok(()) => println!("    [ok] installed"),
        Err(e) => {
            failed = true;
            println!("    [!!] {e}");
        }
    }
    println!("[i] /etc/hosts is not changed here: VelocityRL adds its entries while it runs and removes them when it closes.");
    if failed { 1 } else { 0 }
}

fn persist_port_start() -> Result<(), String> {
    if let Some(cur) = read_port_start() {
        if cur > PORT_START {
            lower_port_start()?;
        }
    }
    let dir = Path::new(SYSCTL_DROPIN).parent().expect("has parent");
    if dir.is_dir() {
        std::fs::write(SYSCTL_DROPIN, format!("{} = {PORT_START}\n", "net.ipv4.ip_unprivileged_port_start"))
            .map_err(|e| format!("cannot write {SYSCTL_DROPIN}: {e}"))?;
    }
    Ok(())
}

/// `velocity-rl --recover` (as root): undo every change this app can have made.
pub fn cli_recover() -> i32 {
    let mut failed = false;
    println!("[*] Removing VelocityRL entries from {HOSTS_PATH}...");
    match apply_hosts_file(Path::new(HOSTS_PATH), &[]) {
        Ok(()) => println!("    [ok]"),
        Err(e) => {
            failed = true;
            println!("    [!!] {e}");
        }
    }
    let _ = crate::winprobe::flush_dns_cache();

    println!("[*] Switching off proxy settings in Wine/Proton prefixes...");
    crate::psynet::set_system_proxy_enabled(false);
    println!("    [ok]");

    println!("[*] Removing the VelocityRL certificate from the system trust store...");
    match remove_ca_system(crate::proxy::ca_cert_bytes()) {
        Ok(()) => println!("    [ok]"),
        Err(e) => {
            failed = true;
            println!("    [!!] {e}");
        }
    }

    println!("[*] Removing the port 80/443 setting...");
    if Path::new(SYSCTL_DROPIN).is_file() {
        match std::fs::remove_file(SYSCTL_DROPIN) {
            Ok(()) => println!("    [ok] removed {SYSCTL_DROPIN} (takes full effect after a reboot)"),
            Err(e) => {
                failed = true;
                println!("    [!!] {e}");
            }
        }
    } else {
        println!("    [ok] nothing to remove");
    }

    println!("[i] Your VelocityRL settings in ~/.config/VelocityRL were not touched.");
    if failed {
        println!("[!!] Some steps failed; see above.");
        1
    } else {
        println!("[ok] Done. Rocket League runs independently again.");
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex as StdMutex};

    #[test]
    fn strips_only_loopback_lines_for_managed_names() {
        assert_eq!(strip_managed_line("127.0.0.1 config.psynet.gg"), None);
        assert_eq!(strip_managed_line("127.0.0.1 config.psynet.gg # VelocityRL"), None);
        assert_eq!(strip_managed_line("127.0.0.1 API.EPICGAMES.DEV"), None);
        // someone else's mapping to a real address stays
        assert_eq!(
            strip_managed_line("93.184.216.34 config.psynet.gg"),
            Some("93.184.216.34 config.psynet.gg".into())
        );
        // our own tag removes it whatever the address
        assert_eq!(strip_managed_line("0.0.0.0 config.psynet.gg # VelocityRL"), None);
        // unrelated and comment lines are untouched
        for l in ["127.0.0.1 localhost", "::1 localhost ip6-localhost", "# config.psynet.gg", "", "   "] {
            assert_eq!(strip_managed_line(l), Some(l.to_string()));
        }
    }

    #[test]
    fn a_shared_line_keeps_the_other_names() {
        assert_eq!(
            strip_managed_line("127.0.0.1 localhost config.psynet.gg myhost"),
            Some("127.0.0.1 localhost myhost".into())
        );
    }

    #[test]
    fn render_keeps_every_other_line_and_is_repeatable() {
        let original = "127.0.0.1 localhost\n::1 localhost ip6-localhost\n# my note\n10.0.0.5 nas\n";
        let hosts = vec!["config.psynet.gg".to_string(), "api.epicgames.dev".to_string()];
        let once = render_hosts(original, &hosts);
        assert!(once.starts_with(original));
        assert!(once.contains("127.0.0.1 config.psynet.gg # VelocityRL\n"));
        assert!(once.contains("127.0.0.1 api.epicgames.dev # VelocityRL\n"));
        // applying again changes nothing
        assert_eq!(render_hosts(&once, &hosts), once);
        // removing gives the original back, byte for byte
        assert_eq!(render_hosts(&once, &[]), original);
    }

    #[test]
    fn render_handles_missing_final_newline_and_old_entries() {
        let stale = "127.0.0.1 localhost\n127.0.0.1 ws.rlpp.psynet.gg\n127.0.0.1 connect.epicgames.dev";
        assert_eq!(render_hosts(stale, &[]), "127.0.0.1 localhost\n");
    }

    #[test]
    fn only_known_host_names_are_accepted() {
        assert_eq!(
            validate_hosts(&["config.psynet.gg", "CONFIG.psynet.gg", "api.epicgames.dev"]).unwrap(),
            vec!["config.psynet.gg".to_string(), "api.epicgames.dev".to_string()]
        );
        assert!(validate_hosts(&["example.com"]).is_err());
        assert!(validate_hosts(&["config.psynet.gg.evil.com"]).is_err());
        assert!(validate_hosts(&["config.psynet.gg\n10.0.0.1"]).is_err());
        assert!(validate_hosts(&["config.psynet.gg"; 9]).is_err());
        assert_eq!(validate_hosts(&[]).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn pem_matching_ignores_line_wrapping() {
        let pem = b"-----BEGIN CERTIFICATE-----\nAAAA\nBBBB\n-----END CERTIFICATE-----\n";
        assert_eq!(pem_body(pem), "AAAABBBB");
        let bundle = "-----BEGIN CERTIFICATE-----\nXXXX\n-----END CERTIFICATE-----\n# VelocityRL\n-----BEGIN CERTIFICATE-----\nAAAABB\nBB\n-----END CERTIFICATE-----\n";
        assert!(bundle_contains(bundle, "AAAABBBB"));
        assert!(!bundle_contains(bundle, "AAAACCCC"));
        assert!(!bundle_contains(bundle, ""));
    }

    #[test]
    fn the_bundled_certificate_has_a_body() {
        assert!(pem_body(crate::proxy::ca_cert_bytes()).len() > 200);
    }

    #[test]
    fn hosts_file_round_trip_on_disk() {
        let dir = std::env::temp_dir().join(format!("vrl-hosts-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("hosts");
        let original = "127.0.0.1 localhost\n::1 localhost\n";
        std::fs::write(&f, original).unwrap();
        apply_hosts_file(&f, &["config.psynet.gg".to_string()]).unwrap();
        assert!(std::fs::read_to_string(&f).unwrap().contains("127.0.0.1 config.psynet.gg"));
        apply_hosts_file(&f, &[]).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), original);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[derive(Default)]
    struct Log {
        calls: Vec<String>,
    }
    struct Fake {
        log: Arc<StdMutex<Log>>,
        parent_ok: Arc<AtomicBool>,
        fail_ca: bool,
    }
    impl RootOps for Fake {
        fn apply_hosts(&mut self, hosts: &[String]) -> Result<(), String> {
            self.log.lock().unwrap().calls.push(format!("hosts {}", hosts.join(",")));
            Ok(())
        }
        fn install_ca(&mut self) -> Result<(), String> {
            self.log.lock().unwrap().calls.push("ca".into());
            if self.fail_ca { Err("boom\nsecond line".into()) } else { Ok(()) }
        }
        fn lower_ports(&mut self) -> Result<(), String> {
            self.log.lock().unwrap().calls.push("ports".into());
            Ok(())
        }
        fn cleanup(&mut self) {
            self.log.lock().unwrap().calls.push("cleanup".into());
        }
        fn parent_alive(&self) -> bool {
            self.parent_ok.load(Ordering::SeqCst)
        }
    }

    fn run(input: &str, fail_ca: bool) -> (Vec<String>, String) {
        let log = Arc::new(StdMutex::new(Log::default()));
        let mut ops = Fake { log: log.clone(), parent_ok: Arc::new(AtomicBool::new(true)), fail_ca };
        let mut out: Vec<u8> = Vec::new();
        serve(&mut ops, std::io::Cursor::new(input.as_bytes().to_vec()), &mut out, &AtomicBool::new(false));
        let calls = log.lock().unwrap().calls.clone();
        (calls, String::from_utf8(out).unwrap())
    }

    #[test]
    fn requests_are_answered_and_cleanup_always_runs() {
        let (calls, out) = run("PORTS\nCA\nHOSTS config.psynet.gg api.epicgames.dev\nHOSTS\nQUIT\nHOSTS never.reached\n", false);
        assert_eq!(calls, ["ports", "ca", "hosts config.psynet.gg,api.epicgames.dev", "hosts ", "cleanup"]);
        assert_eq!(out, "OK\nOK\nOK\nOK\nOK\n");
    }

    #[test]
    fn closing_the_pipe_undoes_everything() {
        // The app crashed or exited without saying QUIT.
        let (calls, _) = run("HOSTS config.psynet.gg\n", false);
        assert_eq!(calls, ["hosts config.psynet.gg", "cleanup"]);
    }

    #[test]
    fn bad_requests_do_nothing_and_errors_stay_on_one_line() {
        let (calls, out) = run("HOSTS evil.example.com\nRM -rf /\n\nHOSTS config.psynet.gg;reboot\nCA\n", true);
        assert_eq!(calls, ["ca", "cleanup"]);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], "ERR host name not allowed: evil.example.com");
        assert_eq!(lines[1], "ERR unknown request");
        assert_eq!(lines[2], "ERR unknown request");
        assert!(lines[3].starts_with("ERR host name not allowed"));
        assert_eq!(lines[4], "ERR boom second line");
    }

    #[test]
    fn the_helper_cleans_up_when_the_app_disappears() {
        let log = Arc::new(StdMutex::new(Log::default()));
        let parent_ok = Arc::new(AtomicBool::new(true));
        let mut ops = Fake { log: log.clone(), parent_ok: parent_ok.clone(), fail_ca: false };
        // A pipe that stays open and silent, like a live app that is idle.
        let (reader, writer) = std::os::unix::net::UnixStream::pair().unwrap();
        let flag = parent_ok.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            flag.store(false, Ordering::SeqCst);
        });
        let mut out: Vec<u8> = Vec::new();
        serve(&mut ops, BufReader::new(reader), &mut out, &AtomicBool::new(false));
        drop(writer);
        assert_eq!(log.lock().unwrap().calls, ["cleanup"]);
    }

    #[test]
    fn a_signal_flag_stops_the_loop_and_cleans_up() {
        let log = Arc::new(StdMutex::new(Log::default()));
        let mut ops = Fake { log: log.clone(), parent_ok: Arc::new(AtomicBool::new(true)), fail_ca: false };
        let (reader, writer) = std::os::unix::net::UnixStream::pair().unwrap();
        let mut out: Vec<u8> = Vec::new();
        let stop = AtomicBool::new(true);
        serve(&mut ops, BufReader::new(reader), &mut out, &stop);
        drop(writer);
        assert_eq!(log.lock().unwrap().calls, ["cleanup"]);
    }

    #[test]
    fn pkexec_exit_codes_are_explained() {
        assert!(explain_pkexec_exit(Some(126)).contains("cancelled"));
        assert!(explain_pkexec_exit(Some(127)).contains("failed"));
        assert!(explain_pkexec_exit(Some(3)).contains('3'));
        assert!(!explain_pkexec_exit(None).is_empty());
    }
}
