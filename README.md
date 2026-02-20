# Git Analyzer

A Terminal User Interface (TUI) tool written in Rust for analyzing and visualizing Git repository histories.

## Features

- **Asynchronous Parsing**: Uses `git2` bindings and background threads to parse repositories without blocking the UI.
- **Animation**: Visualizes repository changes chronologically, showing commits and line count averages over time.
- **Multi-View Interface**: Switch between different layouts using keyboard shortcuts:
  - **[1] Authors & Teams**: Displays all-time Top Authors, Fastest Growing Authors (Last 90 Days), and Recent Merges.
  - **[2] Files & Tech Stack**: Displays Most Modified Files and a Line Breakdown per file extension.
  - **[3] Largest Commits**: Displays a list of the largest commits by total lines changed.

## Installation and Usage

Ensure Rust and Cargo are installed, then build and run the application:

```bash
cargo run --release
```

By default, the tool analyzes the Git repository in the current working directory. To analyze a different repository, use the `--path` argument:

```bash
cargo run --release -- --path /path/to/repo
```

## Controls

- **`1`**: Switch to Authors & Merges View.
- **`2`**: Switch to Files & Tech Stack View.
- **`3`**: Switch to Largest Commits View.
- **`Spacebar`**: Pause or Play the timeline.
- **`q` or `Esc`**: Quit the application.
