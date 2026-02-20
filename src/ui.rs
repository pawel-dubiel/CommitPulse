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
use std::sync::mpsc;

use crate::engine::CommitInfo;

struct AuthorInfo {
    commits: usize,
    lines_added: usize,
    lines_deleted: usize,
}

struct AppState {
    commits_processed: usize,
    total_added: usize,
    total_deleted: usize,
    authors: HashMap<String, AuthorInfo>,
    activity_timeline: Vec<u64>, // last 30 frames of total changes
    is_playing: bool,
    is_finished: bool,
    current_date: String,
    rx: mpsc::Receiver<CommitInfo>,
}

impl AppState {
    fn new(rx: mpsc::Receiver<CommitInfo>) -> Self {
        Self {
            commits_processed: 0,
            total_added: 0,
            total_deleted: 0,
            authors: HashMap::new(),
            activity_timeline: vec![0; 30],
            is_playing: true,
            is_finished: false,
            current_date: String::from("Starting..."),
            rx,
        }
    }

    fn tick(&mut self) {
        if !self.is_playing || self.is_finished {
            return;
        }

        // Try reading until the queue is empty or channel disconnected
        // We read a batch to keep the UI smooth if parsing is faster
        for _ in 0..10 {
            match self.rx.try_recv() {
                Ok(commit) => {
                    self.commits_processed += 1;
                    self.total_added += commit.lines_added;
                    self.total_deleted += commit.lines_deleted;
                    self.current_date = commit.datetime.format("%Y-%m-%d %H:%M:%S").to_string();
                    
                    let author_info = self.authors.entry(commit.author.clone()).or_insert(AuthorInfo {
                        commits: 0,
                        lines_added: 0,
                        lines_deleted: 0,
                    });
                    author_info.commits += 1;
                    author_info.lines_added += commit.lines_added;
                    author_info.lines_deleted += commit.lines_deleted;

                    let total_changes = (commit.lines_added + commit.lines_deleted) as u64;
                    self.activity_timeline.push(total_changes);
                    if self.activity_timeline.len() > 30 {
                        self.activity_timeline.remove(0);
                    }
                },
                Err(mpsc::TryRecvError::Empty) => {
                    break; // No more commits ready right now
                },
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.is_finished = true; // Background thread finished
                    break;
                }
            }
        }
    }
}

pub fn run_tui(rx: mpsc::Receiver<CommitInfo>) -> Result<(), Box<dyn Error>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let app_state = AppState::new(rx);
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

            // 1. Header & Stats
            let status_text = if app.is_finished {
                " [FINISHED]"
            } else if app.is_playing {
                " [STREAMING YAY]"
            } else {
                " [PAUSED]"
            };

            let avg_added = if app.commits_processed > 0 { app.total_added / app.commits_processed } else { 0 };
            let avg_deleted = if app.commits_processed > 0 { app.total_deleted / app.commits_processed } else { 0 };

            let header_text = format!(
                " Time: {} {} | Commits Processed: {} \n Lines Added: {} (Avg: {}/commit) | Lines Deleted: {} (Avg: {}/commit)\n Controls: [Space] Play/Pause | [q] Quit",
                app.current_date,
                status_text,
                app.commits_processed,
                app.total_added,
                avg_added,
                app.total_deleted,
                avg_deleted
            );

            let header = Paragraph::new(header_text)
                .block(Block::default().borders(Borders::ALL).title(" Git Analyzer - Live Streaming History "))
                .style(Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD));
            f.render_widget(header, chunks[0]);

            // 2. Activity Chart (Lines changed over time sliding window)
            let chart_data: Vec<(&str, u64)> = app.activity_timeline
                .iter()
                .enumerate()
                .map(|(_i, &v)| ("", v)) 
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
            let mut authors_vec: Vec<(&String, &AuthorInfo)> = app.authors.iter().collect();
            authors_vec.sort_by(|a, b| b.1.commits.cmp(&a.1.commits)); // Sort descending by commit count

            let authors_list: Vec<ListItem> = authors_vec
                .into_iter()
                .take(15) // Top 15 max
                .map(|(name, info)| {
                    let avg_add = if info.commits > 0 { info.lines_added / info.commits } else { 0 };
                    let avg_del = if info.commits > 0 { info.lines_deleted / info.commits } else { 0 };
                    
                    ListItem::new(Line::from(vec![
                        Span::styled(format!("{:<20}", name), Style::default().fg(Color::Green)),
                        Span::raw(format!(" {} commits ", info.commits)),
                        Span::styled(format!("(+{} / -{} avg/commit)", avg_add, avg_del), Style::default().fg(Color::DarkGray)),
                    ]))
                })
                .collect();

            let authors_widget = List::new(authors_list)
                .block(Block::default().borders(Borders::ALL).title(" Top Authors (Live Streaming) "))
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
