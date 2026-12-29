use super::*;
use sha2::{Digest, Sha256};
use std::{fs, process::Stdio, time::Duration};
use tokio::process::Command;

const WHEEL: &str = "https://files.pythonhosted.org/packages/47/be/9be36eb493d6a8eef8b8e73957e83d75f064b97d6abb1dcdfb3537b4f056/easyeda2kicad-1.0.1-py3-none-any.whl";
const SHA: &str = "b5a460650c5dd0af35a70658f433f63355fdbdf2c2b9e3bc411bc11ea98d06ed";

pub(super) fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

pub(in crate::hardware) fn valid_id(code: &str) -> bool {
    (2..=11).contains(&code.len())
        && code.starts_with('C')
        && !code.starts_with("C0")
        && code[1..].bytes().all(|b| b.is_ascii_digit())
}

pub(in crate::hardware) fn asset(file: &str) -> bool {
    file.strip_prefix("LCSC_")
        .and_then(|s| {
            s.strip_suffix(".step")
                .or_else(|| s.strip_suffix(".source.json"))
        })
        .is_some_and(valid_id)
}

async fn execute(dir: &Path, cmd: &mut Command, error: &str) -> Result<()> {
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    unsafe {
        cmd.pre_exec(|| {
            for (key, max) in [(libc::RLIMIT_FSIZE, 8u64 << 20), (libc::RLIMIT_CPU, 20)] {
                let limit = libc::rlimit {
                    rlim_cur: max as _,
                    rlim_max: max as _,
                };
                if libc::setrlimit(key, &limit) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    if !matches!(tokio::time::timeout(Duration::from_secs(26),cmd.status()).await,Ok(Ok(s)) if s.success())
    {
        return Err(invalid(error));
    }
    Ok(())
}

async fn download(dir: &Path, url: &str, file: &str, limit: &str) -> Result<()> {
    execute(
        dir,
        Command::new("curl").args([
            "-q",
            "--fail",
            "--silent",
            "--proto",
            "=https",
            "--max-time",
            "22",
            "--max-filesize",
            limit,
            "-o",
            file,
            url,
        ]),
        "Download failed. Check curl, network and LCSC number",
    )
    .await
}

async fn converter(dir: &Path, offline: bool) -> Result<()> {
    let cache = library_index::cache()?.join(SHA);
    if cache
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 1048576)
    {
        let bytes = fs::read(&cache)?;
        if digest(&bytes) == SHA {
            fs::write(dir.join("converter.whl"), bytes)?;
            return Ok(());
        }
    }
    if offline {
        return Err(invalid("Offline import needs the verified easyeda2kicad 1.0.1 cache. Run an online preview first"));
    }
    download(dir, WHEEL, "converter.whl", "1048576").await?;
    let bytes = fs::read(dir.join("converter.whl"))?;
    if digest(&bytes) != SHA {
        return Err(invalid("Unexpected easyeda2kicad wheel digest"));
    }
    let tmp = tempfile::NamedTempFile::new_in(library_index::cache()?)?;
    fs::write(tmp.path(), bytes)?;
    tmp.persist(cache).map_err(|e| e.error)?;
    Ok(())
}

fn source(text: &str, code: &str) -> Result<()> {
    if text.len() > 2 * 1024 * 1024 {
        return Err(invalid("EasyEDA record exceeds 2 MiB"));
    }
    let v: Value = serde_json::from_str(text)?;
    let r = &v["result"];
    if v["success"] != true
        || r["lcsc"]["number"] != code
        || r["szlcsc"]["number"].as_str().is_some_and(|n| n != code)
        || !r["dataStr"]["shape"].is_array()
        || !r["packageDetail"]["dataStr"]["shape"].is_array()
    {
        return Err(invalid("Missing symbol, package or mismatched LCSC number"));
    }
    Ok(())
}

pub(super) fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 160
        && !s.starts_with('.')
        && s.chars()
            .all(|c| c.is_alphanumeric() || "._+-()".contains(c))
}

fn inspect(code: Option<&str>, lib: &str, symbol: &str, module: &str, step: bool) -> Result<Value> {
    let syms = Node::parse(symbol)?;
    let fp = Node::parse(module)?;
    let s = syms.get("symbol").ok_or_else(sexpr::bad)?;
    let name = fp
        .val(1)
        .strip_prefix("easyeda2kicad:")
        .unwrap_or(fp.val(1));
    let path = format!("${{KIPRJMOD}}/{lib}.step");
    if syms.tag() != "kicad_symbol_lib"
        || syms.all("symbol").count() != 1
        || !matches!(fp.tag(), "module" | "footprint")
        || !safe_name(name)
        || !safe_name(s.val(1))
        || code.is_some_and(|c| s.prop("LCSC Part") != c)
        || s.get("extends").is_some()
        || s.prop("Footprint") != format!("{lib}:{name}")
        || fp.all("model").count() != usize::from(step)
        || fp.all("model").any(|m| m.val(1) != path)
    {
        return Err(invalid(
            "Unexpected symbol, footprint, model path or LCSC identity",
        ));
    }
    let mut pins = BTreeMap::new();
    for p in s
        .all("symbol")
        .chain(std::iter::once(s))
        .flat_map(|u| u.all("pin"))
    {
        let num = p.field("number");
        if num.is_empty() || pins.insert(num, p.field("name")).is_some() {
            return Err(invalid(
                "Unnumbered or repeated symbol pin. Review in KiCad",
            ));
        }
    }
    let pads = fp
        .all("pad")
        .map(|p| p.val(1))
        .filter(|v| !v.is_empty())
        .collect::<BTreeSet<_>>();
    if pins.is_empty() || pins.keys().copied().ne(pads.iter().copied()) {
        return Err(invalid("Pin and pad numbers differ. Import blocked"));
    }
    Ok(
        json!({"code":code,"symbol":format!("{lib}:{}",s.val(1)),"footprint":s.prop("Footprint"),
        "manufacturer":s.prop("Manufacturer"),"mpn":s.prop("MPN"),"datasheet":s.prop("Datasheet"),
        "pins":pins,"pads":fp.all("pad").count(),"step":step}),
    )
}

async fn plot(dir: &Path, kind: &str, input: &str) -> Result<Vec<String>> {
    let mut cmd = if let Some(bin) = cli::runtime("bp-17.3/bin/kicad-cli") {
        Command::new(bin)
    } else {
        cli::command()?
    };
    let output = dir.join(kind);
    fs::create_dir(&output)?;
    cmd.env("KICAD_CONFIG_HOME", dir.join("config"))
        .args([kind, "export", "svg", "-o", kind]);
    if kind == "fp" {
        cmd.args(["--layers", "F.Cu,B.Cu,F.Silkscreen,F.Fab", "--spn"]);
    }
    execute(
        dir,
        cmd.arg(input),
        "KiCad could not read the converted library",
    )
    .await?;
    let mut paths = fs::read_dir(output)?
        .map(|e| e.map(|f| f.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    paths.sort();
    if paths.is_empty() || paths.len() > 16 {
        return Err(invalid("Missing or oversized KiCad preview"));
    }
    let mut pages = vec![];
    let mut total = 0;
    for file in paths {
        let svg = project::read(&file)?;
        total += svg.len();
        if total > 4 * 1024 * 1024 || !svg.contains("<svg") {
            return Err(invalid("Invalid or oversized SVG preview"));
        }
        pages.push(svg);
    }
    Ok(pages)
}

fn table(previous: Option<&String>, kind: &str, lib: &str, ext: &str) -> Result<String> {
    let tag = format!("{kind}_lib_table");
    let mut text = format!("({tag} (version 7)");
    if let Some(prev) = previous {
        let parsed = Node::parse(prev)?;
        if parsed.tag() != tag
            || parsed
                .all("lib")
                .any(|e| e.field("name").eq_ignore_ascii_case(lib))
        {
            return Err(invalid(
                "Invalid library table or library already registered",
            ));
        }
        text = prev
            .trim_end()
            .strip_suffix(')')
            .ok_or_else(sexpr::bad)?
            .to_owned();
    }
    Ok(format!(
        r#"{text}
  (lib (name "{lib}")(type "KiCad")(uri "${{KIPRJMOD}}/{lib}.{ext}")(options "")(descr ""))
)"#
    ))
}

async fn model(dir: &Path, lib: &str) -> Result<(String, Vec<u8>)> {
    let uuid = project::read(&dir.join("model.id"))?;
    if uuid.len() != 32 || !uuid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("Invalid model ID"));
    }
    let url = format!("https://modules.easyeda.com/qAxj6KHrDKw4blvCG8QJPs7Y/{uuid}");
    let file = format!("{lib}.step");
    download(dir, &url, &file, "8388608").await?;
    let bytes = fs::read(dir.join(file))?;
    let text = String::from_utf8_lossy(&bytes);
    if !text.starts_with("ISO-10303-21;")
        || !text.trim_end().ends_with("END-ISO-10303-21;")
        || !text.contains("DATA;")
    {
        return Err(invalid("Missing STEP exchange structure"));
    }
    Ok((url, bytes))
}

pub(in crate::hardware) async fn run(
    root: PathBuf,
    room: Option<&str>,
    req: Request,
    agent: bool,
) -> Result<Value> {
    if agent {
        return Err(invalid("Only the user can import library data"));
    }
    let plan = req.plan.ok_or_else(sexpr::bad)?;
    let mode = plan
        .get("mode")
        .map(|v| v.as_str().unwrap_or(""))
        .unwrap_or("lcsc");
    let code = plan["lcsc"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    let lib = match mode {
        "lcsc" if valid_id(&code) => format!("LCSC_{code}"),
        "lcsc" => return Err(invalid("Supply an LCSC number such as C25804")),
        "custom" | "register" | "unregister" => {
            let name = plan["library"].as_str().unwrap_or("");
            if name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
                || name.to_ascii_uppercase().starts_with("LCSC_")
            {
                return Err(invalid("Use a project library name with letters, numbers, _ or - outside the reserved LCSC_ prefix"));
            }
            name.to_owned()
        }
        _ => return Err(invalid("Unknown library action")),
    };
    let manage = matches!(mode, "register" | "unregister");
    if manage && req.path.is_empty() {
        return Err(invalid("Select a project first"));
    }
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let mut design = if req.path.is_empty() {
        if req.revision.is_some() {
            return Err(invalid("Select a project first"));
        }
        None
    } else {
        let d = snapshot(root.clone(), req.path.clone()).await?;
        if Some(&d.revision) != req.revision.as_ref() || !d.issues.is_empty() {
            return Err(invalid("Refresh the complete project before importing"));
        }
        let prefix = Path::new(&req.path).parent().unwrap();
        if !manage
            && d.files
                .keys()
                .filter_map(|p| p.strip_prefix(prefix).ok())
                .any(|p| {
                    p.to_string_lossy()
                        .to_ascii_lowercase()
                        .starts_with(&format!("{}.", lib.to_ascii_lowercase()))
                })
        {
            return Err(invalid("Library already exists in this project"));
        }
        Some(d)
    };
    let mut files = BTreeMap::<PathBuf, Vec<u8>>::new();
    let mut report =
        json!({"mode":mode,"library":lib,"convertedAt":chrono::Utc::now().to_rfc3339()});
    let mut symbols = vec![];
    let mut footprints = vec![];
    if !manage {
        let (sym, fp, step) = if mode == "custom" {
            let definition = |key: &str| {
                plan[key]
                    .as_str()
                    .filter(|text| text.len() <= 1024 * 1024)
                    .map(String::from)
                    .ok_or_else(|| {
                        invalid(
                            "Supply one KiCad symbol library and one footprint, up to 1 MiB each",
                        )
                    })
            };
            (definition("symbol")?, definition("footprint")?, None)
        } else {
            let url = format!("https://easyeda.com/api/products/{code}/components");
            let offline = plan.get("record").is_some();
            let text = if offline {
                plan["record"].as_str().ok_or_else(sexpr::bad)?.to_owned()
            } else {
                download(dir, &url, "source.json", "2097152").await?;
                project::read(&dir.join("source.json"))?
            };
            source(&text, &code)?;
            if offline {
                fs::write(dir.join("source.json"), &text)?;
            }
            converter(dir, offline).await?;
            execute(
                dir,
                cli::utility("python3").args(["-I", "-S", "-c", include_str!("easyeda.py"), &code]),
                "Conversion failed. Check Python 3, package data and symbol identity",
            )
            .await?;
            let step = if !offline && plan["step"] == true {
                model(dir, &lib).await.ok()
            } else {
                None
            };
            report["source"] = if offline { json!("local") } else { json!(url) };
            report["sourceSha256"] = json!(digest(text.as_bytes()));
            report["converter"] = json!({"name":"easyeda2kicad","version":"1.0.1","sha256":SHA});
            let sym = project::read(&dir.join(format!("{lib}.kicad_sym")))?;
            let fp = project::read(&dir.join(if step.is_some() {
                "with-model.kicad_mod"
            } else {
                "part.kicad_mod"
            }))?;
            (sym, fp, step)
        };
        let symfile = format!("{lib}.kicad_sym");
        let pretty = format!("{lib}.pretty");
        let info = inspect(
            (mode == "lcsc").then_some(code.as_str()),
            &lib,
            &sym,
            &fp,
            step.is_some(),
        )?;
        report
            .as_object_mut()
            .unwrap()
            .extend(info.as_object().unwrap().clone());
        fs::write(dir.join(&symfile), &sym)?;
        let name = report["footprint"]
            .as_str()
            .unwrap()
            .split_once(':')
            .unwrap()
            .1;
        let file = format!("{pretty}/{name}.kicad_mod");
        fs::create_dir(dir.join(&pretty))?;
        fs::write(dir.join(&file), &fp)?;
        symbols = plot(dir, "sym", &symfile).await?;
        footprints = plot(dir, "fp", &pretty).await?;
        report["symbolSha256"] = json!(digest(sym.as_bytes()));
        report["footprintSha256"] = json!(digest(fp.as_bytes()));

        files.insert(symfile.into(), sym.into_bytes());
        files.insert(file.into(), fp.into_bytes());
        if let Some((url, model)) = step {
            report["stepSource"] = json!(url);
            report["stepSha256"] = json!(digest(&model));
            files.insert(format!("{lib}.step").into(), model);
        }
        if mode == "lcsc" {
            files.insert(
                format!("{lib}.source.json").into(),
                serde_json::to_vec_pretty(&report)?,
            );
        }
    }
    let path = Path::new(&req.path);
    let base = path.parent().unwrap_or(Path::new(""));
    for (kind, ext) in [("sym", "kicad_sym"), ("fp", "pretty")] {
        let key = format!("{kind}-lib-table");
        let prev = design
            .as_mut()
            .and_then(|d| d.files.remove(&base.join(&key)));
        let next = if mode == "unregister" {
            unregister(prev.as_deref().ok_or_else(sexpr::bad)?, kind, &lib, ext)?
        } else {
            if mode == "register" {
                let local = base.join(format!("{lib}.{ext}"));
                if !design
                    .as_ref()
                    .is_some_and(|d| d.files.keys().any(|k| k.starts_with(&local)))
                {
                    return Err(invalid(
                        "Both project symbol and footprint libraries must exist",
                    ));
                }
            }
            table(prev.as_ref(), kind, &lib, ext)?
        };
        files.insert(key.into(), next.into_bytes());
    }
    let mut folder = format!("hw-lib-{}", if mode == "lcsc" { &code } else { &lib });
    let mut parent = None;
    if let Some(d) = design {
        folder = format!(
            "hw-v-{}-{}",
            chrono::Utc::now().format("%Y%m%d-%H%M%S"),
            &uuid::Uuid::new_v4().to_string()[..8]
        );
        for (key, data) in d.steps {
            let rel = key
                .strip_prefix(base)
                .map_err(|_| invalid("External model"))?;
            if files.insert(rel.to_owned(), data).is_some() {
                return Err(invalid("Model already exists"));
            }
        }
        for (key, data) in d.files {
            let rel = key
                .strip_prefix(base)
                .map_err(|_| invalid("External dependency"))?;
            if files.insert(rel.to_owned(), data.into_bytes()).is_some() {
                return Err(invalid("Library file conflict"));
            }
        }
        let stage = dir.join("project");
        for (rel, bytes) in &files {
            let p = stage.join(rel);
            fs::create_dir_all(p.parent().unwrap())?;
            fs::write(p, bytes)?;
        }
        let file = path.file_name().unwrap().to_str().unwrap();
        let saved = Design::open(&stage, file)?;
        if saved.files.len() + saved.steps.len() != files.len() || !saved.issues.is_empty() {
            return Err(invalid("Incomplete project library copy"));
        }
        project_lib::Libraries::read(&saved)?;
        if mode == "unregister" && used(&saved, &lib)? {
            return Err(invalid("Project still uses this library"));
        }
        let project = format!("{folder}/{file}");
        files.insert("airoom-version.json".into(),serde_json::to_vec_pretty(&json!({"project":project,"parent":req.path,"baseRevision":d.revision,"revision":saved.fingerprint(Path::new(&folder)),"created":report["convertedAt"],"note":format!("{mode} · {lib}"),"edit":null}))?);
        report["project"] = json!(project);
        parent = Some((req.path, d.revision));
    }
    if root.join(&folder).symlink_metadata().is_ok() {
        return Err(invalid("Destination already exists. No files replaced"));
    }
    report["folder"] = json!(folder);
    report["proposal"] = json!(proposal::stage(root, room, parent, folder, files)?);
    report["symbols"] = json!(symbols);
    report["footprints"] = json!(footprints);
    Ok(report)
}

fn used(d: &Design, lib: &str) -> Result<bool> {
    let prefix = format!("{lib}:");
    for key in d
        .pages
        .iter()
        .filter_map(|p| p["path"].as_str().map(Path::new))
        .chain(d.board.as_deref())
    {
        let design = Node::parse(&d.files[key])?;
        if design.all("symbol").any(|s| {
            s.field("lib_id").starts_with(&prefix) || s.prop("Footprint").starts_with(&prefix)
        }) || design
            .all("footprint")
            .any(|f| f.val(1).starts_with(&prefix))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn unregister(text: &str, kind: &str, lib: &str, ext: &str) -> Result<String> {
    let parsed = Node::parse(text)?;
    let mut found = parsed
        .children
        .iter()
        .enumerate()
        .filter(|(_, n)| n.tag() == "lib" && n.field("name") == lib);
    let (index, entry) = found
        .next()
        .ok_or_else(|| invalid("Library not registered"))?;
    if found.next().is_some()
        || parsed.tag() != format!("{kind}_lib_table")
        || entry.field("uri") != format!("${{KIPRJMOD}}/{lib}.{ext}")
    {
        return Err(invalid("Ambiguous or external registration"));
    }
    let (mut depth, mut child, mut start) = (0, 0, 0);
    for token in project::TOKEN.find_iter(text) {
        match token.as_str() {
            "(" => {
                if depth == 1 {
                    start = token.start()
                }
                depth += 1;
            }
            ")" => {
                depth -= 1;
                if depth == 1 {
                    if child == index {
                        return Ok(format!("{}{}", &text[..start], &text[token.end()..]));
                    }
                    child += 1;
                }
            }
            _ => {}
        }
    }
    Err(sexpr::bad())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_id_and_pin_map_must_agree() {
        for invalid in ["C", "C01", "c123", "C123/4", "C1.step", "C１２"] {
            assert!(!valid_id(invalid));
        }
        let sym = r#"(kicad_symbol_lib (symbol "R" (property "LCSC Part" "C1")(property "Footprint" "LCSC_C1:R")(symbol "R_1_1" (pin passive (number "1")))))"#;
        let fp = r#"(footprint "R" (pad "1"))"#;
        assert!(inspect(Some("C1"), "LCSC_C1", sym, fp, false).is_ok());
        assert!(inspect(Some("C2"), "LCSC_C1", sym, fp, false).is_err());
        assert!(inspect(Some("C1"), "LCSC_C1", sym, &fp.replace('1', "2"), false).is_err());
        assert!(inspect(Some("C1"), "LCSC_C1", sym, fp, true).is_err());
    }

    #[test]
    fn removing_one_registration_preserves_other_entries() {
        let a = table(None, "fp", "Contacts", "pretty").unwrap();
        let both = table(Some(&a), "fp", "Other", "pretty").unwrap();
        assert!(table(Some(&both), "fp", "OTHER", "pretty").is_err());
        let result = unregister(&both, "fp", "Contacts", "pretty").unwrap();
        let parsed = Node::parse(&result).unwrap();
        assert_eq!(parsed.all("lib").count(), 1);
        assert_eq!(parsed.get("lib").unwrap().field("name"), "Other");
        assert!(unregister(&both, "sym", "Contacts", "kicad_sym").is_err());
    }
}
