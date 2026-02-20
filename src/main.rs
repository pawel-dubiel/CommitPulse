mod engine;

use clap::Parser;
use std::path::PathBuf;
use engine::extract_stats;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// Path to the git repository
    #[arg(short, long, default_value = ".")]
    path: PathBuf,
}

fn main() {
    let args = Args::parse();
    
    println!("Analyzing repository at: {:?}", args.path);
    match extract_stats(&args.path) {
        Ok(stats) => {
            println!("Total Commits: {}", stats.total_commits);
            println!("Top 3 Authors:");
            for author in stats.authors.iter().take(3) {
                println!("  - {}: {} commits", author.name, author.commits);
            }
        },
        Err(e) => {
            eprintln!("Error reading repository: {}", e);
        }
    }
}
