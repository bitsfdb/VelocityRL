/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Now-playing data from the system media session, plus a tiny always-on-top
//! player. Works with the Spotify desktop app, Spotify in a browser, and any
//! other app that exposes a media session.
//!
//! Windows: a long-lived PowerShell helper polls the SMTC session and prints
//! one JSON object per line; a reader thread keeps the latest value in memory.
//! Controls spawn short one-shot PowerShell calls.
//!
//! Linux: the same information comes from the MPRIS D-Bus interface that
//! Spotify, browsers and most players publish; see the `mpris` module.

use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::io::{BufRead, BufReader};
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use tauri::Manager;

/// The player window: its label and starting size.
pub const WINDOW: &str = "spotify-overlay";
pub const SIZE: (f64, f64) = (320.0, 92.0);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NowPlaying {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub pos: f64,
    #[serde(default)]
    pub dur: f64,
    #[serde(default)]
    pub app: String,
    /// Cover as base64, sent by the helper only when it changes. Kept out of
    /// the once-a-second snapshot; the page asks for it through `spotify_art`.
    #[serde(default, skip_serializing)]
    #[cfg_attr(not(windows), allow(dead_code))]
    pub art: Option<String>,
    /// Bumped whenever the cover changes.
    #[serde(default)]
    pub art_seq: u64,
}

static STATE: LazyLock<Mutex<NowPlaying>> = LazyLock::new(|| Mutex::new(NowPlaying::default()));
static ART: LazyLock<Mutex<(u64, String)>> = LazyLock::new(|| Mutex::new((0, String::new())));
#[cfg(windows)]
static HELPER: LazyLock<Mutex<Option<Child>>> = LazyLock::new(|| Mutex::new(None));

#[cfg(windows)]
const POLL_SCRIPT: &str = r#"
param([int]$ParentPid = 0)
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
$null = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties, Windows.Media.Control, ContentType = WindowsRuntime]
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq "AsTask" -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq "IAsyncOperation``1" })[0]
function Await($op, $type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(-1) | Out-Null; $t.Result }
$null = [Windows.Storage.Streams.IRandomAccessStreamWithContentType, Windows.Storage.Streams, ContentType = WindowsRuntime]
$mgr = Await ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
# Spotify first, so a video in a browser does not take the player over.
function Current($mgr) {
    $sp = @($mgr.GetSessions()) | Where-Object { $_.SourceAppUserModelId -match "spotify" } | Select-Object -First 1
    if ($sp) { return $sp }
    return $mgr.GetCurrentSession()
}
$null = [Windows.Storage.Streams.IInputStream, Windows.Storage.Streams, ContentType = WindowsRuntime]
$toNet = [System.IO.WindowsRuntimeStreamExtensions].GetMethod("AsStreamForRead", [type[]]@([Windows.Storage.Streams.IInputStream]))
$lastArt = ""
function Cover($ref) {
    if (-not $ref) { return "" }
    try {
        $stream = Await ($ref.OpenReadAsync()) ([Windows.Storage.Streams.IRandomAccessStreamWithContentType])
        # PowerShell sees the stream as a bare COM object, so bind by reflection.
        $net = $toNet.Invoke($null, @($stream))
        $mem = New-Object System.IO.MemoryStream
        $net.CopyTo($mem)
        $net.Dispose()
        if ($mem.Length -eq 0 -or $mem.Length -gt 3MB) { return "" }
        return [Convert]::ToBase64String($mem.ToArray())
    } catch { return "" }
}
# Players publish the position only now and then (Spotify: every 4-5 s), so add
# the time since that reading while the track is playing.
function Position($tl, $info) {
    $pos = $tl.Position.TotalSeconds
    if ([string]$info.PlaybackStatus -eq "Playing") {
        $age = ([DateTimeOffset]::Now - $tl.LastUpdatedTime).TotalSeconds
        if ($age -gt 0 -and $age -lt 30) { $pos += $age }
    }
    $end = $tl.EndTime.TotalSeconds
    if ($end -gt 0 -and $pos -gt $end) { return $end }
    return $pos
}
while ($true) {
    if ($ParentPid -gt 0 -and -not (Get-Process -Id $ParentPid -ErrorAction SilentlyContinue)) { break }
    try {
        $s = Current $mgr
        if (-not $s) { Write-Output '{"title":""}'; Start-Sleep -Milliseconds 1000; continue }
        $p = Await ($s.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties])
        $info = $s.GetPlaybackInfo()
        $tl = $s.GetTimelineProperties()
        $art = Cover $p.Thumbnail
        $line = [ordered]@{
            title  = [string]$p.Title
            artist = [string]$p.Artist
            album  = [string]$p.AlbumTitle
            status = [string]$info.PlaybackStatus
            pos    = [math]::Round((Position $tl $info), 1)
            dur    = [math]::Round($tl.EndTime.TotalSeconds, 1)
            app    = [string]$s.SourceAppUserModelId
        }
        if ($art -cne $lastArt) { $line.art = $art; $lastArt = $art }
        [pscustomobject]$line | ConvertTo-Json -Compress
    } catch {
        Write-Output '{"title":""}'
    }
    Start-Sleep -Milliseconds 500
}
"#;

#[cfg(windows)]
const CONTROL_SCRIPT: &str = r#"
param([string]$Action = "toggle")
$ErrorActionPreference = "Stop"
try {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $null = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
    $asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq "AsTask" -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq "IAsyncOperation``1" })[0]
    function Await($op, $type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(-1) | Out-Null; $t.Result }
    $mgr = Await ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
    $s = @($mgr.GetSessions()) | Where-Object { $_.SourceAppUserModelId -match "spotify" } | Select-Object -First 1
    if (-not $s) { $s = $mgr.GetCurrentSession() }
    if (-not $s) { exit 0 }
    switch ($Action) {
        "play"   { Await ($s.TryPlayAsync()) ([bool]) | Out-Null }
        "pause"  { Await ($s.TryPauseAsync()) ([bool]) | Out-Null }
        "toggle" { Await ($s.TryTogglePlayPauseAsync()) ([bool]) | Out-Null }
        "next"   { Await ($s.TrySkipNextAsync()) ([bool]) | Out-Null }
        "prev"   { Await ($s.TrySkipPreviousAsync()) ([bool]) | Out-Null }
    }
} catch {}
"#;

#[cfg(windows)]
fn script_dir() -> PathBuf {
    crate::psynet::config_dir().join("spotify")
}

#[cfg(windows)]
fn write_script(name: &str, body: &str) -> Result<PathBuf, String> {
    let dir = script_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let path = dir.join(name);
    // UTF-8 with BOM keeps PowerShell 5.1 happy with non-ASCII in the script.
    let mut data = vec![0xEF, 0xBB, 0xBF];
    data.extend_from_slice(body.as_bytes());
    std::fs::write(&path, data).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(windows)]
fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(windows)]
fn spawn_powershell(args: &[&str]) -> Result<Child, String> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    hide_console(&mut cmd);
    cmd.spawn().map_err(|e| format!("Could not start PowerShell: {e}"))
}

#[cfg(windows)]
/// Start the poller if it is not already running (or if it died).
pub fn ensure_helper() {
    let Ok(mut guard) = HELPER.lock() else { return };
    if let Some(child) = guard.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            return;
        }
    }
    let path = match write_script("poll.ps1", POLL_SCRIPT) {
        Ok(p) => p,
        Err(e) => {
            crate::applog::event(&format!("spotify: {e}"));
            return;
        }
    };
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&path)
        .arg("-ParentPid")
        .arg(std::process::id().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    hide_console(&mut cmd);
    let Ok(mut child) = cmd.spawn() else {
        crate::applog::event("spotify: could not start poll helper");
        return;
    };
    let stdout = child.stdout.take();
    *guard = Some(child);
    std::thread::spawn(move || {
        if let Some(out) = stdout {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let line = line.trim().trim_start_matches('\u{feff}');
                if line.is_empty() {
                    continue;
                }
                if let Ok(mut np) = serde_json::from_str::<NowPlaying>(line) {
                    if let Ok(mut art) = ART.lock() {
                        if let Some(new) = np.art.take() {
                            *art = (art.0 + 1, new);
                        }
                        np.art_seq = art.0;
                    }
                    if let Ok(mut state) = STATE.lock() {
                        *state = np;
                    }
                }
            }
        }
        crate::applog::event("spotify: poll helper stopped");
    });
}

#[cfg(target_os = "linux")]
pub fn ensure_helper() {
    mpris::ensure_running();
}

#[cfg(target_os = "linux")]
pub fn control(action: &str) -> Result<(), String> {
    let method = match action {
        "play" => "Play",
        "pause" => "Pause",
        "toggle" => "PlayPause",
        "next" => "Next",
        "prev" => "Previous",
        _ => return Err("Unknown media action".into()),
    };
    mpris::control(method)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn ensure_helper() {}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn control(_action: &str) -> Result<(), String> {
    Err("Media controls are not available on this platform".into())
}

/// Latest snapshot (never blocks on PowerShell: the reader thread fills it).
pub fn now_playing() -> NowPlaying {
    ensure_helper();
    STATE.lock().map(|s| s.clone()).unwrap_or_default()
}

/// The current cover as a data URL, or empty when the player gives none.
#[tauri::command]
pub fn spotify_art() -> String {
    let data = ART.lock().map(|a| a.1.clone()).unwrap_or_default();
    if data.is_empty() {
        return data;
    }
    let kind = if data.starts_with("iVBOR") { "png" } else { "jpeg" };
    format!("data:image/{kind};base64,{data}")
}

#[cfg(windows)]
/// Send a media control command: play, pause, toggle, next, prev.
pub fn control(action: &str) -> Result<(), String> {
    let action = match action {
        "play" | "pause" | "toggle" | "next" | "prev" => action,
        _ => return Err("Unknown media action".into()),
    };
    let path = write_script("control.ps1", CONTROL_SCRIPT)?;
    let path_str = path.to_string_lossy().to_string();
    let mut child = spawn_powershell(&["-File", path_str.as_str(), "-Action", action])?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Stop the poller (called on app exit).
#[cfg(target_os = "linux")]
pub fn shutdown() {
    mpris::stop();
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn shutdown() {}

/// Stop the poller (called on app exit).
#[cfg(windows)]
pub fn shutdown() {
    if let Ok(mut guard) = HELPER.lock() {
        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[tauri::command]
pub async fn spotify_now_playing() -> NowPlaying {
    now_playing()
}

#[tauri::command]
pub async fn spotify_control(action: String) -> Result<(), String> {
    control(&action)
}

/// The user asked for the player and has not closed it.
static WANTED: AtomicBool = AtomicBool::new(false);
static WATCHING: AtomicBool = AtomicBool::new(false);

/// True when the window in front is the game, or the player itself (so its
/// buttons can be clicked).
#[cfg(windows)]
fn game_in_front(player: isize) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let front = GetForegroundWindow();
        if front as isize == player {
            return true;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(front, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut name = [0u16; 1024];
        let mut len = name.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut len);
        CloseHandle(process);
        ok != 0 && String::from_utf16_lossy(&name[..len as usize]).to_ascii_lowercase().ends_with("\\rocketleague.exe")
    }
}

/// Show or hide the player without ever taking focus from the game.
#[cfg(windows)]
fn follow_game(win: &tauri::WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindowVisible, ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};
    let Ok(handle) = win.hwnd() else { return };
    let hwnd = handle.0 as isize;
    let show = WANTED.load(Ordering::SeqCst) && game_in_front(hwnd);
    unsafe {
        if (IsWindowVisible(hwnd as _) != 0) != show {
            // Posted to the window's own thread, as this runs on a helper thread.
            let _ = win.run_on_main_thread(move || {
                ShowWindow(hwnd as _, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
            });
        }
    }
}

/// Linux: no portable way to ask which window is in front (Wayland does not
/// allow it), so the player is shown while Rocket League is running.
#[cfg(not(windows))]
fn follow_game(win: &tauri::WebviewWindow) {
    let show = WANTED.load(Ordering::SeqCst) && crate::psynet::rocket_league_running();
    if win.is_visible().unwrap_or(false) != show {
        let _ = if show { win.show() } else { win.hide() };
    }
}

fn watch(app: tauri::AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || loop {
        if let Some(win) = app.get_webview_window(WINDOW) {
            follow_game(&win);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    });
}

/// Windows 11 rounded corners for the borderless window.
#[cfg(windows)]
pub fn round_corners(win: &tauri::WebviewWindow) {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
    let Ok(handle) = win.hwnd() else { return };
    let round = DWMWCP_ROUND;
    unsafe {
        DwmSetWindowAttribute(
            handle.0 as _,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const _ as *const _,
            std::mem::size_of_val(&round) as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn round_corners(_win: &tauri::WebviewWindow) {}

/// Fade the whole window (20-100%) so the game shows through. Done by Windows:
/// fading the page inside the window does not make the window see-through.
#[tauri::command]
pub fn spotify_set_opacity(app: tauri::AppHandle, percent: u8) {
    #[cfg(windows)]
    if let Some(win) = app.get_webview_window(WINDOW) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE, LWA_ALPHA, WS_EX_LAYERED,
        };
        let Ok(handle) = win.hwnd() else { return };
        let hwnd = handle.0 as isize;
        let alpha = (u32::from(percent.clamp(20, 100)) * 255 / 100) as u8;
        let _ = win.run_on_main_thread(move || unsafe {
            let style = GetWindowLongPtrW(hwnd as _, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd as _, GWL_EXSTYLE, style | WS_EX_LAYERED as isize);
            SetLayeredWindowAttributes(hwnd as _, 0, alpha, LWA_ALPHA);
        });
    }
    #[cfg(target_os = "linux")]
    if let Some(win) = app.get_webview_window(WINDOW) {
        use gtk::prelude::WidgetExt;
        let alpha = f64::from(percent.clamp(20, 100)) / 100.0;
        let target = win.clone();
        let _ = win.run_on_main_thread(move || {
            if let Ok(w) = target.gtk_window() {
                w.set_opacity(alpha);
            }
        });
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = (app, percent);
}

/// Turn the player on. It is a resizable, borderless, always-on-top window that
/// is only on screen while Rocket League is in front.
#[tauri::command]
pub async fn spotify_open_window(app: tauri::AppHandle) -> Result<(), String> {
    if app.get_webview_window(WINDOW).is_none() {
        tauri::WebviewWindowBuilder::new(&app, WINDOW, tauri::WebviewUrl::App("spotify.html".into()))
            .title("Spotify")
            .inner_size(SIZE.0, SIZE.1)
            .min_inner_size(220.0, 64.0)
            .max_inner_size(640.0, 184.0)
            .resizable(true)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible(false)
            .focused(false)
            .additional_browser_args(&crate::webview2_browser_args())
            .build()
            .map_err(|e| e.to_string())?;
        if let Some(win) = app.get_webview_window(WINDOW) {
            round_corners(&win);
        }
    }
    WANTED.store(true, Ordering::SeqCst);
    crate::applog::event("spotify: player on (shows over Rocket League)");
    watch(app);
    Ok(())
}

#[tauri::command]
pub async fn spotify_close_window(app: tauri::AppHandle) -> Result<(), String> {
    WANTED.store(false, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window(WINDOW) {
        win.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}


#[cfg(target_os = "linux")]
mod mpris {
    //! Now-playing from MPRIS (`org.mpris.MediaPlayer2.*` on the session bus).
    use super::{NowPlaying, ART, STATE};
    use base64::Engine;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use zbus::blocking::{fdo::DBusProxy, Connection, Proxy};
    use zbus::zvariant::{OwnedValue, Value};

    const PREFIX: &str = "org.mpris.MediaPlayer2.";
    const PATH: &str = "/org/mpris/MediaPlayer2";
    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
    const ROOT: &str = "org.mpris.MediaPlayer2";

    static RUNNING: AtomicBool = AtomicBool::new(false);
    static STOP: AtomicBool = AtomicBool::new(false);

    pub fn stop() {
        STOP.store(true, Ordering::SeqCst);
    }

    pub fn ensure_running() {
        if RUNNING.swap(true, Ordering::SeqCst) {
            return;
        }
        STOP.store(false, Ordering::SeqCst);
        std::thread::spawn(|| {
            poll();
            RUNNING.store(false, Ordering::SeqCst);
            crate::applog::event("spotify: MPRIS poller stopped");
        });
    }

    fn inner<'a, 'b>(v: &'a Value<'b>) -> &'a Value<'b> {
        match v {
            Value::Value(b) => inner(b),
            other => other,
        }
    }

    fn text(v: &Value) -> String {
        match inner(v) {
            Value::Str(s) => s.to_string(),
            Value::Array(a) => a
                .iter()
                .filter_map(|x| match inner(x) {
                    Value::Str(s) => Some(s.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(", "),
            _ => String::new(),
        }
    }

    fn micros(v: &Value) -> Option<f64> {
        Some(match inner(v) {
            Value::I64(n) => *n as f64,
            Value::U64(n) => *n as f64,
            Value::I32(n) => f64::from(*n),
            Value::U32(n) => f64::from(*n),
            Value::F64(n) => *n,
            _ => return None,
        })
    }

    fn string_of(md: &HashMap<String, OwnedValue>, key: &str) -> String {
        md.get(key).map(|v| text(v)).unwrap_or_default()
    }

    /// Bus names of the media players currently running.
    fn player_names(conn: &Connection) -> Result<Vec<String>, String> {
        let bus = DBusProxy::new(conn).map_err(|e| e.to_string())?;
        let names = bus.list_names().map_err(|e| e.to_string())?;
        Ok(names.iter().map(|n| n.to_string()).filter(|n| n.starts_with(PREFIX)).collect())
    }

    fn read_all(conn: &Connection) -> Result<Vec<(String, Reading)>, String> {
        Ok(player_names(conn)?
            .into_iter()
            .filter_map(|n| read(conn, &n).map(|r| (n, r)))
            .collect())
    }

    struct Reading {
        np: NowPlaying,
        art_url: String,
        playing: bool,
    }

    fn read(conn: &Connection, name: &str) -> Option<Reading> {
        let player = Proxy::new(conn, name.to_string(), PATH, PLAYER).ok()?;
        let status: String = player.get_property("PlaybackStatus").ok()?;
        let md: HashMap<String, OwnedValue> = player.get_property("Metadata").unwrap_or_default();
        let pos_us: i64 = player.get_property("Position").unwrap_or(0);
        let dur_us = md.get("mpris:length").and_then(|v| micros(v)).unwrap_or(0.0);
        let app = Proxy::new(conn, name.to_string(), PATH, ROOT)
            .ok()
            .and_then(|p| p.get_property::<String>("Identity").ok())
            .unwrap_or_else(|| name.trim_start_matches(PREFIX).to_string());
        let dur = (dur_us / 1e6 * 10.0).round() / 10.0;
        let pos = ((pos_us.max(0) as f64) / 1e6 * 10.0).round() / 10.0;
        let playing = status == "Playing";
        Some(Reading {
            np: NowPlaying {
                title: string_of(&md, "xesam:title"),
                artist: string_of(&md, "xesam:artist"),
                album: string_of(&md, "xesam:album"),
                status,
                pos: if dur > 0.0 { pos.min(dur) } else { pos },
                dur,
                app,
                art: None,
                art_seq: 0,
            },
            art_url: string_of(&md, "mpris:artUrl"),
            playing,
        })
    }

    /// Spotify first (so a video in a browser does not take the player over),
    /// then whatever is playing, then anything.
    fn pick(mut readings: Vec<(String, Reading)>) -> Option<Reading> {
        let rank = |(name, r): &(String, Reading)| {
            let spotify = name.to_ascii_lowercase().contains("spotify");
            (!(spotify), !r.playing)
        };
        readings.sort_by_key(rank);
        readings.into_iter().next().map(|(_, r)| r)
    }

    fn percent_decode(s: &str) -> Vec<u8> {
        let b = s.as_bytes();
        let mut out = Vec::with_capacity(b.len());
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'%' && i + 2 < b.len() {
                // Work on bytes: slicing the str could cut a multi-byte character.
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                if let Some(v) = hex {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(b[i]);
            i += 1;
        }
        out
    }

    /// The cover as base64, or empty when there is none (or it is too large).
    fn cover(url: &str) -> String {
        const MAX: usize = 3 * 1024 * 1024;
        let bytes: Option<Vec<u8>> = if let Some(path) = url.strip_prefix("file://") {
            let decoded = percent_decode(path);
            std::str::from_utf8(&decoded).ok().and_then(|p| std::fs::read(p).ok())
        } else if url.starts_with("http://") || url.starts_with("https://") {
            let url = url.to_string();
            tauri::async_runtime::block_on(async move {
                let client = reqwest::Client::builder().timeout(Duration::from_secs(5)).build().ok()?;
                let resp = client.get(url).send().await.ok()?.error_for_status().ok()?;
                resp.bytes().await.ok().map(|b| b.to_vec())
            })
        } else {
            None
        };
        match bytes {
            Some(b) if !b.is_empty() && b.len() <= MAX => base64::engine::general_purpose::STANDARD.encode(b),
            _ => String::new(),
        }
    }

    fn publish(mut np: NowPlaying, art: Option<String>) {
        if let Ok(mut a) = ART.lock() {
            if let Some(new) = art {
                *a = (a.0 + 1, new);
            }
            np.art_seq = a.0;
        }
        if let Ok(mut state) = STATE.lock() {
            *state = np;
        }
    }

    fn poll() {
        let mut conn: Option<Connection> = None;
        let mut last_art_url = String::new();
        while !STOP.load(Ordering::SeqCst) {
            if conn.is_none() {
                conn = Connection::session().ok();
            }
            let mut reading: Option<Reading> = None;
            let mut lost = false;
            if let Some(c) = &conn {
                match read_all(c) {
                    Ok(found) => reading = pick(found),
                    Err(_) => lost = true,
                }
            }
            if lost {
                conn = None;
            }
            match reading {
                Some(r) => {
                    let art = if r.art_url != last_art_url {
                        last_art_url = r.art_url.clone();
                        Some(cover(&r.art_url))
                    } else {
                        None
                    };
                    publish(r.np, art);
                }
                None => publish(NowPlaying::default(), None),
            }
            std::thread::sleep(Duration::from_millis(800));
        }
    }

    pub fn control(method: &str) -> Result<(), String> {
        let conn = Connection::session().map_err(|e| format!("no D-Bus session: {e}"))?;
        let found = read_all(&conn)?;
        let target = {
            let rank = |(name, r): &(String, Reading)| {
                (!name.to_ascii_lowercase().contains("spotify"), !r.playing)
            };
            let mut sorted = found;
            sorted.sort_by_key(rank);
            sorted.into_iter().next().map(|(n, _)| n)
        };
        let Some(name) = target else { return Ok(()) };
        let player = Proxy::new(&conn, name, PATH, PLAYER).map_err(|e| e.to_string())?;
        player.call_method(method, &()).map(|_| ()).map_err(|e| e.to_string())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn percent_decoding_handles_spaces_and_edges() {
            assert_eq!(percent_decode("/a%20b/c.png"), b"/a b/c.png");
            assert_eq!(percent_decode("100%"), b"100%");
            assert_eq!(percent_decode("%zz%41"), b"%zzA");
            assert_eq!(percent_decode("%4"), b"%4");
        }

        #[test]
        fn values_are_read_through_variant_wrappers() {
            let v = Value::Value(Box::new(Value::Str("x".into())));
            assert_eq!(text(&v), "x");
            assert_eq!(micros(&Value::U64(2_000_000)), Some(2_000_000.0));
            assert_eq!(micros(&Value::Str("no".into())), None);
        }
    }
}
