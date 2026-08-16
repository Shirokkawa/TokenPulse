//! Phase 4.5 P0 — Automatic Capture Manager.
//!
//! Detects locally installed AI tools (Claude Code, Codex, OpenCode, Cursor),
//! captures usage from their local transcripts when reliably parseable
//! (usage_source = `local_transcript`), and — only with explicit user
//! confirmation — auto-configures tools whose protocol is compatible with the
//! TokenPulse local proxy. Every auto-config change is backed up and
//! restorable.
//!
//! Privacy red lines (enforced by design):
//! - We extract ONLY metadata: tokens, model, timestamp, session id, project.
//! - Prompt / response / source code / tool output is never persisted.
//! - API keys, OAuth tokens and passwords are never read or modified.

pub mod backup;
pub mod config;
pub mod detector;
pub mod manager;
pub mod models;
pub mod project;
pub mod protocol;
pub mod registry;
pub mod resolver;
pub mod tools;
