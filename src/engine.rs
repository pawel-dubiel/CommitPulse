use chrono::{DateTime, TimeZone, Utc};
use git2::Repository;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;

#[derive(Debug, Clone)]
pub struct CommitInfo {
    pub id: String,
    pub author: String,
    pub datetime: DateTime<Utc>,
    pub timestamp: i64,
    pub lines_added: usize,
    pub lines_deleted: usize,
    pub is_merge: bool,
    pub merge_msg: Option<String>,
}

pub fn stream_commits<P: AsRef<Path>>(repo_path: P) -> (mpsc::Receiver<CommitInfo>, thread::JoinHandle<Result<(), String>>) {
    let (tx, rx) = mpsc::channel();
    let path_buf: PathBuf = repo_path.as_ref().to_path_buf();

    let handle = thread::spawn(move || -> Result<(), String> {
        let repo = Repository::open(&path_buf).map_err(|e| e.to_string())?;
        let mut revwalk = repo.revwalk().map_err(|e| e.to_string())?;
        revwalk.push_head().map_err(|e| e.to_string())?;
        revwalk.set_sorting(git2::Sort::TIME | git2::Sort::REVERSE).map_err(|e| e.to_string())?;

        for oid_result in revwalk {
            let oid = oid_result.map_err(|e| e.to_string())?;
            let commit = repo.find_commit(oid).map_err(|e| e.to_string())?;

            // Author
            let author = commit.author();
            let name = author.name().unwrap_or("Unknown").to_string();

            // Time
            let time = commit.time();
            let datetime: DateTime<Utc> = Utc.timestamp_opt(time.seconds(), 0).unwrap();

            // Diff stats (lines added/deleted)
            let tree = commit.tree().map_err(|e| e.to_string())?;
            let parent_tree = if commit.parent_count() > 0 {
                Some(commit.parent(0).map_err(|e| e.to_string())?.tree().map_err(|e| e.to_string())?)
            } else {
                None
            };

            let diff = repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&tree), None).map_err(|e| e.to_string())?;
            let stats = diff.stats().map_err(|e| e.to_string())?;
            let lines_added = stats.insertions();
            let lines_deleted = stats.deletions();

            let is_merge = commit.parent_count() > 1;
            let merge_msg = if is_merge {
                commit.summary().map(|s| s.to_string())
            } else {
                None
            };

            let info = CommitInfo {
                id: oid.to_string(),
                author: name,
                datetime,
                timestamp: time.seconds(),
                lines_added,
                lines_deleted,
                is_merge,
                merge_msg,
            };

            // Send to UI thread. If it's closed, we can just stop.
            if tx.send(info).is_err() {
                break;
            }
        }

        Ok(())
    });

    (rx, handle)
}
