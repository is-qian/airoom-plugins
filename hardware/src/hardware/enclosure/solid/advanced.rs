use super::*;

pub fn tray() -> Value {
    json!({"parameters":{"Wall":"2","Vent":"4","Pitch":"10","Columns":"3","Length":"80"},
        "parts":[{"name":"VentTray","at":[0,0,0],"material":"ABS Plastic","features":[
        {"kind":"box","at":[0,0,0],"size":[80,50,14],"op":"new","formulas":{"size.0":"Length"}},
        {"kind":"shell","face":"F1:+z","thickness":2,"formulas":{"thickness":"Wall"}},
        {"kind":"rib","at":[40,5,2],"dx":0,"dy":40,"height":8,"thickness":2,
          "formulas":{"at.0":"Length / 2","at.2":"Wall","thickness":"Wall"}},
        {"kind":"cylinder","op":"cut","at":[10,10,-1],"diameter":4,"height":4,"formulas":{"diameter":"Vent","height":"Wall + 2"}},
        {"kind":"grid","seed":4,"columns":3,"rows":4,"pitch_x":10,"pitch_y":10,
          "formulas":{"columns":"Columns","pitch_x":"Pitch","pitch_y":"Pitch"}},
        {"kind":"cylinder","op":"cut","at":[70,25,-1],"diameter":4,"height":4,
          "formulas":{"diameter":"Vent","height":"Wall + 2","at.0":"Length - 10"}},
        {"kind":"circular","seed":6,"cx":60,"cy":25,"count":8,"formulas":{"cx":"Length - 20"}},
        {"kind":"cylinder","op":"cut","at":[8,5,-1],"diameter":3,"height":4,"formulas":{"height":"Wall + 2"}},
        {"kind":"mirror","seed":8,"axis":"x","distance":40,"formulas":{"distance":"Length / 2"}}
    ]}]})
}

pub fn profiles() -> Value {
    json!({"parameters":{"Outlet":"8","Bend":"16"},"parts":[
        {"name":"Reducer","at":[0,0,0],"material":"Aluminum","features":[
            {"kind":"loft","op":"new","at":[0,0,0],"diameter":24,"end_diameter":8,"height":20,"formulas":{"end_diameter":"Outlet"}}]},
        {"name":"Elbow","at":[0,0,22],"material":"Aluminum","features":[
            {"kind":"sweep","op":"new","at":[0,0,0],"diameter":8,"radius":16,"angle":90,"formulas":{"diameter":"Outlet","radius":"Bend"}}]}
    ]})
}

fn sketch(steps: &mut Vec<Value>, name: &str, origin: Point, vertical: bool, curve: Value) {
    let y = if vertical { [0, 0, 1] } else { [0, 1, 0] };
    steps.push(json!({"command":"sketch.create","params":{"name":name,"plane":{"origin":origin,"x_dir":[1,0,0],"y_dir":y}}}));
    steps.push(curve);
    steps.push(json!({"command":"sketch.finish","params":{}}));
}

impl Feature {
    fn pattern(&self) -> Option<(usize, usize)> {
        match *self {
            Self::Grid {
                seed,
                columns,
                rows,
                ..
            } => Some((seed, usize::from(columns) * usize::from(rows))),
            Self::Circular { seed, count, .. } => Some((seed, count.into())),
            Self::Mirror { seed, .. } => Some((seed, 2)),
            _ => None,
        }
    }

    pub(super) fn advanced(
        &self,
        i: usize,
        steps: &mut Vec<Value>,
    ) -> Option<(&'static str, Value)> {
        let first = format!("Profile{}", i + 1);
        let second = format!("Guide{}", i + 1);
        let circle = |d: f64| json!({"command":"sketch.circle.center","params":{"center":[0,0],"diameter":d}});
        let start = |at: &Point, op: Op| valid(at) && (op == Op::New) == (i == 0);
        let name = |n| format!("Seed{n}");
        Some(match *self {
            Self::Grid {
                seed,
                columns,
                rows,
                pitch_x,
                pitch_y,
            } if columns > 0 && rows > 0 && positive(pitch_x) && positive(pitch_y) => {
                let mut params = json!({"features":[name(seed)],"dir1":[1,0,0],"count1":columns,"spacing1":pitch_x});
                if rows > 1 {
                    params["dir2"] = json!([0, 1, 0]);
                    params["count2"] = json!(rows);
                    params["spacing2"] = json!(pitch_y);
                }
                ("solid.pattern.rectangular", params)
            }
            Self::Circular {
                seed,
                count,
                cx,
                cy,
            } if valid(&[cx, cy, 0.]) => (
                "solid.pattern.circular",
                json!({"features":[name(seed)],"axis":{"origin":[cx,cy,0],"dir":[0,0,1]},"count":count}),
            ),
            Self::Mirror {
                seed,
                ref axis,
                distance,
            } if distance.abs() <= 1000. => {
                let (normal, origin) = match axis.as_str() {
                    "x" => ([1, 0, 0], [distance, 0., 0.]),
                    "y" => ([0, 1, 0], [0., distance, 0.]),
                    _ => return None,
                };
                (
                    "solid.mirror",
                    json!({"features":[name(seed)],"plane":{"origin":origin,"normal":normal}}),
                )
            }
            Self::Shell {
                ref face,
                thickness,
            } if i > 0 && topology_name(face) && positive(thickness) => (
                "solid.shell",
                json!({"faces":[face],"thickness":thickness,"direction":"inside"}),
            ),
            Self::Rib {
                at,
                dx,
                dy,
                thickness,
                height,
            } if i > 0
                && valid(&at)
                && positive(thickness)
                && positive(height)
                && positive(dx.hypot(dy)) =>
            {
                sketch(
                    steps,
                    &first,
                    at,
                    false,
                    json!({"command":"sketch.line","params":{"ids":["spine"],"points":[[0,0],[dx,dy]]}}),
                );
                (
                    "solid.rib",
                    json!({"curves":["spine"],"sketch":first,"direction":"normal","flip":true,"depth":height,"thickness":thickness}),
                )
            }
            Self::Loft {
                at,
                op,
                diameter,
                end_diameter,
                height,
            } if start(&at, op) && [diameter, end_diameter, height].into_iter().all(positive) => {
                sketch(steps, &first, at, false, circle(diameter));
                sketch(
                    steps,
                    &second,
                    [at[0], at[1], at[2] + height],
                    false,
                    circle(end_diameter),
                );
                (
                    "solid.loft",
                    json!({"sections":[{"sketch":first},{"sketch":second}],"operation":op}),
                )
            }
            Self::Sweep {
                at,
                op,
                diameter,
                radius,
                angle,
            } if start(&at, op)
                && positive(diameter)
                && positive(radius)
                && radius > diameter / 2.
                && (1.0..=180.).contains(&angle) =>
            {
                let point = |t: f64| [radius * (1. - t.cos()), radius * t.sin()];
                let end = angle.to_radians();
                sketch(steps, &first, at, false, circle(diameter));
                sketch(
                    steps,
                    &second,
                    at,
                    true,
                    json!({"command":"sketch.arc.three_point","params":{"id":"bend","start":[0,0],"through":point(end/2.),"end":point(end)}}),
                );
                (
                    "solid.sweep",
                    json!({"sketch":first,"path_sketch":second,"path":["bend"],"operation":op}),
                )
            }
            _ => return None,
        })
    }
}

impl Part {
    pub(super) fn pattern_seeds(&self) -> Result<HashSet<usize>> {
        let mut seeds = HashSet::new();
        let mut copies = 0;
        for (i, f) in self.features.iter().enumerate() {
            let Some((seed, total)) = f.pattern() else {
                continue;
            };
            if !(2..=64).contains(&total) || copies + total - 1 > 128 {
                return Err(invalid(
                    "Use 2–64 members per pattern and up to 128 copies per part",
                ));
            }
            copies += total - 1;
            if seed < 2
                || seed > i
                || !matches!(
                    self.features[seed - 1],
                    Feature::Cylinder {
                        op: Op::Cut | Op::Join,
                        ..
                    }
                )
            {
                return Err(invalid("Patterns need an earlier cylindrical cut or boss"));
            }
            seeds.insert(seed);
        }
        Ok(seeds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_follow_active_seeds_and_reject_unsafe_counts() {
        let mut p = tray();
        let script = compile(&p).unwrap();
        assert!(script[0]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["command"] == "solid.pattern.rectangular"
                && s["params"]["features"] == json!(["Seed4"])));
        p["parts"][0]["features"][2]["suppressed"] = json!(true);
        let reduced = parameters::resolve(p.clone()).unwrap();
        assert_eq!(reduced.active["parts"][0]["features"][3]["seed"], 3);
        assert_eq!(reduced.source["parts"][0]["features"][4]["seed"], 4);
        for (path, bad) in [
            ("/parameters/Columns", json!("1.5")),
            ("/parameters/Columns", json!("17")),
            ("/parts/0/features/4/seed", json!(5)),
            ("/parts/0/features/4/seed", json!(3)),
            ("/parts/0/features/4/seed", json!(2)),
            ("/parts/0/features/4/rows", json!(0)),
            ("/parts/0/features/6/count", json!(1)),
            ("/parts/0/features/8/axis", json!("z")),
        ] {
            let mut wrong = p.clone();
            *wrong.pointer_mut(path).unwrap() = bad;
            assert!(compile(&wrong).is_err(), "{path}");
        }
        p["parts"][0]["features"][3]["suppressed"] = json!(true);
        assert!(compile(&p).is_err());
        p["parts"][0]["features"][4]["suppressed"] = json!(true);
        assert!(compile(&p).is_ok());
    }

    #[test]
    fn profile_dimensions_and_shell_history_are_checked() {
        let mut p = profiles();
        assert!(compile(&p).is_ok());
        p["parameters"]["Bend"] = json!("Outlet / 2");
        assert!(compile(&p).is_err());
        let mut t = tray();
        t["parts"][0]["features"].as_array_mut().unwrap().insert(1,json!({"kind":"cylinder","op":"cut","at":[1,1,1],"height":2,"diameter":2,"suppressed":true}));
        assert!(parameters::resolve(t).is_err());
    }

    async fn inspect(plan: Value) -> Value {
        let ws = tempfile::tempdir().unwrap();
        query(
            ws.path(),
            serde_json::from_value(json!({"action":"solid","plan":plan})).unwrap(),
            false,
        )
        .await
        .unwrap()
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn patterns_verify_bosses_and_reject_clipped_cuts() {
        let mut p = json!({"parts":[{"name":"Plate","at":[0,0,0],"features":[
            {"kind":"box","op":"new","size":[50,50,4],"at":[0,0,0]},
            {"kind":"cylinder","op":"join","diameter":4,"height":6,"at":[10,10,4]},
            {"kind":"grid","seed":2,"columns":1,"rows":3,"pitch_x":12,"pitch_y":12},
            {"kind":"mirror","seed":2,"axis":"y","distance":25}
        ]}]});
        let r = inspect(p.clone()).await;
        assert_eq!(r["status"], "clear");
        assert_eq!(r["patterns"][0]["verified"], 3);
        assert_eq!(r["patterns"][1]["verified"], 2);
        let f = &mut p["parts"][0]["features"];
        f[1]["op"] = json!("cut");
        f[1]["at"] = json!([10, 10, -1]);
        f[2] = json!({"kind":"grid","seed":2,"columns":4,"rows":1,"pitch_x":15,"pitch_y":10});
        f[3] = json!({"kind":"box","op":"cut","at":[24,10,2],"size":[2,3,3]});
        let r = inspect(p).await;
        assert_eq!(r["status"], "blocked");
        let missing: Vec<[f64; 2]> =
            serde_json::from_value(r["patterns"][0]["missing"].clone()).unwrap();
        assert_eq!(missing, [[25., 10.], [55., 10.]]);
        assert!(r.get("proposal").is_none());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn tray_members_survive_step_and_filled_holes_block_approval() {
        let mut p = tray();
        let r = inspect(p.clone()).await;
        assert_eq!(r["status"], "clear", "{}", r["patterns"]);
        let volume = 56000. - 76. * 46. * 12. + 640. - 169. * std::f64::consts::PI;
        assert!((r["parts"][0]["volume"].as_f64().unwrap() - volume).abs() < 1e-4);
        for (i, count) in [12, 8, 2].into_iter().enumerate() {
            assert_eq!(r["patterns"][i]["verified"], count);
        }
        p["parts"][0]["features"][2]["suppressed"] = json!(true);
        p["parts"][0]["features"]
            .as_array_mut()
            .unwrap()
            .push(json!({"kind":"box","at":[17,17,0],"op":"join","size":[6,6,2]}));
        let r = inspect(p).await;
        assert_eq!(r["status"], "blocked");
        assert!(r.get("proposal").is_none());
        assert_eq!(r["patterns"][0]["feature"], 5);
        assert_eq!(r["patterns"][0]["seed"], 4);
        assert_eq!(r["patterns"][0]["missing"], json!([[20., 20.]]));
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn loft_and_sweep_match_analytic_volumes() {
        let r = inspect(profiles()).await;
        assert_eq!(r["status"], "clear");
        let pi = std::f64::consts::PI;
        for (i, expected) in [pi * 20. * (144. + 48. + 16.) / 3., pi * 16. * 16. * pi / 2.]
            .into_iter()
            .enumerate()
        {
            assert!((r["parts"][i]["volume"].as_f64().unwrap() - expected).abs() < 1e-4);
        }
    }
}
