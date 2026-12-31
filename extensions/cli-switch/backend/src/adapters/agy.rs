use crate::adapters::LiveOAuthState;
use crate::backup::ManagedFileSpec;
use crate::model::{
    AppError, AuthMode, CliKind, LiveCliSummary, ProfileConfig, RuntimeContext, StoredProfile,
    StoredSecret,
};
use crate::security::{
    extract_oauth_identity, fingerprint, format_json_parse_error, resolve_stored_oauth_identity,
};
use crate::transaction::FileOperation;
use serde_json::{Map, Value};
use std::fs;
use std::path::Path;

pub fn managed_files(ctx: &RuntimeContext) -> Vec<ManagedFileSpec> {
    let dir = ctx.agy_dir();
    vec![
        ManagedFileSpec {
            relative_name: "antigravity-oauth-token",
            path: dir.join("antigravity-oauth-token"),
        },
        ManagedFileSpec {
            relative_name: "settings.json",
            path: dir.join("settings.json"),
        },
    ]
}

fn read_settings_json(path: &Path) -> Result<Option<Map<String, Value>>, AppError> {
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
    let dir = ctx.agy_dir();
    let settings_path = dir.join("settings.json");
    let _ = read_settings_json(&settings_path)?;

    let token_path = dir.join("antigravity-oauth-token");
    if token_path.exists() {
        let raw = fs::read_to_string(&token_path).map_err(|e| {
            AppError::new(
                "io_error",
                format!("Failed to read {}: {e}", token_path.display()),
            )
        })?;
        let trimmed = raw.trim();
        if trimmed.starts_with('{') {
            let val: Value = serde_json::from_str(trimmed)
                .map_err(|e| AppError::corrupted(&token_path, format_json_parse_error(&e)))?;
            if !val.is_object() {
                return Err(AppError::corrupted(
                    &token_path,
                    "OAuth token JSON must be an object",
                ));
            }
        }
    }
    Ok(())
}

pub fn read_live_oauth(ctx: &RuntimeContext) -> Result<Option<LiveOAuthState>, AppError> {
    let token_path = ctx.agy_dir().join("antigravity-oauth-token");
    if !token_path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&token_path).map_err(|e| {
        AppError::new(
            "io_error",
            format!("Failed to read {}: {e}", token_path.display()),
        )
    })?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.starts_with('{') {
        let val: Value = serde_json::from_str(trimmed)
            .map_err(|e| AppError::corrupted(&token_path, format_json_parse_error(&e)))?;
        if !val.is_object() {
            return Err(AppError::corrupted(
                &token_path,
                "OAuth token JSON must be an object",
            ));
        }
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

pub fn inspect_live(
    ctx: &RuntimeContext,
    active_profile: Option<&StoredProfile>,
) -> LiveCliSummary {
    let dir = ctx.agy_dir();
    let settings_path = dir.join("settings.json");

    let mut summary = LiveCliSummary {
        cli: CliKind::Agy,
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

    let settings = match read_settings_json(&settings_path) {
        Ok(s) => s,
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

    if let Some(root) = &settings {
        if let Some(m) = root.get("model").and_then(|v| v.as_str()) {
            summary.model = Some(m.to_string());
        }
        if let Some(e) = root.get("effort").and_then(|v| v.as_str()) {
            summary.effort = Some(e.to_string());
        }
    }

    if let Some(o) = oauth {
        summary.detected_mode = Some(AuthMode::OauthSnapshot);
        summary.has_credentials = true;
        summary.account_label = o.account_label;
        summary.credential_fingerprint = Some(o.fingerprint.clone());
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

    summary
}

pub fn capture_live(
    ctx: &RuntimeContext,
    requested_mode: Option<AuthMode>,
) -> Result<(AuthMode, ProfileConfig, StoredSecret), AppError> {
    if requested_mode == Some(AuthMode::ApiRelay) {
        return Err(AppError::invalid(
            "agy only supports oauth_snapshot profiles (third-party API key mode is not supported)",
        ));
    }
    validate_live(ctx)?;
    let live = read_live_oauth(ctx)?.ok_or_else(|| {
        AppError::not_found(
            "No agy OAuth token found in ~/.gemini/antigravity-cli/antigravity-oauth-token",
        )
    })?;
    let settings = read_settings_json(&ctx.agy_dir().join("settings.json"))?;

    let model = settings
        .as_ref()
        .and_then(|r| r.get("model"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let effort = settings
        .as_ref()
        .and_then(|r| r.get("effort"))
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let config = ProfileConfig {
        model,
        effort,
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

pub fn plan_apply(
    ctx: &RuntimeContext,
    profile: &StoredProfile,
) -> Result<Vec<FileOperation>, AppError> {
    if profile.mode != AuthMode::OauthSnapshot {
        return Err(AppError::invalid(
            "agy only supports oauth_snapshot profiles",
        ));
    }
    validate_live(ctx)?;
    let oauth_raw = profile
        .secret
        .oauth_raw
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AppError::invalid("Missing OAuth token in agy profile"))?;

    let dir = ctx.agy_dir();
    let token_path = dir.join("antigravity-oauth-token");
    let settings_path = dir.join("settings.json");

    let mut ops = vec![FileOperation::Write {
        path: token_path,
        bytes: oauth_raw.as_bytes().to_vec(),
    }];

    let has_model = profile
        .config
        .model
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let has_effort = profile
        .config
        .effort
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());

    if has_model || has_effort || settings_path.exists() {
        let mut root = read_settings_json(&settings_path)?.unwrap_or_default();
        if let Some(m) = profile
            .config
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            root.insert("model".to_string(), Value::String(m.to_string()));
        }
        if let Some(e) = profile
            .config
            .effort
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            root.insert("effort".to_string(), Value::String(e.to_string()));
        }
        let mut settings_bytes =
            serde_json::to_vec_pretty(&Value::Object(root)).map_err(|e| {
                AppError::new(
                    "io_error",
                    format!("Failed to serialize agy settings.json: {e}"),
                )
            })?;
        settings_bytes.push(b'\n');
        ops.push(FileOperation::Write {
            path: settings_path,
            bytes: settings_bytes,
        });
    }

    Ok(ops)
}
