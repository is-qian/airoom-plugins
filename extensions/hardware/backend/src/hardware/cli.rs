use super::*;
use std::{fs, process::Stdio, time::Duration};
use tokio::{process::Command, time::timeout};

pub(super) fn command() -> Result<Command> {
    let exe = if cfg!(windows) {
        "kicad-cli.exe"
    } else {
        "kicad-cli"
    };
    if let Some(path) = std::env::var_os("PATH") {
        if let Some(bin) = std::env::split_paths(&path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(exe))
            .find(|p| p.is_file())
        {
            return Ok(Command::new(bin));
        }
    }
    #[cfg(target_os = "macos")]
    {
        let applications = Path::new("/").join("Applications");
        let user_apps = dirs::home_dir().map(|dir| dir.join("Applications"));
        if let Some(path) = user_apps
            .into_iter()
            .chain([applications])
            .find_map(|apps| app_cli(&apps))
        {
            return Ok(Command::new(path));
        }
        if let Some(path) = runtime("bp-17.3/bin/kicad-cli") {
            return Ok(Command::new(path));
        }
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    if let Some(dir) = dirs::data_local_dir() {
        let prefix = dir.join("dev.airoom.desktop/kicad/usr");
        let bin = prefix.join("bin").join(exe);
        if bin.is_file() {
            let mut cmd = Command::new(bin);
            cmd.env("LD_LIBRARY_PATH", prefix.join("lib/x86_64-linux-gnu"));
            return Ok(cmd);
        }
    }
    Err(invalid("KiCad CLI unavailable"))
}

#[cfg(any(test, target_os = "macos"))]
fn app_cli(applications: &Path) -> Option<PathBuf> {
    ["KiCad/KiCad.app", "KiCad.app"]
        .into_iter()
        .map(|app| applications.join(app).join("Contents/MacOS/kicad-cli"))
        .find(|bin| bin.is_file())
}

#[cfg(test)]
#[test]
fn mac_cli_accepts_nested_and_standalone_bundles() {
    let dir = tempfile::tempdir().unwrap();
    let apps = dir.path().join("Test Applications");
    assert!(app_cli(&apps).is_none());
    for app in ["KiCad.app", "KiCad/KiCad.app"] {
        let bin = apps.join(app).join("Contents/MacOS/kicad-cli");
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        fs::write(&bin, "").unwrap();
        assert_eq!(app_cli(&apps), Some(bin));
    }
}

pub(super) fn utility(name: &str) -> Command {
    #[cfg(target_os = "macos")]
    {
        if name == "python3" {
            if let Some(python) = runtime("ipc-v1/bin/python") {
                return Command::new(python);
            }
        }
        let brew = Path::new("/").join("opt/homebrew/bin").join(name);
        if brew.is_file() {
            return Command::new(brew);
        }
    }
    Command::new(name)
}

pub async fn version() -> Option<String> {
    let mut cmd = command().ok()?;
    let output = timeout(
        Duration::from_secs(4),
        cmd.arg("version").kill_on_drop(true).output(),
    )
    .await
    .ok()?
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (!version.is_empty() && version.len() < 100).then_some(version)
}

pub(super) const BP: &str = "10.99.0-bp.17.3";

pub(super) fn native(d: &Design) -> bool {
    d.files.iter().any(|(key, text)| {
        matches!(
            key.extension().and_then(|x| x.to_str()),
            Some("kicad_pcb" | "kicad_sch")
        ) && text
            .split_whitespace()
            .take(6)
            .collect::<Vec<_>>()
            .windows(2)
            .any(|v| {
                v[0] == "(version"
                    && v[1]
                        .trim_end_matches(')')
                        .parse::<u32>()
                        .is_ok_and(|n| n > 20250114)
            })
    })
}
pub(super) fn for_design(d: &Design, root: &Path) -> Result<Command> {
    if !native(d) {
        return command();
    }
    let mut cmd = Command::new(
        runtime("bp-17.3/bin/kicad-cli").ok_or_else(|| invalid("Backplane KiCad required"))?,
    );
    cmd.env("KICAD_CONFIG_HOME", root.join("config"));
    Ok(cmd)
}
pub async fn run(design: &Design, action: Action, idx: usize) -> Result<Value> {
    execute_report(design, action, idx, None).await
}
pub(super) async fn plot_reference(design: &Design, reference: &str) -> Result<Value> {
    if reference.len() > 128
        || !reference
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    {
        return Err(invalid("Unsupported reference for plotted sheet lookup"));
    }
    execute_report(design, Action::Schematic, 0, Some(reference)).await
}
async fn execute_report(
    design: &Design,
    action: Action,
    mut idx: usize,
    reference: Option<&str>,
) -> Result<Value> {
    if !design.issues.is_empty() {
        return Err(invalid("Incomplete sheet hierarchy"));
    }
    let board = matches!(action, Action::Front | Action::Back | Action::Drc);
    let source = if board {
        &design.board
    } else {
        &design.schematic
    };
    let source = source
        .as_ref()
        .ok_or_else(|| invalid("Missing KiCad input"))?;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let skipped = stage(design, &root.join("input"))?;
    let parity = matches!(action, Action::Drc) && design.schematic.is_some();
    let mut cmd = for_design(design, root)?;
    let mut output = root.join("report");
    match action {
        Action::Front | Action::Back => {
            let layers = if matches!(action, Action::Front) {
                "F.Cu,F.Silkscreen,Edge.Cuts"
            } else {
                "B.Cu,B.Silkscreen,Edge.Cuts"
            };
            cmd.args([
                "pcb",
                "export",
                "svg",
                "--mode-single",
                "--page-size-mode",
                "2",
                "--layers",
                layers,
            ]);
            output.set_extension("svg");
        }
        Action::Schematic => {
            cmd.args(["sch", "export", "svg"]);
        }
        Action::Bom => {
            cmd.args([
                "sch",
                "export",
                "bom",
                "--fields",
                "Reference,Value,Footprint,QUANTITY,DNP,MPN,Manufacturer,LCSC Part",
                "--labels",
                "Refs,Value,Footprint,Qty,DNP,MPN,Manufacturer,LCSC Part",
            ]);
        }
        Action::Netlist | Action::Components | Action::ComponentPins => {
            cmd.args(["sch", "export", "netlist", "--format", "kicadxml"]);
        }
        Action::Erc | Action::Drc => {
            cmd.args(if board {
                ["pcb", "drc"]
            } else {
                ["sch", "erc"]
            })
            .args(["--format", "json", "--severity-all"]);
            if parity {
                cmd.arg("--schematic-parity");
            }
        }
        _ => return Err(invalid("Unsupported KiCad operation")),
    }
    cmd.arg("-o")
        .arg(&output)
        .arg(root.join("input").join(source))
        .current_dir(root)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let status = timeout(Duration::from_secs(30), cmd.status())
        .await
        .map_err(|_| invalid("KiCad timed out"))??;
    if !status.success() {
        return Err(invalid(
            "KiCad failed. Check file compatibility and CLI version",
        ));
    }
    let mut names = vec![];
    if matches!(action, Action::Schematic) {
        let mut files = vec![];
        for entry in fs::read_dir(&output)? {
            let entry = entry?;
            if entry.file_type()?.is_file() && entry.path().extension().is_some_and(|e| e == "svg")
            {
                files.push(entry.path())
            }
        }
        if files.len() != design.pages.len() {
            return Err(invalid("Incomplete schematic export"));
        }
        files.sort_by_key(|p| (p.file_stem() != source.file_stem(), p.clone()));
        names = files
            .iter()
            .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        if let Some(r) = reference {
            let needle = format!(">{r}</text>");
            let mut found = None;
            let mut bytes = 0;
            for (i, file) in files.iter().enumerate() {
                let text = project::read(file)?;
                bytes += text.len();
                if bytes > 64 * 1024 * 1024 {
                    return Err(invalid("SVG lookup exceeds 64 MiB"));
                }
                if text.contains(&needle) && found.replace(i).is_some() {
                    return Err(invalid("Reference printed on multiple SVG pages"));
                }
            }
            idx = found.ok_or_else(|| invalid("No printed reference in SVG. Use map view"))?;
        }
        output = files
            .get(idx)
            .ok_or_else(|| invalid("No such SVG page"))?
            .clone();
    }
    let text = project::read(&output)?;
    match action {
        Action::Bom => report::bom(&text),
        Action::Netlist => report::netlist(&text),
        Action::Components | Action::ComponentPins => {
            Ok(json!({"xml":text,"skippedLibraries":skipped}))
        }
        Action::Erc | Action::Drc => {
            let mut r = report::parse_check(&text, !board, design.pages.len(), parity)?;
            r["skippedLibraries"] = json!(skipped);
            Ok(r)
        }
        _ if text.contains("<svg") => {
            use sha2::{Digest, Sha256};
            // KiCad embeds the export timestamp in the title.
            let mut digest = Sha256::new();
            for line in text
                .lines()
                .filter(|s| !s.starts_with("<title>SVG Image created as "))
            {
                digest.update(line.as_bytes());
                digest.update(b"\n");
            }
            Ok(
                json!({"svg":text,"names":names,"index":idx,"drawing":format!("{:x}",digest.finalize())}),
            )
        }
        _ => Err(invalid("Invalid SVG output")),
    }
}

pub(super) fn library() -> Option<PathBuf> {
    let base = runtime("bp-17.3")?;
    let path = base.join(if cfg!(target_os = "macos") {
        "KiCad.app/Contents/SharedSupport"
    } else {
        "share/kicad"
    });
    path.is_dir().then_some(path)
}

pub(super) fn runtime(relative: &str) -> Option<PathBuf> {
    dirs::data_local_dir()
        .map(|p| p.join("dev.airoom.desktop").join(relative))
        .filter(|p| p.exists())
}

pub(super) fn stage(design: &Design, dir: &Path) -> Result<usize> {
    let mut skipped = 0;
    for (path, text) in &design.files {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap())?;
        let table = match path.file_name().and_then(|n| n.to_str()) {
            Some("sym-lib-table") => Some(("sym", "kicad_sym")),
            Some("fp-lib-table") => Some(("fp", "pretty")),
            _ => None,
        };
        if let Some((kind, ext)) = table {
            // Never forward arbitrary library URIs or plugin options to KiCad.
            let parsed = sexpr::Node::parse(text)?;
            let mut clean = format!("({kind}_lib_table (version 7)");
            for lib in parsed.all("lib") {
                let name = lib.field("name");
                let uri = lib.field("uri");
                if components::project_lib::registered(design, path, lib, ext).is_some() {
                    clean.push_str(&format!(
                        r#"(lib (name "{name}")(type "KiCad")(uri "{uri}")(options "")(descr ""))"#
                    ))
                } else {
                    skipped += 1
                }
            }
            clean.push(')');
            fs::write(target, clean)?;
        } else {
            fs::write(target, text)?
        }
    }
    for (key, bytes) in &design.steps {
        fs::write(dir.join(key), bytes)?;
    }
    Ok(skipped)
}
