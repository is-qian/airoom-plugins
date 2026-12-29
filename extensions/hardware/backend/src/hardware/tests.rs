use super::*;
use std::fs;

fn request(v: Value) -> Request {
    serde_json::from_value(v).unwrap()
}

#[tokio::test]
async fn grouped_design_repeated_pages_and_stale_revision() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path().canonicalize().unwrap();
    for (name, data) in [
        ("test.kicad_pro", "{}"),
        ("test.kicad_pcb", "(kicad_pcb)"),
        (
            "test.kicad_sch",
            r#"(kicad_sch (sheet (property "Sheetname" "A")(property "Sheetfile" "child.kicad_sch"))
        (sheet (property "Sheet name" "B")(property "Sheet file" "child.kicad_sch")))"#,
        ),
        ("child.kicad_sch", "(kicad_sch)"),
    ] {
        fs::write(root.join(name), data).unwrap();
    }
    assert_eq!(
        project::discover(&root).unwrap()["projects"],
        json!(["child.kicad_sch", "test.kicad_pro"])
    );
    let path = "test.kicad_pro";
    let d = Design::open(&root, path).unwrap();
    assert_eq!(d.pages.len(), 3);
    assert_eq!(d.pages[2]["name"], "B");
    assert_eq!(d.files.len(), 4);
    assert!(d.board.is_some());
    let source = || request(json!({"action":"source","path":path,"revision":d.revision,"index":3}));
    assert!(query(&root, source(), true).await.is_err());
    assert_eq!(
        query(&root, source(), false).await.unwrap()["source"],
        "(kicad_sch)"
    );
    fs::write(
        root.join("child.kicad_sch"),
        r#"(kicad_sch (symbol (property "Reference" "U2") (at 1 2)))"#,
    )
    .unwrap();
    let repeated = Design::open(&root, path).unwrap();
    let probe = review::probe(&repeated, "U2").unwrap();
    assert_eq!(probe["sharedSheet"], true);
    fs::remove_file(root.join("child.kicad_sch")).unwrap();
    assert!(query(&root, source(), false)
        .await
        .unwrap_err()
        .to_string()
        .contains("changed"));
    let broken = Design::open(&root, path).unwrap();
    assert_eq!(broken.issues.len(), 2);
    assert!(cli::run(&broken, Action::Erc, 0)
        .await
        .unwrap_err()
        .to_string()
        .contains("Incomplete"));
}

#[test]
fn rejects_escape_and_limits_cycles() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path().canonicalize().unwrap();
    let path = "test.kicad_sch";
    let sheet = |name: &str| {
        fs::write(
            root.join(path),
            format!(r#"(kicad_sch (sheet (property "Sheetfile" "{name}")))"#),
        )
        .unwrap()
    };
    sheet(path);
    assert!(Design::open(&root, path).unwrap().issues[0].contains("Cycle"));
    for other in ["../other.kicad_sch", "bad.txt", "${EXT}/child.kicad_sch"] {
        sheet(other);
        assert!(Design::open(&root, path).is_err());
        assert!(Design::open(&root, other).is_err());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join(path), root.join("alias.kicad_sch")).unwrap();
        assert!(Design::open(&root, "alias.kicad_sch").is_err());
    }
}

#[test]
fn structured_reports_are_validated() {
    let problem = json!({"severity":"warning","type":"gap","items":[],"description":"clearance"});
    let mut drc = json!({"$schema":"https://schemas.kicad.org/drc.v1.json","included_severities":["error","warning","exclusion"],"violations":[],"unconnected_items":[problem]});
    let result = report::check(&drc.to_string(), false, 0).unwrap();
    assert_eq!(result["warnings"], 1);
    assert_eq!(result["rows"][0][1], "unconnected_items");
    drc["violations"] = Value::Null;
    assert!(report::check(&drc.to_string(), false, 0).is_err());
    let erc = json!({"$schema":"https://schemas.kicad.org/erc.v1.json","included_severities":["error","warning","exclusion"],"sheets":[{"path":"/","violations":[problem]}]});
    assert!(report::check(&erc.to_string(), true, 2).is_err());
    assert_eq!(
        report::check(&erc.to_string(), true, 1).unwrap()["warnings"],
        1
    );
    assert_eq!(
        report::bom("Refs,Value\n\"C1,C2\",10u\n").unwrap()["rows"][0][0],
        "C1,C2"
    );
    assert!(report::netlist("<export/>").is_err());
}

#[tokio::test]
#[ignore = "Set AIROOM_KICAD_FIXTURE to the Backplane plot fixture directory with KiCad CLI installed"]
async fn real_kicad_exports() {
    let root = PathBuf::from(std::env::var_os("AIROOM_KICAD_FIXTURE").unwrap());
    let path = "ecc83-pp.kicad_sch";
    let run = |op: &str| query(&root, request(json!({"action":op,"path":path})), false);
    for op in ["front", "back", "schematic"] {
        assert!(run(op).await.unwrap()["svg"]
            .as_str()
            .unwrap()
            .contains("<svg"))
    }
    assert_eq!(
        run("bom").await.unwrap()["rows"].as_array().unwrap().len(),
        11
    );
    let nets = run("netlist").await.unwrap();
    assert_eq!(nets["components"], 15);
    assert_eq!(nets["nets"], 13);
    for op in ["erc", "drc"] {
        assert!(run(op).await.unwrap()["errors"].is_number())
    }
    let r1 = query(
        &root,
        request(json!({"action":"netlist","path":path,"query":"R1"})),
        true,
    )
    .await
    .unwrap();
    assert_eq!(r1["matches"], 3);
    assert!(r1.to_string().contains("U1.7"));
    let sch = query(
        &root,
        request(json!({"action":"schematic","path":"complex_hierarchy.kicad_sch","index":2})),
        false,
    )
    .await
    .unwrap();
    assert_eq!(sch["names"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn native_versions_preserve_original_and_reject_conflicts() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let path = "Board.kicad_pro";
    let props = r#"(property "Value" "390")(property "Reference" "R1")"#;
    let schematic = format!("(kicad_sch(lib_symbols(symbol {props}))(symbol {props}))");
    let pcb = format!("(kicad_pcb(footprint \"R\"{props}))");
    for (key, text) in [
        (path, "{}"),
        ("Board.kicad_sch", &schematic),
        ("Board.kicad_pcb", &pcb),
        ("lib.kicad_sym", "library"),
        ("report.csv", "old"),
    ] {
        fs::write(root.join(key), text).unwrap();
    }
    fs::create_dir(root.join("lib.pretty")).unwrap();
    fs::write(root.join("lib.pretty/R.kicad_mod"), "module").unwrap();
    let d = Design::open(root, path).unwrap();
    let req = json!({"action":"revise","path":path,"revision":d.revision,
        "edit":{"reference":"R1","before":"390","after":"470"}});
    assert!(query(root, request(req.clone()), true).await.is_err());
    for (key, val) in [("before", "300"), ("reference", "R2"), ("after", "bad\"")] {
        let mut bad = req.clone();
        bad["edit"][key] = json!(val);
        assert!(query(root, request(bad), false).await.is_err());
    }
    assert!(revision::plan(
        &d,
        &[serde_json::from_value(req["edit"].clone()).unwrap()],
        false
    )
    .is_ok());
    let saved = query(
        root,
        request(json!({"action":"revise","path":path,"revision":d.revision})),
        false,
    )
    .await
    .unwrap();
    let new_path = saved["project"].as_str().unwrap();
    let new = Design::open(root, new_path).unwrap();
    assert_eq!(new.files[new.board.as_ref().unwrap()], pcb);
    assert!(new.files[new.schematic.as_ref().unwrap()]
        .contains(&format!("lib_symbols(symbol {props})")));
    assert_eq!(Design::open(root, path).unwrap().revision, d.revision);
    let dir = root.join(new_path).parent().unwrap().to_owned();
    assert!(dir.join("lib.pretty/R.kicad_mod").exists() && dir.join("lib.kicad_sym").exists());
    assert!(!dir.join("report.csv").exists());
    let history = project::discover(root).unwrap();
    assert_eq!(history["versions"][0]["revision"], new.revision);
    assert_eq!(history["versions"][0]["parent"], path);
    let copy = query(
        root,
        request(json!({"action":"revise","path":new_path,"revision":new.revision})),
        false,
    )
    .await
    .unwrap();
    assert_ne!(copy["project"], new_path);
    fs::write(
        root.join("Board.kicad_pcb"),
        format!("(kicad_pcb(footprint {props})(footprint {props}))"),
    )
    .unwrap();
    assert!(query(root, request(req.clone()), false).await.is_err());
    let mut bad = req;
    bad["revision"] = json!(Design::open(root, path).unwrap().revision);
    assert!(query(root, request(bad), false).await.is_err());
    assert_eq!(
        project::discover(root).unwrap()["versions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

const MECH_BOARD: &str = r#"(kicad_pcb(general(thickness 1.6))
(gr_rect(start 100 80)(end 144 124)(layer "Edge.Cuts"))
(footprint "Mount"(at 104 85 90)(pad "" np_thru_hole circle(at 1 0)(drill 2.7)))
(footprint "LED"(at 113 92)(layer "F.Cu")(property "Reference" "D1")
(fp_rect(start -1 -1)(end 1 1)(layer "F.Fab"))(pad "1" smd rect(at 0 0)(size 1 2)))
(footprint "Header"(at 122 83.5)(layer "F.Cu")(property "Reference" "J1")
(pad "1" thru_hole circle(at 0 0)(size 2 2)(drill 1.6)))
(footprint "R"(at 125 95)(layer "B.Cu")(property "Reference" "R1")
(pad "1" smd rect(at 0 0)(size 1 2))))"#;

#[tokio::test]
async fn mechanical_checks_and_access() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let path = "Board.kicad_pcb";
    fs::write(root.join(path), MECH_BOARD).unwrap();
    let get = || request(json!({"action":"mechanical","path":path}));
    let result = query(root, get(), true).await.unwrap();
    assert_eq!(result["board"]["holes"], json!([[4., 4., 2.7]]));
    assert_eq!(result["board"]["size"], json!([44., 44., 1.6]));
    assert_eq!(result["plan"]["openings"].as_array().unwrap().len(), 2);
    assert!(result.get("shapes").is_none());
    assert_eq!(result["issues"], json!([]));
    let mut v = json!({"action":"save_enclosure","path":path,"revision":result["revision"],"cad":result["cad"],"plan":result["plan"]});
    assert!(query(root, request(v.clone()), true).await.is_err());
    v["plan"]["heights"] = json!({"R1":4.2});
    assert!(query(root, request(v.clone()), false).await.is_err());
    v["action"] = json!("mechanical");
    assert!(
        query(root, request(v.clone()), true).await.unwrap()["issues"][0]
            .as_str()
            .unwrap()
            .contains("R1")
    );
    for (k, x) in [
        ("wall", json!(0)),
        ("mounts", json!([1, 1])),
        ("mounts", json!([0])),
        ("openings", json!([[0, 0, 4, 4]])),
        ("sides", json!([{"face":"south","rect":[20,55,3,2]}])),
        ("heights", json!({"U0":1.2})),
    ] {
        let mut bad = v.clone();
        bad["plan"][k] = x;
        assert!(query(root, request(bad), false).await.is_err(), "{k}");
    }
    fs::write(root.join(path), MECH_BOARD.replace("125 95", "104 84")).unwrap();
    assert!(
        query(root, get(), false).await.unwrap()["issues"]
            .as_array()
            .unwrap()
            .len()
            >= 2
    );
    v["plan"] = result["plan"].clone();
    v["action"] = json!("save_enclosure");
    assert!(query(root, request(v), false).await.is_err());
    fs::write(root.join(path), MECH_BOARD.replace("gr_rect", "gr_arc")).unwrap();
    assert!(query(root, get(), false).await.is_err());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[tokio::test]
async fn enclosure_version_and_side_cut() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let path = "Board.kicad_pcb";
    fs::write(root.join(path), MECH_BOARD).unwrap();
    let get = || request(json!({"action":"mechanical","path":path}));
    let mut result = query(root, get(), false).await.unwrap();
    result["plan"]["sides"] = json!([{"face":"north","rect":[22,3,10,4]}]);
    let v = json!({"action":"save_enclosure","path":path,"revision":result["revision"],"cad":result["cad"],"plan":result["plan"]});
    let record = query(root, request(v), false).await.unwrap();
    let dir = root.join(record["folder"].as_str().unwrap());
    assert!(dir.join("assembly.scad").is_file());
    if result["cad"] == true {
        for name in ["tray.step", "lid.step", "tray.stl", "lid.stl"] {
            assert!(fs::metadata(dir.join(name)).unwrap().len() > 200);
        }
    }
    assert_eq!(fs::read_to_string(root.join(path)).unwrap(), MECH_BOARD);
    fs::write(root.join(path), MECH_BOARD.replace("113 92", "114 92")).unwrap();
    let latest = query(root, get(), false).await.unwrap();
    assert_eq!(latest["history"][0], record);
    assert_ne!(latest["revision"], record["revision"]);
}

#[tokio::test]
#[ignore = "Set AIROOM_REVIEW_FIXTURE to an isolated RGB4 project"]
async fn review_rgb4() {
    let root = PathBuf::from(std::env::var_os("AIROOM_REVIEW_FIXTURE").unwrap());
    let path = "RGB4/RGB4.kicad_pro";
    let d = Design::open(&root, path).unwrap();
    let run = |action: &str, q: &str| {
        query(
            &root,
            request(json!({"action":action,"path":path,"revision":d.revision,"query":q})),
            false,
        )
    };
    for a in ["library", "evidence", "erc", "drc", "fabrication"] {
        let r = run(a, "").await.unwrap();
        let rows = r["rows"].as_array().unwrap();
        println!(
            "{a} {} {} {} {:?}",
            rows.len(),
            r["status"],
            r["pads"],
            rows.first()
                .map(|v| v.to_string().chars().take(180).collect::<String>())
        );
        match a {
            "library" => assert_eq!(rows.len(), 12),
            "evidence" => {
                assert_eq!(rows.len(), 28);
                assert!(rows.iter().all(|row| row[2] == "missing datasheet"))
            }
            "drc" => assert_eq!(r["schematic_parity_checked"], true),
            "fabrication" => {
                assert_eq!(r["pads"], 70);
                assert_eq!(r["status"], "matched");
                assert_eq!(r["nets"], 23);
            }
            _ => (),
        }
    }
    let r = run("library", "Resistor_SMD:R_0805").await.unwrap();
    assert!(r["bundledMatches"].as_u64().unwrap() > 0);
}

#[tokio::test]
#[ignore = "requires isolated RGB4 and Backplane KiCad"]
async fn ipc_rgb4() {
    let root = PathBuf::from(std::env::var_os("AIROOM_REVIEW_FIXTURE").unwrap());
    let path = "RGB4/RGB4.kicad_pro";
    let d = Design::open(&root, path).unwrap();
    let run = |action: &str| {
        query(
            &root,
            request(json!({"action":action,"path":path,"revision":d.revision,
    "edits":[{"reference":"R1","before":"390","after":"470"}],
    "plan":{"parts":[["V",1,0,5],["R",1,2,1000],["R",2,0,1000]],"sweep":[0.9,1,1.1]}})),
            true,
        )
    };
    let ipc = run("ipc").await.unwrap();
    assert_eq!(ipc["rows"].as_array().unwrap().len(), 23);
    let sim = run("simulate").await.unwrap();
    println!("{sim}");
    assert!(sim["rows"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r[1] == "2.5"));
    assert_eq!(Design::open(&root, path).unwrap().revision, d.revision);
}

#[tokio::test]
#[ignore = "requires SolidCraft and OCP"]
async fn solid_lid() {
    let ws = tempfile::tempdir().unwrap();
    fs::write(ws.path().join("Board.kicad_pcb"), MECH_BOARD).unwrap();
    let mut params = json!({"action":"mechanical","path":"Board.kicad_pcb"});
    let r = query(ws.path(), request(params.clone()), false)
        .await
        .unwrap();
    params["plan"] = r["plan"].clone();
    params["plan"]["radius"] = json!(1.5);
    params["plan"]["ribs"] = json!(true);
    params["plan"]["lidScrews"] = json!(true);
    params["plan"]["plug"] = json!({"reference":"J1","width":2,"depth":2,"stop":1});
    let review = query(ws.path(), request(params.clone()), false)
        .await
        .unwrap();
    assert_eq!(review["issues"], json!([]));
    params["cad"] = json!(true);
    params["action"] = json!("save_enclosure");
    params["revision"] = r["revision"].clone();
    let v = query(ws.path(), request(params), false).await.unwrap();
    let report: Value = serde_json::from_str(
        &fs::read_to_string(
            ws.path()
                .join(v["folder"].as_str().unwrap())
                .join("review.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(report["solidcraft"]["lid.step"]["closed"], true);
    assert_eq!(report["interference"]["volume_mm3"], 0.);
    assert_eq!(
        report["interference"]["plug_mm3"],
        json!({"tray":0.,"lid":0.})
    );
}

#[test]
fn production_checks_stock_placement_and_tracks() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("T.kicad_pcb"),r#"(kicad_pcb(footprint "R"(property "Reference" "R1")(at 1 2)(layer "F.Cu")(pad "1" smd rect))
    (net 1 "SIG")(segment(start 0 0)(end 3 4)(width 0.12)(net 1))(via(drill 0.15)))"#).unwrap();
    fs::write(
        root.join("T.kicad_sch"),
        r#"(kicad_sch(symbol(property "Reference" "R1")(property "MPN" "P1")))"#,
    )
    .unwrap();
    fs::write(root.join("T.factory.json"),r#"{"source":"fixture","date":"2026-01-02","minTrace":0.2,"minDrill":0.2,"maxLength":{"SIG":4},"stock":{"P1":{"available":0,"lifecycle":"obsolete"}}}"#).unwrap();
    fs::write(
        root.join("placement.csv"),
        "Ref,PosX,PosY,Side\nR1,1,-2,bottom",
    )
    .unwrap();
    let r = production::run(&Design::open(root, "T.kicad_pcb").unwrap()).unwrap();
    assert_eq!(r["rows"].as_array().unwrap().len(), 5, "{r}");
}

#[tokio::test]
async fn batch_revision_is_atomic_and_checks_library_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let file = "board.kicad_sch";
    let sch = r#"(kicad_sch (symbol (property "Reference" "R1")(property "Value" "1k")) (symbol (property "Reference" "R2")(property "Value" "2k")))"#;
    fs::write(root.join(file), sch).unwrap();
    let base = Design::open(root, file).unwrap();
    let mut args = json!({"action":"revise","path":file,"revision":base.revision,"edits":[
        {"reference":"R1","before":"1k","after":"3k"},
        {"reference":"R2","before":"3k","after":"4k"}]});
    assert!(query(root, request(args.clone()), false).await.is_err());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    args["edits"][1]["before"] = json!("2k");
    args["note"] = json!("Rev C");
    assert!(query(root, request(args.clone()), true).await.is_err());
    let mut bad = args.clone();
    bad["edits"][1] = bad["edits"][0].clone();
    assert!(query(root, request(bad), false).await.is_err());
    let edits = serde_json::from_value::<Vec<revision::Edit>>(args["edits"].clone()).unwrap();
    let plan = revision::plan(&base, &edits, false).unwrap();
    assert_eq!(plan["schematic"][1]["value"], "4k");
    assert!(plan.get("board").is_none());
    args.as_object_mut().unwrap().remove("edits");
    let v = query(root, request(args.clone()), false).await.unwrap();
    let history = query(
        root,
        request(json!({"action":"history","path":v["project"]})),
        true,
    )
    .await
    .unwrap();
    assert_eq!(history["rows"][0][1], "current");
    assert_eq!(history["rows"][0][5], "Rev C");
    let result = fs::read_to_string(root.join(v["project"].as_str().unwrap())).unwrap();
    assert_eq!(result, sch);
    assert_eq!(fs::read_to_string(root.join(file)).unwrap(), sch);
    fs::write(root.join("part.kicad_sym"), "(kicad_symbol_lib)").unwrap();
    assert!(query(root, request(args), false).await.is_err());
}

#[test]
fn reject_untrusted_library_and_glb_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let pcb = r#"(kicad_pcb (footprint "F" (model "../outside.step")))"#;
    fs::write(root.join("board.kicad_pcb"), pcb).unwrap();
    fs::write(root.join("fp-lib-table"),r#"(fp_lib_table (lib (name "External")(type "KiCad")(uri "${KIPRJMOD}/../outside.pretty")))"#).unwrap();
    let d = Design::open(root, "board.kicad_pcb").unwrap();
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(cli::stage(&d, dir.path()).unwrap(), 1);
    assert!(!fs::read_to_string(dir.path().join("fp-lib-table"))
        .unwrap()
        .contains("outside"));
}

#[tokio::test]
#[ignore = "requires Backplane GLB runtime"]
async fn standard_step_model() {
    let tmp = tempfile::tempdir().unwrap();
    let file = "T.kicad_pcb";
    let path = tmp.path();
    fs::write(path.join(file),r#"(kicad_pcb(version 20241229)(generator "pcbnew")
 (general(thickness 1.6))(layers(0 "F.Cu" signal)(2 "B.Cu" signal)(25 "Edge.Cuts" user))
 (gr_rect(start 0 0)(end 15 10)(stroke(width 0.05)(type default))(fill no)(layer "Edge.Cuts"))
 (footprint "Resistor_SMD:R_0805_2012Metric"(layer "F.Cu")(at 6 5 90)
 (property "Reference" "R1"(at 0 0 0)(layer "F.SilkS")(effects(font(size 1 1))))
 (model "${KICAD9_3DMODEL_DIR}/Resistor_SMD.3dshapes/R_0805_2012Metric.step"(offset(xyz 0 0 0))(scale(xyz 1 1 1))(rotate(xyz 0 0 0)))))"#).unwrap();
    let r = query(path, request(json!({"action":"models","path":file})), false)
        .await
        .unwrap();
    assert_eq!(r["included"], 1);
    assert!(r["glb"].as_str().unwrap().len() > 1024);
    let a = query(path, request(json!({"action":"models","path":file})), true)
        .await
        .unwrap();
    assert!(a.get("glb").is_none());
    assert!(!a.to_string().contains("resolved_path"));
}

#[tokio::test]
async fn vertical_plug_requires_clear_window_and_top_connector() {
    let ws = tempfile::tempdir().unwrap();
    fs::write(ws.path().join("Board.kicad_pcb"), MECH_BOARD).unwrap();
    let mut req = json!({"action":"mechanical","path":"Board.kicad_pcb"});
    let base = query(ws.path(), request(req.clone()), true).await.unwrap();
    req["plan"] = base["plan"].clone();
    req["plan"]["plug"] = json!({"reference":"J1","width":4,"depth":2,"stop":1});
    let blocked = query(ws.path(), request(req.clone()), true).await.unwrap();
    assert!(blocked["issues"].to_string().contains("plug path blocked"));
    req["plan"]["plug"]["width"] = json!(2);
    assert_eq!(
        query(ws.path(), request(req.clone()), true).await.unwrap()["issues"],
        json!([])
    );
    req["plan"]["plug"]["reference"] = json!("R1");
    assert!(query(ws.path(), request(req), true).await.is_err());
}

#[tokio::test]
#[ignore = "requires bundled Backplane libraries"]
async fn library_before_project_creation() {
    let ws = tempfile::tempdir().unwrap();
    let ask = |query: &str| request(json!({"action":"library","query":query}));
    assert!(query(ws.path(), ask("R"), true).await.is_err());
    let result = query(ws.path(), ask("R_0805"), true).await.unwrap();
    assert!(result["rows"].to_string().contains("Resistor_SMD"));
    assert!(result["rows"].as_array().unwrap().len() <= 40);
    assert_eq!(fs::read_dir(ws.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn agent_discovery_is_paged_and_filtered() {
    let root = tempfile::tempdir().unwrap();
    for idx in 0..42 {
        fs::write(
            root.path().join(format!("Test{idx:02}.kicad_sch")),
            "(kicad_sch)",
        )
        .unwrap();
    }
    let first = query(root.path(), request(json!({"action":"discover"})), true)
        .await
        .unwrap();
    assert_eq!(first["matches"], 42);
    assert_eq!(first["projects"].as_array().unwrap().len(), 40);
    assert!(first.get("versions").is_none());
    let last = query(
        root.path(),
        request(json!({"action":"discover","offset":40})),
        true,
    )
    .await
    .unwrap();
    assert_eq!(last["projects"].as_array().unwrap().len(), 2);
}

#[test]
fn electrical_estimates_and_missing_coverage() {
    let text = r#"(kicad_pcb(net 1 "SIG")(net 2 "GND")(footprint "Q"(property "Reference" "Q1"))
    (segment(start 0 0)(end 10 0)(layer "F.Cu")(net 1)(width 0.2))
    (zone(net 2)(filled_polygon(layer "In1.Cu")(pts(xy -1 -1)(xy 5 -1)(xy 5 1)(xy -1 1)))))"#;
    let cfg = json!({"copperUm":35,"currentA":{"SIG":1},"microstrip":[0.1,4],"pairs":[["SIG","MISSING",0.02]],"thermal":{"Q1":[30,2,50,120]},"reference":["GND","In1.Cu"]});
    let text_out = electrical::analyse(text, Some(&cfg)).unwrap().to_string();
    for expected in [
        "24.629 mV",
        "130.00 °C",
        "over limit",
        "plane gaps 21/41",
        "incomplete",
        "51.04",
    ] {
        assert!(text_out.contains(expected), "{text_out}")
    }
    assert!(electrical::analyse(text, Some(&json!({"microstrip":[0,4]}))).is_err());
}

#[tokio::test]
#[ignore = "requires RGB4 and KiCad"]
async fn route_revision() {
    let src = PathBuf::from(std::env::var_os("AIROOM_REVIEW_FIXTURE").unwrap());
    let path = "RGB4/RGB4.kicad_pro";
    let ws = tempfile::tempdir().unwrap();
    let d = Design::open(&src, path).unwrap();
    for (key, text) in d.files {
        let dest = ws.path().join(key);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, text).unwrap()
    }
    let root = ws.path();
    let list = query(root, request(json!({"action":"route","path":path})), false)
        .await
        .unwrap();
    let req = json!({"action":"route","path":path,"revision":list["revision"],"plan":{"uuid":list["rows"][0][2],"width":0.29}});
    let r = query(root, request(req.clone()), true).await.unwrap();
    assert_eq!(r["ready"], false);
    assert!(r["rows"]
        .to_string()
        .contains("footprint_symbol_field_mismatch"));
    assert!(r.get("proposal").is_none());
    let export = request(json!({"action":"export","path":path,"revision":list["revision"]}));
    let pack = query(root, export, false).await.unwrap();
    assert_eq!(pack["pads"], 70);
    proposal::finish(root, None, pack["proposal"].as_str().unwrap(), false).unwrap();
    let duplicate = request(
        json!({"action":"native","path":path,"revision":list["revision"],"plan":{"board":[{"import_netlist":{"match_mode":"uuid"}}]}}),
    );
    assert!(query(root, duplicate, false).await.is_err());
    let sync=query(root,request(json!({"action":"native","path":path,"revision":list["revision"],"plan":{"board":[{"import_netlist":{"match_mode":"reference"}}]}})),false).await.unwrap();
    assert_eq!(sync["drc"]["errors"], 0, "{}", sync["drc"]["rows"][0]);
    proposal::finish(root, None, sync["proposal"].as_str().unwrap(), true).unwrap();
    let mut req = req;
    req["path"] = sync["project"].clone();
    req["revision"] = json!(
        Design::open(root, req["path"].as_str().unwrap())
            .unwrap()
            .revision
    );
    let file = query(root, request(req), false).await.unwrap();
    assert_eq!(file["ready"], true, "{}", file["rows"]);
    proposal::finish(root, None, file["proposal"].as_str().unwrap(), true).unwrap();
    let new = Design::open(root, file["project"].as_str().unwrap()).unwrap();
    assert_ne!(new.revision, list["revision"]);
    assert_eq!(Design::open(root, path).unwrap().revision, list["revision"]);
}

#[tokio::test]
#[ignore = "requires CAD and SolidCraft"]
async fn case_features() {
    let ws = tempfile::tempdir().unwrap();
    let path = "Board.kicad_pcb";
    for irregular in [false, true] {
        let mut board = MECH_BOARD.to_string();
        if irregular {
            board=board.replace("gr_rect(start 100 80)(end 144 124)","gr_poly(pts(xy 100 80)(xy 144 80)(xy 144 104)(xy 130 104)(xy 130 124)(xy 100 124))")
        }
        fs::write(ws.path().join(path), board).unwrap();
        let r = query(
            ws.path(),
            request(json!({"action":"mechanical","path":path})),
            false,
        )
        .await
        .unwrap();
        let mut plan = r["plan"].clone();
        plan["snaps"] = json!(!irregular);
        plan["timeline"] = json!(!irregular);
        let saved=query(ws.path(),request(json!({"action":"save_enclosure","path":path,"plan":plan,"cad":true,"revision":r["revision"]})),false).await.unwrap();
        assert_eq!(
            ws.path()
                .join(saved["folder"].as_str().unwrap())
                .join("lid.sc")
                .exists(),
            !irregular
        );
    }
}

#[tokio::test]
#[ignore = "requires RGB4, KiCad STEP and OCP"]
async fn translated_probe() {
    let root = PathBuf::from(std::env::var_os("AIROOM_REVIEW_FIXTURE").unwrap());
    let mut v = json!({"action":"mechanical","path":"RGB4/RGB4.kicad_pro"});
    v["plan"] = query(&root, request(v.clone()), true).await.unwrap()["plan"].clone();
    v["plan"]["motion"] = json!({"from":[-6,-16,6],"to":[5,-17,5],"size":[1,1,1]});
    let blocked = query(&root, request(v.clone()), true).await.unwrap();
    assert!(
        blocked["issues"].to_string().contains("motion/tray"),
        "{blocked}"
    );
    assert_eq!(blocked["coverage"]["included"], 0);
    v["plan"]["motion"] = json!({"from":[22,-3.5,20],"to":[22,-3.5,4],"size":[1,1,1]});
    let free = query(&root, request(v.clone()), true).await.unwrap();
    assert_eq!(free["issues"], json!([]), "{free}");
    assert_eq!(free["interference"]["checks"]["motion/pcba"], 0.);
    v["plan"]["motion"]["to"] = json!([22, -3.5, 0.5]);
    v["plan"]["motion"]["from"] = json!([22, -3.5, 5]);
    let conflict = query(&root, request(v), false).await.unwrap();
    assert!(
        conflict["issues"].to_string().contains("motion/pcba"),
        "{conflict}"
    );
}

#[tokio::test]
#[ignore = "requires KiCad and simulation engine"]
async fn linear_simulation() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let mut plan: Value = serde_json::from_str(include_str!("native-example.json")).unwrap();
    let mut op = plan["schematic"][1].clone();
    op.as_object_mut().unwrap().remove("sheet");
    op["add"][0]["symbol"]["pins"] = json!({"1":"VIN","2":"LED_A"});
    op["add"][1]["symbol"]["pins"] = json!({"1":"LED_A","2":"GND"});
    plan["schematic"] = json!([op]);
    plan["board"].as_array_mut().unwrap().pop();
    let r = query(root, request(json!({"action":"native","plan":plan})), false)
        .await
        .unwrap();
    proposal::finish(root, None, r["proposal"].as_str().unwrap(), true).unwrap();
    let run = |v: Value| {
        query(
            root,
            request(json!({"action":"simulate","path":r["project"],"plan":v})),
            false,
        )
    };
    let mut params = json!({"models":{"R1":["R",["1","2"],1000],"R2":["R",["1","2"],1000]},"ground":"GND","sources":[["V","/VIN","GND",5]],"target":["/LED_A",2.5],"vary":1,"sweep":[0.5,1,2]});
    let r = run(params.clone()).await.unwrap();
    assert_eq!(r["rows"][0][3], "2.5 V");
    params.as_object_mut().unwrap().remove("target");
    let report = query(
        root,
        request(json!({"action":"review","path":r["path"],"plan":{
            "simulation":{"plan":params,"net":"/LED_A","minV":2.4,"maxV":2.6}
        }})),
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        report["simulation"]["result"]["dc"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        report["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row[0] == "Simulation" && row[1] == "error")
            .count(),
        2
    );
    params["models"].as_object_mut().unwrap().remove("R2");
    assert!(run(params).await.is_err());
    let r = run(
        json!({"parts":[["V",1,0,5],["R",1,2,1000],["C",2,0,1e-6]],"pulse":1,"tran":[5e-5,0.01]}),
    )
    .await
    .unwrap();
    let wave = &r["waves"][1];
    assert!(wave["volts"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v.as_f64().unwrap() > 4.9));
    assert_eq!(
        wave["time"].as_array().unwrap().len(),
        wave["volts"].as_array().unwrap().len()
    );
}

#[tokio::test]
#[ignore = "requires RGB4 and ngspice"]
async fn rgb4_model_mapping() {
    let root = PathBuf::from(std::env::var_os("AIROOM_REVIEW_FIXTURE").unwrap());
    let mut models = json!({"C1":["C",["1","2"],1e-5],"C2":["C",["1","2"],1e-7],"J1":"port"});
    for i in 1..=18 {
        let ohms = match i {
            1..=4 => 390,
            5..=8 => 330,
            9..=12 => 270,
            13..=15 => 1000,
            _ => 47000,
        };
        models[format!("R{i}")] = json!(["R", ["1", "2"], ohms]);
    }
    for i in 1..=3 {
        models[format!("Q{i}")] = json!(["NMOS", ["3", "1", "2"], [1.5, 1.0]])
    }
    for i in 1..=4 {
        models[format!("D{i}")] = json!([
            ["D", ["1", "2"], [1e-24, 2, 1]],
            ["D", ["1", "3"], [1e-18, 2, 1]],
            ["D", ["1", "4"], [1e-24, 2, 1]]
        ])
    }
    let params = json!({"models":models,"ground":"/GND","sources":[["V","/V5_IN","/GND",5],["V","/R_IN","/GND",3.3],["V","/G_IN","/GND",0],["V","/B_IN","/GND",0]],"probe":["/R_GATE","/R_SINK","/D1_RK"]});
    let r = query(
        &root,
        request(json!({"action":"simulate","path":"RGB4/RGB4.kicad_pro","plan":params})),
        true,
    )
    .await
    .unwrap();
    let read = |name: &str| {
        r["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v[0] == name)
            .unwrap()[1]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    assert!((read("/R_GATE") - 3.3 * 47. / 48.).abs() < 1e-5);
    assert!(read("/R_SINK") < read("/D1_RK"));
}

#[tokio::test]
#[ignore = "requires OCP and standard model library"]
async fn loaded_component_blocks_motion() {
    let ws = tempfile::tempdir().unwrap();
    let file = "Assembly.kicad_pcb";
    fs::write(ws.path().join(file),r#"(kicad_pcb(version 20241229)(generator "pcbnew")
 (general(thickness 1.6))(layers(0 "F.Cu" signal)(2 "B.Cu" signal)(25 "Edge.Cuts" user))
 (gr_rect(start 0 0)(end 15 10)(stroke(width 0.05)(type default))(fill no)(layer "Edge.Cuts"))
 (footprint "Resistor_SMD:R_0805_2012Metric"(layer "F.Cu")(at 6 5 90)
 (property "Reference" "R1"(at 0 0 0)(layer "F.SilkS")(effects(font(size 1 1))))
 (pad "1" smd rect(at -1 0 90)(size 1 1.2)(layers "F.Cu"))
 (pad "2" smd rect(at 1 0 90)(size 1 1.2)(layers "F.Cu"))
 (model "${KICAD9_3DMODEL_DIR}/Resistor_SMD.3dshapes/R_0805_2012Metric.step"(offset(xyz 0 0 0))(scale(xyz 1 1 1))(rotate(xyz 0 0 0)))))"#).unwrap();
    let mut p = json!({"action":"mechanical","path":file});
    p["plan"] = query(ws.path(), request(p.clone()), false).await.unwrap()["plan"].clone();
    p["plan"]["motion"] = json!({"from":[6,-5,4],"to":[6,-5,1.85],"size":[0.3,0.3,0.2]});
    let result = query(ws.path(), request(p), true).await.unwrap();
    assert_eq!(result["coverage"]["included"], 1);
    assert!(
        result["issues"].to_string().contains("motion/pcba"),
        "{result}"
    );
}

#[tokio::test]
async fn native_edit_requires_revision_and_rejects_unsafe_names() {
    let ws = tempfile::tempdir().unwrap();
    fs::write(ws.path().join("old.kicad_pcb"), "(kicad_pcb)").unwrap();
    for req in [
        json!({"action":"native","path":"old.kicad_pcb","plan":{"board":[{"find":{"kind":"track"}}]}}),
        json!({"action":"native","plan":{"create":{"name":"../escape"}}}),
        json!({"action":"native","path":"old.kicad_pcb","plan":{"create":{"name":"overwrite"}}}),
    ] {
        assert!(query(ws.path(), request(req), true).await.is_err())
    }
}

#[tokio::test]
#[ignore = "Backplane KiCad and sibling airoom-kedit"]
async fn placement_preview_rebuilds_the_table_only_in_the_approved_copy() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let user = |req| scoped_query(root, req, false, Some("design"));
    let publish =
        |preview: &Value| request(json!({"action":"publish","proposal":preview["proposal"]}));
    let seed = user(request(
        json!({"action":"native","plan":native::example(7).unwrap()}),
    ))
    .await
    .unwrap();
    user(publish(&seed)).await.unwrap();
    let path = seed["project"].as_str().unwrap();
    let table = root.join(path).with_file_name("placement.csv");
    fs::write(&table, "stale table").unwrap();
    let old = Design::open(root, path).unwrap();
    let edit = |regenerate: bool| {
        request(json!({"action":"native","path":path,
        "revision":old.revision,"regeneratePlacement":regenerate,
        "plan":{"schematic":[{"set":"R1","value":"470"}],"board":[{"import_netlist":{"match_mode":"uuid"}}]}}))
    };
    assert!(query(root, edit(true), true).await.is_err());
    let plain = user(edit(false)).await.unwrap();
    assert!(plain["omitted"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p.as_str().unwrap().ends_with("placement.csv")));
    let preview = user(edit(true)).await.unwrap();
    assert_eq!(preview["placement"]["regenerated"], true);
    let copy = preview["project"].as_str().unwrap();
    assert!(!root.join(copy).exists());
    user(publish(&preview)).await.unwrap();
    assert_eq!(fs::read_to_string(table).unwrap(), "stale table");
    let new = Design::open(root, copy).unwrap();
    assert_eq!(preview["copyRevision"], new.revision);
    let csv = &new.files[&Path::new(copy).with_file_name("placement.csv")];
    assert!(csv.contains("470"));
    assert_eq!(
        production::run(&new).unwrap()["checks"][0],
        json!(["Placement", "clear", 0])
    );
}

#[tokio::test]
#[ignore = "Backplane KiCad bp.17.3 and sibling airoom-kedit"]
async fn native_hierarchy_route_and_approval() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let sample: Value = serde_json::from_str(include_str!("native-example.json")).unwrap();
    let preview = |plan: Value| request(json!({"action":"native","plan":plan}));
    let user = |req| scoped_query(root, req, false, Some("design"));
    let result = user(preview(sample)).await.unwrap();
    assert_eq!(result["components"], 2);
    assert_eq!(result["nets"], 2);
    assert_eq!(result["erc"]["errors"], 0);
    assert_eq!(result["drc"]["errors"], 0);
    assert_eq!(result["drc"]["schematic_parity_checked"], true);
    assert_eq!(result["views"].as_array().unwrap().len(), 4);
    let publish = || request(json!({"action":"publish","proposal":result["proposal"]}));
    assert!(scoped_query(root, publish(), true, Some("design"))
        .await
        .is_err());
    assert!(scoped_query(root, publish(), false, Some("other"))
        .await
        .is_err());
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    user(publish()).await.unwrap();
    assert!(user(publish()).await.is_err());
    let path = result["project"].as_str().unwrap();
    let d = Design::open(root, path).unwrap();
    assert!(cli::native(&d));
    assert_eq!(d.pages.len(), 2);
    let pcb = d.board.as_ref().unwrap();
    assert!(d.files[pcb].contains("(segment"));
    let edit = |plan: Value| {
        request(json!({"action":"native","path":path,"revision":d.revision,"plan":plan}))
    };
    let dry = edit(json!({"board":[{"import_netlist":{"dry_run":true}}]}));
    let inspection = query(root, dry, true).await.unwrap();
    assert_eq!(inspection["status"], "inspection");
    assert!(inspection.get("proposal").is_none());
    let plan = json!({"schematic":[{"set":"R1","sheet":"Power","value":"470"}],"board":[{"import_netlist":{"match_mode":"uuid"}}]});
    let second = user(edit(plan)).await.unwrap();
    assert_eq!(second["bom"]["added"]["count"], 1);
    assert_eq!(second["drc"]["errors"], 0);
    assert_eq!(Design::open(root, path).unwrap().revision, d.revision);
    fs::write(root.join(pcb), format!("{}\n", d.files[pcb])).unwrap();
    assert!(user(request(
        json!({"action":"publish","proposal":second["proposal"]})
    ))
    .await
    .is_err());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[tokio::test]
#[ignore = "Backplane KiCad and bundled STM32G4 library"]
async fn native_mcu_and_failed_batch() {
    let ws = tempfile::tempdir().unwrap();
    let plan = json!({"create":{"name":"Mcu","size":[60,45],"layers":4},
      "schematic":[{"add":[{"sheet":{"name":"CPU","file":"cpu.kicad_sch","at":[50.8,50.8],"size":[32,24]}}]},
        {"sheet":"CPU","add":[{"symbol":{"lib":"MCU_ST_STM32G4:STM32G431RBTx","ref":"U1","value":"STM32G431RBTx","footprint":"Package_QFP:LQFP-64_10x10mm_P0.5mm","at":[127,88.9]}}]}],
      "board":[{"import_netlist":true},{"move":"U1","to":[130,122.5]}]});
    let result = query(
        ws.path(),
        request(json!({"action":"native","plan":plan})),
        false,
    )
    .await
    .unwrap();
    assert_eq!(result["components"], 1);
    assert!(result["erc"]["errors"].as_u64().unwrap() > 0);
    let publish = request(json!({"action":"publish","proposal":result["proposal"]}));
    query(ws.path(), publish, false).await.unwrap();
    let path = result["project"].as_str().unwrap();
    let d = Design::open(ws.path(), path).unwrap();
    let text = &d.files[d.board.as_ref().unwrap()];
    assert_eq!(
        sexpr::Node::parse(text)
            .unwrap()
            .get("footprint")
            .unwrap()
            .all("pad")
            .count(),
        64
    );
    let edit = |plan: Value| {
        request(json!({"action":"native","plan":plan,"revision":d.revision,"path":path}))
    };
    let remove = json!({"delete":{"kind":"symbol","ref":"U1"},"sheet":"CPU"});
    let failed = edit(json!({"schematic":[remove],"board":[{"move":"U99","by":[1,2]}]}));
    let error = query(ws.path(), failed, false).await.unwrap_err();
    assert!(error.to_string().contains("U99"), "{error}");
    let deleted = query(
        ws.path(),
        edit(json!({"schematic":[remove],"board":[{"delete":{"kind":"footprint","ref":"U1"}}]})),
        true,
    )
    .await
    .unwrap();
    assert_eq!(deleted["components"], 0);
    assert!(deleted.get("proposal").is_none());
    assert_eq!(Design::open(ws.path(), path).unwrap().revision, d.revision);
    assert_eq!(fs::read_dir(ws.path()).unwrap().count(), 1);
}

#[test]
fn retired_operations_are_unavailable() {
    let spec = spec();
    for old in ["draft", "preflight", "example", "trial", "save_route"] {
        assert!(serde_json::from_value::<Request>(json!({"action":old})).is_err());
        assert!(!spec["inputSchema"]["properties"]["action"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == old));
    }
}
#[tokio::test]
#[ignore = "requires Backplane KiCad and Gerber worker"]
async fn native_delivery() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let sample: Value = serde_json::from_str(include_str!("native-example.json")).unwrap();
    let preview = query(
        root,
        request(json!({"action":"native","plan":sample})),
        false,
    )
    .await
    .unwrap();
    let publish =
        |v: &Value| proposal::finish(root, None, v["proposal"].as_str().unwrap(), true).unwrap();
    publish(&preview);
    let path = preview["project"].as_str().unwrap();
    let d = Design::open(root, path).unwrap();
    let mechanical = query(
        root,
        request(json!({"action":"mechanical","path":path})),
        false,
    )
    .await
    .unwrap();
    assert_eq!(mechanical["board"]["parts"].as_array().unwrap().len(), 2);
    assert_eq!(mechanical["board"]["size"][0], 45.);
    let export = || request(json!({"action":"export","path":path,"revision":d.revision}));
    assert!(query(root, export(), true).await.is_err());
    let package = query(root, export(), false).await.unwrap();
    assert_eq!(package["copper"], "matched");
    assert_eq!(package["layers"], 4);
    let folder = root.join(package["folder"].as_str().unwrap());
    assert!(!folder.exists());
    publish(&package);
    assert!(folder.join("fab/NativeDemo-B_Paste.gbr").is_file());
    assert!(folder.join("board.step").is_file());
    let guide = fs::read_to_string(folder.join("assembly-guide.txt")).unwrap();
    assert!(guide.contains(&d.revision) && guide.contains("R1") && guide.contains("R2"));
    let sums = fs::read_to_string(folder.join("SHA256SUMS")).unwrap();
    assert_eq!(
        sums.lines().count(),
        package["artifacts"].as_array().unwrap().len() + 1
    );
    for line in sums.lines() {
        use sha2::{Digest, Sha256};
        let (hash, name) = line.split_once("  ").unwrap();
        assert_eq!(
            hash,
            format!("{:x}", Sha256::digest(fs::read(folder.join(name)).unwrap()))
        );
    }
    let batch = json!({"action":"revise","path":path,"revision":d.revision,"note":"new values","edits":[{"reference":"R1","before":"1k","after":"470"},{"reference":"R2","before":"1k","after":"330"}]});
    let diff = query(root, request(batch), false).await.unwrap();
    assert_eq!(diff["bom"]["added"]["count"], 2);
    publish(&diff);
    let saved = Design::open(root, diff["project"].as_str().unwrap()).unwrap();
    assert!(saved.files[saved.board.as_ref().unwrap()].contains(r#""330""#));
    let list = query(root, request(json!({"action":"route","path":path})), false)
        .await
        .unwrap();
    let tune=query(root,request(json!({"action":"route","path":path,"revision":d.revision,"plan":{"uuid":list["rows"][0][2],"width":0.2,"extra":0.25,"bends":3}})),false).await.unwrap();
    assert_eq!(tune["ready"], true, "{}", tune["rows"]);
    publish(&tune);
    let saved = Design::open(root, tune["project"].as_str().unwrap()).unwrap();
    assert_eq!(
        reroute::plan(&saved, None).unwrap().0["rows"]
            .as_array()
            .unwrap()
            .len(),
        8
    );
    assert_eq!(Design::open(root, path).unwrap().revision, d.revision);
    let stale = query(root, export(), false).await.unwrap();
    let pcb = d.board.as_ref().unwrap();
    fs::write(root.join(pcb), format!("{}\n", d.files[pcb])).unwrap();
    assert!(proposal::finish(root, None, stale["proposal"].as_str().unwrap(), true).is_err());
    assert!(!root.join(stale["folder"].as_str().unwrap()).exists());
}
#[tokio::test]
#[ignore = "requires a legacy Planes project"]
async fn native_legacy() {
    let root = PathBuf::from(std::env::var_os("AIROOM_REVIEW_FIXTURE").unwrap());
    let path = "hw-Planes/Planes.kicad_pro";
    let original = Design::open(&root, path).unwrap();
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path().to_owned();
    assert_eq!(cli::stage(&original, &root).unwrap(), 0);
    let d = Design::open(&root, path).unwrap();
    let archive = query(
        &root,
        request(json!({"action":"blueprint","path":path})),
        false,
    )
    .await
    .unwrap();
    assert_eq!(archive["readOnly"], true);
    let value = &archive["plan"]["parts"][1]["value"];
    let preview=query(&root,request(json!({"action":"revise","path":path,"revision":d.revision,"edit":{"reference":"R1","before":value,"after":"330"}})),false).await.unwrap();
    proposal::finish(&root, None, preview["proposal"].as_str().unwrap(), true).unwrap();
    let saved = Design::open(&root, preview["project"].as_str().unwrap()).unwrap();
    assert!(saved.blueprint.is_none());
    assert!(saved.files.keys().any(|k| k.ends_with("Air.kicad_sym")));
    assert!(saved
        .files
        .keys()
        .any(|k| k.extension().is_some_and(|s| s == "kicad_mod")));
    assert_eq!(Design::open(&root, path).unwrap().revision, d.revision);
}

#[test]
fn native_net_intent_rejects_aliases_missing_extra_and_unexpected_pins() {
    for invalid in [
        json!({}),
        json!({"A":["R1"]}),
        json!({"A":[]}),
        json!({"A":["R1.1"],"B":["R1.1"]}),
        json!({"A":["R1.1"],"/A":["R2.1"]}),
    ] {
        assert!(intent::expected(&invalid).is_err());
    }
    let expected = intent::expected(&json!({"A":["R1.1","R2.1"]})).unwrap();
    let mut actual = json!({"rows":[["net","/A","R2.1 · R1.1"],["net","NC","J1.1"]]});
    assert_eq!(
        intent::compare(&actual, &expected).unwrap()["matched"],
        true
    );
    actual["rows"][0][2] = json!("R1.2 · R2.1");
    actual["rows"][1][2] = json!("J1.1 · R1.1");
    assert_eq!(intent::compare(&actual, &expected).unwrap()["total"], 3);
}

#[tokio::test]
#[ignore = "Backplane bp.17.3 and Gerber worker"]
async fn native_block_design_and_constraints() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let trial = |plan: Value| query(root, request(json!({"action":"native","plan":plan})), false);
    let sample = query(
        root,
        request(json!({"action":"native_example","index":1})),
        true,
    )
    .await
    .unwrap();
    let pins = trial(json!({"pins":{"symbols":"MCU_ST_STM32G4:STM32G431RBTx","rot":90}}))
        .await
        .unwrap();
    assert_eq!(
        pins["operations"]["pins"][0]["units"][0]["pins"]
            .as_array()
            .unwrap()
            .len(),
        64
    );
    let mut malformed = sample.clone();
    malformed["plan_apply"]["blocks"][0]["parts"][0]["lib"] = json!("Unknown:Part");
    let fail = trial(malformed).await.unwrap();
    assert_eq!(fail["status"], "blocked");
    assert!(fail.get("proposal").is_none());
    let mut wrong = sample.clone();
    wrong["expect"] = json!({"TEST_A":["R1.1","R2.2"],"TEST_B":["R1.2","R2.1"]});
    let check = trial(json!({"plan_check":wrong["plan_apply"],"expect":wrong["expect"]}))
        .await
        .unwrap();
    assert_eq!(check["operations"]["planning"]["clean"], false);
    assert!(
        check["operations"]["planning"]["counts"]["net_split"]
            .as_u64()
            .unwrap()
            > 0
    );
    let mut short = sample.clone();
    short["constraints"]["maxLength"]["/TEST_A"] = json!(1);
    let violation = trial(short).await.unwrap();
    assert_eq!(violation["status"], "blocked");
    assert_eq!(violation["pcb"]["total"], 1);
    assert!(violation.get("proposal").is_none());
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    let preview = trial(sample).await.unwrap();
    assert_eq!(preview["operations"]["planning"]["clean"], true);
    assert_eq!(preview["operations"]["audit"]["sheets"], 1);
    assert_eq!(preview["intent"]["matched"], true);
    assert_eq!(preview["pcb"]["checks"], 4);
    assert_eq!(preview["pcb"]["vias"], 1);
    assert_eq!(preview["pcb"]["filled"], 1);
    for key in ["erc", "drc"] {
        assert_eq!(preview[key]["total"], 0, "{}", preview[key])
    }
    proposal::finish(root, None, preview["proposal"].as_str().unwrap(), true).unwrap();
    let path = preview["project"].as_str().unwrap();
    let design = Design::open(root, path).unwrap();
    let pcb = design.board.as_ref().unwrap();
    assert!(design.files[&pcb.with_extension("kicad_dru")].contains("MinTrace"));
    assert!(design.files[&pcb.with_extension("kicad_pro")].contains("Test"));
    assert!(design.files[pcb].contains("ENIG"));
    let run = |plan: Value| {
        query(
            root,
            request(json!({"action":"native","path":path,"revision":design.revision,"plan":plan})),
            false,
        )
    };
    let audit = run(json!({"audit":true,"expect":wrong["expect"]}))
        .await
        .unwrap();
    assert_eq!(audit["intent"]["total"], 4);
    assert!(audit.get("proposal").is_none());
    assert!(
        run(json!({"board":[{"place_board":{"fixed":["R1"],"near":[["R2.1","R1.1",4,3]]}}]}))
            .await
            .is_err()
    );
    let fab = query(
        root,
        request(json!({"action":"export","path":path,"revision":design.revision})),
        false,
    )
    .await
    .unwrap();
    assert_eq!(fab["layers"], 6);
    assert_eq!(fab["copper"], "matched");
    proposal::finish(root, None, fab["proposal"].as_str().unwrap(), false).unwrap();
}

#[tokio::test]
#[ignore = "Backplane bp.17.3"]
async fn native_guided_layout_and_stackup() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let mut plan: Value = serde_json::from_str(include_str!("native-example.json")).unwrap();
    plan["board"].as_array_mut().unwrap().pop();
    plan["schematic"].as_array_mut().unwrap().extend([
        json!({"lib_items":{"library":"Device","query":"R","limit":2}}),
        json!({"lib_item":{"id":"Device:R"}}),
        json!({"page_settings":"A3"}),
        json!({"title_block":{"title":"Study"}}),
    ]);
    let base = query(root, request(json!({"action":"native","plan":plan})), false)
        .await
        .unwrap();
    proposal::finish(root, None, base["proposal"].as_str().unwrap(), true).unwrap();
    let path = base["project"].as_str().unwrap();
    let d = Design::open(root, path).unwrap();
    let run = |plan: Value| {
        query(
            root,
            request(json!({"action":"native","path":path,"revision":d.revision,"plan":plan})),
            false,
        )
    };
    let mut layout = json!({"board":[{"place_board":{"fixed":["R1"],"near":[["R2.1","R1.1",4,3]]},"dry_run":true}],"constraints":{"fixed":["R1"]}});
    let dry = run(layout.clone()).await.unwrap();
    assert!(dry.get("proposal").is_none());
    assert_eq!(
        dry["operations"]["board"]["results"][0]["proposed"][0]["ref"],
        "R2"
    );
    layout["board"][0]["dry_run"] = json!(false);
    let placed = run(layout).await.unwrap();
    assert_eq!(placed["pcb"]["moves"][0][0], "R2");
    assert_eq!(placed["pcb"]["moved"], 1);
    assert!(placed["proposal"].is_string());
    proposal::finish(root, None, placed["proposal"].as_str().unwrap(), false).unwrap();
    let moved = run(json!({"board":[{"move":"R1","by":[1,0]}],"constraints":{"fixed":["R1"]}}))
        .await
        .unwrap();
    assert_eq!(moved["status"], "blocked");
    assert!(moved.get("proposal").is_none());
    let swap = run(json!({"board":[{"set":"R1","footprint":"Package_TO_SOT_SMD:SOT-23"}]}))
        .await
        .unwrap_err();
    assert!(
        swap.to_string().contains("Incompatible numbered pads"),
        "{swap}"
    );
    let eight = run(json!({"board":[{"stackup":{"copper_layers":8}}]}))
        .await
        .unwrap();
    assert_eq!(eight["pcb"]["layers"], 8);
    proposal::finish(root, None, eight["proposal"].as_str().unwrap(), true).unwrap();
    let more=run(json!({"board":[{"place":{"R2":"R1.1"},"within":6},{"flip":"R2"},{"place_footprint":{"lib":"MountingHole:MountingHole_3.2mm_M3","ref":"H1","at":[105,105]}}]})).await.unwrap();
    assert_eq!(more["pcb"]["footprints"], 3);
    assert_eq!(more["pcb"]["moves"][0][2][2], "B.Cu");
    proposal::finish(root, None, more["proposal"].as_str().unwrap(), false).unwrap();
    assert_eq!(Design::open(root, path).unwrap().revision, d.revision);
}

#[test]
fn placement_angles_wrap_and_reject_wrong_or_invalid_values() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    fs::write(root.join("T.kicad_pcb"),r#"(kicad_pcb
        (footprint (property Reference R1)(at 1 2 -90)(layer F.Cu)(pad 1 smd rect))
        (footprint (property Reference R2)(transform (translate 3 4)(rotate 90))(layer B.Cu)(pad 1 smd rect)))"#).unwrap();
    for (angle, status) in [
        ("270", "clear"),
        ("-90", "clear"),
        ("90", "findings"),
        ("NaN", "findings"),
        ("", "findings"),
    ] {
        fs::write(
            root.join("placement.csv"),
            format!("Ref,PosX,PosY,Side,Rot\nR1,1,-2,top,{angle}\nR2,3,-4,bottom,-270"),
        )
        .unwrap();
        let r = production::run(&Design::open(root, "T.kicad_pcb").unwrap()).unwrap();
        assert_eq!(r["checks"][0][1], status, "{r}");
        assert_eq!(r["placementRotation"], true);
        if status == "findings" {
            assert_eq!(r["rows"][0][0], "placement rotation");
        }
    }
}

#[tokio::test]
#[ignore = "Backplane KiCad, mounting hole library and Gerber worker"]
async fn native_assembly_exclusions_round_trip() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let plan = query(
        root,
        request(json!({"action":"native_example","index":2})),
        true,
    )
    .await
    .unwrap();
    let preview = query(root, request(json!({"action":"native","plan":plan})), false)
        .await
        .unwrap();
    assert_eq!(preview["drc"]["total"], 0, "{}", preview["drc"]);
    assert_eq!(preview["pcb"]["assemblyChanged"], 5);
    assert_eq!(
        preview["pcb"]["assemblyChanges"][0],
        json!([
            "H1",
            null,
            ["boardOnly", "excludedFromBom", "excludedFromPlacement"]
        ])
    );
    proposal::finish(root, None, preview["proposal"].as_str().unwrap(), true).unwrap();
    let path = preview["project"].as_str().unwrap();
    let d = Design::open(root, path).unwrap();
    let parts = query(
        root,
        request(json!({"action":"components","path":path,"revision":d.revision})),
        true,
    )
    .await
    .unwrap();
    assert_eq!(parts["summary"]["total"], 1);
    assert_eq!(parts["summary"]["boardOnly"].as_array().unwrap().len(), 4);
    assert_eq!(parts["summary"]["excluded"], json!(["R1"]));
    assert_eq!(parts["rows"][0][0], "R2");
    let inspect = json!({"action":"native","path":path,"revision":d.revision,
        "plan":{"board":[{"find":{"kind":"footprint","board_only":true}}]}});
    let result = query(root, request(inspect), true).await.unwrap();
    let holes = result["operations"]["board"]["results"][0]["rows"]
        .as_array()
        .unwrap();
    assert_eq!(holes.len(), 4);
    assert!(holes
        .iter()
        .all(|r| r["board_only"] == true && r["in_pos"] == false && r["in_bom"] == false));
    let pack = query(
        root,
        request(json!({"action":"export","path":path,"revision":d.revision})),
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        pack["assembly"],
        json!({"boardOnly":["H1","H2","H3","H4"],"dnp":["R1"],"excludedFromBom":[],
        "excludedFromPlacement":[],"bomCount":1,"placementCount":1})
    );
    proposal::finish(root, None, pack["proposal"].as_str().unwrap(), true).unwrap();
    let dir = root.join(pack["folder"].as_str().unwrap());
    assert_eq!(pack["assemblySides"], json!({"TOP":1,"BOTTOM":0}));
    let guide = fs::read_to_string(dir.join("assembly-guide.txt")).unwrap();
    assert!(guide.contains("[ ] R2 ") && !guide.contains("[ ] R1 ") && guide.contains("H4"));
    for name in ["bom.csv", "placement.csv"] {
        let data = fs::read_to_string(dir.join(name)).unwrap();
        let rows = report::bom(&data).unwrap();
        assert_eq!(rows["rows"][0][0], "R2");
        assert_eq!(rows["rows"].as_array().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn part_writes_require_user_and_valid_references() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for action in ["component_import", "project_import", "bom_edit"] {
        assert!(query(root, request(json!({"action":action})), true)
            .await
            .unwrap_err()
            .to_string()
            .contains("Only the user"));
    }
    fs::write(
        root.join("p.kicad_sch"),
        r#"(kicad_sch (symbol (property "Reference" "R1")))"#,
    )
    .unwrap();
    let d = Design::open(root, "p.kicad_sch").unwrap();
    for plan in [
        json!({"refs":["R1","R1"],"mpn":"P"}),
        json!({"refs":["R2"],"mpn":"P"}),
        json!({"refs":["R1"],"lcsc":"ABC"}),
        json!({"refs":["R1"]}),
        json!({"refs":["R1"],"mpn":"bad\nline"}),
    ] {
        assert!(bom_edit::plan(&d, &plan, false).is_err());
    }
    let batch = json!({"refs":["R1"],"mpn":"P","dnp":false});
    let plan = bom_edit::plan(&d, &batch, false).unwrap();
    assert_eq!(plan["schematic"][0]["fields"]["MPN"], "P");
    assert!(bom_edit::plan(&d, &batch, true).is_err());
}

#[tokio::test]
#[ignore = "Backplane KiCad runtime and native worker"]
async fn bom_batch_rechecks_staged_project() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let preview = query(
        root,
        request(json!({"action":"native","plan":native::example(0).unwrap()})),
        false,
    )
    .await
    .unwrap();
    proposal::finish(root, None, preview["proposal"].as_str().unwrap(), true).unwrap();
    let path = preview["project"].as_str().unwrap();
    let base = Design::open(root, path).unwrap();
    let batch =
        json!({"refs":["R1","R2"],"manufacturer":"Example","mpn":"Part1","lcsc":"C123","dnp":true});
    let edit = query(
        root,
        request(json!({"action":"bom_edit","path":path,"revision":base.revision,"plan":batch})),
        false,
    )
    .await
    .unwrap();
    assert_eq!(edit["bom"]["added"]["count"], 2);
    assert_eq!(edit["drc"]["total"], 0);
    proposal::finish(root, None, edit["proposal"].as_str().unwrap(), true).unwrap();
    let after = Design::open(root, edit["project"].as_str().unwrap()).unwrap();
    bom_edit::plan(&after, &batch, true).unwrap();
    assert_eq!(base.revision, Design::open(root, path).unwrap().revision);
}

#[tokio::test]
async fn exact_cross_probe_and_private_notes() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    fs::write(root.join("A.kicad_sch"),r#"(kicad_sch (symbol (at 20 10) (property "Reference" "R1"))(symbol (at 40 20)(property "Reference" "R10")))"#).unwrap();
    fs::write(
        root.join("A.kicad_pcb"),
        r#"(kicad_pcb (footprint "R" (transform (translate 30 40)) (property "Reference" "R1")))"#,
    )
    .unwrap();
    let req = |r| request(json!({"action":"cross_probe","path":"A.kicad_sch","plan":{"ref":r}}));
    let found = query(root, req("R1"), true).await.unwrap();
    assert_eq!(found["matches"], 2);
    assert_eq!(found["rows"][0][4], "30");
    assert_eq!(found["rows"][1][5], "10");
    assert_eq!(query(root, req("R"), true).await.unwrap()["matches"], 0);
    let notes = || {
        request(json!({"action":"annotations","path":"A.kicad_sch","revision":found["revision"]}))
    };
    assert!(query(root, notes(), true).await.is_err());
    assert!(query(
        root,
        request(json!({"action":"annotations","path":"A.kicad_sch","revision":"stale"})),
        false
    )
    .await
    .is_err());
}

#[tokio::test]
#[ignore = "Backplane KiCad and sibling airoom-kedit"]
async fn routing_pair_geometry_approval_and_failure_diagnostics() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let native = |plan| query(root, request(json!({"action":"native","plan":plan})), false);
    let mut plan = native::example(0).unwrap();
    plan["board"][3]["width"] = json!(6);
    let blocked = native(plan).await.unwrap();
    assert_eq!(blocked["status"], "blocked");
    assert!(blocked.get("proposal").is_none());
    assert_eq!(blocked["routing"]["count"], 2);
    assert_eq!(blocked["routing"]["failures"][0]["hint"], "escape");
    let mut coupon = native::example(3).unwrap();
    let ok = native(coupon.clone()).await.unwrap();
    assert_eq!(ok["pair"]["verified"], true);
    assert_eq!(ok["operations"]["audit"]["findings"], json!([]));
    assert_eq!(ok["intent"]["matched"], true);
    assert_eq!(ok["pcb"]["segments"], 6);
    assert_eq!(ok["pcb"]["checks"], 2);
    assert_eq!(ok["pcb"]["signals"][0]["deltaMm"], 0.);
    assert!(ok["pcb"]["signals"][0]["skewPs"].as_f64().unwrap() < 1e-6);
    assert!(ok["proposal"].is_string());
    query(
        root,
        request(json!({"action":"discard","proposal":ok["proposal"]})),
        false,
    )
    .await
    .unwrap();
    coupon["routePair"]["gap"] = json!(0.05);
    let bad = native(coupon).await.unwrap();
    assert_eq!(bad["status"], "blocked");
    assert_eq!(bad["pair"]["verified"], false);
    assert!(bad.get("proposal").is_none());
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[tokio::test]
#[ignore = "Backplane KiCad and sibling airoom-kedit"]
async fn pair_layers_tuning_and_corner_skew() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let native = |plan| query(root, request(json!({"action":"native","plan":plan})), false);
    let via = native(native::example(4).unwrap()).await.unwrap();
    assert_eq!(via["pair"]["verified"], true);
    assert_eq!(via["pcb"]["vias"], 4);
    assert_eq!(via["pair"]["turns"], 8);
    let geometry = &via["pair"]["geometry"];
    assert_eq!(geometry["vias"].as_array().unwrap().len(), 4);
    assert!(geometry["segments"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s[1] == "In1.Cu"));
    assert_eq!(via["pair"]["layers"], json!(["F.Cu", "In1.Cu", "F.Cu"]));
    assert!(via["pair"]["minGapMm"].as_f64().unwrap() > 0.249998);
    assert!(via["pcb"]["signals"][0]["skewPs"].as_f64().unwrap() < 0.001);
    assert!(via["proposal"].is_string());
    query(
        root,
        request(json!({"action":"discard","proposal":via["proposal"]})),
        false,
    )
    .await
    .unwrap();
    let mut plan = native::example(3).unwrap();
    plan["board"][2] = json!({"move":"R2","rot":0,"to":[130,124]});
    let skew = native(plan).await.unwrap();
    assert_eq!(skew["status"], "blocked");
    assert_eq!(skew["drc"]["total"], 0);
    assert!(skew["pair"]["deltaMm"].as_f64().unwrap() > 0.74);
    assert!(skew.get("proposal").is_none());
}

#[tokio::test]
#[ignore = "Backplane KiCad and sibling airoom-kedit"]
async fn tune_saved_group_and_reject_crossing() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let mut plan = native::example(3).unwrap();
    plan.as_object_mut().unwrap().remove("routePair");
    plan["board"].as_array_mut().unwrap().push(json!({"add":[
        {"track":{"net":"/USB_DP","from":[108,115.9125],"to":[137,115.9125],"width":0.2,"layer":"F.Cu"}},
        {"track":{"net":"/USB_DM","from":[108,114.0875],"to":[137,114.0875],"width":0.2,"layer":"F.Cu"}}
    ]}));
    let run = |v| query(root, request(v), false);
    let b = run(json!({"action":"native","plan":plan})).await.unwrap();
    let path = &b["project"];
    run(json!({"action":"publish","proposal":b["proposal"]}))
        .await
        .unwrap();
    let inspect = json!({"action":"inspect","path":path});
    let revision = run(inspect.clone()).await.unwrap()["revision"].clone();
    let mut req = json!({"action":"native","path":path,"revision":revision,"plan":{"tuneGroup":{
        "nets":["/USB_DP","/USB_DM"],"reverse":["/USB_DM"],"bends":1,"targetMm":30}}});
    let good = run(req.clone()).await.unwrap();
    assert_eq!(good["tuning"]["verified"], true);
    for row in good["tuning"]["members"].as_array().unwrap() {
        assert_eq!(row["beforeMm"], 29.);
        assert!((row["afterMm"].as_f64().unwrap() - 30.).abs() < 1e-5);
    }
    run(json!({"action":"discard","proposal":good["proposal"]}))
        .await
        .unwrap();
    req["plan"]["tuneGroup"]["reverse"] = json!(["/USB_DP"]);
    let bad = run(req.clone()).await.unwrap();
    assert_eq!(bad["status"], "blocked");
    assert!(bad.get("proposal").is_none());
    req["plan"]["tuneGroup"]["targetMm"] = json!(28);
    assert!(run(req).await.is_err());
    assert_eq!(run(inspect).await.unwrap()["revision"], revision);
}

#[tokio::test]
#[ignore = "Backplane KiCad and sibling airoom-kedit"]
async fn bga_escape_readback_and_drc_gate() {
    let ws = tempfile::tempdir().unwrap();
    let run = |plan| {
        query(
            ws.path(),
            request(json!({"action":"native","plan":plan})),
            false,
        )
    };
    let mut plan = native::example(5).unwrap();
    let preview = run(plan.clone()).await.unwrap();
    assert_eq!(preview["escape"]["verified"], true);
    assert_eq!(preview["escape"]["viaCount"], 4);
    assert_eq!(
        preview["escape"]["geometry"]["pads"]
            .as_array()
            .unwrap()
            .len(),
        100
    );
    assert_eq!(preview["pcb"]["segments"], 8);
    assert_eq!(preview["erc"]["total"], 0);
    assert_eq!(preview["intent"]["matched"], true);
    assert!(preview["proposal"].is_string());
    query(
        ws.path(),
        request(json!({"action":"discard","proposal":preview["proposal"]})),
        false,
    )
    .await
    .unwrap();
    plan["escapeBga"]["via"]["drill"] = json!(0.2);
    let bad = run(plan).await.unwrap();
    assert_eq!(bad["status"], "blocked");
    assert_eq!(bad["escape"]["verified"], false);
    assert!(bad["drc"]["errors"].as_u64().unwrap() > 0);
    assert!(bad.get("proposal").is_none());
    assert_eq!(fs::read_dir(ws.path()).unwrap().count(), 0);
}

#[tokio::test]
#[ignore = "Backplane KiCad and sibling airoom-kedit"]
async fn pair_detour_avoids_mounting_hole() {
    let ws = tempfile::tempdir().unwrap();
    let run = |plan| {
        query(
            ws.path(),
            request(json!({"action":"native","plan":plan})),
            true,
        )
    };
    let mut plan = native::example(6).unwrap();
    let good = run(plan.clone()).await.unwrap();
    assert_eq!(good["pair"]["verified"], true);
    assert!(good["pair"]["detour"]["observedMm"].as_f64().unwrap() >= 0.3);
    assert_eq!(good["pair"]["turns"], 4);
    assert!(good["pair"]["deltaMm"].as_f64().unwrap() < 1e-5);
    assert!(good["pair"].get("geometry").is_none());
    plan["routePair"]["detour"]["maxOffset"] = json!(1);
    assert!(run(plan.clone()).await.is_err());
    plan["routePair"].as_object_mut().unwrap().remove("detour");
    assert_eq!(run(plan).await.unwrap()["status"], "blocked");
    assert_eq!(fs::read_dir(ws.path()).unwrap().count(), 0);
}

#[tokio::test]
#[ignore = "Backplane KiCad and sibling airoom-kedit"]
async fn local_reroute_checks_scope_constraints_and_source_revision() {
    let ws = tempfile::tempdir().unwrap();
    let run = |v| query(ws.path(), request(v), false);
    let mut plan = native::example(7).unwrap();
    let mut second = plan["plan_apply"]["blocks"].clone();
    for (i, block) in second.as_array_mut().unwrap().iter_mut().enumerate() {
        block["title"] = json!(format!("Fixed{i}"));
        block["parts"][0]["ref"] = json!(format!("R{}", i + 3));
        for (j, label) in block["labels"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            label["pin"] = json!(format!("R{}.{}", i + 3, j + 1));
            label["net"] = json!(format!("FIX{j}"));
        }
    }
    plan["plan_apply"]["blocks"]
        .as_array_mut()
        .unwrap()
        .extend(second.as_array().unwrap().clone());
    plan["board"].as_array_mut().unwrap().extend([
        json!({"move":"R3","to":[108,123],"rot":90}),
        json!({"move":"R4","to":[137,123],"rot":90}),
        json!({"route":["/FIX0","/FIX1"],"atomic":true,"layers":["F.Cu"],"width":0.2,"vias":false}),
    ]);
    plan.as_object_mut().unwrap().remove("expect");
    let initial = run(json!({"action":"native","plan":plan})).await.unwrap();
    assert_eq!(initial["drc"]["total"], 0);
    run(json!({"action":"publish","proposal":initial["proposal"]}))
        .await
        .unwrap();
    let inspect = json!({"action":"inspect","path":initial["project"]});
    let rev = run(inspect.clone()).await.unwrap()["revision"].clone();
    let mut r = json!({"action":"native","path":initial["project"],"revision":rev,"plan":{"optimizeLocal":{
        "ref":"R2","nets":["/DATA1","/DATA2"],"step":0.5,"radius":4,"clearance":0.25},"constraints":{"fixed":["R1","R3","R4"]}}});
    let out = run(r.clone()).await.unwrap();
    assert_eq!(out["local"]["savedMm"], 8.);
    assert_eq!(out["local"]["to"], json!([133., 115.]));
    assert_eq!(out["local"]["verified"], true);
    assert_eq!(out["pcb"]["segments"], 4);
    run(json!({"action":"discard","proposal":out["proposal"]}))
        .await
        .unwrap();
    let mut batch = r.clone();
    batch["plan"]["constraints"]["fixed"] = json!(["R1", "R3"]);
    batch["plan"]["optimizeLocal"] = json!([r["plan"]["optimizeLocal"],
        {"ref":"R4","nets":["/FIX0","/FIX1"],"step":0.5,"radius":3,"clearance":0.25}]);
    let multi = run(batch.clone()).await.unwrap();
    assert_eq!(multi["local"]["parts"].as_array().unwrap().len(), 2);
    assert_eq!(multi["local"]["verified"], true);
    assert_eq!(multi["local"]["savedMm"], 14.);
    assert_eq!(multi["drc"]["total"], 0);
    run(json!({"action":"discard","proposal":multi["proposal"]}))
        .await
        .unwrap();
    batch["plan"]["constraints"]["fixed"] = json!(["R4"]);
    let rejected = run(batch.clone()).await.unwrap();
    assert_eq!(rejected["status"], "blocked");
    assert!(rejected.get("proposal").is_none());
    batch["plan"]["optimizeLocal"][1]["nets"][0] = json!("/DATA1");
    assert!(run(batch).await.is_err());
    r["plan"]["constraints"]["fixed"] = json!(["R2"]);
    let blocked = run(r.clone()).await.unwrap();
    assert_eq!(blocked["status"], "blocked");
    assert!(blocked.get("proposal").is_none());
    r["plan"]["optimizeLocal"]["nets"] = json!(["/DATA1"]);
    assert!(run(r).await.is_err());
    assert_eq!(run(inspect).await.unwrap()["revision"], rev);
}

#[tokio::test]
#[ignore = "Backplane KiCad and sibling airoom-kedit"]
async fn alternate_layer_routes_under_surface_pad_only() {
    let ws = tempfile::tempdir().unwrap();
    let run = |plan| {
        query(
            ws.path(),
            request(json!({"action":"native","plan":plan})),
            true,
        )
    };
    let mut plan = native::example(8).unwrap();
    let result = run(plan.clone()).await.unwrap();
    assert_eq!(result["pair"]["verified"], true);
    assert_eq!(result["intent"]["matched"], true);
    assert_eq!(result["intent"]["expected"], 3);
    assert_eq!(result["erc"]["total"], 0);
    assert_eq!(result["pair"]["layers"], json!(["F.Cu", "In1.Cu", "F.Cu"]));
    assert_eq!(result["pcb"]["vias"], 4);
    assert!(result["pair"]["deltaMm"].as_f64().unwrap() < 1e-6);
    assert!(result["pair"]["detour"]["observedMm"].as_f64().unwrap() >= 0.3);
    let mut hole = native::example(6).unwrap();
    hole["routePair"]["detour"] = plan["routePair"]["detour"].clone();
    assert!(run(hole).await.is_err());
    plan["routePair"]["detour"]
        .as_object_mut()
        .unwrap()
        .remove("via");
    assert!(run(plan).await.is_err());
    assert_eq!(fs::read_dir(ws.path()).unwrap().count(), 0);
}

#[tokio::test]
#[ignore = "Backplane KiCad, kedit and gerber workers"]
async fn factory_export_uses_the_selected_rules_and_preserves_the_source() {
    let ws = tempfile::tempdir().unwrap();
    let run = |v| query(ws.path(), request(v), false);
    let design = run(json!({"action":"native","plan":native::example(5).unwrap()}))
        .await
        .unwrap();
    run(json!({"action":"publish","proposal":design["proposal"]}))
        .await
        .unwrap();
    let path = &design["project"];
    let inspect = json!({"action":"inspect","path":path});
    let rev = run(inspect.clone()).await.unwrap()["revision"].clone();
    let mut req =
        json!({"action":"production","plan":{"preset":"pcbway1oz"},"path":path,"revision":rev});
    let report = query(ws.path(), request(req.clone()), true).await.unwrap();
    assert_eq!(report["factory"]["findings"], 4);
    assert_eq!(report["matches"], 4);
    req["action"] = json!("export");
    assert!(run(req.clone())
        .await
        .unwrap_err()
        .to_string()
        .contains("Factory"));
    req["plan"]["preset"] = json!("jlcpcb1oz");
    assert!(query(ws.path(), request(req.clone()), true).await.is_err());
    let package = run(req).await.unwrap();
    assert_eq!(package["factory"]["status"], "clear");
    run(json!({"action":"publish","proposal":package["proposal"]}))
        .await
        .unwrap();
    let folder = ws.path().join(package["folder"].as_str().unwrap());
    for name in ["production.json", "review.json"] {
        let file: Value = serde_json::from_slice(&fs::read(folder.join(name)).unwrap()).unwrap();
        assert_eq!(file["factory"], package["factory"]);
    }
    assert_eq!(run(inspect).await.unwrap()["revision"], rev);
}

#[tokio::test]
#[ignore = "Backplane KiCad, kedit, SolidCraft and Open CASCADE"]
async fn solid_system_mass_pcba_case_and_budget() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let run = |v| query(root, request(v), false);
    let design = run(json!({"action":"native","plan":native::example(7).unwrap()}))
        .await
        .unwrap();
    run(json!({"action":"publish","proposal":design["proposal"]}))
        .await
        .unwrap();
    let path = design["project"].as_str().unwrap();
    let b = run(json!({"action":"mechanical","path":path}))
        .await
        .unwrap();
    let mut req = json!({"action":"solid","path":path,"revision":b["revision"],
        "plan":{"enclosure":b["plan"],"parts":[{"name":"Foot","at":[3,-8,3],"material":"Aluminum",
            "features":[{"op":"new","kind":"box","at":[0,0,0],"size":[4,4,3]}]}],
            "systemMass":{"trayDensityGcm3":1.1,"lidDensityGcm3":1.1,"boardDensityGcm3":1.85,
                "componentG":{"R1":0.01,"OLD":1},"limitG":18}}});
    let missing = run(req.clone()).await.unwrap();
    assert_eq!(missing["systemMass"]["missing"], json!(["component:R2"]));
    assert_eq!(missing["systemMass"]["unknownRefs"], json!(["OLD"]));
    assert!(missing["systemMass"].get("centerMm").is_none());
    assert!(missing.get("proposal").is_none());
    req["plan"]["systemMass"]["componentG"] = json!({"R1":0.01,"R2":0.02});
    let ok = run(req.clone()).await.unwrap();
    assert!(ok["proposal"].is_string());
    let mass = &ok["systemMass"];
    let rows = mass["items"].as_array().unwrap();
    let get = |name| rows.iter().find(|r| r["name"] == name).unwrap();
    let close = |v: &Value, w: f64| assert!((v.as_f64().unwrap() - w).abs() < 1e-6, "{v} vs {w}");
    assert_eq!(rows.len(), 6);
    let board = 45. * 30. * ok["board"]["exported"].as_f64().unwrap() * 0.00185;
    close(&get("PCB")["massG"], board);
    let tray = (50. * 35. * 15.6 - 46. * 31. * 13.6) * 0.0011;
    let lid = 50. * 35. * 2. * 0.0011;
    close(&get("Tray")["massG"], tray);
    close(&get("Lid")["massG"], lid);
    let foot = 48. * 0.0027;
    let total = foot + tray + lid + board + 0.03;
    close(&mass["massG"], total);
    let moment = foot * 5. + (tray + lid + board) * 22.5 + 0.01 * 8. + 0.02 * 37.;
    close(&mass["centerMm"][0], moment / total);
    req["plan"]["systemMass"] = json!({"pcba":{"massG":6,"x":19,"y":-10,"z":1},
        "trayDensityGcm3":1.1,"lidDensityGcm3":1.1,"limitG":18});
    let r = query(root, request(req), true).await.unwrap();
    assert_eq!(r["status"], "blocked");
    assert_eq!(r["issues"], json!(["systemMass: over_limit"]));
    let m = &r["systemMass"];
    assert_eq!(m["items"].as_array().unwrap().len(), 4);
    close(&m["massG"], foot + tray + lid + 6.);
    close(&m["marginG"], 18. - foot - tray - lid - 6.);
}

#[tokio::test]
#[ignore = "Backplane KiCad, kedit, SolidCraft and Open CASCADE"]
async fn solid_pcba_gap_overlap_coverage_and_revision() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let run = |v| query(root, request(v), false);
    let design = run(json!({"action":"native","plan":native::example(7).unwrap()}))
        .await
        .unwrap();
    run(json!({"action":"publish","proposal":design["proposal"]}))
        .await
        .unwrap();
    let path = design["project"].as_str().unwrap();
    let d = Design::open(root, path).unwrap();
    let mut req = json!({"action":"solid","path":path,"revision":d.revision,
        "plan":{"clearance":0.5,"parts":[{"name":"Foot","at":[3,-8,-4],"features":[
        {"op":"new","kind":"box","at":[0,0,0],"size":[4,4,3]}]}]}});
    let free = run(req.clone()).await.unwrap();
    assert_eq!(free["coverage"]["included"], 2);
    let checked = run(json!({"action":"review","path":path,"plan":{"assembly":req["plan"]}}))
        .await
        .unwrap();
    assert_eq!(checked["assembly"]["status"], "clear");
    assert!(checked["checks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c[0] == "Assembly" && c[1] == "screened"));
    assert!(free["fixedMeshes"][0]["mesh"].as_str().unwrap().len() > 100);
    let mut shell = req.clone();
    shell["plan"]["enclosure"] = run(json!({"action":"mechanical","path":path}))
        .await
        .unwrap()["plan"]
        .clone();
    shell["plan"]["parts"][0]["at"][2] = json!(3);
    shell["plan"]["parameters"] = json!({"Lift":"PCB_T + 1.4"});
    shell["plan"]["enclosure"]["formulas"] = json!({"headroom":"Lift + 5"});
    shell["plan"]["parts"][0]["formulas"] = json!({"at.2":"Lift"});
    let mut resolve = shell.clone();
    resolve["action"] = json!("solid_resolve");
    let calc = run(resolve.clone()).await.unwrap();
    assert_eq!(calc["plan"]["enclosure"]["headroom"], 8.);
    assert_eq!(calc["parameters"]["values"]["PCB_T"], 1.6);
    resolve["revision"] = json!("stale");
    assert!(run(resolve).await.is_err());
    let enclosed = run(shell.clone()).await.unwrap();
    assert_eq!(enclosed["status"], "clear");
    assert_eq!(enclosed["fixedMeshes"].as_array().unwrap().len(), 3);
    assert!(enclosed["checks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["pair"] == json!(["Foot", "Lid"])));
    let mut wired = shell.clone();
    wired["plan"]["cables"] = json!([{"points":[[12,-5,1],[30,-5,1],[30,-23,1]],
        "diameter":3,"radius":6,"minRadius":5,"allowance":10}]);
    let through = run(wired).await.unwrap();
    assert!(through.get("proposal").is_none());
    assert_eq!(through["fixedMeshes"][3]["name"], "Cable#1");
    assert!(through["checks"].as_array().unwrap().iter().any(|r| {
        r["pair"] == json!(["PCBA", "Cable#1"])
            && r["status"] == "overlap"
            && r["minimum"].as_f64().unwrap() >= 0.5
    }));
    shell["plan"]["parameters"]["Lift"] = json!("PCB_T + 7.4");
    shell["plan"]["enclosure"]["formulas"]["headroom"] = json!("8");
    let conflict = run(shell).await.unwrap();
    assert!(conflict.get("proposal").is_none());
    assert!(conflict["checks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["pair"] == json!(["Foot", "Lid"]) && r["status"] == "overlap"));
    let mut sweep = req.clone();
    sweep["plan"]["motion"] = json!({"part":"Foot","pivot":[0,0,0],"axis":[0,0,1],"angle":0,
        "travel":[0,0,16],"steps":2,"adaptive":true,"joint":{"kind":"slider","limits":[0,16]}});
    let transit = query(root, request(sweep), true).await.unwrap();
    assert_eq!(transit["motion"]["sweep"]["status"], "blocked");
    assert!(transit.get("fixedMeshes").is_none());
    assert!(transit["motion"]["frames"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["status"] == "overlap" && f["pair"][1] == "PCBA"));
    assert_eq!(free["checks"][0]["gap"], 1.);
    assert!(free["checks"][0]["minimum"].as_f64().unwrap() >= 0.5);
    req["plan"]["parts"][0]["at"][2] = json!(-2);
    let hit = run(req.clone()).await.unwrap();
    assert!((hit["checks"][0]["overlap"].as_f64().unwrap() - 16.).abs() < 1e-5);
    assert!(hit.get("proposal").is_none());
    let pcb = root.join(d.board.unwrap());
    let text = fs::read_to_string(&pcb).unwrap();
    let missing = text.replacen(".step\"", "-absent.step\"", 1);
    assert_ne!(text, missing);
    fs::write(pcb, missing).unwrap();
    assert!(run(json!({"action":"publish","proposal":free["proposal"]}))
        .await
        .is_err());
    assert!(!root.join(free["folder"].as_str().unwrap()).exists());
    req["revision"] = json!(Design::open(root, path).unwrap().revision);
    req["plan"]["parts"][0]["at"][2] = json!(-4);
    let partial = run(req).await.unwrap();
    assert_eq!(partial["coverage"]["included"], 1);
    assert_eq!(partial["status"], "blocked");
    assert!(partial.get("proposal").is_none());
}

fn linked_board() -> String {
    MECH_BOARD.replace(r#"(at 104 85 90)"#,r#"(property "Reference" "H1")(at 104 85 90)"#)
        .replace(r#"(footprint "LED""#,r#"(footprint "Mount"(property "Reference" "H2")(at 139 86)(pad "" np_thru_hole circle(at 0 0)(drill 2.7)))
(footprint "LED""#)
}

#[tokio::test]
async fn enclosure_rebinds_ports_and_posts_after_hole_order_changes() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let path = "Board.kicad_pcb";
    let board = linked_board();
    fs::write(root.join(path), &board).unwrap();
    let get = |plan: Option<Value>, agent| {
        query(
            root,
            request(json!({"action":"mechanical","path":path,"plan":plan})),
            agent,
        )
    };
    let first = get(None, false).await.unwrap();
    assert_eq!(first["plan"]["mountRefs"], json!(["H1", "H2"]));
    let mut plan = first["plan"].clone();
    plan["mountRefs"] = json!(["H1"]);
    plan["lidScrews"] = json!(true);
    plan["openings"] = json!([]);
    plan["ports"] = json!([{"reference":"J1","face":"north","clearance":0.5,"plug":{"width":2,"height":4,"projection":5}},{"reference":"D1","face":"top","clearance":1}]);
    let a = get(Some(plan.clone()), true).await.unwrap();
    assert_eq!(a["issues"], json!([]));
    assert_eq!(a["links"]["ports"][0]["rect"], json!([22., 4.1, 3., 6.]));
    assert_eq!(a["links"]["ports"][0]["spare"], 0.);
    assert_eq!(a["links"]["mounts"][0]["index"], 1);
    assert!(a.get("shapes").is_none());
    let changed = board
        .replace("104 85", "108 119")
        .replace("122 83.5", "127 83.5")
        .replace("113 92", "118 92");
    fs::write(root.join(path), &changed).unwrap();
    let b = get(Some(plan.clone()), false).await.unwrap();
    assert_eq!(b["issues"], json!([]));
    assert_eq!(b["links"]["ports"][0]["rect"][0], 27.);
    assert_eq!(b["links"]["ports"][1]["rect"], json!([18., 12., 4., 4.]));
    assert_eq!(
        b["links"]["mounts"][0],
        json!({"reference":"H1","index":2,"hole":[8.,38.,2.7]})
    );
    let posts: Vec<_> = b["shapes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["bore"].as_f64().unwrap() > 0.)
        .collect();
    assert_eq!(posts.len(), 2);
    assert!(posts.iter().all(|s| s["at"][0] == 8. && s["at"][1] == -38.));
    assert_eq!(a["plan"], b["plan"]);
    assert!(query(root,request(json!({"action":"save_enclosure","path":path,"revision":a["revision"],"plan":plan,"cad":a["cad"]})),false).await.is_err());
    for bad in [
        changed.replace("H1", "H2"),
        changed.replace("H2", "H1"),
        changed.replace("D1", "J1"),
        changed.replace("J1", "J9"),
        changed.replace(
            "(drill 2.7))",
            "(drill 2.7))(pad \"\" np_thru_hole circle(at 0 0)(drill 2.7))",
        ),
    ] {
        fs::write(root.join(path), bad).unwrap();
        assert!(get(Some(plan.clone()), false).await.is_err());
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[tokio::test]
async fn linked_side_plugs_check_four_axes_back_side_and_blocked_paths() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let path = "Board.kicad_pcb";
    fs::write(root.join(path), linked_board()).unwrap();
    let mut req = json!({"path":path,"action":"mechanical"});
    let get = |r: &Value| query(root, request(r.clone()), false);
    let first = get(&req).await.unwrap();
    let mut plan = first["plan"].clone();
    plan["openings"] = json!([]);
    plan["heights"] = json!({"J1":4});
    plan["ports"] =
        json!([{"reference":"J1","face":"north","clearance":0.5,"plug":{"width":2.6,"height":4}}]);
    for (face, expected, reach) in [
        ("north", [20.7, -2.5, 1.6], 5.),
        ("south", [20.7, -51.5, 1.6], 42.),
        ("west", [-7.5, -4.8, 1.6], 23.5),
        ("east", [23., -4.8, 1.6], 23.5),
    ] {
        plan["ports"][0]["face"] = json!(face);
        req["plan"] = plan.clone();
        let r = get(&req).await.unwrap();
        let port = &r["links"]["ports"][0];
        assert_eq!(port["reach"], reach);
        for (i, n) in expected.into_iter().enumerate() {
            assert!((port["sweep"]["at"][i].as_f64().unwrap() - n).abs() < 1e-8);
        }
    }
    plan["ports"][0]["face"] = json!("north");
    req["plan"] = plan.clone();
    assert_eq!(get(&req).await.unwrap()["issues"], json!([]));
    for (key, n, msg) in [
        ("projection", 4.9, "too short"),
        ("width", 2.61, "0.2 mm"),
        ("height", 4.3, "crosses PCB"),
    ] {
        req["plan"] = plan.clone();
        req["plan"]["ports"][0]["plug"][key] = json!(n);
        let r = get(&req).await.unwrap();
        assert!(r["issues"].to_string().contains(msg), "{r}");
        let save = json!({"path":path,"action":"save_enclosure","revision":first["revision"],"plan":req["plan"],"cad":first["cad"]});
        assert!(get(&save).await.is_err());
    }
    req["plan"] = plan.clone();
    req["plan"]["ports"][0]["face"] = json!("west");
    req["plan"]["lidScrews"] = json!(true);
    assert!(get(&req).await.unwrap()["issues"]
        .to_string()
        .contains("near post"));
    req["plan"]["ports"] =
        json!([{"reference":"R1","face":"east","clearance":0.5,"plug":{"width":2,"height":0.8}}]);
    assert_eq!(
        get(&req).await.unwrap()["links"]["ports"][0]["rect"][1],
        -0.45
    );
    req["plan"]["ports"][0]["face"] = json!("top");
    assert!(get(&req).await.is_err());
    req["plan"] = plan.clone();
    req["plan"]["mounts"] = json!([1]);
    assert!(get(&req).await.is_err());
    req["plan"] = plan;
    fs::write(root.join(path), linked_board().replace("113 92", "122 81")).unwrap();
    assert!(get(&req).await.unwrap()["issues"]
        .to_string()
        .contains("near D1"));
}

#[tokio::test]
#[ignore = "requires SolidCraft and OCP"]
async fn linked_plugs_retain_independent_step_checks() {
    let ws = tempfile::tempdir().unwrap();
    let path = "Board.kicad_pcb";
    fs::write(ws.path().join(path), linked_board()).unwrap();
    let r = query(
        ws.path(),
        request(json!({"path":path,"action":"mechanical"})),
        false,
    )
    .await
    .unwrap();
    let mut plan = r["plan"].clone();
    plan["timeline"] = json!(true);
    plan["plug"] = json!({"reference":"D1","width":2,"depth":2,"stop":1});
    plan["ports"] = json!([{"reference":"J1","face":"north","clearance":0.5,"plug":{"width":2.0,"height":4.0}}]);
    let saved=query(ws.path(),request(json!({"path":path,"action":"save_enclosure","revision":r["revision"],"plan":plan,"cad":true})),false).await.unwrap();
    let dir = ws.path().join(saved["folder"].as_str().unwrap());
    let review: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("review.json")).unwrap()).unwrap();
    for name in ["plug", "plug2"] {
        for body in ["tray", "lid"] {
            assert_eq!(
                review["interference"]["checks"][format!("{name}/{body}")],
                0.
            );
        }
    }
    assert_eq!(review["links"]["ports"][0]["reach"], 5.);
    assert!(dir.join("tray.sc").exists());
    assert_eq!(saved["plan"]["ports"], plan["ports"]);
}

fn screw_example() -> Value {
    json!({"diameter":2.5,"length":4,"lengthTolerance":0.1,"gripTolerance":0.2,
        "minEngagement":2,"tipClearance":0.5,"headDiameter":4.5,"headHeight":2,
        "driverDiameter":4,"reach":15,"handleDiameter":18})
}

#[tokio::test]
async fn enclosure_screw_stack_tolerance_and_tool_access_gate_saving() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let path = "Board.kicad_pcb";
    fs::write(root.join(path), linked_board()).unwrap();
    let inspect = |plan: Value| {
        query(
            root,
            request(json!({"path":path,"action":"mechanical","plan":plan})),
            true,
        )
    };
    let current = inspect(Value::Null).await.unwrap();
    let mut plan = current["plan"].clone();
    assert!(current["links"].get("screws").is_none());
    plan["screw"] = screw_example();
    let r = inspect(plan.clone()).await.unwrap();
    assert_eq!(r["issues"], json!([]));
    let m = &r["links"]["screws"][0];
    assert_eq!(m["reference"], "H1");
    for (v, expected) in [
        (&m["radialGap"], 0.1),
        (&m["tipGap"], 1.3),
        (&m["lengthRange"][0], 3.9),
        (&m["lengthRange"][1], 4.8),
        (&m["minReach"], 6.2),
        (&m["penetration"][0], 2.1),
        (&m["penetration"][1], 2.7),
    ] {
        assert!((v.as_f64().unwrap() - expected).abs() < 1e-8);
    }
    for length in [3.9, 4.8] {
        let mut limit = plan.clone();
        limit["screw"]["length"] = json!(length);
        limit["screw"]["reach"] = json!(6.2);
        assert_eq!(inspect(limit).await.unwrap()["issues"], json!([]));
    }
    let mut impossible = plan.clone();
    impossible["screw"]["minEngagement"] = json!(3.);
    let failed = inspect(impossible).await.unwrap();
    assert!(failed["links"]["screws"][0]["lengthRange"].is_null());
    assert_ne!(failed["issues"], json!([]));
    for (key, value, reason) in [
        ("length", 3.8, "minimum penetration"),
        ("length", 4.9, "bottom clearance"),
        ("diameter", 2.7, "through hole"),
        ("diameter", 2., "pilot"),
        ("headHeight", 8., "too high"),
        ("headDiameter", 2.6, "full seat"),
        ("driverDiameter", 10., "driver path near tray wall"),
        ("reach", 3., "handle path near tray wall"),
    ] {
        let mut bad = plan.clone();
        bad["screw"][key] = json!(value);
        let result = inspect(bad.clone()).await.unwrap();
        assert!(
            result["issues"].to_string().contains(reason),
            "{key} {result}"
        );
        let save = json!({"path":path,"action":"save_enclosure","revision":current["revision"],"plan":bad,"cad":current["cad"]});
        assert!(query(root, request(save), false).await.is_err());
    }
    for (key, value) in [
        ("lengthTolerance", 4.),
        ("gripTolerance", 1.6),
        ("minEngagement", 0.),
        ("handleDiameter", 2.),
        ("reach", 301.),
        ("extra", 1.),
    ] {
        let mut bad = plan.clone();
        bad["screw"][key] = json!(value);
        assert!(inspect(bad).await.is_err());
    }
    plan["lidScrews"] = json!(true);
    plan["screw"]["length"] = json!(14);
    plan["screw"]["reach"] = json!(3);
    let r = inspect(plan.clone()).await.unwrap();
    assert_eq!(r["issues"], json!([]));
    assert_eq!(r["links"]["screws"][0]["grip"], 11.6);
    fs::write(root.join(path), linked_board().replace("104 85", "108 119")).unwrap();
    let moved = inspect(plan.clone()).await.unwrap();
    assert_eq!(moved["links"]["screws"][0]["hole"], json!([8., 38., 2.7]));
    assert_eq!(moved["links"]["screws"][0]["index"], 2);
    plan["lidScrews"] = json!(false);
    plan["mountRefs"] = json!([]);
    assert!(inspect(plan).await.is_err());
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[tokio::test]
async fn screw_access_checks_component_height_and_seated_plug_conflict() {
    let ws = tempfile::tempdir().unwrap();
    let path = "Board.kicad_pcb";
    fs::write(
        ws.path().join(path),
        linked_board().replace("113 92", "109 84"),
    )
    .unwrap();
    let get = |plan: Value| {
        query(
            ws.path(),
            request(json!({"path":path,"action":"mechanical","plan":plan})),
            false,
        )
    };
    let mut p = get(Value::Null).await.unwrap()["plan"].clone();
    p["screw"] = screw_example();
    p["screw"]["driverDiameter"] = json!(8.);
    assert_eq!(get(p.clone()).await.unwrap()["issues"], json!([]));
    p["heights"] = json!({"D1":4});
    let blocked = get(p.clone()).await.unwrap();
    assert_eq!(blocked["issues"], json!(["#1 · driver path near D1"]));
    p["screw"]["driverDiameter"] = json!(4);
    p["openings"] = json!([[9, 4, 6, 4]]);
    p["plug"] = json!({"reference":"D1","width":5.5,"depth":2,"stop":1});
    assert!(get(p).await.unwrap()["issues"]
        .to_string()
        .contains("obstructs plug"));
}

#[tokio::test]
#[ignore = "requires KiCad, OCP and standard model library"]
async fn screw_step_detects_offset_component_and_excludes_removed_lid() {
    let ws = tempfile::tempdir().unwrap();
    let path = "Access.kicad_pcb";
    fs::write(ws.path().join(path),r#"(kicad_pcb(version 20241229)(generator "pcbnew")
 (general(thickness 1.6))(layers(0 "F.Cu" signal)(2 "B.Cu" signal)(25 "Edge.Cuts" user))
 (gr_rect(start 0 0)(end 22 16)(stroke(width 0.05)(type default))(fill no)(layer "Edge.Cuts"))
 (footprint "Mount"(layer "F.Cu")(at 6 7)(property "Reference" "H1")
 (pad "" np_thru_hole circle(at 0 0)(size 2.7 2.7)(drill 2.7)(layers "*.Cu" "*.Mask")))
 (footprint "Resistor_SMD:R_0805_2012Metric"(layer "F.Cu")(at 13 7)
 (property "Reference" "R1"(at 0 0 0)(layer "F.SilkS")(effects(font(size 1 1))))
 (pad "1" smd rect(at -1 0)(size 1 1.2)(layers "F.Cu"))
 (pad "2" smd rect(at 1 0)(size 1 1.2)(layers "F.Cu"))
 (model "${KICAD9_3DMODEL_DIR}/Resistor_SMD.3dshapes/R_0805_2012Metric.step"(offset(xyz -3 0 3))(scale(xyz 1 1 1))(rotate(xyz 0 0 0)))))"#).unwrap();
    let get = |plan: Value| {
        query(
            ws.path(),
            request(json!({"path":path,"action":"mechanical","plan":plan})),
            false,
        )
    };
    let current = get(Value::Null).await.unwrap();
    let mut p = current["plan"].clone();
    p["screw"] = screw_example();
    p["screw"]["driverDiameter"] = json!(8.);
    p["solidCheck"] = json!(true);
    let r = get(p.clone()).await.unwrap();
    let checks = &r["interference"]["checks"];
    assert!(
        checks["screw#1/driver/pcba"].as_f64().unwrap() > 0.01,
        "{r}"
    );
    assert!(checks.get("screw#1/driver/lid").is_none());
    assert_eq!(checks["screw#1/seated/lid"], 0.);
    assert_eq!(r["issues"], json!(["STEP collision: screw#1/driver/pcba"]));
    let save = |plan: Value| {
        query(
            ws.path(),
            request(
                json!({"path":path,"action":"save_enclosure","revision":current["revision"],"plan":plan,"cad":true}),
            ),
            false,
        )
    };
    assert!(save(p.clone()).await.is_err());
    p["screw"]["driverDiameter"] = json!(4);
    let saved = save(p.clone()).await.unwrap();
    let dir = ws.path().join(saved["folder"].as_str().unwrap());
    let review: Value =
        serde_json::from_slice(&fs::read(dir.join("review.json")).unwrap()).unwrap();
    assert_eq!(review["interference"]["checks"]["screw#1/driver/pcba"], 0.);
    for (key, expected) in p["screw"].as_object().unwrap() {
        assert_eq!(
            review["plan"]["screw"][key].as_f64(),
            expected.as_f64(),
            "{key}"
        );
    }
}

#[tokio::test]
#[ignore = "Backplane KiCad, kedit and gerber workers"]
async fn review_distinguishes_project_from_shifted_saved_drills() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let run = |v| query(root, request(v), false);
    let design = run(json!({"action":"native","plan":native::example(2).unwrap()}))
        .await
        .unwrap();
    run(json!({"action":"publish","proposal":design["proposal"]}))
        .await
        .unwrap();
    let path = design["project"].as_str().unwrap();
    let d = Design::open(root, path).unwrap();
    let dir = tempfile::tempdir().unwrap();
    fabrication::generate(&d, dir.path(), true).await.unwrap();
    let fab = root.join(d.board.as_ref().unwrap().with_file_name("fab"));
    fs::create_dir(&fab).unwrap();
    let mut npth = None;
    for file in fs::read_dir(dir.path().join("fab")).unwrap() {
        let file = file.unwrap();
        let to = fab.join(file.file_name());
        fs::copy(file.path(), &to).unwrap();
        if to.to_string_lossy().ends_with("-NPTH.drl") {
            npth = Some(to);
        }
    }
    let req = json!({"action":"review","path":path,"revision":d.revision});
    let good = run(req.clone()).await.unwrap();
    assert_eq!(good["drills"]["status"], "matched", "{good}");
    let file = npth.unwrap();
    let text = fs::read_to_string(&file).unwrap();
    let hit = text.lines().find(|s| s.starts_with('X')).unwrap();
    let (x, y) = hit[1..].split_once('Y').unwrap();
    let shifted = format!("X{:.6}Y{y}", x.parse::<f64>().unwrap() + 0.1);
    fs::write(file, text.replacen(hit, &shifted, 1)).unwrap();
    let changed = query(root, request(req), true).await.unwrap();
    assert_eq!(good["revision"], changed["revision"]);
    assert_ne!(good["batchRevision"], changed["batchRevision"]);
    assert_ne!(good["contextId"], changed["contextId"]);
    assert_eq!(changed["drills"]["missing"], 1);
    assert_eq!(changed["drills"]["extra"], 1);
    assert!(changed["summary"]["errors"].as_u64().unwrap() >= 2);
    assert!(changed["checks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r[0] == "Batch" && r[1] != "matched"));
}

#[tokio::test]
#[ignore = "Backplane KiCad and sibling airoom-kedit"]
async fn ranked_local_proposals_preserve_approval_and_rules() {
    let ws = tempfile::tempdir().unwrap();
    let root = ws.path();
    let sample = native::example(7).unwrap();
    let x = query(
        root,
        request(json!({"action":"native","plan":sample})),
        false,
    )
    .await
    .unwrap();
    proposal::finish(root, None, x["proposal"].as_str().unwrap(), true).unwrap();
    let path = x["project"].as_str().unwrap();
    let d = Design::open(root, path).unwrap();
    let mut req = json!({"action":"native","path":path,"revision":d.revision,"plan":{
        "optimizeLocal":{"ref":"R2","nets":["/DATA1","/DATA2"],"radius":4,"step":0.5,"clearance":0.25},
        "constraints":{"fixed":["R1"]},"search":{"viaCostMm":2}
    }});
    let preview = query(root, request(req.clone()), false).await.unwrap();
    assert_eq!(preview["search"]["winner"], 1);
    assert_eq!(preview["search"]["scoreMm"], 50.);
    assert_eq!(preview["search"]["trials"].as_array().unwrap().len(), 3);
    proposal::finish(root, None, preview["proposal"].as_str().unwrap(), false).unwrap();
    req["plan"]["constraints"]["maxLength"] = json!({"/DATA1":20});
    let blocked = query(root, request(req), true).await.unwrap();
    assert_eq!(blocked["status"], "blocked");
    assert!(blocked.get("proposal").is_none());
    assert!(blocked["search"]["trials"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["scoreMm"].is_null()));
    assert_eq!(Design::open(root, path).unwrap().revision, d.revision);
}
