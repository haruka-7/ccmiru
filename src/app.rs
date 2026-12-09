//! État de l'interface : vue, sélection, défilement, options.

use crate::store::{AgentState, AgentStatus, SessionState, Store, DONE_VISIBLE_FOR};
use crate::update::UpdateCheck;
use crate::usage::Usage;
use std::cmp::Reverse;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// Une carte par session active.
    Grid,
    /// Une session en plein écran : arbre des agents et activité complète.
    Focus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Session(String),
    Agent(String, String),
}

pub struct App {
    pub store: Store,
    pub usage: Usage,
    pub update: UpdateCheck,
    pub view: View,
    /// Carte sélectionnée dans la grille.
    pub grid_sel: Option<String>,
    /// Nombre de colonnes de la grille au dernier rendu (pour ↑ ↓).
    pub grid_cols: usize,
    /// Première rangée de cartes affichée.
    pub grid_scroll: usize,
    /// Ligne sélectionnée dans la vue détaillée.
    pub selected: Option<Row>,
    pub show_all_sessions: bool,
    pub show_done: bool,
    /// Lignes remontées dans le flux d'activité (0 = on suit la fin).
    pub feed_offset: usize,
    pub show_help: bool,
    pub quit: bool,
}

impl App {
    pub fn new(store: Store, usage: Usage) -> Self {
        Self {
            store,
            usage,
            update: UpdateCheck::disabled(),
            view: View::Grid,
            grid_sel: None,
            grid_cols: 1,
            grid_scroll: 0,
            selected: None,
            show_all_sessions: false,
            show_done: false,
            feed_offset: 0,
            show_help: false,
            quit: false,
        }
    }

    pub fn tick(&mut self) {
        self.store.refresh();
        self.usage.poll();
        self.update.poll();
        if let Some(Row::Agent(sid, aid)) = &self.selected {
            let (sid, aid) = (sid.clone(), aid.clone());
            self.store.ensure_agent_loaded(&sid, &aid);
        }
        if self.view == View::Focus {
            let gone = self
                .selected
                .as_ref()
                .map(|r| !self.store.sessions.contains_key(row_session(r)))
                .unwrap_or(true);
            if gone {
                self.close_focus();
            }
        }
    }

    /// Ordre stable (date d'ouverture) pour que les cartes ne sautent pas
    /// à chaque changement de statut ; les sessions arrêtées à la fin.
    pub fn sorted_sessions(&self) -> Vec<&SessionState> {
        let mut v: Vec<&SessionState> = self.store.sessions.values().collect();
        v.sort_by_key(|s| {
            (
                s.alive == Some(false),
                !s.is_busy(),
                s.info.started_at.unwrap_or(i64::MAX),
                s.info.session_id.clone(),
            )
        });
        v
    }

    pub fn grid_sessions(&self) -> Vec<&SessionState> {
        self.sorted_sessions()
            .into_iter()
            .filter(|s| self.show_all_sessions || s.is_active())
            .collect()
    }

    pub fn visible_agents<'a>(&self, s: &'a SessionState) -> Vec<&'a AgentState> {
        let mut v: Vec<&AgentState> = s
            .agents
            .values()
            .filter(|a| {
                self.show_done || a.status() != AgentStatus::Done || a.age() < DONE_VISIBLE_FOR
            })
            .collect();
        v.sort_by_key(|a| (a.status(), Reverse(a.last_write())));
        v
    }

    // ── Grille ──────────────────────────────────────────────────────────

    /// Index de la carte sélectionnée ; retombe sur la première si elle a disparu.
    pub fn grid_index(&mut self, sids: &[String]) -> Option<usize> {
        if sids.is_empty() {
            return None;
        }
        match self
            .grid_sel
            .as_ref()
            .and_then(|s| sids.iter().position(|x| x == s))
        {
            Some(i) => Some(i),
            None => {
                self.grid_sel = Some(sids[0].clone());
                Some(0)
            }
        }
    }

    pub fn grid_move(&mut self, delta: isize) {
        let sids: Vec<String> = self
            .grid_sessions()
            .iter()
            .map(|s| s.info.session_id.clone())
            .collect();
        let Some(i) = self.grid_index(&sids) else {
            return;
        };
        let j = i as isize + delta;
        if (0..sids.len() as isize).contains(&j) {
            self.grid_sel = Some(sids[j as usize].clone());
        }
    }

    pub fn open_focus(&mut self) {
        if let Some(sid) = &self.grid_sel {
            if self.store.sessions.contains_key(sid) {
                self.selected = Some(Row::Session(sid.clone()));
                self.view = View::Focus;
                self.feed_offset = 0;
            }
        }
    }

    pub fn close_focus(&mut self) {
        if let Some(r) = &self.selected {
            self.grid_sel = Some(row_session(r).to_string());
        }
        self.view = View::Grid;
        self.selected = None;
        self.feed_offset = 0;
    }

    // ── Vue détaillée ───────────────────────────────────────────────────

    /// La session ouverte et ses agents.
    pub fn rows(&self) -> Vec<Row> {
        let Some(sid) = self.selected.as_ref().map(row_session) else {
            return Vec::new();
        };
        let Some(s) = self.store.sessions.get(sid) else {
            return Vec::new();
        };
        let mut rows = vec![Row::Session(sid.to_string())];
        rows.extend(
            self.visible_agents(s)
                .into_iter()
                .map(|a| Row::Agent(sid.to_string(), a.id.clone())),
        );
        rows
    }

    /// Index de la ligne sélectionnée ; un agent disparu ramène sur sa session.
    pub fn selected_index(&mut self, rows: &[Row]) -> Option<usize> {
        if rows.is_empty() {
            return None;
        }
        match self
            .selected
            .as_ref()
            .and_then(|sel| rows.iter().position(|r| r == sel))
        {
            Some(i) => Some(i),
            None => {
                self.selected = Some(rows[0].clone());
                Some(0)
            }
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        let rows = self.rows();
        let Some(i) = self.selected_index(&rows) else {
            return;
        };
        let j = (i as isize + delta).clamp(0, rows.len() as isize - 1) as usize;
        if j != i {
            self.selected = Some(rows[j].clone());
            self.feed_offset = 0;
        }
    }

    pub fn scroll_feed(&mut self, delta: isize) {
        self.feed_offset = (self.feed_offset as isize + delta).max(0) as usize;
    }
}

pub fn row_session(r: &Row) -> &str {
    match r {
        Row::Session(s) | Row::Agent(s, _) => s,
    }
}
