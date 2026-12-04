//! Avancement d'une session : sa liste de tâches et, s'il existe, le registre
//! d'exécution de plan écrit par superpowers (`.superpowers/sdd/<plan>/progress.md`).
//!
//! La liste de tâches est reconstruite en rejouant, dans l'ordre de la
//! transcription, les appels aux outils qui la tiennent : `update_plan` (app
//! desktop), `wrap_up` qui clôt le tour et coche toute la liste, et `TodoWrite` (CLI).

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    Pending,
    InProgress,
    Completed,
}

impl StepStatus {
    fn parse(s: &str) -> Self {
        match s {
            "in_progress" => Self::InProgress,
            "completed" => Self::Completed,
            _ => Self::Pending,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanStep {
    pub content: String,
    pub status: StepStatus,
}

/// Liste de tâches d'une session.
#[derive(Clone, Debug, Default)]
pub struct TaskList {
    pub steps: Vec<PlanStep>,
}

impl TaskList {
    /// Applique un appel d'outil s'il concerne la liste de tâches. Renvoie `true`
    /// quand l'appel a été reconnu.
    pub fn apply_tool(&mut self, name: &str, input: &Value) -> bool {
        if name == "TodoWrite" {
            self.replace(&input["todos"]);
            true
        } else if name.ends_with("__update_plan") {
            self.update_plan(input);
            true
        } else if name.ends_with("__wrap_up") && name.contains("ccd_turn") {
            // L'app coche toute la liste à la clôture du tour, étapes restantes comprises.
            for s in &mut self.steps {
                s.status = StepStatus::Completed;
            }
            true
        } else {
            false
        }
    }

    fn replace(&mut self, items: &Value) {
        let Some(items) = items.as_array() else {
            return;
        };
        self.steps = items
            .iter()
            .filter_map(|i| {
                let content = i["content"].as_str()?.trim().to_string();
                Some(PlanStep {
                    content,
                    status: StepStatus::parse(i["status"].as_str().unwrap_or("")),
                })
            })
            .collect();
    }

    fn update_plan(&mut self, input: &Value) {
        if input["items"].is_array() {
            self.replace(&input["items"]);
        }
        if input["advance"].as_bool() == Some(true) {
            self.advance();
        }
        // Numéros d'étape comptés à partir de 1.
        if let Some(done) = input["done"].as_array() {
            for n in done.iter().filter_map(Value::as_u64) {
                self.set(n, StepStatus::Completed);
            }
        }
        if let Some(n) = input["start"].as_u64() {
            self.set(n, StepStatus::InProgress);
        }
    }

    fn set(&mut self, n: u64, status: StepStatus) {
        if let Some(s) = (n as usize)
            .checked_sub(1)
            .and_then(|i| self.steps.get_mut(i))
        {
            s.status = status;
        }
    }

    /// Termine l'étape en cours et démarre la suivante encore à faire.
    fn advance(&mut self) {
        let current = self
            .steps
            .iter()
            .position(|s| s.status == StepStatus::InProgress);
        if let Some(i) = current {
            self.steps[i].status = StepStatus::Completed;
        }
        let from = current.map(|i| i + 1).unwrap_or(0);
        let next = (from..self.steps.len())
            .chain(0..from)
            .find(|&i| self.steps[i].status == StepStatus::Pending);
        if let Some(i) = next {
            self.steps[i].status = StepStatus::InProgress;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn completed(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| s.status == StepStatus::Completed)
            .count()
    }

    pub fn current(&self) -> Option<&PlanStep> {
        self.steps
            .iter()
            .find(|s| s.status == StepStatus::InProgress)
    }
}

// ── Registre superpowers ────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskState {
    Pending,
    /// Confiée à un sous-agent qui l'implémente.
    Running,
    /// Corrections après relecture : « fix round 1/5 ».
    Fixing(String),
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerTask {
    pub n: u32,
    pub title: String,
    pub state: TaskState,
    /// Identifiant du sous-agent qui implémente la tâche.
    pub implementer: Option<String>,
    /// Texte entre parenthèses de la dernière ligne « complete (…) ».
    pub result: Option<String>,
    /// Remarques mineures reportées à la fin.
    pub deferred: usize,
}

#[derive(Clone, Debug)]
pub struct Ledger {
    pub path: PathBuf,
    pub mtime: Option<SystemTime>,
    /// Nom du fichier de plan, sans chemin.
    pub plan_name: String,
    pub tasks: Vec<LedgerTask>,
}

impl Ledger {
    pub fn done(&self) -> usize {
        self.tasks
            .iter()
            .filter(|t| t.state == TaskState::Done)
            .count()
    }

    pub fn current(&self) -> Option<&LedgerTask> {
        self.tasks
            .iter()
            .find(|t| matches!(t.state, TaskState::Running | TaskState::Fixing(_)))
    }
}

/// `progress.md` le plus récent sous `<cwd>/.superpowers/sdd/*/`.
pub fn find_ledger(cwd: &Path) -> Option<(PathBuf, SystemTime)> {
    fs::read_dir(cwd.join(".superpowers").join("sdd"))
        .ok()?
        .flatten()
        .map(|e| e.path().join("progress.md"))
        .filter_map(|p| {
            let m = fs::metadata(&p).and_then(|m| m.modified()).ok()?;
            Some((p, m))
        })
        .max_by_key(|(_, m)| *m)
}

/// Lit un registre et les titres des tâches dans le plan qu'il référence.
pub fn read_ledger(path: &Path, cwd: &Path) -> Option<Ledger> {
    let text = fs::read_to_string(path).ok()?;
    let mtime = fs::metadata(path).and_then(|m| m.modified()).ok();
    let plan_rel = plan_path(&text, path);
    let titles = plan_rel
        .as_deref()
        .and_then(|rel| {
            // Le plan est relatif à la racine du dépôt : le cwd, ou un parent
            // quand la session tourne dans un worktree sous le dépôt.
            cwd.ancestors().map(|d| d.join(rel)).find(|p| p.is_file())
        })
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|plan| plan_titles(&plan))
        .unwrap_or_default();
    let plan_name = plan_rel
        .as_deref()
        .and_then(|p| p.rsplit(['/', '\\']).next())
        .map(str::to_string)
        .unwrap_or_else(|| {
            path.parent()
                .and_then(|d| d.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
    Some(Ledger {
        path: path.to_path_buf(),
        mtime,
        plan_name,
        tasks: parse_progress(&text, &titles),
    })
}

/// Chemin du plan : fichier `plan-path` à côté du registre, sinon l'en-tête
/// `# SDD ledger — plan: <chemin>`.
fn plan_path(progress: &str, ledger: &Path) -> Option<String> {
    let from_file = ledger
        .parent()
        .and_then(|d| fs::read_to_string(d.join("plan-path")).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    from_file.or_else(|| {
        let first = progress.lines().next()?;
        let (_, p) = first.split_once("plan:")?;
        Some(p.trim().to_string()).filter(|s| !s.is_empty())
    })
}

/// Titres `### Task N: titre` du plan, dans l'ordre.
pub fn plan_titles(plan: &str) -> Vec<(u32, String)> {
    plan.lines()
        .filter_map(|l| {
            let rest = l.trim_start().strip_prefix("### Task ")?;
            let (n, title) = rest.split_once(':')?;
            Some((n.trim().parse().ok()?, title.trim().replace('`', "")))
        })
        .collect()
}

/// Interprète les lignes `Task N: …` du registre.
pub fn parse_progress(text: &str, titles: &[(u32, String)]) -> Vec<LedgerTask> {
    let mut tasks: Vec<LedgerTask> = titles
        .iter()
        .map(|(n, t)| new_task(*n, t.clone()))
        .collect();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("Task ") else {
            continue;
        };
        let Some((n, event)) = rest.split_once(':') else {
            continue;
        };
        let Ok(n) = n.trim().parse::<u32>() else {
            continue;
        };
        let event = event.trim();
        let i = match tasks.iter().position(|t| t.n == n) {
            Some(i) => i,
            None => {
                tasks.push(new_task(n, String::new()));
                tasks.len() - 1
            }
        };
        let task = &mut tasks[i];
        if let Some(rest) = event.strip_prefix("dispatched") {
            task.state = TaskState::Running;
            if let Some(id) = word_after(rest, "implementer ") {
                task.implementer = Some(id);
            }
        } else if let Some(rest) = event.strip_prefix("fix round") {
            let round = rest.split_whitespace().next().unwrap_or("").to_string();
            task.state = TaskState::Fixing(round);
        } else if let Some(rest) = event.strip_prefix("complete") {
            task.state = TaskState::Done;
            task.result = parenthesized(rest).map(|r| review_part(&r));
        } else if event.starts_with("minor") {
            task.deferred += 1;
        }
    }
    tasks.sort_by_key(|t| t.n);
    tasks
}

fn new_task(n: u32, title: String) -> LedgerTask {
    LedgerTask {
        n,
        title,
        state: TaskState::Pending,
        implementer: None,
        result: None,
        deferred: 0,
    }
}

fn word_after(s: &str, key: &str) -> Option<String> {
    let (_, rest) = s.split_once(key)?;
    let w: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    Some(w).filter(|w| !w.is_empty())
}

/// « commits a..b, review clean » -> « review clean ».
fn review_part(r: &str) -> String {
    r.rsplit(", ")
        .find(|p| p.starts_with("review"))
        .unwrap_or(r)
        .to_string()
}

fn parenthesized(s: &str) -> Option<String> {
    let start = s.find('(')?;
    let end = s.rfind(')')?;
    Some(s[start + 1..end].trim().to_string()).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn steps(l: &TaskList) -> Vec<StepStatus> {
        l.steps.iter().map(|s| s.status).collect()
    }

    #[test]
    fn replays_update_plan_calls() {
        use StepStatus::*;
        let mut l = TaskList::default();
        let tool = "mcp__ccd_turn__update_plan";
        l.apply_tool(
            tool,
            &json!({"items": [
                {"content": "Read", "status": "in_progress"},
                {"content": "Write", "status": "pending"},
                {"content": "Test", "status": "pending"},
                {"content": "Ship", "status": "pending"}]}),
        );
        assert_eq!(steps(&l), [InProgress, Pending, Pending, Pending]);
        l.apply_tool(tool, &json!({"advance": true}));
        assert_eq!(steps(&l), [Completed, InProgress, Pending, Pending]);
        l.apply_tool(tool, &json!({"done": [2], "start": 4}));
        assert_eq!(steps(&l), [Completed, Completed, Pending, InProgress]);
        assert_eq!(l.current().unwrap().content, "Ship");
        assert_eq!(l.completed(), 2);
        l.apply_tool("mcp__ccd_turn__wrap_up", &json!({"recap": "ok"}));
        assert_eq!(steps(&l), [Completed, Completed, Completed, Completed]);
        assert!(!l.apply_tool("Bash", &json!({"command": "ls"})));
    }

    #[test]
    fn reads_todo_write() {
        let mut l = TaskList::default();
        l.apply_tool(
            "TodoWrite",
            &json!({"todos": [
                {"content": "A", "status": "completed", "activeForm": "Doing A"},
                {"content": "B", "status": "in_progress", "activeForm": "Doing B"}]}),
        );
        assert_eq!(l.completed(), 1);
        assert_eq!(l.current().unwrap().content, "B");
    }

    #[test]
    fn parses_superpowers_ledger() {
        let plan = "# Plan\n### Task 1: Module `cart`\n### Task 2: Route\n### Task 3: Page\n";
        let progress = "# SDD ledger — plan: docs/plans/p.md\n\
            ## Progress\n\
            Task 1: dispatched (base d46, implementer a63a347c, sonnet)\n\
            Task 1: complete (commits d46..038, review clean)\n\
            Task 2: dispatched (base 038, implementer a66eb9ca, sonnet)\n\
            Task 2: minor (deferred): naming\n\
            Task 2: fix round 1/5 (1 addressed, 0 open)\n";
        let tasks = parse_progress(progress, &plan_titles(plan));
        assert_eq!(tasks.len(), 3);
        assert_eq!(tasks[0].title, "Module cart");
        assert_eq!(tasks[0].state, TaskState::Done);
        assert_eq!(tasks[0].result.as_deref(), Some("review clean"));
        assert_eq!(tasks[1].state, TaskState::Fixing("1/5".into()));
        assert_eq!(tasks[1].implementer.as_deref(), Some("a66eb9ca"));
        assert_eq!(tasks[1].deferred, 1);
        assert_eq!(tasks[2].state, TaskState::Pending);
    }
}
