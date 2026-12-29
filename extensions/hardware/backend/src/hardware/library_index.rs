use super::*;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::{fs, time::UNIX_EPOCH};

pub(super) struct Index {
    db: Connection,
    base: PathBuf,
    persistent: bool,
}

const LIBRARIES: [(&str, &str, &str); 3] = [
    ("symbols", "kicad_sym", "symbol"),
    ("footprints", "kicad_mod", "footprint"),
    ("3dmodels", "step", "step"),
];

fn db_error(e: rusqlite::Error) -> AiRoomError {
    AiRoomError::Other(format!("KiCad index: {e}"))
}

pub(super) fn cache() -> Result<PathBuf> {
    let dir = dirs::cache_dir()
        .ok_or_else(|| invalid("Cache unavailable"))?
        .join("dev.airoom.desktop/components");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

impl Index {
    pub fn open() -> Result<Self> {
        let base = cli::runtime("bp-17.3/share/kicad").unwrap_or_default();
        let disk = cache()
            .and_then(|dir| Connection::open(dir.join("libraries-v1.sqlite")).map_err(db_error));
        disk.and_then(|db| Self::load(db, &base, true))
            .or_else(|_| {
                Self::load(
                    Connection::open_in_memory().map_err(db_error)?,
                    &base,
                    false,
                )
            })
    }

    pub(super) fn load(mut db: Connection, base: &Path, persistent: bool) -> Result<Self> {
        // Directory timestamps suffice because only filenames are cached.
        let mut dirs = vec![];
        if !base.as_os_str().is_empty() {
            for (folder, ext, kind) in LIBRARIES {
                let parent = base.join(folder);
                if !parent.is_dir() || parent.is_symlink() {
                    continue;
                }
                for entry in fs::read_dir(parent)? {
                    let entry = entry?;
                    if !entry.file_type()?.is_dir() {
                        continue;
                    }
                    let modified = entry
                        .metadata()?
                        .modified()?
                        .duration_since(UNIX_EPOCH)
                        .map_err(|_| invalid("Invalid library timestamp"))?
                        .as_nanos();
                    dirs.push((folder, entry.file_name(), modified, ext, kind));
                }
            }
        }
        dirs.sort();
        let mut hash = Sha256::new();
        hash.update(cli::BP);
        for (folder, name, mtime, _, _) in &dirs {
            hash.update(folder);
            hash.update(name.as_encoded_bytes());
            hash.update(mtime.to_le_bytes());
        }
        let fingerprint = format!("{:x}", hash.finalize());
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS library(kind TEXT, id TEXT, file TEXT PRIMARY KEY);
            CREATE INDEX IF NOT EXISTS library_id ON library(kind,id);
            CREATE TABLE IF NOT EXISTS source(stamp TEXT PRIMARY KEY);",
        )
        .map_err(db_error)?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_error)?;
        if !tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM source WHERE stamp=?1)",
                [&fingerprint],
                |r| r.get::<_, bool>(0),
            )
            .map_err(db_error)?
        {
            tx.execute_batch("DELETE FROM library; DELETE FROM source;")
                .map_err(db_error)?;
            let mut add = tx
                .prepare("INSERT INTO library VALUES(?1,?2,?3)")
                .map_err(db_error)?;
            for (folder, name, _, ext, kind) in dirs {
                let dir = Path::new(folder).join(name);
                let lib = dir
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .ok_or_else(sexpr::bad)?;
                for entry in fs::read_dir(base.join(&dir))? {
                    let entry = entry?;
                    let file = dir.join(entry.file_name());
                    if !entry.file_type()?.is_file()
                        || !file
                            .extension()
                            .is_some_and(|x| x.eq_ignore_ascii_case(ext))
                    {
                        continue;
                    }
                    let Some(stem) = file.file_stem().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    add.execute(params![
                        kind,
                        format!("{lib}:{stem}"),
                        file.to_string_lossy()
                    ])
                    .map_err(db_error)?;
                }
            }
            tx.execute("INSERT INTO source VALUES(?1)", [fingerprint])
                .map_err(db_error)?;
        }
        tx.commit().map_err(db_error)?;
        Ok(Self {
            db,
            base: base.to_owned(),
            persistent,
        })
    }

    pub fn stats(&self) -> Result<Value> {
        let mut counts = json!({"persistent":self.persistent,"runtime":cli::BP});
        for (_, _, kind) in LIBRARIES {
            counts[kind] = json!(self
                .db
                .query_row("SELECT count(*) FROM library WHERE kind=?1", [kind], |r| {
                    r.get::<_, usize>(0)
                })
                .map_err(db_error)?);
        }
        Ok(counts)
    }

    pub fn contains(&self, kind: &str, id: &str) -> Result<bool> {
        self.db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM library WHERE kind=?1 AND id=?2)",
                [kind, id],
                |r| r.get(0),
            )
            .map_err(db_error)
    }

    pub fn search(&self, term: &str, rows: &mut Vec<Value>) -> Result<usize> {
        let mut stmt = self
            .db
            .prepare(
                "SELECT kind,id,file FROM library WHERE instr(lower(id),lower(?1))>0
             ORDER BY lower(id)=lower(?1) DESC,id,kind",
            )
            .map_err(db_error)?;
        let mut found = stmt.query([term]).map_err(db_error)?;
        let mut matches = 0;
        while let Some(row) = found.next().map_err(db_error)? {
            matches += 1;
            if matches > 60 {
                continue;
            }
            let kind: String = row.get(0).map_err(db_error)?;
            let id: String = row.get(1).map_err(db_error)?;
            let relative: String = row.get(2).map_err(db_error)?;
            let file = self.base.join(relative);
            if self.base.as_os_str().is_empty()
                || !file.canonicalize()?.starts_with(self.base.canonicalize()?)
            {
                return Err(invalid("External library entry"));
            }
            if kind == "step" {
                rows.push(json!([
                    "step",
                    id,
                    "Backplane",
                    format!("{} bytes", fs::metadata(file)?.len())
                ]));
            } else {
                catalog::library(&project::read(&file)?, &format!("Backplane · {id}"), rows)?;
            }
        }
        Ok(matches)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn index_reopens_and_drops_removed_library() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("3dmodels/Test.3dshapes");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Part.step"), "STEP").unwrap();
        let load = || {
            Index::load(
                Connection::open(tmp.path().join("index")).unwrap(),
                tmp.path(),
                true,
            )
            .unwrap()
        };
        for _ in 0..2 {
            let db = load();
            assert!(db.contains("step", "Test:Part").unwrap());
            assert_eq!(db.search("pArt", &mut vec![]).unwrap(), 1);
            assert_eq!(db.search("%", &mut vec![]).unwrap(), 0);
        }
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(load().stats().unwrap()["step"], 0);
    }
}
