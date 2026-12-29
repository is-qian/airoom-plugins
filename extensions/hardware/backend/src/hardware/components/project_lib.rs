use super::*;

#[derive(Default)]
pub(super) struct Libraries {
    symbols: BTreeMap<String, BTreeMap<String, String>>,
    footprints: BTreeSet<String>,
    names: BTreeSet<(String, String)>,
}

pub(in crate::hardware) fn registered<'a>(
    d: &Design,
    table: &Path,
    lib: &Node<'a>,
    ext: &str,
) -> Option<&'a str> {
    let file = lib.field("uri").strip_prefix("${KIPRJMOD}/")?;
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_alphanumeric() || " ._+-".contains(c))
    };
    (lib.field("type") == "KiCad"
        && lib.get("disabled").is_none()
        && valid(lib.field("name"))
        && valid(file)
        && file.ends_with(&format!(".{ext}"))
        && d.files
            .keys()
            .any(|k| k.starts_with(table.with_file_name(file))))
    .then_some(file)
}

impl Libraries {
    pub(super) fn read(d: &Design) -> Result<Self> {
        let mut out = Self::default();
        let base = d
            .schematic
            .as_ref()
            .or(d.board.as_ref())
            .ok_or_else(sexpr::bad)?;
        for (kind, ext) in [("sym", "kicad_sym"), ("fp", "pretty")] {
            let table = base.with_file_name(format!("{kind}-lib-table"));
            let Some(text) = d.files.get(&table) else {
                continue;
            };
            let entries = Node::parse(text)?;
            for lib in entries.all("lib") {
                let Some(file) = registered(d, &table, lib, ext) else {
                    continue;
                };
                let name = lib.field("name");
                if lcsc::asset(&format!("{name}.source.json")) && file != format!("{name}.{ext}") {
                    return Err(invalid("Unexpected imported library alias"));
                }
                if !out.names.insert((kind.into(), name.into())) {
                    return Err(invalid("Ambiguous project library nickname"));
                }
                let key = table.with_file_name(file);
                if kind == "sym" {
                    let data = Node::parse(&d.files[&key])?;
                    for s in data.all("symbol") {
                        let id = format!("{name}:{}", s.val(1));
                        let fields = ["MPN", "Manufacturer", "LCSC Part", "Datasheet", "Footprint"]
                            .into_iter()
                            .filter_map(|k| {
                                let value = known(s.prop(k));
                                (!value.is_empty()
                                    && value.len() <= 512
                                    && !value.contains('\\')
                                    && !value.chars().any(char::is_control))
                                .then(|| (k.to_owned(), value.to_owned()))
                            })
                            .collect();
                        if out.symbols.insert(id, fields).is_some() {
                            return Err(invalid("Duplicate project symbol"));
                        }
                    }
                } else {
                    for path in d.files.keys().filter(|k| k.parent() == Some(&key)) {
                        if let Some(stem) = path.file_stem().and_then(|n| n.to_str()) {
                            out.footprints.insert(format!("{name}:{stem}"));
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    pub(super) fn origin(
        &self,
        kind: &str,
        id: &str,
        db: &library_index::Index,
    ) -> Result<&'static str> {
        if (kind == "symbol" && self.symbols.contains_key(id))
            || (kind == "footprint" && self.footprints.contains(id))
        {
            return Ok("project");
        }
        if let Some((lib, _)) = id.split_once(':') {
            let key = if kind == "symbol" { "sym" } else { "fp" };
            if self.names.contains(&(key.to_owned(), lib.to_owned())) {
                return Ok("missing");
            }
        }
        Ok(if db.contains(kind, id)? {
            "standard"
        } else {
            "missing"
        })
    }
}

fn manifest(d: &Design, lib: &str) -> Result<Value> {
    let file = d
        .board
        .as_ref()
        .or(d.schematic.as_ref())
        .ok_or_else(sexpr::bad)?;
    let get = |s: &str| {
        d.files
            .get(&file.with_file_name(s))
            .ok_or_else(|| invalid("Missing imported library or source record"))
    };
    let raw = get(&format!("{lib}.source.json"))?;
    let record: Value = serde_json::from_str(raw)?;
    let code = lib.strip_prefix("LCSC_").ok_or_else(sexpr::bad)?;
    let name = record["footprint"]
        .as_str()
        .and_then(|id| id.strip_prefix(&format!("{lib}:")))
        .filter(|s| lcsc::safe_name(s))
        .ok_or_else(sexpr::bad)?;
    let sym = get(&format!("{lib}.kicad_sym"))?;
    let fp = d
        .files
        .get(
            &file
                .with_file_name(format!("{lib}.pretty"))
                .join(format!("{name}.kicad_mod")),
        )
        .ok_or_else(sexpr::bad)?;
    if record["code"] != code
        || record["symbolSha256"] != lcsc::digest(sym.as_bytes())
        || record["footprintSha256"] != lcsc::digest(fp.as_bytes())
    {
        return Err(invalid(
            "Imported symbol or footprint differs from its source record",
        ));
    }
    Ok(record)
}

pub(in crate::hardware) fn inherit(d: &Design, plan: &mut Value) -> Result<()> {
    let mut libs = None;
    let mut records = BTreeMap::new();
    for op in plan["schematic"].as_array_mut().into_iter().flatten() {
        for item in op
            .get_mut("add")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let Some(sym) = item.get_mut("symbol").and_then(Value::as_object_mut) else {
                continue;
            };
            let Some(id) = sym.get("lib").and_then(Value::as_str).map(str::to_owned) else {
                continue;
            };
            if libs.is_none() {
                libs = Some(Libraries::read(d)?)
            }
            let Some(fields) = libs.as_ref().and_then(|l| l.symbols.get(&id)) else {
                continue;
            };
            let lib = id.split_once(':').ok_or_else(sexpr::bad)?.0;
            if lcsc::asset(&format!("{lib}.source.json")) {
                if !records.contains_key(lib) {
                    records.insert(lib.to_owned(), manifest(d, lib)?);
                }
                if !libs.as_ref().is_some_and(|l| {
                    l.footprints
                        .contains(records[lib]["footprint"].as_str().unwrap_or(""))
                }) || records[lib]["symbol"] != id
                    || fields.get("Footprint").map(String::as_str)
                        != records[lib]["footprint"].as_str()
                {
                    return Err(invalid("Imported library identity mismatch"));
                }
            }
            if let Some(fp) = fields.get("Footprint") {
                sym.entry("footprint").or_insert_with(|| json!(fp));
            }
            for (k, v) in fields.iter().filter(|(k, _)| k.as_str() != "Footprint") {
                let dst = sym
                    .entry("fields")
                    .or_insert_with(|| json!({}))
                    .as_object_mut()
                    .ok_or_else(sexpr::bad)?;
                if !dst.keys().any(|n| n.eq_ignore_ascii_case(k)) {
                    dst.insert(k.clone(), json!(v));
                }
            }
        }
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct ModelChecks(BTreeMap<String, (String, &'static str)>);

impl ModelChecks {
    pub(super) fn status(
        &mut self,
        d: &Design,
        fp: &Node,
        raw: Option<&str>,
    ) -> Option<&'static str> {
        let lib = fp
            .val(1)
            .split_once(':')
            .map(|p| p.0)
            .filter(|n| lcsc::asset(&format!("{n}.step")));
        let file = raw
            .and_then(|s| s.strip_prefix("${KIPRJMOD}/"))
            .filter(|s| s.ends_with(".step") && lcsc::asset(s));
        if lib.is_none() && file.is_none() {
            return None;
        }
        let Some(lib) = lib else {
            return Some("model_conflict");
        };
        let (part, status) = self.0.entry(lib.to_owned()).or_insert_with(|| {
            let Ok(record) = manifest(d, lib) else {
                return (String::new(), "source_conflict");
            };
            let expected = record["footprint"].as_str().unwrap_or("").to_owned();
            let status = if record["step"] == false {
                "unassigned"
            } else if let Some(bytes) = d
                .board
                .as_ref()
                .and_then(|b| d.steps.get(&b.with_file_name(format!("{lib}.step"))))
            {
                if record["step"] == true && record["stepSha256"] == lcsc::digest(bytes) {
                    "digest_matched"
                } else {
                    "model_conflict"
                }
            } else {
                "missing"
            };
            (expected, status)
        });
        if *status == "source_conflict" {
            return Some(*status);
        }
        if part != fp.val(1)
            || (raw.is_some()
                && (*status == "unassigned" || file != Some(format!("{lib}.step").as_str())))
        {
            return Some("model_conflict");
        }
        if raw.is_none() && *status != "unassigned" {
            return Some("missing");
        }
        Some(*status)
    }
}

pub(in crate::hardware) fn check_models(d: &Design, board: &Node) -> Result<()> {
    let mut checks = ModelChecks::default();
    for f in board.all("footprint") {
        let check = |status| match status {
            None | Some("digest_matched" | "unassigned") => Ok(()),
            Some(reason) => Err(invalid(&format!(
                "{}: project STEP {reason}. Check the original part library",
                f.prop("Reference")
            ))),
        };
        if f.get("model").is_none() {
            check(checks.status(d, f, None))?
        }
        for m in f.all("model") {
            check(checks.status(d, f, Some(m.val(1))))?
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_registered_defaults_fill_missing_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("p.kicad_sch"), "(kicad_sch)").unwrap();
        fs::write(dir.join("Parts.kicad_sym"),r#"(kicad_symbol_lib (symbol "R" (property "Footprint" "Local:R")(property "Manufacturer" "Maker")(property "MPN" "Default")))"#).unwrap();
        let open = || Design::open(dir, "p.kicad_sch").unwrap();
        let mut plan = json!({"schematic":[{"add":[{"symbol":{"lib":"Local:R","fields":{"MPN":"Explicit"}}}]}]});
        inherit(&open(), &mut plan).unwrap();
        assert!(plan["schematic"][0]["add"][0]["symbol"]["footprint"].is_null());
        fs::write(dir.join("sym-lib-table"),r#"(sym_lib_table (lib (name "Local")(type "KiCad")(uri "${KIPRJMOD}/Parts.kicad_sym")))"#).unwrap();
        inherit(&open(), &mut plan).unwrap();
        let part = &plan["schematic"][0]["add"][0]["symbol"];
        assert_eq!(
            part["fields"],
            json!({"MPN":"Explicit","Manufacturer":"Maker"})
        );
        assert_eq!(part["footprint"], "Local:R");
    }

    #[test]
    fn binary_model_is_bound_to_footprint_and_source() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        const PCB: &str = r#"(kicad_pcb (footprint "LCSC_C5:Chip" (property "Reference" "U1")(model "${KIPRJMOD}/LCSC_C5.step")))"#;
        let board = Node::parse(PCB).unwrap();
        let bytes = b"STEP\xff";
        fs::write(dir.join("p.kicad_pcb"), PCB).unwrap();
        fs::create_dir(dir.join("LCSC_C5.pretty")).unwrap();
        fs::write(dir.join("LCSC_C5.pretty/Chip.kicad_mod"), b"fp").unwrap();
        fs::write(dir.join("LCSC_C5.kicad_sym"), b"sym").unwrap();
        fs::write(dir.join("LCSC_C5.source.json"),json!({"code":"C5","footprint":"LCSC_C5:Chip","step":true,"stepSha256":lcsc::digest(bytes),"symbolSha256":lcsc::digest(b"sym"),"footprintSha256":lcsc::digest(b"fp")}).to_string()).unwrap();
        let open = || Design::open(dir, "p.kicad_pcb").unwrap();
        assert!(check_models(&open(), &board).is_err());
        fs::write(dir.join("LCSC_C5.step"), bytes).unwrap();
        let good = open();
        check_models(&good, &board).unwrap();
        let wrong = PCB.replace("Chip", "Other");
        assert!(check_models(&good, &Node::parse(&wrong).unwrap()).is_err());
        fs::write(dir.join("LCSC_C5.step"), b"replacement").unwrap();
        assert_ne!(open().revision, good.revision);
        assert!(check_models(&open(), &board).is_err());
        fs::write(dir.join("LCSC_C5.step"), bytes).unwrap();
        fs::write(dir.join("LCSC_C5.kicad_sym"), b"changed").unwrap();
        assert!(check_models(&open(), &board).is_err());
    }
}
