//! Rendu ratatui : grille de cartes (une par session active) et vue détaillée.

use crate::app::{App, Row, View};
use crate::fmt::{clock, hms, short_duration, since, tokens};
use crate::store::{AgentState, AgentStatus, SessionState};
use crate::transcript::{FeedKind, FeedLine, Transcript};
use crate::usage::Window;
use chrono::{Local, Utc};
use ratatui::prelude::*;
use ratatui::widgets::{
    Block, BorderType, Clear, Gauge, List, ListItem, ListState, Paragraph, Wrap,
};

const ORANGE: Color = Color::Rgb(255, 150, 40);
const LABEL_WIDTH: usize = 10;
/// Contenu d'une carte de session.
const CARD_FEED_LINES: usize = 4;
const CARD_AGENT_LINES: usize = 4;
/// Largeur minimale d'une carte avant de passer à une colonne de moins.
const CARD_MIN_WIDTH: u16 = 56;

pub fn draw(f: &mut Frame, app: &mut App) {
    let [header, usage, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Min(6),
        Constraint::Length(1),
    ])
    .areas(f.area());
    draw_header(f, app, header);
    draw_usage(f, app, usage);
    match app.view {
        View::Grid => draw_grid(f, app, body),
        View::Focus => {
            let [left, right] =
                Layout::horizontal([Constraint::Percentage(35), Constraint::Percentage(65)])
                    .areas(body);
            let rows = app.rows();
            let selected = app.selected_index(&rows);
            draw_list(f, app, &rows, selected, left);
            draw_detail(f, app, right);
        }
    }
    draw_footer(f, app, footer);
    if app.show_help {
        draw_help(f);
    }
}

fn pct_color(pct: f64) -> Color {
    match pct {
        p if p >= 90.0 => Color::Red,
        p if p >= 75.0 => ORANGE,
        p if p >= 50.0 => Color::Yellow,
        _ => Color::Green,
    }
}

// ── En-tête et usage ────────────────────────────────────────────────────

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let open = app
        .store
        .sessions
        .values()
        .filter(|s| s.alive != Some(false))
        .count();
    let busy = app.store.sessions.values().filter(|s| s.is_busy()).count();
    let agents: usize = app
        .store
        .sessions
        .values()
        .map(|s| s.running_agents())
        .sum();
    let mut spans = vec![
        Span::styled(
            " ccmiru ",
            Style::new().fg(Color::Black).bg(Color::Cyan).bold(),
        ),
        Span::raw(format!("  {open} session(s) ouverte(s) · ")),
        Span::styled(format!("{busy} en cours"), Style::new().fg(Color::Green)),
        Span::raw(" · "),
        Span::styled(
            format!("{agents} agent(s) actif(s)"),
            Style::new().fg(Color::Green),
        ),
    ];
    if let Some(e) = &app.store.error {
        spans.push(Span::styled(
            format!("  ⚠ {e}"),
            Style::new().fg(Color::Red),
        ));
    }
    f.render_widget(Line::from(spans), area);
    let now = Local::now().format("%H:%M:%S ").to_string();
    f.render_widget(Line::from(now).right_aligned().dark_gray(), area);
}

fn draw_usage(f: &mut Frame, app: &App, area: Rect) {
    let [g5, g7, info] = Layout::horizontal([
        Constraint::Percentage(38),
        Constraint::Percentage(38),
        Constraint::Percentage(24),
    ])
    .areas(area);
    let snap = app.usage.best();
    f.render_widget(
        usage_gauge(" 5 heures ", snap.and_then(|s| s.five_hour.as_ref())),
        g5,
    );
    f.render_widget(
        usage_gauge(" 7 jours ", snap.and_then(|s| s.seven_day.as_ref())),
        g7,
    );

    let mut lines = Vec::new();
    match snap {
        Some(s) => {
            let age = (Utc::now() - s.at).to_std().unwrap_or_default();
            lines.push(Line::from(vec![
                Span::raw("source "),
                Span::styled(s.source, Style::new().fg(Color::Cyan)),
                Span::raw(format!(" · il y a {}", short_duration(age))).dark_gray(),
            ]));
        }
        None => lines.push(Line::from("aucune donnée d'usage").dark_gray()),
    }
    if let Some(e) = &app.usage.oauth_error {
        lines.push(Line::from(format!("oauth : {e}")).fg(ORANGE));
    } else if !app.usage.oauth_enabled {
        lines.push(Line::from("oauth désactivé").dark_gray());
    }
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(" Usage ");
    f.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        info,
    );
}

fn usage_gauge<'a>(title: &'a str, w: Option<&Window>) -> Gauge<'a> {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(title);
    let gauge = Gauge::default().block(block).use_unicode(true);
    match w {
        Some(w) if w.is_reset() => gauge
            .ratio(0.0)
            .label(format!(
                "réinitialisé à {}",
                w.resets_at.map(clock).unwrap_or_default()
            ))
            .gauge_style(Style::new().fg(Color::Green)),
        Some(w) => {
            let mut label = format!("{:.0} %", w.pct);
            if let Some(r) = w.resets_at {
                let left = (r - Utc::now()).to_std().unwrap_or_default();
                label.push_str(&format!(
                    " · reset {} (dans {})",
                    clock(r),
                    short_duration(left)
                ));
            }
            gauge
                .ratio((w.pct / 100.0).clamp(0.0, 1.0))
                .label(Span::styled(label, Style::new().fg(Color::White).bold()))
                .gauge_style(Style::new().fg(pct_color(w.pct)).bg(Color::Black))
        }
        None => gauge
            .ratio(0.0)
            .label("—")
            .gauge_style(Style::new().fg(Color::DarkGray)),
    }
}

// ── Éléments communs ────────────────────────────────────────────────────

fn session_status(s: &SessionState) -> (String, Color) {
    if s.alive == Some(false) {
        return ("arrêtée".into(), Color::DarkGray);
    }
    match s.info.status.as_deref() {
        Some("busy") => ("en cours".into(), Color::Green),
        Some("idle") => ("au repos".into(), Color::Gray),
        Some(other) => (other.to_string(), Color::Yellow),
        None => ("?".into(), Color::DarkGray),
    }
}

fn agent_status(a: &AgentState) -> (&'static str, &'static str, Color) {
    match a.status() {
        AgentStatus::Running => ("●", "en cours", Color::Green),
        AgentStatus::Idle => ("◌", "au repos", Color::Yellow),
        AgentStatus::Done => ("○", "terminé", Color::DarkGray),
    }
}

/// Taille de fenêtre de contexte estimée à partir du modèle.
fn ctx_limit(model: Option<&str>, used: u64) -> u64 {
    let m = model.unwrap_or("");
    if used > 200_000 || m.contains("[1m]") {
        return 1_000_000;
    }
    if m.contains("haiku") {
        return 200_000;
    }
    if ["claude-opus-5", "claude-sonnet-5", "claude-fable-5"]
        .iter()
        .any(|p| m.starts_with(p))
    {
        1_000_000
    } else {
        200_000
    }
}

fn short_model(m: &str) -> &str {
    m.strip_prefix("claude-").unwrap_or(m)
}

fn text_bar(ratio: f64, width: usize) -> String {
    let filled = ((ratio.clamp(0.0, 1.0)) * width as f64).round() as usize;
    format!("{}{}", "█".repeat(filled), "░".repeat(width - filled))
}

/// Barre de contexte + "226k / 1M (23 %)".
fn ctx_spans(t: &Transcript, bar_width: usize) -> Vec<Span<'static>> {
    let limit = ctx_limit(t.model.as_deref(), t.ctx_tokens);
    let ratio = t.ctx_tokens as f64 / limit as f64;
    let pct = ratio * 100.0;
    vec![
        Span::styled(text_bar(ratio, bar_width), Style::new().fg(pct_color(pct))),
        Span::raw(format!(
            " {} / {} ({pct:.0} %)",
            tokens(t.ctx_tokens),
            tokens(limit)
        )),
    ]
}

fn feed_line(l: &FeedLine) -> Line<'static> {
    let ts = l.ts.map(hms).unwrap_or_else(|| " ".repeat(11));
    let (label_style, text_style) = match l.kind {
        FeedKind::Prompt => (
            Style::new().fg(Color::Magenta).bold(),
            Style::new().fg(Color::Magenta),
        ),
        FeedKind::Text => (Style::new(), Style::new()),
        FeedKind::Tool => (Style::new().fg(Color::Cyan), Style::new().fg(Color::Gray)),
        FeedKind::Error => (
            Style::new().fg(Color::Red).bold(),
            Style::new().fg(Color::Red),
        ),
    };
    let mut spans = vec![Span::styled(
        format!("{} ", ts.trim_end()),
        Style::new().dark_gray(),
    )];
    if !l.label.is_empty() {
        spans.push(Span::styled(format!("[{}] ", l.label), label_style));
    }
    spans.push(Span::styled(l.text.clone(), text_style));
    Line::from(spans)
}

fn dim(s: impl Into<String>) -> Span<'static> {
    Span::styled(s.into(), Style::new().dark_gray())
}

// ── Grille de cartes ────────────────────────────────────────────────────

fn draw_grid(f: &mut Frame, app: &mut App, area: Rect) {
    let sids: Vec<String> = app
        .grid_sessions()
        .iter()
        .map(|s| s.info.session_id.clone())
        .collect();
    let Some(sel) = app.grid_index(&sids) else {
        let open = app
            .store
            .sessions
            .values()
            .filter(|s| s.alive != Some(false))
            .count();
        let mut lines = vec![
            Line::from(""),
            Line::from("  Aucune session active.").dark_gray(),
        ];
        if open > 0 && !app.show_all_sessions {
            lines.push(
                Line::from(format!(
                    "  {open} session(s) ouverte(s) au repos : touche t pour les afficher."
                ))
                .dark_gray(),
            );
        }
        lines.push(
            Line::from(format!(
                "  Dossier surveillé : {}",
                app.store.claude_dir.display()
            ))
            .dark_gray(),
        );
        f.render_widget(Paragraph::new(lines), area);
        return;
    };

    let cols = ((area.width / CARD_MIN_WIDTH).max(1) as usize).min(sids.len());
    app.grid_cols = cols;
    let card_width = area.width / cols as u16;
    let inner_width = card_width.saturating_sub(2) as usize;

    let cards: Vec<(Line<'static>, Vec<Line<'static>>, Style)> = sids
        .iter()
        .enumerate()
        .map(|(i, sid)| card(app, &app.store.sessions[sid], inner_width, i == sel))
        .collect();

    // Rangées de cartes : hauteur = carte la plus haute de la rangée.
    let heights: Vec<u16> = cards
        .chunks(cols)
        .map(|r| r.iter().map(|c| c.1.len() as u16 + 2).max().unwrap_or(3))
        .collect();
    let sel_row = sel / cols;
    if sel_row < app.grid_scroll {
        app.grid_scroll = sel_row;
    }
    while app.grid_scroll < sel_row
        && heights[app.grid_scroll..=sel_row].iter().sum::<u16>() > area.height
    {
        app.grid_scroll += 1;
    }

    let mut y = area.y;
    let mut last_drawn = app.grid_scroll;
    for (r, chunk) in cards.chunks(cols).enumerate().skip(app.grid_scroll) {
        let h = heights[r].min(area.bottom().saturating_sub(y));
        if h < 3 {
            break;
        }
        last_drawn = r;
        for (c, (title, lines, border)) in chunk.iter().enumerate() {
            let x = area.x + c as u16 * card_width;
            let w = if c == cols - 1 {
                area.right() - x
            } else {
                card_width
            };
            let rect = Rect::new(x, y, w, h);
            let block = Block::bordered()
                .border_type(BorderType::Rounded)
                .border_style(*border)
                .title(title.clone());
            f.render_widget(Paragraph::new(lines.clone()).block(block), rect);
        }
        y += h;
        if y >= area.bottom() {
            break;
        }
    }
    if app.grid_scroll > 0 || last_drawn + 1 < heights.len() {
        let hint = format!(" rangée {}/{} ", sel_row + 1, heights.len());
        f.render_widget(
            Line::from(hint).right_aligned().dark_gray(),
            Rect::new(area.x, area.bottom() - 1, area.width, 1),
        );
    }
}

/// Titre, lignes et style de bordure d'une carte de session.
fn card(
    app: &App,
    s: &SessionState,
    width: usize,
    selected: bool,
) -> (Line<'static>, Vec<Line<'static>>, Style) {
    let (status, color) = session_status(s);
    let busy = s.is_busy();
    let mut lines: Vec<Line<'static>> = Vec::new();

    // Ligne 1 : statut · projet · branche · modèle
    let t = s.transcript.as_ref();
    let mut l1 = vec![Span::styled(status, Style::new().fg(color).bold())];
    l1.push(dim(format!(" · {}", crate::fmt::base_name(&s.info.cwd))));
    if let Some(b) = t.and_then(|t| t.git_branch.clone()) {
        l1.push(dim(format!(" · {b}")));
    }
    if let Some(m) = t.and_then(|t| t.model.clone()) {
        l1.push(dim(format!(" · {}", short_model(&m))));
    }
    lines.push(Line::from(l1));

    // Ligne 2 : contexte · sortie · dernière activité
    match t {
        Some(t) => {
            let mut l2 = ctx_spans(t, 12);
            l2.push(dim(format!(" · sortie {}", tokens(t.out_tokens))));
            if let Some(a) = s.last_activity() {
                l2.push(dim(format!(" · il y a {}", short_duration(since(a)))));
            }
            lines.push(Line::from(l2));
        }
        None => lines.push(Line::from("transcription introuvable").fg(ORANGE)),
    }

    // Sous-agents
    let agents = app.visible_agents(s);
    if !agents.is_empty() {
        lines.push(Line::from(dim("─".repeat(width))));
        for a in agents.iter().take(CARD_AGENT_LINES) {
            let (icon, _, c) = agent_status(a);
            let label_style = if a.status() == AgentStatus::Done {
                Style::new().dark_gray()
            } else {
                Style::new()
            };
            lines.push(Line::from(vec![
                Span::styled(format!("{icon} "), Style::new().fg(c)),
                Span::styled(a.label(), label_style),
                dim(format!("  {} · {}", a.kind(), short_duration(a.age()))),
            ]));
        }
        if agents.len() > CARD_AGENT_LINES {
            lines.push(Line::from(dim(format!(
                "  + {} autre(s) agent(s)",
                agents.len() - CARD_AGENT_LINES
            ))));
        }
    }

    // Dernières lignes d'activité
    if let Some(t) = t.filter(|t| !t.feed.is_empty()) {
        lines.push(Line::from(dim("─".repeat(width))));
        let start = t.feed.len().saturating_sub(CARD_FEED_LINES);
        lines.extend(t.feed.range(start..).map(feed_line));
    }

    let icon_color = if busy { Color::Cyan } else { Color::DarkGray };
    let title = Line::from(vec![
        Span::raw(" "),
        Span::styled("◆ ", Style::new().fg(icon_color)),
        Span::styled(
            s.title(),
            if selected {
                Style::new().fg(Color::Cyan).bold()
            } else {
                Style::new().bold()
            },
        ),
        Span::raw(" "),
    ]);
    let border = if selected {
        Style::new().fg(Color::Cyan)
    } else if busy {
        Style::new().fg(Color::Green)
    } else {
        Style::new().dark_gray()
    };
    (title, lines, border)
}

// ── Vue détaillée d'une session ─────────────────────────────────────────

fn draw_list(f: &mut Frame, app: &App, rows: &[Row], selected: Option<usize>, area: Rect) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(if app.show_done {
            " Agents · tous "
        } else {
            " Agents "
        });
    let items: Vec<ListItem> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, row)| match row {
            Row::Session(sid) => {
                let s = app.store.sessions.get(sid)?;
                let (status, color) = session_status(s);
                Some(ListItem::new(Line::from(vec![
                    Span::styled(
                        "◆ ",
                        Style::new().fg(if s.is_busy() {
                            Color::Cyan
                        } else {
                            Color::DarkGray
                        }),
                    ),
                    Span::styled("session principale", Style::new().bold()),
                    Span::raw("  "),
                    Span::styled(status, Style::new().fg(color)),
                ])))
            }
            Row::Agent(sid, aid) => {
                let a = app.store.sessions.get(sid)?.agents.get(aid)?;
                let last_child = !matches!(rows.get(i + 1), Some(Row::Agent(..)));
                let (icon, _, color) = agent_status(a);
                let style = if a.status() == AgentStatus::Done {
                    Style::new().dark_gray()
                } else {
                    Style::new()
                };
                Some(ListItem::new(Line::from(vec![
                    dim(if last_child { "  └ " } else { "  ├ " }),
                    Span::styled(format!("{icon} "), Style::new().fg(color)),
                    Span::styled(a.label(), style),
                    dim(format!("  {}", a.kind())),
                ])))
            }
        })
        .collect();
    let list = List::new(items)
        .block(block)
        .highlight_style(
            Style::new()
                .bg(Color::Rgb(45, 50, 65))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▌");
    let mut state = ListState::default().with_selected(selected);
    f.render_stateful_widget(list, area, &mut state);
}

fn kv(label: &str, value: Vec<Span<'static>>) -> Line<'static> {
    let mut spans = vec![dim(format!("{label:<LABEL_WIDTH$}"))];
    spans.extend(value);
    Line::from(spans)
}

fn transcript_lines(t: &Transcript, lines: &mut Vec<Line<'static>>) {
    lines.push(kv(
        "Modèle",
        vec![Span::raw(t.model.clone().unwrap_or_else(|| "—".into()))],
    ));
    lines.push(kv("Contexte", ctx_spans(t, 20)));
    let mut out = vec![Span::raw(format!("{} tokens", tokens(t.out_tokens)))];
    if let Some(m) = t.mtime {
        out.push(dim(format!(
            " · dernière écriture il y a {}",
            short_duration(since(m))
        )));
    }
    lines.push(kv("Sortie", out));
    if let Some(e) = &t.error {
        lines.push(kv(
            "Erreur",
            vec![Span::styled(e.clone(), Style::new().fg(Color::Red))],
        ));
    }
}

fn draw_detail(f: &mut Frame, app: &App, area: Rect) {
    let mut lines: Vec<Line> = Vec::new();
    let mut transcript: Option<&Transcript> = None;
    let mut title = " Détail ";

    match &app.selected {
        Some(Row::Session(sid)) => {
            if let Some(s) = app.store.sessions.get(sid) {
                title = " Session ";
                let (status, color) = session_status(s);
                lines.push(Line::from(Span::styled(
                    s.title(),
                    Style::new().bold().fg(Color::Cyan),
                )));
                lines.push(kv("Dossier", vec![Span::raw(s.info.cwd.clone())]));
                if let Some(b) = s.transcript.as_ref().and_then(|t| t.git_branch.clone()) {
                    lines.push(kv("Branche", vec![Span::raw(b)]));
                }
                let alive = match s.alive {
                    Some(true) => "vivant",
                    Some(false) => "absent",
                    None => "non vérifié",
                };
                let mut st = vec![
                    Span::styled(status, Style::new().fg(color)),
                    dim(format!(" · PID {} ({alive})", s.info.pid)),
                ];
                if let Some(e) = &s.info.entrypoint {
                    st.push(dim(format!(
                        " · {e} {}",
                        s.info.version.clone().unwrap_or_default()
                    )));
                }
                lines.push(kv("Statut", st));
                match &s.transcript {
                    Some(t) => transcript_lines(t, &mut lines),
                    None => lines.push(kv(
                        "Journal",
                        vec![Span::raw("transcription introuvable").fg(ORANGE)],
                    )),
                }
                let total = s.agents.len();
                if total > 0 {
                    lines.push(kv(
                        "Agents",
                        vec![Span::raw(format!(
                            "{} en cours / {total}",
                            s.running_agents()
                        ))],
                    ));
                }
                transcript = s.transcript.as_ref();
            }
        }
        Some(Row::Agent(sid, aid)) => {
            if let Some((s, a)) = app
                .store
                .sessions
                .get(sid)
                .and_then(|s| s.agents.get(aid).map(|a| (s, a)))
            {
                title = " Sous-agent ";
                let (_, status, color) = agent_status(a);
                lines.push(Line::from(Span::styled(
                    a.label(),
                    Style::new().bold().fg(Color::Cyan),
                )));
                lines.push(kv("Type", vec![Span::raw(a.kind())]));
                let mut st = vec![Span::styled(status, Style::new().fg(color))];
                if let Some(shape) = &a.meta.request_shape {
                    st.push(dim(format!(" · {shape}")));
                }
                lines.push(kv("Statut", st));
                lines.push(kv("Session", vec![Span::raw(s.title())]));
                transcript_lines(&a.transcript, &mut lines);
                transcript = Some(&a.transcript);
            }
        }
        None => lines.push(Line::from("Rien de sélectionné.").dark_gray()),
    }

    let info_height = (lines.len() as u16 + 2).min(area.height.saturating_sub(3));
    let [info, feed] =
        Layout::vertical([Constraint::Length(info_height), Constraint::Min(3)]).areas(area);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(title);
    f.render_widget(Paragraph::new(lines).block(block), info);
    draw_feed(f, app, transcript, feed);
}

fn draw_feed(f: &mut Frame, app: &App, t: Option<&Transcript>, area: Rect) {
    let visible = area.height.saturating_sub(2) as usize;
    let total = t.map(|t| t.feed.len()).unwrap_or(0);
    let offset = app.feed_offset.min(total.saturating_sub(visible));
    let end = total - offset;
    let start = end.saturating_sub(visible);
    let lines: Vec<Line> = t
        .map(|t| t.feed.range(start..end).map(feed_line).collect())
        .unwrap_or_default();
    let title = if offset > 0 {
        format!(" Activité · ↑ {offset} ligne(s) ")
    } else {
        " Activité ".to_string()
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(title);
    f.render_widget(Paragraph::new(lines).block(block), area);
}

// ── Pied de page et aide ────────────────────────────────────────────────

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let key = |k: &'static str| Span::styled(k, Style::new().fg(Color::Black).bg(Color::Gray));
    let txt = |t: &'static str| dim(t);
    let done = if app.show_done {
        " masquer agents terminés  "
    } else {
        " agents terminés  "
    };
    let spans = match app.view {
        View::Grid => vec![
            key(" ←↑↓→ "),
            txt(" choisir  "),
            key(" Entrée "),
            txt(" détail  "),
            key(" t "),
            txt(if app.show_all_sessions {
                " sessions actives  "
            } else {
                " toutes les sessions  "
            }),
            key(" a "),
            txt(done),
            key(" ? "),
            txt(" aide  "),
            key(" q "),
            txt(" quitter"),
        ],
        View::Focus => vec![
            key(" ↑↓ "),
            txt(" agent  "),
            key(" PgUp/PgDn "),
            txt(" activité  "),
            key(" Échap "),
            txt(" retour  "),
            key(" a "),
            txt(done),
            key(" ? "),
            txt(" aide  "),
            key(" q "),
            txt(" quitter"),
        ],
    };
    f.render_widget(Line::from(spans), area);
}

fn draw_help(f: &mut Frame) {
    let area = f.area();
    let w = 64.min(area.width);
    let h = 22.min(area.height);
    let rect = Rect::new((area.width - w) / 2, (area.height - h) / 2, w, h);
    let lines = vec![
        Line::from(" Grille").bold(),
        Line::from("  ← → ↑ ↓ / h l k j   choisir une session"),
        Line::from("  Entrée              ouvrir le détail de la session"),
        Line::from("  t                   sessions actives / toutes les ouvertes"),
        Line::from(""),
        Line::from(" Détail d'une session").bold(),
        Line::from("  ↑ ↓ / k j           session principale ou sous-agent"),
        Line::from("  PgUp / PgDn / End   remonter, redescendre, suivre l'activité"),
        Line::from("  Échap / Retour      revenir à la grille"),
        Line::from(""),
        Line::from(" Partout").bold(),
        Line::from("  a                   afficher tous les agents terminés"),
        Line::from("  r                   rafraîchir maintenant"),
        Line::from("  ?                   fermer cette aide"),
        Line::from("  q / Ctrl+C          quitter"),
        Line::from(""),
        Line::from(" Statuts").bold(),
        Line::from(vec![
            Span::raw("  "),
            Span::raw("●").green(),
            Span::raw(" en cours  "),
            Span::raw("◌").yellow(),
            Span::raw(" au repos (> 2 min)  "),
            Span::raw("○").dark_gray(),
            Span::raw(" terminé"),
        ]),
        Line::from("  Active = en cours, agent actif ou activité < 10 min").dark_gray(),
    ];
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .border_type(BorderType::Rounded)
                .title(" Aide "),
        ),
        rect,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_context_window() {
        assert_eq!(ctx_limit(Some("claude-opus-5-5"), 10), 1_000_000);
        assert_eq!(ctx_limit(Some("claude-haiku-5-5"), 10), 200_000);
        assert_eq!(ctx_limit(Some("claude-haiku-5-5"), 300_000), 1_000_000);
        assert_eq!(ctx_limit(None, 10), 200_000);
    }

    #[test]
    fn draws_bar() {
        assert_eq!(text_bar(0.5, 4), "██░░");
        assert_eq!(text_bar(2.0, 2), "██");
    }

    #[test]
    fn shortens_model() {
        assert_eq!(short_model("claude-opus-5-5"), "opus-5-5");
        assert_eq!(short_model("gpt"), "gpt");
    }
}
