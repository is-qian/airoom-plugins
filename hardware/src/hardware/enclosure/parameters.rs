use super::*;
use std::collections::BTreeMap;

type Values = BTreeMap<String, f64>;
type Calc<T> = std::result::Result<T, String>;

struct Parser<'a> {
    rest: &'a str,
    values: &'a Values,
}

fn identifier(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && !s.starts_with(|c: char| c.is_ascii_digit())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn checked(value: f64) -> Calc<f64> {
    if value.abs() <= 1e9 {
        Ok(value)
    } else {
        Err("numeric overflow".into())
    }
}

impl Parser<'_> {
    fn next(&mut self) -> Option<u8> {
        self.rest = self.rest.trim_start();
        self.rest.as_bytes().first().copied()
    }

    fn expr(&mut self, min: u8, depth: u8) -> Calc<f64> {
        if depth > 16 {
            return Err("nesting limit".into());
        }
        let mut lhs = match self.next() {
            Some(sign @ (b'+' | b'-')) => {
                self.rest = &self.rest[1..];
                let n = self.expr(3, depth + 1)?;
                if sign == b'-' {
                    -n
                } else {
                    n
                }
            }
            Some(b'(') => {
                self.rest = &self.rest[1..];
                let n = self.expr(1, depth + 1)?;
                if self.next() != Some(b')') {
                    return Err("missing ')'".into());
                }
                self.rest = &self.rest[1..];
                n
            }
            Some(b'0'..=b'9' | b'.') => {
                let len = self
                    .rest
                    .bytes()
                    .take_while(|b| b.is_ascii_digit() || *b == b'.')
                    .count();
                let (lit, tail) = self.rest.split_at(len);
                self.rest = tail;
                checked(lit.parse().map_err(|_| "invalid decimal")?)?
            }
            Some(b'A'..=b'Z' | b'a'..=b'z' | b'_') => {
                let len = self
                    .rest
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                let (name, tail) = self.rest.split_at(len);
                self.rest = tail;
                *self
                    .values
                    .get(name)
                    .ok_or_else(|| format!("undefined or cyclic parameter {name}"))?
            }
            _ => return Err("expected number or parameter".into()),
        };
        while let Some(op) = self.next() {
            let precedence = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                _ => break,
            };
            if precedence < min {
                break;
            }
            self.rest = &self.rest[1..];
            let rhs = self.expr(precedence + 1, depth + 1)?;
            lhs = checked(match op {
                b'+' => lhs + rhs,
                b'-' => lhs - rhs,
                b'*' => lhs * rhs,
                _ if rhs == 0. => return Err("division by zero".into()),
                _ => lhs / rhs,
            })?;
        }
        Ok(lhs)
    }
}

fn evaluate(text: &Value, values: &Values) -> Calc<f64> {
    let rest = text
        .as_str()
        .filter(|s| s.len() <= 128)
        .ok_or("expected expression string up to 128 bytes")?;
    let mut parser = Parser { rest, values };
    let value = parser.expr(1, 0)?;
    if parser.next().is_some() {
        return Err("unexpected token".into());
    }
    Ok(value)
}

fn variables(plan: &Value, board: Option<[f64; 3]>) -> Result<Values> {
    let names = ["PCB_X", "PCB_Y", "PCB_T"];
    let mut values = Values::new();
    if let Some(size) = board {
        for (name, value) in names.into_iter().zip(size) {
            values.insert(name.to_owned(), value);
        }
    }
    let fixed = values.len();
    let Some(defs) = plan.get("parameters") else {
        return Ok(values);
    };
    let defs = defs
        .as_object()
        .filter(|d| d.len() <= 32)
        .ok_or_else(|| invalid("Expected up to 32 named parameters"))?;
    // Resolve forward references without recursive expansion.
    while values.len() < defs.len() + fixed {
        let before = values.len();
        let mut error = String::new();
        for (name, expr) in defs {
            if names.contains(&name.as_str()) {
                return Err(invalid(
                    "PCB_X, PCB_Y and PCB_T are read-only PCB dimensions",
                ));
            }
            if !identifier(name) {
                return Err(invalid(
                    "Use parameter names like wall_mm (1–32 ASCII characters)",
                ));
            }
            if values.contains_key(name) {
                continue;
            }
            match evaluate(expr, &values) {
                Ok(value) => {
                    values.insert(name.clone(), value);
                }
                Err(msg) => error = format!("{name}: {msg}"),
            }
        }
        if before == values.len() {
            return Err(invalid(&error));
        }
    }
    Ok(values)
}

enum Scope {
    Cable,
    Part,
    Feature,
    Enclosure,
}

fn bind(item: &mut Value, scope: Scope, label: &str, values: &Values) -> Result<()> {
    let Some(map) = item.get("formulas").cloned() else {
        return Ok(());
    };
    let bindings = map
        .as_object()
        .ok_or_else(|| invalid("Expected formulas object"))?;
    for (field, expr) in bindings {
        let key: Vec<_> = field.split('.').collect();
        let valid = match (&scope, key.as_slice()) {
            (Scope::Cable, ["radius" | "diameter" | "minRadius" | "allowance" | "available"]) => {
                true
            }
            (Scope::Cable, ["points", index, "0" | "1" | "2"]) => {
                index.parse::<usize>().is_ok_and(|i| i < 12)
            }
            (Scope::Part | Scope::Feature, ["at", "0" | "1" | "2"]) => true,
            (
                Scope::Feature,
                ["size", "0" | "1" | "2"]
                | ["height" | "diameter" | "radius" | "distance" | "columns" | "rows" | "count"
                | "pitch_x" | "pitch_y" | "cx" | "cy" | "angle" | "end_diameter" | "thickness"
                | "dx" | "dy"],
            ) => true,
            (Scope::Feature, ["points", index, "0" | "1"]) => {
                index.parse::<usize>().is_ok_and(|i| i < 64)
            }
            (
                Scope::Enclosure,
                ["wall" | "gap" | "bottom" | "headroom" | "postDiameter" | "bore" | "radius"],
            ) => true,
            _ => false,
        };
        let err = |s: &str| invalid(&format!("{label} {field}: {s}"));
        if !valid || item["kind"] == "fastener" {
            return Err(err("unsupported dimension"));
        }
        let slot = item
            .pointer_mut(&format!("/{}", key.join("/")))
            .filter(|s| s.is_number())
            .ok_or_else(|| err("expected an existing numeric dimension"))?;
        let value = evaluate(expr, values).map_err(|e| err(&e))?;
        *slot = if matches!(field.as_str(), "columns" | "rows" | "count") {
            if !(1.0..=64.).contains(&value) || value.fract() != 0. {
                return Err(err("expected a whole number from 1 to 64"));
            }
            json!(value as u16)
        } else {
            json!(value)
        };
    }
    Ok(())
}

pub(super) struct Resolved {
    pub source: Value,
    pub active: Value,
    pub summary: Value,
}

#[cfg(test)]
pub(super) fn resolve(source: Value) -> Result<Resolved> {
    resolve_for(source, None)
}

pub(super) fn resolve_for(mut source: Value, board: Option<[f64; 3]>) -> Result<Resolved> {
    if source.to_string().len() > 32768 {
        return Err(invalid("Mechanical plan exceeds 32 KiB"));
    }
    let values = variables(&source, board)?;
    if let Some(shell) = source.get_mut("enclosure") {
        bind(shell, Scope::Enclosure, "enclosure", &values)?;
    }
    if let Some(routes) = source.get_mut("cables").and_then(Value::as_array_mut) {
        for (i, cable) in routes.iter_mut().enumerate() {
            bind(cable, Scope::Cable, &format!("Cable#{}", i + 1), &values)?;
        }
    }
    let parts = source
        .get_mut("parts")
        .and_then(Value::as_array_mut)
        .filter(|p| (1..=8).contains(&p.len()))
        .ok_or_else(|| invalid("Use 1–8 parts"))?;
    let mut maps = BTreeMap::new();
    let mut suppressed = vec![];
    for part in parts {
        let name = part["name"].as_str().unwrap_or_default().to_owned();
        bind(part, Scope::Part, &name, &values)?;
        let features = part
            .get_mut("features")
            .and_then(Value::as_array_mut)
            .filter(|fs| (1..=24).contains(&fs.len()))
            .ok_or_else(|| invalid("Use 1–24 features per part"))?;
        let mut indices = vec![None];
        let mut count = 0;
        for (i, feature) in features.iter_mut().enumerate() {
            let label = format!("{name} #{}", i + 1);
            bind(feature, Scope::Feature, &label, &values)?;
            let skip = match feature.get("suppressed") {
                None | Some(Value::Bool(false)) => false,
                Some(Value::Bool(true)) if i > 0 && feature["kind"] != "fastener" => true,
                _ => return Err(invalid("Only secondary custom features can be suppressed")),
            };
            if let Some(seed) = feature.get("seed") {
                let index = seed
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| *n >= 2 && *n <= i)
                    .ok_or_else(|| invalid(&format!("{label} needs an earlier seed")))?;
                if !skip && indices[index].is_none() {
                    return Err(invalid(&format!("{label} references a suppressed seed")));
                }
            }
            if skip {
                suppressed.push(label);
                indices.push(None);
            } else {
                if count != i
                    && matches!(
                        feature["kind"].as_str(),
                        Some("offset_face" | "chamfer" | "fillet" | "shell")
                    )
                {
                    return Err(invalid("Suppress downstream face and edge edits before changing their input history"));
                }
                count += 1;
                indices.push(Some(count));
            }
        }
        maps.insert(name, indices);
    }
    if source.to_string().len() > 32768 {
        return Err(invalid("Resolved plan exceeds 32 KiB"));
    }
    let mut active = source.clone();
    let strip = |v: &mut Value, k: &str| {
        if let Some(obj) = v.as_object_mut() {
            obj.remove(k);
        }
    };
    strip(&mut active, "parameters");
    if let Some(routes) = active.get_mut("cables").and_then(Value::as_array_mut) {
        for cable in routes {
            strip(cable, "formulas");
        }
    }
    if let Some(shell) = active.get_mut("enclosure") {
        strip(shell, "formulas");
    }
    for p in active["parts"].as_array_mut().unwrap() {
        strip(p, "formulas");
        if let Some(axes) = p["mate"]["axes"].as_array() {
            let mut adjusted = vec![];
            for (axis, key) in axes.iter().zip(["parent", "name"]) {
                let n = axis.as_u64().and_then(|n| usize::try_from(n).ok());
                let index = p[key]
                    .as_str()
                    .and_then(|s| maps.get(s))
                    .and_then(|m| m.get(n?))
                    .copied()
                    .flatten()
                    .ok_or_else(|| invalid("Missing or suppressed assembly datum"))?;
                adjusted.push(index);
            }
            if axes.len() != 2 {
                return Err(invalid("Expected two axis references"));
            }
            p["mate"]["axes"] = json!(adjusted);
        }
        let indices = p["name"].as_str().and_then(|name| maps.get(name));
        let features = p["features"].as_array_mut().unwrap();
        for f in features.iter_mut() {
            strip(f, "formulas");
            if f["suppressed"] != true {
                strip(f, "suppressed");
                if let Some(seed) = f["seed"].as_u64() {
                    let active = indices
                        .and_then(|m| m.get(seed as usize))
                        .copied()
                        .flatten()
                        .ok_or_else(|| invalid("Missing pattern seed"))?;
                    f["seed"] = json!(active);
                }
            }
        }
        // Validate inactive feature schemas as well, without executing their geometry.
        for f in features.iter().filter(|f| f["suppressed"] == true) {
            let mut feature = f.clone();
            strip(&mut feature, "suppressed");
            solid::validate_inactive(feature)?;
        }
        features.retain(|f| f["suppressed"] != true);
    }
    Ok(Resolved {
        source,
        active,
        summary: json!({"values":values,"suppressed":suppressed}),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_precedence_forward_references_and_limits() {
        let mut p = json!({"parameters":{"A":"-(B + .5) * 2 + 6 / 3 / 2","B":"3 + C * 2","C":"1"}});
        assert_eq!(variables(&p, None).unwrap()["A"], -10.);
        for bad in [
            "",
            "A",
            "Z+1",
            "3/(1-1)",
            "2(4)",
            "1..3",
            "1 2",
            "----",
            "2 *",
            "a.b",
            "2e9",
            "1000000000 * 2",
            "------------------1",
            "(1 + 2",
            "√4",
        ] {
            p["parameters"]["C"] = json!(bad);
            assert!(variables(&p, None).is_err(), "{bad}");
        }
        for defs in [
            json!({"1a":"1"}),
            json!({"a":1}),
            json!({"a":"1".repeat(129)}),
            json!((0..33)
                .map(|i| (format!("p{i}"), "1"))
                .collect::<ValuesForTest>()),
        ] {
            assert!(variables(&json!({"parameters":defs}), None).is_err());
        }
    }
    type ValuesForTest = BTreeMap<String, &'static str>;

    #[test]
    fn formulas_refresh_the_source_and_compact_both_sets_of_axes() {
        let mut p = solid::parametric();
        p["parameters"]["Length"] = json!("80");
        p["parts"][0]["features"][2]["suppressed"] = json!(true);
        let r = resolve(p.clone()).unwrap();
        assert_eq!(r.source["parts"][0]["features"][3]["at"][0], 70.);
        assert_eq!(r.source["parts"][2]["mate"]["axes"], json!([4, 1]));
        assert_eq!(r.active["parts"][2]["mate"]["axes"], json!([3, 1]));
        assert_eq!(r.summary["suppressed"], json!(["Plate #3"]));
        assert_eq!(resolve(r.source).unwrap().active, r.active);
        p["parts"][0]["features"][3]["suppressed"] = json!(true);
        assert!(resolve(p).is_err());
        let mut p = solid::example();
        p["parts"][0]["features"][1]["suppressed"] = json!(true);
        assert!(resolve(p.clone()).is_err());
        p["parts"][0]["features"][3]["suppressed"] = json!(true);
        assert!(resolve(p).is_ok());
    }

    #[test]
    fn pcb_variables_require_a_link_and_cannot_be_shadowed() {
        let mut p = solid::parametric();
        p["parameters"]["Length"] = json!("PCB_X - 2");
        p["parameters"]["Thick"] = json!("PCB_T + 1");
        assert!(resolve(p.clone()).is_err());
        for width in [45., 60.] {
            let r = resolve_for(p.clone(), Some([width, 30., 1.6])).unwrap();
            assert_eq!(
                r.active["parts"][0]["features"][0]["size"],
                json!([width - 2., 32., 2.6])
            );
        }
        p["parameters"]["PCB_X"] = json!("10");
        assert!(resolve_for(p, Some([45., 30., 1.6])).is_err());
    }

    #[test]
    fn scope_and_stale_values() {
        let mut p = solid::example();
        p["enclosure"] = json!({"wall":2,"formulas":{"wall":"T"}});
        p["parts"][1]["formulas"] = json!({"at.1":"5*T"});
        p["parameters"] = json!({"T":"3"});
        p["parts"][0]["features"][0]["formulas"] = json!({"points.1.0":"12*T"});
        let r = resolve(p.clone()).unwrap();
        assert_eq!(r.active["enclosure"], json!({"wall":3.}));
        assert_eq!(r.active["parts"][1]["at"][1], 15.);
        assert_eq!(r.active["parts"][0]["features"][0]["points"][1][0], 36.);
        for key in [
            "at.3",
            "edges.0.0",
            "op",
            "size.0",
            "points.64.0",
            "points.1.2",
            "kind",
        ] {
            p["parts"][0]["features"][0]["formulas"] = json!({key:"2"});
            assert!(resolve(p.clone()).is_err());
        }
        let mut p = solid::parametric();
        p["parts"][0]["features"][0]["suppressed"] = json!(true);
        assert!(resolve(p).is_err());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn parametric_assembly_rebuild_and_saved_source() {
        let dir = tempfile::tempdir().unwrap();
        let run =
            |args: Value, agent| query(dir.path(), serde_json::from_value(args).unwrap(), agent);
        let mut p = run(json!({"action":"solid_example","index":6}), true)
            .await
            .unwrap();
        p["parameters"]["Length"] = json!("80");
        p["parameters"]["Thick"] = json!("6");
        p["parts"][0]["features"][2]["suppressed"] = json!(true);
        let resolved = run(json!({"action":"solid_resolve","plan":p}), true)
            .await
            .unwrap();
        assert_eq!(resolved["plan"]["parts"][0]["features"][3]["height"], 8.);
        let r = run(json!({"action":"solid","plan":p}), false)
            .await
            .unwrap();
        assert_eq!(r["status"], "clear");
        assert_eq!(r["parameters"], resolved["parameters"]);
        let volume = 6. * (80. * 32. - 2. * std::f64::consts::PI * 2.7 * 2.7);
        assert!((r["parts"][0]["volume"].as_f64().unwrap() - volume).abs() < 1e-4);
        assert!((r["parts"][2]["relative"]["at"][0].as_f64().unwrap() - 70.).abs() < 1e-5);
        run(json!({"action":"publish","proposal":r["proposal"]}), false)
            .await
            .unwrap();
        let file = dir
            .path()
            .join(r["folder"].as_str().unwrap())
            .join("assembly.json");
        let saved: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        assert_eq!(saved, resolved["plan"]);
        p["parameters"]["Bore"] = json!("Shaft - 0.2");
        let blocked = run(json!({"action":"solid","plan":p}), false)
            .await
            .unwrap();
        assert_eq!(blocked["status"], "blocked");
        assert!(blocked.get("proposal").is_none());
    }
}
