# Git Analyzer 3

A blazingly fast, multi-view Terminal User Interface (TUI) for analyzing and animating Git repository history. Built entirely in Rust.

## Features

- **Blazing Fast Parsing**: Uses `git2` Rust bindings and isolated background threads to parse massive repositories (like the Linux kernel) seamlessly without blocking the UI.
- **Animated Playback**: Watch as your codebase grows over time with animated commits and running visual averages.
- **Multi-View Dashboard**: Switch between different analytical layouts on the fly:
  - **[1] Authors & Teams**: View all-time Top Authors, Fastest Growing Authors (Last 90 Days), and a fading chronological feed of Recent Merges.
  - **[2] Files & Tech Stack**: View the Most Churned Files (identifying code hotspots) and track how your Language Breakdown (Net Lines per Extension) evolves.
  - **[3] Largest Commits**: A running "Wall of Fame" tracking the most massive refactors and formatting drops to ever hit the repository.

## Installation and Usage

To run the analyzer, ensure you have Rust installed and run:

```bash
cargo run --release
```

By default, the tool will analyze the repository located in your current working directory. You can optionally target any other repository on your system by providing the `--path` argument:

```bash
cargo run --release -- --path /path/to/some-other-repo
```

### Controls

Use your keyboard to drive the TUI:

- **`1`**: Switch to Authors & Merges View.
- **`2`**: Switch to Files & Tech Stack View.
- **`3`**: Switch to Largest Commits View.
- **`Spacebar`**: Pause / Play the timeline stream.
- **`q` or `Esc`**: Quit the dashboard.
