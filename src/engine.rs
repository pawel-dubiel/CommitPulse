use chrono::{DateTime, TimeZone, Utc};
use git2::{Commit, Repository, Time};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct AuthorStat {
    pub name: String,
    pub commits: usize,
}

#[derive(Debug, Clone)]
pub struct RepoStats {
    pub total_commits: usize,
    pub authors: Vec<AuthorStat>,
    pub commits_by_day: HashMap<String, usize>, // YYYY-MM-DD -> count
}

pub fn extract_stats<P: AsRef<Path>>(repo_path: P) -> Result<RepoStats, git2::Error> {
    let repo = Repository::open(repo_path)?;
    let mut revwalk = repo.revwalk()?;
    revwalk.push_head()?;
    revwalk.set_sorting(git2::Sort::TIME)?;

    let mut total_commits = 0;
    let mut author_counts: HashMap<String, usize> = HashMap::new();
    let mut commits_by_day: HashMap<String, usize> = HashMap::new();

    for oid_result in revwalk {
        let oid = oid_result?;
        let commit = repo.find_commit(oid)?;
        total_commits += 1;

        // Author stats
        let author = commit.author();
        let name = author.name().unwrap_or("Unknown").to_string();
        *author_counts.entry(name).or_insert(0) += 1;

        // Time stats (by day)
        let time = commit.time();
        let datetime: DateTime<Utc> = Utc.timestamp_opt(time.seconds(), 0).unwrap();
        let day_str = datetime.format("%Y-%m-%d").to_string();
        *commits_by_day.entry(day_str).or_insert(0) += 1;
    }

    let mut authors: Vec<AuthorStat> = author_counts
        .into_iter()
        .map(|(name, commits)| AuthorStat { name, commits })
        .collect();
    
    // Sort authors by commit count, descending
    authors.sort_by(|a, b| b.commits.cmp(&a.commits));

    Ok(RepoStats {
        total_commits,
        authors,
        commits_by_day,
    })
}
