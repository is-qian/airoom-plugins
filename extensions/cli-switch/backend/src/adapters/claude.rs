use crate::adapters::{validate_http_url, LiveOAuthState};
use crate::backup::ManagedFileSpec;
use crate::model::{
    AppError, AuthMode, ClaudeAuthEnvKey, CliKind, LiveCliSummary, ProfileConfig, RuntimeContext,
    StoredProfile, StoredSecret,
};
use crate::security::{
    extract_oauth_identity, fingerprint, format_json_parse_error, resolve_stored_oauth_identity,
};
use crate::transaction::FileOperation;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const MANAGED_ENV_KEYS: &[&str] = &[
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_SMALL_FAST_MODEL",
];

pub fn managed_files(ctx: &RuntimeContext) -> Vec<ManagedFileSpec> {
    let dir = ctx.claude_dir();
    vec![
        ManagedFileSpec {
            relative_name: "settings.json",
            path: dir.join("settings.json"),
        },
        ManagedFileSpec {
            relative_name: ".credentials.json",
            path: dir.join(".credentials.json"),
        },
    ]
}

fn read_json_object(path: &Path) -> Result<Option<Map<String, Value>>, AppError> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path).map_err(|e| {
        AppError::new("io_error", format!("Failed to read {}: {e}", path.display()))
    })?;
    if raw.trim().is_empty() {
        return Err(AppError::corrupted(path, "file is empty"));
    }
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| AppError::corrupted(path, format_json_parse_error(&e)))?;
    match val {
        Value::Object(map) => Ok(Some(map)),
        _ => Err(AppError::corrupted(path, "root JSON value must be an object")),
    }
}

pub fn validate_live(ctx: &RuntimeContext) -> Result<(), AppError> {
    let dir = ctx.claude_dir();
    let settings_path = dir.join("settings.json");
    if let Some(root) = read_json_object(&settings_path)? {
        if let Some(env_val) = root.get("env") {
            if !env_val.is_object() {
                return Err(AppError::corrupted(
                    &settings_path,
                    "'env' field must be a JSON object",
                ));
            }
        }
    }
    let creds_path = dir.join(".credentials.json");
    let _ = read_json_object(&creds_path)?;
    Ok(())
}

fn has_non_empty_oauth_token(map: &Map<String, Value>) -> bool {
    [
        "accessToken",
        "refreshToken",
        "access_token",
        "refresh_token",
        "idToken",
        "id_token",
        "oauthToken",
        "oauth_token",
    ]
    .iter()
    .any(|k| {
        map.get(*k)
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.trim().is_empty())
    })
}

fn has_effective_claude_oauth(obj: &Map<String, Value>) -> bool {
    if obj.is_empty() {
        return false;
    }
    if let Some(inner_val) = obj.get("claudeAiOauth") {
        if has_non_empty_oauth_token(obj) {
            return true;
        }
        return match inner_val {
            Value::Object(inner) => has_non_empty_oauth_token(inner),
            Value::Null => false,
            _ => true,
        };
    }
    true
}

pub fn read_live_oauth(ctx: &RuntimeContext) -> Result<Option<LiveOAuthState>, AppError> {
    let creds_path = ctx.claude_dir().join(".credentials.json");
    if !creds_path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&creds_path).map_err(|e| {
        AppError::new(
            "io_error",
            format!("Failed to read {}: {e}", creds_path.display()),
        )
    })?;
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| AppError::corrupted(&creds_path, format_json_parse_error(&e)))?;
    let Some(obj) = val.as_object() else {
        return Err(AppError::corrupted(
            &creds_path,
            "root JSON value must be an object",
        ));
    };
    if !has_effective_claude_oauth(obj) {
        return Ok(None);
    }
    let (account_id, account_label) = extract_oauth_identity(&raw);
    let fp = fingerprint(&raw);
    Ok(Some(LiveOAuthState {
        raw,
        account_id,
        account_label,
        fingerprint: fp,
    }))
}

pub fn validate_relay_profile(
    config: &ProfileConfig,
    secret: &StoredSecret,
) -> Result<(), AppError> {
    let base_url = config
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::invalid("Claude api_relay profile requires base_url"))?;
    validate_http_url(base_url, "base_url")?;
    if let Some(probe) = config.probe_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        validate_http_url(probe, "probe_url")?;
    }
    if secret
        .api_key
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true)
    {
        return Err(AppError::invalid(
            "Claude api_relay profile requires api_key",
        ));
    }
    for key in config.extra_env.keys() {
        if key.trim().is_empty() {
            return Err(AppError::invalid("extra_env contains an empty key"));
        }
    }
    Ok(())
}

pub fn inspect_live(
    ctx: &RuntimeContext,
    active_profile: Option<&StoredProfile>,
) -> LiveCliSummary {
    let dir = ctx.claude_dir();
    let settings_path = dir.join("settings.json");
    let mut summary = LiveCliSummary {
        cli: CliKind::Claude,
        detected_mode: None,
        config_dir: dir.display().to_string(),
        config_valid: true,
        config_error: None,
        base_url: None,
        provider_id: None,
        model: None,
        effort: None,
        account_label: None,
        credential_fingerprint: None,
        has_credentials: false,
        unmanaged_credentials: false,
    };

    let settings = match read_json_object(&settings_path) {
        Ok(obj) => obj,
        Err(err) => {
            summary.config_valid = false;
            summary.config_error = Some(err.message);
            return summary;
        }
    };

    let oauth = match read_live_oauth(ctx) {
        Ok(o) => o,
        Err(err) => {
            summary.config_valid = false;
            summary.config_error = Some(err.message);
            return summary;
        }
    };

    let mut has_relay_env = false;
    if let Some(root) = &settings {
        if let Some(m) = root.get("model").and_then(|v| v.as_str()) {
            summary.model = Some(m.to_string());
        }
        if let Some(env) = root.get("env").and_then(|v| v.as_object()) {
            if let Some(url) = env.get("ANTHROPIC_BASE_URL").and_then(|v| v.as_str()) {
                if !url.trim().is_empty() {
                    summary.base_url = Some(url.to_string());
                    has_relay_env = true;
                }
            }
            if env
                .get("ANTHROPIC_AUTH_TOKEN")
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty())
                || env
                    .get("ANTHROPIC_API_KEY")
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.trim().is_empty())
            {
                summary.has_credentials = true;
                has_relay_env = true;
            }
            if summary.model.is_none() {
                if let Some(m) = env.get("ANTHROPIC_MODEL").and_then(|v| v.as_str()) {
                    summary.model = Some(m.to_string());
                }
            }
        }
    }

    if let Some(o) = oauth {
        summary.has_credentials = true;
        summary.account_label = o.account_label.clone();
        summary.credential_fingerprint = Some(o.fingerprint.clone());
        if !has_relay_env {
            summary.detected_mode = Some(AuthMode::OauthSnapshot);
        }
        summary.unmanaged_credentials = match active_profile {
            None => true,
            Some(p) if p.mode != AuthMode::OauthSnapshot => true,
            Some(p) => {
                let (stored_account_id, _) = resolve_stored_oauth_identity(p);
                match (&stored_account_id, &o.account_id) {
                    (Some(a), Some(b)) => a != b,
                    _ => p.config.credential_fingerprint.as_deref() != Some(o.fingerprint.as_str()),
                }
            }
        };
    }

    if has_relay_env {
        summary.detected_mode = Some(AuthMode::ApiRelay);
    }

    summary
}

pub fn capture_live(
    ctx: &RuntimeContext,
    requested_mode: Option<AuthMode>,
) -> Result<(AuthMode, ProfileConfig, StoredSecret), AppError> {
    validate_live(ctx)?;
    let dir = ctx.claude_dir();
    let settings = read_json_object(&dir.join("settings.json"))?;
    let oauth = read_live_oauth(ctx)?;

    let env_map = settings
        .as_ref()
        .and_then(|r| r.get("env"))
        .and_then(|v| v.as_object());

    let has_relay = env_map.is_some_and(|env| {
        env.get("ANTHROPIC_BASE_URL")
            .and_then(|v| v.as_str())
            .is_some_and(|s| !s.trim().is_empty())
            || env
                .get("ANTHROPIC_AUTH_TOKEN")
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty())
            || env
                .get("ANTHROPIC_API_KEY")
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.trim().is_empty())
    });

    let mode = match requested_mode {
        Some(m) => m,
        None => {
            if has_relay {
                AuthMode::ApiRelay
            } else if oauth.is_some() {
                AuthMode::OauthSnapshot
            } else {
                return Err(AppError::not_found(
                    "No live Claude Code relay configuration or OAuth credentials found to capture",
                ));
            }
        }
    };

    let top_model = settings
        .as_ref()
        .and_then(|r| r.get("model"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    match mode {
        AuthMode::ApiRelay => {
            let env = env_map.ok_or_else(|| {
                AppError::not_found("No Claude Code env configuration found in settings.json")
            })?;
            let base_url = env
                .get("ANTHROPIC_BASE_URL")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let (auth_env_key, api_key) = if let Some(tok) = env
                .get("ANTHROPIC_AUTH_TOKEN")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                (ClaudeAuthEnvKey::AnthropicAuthToken, tok.to_string())
            } else if let Some(key) = env
                .get("ANTHROPIC_API_KEY")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                (ClaudeAuthEnvKey::AnthropicApiKey, key.to_string())
            } else {
                return Err(AppError::not_found(
                    "No ANTHROPIC_AUTH_TOKEN or ANTHROPIC_API_KEY found in Claude settings.json",
                ));
            };

            let model = top_model.or_else(|| {
                env.get("ANTHROPIC_MODEL")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            });

            let mut extra_env = BTreeMap::new();
            for (k, v) in env {
                if k.starts_with("ANTHROPIC_") && !MANAGED_ENV_KEYS.contains(&k.as_str()) {
                    if let Some(s) = v.as_str() {
                        extra_env.insert(k.clone(), s.to_string());
                    }
                }
            }

            let config = ProfileConfig {
                base_url: base_url.or_else(|| Some("https://api.anthropic.com".to_string())),
                auth_env_key: Some(auth_env_key),
                model,
                haiku_model: env
                    .get("ANTHROPIC_DEFAULT_HAIKU_MODEL")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                sonnet_model: env
                    .get("ANTHROPIC_DEFAULT_SONNET_MODEL")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                opus_model: env
                    .get("ANTHROPIC_DEFAULT_OPUS_MODEL")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                small_fast_model: env
                    .get("ANTHROPIC_SMALL_FAST_MODEL")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                extra_env,
                ..ProfileConfig::default()
            };
            let secret = StoredSecret {
                api_key: Some(api_key),
                oauth_raw: None,
            };
            validate_relay_profile(&config, &secret)?;
            Ok((AuthMode::ApiRelay, config, secret))
        }
        AuthMode::OauthSnapshot => {
            let live = oauth.ok_or_else(|| {
                AppError::not_found(
                    "No Claude Code OAuth credentials found in ~/.claude/.credentials.json",
                )
            })?;
            let config = ProfileConfig {
                model: top_model,
                account_id: live.account_id,
                account_label: live.account_label,
                credential_fingerprint: Some(live.fingerprint),
                ..ProfileConfig::default()
            };
            let secret = StoredSecret {
                api_key: None,
                oauth_raw: Some(live.raw),
            };
            Ok((AuthMode::OauthSnapshot, config, secret))
        }
    }
}

pub fn plan_apply(
    ctx: &RuntimeContext,
    profile: &StoredProfile,
) -> Result<Vec<FileOperation>, AppError> {
    validate_live(ctx)?;
    let dir = ctx.claude_dir();
    let settings_path = dir.join("settings.json");
    let creds_path = dir.join(".credentials.json");

    let mut root = read_json_object(&settings_path)?.unwrap_or_default();

    // Ensure `env` is an object while preserving all unrelated fields.
    if !root.contains_key("env") {
        root.insert("env".to_string(), Value::Object(Map::new()));
    }
    let env_obj = root
        .get_mut("env")
        .and_then(|v| v.as_object_mut())
        .ok_or_else(|| AppError::corrupted(&settings_path, "'env' field must be a JSON object"))?;

    let mut ops = Vec::new();

    match profile.mode {
        AuthMode::ApiRelay => {
            validate_relay_profile(&profile.config, &profile.secret)?;

            // Clear stale managed keys before applying target profile's values.
            for key in MANAGED_ENV_KEYS {
                env_obj.remove(*key);
            }

            if let Some(url) = profile.config.base_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                env_obj.insert("ANTHROPIC_BASE_URL".to_string(), Value::String(url.to_string()));
            }
            let key_choice = profile.config.auth_env_key.unwrap_or_default();
            let api_key = profile
                .secret
                .api_key
                .as_deref()
                .ok_or_else(|| AppError::invalid("Missing api_key in Claude relay profile"))?;
            env_obj.insert(
                key_choice.env_name().to_string(),
                Value::String(api_key.to_string()),
            );
            env_obj.remove(key_choice.other_env_name());

            set_opt_env(
                env_obj,
                "ANTHROPIC_DEFAULT_HAIKU_MODEL",
                profile.config.haiku_model.as_deref(),
            );
            set_opt_env(
                env_obj,
                "ANTHROPIC_DEFAULT_SONNET_MODEL",
                profile.config.sonnet_model.as_deref(),
            );
            set_opt_env(
                env_obj,
                "ANTHROPIC_DEFAULT_OPUS_MODEL",
                profile.config.opus_model.as_deref(),
            );
            set_opt_env(
                env_obj,
                "ANTHROPIC_SMALL_FAST_MODEL",
                profile.config.small_fast_model.as_deref(),
            );
            for (k, v) in &profile.config.extra_env {
                if !MANAGED_ENV_KEYS.contains(&k.as_str()) {
                    env_obj.insert(k.clone(), Value::String(v.clone()));
                }
            }

            if let Some(model) = profile.config.model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                root.insert("model".to_string(), Value::String(model.to_string()));
            }

            let mut bytes = serde_json::to_vec_pretty(&Value::Object(root)).map_err(|e| {
                AppError::new("io_error", format!("Failed to serialize Claude settings: {e}"))
            })?;
            bytes.push(b'\n');

            ops.push(FileOperation::Write {
                path: settings_path,
                bytes,
            });
            // Q2: Clear official OAuth credentials so they can never leak to third-party relay.
            ops.push(FileOperation::Remove { path: creds_path });
        }
        AuthMode::OauthSnapshot => {
            let oauth_raw = profile
                .secret
                .oauth_raw
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    AppError::invalid("Missing OAuth credentials in Claude OAuth profile")
                })?;

            // Q2: Remove mutually exclusive third-party relay env keys.
            for key in MANAGED_ENV_KEYS {
                env_obj.remove(*key);
            }

            if let Some(model) = profile.config.model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                root.insert("model".to_string(), Value::String(model.to_string()));
            }

            let mut settings_bytes =
                serde_json::to_vec_pretty(&Value::Object(root)).map_err(|e| {
                    AppError::new(
                        "io_error",
                        format!("Failed to serialize Claude settings: {e}"),
                    )
                })?;
            settings_bytes.push(b'\n');

            ops.push(FileOperation::Write {
                path: settings_path,
                bytes: settings_bytes,
            });
            ops.push(FileOperation::Write {
                path: creds_path,
                bytes: oauth_raw.as_bytes().to_vec(),
            });
        }
    }

    Ok(ops)
}

fn set_opt_env(env: &mut Map<String, Value>, key: &str, value: Option<&str>) {
    if let Some(v) = value.map(str::trim).filter(|s| !s.is_empty()) {
        env.insert(key.to_string(), Value::String(v.to_string()));
    } else {
        env.remove(key);
    }
}
