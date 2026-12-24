use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fit {
    bore: [f64; 2],
    shaft: [f64; 2],
    required: [f64; 2],
    source: String,
}

impl Fit {
    pub(super) fn valid(&self) -> bool {
        let range = |[lo, hi]: [f64; 2]| 0. < lo && lo <= hi && hi <= 1000.;
        range(self.bore)
            && range(self.shaft)
            && self.required[0] <= self.required[1]
            && self.required.iter().all(|v| v.abs() <= 1000.)
            && !self.source.trim().is_empty()
            && self.source.len() <= 256
            && !self.source.chars().any(char::is_control)
    }
}

pub(super) fn insert(family: &str, size: &str, length: Option<u16>) -> Result<Value> {
    if family == "brass_standoff" && size == "M3" && length == Some(10) {
        // 05.03.103, 5.5 mm across flats. The nominal bore omits the thread.
        let r = 5.5 / 3.0_f64.sqrt();
        return Ok(json!([
            {"command":"sketch.create","params":{"plane":{"origin":[0,0,0],"x_dir":[1,0,0],"y_dir":[0,1,0]}}},
            {"command":"sketch.line","params":{"closed":true,"points":[[r,0],[r/2.,2.75],[-r/2.,2.75],[-r,0],[-r/2.,-2.75],[r/2.,-2.75]]}},
            {"command":"sketch.finish","params":{}},
            {"command":"solid.extrude","params":{"operation":"new","distance":10}},
            {"command":"solid.cylinder","params":{"base":[0,0,-1],"height":12,"diameter":3,"operation":"cut"}}
        ]));
    }
    let mut params = json!({"family":family,"size":size,"point":[0,0,0]});
    if !matches!(size, "M2" | "M2.5" | "M3" | "M4" | "M5" | "M6") {
        return Err(invalid("Unsupported metric size"));
    }
    match (family, length) {
        ("socket_head_cap_screw", Some(n @ (6 | 8 | 10 | 12 | 16 | 20))) => {
            params["length"] = json!(n)
        }
        ("hex_nut" | "washer", None) => (),
        _ => return Err(invalid("Check fastener family and length")),
    }
    Ok(json!([{"command":"parts.insert","params":params}]))
}

async fn commands(exe: &Path, dir: &Path, input: &str, output: &str, ops: Value) -> Result<Value> {
    fs::write(dir.join("drawing.json"), serde_json::to_vec(&ops)?)?;
    super::solid::invoke(
        exe,
        dir,
        &[
            "run",
            "drawing.json",
            "--in",
            input,
            "--save",
            output,
            "--results",
            "--json-out",
            "drawing-result.json",
            "--param-check",
            "strict",
            "--quiet",
        ],
        "SolidCraft drawing",
    )
    .await?;
    Ok(serde_json::from_slice(&super::solid::artifact(
        dir,
        "drawing-result.json",
    )?)?)
}

pub(super) async fn drawing(exe: &Path, dir: &Path, stem: &str, name: &str) -> Result<Value> {
    let sc = format!("{stem}.sc");
    let pdf = format!("{stem}.pdf");
    let create = json!([{"command":"drawing.create","params":{"name":name,"first_sheet_name":"Review","standard_views":true,"units":"mm","projection":"third"}}]);
    let layout = commands(exe, dir, &sc, "layout.sc", create).await?;
    let views = layout[0]["sheets"][0]["views"]
        .as_array()
        .filter(|v| v.len() == 4)
        .ok_or_else(|| invalid("Expected four drawing views"))?;
    let mut ops = vec![json!({"command":"drawing.open","params":{"drawing":name,"reply":"short"}})];
    ops.push(json!({"command":"drawing.sheet.set","params":{"sheet":"Review","title_block_overrides":{
        "title":name,"identification_number":stem,"document_status":"DRAFT","general_tolerances":"Review only. No tolerances assigned.",
        "material":"TBD","finish":"TBD","mass":"-","legal_owner":"-"
    }}}));
    // Import round features face-on before a side view can claim the same dimension.
    let mut flat = views
        .iter()
        .filter(|v| v["kind"] != "pictorial")
        .collect::<Vec<_>>();
    flat.sort_by_key(|v| v["side"] != "above");
    for view in flat {
        ops.push(json!({"command":"drawing.dimension.from_model","params":{"view":view["id"]}}));
    }
    ops.push(json!({"command":"drawing.check","params":{}}));
    ops.push(
        json!({"command":"drawing.export","params":{"format":"pdf","path":pdf,"stamp":false}}),
    );
    let output = commands(exe, dir, "layout.sc", &sc, json!(ops)).await?;
    let checked = &output[ops.len() - 2];
    let export = &output[ops.len() - 1];
    let complete = export["views"]
        .as_array()
        .is_some_and(|v| v.len() == 4 && v.iter().all(|a| a["status"] == "drawn"));
    let bytes = super::solid::artifact(dir, &pdf)?;
    let dims = export["dimensions"]
        .as_array()
        .ok_or_else(|| invalid("Missing dimension report"))?;
    if !complete
        || !bytes.starts_with(b"%PDF-")
        || export["bytes"].as_u64() != Some(bytes.len() as u64)
        || dims
            .iter()
            .any(|d| d["drawn"] != true || d["status"] != "ok")
    {
        return Err(invalid("Incomplete drawing export"));
    }
    Ok(
        json!({"part":name,"file":pdf,"views":4,"dimensions":dims.len(),"findings":checked["counts"],"coverage":checked["coverage_counts"],"reviewOnly":true}),
    )
}
