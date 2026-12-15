/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Now-playing data from the Windows media session (SMTC), plus a tiny
//! always-on-top player. Works with the Spotify desktop app,
//! Spotify in a browser, and any other app that exposes a media session.
//!
//! A long-lived PowerShell helper polls the session once a second and prints
//! one JSON object per line; a reader thread keeps the latest value in memory.
//! Controls spawn short one-shot PowerShell calls.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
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
    pub art: Option<String>,
    /// Bumped whenever the cover changes.
    #[serde(default)]
    pub art_seq: u64,
}

static STATE: LazyLock<Mutex<NowPlaying>> = LazyLock::new(|| Mutex::new(NowPlaying::default()));
static ART: LazyLock<Mutex<(u64, String)>> = LazyLock::new(|| Mutex::new((0, String::new())));
static HELPER: LazyLock<Mutex<Option<Child>>> = LazyLock::new(|| Mutex::new(None));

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

fn script_dir() -> PathBuf {
    crate::psynet::config_dir().join("spotify")
}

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

#[cfg(not(windows))]
fn hide_console(_cmd: &mut Command) {}

fn spawn_powershell(args: &[&str]) -> Result<Child, String> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    hide_console(&mut cmd);
    cmd.spawn().map_err(|e| format!("Could not start PowerShell: {e}"))
}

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

#[cfg(not(windows))]
fn follow_game(win: &tauri::WebviewWindow) {
    let _ = if WANTED.load(Ordering::SeqCst) { win.show() } else { win.hide() };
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
    #[cfg(not(windows))]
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
