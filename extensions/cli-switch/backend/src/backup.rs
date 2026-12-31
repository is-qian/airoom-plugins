use crate::model::{
    AppError, BackupFileEntry, BackupSnapshot, CliKind, RuntimeContext, MAX_BACKUPS_PER_CLI,
};
use crate::security::{format_json_parse_error, sha256_hex};
use crate::store::{atomic_write_0600, backups_cli_dir, backups_root_dir, ensure_dir_0700};
use base64::Engine;
use chrono::Utc;
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

pub struct ManagedFileSpec {
    pub relative_name: &'static str,
    pub path: PathBuf,
}

/// Read all managed files for a CLI into an in-memory snapshot entry list.
pub fn snapshot_files(specs: &[ManagedFileSpec]) -> Result<Vec<BackupFileEntry>, AppError> {
    let mut entries = Vec::with_capacity(specs.len());
    for spec in specs {
        if spec.path.exists() {
            let meta = fs::metadata(&spec.path).map_err(|e| {
                AppError::new(
                    "io_error",
                    format!("Failed to stat {}: {e}", spec.path.display()),
                )
            })?;
            let bytes = fs::read(&spec.path).map_err(|e| {
                AppError::new(
                    "io_error",
                    format!("Failed to read {}: {e}", spec.path.display()),
                )
            })?;
            let hash = sha256_hex(&bytes);
            let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
            #[cfg(unix)]
            let mode = Some(meta.permissions().mode() & 0o777);
            #[cfg(not(unix))]
            let mode = None;
            entries.push(BackupFileEntry {
                relative_name: spec.relative_name.to_string(),
                existed: true,
                content_base64: Some(encoded),
                sha256: Some(hash),
                mode,
            });
        } else {
            entries.push(BackupFileEntry {
                relative_name: spec.relative_name.to_string(),
                existed: false,
                content_base64: None,
                sha256: None,
                mode: None,
            });
        }
    }
    Ok(entries)
}

/// Persist a backup snapshot atomically under `<data_dir>/backups/<cli>/<id>.json` (0600)
/// and prune old snapshots for that CLI only (Q6: independent 20-snapshot retention per CLI).
pub fn create_backup(
    ctx: &RuntimeContext,
    cli: CliKind,
    source: &str,
    reason: &str,
    previous_active_profile_id: Option<String>,
    target_profile_id: Option<String>,
    unmanaged_detected: bool,
    files: Vec<BackupFileEntry>,
) -> Result<BackupSnapshot, AppError> {
    ensure_dir_0700(&ctx.data_dir)?;
    ensure_dir_0700(&backups_root_dir(ctx))?;
    let cli_dir = backups_cli_dir(ctx, cli);
    ensure_dir_0700(&cli_dir)?;

    let now = Utc::now();
    let short_id = &Uuid::new_v4().to_string()[..8];
    let id = format!(
        "{}-{}-{}",
        cli.as_str(),
        now.format("%Y%m%dT%H%M%S%.3fZ"),
        short_id
    );

    let snapshot = BackupSnapshot {
        id: id.clone(),
        cli,
        created_at: now.to_rfc3339(),
        source: source.to_string(),
        reason: reason.to_string(),
        previous_active_profile_id,
        target_profile_id,
        unmanaged_detected,
        files,
    };

    let bytes = serde_json::to_vec_pretty(&snapshot)
        .map_err(|e| AppError::new("io_error", format!("Failed to serialize backup: {e}")))?;
    let path = cli_dir.join(format!("{id}.json"));
    atomic_write_0600(&path, &bytes)?;

    prune_cli_backups(ctx, cli, MAX_BACKUPS_PER_CLI)?;
    Ok(snapshot)
}

pub fn list_backups(
    ctx: &RuntimeContext,
    cli_filter: Option<CliKind>,
) -> Result<Vec<BackupSnapshot>, AppError> {
    let clis: Vec<CliKind> = match cli_filter {
        Some(c) => vec![c],
        None => CliKind::ALL.to_vec(),
    };
    let mut results = Vec::new();
    for cli in clis {
        let dir = backups_cli_dir(ctx, cli);
        if !dir.exists() {
            continue;
        }
        let entries = fs::read_dir(&dir).map_err(|e| {
            AppError::new(
                "io_error",
                format!("Failed to list backups in {}: {e}", dir.display()),
            )
        })?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(snapshot) = serde_json::from_str::<BackupSnapshot>(&raw) {
                    results.push(snapshot);
                }
            }
        }
    }
    // Newest first (created_at RFC3339 + id tiebreaker).
    results.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));
    Ok(results)
}

pub fn load_backup_by_id(
    ctx: &RuntimeContext,
    backup_id: &str,
) -> Result<BackupSnapshot, AppError> {
    if backup_id.contains('/') || backup_id.contains('\\') || backup_id.contains("..") {
        return Err(AppError::invalid("Invalid backup_id"));
    }
    for cli in CliKind::ALL {
        let path = backups_cli_dir(ctx, cli).join(format!("{backup_id}.json"));
        if path.exists() {
            let raw = fs::read_to_string(&path).map_err(|e| {
                AppError::new(
                    "io_error",
                    format!("Failed to read backup {}: {e}", path.display()),
                )
            })?;
            let snap: BackupSnapshot = serde_json::from_str(&raw).map_err(|e| {
                AppError::new(
                    "backup_corrupted",
                    format!(
                        "Backup {backup_id} is corrupted ({})",
                        format_json_parse_error(&e)
                    ),
                )
            })?;
            return Ok(snap);
        }
    }
    Err(AppError::not_found(format!("Backup '{backup_id}' not found")))
}

fn prune_cli_backups(ctx: &RuntimeContext, cli: CliKind, limit: usize) -> Result<(), AppError> {
    let dir = backups_cli_dir(ctx, cli);
    if !dir.exists() {
        return Ok(());
    }
    let mut items: Vec<(String, PathBuf)> = Vec::new();
    let entries = fs::read_dir(&dir).map_err(|e| {
        AppError::new(
            "io_error",
            format!("Failed to list backups for pruning: {e}"),
        )
    })?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let sort_key = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<BackupSnapshot>(&raw).ok())
            .map(|s| format!("{}|{}", s.created_at, s.id))
            .unwrap_or_else(|| {
                path.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_string()
            });
        items.push((sort_key, path));
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, stale_path) in items.into_iter().skip(limit) {
        let _ = fs::remove_file(stale_path);
    }
    Ok(())
}

pub fn decode_backup_bytes(entry: &BackupFileEntry) -> Result<Option<Vec<u8>>, AppError> {
    if !entry.existed {
        return Ok(None);
    }
    let b64 = entry.content_base64.as_deref().ok_or_else(|| {
        AppError::new(
            "backup_corrupted",
            format!("Missing content for backup file {}", entry.relative_name),
        )
    })?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| {
            AppError::new(
                "backup_corrupted",
                format!("Invalid base64 for backup file {}: {e}", entry.relative_name),
            )
        })?;
    if let Some(expected_hash) = &entry.sha256 {
        let actual = sha256_hex(&bytes);
        if &actual != expected_hash {
            return Err(AppError::new(
                "backup_corrupted",
                format!(
                    "Checksum mismatch for backup file {}",
                    entry.relative_name
                ),
            ));
        }
    }
    Ok(Some(bytes))
}
