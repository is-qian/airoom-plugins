use super::*;
use sexpr::Node;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    sync::OnceLock,
};

fn pins(symbol: &Node) -> Vec<String> {
    symbol
        .all("symbol")
        .chain(std::iter::once(symbol))
        .flat_map(|s| s.all("pin"))
        .filter(|p| !p.field("number").is_empty())
        .map(|p| format!("{} {} {}", p.field("number"), p.field("name"), p.val(1)))
        .collect()
}
fn pads(f: &Node) -> Vec<String> {
    f.all("pad")
        .map(|p| {
            let size = p
                .get("size")
                .map_or(String::new(), |s| format!("{}×{}", s.val(1), s.val(2)));
            format!("{} {} {} {} mm", p.val(1), p.val(2), p.val(3), size)
        })
        .collect()
}
fn library(text: &str, origin: &str, rows: &mut Vec<Value>) -> Result<()> {
    let n = Node::parse(text)?;
    match n.tag() {
        "kicad_symbol_lib" => {
            for s in n.all("symbol") {
                rows.push(json!([
                    "symbol",
                    s.val(1),
                    origin,
                    pins(s).join(" · "),
                    s.prop("Footprint"),
                    s.prop("Datasheet"),
                    s.field("extends")
                ]))
            }
        }
        "footprint" | "module" => {
            let models = n
                .all("model")
                .map(|m| m.val(1).rsplit(['/', '\\']).next().unwrap_or(""))
                .collect::<Vec<_>>();
            let courtyard = n
                .children
                .iter()
                .filter(|c| c.field("layer").ends_with(".CrtYd"))
                .count();
            rows.push(json!([
                "footprint",
                n.val(1),
                origin,
                pads(&n).join(" · "),
                models.join(" · "),
                format!("CrtYd ×{courtyard}")
            ]))
        }
        _ => return Err(invalid("Unknown KiCad library")),
    }
    Ok(())
}

fn bundled() -> &'static [(String, PathBuf)] {
    static INDEX: OnceLock<Vec<(String, PathBuf)>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut index = Vec::new();
        if let Some(dir) = cli::runtime("bp-17.3/share/kicad") {
            for (kind, ext) in [("symbols", "kicad_sym"), ("footprints", "kicad_mod")] {
                for lib in fs::read_dir(dir.join(kind)).into_iter().flatten().flatten() {
                    if !lib.file_type().is_ok_and(|t| t.is_dir()) {
                        continue;
                    }
                    for file in fs::read_dir(lib.path()).into_iter().flatten().flatten() {
                        let path = file.path();
                        if path.extension().is_some_and(|v| v == ext)
                            && file.file_type().is_ok_and(|t| t.is_file())
                        {
                            let id = format!(
                                "{}:{}",
                                lib.path().file_stem().unwrap().to_string_lossy(),
                                path.file_stem().unwrap().to_string_lossy()
                            );
                            index.push((id, path))
                        }
                    }
                }
            }
        }
        index.sort();
        index
    })
}

fn evidence(d: &Design) -> Result<Vec<Value>> {
    let mut rows = vec![];
    let mut board = BTreeMap::new();
    let mut duplicate = BTreeSet::new();
    if let Some(file) = &d.board {
        let pcb = Node::parse(&d.files[file])?;
        for f in pcb.all("footprint") {
            let r = f.prop("Reference");
            let key = if r.is_empty() {
                f.all("fp_text")
                    .find(|p| p.val(1) == "reference")
                    .map_or("", |p| p.val(2))
            } else {
                r
            };
            let nums = f
                .all("pad")
                .map(|p| p.val(1))
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect::<BTreeSet<_>>();
            if !nums.is_empty()
                && board
                    .insert(key.to_string(), (f.val(1).to_string(), nums, pads(f)))
                    .is_some()
            {
                duplicate.insert(key.to_string());
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut pages = BTreeSet::new();
    for page in &d.pages {
        let file = page["path"].as_str().unwrap();
        if !pages.insert(file) {
            rows.push(json!([
                "shared sheet",
                file,
                "Instance references require netlist review"
            ]));
            continue;
        }
        let sch = Node::parse(&d.files[Path::new(file)])?;
        let mut defs = BTreeMap::new();
        if let Some(libs) = sch.get("lib_symbols") {
            for lib in libs.all("symbol") {
                defs.insert(lib.val(1), pins(lib));
            }
        }
        let mut positions = BTreeMap::new();
        for s in sch.all("symbol") {
            let r = s.prop("Reference");
            if r.starts_with('#') || s.field("on_board") == "no" {
                continue;
            }
            let mut notes = vec![];
            if r.is_empty()
                || r.contains('?')
                || !seen.insert(r.to_string())
                || duplicate.contains(r)
            {
                notes.push("ambiguous reference")
            }
            if matches!(s.prop("MPN"), "" | "~") {
                notes.push("missing MPN")
            }
            if matches!(s.prop("Datasheet"), "" | "~") {
                notes.push("missing datasheet")
            }
            if let Some(at) = s.get("at") {
                if let Some(prev) = positions.insert((at.val(1), at.val(2)), r) {
                    rows.push(json!(["same origin", r, prev, file]));
                }
            }
            let def = defs
                .get(s.field("lib_id"))
                .map(Vec::as_slice)
                .unwrap_or_default();
            let nums = def
                .iter()
                .filter_map(|p| p.split_once(' ').map(|(n, _)| n.to_string()))
                .collect::<BTreeSet<_>>();
            if nums.is_empty() {
                notes.push("missing symbol pins")
            }
            let mut physical = String::new();
            if let Some((id, numbers, pads)) = board.get(r) {
                if numbers != &nums {
                    notes.push("pin/pad numbers differ")
                }
                if id != s.prop("Footprint") {
                    notes.push("footprint differs")
                }
                physical = format!("{} · {}", id, pads.join(" · "));
            } else {
                notes.push("missing PCB pads")
            }
            rows.push(json!([
                r,
                s.prop("Value"),
                notes.join(", "),
                file,
                s.field("lib_id"),
                s.prop("MPN"),
                s.prop("Datasheet"),
                def.join(" · "),
                physical
            ]));
        }
    }
    for (r, (id, _, _)) in board {
        if !seen.contains(&r) {
            rows.push(json!([r, id, "PCB only"]))
        }
    }
    Ok(rows)
}

pub fn run(d: &Design, action: Action, query: &str) -> Result<Value> {
    if matches!(action, Action::Evidence) {
        return Ok(
            json!({"rows":evidence(d)?,"scope":"Pin and pad evidence only. Verify datasheet pages, multi-unit and shared sheets independently."}),
        );
    }
    let mut rows = vec![];
    for (file, text) in &d.files {
        if file
            .extension()
            .is_some_and(|e| e == "kicad_mod" || e == "kicad_sym")
        {
            library(text, &file.to_string_lossy(), &mut rows)?
        }
    }
    search(rows, query)
}

pub fn search(mut rows: Vec<Value>, query: &str) -> Result<Value> {
    let local = rows.len();
    let term = query.trim().to_lowercase();
    let mut matches = 0;
    if term.chars().count() >= 2 {
        for (id, path) in bundled() {
            if !id.to_lowercase().contains(&term) {
                continue;
            }
            matches += 1;
            if matches <= 60 {
                library(
                    &project::read(path)?,
                    &format!("Backplane · {id}"),
                    &mut rows,
                )?
            }
        }
    }
    if !term.is_empty() {
        rows.retain(|r| r.to_string().to_lowercase().contains(&term))
    }
    Ok(json!({"rows":rows,"local":local,"bundledMatches":matches,"partial":matches>60}))
}
