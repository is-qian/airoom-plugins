use super::*;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Component,
    sync::LazyLock,
};

const MAX_FILE: u64 = 8 * 1024 * 1024;
const EXTENSIONS: [&str; 3] = ["kicad_pro", "kicad_sch", "kicad_pcb"];

pub fn discover(root: &Path) -> Result<Value> {
    let mut pending = vec![PathBuf::new()];
    let mut projects = BTreeMap::new();
    let mut count = 0;
    let mut partial = false;
    'scan: while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(root.join(&dir)) else {
            partial = true;
            continue;
        };
        for item in entries {
            count += 1;
            if count > 30000 || projects.len() >= 500 {
                partial = true;
                break 'scan;
            }
            let Ok(entry) = item else {
                partial = true;
                continue;
            };
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if name.starts_with(['.', '~']) || name.contains('\\') {
                continue;
            }
            let rel = dir.join(&name);
            let Ok(kind) = entry.file_type() else {
                partial = true;
                continue;
            };
            if kind.is_dir()
                && !matches!(name.as_str(), "node_modules" | "target" | "dist" | "build")
                && !name.ends_with("-backups")
            {
                pending.push(rel);
            } else if kind.is_file() {
                if let Some(rank) = EXTENSIONS
                    .iter()
                    .position(|s| rel.extension().is_some_and(|e| e == *s))
                {
                    let key = rel.with_extension("");
                    let value = (rank, rel.to_string_lossy().replace('\\', "/"));
                    let slot = projects.entry(key).or_insert_with(|| value.clone());
                    if rank < slot.0 {
                        *slot = value;
                    }
                }
            }
        }
    }
    let projects = projects.into_values().map(|(_, s)| s).collect::<Vec<_>>();
    let versions = revision::history(root, &projects);
    Ok(json!({"projects":projects,"versions":versions,"partial":partial}))
}

fn validate(path: &Path) -> Result<()> {
    let s = path.to_string_lossy();
    if s.len() > 1024
        || s.contains(['\\', ':', '$', '%'])
        || s.chars().any(char::is_control)
        || path
            .components()
            .any(|p| !matches!(p, Component::Normal(_)))
    {
        return Err(invalid("Unsupported or external KiCad path"));
    }
    Ok(())
}

pub fn read(path: &Path) -> Result<String> {
    let file = fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(invalid("Expected a regular file"));
    }
    let mut text = String::new();
    file.take(MAX_FILE + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_FILE {
        return Err(invalid("KiCad file exceeds 8 MiB"));
    }
    Ok(text)
}

pub(super) static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"[()]|"(?:[^"\\]|\\(?s:.))*"|[^\s()"]+"#).unwrap());

// Only direct sheet properties are dependencies. Library symbols and quoted text can contain lookalikes.
fn children(text: &str) -> Result<Vec<(String, String)>> {
    let mut stack: Vec<Vec<&str>> = Vec::new();
    let mut sheets = vec![];
    let mut name = String::new();
    let mut file = None;
    let mut done = false;
    let mut end = 0;
    let bad = || invalid("Invalid schematic or sheet reference");
    for m in TOKEN.find_iter(text) {
        if done || !text[end..m.start()].trim().is_empty() {
            return Err(bad());
        }
        end = m.end();
        match m.as_str() {
            "(" if stack.len() < 96 => stack.push(Vec::new()),
            "(" => return Err(bad()),
            ")" => {
                let values = stack.pop().ok_or_else(bad)?;
                let tag = *values.first().ok_or_else(bad)?;
                match stack.len() {
                    0 if tag == "kicad_sch" => done = true,
                    0 => return Err(bad()),
                    1 if tag == "sheet" => {
                        sheets.push((std::mem::take(&mut name), file.take().ok_or_else(bad)?));
                        if sheets.len() > 128 {
                            return Err(bad());
                        }
                    }
                    2 if stack[1].first() == Some(&"sheet") && tag == "property" => {
                        let key = values
                            .get(1)
                            .ok_or_else(bad)?
                            .replace(' ', "")
                            .to_ascii_lowercase();
                        let value = values.get(2).ok_or_else(bad)?.to_string();
                        match key.as_str() {
                            "sheetname" if value.len() > 1024 => return Err(bad()),
                            "sheetname" => name = value,
                            "sheetfile" => {
                                if file.is_some() || !value.ends_with(".kicad_sch") {
                                    return Err(bad());
                                }
                                validate(Path::new(&value))?;
                                file = Some(value);
                            }
                            _ => (),
                        }
                    }
                    _ => (),
                }
            }
            s => {
                let form = stack.last_mut().ok_or_else(bad)?;
                if form.len() < 3 {
                    form.push(
                        s.strip_prefix('"')
                            .and_then(|v| v.strip_suffix('"'))
                            .unwrap_or(s),
                    );
                }
            }
        }
    }
    if !done || !text[end..].trim().is_empty() {
        return Err(bad());
    }
    Ok(sheets)
}

pub struct Design {
    pub files: BTreeMap<PathBuf, String>,
    pub steps: BTreeMap<PathBuf, Vec<u8>>,
    dependencies: BTreeMap<PathBuf, Vec<(String, String)>>,
    pub pages: Vec<Value>,
    pub board: Option<PathBuf>,
    pub schematic: Option<PathBuf>,
    pub revision: String,
    pub issues: Vec<String>,
    pub blueprint: Option<PathBuf>,
}

impl Design {
    pub(super) fn load(&mut self, root: &Path, path: &Path) -> Result<bool> {
        if self.files.contains_key(path) {
            return Ok(true);
        }
        validate(path)?;
        let mut target = root.to_owned();
        for part in path.components() {
            target.push(part);
            match target.symlink_metadata() {
                Ok(m) if m.is_symlink() => {
                    return Err(invalid("Linked design paths are unsupported"))
                }
                Ok(_) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Err(e) => return Err(e.into()),
            }
        }
        if !target.is_file() || !target.canonicalize()?.starts_with(root) {
            return Err(invalid("Invalid design path"));
        }
        if path.extension().is_some_and(|ext| ext == "step") {
            let mut bytes = Vec::new();
            fs::File::open(target)?
                .take(MAX_FILE + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() as u64 > MAX_FILE
                || self.steps.values().map(Vec::len).sum::<usize>() + bytes.len() > 24 * 1024 * 1024
            {
                return Err(invalid("STEP exceeds 8 MiB per file or 24 MiB total"));
            }
            self.steps.insert(path.to_owned(), bytes);
            return Ok(true);
        }
        let text = read(&target)?;
        if self.files.values().map(String::len).sum::<usize>() + text.len() > 32 * 1024 * 1024 {
            return Err(invalid("Project exceeds 32 MiB"));
        }
        self.files.insert(path.to_owned(), text);
        Ok(true)
    }
    fn visit(
        &mut self,
        root: &Path,
        path: PathBuf,
        name: String,
        active: &mut BTreeSet<PathBuf>,
    ) -> Result<()> {
        if self.pages.len() + self.issues.len() >= 128 || active.len() >= 24 {
            return Err(invalid("Too many sheets"));
        }
        if !active.insert(path.clone()) {
            self.issues.push(format!("Cycle: {}", path.display()));
            return Ok(());
        }
        if self.load(root, &path)? {
            self.pages.push(json!({"path":path,"name":name}));
            if !self.dependencies.contains_key(&path) {
                self.dependencies
                    .insert(path.clone(), children(&self.files[&path])?);
            }
            for (label, child) in self.dependencies[&path].clone() {
                self.visit(root, path.with_file_name(child), label, active)?;
            }
        } else {
            self.issues.push(format!("Missing: {}", path.display()));
        }
        active.remove(&path);
        Ok(())
    }
    pub fn open(root: &Path, path: &str) -> Result<Self> {
        let path = Path::new(path);
        validate(path)?;
        if !EXTENSIONS
            .iter()
            .any(|s| path.extension().is_some_and(|e| e == *s))
        {
            return Err(invalid("Select a KiCad project, schematic or PCB"));
        }
        let mut d = Self {
            files: BTreeMap::new(),
            steps: BTreeMap::new(),
            dependencies: BTreeMap::new(),
            pages: vec![],
            board: None,
            schematic: None,
            revision: String::new(),
            issues: vec![],
            blueprint: None,
        };
        if !d.load(root, path)? {
            return Err(invalid("Design no longer exists"));
        }
        for ext in ["kicad_pro", "kicad_dru"] {
            d.load(root, &path.with_extension(ext))?;
        }
        let board = path.with_extension("kicad_pcb");
        if d.load(root, &board)? {
            d.load(root, &path.with_extension("factory.json"))?;
            d.load(root, &path.with_file_name("placement.csv"))?;
            d.board = Some(board)
        }
        let sch = path.with_extension("kicad_sch");
        if d.load(root, &sch)? {
            d.visit(root, sch.clone(), String::new(), &mut BTreeSet::new())?;
            d.schematic = Some(sch);
        }
        if d.board.is_none() && d.schematic.is_none() {
            return Err(invalid("No matching schematic or PCB"));
        }
        let plan = path.with_extension("airoom.json");
        if d.load(root, &plan)? {
            d.blueprint = Some(plan.clone());
        }
        revision::include_libraries(root, path.parent().unwrap(), &mut d)?;
        d.revision = d.fingerprint(Path::new(""));
        Ok(d)
    }
    pub(super) fn fingerprint(&self, prefix: &Path) -> String {
        self.relocated_fingerprint(Path::new(""), prefix)
    }
    pub(super) fn relocated_fingerprint(&self, base: &Path, prefix: &Path) -> String {
        let mut hash = Sha256::new();
        for (key, value) in &self.files {
            hash.update(
                prefix
                    .join(key.strip_prefix(base).unwrap_or(key))
                    .as_os_str()
                    .as_encoded_bytes(),
            );
            hash.update([0]);
            hash.update(Sha256::digest(value.as_bytes()));
        }
        for (key, bytes) in &self.steps {
            hash.update(
                prefix
                    .join(key.strip_prefix(base).unwrap_or(key))
                    .as_os_str()
                    .as_encoded_bytes(),
            );
            hash.update([0]);
            hash.update(Sha256::digest(bytes));
        }
        format!("{:x}", hash.finalize())
    }
}
