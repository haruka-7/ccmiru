//! Limites d'usage 5 h et 7 jours (abonnements Pro / Max).
//!
//! Deux sources, on affiche la plus récente :
//! 1. `ccmiru-usage.json`, écrit par la commande de statusline à partir du champ
//!    `rate_limits` qu'elle reçoit (méthode documentée, voir README) ;
//! 2. l'endpoint OAuth `api/oauth/usage` (non documenté), interrogé toutes les 2 min
//!    avec le jeton déjà présent dans `.credentials.json`. Désactivable : `--no-oauth`.
//!
//! Le jeton n'est jamais affiché ni journalisé : il est passé à curl par l'entrée
//! standard pour ne pas apparaître dans la liste des processus.

use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, SystemTime};

pub const CACHE_FILE: &str = "ccmiru-usage.json";
const OAUTH_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_EVERY: Duration = Duration::from_secs(120);
const OAUTH_RETRY: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// Pourcentage utilisé, de 0 à 100.
    pub pct: f64,
    pub resets_at: Option<DateTime<Utc>>,
}

impl Window {
    pub fn is_reset(&self) -> bool {
        self.resets_at.is_some_and(|r| r <= Utc::now())
    }
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    pub at: DateTime<Utc>,
    pub source: &'static str,
}

pub struct Usage {
    cache_path: PathBuf,
    cache_mtime: Option<SystemTime>,
    pub cache: Option<Snapshot>,
    pub oauth: Option<Snapshot>,
    pub oauth_error: Option<String>,
    pub oauth_enabled: bool,
    rx: Option<Receiver<Result<Snapshot, String>>>,
}

impl Usage {
    pub fn new(claude_dir: &Path, oauth: bool) -> Self {
        let rx = oauth.then(|| {
            let (tx, rx) = mpsc::channel();
            let creds = claude_dir.join(".credentials.json");
            thread::spawn(move || oauth_loop(creds, tx));
            rx
        });
        Self {
            cache_path: claude_dir.join(CACHE_FILE),
            cache_mtime: None,
            cache: None,
            oauth: None,
            oauth_error: None,
            oauth_enabled: oauth,
            rx,
        }
    }

    pub fn poll(&mut self) {
        let mtime = fs::metadata(&self.cache_path)
            .and_then(|m| m.modified())
            .ok();
        if mtime.is_some() && mtime != self.cache_mtime {
            self.cache_mtime = mtime;
            if let Some(s) = fs::read_to_string(&self.cache_path)
                .ok()
                .and_then(|t| parse_cache(&t))
            {
                self.cache = Some(s);
            }
        }
        if let Some(rx) = &self.rx {
            for msg in rx.try_iter() {
                match msg {
                    Ok(s) => {
                        self.oauth = Some(s);
                        self.oauth_error = None;
                    }
                    Err(e) => self.oauth_error = Some(e),
                }
            }
        }
    }

    /// Attend la première réponse OAuth (mode `--dump`).
    pub fn wait_first_oauth(&mut self, timeout: Duration) {
        let Some(rx) = &self.rx else { return };
        match rx.recv_timeout(timeout) {
            Ok(Ok(s)) => self.oauth = Some(s),
            Ok(Err(e)) => self.oauth_error = Some(e),
            Err(_) => self.oauth_error = Some("pas de réponse OAuth dans le délai".into()),
        }
    }

    pub fn best(&self) -> Option<&Snapshot> {
        match (&self.cache, &self.oauth) {
            (Some(c), Some(o)) => Some(if c.at >= o.at { c } else { o }),
            (c, o) => c.as_ref().or(o.as_ref()),
        }
    }
}

/// `{"updated_at": ms, "five_hour": {"used_percentage": 42, "resets_at": 1764000000}, ...}`
pub fn parse_cache(text: &str) -> Option<Snapshot> {
    let v: Value = serde_json::from_str(text).ok()?;
    let at = v["updated_at"]
        .as_i64()
        .and_then(|ms| Utc.timestamp_millis_opt(ms).single())
        .unwrap_or_else(Utc::now);
    let win = |w: &Value| -> Option<Window> {
        Some(Window {
            pct: w["used_percentage"].as_f64()?,
            resets_at: parse_time(&w["resets_at"]),
        })
    };
    Some(Snapshot {
        five_hour: win(&v["five_hour"]),
        seven_day: win(&v["seven_day"]),
        at,
        source: "statusline",
    })
}

/// `{"five_hour": {"utilization": 8.0, "resets_at": "2026-12-03T14:00:00Z"}, ...}`
pub fn parse_oauth(text: &str) -> Option<Snapshot> {
    let v: Value = serde_json::from_str(text).ok()?;
    let win = |w: &Value| -> Option<Window> {
        Some(Window {
            pct: w["utilization"].as_f64()?,
            resets_at: parse_time(&w["resets_at"]),
        })
    };
    Some(Snapshot {
        five_hour: win(&v["five_hour"]),
        seven_day: win(&v["seven_day"]),
        at: Utc::now(),
        source: "oauth",
    })
}

/// Secondes epoch (statusline) ou chaîne ISO 8601 (API).
fn parse_time(v: &Value) -> Option<DateTime<Utc>> {
    match v {
        Value::Number(n) => {
            let x = n.as_f64()?;
            // Tolère des millisecondes au cas où le format changerait.
            let secs = if x > 1e11 { x / 1000.0 } else { x };
            Utc.timestamp_opt(secs as i64, 0).single()
        }
        Value::String(s) => DateTime::parse_from_rfc3339(s)
            .ok()
            .map(|d| d.with_timezone(&Utc)),
        _ => None,
    }
}

fn oauth_loop(creds: PathBuf, tx: Sender<Result<Snapshot, String>>) {
    loop {
        let res = fetch_oauth(&creds);
        let wait = if res.is_ok() {
            OAUTH_EVERY
        } else {
            OAUTH_RETRY
        };
        if tx.send(res).is_err() {
            return;
        }
        thread::sleep(wait);
    }
}

fn fetch_oauth(creds: &Path) -> Result<Snapshot, String> {
    let text = fs::read_to_string(creds).map_err(|e| format!("identifiants illisibles ({e})"))?;
    let v: Value =
        serde_json::from_str(&text).map_err(|_| "identifiants : JSON invalide".to_string())?;
    let oauth = &v["claudeAiOauth"];
    let token = oauth["accessToken"]
        .as_str()
        .ok_or("pas de jeton OAuth (connexion par clé API ?)")?;
    if let Some(exp) = oauth["expiresAt"].as_i64() {
        if exp <= Utc::now().timestamp_millis() {
            return Err(
                "jeton OAuth expiré : il sera renouvelé à la prochaine requête d'une session"
                    .into(),
            );
        }
    }

    let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    cmd.args([
        "-sS",
        "--max-time",
        "15",
        "-H",
        "@-",
        "-w",
        "\n%{http_code}",
    ]);
    if cfg!(windows) {
        // Les proxys d'entreprise empêchent souvent la vérification de révocation (schannel).
        cmd.arg("--ssl-no-revoke");
    }
    cmd.arg(OAUTH_URL)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("curl introuvable ({e})"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let headers = format!("Authorization: Bearer {token}\nanthropic-beta: oauth-2025-04-20\n");
        stdin
            .write_all(headers.as_bytes())
            .map_err(|e| format!("curl : {e}"))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("curl : {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let (body, code) = stdout.rsplit_once('\n').unwrap_or(("", stdout.as_ref()));
    match code.trim() {
        "200" => parse_oauth(body).ok_or_else(|| "réponse OAuth illisible".to_string()),
        "000" | "" => Err(format!(
            "réseau : {}",
            crate::fmt::one_line(&String::from_utf8_lossy(&out.stderr), 80)
        )),
        "401" | "403" => Err(format!("HTTP {} : jeton refusé", code.trim())),
        "429" => Err("HTTP 429 : trop de requêtes, nouvel essai dans 5 min".into()),
        c => Err(format!("HTTP {c}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_statusline_cache() {
        let s = parse_cache(
            r#"{"updated_at":1796288400000,"five_hour":{"used_percentage":42.4,"resets_at":1796299200},"seven_day":null}"#,
        )
        .unwrap();
        let w = s.five_hour.unwrap();
        assert_eq!(w.pct, 42.4);
        assert_eq!(w.resets_at.unwrap().timestamp(), 1796299200);
        assert!(s.seven_day.is_none());
        assert_eq!(s.source, "statusline");
    }

    #[test]
    fn parses_oauth_response() {
        let s = parse_oauth(
            r#"{"five_hour":{"utilization":8.0,"resets_at":"2026-12-03T14:00:00+00:00"},"seven_day":{"utilization":31,"resets_at":null},"seven_day_opus":null}"#,
        )
        .unwrap();
        assert_eq!(
            s.five_hour.unwrap().resets_at.unwrap().to_rfc3339(),
            "2026-12-03T14:00:00+00:00"
        );
        let w = s.seven_day.unwrap();
        assert_eq!(w.pct, 31.0);
        assert!(w.resets_at.is_none());
    }

    #[test]
    fn picks_most_recent_source() {
        let mut u = Usage::new(Path::new("/nonexistent"), false);
        let snap = |at: i64, source| Snapshot {
            five_hour: None,
            seven_day: None,
            at: Utc.timestamp_opt(at, 0).unwrap(),
            source,
        };
        u.cache = Some(snap(100, "statusline"));
        u.oauth = Some(snap(200, "oauth"));
        assert_eq!(u.best().unwrap().source, "oauth");
    }
}
