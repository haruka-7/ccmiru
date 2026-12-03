//! Petites fonctions de mise en forme partagées par l'interface et le mode `--dump`.

use chrono::{DateTime, Local, Utc};
use std::time::{Duration, SystemTime};

/// 1234 -> "1.2k", 226_000 -> "226k", 1_200_000 -> "1.2M".
pub fn tokens(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=9_999 => format!("{:.1}k", n as f64 / 1_000.0),
        10_000..=999_999 => format!("{}k", n / 1_000),
        _ if n % 1_000_000 == 0 => format!("{}M", n / 1_000_000),
        _ => format!("{:.1}M", n as f64 / 1_000_000.0),
    }
}

/// Durée courte : "4 s", "12 min", "3 h", "2 j".
pub fn short_duration(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..=59 => format!("{s} s"),
        60..=3_599 => format!("{} min", s / 60),
        3_600..=86_399 => {
            let m = (s % 3_600) / 60;
            if m == 0 {
                format!("{} h", s / 3_600)
            } else {
                format!("{} h {:02}", s / 3_600, m)
            }
        }
        _ => format!("{} j", s / 86_400),
    }
}

/// Temps écoulé depuis un instant du système de fichiers.
pub fn since(t: SystemTime) -> Duration {
    SystemTime::now().duration_since(t).unwrap_or_default()
}

/// "16:30" si c'est aujourd'hui, sinon "lun. 09:00".
pub fn clock(t: DateTime<Utc>) -> String {
    let local = t.with_timezone(&Local);
    if local.date_naive() == Local::now().date_naive() {
        local.format("%H:%M").to_string()
    } else {
        let day = match local.format("%u").to_string().as_str() {
            "1" => "lun.",
            "2" => "mar.",
            "3" => "mer.",
            "4" => "jeu.",
            "5" => "ven.",
            "6" => "sam.",
            _ => "dim.",
        };
        format!("{day} {}", local.format("%H:%M"))
    }
}

/// "09:14:20" aujourd'hui, "02/12 14:52" pour un autre jour (même largeur).
pub fn hms(t: DateTime<Utc>) -> String {
    let local = t.with_timezone(&Local);
    if local.date_naive() == Local::now().date_naive() {
        local.format("%H:%M:%S   ").to_string()
    } else {
        local.format("%d/%m %H:%M").to_string()
    }
}

/// Ramène un texte sur une seule ligne et le coupe à `max` caractères.
pub fn one_line(s: &str, max: usize) -> String {
    let mut out = String::with_capacity(s.len().min(max + 3));
    let mut last_space = false;
    for c in s.chars() {
        let c = if c.is_whitespace() { ' ' } else { c };
        if c == ' ' && last_space {
            continue;
        }
        last_space = c == ' ';
        out.push(c);
    }
    let out = out.trim();
    if out.chars().count() > max {
        let cut: String = out.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    } else {
        out.to_string()
    }
}

/// Garde les deux derniers segments d'un chemin Windows ou Unix.
pub fn short_path(p: &str) -> String {
    let parts: Vec<&str> = p.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    match parts.len() {
        0 => String::new(),
        1 => parts[0].to_string(),
        n => format!("{}/{}", parts[n - 2], parts[n - 1]),
    }
}

/// Dernier segment d'un chemin.
pub fn base_name(p: &str) -> String {
    p.split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .next_back()
        .unwrap_or(p)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_tokens() {
        assert_eq!(tokens(999), "999");
        assert_eq!(tokens(1_234), "1.2k");
        assert_eq!(tokens(226_400), "226k");
        assert_eq!(tokens(1_200_000), "1.2M");
    }

    #[test]
    fn collapses_text() {
        assert_eq!(one_line("a\n\n  b\tc", 50), "a b c");
        assert_eq!(one_line("abcdef", 4), "abc…");
    }

    #[test]
    fn shortens_paths() {
        assert_eq!(short_path(r"C:\dev\mon-app\src\app.ts"), "src/app.ts");
        assert_eq!(base_name("/mnt/c/dev/ccmiru"), "ccmiru");
    }

    #[test]
    fn formats_durations() {
        assert_eq!(short_duration(Duration::from_secs(42)), "42 s");
        assert_eq!(short_duration(Duration::from_secs(600)), "10 min");
        assert_eq!(short_duration(Duration::from_secs(7_800)), "2 h 10");
    }
}
