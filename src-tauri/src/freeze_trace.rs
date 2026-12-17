/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Keeps track of which window messages the window thread is inside, so that when
//! it stops responding the watchdog can say what it was handling and for which
//! window. It only watches; it changes nothing.

use std::sync::Mutex;
use std::time::Instant;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetClassNameW, GetSystemMetrics, GetWindowRect, InternalGetWindowText,
    IsWindowVisible, SetWindowsHookExW, CWPRETSTRUCT, CWPSTRUCT, MSG, SM_CXSCREEN, SM_CYSCREEN,
    WH_CALLWNDPROC, WH_CALLWNDPROCRET, WH_GETMESSAGE,
};

/// Messages being handled right now, outermost first: (window, message, since).
static INSIDE: Mutex<Vec<(isize, u32, Instant)>> = Mutex::new(Vec::new());
/// The last posted message taken from the queue.
static POSTED: Mutex<Option<(isize, u32, Instant)>> = Mutex::new(None);

const WM_DISPLAYCHANGE: u32 = 0x007E;
const WM_DPICHANGED: u32 = 0x02E0;

fn name_of(message: u32) -> &'static str {
    match message {
        0x0005 => "WM_SIZE",
        0x0006 => "WM_ACTIVATE",
        0x001A => "WM_SETTINGCHANGE",
        0x001C => "WM_ACTIVATEAPP",
        0x0024 => "WM_GETMINMAXINFO",
        0x0046 => "WM_WINDOWPOSCHANGING",
        0x0047 => "WM_WINDOWPOSCHANGED",
        0x007E => "WM_DISPLAYCHANGE",
        0x007F => "WM_GETICON",
        0x0080 => "WM_SETICON",
        0x0112 => "WM_SYSCOMMAND",
        0x02E0 => "WM_DPICHANGED",
        0x0400..=0x7FFF => "WM_USER range",
        0xC000..=0xFFFF => "registered message",
        _ => "",
    }
}

unsafe extern "system" fn on_sent(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        let m = &*(lparam as *const CWPSTRUCT);
        if let Ok(mut inside) = INSIDE.try_lock() {
            if inside.len() < 64 {
                inside.push((m.hwnd as isize, m.message, Instant::now()));
            }
        }
        if m.message == WM_DISPLAYCHANGE || m.message == WM_DPICHANGED {
            crate::applog::event(&format!(
                "window: {} (screen {}x{})",
                name_of(m.message),
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN)
            ));
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn on_returned(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        let m = &*(lparam as *const CWPRETSTRUCT);
        if let Ok(mut inside) = INSIDE.try_lock() {
            if let Some(at) = inside.iter().rposition(|e| e.0 == m.hwnd as isize && e.1 == m.message) {
                inside.truncate(at);
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn on_posted(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        let m = &*(lparam as *const MSG);
        if let Ok(mut posted) = POSTED.try_lock() {
            *posted = Some((m.hwnd as isize, m.message, Instant::now()));
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// Start watching. Call once, on the window thread.
pub fn install() {
    unsafe {
        let thread = GetCurrentThreadId();
        let none = std::ptr::null_mut();
        SetWindowsHookExW(WH_CALLWNDPROC, Some(on_sent), none, thread);
        SetWindowsHookExW(WH_CALLWNDPROCRET, Some(on_returned), none, thread);
        SetWindowsHookExW(WH_GETMESSAGE, Some(on_posted), none, thread);
    }
}

/// Class, title, visibility and size. None of these calls waits on the window's
/// thread, which is the one that is stuck.
fn window_of(hwnd: isize) -> String {
    let h = hwnd as HWND;
    let mut class = [0u16; 128];
    let mut title = [0u16; 128];
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        let c = GetClassNameW(h, class.as_mut_ptr(), 128).max(0) as usize;
        let t = InternalGetWindowText(h, title.as_mut_ptr(), 128).max(0) as usize;
        GetWindowRect(h, &mut rect);
        format!(
            "[{} '{}' visible={} {}x{}]",
            String::from_utf16_lossy(&class[..c]),
            String::from_utf16_lossy(&title[..t]),
            IsWindowVisible(h) != 0,
            rect.right - rect.left,
            rect.bottom - rect.top
        )
    }
}

fn line(entry: (isize, u32, Instant)) -> String {
    let (hwnd, message, since) = entry;
    format!(
        "0x{message:04X} {} {}ms ago {}",
        name_of(message),
        since.elapsed().as_millis(),
        window_of(hwnd)
    )
}

/// What the window thread is inside, for the watchdog's log.
pub fn describe() -> Vec<String> {
    let mut out = vec![format!("screen {}x{}", unsafe { GetSystemMetrics(SM_CXSCREEN) }, unsafe {
        GetSystemMetrics(SM_CYSCREEN)
    })];
    match INSIDE.try_lock() {
        Ok(inside) => out.extend(inside.iter().rev().take(6).map(|e| format!("inside: {}", line(*e)))),
        Err(_) => out.push("inside: (busy)".into()),
    }
    if let Some(p) = POSTED.try_lock().ok().and_then(|p| *p) {
        out.push(format!("last posted: {}", line(p)));
    }
    out
}
