use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Cable {
    points: Vec<Point>,
    diameter: f64,
    radius: f64,
    min_radius: f64,
    allowance: f64,
    available: Option<f64>,
    grams_per_meter: Option<f64>,
}

pub fn cable_example() -> Value {
    json!({
        "parts":[{"name":"Slide","at":[0,0,0],"features":[
            {"kind":"box","op":"new","at":[0,0,0],"size":[6,10,6]},
            {"kind":"cylinder","op":"cut","at":[3,5,-1],"diameter":3,"height":8}]}],
        "clearance":0.5,
        "motion":{"part":"Slide","pivot":[0,0,0],"axis":[1,0,0],"travel":[40,0,0],
            "angle":0,"steps":2,"adaptive":true,"joint":{"kind":"slider","limits":[0,40]}},
        "cables":[{"points":[[13,-12,3],[13,20,3],[38,20,3],[38,20,18]],
            "diameter":3,"radius":6,"minRadius":5,"allowance":10,"available":80}]
    })
}

impl Cable {
    pub(super) fn layout(&self, index: usize) -> Result<Value> {
        let name = format!("Cable#{index}");
        let err = |why: &str| invalid(&format!("{name}: {why}"));
        if !(2..=12).contains(&self.points.len()) || !self.points.iter().all(valid) {
            return Err(err("use 2–12 XYZ points within ±1000 mm"));
        }
        if !(0.1..=100.).contains(&self.diameter)
            || !positive(self.min_radius)
            || !positive(self.radius)
            || !(0.0..=10000.).contains(&self.allowance)
            || self.available.is_some_and(|v| !(0.0..=50000.).contains(&v))
        {
            return Err(err(
                "check diameter, bend radii, allowance and stock length",
            ));
        }
        if self
            .grams_per_meter
            .is_some_and(|v| !(1e-6..=1e6).contains(&v))
        {
            return Err(err("use a positive linear mass up to 1,000,000 g/m"));
        }
        let mut lengths = vec![];
        let mut directions = vec![];
        for (i, pair) in self.points.windows(2).enumerate() {
            let delta: Point = std::array::from_fn(|j| pair[1][j] - pair[0][j]);
            let length = delta.iter().map(|v| v * v).sum::<f64>().sqrt();
            if length < 0.01 {
                return Err(err(&format!("segment {} is shorter than 0.01 mm", i + 1)));
            }
            directions.push(delta.map(|v| v / length));
            lengths.push(length);
        }
        let mut bends = vec![];
        let mut trim = vec![0.; self.points.len()];
        let mut arc_length = 0.;
        for (i, pair) in directions.windows(2).enumerate() {
            let dot = pair[0].iter().zip(pair[1]).map(|(a, b)| a * b).sum::<f64>();
            let angle = dot.clamp(-1., 1.).acos();
            if !(0.01..=179.99).contains(&angle.to_degrees()) {
                return Err(err(&format!(
                    "remove redundant or reversing waypoint {}",
                    i + 2
                )));
            }
            if self.radius <= self.diameter / 2. + 1e-5 {
                return Err(err("centerline radius must exceed half the diameter"));
            }
            trim[i + 1] = self.radius * (angle / 2.).tan();
            arc_length += angle * self.radius;
            bends.push(json!({"point":i+2,"angle":angle.to_degrees(),"trim":trim[i+1]}));
        }
        let mut straight = 0.;
        let mut runs = vec![];
        for (i, length) in lengths.iter().enumerate() {
            let remaining = length - trim[i] - trim[i + 1];
            if remaining < 0.01 {
                return Err(err(&format!(
                    "segment {} needs {:.4} mm for tangent bends, has {:.4} mm",
                    i + 1,
                    trim[i] + trim[i + 1] + 0.01,
                    length
                )));
            }
            let start: Point =
                std::array::from_fn(|j| self.points[i][j] + directions[i][j] * trim[i]);
            let end: Point =
                std::array::from_fn(|j| self.points[i + 1][j] - directions[i][j] * trim[i + 1]);
            runs.push([start, end]);
            straight += remaining;
        }
        let length = straight + arc_length;
        let required = length + self.allowance;
        let mut issues = vec![];
        if !bends.is_empty() && self.radius < self.min_radius {
            issues.push("bend_radius");
        }
        if self.available.is_some_and(|v| v + 1e-8 < required) {
            issues.push("short_stock");
        }
        Ok(
            json!({"name":name,"file":format!("cable{index}.step"),"runs":runs,"bends":bends,
            "diameter":self.diameter,"radius":self.radius,"minRadius":self.min_radius,
            "length":length,"straight":straight,"arcLength":arc_length,"allowance":self.allowance,
            "required":required,"available":self.available,"spare":self.available.map(|v|v-required),
            "issues":issues}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cable_stock_uses_tangent_lengths_and_shared_parameters() {
        let mut plan = cable_example();
        plan["parameters"] = json!({"Z":"PCB_T + 8.4"});
        plan["cables"][0]["formulas"] =
            json!({"points.0.2":"Z","points.1.2":"Z","points.2.2":"Z","available":"65"});
        let resolved = parameters::resolve_for(plan, Some([45., 30., 1.6])).unwrap();
        assert_eq!(resolved.source["cables"][0]["points"][1][2], 10.);
        let (_, routes) = scripts_for(&resolved.active, true).unwrap();
        let row = &routes[0];
        assert_eq!(row["issues"], json!(["short_stock"]));
        let length = 41. + 6. * std::f64::consts::PI;
        assert!((row["length"].as_f64().unwrap() - length).abs() < 1e-9);
        assert!((row["spare"].as_f64().unwrap() - (55. - length)).abs() < 1e-9);
    }

    #[test]
    fn cable_validation_rejects_bad_bends_and_excessive_checks() {
        for points in [
            json!([[0, 0, 0]]),
            json!([[0, 0, 0], [0, 0, 0]]),
            json!([[0, 0, 0], [1001, 1, 0]]),
            json!([[0, 0, 0], [20, 0, 0], [0, 0, 0]]),
            json!([[0, 0, 0], [20, 0, 0], [40, 0, 0]]),
            json!([[0, 0, 0], [20, 0, 0], [20, 11, 0], [40, 11, 0]]),
        ] {
            let mut plan = cable_example();
            plan["cables"][0]["points"] = points;
            assert!(compile(&plan).is_err());
        }
        for (key, value) in [
            ("diameter", 12.),
            ("radius", 1.),
            ("allowance", -1.),
            ("minRadius", 0.),
            ("available", -1.),
        ] {
            let mut plan = cable_example();
            plan["cables"][0][key] = json!(value);
            assert!(compile(&plan).is_err());
        }
        let mut p = cable_example();
        let cable = p["cables"][0].clone();
        p["cables"] = json!(vec![&cable; 5]);
        assert!(compile(&p).is_err());
        p["cables"] = json!(vec![&cable; 4]);
        p["motion"]["steps"] = json!(48);
        assert!(compile(&p).is_ok());
        assert!(scripts_for(&p, true).is_err());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_cable_sweep_readback_and_approval() {
        let ws = tempfile::tempdir().unwrap();
        let preview = |p: Value, agent| {
            query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":p})).unwrap(),
                agent,
            )
        };
        let mut p = cable_example();
        let blocked = preview(p.clone(), false).await.unwrap();
        assert!(blocked.get("proposal").is_none());
        let frames = blocked["motion"]["frames"].as_array().unwrap();
        for t in [0., 0.5, 1.] {
            assert!(frames.iter().any(|f| f["t"] == t && f["status"] == "clear"));
        }
        assert!(frames.iter().any(|f| f["t"] == 0.25
            && f["pair"][1] == "Cable#1"
            && f["overlap"].as_f64().unwrap() > 52.));
        for i in 0..3 {
            p["cables"][0]["points"][i][2] = json!(10);
        }
        p["cables"][0]["minRadius"] = json!(7);
        p["cables"][0]["available"] = json!(65);
        let short = preview(p.clone(), false).await.unwrap();
        assert_eq!(
            short["cables"][0]["issues"],
            json!(["bend_radius", "short_stock"])
        );
        assert!(short.get("proposal").is_none());
        p["cables"][0]["minRadius"] = json!(6);
        p["cables"][0]["available"] = json!(70);
        p["removal"] = json!([{"part":"Slide","direction":"+X"}]);
        let safe = preview(p, false).await.unwrap();
        assert_eq!(safe["motion"]["sweep"]["status"], "clear");
        assert_eq!(safe["removal"]["insertion"], json!(["Slide"]));
        assert_eq!(safe["fixedMeshes"][0]["name"], "Cable#1");
        let row = &safe["cables"][0];
        let volume = row["length"].as_f64().unwrap() * std::f64::consts::PI * 2.25;
        assert!((row["volume"].as_f64().unwrap() - volume).abs() < 1e-4);
        assert!(safe["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["path"] == "cable1.step"));
        assert!(safe["proposal"].is_string());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_cable_crossing_and_self_intersection() {
        let ws = tempfile::tempdir().unwrap();
        let preview = |p: Value| {
            query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":p})).unwrap(),
                true,
            )
        };
        let mut p = cable_example();
        p.as_object_mut().unwrap().remove("motion");
        p["cables"][0]["points"] = json!([[20, 20, 30], [40, 40, 30], [20, 40, 30], [40, 20, 30]]);
        p["cables"][0]["radius"] = json!(3);
        assert!(preview(p.clone()).await.is_err());
        p["cables"][0]["points"] = json!([[20, 20, 30], [40, 40, 30]]);
        let mut other = p["cables"][0].clone();
        other["points"] = json!([[20, 40, 30], [40, 20, 30]]);
        other.as_object_mut().unwrap().remove("available");
        p["cables"].as_array_mut().unwrap().push(other);
        let crossing = preview(p).await.unwrap();
        assert_eq!(crossing["issues"], json!(["Cable#1/Cable#2: overlap"]));
        assert_eq!(crossing["cables"][0]["issues"], json!([]));
        assert!(crossing["cables"][1]["spare"].is_null());
        assert!(crossing.get("fixedMeshes").is_none());
    }
}
