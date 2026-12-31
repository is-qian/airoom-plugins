use crate::model::{
    AgyHealthResponse, AgyServerStatus, AgyUsageItem, AppError, AuthMode, ClaudeAuthEnvKey,
    CliKind, ProbeResult, RuntimeContext, StoredProfile,
};
use crate::security::{format_json_parse_error, redact_sensitive};
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::task::JoinSet;

// Leave safety headroom below the strict 4s per-endpoint and 12s batch ceilings
// so timer wheel + scheduler wakeup jitter never pushes latency_ms > 4000ms or batch > 12000ms.
const PER_ENDPOINT_TIMEOUT: Duration = Duration::from_millis(3800);
const PER_ENDPOINT_CONNECT_TIMEOUT: Duration = Duration::from_millis(2800);
const TOTAL_PROBE_TIMEOUT: Duration = Duration::from_millis(11500);
const AGY_CMD_TIMEOUT: Duration = Duration::from_secs(5);
const AGY_RESTART_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone)]
struct CmdOutput {
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn push_unique_dir(dirs: &mut Vec<PathBuf>, dir: PathBuf) {
    if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
        dirs.push(dir);
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn build_augmented_path_dirs(ctx: &RuntimeContext) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    push_unique_dir(&mut dirs, ctx.home_dir.join(".local/bin"));
    push_unique_dir(&mut dirs, ctx.home_dir.join(".gemini/antigravity-cli/bin"));
    push_unique_dir(&mut dirs, ctx.home_dir.join(".npm-global/bin"));
    push_unique_dir(&mut dirs, ctx.home_dir.join(".bun/bin"));
    #[cfg(target_os = "macos")]
    {
        push_unique_dir(&mut dirs, PathBuf::from("/opt/homebrew/bin"));
        push_unique_dir(&mut dirs, PathBuf::from("/opt/homebrew/sbin"));
        push_unique_dir(&mut dirs, PathBuf::from("/usr/local/bin"));
    }
    let existing_path = ctx
        .env_vars
        .get("PATH")
        .map(OsString::from)
        .or_else(|| std::env::var_os("PATH"))
        .unwrap_or_default();
    for dir in std::env::split_paths(&existing_path) {
        push_unique_dir(&mut dirs, dir);
    }
    dirs
}

fn resolve_agy_executable(ctx: &RuntimeContext) -> (OsString, Option<OsString>) {
    let search_dirs = build_augmented_path_dirs(ctx);
    let augmented_path = std::env::join_paths(&search_dirs).ok();

    let raw_bin = Path::new(&ctx.agy_bin);
    // Preserve explicit paths (e.g. CLI_SWITCH_AGY_BIN=/custom/path/agy or mock scripts in tests).
    if raw_bin.components().count() > 1 {
        return (OsString::from(&ctx.agy_bin), augmented_path);
    }

    for dir in &search_dirs {
        let candidate = dir.join(raw_bin);
        if is_executable_file(&candidate) {
            return (candidate.into_os_string(), augmented_path);
        }
    }

    (OsString::from(&ctx.agy_bin), augmented_path)
}

async fn run_agy_command(
    ctx: &RuntimeContext,
    args: &[&str],
    timeout_dur: Duration,
) -> Result<CmdOutput, AppError> {
    let (resolved_bin, augmented_path) = resolve_agy_executable(ctx);
    let mut cmd = Command::new(&resolved_bin);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    // Ensure isolated HOME when running tests via CLI_SWITCH_HOME.
    cmd.env("HOME", &ctx.home_dir);
    if let Some(path_env) = augmented_path {
        cmd.env("PATH", path_env);
    }

    let child = cmd.spawn().map_err(|e| {
        let code = if e.kind() == std::io::ErrorKind::NotFound {
            "agy_not_found"
        } else {
            "agy_command_error"
        };
        AppError::new(
            code,
            format!("Failed to run '{} {}': {e}", ctx.agy_bin, args.join(" ")),
        )
    })?;

    match tokio::time::timeout(timeout_dur, child.wait_with_output()).await {
        Ok(Ok(output)) => Ok(CmdOutput {
            exit_code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        }),
        Ok(Err(e)) => Err(AppError::new(
            "agy_command_error",
            format!("Failed waiting for '{} {}': {e}", ctx.agy_bin, args.join(" ")),
        )),
        Err(_) => Err(AppError::new(
            "server_status_timeout",
            format!(
                "Command '{} {}' timed out after {}s",
                ctx.agy_bin,
                args.join(" "),
                timeout_dur.as_secs()
            ),
        )),
    }
}

/// Inspect `agy server status` and classify into `not_running`, `idle`, `busy`, `timeout`, or `unknown`.
pub async fn check_agy_server_status(
    ctx: &RuntimeContext,
    known_secrets: &[String],
) -> AgyServerStatus {
    let out = match run_agy_command(ctx, &["server", "status"], AGY_CMD_TIMEOUT).await {
        Ok(o) => o,
        Err(err) => {
            let state = if err.code == "server_status_timeout" {
                "timeout"
            } else {
                "unknown"
            };
            return AgyServerStatus {
                state: state.to_string(),
                active_turns: 0,
                summary: redact_sensitive(&err.message, known_secrets),
            };
        }
    };

    parse_agy_server_status(&out, known_secrets)
}

fn parse_agy_server_status(out: &CmdOutput, known_secrets: &[String]) -> AgyServerStatus {
    let combined_raw = if out.stderr.trim().is_empty() {
        out.stdout.trim().to_string()
    } else if out.stdout.trim().is_empty() {
        out.stderr.trim().to_string()
    } else {
        format!("{}\n{}", out.stdout.trim(), out.stderr.trim())
    };
    let safe_summary = redact_sensitive(&combined_raw, known_secrets);

    // 1. Try JSON structured output first.
    if let Ok(val) = serde_json::from_str::<Value>(out.stdout.trim()) {
        if let Some(obj) = val.as_object() {
            let status_lower = obj
                .get("status")
                .or_else(|| obj.get("state"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_ascii_lowercase());

            if matches!(
                status_lower.as_deref(),
                Some("not_running" | "stopped" | "down" | "inactive")
            ) {
                return AgyServerStatus {
                    state: "not_running".to_string(),
                    active_turns: 0,
                    summary: if safe_summary.is_empty() {
                        "Server not running".to_string()
                    } else {
                        safe_summary
                    },
                };
            }
            if obj.get("running").and_then(|v| v.as_bool()) == Some(false) {
                return AgyServerStatus {
                    state: "not_running".to_string(),
                    active_turns: 0,
                    summary: "Server not running".to_string(),
                };
            }

            let active_turns_val = obj
                .get("active_turns")
                .or_else(|| obj.get("activeTurns"))
                .or_else(|| obj.get("active_conversations"))
                .or_else(|| obj.get("activeConversations"));

            let active_turns = active_turns_val.and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_array().map(|a| a.len() as u64))
            });
            let active_turns_unknown = active_turns_val.is_some() && active_turns.is_none();

            let summary_text = obj
                .get("summary")
                .and_then(|v| v.as_str())
                .map(|s| redact_sensitive(s, known_secrets))
                .unwrap_or_else(|| safe_summary.clone());

            if let Some(n) = active_turns {
                if n > 0 {
                    return AgyServerStatus {
                        state: "busy".to_string(),
                        active_turns: n as u32,
                        summary: summary_text,
                    };
                }
            }

            if status_lower.as_deref() == Some("busy")
                || obj.get("busy").and_then(|v| v.as_bool()) == Some(true)
            {
                return AgyServerStatus {
                    state: "busy".to_string(),
                    active_turns: 1,
                    summary: summary_text,
                };
            }

            let idle_explicitly_false =
                obj.get("idle").and_then(|v| v.as_bool()) == Some(false);
            let idle_unknown = obj
                .get("idle")
                .is_some_and(|v| !v.is_boolean());

            // Only treat a running server as idle when JSON explicitly confirms zero active turns
            // or explicit idle/non-busy boolean state without conflicting unknown fields.
            let explicitly_idle = !active_turns_unknown
                && !idle_explicitly_false
                && !idle_unknown
                && (active_turns == Some(0)
                    || status_lower.as_deref() == Some("idle")
                    || obj.get("idle").and_then(|v| v.as_bool()) == Some(true)
                    || (obj.get("running").and_then(|v| v.as_bool()) == Some(true)
                        && obj.get("busy").and_then(|v| v.as_bool()) == Some(false)));
            if explicitly_idle && out.exit_code == Some(0) {
                return AgyServerStatus {
                    state: "idle".to_string(),
                    active_turns: 0,
                    summary: summary_text,
                };
            }

            // Running without explicit idle / active_turns confirmation -> refuse conservatively (Q4).
            return AgyServerStatus {
                state: "unknown".to_string(),
                active_turns: 0,
                summary: if summary_text.is_empty() {
                    "Server running without explicit active-turn status".to_string()
                } else {
                    summary_text
                },
            };
        }
    }

    // 2. Fallback to human-readable text parsing.
    let lower = safe_summary.to_ascii_lowercase();

    if lower.contains("not running")
        || lower.contains("no shared")
        || lower.contains("no server running")
        || lower.contains("server is stopped")
        || lower.contains("status: stopped")
        || lower.contains("state: stopped")
        || lower.contains("status: inactive")
        || lower.contains("state: inactive")
        || lower.trim() == "inactive"
        || lower.contains("not started")
    {
        return AgyServerStatus {
            state: "not_running".to_string(),
            active_turns: 0,
            summary: if safe_summary.is_empty() {
                "Server not running".to_string()
            } else {
                safe_summary
            },
        };
    }

    let active_turn_count = extract_active_turn_count(&lower);
    if let Some(count) = active_turn_count {
        if count > 0 {
            return AgyServerStatus {
                state: "busy".to_string(),
                active_turns: count,
                summary: safe_summary,
            };
        }
    }

    let explicitly_zero_turns = lower.contains("no active turns")
        || lower.contains("no active turn")
        || lower.contains("no active conversations")
        || lower.contains("no active conversation")
        || lower.contains("active turns: none")
        || lower.contains("active_turns: none")
        || lower.contains("active_turns=none")
        || lower.contains("active conversations: none")
        || lower.contains("active_conversations: none");

    let unknown_active_turns = has_unknown_active_turns_line(&lower);

    if lower.contains("not idle")
        || has_busy_indicator(&lower)
        || (!explicitly_zero_turns
            && active_turn_count != Some(0)
            && !unknown_active_turns
            && lower.contains("active turn"))
        || lower.contains("in progress")
        || lower.contains("running turn")
    {
        return AgyServerStatus {
            state: "busy".to_string(),
            active_turns: 1,
            summary: safe_summary,
        };
    }

    // Any explicit unknown status/active-turns/idle value must fail closed as unknown (Q4).
    if has_unknown_status_or_idle_line(&lower) || unknown_active_turns {
        return AgyServerStatus {
            state: "unknown".to_string(),
            active_turns: 0,
            summary: safe_summary,
        };
    }

    // Only classify as idle when active-turn idleness is explicitly reported.
    // Never treat config/metadata lines like "Idle timeout: 300s" or "Idle since: unknown" as idle.
    if out.exit_code == Some(0)
        && (active_turn_count == Some(0)
            || explicitly_zero_turns
            || is_explicitly_idle_text(&lower))
    {
        return AgyServerStatus {
            state: "idle".to_string(),
            active_turns: 0,
            summary: safe_summary,
        };
    }

    AgyServerStatus {
        state: "unknown".to_string(),
        active_turns: 0,
        summary: if safe_summary.is_empty() {
            format!("Unrecognized agy server status (exit {:?})", out.exit_code)
        } else {
            safe_summary
        },
    }
}

fn split_kv_line(line: &str) -> Option<(&str, &str)> {
    let colon_pos = line.find(':');
    let eq_pos = line.find('=');
    let idx = match (colon_pos, eq_pos) {
        (Some(c), Some(e)) => c.min(e),
        (Some(c), None) => c,
        (None, Some(e)) => e,
        (None, None) => return None,
    };
    let key = line[..idx].trim();
    let val = line[idx + 1..].trim();
    if key.is_empty() {
        None
    } else {
        Some((key, val))
    }
}

fn is_unknown_value(val: &str) -> bool {
    matches!(
        val,
        "unknown" | "?" | "n/a" | "na" | "null" | "unavailable" | "indeterminate"
    )
}

fn has_unknown_active_turns_line(lower: &str) -> bool {
    for raw_line in lower.lines() {
        let line = raw_line.trim();
        if let Some((key, val)) = split_kv_line(line) {
            if matches!(
                key,
                "active turns"
                    | "active turn"
                    | "active_turns"
                    | "active conversations"
                    | "active conversation"
                    | "active_conversations"
            ) && is_unknown_value(val)
            {
                return true;
            }
        }
    }
    false
}

fn has_unknown_status_or_idle_line(lower: &str) -> bool {
    for raw_line in lower.lines() {
        let line = raw_line.trim();
        if let Some((key, val)) = split_kv_line(line) {
            if matches!(
                key,
                "status"
                    | "state"
                    | "server status"
                    | "server state"
                    | "idle"
                    | "is_idle"
                    | "is idle"
                    | "busy"
                    | "is_busy"
                    | "is busy"
            ) && (is_unknown_value(val)
                || (matches!(key, "idle" | "is_idle" | "is idle")
                    && matches!(val, "false" | "no")))
            {
                return true;
            }
        }
    }
    false
}

fn has_busy_indicator(lower: &str) -> bool {
    for raw_line in lower.lines() {
        let line = raw_line.trim();
        if !contains_word(line, "busy") {
            continue;
        }
        if line.contains("not busy") {
            continue;
        }
        if let Some((key, val)) = split_kv_line(line) {
            if matches!(key, "busy" | "is_busy" | "is busy")
                && (matches!(val, "false" | "no") || is_unknown_value(val))
            {
                continue;
            }
        }
        return true;
    }
    false
}

fn has_exact_idle_segment(text: &str) -> bool {
    for part in text.split(['(', ')', ',', ';', '|']) {
        for sub in part.split(" - ") {
            if sub.trim() == "idle" {
                return true;
            }
        }
    }
    false
}

fn is_explicitly_idle_text(lower: &str) -> bool {
    for raw_line in lower.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if let Some((key, val)) = split_kv_line(line) {
            match key {
                "status"
                | "state"
                | "server"
                | "server status"
                | "server state"
                | "activity"
                | "turn status" => {
                    if val == "idle"
                        || val.starts_with("idle (")
                        || (val.starts_with("running") && has_exact_idle_segment(val))
                    {
                        return true;
                    }
                }
                "idle" | "is_idle" | "is idle" => {
                    if matches!(val, "true" | "yes") {
                        return true;
                    }
                }
                "busy" | "is_busy" | "is busy" => {
                    if matches!(val, "false" | "no") {
                        return true;
                    }
                }
                _ => {}
            }
            continue;
        }

        if matches!(
            line,
            "idle" | "server idle" | "server is idle" | "agy server idle" | "agy server is idle"
        ) {
            return true;
        }

        if (line.starts_with("server running")
            || line.starts_with("running")
            || line.starts_with("agy server running"))
            && has_exact_idle_segment(line)
        {
            return true;
        }
    }
    false
}

fn contains_word(haystack: &str, word: &str) -> bool {
    let bytes = haystack.as_bytes();
    let mut start = 0;
    while let Some(rel) = haystack[start..].find(word) {
        let idx = start + rel;
        let end = idx + word.len();
        let left_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = end;
    }
    false
}

fn extract_active_turn_count(lower: &str) -> Option<u32> {
    // Pattern A: "active turns: 2" / "active_turns=2" / "active conversations: 1"
    for key in [
        "active turns:",
        "active turn:",
        "active_turns:",
        "active_turns=",
        "active conversations:",
        "active_conversations:",
        "active_conversations=",
    ] {
        if let Some(idx) = lower.find(key) {
            let tail = lower[idx + key.len()..].trim_start();
            let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u32>() {
                return Some(n);
            }
        }
    }

    // Pattern B: "2 active turns" / "0 active conversations" (evaluated per line so PID on a
    // previous line can never be mistaken for a turn count on the next line).
    for line in lower.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        for window in tokens.windows(3) {
            if window[1] == "active"
                && (window[2].starts_with("turn") || window[2].starts_with("conversation"))
                && !window[2].ends_with(':')
                && !window[2].ends_with('=')
                && !window[0].is_empty()
                && window[0].chars().all(|c| c.is_ascii_digit())
            {
                if let Ok(n) = window[0].parse::<u32>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

pub async fn restart_agy_server(
    ctx: &RuntimeContext,
    known_secrets: &[String],
) -> Result<String, AppError> {
    let out = run_agy_command(ctx, &["server", "restart"], AGY_RESTART_TIMEOUT).await?;
    let combined = format!("{}\n{}", out.stdout.trim(), out.stderr.trim())
        .trim()
        .to_string();
    let safe = redact_sensitive(&combined, known_secrets);
    if out.exit_code == Some(0) {
        Ok(if safe.is_empty() {
            "agy server restarted".to_string()
        } else {
            safe
        })
    } else {
        Err(AppError::new(
            "agy_restart_failed",
            format!(
                "agy server restart failed (exit {:?}): {}",
                out.exit_code, safe
            ),
        ))
    }
}

pub async fn check_agy_health(
    ctx: &RuntimeContext,
    known_secrets: &[String],
) -> AgyHealthResponse {
    let server_status = check_agy_server_status(ctx, known_secrets).await;

    let login_res = run_agy_command(ctx, &["login", "--status"], AGY_CMD_TIMEOUT).await;
    let (logged_in, account_label, guidance_en, guidance_zh) = match login_res {
        Ok(out) => {
            let combined = format!("{}\n{}", out.stdout.trim(), out.stderr.trim())
                .trim()
                .to_string();
            let safe = redact_sensitive(&combined, known_secrets);
            let lower = safe.to_ascii_lowercase();
            let is_logged_out = out.exit_code != Some(0)
                || lower.contains("not logged in")
                || lower.contains("not signed in")
                || lower.contains("logged out")
                || lower.contains("unauthenticated");
            if is_logged_out {
                let en = if !safe.is_empty() {
                    format!("Not signed in ({safe}). Run 'agy login' in your terminal to sign in.")
                } else {
                    "Not signed in. Run 'agy login' in your terminal to sign in.".to_string()
                };
                let zh = "当前未登录 agy，请在终端中运行 `agy login` 完成登录后再捕获或切换档案。"
                    .to_string();
                (false, None, Some(en), Some(zh))
            } else {
                let email = extract_email_or_account(&safe);
                (true, email, None, None)
            }
        }
        Err(err) => {
            let safe_err = redact_sensitive(&err.message, known_secrets);
            let (en, zh) = if err.code == "agy_not_found" {
                (
                    format!(
                        "Could not find '{}' executable in PATH or user bin directories (~/.local/bin, ~/.gemini/antigravity-cli/bin). Install agy or set CLI_SWITCH_AGY_BIN.",
                        ctx.agy_bin
                    ),
                    format!(
                        "未在 PATH 或常见用户目录（~/.local/bin、~/.gemini/antigravity-cli/bin）中找到 `{}` 可执行文件，无法检测 agy 登录状态。请确认已安装 agy 或设置 CLI_SWITCH_AGY_BIN。",
                        ctx.agy_bin
                    ),
                )
            } else {
                (
                    format!(
                        "Failed to check agy login status ({safe_err}). Verify 'agy login --status' in your terminal."
                    ),
                    format!(
                        "执行 agy 登录状态检查失败（{safe_err}），请在终端运行 `agy login --status` 排查。"
                    ),
                )
            };
            (false, None, Some(en), Some(zh))
        }
    };

    if !logged_in {
        return AgyHealthResponse {
            logged_in: false,
            account_label: None,
            login_guidance_en: guidance_en,
            login_guidance_zh: guidance_zh,
            server_status,
            usage_summary: None,
            usage_items: Vec::new(),
            usage_error: None,
        };
    }

    // Logged in -> fetch quota usage via `agy usage --json`.
    match run_agy_command(ctx, &["usage", "--json"], AGY_CMD_TIMEOUT).await {
        Ok(out) if out.exit_code == Some(0) => {
            match serde_json::from_str::<Value>(out.stdout.trim()) {
                Ok(val) => {
                    let (summary, items) = summarize_usage_json(&val, known_secrets);
                    AgyHealthResponse {
                        logged_in: true,
                        account_label,
                        login_guidance_en: None,
                        login_guidance_zh: None,
                        server_status,
                        usage_summary: Some(summary),
                        usage_items: items,
                        usage_error: None,
                    }
                }
                Err(e) => AgyHealthResponse {
                    logged_in: true,
                    account_label,
                    login_guidance_en: None,
                    login_guidance_zh: None,
                    server_status,
                    usage_summary: None,
                    usage_items: Vec::new(),
                    usage_error: Some(format!(
                        "Failed to parse agy usage JSON ({})",
                        format_json_parse_error(&e)
                    )),
                },
            }
        }
        Ok(out) => {
            let err_text = if out.stderr.trim().is_empty() {
                out.stdout.trim()
            } else {
                out.stderr.trim()
            };
            AgyHealthResponse {
                logged_in: true,
                account_label,
                login_guidance_en: None,
                login_guidance_zh: None,
                server_status,
                usage_summary: None,
                usage_items: Vec::new(),
                usage_error: Some(redact_sensitive(
                    &format!("agy usage failed (exit {:?}): {err_text}", out.exit_code),
                    known_secrets,
                )),
            }
        }
        Err(err) => AgyHealthResponse {
            logged_in: true,
            account_label,
            login_guidance_en: None,
            login_guidance_zh: None,
            server_status,
            usage_summary: None,
            usage_items: Vec::new(),
            usage_error: Some(redact_sensitive(&err.message, known_secrets)),
        },
    }
}

fn extract_email_or_account(text: &str) -> Option<String> {
    if let Ok(val) = serde_json::from_str::<Value>(text.trim()) {
        for key in ["email", "account", "user", "account_email"] {
            if let Some(s) = val.get(key).and_then(|v| v.as_str()) {
                if !s.trim().is_empty() {
                    return Some(s.trim().to_string());
                }
            }
        }
    }
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ',' | '<' | '>' | '"' | '\'')) {
        if token.contains('@') && token.contains('.') && token.len() <= 128 {
            return Some(token.to_string());
        }
    }
    let first_line = text.lines().next().map(str::trim).unwrap_or_default();
    if !first_line.is_empty() && first_line.len() <= 120 {
        Some(first_line.to_string())
    } else {
        None
    }
}

fn is_sensitive_usage_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower.contains("token")
        || lower.contains("secret")
        || lower.contains("password")
        || lower.contains("credential")
        || lower.contains("api_key")
        || lower.contains("authorization")
}

fn format_agy_bucket_window(bucket: &serde_json::Map<String, Value>) -> Option<String> {
    if let Some(window) = bucket.get("window").and_then(|v| v.as_str()).map(str::trim) {
        if !window.is_empty() {
            return Some(match window {
                "weekly" => "Weekly".to_string(),
                "5h" => "5h".to_string(),
                other => other.to_string(),
            });
        }
    }
    bucket
        .get("name")
        .or_else(|| bucket.get("label"))
        .or_else(|| bucket.get("id"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn summarize_usage_json(val: &Value, known_secrets: &[String]) -> (String, Vec<AgyUsageItem>) {
    let mut items = Vec::new();
    let mut headline_parts = Vec::new();

    // 1. Native `agy usage --json` format: `command.data.groups[].buckets[]` (or `data.groups[]` / `groups[]`).
    let groups_opt = val
        .get("command")
        .and_then(|c| c.get("data"))
        .and_then(|d| d.get("groups"))
        .and_then(|g| g.as_array())
        .or_else(|| {
            val.get("data")
                .and_then(|d| d.get("groups"))
                .and_then(|g| g.as_array())
        })
        .or_else(|| val.get("groups").and_then(|g| g.as_array()));

    if let Some(groups) = groups_opt {
        for group in groups {
            let Some(gobj) = group.as_object() else {
                continue;
            };
            let group_name = gobj
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Antigravity");
            let Some(buckets) = gobj.get("buckets").and_then(|v| v.as_array()) else {
                continue;
            };
            for bucket in buckets {
                let Some(bobj) = bucket.as_object() else {
                    continue;
                };
                let rem_pct = bobj
                    .get("remaining_fraction")
                    .or_else(|| bobj.get("remainingFraction"))
                    .and_then(|v| v.as_f64())
                    .filter(|f| (0.0..=1.0).contains(f))
                    .map(|f| (f * 100.0).clamp(0.0, 100.0))
                    .or_else(|| {
                        bobj.get("remaining_percent")
                            .or_else(|| bobj.get("remainingPercent"))
                            .and_then(|v| v.as_f64())
                            .map(|p| p.clamp(0.0, 100.0))
                    });
                let Some(rem_pct) = rem_pct else {
                    continue;
                };
                let percent_used = Some((100.0 - rem_pct).clamp(0.0, 100.0));
                let reset_at = bobj
                    .get("reset_time")
                    .or_else(|| bobj.get("reset_at"))
                    .or_else(|| bobj.get("resetAt"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| redact_sensitive(s, known_secrets));
                let label = match format_agy_bucket_window(bobj) {
                    Some(win) => format!("{group_name} · {win}"),
                    None => group_name.to_string(),
                };
                items.push(AgyUsageItem {
                    label: redact_sensitive(&label, known_secrets),
                    value: format!("{rem_pct:.0}% remaining"),
                    percent_used,
                    reset_at,
                });
            }
        }
    }

    if items.is_empty() {
        if let Some(obj) = val.as_object() {
            for meta_key in ["plan", "tier", "subscription", "account", "email"] {
                if let Some(s) = obj.get(meta_key).and_then(|v| v.as_str()) {
                    let safe = redact_sensitive(s, known_secrets);
                    headline_parts.push(format!("{meta_key}: {safe}"));
                    items.push(AgyUsageItem {
                        label: meta_key.to_string(),
                        value: safe,
                        percent_used: None,
                        reset_at: None,
                    });
                }
            }

            // Common array fields: quotas / models / buckets / items / limits
            for arr_key in ["quotas", "models", "buckets", "limits", "usage", "items"] {
                if let Some(arr) = obj.get(arr_key).and_then(|v| v.as_array()) {
                    for entry in arr {
                        if let Some(eobj) = entry.as_object() {
                            let label = eobj
                                .get("model")
                                .or_else(|| eobj.get("name"))
                                .or_else(|| eobj.get("label"))
                                .or_else(|| eobj.get("id"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(arr_key);

                            let percent_used = eobj
                                .get("percent_used")
                                .or_else(|| eobj.get("used_percent"))
                                .and_then(|v| v.as_f64())
                                .or_else(|| {
                                    eobj.get("remaining_percent")
                                        .or_else(|| eobj.get("remainingPercent"))
                                        .and_then(|v| v.as_f64())
                                        .map(|rem| (100.0 - rem).clamp(0.0, 100.0))
                                })
                                .or_else(|| {
                                    eobj.get("remaining_fraction")
                                        .or_else(|| eobj.get("remainingFraction"))
                                        .and_then(|v| v.as_f64())
                                        .map(|f| ((1.0 - f) * 100.0).clamp(0.0, 100.0))
                                });

                            let reset_at = eobj
                                .get("reset_at")
                                .or_else(|| eobj.get("resetAt"))
                                .or_else(|| eobj.get("reset_time"))
                                .and_then(|v| v.as_str())
                                .map(|s| redact_sensitive(s, known_secrets));

                            let value = if let Some(used) = eobj.get("used") {
                                if let Some(limit) = eobj.get("limit") {
                                    format!("{used} / {limit}")
                                } else {
                                    used.to_string()
                                }
                            } else if let Some(rem) = eobj
                                .get("remaining_percent")
                                .or_else(|| eobj.get("remainingPercent"))
                                .and_then(|v| v.as_f64())
                            {
                                format!("{rem:.0}% remaining")
                            } else if let Some(pct) = percent_used {
                                format!("{pct:.0}% used")
                            } else if let Some(status) =
                                eobj.get("status").and_then(|v| v.as_str())
                            {
                                redact_sensitive(status, known_secrets)
                            } else {
                                "available".to_string()
                            };

                            items.push(AgyUsageItem {
                                label: redact_sensitive(label, known_secrets),
                                value: redact_sensitive(&value, known_secrets),
                                percent_used,
                                reset_at,
                            });
                        }
                    }
                }
            }

            // If no structured array was matched, include safe top-level primitive fields.
            if items.is_empty() {
                for (k, v) in obj {
                    if is_sensitive_usage_key(k) {
                        continue;
                    }
                    let val_str = match v {
                        Value::String(s) => redact_sensitive(s, known_secrets),
                        Value::Number(n) => n.to_string(),
                        Value::Bool(b) => b.to_string(),
                        _ => continue,
                    };
                    items.push(AgyUsageItem {
                        label: k.clone(),
                        value: val_str,
                        percent_used: None,
                        reset_at: None,
                    });
                }
            }
        }
    }

    let summary = if !headline_parts.is_empty() {
        headline_parts.join(" · ")
    } else if !items.is_empty() {
        items
            .iter()
            .take(3)
            .map(|i| format!("{}: {}", i.label, i.value))
            .collect::<Vec<_>>()
            .join(" · ")
    } else {
        "Usage information retrieved".to_string()
    };

    (redact_sensitive(&summary, known_secrets), items)
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ProbeBatchResponse {
    pub cli: CliKind,
    pub authenticated: bool,
    pub total_duration_ms: u64,
    pub timed_out: bool,
    pub results: Vec<ProbeResult>,
}

/// Concurrently probe HTTP endpoints for Claude / Codex `api_relay` profiles.
/// Per Q7: unauthenticated by default; when `authenticated == true`, sends ONLY the profile's own
/// API key to its own configured endpoint, NEVER sends OAuth credentials, and disables redirects.
pub async fn probe_endpoints(
    cli: CliKind,
    profiles: Vec<StoredProfile>,
    authenticated: bool,
    known_secrets: Vec<String>,
) -> Result<ProbeBatchResponse, AppError> {
    if cli == CliKind::Agy {
        return Err(AppError::invalid(
            "HTTP endpoint probing is only supported for Claude Code and Codex CLI api_relay profiles",
        ));
    }

    let relay_profiles: Vec<StoredProfile> = profiles
        .into_iter()
        .filter(|p| p.cli == cli && p.mode == AuthMode::ApiRelay)
        .collect();

    let batch_start = Instant::now();
    if relay_profiles.is_empty() {
        return Ok(ProbeBatchResponse {
            cli,
            authenticated,
            total_duration_ms: 0,
            timed_out: false,
            results: Vec::new(),
        });
    }

    let client = reqwest::Client::builder()
        .timeout(PER_ENDPOINT_TIMEOUT)
        .connect_timeout(PER_ENDPOINT_CONNECT_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("airoom-cli-switch/1.0")
        .build()
        .map_err(|e| AppError::new("http_client_error", format!("Failed to create HTTP client: {e}")))?;

    let mut join_set: JoinSet<(usize, ProbeResult)> = JoinSet::new();
    let mut placeholders: Vec<Option<ProbeResult>> = vec![None; relay_profiles.len()];

    for (idx, profile) in relay_profiles.iter().enumerate() {
        let url = profile
            .config
            .probe_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                profile
                    .config
                    .base_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_default()
            .to_string();

        let client = client.clone();
        let profile_id = profile.id.clone();
        let profile_name = profile.name.clone();
        let api_key = if authenticated {
            profile.secret.api_key.clone()
        } else {
            None
        };
        let claude_key_kind = profile.config.auth_env_key.unwrap_or_default();
        let secrets = known_secrets.clone();

        join_set.spawn(async move {
            let start = Instant::now();
            if url.is_empty() {
                return (
                    idx,
                    ProbeResult {
                        profile_id,
                        profile_name,
                        url,
                        authenticated,
                        ok: false,
                        status: "invalid_url".to_string(),
                        http_status: None,
                        latency_ms: 0,
                        error: Some("Profile has no base_url or probe_url configured".to_string()),
                    },
                );
            }

            let mut req = client.get(&url);
            if authenticated {
                if let Some(key) = api_key.as_deref().filter(|s| !s.trim().is_empty()) {
                    match cli {
                        CliKind::Claude => match claude_key_kind {
                            ClaudeAuthEnvKey::AnthropicApiKey => {
                                req = req.header("x-api-key", key);
                            }
                            ClaudeAuthEnvKey::AnthropicAuthToken => {
                                req = req.bearer_auth(key);
                            }
                        },
                        CliKind::Codex => {
                            req = req.bearer_auth(key);
                        }
                        CliKind::Agy => {}
                    }
                }
            }

            let outcome = match tokio::time::timeout(PER_ENDPOINT_TIMEOUT, req.send()).await {
                Ok(Ok(resp)) => {
                    let code = resp.status().as_u16();
                    let latency_ms = start.elapsed().as_millis() as u64;
                    let (ok, status, error) = if (200..300).contains(&code) {
                        (true, "ok".to_string(), None)
                    } else if code == 401 || code == 403 {
                        (
                            false,
                            "auth_error".to_string(),
                            Some(format!("HTTP {code} authentication/authorization error")),
                        )
                    } else {
                        (
                            false,
                            "http_error".to_string(),
                            Some(format!("HTTP {code} response")),
                        )
                    };
                    ProbeResult {
                        profile_id,
                        profile_name,
                        url,
                        authenticated,
                        ok,
                        status,
                        http_status: Some(code),
                        latency_ms,
                        error,
                    }
                }
                Ok(Err(err)) => {
                    let latency_ms = start.elapsed().as_millis() as u64;
                    let is_timeout = err.is_timeout();
                    let safe_err = redact_sensitive(&err.to_string(), &secrets);
                    ProbeResult {
                        profile_id,
                        profile_name,
                        url,
                        authenticated,
                        ok: false,
                        status: if is_timeout {
                            "timeout".to_string()
                        } else {
                            "network_error".to_string()
                        },
                        http_status: None,
                        latency_ms,
                        error: Some(safe_err),
                    }
                }
                Err(_) => {
                    let latency_ms = start.elapsed().as_millis() as u64;
                    ProbeResult {
                        profile_id,
                        profile_name,
                        url,
                        authenticated,
                        ok: false,
                        status: "timeout".to_string(),
                        http_status: None,
                        latency_ms,
                        error: Some("Request timed out (per-endpoint limit: 4s)".to_string()),
                    }
                }
            };

            (idx, outcome)
        });
    }

    let mut timed_out = false;
    let collect_future = async {
        while let Some(joined) = join_set.join_next().await {
            if let Ok((idx, res)) = joined {
                placeholders[idx] = Some(res);
            }
        }
    };

    if tokio::time::timeout(TOTAL_PROBE_TIMEOUT, collect_future)
        .await
        .is_err()
    {
        timed_out = true;
        join_set.abort_all();
    }

    let elapsed_ms = batch_start.elapsed().as_millis() as u64;
    let results: Vec<ProbeResult> = placeholders
        .into_iter()
        .enumerate()
        .map(|(idx, opt)| {
            opt.unwrap_or_else(|| {
                let p = &relay_profiles[idx];
                let url = p
                    .config
                    .probe_url
                    .clone()
                    .or_else(|| p.config.base_url.clone())
                    .unwrap_or_default();
                ProbeResult {
                    profile_id: p.id.clone(),
                    profile_name: p.name.clone(),
                    url,
                    authenticated,
                    ok: false,
                    status: "timeout".to_string(),
                    http_status: None,
                    latency_ms: elapsed_ms,
                    error: Some("Overall probe timeout (12s) exceeded".to_string()),
                }
            })
        })
        .collect();

    Ok(ProbeBatchResponse {
        cli,
        authenticated,
        total_duration_ms: elapsed_ms,
        timed_out,
        results,
    })
}
