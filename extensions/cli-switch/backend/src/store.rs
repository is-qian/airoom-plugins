use crate::model::{AppError, CliKind, RuntimeContext, StoreData, STORE_SCHEMA_VERSION};
use crate::security::format_json_parse_error;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

/// RAII advisory exclusive file lock using `flock` on Unix.
pub struct StoreLock {
    _file: File,
}

impl StoreLock {
    pub fn acquire(data_dir: &Path) -> Result<Self, AppError> {
        ensure_dir_0700(data_dir)?;
        let lock_path = data_dir.join("store.lock");
        let file = open_0600_rw(&lock_path)?;
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
            if rc != 0 {
                return Err(AppError::new(
                    "lock_error",
                    format!(
                        "Failed to acquire store lock {}: {}",
                        lock_path.display(),
                        std::io::Error::last_os_error()
                    ),
                ));
            }
        }
        Ok(Self { _file: file })
    }
}

pub fn ensure_dir_0700(dir: &Path) -> Result<(), AppError> {
    fs::create_dir_all(dir).map_err(|e| {
        AppError::new(
            "io_error",
            format!("Failed to create directory {}: {e}", dir.display()),
        )
    })?;
    #[cfg(unix)]
    {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|e| {
            AppError::new(
                "io_error",
                format!("Failed to set 0700 permissions on {}: {e}", dir.display()),
            )
        })?;
    }
    Ok(())
}

pub fn open_0600_rw(path: &Path) -> Result<File, AppError> {
    let mut opts = OpenOptions::new();
    opts.create(true).read(true).write(true);
    #[cfg(unix)]
    opts.mode(0o600);
    let file = opts.open(path).map_err(|e| {
        AppError::new(
            "io_error",
            format!("Failed to open {}: {e}", path.display()),
        )
    })?;
    #[cfg(unix)]
    {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|e| {
            AppError::new(
                "io_error",
                format!("Failed to set 0600 permissions on {}: {e}", path.display()),
            )
        })?;
    }
    Ok(file)
}

/// Atomically write bytes to `path` via a same-directory temp file with `0600` permissions,
/// `fsync`, and atomic `rename`.
pub fn atomic_write_0600(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let parent = path.parent().ok_or_else(|| {
        AppError::new(
            "io_error",
            format!("Target path has no parent directory: {}", path.display()),
        )
    })?;
    if !parent.exists() {
        fs::create_dir_all(parent).map_err(|e| {
            AppError::new(
                "io_error",
                format!("Failed to create directory {}: {e}", parent.display()),
            )
        })?;
    }

    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("cli-switch"),
        Uuid::new_v4()
    );
    let tmp_path = parent.join(tmp_name);

    let write_res = (|| -> Result<(), AppError> {
        let mut opts = OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        opts.mode(0o600);
        let mut file = opts.open(&tmp_path).map_err(|e| {
            AppError::new(
                "io_error",
                format!("Failed to create temp file {}: {e}", tmp_path.display()),
            )
        })?;
        #[cfg(unix)]
        {
            file.set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(|e| {
                    AppError::new(
                        "io_error",
                        format!("Failed to set 0600 permissions on temp file: {e}"),
                    )
                })?;
        }
        file.write_all(bytes).map_err(|e| {
            AppError::new(
                "io_error",
                format!("Failed to write temp file {}: {e}", tmp_path.display()),
            )
        })?;
        file.sync_all().map_err(|e| {
            AppError::new(
                "io_error",
                format!("Failed to fsync temp file {}: {e}", tmp_path.display()),
            )
        })?;
        drop(file);

        fs::rename(&tmp_path, path).map_err(|e| {
            AppError::new(
                "io_error",
                format!(
                    "Failed to atomically replace {}: {e}",
                    path.display()
                ),
            )
        })?;

        #[cfg(unix)]
        {
            // Ensure final permissions are 0600 and fsync parent dir best-effort.
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
            if let Ok(dir) = File::open(parent) {
                let _ = dir.sync_all();
            }
        }
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res
}

pub fn store_file_path(ctx: &RuntimeContext) -> PathBuf {
    ctx.data_dir.join("store.json")
}

pub fn backups_root_dir(ctx: &RuntimeContext) -> PathBuf {
    ctx.data_dir.join("backups")
}

pub fn backups_cli_dir(ctx: &RuntimeContext, cli: CliKind) -> PathBuf {
    backups_root_dir(ctx).join(cli.as_str())
}

pub fn load_store(ctx: &RuntimeContext) -> Result<StoreData, AppError> {
    let path = store_file_path(ctx);
    if !path.exists() {
        return Ok(StoreData::default());
    }
    let raw = fs::read_to_string(&path).map_err(|e| {
        AppError::new(
            "io_error",
            format!("Failed to read plugin store {}: {e}", path.display()),
        )
    })?;
    let data: StoreData = serde_json::from_str(&raw).map_err(|e| {
        AppError::new(
            "store_corrupted",
            format!(
                "Plugin store {} is corrupted ({}). Fix or restore from backup.",
                path.display(),
                format_json_parse_error(&e)
            ),
        )
    })?;
    if data.schema_version != STORE_SCHEMA_VERSION {
        return Err(AppError::new(
            "store_incompatible",
            format!("Unsupported store schema version {}", data.schema_version),
        ));
    }
    Ok(data)
}

pub fn save_store(ctx: &RuntimeContext, store: &StoreData) -> Result<(), AppError> {
    ensure_dir_0700(&ctx.data_dir)?;
    let bytes = serde_json::to_vec_pretty(store)
        .map_err(|e| AppError::new("io_error", format!("Failed to serialize store: {e}")))?;
    atomic_write_0600(&store_file_path(ctx), &bytes)
}

pub fn check_revision(expected: Option<u64>, current: u64) -> Result<(), AppError> {
    if let Some(rev) = expected {
        if rev != current {
            return Err(AppError::revision_conflict(rev, current));
        }
    }
    Ok(())
}
