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
        2 => {
            // Epic pushes its live notifications (presence, friends, party) as
            // binary WebSocket frames. Keep readable ones verbatim; otherwise
            // base64 the payload so it can be decoded from a diagnostics zip.
            match std::str::from_utf8(payload) {
                Ok(s) if looks_textual(s) => ("binary", s.to_string()),
                _ => ("binary", base64_preview(payload)),
            }
        }
        8 => ("close", String::new()),
        9 | 10 => return,
        _ => ("other", format!("opcode {op}, {} bytes", payload.len())),
    };
    let preview: String = text.chars().take(12000).collect();
    crate::proxy::record_network_event(&format!("EPIC_WS_{direction}"), direction, host, kind, "Epic live connection", &preview, false);
}

/// Mostly-printable UTF-8 (STOMP frames can arrive in binary frames).
fn looks_textual(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let total = s.chars().count();
    let good = s
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .count();
    good * 100 / total >= 90
}

/// Base64 of a binary payload, capped so one frame cannot bloat the log.
fn base64_preview(payload: &[u8]) -> String {
    use base64::Engine;
    const MAX: usize = 8192;
    let raw = &payload[..payload.len().min(MAX)];
    let b64 = base64::engine::general_purpose::STANDARD.encode(raw);
    if payload.len() > MAX {
        format!("base64(first {} of {} bytes): {}", raw.len(), payload.len(), b64)
    } else {
        format!("base64({} bytes): {}", payload.len(), b64)
    }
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

// --- Fake-friend presence injection ---------------------------------------
//
// The game subscribes to its own presence feed on `connect.epicgames.dev`
// (`destination: deploymentId/<ns>/epicAccountId/<local>`). Every friend's
// presence arrives as a STOMP `MESSAGE` carrying a `presence.v1.UPDATE` JSON
// body. Fake friends are already in the friends list, so to make them show
// live we synthesize those same MESSAGE frames on that subscription.

const PRODUCT_ID: &str = "e6bcca5b37d0457ca881aec508205542";
const APP_ID: &str = "fghi4567OXA1CdeeCuAmUWMhmfiO3EAl";
const PRODUCT_VERSION: &str = "261031.63733.533021";
const RESEND_SECS: u64 = 20;

struct SubInfo {
    id: String,
    dest: String,
    ns: String,
    conn: String,
}

/// Parse `deploymentId/<ns>/epicAccountId/<local>`.
fn dest_parts(dest: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = dest.split('/').collect();
    if parts.len() >= 4 && parts[0] == "deploymentId" && parts[2] == "epicAccountId" {
        Some((parts[1].to_string(), parts[3].to_string()))
    } else {
        None
    }
}

/// A STOMP `SUBSCRIBE` for a presence feed -> (subscription id, destination,
/// connection id). The connection id is the receipt with its `sub-0-` prefix.
fn parse_subscribe(payload: &[u8]) -> Option<SubInfo> {
    let text = std::str::from_utf8(payload).ok()?;
    let mut lines = text.split('\n');
    if lines.next()?.trim_end_matches('\r') != "SUBSCRIBE" {
        return None;
    }
    let (mut id, mut dest, mut receipt) = (None, None, None);
    for line in lines {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("id:") {
            id = Some(v.to_string());
        } else if let Some(v) = line.strip_prefix("destination:") {
            dest = Some(v.to_string());
        } else if let Some(v) = line.strip_prefix("receipt:") {
            receipt = Some(v.to_string());
        }
    }
    let id = id?;
    let dest = dest?;
    let (ns, _local) = dest_parts(&dest)?;
    let conn = receipt.unwrap_or_default();
    let conn = conn.strip_prefix("sub-0-").map(str::to_string).unwrap_or(conn);
    Some(SubInfo { id, dest, ns, conn })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Serialize one unmasked server->client WebSocket frame.
fn encode_frame(op: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(payload.len() + 10);
    f.push(0x80 | (op & 0x0f));
    let len = payload.len();
    if len < 126 {
        f.push(len as u8);
    } else if len <= 0xffff {
        f.push(126);
        f.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        f.push(127);
        f.extend_from_slice(&(len as u64).to_be_bytes());
    }
    f.extend_from_slice(payload);
    f
}

/// One synthetic `presence.v1.UPDATE` STOMP MESSAGE as a binary WS frame.
fn presence_frame(sub: &SubInfo, f: &crate::fake_friends::FakeFriend, now: u64) -> Vec<u8> {
    let status = match f.status.as_str() {
        "online" | "away" | "dnd" => f.status.as_str(),
        _ => "offline",
    };
    let per_ns: Vec<serde_json::Value> = if status == "offline" {
        Vec::new()
    } else {
        let activity = if !f.activity.is_empty() {
            f.activity.clone()
        } else if f.in_game {
            "In Game".to_string()
        } else {
            "Main Menu".to_string()
        };
        vec![serde_json::json!({
            "productId": PRODUCT_ID,
            "appId": APP_ID,
            "status": status,
            "activity": { "value": activity },
            "ns": sub.ns,
            "props": {
                "EOS_OnlinePlatformType": "100",
                "EOS_Platform": "WIN",
                "OnlinePlatform": "Epic",
                "EOS_ProductName": "Rocket League",
                "EOS_ProductVersion": PRODUCT_VERSION,
                "bIsJoinable": "0",
                "EOS_Session": "{\"version\":3}",
                "EOS_Lobby": "{\"version\":3}"
            },
            "conns": [{ "id": format!("vrl-{}#{}", f.account_id, sub.id), "props": {} }]
        })]
    };
    let mid = format!("vrl-{}-{}", f.account_id, now);
    let body = serde_json::json!({
        "correlationId": mid,
        "timestamp": now,
        "id": mid,
        "connectionId": sub.conn,
        "payload": { "accountId": f.account_id, "status": status, "perNs": per_ns },
        "type": "presence.v1.UPDATE"
    });
    let body = serde_json::to_string(&body).unwrap_or_default();
    let stomp = format!(
        "MESSAGE\ndestination:{}\nsubscription:{}\nmessage-id:{}\ncontent-type:application/json\ncontent-length:{}\n\n{}\0",
        sub.dest,
        sub.id,
        mid,
        body.len(),
        body
    );
    encode_frame(2, stomp.as_bytes())
}

fn fake_presence_frames(sub: &SubInfo) -> Vec<Vec<u8>> {
    let now = now_ms();
    crate::fake_friends::load().iter().map(|f| presence_frame(sub, f, now)).collect()
}

/// C2S: forward the game's bytes and, on the presence SUBSCRIBE, feed synthetic
/// friend presence into the S2C writer (initial batch after a short delay, then
/// refreshed so edits and expiry are picked up).
async fn pump_c2s_inject<R, W>(mut from: R, mut to: W, host: String, inj_tx: tokio::sync::mpsc::Sender<Vec<u8>>) -> std::io::Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut reader = FrameReader::default();
    let mut buf = vec![0u8; 16 * 1024];
    let mut sub: Option<SubInfo> = None;
    let mut next: Option<tokio::time::Instant> = None;
    loop {
        let deadline = next.unwrap_or_else(tokio::time::Instant::now);
        tokio::select! {
            r = from.read(&mut buf) => {
                let n = r?;
                if n == 0 {
                    let _ = to.shutdown().await;
                    return Ok(());
                }
                for (op, payload) in reader.feed(&buf[..n]) {
                    record(&host, "C2S", op, &payload);
                    if op == 1 {
                        if let Some(info) = parse_subscribe(&payload) {
                            let fakes = crate::fake_friends::load().len();
                            crate::applog::event(&format!(
                                "epic live connection: presence subscribed -> injecting {fakes} fake friend(s)"
                            ));
                            sub = Some(info);
                            next = Some(tokio::time::Instant::now() + std::time::Duration::from_millis(1500));
                        }
                    }
                }
                to.write_all(&buf[..n]).await?;
            }
            _ = tokio::time::sleep_until(deadline), if next.is_some() => {
                if let Some(info) = &sub {
                    for frame in fake_presence_frames(info) {
                        if inj_tx.send(frame).await.is_err() {
                            return Ok(());
                        }
                    }
                }
                next = Some(tokio::time::Instant::now() + std::time::Duration::from_secs(RESEND_SECS));
            }
        }
    }
}

/// S2C: re-frame each complete upstream message (so injected frames can never
/// split a real one) and splice in synthetic frames from the C2S side.
async fn pump_s2c_inject<R, W>(mut from: R, mut to: W, host: String, mut inj_rx: tokio::sync::mpsc::Receiver<Vec<u8>>) -> std::io::Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut reader = FrameReader::default();
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        tokio::select! {
            r = from.read(&mut buf) => {
                let n = r?;
                if n == 0 {
                    let _ = to.shutdown().await;
                    return Ok(());
                }
                for (op, payload) in reader.feed(&buf[..n]) {
                    record(&host, "S2C", op, &payload);
                    to.write_all(&encode_frame(op, &payload)).await?;
                }
            }
            frame = inj_rx.recv() => {
                if let Some(frame) = frame {
                    to.write_all(&frame).await?;
                }
            }
        }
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
    if host == HOST {
        let (inj_tx, inj_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(128);
        tokio::select! {
            _ = pump_c2s_inject(cr, uw, host.clone(), inj_tx) => {}
            _ = pump_s2c_inject(ur, cw, host, inj_rx) => {}
        }
    } else {
        tokio::select! {
            _ = pump(cr, uw, host.clone(), "C2S") => {}
            _ = pump(ur, cw, host, "S2C") => {}
        }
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
    fn parses_presence_subscribe_and_builds_update() {
        let payload = b"SUBSCRIBE\nauthorization:Bearer x\nid:sub-eas-1\ndestination:deploymentId/ns1/epicAccountId/local1\nreceipt:sub-0-conn-1\n\n";
        let sub = parse_subscribe(payload).expect("subscribe");
        assert_eq!(sub.id, "sub-eas-1");
        assert_eq!(sub.ns, "ns1");
        assert_eq!(sub.conn, "conn-1");
        let f = crate::fake_friends::FakeFriend {
            account_id: "abc".into(),
            note: String::new(),
            status: "online".into(),
            in_game: true,
            activity: "Ranked".into(),
        };
        let frame = presence_frame(&sub, &f, 123);
        assert_eq!(frame[0], 0x82);
        let text = String::from_utf8_lossy(&frame);
        assert!(text.contains("presence.v1.UPDATE"));
        assert!(text.contains("\"accountId\":\"abc\""));
        assert!(text.contains("subscription:sub-eas-1"));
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
