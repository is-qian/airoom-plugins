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

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Process {
    Print { angle: f64 },
    Cnc { radius: f64, wall: f64, ratio: f64 },
    Sheet { thickness: f64 },
}

impl Process {
    pub(super) fn valid(&self) -> bool {
        let positive = |v: &f64| (0.01..=1000.).contains(v);
        match self {
            Self::Print { angle } => (0.0..=90.).contains(angle),
            Self::Cnc {
                radius,
                wall,
                ratio,
            } => positive(radius) && positive(wall) && positive(ratio),
            Self::Sheet { thickness } => positive(thickness),
        }
    }

    async fn run(&self, exe: &Path, dir: &Path, stem: &str) -> Result<Value> {
        let script = match self {
            Self::Print { angle } => {
                json!([{"command":"inspect.overhang.report","params":{"direction":"Z","angle":angle}}])
            }
            Self::Cnc {
                radius,
                wall,
                ratio,
            } => {
                json!([{"command":"inspect.machinability","params":{"machine":"3axis","min_internal_radius_mm":radius,"min_wall_mm":wall,"max_ld_ratio":ratio}}])
            }
            Self::Sheet { .. } => {
                let summary: Value = serde_json::from_slice(&super::solid::artifact(
                    dir,
                    &format!("{stem}.summary"),
                )?)?;
                let body = &summary["bodies"][0]["name"];
                json!([
                    {"command":"sheet.measure_body","params":{"body":body}},
                    {"command":"sheet.recognize","params":{"body":body,"new_rule":"Measured"}},
                    {"command":"sheet.flat_pattern","params":{"summary":true}}
                ])
            }
        };
        let model = format!("{stem}.sc");
        // Recognition changes the model. Never save the temporary sheet over the design.
        fs::write(dir.join("process.json"), serde_json::to_vec(&script)?)?;
        super::solid::invoke(
            exe,
            dir,
            &[
                "run",
                "process.json",
                "--in",
                &model,
                "--param-check",
                "strict",
                "--results",
                "--json-out",
                "process-result.json",
                "--quiet",
            ],
            "Process review",
        )
        .await?;
        let result: Value =
            serde_json::from_slice(&super::solid::artifact(dir, "process-result.json")?)?;
        let first = &result[0];
        let report = match self {
            Self::Print { .. } => {
                let status = if first["complete"] != true
                    || !first["unchecked"].as_array().is_some_and(Vec::is_empty)
                {
                    "unverified"
                } else if first["total_area_mm2"].as_f64() == Some(0.) {
                    "screened"
                } else {
                    "review"
                };
                json!({"status":status,"area":first["total_area_mm2"],"faces":first["face_count"],"steepest":first["steepest_angle_deg"],"point":first["steepest_point_mm"]})
            }
            Self::Cnc { .. } => {
                let status = if first["thin_walls_checked"] != true
                    || first["shadows_checked"] != true
                    || !first["bodies_checked"]
                        .as_array()
                        .is_some_and(|a| a.len() == 1)
                {
                    "unverified"
                } else if first["summary"]["total_issues"] == 0
                    && first["summary"]["machinable_in_setups"] == true
                {
                    "screened"
                } else {
                    "review"
                };
                let issues = first["issues"]
                    .as_array()
                    .ok_or_else(|| invalid("Missing tool access results"))?;
                json!({"status":status,"summary":first["summary"],"issues":issues.iter().take(6).collect::<Vec<_>>()})
            }
            Self::Sheet { thickness } => {
                let flat = &result[2];
                let actual = first["thickness_mm"]
                    .as_f64()
                    .ok_or_else(|| invalid("Missing sheet thickness"))?;
                let same = |v: &Value| v.as_f64().is_some_and(|v| (v - actual).abs() < 1e-6);
                let status = if !result[1]["warning"].is_null()
                    || !same(&flat["thickness"])
                    || !same(&flat["flat_size_mm"][2])
                    || !flat["blank_size_mm"]
                        .as_array()
                        .is_some_and(|s| s.len() == 2)
                {
                    "unverified"
                } else if (actual - thickness).abs() > 1e-6
                    || !flat["bends"].as_array().is_some_and(Vec::is_empty)
                    || flat["rolls"] != 0
                {
                    "review"
                } else {
                    "screened"
                };
                json!({"status":status,"thickness":actual,"blank":flat["blank_size_mm"],"bends":flat["bends"].as_array().map(Vec::len),"cutouts":flat["cutout_shapes"].as_array().map(Vec::len)})
            }
        };
        Ok(report)
    }
}

pub(super) async fn inspect(exe: &Path, dir: &Path, stem: &str, part: &Value) -> Result<Value> {
    let spec: Process = serde_json::from_value(part["process"].clone())?;
    let mut result = spec
        .run(exe, dir, stem)
        .await
        .unwrap_or_else(|_| json!({"status":"unverified"}));
    result["part"] = part["name"].clone();
    result["limits"] = part["process"].clone();
    Ok(result)
}
