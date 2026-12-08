/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::sync::RwLock;

use aes::Aes256;
use cbc::{Decryptor, Encryptor};
use cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use hmac::{Hmac, Mac};
use sha2::Sha256;

type Aes256CbcDec = Decryptor<Aes256>;
type Aes256CbcEnc = Encryptor<Aes256>;

/// How many recently seen reservation keys to keep trying per datagram.
const MAX_CRYPTO_CANDIDATES: usize = 4;

/// How long the previous match's game socket is fenced off after a new
/// reservation. The old connection is torn down within the join countdown.
const STALE_CLIENT_WINDOW: Duration = Duration::from_secs(15);

/// Modern Rocket League UDP Match Security Session Keys
#[derive(Clone, Debug)]
pub struct ReservationCrypto {
    pub aes_key: [u8; 32],
    pub aes_iv: [u8; 16],
    /// Present in the reservation payload; the current match protocol does not
    /// append a MAC to each datagram, so this is retained for diagnostics only.
    pub hmac_key: [u8; 32],
}

impl ReservationCrypto {
    pub fn new(aes_key: [u8; 32], aes_iv: [u8; 16], hmac_key: [u8; 32]) -> Self {
        Self {
            aes_key,
            aes_iv,
            hmac_key,
        }
    }
}

/// Shared state for the UDP Match Proxy.
struct ProxyState {
    /// Local UDP port Rocket League connects to (e.g. 127.0.0.1:local_port).
    local_port: AtomicU16,
    /// Real game server address parsed from AddReservationMessage.
    target_server: RwLock<Option<SocketAddr>>,
    /// Learned endpoint of the local Rocket League client.
    client_endpoint: RwLock<Option<SocketAddr>>,
    /// Game socket of the previous match, still draining after a new
    /// reservation switched the upstream target.
    stale_client: RwLock<Option<StaleClient>>,
    /// Candidate AES-256-CBC session keys parsed from reservations. PsyNet can
    /// re-issue a reservation with a fresh key that the match never uses, so we
    /// keep a few and use whichever one actually decrypts the datagram.
    active_crypto: RwLock<Vec<ReservationCrypto>>,
    /// Whether the proxy is active.
    running: AtomicBool,
    /// Whether each forwarding task is still alive. On Windows a transient
    /// WSAECONNRESET (10054) when the game closes its UDP socket at the end of
    /// a match used to `break` the C2S loop and silently kill the proxy, while
    /// `running` stayed true — so every later match connected to a dead port.
    c2s_alive: AtomicBool,
    s2c_alive: AtomicBool,
}

#[derive(Clone, Copy, Debug)]
struct StaleClient {
    addr: SocketAddr,
    since: Instant,
}

/// A second switch before the new game socket speaks keeps the earlier fence.
fn next_stale_client(
    previous: Option<SocketAddr>,
    current: Option<StaleClient>,
    now: Instant,
) -> Option<StaleClient> {
    previous.map(|addr| StaleClient { addr, since: now }).or(current)
}

/// Only the server of the active reservation may talk to the game. A previous
/// match server still uses the old session key; the client fails to decrypt it,
/// blocks the proxy address and the join times out with Error 71.
fn is_from_active_server(from: SocketAddr, target: Option<SocketAddr>) -> bool {
    target == Some(from)
}

/// Whether a C2S datagram comes from the previous match's game socket and must
/// not reach the new server. A packet signed with the newest reservation key is
/// let through, which covers the OS handing the new socket the same port.
fn is_stale_client_packet(
    src: SocketAddr,
    stale: Option<StaleClient>,
    now: Instant,
    packet: &[u8],
    cryptos: &[ReservationCrypto],
) -> bool {
    let Some(stale) = stale else { return false };
    if stale.addr != src || now.duration_since(stale.since) >= STALE_CLIENT_WINDOW {
        return false;
    }
    !cryptos.first().is_some_and(|newest| {
        decrypt_datagram_payload(packet, std::slice::from_ref(newest))
            .is_some_and(|payload| verify_hmac(&payload, newest))
    })
}

static PROXY_STATE: once_cell_or_lazy::LazyState = once_cell_or_lazy::LazyState::new();

/// One captured match datagram. `payload` is decrypted plaintext when
/// `decrypted` is true, otherwise the raw bytes that crossed the wire.
#[derive(Clone, Debug)]
pub struct UdpCaptureEntry {
    pub timestamp: String,
    pub direction: String,
    pub endpoint: String,
    pub encrypted: bool,
    pub decrypted: bool,
    pub payload: Vec<u8>,
    /// Exact bytes that crossed the wire (before decrypt). Kept so we can
    /// brute-force HMAC variants offline; `payload` is the decrypted view.
    pub raw_wire: Vec<u8>,
}

const MAX_UDP_CAPTURE_PACKETS: usize = 4096;
const MAX_UDP_CAPTURE_BYTES: usize = 64 * 1024 * 1024;

static UDP_CAPTURE: std::sync::Mutex<Option<std::collections::VecDeque<UdpCaptureEntry>>> =
    std::sync::Mutex::new(None);
static UDP_CAPTURE_BYTES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub fn record_udp_capture(
    direction: &str,
    endpoint: &str,
    encrypted: bool,
    decrypted: bool,
    payload: &[u8],
    raw_wire: &[u8],
) {
    let entry = UdpCaptureEntry {
        timestamp: chrono::Utc::now().to_rfc3339(),
        direction: direction.to_string(),
        endpoint: endpoint.to_string(),
        encrypted,
        decrypted,
        payload: payload.to_vec(),
        raw_wire: raw_wire.to_vec(),
    };
    record_join_capture(&entry);

    if let Ok(mut lock) = UDP_CAPTURE.lock() {
        let deque = lock.get_or_insert_with(|| std::collections::VecDeque::with_capacity(1024));
        let mut total = UDP_CAPTURE_BYTES.load(Ordering::Relaxed);
        while !deque.is_empty()
            && (deque.len() >= MAX_UDP_CAPTURE_PACKETS
                || total.saturating_add(payload.len()) > MAX_UDP_CAPTURE_BYTES)
        {
            if let Some(old) = deque.pop_front() {
                total = total.saturating_sub(old.payload.len());
            }
        }
        total = total.saturating_add(payload.len());
        deque.push_back(entry);
        UDP_CAPTURE_BYTES.store(total, Ordering::Relaxed);
    }
}

/// The first datagrams of the current match, kept even after the rolling
/// capture above has dropped them. Join-time RPCs (loadout, title, team)
/// are sent once in this window and are otherwise lost within seconds.
const MAX_JOIN_CAPTURE_PACKETS: usize = 3000;

static JOIN_CAPTURE: std::sync::Mutex<Vec<UdpCaptureEntry>> = std::sync::Mutex::new(Vec::new());

fn record_join_capture(entry: &UdpCaptureEntry) {
    if let Ok(mut join) = JOIN_CAPTURE.lock() {
        if join.len() < MAX_JOIN_CAPTURE_PACKETS {
            join.push(entry.clone());
        }
    }
}

/// Start a new join window; called when the match server changes.
fn reset_join_capture() {
    if let Ok(mut join) = JOIN_CAPTURE.lock() {
        join.clear();
    }
}

pub fn get_join_capture() -> Vec<UdpCaptureEntry> {
    JOIN_CAPTURE.lock().map(|j| j.clone()).unwrap_or_default()
}

pub fn get_udp_capture() -> Vec<UdpCaptureEntry> {
    if let Ok(lock) = UDP_CAPTURE.lock() {
        if let Some(deque) = lock.as_ref() {
            return deque.iter().cloned().collect();
        }
    }
    Vec::new()
}

pub fn clear_udp_capture() {
    if let Ok(mut lock) = UDP_CAPTURE.lock() {
        if let Some(deque) = lock.as_mut() {
            deque.clear();
        }
    }
    UDP_CAPTURE_BYTES.store(0, Ordering::Relaxed);
}

mod once_cell_or_lazy {
    use super::*;
    use std::sync::OnceLock;

    pub struct LazyState {
        inner: OnceLock<Arc<ProxyState>>,
    }

    impl LazyState {
        pub const fn new() -> Self {
            Self {
                inner: OnceLock::new(),
            }
        }

        pub fn get(&self) -> Arc<ProxyState> {
            self.inner
                .get_or_init(|| {
                    Arc::new(ProxyState {
                        local_port: AtomicU16::new(0),
                        target_server: RwLock::new(None),
                        client_endpoint: RwLock::new(None),
                        stale_client: RwLock::new(None),
                        active_crypto: RwLock::new(Vec::new()),
                        running: AtomicBool::new(false),
                        c2s_alive: AtomicBool::new(false),
                        s2c_alive: AtomicBool::new(false),
                    })
                })
                .clone()
        }
    }
}

/// Start or ensure the UDP proxy is running, returning the local bound port.
pub async fn ensure_udp_proxy() -> Result<u16, String> {
    let state = PROXY_STATE.get();

    let current_port = state.local_port.load(Ordering::SeqCst);
    let both_alive = state.c2s_alive.load(Ordering::SeqCst)
        && state.s2c_alive.load(Ordering::SeqCst);
    if current_port > 0 && state.running.load(Ordering::SeqCst) && both_alive {
        return Ok(current_port);
    }
    if current_port > 0 && !both_alive {
        crate::applog::event(
            "udp_proxy: forwarding task died, restarting proxy on a fresh port",
        );
    }

    // Bind local client-facing socket to 127.0.0.1 (ephemeral port)
    let client_sock = UdpSocket::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to bind local UDP proxy socket: {e}"))?;

    let bound_addr = client_sock
        .local_addr()
        .map_err(|e| format!("Failed to get local UDP proxy address: {e}"))?;
    let bound_port = bound_addr.port();

    // Bind upstream server-facing socket to 0.0.0.0 (routable out to internet)
    let upstream_sock = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("Failed to bind upstream UDP proxy socket: {e}"))?;

    state.local_port.store(bound_port, Ordering::SeqCst);
    state.running.store(true, Ordering::SeqCst);
    state.c2s_alive.store(true, Ordering::SeqCst);
    state.s2c_alive.store(true, Ordering::SeqCst);

    let client_sock = Arc::new(client_sock);
    let upstream_sock = Arc::new(upstream_sock);

    crate::applog::event(&format!(
        "udp_proxy: started Rocket League match UDP proxy on 127.0.0.1:{bound_port}"
    ));

    // The relay only forwards, rewrites the login name and records traffic.
    let state_c2s = state.clone();
    let cs_c2s = client_sock.clone();
    let us_c2s = upstream_sock.clone();

    tokio::spawn(async move {
        let mut buf = vec![0u8; 65535];
        while state_c2s.running.load(Ordering::Relaxed) {
            match cs_c2s.recv_from(&mut buf).await {
                Ok((len, src)) => {
                    let stale = *state_c2s.stale_client.read().await;
                    if stale.is_some() {
                        let cryptos = state_c2s.active_crypto.read().await.clone();
                        if is_stale_client_packet(src, stale, Instant::now(), &buf[..len], &cryptos) {
                            continue;
                        }
                    }
                    *state_c2s.client_endpoint.write().await = Some(src);

                    let Some(target) = *state_c2s.target_server.read().await else {
                        continue;
                    };
                    let cryptos = state_c2s.active_crypto.read().await.clone();
                    let encrypted = !cryptos.is_empty();
                    let original = &buf[..len];

                    let (final_buf, plaintext, was_patched) = if encrypted {
                        process_c2s_encrypted_datagram(original, &cryptos)
                    } else {
                        match active_spoof_name()
                            .and_then(|name| crate::bitpatch::repoint_c2s_name(original, &name))
                        {
                            Some(patched) => (patched, None, true),
                            None => (original.to_vec(), None, false),
                        }
                    };

                    let captured: &[u8] = plaintext.as_deref().unwrap_or(&final_buf);
                    record_udp_capture(
                        "C2S",
                        &format!("{target}"),
                        encrypted,
                        plaintext.is_some(),
                        captured,
                        original,
                    );
                    if was_patched {
                        let (summary, decoded_info) = decode_udp_packet_summary(captured, true);
                        crate::proxy::record_network_event(
                            "UDP",
                            "OUTBOUND",
                            &format!("{target}"),
                            "C2S_PATCHED",
                            &summary,
                            &decoded_info,
                            true,
                        );
                    }

                    let _ = us_c2s.send_to(&final_buf, target).await;
                }
                Err(e) => {
                    // WSAECONNRESET (10054) is routine when the game closes its
                    // socket at match end; only a hard error kills the task, and
                    // the next reservation then rebinds a fresh proxy.
                    crate::applog::event(&format!("udp_proxy: client recv error: {e}"));
                    if is_transient_recv_error(&e) {
                        continue;
                    }
                    state_c2s.c2s_alive.store(false, Ordering::SeqCst);
                    state_c2s.running.store(false, Ordering::SeqCst);
                    break;
                }
            }
        }
    });

    let state_s2c = state.clone();
    let cs_s2c = client_sock.clone();
    let us_s2c = upstream_sock.clone();

    tokio::spawn(async move {
        let mut buf = vec![0u8; 65535];
        while state_s2c.running.load(Ordering::Relaxed) {
            match us_s2c.recv_from(&mut buf).await {
                Ok((len, from_server)) => {
                    let target = *state_s2c.target_server.read().await;
                    if !is_from_active_server(from_server, target) {
                        continue;
                    }
                    let original = &buf[..len];
                    let cryptos = state_s2c.active_crypto.read().await.clone();
                    let encrypted = !cryptos.is_empty();
                    let plaintext = if encrypted {
                        decrypt_datagram_payload(original, &cryptos)
                    } else {
                        Some(original.to_vec())
                    };
                    record_udp_capture(
                        "S2C",
                        &format!("{from_server}"),
                        encrypted,
                        plaintext.is_some(),
                        plaintext.as_deref().unwrap_or(original),
                        original,
                    );

                    if let Some(client) = *state_s2c.client_endpoint.read().await {
                        let _ = cs_s2c.send_to(original, client).await;
                    }
                }
                Err(e) => {
                    crate::applog::event(&format!("udp_proxy: upstream recv error: {e}"));
                    if is_transient_recv_error(&e) {
                        continue;
                    }
                    state_s2c.s2c_alive.store(false, Ordering::SeqCst);
                    state_s2c.running.store(false, Ordering::SeqCst);
                    break;
                }
            }
        }
    });

    Ok(bound_port)
}

fn is_transient_recv_error(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        std::io::ErrorKind::WouldBlock
            | std::io::ErrorKind::TimedOut
            | std::io::ErrorKind::Interrupted
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::ConnectionRefused
    )
}

/// The display name to put in the C2S login URL, if a name spoof is active.
fn active_spoof_name() -> Option<String> {
    let cfg = crate::psynet::load_active_spoof_from_disk()?;
    let name = match cfg.name_spoof {
        Some(ns) if ns.enabled => ns.display_name,
        Some(_) => return None,
        None => cfg.custom_name,
    };
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Set active match reservation target address.
/// Parses IPv4/IPv6 address or resolves hostname.
pub async fn set_active_reservation(target_addr_str: &str) -> Result<u16, String> {
    set_active_reservation_with_crypto(target_addr_str, None).await
}

/// Set active match reservation target address with modern AES-256-CBC and HMAC-SHA256 session keys.
pub async fn set_active_reservation_with_crypto(
    target_addr_str: &str,
    crypto: Option<ReservationCrypto>,
) -> Result<u16, String> {
    let proxy_port = ensure_udp_proxy().await?;
    let state = PROXY_STATE.get();

    let clean = target_addr_str
        .trim()
        .trim_start_matches("udp://")
        .trim_start_matches("http://")
        .trim_start_matches("https://");
    let host_port = clean
        .split('?')
        .next()
        .unwrap_or(clean)
        .split('/')
        .next()
        .unwrap_or(clean)
        .trim();

    // Resolve address
    let resolved: SocketAddr = match host_port.parse() {
        Ok(sa) => sa,
        Err(_) => {
            // Try resolving via tokio
            let addrs = tokio::net::lookup_host(host_port)
                .await
                .map_err(|e| format!("Failed to resolve target server '{host_port}': {e}"))?;
            let mut found = None;
            for addr in addrs {
                found = Some(addr);
                break;
            }
            found.ok_or_else(|| format!("Could not resolve host: {host_port}"))?
        }
    };

    let target_changed = {
        let mut target_lock = state.target_server.write().await;
        let changed = *target_lock != Some(resolved);
        *target_lock = Some(resolved);
        changed
    };
    if target_changed {
        reset_join_capture();
        let previous = state.client_endpoint.write().await.take();
        let mut stale = state.stale_client.write().await;
        *stale = next_stale_client(previous, *stale, Instant::now());
    }
    {
        let mut crypto_lock = state.active_crypto.write().await;
        match crypto.clone() {
            // A reservation without keys means the match stream is plaintext.
            None => crypto_lock.clear(),
            Some(crypto) => {
                crypto_lock.retain(|existing| {
                    existing.aes_key != crypto.aes_key || existing.aes_iv != crypto.aes_iv
                });
                crypto_lock.insert(0, crypto);
                crypto_lock.truncate(MAX_CRYPTO_CANDIDATES);
            }
        }
    }

    let crypto_mode = {
        let crypto_lock = state.active_crypto.read().await;
        if crypto_lock.is_empty() {
            "Plaintext Passthrough".to_string()
        } else {
            format!(
                "AES-256-CBC ({} candidate key{})",
                crypto_lock.len(),
                if crypto_lock.len() == 1 { "" } else { "s" }
            )
        }
    };
    crate::proxy::record_network_event(
        "UDP",
        "LOOPBACK",
        &format!("{resolved}"),
        "RESERVATION",
        &format!("Active Match Server Rerouted -> 127.0.0.1:{proxy_port}"),
        &format!(
            "Target Upstream Match Server: {resolved}\nLocal Bound UDP Port: {proxy_port}\nCrypto Mode: {crypto_mode}"
        ),
        true,
    );

    Ok(proxy_port)
}

/// UDP packet decrypt & rewrite routine:
/// 1. Decrypt the AES-256-CBC datagram (whole datagram, PKCS#7 padded) using
///    whichever reservation key actually decrypts it
/// 2. Strip the 32-byte HMAC-SHA256 trailer
/// 3. Patch `?Name=` UE login bunch if spoofing
/// 4. Recompute HMAC-SHA256 over the modified bunch and append it
/// 5. Re-encrypt with the same key
pub fn process_c2s_encrypted_datagram(
    packet: &[u8],
    cryptos: &[ReservationCrypto],
) -> (Vec<u8>, Option<Vec<u8>>, bool) {
    let (payload, crypto) = match decrypt_datagram_with_candidates(packet, cryptos) {
        Some(found) => found,
        None => return (packet.to_vec(), None, false),
    };

    // Check if packet has an HMAC trailer (32 bytes)
    let has_hmac = payload.len() >= 32 && verify_hmac(&payload, crypto);
    let bunch_slice = if has_hmac {
        &payload[..payload.len() - 32]
    } else {
        payload.as_slice()
    };
    let bunch_orig = bunch_slice.to_vec();

    // Patch the bunch if name spoofing is active.
    let mut bunch = bunch_orig.clone();
    let mut was_patched = false;

    if let Some(name) = active_spoof_name() {
        if let Some(patched) = crate::bitpatch::repoint_c2s_name(&bunch_orig, &name) {
            crate::applog::event(&format!(
                "udp_proxy: repointed C2S login name to '{}' ({} -> {} bytes)",
                name,
                bunch_orig.len(),
                patched.len()
            ));
            bunch = patched;
            was_patched = true;
        }
    }

    if !was_patched {
        return (packet.to_vec(), Some(payload), false);
    }

    let to_encrypt = if has_hmac {
        let Some(resigned) = resign_datagram(&bunch, crypto) else {
            crate::applog::event("udp_proxy: could not re-sign bunch (bad HMAC key)");
            return (packet.to_vec(), Some(payload), false);
        };
        resigned
    } else {
        bunch
    };

    match encrypt_datagram_payload(&to_encrypt, crypto) {
        (encrypted, true) => (encrypted, Some(to_encrypt), true),
        _ => (packet.to_vec(), Some(payload), false),
    }
}

/// Try each known reservation key against a datagram. The first key whose
/// PKCS#7 padding validates wins; this tolerates PsyNet issuing a fresh (unused)
/// reservation key for the same match.
fn decrypt_datagram_with_candidates<'a>(
    packet: &[u8],
    cryptos: &'a [ReservationCrypto],
) -> Option<(Vec<u8>, &'a ReservationCrypto)> {
    if cryptos.is_empty() || packet.len() < 16 || packet.len() % 16 != 0 {
        return None;
    }
    for crypto in cryptos {
        let decryptor = match Aes256CbcDec::new_from_slices(&crypto.aes_key, &crypto.aes_iv) {
            Ok(d) => d,
            Err(_) => continue,
        };
        let mut dec_buf = packet.to_vec();
        if let Ok(pt) = decryptor.decrypt_padded_mut::<Pkcs7>(&mut dec_buf) {
            return Some((pt.to_vec(), crypto));
        }
    }
    None
}

/// Decrypt an encrypted datagram and return the plaintext bunch payload.
pub fn decrypt_datagram_payload(packet: &[u8], cryptos: &[ReservationCrypto]) -> Option<Vec<u8>> {
    decrypt_datagram_with_candidates(packet, cryptos).map(|(plaintext, _)| plaintext)
}

/// Encrypt a plaintext payload into a match datagram: AES-256-CBC with PKCS#7
/// padding over the whole datagram. The current Rocket League protocol does not
/// append a MAC, so there is no appearing/disappearing 32-byte trailer.
/// Verify the 32-byte HMAC-SHA256 trailer over the bunch plaintext.
pub fn verify_hmac(payload: &[u8], crypto: &ReservationCrypto) -> bool {
    if payload.len() < 32 {
        return false;
    }
    let (bunch, tag) = payload.split_at(payload.len() - 32);
    match Hmac::<Sha256>::new_from_slice(&crypto.hmac_key) {
        Ok(mut mac) => {
            mac.update(bunch);
            mac.verify_slice(tag).is_ok()
        }
        Err(_) => false,
    }
}

/// Append a fresh HMAC-SHA256 trailer over the bunch plaintext. The returned
/// buffer is ready for AES-CBC + PKCS#7 encryption.
pub fn resign_datagram(payload: &[u8], crypto: &ReservationCrypto) -> Option<Vec<u8>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(&crypto.hmac_key).ok()?;
    mac.update(payload);
    let mut out = payload.to_vec();
    out.extend_from_slice(&mac.finalize().into_bytes());
    Some(out)
}

pub fn encrypt_datagram_payload(payload: &[u8], crypto: &ReservationCrypto) -> (Vec<u8>, bool) {
    let encryptor = match Aes256CbcEnc::new_from_slices(&crypto.aes_key, &crypto.aes_iv) {
        Ok(e) => e,
        Err(_) => return (Vec::new(), false),
    };

    let data_len = payload.len();
    let mut enc_buf = vec![0u8; data_len + 16];
    enc_buf[..data_len].copy_from_slice(payload);

    match encryptor.encrypt_padded_mut::<Pkcs7>(&mut enc_buf, data_len) {
        Ok(ct) => (ct.to_vec(), true),
        Err(_) => (Vec::new(), false),
    }
}

/// Format bytes as a clean, aligned Wireshark/Hex-view table (hex bytes on left, ASCII on right)
pub fn format_payload_hexdump(data: &[u8], max_bytes: usize) -> String {
    let slice = if data.len() > max_bytes {
        &data[..max_bytes]
    } else {
        data
    };
    let mut out = String::new();
    for (i, chunk) in slice.chunks(16).enumerate() {
        let offset = i * 16;
        let mut hex_part = String::new();
        let mut ascii_part = String::new();
        for (j, &b) in chunk.iter().enumerate() {
            hex_part.push_str(&format!("{b:02x} "));
            if j == 7 {
                hex_part.push(' ');
            }
            if b >= 0x20 && b <= 0x7e {
                ascii_part.push(b as char);
            } else {
                ascii_part.push('.');
            }
        }
        let padding = 16 - chunk.len();
        if padding > 0 {
            for j in 0..padding {
                hex_part.push_str("   ");
                if chunk.len() + j == 7 {
                    hex_part.push(' ');
                }
            }
        }
        out.push_str(&format!("{offset:04x}   {hex_part:<49}  |{ascii_part}|\n"));
    }
    if data.len() > max_bytes {
        out.push_str(&format!("... [{} more bytes truncated]\n", data.len() - max_bytes));
    }
    out
}

/// Decode an Unreal Engine 3 UDP datagram into human-readable details and structure.
pub fn decode_udp_packet_summary(buf: &[u8], is_c2s: bool) -> (String, String) {
    if buf.is_empty() {
        return ("Empty UDP Datagram".to_string(), "0 bytes".to_string());
    }

    let len = buf.len();
    // In UE3, packets typically contain sequence numbers and bit-packed bunches.
    // Scan unshifted and shifted needle matches for known Control channel strings:
    let needles: &[(&[u8], &str)] = &[
        (b"?Name=", "NMT_Login (Player Login Bunch)"),
        (b"?Reservation=", "NMT_Login (Reservation Parameter)"),
        (b"NMT_Hello", "NMT_Hello (Handshake Init)"),
        (b"NMT_Challenge", "NMT_Challenge (Handshake Nonce)"),
        (b"NMT_Welcome", "NMT_Welcome (Map Spawn Welcome)"),
        (b"NMT_Netspeed", "NMT_Netspeed (Bandwidth Rate)"),
        (b"NMT_Failure", "NMT_Failure (Connection Error)"),
    ];

    let mut detected_type = if is_c2s { "C2S Bunch Stream (Input / Cmds)" } else { "S2C Bunch Stream (State / Physics)" };
    let mut details = format!("Direction: {}\nLength: {} bytes\n", if is_c2s { "Client -> Game Server" } else { "Game Server -> Client" }, len);

    // Scan for needles across bit-shifts [0..8]
    for &(needle, desc) in needles {
        let nlen = needle.len();
        for shift in 0..8 {
            let mut found = false;
            if shift == 0 {
                if buf.windows(nlen).any(|w| w == needle) {
                    found = true;
                }
            } else if len > 1 {
                for i in 0..len - 1 {
                    let mut matched = true;
                    for (b_idx, &nb) in needle.iter().enumerate() {
                        let c_idx = i + b_idx;
                        if c_idx + 1 >= len {
                            matched = false;
                            break;
                        }
                        let unshifted_byte = (buf[c_idx] >> shift) | (buf[c_idx + 1] << (8 - shift));
                        if unshifted_byte != nb {
                            matched = false;
                            break;
                        }
                    }
                    if matched {
                        found = true;
                        break;
                    }
                }
            }
            if found {
                detected_type = desc;
                details.push_str(&format!("Matched Protocol Message: {desc} (shift={shift})\n"));
                break;
            }
        }
    }

    // Full aligned hex dump of the payload (up to 2048 bytes)
    details.push_str("\nPayload Hexdump:\n");
    details.push_str(&format_payload_hexdump(buf, 2048));

    let summary = format!("{detected_type} ({len} bytes)");
    (summary, details)
}

/// Get current bound local UDP proxy port if running.
pub fn get_local_port() -> Option<u16> {
    let state = PROXY_STATE.get();
    let p = state.local_port.load(Ordering::SeqCst);
    if p > 0 && state.running.load(Ordering::SeqCst) {
        Some(p)
    } else {
        None
    }
}

#[cfg(test)]
#[path = "../local_tests/udp_proxy/tests.rs"]
mod tests;
