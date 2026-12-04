//! Lecture incrémentale d'une transcription JSONL (session ou sous-agent).
//!
//! On mémorise la position atteinte dans le fichier et on ne relit que les octets
//! ajoutés depuis. Le format n'est pas documenté : tout est lu via `serde_json::Value`
//! et chaque champ absent est simplement ignoré.

use crate::fmt::{one_line, short_path};
use crate::plan::TaskList;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::SystemTime;

/// Au premier chargement, on ne lit que la fin des très gros fichiers.
const MAX_INITIAL_BYTES: u64 = 8 * 1024 * 1024;
const FEED_CAP: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedKind {
    Prompt,
    Text,
    Tool,
    Error,
}

#[derive(Clone, Debug)]
pub struct FeedLine {
    pub ts: Option<DateTime<Utc>>,
    pub kind: FeedKind,
    pub label: String,
    pub text: String,
}

pub struct Transcript {
    pub path: PathBuf,
    offset: u64,
    partial: Vec<u8>,
    skip_first_line: bool,
    pub loaded: bool,
    pub mtime: Option<SystemTime>,
    pub model: Option<String>,
    /// Taille du contexte au dernier appel : entrée + cache lu + cache créé.
    pub ctx_tokens: u64,
    pub out_tokens: u64,
    pub last_ts: Option<DateTime<Utc>>,
    pub git_branch: Option<String>,
    pub title: Option<String>,
    pub last_stop_reason: Option<String>,
    pub feed: VecDeque<FeedLine>,
    /// Liste de tâches tenue par la session (update_plan, TodoWrite).
    pub tasks: TaskList,
    /// Tâches lancées en arrière-plan (commande Bash, agent async) sans
    /// notification de fin : identifiant -> heure de lancement.
    pub background: BTreeMap<String, Option<DateTime<Utc>>>,
    last_message_id: Option<String>,
    pub error: Option<String>,
}

impl Transcript {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: 0,
            partial: Vec::new(),
            skip_first_line: false,
            loaded: false,
            mtime: None,
            model: None,
            ctx_tokens: 0,
            out_tokens: 0,
            last_ts: None,
            git_branch: None,
            title: None,
            last_stop_reason: None,
            feed: VecDeque::new(),
            tasks: TaskList::default(),
            background: BTreeMap::new(),
            last_message_id: None,
            error: None,
        }
    }

    fn reset(&mut self) {
        *self = Self::new(std::mem::take(&mut self.path));
    }

    /// Lit les lignes ajoutées depuis le dernier appel.
    pub fn poll(&mut self) {
        let meta = match fs::metadata(&self.path) {
            Ok(m) => m,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        self.error = None;
        self.mtime = meta.modified().ok();
        let len = meta.len();
        if len < self.offset {
            self.reset();
        }
        if !self.loaded && len > MAX_INITIAL_BYTES {
            self.offset = len - MAX_INITIAL_BYTES;
            self.skip_first_line = true;
        }
        if len > self.offset {
            if let Err(e) = self.read_from_offset(len) {
                self.error = Some(e.to_string());
                return;
            }
        }
        self.loaded = true;
    }

    fn read_from_offset(&mut self, len: u64) -> std::io::Result<()> {
        let mut f = File::open(&self.path)?;
        f.seek(SeekFrom::Start(self.offset))?;
        let mut buf = Vec::with_capacity((len - self.offset) as usize);
        f.take(len - self.offset).read_to_end(&mut buf)?;
        self.offset += buf.len() as u64;

        let mut data = std::mem::take(&mut self.partial);
        data.extend_from_slice(&buf);
        let mut start = 0;
        while let Some(pos) = data[start..].iter().position(|&b| b == b'\n') {
            let line = &data[start..start + pos];
            start += pos + 1;
            if std::mem::take(&mut self.skip_first_line) {
                continue;
            }
            if let Ok(v) = serde_json::from_slice::<Value>(line) {
                self.ingest(&v);
            }
        }
        data.drain(..start);
        self.partial = data;
        Ok(())
    }

    fn push(
        &mut self,
        ts: Option<DateTime<Utc>>,
        kind: FeedKind,
        label: impl Into<String>,
        text: impl Into<String>,
    ) {
        if self.feed.len() >= FEED_CAP {
            self.feed.pop_front();
        }
        self.feed.push_back(FeedLine {
            ts,
            kind,
            label: label.into(),
            text: text.into(),
        });
    }

    pub fn ingest(&mut self, v: &Value) {
        let ts = v["timestamp"]
            .as_str()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.with_timezone(&Utc));
        if ts.is_some() {
            self.last_ts = ts;
        }
        if let Some(b) = v["gitBranch"].as_str().filter(|b| !b.is_empty()) {
            self.git_branch = Some(b.to_string());
        }
        match v["type"].as_str().unwrap_or("") {
            "assistant" => self.ingest_assistant(v, ts),
            "user" => {
                self.track_background(v, ts);
                self.ingest_user(v, ts);
            }
            // Une notification arrive d'abord dans la file d'attente de la session.
            "queue-operation" => {
                if let Some(c) = v["content"].as_str() {
                    self.end_background(c);
                }
            }
            "custom-title" => {
                if let Some(t) = v["customTitle"].as_str() {
                    self.title = Some(t.to_string());
                }
            }
            "agent-name" if self.title.is_none() => {
                self.title = v["agentName"].as_str().map(str::to_string);
            }
            _ => {}
        }
    }

    fn ingest_assistant(&mut self, v: &Value, ts: Option<DateTime<Utc>>) {
        let msg = &v["message"];
        if let Some(m) = msg["model"].as_str().filter(|m| !m.starts_with('<')) {
            self.model = Some(m.to_string());
        }
        if let Some(r) = msg["stop_reason"].as_str() {
            self.last_stop_reason = Some(r.to_string());
        }
        let usage = &msg["usage"];
        if usage.is_object() {
            let n = |k: &str| usage[k].as_u64().unwrap_or(0);
            self.ctx_tokens =
                n("input_tokens") + n("cache_read_input_tokens") + n("cache_creation_input_tokens");
            // Un même message est découpé en plusieurs lignes qui répètent son `usage`.
            let id = msg["id"]
                .as_str()
                .or(v["requestId"].as_str())
                .map(str::to_string);
            if id.is_none() || id != self.last_message_id {
                self.out_tokens += n("output_tokens");
                self.last_message_id = id;
            }
        }
        let Some(items) = msg["content"].as_array() else {
            return;
        };
        for item in items {
            match item["type"].as_str().unwrap_or("") {
                "text" => {
                    let t = one_line(item["text"].as_str().unwrap_or(""), 400);
                    if !t.is_empty() {
                        self.push(ts, FeedKind::Text, "", t);
                    }
                }
                "tool_use" => {
                    let name = item["name"].as_str().unwrap_or("?");
                    let mut summary = tool_summary(name, &item["input"]);
                    if self.tasks.apply_tool(name, &item["input"]) && name.ends_with("update_plan")
                    {
                        summary = task_list_summary(&self.tasks);
                    }
                    self.push(ts, FeedKind::Tool, tool_label(name), summary);
                }
                _ => {}
            }
        }
    }

    /// Lancement et fin des tâches en arrière-plan, lus dans les messages `user`.
    fn track_background(&mut self, v: &Value, ts: Option<DateTime<Utc>>) {
        let r = &v["toolUseResult"];
        // Commande lancée avec run_in_background, ou déplacée en arrière-plan à son délai.
        if let Some(id) = r["backgroundTaskId"].as_str() {
            self.background.insert(id.to_string(), ts);
        }
        if r["status"].as_str() == Some("async_launched") {
            if let Some(id) = r["agentId"].as_str() {
                self.background.insert(id.to_string(), ts);
            }
        }
        // Résultat de TaskStop.
        if let Some(id) = r["task_id"].as_str() {
            if r["message"]
                .as_str()
                .is_some_and(|m| m.starts_with("Successfully stopped"))
            {
                self.background.remove(id);
            }
        }
        match &v["message"]["content"] {
            Value::String(s) => self.end_background(s),
            Value::Array(items) => {
                for item in items {
                    if let Some(t) = item["text"].as_str() {
                        self.end_background(t);
                    }
                }
            }
            _ => {}
        }
    }

    /// `<task-notification>` : la tâche s'est terminée (completed, failed, killed…).
    fn end_background(&mut self, s: &str) {
        if self.background.is_empty() {
            return;
        }
        for block in s.split("<task-notification>").skip(1) {
            let Some(id) = between(block, "<task-id>", "</task-id>") else {
                continue;
            };
            if between(block, "<status>", "</status>") != Some("running") {
                self.background.remove(id.trim());
            }
        }
    }

    fn ingest_user(&mut self, v: &Value, ts: Option<DateTime<Utc>>) {
        if v["isMeta"].as_bool() == Some(true) {
            return;
        }
        match &v["message"]["content"] {
            Value::String(s) => self.push_prompt(ts, s),
            Value::Array(items) => {
                for item in items {
                    match item["type"].as_str().unwrap_or("") {
                        "text" => self.push_prompt(ts, item["text"].as_str().unwrap_or("")),
                        "tool_result" if item["is_error"].as_bool() == Some(true) => {
                            let text = tool_result_text(&item["content"]);
                            self.push(ts, FeedKind::Error, "error", one_line(&text, 300));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn push_prompt(&mut self, ts: Option<DateTime<Utc>>, s: &str) {
        let t = s.trim_start();
        // Les blocs injectés automatiquement commencent par une balise (<system-reminder>…).
        if t.is_empty() || t.starts_with('<') {
            return;
        }
        // Une nouvelle demande ouvre un nouveau tour : le plan terminé du tour précédent n'est plus d'actualité.
        if !self.tasks.is_empty() && self.tasks.completed() == self.tasks.steps.len() {
            self.tasks = TaskList::default();
        }
        self.push(ts, FeedKind::Prompt, "›", one_line(t, 400));
    }
}

fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = s.find(open)? + open.len();
    let len = s[start..].find(close)?;
    Some(&s[start..start + len])
}

/// « 3/7 ▶ étape en cours » pour la ligne d'activité d'un `update_plan`.
fn task_list_summary(t: &TaskList) -> String {
    let n = format!("{}/{}", t.completed(), t.steps.len());
    match t.current() {
        Some(s) => one_line(&format!("{n} ▶ {}", s.content), 300),
        None => format!("{n} done"),
    }
}

fn tool_result_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|i| i["text"].as_str())
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

/// `mcp__sentry__search_issues` -> `sentry:search_issues` ; serveurs à identifiant long raccourcis.
pub fn tool_label(name: &str) -> String {
    let Some(rest) = name.strip_prefix("mcp__") else {
        return name.to_string();
    };
    let mut parts = rest.splitn(2, "__");
    let server = parts.next().unwrap_or("");
    let tool = parts.next().unwrap_or("");
    let server = if server.len() > 20 { "mcp" } else { server };
    format!("{server}:{tool}")
}

pub fn tool_summary(name: &str, input: &Value) -> String {
    let s = |k: &str| input[k].as_str().unwrap_or("").to_string();
    let text = match name {
        "Bash" | "PowerShell" => {
            let cmd = s("command");
            if cmd.is_empty() {
                s("description")
            } else {
                cmd
            }
        }
        "Read" | "Write" | "Edit" | "NotebookEdit" => short_path(&s("file_path")),
        "Grep" => format!("{}  {}", s("pattern"), short_path(&s("path"))),
        "Glob" => s("pattern"),
        "Agent" | "Task" => {
            let t = s("subagent_type");
            if t.is_empty() {
                s("description")
            } else {
                format!("{} ({t})", s("description"))
            }
        }
        "WebSearch" => s("query"),
        "WebFetch" => s("url"),
        "Skill" => s("skill"),
        "SubagentHandback" => "report returned".to_string(),
        _ => input
            .as_object()
            .and_then(|o| o.values().find_map(|x| x.as_str().map(str::to_string)))
            .unwrap_or_default(),
    };
    one_line(&text, 300)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    #[test]
    fn new_prompt_clears_finished_plan() {
        let mut t = Transcript::new(PathBuf::from("unused"));
        let plan = |input: Value| {
            json!({"type":"assistant","message":{"content":[
            {"type":"tool_use","id":"t","name":"mcp__ccd_turn__update_plan","input":input}]}})
        };
        t.ingest(&plan(json!({"items":[{"content":"a","status":"in_progress"},{"content":"b","status":"pending"}]})));
        t.ingest(&json!({"type":"user","message":{"content":"tweak"}}));
        assert_eq!(
            t.tasks.steps.len(),
            2,
            "an unfinished plan survives a new prompt"
        );
        t.ingest(&plan(json!({"done":[1,2]})));
        assert_eq!(t.tasks.completed(), 2);
        t.ingest(&json!({"type":"user","message":{"content":"next request"}}));
        assert!(
            t.tasks.is_empty(),
            "a finished plan is dropped when a new request starts"
        );
    }

    fn tmp_file(name: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("ccmiru-test-{}-{name}.jsonl", std::process::id()));
        let _ = fs::remove_file(&p);
        p
    }

    #[test]
    fn reads_incrementally_and_dedupes_usage() {
        let p = tmp_file("incr");
        let mut f = File::create(&p).unwrap();
        let usage = json!({"input_tokens": 4, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 6, "output_tokens": 50});
        let a1 = json!({"type":"assistant","timestamp":"2026-12-03T08:00:00Z","gitBranch":"main",
            "message":{"id":"m1","model":"claude-opus-5-5","usage":usage,"content":[{"type":"thinking","thinking":""}]}});
        let a2 = json!({"type":"assistant","message":{"id":"m1","usage":usage,
            "content":[{"type":"tool_use","name":"Bash","input":{"command":"git status"}}]}});
        writeln!(f, "{a1}").unwrap();
        writeln!(f, "{a2}").unwrap();
        write!(f, "{{\"type\":\"user\",\"message\":{{\"content\":\"hel").unwrap();
        f.flush().unwrap();

        let mut t = Transcript::new(p.clone());
        t.poll();
        assert_eq!(t.model.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(t.ctx_tokens, 1010);
        assert_eq!(
            t.out_tokens, 50,
            "usage repeated for the same message is counted only once"
        );
        assert_eq!(t.git_branch.as_deref(), Some("main"));
        assert_eq!(t.feed.len(), 1);
        assert_eq!(t.feed[0].label, "Bash");
        assert_eq!(t.feed[0].text, "git status");

        writeln!(f, "lo\"}}}}").unwrap();
        f.flush().unwrap();
        t.poll();
        assert_eq!(t.feed.back().unwrap().kind, FeedKind::Prompt);
        assert_eq!(t.feed.back().unwrap().text, "hello");
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn skips_injected_prompts_and_reports_errors() {
        let mut t = Transcript::new(PathBuf::from("unused"));
        t.ingest(
            &json!({"type":"user","message":{"content":"<system-reminder>x</system-reminder>"}}),
        );
        t.ingest(&json!({"type":"user","isMeta":true,"message":{"content":"hidden"}}));
        t.ingest(&json!({"type":"user","message":{"content":[
            {"type":"tool_result","is_error":true,"content":"Exit code 1\nboom"}]}}));
        assert_eq!(t.feed.len(), 1);
        assert_eq!(t.feed[0].kind, FeedKind::Error);
        assert_eq!(t.feed[0].text, "Exit code 1 boom");
    }

    #[test]
    fn tracks_background_tasks() {
        let mut t = Transcript::new(PathBuf::from("unused"));
        let launched = |r: Value| {
            json!({"type":"user","timestamp":"2026-12-04T15:33:30Z","toolUseResult":r,
            "message":{"content":[{"type":"tool_result","content":"moved to the background"}]}})
        };
        t.ingest(&launched(
            json!({"stdout":"","backgroundTaskId":"b7wu3s24q","timedOutAfterMs":600000}),
        ));
        t.ingest(&launched(
            json!({"status":"async_launched","agentId":"a0d46f644d8287ff7","isAsync":true}),
        ));
        t.ingest(&launched(json!({"backgroundTaskId":"bmjer621g"})));
        assert_eq!(t.background.len(), 3);
        assert!(t.background["b7wu3s24q"].is_some(), "launch time is kept");

        let note = |id: &str, status: &str| {
            format!(
                "<task-notification>
<task-id>{id}</task-id>
<status>{status}</status>
<summary>x</summary>
</task-notification>"
            )
        };
        t.ingest(&json!({"type":"queue-operation","operation":"enqueue","content":note("b7wu3s24q","completed")}));
        assert!(!t.background.contains_key("b7wu3s24q"));
        t.ingest(&json!({"type":"user","message":{"content":note("a0d46f644d8287ff7","running")}}));
        assert!(
            t.background.contains_key("a0d46f644d8287ff7"),
            "a running status does not end it"
        );
        t.ingest(&json!({"type":"user","message":{"content":note("a0d46f644d8287ff7","failed")}}));
        t.ingest(&json!({"type":"user","toolUseResult":{"message":"Successfully stopped task: bmjer621g (ls)","task_id":"bmjer621g"},
            "message":{"content":[{"type":"tool_result","content":"ok"}]}}));
        assert!(t.background.is_empty());
        assert!(t.feed.is_empty(), "notifications are not shown as prompts");
    }

    #[test]
    fn labels_mcp_tools() {
        assert_eq!(
            tool_label("mcp__sentry__search_issues"),
            "sentry:search_issues"
        );
        assert_eq!(
            tool_label("mcp__a7989fe8-3f80-4f07-9a40-210d3c3c26f4__getJiraIssue"),
            "mcp:getJiraIssue"
        );
        assert_eq!(tool_label("Read"), "Read");
    }
}
