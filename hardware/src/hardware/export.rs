use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(super) async fn placement(d: &Design, dir: &Path) -> Result<String> {
    let pcb = d
        .board
        .as_ref()
        .ok_or_else(|| invalid("PCB required for placement"))?;
    let args = [
        "pcb",
        "export",
        "pos",
        "--units",
        "mm",
        "--format",
        "csv",
        "--exclude-dnp",
    ];
    fabrication::output(d, dir, pcb, &args, "placement.csv").await?;
    project::read(&dir.join("placement.csv"))
}

pub(super) async fn prepare(
    root: PathBuf,
    room: Option<&str>,
    path: String,
    mut d: Design,
    plan: Option<&Value>,
) -> Result<Value> {
    let pcb = d.board.as_ref().ok_or_else(|| invalid("PCB required"))?;
    let sch = d
        .schematic
        .as_ref()
        .ok_or_else(|| invalid("Schematic required"))?;
    let (erc, drc) = tokio::try_join!(cli::run(&d, Action::Erc, 0), cli::run(&d, Action::Drc, 0))?;
    if drc["schematic_parity_checked"] != true
        || [&erc, &drc]
            .iter()
            .any(|c| c["skippedLibraries"] != 0 || !c["rows"].as_array().is_some_and(Vec::is_empty))
    {
        return Err(invalid(
            "Resolve ERC, DRC, exclusions, parity and skipped libraries before exporting",
        ));
    }
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let copper = fabrication::generate(&d, dir, true).await?;
    if copper["status"] != "matched" || copper["audited"] != true {
        return Err(invalid("Copper verification incomplete or mismatched"));
    }
    for (source, args, name) in [
        (
            sch,
            vec![
                "sch",
                "export",
                "bom",
                "--exclude-dnp",
                "--fields",
                "Reference,Value,Footprint,MPN,Manufacturer,LCSC Part",
                "--labels",
                "Reference,Value,Footprint,MPN,Manufacturer,LCSC Part",
            ],
            "bom.csv",
        ),
        (
            pcb,
            vec!["pcb", "export", "step", "--board-only"],
            "board.step",
        ),
    ] {
        fabrication::output(&d, dir, source, &args, name).await?;
    }
    let (nets, flags) = report::netlist_with_flags(&project::read(&dir.join("nets.xml"))?)?;
    let refs = nets["rows"]
        .as_array()
        .ok_or_else(sexpr::bad)?
        .iter()
        .filter(|r| r[0] == "component")
        .filter_map(|r| r[1].as_str())
        .collect::<BTreeSet<_>>();
    if refs.is_empty() || refs.len() as u64 != nets["components"] {
        return Err(invalid("Expected uniquely annotated components"));
    }
    let board = sexpr::Node::parse(&d.files[pcb])?;
    components::project_lib::check_models(&d, &board)?;
    let assembly = Assembly::read(&board, &refs, &flags)?;
    let mut files = BTreeMap::<PathBuf, Vec<u8>>::new();
    let placement = placement(&d, dir).await?;
    let bom = project::read(&dir.join("bom.csv"))?;
    verify_csv("bom.csv", &bom, &assembly.bom)?;
    verify_csv("placement.csv", &placement, &assembly.placement)?;
    let summary = assembly.summary();
    let (guide, counts) = assembly.guide(&board, &d.revision)?;
    files.insert("assembly-guide.txt".into(), guide.into_bytes());
    files.insert("bom.csv".into(), bom.into_bytes());
    files.insert("placement.csv".into(), placement.as_bytes().to_vec());
    // Recheck the fresh export even if the project has an older placement file.
    d.files
        .insert(pcb.with_file_name("placement.csv"), placement);
    let checks = dfm::run(&d, plan)?;
    if plan.is_some() && checks["factory"]["exportBlocked"] != false {
        return Err(invalid("Factory or project process checks failed or incomplete. Review production with the same preset."));
    }
    if checks["checks"][0][1] != "clear" || checks["placementRotation"] != true {
        return Err(invalid(
            "Check placement references, coordinates, rotation and sides",
        ));
    }
    files.insert(
        "production.json".into(),
        serde_json::to_vec_pretty(&checks)?,
    );
    let step = project::read(&dir.join("board.step"))?;
    if !step.contains("END-ISO-10303-21;") {
        return Err(invalid("Incomplete board STEP"));
    }
    files.insert("board.step".into(), step.into_bytes());
    for (name, value) in [
        ("netlist", &nets),
        ("erc", &erc),
        ("drc", &drc),
        ("copper", &copper),
    ] {
        files.insert(
            format!("{name}.json").into(),
            serde_json::to_vec_pretty(value)?,
        );
    }
    let (_, batch) = fabrication::batch(dir, Path::new("board.kicad_pcb"))?;
    for (name, text) in batch {
        files.insert(Path::new("fab").join(name), text.into_bytes());
    }
    let artifacts = files
        .iter()
        .map(|(key, data)| json!({"path":key,"sha256":format!("{:x}",Sha256::digest(data))}))
        .collect::<Vec<_>>();
    let folder = format!(
        "hw-fab-{}-{}",
        chrono::Utc::now().format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().to_string()[..8]
    );
    let version = if cli::native(&d) {
        Some(cli::BP.to_owned())
    } else {
        cli::version().await
    };
    let mut report = json!({"schemaVersion":1,"checks":checks["checks"],"version":version,"artifacts":artifacts,"folder":folder,"source":path,"revision":d.revision,"status":"draft","manufacturing":"not_verified","step":"board_only","components":refs.len(),"layers":copper["layers"],"pads":copper["pads"],"copper":copper["status"]});
    report["assembly"] = summary;
    report["assemblySides"] = counts;
    if checks.get("factory").is_some() {
        report["factory"] = checks["factory"].clone();
    }
    files.insert("review.json".into(), serde_json::to_vec_pretty(&report)?);
    let mut sums = String::new();
    for (key, bytes) in &files {
        let name = key.to_str().ok_or_else(sexpr::bad)?;
        if name.contains(['\\', '\n', '\r']) {
            return Err(invalid("Unsupported manufacturing filename"));
        }
        sums.push_str(&format!("{:x}  {name}\n", Sha256::digest(bytes)));
    }
    files.insert("SHA256SUMS".into(), sums.into_bytes());
    if snapshot(root.clone(), path.clone()).await?.revision != d.revision {
        return Err(invalid("Source changed during export"));
    }
    report["proposal"] = json!(proposal::stage(
        root,
        room,
        Some((path, d.revision)),
        folder,
        files
    )?);
    Ok(report)
}

#[derive(Default)]
struct Assembly<'a> {
    bom: BTreeSet<&'a str>,
    placement: BTreeSet<&'a str>,
    board_only: BTreeSet<&'a str>,
    dnp: BTreeSet<&'a str>,
    exclude_bom: BTreeSet<&'a str>,
    exclude_pos: BTreeSet<&'a str>,
}

impl<'a> Assembly<'a> {
    fn read(
        pcb: &sexpr::Node<'a>,
        refs: &BTreeSet<&str>,
        flags: &report::NetlistFlags,
    ) -> Result<Self> {
        let mut result = Self::default();
        let mut seen = BTreeSet::new();
        for fp in pcb.all("footprint") {
            let r = fp.prop("Reference");
            if r.trim().is_empty() || r.ends_with('?') || !seen.insert(r) {
                return Err(invalid(&format!(
                    "Missing, unannotated or duplicate PCB reference {r}"
                )));
            }
            let f = production::FootprintFlags::read(fp);
            if f.board_only {
                if refs.contains(r)
                    || !f.exclude_pos
                    || !f.exclude_bom
                    || fp.all("pad").any(|p| {
                        p.val(2) != "np_thru_hole" || !p.val(1).is_empty() || p.get("net").is_some()
                    })
                {
                    return Err(invalid(&format!("{r}: only non-electrical PCB-only items explicitly excluded from BOM and placement can be exported")));
                }
                result.board_only.insert(r);
                continue;
            }
            if !refs.contains(r) {
                return Err(invalid(&format!(
                    "PCB reference {r} missing from schematic netlist"
                )));
            }
            if f.dnp != flags.dnp.contains(r) || f.exclude_bom != flags.exclude_bom.contains(r) {
                return Err(invalid(&format!(
                    "{r}: schematic and PCB DNP or BOM flags differ"
                )));
            }
            if f.dnp {
                result.dnp.insert(r);
                continue;
            }
            if f.exclude_bom {
                result.exclude_bom.insert(r);
            } else {
                result.bom.insert(r);
            }
            if f.exclude_pos {
                result.exclude_pos.insert(r);
            } else {
                result.placement.insert(r);
            }
        }
        if let Some(r) = refs.difference(&seen).next() {
            return Err(invalid(&format!("Netlist reference {r} missing from PCB")));
        }
        Ok(result)
    }

    fn guide(&self, board: &sexpr::Node, revision: &str) -> Result<(String, Value)> {
        let mut lines = BTreeMap::new();
        for f in board.all("footprint") {
            let r = f.prop("Reference");
            if !self.placement.contains(r) {
                continue;
            }
            let side = match f.field("layer") {
                "F.Cu" => "TOP",
                "B.Cu" => "BOTTOM",
                _ => return Err(invalid("Invalid assembly side")),
            };
            let [x, y] = f.xy("at")?;
            let rot = f.rotation()?.to_degrees().rem_euclid(360.);
            let clean = |s: &str| {
                s.chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect::<String>()
            };
            lines.insert(
                (side, r),
                format!(
                    "[ ] {}   {}   {}   {x:.6}   {:.6}   {rot:.4}°",
                    clean(r),
                    clean(f.prop("Value")),
                    clean(f.val(1)),
                    -y
                ),
            );
        }
        let mut text=format!("Assembly review draft / 装配复核草稿\nRevision  {revision}\n\n[ ] Check SHA256SUMS and supplier rules / 核对文件摘要和工艺要求\n[ ] Check BOM, substitutes, polarity and pin 1 / 核对物料、替代料、极性与一脚方向\n[ ] Check machine origin, bottom mirroring and rotation / 确认设备原点、背面镜像和旋转约定\nKiCad placement coordinates in mm, Y inverted. Grouped by side, process order pending.\n按面分组，工序顺序待确认。坐标按 KiCad 贴装表，单位 mm，Y 取反。\n");
        let mut counts = json!({});
        for side in ["TOP", "BOTTOM"] {
            let items = lines
                .iter()
                .filter(|((s, _), _)| *s == side)
                .map(|(_, v)| v.as_str())
                .collect::<Vec<_>>();
            counts[side] = json!(items.len());
            text.push_str(&format!(
                "\n{side} ({})   Ref   Value   Footprint   X   Y   Rot\n{}\n",
                items.len(),
                items.join("\n")
            ));
        }
        for (label, set) in [
            ("DNP / 不装", &self.dnp),
            ("PCB only / 仅板图", &self.board_only),
            (
                "Outside placement / 未列入贴装表，单独核对",
                &self.exclude_pos,
            ),
            ("Outside BOM / 未列入物料表，单独核对", &self.exclude_bom),
        ] {
            text.push_str(&format!("\n{label}  {}\n", serde_json::to_string(set)?));
        }
        text.push_str("\n[ ] Check first article, joints and shorts before power-up / 核对首件、焊点和短路检查记录\n[ ] Record test results and approval separately / 单独记录测试结果与放行意见\n");
        Ok((text, counts))
    }

    fn summary(&self) -> Value {
        json!({
            "bomCount": self.bom.len(), "placementCount": self.placement.len(),
            "boardOnly": self.board_only, "dnp": self.dnp,
            "excludedFromBom": self.exclude_bom, "excludedFromPlacement": self.exclude_pos,
        })
    }
}

fn verify_csv(name: &str, text: &str, expected: &BTreeSet<&str>) -> Result<()> {
    let report = report::bom(text)?;
    let rows = report["rows"].as_array().ok_or_else(sexpr::bad)?;
    let mut actual = BTreeSet::new();
    for row in rows {
        let r = row[0].as_str().ok_or_else(sexpr::bad)?;
        if !actual.insert(r) || !expected.contains(r) {
            return Err(invalid(&format!(
                "{name}: duplicate or unexpected reference {r}"
            )));
        }
    }
    if let Some(r) = expected.difference(&actual).next() {
        return Err(invalid(&format!("{name}: missing reference {r}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bom_and_placement_have_independent_exclusions() {
        let xml = r#"<export><components>
            <comp ref="R1"/><comp ref="R2"><property name="dnp"/></comp>
            <comp ref="R3"><property name="exclude_from_bom"/></comp>
            <comp ref="R4"/></components><nets/></export>"#;
        let (_, flags) = report::netlist_with_flags(xml).unwrap();
        let pcb = sexpr::Node::parse(r#"(kicad_pcb
            (footprint (property Reference R1))
            (footprint (property Reference R2)(attr smd dnp))
            (footprint (property Reference R3)(attr exclude_from_bom))
            (footprint (property Reference R4)(attr exclude_from_pos_files))
            (footprint (property Reference H1)(attr board_only exclude_from_pos_files exclude_from_bom)
                (pad "" np_thru_hole circle)))"#).unwrap();
        let refs = BTreeSet::from(["R1", "R2", "R3", "R4"]);
        let assembly = Assembly::read(&pcb, &refs, &flags).unwrap();
        assert_eq!(
            assembly.summary(),
            json!({"boardOnly":["H1"],"dnp":["R2"],
            "excludedFromBom":["R3"],"excludedFromPlacement":["R4"],"bomCount":2,"placementCount":2})
        );
        verify_csv("bom.csv", "Reference\nR4\nR1", &assembly.bom).unwrap();
        verify_csv("placement.csv", "Ref\nR1\nR3", &assembly.placement).unwrap();
        for rows in [
            "R1",
            "R1\nR3\nR3",
            "R1\nR2",
            "R1\nR4",
            "R1\nH1",
            "R1\nR3\nR5",
        ] {
            assert!(verify_csv(
                "placement.csv",
                &format!("Ref\n{rows}"),
                &assembly.placement
            )
            .is_err());
        }
        assert!(Assembly::read(&pcb, &refs, &Default::default()).is_err());
    }

    #[test]
    fn pcb_exclusions_cannot_hide_unmatched_electrical_parts() {
        for extra in [
            "(footprint (property Reference R1))",
            "(footprint (property Reference R2)(attr dnp))",
            "(footprint (property Reference H1)(attr board_only))",
            "(footprint (property Reference J1)(attr board_only exclude_from_bom exclude_from_pos_files)(pad 1 smd rect))",
        ] {
            let text = format!("(kicad_pcb (footprint (property Reference R1)) {extra})");
            let pcb = sexpr::Node::parse(&text).unwrap();
            assert!(Assembly::read(&pcb,&BTreeSet::from(["R1"]),&Default::default()).is_err());
        }
        let pcb = sexpr::Node::parse("(kicad_pcb)").unwrap();
        assert!(Assembly::read(&pcb, &BTreeSet::from(["R1"]), &Default::default()).is_err());
    }
}
