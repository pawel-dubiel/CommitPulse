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
use std::{error::Error, io, collections::{HashMap, VecDeque}};
use std::time::Duration;
use std::sync::mpsc;

use crate::engine::CommitInfo;

#[derive(Clone)]
struct AuthorInfo {
    commits: usize,
    lines_added: usize,
    lines_deleted: usize,
}

#[derive(Clone)]
struct RecentCommit {
    author: String,
    timestamp: i64,
    lines_added: usize,
    lines_deleted: usize,
}

struct AppState {
    commits_processed: usize,
    total_added: usize,
    total_deleted: usize,
    authors: HashMap<String, AuthorInfo>,
    top_authors: Vec<(String, AuthorInfo)>,
    recent_commits: VecDeque<RecentCommit>, // Keeps commits from the last 90 days
    recent_authors: HashMap<String, AuthorInfo>,
    top_recent_authors: Vec<(String, AuthorInfo)>,
    recent_merges: VecDeque<CommitInfo>,    // Keeps merges from the last 30 days
    activity_timeline: Vec<u64>, // last 30 frames of total changes
    is_playing: bool,
    is_finished: bool,
    current_date: String,
    current_timestamp: i64,
    rx: mpsc::Receiver<CommitInfo>,
}

impl AppState {
    fn new(rx: mpsc::Receiver<CommitInfo>) -> Self {
        Self {
            commits_processed: 0,
            total_added: 0,
            total_deleted: 0,
            authors: HashMap::new(),
            top_authors: Vec::new(),
            recent_commits: VecDeque::new(),
            recent_authors: HashMap::new(),
            top_recent_authors: Vec::new(),
            recent_merges: VecDeque::new(),
            activity_timeline: vec![0; 30],
            is_playing: true,
            is_finished: false,
            current_date: String::from("Starting..."),
            current_timestamp: 0,
            rx,
        }
    }

    fn tick(&mut self) {
        if !self.is_playing || self.is_finished {
            return;
        }

        let mut changed_authors = false;

        // Try reading until the queue is empty or channel disconnected
        for _ in 0..50 {
            match self.rx.try_recv() {
                Ok(commit) => {
                    changed_authors = true;
                    self.commits_processed += 1;
                    self.total_added += commit.lines_added;
                    self.total_deleted += commit.lines_deleted;
                    self.current_date = commit.datetime.format("%Y-%m-%d %H:%M:%S").to_string();
                    self.current_timestamp = commit.timestamp;
                    
                    let author_info = self.authors.entry(commit.author.clone()).or_insert(AuthorInfo {
                        commits: 0,
                        lines_added: 0,
                        lines_deleted: 0,
                    });
                    author_info.commits += 1;
                    author_info.lines_added += commit.lines_added;
                    author_info.lines_deleted += commit.lines_deleted;

                    // Save to recent sliding window
                    self.recent_commits.push_back(RecentCommit {
                        author: commit.author.clone(),
                        timestamp: commit.timestamp,
                        lines_added: commit.lines_added,
                        lines_deleted: commit.lines_deleted,
                    });

                    let r_author_info = self.recent_authors.entry(commit.author.clone()).or_insert(AuthorInfo {
                        commits: 0,
                        lines_added: 0,
                        lines_deleted: 0,
                    });
                    r_author_info.commits += 1;
                    r_author_info.lines_added += commit.lines_added;
                    r_author_info.lines_deleted += commit.lines_deleted;

                    // Save merges
                    if commit.is_merge {
                        self.recent_merges.push_back(commit.clone());
                    }

                    let total_changes = (commit.lines_added + commit.lines_deleted) as u64;
                    self.activity_timeline.push(total_changes);
                    if self.activity_timeline.len() > 30 {
                        self.activity_timeline.remove(0);
                    }
                },
                Err(mpsc::TryRecvError::Empty) => {
                    break;
                },
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.is_finished = true;
                    break;
                }
            }
        }

        // Prune recent commits older than 90 days
        let ninety_days_ago = self.current_timestamp - 7_776_000;
        while let Some(c) = self.recent_commits.front() {
            if c.timestamp < ninety_days_ago {
                if let Some(info) = self.recent_authors.get_mut(&c.author) {
                    info.commits = info.commits.saturating_sub(1);
                    info.lines_added = info.lines_added.saturating_sub(c.lines_added);
                    info.lines_deleted = info.lines_deleted.saturating_sub(c.lines_deleted);
                }
                self.recent_commits.pop_front();
                changed_authors = true;
            } else {
                break;
            }
        }
        self.recent_authors.retain(|_, info| info.commits > 0);

        // Prune recent merges older than 30 days
        let thirty_days_ago = self.current_timestamp - 2_592_000;
        while let Some(m) = self.recent_merges.front() {
            if m.timestamp < thirty_days_ago {
                self.recent_merges.pop_front();
            } else {
                break;
            }
        }

        if changed_authors {
            self.top_authors = get_top_20(&self.authors);
            self.top_recent_authors = get_top_20(&self.recent_authors);
        }
    }
}

fn get_top_20(authors: &HashMap<String, AuthorInfo>) -> Vec<(String, AuthorInfo)> {
    let mut top: Vec<(&String, &AuthorInfo)> = Vec::with_capacity(21);
    for (name, info) in authors {
        let pos = top.partition_point(|&(_n, i)| i.commits > info.commits);
        if pos < 20 {
            top.insert(pos, (name, info));
            if top.len() > 20 {
                top.pop();
            }
        }
    }
    top.into_iter().map(|(n, i)| (n.clone(), i.clone())).collect()
}

fn format_number(n: usize) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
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
                        Constraint::Percentage(40), // Activity Chart
                        Constraint::Percentage(60), // Authors Split Lists
                    ]
                    .as_ref(),
                )
                .split(f.area());

            let bottom_chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Ratio(1, 3), Constraint::Ratio(1, 3), Constraint::Ratio(1, 3)].as_ref())
                .split(chunks[2]);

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
                format_number(app.commits_processed),
                format_number(app.total_added),
                format_number(avg_added),
                format_number(app.total_deleted),
                format_number(avg_deleted)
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
            let authors_list: Vec<ListItem> = app.top_authors
                .iter()
                .map(|(name, info)| {
                    let avg_add = if info.commits > 0 { info.lines_added / info.commits } else { 0 };
                    let avg_del = if info.commits > 0 { info.lines_deleted / info.commits } else { 0 };
                    
                    ListItem::new(Line::from(vec![
                        Span::styled(format!("{:<20}", name), Style::default().fg(Color::Green)),
                        Span::raw(format!(" {} commits ", format_number(info.commits))),
                        Span::styled(format!("(+{} / -{} avg/commit)", format_number(avg_add), format_number(avg_del)), Style::default().fg(Color::DarkGray)),
                    ]))
                })
                .collect();

            let authors_widget = List::new(authors_list)
                .block(Block::default().borders(Borders::ALL).title(" Top Authors (All-Time) "))
                .style(Style::default().fg(Color::White));
            f.render_widget(authors_widget, bottom_chunks[0]);

            // 4. Fastest Growing Authors List (Recent 3 Months)
            let growing_authors_list: Vec<ListItem> = app.top_recent_authors
                .iter()
                .map(|(name, info)| {
                    ListItem::new(Line::from(vec![
                        Span::styled(format!("{:<20}", name), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                        Span::raw(format!(" {} commits (Recent)", format_number(info.commits))),
                    ]))
                })
                .collect();

            let growing_authors_widget = List::new(growing_authors_list)
                .block(Block::default().borders(Borders::ALL).title(" Fastest Growing Authors (Last 90 Days) "))
                .style(Style::default().fg(Color::White));
            f.render_widget(growing_authors_widget, bottom_chunks[1]);

            // 5. Recent Merges List (Recent 30 Days)
            // recent_merges is a VecDeque ordered oldest to newest, so we iterate in reverse
            let merges_list: Vec<ListItem> = app.recent_merges
                .iter()
                .rev()
                .take(20) // Top 20 max
                .map(|m| {
                    let summary = m.merge_msg.clone().unwrap_or_else(|| "Unknown Merge".to_string());
                    ListItem::new(Line::from(vec![
                        Span::styled(format!("{:<30}", summary), Style::default().fg(Color::Magenta)),
                        Span::raw(format!(" (by {})", m.author)),
                    ]))
                })
                .collect();

            let merges_widget = List::new(merges_list)
                .block(Block::default().borders(Borders::ALL).title(" Recent Merges (Last 30 Days) "))
                .style(Style::default().fg(Color::White));
            f.render_widget(merges_widget, bottom_chunks[2]);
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
