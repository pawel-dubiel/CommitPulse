mod engine;
mod ui;

use clap::Parser;
use std::path::PathBuf;
use engine::extract_commits;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// Path to the git repository
    #[arg(short, long, default_value = ".")]
    path: PathBuf,
}

fn main() {
    let args = Args::parse();
    
    match extract_commits(&args.path) {
        Ok(commits) => {
            if let Err(e) = ui::run_tui(commits) {
                eprintln!("Error running TUI: {}", e);
            }
        },
        Err(e) => {
            eprintln!("Error reading repository {:?}", e);
        }
    }
}
