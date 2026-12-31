use crate::backup::{decode_backup_bytes, ManagedFileSpec};
use crate::model::{AppError, BackupFileEntry};
use crate::security::sha256_hex;
use crate::store::atomic_write_0600;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum FileOperation {
    Write { path: PathBuf, bytes: Vec<u8> },
    Remove { path: PathBuf },
}

/// Verify live files on disk still match the pre-read snapshot hashes before mutating anything.
/// Prevents silently overwriting credentials that an external CLI concurrently refreshed.
pub fn verify_unchanged(
    specs: &[ManagedFileSpec],
    before: &[BackupFileEntry],
) -> Result<(), AppError> {
    for (spec, entry) in specs.iter().zip(before.iter()) {
        let exists_now = spec.path.exists();
        if exists_now != entry.existed {
            return Err(AppError::new(
                "concurrent_external_change",
                format!(
                    "File {} changed on disk during switch; aborted to avoid overwriting external updates.",
                    spec.path.display()
                ),
            ));
        }
        if exists_now {
            let bytes = fs::read(&spec.path).map_err(|e| {
                AppError::new(
                    "io_error",
                    format!("Failed to re-read {} before write: {e}", spec.path.display()),
                )
            })?;
            let current_hash = sha256_hex(&bytes);
            if entry.sha256.as_deref() != Some(current_hash.as_str()) {
                return Err(AppError::new(
                    "concurrent_external_change",
                    format!(
                        "File {} was modified externally during switch; aborted to protect refreshed credentials.",
                        spec.path.display()
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Execute multi-file operations atomically with automatic best-effort rollback to `before`
/// if any step fails.
pub fn apply_operations_with_rollback(
    specs: &[ManagedFileSpec],
    before: &[BackupFileEntry],
    ops: &[FileOperation],
) -> Result<(), AppError> {
    let mut applied_count = 0usize;
    for op in ops {
        let res = match op {
            FileOperation::Write { path, bytes } => atomic_write_0600(path, bytes),
            FileOperation::Remove { path } => {
                if path.exists() {
                    fs::remove_file(path).map_err(|e| {
                        AppError::new(
                            "io_error",
                            format!("Failed to remove {}: {e}", path.display()),
                        )
                    })
                } else {
                    Ok(())
                }
            }
        };

        if let Err(write_err) = res {
            if applied_count > 0 {
                let rollback_res = restore_entries_to_disk(specs, before);
                let rollback_note = match rollback_res {
                    Ok(()) => "Rolled back all previously modified files to pre-operation state."
                        .to_string(),
                    Err(rb_err) => format!("Rollback encountered errors: {}", rb_err.message),
                };
                return Err(AppError::new(
                    "transaction_rolled_back",
                    format!("{} {}", write_err.message, rollback_note),
                ));
            }
            return Err(write_err);
        }
        applied_count += 1;
    }
    Ok(())
}

/// Restore a set of `BackupFileEntry` records onto disk (recreating existed files with 0600
/// and removing files that did not originally exist).
pub fn restore_entries_to_disk(
    specs: &[ManagedFileSpec],
    entries: &[BackupFileEntry],
) -> Result<(), AppError> {
    let mut errors = Vec::new();
    for entry in entries {
        let Some(spec) = specs
            .iter()
            .find(|s| s.relative_name == entry.relative_name)
        else {
            continue;
        };
        match decode_backup_bytes(entry) {
            Ok(Some(bytes)) => {
                if let Err(e) = atomic_write_0600(&spec.path, &bytes) {
                    errors.push(e.message);
                }
            }
            Ok(None) => {
                if spec.path.exists() {
                    if let Err(e) = fs::remove_file(&spec.path) {
                        errors.push(format!("Failed to remove {}: {e}", spec.path.display()));
                    }
                }
            }
            Err(e) => errors.push(e.message),
        }
    }
    if !errors.is_empty() {
        return Err(AppError::new("restore_failed", errors.join("; ")));
    }
    Ok(())
}
