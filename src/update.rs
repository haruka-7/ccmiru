//! Nouvelle version disponible et commande `ccmiru update`.
//!
//! GitHub redirige `releases/latest` vers `releases/tag/x.y.z` : un simple HEAD
//! avec curl suffit pour connaître la dernière version, sans API ni jeton.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Comment la mise à jour sera installée.
#[derive(Debug, PartialEq)]
pub enum Method {
    /// Binaire installé par `cargo install`.
    Cargo,
    /// Script d'installation du dépôt, lancé dans ce dossier.
    Installer(PathBuf),
}

/// Version lue dans l'en-tête `Location` d'une réponse HTTP (nom insensible à la casse).
pub fn parse_location(headers: &str) -> Option<String> {
    headers.lines().find_map(|l| {
        let (name, value) = l.split_once(':')?;
        if !name.trim().eq_ignore_ascii_case("location") {
            return None;
        }
        let version = value.trim().rsplit_once("/releases/tag/")?.1;
        parse_version(version).map(|_| version.to_string())
    })
}

/// `x.y.z` uniquement : une pré-version ou un préfixe `v` est refusé.
pub fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let mut it = v.split('.');
    let parts = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    it.next().is_none().then_some(parts)
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Les chemins sont déjà canonicalisés par l'appelant.
pub fn method(exe_dir: &Path, cargo_bin: Option<&Path>) -> Method {
    if Some(exe_dir) == cargo_bin {
        Method::Cargo
    } else {
        Method::Installer(exe_dir.to_path_buf())
    }
}

/// Nom que le script Windows donne au binaire en cours d'exécution.
pub fn old_exe(exe: &Path) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(".old");
    PathBuf::from(name)
}

/// Seuls `y` et `yes` valent accord ; une ligne vide ou la fin de l'entrée refusent.
pub fn confirmed(answer: &str) -> bool {
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// Une valeur vide ne désactive rien.
pub fn disabled_by_env(value: Option<&OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_version_from_redirect() {
        let h = "HTTP/1.1 302 Found\nLocation: https://github.com/haruka-7/ccmiru/releases/tag/0.1.8\n\n";
        assert_eq!(parse_location(h).as_deref(), Some("0.1.8"));
        assert_eq!(parse_location("HTTP/1.1 200 OK\n\n"), None);
        assert_eq!(
            parse_location(
                "Location: https://github.com/haruka-7/ccmiru/releases/tag/0.2.0-beta.1\n"
            ),
            None
        );
    }

    #[test]
    fn reads_lowercase_location_with_crlf() {
        let h = "HTTP/2 302\r\nlocation: https://github.com/haruka-7/ccmiru/releases/tag/0.1.10\r\n\r\n";
        assert_eq!(parse_location(h).as_deref(), Some("0.1.10"));
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.1.8", "0.1.7"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.7", "0.1.7"));
        assert!(!is_newer("0.1.6", "0.1.7"));
        assert!(!is_newer("v0.1.8", "0.1.7"));
        assert!(!is_newer("0.1.8-rc.1", "0.1.7"));
        assert_eq!(parse_version("0.1"), None);
    }

    #[test]
    fn picks_update_method() {
        let cargo = Path::new("/home/u/.cargo/bin");
        assert_eq!(method(cargo, Some(cargo)), Method::Cargo);
        let local = Path::new("/home/u/.local/bin");
        assert_eq!(
            method(local, Some(cargo)),
            Method::Installer(local.to_path_buf())
        );
        assert_eq!(method(local, None), Method::Installer(local.to_path_buf()));
    }

    #[test]
    fn names_old_binary() {
        assert_eq!(
            old_exe(Path::new("C:/bin/ccmiru.exe")),
            PathBuf::from("C:/bin/ccmiru.exe.old")
        );
    }

    #[test]
    fn accepts_only_yes() {
        for a in ["y", "Y", "yes", "YES", " y\n", "yes\r\n"] {
            assert!(confirmed(a), "{a:?}");
        }
        for a in ["", "\n", "n", "no", "yep", "o"] {
            assert!(!confirmed(a), "{a:?}");
        }
    }

    #[test]
    fn disabled_by_env_needs_a_value() {
        assert!(!disabled_by_env(None));
        assert!(!disabled_by_env(Some(OsStr::new(""))));
        assert!(disabled_by_env(Some(OsStr::new("1"))));
    }
}
