mod app;
mod fmt;
mod paths;
mod plan;
mod procs;
mod store;
mod transcript;
mod ui;
mod update;
mod usage;

use anyhow::{anyhow, bail, Result};
use app::{App, View};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::DefaultTerminal;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use store::Store;
use usage::Usage;

const HELP: &str = "\
ccmiru: terminal dashboard for Claude Code sessions and their subagents

USAGE
    ccmiru [OPTIONS]
    ccmiru update [-y]     install the latest release (asks first; -y skips the question)

OPTIONS
    --claude-dir <PATH>    .claude folder to watch
                           (default: CCMIRU_CLAUDE_DIR, CLAUDE_CONFIG_DIR,
                           the Windows .claude under WSL, otherwise ~/.claude)
    --no-oauth             do not query the OAuth usage API
    --no-update-check      do not check GitHub for a new version at startup
    --tick <MS>            refresh interval (default 1000)
    --dump                 print a text snapshot and exit
    --frame <WxH>          print a rendering of the interface (e.g. 120x40) and exit
    --all                  show every open session, not only active ones
    -h, --help             show this help
    -V, --version          show the version
";

struct Args {
    claude_dir: Option<PathBuf>,
    oauth: bool,
    update_check: bool,
    dump: bool,
    frame: Option<String>,
    all: bool,
    update: bool,
    yes: bool,
    tick: Duration,
}

fn parse_args() -> Result<Args> {
    let mut args = Args {
        claude_dir: None,
        oauth: true,
        update_check: true,
        dump: false,
        frame: None,
        all: false,
        update: false,
        yes: false,
        tick: Duration::from_millis(1000),
    };
    let mut it = std::env::args().skip(1);
    let mut other_option = false;
    while let Some(a) = it.next() {
        other_option |= a.starts_with('-')
            && !matches!(
                a.as_str(),
                "-y" | "--yes" | "-h" | "--help" | "-V" | "--version"
            );
        match a.as_str() {
            "--claude-dir" => {
                args.claude_dir = Some(
                    it.next()
                        .ok_or_else(|| anyhow!("--claude-dir expects a path"))?
                        .into(),
                )
            }
            "--no-oauth" => args.oauth = false,
            "--no-update-check" => args.update_check = false,
            "--all" => args.all = true,
            "update" => args.update = true,
            "-y" | "--yes" => args.yes = true,
            "--dump" => args.dump = true,
            "--frame" => {
                args.frame = Some(
                    it.next()
                        .ok_or_else(|| anyhow!("--frame expects WIDTHxHEIGHT"))?,
                )
            }
            "--tick" => {
                let ms: u64 = it
                    .next()
                    .ok_or_else(|| anyhow!("--tick expects a number of ms"))?
                    .parse()?;
                args.tick = Duration::from_millis(ms.max(200));
            }
            "-h" | "--help" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            "-V" | "--version" => {
                println!("ccmiru {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            other => bail!("unknown option: {other} (see --help)"),
        }
    }
    if args.update && other_option {
        bail!("ccmiru update only accepts -y (see --help)");
    }
    if args.yes && !args.update {
        bail!("--yes only applies to ccmiru update");
    }
    Ok(args)
}

fn main() -> Result<()> {
    update::cleanup_old_exe();
    let args = parse_args()?;
    if args.update {
        std::process::exit(update::run(args.yes)?);
    }
    let claude_dir = paths::detect_claude_dir(args.claude_dir)?;
    let usage = Usage::new(&claude_dir, args.oauth);
    let mut app = App::new(Store::new(claude_dir), usage);
    app.show_all_sessions = args.all;
    let env_off = update::disabled_by_env(std::env::var_os("CCMIRU_NO_UPDATE_CHECK").as_deref());
    if args.frame.is_none() && args.update_check && !env_off {
        app.update = update::UpdateCheck::start();
    }

    if let Some(size) = args.frame {
        return frame(&mut app, &size);
    }
    if args.dump {
        dump(&mut app);
        return Ok(());
    }

    let mut terminal = ratatui::init();
    let res = run(&mut terminal, &mut app, args.tick);
    ratatui::restore();
    res
}

fn run(terminal: &mut DefaultTerminal, app: &mut App, tick: Duration) -> Result<()> {
    let mut last_tick: Option<Instant> = None;
    loop {
        if last_tick.is_none_or(|t| t.elapsed() >= tick) {
            app.tick();
            last_tick = Some(Instant::now());
        }
        terminal.draw(|f| ui::draw(f, app))?;

        let wait = tick.saturating_sub(last_tick.map(|t| t.elapsed()).unwrap_or_default());
        if event::poll(wait)? {
            if let Event::Key(k) = event::read()? {
                if k.kind == KeyEventKind::Press && handle_key(app, k) {
                    last_tick = None;
                }
            }
        }
        if app.quit {
            return Ok(());
        }
    }
}

/// Renvoie `true` quand un rafraîchissement immédiat est demandé.
fn handle_key(app: &mut App, k: KeyEvent) -> bool {
    if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
        app.quit = true;
        return false;
    }
    if app.show_help {
        if matches!(
            k.code,
            KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter
        ) {
            app.show_help = false;
        }
        return false;
    }
    match k.code {
        KeyCode::Char('q') => app.quit = true,
        KeyCode::Char('a') => app.show_done = !app.show_done,
        KeyCode::Char('?') => app.show_help = true,
        KeyCode::Char('r') => return true,
        _ => match app.view {
            View::Grid => {
                let cols = app.grid_cols.max(1) as isize;
                match k.code {
                    KeyCode::Esc => app.quit = true,
                    KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => app.grid_move(1),
                    KeyCode::Left | KeyCode::Char('h') | KeyCode::BackTab => app.grid_move(-1),
                    KeyCode::Down | KeyCode::Char('j') => app.grid_move(cols),
                    KeyCode::Up | KeyCode::Char('k') => app.grid_move(-cols),
                    KeyCode::Enter => app.open_focus(),
                    KeyCode::Char('t') => app.show_all_sessions = !app.show_all_sessions,
                    _ => {}
                }
            }
            View::Focus => match k.code {
                KeyCode::Esc | KeyCode::Backspace | KeyCode::Left => app.close_focus(),
                KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
                KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
                KeyCode::PageUp => app.scroll_feed(-10),
                KeyCode::PageDown => app.scroll_feed(10),
                KeyCode::Home | KeyCode::End => app.feed_offset = 0,
                _ => {}
            },
        },
    }
    false
}

/// Premier chargement pour les modes non interactifs : attend la réponse OAuth.
fn prime(app: &mut App) {
    app.tick();
    if app.usage.oauth_enabled && app.usage.oauth.is_none() && app.usage.oauth_error.is_none() {
        app.usage.wait_first_oauth(Duration::from_secs(20));
    }
}

/// Dessine une image de l'interface dans un tampon et l'imprime (sans couleurs).
fn frame(app: &mut App, size: &str) -> Result<()> {
    let (w, h) = size
        .split_once('x')
        .ok_or_else(|| anyhow!("--frame expects WIDTHxHEIGHT, e.g. 120x40"))?;
    let (w, h): (u16, u16) = (w.parse()?, h.parse()?);
    prime(app);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h))?;
    terminal.draw(|f| ui::draw(f, app))?;
    let buf = terminal.backend().buffer();
    for y in 0..h {
        let line: String = (0..w).map(|x| buf[(x, y)].symbol()).collect();
        println!("{}", line.trim_end());
    }
    Ok(())
}

/// Instantané texte, utile pour vérifier la détection sans terminal interactif.
fn dump(app: &mut App) {
    prime(app);
    println!("Folder  : {}", app.store.claude_dir.display());
    if let Some(e) = &app.store.error {
        println!("Error   : {e}");
    }

    let win = |w: Option<&usage::Window>| match w {
        Some(w) => {
            let reset = w
                .resets_at
                .map(|r| format!(" (reset {})", fmt::clock(r)))
                .unwrap_or_default();
            format!("{:.0} %{reset}", w.pct)
        }
        None => "—".into(),
    };
    match app.usage.best() {
        Some(s) => println!(
            "Usage   : 5 h {} · 7 d {} [{}]",
            win(s.five_hour.as_ref()),
            win(s.seven_day.as_ref()),
            s.source
        ),
        None => println!("Usage   : no data"),
    }
    if let Some(e) = &app.usage.oauth_error {
        println!("OAuth   : {e}");
    }
    app.update.wait(Duration::from_secs(10));
    match app.update.status() {
        update::Status::Available(v) => println!("Update  : {v} available"),
        update::Status::UpToDate => println!("Update  : up to date"),
        update::Status::Disabled => println!("Update  : disabled"),
        _ => println!("Update  : unknown"),
    }
    println!();

    for s in app.sorted_sessions() {
        let mut status = s.info.status.clone().unwrap_or_else(|| "?".into());
        match s.background_tasks() {
            0 => {}
            n => status.push_str(&format!(" · {n} background")),
        }
        let alive = match s.alive {
            Some(true) => "alive",
            Some(false) => "gone",
            None => "unchecked",
        };
        println!("◆ {}  [{status}] PID {} {alive}", s.title(), s.info.pid);
        println!("    {}", s.info.cwd);
        match &s.transcript {
            Some(t) => {
                println!(
                    "    {} · context {} · output {} · branch {}",
                    t.model.as_deref().unwrap_or("—"),
                    fmt::tokens(t.ctx_tokens),
                    fmt::tokens(t.out_tokens),
                    t.git_branch.as_deref().unwrap_or("—")
                );
                for l in t.feed.iter().rev().take(4) {
                    let label = if l.label.is_empty() {
                        String::new()
                    } else {
                        format!("[{}] ", l.label)
                    };
                    println!(
                        "      {} {label}{}",
                        l.ts.map(fmt::hms).unwrap_or_default(),
                        fmt::one_line(&l.text, 90)
                    );
                }
            }
            None => println!("    transcript not found"),
        }
        for a in app.visible_agents(s) {
            let status = match a.status() {
                store::AgentStatus::Running => "working",
                store::AgentStatus::Idle => "idle",
                store::AgentStatus::Done => "done",
            };
            println!(
                "    └ {} ({}) {status} · {} ago · output {}",
                a.label(),
                a.kind(),
                fmt::short_duration(a.age()),
                fmt::tokens(a.transcript.out_tokens)
            );
        }
        println!();
    }
}
