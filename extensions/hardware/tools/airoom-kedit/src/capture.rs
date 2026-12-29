use crate::{sch_audit as audit, sch_plan as layout, sch_sym::Libs};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::Path};

pub const COMMANDS: &[&str] = &[
    "pins",
    "plan_check",
    "plan_apply",
    "audit",
    "expect",
    "constraints",
];

pub fn describe(key: &str) -> Value {
    let example = json!({"blocks":[{"title":"Input","parts":[{"lib":"Device:R","ref":"R1","at":[0,0],"fp":"Resistor_SMD:R_0805_2012Metric","value":"1k","mpn":"DEMO"}],"labels":{"R1.1":"IN","R1.2":"OUT"}}]});
    match key {
        "pins" => {
            json!({"pins":{"symbols":"Device:R","rot":90,"mm":false},"units":"1.27 mm unless mm is true"})
        }
        "audit" => {
            json!({"audit":true,"scope":"Saved sheets, geometric checks in mm. Supply path and revision."})
        }
        "constraints" => {
            json!({"constraints":{"minWidth":{"/A":0.2},"maxLength":{"/A":15},"maxVias":{"/A":1},"matchLength":[["/A","/B",0.25]],"fixed":["J1"]},"scope":"Use exact PCB net names. Straight track totals in mm, no vias or arcs in length. Fixed references require an existing board."})
        }
        "expect" => {
            json!({"expect":{"/IN":["R1.1","R2.1"]},"scope":"Full expected netlist. Extra multi-pin nets and mismatches block approval."})
        }
        "plan_check" => {
            json!({"plan_check":example,"units":"1.27 mm, local to each block, y down. Inline data only. Optional sibling expect."})
        }
        _ => {
            json!({"create":{"name":"Demo","size":[45,30]},"plan_apply":example,"scope":"New root sheet only. Same units as plan_check. Set board for PCB operations."})
        }
    }
}

pub fn support(runtime: &Path) -> std::path::PathBuf {
    runtime.join(if cfg!(target_os = "macos") {
        "KiCad.app/Contents/SharedSupport"
    } else {
        "share/kicad"
    })
}

pub fn libraries(runtime: &Path) -> Libs {
    let runtime = support(runtime);
    Libs::installed_only(&[
        runtime.join("symbols"),
        runtime.join("backplane-library"),
    ])
}

pub fn check(
    libs: &Libs,
    data: &Value,
    expect: Option<&Value>,
    draw: bool,
) -> Result<(Value, Vec<Value>), String> {
    if !data.is_object() || data.get("path").is_some() || data.get("netclasses").is_some() {
        return Err("Use inline block data. Set board net classes with netclass".into());
    }
    crate::guard(data)?;
    let blocks = data["blocks"].as_array().ok_or("Expected blocks")?;
    let mut titles = BTreeSet::new();
    if blocks.is_empty()
        || blocks.len() > 64
        || blocks.iter().any(|b| {
            let t = b["title"].as_str().unwrap_or("").trim();
            t.is_empty() || !titles.insert(t) || !b["parts"].is_array()
        })
    {
        return Err("Use 1–64 blocks with unique titles and parts arrays".into());
    }
    let wanted = expect.map(audit::read_expect).transpose()?;
    let mut plan = layout::Plan::new(data, libs, false);
    let (mut findings, nets) = layout::findings(&mut plan, wanted.as_deref(), false);
    if plan.parts.is_empty() && findings.is_empty() {
        return Err("Empty circuit".into());
    }
    for f in &mut findings {
        f.message = layout::to_units(&f.message, &plan);
    }
    let mut report = audit::report(&findings, 40, &|at| plan.place_of(at));
    let clean = !plan.parts.is_empty() && findings.iter().all(|f| f.advice);
    report["clean"] = json!(clean);
    report["parts"] = json!(plan.parts.len());
    report["paper"] = json!(plan.paper);
    report["rows"] = plan.rows.clone();
    report["nets"] = json!(nets.iter().take(64).collect::<Vec<_>>());
    report["netCount"] = json!(nets.len());
    report["blocks"] = json!(plan
        .local
        .iter()
        .map(|(b, _, _, t)| json!({"title":t,"boxMm":[b.x0,b.y0,b.x1,b.y1]}))
        .collect::<Vec<_>>());
    let ops = if draw && clean {
        layout::ops(&plan)
    } else {
        vec![]
    };
    if ops.len() > 256 {
        return Err("Drawing expanded to more than 256 operations".into());
    }
    Ok((report, ops))
}

pub fn sheets(dir: &Path) -> Result<Value, String> {
    // Audit only staged files, never follow arbitrary paths embedded in a sheet.
    let mut todo = vec![dir.to_owned()];
    let mut files = BTreeSet::new();
    while let Some(path) = todo.pop() {
        for e in fs::read_dir(path).map_err(crate::err)? {
            let e = e.map_err(crate::err)?;
            let t = e.file_type().map_err(crate::err)?;
            if t.is_dir() {
                todo.push(e.path())
            } else if t.is_file() && e.path().extension().is_some_and(|x| x == "kicad_sch") {
                files.insert(e.path());
            }
        }
    }
    let mut findings = vec![];
    let mut skipped = vec![];
    for file in &files {
        let name = file
            .strip_prefix(dir)
            .map_err(crate::err)?
            .to_string_lossy();
        let data = fs::read(file).map_err(crate::err)?;
        if crate::sexpr::forms(&data).is_none() {
            skipped.push(name.to_string());
            continue;
        }
        let sheet = audit::sheet(&name, &data);
        let cost = sheet.wires.len()
            + sheet.labels.len()
            + sheet.texts.len()
            + sheet
                .symbols
                .iter()
                .map(|s| 1 + s.pins.len())
                .sum::<usize>();
        if cost > 5000 || findings.len() > 4000 {
            skipped.push(name.to_string());
            continue;
        }
        let start = findings.len();
        audit::audit(&sheet, &mut findings);
        for f in &mut findings[start..] {
            f.message = format!("{} · {}", name, f.message);
        }
    }
    let mut report = audit::report(&findings, 40, &|pt| json!(pt));
    report["sheets"] = json!(files.len() - skipped.len());
    report["skipped"] = json!(skipped);
    Ok(report)
}
