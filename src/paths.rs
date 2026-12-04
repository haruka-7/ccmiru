//! Localisation du dossier de configuration Claude Code et des transcriptions.

use anyhow::{bail, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Vrai quand le programme tourne dans WSL.
pub fn is_wsl() -> bool {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.to_lowercase().contains("microsoft"))
        .unwrap_or(false)
}

/// Ordre de recherche : `--claude-dir`, `CCMIRU_CLAUDE_DIR`, `CLAUDE_CONFIG_DIR`,
/// puis sous WSL le `.claude` Windows le plus récemment utilisé, puis `~/.claude`.
pub fn detect_claude_dir(arg: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(p) = arg {
        return check(p);
    }
    for var in ["CCMIRU_CLAUDE_DIR", "CLAUDE_CONFIG_DIR"] {
        if let Some(v) = std::env::var_os(var) {
            return check(PathBuf::from(v));
        }
    }
    if is_wsl() {
        if let Some(p) = windows_claude_dir_from_wsl() {
            return Ok(p);
        }
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    match home {
        Some(h) => check(PathBuf::from(h).join(".claude")),
        None => bail!("impossible de trouver le dossier personnel ; utilise --claude-dir"),
    }
}

fn check(p: PathBuf) -> Result<PathBuf> {
    if p.join("projects").is_dir() || p.join("sessions").is_dir() {
        Ok(p)
    } else {
        bail!(
            "{} does not look like a .claude folder (no projects/ or sessions/)",
            p.display()
        )
    }
}

/// Sous WSL, les sessions Windows vivent dans /mnt/c/Users/<nom>/.claude.
/// Quand plusieurs profils en ont un, on prend celui dont sessions/ a bougé en dernier.
fn windows_claude_dir_from_wsl() -> Option<PathBuf> {
    let users = fs::read_dir("/mnt/c/Users").ok()?;
    users
        .flatten()
        .map(|e| e.path().join(".claude"))
        .filter(|p| p.join("sessions").is_dir())
        .max_by_key(|p| {
            fs::metadata(p.join("sessions"))
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH)
        })
}

/// Nom du dossier de projet : chaque caractère non alphanumérique devient `-`.
/// `C:\dev\mon-app` -> `C--dev-mon-app`.
pub fn project_slug(cwd: &str) -> String {
    cwd.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Cherche `<sessionId>.jsonl` d'abord dans le dossier du projet (comparaison
/// insensible à la casse : on trouve `C--dev-…` et `c--dev-…`), puis partout.
pub fn find_transcript(claude_dir: &Path, session_id: &str, cwd: &str) -> Option<PathBuf> {
    let projects = claude_dir.join("projects");
    let file = format!("{session_id}.jsonl");
    let slug = project_slug(cwd).to_lowercase();
    let dirs: Vec<PathBuf> = fs::read_dir(&projects)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();

    let matching = dirs.iter().filter(|d| {
        d.file_name()
            .map(|n| n.to_string_lossy().to_lowercase() == slug)
            .unwrap_or(false)
    });
    for d in matching {
        let p = d.join(&file);
        if p.is_file() {
            return Some(p);
        }
    }
    dirs.iter().map(|d| d.join(&file)).find(|p| p.is_file())
}

/// Chemin utilisable localement pour le dossier de travail d'une session.
/// Sous WSL, `C:\dev\app` (session Windows) devient `/mnt/c/dev/app`.
pub fn local_path(cwd: &str) -> PathBuf {
    to_wsl_path(cwd, is_wsl())
}

fn to_wsl_path(cwd: &str, wsl: bool) -> PathBuf {
    let b = cwd.as_bytes();
    if wsl && b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        let rest = cwd[2..].replace('\\', "/");
        let drive = (b[0] as char).to_ascii_lowercase();
        return PathBuf::from(format!("/mnt/{drive}/{}", rest.trim_start_matches('/')));
    }
    PathBuf::from(cwd)
}

/// Dossier des sous-agents d'une session : `<projet>/<sessionId>/subagents`.
pub fn subagents_dir(transcript: &Path) -> PathBuf {
    transcript.with_extension("").join("subagents")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_matches_claude_naming() {
        assert_eq!(project_slug(r"C:\dev\mon-app"), "C--dev-mon-app");
        assert_eq!(project_slug("/home/me/my.app"), "-home-me-my-app");
    }

    #[test]
    fn windows_cwd_under_wsl() {
        assert_eq!(
            to_wsl_path(r"C:\dev\app\.claude\worktrees\x", true),
            PathBuf::from("/mnt/c/dev/app/.claude/worktrees/x")
        );
        assert_eq!(
            to_wsl_path(r"C:\dev\app", false),
            PathBuf::from(r"C:\dev\app")
        );
        assert_eq!(
            to_wsl_path("/home/me/app", true),
            PathBuf::from("/home/me/app")
        );
    }

    #[test]
    fn subagents_next_to_transcript() {
        let p = Path::new("/x/projects/p/abc.jsonl");
        assert_eq!(
            subagents_dir(p),
            PathBuf::from("/x/projects/p/abc/subagents")
        );
    }
}
