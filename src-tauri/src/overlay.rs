/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! A see-through, click-through window over Rocket League that plugins draw on,
//! and the game inputs they may show there. Inputs are read only while Rocket
//! League is in front, so nothing typed elsewhere reaches a plugin.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use tauri::{Emitter, Manager};

const WINDOW: &str = "overlay";
static PAGES: Mutex<BTreeMap<String, (String, serde_json::Value)>> = Mutex::new(BTreeMap::new());
static WANTED: AtomicBool = AtomicBool::new(false);
static WATCHING: AtomicBool = AtomicBool::new(false);
static FRAMES: Mutex<BTreeMap<String, serde_json::Value>> = Mutex::new(BTreeMap::new());

/// Name and Windows virtual key.
#[cfg(windows)]
const KEYS: [(&str, i32); 65] = [
    ("A", 0x41), ("B", 0x42), ("C", 0x43), ("D", 0x44), ("E", 0x45), ("F", 0x46),
    ("G", 0x47), ("H", 0x48), ("I", 0x49), ("J", 0x4A), ("K", 0x4B), ("L", 0x4C),
    ("M", 0x4D), ("N", 0x4E), ("O", 0x4F), ("P", 0x50), ("Q", 0x51), ("R", 0x52),
    ("S", 0x53), ("T", 0x54), ("U", 0x55), ("V", 0x56), ("W", 0x57), ("X", 0x58),
    ("Y", 0x59), ("Z", 0x5A), ("0", 0x30), ("1", 0x31), ("2", 0x32), ("3", 0x33),
    ("4", 0x34), ("5", 0x35), ("6", 0x36), ("7", 0x37), ("8", 0x38), ("9", 0x39),
    ("F1", 0x70), ("F2", 0x71), ("F3", 0x72), ("F4", 0x73), ("F5", 0x74), ("F6", 0x75),
    ("F7", 0x76), ("F8", 0x77), ("F9", 0x78), ("F10", 0x79), ("F11", 0x7A), ("F12", 0x7B),
    ("SPACE", 0x20), ("SHIFT", 0x10), ("CTRL", 0x11), ("ALT", 0x12), ("TAB", 0x09), ("CAPS", 0x14),
    ("ENTER", 0x0D), ("ESC", 0x1B), ("UP", 0x26), ("DOWN", 0x28), ("LEFT", 0x25), ("RIGHT", 0x27),
    ("MOUSE1", 0x01), ("MOUSE2", 0x02), ("MOUSE3", 0x04), ("MOUSE4", 0x05), ("MOUSE5", 0x06),
];

#[derive(serde::Serialize, Clone, PartialEq, Default)]
pub struct Pad {
    buttons: Vec<&'static str>,
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    lt: f32,
    rt: f32,
}

#[derive(serde::Serialize, Clone, PartialEq, Default)]
pub struct Input {
    keys: Vec<&'static str>,
    pad: Option<Pad>,
}

#[cfg(windows)]
mod game {
    use super::*;
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow, GetWindowTextW};

    /// Where the game's picture is, if it is the window in front.
    pub fn in_front() -> Option<(i32, i32, u32, u32)> {
        // SAFETY: plain Win32 queries into buffers we own.
        unsafe {
            let window = GetForegroundWindow();
            let mut title = [0u16; 64];
            let length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
            if !String::from_utf16_lossy(&title[..length.max(0) as usize]).starts_with("Rocket League (") {
                return None;
            }
            let (mut area, mut corner): (RECT, POINT) = std::mem::zeroed();
            if GetClientRect(window, &mut area) == 0 || ClientToScreen(window, &mut corner) == 0 {
                return None;
            }
            Some((corner.x, corner.y, area.right.max(1) as u32, area.bottom.max(1) as u32))
        }
    }

    pub fn input() -> Input {
        // SAFETY: reads key state.
        let keys = KEYS.iter().filter(|(_, key)| unsafe { GetAsyncKeyState(*key) } < 0).map(|(name, _)| *name).collect();
        Input { keys, pad: pad() }
    }

    fn pad() -> Option<Pad> {
        const BUTTONS: [(&str, u16); 14] = [
            ("UP", 0x0001), ("DOWN", 0x0002), ("LEFT", 0x0004), ("RIGHT", 0x0008), ("START", 0x0010), ("BACK", 0x0020),
            ("LS", 0x0040), ("RS", 0x0080), ("LB", 0x0100), ("RB", 0x0200), ("A", 0x1000), ("B", 0x2000), ("X", 0x4000), ("Y", 0x8000),
        ];
        // Two decimals, so a resting stick's noise does not redraw.
        let round = |v: f32| (v * 100.0).round() / 100.0;
        let stick = |v: i16| { let v = f32::from(v) / 32767.0; if v.abs() < 0.08 { 0.0 } else { round(v.clamp(-1.0, 1.0)) } };
        // SAFETY: XInput fills the state we pass in.
        let state = (0..4).find_map(|i| unsafe {
            let mut state: XINPUT_STATE = std::mem::zeroed();
            (XInputGetState(i, &mut state) == 0).then_some(state.Gamepad)
        })?;
        Some(Pad {
            buttons: BUTTONS.iter().filter(|(_, bit)| state.wButtons & bit != 0).map(|(name, _)| *name).collect(),
            lx: stick(state.sThumbLX),
            ly: stick(state.sThumbLY),
            rx: stick(state.sThumbRX),
            ry: stick(state.sThumbRY),
            lt: round(f32::from(state.bLeftTrigger) / 255.0),
            rt: round(f32::from(state.bRightTrigger) / 255.0),
        })
    }
}

fn open(app: &tauri::AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        return Ok(window);
    }
    let window = tauri::WebviewWindowBuilder::new(app, WINDOW, tauri::WebviewUrl::App("overlay.html".into()))
        .title("VelocityRL overlay")
        .additional_browser_args(&crate::webview2_browser_args())
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focusable(false)
        .focused(false)
        .visible(false)
        .build()?;
    window.set_ignore_cursor_events(true)?;
    Ok(window)
}

/// Follows the game while a plugin wants the overlay: shows it there, and sends inputs when they change.
#[cfg(windows)]
fn watch(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let (mut place, mut last) = (None, Input::default());
        while WANTED.load(Ordering::Relaxed) {
            let now = game::in_front();
            if now != place {
                place = now;
                if let Some((_, _, width, height)) = now {
                    let _ = app.emit_to("main", "game-size", serde_json::json!({ "width": width, "height": height }));
                }
                if let Some(window) = app.get_webview_window(WINDOW) {
                    match now {
                        Some((x, y, width, height)) => {
                            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
                            let _ = window.set_size(tauri::PhysicalSize::new(width, height));
                            let _ = window.show();
                        }
                        None => {
                            let _ = window.hide();
                        }
                    }
                }
            }
            let input = if place.is_some() { game::input() } else { Input::default() };
            if input != last {
                let _ = app.emit_to("main", "overlay-input", &input);
                let _ = app.emit_to(WINDOW, "overlay-input", &input);
                last = input;
            }
            std::thread::sleep(std::time::Duration::from_millis(if place.is_some() { 16 } else { 250 }));
        }
        if let Some(window) = app.get_webview_window(WINDOW) {
            let _ = window.close();
        }
        WATCHING.store(false, Ordering::SeqCst);
        // Turned back on while we were stopping.
        if WANTED.load(Ordering::SeqCst) && !WATCHING.swap(true, Ordering::SeqCst) && open(&app).is_ok() {
            watch(app);
        }
    });
}

/// On while at least one running plugin has an overlay.
#[tauri::command]
pub async fn overlay_enable(app: tauri::AppHandle, on: bool) -> Result<(), String> {
    WANTED.store(on, Ordering::SeqCst);
    if on && !WATCHING.swap(true, Ordering::SeqCst) {
        if let Err(e) = open(&app) {
            WATCHING.store(false, Ordering::SeqCst);
            return Err(e.to_string());
        }
        #[cfg(windows)]
        watch(app);
    }
    Ok(())
}

/// What a plugin shows now; an empty list takes it away.
#[tauri::command]
pub fn overlay_draw(app: tauri::AppHandle, id: String, shapes: serde_json::Value) {
    let empty = shapes.as_array().is_none_or(Vec::is_empty);
    if let Ok(mut frames) = FRAMES.lock() {
        if empty {
            frames.remove(&id);
        } else if shapes.as_array().is_some_and(|a| a.len() <= 5000) {
            frames.insert(id.clone(), shapes.clone());
        } else {
            return;
        }
    }
    let _ = app.emit_to(WINDOW, "overlay-draw", serde_json::json!({ "id": id, "shapes": shapes }));
}

/// For the overlay page, which may load after the first drawing.
#[tauri::command]
pub fn overlay_frames() -> BTreeMap<String, serde_json::Value> {
    FRAMES.lock().map(|f| f.clone()).unwrap_or_default()
}

/// A plugin's own HTML for the overlay; no HTML takes it away.
#[tauri::command]
pub fn overlay_page(app: tauri::AppHandle, id: String, html: Option<String>, options: serde_json::Value) {
    if let Ok(mut pages) = PAGES.lock() {
        match &html {
            Some(html) => pages.insert(id.clone(), (html.clone(), options.clone())),
            None => pages.remove(&id),
        };
    }
    let _ = app.emit_to(WINDOW, "overlay-page", serde_json::json!({ "id": id, "html": html, "options": options }));
}

/// From a plugin's script to its overlay page.
#[tauri::command]
pub fn overlay_send(app: tauri::AppHandle, id: String, data: serde_json::Value) {
    let _ = app.emit_to(WINDOW, "overlay-send", serde_json::json!({ "id": id, "data": data }));
}

#[tauri::command]
pub fn overlay_pages() -> BTreeMap<String, (String, serde_json::Value)> {
    PAGES.lock().map(|p| p.clone()).unwrap_or_default()
}
