//! Vérifie si le processus d'une session existe encore.
//!
//! Les fichiers `sessions/<pid>.json` portent un `pidDomain` (`win32:<machine>` pour
//! une session Windows). Sous Windows et sous WSL on interroge `tasklist`, en lecture
//! seule : aucun signal n'est jamais envoyé à un processus.

use std::collections::HashSet;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(5);

pub struct ProcChecker {
    wsl: bool,
    windows_pids: Option<HashSet<u32>>,
    last: Option<Instant>,
}

impl ProcChecker {
    pub fn new(wsl: bool) -> Self {
        Self {
            wsl,
            windows_pids: None,
            last: None,
        }
    }

    fn can_see_windows(&self) -> bool {
        cfg!(windows) || self.wsl
    }

    pub fn refresh(&mut self) {
        if !self.can_see_windows() || self.last.is_some_and(|t| t.elapsed() < REFRESH) {
            return;
        }
        self.last = Some(Instant::now());
        self.windows_pids = list_windows_pids(if cfg!(windows) {
            "tasklist"
        } else {
            "tasklist.exe"
        });
    }

    /// `Some(true/false)` quand on sait répondre, `None` sinon.
    pub fn is_alive(&self, pid: u32, pid_domain: Option<&str>) -> Option<bool> {
        let windows_pid = pid_domain
            .map(|d| d.starts_with("win32"))
            .unwrap_or(cfg!(windows));
        if windows_pid {
            self.windows_pids.as_ref().map(|set| set.contains(&pid))
        } else if cfg!(unix) && !self.wsl {
            Some(std::path::Path::new(&format!("/proc/{pid}")).exists())
        } else {
            None
        }
    }
}

/// `tasklist /FO CSV /NH` : `"nom.exe","1234","Console","1","12 345 K"`.
fn list_windows_pids(exe: &str) -> Option<HashSet<u32>> {
    let out = Command::new(exe)
        .args(["/FO", "CSV", "/NH"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let pids: HashSet<u32> = text.lines().filter_map(parse_tasklist_line).collect();
    (!pids.is_empty()).then_some(pids)
}

fn parse_tasklist_line(line: &str) -> Option<u32> {
    line.split("\",\"").nth(1)?.trim_matches('"').parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tasklist_csv() {
        assert_eq!(
            parse_tasklist_line(r#""claude.exe","23368","Console","1","120 000 K""#),
            Some(23368)
        );
        assert_eq!(parse_tasklist_line("garbage"), None);
    }
}
