//! État des sessions en cours et de leurs sous-agents, reconstruit à chaque tick.

use crate::paths;
use crate::plan::{self, Ledger};
use crate::procs::ProcChecker;
use crate::transcript::Transcript;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// Un sous-agent sans écriture depuis ce délai est considéré au repos.
pub const AGENT_RUNNING_WINDOW: Duration = Duration::from_secs(120);
/// Les sous-agents terminés restent visibles ce temps-là (touche `a` pour tout voir).
pub const DONE_VISIBLE_FOR: Duration = Duration::from_secs(15 * 60);
/// Une session au repos reste « active » (affichée dans la grille) pendant ce délai.
pub const ACTIVE_WINDOW: Duration = Duration::from_secs(10 * 60);

/// Contenu de `sessions/<pid>.json`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionFile {
    pub pid: u32,
    pub session_id: String,
    pub cwd: String,
    pub name: Option<String>,
    pub status: Option<String>,
    pub started_at: Option<i64>,
    pub updated_at: Option<i64>,
    pub status_updated_at: Option<i64>,
    pub entrypoint: Option<String>,
    pub kind: Option<String>,
    pub version: Option<String>,
    pub pid_domain: Option<String>,
}

/// Contenu de `subagents/agent-<id>.meta.json`.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentMeta {
    pub agent_type: Option<String>,
    pub description: Option<String>,
    pub finished: Option<bool>,
    pub request_shape: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AgentStatus {
    Running,
    Idle,
    Done,
}

pub struct AgentState {
    pub id: String,
    pub meta: AgentMeta,
    meta_mtime: Option<SystemTime>,
    pub transcript: Transcript,
}

impl AgentState {
    pub fn status(&self) -> AgentStatus {
        if self.meta.finished == Some(true) {
            AgentStatus::Done
        } else if self.age() < AGENT_RUNNING_WINDOW {
            AgentStatus::Running
        } else {
            AgentStatus::Idle
        }
    }

    pub fn last_write(&self) -> Option<SystemTime> {
        self.transcript.mtime.or(self.meta_mtime)
    }

    pub fn age(&self) -> Duration {
        self.last_write()
            .map(crate::fmt::since)
            .unwrap_or(Duration::MAX)
    }

    pub fn label(&self) -> String {
        self.meta
            .description
            .clone()
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| self.id.clone())
    }

    pub fn kind(&self) -> String {
        self.meta
            .agent_type
            .clone()
            .unwrap_or_else(|| "agent".into())
    }
}

pub struct SessionState {
    pub info: SessionFile,
    pub alive: Option<bool>,
    pub transcript: Option<Transcript>,
    pub agents: HashMap<String, AgentState>,
    /// Registre superpowers du dossier de travail, s'il date de cette session.
    pub ledger: Option<Ledger>,
}

impl SessionState {
    fn new(info: SessionFile) -> Self {
        Self {
            info,
            alive: None,
            transcript: None,
            agents: HashMap::new(),
            ledger: None,
        }
    }

    /// Relit `.superpowers/sdd/*/progress.md` quand il a changé. Un registre
    /// antérieur au démarrage de la session appartient à un ancien plan : ignoré.
    fn refresh_ledger(&mut self) {
        if self.alive == Some(false) || self.info.cwd.is_empty() {
            self.ledger = None;
            return;
        }
        let cwd = paths::local_path(&self.info.cwd);
        let started = self.info.started_at.and_then(|ms| {
            SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(ms.max(0) as u64))
        });
        let found = plan::find_ledger(&cwd).filter(|(_, m)| started.is_none_or(|s| *m >= s));
        let Some((path, mtime)) = found else {
            self.ledger = None;
            return;
        };
        let unchanged = self
            .ledger
            .as_ref()
            .is_some_and(|l| l.path == path && l.mtime == Some(mtime));
        if !unchanged {
            self.ledger = plan::read_ledger(&path, &cwd);
        }
    }

    pub fn title(&self) -> String {
        self.transcript
            .as_ref()
            .and_then(|t| t.title.clone())
            .or_else(|| self.info.name.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| crate::fmt::base_name(&self.info.cwd))
    }

    pub fn is_busy(&self) -> bool {
        self.alive != Some(false) && self.info.status.as_deref() == Some("busy")
    }

    /// Tâches en arrière-plan encore en cours (commande, agent async). Celles
    /// lancées avant le démarrage du processus actuel sont mortes avec l'ancien.
    pub fn background_tasks(&self) -> usize {
        if self.alive == Some(false) {
            return 0;
        }
        let Some(t) = &self.transcript else { return 0 };
        let started = self.info.started_at;
        t.background
            .values()
            .filter(|ts| match (ts, started) {
                (Some(ts), Some(ms)) => ts.timestamp_millis() >= ms,
                _ => true,
            })
            .count()
    }

    /// Dernière activité connue : écriture de la transcription ou mise à jour du statut.
    pub fn last_activity(&self) -> Option<SystemTime> {
        let t = self.transcript.as_ref().and_then(|t| t.mtime);
        let s = self.info.updated_at.and_then(|ms| {
            SystemTime::UNIX_EPOCH.checked_add(Duration::from_millis(ms.max(0) as u64))
        });
        t.max(s)
    }

    /// Session ouverte qui travaille, a un agent ou une tâche de fond en cours, ou a bougé récemment.
    pub fn is_active(&self) -> bool {
        if self.alive == Some(false) {
            return false;
        }
        let recent = self
            .last_activity()
            .map(|t| crate::fmt::since(t) < ACTIVE_WINDOW)
            .unwrap_or(false);
        self.is_busy() || self.running_agents() > 0 || self.background_tasks() > 0 || recent
    }

    pub fn running_agents(&self) -> usize {
        self.agents
            .values()
            .filter(|a| a.status() == AgentStatus::Running)
            .count()
    }

    fn refresh_agents(&mut self) {
        let Some(t) = &self.transcript else { return };
        let dir = paths::subagents_dir(&t.path);
        let Ok(entries) = fs::read_dir(&dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_suffix(".meta.json") else {
                continue;
            };
            let id = id.strip_prefix("agent-").unwrap_or(id).to_string();
            let meta_path = entry.path();
            let meta_mtime = entry.metadata().and_then(|m| m.modified()).ok();

            let agent = self.agents.entry(id.clone()).or_insert_with(|| AgentState {
                transcript: Transcript::new(dir.join(format!("agent-{id}.jsonl"))),
                id,
                meta: AgentMeta::default(),
                meta_mtime: None,
            });
            if agent.meta_mtime != meta_mtime || agent.meta_mtime.is_none() {
                if let Some(meta) = fs::read_to_string(&meta_path)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                {
                    agent.meta = meta;
                }
                agent.meta_mtime = meta_mtime;
            }
            // Les vieux agents terminés ne sont lus qu'à la demande (sélection).
            let recent = meta_mtime
                .map(|m| crate::fmt::since(m) < DONE_VISIBLE_FOR)
                .unwrap_or(true);
            if agent.meta.finished != Some(true) || (recent && !agent.transcript.loaded) {
                agent.transcript.poll();
            } else if agent.transcript.mtime.is_none() {
                agent.transcript.mtime = fs::metadata(&agent.transcript.path)
                    .and_then(|m| m.modified())
                    .ok();
            }
        }
    }
}

pub struct Store {
    pub claude_dir: PathBuf,
    pub sessions: HashMap<String, SessionState>,
    pub error: Option<String>,
    procs: ProcChecker,
}

impl Store {
    pub fn new(claude_dir: PathBuf) -> Self {
        Self {
            claude_dir,
            sessions: HashMap::new(),
            error: None,
            procs: ProcChecker::new(paths::is_wsl()),
        }
    }

    pub fn refresh(&mut self) {
        let dir = self.claude_dir.join("sessions");
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => {
                self.error = Some(format!("{}: {e}", dir.display()));
                return;
            }
        };
        self.error = None;

        let mut seen: HashSet<String> = HashSet::new();
        let mut unreadable_pids: HashSet<u32> = HashSet::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let parsed = fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str::<SessionFile>(&s).ok());
            match parsed {
                Some(info) if !info.session_id.is_empty() => {
                    seen.insert(info.session_id.clone());
                    self.sessions
                        .entry(info.session_id.clone())
                        .and_modify(|s| s.info = info.clone())
                        .or_insert_with(|| SessionState::new(info));
                }
                // Fichier en cours de réécriture : on garde la session telle quelle.
                _ => {
                    if let Some(pid) = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .and_then(|s| s.parse().ok())
                    {
                        unreadable_pids.insert(pid);
                    }
                }
            }
        }
        self.sessions
            .retain(|sid, s| seen.contains(sid) || unreadable_pids.contains(&s.info.pid));

        self.procs.refresh();
        for s in self.sessions.values_mut() {
            s.alive = self
                .procs
                .is_alive(s.info.pid, s.info.pid_domain.as_deref());
            if s.transcript.is_none() {
                s.transcript =
                    paths::find_transcript(&self.claude_dir, &s.info.session_id, &s.info.cwd)
                        .map(Transcript::new);
            }
            if let Some(t) = s.transcript.as_mut() {
                t.poll();
            }
            s.refresh_agents();
            s.refresh_ledger();
        }
    }

    /// Charge la transcription d'un agent terminé quand on le sélectionne.
    pub fn ensure_agent_loaded(&mut self, sid: &str, aid: &str) {
        if let Some(a) = self
            .sessions
            .get_mut(sid)
            .and_then(|s| s.agents.get_mut(aid))
        {
            if !a.transcript.loaded {
                a.transcript.poll();
            }
        }
    }
}
