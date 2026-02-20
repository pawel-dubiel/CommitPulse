mod engine;
mod ui;

use clap::Parser;
use std::path::PathBuf;
use engine::stream_commits;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// Path to the git repository
    #[arg(short, long, default_value = ".")]
    path: PathBuf,
}

fn main() {
    let args = Args::parse();
    
    let (rx, _handle) = stream_commits(&args.path);
    
    if let Err(e) = ui::run_tui(rx) {
        eprintln!("Error running TUI: {}", e);
    }
}
