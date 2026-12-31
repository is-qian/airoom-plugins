pub mod agy;
pub mod claude;
pub mod codex;

use crate::backup::ManagedFileSpec;
use crate::model::{
    AppError, AuthMode, CliKind, LiveCliSummary, ProfileConfig, RuntimeContext, StoredProfile,
    StoredSecret,
};
use crate::transaction::FileOperation;

#[derive(Debug, Clone)]
pub struct LiveOAuthState {
    pub raw: String,
    pub account_id: Option<String>,
    pub account_label: Option<String>,
    pub fingerprint: String,
}

pub fn managed_files(ctx: &RuntimeContext, cli: CliKind) -> Vec<ManagedFileSpec> {
    match cli {
        CliKind::Claude => claude::managed_files(ctx),
        CliKind::Codex => codex::managed_files(ctx),
        CliKind::Agy => agy::managed_files(ctx),
    }
}

pub fn validate_live(ctx: &RuntimeContext, cli: CliKind) -> Result<(), AppError> {
    match cli {
        CliKind::Claude => claude::validate_live(ctx),
        CliKind::Codex => codex::validate_live(ctx),
        CliKind::Agy => agy::validate_live(ctx),
    }
}

pub fn read_live_oauth(
    ctx: &RuntimeContext,
    cli: CliKind,
) -> Result<Option<LiveOAuthState>, AppError> {
    match cli {
        CliKind::Claude => claude::read_live_oauth(ctx),
        CliKind::Codex => codex::read_live_oauth(ctx),
        CliKind::Agy => agy::read_live_oauth(ctx),
    }
}

pub fn inspect_live(
    ctx: &RuntimeContext,
    cli: CliKind,
    active_profile: Option<&StoredProfile>,
) -> LiveCliSummary {
    match cli {
        CliKind::Claude => claude::inspect_live(ctx, active_profile),
        CliKind::Codex => codex::inspect_live(ctx, active_profile),
        CliKind::Agy => agy::inspect_live(ctx, active_profile),
    }
}

pub fn capture_live(
    ctx: &RuntimeContext,
    cli: CliKind,
    requested_mode: Option<AuthMode>,
) -> Result<(AuthMode, ProfileConfig, StoredSecret), AppError> {
    match cli {
        CliKind::Claude => claude::capture_live(ctx, requested_mode),
        CliKind::Codex => codex::capture_live(ctx, requested_mode),
        CliKind::Agy => agy::capture_live(ctx, requested_mode),
    }
}

pub fn plan_apply(
    ctx: &RuntimeContext,
    profile: &StoredProfile,
) -> Result<Vec<FileOperation>, AppError> {
    match profile.cli {
        CliKind::Claude => claude::plan_apply(ctx, profile),
        CliKind::Codex => codex::plan_apply(ctx, profile),
        CliKind::Agy => agy::plan_apply(ctx, profile),
    }
}

pub fn validate_profile_config(
    cli: CliKind,
    mode: AuthMode,
    config: &ProfileConfig,
    secret: &StoredSecret,
) -> Result<(), AppError> {
    if cli == CliKind::Agy && mode == AuthMode::ApiRelay {
        return Err(AppError::invalid(
            "agy only supports oauth_snapshot profiles (third-party API key mode is not supported)",
        ));
    }
    match (cli, mode) {
        (CliKind::Claude, AuthMode::ApiRelay) => claude::validate_relay_profile(config, secret),
        (CliKind::Codex, AuthMode::ApiRelay) => codex::validate_relay_profile(config, secret),
        (_, AuthMode::OauthSnapshot) => {
            if secret
                .oauth_raw
                .as_deref()
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
            {
                return Err(AppError::invalid(
                    "OAuth snapshot profile requires captured credentials",
                ));
            }
            Ok(())
        }
        (CliKind::Agy, AuthMode::ApiRelay) => unreachable!(),
    }
}

pub fn validate_http_url(url: &str, field_name: &str) -> Result<(), AppError> {
    let parsed = reqwest::Url::parse(url).map_err(|e| {
        AppError::invalid(format!("Invalid URL for {field_name}: {e}"))
    })?;
    match parsed.scheme() {
        "http" | "https" => Ok(()),
        other => Err(AppError::invalid(format!(
            "Unsupported URL scheme '{other}' for {field_name}; expected http or https"
        ))),
    }
}
