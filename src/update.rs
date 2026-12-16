//! Nouvelle version disponible et commande `ccmiru update`.
//!
//! GitHub redirige `releases/latest` vers `releases/tag/x.y.z` : un simple HEAD
//! avec curl suffit pour connaître la dernière version, sans API ni jeton.

use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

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

const RELEASE_URL: &str = "https://github.com/haruka-7/ccmiru/releases/latest";

/// `curl` sous Unix, `curl.exe` sous Windows (évite l'alias PowerShell), avec
/// `--ssl-no-revoke` : les proxys d'entreprise bloquent la vérification de révocation.
fn curl() -> Command {
    let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    if cfg!(windows) {
        cmd.arg("--ssl-no-revoke");
    }
    cmd
}

/// Dernière version publiée, lue dans la redirection de `releases/latest`.
pub fn fetch_latest() -> Result<String, String> {
    let out = curl()
        .args(["-sSI", "--max-time", "10", RELEASE_URL])
        .output()
        .map_err(|e| format!("curl not found ({e})"))?;
    parse_location(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| "unreadable GitHub response".to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Disabled,
    Pending,
    UpToDate,
    Available(String),
    Unknown,
}

fn status_from(r: Result<String, String>) -> Status {
    match r {
        Ok(v) if is_newer(&v, CURRENT) => Status::Available(v),
        Ok(_) => Status::UpToDate,
        Err(_) => Status::Unknown,
    }
}

/// Vérification unique au démarrage, dans un thread : l'interface n'attend jamais.
pub struct UpdateCheck {
    rx: Option<Receiver<Result<String, String>>>,
    status: Status,
}

impl UpdateCheck {
    pub fn disabled() -> Self {
        Self {
            rx: None,
            status: Status::Disabled,
        }
    }

    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(fetch_latest());
        });
        Self {
            rx: Some(rx),
            status: Status::Pending,
        }
    }

    /// Sans attente : à appeler à chaque tick.
    pub fn poll(&mut self) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(r) => self.finish(r),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.finish(Err("no answer".into())),
            }
        }
    }

    /// Attend la réponse (modes non interactifs) ; `Unknown` au-delà du délai.
    pub fn wait(&mut self, timeout: Duration) {
        if let Some(rx) = &self.rx {
            let r = rx
                .recv_timeout(timeout)
                .unwrap_or_else(|_| Err("timeout".into()));
            self.finish(r);
        }
    }

    fn finish(&mut self, r: Result<String, String>) {
        self.status = status_from(r);
        self.rx = None;
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn available(&self) -> Option<&str> {
        match &self.status {
            Status::Available(v) => Some(v),
            _ => None,
        }
    }
}

/// Supprime le `ccmiru.exe.old` laissé par le script d'installation Windows.
pub fn cleanup_old_exe() {
    if !cfg!(windows) {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_exe(&exe));
    }
}

const INSTALLER_URL: &str =
    "https://github.com/haruka-7/ccmiru/releases/latest/download/ccmiru-installer";

/// Dossier des binaires de cargo (`$CARGO_HOME/bin`, sinon `~/.cargo/bin`), canonicalisé.
fn cargo_bin() -> Option<PathBuf> {
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            let user = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
            Some(PathBuf::from(user).join(".cargo"))
        })?;
    home.join("bin").canonicalize().ok()
}

/// Windows renvoie des chemins `\\?\C:\…` une fois canonicalisés : le script et
/// l'affichage attendent la forme ordinaire.
fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => p.to_path_buf(),
    }
}

/// Crée le dossier et échoue s'il existe déjà : jamais de dossier préparé par un tiers.
fn create_new_dir(p: &Path) -> std::io::Result<()> {
    std::fs::create_dir(p)
}

fn exit_code(status: std::process::ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

/// Sous-commande `ccmiru update`. Renvoie le code de sortie du processus.
pub fn run(yes: bool) -> anyhow::Result<i32> {
    let latest =
        fetch_latest().map_err(|e| anyhow::anyhow!("cannot check the latest version: {e}"))?;
    if !is_newer(&latest, CURRENT) {
        println!("ccmiru {CURRENT} is up to date");
        return Ok(0);
    }
    let exe = std::env::current_exe()?.canonicalize()?;
    let dir = exe
        .parent()
        .ok_or_else(|| anyhow::anyhow!("cannot find the folder of the ccmiru binary"))?;
    let method = method(dir, cargo_bin().as_deref());
    if !yes {
        let how = match &method {
            Method::Cargo => "cargo install ccmiru --locked".to_string(),
            Method::Installer(d) => format!("the installer in {}", strip_verbatim(d).display()),
        };
        print!("Update ccmiru {CURRENT} to {latest} with {how}? [y/N] ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        if !confirmed(&answer) {
            println!("Update cancelled");
            return Ok(0);
        }
    }
    match method {
        Method::Cargo => run_cargo(&exe),
        Method::Installer(dir) => run_installer(&strip_verbatim(&dir)),
    }
}

fn run_cargo(exe: &Path) -> anyhow::Result<i32> {
    // Windows ne remplace pas un exécutable en cours d'exécution, mais le renomme.
    let old = old_exe(exe);
    if cfg!(windows) {
        if old.exists() && std::fs::remove_file(&old).is_err() {
            anyhow::bail!(
                "cannot remove {}. Close every running ccmiru and retry.",
                old.display()
            );
        }
        std::fs::rename(exe, &old)?;
    }
    if cfg!(windows) {
        eprintln!(
            "If interrupted, rename {} back to {}",
            old.display(),
            exe.display()
        );
    }
    let status = Command::new("cargo")
        .args(["install", "ccmiru", "--locked"])
        .status();
    let code = status.as_ref().map(|s| exit_code(*s)).unwrap_or(1);
    if cfg!(windows) && code != 0 {
        let _ = std::fs::rename(&old, exe);
    }
    status
        .map(|_| code)
        .map_err(|e| anyhow::anyhow!("cannot run cargo: {e}"))
}

fn run_installer(dir: &Path) -> anyhow::Result<i32> {
    let tmp = std::env::temp_dir().join(format!("ccmiru-update-{}", std::process::id()));
    create_new_dir(&tmp)?;
    let result = download_and_run(&tmp, dir);
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

fn download_and_run(tmp: &Path, dir: &Path) -> anyhow::Result<i32> {
    let ext = if cfg!(windows) { "ps1" } else { "sh" };
    let script = tmp.join(format!("ccmiru-installer.{ext}"));
    let dl = curl()
        .args(["-fsSL", "--max-time", "60", "-o"])
        .arg(&script)
        .arg(format!("{INSTALLER_URL}.{ext}"))
        .status()
        .map_err(|e| anyhow::anyhow!("curl not found ({e})"))?;
    if !dl.success() {
        anyhow::bail!("cannot download the installer");
    }
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
        c
    } else {
        Command::new("sh")
    };
    let status = cmd
        .arg(&script)
        .env("CCMIRU_INSTALL_DIR", dir)
        .status()
        .map_err(|e| anyhow::anyhow!("cannot run the installer: {e}"))?;
    Ok(exit_code(status))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_windows_verbatim_prefix() {
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\C:\Users\u\.local\bin")),
            PathBuf::from(r"C:\Users\u\.local\bin")
        );
        assert_eq!(
            strip_verbatim(Path::new("/home/u/bin")),
            PathBuf::from("/home/u/bin")
        );
    }

    #[test]
    fn temp_dir_must_be_new() {
        let p = std::env::temp_dir().join(format!("ccmiru-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        assert!(create_new_dir(&p).is_ok());
        assert!(create_new_dir(&p).is_err());
        let _ = std::fs::remove_dir_all(&p);
    }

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

    #[test]
    fn maps_check_result_to_status() {
        assert_eq!(
            status_from(Ok("99.0.0".into())),
            Status::Available("99.0.0".into())
        );
        assert_eq!(status_from(Ok(CURRENT.into())), Status::UpToDate);
        assert_eq!(status_from(Ok("0.0.1".into())), Status::UpToDate);
        assert_eq!(status_from(Err("network".into())), Status::Unknown);
    }
}
