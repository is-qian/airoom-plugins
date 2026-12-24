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
