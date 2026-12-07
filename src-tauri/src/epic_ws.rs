/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! Epic's live connections: `connect.epicgames.dev` and the WebSockets on
//! `api.epicgames.dev` (notifications, where presence changes are pushed, and
//! lobbies). The relay forwards every byte unchanged and records each text
//! message in the network log, so the message format can be read from an
//! exported diagnostics file.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const HOST: &str = "connect.epicgames.dev";

/// Incremental WebSocket frame reader for one direction.
#[derive(Default)]
struct FrameReader {
    buf: Vec<u8>,
    message: Vec<u8>,
    message_op: u8,
}

impl FrameReader {
    /// Feed bytes; returns every complete message as (opcode, payload).
    fn feed(&mut self, data: &[u8]) -> Vec<(u8, Vec<u8>)> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let b = &self.buf;
            if b.len() < 2 {
                break;
            }
            let fin = b[0] & 0x80 != 0;
            let op = b[0] & 0x0f;
            let masked = b[1] & 0x80 != 0;
            let mut len = (b[1] & 0x7f) as usize;
            let mut at = 2;
            if len == 126 {
                if b.len() < 4 {
                    break;
                }
                len = u16::from_be_bytes([b[2], b[3]]) as usize;
                at = 4;
            } else if len == 127 {
                if b.len() < 10 {
                    break;
                }
                len = u64::from_be_bytes(b[2..10].try_into().unwrap()) as usize;
                at = 10;
            }
            let mask = if masked {
                if b.len() < at + 4 {
                    break;
                }
                let m = [b[at], b[at + 1], b[at + 2], b[at + 3]];
                at += 4;
                Some(m)
            } else {
                None
            };
            if len > 16 * 1024 * 1024 {
                self.buf.clear();
                break;
            }
            if b.len() < at + len {
                break;
            }
            let mut payload = b[at..at + len].to_vec();
            if let Some(m) = mask {
                for (i, byte) in payload.iter_mut().enumerate() {
                    *byte ^= m[i % 4];
                }
            }
            self.buf.drain(..at + len);
            if op >= 8 {
                out.push((op, payload));
                continue;
            }
            if op != 0 {
                self.message_op = op;
                self.message.clear();
            }
            self.message.extend_from_slice(&payload);
            if fin {
                out.push((self.message_op, std::mem::take(&mut self.message)));
            }
        }
        out
    }
}

fn record(host: &str, direction: &str, op: u8, payload: &[u8]) {
    let (kind, text) = match op {
        1 => ("text", String::from_utf8_lossy(payload).into_owned()),
        2 => ("binary", format!("{} bytes", payload.len())),
        8 => ("close", String::new()),
        9 | 10 => return,
        _ => ("other", format!("opcode {op}, {} bytes", payload.len())),
    };
    let preview: String = text.chars().take(8000).collect();
    crate::proxy::record_network_event(&format!("EPIC_WS_{direction}"), direction, host, kind, "Epic live connection", &preview, false);
}

/// Copy one direction, logging the messages that pass.
async fn pump<R, W>(mut from: R, mut to: W, host: String, direction: &'static str) -> std::io::Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut reader = FrameReader::default();
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let n = from.read(&mut buf).await?;
        if n == 0 {
            let _ = to.shutdown().await;
            return Ok(());
        }
        for (op, payload) in reader.feed(&buf[..n]) {
            record(&host, direction, op, &payload);
        }
        to.write_all(&buf[..n]).await?;
    }
}

/// Relay the upgraded connection between the game and Epic.
pub async fn relay<C, U>(client: C, upstream: U, host: String)
where
    C: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    U: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    crate::applog::event(&format!("epic live connection: relaying {host} (messages go to the network log)"));
    let (cr, cw) = tokio::io::split(client);
    let (ur, uw) = tokio::io::split(upstream);
    tokio::select! {
        _ = pump(cr, uw, host.clone(), "C2S") => {}
        _ = pump(ur, cw, host, "S2C") => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(op: u8, fin: bool, payload: &[u8], mask: Option<[u8; 4]>) -> Vec<u8> {
        let mut f = vec![(if fin { 0x80 } else { 0 }) | op];
        let m = if mask.is_some() { 0x80 } else { 0 };
        if payload.len() < 126 {
            f.push(m | payload.len() as u8);
        } else {
            f.push(m | 126);
            f.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        match mask {
            Some(k) => {
                f.extend_from_slice(&k);
                f.extend(payload.iter().enumerate().map(|(i, b)| b ^ k[i % 4]));
            }
            None => f.extend_from_slice(payload),
        }
        f
    }

    #[test]
    fn reads_split_masked_and_fragmented_frames() {
        let mut r = FrameReader::default();
        let mut bytes = frame(1, true, b"hello", Some([1, 2, 3, 4]));
        bytes.extend(frame(1, false, b"par", None));
        bytes.extend(frame(0, true, &[b'x'; 200], None));
        let (a, b) = bytes.split_at(3);
        assert!(r.feed(a).is_empty());
        let got = r.feed(b);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], (1, b"hello".to_vec()));
        assert_eq!(got[1].1.len(), 203);
        assert!(got[1].1.starts_with(b"parxx"));
    }
}
