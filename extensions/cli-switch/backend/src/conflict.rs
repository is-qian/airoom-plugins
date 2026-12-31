use crate::model::{CliKind, ConflictItem, RuntimeContext};
use serde_json::Value;
use std::fs;
use std::path::Path;

const CLAUDE_CONFLICT_ENV_KEYS: &[&str] = &[
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_SMALL_FAST_MODEL",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CONFIG_DIR",
];

fn claude_local_settings_has_conflict(path: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(path) else {
        // Conservatively warn if the file exists but cannot be inspected.
        return true;
    };
    if raw.trim().is_empty() {
        return false;
    }
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        // Conservatively warn if malformed JSON exists.
        return true;
    };
    let Some(obj) = val.as_object() else {
        return true;
    };

    if obj
        .get("model")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty())
    {
        return true;
    }

    if let Some(env_obj) = obj.get("env").and_then(|v| v.as_object()) {
        for (k, v) in env_obj {
            let is_conflict_key =
                CLAUDE_CONFLICT_ENV_KEYS.contains(&k.as_str()) || k.starts_with("ANTHROPIC_");
            if is_conflict_key
                && v.as_str()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(!v.is_null())
            {
                return true;
            }
        }
    }

    false
}

fn codex_env_file_has_conflict(path: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(path) else {
        // Conservatively warn if the file exists but cannot be inspected.
        return true;
    };
    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let body = if let Some(rest) = line.strip_prefix("export") {
            if rest.chars().next().is_some_and(char::is_whitespace) {
                rest.trim_start()
            } else {
                line
            }
        } else {
            line
        };
        let Some((name, _val)) = body.split_once('=') else {
            continue;
        };
        let key = name.trim();
        if key.starts_with("OPENAI_") || key == "CODEX_HOME" {
            return true;
        }
    }
    false
}

fn env_present(ctx: &RuntimeContext, name: &str) -> bool {
    ctx.env_vars
        .get(name)
        .is_some_and(|v| !v.trim().is_empty())
}

pub fn detect_conflicts(ctx: &RuntimeContext) -> Vec<ConflictItem> {
    let mut items = Vec::new();
    detect_claude_conflicts(ctx, &mut items);
    detect_codex_conflicts(ctx, &mut items);
    detect_agy_conflicts(ctx, &mut items);
    items
}

fn detect_claude_conflicts(ctx: &RuntimeContext, out: &mut Vec<ConflictItem>) {
    let high_envs: &[(&str, &str, &str, &str, &str, &str)] = &[
        (
            "ANTHROPIC_BASE_URL",
            "env_override_base_url",
            "Environment variable ANTHROPIC_BASE_URL overrides settings.json endpoint.",
            "环境变量 ANTHROPIC_BASE_URL 会覆盖 settings.json 中的中转站地址。",
            "Unset ANTHROPIC_BASE_URL in your shell profile before launching Claude Code.",
            "请在终端或 Shell 配置中取消 ANTHROPIC_BASE_URL 后再启动 Claude Code。",
        ),
        (
            "ANTHROPIC_API_KEY",
            "env_override_api_key",
            "Environment variable ANTHROPIC_API_KEY overrides switched Claude credentials.",
            "环境变量 ANTHROPIC_API_KEY 会覆盖切换后的 Claude 凭据。",
            "Unset ANTHROPIC_API_KEY so Claude Code uses the active profile.",
            "请取消环境变量 ANTHROPIC_API_KEY，使切换后的档案生效。",
        ),
        (
            "ANTHROPIC_AUTH_TOKEN",
            "env_override_auth_token",
            "Environment variable ANTHROPIC_AUTH_TOKEN overrides switched Claude auth token.",
            "环境变量 ANTHROPIC_AUTH_TOKEN 会覆盖切换后的 Claude 认证令牌。",
            "Unset ANTHROPIC_AUTH_TOKEN so Claude Code uses the active profile.",
            "请取消环境变量 ANTHROPIC_AUTH_TOKEN，使切换后的档案生效。",
        ),
        (
            "CLAUDE_CODE_USE_BEDROCK",
            "env_cloud_backend",
            "CLAUDE_CODE_USE_BEDROCK routes Claude Code to AWS Bedrock instead of settings.json profiles.",
            "环境变量 CLAUDE_CODE_USE_BEDROCK 会将 Claude Code 路由至 AWS Bedrock，导致当前切换档案不生效。",
            "Unset CLAUDE_CODE_USE_BEDROCK when using standard Anthropic or relay profiles.",
            "使用官方账号或中转站档案时请取消 CLAUDE_CODE_USE_BEDROCK。",
        ),
        (
            "CLAUDE_CODE_USE_VERTEX",
            "env_cloud_backend",
            "CLAUDE_CODE_USE_VERTEX routes Claude Code to Google Vertex AI instead of settings.json profiles.",
            "环境变量 CLAUDE_CODE_USE_VERTEX 会将 Claude Code 路由至 Vertex AI，导致当前切换档案不生效。",
            "Unset CLAUDE_CODE_USE_VERTEX when using standard Anthropic or relay profiles.",
            "使用官方账号或中转站档案时请取消 CLAUDE_CODE_USE_VERTEX。",
        ),
        (
            "CLAUDE_CODE_USE_FOUNDRY",
            "env_cloud_backend",
            "CLAUDE_CODE_USE_FOUNDRY routes Claude Code to Azure AI Foundry instead of settings.json profiles.",
            "环境变量 CLAUDE_CODE_USE_FOUNDRY 会将 Claude Code 路由至 Azure Foundry，导致当前切换档案不生效。",
            "Unset CLAUDE_CODE_USE_FOUNDRY when using standard Anthropic or relay profiles.",
            "使用官方账号或中转站档案时请取消 CLAUDE_CODE_USE_FOUNDRY。",
        ),
        (
            "CLAUDE_CONFIG_DIR",
            "env_config_dir_override",
            "CLAUDE_CONFIG_DIR redirects Claude Code away from standard ~/.claude (CLI Switch only writes to ~/.claude).",
            "环境变量 CLAUDE_CONFIG_DIR 覆盖了默认配置目录，插件默认仅管理标准 ~/.claude 不会写入该路径。",
            "Unset CLAUDE_CONFIG_DIR to use standard ~/.claude profiles.",
            "如需生效，请取消 CLAUDE_CONFIG_DIR 或自行同步对应目录。",
        ),
    ];

    for (var, code, sum_en, sum_zh, sug_en, sug_zh) in high_envs {
        if env_present(ctx, var) {
            out.push(ConflictItem {
                id: format!("claude:env:{var}"),
                cli: CliKind::Claude,
                kind: "env".to_string(),
                source: (*var).to_string(),
                severity: "high".to_string(),
                detail_code: (*code).to_string(),
                summary_en: (*sum_en).to_string(),
                summary_zh: (*sum_zh).to_string(),
                suggestion_en: (*sug_en).to_string(),
                suggestion_zh: (*sug_zh).to_string(),
            });
        }
    }

    for var in [
        "ANTHROPIC_MODEL",
        "ANTHROPIC_DEFAULT_HAIKU_MODEL",
        "ANTHROPIC_DEFAULT_SONNET_MODEL",
        "ANTHROPIC_DEFAULT_OPUS_MODEL",
        "ANTHROPIC_SMALL_FAST_MODEL",
    ] {
        if env_present(ctx, var) {
            out.push(ConflictItem {
                id: format!("claude:env:{var}"),
                cli: CliKind::Claude,
                kind: "env".to_string(),
                source: var.to_string(),
                severity: "medium".to_string(),
                detail_code: "env_override_model".to_string(),
                summary_en: format!(
                    "Environment variable {var} overrides the profile's model selection."
                ),
                summary_zh: format!("环境变量 {var} 会覆盖档案中设置的默认模型。"),
                suggestion_en: format!("Unset {var} to let profile model settings take effect."),
                suggestion_zh: format!("取消环境变量 {var} 以使用档案中的模型配置。"),
            });
        }
    }

    let user_local = ctx.claude_dir().join("settings.local.json");
    if user_local.exists() && claude_local_settings_has_conflict(&user_local) {
        out.push(file_conflict(
            CliKind::Claude,
            "claude:file:user_settings_local",
            &user_local,
            "local_settings_override",
            "User-level ~/.claude/settings.local.json contains env or model entries that override settings.json.",
            "~/.claude/settings.local.json 中包含覆盖 env 或 model 的配置项，可能导致切换未完全生效。",
            "Review or remove conflicting env/model entries in ~/.claude/settings.local.json.",
            "请检查或移除 ~/.claude/settings.local.json 中覆盖供应商或模型的配置项。",
        ));
    }

    if let Some(ws) = &ctx.workspace_dir {
        let ws_local = ws.join(".claude/settings.local.json");
        if ws_local.exists() && ws_local != user_local && claude_local_settings_has_conflict(&ws_local) {
            out.push(file_conflict(
                CliKind::Claude,
                "claude:file:workspace_settings_local",
                &ws_local,
                "workspace_settings_local_override",
                "Project .claude/settings.local.json contains env or model entries that override user-level Claude settings.",
                "当前工作区 .claude/settings.local.json 中包含覆盖 env 或 model 的配置项，会覆盖用户级 Claude 配置。",
                "Check .claude/settings.local.json in the workspace for conflicting env or model keys.",
                "请检查项目内 .claude/settings.local.json 是否覆盖了供应商或模型配置。",
            ));
        }
    }
}

fn detect_codex_conflicts(ctx: &RuntimeContext, out: &mut Vec<ConflictItem>) {
    let high_envs: &[(&str, &str, &str, &str, &str, &str)] = &[
        (
            "OPENAI_API_KEY",
            "env_override_api_key",
            "Environment variable OPENAI_API_KEY can override switched Codex auth.json credentials.",
            "环境变量 OPENAI_API_KEY 可能覆盖切换后的 Codex auth.json 凭据。",
            "Unset OPENAI_API_KEY in your shell so Codex uses the active profile.",
            "请取消环境变量 OPENAI_API_KEY，确保 Codex 使用当前档案凭据。",
        ),
        (
            "OPENAI_BASE_URL",
            "env_override_base_url",
            "Environment variable OPENAI_BASE_URL overrides provider endpoint routing.",
            "环境变量 OPENAI_BASE_URL 会覆盖 Codex 的接口地址配置。",
            "Unset OPENAI_BASE_URL so Codex uses the active config.toml provider.",
            "请取消环境变量 OPENAI_BASE_URL，使 config.toml 中的供应商配置生效。",
        ),
        (
            "CODEX_HOME",
            "env_config_dir_override",
            "CODEX_HOME points Codex to a non-standard directory; CLI Switch manages standard ~/.codex and does not write to CODEX_HOME.",
            "检测到环境变量 CODEX_HOME 覆盖了配置目录；V1 默认仅管理标准 ~/.codex，不会自动写入 CODEX_HOME。",
            "Unset CODEX_HOME to apply switched profiles from ~/.codex.",
            "如需使用插件管理的档案，请取消 CODEX_HOME 环境变量。",
        ),
    ];

    for (var, code, sum_en, sum_zh, sug_en, sug_zh) in high_envs {
        if env_present(ctx, var) {
            out.push(ConflictItem {
                id: format!("codex:env:{var}"),
                cli: CliKind::Codex,
                kind: "env".to_string(),
                source: (*var).to_string(),
                severity: "high".to_string(),
                detail_code: (*code).to_string(),
                summary_en: (*sum_en).to_string(),
                summary_zh: (*sum_zh).to_string(),
                suggestion_en: (*sug_en).to_string(),
                suggestion_zh: (*sug_zh).to_string(),
            });
        }
    }

    for var in ["OPENAI_ORG_ID", "OPENAI_PROJECT_ID"] {
        if env_present(ctx, var) {
            out.push(ConflictItem {
                id: format!("codex:env:{var}"),
                cli: CliKind::Codex,
                kind: "env".to_string(),
                source: var.to_string(),
                severity: "medium".to_string(),
                detail_code: "env_override_org".to_string(),
                summary_en: format!(
                    "Environment variable {var} is set and may affect OpenAI API requests."
                ),
                summary_zh: format!("环境变量 {var} 已设置，可能影响 Codex API 请求的组织/项目上下文。"),
                suggestion_en: format!("Verify or unset {var} when switching Codex accounts."),
                suggestion_zh: format!("切换 Codex 账号时请确认或取消 {var}。"),
            });
        }
    }

    let codex_env_file = ctx.codex_dir().join("env");
    if codex_env_file.exists() && codex_env_file_has_conflict(&codex_env_file) {
        out.push(file_conflict(
            CliKind::Codex,
            "codex:file:env",
            &codex_env_file,
            "codex_env_file_override",
            "~/.codex/env defines active OPENAI_* or CODEX_HOME variables that may override switched config.",
            "~/.codex/env 中存在生效的 OPENAI_* 或 CODEX_HOME 变量定义，可能覆盖切换后的配置。",
            "Inspect ~/.codex/env and remove or comment out conflicting OPENAI_API_KEY / OPENAI_BASE_URL / CODEX_HOME entries.",
            "请检查 ~/.codex/env 并移除或注释会覆盖配置的 OPENAI_* / CODEX_HOME 变量。",
        ));
    }
}

fn detect_agy_conflicts(ctx: &RuntimeContext, out: &mut Vec<ConflictItem>) {
    if env_present(ctx, "ANTIGRAVITY_CONFIG_DIR") {
        out.push(ConflictItem {
            id: "agy:env:ANTIGRAVITY_CONFIG_DIR".to_string(),
            cli: CliKind::Agy,
            kind: "env".to_string(),
            source: "ANTIGRAVITY_CONFIG_DIR".to_string(),
            severity: "high".to_string(),
            detail_code: "env_config_dir_override".to_string(),
            summary_en: "ANTIGRAVITY_CONFIG_DIR overrides the standard ~/.gemini/antigravity-cli directory managed by CLI Switch.".to_string(),
            summary_zh: "环境变量 ANTIGRAVITY_CONFIG_DIR 覆盖了插件管理的标准 ~/.gemini/antigravity-cli 目录。".to_string(),
            suggestion_en: "Unset ANTIGRAVITY_CONFIG_DIR to use switched agy profiles.".to_string(),
            suggestion_zh: "请取消 ANTIGRAVITY_CONFIG_DIR 以使切换后的 agy 档案生效。".to_string(),
        });
    }

    for var in ["GEMINI_API_KEY", "GOOGLE_API_KEY"] {
        if env_present(ctx, var) {
            out.push(ConflictItem {
                id: format!("agy:env:{var}"),
                cli: CliKind::Agy,
                kind: "env".to_string(),
                source: var.to_string(),
                severity: "medium".to_string(),
                detail_code: "env_override_api_key".to_string(),
                summary_en: format!(
                    "Environment variable {var} is set and may interfere with agy OAuth account authentication."
                ),
                summary_zh: format!("环境变量 {var} 已设置，可能干扰 agy 的官方 OAuth 账号认证。"),
                suggestion_en: format!("Unset {var} if agy picks up API key auth instead of the switched OAuth account."),
                suggestion_zh: format!("如遇账号认证异常，请取消环境变量 {var}。"),
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn file_conflict(
    cli: CliKind,
    id: &str,
    path: &Path,
    detail_code: &str,
    summary_en: &str,
    summary_zh: &str,
    suggestion_en: &str,
    suggestion_zh: &str,
) -> ConflictItem {
    ConflictItem {
        id: id.to_string(),
        cli,
        kind: "file".to_string(),
        source: path.display().to_string(),
        severity: "high".to_string(),
        detail_code: detail_code.to_string(),
        summary_en: summary_en.to_string(),
        summary_zh: summary_zh.to_string(),
        suggestion_en: suggestion_en.to_string(),
        suggestion_zh: suggestion_zh.to_string(),
    }
}
