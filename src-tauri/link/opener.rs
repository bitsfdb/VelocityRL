/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! What `velocityrl://` links run. It needs no admin rights: it hands the link to
//! the open app, and only starts VelocityRL (which asks for them) when it can't.
//! Built by build.rs with plain rustc, so it uses the standard library only.
#![windows_subsystem = "windows"]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

#[link(name = "user32")]
extern "system" {
    fn AllowSetForegroundWindow(process: u32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(window: isize, verb: *const u16, file: *const u16, parameters: *const u16, folder: *const u16, show: i32) -> isize;
}

/// True if the open app took the link.
fn handed_over(link: &str) -> std::io::Result<bool> {
    let address = SocketAddr::from(([127, 0, 0, 1], 15761));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(700))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    write!(stream, "POST /link?u={link} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    let mut start = [0u8; 12];
    stream.read_exact(&mut start)?;
    Ok(&start == b"HTTP/1.1 200")
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(app), Some(link)) = (args.next(), args.next()) else { return };
    // Nothing that could break out of the request line or the command line.
    if !link.starts_with("velocityrl://") || !link.chars().all(|c| c.is_ascii_graphic() && c != '"') {
        return;
    }
    // Lets the open app come to the front.
    // SAFETY: takes no pointers. u32::MAX is "any process".
    unsafe { AllowSetForegroundWindow(u32::MAX) };
    if handed_over(&link).unwrap_or(false) {
        return;
    }
    let (verb, file, parameters) = (wide("open"), wide(&app), wide(&format!("\"{link}\"")));
    // SAFETY: the strings are NUL-terminated and live through the call.
    unsafe { ShellExecuteW(0, verb.as_ptr(), file.as_ptr(), parameters.as_ptr(), std::ptr::null(), 1) };
}
