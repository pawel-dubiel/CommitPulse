use chrono::{DateTime, TimeZone, Utc};
use git2::{Repository, Oid};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct CommitInfo {
    pub id: String,
    pub author: String,
    pub datetime: DateTime<Utc>,
    pub timestamp: i64,
    pub lines_added: usize,
    pub lines_deleted: usize,
}

pub fn extract_commits<P: AsRef<Path>>(repo_path: P) -> Result<Vec<CommitInfo>, git2::Error> {
    let repo = Repository::open(repo_path)?;
    let mut revwalk = repo.revwalk()?;
    revwalk.push_head()?;
    revwalk.set_sorting(git2::Sort::TIME | git2::Sort::REVERSE)?;

    let mut commits = Vec::new();

    for oid_result in revwalk {
        let oid = oid_result?;
        let commit = repo.find_commit(oid)?;

        // Author
        let author = commit.author();
        let name = author.name().unwrap_or("Unknown").to_string();

        // Time
        let time = commit.time();
        let datetime: DateTime<Utc> = Utc.timestamp_opt(time.seconds(), 0).unwrap();

        // Diff stats (lines added/deleted)
        let mut lines_added = 0;
        let mut lines_deleted = 0;

        let tree = commit.tree()?;
        let parent_tree = if commit.parent_count() > 0 {
            Some(commit.parent(0)?.tree()?)
        } else {
            None
        };

        let diff = repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), None)?;
        let stats = diff.stats()?;
        lines_added = stats.insertions();
        lines_deleted = stats.deletions();

        commits.push(CommitInfo {
            id: oid.to_string(),
            author: name,
            datetime,
            timestamp: time.seconds(),
            lines_added,
            lines_deleted,
        });
    }

    Ok(commits)
}
