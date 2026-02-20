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

#[derive(Clone, PartialEq)]
enum ViewState {
    Authors,
    Files,
    Commits,
}

#[derive(Clone)]
struct FileStat {
    changes: usize, // insertions + deletions
}

#[derive(Clone)]
struct LangStat {
    lines_added: usize,
    lines_deleted: usize,
}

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
    current_view: ViewState,
    files: HashMap<String, FileStat>,
    top_files: Vec<(String, FileStat)>,
    languages: HashMap<String, LangStat>,
    top_languages: Vec<(String, LangStat)>,
    largest_commits: Vec<CommitInfo>,
    net_lines: i64,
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
            current_view: ViewState::Authors,
            files: HashMap::new(),
            top_files: Vec::new(),
            languages: HashMap::new(),
            top_languages: Vec::new(),
            largest_commits: Vec::new(),
            net_lines: 0,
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
                    self.net_lines = self.net_lines + commit.net_lines;
                    self.current_date = commit.datetime.format("%Y-%m-%d %H:%M:%S").to_string();
                    self.current_timestamp = commit.timestamp;

                    // Track Largest Commits
                    let total_commit_changes = commit.lines_added + commit.lines_deleted;
                    let pos = self.largest_commits.partition_point(|c| (c.lines_added + c.lines_deleted) > total_commit_changes);
                    if pos < 20 {
                        self.largest_commits.insert(pos, commit.clone());
                        if self.largest_commits.len() > 20 {
                            self.largest_commits.pop();
                        }
                    }

                    // Track Files and Languages
                    for (file_path, (add, del)) in &commit.files_changed {
                        let f_stat = self.files.entry(file_path.clone()).or_insert(FileStat { changes: 0 });
                        f_stat.changes += add + del;

                        let ext = std::path::Path::new(file_path)
                            .extension()
                            .and_then(|s| s.to_str())
                            .unwrap_or("unknown")
                            .to_string();

                        let l_stat = self.languages.entry(ext).or_insert(LangStat { lines_added: 0, lines_deleted: 0 });
                        l_stat.lines_added += add;
                        l_stat.lines_deleted += del;
                    }
                    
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
            
            // Re-sort Files
            let mut top_f: Vec<(&String, &FileStat)> = Vec::with_capacity(21);
            for (path, stat) in &self.files {
                let pos = top_f.partition_point(|&(_p, s)| s.changes > stat.changes);
                if pos < 20 {
                    top_f.insert(pos, (path, stat));
                    if top_f.len() > 20 { top_f.pop(); }
                }
            }
            self.top_files = top_f.into_iter().map(|(p, s)| (p.clone(), s.clone())).collect();

            // Re-sort Languages
            let mut top_l: Vec<(&String, &LangStat)> = Vec::with_capacity(21);
            for (ext, stat) in &self.languages {
                let pos = top_l.partition_point(|&(_e, s)| (s.lines_added + s.lines_deleted) > (stat.lines_added + stat.lines_deleted));
                if pos < 20 {
                    top_l.insert(pos, (ext, stat));
                    if top_l.len() > 20 { top_l.pop(); }
                }
            }
            self.top_languages = top_l.into_iter().map(|(e, s)| (e.clone(), s.clone())).collect();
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
                " Time: {} {} | Commits: {} | Net Size: {} lines ({})\n Lines Added: {} (Avg: {}/c) | Lines Deleted: {} (Avg: {}/c)\n Views: [1] Authors [2] Files [3] Commits | Controls: [Space] Play/Pause | [q] Quit",
                app.current_date,
                status_text,
                format_number(app.commits_processed),
                format_number(app.net_lines.abs() as usize),
                if app.net_lines >= 0 { "+" } else { "-" },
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

            // Render View State Container
            if app.current_view == ViewState::Authors {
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
            } else if app.current_view == ViewState::Files {
                let file_chunks = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(50), Constraint::Percentage(50)].as_ref())
                    .split(chunks[2]);

                let files_list: Vec<ListItem> = app.top_files
                    .iter()
                    .map(|(path, stat)| {
                        ListItem::new(Line::from(vec![
                            Span::styled(format!("{:<40}", path), Style::default().fg(Color::Yellow)),
                            Span::raw(format!(" {} line changes", format_number(stat.changes))),
                        ]))
                    })
                    .collect();

                let files_widget = List::new(files_list)
                    .block(Block::default().borders(Borders::ALL).title(" Most Churned Files (Hotspots) "))
                    .style(Style::default().fg(Color::White));
                f.render_widget(files_widget, file_chunks[0]);

                let lang_list: Vec<ListItem> = app.top_languages
                    .iter()
                    .map(|(ext, stat)| {
                        let net = (stat.lines_added as i64) - (stat.lines_deleted as i64);
                        ListItem::new(Line::from(vec![
                            Span::styled(format!("{:<15}", ext), Style::default().fg(Color::Magenta).add_modifier(Modifier::BOLD)),
                            Span::styled(format!("Net: {}{}", if net >= 0 { "+" } else { "-" }, format_number(net.abs() as usize)), Style::default().fg(if net >= 0 { Color::Green } else { Color::Red })),
                            Span::raw(format!(" (+{} / -{})", format_number(stat.lines_added), format_number(stat.lines_deleted))),
                        ]))
                    })
                    .collect();

                let lang_widget = List::new(lang_list)
                    .block(Block::default().borders(Borders::ALL).title(" Languages Breakdown (Extensions) "))
                    .style(Style::default().fg(Color::White));
                f.render_widget(lang_widget, file_chunks[1]);

            } else if app.current_view == ViewState::Commits {
                let commit_chunks = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Percentage(100)].as_ref())
                    .split(chunks[2]);

                let commits_list: Vec<ListItem> = app.largest_commits
                    .iter()
                    .map(|c| {
                        let total = c.lines_added + c.lines_deleted;
                        ListItem::new(Line::from(vec![
                            Span::styled(format!("{:<15}", format_number(total)), Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)),
                            Span::raw(format!(" (+{} / -{}) ", format_number(c.lines_added), format_number(c.lines_deleted))),
                            Span::styled(format!(" by {:<15} ", c.author), Style::default().fg(Color::Cyan)),
                            Span::raw(format!(" [{}]", c.datetime.format("%Y-%m-%d"))),
                        ]))
                    })
                    .collect();

                let commits_widget = List::new(commits_list)
                    .block(Block::default().borders(Borders::ALL).title(" Wall of Fame (Largest Commits Ever) "))
                    .style(Style::default().fg(Color::White));
                f.render_widget(commits_widget, commit_chunks[0]);
            }
        })?;

        let timeout = tick_rate
            .checked_sub(last_tick.elapsed())
            .unwrap_or_else(|| Duration::from_secs(0));
            
        if crossterm::event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char(' ') => app.is_playing = !app.is_playing, // Play/Pause
                    KeyCode::Char('1') => app.current_view = ViewState::Authors,
                    KeyCode::Char('2') => app.current_view = ViewState::Files,
                    KeyCode::Char('3') => app.current_view = ViewState::Commits,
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
