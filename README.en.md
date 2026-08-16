# TokenPulse

An AI usage tracking tool for Windows desktop. It captures AI API requests through a local proxy or transcript parsing, tracks tokens and costs, and shows provider balance plus session- and project-level data.

## Features

### Usage & Cost
- Token stats (Input / Output / Cache / Reasoning), aggregated by today, this week, this month, and all time
- Cost calculation with a configurable price table; unknown prices show N/A, never treated as 0
- Multi-dimension stats: model, provider, account, session, project, date
- Usage trends, cache hit rate, model ranking

### Balance & Budget
- DeepSeek official balance, multi-currency display with automatic exchange rates
- Monthly / weekly budgets, end-of-month forecast, anomaly alerts
- Subscription tracking: renewal date, monthly usage cost comparison, break-even multiple

### Capture
- Local proxy (127.0.0.1 only, streaming supported)
- Transcript parsing: Codex, Claude Code, OpenCode, Cursor, Gemini CLI
- Generic OpenAI-compatible custom providers
- Cross-source deduplication to avoid double counting

### Sessions & Projects
- Session aggregation: title, request count, tokens, cost
- Project attribution: automatic detection from Git repository / working directory

### Interface
- Borderless rounded window; Compact / Normal / Expanded sizes
- Opacity (60–100%), always on top, dimming when unfocused
- System tray and global shortcut Ctrl+Shift+D; single instance
- 14 themes + custom theme + custom background

### Languages
English, 中文, 日本語, 한국어, Español, Français, Deutsch, Português, Русский, Italiano

### Data Management
- Local SQLite; CSV / JSON export (including incremental), auto export
- Daily auto backup (keeps 7), backup / restore
- Optional HTTP API and multi-device sync
- Update check (GitHub Releases)

### Diagnostics
Database health, cost N/A reasons, WSL status, capture tool status

## Requirements

- Windows 10/11 x64
- WebView2 Runtime (usually preinstalled on Windows 10/11)

## Installation

Download the installer or portable exe from [Releases](https://github.com/Shirokkawa/TokenPulse/releases) and run it.

## Quick Start

1. Settings → API: enter your DeepSeek API Key (stored in the Windows Credential Manager).
2. Settings → Usage Tracking: enable the local proxy or transcript capture.
3. Point your AI tool's Base URL to `http://127.0.0.1:<port>/v1`.
4. View tokens, cost and balance on the home page; see details in the Usage, Models, Sessions and Diagnostics pages.

## Data & Privacy

- Stores metadata only (tokens, model, time, session, project); never stores prompts, responses or source code.
- API Keys are kept in the Windows Credential Manager; never written to the database or uploaded.
- Data is stored locally at `%APPDATA%\DeepSeekMonitor\data.db`.
- The HTTP API and multi-device sync are off by default and must be enabled manually.

## Building from Source

Requirements: Windows, MSVC Build Tools, Rust, Node.js 18+.

```powershell
npm install
node node_modules/typescript/bin/tsc --noEmit
node node_modules/vite/bin/vite.js build
cargo test
cargo build --release
```

## Directory Layout

- `src/`: React frontend
- `src-tauri/`: Rust / Tauri backend
- `src-tauri/src/capture/`: transcript parsing and auto capture

## License

MIT