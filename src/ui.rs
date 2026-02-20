use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::{Backend, CrosstermBackend},
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{BarChart, Block, Borders, List, ListItem, Paragraph},
    Terminal,
};
use std::{error::Error, io, collections::HashMap};
use std::time::Duration;

use crate::engine::CommitInfo;

struct AppState {
    commits: Vec<CommitInfo>,
    current_index: usize,
    total_added: usize,
    total_deleted: usize,
    authors: HashMap<String, usize>,
    activity_timeline: Vec<u64>, // last 30 frames of total changes
    is_playing: bool,
}

impl AppState {
    fn new(commits: Vec<CommitInfo>) -> Self {
        Self {
            commits,
            current_index: 0,
            total_added: 0,
            total_deleted: 0,
            authors: HashMap::new(),
            activity_timeline: vec![0; 30],
            is_playing: true,
        }
    }

    fn tick(&mut self) {
        if !self.is_playing {
            return;
        }

        if self.current_index < self.commits.len() {
            let commit = &self.commits[self.current_index];
            self.total_added += commit.lines_added;
            self.total_deleted += commit.lines_deleted;
            
            *self.authors.entry(commit.author.clone()).or_insert(0) += 1;

            let total_changes = (commit.lines_added + commit.lines_deleted) as u64;
            self.activity_timeline.push(total_changes);
            if self.activity_timeline.len() > 30 {
                self.activity_timeline.remove(0);
            }

            self.current_index += 1;
        }
    }
}

pub fn run_tui(commits: Vec<CommitInfo>) -> Result<(), Box<dyn Error>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let app_state = AppState::new(commits);
    let tick_rate = Duration::from_millis(100); // 10 ticks per second
    
    let res = run_app(&mut terminal, tick_rate, app_state);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    if let Err(err) = res {
        println!("{:?}", err)
    }

    Ok(())
}

fn run_app<B: Backend>(
    terminal: &mut Terminal<B>,
    tick_rate: Duration,
    mut app: AppState,
) -> Result<(), Box<dyn Error>> where <B as Backend>::Error: 'static {
    
    let mut last_tick = std::time::Instant::now();

    loop {
        terminal.draw(|f| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .margin(1)
                .constraints(
                    [
                        Constraint::Length(5),      // Header / Stats
                        Constraint::Percentage(50), // Activity Chart
                        Constraint::Percentage(50), // Authors List
                    ]
                    .as_ref(),
                )
                .split(f.area());

            let mut current_date = String::from("No commits");
            if app.current_index > 0 && app.current_index <= app.commits.len() {
                let commit = &app.commits[app.current_index - 1];
                current_date = commit.datetime.format("%Y-%m-%d %H:%M:%S").to_string();
            }

            // 1. Header & Stats
            let status_text = if app.current_index >= app.commits.len() {
                " [FINISHED]"
            } else if app.is_playing {
                " [PLAYING]"
            } else {
                " [PAUSED]"
            };

            let header_text = format!(
                " Time: {} {} | Commits processed: {}/{} \n Lines Added: {} | Lines Deleted: {}\n Controls: [Space] Play/Pause | [q] or [Esc] Quit",
                current_date,
                status_text,
                app.current_index,
                app.commits.len(),
                app.total_added,
                app.total_deleted
            );

            let header = Paragraph::new(header_text)
                .block(Block::default().borders(Borders::ALL).title(" Git Analyzer - Animated History "))
                .style(Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD));
            f.render_widget(header, chunks[0]);

            // 2. Activity Chart (Lines changed over time sliding window)
            let chart_data: Vec<(&str, u64)> = app.activity_timeline
                .iter()
                .enumerate()
                .map(|(_i, &v)| ("", v)) // We don't need labels for the raw activity
                .collect();

            let barchart = BarChart::default()
                .block(Block::default().title(" Recent Activity (Lines Added+Deleted) ").borders(Borders::ALL))
                .data(&chart_data)
                .bar_width(3)
                .bar_gap(1)
                .bar_style(Style::default().fg(Color::Cyan))
                .value_style(Style::default().bg(Color::Cyan).fg(Color::Black));
            f.render_widget(barchart, chunks[1]);

            // 3. Authors List (Racing style)
            let mut authors_vec: Vec<(&String, &usize)> = app.authors.iter().collect();
            authors_vec.sort_by(|a, b| b.1.cmp(a.1)); // Sort descending by commit count

            let authors_list: Vec<ListItem> = authors_vec
                .into_iter()
                .take(15) // Top 15 max
                .map(|(name, commits)| {
                    ListItem::new(Line::from(vec![
                        Span::styled(format!("{:<20}", name), Style::default().fg(Color::Green)),
                        Span::raw(format!(" {} commits", commits)),
                    ]))
                })
                .collect();

            let authors_widget = List::new(authors_list)
                .block(Block::default().borders(Borders::ALL).title(" Top Authors (Live) "))
                .style(Style::default().fg(Color::White));
            f.render_widget(authors_widget, chunks[2]);
        })?;

        let timeout = tick_rate
            .checked_sub(last_tick.elapsed())
            .unwrap_or_else(|| Duration::from_secs(0));
            
        if crossterm::event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char(' ') => app.is_playing = !app.is_playing, // Play/Pause
                    _ => {}
                }
            }
        }

        if last_tick.elapsed() >= tick_rate {
            app.tick();
            last_tick = std::time::Instant::now();
        }
    }
}
