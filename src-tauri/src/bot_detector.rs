use std::sync::Mutex;
use tokio::sync::oneshot;
use reqwest::header;

static BOT_CHECK_TX: Mutex<Option<oneshot::Sender<bool>>> = Mutex::new(None);

/// Called from proxy.rs when a ReservationsReadyMessage arrives.
/// Emits `bot-lobby` to the hidden TRN window, holds for up to 3s, returns true = bot detected.
pub async fn hold_and_check(player_ids: Vec<String>) -> bool {
    let app = match crate::proxy::get_app_handle() {
        Some(h) => h,
        None => return false,
    };

    let (tx, rx) = oneshot::channel::<bool>();
    {
        let mut lock = BOT_CHECK_TX.lock().unwrap();
        *lock = Some(tx);
    }

    let _ = app.emit("bot-lobby", &player_ids);

    match tokio::time::timeout(std::time::Duration::from_secs(3), rx).await {
        Ok(Ok(detected)) => detected,
        _ => {
            // timeout or channel dropped → fail open
            let mut lock = BOT_CHECK_TX.lock().unwrap();
            *lock = None;
            false
        }
    }
}

/// Proxies a TRN API call through Rust to avoid CORS restrictions in WebView2.
#[tauri::command]
pub async fn fetch_trn(api_url: String, api_key: String, platform: String, username: String) -> Result<serde_json::Value, String> {
    let url = format!("{}/{}/{}", api_url.trim_end_matches('/'), platform, username);
    let client = reqwest::Client::new();
    let resp = client
        .get(&url)
        .header(header::USER_AGENT, "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
        .header("TRN-Api-Key", &api_key)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    resp.json::<serde_json::Value>().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn resolve_bot_check(detected: bool) {
    let mut lock = BOT_CHECK_TX.lock().unwrap();
    if let Some(tx) = lock.take() {
        let _ = tx.send(detected);
    }
}

#[tauri::command]
pub fn log_bot_player(player_id: String, score: f64, platform: String, username: String) {
    let app = match crate::proxy::get_app_handle() {
        Some(h) => h,
        None => return,
    };
    if let Ok(data_dir) = app.path().app_data_dir() {
        let log_path = data_dir.join("bot_log.jsonl");
        let entry = format!(
            "{{\"player_id\":\"{}\",\"platform\":\"{}\",\"username\":\"{}\",\"score\":{:.1},\"ts\":{}}}\n",
            player_id.replace('"', ""),
            platform.replace('"', ""),
            username.replace('"', ""),
            score,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs()
        );
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log_path) {
            let _ = f.write_all(entry.as_bytes());
        }
    }
}
