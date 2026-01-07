# WARP.md

This file provides guidance to WARP (warp.dev) when working with code in this repository.

## Build & Run

```bash
# Run with a repo argument (required)
cargo run -- owner/repo
cargo run -- facebook/react --limit 500

# Install locally
cargo install --path .

# Check/lint
cargo check
cargo fmt
```

## Architecture

Rust TUI app using ratatui + crossterm. Fetches GitHub issues via `gh` CLI.

### Modules

- `main.rs` - CLI parsing (clap), terminal setup, event loop
- `app.rs` - App state: issues, selection, filter, input mode
- `cache.rs` - SQLite cache for issues (stored in `~/.cache/issue-triage/`)
- `github.rs` - `gh issue list` wrapper, JSON parsing, `open` for browser, prompt generation
- `ui.rs` - ratatui rendering: header, split-pane (list + preview), help bar



