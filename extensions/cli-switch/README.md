# CLI Switch (`cli-switch`)

An airoom extension (Process API 1 / Panel API 2) for managing and safely switching provider profiles and official accounts across **Claude Code**, **Codex CLI**, and **Antigravity CLI (`agy`)**.

## Features

- **Unified Profile Management**: Manage `api_relay` (Claude Code, Codex CLI) and `oauth_snapshot` (Claude Code, Codex CLI, agy) profiles with create, live capture, edit (preserving secrets when editing non-secret fields), duplicate, delete, and one-click switch.
- **Lossless Native Config Editing**:
  - Claude Code (`~/.claude/settings.json` + `~/.claude/.credentials.json`): updates `env.ANTHROPIC_*` and model settings while preserving `hooks`, `plugins`, `statusLine`, and unrelated fields.
  - Codex CLI (`~/.codex/config.toml` + `~/.codex/auth.json`): comment-preserving TOML updates to `model_provider` and `[model_providers.<id>]` while preserving comments, `[projects.*]`, `[hooks]`, `[tui]`, and unrelated sections.
  - agy (`~/.gemini/antigravity-cli/antigravity-oauth-token` + `settings.json`): multi-account OAuth snapshot switching and lossless model/effort merge.
- **Account Safety & Rollback**:
  - Identity-verified OAuth Sync-Back before switching away when refresh tokens rotate on disk.
  - Automatic full backups before every switch or restore (20 snapshots retained independently per CLI), with one-click rollback and rollback-of-restore.
  - Pre-switch syntax validation (corrupted JSON/TOML files are left untouched byte-for-byte), atomic write (`0600`, `fsync`, rename), and `agy server status` active-turn protection.
- **Diagnostics**: Environment and local file conflict detection, concurrent short-timeout HTTP endpoint probing (unauthenticated by default), and `agy` login & quota health inspection.

## Local Security Boundary

Profiles and backups are stored locally under `~/.airoom/plugin-data/cli-switch/` with `0700` directory permissions and `0600` file permissions. These OS permissions restrict access by other system users, but do not prevent other processes running under the same OS user account from reading local files. Plaintext API keys and OAuth tokens are never returned in RPC responses, errors, or panel events.
