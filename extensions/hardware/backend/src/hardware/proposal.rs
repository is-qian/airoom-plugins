use super::*;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use std::{collections::BTreeMap, fs};

struct Parent {
    path: String,
    revision: String,
}
impl Parent {
    fn current(&self, root: &Path) -> Result<Design> {
        let d = Design::open(root, &self.path)?;
        if d.revision != self.revision || !d.issues.is_empty() {
            return Err(invalid(
                "Source design changed or incomplete. Reopen it before approval",
            ));
        }
        Ok(d)
    }
}

struct Proposal {
    parent: Option<Parent>,
    id: String,
    root: PathBuf,
    room: Option<String>,
    created: Instant,
    folder: String,
    files: BTreeMap<PathBuf, Vec<u8>>,
}
static PENDING: LazyLock<Mutex<Vec<Proposal>>> = LazyLock::new(Default::default);

fn schedule(p: Proposal) -> Result<()> {
    let mut pending = PENDING
        .lock()
        .map_err(|_| invalid("Proposal store unavailable"))?;
    pending.retain(|p| p.created.elapsed() < Duration::from_secs(1800));
    if pending.len() >= 8 {
        pending.remove(0);
    }
    pending.push(p);
    Ok(())
}

pub(super) fn finish_dir(tmp: tempfile::TempDir, target: &Path) -> Result<()> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        let cpath =
            |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|_| invalid("Invalid path"));
        let from = cpath(tmp.path())?;
        let to = cpath(target)?;
        // Never replace even an empty directory created during review.
        #[cfg(target_os = "linux")]
        let result = unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        #[cfg(target_os = "macos")]
        let result = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
        if result != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        if target.symlink_metadata().is_ok() {
            return Err(invalid("Project already exists"));
        }
        fs::rename(tmp.path(), target)?;
    }
    let _ = tmp.keep();
    Ok(())
}

pub fn finish(root: &Path, room: Option<&str>, id: &str, publish: bool) -> Result<Value> {
    let mut pending = PENDING
        .lock()
        .map_err(|_| invalid("Proposal store unavailable"))?;
    pending.retain(|p| p.created.elapsed() < Duration::from_secs(1800));
    let index = pending
        .iter()
        .position(|p| p.root == root && p.room.as_deref() == room && p.id == id)
        .ok_or_else(|| invalid("Proposal expired or workspace changed. Preview again"))?;
    let p = pending.remove(index);
    drop(pending);
    if publish {
        let target = root.join(&p.folder);
        if target.symlink_metadata().is_ok() {
            return Err(invalid("Destination occupied. Rename the design"));
        }
        let tmp = tempfile::Builder::new()
            .prefix(".airoom-hw-")
            .tempdir_in(root)?;
        for (path, bytes) in &p.files {
            let dest = tmp.path().join(path);
            fs::create_dir_all(dest.parent().unwrap())?;
            fs::File::options()
                .write(true)
                .create_new(true)
                .open(&dest)
                .and_then(|mut f| {
                    use std::io::Write;
                    f.write_all(bytes)
                })?;
        }
        if let Some(parent) = p.parent {
            parent.current(root)?;
        }
        finish_dir(tmp, &target)?;
    }
    Ok(json!({"folder":p.folder,"published":publish}))
}

pub(super) fn stage(
    root: PathBuf,
    room: Option<&str>,
    parent: Option<(String, String)>,
    folder: String,
    files: BTreeMap<PathBuf, Vec<u8>>,
) -> Result<String> {
    if files.values().map(Vec::len).sum::<usize>() > 64 * 1024 * 1024
        || files.keys().any(|p| {
            p.components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        })
    {
        return Err(invalid("Invalid artifact path or proposal over 64 MiB"));
    }
    let id = uuid::Uuid::new_v4().to_string();
    schedule(Proposal {
        parent: parent.map(|(path, revision)| Parent { path, revision }),
        root,
        room: room.map(String::from),
        folder,
        files,
        id: id.clone(),
        created: Instant::now(),
    })?;
    Ok(id)
}

#[test]
fn approved_copy_never_replaces_an_existing_empty_directory() {
    let root = tempfile::tempdir().unwrap();
    let target = root.path().join("Board");
    fs::create_dir(&target).unwrap();
    let tmp = tempfile::tempdir_in(root.path()).unwrap();
    fs::write(tmp.path().join("new"), "copy").unwrap();
    assert!(finish_dir(tmp, &target).is_err());
    assert!(target.is_dir() && !target.join("new").exists());
    let tmp = tempfile::tempdir_in(root.path()).unwrap();
    fs::write(tmp.path().join("new"), "copy").unwrap();
    let free = root.path().join("Copy");
    finish_dir(tmp, &free).unwrap();
    assert!(free.join("new").is_file());
}
