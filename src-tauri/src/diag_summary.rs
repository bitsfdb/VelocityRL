/*
 * velocityrl
 * Copyright (c) 2026 bits (https://github.com/bitsfdb/velocityrl)
 *
 * Licensed under the GNU General Public License v3.0.
 * unauthorized rebranding or stripping of this copyright notice is strictly prohibited.
 */
//! The plain-language `summary.txt` at the top of the diagnostics zip: what the
//! game and the app logged, counted and quoted, so a problem can be read without
//! opening the full logs. Only std is used here so the digests can be tested alone.

/// Game log lines worth counting, with the label shown in the summary.
const GAME_COUNTS: &[(&str, &str)] = &[
    ("duplicate NetIndex", "duplicate object numbers"),
    ("Connection Lost", "match connections lost"),
    ("PMT_ConnectionFailure", "connection failures"),
    ("Failed to find function", "timer callbacks not found"),
    ("Accessed None", "script 'Accessed None' warnings"),
    ("Error:", "lines starting an error"),
    ("VRLITEM", "items dumped"),
    ("VRLPAINT", "paints dumped"),
    ("VRLHB", "hitbox readings"),
];

/// Our own marker lines whose newest copy is quoted.
const GAME_LAST: &[&str] = &["RlimDiag:", "RlimBanner:", "RlimHb:", "VRLDUMP"];

fn count(text: &str, needle: &str) -> usize {
    text.lines().filter(|l| l.contains(needle)).count()
}

fn last_line<'a>(text: &'a str, needle: &str) -> Option<&'a str> {
    text.lines().rev().find(|l| l.contains(needle)).map(str::trim)
}

/// A digest of the game's Launch.log.
pub fn digest_game_log(text: &str) -> String {
    let mut out = String::new();
    let first = text.lines().next().unwrap_or("(empty)");
    out.push_str(&format!("log opened: {}\n", first.trim()));
    for (needle, label) in GAME_COUNTS {
        out.push_str(&format!("{label}: {}\n", count(text, needle)));
    }
    for needle in GAME_LAST {
        match last_line(text, needle) {
            Some(line) => out.push_str(&format!("last {needle} line: {line}\n")),
            None => out.push_str(&format!("last {needle} line: none (the game never logged it)\n")),
        }
    }
    out
}

/// A digest of the app's own launch.log.
pub fn digest_app_log(text: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "window stalls (watchdog): {}\n",
        count(text, "window thread not responding")
    ));
    let longest = text
        .lines()
        .filter_map(|l| l.split("responded after ").nth(1))
        .filter_map(|r| r.trim_end_matches('s').trim().parse::<u32>().ok())
        .max();
    match longest {
        Some(s) => out.push_str(&format!("longest stall: {s}s\n")),
        None => out.push_str("longest stall: none\n"),
    }
    out.push_str(&format!("TLS handshakes failed: {}\n", count(text, "TLS handshake FAILED")));
    out.push_str(&format!("lines with 'error' or 'failed' (all): {}\n", {
        text.lines()
            .filter(|l| {
                let l = l.to_ascii_lowercase();
                (l.contains("error") || l.contains("failed")) && !l.contains("tls handshake")
            })
            .count()
    }));
    let recent: Vec<&str> = text
        .lines()
        .filter(|l| {
            let l = l.to_ascii_lowercase();
            (l.contains("error") || l.contains("failed")) && !l.contains("tls handshake")
        })
        .collect();
    for line in recent.iter().rev().take(6).rev() {
        out.push_str(&format!("  {}\n", line.trim()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_digest_counts_and_quotes() {
        let log = "Log file open, 16/12/2026\n\
                   [0001.0] ScriptLog: RlimDiag: proxy=1 banner=2 clock=1\n\
                   [0002.0] Error: Objects A and B have duplicate NetIndex 5\n\
                   [0003.0] ScriptLog: VRLITEM id=0 slot=4\n\
                   [0003.1] ScriptLog: VRLITEM id=0 slot=3\n\
                   [0061.0] ScriptLog: RlimDiag: proxy=1 banner=1 clock=1\n";
        let d = digest_game_log(log);
        assert!(d.contains("duplicate object numbers: 1"));
        assert!(d.contains("items dumped: 2"));
        assert!(d.contains("lines starting an error: 1"));
        assert!(d.contains("last RlimDiag: line: [0061.0] ScriptLog: RlimDiag: proxy=1 banner=1 clock=1"));
        assert!(d.contains("last RlimHb: line: none"), "a missing marker must say so");
        assert!(d.starts_with("log opened: Log file open"));
    }

    #[test]
    fn app_digest_finds_the_longest_stall() {
        let log = "watchdog: window thread not responding for 5s\n\
                   watchdog: window thread responded after 5s\n\
                   watchdog: window thread not responding for 5s\n\
                   watchdog: window thread responded after 12s\n\
                   proxy: TLS handshake FAILED from 127.0.0.1:1: received fatal alert: UnknownCA\n\
                   proxy: upstream request failed: timeout\n";
        let d = digest_app_log(log);
        assert!(d.contains("window stalls (watchdog): 2"));
        assert!(d.contains("longest stall: 12s"));
        assert!(d.contains("TLS handshakes failed: 1"));
        assert!(d.contains("(all): 1"), "TLS lines are counted separately: {d}");
        assert!(d.contains("upstream request failed"));
    }

    #[test]
    fn empty_logs_do_not_panic() {
        assert!(digest_game_log("").contains("log opened: (empty)"));
        assert!(digest_app_log("").contains("longest stall: none"));
    }
}
