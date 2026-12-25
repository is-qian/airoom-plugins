use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct SystemMass {
    limit_g: Option<f64>,
    tray_density_gcm3: Option<f64>,
    lid_density_gcm3: Option<f64>,
    board_density_gcm3: Option<f64>,
    #[serde(default)]
    component_g: BTreeMap<String, f64>,
    pcba: Option<Pcba>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Pcba {
    mass_g: Option<f64>,
    x: Option<f64>,
    y: Option<f64>,
    z: Option<f64>,
}

impl SystemMass {
    pub(super) fn validate(&self, linked: bool, enclosure: bool) -> Result<()> {
        let masses = self
            .component_g
            .values()
            .copied()
            .chain(self.pcba.as_ref().and_then(|p| p.mass_g))
            .chain(self.limit_g);
        if self.component_g.len() > 256
            || !self.component_g.keys().all(|s| !s.trim().is_empty())
            || !masses.into_iter().all(|v| (1e-9..=1e9).contains(&v))
            || ![
                self.tray_density_gcm3,
                self.lid_density_gcm3,
                self.board_density_gcm3,
            ]
            .into_iter()
            .flatten()
            .all(|v| (1e-6..=100.).contains(&v))
        {
            return Err(invalid("Use positive mass inputs (g), densities up to 100 g/cm³ and at most 256 component masses"));
        }
        if !enclosure && (self.tray_density_gcm3.is_some() || self.lid_density_gcm3.is_some()) {
            return Err(invalid("Case density needs a linked enclosure"));
        }
        let separate = self.board_density_gcm3.is_some() || !self.component_g.is_empty();
        if !linked && (separate || self.pcba.is_some()) {
            return Err(invalid("Link the PCB to use board mass inputs"));
        }
        if let Some(p) = &self.pcba {
            if separate
                || [p.x, p.y, p.z]
                    .into_iter()
                    .flatten()
                    .any(|v| v.abs() > 1000.)
            {
                return Err(invalid("Use either PCBA mass with XYZ within ±1000 mm or separate board and component inputs"));
            }
        }
        Ok(())
    }
}

pub(super) fn components(board: &Board) -> Value {
    Value::Array(board.parts.iter().map(|p| {
        let [x,y,_,_] = p.rect;
        let z = if p.back { -p.height/2. } else { board.size[2]+p.height/2. };
        json!({"reference":p.reference, "unique":board.references.get(&p.reference)==Some(&1),
            "centerMm":[x,-y,z]})
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_mass_rejects_mixed_sources_and_unlinked_inputs() {
        let mut plan = cable_example();
        for bad in [
            json!({"pcba":{"x":1001}}),
            json!({"limitG":0}),
            json!({"componentG":{"R1":-1}}),
            json!({"componentG":{"R1":0.1},"pcba":{}}),
            json!({"boardDensityGcm3":1.9,"pcba":{}}),
            json!({"boardDensityGcm3":101}),
            json!({"trayDensityGcm3":1}),
            json!({"boardDensity":1}),
        ] {
            plan["systemMass"] = bad;
            assert!(scripts_for(&plan, true).is_err());
        }
        plan["systemMass"] = json!({"pcba":{"massG":4,"x":1,"y":-2,"z":0}});
        assert!(scripts_for(&plan, true).is_ok());
        assert!(compile(&plan).is_err());
        plan["systemMass"] = json!({});
        plan["cables"][0]["gramsPerMeter"] = json!(0);
        assert!(compile(&plan).is_err());
    }

    #[test]
    fn mass_uses_assembly_frame_and_unique_board_references() {
        let mut board = Board::parse(r#"(kicad_pcb (general (thickness 1.6))
            (gr_rect (start 100 100) (end 145 130) (layer "Edge.Cuts"))
            (footprint "R" (layer "B.Cu") (at 108 115)
              (property "Reference" "R1") (pad "1" smd rect (at 0 0) (size 1 2) (layers "B.Cu")))
            (footprint "R" (layer "F.Cu") (at 133 115)
              (property "Reference" "R2") (pad "1" smd rect (at 0 0) (size 1 2) (layers "F.Cu"))))"#).unwrap();
        let items = components(&board);
        assert_eq!(items[0]["unique"], true);
        assert_eq!(items[0]["centerMm"], json!([8., -15., -0.45]));
        assert_eq!(items[1]["centerMm"], json!([33., -15., 1.6 + 0.45]));
        board.references.insert("R1".into(), 2);
        board.references.remove("R2");
        let ambiguous = components(&board);
        assert_eq!(ambiguous[0]["unique"], false);
        assert_eq!(ambiguous[1]["unique"], false);
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_system_mass_hardware_and_routed_length() {
        let ws = tempfile::tempdir().unwrap();
        let check = |p: Value, agent| {
            query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":p})).unwrap(),
                agent,
            )
        };
        let mut p = joint(false);
        p["drawings"] = json!(false);
        p["systemMass"] = json!({});
        p["cables"] = json!([{"points":[[0,0,20],[20,0,20],[20,20,20]],"diameter":2,"radius":5,"minRadius":4,"allowance":50}]);
        let r = check(p.clone(), true).await.unwrap();
        assert_eq!(r["systemMass"]["missing"].as_array().unwrap().len(), 5);
        assert!(r["systemMass"].get("massG").is_none());
        for part in p["parts"].as_array_mut().unwrap() {
            part["material"] = json!("Steel");
        }
        p["cables"][0]["gramsPerMeter"] = json!(100);
        p["systemMass"]["limitG"] = json!(20);
        let r = check(p.clone(), false).await.unwrap();
        assert_eq!(r["issues"], json!(["systemMass: over_limit"]));
        assert!(r.get("proposal").is_none());
        let m = &r["systemMass"];
        let rows = m["items"].as_array().unwrap();
        assert_eq!(rows.iter().filter(|r| r["kind"] == "fastener").count(), 3);
        let arc = 2.5 * std::f64::consts::PI;
        let length = 30. + arc;
        let x = (15. * (7.5 + 20.) + 15. * arc + 25.) / length;
        let close =
            |v: &Value, w: f64| assert!((v.as_f64().unwrap() - w).abs() < 1e-6, "{v} vs {w}");
        close(&rows[4]["massG"], length / 10.);
        close(&rows[4]["centerMm"][0], x);
        close(&rows[4]["centerMm"][1], 20. - x);
        close(
            &m["massG"],
            r["massProperties"]["massG"].as_f64().unwrap() + length / 10.,
        );
        p["systemMass"]["limitG"] = m["massG"].clone();
        let ok = check(p, true).await.unwrap();
        assert_eq!(ok["status"], "clear");
        assert!(ok.get("meshes").is_none());
    }
}
