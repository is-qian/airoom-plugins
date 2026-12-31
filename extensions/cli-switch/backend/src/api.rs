use crate::adapters;
use crate::backup::{self, decode_backup_bytes};
use crate::conflict::detect_conflicts;
use crate::health::{check_agy_health, check_agy_server_status, probe_endpoints, restart_agy_server};
use crate::model::{
    AppError, AuthMode, CliKind, PendingTransaction, ProfileConfig, RuntimeContext, StoredProfile,
    StoredSecret,
};
use crate::security::{collect_known_secrets, redact_sensitive, to_backup_view, to_profile_view};
use crate::store::{check_revision, load_store, save_store, StoreLock};
use crate::transaction::{
    apply_operations_with_rollback, restore_entries_to_disk, verify_unchanged, FileOperation,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

pub async fn dispatch_query(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let obj = params
        .as_object()
        .ok_or_else(|| AppError::invalid("query params must be a JSON object"))?;
    let action = obj
        .get("action")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::invalid("Missing required 'action' field"))?;

    match action {
        "status" => handle_status(ctx),
        "list_profiles" => handle_list_profiles(ctx, params),
        "create_profile" => handle_create_profile(ctx, params),
        "update_profile" => handle_update_profile(ctx, params),
        "duplicate_profile" => handle_duplicate_profile(ctx, params),
        "delete_profile" => handle_delete_profile(ctx, params),
        "unbind_profile" => handle_unbind_profile(ctx, params),
        "capture_live" => handle_capture_live(ctx, params),
        "apply_profile" => handle_apply_profile(ctx, params).await,
        "list_backups" => handle_list_backups(ctx, params),
        "restore_backup" => handle_restore_backup(ctx, params).await,
        "probe_endpoints" => handle_probe_endpoints(ctx, params).await,
        "agy_health" => handle_agy_health(ctx).await,
        other => Err(AppError::invalid(format!(
            "Unsupported cli-switch action: '{other}'"
        ))),
    }
}

pub fn collect_secrets_for_error(ctx: &RuntimeContext) -> Vec<String> {
    load_store(ctx)
        .map(|s| collect_known_secrets(&s))
        .unwrap_or_default()
}

fn emit_updated(ctx: &RuntimeContext, cli: CliKind, action: &str, revision: u64) {
    ctx.emit_panel_event(
        "updated",
        json!({
            "cli": cli,
            "action": action,
            "revision": revision,
        }),
    );
}

fn handle_status(ctx: &RuntimeContext) -> Result<Value, AppError> {
    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let store = load_store(ctx)?;
    let known_secrets = collect_known_secrets(&store);

    let mut live_summary = BTreeMap::new();
    let mut profile_counts = BTreeMap::new();
    let mut backup_counts = BTreeMap::new();

    for cli in CliKind::ALL {
        let active_prof = store
            .active_profiles
            .get(cli)
            .and_then(|id| store.profiles.iter().find(|p| p.id == id));
        let mut live = adapters::inspect_live(ctx, cli, active_prof);
        if let Some(err) = &mut live.config_error {
            *err = redact_sensitive(err, &known_secrets);
        }
        live_summary.insert(cli.as_str().to_string(), live);

        let p_count = store.profiles.iter().filter(|p| p.cli == cli).count();
        profile_counts.insert(cli.as_str().to_string(), p_count);

        let b_count = backup::list_backups(ctx, Some(cli))?.len();
        backup_counts.insert(cli.as_str().to_string(), b_count);
    }

    let conflicts = detect_conflicts(ctx);

    Ok(json!({
        "revision": store.revision,
        "active_profiles": store.active_profiles,
        "live_summary": live_summary,
        "conflicts": conflicts,
        "pending_transaction": store.pending_transaction,
        "profile_counts": profile_counts,
        "backup_counts": backup_counts,
    }))
}

#[derive(Deserialize)]
struct ListProfilesReq {
    #[serde(default)]
    cli: Option<CliKind>,
}

fn handle_list_profiles(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: ListProfilesReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid list_profiles params: {e}")))?;
    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let store = load_store(ctx)?;

    let profiles: Vec<_> = store
        .profiles
        .iter()
        .filter(|p| req.cli.is_none_or(|c| p.cli == c))
        .map(|p| to_profile_view(p, store.active_profiles.get(p.cli)))
        .collect();

    Ok(json!({
        "revision": store.revision,
        "active_profiles": store.active_profiles,
        "profiles": profiles,
    }))
}

#[derive(Deserialize)]
struct CreateProfileReq {
    #[serde(default)]
    revision: Option<u64>,
    cli: CliKind,
    mode: AuthMode,
    name: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    config: ProfileConfig,
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    oauth_raw: Option<String>,
}

fn handle_create_profile(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: CreateProfileReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid create_profile params: {e}")))?;

    let name = validate_profile_name(&req.name)?;

    // Q8: OAuth profiles are created via capture_live, never by manual raw token input.
    if req.mode == AuthMode::OauthSnapshot || req.oauth_raw.is_some() {
        return Err(AppError::invalid(
            "OAuth profiles must be created via capture_live; manual raw OAuth token input is disabled.",
        ));
    }
    if !req.cli.supports_api_relay() {
        return Err(AppError::invalid(format!(
            "{} does not support api_relay profiles; use capture_live for official OAuth snapshots.",
            req.cli
        )));
    }

    let secret = StoredSecret {
        api_key: req.api_key.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        oauth_raw: None,
    };
    adapters::validate_profile_config(req.cli, req.mode, &req.config, &secret)?;

    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let mut store = load_store(ctx)?;
    check_revision(req.revision, store.revision)?;

    let now = Utc::now().to_rfc3339();
    let profile = StoredProfile {
        id: Uuid::new_v4().to_string(),
        cli: req.cli,
        mode: req.mode,
        name,
        notes: req.notes.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        config: req.config,
        secret,
        created_at: now.clone(),
        updated_at: now,
    };

    let view = to_profile_view(&profile, store.active_profiles.get(profile.cli));
    store.profiles.push(profile);
    store.revision += 1;
    save_store(ctx, &store)?;

    emit_updated(ctx, req.cli, "create_profile", store.revision);
    Ok(json!({
        "revision": store.revision,
        "profile": view,
    }))
}

#[derive(Deserialize)]
struct UpdateProfileReq {
    #[serde(default)]
    revision: Option<u64>,
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    config: Option<ProfileConfig>,
    #[serde(default = "default_true")]
    keep_secret: bool,
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    oauth_raw: Option<String>,
}

fn default_true() -> bool {
    true
}

fn handle_update_profile(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: UpdateProfileReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid update_profile params: {e}")))?;

    if req.oauth_raw.is_some() {
        return Err(AppError::invalid(
            "Editing raw OAuth tokens is not permitted (Q8). Re-capture live login instead.",
        ));
    }

    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let mut store = load_store(ctx)?;
    check_revision(req.revision, store.revision)?;

    let idx = store
        .profiles
        .iter()
        .position(|p| p.id == req.id)
        .ok_or_else(|| AppError::not_found(format!("Profile '{}' not found", req.id)))?;

    let mut updated = store.profiles[idx].clone();

    if let Some(name) = req.name {
        updated.name = validate_profile_name(&name)?;
    }
    if let Some(notes) = req.notes {
        let trimmed = notes.trim().to_string();
        updated.notes = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
    }

    match updated.mode {
        AuthMode::ApiRelay => {
            if let Some(cfg) = req.config {
                updated.config = cfg;
            }
            if !req.keep_secret {
                let new_key = req
                    .api_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        AppError::invalid(
                            "New api_key is required when keep_secret is false",
                        )
                    })?;
                updated.secret.api_key = Some(new_key.to_string());
            }
            // When keep_secret == true, preserve existing updated.secret.api_key unchanged (AC14).
        }
        AuthMode::OauthSnapshot => {
            if !req.keep_secret || req.api_key.is_some() {
                return Err(AppError::invalid(
                    "OAuth snapshot credentials cannot be edited manually (Q8).",
                ));
            }
            if let Some(cfg) = req.config {
                // Only allow editing non-secret preference/display fields; preserve account_id & fingerprint.
                updated.config.model = cfg.model;
                updated.config.effort = cfg.effort;
                updated.config.model_reasoning_effort = cfg.model_reasoning_effort;
                if let Some(label) = cfg.account_label.filter(|s| !s.trim().is_empty()) {
                    updated.config.account_label = Some(label);
                }
            }
        }
    }

    adapters::validate_profile_config(updated.cli, updated.mode, &updated.config, &updated.secret)?;
    updated.updated_at = Utc::now().to_rfc3339();

    let cli = updated.cli;
    let view = to_profile_view(&updated, store.active_profiles.get(cli));
    store.profiles[idx] = updated;
    store.revision += 1;
    save_store(ctx, &store)?;

    emit_updated(ctx, cli, "update_profile", store.revision);
    Ok(json!({
        "revision": store.revision,
        "profile": view,
    }))
}

#[derive(Deserialize)]
struct DuplicateProfileReq {
    #[serde(default)]
    revision: Option<u64>,
    id: String,
    #[serde(default)]
    name: Option<String>,
}

fn handle_duplicate_profile(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: DuplicateProfileReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid duplicate_profile params: {e}")))?;

    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let mut store = load_store(ctx)?;
    check_revision(req.revision, store.revision)?;

    let orig = store
        .profiles
        .iter()
        .find(|p| p.id == req.id)
        .ok_or_else(|| AppError::not_found(format!("Profile '{}' not found", req.id)))?
        .clone();

    let new_name = match req.name {
        Some(n) => validate_profile_name(&n)?,
        None => format!("{} (Copy)", orig.name),
    };
    let now = Utc::now().to_rfc3339();
    let cloned = StoredProfile {
        id: Uuid::new_v4().to_string(),
        cli: orig.cli,
        mode: orig.mode,
        name: new_name,
        notes: orig.notes,
        config: orig.config,
        secret: orig.secret,
        created_at: now.clone(),
        updated_at: now,
    };

    let cli = cloned.cli;
    let view = to_profile_view(&cloned, store.active_profiles.get(cli));
    store.profiles.push(cloned);
    store.revision += 1;
    save_store(ctx, &store)?;

    emit_updated(ctx, cli, "duplicate_profile", store.revision);
    Ok(json!({
        "revision": store.revision,
        "profile": view,
    }))
}

#[derive(Deserialize)]
struct DeleteProfileReq {
    #[serde(default)]
    revision: Option<u64>,
    id: String,
}

fn handle_delete_profile(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: DeleteProfileReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid delete_profile params: {e}")))?;

    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let mut store = load_store(ctx)?;
    check_revision(req.revision, store.revision)?;

    let idx = store
        .profiles
        .iter()
        .position(|p| p.id == req.id)
        .ok_or_else(|| AppError::not_found(format!("Profile '{}' not found", req.id)))?;

    let cli = store.profiles[idx].cli;

    // Q5: Forbid deleting the currently active/bound profile directly.
    if store.active_profiles.get(cli) == Some(req.id.as_str()) {
        return Err(AppError::new(
            "profile_active",
            "Cannot delete the currently active profile. Switch to another profile or unbind first.",
        ));
    }

    store.profiles.remove(idx);
    store.revision += 1;
    save_store(ctx, &store)?;

    emit_updated(ctx, cli, "delete_profile", store.revision);
    Ok(json!({
        "revision": store.revision,
        "deleted_id": req.id,
        "cli": cli,
    }))
}

#[derive(Deserialize)]
struct UnbindProfileReq {
    #[serde(default)]
    revision: Option<u64>,
    cli: CliKind,
}

fn handle_unbind_profile(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: UnbindProfileReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid unbind_profile params: {e}")))?;

    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let mut store = load_store(ctx)?;
    check_revision(req.revision, store.revision)?;

    store.active_profiles.set(req.cli, None);
    store.revision += 1;
    save_store(ctx, &store)?;

    emit_updated(ctx, req.cli, "unbind_profile", store.revision);
    Ok(json!({
        "revision": store.revision,
        "cli": req.cli,
        "active_profiles": store.active_profiles,
    }))
}

#[derive(Deserialize)]
struct CaptureLiveReq {
    #[serde(default)]
    revision: Option<u64>,
    cli: CliKind,
    name: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    mode: Option<AuthMode>,
    #[serde(default)]
    bind_active: bool,
}

fn handle_capture_live(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: CaptureLiveReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid capture_live params: {e}")))?;

    let name = validate_profile_name(&req.name)?;

    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let mut store = load_store(ctx)?;
    check_revision(req.revision, store.revision)?;

    let (mode, config, secret) = adapters::capture_live(ctx, req.cli, req.mode)?;
    let now = Utc::now().to_rfc3339();
    let profile = StoredProfile {
        id: Uuid::new_v4().to_string(),
        cli: req.cli,
        mode,
        name,
        notes: req.notes.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        config,
        secret,
        created_at: now.clone(),
        updated_at: now,
    };

    if req.bind_active {
        store
            .active_profiles
            .set(req.cli, Some(profile.id.clone()));
    }

    let view = to_profile_view(&profile, store.active_profiles.get(req.cli));
    store.profiles.push(profile);
    store.revision += 1;
    save_store(ctx, &store)?;

    emit_updated(ctx, req.cli, "capture_live", store.revision);
    Ok(json!({
        "revision": store.revision,
        "profile": view,
    }))
}

#[derive(Deserialize)]
struct ApplyProfileReq {
    #[serde(default)]
    revision: Option<u64>,
    id: String,
}

async fn handle_apply_profile(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: ApplyProfileReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid apply_profile params: {e}")))?;

    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let mut store = load_store(ctx)?;
    check_revision(req.revision, store.revision)?;
    let known_secrets = collect_known_secrets(&store);

    let target_idx = store
        .profiles
        .iter()
        .position(|p| p.id == req.id)
        .ok_or_else(|| AppError::not_found(format!("Profile '{}' not found", req.id)))?;
    let cli = store.profiles[target_idx].cli;
    let target_name = store.profiles[target_idx].name.clone();

    // 1. Validate live native config files BEFORE touching anything (AC09).
    adapters::validate_live(ctx, cli)?;

    // 2. For agy, inspect server status BEFORE any mutation (AC08 & Q4).
    let mut agy_needs_restart = false;
    let mut agy_server_action = None;
    if cli == CliKind::Agy {
        let srv = check_agy_server_status(ctx, &known_secrets).await;
        match srv.state.as_str() {
            "not_running" => {
                agy_server_action = Some("not_running_direct_switch".to_string());
            }
            "idle" => {
                agy_needs_restart = true;
            }
            "busy" => {
                return Err(AppError::new(
                    "server_busy",
                    format!(
                        "agy server has {} active turn(s) ({}). Switch refused to avoid interrupting active work.",
                        srv.active_turns, srv.summary
                    ),
                ));
            }
            "timeout" => {
                return Err(AppError::new(
                    "server_status_timeout",
                    format!(
                        "Timed out checking agy server status ({}). Switch refused; please check 'agy server status'.",
                        srv.summary
                    ),
                ));
            }
            _ => {
                return Err(AppError::new(
                    "server_status_unknown",
                    format!(
                        "Unable to determine agy server status ({}). Switch refused; please check 'agy server status'.",
                        srv.summary
                    ),
                ));
            }
        }
    }

    // 3. Snapshot all managed files on disk before mutation.
    let specs = adapters::managed_files(ctx, cli);
    let before_entries = backup::snapshot_files(&specs)?;

    // 4. OAuth Sync-Back & unmanaged credential detection (AC06, AC07, Q1).
    let mut synced_back_profile_id: Option<String> = None;
    let mut unmanaged_detected = false;
    let prev_active_id = store.active_profiles.get(cli).map(str::to_string);

    if let Some(live_oauth) = adapters::read_live_oauth(ctx, cli)? {
        if let Some(ref prev_id) = prev_active_id {
            if let Some(prev_idx) = store.profiles.iter().position(|p| &p.id == prev_id) {
                if store.profiles[prev_idx].mode == AuthMode::OauthSnapshot {
                    let stored_raw = store.profiles[prev_idx].secret.oauth_raw.as_deref();
                    if stored_raw != Some(live_oauth.raw.as_str()) {
                        // Q1: Only Sync-Back when account identity is confirmed identical!
                        let (stored_account_id, _) =
                            crate::security::resolve_stored_oauth_identity(&store.profiles[prev_idx]);
                        let identity_confirmed = stored_account_id.as_deref().is_some_and(
                            |stored_acc| {
                                live_oauth
                                    .account_id
                                    .as_deref()
                                    .is_some_and(|live_acc| live_acc == stored_acc)
                            },
                        );

                        if identity_confirmed {
                            let prev = &mut store.profiles[prev_idx];
                            prev.secret.oauth_raw = Some(live_oauth.raw);
                            prev.config.credential_fingerprint = Some(live_oauth.fingerprint);
                            if prev.config.account_id.is_none() {
                                prev.config.account_id = live_oauth.account_id;
                            }
                            if live_oauth.account_label.is_some() {
                                prev.config.account_label = live_oauth.account_label;
                            }
                            prev.updated_at = Utc::now().to_rfc3339();
                            synced_back_profile_id = Some(prev.id.clone());
                        } else {
                            // Identity changed or unverifiable -> preserve original profile & rely on full backup!
                            unmanaged_detected = true;
                        }
                    }
                } else {
                    // Previous active profile was api_relay, yet OAuth credentials exist on disk.
                    unmanaged_detected = true;
                }
            } else {
                unmanaged_detected = true;
            }
        } else {
            // No profile bound, yet live OAuth credentials exist on disk (AC07).
            unmanaged_detected = true;
        }
    }

    // Re-read target profile (in case Sync-Back updated it) and plan file operations.
    let target_profile = store.profiles[target_idx].clone();
    let ops = adapters::plan_apply(ctx, &target_profile)?;

    // 5. Write complete pre-switch backup snapshot BEFORE modifying live files (AC07, AC10, Q6).
    let backup_source = if unmanaged_detected {
        "apply_profile_unmanaged_oauth"
    } else {
        "apply_profile"
    };
    let backup_reason = format!("Before switching {cli} to '{target_name}'");
    let backup_snap = backup::create_backup(
        ctx,
        cli,
        backup_source,
        &backup_reason,
        prev_active_id,
        Some(target_profile.id.clone()),
        unmanaged_detected,
        before_entries.clone(),
    )?;

    // 6. Pre-write concurrent modification check: abort if external CLI modified files meanwhile.
    verify_unchanged(&specs, &before_entries)?;

    // 7. Record crash-recovery journal (also persists any Sync-Back update safely).
    store.pending_transaction = Some(PendingTransaction {
        id: Uuid::new_v4().to_string(),
        cli,
        action: "apply_profile".to_string(),
        backup_id: backup_snap.id.clone(),
        started_at: Utc::now().to_rfc3339(),
        target_profile_id: Some(target_profile.id.clone()),
    });
    save_store(ctx, &store)?;

    // 8. Apply file operations atomically with rollback on partial failure.
    if let Err(err) = apply_operations_with_rollback(&specs, &before_entries, &ops) {
        store.pending_transaction = None;
        let _ = save_store(ctx, &store);
        return Err(err);
    }

    // 9. Post-write validation.
    if let Err(err) = adapters::validate_live(ctx, cli) {
        let _ = restore_entries_to_disk(&specs, &before_entries);
        store.pending_transaction = None;
        let _ = save_store(ctx, &store);
        return Err(AppError::new(
            "post_write_validation_failed",
            format!(
                "Written configuration failed validation ({}); rolled back to pre-switch state.",
                err.message
            ),
        ));
    }

    // 10. Restart idle agy server if needed; on failure attempt rollback and report explicitly (Q4).
    if agy_needs_restart {
        match restart_agy_server(ctx, &known_secrets).await {
            Ok(msg) => {
                agy_server_action = Some(format!("restarted: {msg}"));
            }
            Err(restart_err) => {
                let rollback_note = match restore_entries_to_disk(&specs, &before_entries) {
                    Ok(()) => "Original agy configuration was restored.".to_string(),
                    Err(rb_err) => format!(
                        "Failed to restore original agy configuration: {}",
                        rb_err.message
                    ),
                };
                store.pending_transaction = None;
                let _ = save_store(ctx, &store);
                return Err(AppError::new(
                    "agy_restart_failed",
                    format!("{} {}", restart_err.message, rollback_note),
                ));
            }
        }
    }

    // 11. Commit store & notify panel.
    store
        .active_profiles
        .set(cli, Some(target_profile.id.clone()));
    store.pending_transaction = None;
    store.revision += 1;
    save_store(ctx, &store)?;

    emit_updated(ctx, cli, "apply_profile", store.revision);
    let conflicts: Vec<_> = detect_conflicts(ctx)
        .into_iter()
        .filter(|c| c.cli == cli)
        .collect();

    Ok(json!({
        "revision": store.revision,
        "cli": cli,
        "profile_id": target_profile.id,
        "backup_id": backup_snap.id,
        "synced_back_profile_id": synced_back_profile_id,
        "unmanaged_backed_up": unmanaged_detected,
        "agy_server_action": agy_server_action,
        "conflicts": conflicts,
    }))
}

#[derive(Deserialize)]
struct ListBackupsReq {
    #[serde(default)]
    cli: Option<CliKind>,
}

fn handle_list_backups(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: ListBackupsReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid list_backups params: {e}")))?;
    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let store = load_store(ctx)?;
    let backups: Vec<_> = backup::list_backups(ctx, req.cli)?
        .iter()
        .map(to_backup_view)
        .collect();

    Ok(json!({
        "revision": store.revision,
        "backups": backups,
    }))
}

#[derive(Deserialize)]
struct RestoreBackupReq {
    #[serde(default)]
    revision: Option<u64>,
    backup_id: String,
}

async fn handle_restore_backup(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: RestoreBackupReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid restore_backup params: {e}")))?;

    let _lock = StoreLock::acquire(&ctx.data_dir)?;
    let mut store = load_store(ctx)?;
    check_revision(req.revision, store.revision)?;
    let known_secrets = collect_known_secrets(&store);

    let snapshot = backup::load_backup_by_id(ctx, &req.backup_id)?;
    let cli = snapshot.cli;
    let specs = adapters::managed_files(ctx, cli);

    // Pre-decode and checksum-verify all backup entries before touching disk.
    let mut ops = Vec::with_capacity(snapshot.files.len());
    for entry in &snapshot.files {
        let Some(spec) = specs
            .iter()
            .find(|s| s.relative_name == entry.relative_name)
        else {
            continue;
        };
        match decode_backup_bytes(entry)? {
            Some(bytes) => ops.push(FileOperation::Write {
                path: spec.path.clone(),
                bytes,
            }),
            None => ops.push(FileOperation::Remove {
                path: spec.path.clone(),
            }),
        }
    }

    // For agy, apply the same server safety policy before restoring.
    let mut agy_needs_restart = false;
    let mut agy_server_action = None;
    if cli == CliKind::Agy {
        let srv = check_agy_server_status(ctx, &known_secrets).await;
        match srv.state.as_str() {
            "not_running" => {
                agy_server_action = Some("not_running_direct_restore".to_string());
            }
            "idle" => {
                agy_needs_restart = true;
            }
            "busy" => {
                return Err(AppError::new(
                    "server_busy",
                    format!(
                        "agy server has {} active turn(s) ({}). Restore refused while turns are active.",
                        srv.active_turns, srv.summary
                    ),
                ));
            }
            "timeout" => {
                return Err(AppError::new(
                    "server_status_timeout",
                    format!("Timed out checking agy server status ({}).", srv.summary),
                ));
            }
            _ => {
                return Err(AppError::new(
                    "server_status_unknown",
                    format!("Unable to determine agy server status ({}).", srv.summary),
                ));
            }
        }
    }

    // Capture current state BEFORE restoring so this restore itself can be rolled back (AC10).
    let before_entries = backup::snapshot_files(&specs)?;
    let current_active = store.active_profiles.get(cli).map(str::to_string);
    let rollback_snap = backup::create_backup(
        ctx,
        cli,
        "restore_backup",
        &format!("Before restoring backup {}", snapshot.id),
        current_active,
        snapshot.previous_active_profile_id.clone(),
        false,
        before_entries.clone(),
    )?;

    verify_unchanged(&specs, &before_entries)?;

    store.pending_transaction = Some(PendingTransaction {
        id: Uuid::new_v4().to_string(),
        cli,
        action: "restore_backup".to_string(),
        backup_id: rollback_snap.id.clone(),
        started_at: Utc::now().to_rfc3339(),
        target_profile_id: snapshot.previous_active_profile_id.clone(),
    });
    save_store(ctx, &store)?;

    if let Err(err) = apply_operations_with_rollback(&specs, &before_entries, &ops) {
        store.pending_transaction = None;
        let _ = save_store(ctx, &store);
        return Err(err);
    }

    if agy_needs_restart {
        match restart_agy_server(ctx, &known_secrets).await {
            Ok(msg) => {
                agy_server_action = Some(format!("restarted: {msg}"));
            }
            Err(restart_err) => {
                let rollback_note = match restore_entries_to_disk(&specs, &before_entries) {
                    Ok(()) => "Pre-restore agy configuration was restored.".to_string(),
                    Err(rb_err) => format!("Failed to rollback agy restore: {}", rb_err.message),
                };
                store.pending_transaction = None;
                let _ = save_store(ctx, &store);
                return Err(AppError::new(
                    "agy_restart_failed",
                    format!("{} {}", restart_err.message, rollback_note),
                ));
            }
        }
    }

    // Restore previous active binding only if that profile still exists.
    let restored_active = snapshot
        .previous_active_profile_id
        .filter(|id| store.profiles.iter().any(|p| &p.id == id && p.cli == cli));
    store.active_profiles.set(cli, restored_active.clone());
    store.pending_transaction = None;
    store.revision += 1;
    save_store(ctx, &store)?;

    emit_updated(ctx, cli, "restore_backup", store.revision);
    Ok(json!({
        "revision": store.revision,
        "cli": cli,
        "restored_backup_id": snapshot.id,
        "rollback_backup_id": rollback_snap.id,
        "active_profile_id": restored_active,
        "agy_server_action": agy_server_action,
    }))
}

#[derive(Deserialize)]
struct ProbeEndpointsReq {
    cli: CliKind,
    #[serde(default)]
    profile_ids: Vec<String>,
    #[serde(default)]
    authenticated: bool,
}

async fn handle_probe_endpoints(ctx: &RuntimeContext, params: Value) -> Result<Value, AppError> {
    let req: ProbeEndpointsReq = serde_json::from_value(params)
        .map_err(|e| AppError::invalid(format!("Invalid probe_endpoints params: {e}")))?;

    let (profiles, known_secrets) = {
        let _lock = StoreLock::acquire(&ctx.data_dir)?;
        let store = load_store(ctx)?;
        let secrets = collect_known_secrets(&store);
        let selected: Vec<StoredProfile> = store
            .profiles
            .into_iter()
            .filter(|p| {
                p.cli == req.cli
                    && p.mode == AuthMode::ApiRelay
                    && (req.profile_ids.is_empty() || req.profile_ids.contains(&p.id))
            })
            .collect();
        (selected, secrets)
    };

    let res = probe_endpoints(req.cli, profiles, req.authenticated, known_secrets).await?;
    serde_json::to_value(res)
        .map_err(|e| AppError::new("io_error", format!("Failed to serialize probe response: {e}")))
}

async fn handle_agy_health(ctx: &RuntimeContext) -> Result<Value, AppError> {
    let known_secrets = {
        let _lock = StoreLock::acquire(&ctx.data_dir)?;
        let store = load_store(ctx)?;
        collect_known_secrets(&store)
    };
    let health = check_agy_health(ctx, &known_secrets).await;
    serde_json::to_value(health).map_err(|e| {
        AppError::new(
            "io_error",
            format!("Failed to serialize agy health response: {e}"),
        )
    })
}

fn validate_profile_name(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid("Profile name cannot be empty"));
    }
    if trimmed.chars().count() > 80 {
        return Err(AppError::invalid(
            "Profile name must be at most 80 characters",
        ));
    }
    Ok(trimmed.to_string())
}
