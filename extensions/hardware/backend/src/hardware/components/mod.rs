use super::*;
use sexpr::Node;
use std::collections::{BTreeMap, BTreeSet};
pub(super) mod assessment;
pub(super) mod documents;
pub(super) mod lcsc;
mod pinout;
pub(super) mod project_lib;

#[derive(Deserialize)]
struct Candidate {
    value: String,
    footprint: String,
    mpn: String,
    symbol: String,
}
static CANDIDATES: std::sync::LazyLock<Vec<Candidate>> = std::sync::LazyLock::new(|| {
    serde_json::from_str(include_str!("candidates.json")).expect("component candidates")
});

fn candidate(symbol: &str, value: &str, fp: &str) -> Option<&'static str> {
    CANDIDATES
        .iter()
        .find(|c| c.symbol == symbol && c.value == value && c.footprint == fp)
        .map(|c| c.mpn.as_str())
}

fn known(value: &str) -> &str {
    match value.trim() {
        "~" | "-" | "?" | "" => "",
        v if matches!(
            v.to_ascii_lowercase().as_str(),
            "n/a" | "tbd" | "unknown" | "none"
        ) || v.contains("${") =>
        {
            ""
        }
        v => v,
    }
}

fn step_id(path: &str) -> Option<String> {
    let mut parts = path.split('/');
    let [base, dir, file] = [parts.next()?, parts.next()?, parts.next()?];
    if parts.next().is_some()
        || !matches!(
            base,
            "${KICAD10_3DMODEL_DIR}"
                | "${KICAD9_3DMODEL_DIR}"
                | "${KICAD8_3DMODEL_DIR}"
                | "${KISYS3DMOD}"
        )
    {
        return None;
    }
    let (name, ext) = file.rsplit_once('.')?;
    if !ext.eq_ignore_ascii_case("step") {
        return None;
    }
    Some(format!("{}:{name}", dir.strip_suffix(".3dshapes")?))
}

fn models(
    checks: &mut project_lib::ModelChecks,
    d: Option<&Design>,
    fp: Option<&Node>,
    db: &library_index::Index,
) -> Result<&'static str> {
    let Some(fp) = fp else {
        return Ok("no_footprint");
    };
    if fp.get("model").is_none() {
        return Ok(d
            .and_then(|d| checks.status(d, fp, None))
            .unwrap_or("unassigned"));
    }
    let mut present = false;
    let mut matched = false;
    let mut unknown = false;
    for m in fp.all("model") {
        if m.field("hide") == "yes" || m.values.contains(&"hide") {
            continue;
        }
        if let Some(status) = d.and_then(|d| checks.status(d, fp, Some(m.val(1)))) {
            if status != "digest_matched" {
                return Ok(status);
            }
            matched = true;
            continue;
        }
        let Some(id) = step_id(m.val(1)) else {
            unknown = true;
            continue;
        };
        if !db.contains("step", &id)? {
            return Ok("missing");
        }
        present = true;
    }
    Ok(if unknown {
        "unresolved"
    } else if matched {
        "digest_matched"
    } else if present {
        "indexed"
    } else {
        "unassigned"
    })
}

fn identity(node: roxmltree::Node) -> String {
    format!(
        "{}:{}",
        node.attribute("lib").unwrap_or(""),
        node.attribute("part").unwrap_or("")
    )
}

pub(super) fn audit(d: &Design, xml: &str, pin_ref: Option<&str>) -> Result<Value> {
    let pcb = d.board.as_ref().map(|p| d.files[p].as_str());
    scan(
        xml,
        pcb,
        pin_ref.map(Selection::Pins),
        &library_index::Index::open()?,
        Some(d),
    )
}

#[derive(Clone, Copy)]
enum Selection<'a> {
    Pins(&'a str),
    Review(&'a str),
}

fn scan(
    xml: &str,
    pcb: Option<&str>,
    selection: Option<Selection>,
    db: &library_index::Index,
    d: Option<&Design>,
) -> Result<Value> {
    let libs = d
        .map(project_lib::Libraries::read)
        .transpose()?
        .unwrap_or_default();
    let board = pcb.map(Node::parse).transpose()?;
    let mut checks = project_lib::ModelChecks::default();
    let mut fps = BTreeMap::new();
    let mut board_only = Vec::new();
    if let Some(b) = &board {
        for fp in b.all("footprint") {
            let r = fp.prop("Reference");
            if r.is_empty() || r.contains('?') || fps.insert(r, fp).is_some() {
                return Err(invalid("Missing or duplicate PCB reference"));
            }
            if production::FootprintFlags::read(fp).board_only {
                board_only.push(r)
            }
        }
    }
    let doc = roxmltree::Document::parse(xml).map_err(|_| invalid("Invalid component export"))?;
    let root = doc.root_element();
    let components = root
        .children()
        .find(|n| n.has_tag_name("components"))
        .ok_or_else(sexpr::bad)?;
    let mut symbols = BTreeMap::new();
    for part in root.descendants().filter(|n| n.has_tag_name("libpart")) {
        let pins = part
            .descendants()
            .filter(|n| n.has_tag_name("pin"))
            .filter_map(|p| Some((p.attribute("num")?, p.attribute("name").unwrap_or(""))))
            .collect::<BTreeMap<_, _>>();
        symbols.insert(identity(part), pins);
    }
    let mut rows = Vec::new();
    let mut refs = BTreeSet::new();
    let mut selected = None;
    let mut mpns = BTreeSet::new();
    let mut sources = BTreeSet::new();
    let mut missing = BTreeMap::<_, Vec<_>>::new();
    let mut excluded = Vec::new();
    let mut unindexed = Vec::new();
    let mut without_link = 0;
    let mut conflicts = Vec::new();
    for comp in components.children().filter(|n| n.has_tag_name("comp")) {
        let r = comp.attribute("ref").unwrap_or("");
        if r.is_empty() || r.contains('?') || !refs.insert(r) {
            return Err(invalid("Missing or duplicate schematic reference"));
        }
        if let Some(Selection::Pins(target) | Selection::Review(target)) = selection {
            if target != r {
                continue;
            }
        }
        let field = |key: &str| {
            known(
                comp.children()
                    .find(|n| n.has_tag_name(key))
                    .and_then(|n| n.text())
                    .unwrap_or(""),
            )
        };
        let has = |key: &str| {
            comp.children()
                .any(|n| n.has_tag_name("property") && n.attribute("name") == Some(key))
        };
        let fp = fps.get(r).copied();
        let flags = fp.map(production::FootprintFlags::read);
        if flags.as_ref().is_some_and(|f| {
            f.board_only || f.dnp != has("dnp") || f.exclude_bom != has("exclude_from_bom")
        }) {
            conflicts.push(r)
        }
        if has("dnp") || has("exclude_from_bom") {
            excluded.push(r);
            continue;
        }
        let sym = comp
            .children()
            .find(|n| n.has_tag_name("libsource"))
            .map(identity)
            .unwrap_or_default();
        let value = field("value");
        let footprint = field("footprint");
        let sheet = field("datasheet");
        let mpn = known(
            comp.descendants()
                .find(|n| n.has_tag_name("field") && n.attribute("name") == Some("MPN"))
                .and_then(|n| n.text())
                .or_else(|| {
                    comp.children()
                        .find(|n| n.has_tag_name("property") && n.attribute("name") == Some("MPN"))
                        .and_then(|n| n.attribute("value"))
                })
                .unwrap_or(""),
        );
        let mut notes = vec![];
        let mut proposal = "";
        if mpn.is_empty() {
            missing.entry((value, footprint)).or_default().push(r);
            notes.push("missing_mpn");
            proposal = candidate(&sym, value, footprint).unwrap_or("");
        } else {
            mpns.insert(mpn.to_ascii_uppercase());
        }
        if sheet.is_empty() {
            without_link += 1;
            notes.push("no_datasheet")
        }
        if sym == "Oscillator:ASE-xxxMHz" && sheet.to_ascii_lowercase().ends_with("/asv.pdf") {
            notes.push("series_conflict")
        }
        let source_sym = libs.origin("symbol", &sym, db)?;
        let source_fp = libs.origin("footprint", footprint, db)?;
        if source_sym == "missing" {
            notes.push("symbol_not_indexed")
        }
        if source_fp == "missing" {
            notes.push("footprint_not_indexed")
        }
        let pins = symbols
            .get(&sym)
            .ok_or_else(|| invalid("Missing netlist library part"))?;
        let pads = fp
            .into_iter()
            .flat_map(|p| p.all("pad"))
            .map(|p| p.val(1))
            .filter(|s| !s.is_empty())
            .collect::<BTreeSet<_>>();
        let wrong_fp = fp.is_some_and(|p| p.val(1) != footprint);
        if wrong_fp {
            notes.push("footprint_conflict");
            proposal = ""
        }
        if fp.is_some_and(|p| !known(p.prop("MPN")).is_empty() && known(p.prop("MPN")) != mpn) {
            notes.push("mpn_conflict");
            proposal = ""
        }
        if pins.is_empty() || pins.keys().copied().ne(pads.iter().copied()) {
            notes.push(if fp.is_none() {
                "no_pcb"
            } else {
                "pin_pad_difference"
            });
            if fp.is_some() {
                proposal = ""
            }
        }
        if matches!(selection, Some(Selection::Pins(_))) {
            selected = Some(pinout::compare(mpn, footprint, pins, &pads, wrong_fp)?);
            continue;
        }
        if conflicts.last() == Some(&r) {
            proposal = "";
            notes.push("assembly_conflict");
        }
        let lookup = if mpn.is_empty() { proposal } else { mpn };
        if !lookup.is_empty() {
            sources.insert(lookup.to_ascii_uppercase());
        }
        let step = models(&mut checks, d, fp, db)?;
        if !matches!(step, "indexed" | "digest_matched") {
            if step.ends_with("conflict") {
                notes.push(step);
                proposal = ""
            }
            unindexed.push(r)
        }
        let row = json!([
            r,
            value,
            mpn,
            footprint,
            sym,
            step,
            sheet,
            proposal,
            notes.join(", "),
            format!("{}/{}", pins.len(), pads.len()),
            source_sym,
            source_fp
        ]);
        if matches!(selection, Some(Selection::Review(_))) {
            let comparison = pinout::compare(mpn, footprint, pins, &pads, wrong_fp)?;
            selected = Some(assessment::assess(&doc, &row, &comparison)?);
        } else {
            rows.push(row);
        }
    }
    if selection.is_some() {
        return selected.ok_or_else(|| invalid("Reference not in fitted BOM"));
    }
    let docs = sources
        .iter()
        .flat_map(|m| {
            ["pdf", "pinout", "link"]
                .into_iter()
                .filter_map(|k| documents::find(m, k))
        })
        .map(|s| s.describe())
        .collect::<Vec<_>>();
    let groups = missing
        .iter()
        .map(|((v, f), refs)| json!({"value":v,"footprint":f,"refs":refs}))
        .collect::<Vec<_>>();
    let extra = fps
        .keys()
        .filter(|r| !refs.contains(**r) && !board_only.contains(r))
        .collect::<Vec<_>>();
    Ok(
        json!({"columns":["Ref","Value","MPN","Footprint","Symbol","STEP","Datasheet","Candidate","Notes","Pins/Pads","Symbol source","Footprint source"],
        "indexStats":db.stats()?,"summary":{"total":rows.len(),"uniqueMpn":mpns.len(),
        "missingMpn":missing.values().map(Vec::len).sum::<usize>(),"missingGroups":groups.len(),"noDatasheet":without_link,
        "unindexedStep":unindexed,"excluded":excluded,"boardOnly":board_only,"flagConflicts":conflicts,"extraPcb":extra},
        "groups":groups,"documents":docs,"rows":rows,"scope":"Schematic netlist, excluding DNP and BOM exclusions. Candidates, indexed STEP names and links need independent verification."}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r#"<export><components><comp ref="R1"><value>10k</value><footprint>Resistor_SMD:R_0603_1608Metric</footprint><libsource lib="Device" part="R"/><fields><field name="MPN">~</field></fields></comp><comp ref="R2"><property name="dnp"/></comp><comp ref="R3"><property name="exclude_from_bom"/></comp></components><libparts><libpart lib="Device" part="R"><pins><pin num="1" name="A"/><pin num="2" name="B"/></pins></libpart></libparts></export>"#;
    const BOARD: &str = r#"(kicad_pcb (footprint "Resistor_SMD:R_0603_1608Metric" (property "Reference" "R1") (pad "1")(pad "2"))(footprint "Mount" (property "Reference" "H1")(attr board_only)))"#;
    #[test]
    fn candidate_never_fills_mpn_and_mismatches_suppress_it() {
        let db = library_index::Index::load(
            rusqlite::Connection::open_in_memory().unwrap(),
            Path::new(""),
            false,
        )
        .unwrap();
        let report = scan(XML, Some(BOARD), None, &db, None).unwrap();
        assert_eq!(report["summary"]["total"], 1);
        assert_eq!(report["summary"]["excluded"], json!(["R2", "R3"]));
        assert_eq!(report["summary"]["boardOnly"], json!(["H1"]));
        assert_eq!(report["rows"][0][2], "");
        assert_eq!(report["rows"][0][7], "RC0603FR-0710KL");
        assert_eq!(report["groups"][0]["refs"], json!(["R1"]));
        for board in [
            BOARD.replace("0603", "0805"),
            BOARD.replace("pad \"2\"", "pad \"3\""),
        ] {
            assert_eq!(
                scan(XML, Some(&board), None, &db, None).unwrap()["rows"][0][7],
                ""
            );
        }
        assert!(scan(&XML.replace("R2", "R1"), None, None, &db, None).is_err());
        assert!(scan(XML, None, Some(Selection::Pins("R2")), &db, None).is_err());
        let summary = scan(XML, Some(BOARD), Some(Selection::Review("R1")), &db, None).unwrap();
        assert_eq!(summary["candidate"], "RC0603FR-0710KL");
        assert_eq!(summary["mpn"], "");
        assert_eq!(summary["attention"], 2);
        assert!(scan(
            &XML.replace("R2", "R1"),
            None,
            Some(Selection::Review("R1")),
            &db,
            None
        )
        .is_err());
        assert!(candidate("Device:R", "10K", "Resistor_SMD:R_0603_1608Metric").is_none());
        assert!(candidate("Device:R", "10k", "Resistor_SMD:R_0805_2012Metric").is_none());
        for c in CANDIDATES.iter() {
            assert!(documents::find(&c.mpn, "pdf")
                .or_else(|| documents::find(&c.mpn, "link"))
                .is_some());
        }
    }
    #[test]
    fn external_or_unassigned_model_is_not_an_index_match() {
        assert_eq!(
            step_id("${KICAD10_3DMODEL_DIR}/L.3dshapes/A.step").unwrap(),
            "L:A"
        );
        for name in [
            "L.3dshapes/A.step",
            "${KIPRJMOD}/L.3dshapes/A.step",
            "${KISYS3DMOD}/../L.3dshapes/A.step",
            "${KISYS3DMOD}/L.3dshapes/A.wrl",
        ] {
            assert_eq!(step_id(name), None);
        }
    }
}
