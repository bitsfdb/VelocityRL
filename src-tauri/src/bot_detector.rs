/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 * 
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
use std::sync::Mutex;
use tokio::sync::oneshot;
use reqwest::header;
use tauri::{Emitter, Manager};

static BOT_CHECK_TX: Mutex<Option<oneshot::Sender<bool>>> = Mutex::new(None);

/// `Epic|<account id>|0` or `Steam|<steam64>|0`, as the game names a player.
fn lobby_player(entry: &str) -> Option<(&'static str, &str)> {
    let mut parts = entry.split('|');
    let platform = if parts.next()?.eq_ignore_ascii_case("steam") { "steam" } else { "epic" };
    parts.next().filter(|id| !id.is_empty()).map(|id| (platform, id))
}

/// Looks everyone up at once, answers the waiting match, then notes the bots.
async fn check_lobby(app: tauri::AppHandle, player_ids: Vec<String>) {
    let lookups = player_ids.iter().map(|entry| {
        let app = app.clone();
        async move {
            let (platform, id) = lobby_player(entry)?;
            let check = bot_check_player(app, platform.to_string(), id.to_string()).await.ok()?;
            Some((entry.clone(), check))
        }
    });
    let results: Vec<_> = futures_util::future::join_all(lookups).await.into_iter().flatten().collect();
    let top = results.iter().map(|(_, c)| c.score).fold(0.0, f64::max);
    resolve_bot_check(top >= BOT_THRESHOLD, Some(top));
    for (entry, check) in results {
        if check.score >= BOT_THRESHOLD {
            log_bot_player(entry, check.score, check.platform.clone(), check.handle.clone());
        }
    }
}

/// Called from proxy.rs when a ReservationsReadyMessage arrives.
/// Scores everyone in the lobby, holds for up to 3s, returns true = bot detected.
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

    tauri::async_runtime::spawn(check_lobby(app, player_ids));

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
pub fn resolve_bot_check(detected: bool, score: Option<f64>) {
    let tx = BOT_CHECK_TX.lock().unwrap().take();
    // Only an answer that arrives in time drops the match, so only then is the player told.
    if let Some(tx) = tx {
        if tx.send(detected).is_ok() && detected {
            let body = match score {
                Some(s) if s.is_finite() => format!("Match skipped: a player's bot score was too high ({s:.1}/10)."),
                _ => "Match skipped: a player's bot score was too high.".to_string(),
            };
            crate::rlim_cfg::push_message("VelocityRL", &body);
        }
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

/// Newest-first entries from bot_log.jsonl (at most `limit`).
#[tauri::command]
pub fn get_bot_log(limit: Option<usize>) -> Vec<serde_json::Value> {
    let app = match crate::proxy::get_app_handle() {
        Some(h) => h,
        None => return Vec::new(),
    };
    let Ok(data_dir) = app.path().app_data_dir() else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(data_dir.join("bot_log.jsonl")) else { return Vec::new() };
    text.lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .take(limit.unwrap_or(50))
        .collect()
}

// ── Tracker lookup + scoring ────────────────────────────────────────────────
// The webview can't call Tracker directly (CORS only allows tracker.gg), so
// lookups go through Rust. Uses the public API that the TRN key belongs to.

/// Fallback when features.json has no usable apiUrl.
const TRN_PUBLIC_PROFILE: &str = "https://public-api.tracker.gg/v2/rocket-league/standard/profile";

/// (API key, profile URL) from features.json, cached after the first success.
static TRN_CONFIG: Mutex<Option<(String, String)>> = Mutex::new(None);

async fn trn_config(app: &tauri::AppHandle) -> Result<(String, String), String> {
    if let Some(c) = TRN_CONFIG.lock().unwrap().clone() {
        return Ok(c);
    }
    let feat = crate::features::get_features(app.clone()).await?;
    let key = feat.api_key.trim().to_string();
    if key.is_empty() {
        return Err("Tracker API key is not configured.".into());
    }
    // The old internal host (api.tracker.gg) is behind Cloudflare and refuses the app.
    let url = feat.api_url.trim().trim_end_matches('/').to_string();
    let url = if url.starts_with("https://") && !url.contains("//api.tracker.gg") { url } else { TRN_PUBLIC_PROFILE.to_string() };
    *TRN_CONFIG.lock().unwrap() = Some((key.clone(), url.clone()));
    Ok((key, url))
}

fn encode_path_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Logistic-regression bot model on standardized features: (name, mean, sd, weight).
/// Trained on GC1+ Tracker profiles only: 331 split-screen accounts (bots) vs 361 regular players.
const BOT_MODEL: [(&str, f64, f64, f64); 22] = [
    ("few_wins", 0.49421965317919075, 0.499966586474171, 1.50582169142066),
    ("log_wins", 7.0718979103970625, 2.088534059654838, -0.5665764926084894),
    ("oldest_peak_age", 10.865606936416185, 10.127118449975603, -0.6973315056099217),
    ("n_peaks", 8.023121387283236, 3.34128796811096, -0.16801134507888915),
    ("shot_acc", 48.61039732171637, 8.432913005084359, 0.22803253050734462),
    ("saves_per_win", 1.9304172339830739, 0.9256041298097124, -0.40279401286631433),
    ("goals_per_win", 3.1382785379578007, 0.943410628687624, -0.29583154141237505),
    ("season_reward", 3.417630057803468, 3.563281130932008, -0.9814848687031474),
    ("gap_1v1", 882.6979768786127, 404.77301831308966, 0.07468923896248926),
    ("mmr_per_logwin", 255.48079419311188, 74.59291440314033, 0.5092415311855685),
    ("recent_win_rate", 0.6553859176567334, 0.1932920458481767, -0.0964432544323657),
    ("mmr_gain_per_game", 3.5907762269217347, 14.880072723293273, -0.0791624306618933),
    ("recent_games", 100.8179190751445, 98.61121664825428, 0.0027609280353032167),
    ("has_recent", 0.9638728323699421, 0.18660652558013255, 0.22394936962365783),
    ("mvps_per_game", 0.34399623139579577, 0.20308381523064595, -0.026693643437219392),
    ("pg_goal_shot_ratio", 44.46346828587262, 10.614295076852923, 0.4498942769494451),
    ("goals_per_game", 2.1401276411969907, 1.3214194159068757, 0.2385784933824362),
    ("saves_per_game", 1.3441520577523602, 0.6206827538145366, -0.7878023266570441),
    ("shots_per_game", 4.501814889640995, 1.7986740005041064, 0.3978946037740908),
    ("pa_matches_log", 5.277871066791661, 2.0497877738136707, -0.17913104488780457),
    ("pageviews_log", 5.1926471517072565, 2.361374543822392, -0.2796459080802956),
    ("has_country", 0.25578034682080925, 0.4362989353654624, -0.26716670610696586),
];
const BOT_MODEL_INTERCEPT: f64 = -1.009292239832926;

#[derive(serde::Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BotCheck {
    /// 0-10 (model probability x 10). 0 for players below Grand Champion.
    pub score: f64,
    /// What the model says regardless of rank (score is 0 below GC).
    pub raw_score: f64,
    pub below_gc: bool,
    pub handle: String,
    pub platform: String,
    pub user_id: String,
    pub rank: String,
    pub mmr: i64,
    pub max_tier: i64,
    pub wins: f64,
    pub seasons_old: f64,
    pub shot_accuracy: f64,
    pub recent_win_rate: Option<f64>,
    pub recent_games: f64,
    pub mmr_gain_per_game: f64,
    pub mvps_per_game: f64,
    pub saves_per_game: f64,
    pub pageviews: f64,
}

fn num(v: Option<&serde_json::Value>) -> f64 {
    v.and_then(|x| x.as_f64()).unwrap_or(0.0)
}

fn stat_value(stats: &serde_json::Value, key: &str) -> Option<f64> {
    stats.get(key).and_then(|s| s.get("value")).and_then(|v| v.as_f64())
}

const TIER_NAMES: [&str; 23] = [
    "Unranked", "Bronze I", "Bronze II", "Bronze III", "Silver I", "Silver II", "Silver III",
    "Gold I", "Gold II", "Gold III", "Platinum I", "Platinum II", "Platinum III",
    "Diamond I", "Diamond II", "Diamond III", "Champion I", "Champion II", "Champion III",
    "Grand Champion I", "Grand Champion II", "Grand Champion III", "Supersonic Legend",
];

/// Features from the profile (/profile) and recent matches (/profile/.../sessions).
/// Mirrors the training script exactly; change both together.
fn bot_features(profile: &serde_json::Value, sessions: Option<&serde_json::Value>) -> Result<(std::collections::HashMap<&'static str, f64>, BotCheck), String> {
    use std::collections::HashMap;
    let d = profile.get("data").ok_or("Tracker returned no data.")?;
    let empty = Vec::new();
    let segs = d.get("segments").and_then(|s| s.as_array()).unwrap_or(&empty);
    let seg_type = |s: &serde_json::Value| s.get("type").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let cur = d.pointer("/metadata/currentSeason").and_then(|v| v.as_f64()).filter(|v| *v != 0.0).unwrap_or(38.0);
    let ov = segs.iter().find(|s| seg_type(s) == "overview").and_then(|s| s.get("stats")).ok_or("Tracker has no stats for this player.")?;
    let ovv = |k: &str| stat_value(ov, k).unwrap_or(0.0);
    let (wins, goals, saves) = (ovv("wins"), ovv("goals"), ovv("saves"));

    let mut rating: HashMap<i64, f64> = HashMap::new();
    let mut tier: HashMap<i64, i64> = HashMap::new();
    let mut peak_seasons: Vec<f64> = Vec::new();
    let mut n_peaks = 0.0;
    let mut pa_tot = 0.0;
    let mut pa_sum: HashMap<&'static str, f64> = HashMap::new();
    for s in segs {
        match seg_type(s).as_str() {
            "playlist" => {
                let pl = s.pointer("/attributes/playlistId").and_then(|v| v.as_i64()).unwrap_or(-1);
                let st = s.get("stats").cloned().unwrap_or_default();
                rating.insert(pl, stat_value(&st, "rating").unwrap_or(0.0));
                tier.insert(pl, stat_value(&st, "tier").unwrap_or(0.0) as i64);
            }
            "peak-rating" => {
                n_peaks += 1.0;
                if let Some(season) = s.pointer("/attributes/season").and_then(|v| v.as_f64()).filter(|v| *v != 0.0) {
                    peak_seasons.push(season);
                }
            }
            "playlistAverage" => {
                let st = s.get("stats").cloned().unwrap_or_default();
                let matches = stat_value(&st, "matches").unwrap_or(0.0);
                pa_tot += matches;
                for k in ["avgMVPsPerGame", "avgGoalsPerGame", "avgSavesPerGame", "avgShotsPerGame", "goalsShotsRatio"] {
                    *pa_sum.entry(k).or_insert(0.0) += stat_value(&st, k).unwrap_or(0.0) * matches;
                }
            }
            _ => {}
        }
    }
    let r = |pl: i64| rating.get(&pl).copied().unwrap_or(0.0);
    let (r1, r2, r3) = (r(10), r(11), r(13));
    let team = r2.max(r3);
    let max_tier = [10, 11, 13].iter().map(|p| tier.get(p).copied().unwrap_or(0)).max().unwrap_or(0);
    let oldest_peak_age = peak_seasons.iter().cloned().fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.min(v)))).map_or(0.0, |min| cur - min);
    let pa = |k: &str, default: f64| if pa_tot == 0.0 { default } else { (pa_sum.get(k).copied().unwrap_or(0.0) / pa_tot).max(0.0) };

    // Recent ranked matches.
    let (mut s_wins, mut s_games) = (0.0, 0.0);
    let mut by_pl: HashMap<String, Vec<(String, f64, f64)>> = HashMap::new();
    let items = sessions.and_then(|s| s.pointer("/data/items")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    for item in &items {
        for m in item.get("matches").and_then(|v| v.as_array()).cloned().unwrap_or_default() {
            let md = m.get("metadata").cloned().unwrap_or_default();
            let st = m.get("stats").cloned().unwrap_or_default();
            let pl = md.get("playlist").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if !matches!(pl.as_str(), "Ranked Duel 1v1" | "Ranked Doubles 2v2" | "Ranked Standard 3v3") {
                continue;
            }
            let grouped = md.get("isGrouped").and_then(|v| v.as_bool()).unwrap_or(false);
            let (n, w) = if grouped {
                (stat_value(&st, "matchesPlayed").unwrap_or(0.0), stat_value(&st, "wins"))
            } else {
                let res = md.get("result").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
                (1.0, match res.as_str() { "victory" => Some(1.0), "defeat" => Some(0.0), _ => None })
            };
            if n == 0.0 {
                continue;
            }
            if let Some(w) = w {
                s_wins += w;
                s_games += n;
            }
            if let Some(rt) = stat_value(&st, "rating") {
                let date = md.get("dateCollected").and_then(|v| v.as_str()).unwrap_or("").to_string();
                by_pl.entry(pl).or_default().push((date, rt, n));
            }
        }
    }
    let (mut gain, mut gain_n) = (0.0, 0.0);
    for rows in by_pl.values_mut() {
        rows.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2)));
        if rows.len() >= 2 {
            gain += rows[rows.len() - 1].1 - rows[0].1;
            gain_n += rows[1..].iter().map(|r| r.2).sum::<f64>();
        }
    }
    let win_rate = if s_games > 0.0 { (s_wins / s_games).clamp(0.0, 1.0) } else { 0.5 };
    let ui = d.get("userInfo");
    let pageviews = num(ui.and_then(|u| u.get("pageviews")));
    let has_country = ui.and_then(|u| u.get("countryCode")).and_then(|v| v.as_str()).map_or(false, |s| !s.is_empty());

    let mut f: HashMap<&'static str, f64> = HashMap::new();
    f.insert("few_wins", if wins < 1000.0 { 1.0 } else { 0.0 });
    f.insert("log_wins", wins.ln_1p());
    f.insert("oldest_peak_age", oldest_peak_age);
    f.insert("n_peaks", n_peaks);
    f.insert("shot_acc", ovv("goalShotRatio"));
    f.insert("saves_per_win", if wins != 0.0 { saves / wins } else { 0.0 });
    f.insert("goals_per_win", if wins != 0.0 { goals / wins } else { 0.0 });
    f.insert("season_reward", ovv("seasonRewardLevel"));
    f.insert("gap_1v1", if r1 != 0.0 { team - r1 } else { team });
    f.insert("mmr_per_logwin", team / wins.max(1.0).ln_1p());
    f.insert("recent_win_rate", win_rate);
    f.insert("mmr_gain_per_game", if gain_n != 0.0 { gain / gain_n } else { 0.0 });
    f.insert("recent_games", s_games);
    f.insert("has_recent", if s_games > 0.0 { 1.0 } else { 0.0 });
    f.insert("mvps_per_game", pa("avgMVPsPerGame", 0.3));
    f.insert("pg_goal_shot_ratio", pa("goalsShotsRatio", 40.0));
    f.insert("goals_per_game", pa("avgGoalsPerGame", 1.0));
    f.insert("saves_per_game", pa("avgSavesPerGame", 1.5));
    f.insert("shots_per_game", pa("avgShotsPerGame", 3.0));
    f.insert("pa_matches_log", pa_tot.ln_1p());
    f.insert("pageviews_log", pageviews.ln_1p());
    f.insert("has_country", if has_country { 1.0 } else { 0.0 });

    let best_pl = [10i64, 11, 13].into_iter().filter(|p| rating.contains_key(p)).max_by(|a, b| r(*a).total_cmp(&r(*b)));
    let info = d.get("platformInfo");
    let s = |k: &str| info.and_then(|i| i.get(k)).and_then(|v| v.as_str()).map(str::to_string);
    let check = BotCheck {
        handle: s("platformUserHandle").unwrap_or_default(),
        platform: s("platformSlug").unwrap_or_default(),
        user_id: s("platformUserId").unwrap_or_default(),
        rank: best_pl
            .map(|p| format!("{} {}", TIER_NAMES[tier.get(&p).copied().unwrap_or(0).clamp(0, 22) as usize], match p { 10 => "1v1", 11 => "2v2", _ => "3v3" }))
            .unwrap_or_else(|| "Unranked".into()),
        mmr: best_pl.map(|p| r(p) as i64).unwrap_or(0),
        max_tier,
        wins,
        seasons_old: oldest_peak_age,
        shot_accuracy: ovv("goalShotRatio"),
        recent_win_rate: (s_games > 0.0).then_some(win_rate),
        recent_games: s_games,
        mmr_gain_per_game: f["mmr_gain_per_game"],
        mvps_per_game: f["mvps_per_game"],
        saves_per_game: f["saves_per_game"],
        pageviews,
        ..Default::default()
    };
    Ok((f, check))
}

/// Model probability (0-1) that the profile is a bot.
fn bot_probability(f: &std::collections::HashMap<&'static str, f64>) -> f64 {
    let z = BOT_MODEL.iter().fold(BOT_MODEL_INTERCEPT, |z, (k, mean, sd, w)| z + w * (f.get(k).copied().unwrap_or(0.0) - mean) / sd);
    1.0 / (1.0 + (-z).exp())
}

pub fn score_profile(profile: &serde_json::Value, sessions: Option<&serde_json::Value>, platform: &str, fallback_id: &str) -> Result<BotCheck, String> {
    let (f, mut check) = bot_features(profile, sessions)?;
    // Below Grand Champion I nobody is analysed: name and rank only.
    if check.max_tier < MIN_TIER {
        return Ok(BotCheck {
            below_gc: true,
            handle: if check.handle.is_empty() { fallback_id.to_string() } else { check.handle },
            platform: if check.platform.is_empty() { platform.to_string() } else { check.platform },
            user_id: check.user_id,
            rank: check.rank,
            mmr: check.mmr,
            max_tier: check.max_tier,
            ..Default::default()
        });
    }
    let p = bot_probability(&f);
    check.raw_score = (p * 1000.0).round() / 100.0;
    check.score = check.raw_score;
    if check.handle.is_empty() { check.handle = fallback_id.to_string(); }
    if check.platform.is_empty() { check.platform = platform.to_string(); }
    if check.user_id.is_empty() { check.user_id = fallback_id.to_string(); }
    Ok(check)
}

async fn trn_get(client: &reqwest::Client, url: &str, key: &str) -> Result<serde_json::Value, (u16, String)> {
    let res = client
        .get(url)
        .header("TRN-Api-Key", key)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| (0, format!("Could not reach Tracker: {e}")))?;
    let status = res.status();
    let body: serde_json::Value = res.json().await.unwrap_or(serde_json::Value::Null);
    if !status.is_success() {
        let msg = body
            .pointer("/errors/0/message")
            .and_then(|m| m.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Tracker lookup failed (HTTP {}).", status.as_u16()));
        return Err((status.as_u16(), msg));
    }
    Ok(body)
}

/// Look up one player on Tracker and score them. `id` may be a display name or a platform account id.
#[tauri::command]
pub async fn bot_check_player(app: tauri::AppHandle, platform: String, id: String) -> Result<BotCheck, String> {
    look_up(app, platform, id, false).await.map(|(check, _)| check)
}

/// `collect` also builds the anonymous training sample, at any rank. What the
/// player is shown still follows the rank rule.
async fn look_up(app: tauri::AppHandle, platform: String, id: String, collect: bool) -> Result<(BotCheck, Option<serde_json::Value>), String> {
    let platform = match platform.trim().to_ascii_lowercase().as_str() {
        "steam" => "steam",
        "psn" | "ps4" | "ps5" => "psn",
        "xbl" | "xbox" | "xboxone" => "xbl",
        "switch" => "switch",
        _ => "epic",
    };
    let id = id.trim();
    if id.is_empty() {
        return Err("Enter a username or account ID.".into());
    }
    let (key, base) = trn_config(&app).await?;
    let url = format!("{base}/{platform}/{}", encode_path_segment(id));
    let client = reqwest::Client::builder()
        .user_agent(crate::app_user_agent())
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())?;
    // Rank first: recent matches are only fetched for GC1 and up.
    let profile = trn_get(&client, &url, &key).await.map_err(|(code, msg)| {
        if code == 401 || code == 403 {
            *TRN_CONFIG.lock().unwrap() = None;
        }
        msg
    })?;
    let first = score_profile(&profile, None, platform, id)?;
    if first.below_gc && !collect {
        return Ok((first, None));
    }
    let sessions = trn_get(&client, &format!("{url}/sessions"), &key).await.ok();
    let sample = if collect { sample_of(&profile, sessions.as_ref()) } else { None };
    let check = if first.below_gc { first } else { score_profile(&profile, sessions.as_ref(), platform, id)? };
    Ok((check, sample))
}

// ── On/off switch (GC+ only) ────────────────────────────────────────────────

/// Grand Champion I. Tiers: 19-21 GC I-III, 22 Supersonic Legend.
pub const MIN_TIER: i64 = 19;

fn settings_path() -> std::path::PathBuf {
    crate::psynet::config_dir().join("bot_detect.json")
}

fn enabled_setting() -> bool {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("enabled").and_then(|e| e.as_bool()))
        .unwrap_or(false)
}

/// The local player's best competitive tier (1v1, 2v2, 3v3) and its playlist, from real_skill.json.
pub fn own_best_tier() -> Option<(i64, i64)> {
    let text = std::fs::read_to_string(crate::psynet::config_dir().join("real_skill.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("skills")?
        .as_array()?
        .iter()
        .filter_map(|e| Some((e.get("tier")?.as_i64()?, e.get("playlist")?.as_i64()?)))
        .filter(|(_, pl)| matches!(pl, 10 | 11 | 13))
        .max_by_key(|(tier, _)| *tier)
}

fn eligible() -> bool {
    own_best_tier().map(|(t, _)| t >= MIN_TIER).unwrap_or(false)
}

/// Lobbies are only checked when the switch is on and the player is still GC+.
pub fn is_active() -> bool {
    enabled_setting() && eligible()
}

fn status_json() -> serde_json::Value {
    let best = own_best_tier();
    serde_json::json!({
        "enabled": enabled_setting(),
        "eligible": eligible(),
        "active": is_active(),
        "bestTier": best.map(|b| b.0),
        "bestPlaylist": best.map(|b| b.1),
        "minTier": MIN_TIER,
    })
}

#[tauri::command]
pub fn get_bot_detect_status() -> serde_json::Value {
    status_json()
}

#[tauri::command]
pub fn set_bot_detect_enabled(enabled: bool) -> Result<serde_json::Value, String> {
    if enabled && !eligible() {
        return Err("Bot detection needs Grand Champion I or higher in 1v1, 2v2 or 3v3.".into());
    }
    let dir = crate::psynet::config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(settings_path(), serde_json::json!({ "enabled": enabled }).to_string())
        .map_err(|e| format!("Could not save setting: {e}"))?;
    crate::applog::event(&format!("bot_detector: enabled={enabled}"));
    Ok(status_json())
}

// ── Test the next match ─────────────────────────────────────────────────────
// One-shot: when the next match loads, every other player is looked up and
// scored, and the result is shown in the app and in game. Works at any rank.

static TEST_ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LAST_TEST: Mutex<Option<serde_json::Value>> = Mutex::new(None);

fn test_json() -> serde_json::Value {
    serde_json::json!({
        "armed": TEST_ARMED.load(std::sync::atomic::Ordering::SeqCst),
        "last": LAST_TEST.lock().unwrap().clone(),
    })
}

#[tauri::command]
pub fn arm_bot_test(armed: bool) -> serde_json::Value {
    TEST_ARMED.store(armed, std::sync::atomic::Ordering::SeqCst);
    crate::applog::event(&format!("bot_detector: test next match armed={armed}"));
    test_json()
}

#[tauri::command]
pub fn get_bot_test() -> serde_json::Value {
    test_json()
}

/// "Epic|<id>|0" -> ("epic", "<id>")
fn split_player_id(pid: &str) -> Option<(&'static str, String)> {
    let mut parts = pid.split('|');
    let platform = match parts.next()?.trim().to_ascii_lowercase().as_str() {
        "steam" => "steam",
        "ps4" | "ps5" | "psn" => "psn",
        "xboxone" | "xbox" | "xbl" => "xbl",
        "switch" => "switch",
        _ => "epic",
    };
    let id = parts.next()?.trim().to_string();
    (!id.is_empty()).then_some((platform, id))
}

/// Look up every player. `test` reports to the app and game; `auto` warns about and logs likely bots.
async fn run_check(player_ids: Vec<String>, test: bool, auto: bool) {
    let Some(app) = crate::proxy::get_app_handle() else { return };
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let collect = share_consent() == Some(true);
    let lookups = player_ids.iter().map(|pid| {
        let app = app.clone();
        let pid = pid.clone();
        async move {
            match split_player_id(&pid) {
                Some((platform, id)) => match look_up(app, platform.to_string(), id, collect).await {
                    Ok((c, sample)) => (serde_json::json!({ "playerId": pid, "ok": true, "check": c }), sample.map(|s| (pid, s))),
                    Err(e) => (serde_json::json!({ "playerId": pid, "ok": false, "error": e }), None),
                },
                None => (serde_json::json!({ "playerId": pid, "ok": false, "error": "Unrecognised player id" }), None),
            }
        }
    });
    let (players, samples): (Vec<_>, Vec<_>) = futures_util::future::join_all(lookups).await.into_iter().unzip();
    remember_and_share(samples.into_iter().flatten().collect());
    let top = players
        .iter()
        .filter(|p| p.pointer("/check/belowGc").and_then(|v| v.as_bool()) == Some(false))
        .filter_map(|p| Some((p.pointer("/check/rawScore")?.as_f64()?, p.pointer("/check/handle")?.as_str()?.to_string())))
        .max_by(|a, b| a.0.total_cmp(&b.0));
    if auto {
        // `score` is 0 below Grand Champion, so only GC+ players can be reported.
        for (game_id, c) in players.iter().filter_map(|p| Some((p.get("playerId")?.as_str()?, p.get("check")?))) {
            let score = c["score"].as_f64().unwrap_or(0.0);
            if score >= BOT_THRESHOLD {
                let name = c["handle"].as_str().unwrap_or("A player").to_string();
                let platform = c["platform"].as_str().unwrap_or_default().to_string();
                // Chat line now, pop-up when the match ends.
                crate::rlim_cfg::push_chat(&format!("[VELOCITYRL] BOT DETECTED ({name}) SCORE: {score:05.2}/10"));
                crate::rlim_cfg::hold_message("VelocityRL", &format!("BOT DETECTED ({name}) SCORE: {score:05.2}/10. You can report them from the Bot Detector tab. THIS IS EXPERIMENTAL AND IS NOT 100% ACCURATE."));
                // The game's own id format: the report needs it as is.
                log_bot_player(game_id.to_string(), score, platform, name);
                let _ = app.emit("bot-test-result", ());
            }
        }
    }
    if !test {
        return;
    }
    let result = serde_json::json!({ "at": started, "players": players });
    *LAST_TEST.lock().unwrap() = Some(result.clone());
    let _ = app.emit("bot-test-result", &result);
    let body = match top {
        Some((score, name)) => format!(
            "Test: {} players checked. Highest bot score {score:05.2}/10 ({name}).",
            player_ids.len()
        ),
        None => format!("Test: {} players, none were GC1 or higher (or Tracker had no data).", player_ids.len()),
    };
    // A test reports its top score in chat right away, flagged or not.
    crate::rlim_cfg::push_chat(&format!("[VELOCITYRL] {body}"));
    crate::rlim_cfg::hold_message("VelocityRL", &body);
    crate::applog::event(&format!("bot_detector: test finished for {} players", player_ids.len()));
}

// ── Match watcher ───────────────────────────────────────────────────────────
// The match-ready messages carry no player ids. The game asks for them itself
// once the map loads: a "match ready" frame, then Users/CanShowAvatar with the
// other players' ids. By then the player is in the match, so detection warns.

/// How long after "match ready" the game's player request still belongs to it.
const MATCH_WINDOW_SECS: u64 = 180;
const BOT_THRESHOLD: f64 = 7.0;
/// Wait this long after the first ids for any further requests.
const COLLECT_SECS: u64 = 6;

#[derive(Default)]
pub struct MatchWatcher {
    reservation: String,
    ready_at: Option<std::time::Instant>,
    ids: Vec<String>,
    taken: bool,
}

impl MatchWatcher {
    /// Feed one PsyNet frame. Returns true when the first player ids of a new
    /// match arrive; call `take` a few seconds later.
    pub fn observe(&mut self, from_server: bool, frame: &str, own_id: &str, now: std::time::Instant) -> bool {
        if from_server {
            if frame.contains("ReservationsReadyMessage") {
                let id = frame
                    .split_once("\"ReservationID\":\"")
                    .and_then(|(_, rest)| rest.split('"').next())
                    .unwrap_or_default()
                    .to_string();
                // The same match announces itself several times.
                if self.ready_at.is_none() || id != self.reservation {
                    *self = MatchWatcher { reservation: id, ready_at: Some(now), ids: Vec::new(), taken: false };
                }
            }
            return false;
        }
        let waiting = self.ready_at.is_some_and(|at| now.duration_since(at).as_secs() <= MATCH_WINDOW_SECS);
        if !waiting || self.taken || !frame.contains("Users/CanShowAvatar") {
            return false;
        }
        let Some((_, body)) = frame.split_once("\r\n\r\n") else { return false };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(body.trim()) else { return false };
        let had_none = self.ids.is_empty();
        let own = own_id.to_ascii_lowercase();
        for pid in json.get("PlayerIDs").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()) {
            let mut parts = pid.split('|');
            let (platform, account) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
            // Offline bots are "Unknown|0|0".
            if account.is_empty() || account == "0" || platform.eq_ignore_ascii_case("unknown") {
                continue;
            }
            if !own.is_empty() && account.to_ascii_lowercase() == own {
                continue;
            }
            if !self.ids.iter().any(|i| i == pid) {
                self.ids.push(pid.to_string());
            }
        }
        had_none && !self.ids.is_empty()
    }

    pub fn take(&mut self) -> Vec<String> {
        self.taken = true;
        std::mem::take(&mut self.ids)
    }
}

static WATCHER: std::sync::LazyLock<Mutex<MatchWatcher>> = std::sync::LazyLock::new(Default::default);

/// Report one player from a checked match to Psyonix as a cheater, through the
// ── Anonymous training data (opt-in) ────────────────────────────────────────

const SHARE_URL: &str = "https://api.velocityrl.tech/v2/rl/telemetry/bot";

/// Samples of checked players by game id, so a later report can be labelled.
/// The id stays here: it is never sent.
static CHECKED: std::sync::LazyLock<Mutex<std::collections::HashMap<String, serde_json::Value>>> = std::sync::LazyLock::new(Default::default);

fn share_path() -> std::path::PathBuf {
    crate::psynet::config_dir().join("bot_share_all.json")
}

/// None until the player has answered the question.
fn share_consent() -> Option<bool> {
    let s = std::fs::read_to_string(share_path()).ok()?;
    serde_json::from_str::<serde_json::Value>(&s).ok()?.get("share")?.as_bool()
}

#[tauri::command]
pub fn get_bot_share_consent() -> Option<bool> {
    share_consent()
}

#[tauri::command]
pub fn set_bot_share_consent(share: bool) -> Result<(), String> {
    std::fs::create_dir_all(crate::psynet::config_dir()).map_err(|e| e.to_string())?;
    std::fs::write(share_path(), serde_json::json!({ "share": share }).to_string()).map_err(|e| format!("Could not save setting: {e}"))?;
    crate::applog::event(&format!("bot_detector: share data={share}"));
    Ok(())
}

/// Every numeric Tracker stat, by segment. Names, ids, avatars and links are
/// never copied: only numbers under their stat names.
fn stats_of(profile: &serde_json::Value) -> Vec<serde_json::Value> {
    let segments = profile.pointer("/data/segments").and_then(|v| v.as_array());
    segments
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let values: serde_json::Map<String, serde_json::Value> = s
                .get("stats")?
                .as_object()?
                .iter()
                .filter_map(|(k, v)| Some((k.clone(), v.get("value").filter(|n| n.is_number())?.clone())))
                .collect();
            Some(serde_json::json!({
                "type": s.get("type").and_then(|v| v.as_str()).unwrap_or_default(),
                "playlist": s.pointer("/attributes/playlistId").and_then(|v| v.as_i64()),
                "season": s.pointer("/attributes/season").and_then(|v| v.as_i64()),
                "values": values,
            }))
        })
        .collect()
}

/// What leaves the machine for one player: model inputs, score and stats.
fn sample_of(profile: &serde_json::Value, sessions: Option<&serde_json::Value>) -> Option<serde_json::Value> {
    let (f, _) = bot_features(profile, sessions).ok()?;
    let features: std::collections::BTreeMap<&str, f64> = f.iter().map(|(k, v)| (*k, (v * 100.0).round() / 100.0)).collect();
    let score = (bot_probability(&f) * 100.0).round() / 10.0;
    Some(serde_json::json!({ "features": features, "score": score, "reported": false, "stats": stats_of(profile) }))
}

fn payload(kind: &str, players: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({ "v": 1, "app": env!("CARGO_PKG_VERSION"), "kind": kind, "players": players })
}

fn share(kind: &'static str, players: Vec<serde_json::Value>) {
    if players.is_empty() || share_consent() != Some(true) {
        return;
    }
    let body = payload(kind, players);
    tauri::async_runtime::spawn(async move {
        let Ok(client) = reqwest::Client::builder().user_agent(crate::app_user_agent()).timeout(std::time::Duration::from_secs(10)).build() else { return };
        let result = client.post(SHARE_URL).json(&body).send().await;
        crate::applog::event(&format!("bot_detector: shared {kind} data: {}", result.map_or_else(|e| e.to_string(), |r| r.status().to_string())));
    });
}

fn remember_and_share(checked_players: Vec<(String, serde_json::Value)>) {
    {
        let mut checked = CHECKED.lock().unwrap();
        if checked.len() > 64 {
            checked.clear();
        }
        checked.extend(checked_players.iter().cloned());
    }
    share("match", checked_players.into_iter().map(|(_, sample)| sample).collect());
}

/// The report waiting for Epic's answer.
static REPORT_WAIT: Mutex<Option<tokio::sync::oneshot::Sender<u16>>> = Mutex::new(None);
const REPORT_TIMEOUT_SECS: u64 = 15;

/// Called by the proxy with the status of a player report the game sent to Epic.
pub fn report_answered(status: u16) {
    if let Some(tx) = REPORT_WAIT.lock().unwrap().take() {
        let _ = tx.send(status);
    }
}

/// File the game's own cheating report and wait to hear whether it went through.
#[tauri::command]
pub async fn report_bot(player_id: String, name: Option<String>) -> Result<(), String> {
    let valid = player_id.split('|').count() == 3 && player_id.len() <= 100 && player_id.bytes().all(|b| (0x20..0x7f).contains(&b));
    if !valid {
        return Err("Unrecognised player id.".into());
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    {
        let mut waiting = REPORT_WAIT.lock().unwrap();
        if waiting.as_ref().is_some_and(|w| !w.is_closed()) {
            return Err("Another report is still being sent.".into());
        }
        *waiting = Some(tx);
    }
    crate::applog::event(&format!("bot_detector: user reported {player_id}"));
    crate::rlim_cfg::push_report(&player_id);
    let result = match tokio::time::timeout(std::time::Duration::from_secs(REPORT_TIMEOUT_SECS), rx).await {
        Ok(Ok(status)) if (200..300).contains(&status) => {
            if let Some(mut sample) = CHECKED.lock().unwrap().get(&player_id).cloned() {
                sample["reported"] = true.into();
                share("report", vec![sample]);
            }
            Ok(())
        }
        Ok(Ok(status)) => Err(format!("Report failed: Epic answered HTTP {status}.")),
        _ => Err("Could not confirm the report was sent. Rocket League must be running with VelocityRL.".to_string()),
    };
    REPORT_WAIT.lock().unwrap().take();
    let who = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "player".into());
    let line = match &result {
        Ok(()) => format!("[VELOCITYRL] Report sent for {who}."),
        Err(_) => format!("[VELOCITYRL] Report for {who} was NOT confirmed."),
    };
    crate::rlim_cfg::push_chat(&line);
    // In-game pop-up: shows at once in menus, or after leaving an online match.
    let outcome = match &result {
        Ok(()) => format!("Report sent for {who}."),
        Err(e) => format!("Report for {who} failed. {e}"),
    };
    crate::rlim_cfg::push_message("VelocityRL", &format!("{outcome} THIS IS EXPERIMENTAL AND IS NOT 100% ACCURATE."));
    crate::applog::event(&format!("bot_detector: report result: {}", result.as_ref().err().map_or("sent", String::as_str)));
    result
}

/// Called by the proxy for every PsyNet WebSocket frame, in both directions.
pub fn observe_frame(from_server: bool, frame: &str) {
    let own = crate::proxy::get_learned_player_id().map(|s| crate::proxy::normalize_player_id(&s)).unwrap_or_default();
    let started = WATCHER.lock().unwrap().observe(from_server, frame, &own, std::time::Instant::now());
    if !started {
        return;
    }
    tauri::async_runtime::spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(COLLECT_SECS)).await;
        let ids = WATCHER.lock().unwrap().take();
        check_match(ids).await;
    });
}

async fn check_match(player_ids: Vec<String>) {
    let test = TEST_ARMED.swap(false, std::sync::atomic::Ordering::SeqCst);
    let auto = is_active();
    crate::applog::event(&format!("bot_detector: match with {} other players (test={test}, auto={auto})", player_ids.len()));
    if player_ids.is_empty() || !(test || auto || share_consent() == Some(true)) {
        return;
    }
    run_check(player_ids, test, auto).await;
}

#[cfg(test)]
mod lobby_tests {
    use super::lobby_player;

    #[test]
    fn reads_platform_and_account() {
        assert_eq!(lobby_player("Steam|7656|0"), Some(("steam", "7656")));
        assert_eq!(lobby_player("Epic|abc|0"), Some(("epic", "abc")));
        assert_eq!(lobby_player("Epic||0"), None);
        assert_eq!(lobby_player("junk"), None);
    }
}
