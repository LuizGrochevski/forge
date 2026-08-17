use anyhow::Result;
use crossterm::event::{self, Event, KeyCode};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::execute;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};
use ratatui::Terminal;
use rusqlite::Connection;
use std::io;

use crate::chart;
use crate::db;
use crate::progression::best_sessions;

/// Uma linha de resumo por exercício, pré-calculada antes de entrar no loop
/// de renderização (a TUI só desenha, não faz consulta ao banco a cada frame).
struct ExerciseSummary {
    name: String,
    best_weight: f64,
    best_rm: f64,
    session_count: usize,
    chart_text: String,
}

/// Qual "tela" a TUI está mostrando no momento.
enum View {
    List,
    Chart,
}

fn load_summaries(conn: &Connection, profile_id: i64) -> Result<Vec<ExerciseSummary>> {
    let mut summaries = Vec::new();
    for name in db::list_exercises(conn, profile_id)? {
        let logs = db::history(conn, &name, profile_id)?;
        let session_count = logs.len();
        let (best_weight, best_rm) = match best_sessions(&logs, 1).first() {
            Some((log, rm)) => (log.weight, *rm),
            None => (0.0, 0.0),
        };
        let chart_text = chart::render(&logs);
        summaries.push(ExerciseSummary { name, best_weight, best_rm, session_count, chart_text });
    }
    Ok(summaries)
}

pub fn run(conn: &Connection, profile_id: i64) -> Result<()> {
    let summaries = load_summaries(conn, profile_id)?;

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut list_state = ListState::default();
    if !summaries.is_empty() {
        list_state.select(Some(0));
    }

    let result = event_loop(&mut terminal, &summaries, &mut list_state);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    summaries: &[ExerciseSummary],
    list_state: &mut ListState,
) -> Result<()> {
    let mut view = View::List;

    loop {
        terminal.draw(|frame| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(3), Constraint::Length(3)])
                .split(frame.area());

            match view {
                View::List => {
                    let items: Vec<ListItem> = summaries
                        .iter()
                        .map(|s| {
                            ListItem::new(format!(
                                "{:20} melhor: {:.1}kg (1RM est.: {:.1}kg) — {} sessão(ões)",
                                s.name, s.best_weight, s.best_rm, s.session_count
                            ))
                        })
                        .collect();

                    let list = List::new(items)
                        .block(Block::default().borders(Borders::ALL).title("forge — exercícios"))
                        .highlight_style(Style::default().add_modifier(Modifier::BOLD).fg(Color::Green))
                        .highlight_symbol("▶ ");

                    frame.render_stateful_widget(list, chunks[0], list_state);

                    let help = Paragraph::new("↑/↓ navegar   Enter ver gráfico   q / Esc sair")
                        .block(Block::default().borders(Borders::ALL));
                    frame.render_widget(help, chunks[1]);
                }
                View::Chart => {
                    let selected = list_state.selected().unwrap_or(0);
                    let summary = &summaries[selected];

                    let chart_widget = Paragraph::new(summary.chart_text.as_str()).block(
                        Block::default()
                            .borders(Borders::ALL)
                            .title(format!("forge — evolução do 1RM: {}", summary.name)),
                    );
                    frame.render_widget(chart_widget, chunks[0]);

                    let help = Paragraph::new("Esc / Backspace voltar   q sair")
                        .block(Block::default().borders(Borders::ALL));
                    frame.render_widget(help, chunks[1]);
                }
            }
        })?;

        if event::poll(std::time::Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                match (&view, key.code) {
                    (_, KeyCode::Char('q')) => break,
                    (View::List, KeyCode::Esc) => break,
                    (View::List, KeyCode::Down) => select_next(list_state, summaries.len()),
                    (View::List, KeyCode::Up) => select_prev(list_state, summaries.len()),
                    (View::List, KeyCode::Enter) => {
                        if !summaries.is_empty() {
                            view = View::Chart;
                        }
                    }
                    (View::Chart, KeyCode::Esc) | (View::Chart, KeyCode::Backspace) => {
                        view = View::List;
                    }
                    _ => {}
                }
            }
        }
    }

    Ok(())
}

fn select_next(state: &mut ListState, len: usize) {
    if len == 0 {
        return;
    }
    let next = match state.selected() {
        Some(i) => (i + 1) % len,
        None => 0,
    };
    state.select(Some(next));
}

fn select_prev(state: &mut ListState, len: usize) {
    if len == 0 {
        return;
    }
    let prev = match state.selected() {
        Some(0) | None => len - 1,
        Some(i) => i - 1,
    };
    state.select(Some(prev));
}
