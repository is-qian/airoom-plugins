

use super::super::sexpr::{self, Sx};
use super::{json, Call, Value, B};
use serde_json::Map;

pub const VERB: &str = "stackup";

pub const FINISHES: &[&str] = &["None", "ENIG", "ENEPIG", "HAL SnPb", "HAL lead-free", "Hard gold", "Immersion tin", "Immersion nickel", "Immersion silver", "Immersion gold", "HT_OSP", "OSP", "User defined"];
pub const EDGE_CONNECTORS: &[&str] = &["none", "yes", "bevelled"];
pub const DIELECTRIC_TYPES: &[&str] = &["core", "prepreg"];
pub const SET_KEYS: &[&str] = &["preset", "copper_layers", "thickness", "outer_copper", "inner_copper", "copper", "dielectrics", "layers", "mask", "silk", "finish", "impedance_controlled", "edge_connector", "edge_plating"];
const DIELECTRIC_KEYS: &[&str] = &["type", "thickness", "material", "epsilon_r", "loss_tangent", "locked", "color", "sublayers"];
const MASK_KEYS: &[&str] = &["thickness", "material", "epsilon_r", "loss_tangent", "color"];
const SILK_KEYS: &[&str] = &["material", "color"];

pub const NEEDS_FILE: &str = "this change requires the saved board (layer removal or missing live stackup support): send the stackup op in a kicad_edit call of its own (no other ops) and Backplane writes it to the saved board, which KiCad reloads. Nothing was changed";

#[derive(Clone, Debug, PartialEq)]
pub struct Sub { pub thickness: f64, pub locked: bool, pub material: String, pub epsilon_r: f64, pub loss_tangent: f64, pub color: Option<String>, pub spec_frequency: Option<f64>, pub model: Option<String> }
impl Sub { fn fr4(thickness: f64) -> Self { Sub { thickness, locked: false, material: "FR4".into(), epsilon_r: 4.5, loss_tangent: 0.02, color: None, spec_frequency: None, model: None } } }
#[derive(Clone, Debug, PartialEq)]
pub struct Dielectric { pub kind: String, pub subs: Vec<Sub> }
impl Dielectric { pub fn thickness(&self) -> f64 { self.subs.iter().map(|s| s.thickness).sum() } }
#[derive(Clone, Debug, PartialEq)]
pub struct Mask { pub thickness: f64, pub material: Option<String>, pub epsilon_r: f64, pub loss_tangent: f64, pub color: Option<String> }
impl Default for Mask { fn default() -> Self { Mask { thickness: 0.01, material: None, epsilon_r: 3.3, loss_tangent: 0.0, color: None } } }
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Silk { pub material: Option<String>, pub color: Option<String> }

#[derive(Clone, Debug, PartialEq)]
pub struct Stackup {
    pub copper: Vec<f64>, pub dielectrics: Vec<Dielectric>, pub mask: [Option<Mask>; 2], pub silk: [Option<Silk>; 2], pub paste: [bool; 2],
    pub finish: String, pub impedance_controlled: bool, pub edge_connector: String, pub edge_plating: bool,

    pub defined: bool,
}

fn r(v: f64) -> f64 { (v * 1e6).round() / 1e6 }
fn num(v: f64) -> String { let s = format!("{:.6}", v); let s = s.trim_end_matches('0').trim_end_matches('.'); if s.is_empty() || s == "-0" { "0".into() } else { s.to_string() } }
fn q(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) }
pub fn cu_name(i: usize, n: usize) -> String { if i == 0 { "F.Cu".into() } else if i + 1 == n { "B.Cu".into() } else { format!("In{i}.Cu") } }
const SIDE: [&str; 2] = ["F", "B"];
const SIDE_WORD: [&str; 2] = ["Top", "Bottom"];

impl Stackup {

    pub fn default_for(n: usize, thickness: f64) -> Self {
        let n = n.max(2);
        let each = ((thickness - n as f64 * 0.035 - 0.02) / (n - 1) as f64).max(0.01);
        Stackup { copper: vec![0.035; n], dielectrics: (1..n).map(|i| Dielectric { kind: if n == 2 || i % 2 == 0 { "core" } else { "prepreg" }.into(), subs: vec![Sub::fr4(r(each))] }).collect(),
            mask: [Some(Mask::default()), Some(Mask::default())], silk: [Some(Silk::default()), Some(Silk::default())], paste: [true, true],
            finish: "None".into(), impedance_controlled: false, edge_connector: "none".into(), edge_plating: false, defined: false }
    }

    pub fn thickness(&self) -> f64 { r(self.copper.iter().sum::<f64>() + self.dielectrics.iter().map(Dielectric::thickness).sum::<f64>() + self.mask.iter().flatten().map(|m| m.thickness).sum::<f64>()) }

    fn check_thicknesses(&self) -> Result<(), String> {
        let masks = self.mask.iter().flatten().map(|m| m.thickness);
        let plies = self.dielectrics.iter().flat_map(|d| d.subs.iter().map(|s| s.thickness));
        let mut total = 0_i64;
        for mm in self.copper.iter().copied().chain(masks).chain(plies) {
            let nm = (mm * 1e6).round() as i64;
            if nm <= 0 { return Err("every copper, mask and dielectric ply thickness must round to at least 1 nm".into()) }
            if nm > i32::MAX as i64 - total { return Err("total stackup thickness exceeds KiCad's limit of 2147483647 nm".into()) }
            total += nm;
        }
        Ok(())
    }

    pub fn names(&self) -> Vec<String> {
        let n = self.copper.len(); let mut v = vec![];
        if self.silk[0].is_some() { v.push("F.SilkS".to_string()) } if self.mask[0].is_some() { v.push("F.Mask".into()) }
        for i in 0..n { v.push(cu_name(i, n)); if i + 1 < n { v.push(format!("dielectric {}", i + 1)) } }
        if self.mask[1].is_some() { v.push("B.Mask".into()) } if self.silk[1].is_some() { v.push("B.SilkS".into()) }
        v
    }

    pub fn to_json(&self) -> Value {
        let n = self.copper.len(); let mut rows = vec![];
        let opt = |o: &mut Map<String, Value>, k: &str, v: &Option<String>| { if let Some(s) = v { o.insert(k.into(), json!(s)); } };
        let silk = |rows: &mut Vec<Value>, s: usize| if let Some(k) = &self.silk[s] { let mut o = Map::new(); o.insert("name".into(), json!(format!("{}.SilkS", SIDE[s]))); o.insert("type".into(), json!("silkscreen")); opt(&mut o, "material", &k.material); opt(&mut o, "color", &k.color); rows.push(Value::Object(o)) };
        let mask = |rows: &mut Vec<Value>, s: usize| if let Some(m) = &self.mask[s] { let mut o = Map::new(); o.insert("name".into(), json!(format!("{}.Mask", SIDE[s]))); o.insert("type".into(), json!("soldermask")); o.insert("thickness".into(), json!(r(m.thickness)));
            opt(&mut o, "material", &m.material); o.insert("epsilon_r".into(), json!(m.epsilon_r)); o.insert("loss_tangent".into(), json!(m.loss_tangent)); opt(&mut o, "color", &m.color); rows.push(Value::Object(o)) };
        silk(&mut rows, 0); mask(&mut rows, 0);
        for i in 0..n {
            rows.push(json!({"name": cu_name(i, n), "type": "copper", "thickness": r(self.copper[i])}));
            if let Some(d) = self.dielectrics.get(i) {
                let sub = |s: &Sub| { let mut o = Map::new(); o.insert("thickness".into(), json!(r(s.thickness))); o.insert("material".into(), json!(s.material)); o.insert("epsilon_r".into(), json!(s.epsilon_r)); o.insert("loss_tangent".into(), json!(s.loss_tangent));
                    if s.locked { o.insert("locked".into(), json!(true)); } opt(&mut o, "color", &s.color); o };
                let mut o = Map::new(); o.insert("name".into(), json!(format!("dielectric {}", i + 1))); o.insert("type".into(), json!(d.kind));
                if d.subs.len() == 1 { o.extend(sub(&d.subs[0])) } else { o.insert("thickness".into(), json!(r(d.thickness()))); o.insert("sublayers".into(), json!(d.subs.iter().map(|s| Value::Object(sub(s))).collect::<Vec<_>>())); }
                rows.push(Value::Object(o));
            }
        }
        mask(&mut rows, 1); silk(&mut rows, 1);
        let mut out = json!({"copper_layers": n, "thickness": self.thickness(), "finish": self.finish, "impedance_controlled": self.impedance_controlled, "edge_connector": self.edge_connector, "edge_plating": self.edge_plating, "layers": rows});
        if !self.defined { out["note"] = json!("this board has no stackup of its own yet: these are KiCad's defaults for its layers and thickness. Set one with {stackup: {preset: ...}} (see {stackup: \"presets\"}) or the fab's own values") }
        out
    }

    pub fn from_file(text: &str) -> Result<Self, String> {
        let root = sexpr::parse(text.as_bytes());
        if root.name() != "kicad_pcb" { return Err("not a KiCad board file (.kicad_pcb)".into()) }
        let n = root.get("layers").args().iter().filter(|l| l.args().first().map_or(false, |a| a.text().ends_with(".Cu"))).count().max(2);
        let total = root.get("general").attr("thickness").parse::<f64>().unwrap_or(1.6);
        let st = root.get("setup").get("stackup");
        if st.name() != "stackup" { return Ok(Self::default_for(n, total)) }
        let mut s = Stackup { copper: vec![], dielectrics: vec![], mask: [None, None], silk: [None, None], paste: [false, false], finish: "None".into(), impedance_controlled: false, edge_connector: "none".into(), edge_plating: false, defined: true };
        for l in st.all("layer") {
            let (name, ty) = (l.arg(0), l.attr("type"));

            let mut groups: Vec<Vec<&Sx>> = vec![vec![]];
            for a in l.args().iter().skip(1) { if a.text() == "addsublayer" { groups.push(vec![]) } else if let Some(g) = groups.last_mut() { g.push(a) } }
            let val = |g: &[&Sx], k: &str| g.iter().find(|x| x.name() == k).map(|x| x.arg(0).to_string());
            let f = |g: &[&Sx], k: &str, d: f64| val(g, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(d);
            let top = name.starts_with("F.");
            let side = if top { 0 } else { 1 };
            match ty {
                "copper" => s.copper.push(f(&groups[0], "thickness", 0.035)),
                t if t.ends_with("Silk Screen") => s.silk[side] = Some(Silk { material: val(&groups[0], "material"), color: val(&groups[0], "color") }),
                t if t.ends_with("Solder Paste") => s.paste[side] = true,
                t if t.ends_with("Solder Mask") => s.mask[side] = Some(Mask { thickness: f(&groups[0], "thickness", 0.01), material: val(&groups[0], "material"), epsilon_r: f(&groups[0], "epsilon_r", 3.3), loss_tangent: f(&groups[0], "loss_tangent", 0.0), color: val(&groups[0], "color") }),
                _ => s.dielectrics.push(Dielectric { kind: if ty == "prepreg" { "prepreg" } else { "core" }.into(), subs: groups.iter().map(|g| Sub {
                    thickness: f(g, "thickness", 0.1), locked: g.iter().any(|x| x.name() == "thickness" && x.arg(1) == "locked"), material: val(g, "material").unwrap_or_else(|| "FR4".into()),
                    epsilon_r: f(g, "epsilon_r", 4.5), loss_tangent: f(g, "loss_tangent", 0.02), color: val(g, "color"), spec_frequency: val(g, "spec_frequency").and_then(|v| v.parse().ok()), model: val(g, "dielectric_model") }).collect() }),
            }
        }
        if s.copper.len() < 2 || s.dielectrics.len() + 1 != s.copper.len() { return Err(format!("the board's stackup is not one this op reads: {} copper and {} dielectric layers (open Board Setup > Physical Stackup in KiCad once and save, then try again)", s.copper.len(), s.dielectrics.len())) }
        s.finish = match st.attr("copper_finish") { "" => "None".into(), f => f.to_string() };
        s.impedance_controlled = st.attr("dielectric_constraints") == "yes";
        s.edge_connector = match st.attr("edge_connector") { "yes" => "yes", "bevelled" => "bevelled", _ => "none" }.into();
        s.edge_plating = st.attr("edge_plating") == "yes";
        Ok(s)
    }

    pub fn to_sexpr(&self) -> String {
        let n = self.copper.len(); let mut o = String::from("(stackup\n");
        let layer = |o: &mut String, name: &str, ty: &str, body: &str| *o += &format!("\t\t\t(layer {}\n\t\t\t\t(type {})\n{body}\t\t\t)\n", q(name), q(ty));
        let line = |k: &str, v: String| format!("\t\t\t\t({k} {v})\n");
        let silk = |o: &mut String, s: usize| if let Some(k) = &self.silk[s] { let mut b = String::new(); if let Some(c) = &k.color { b += &line("color", q(c)) } if let Some(m) = &k.material { b += &line("material", q(m)) } layer(o, &format!("{}.SilkS", SIDE[s]), &format!("{} Silk Screen", SIDE_WORD[s]), &b) };
        let paste = |o: &mut String, s: usize| if self.paste[s] { layer(o, &format!("{}.Paste", SIDE[s]), &format!("{} Solder Paste", SIDE_WORD[s]), "") };
        let mask = |o: &mut String, s: usize| if let Some(m) = &self.mask[s] { let mut b = String::new(); if let Some(c) = &m.color { b += &line("color", q(c)) } b += &line("thickness", num(m.thickness));
            if let Some(mat) = &m.material { b += &line("material", q(mat)); b += &line("epsilon_r", num(m.epsilon_r)); b += &line("loss_tangent", num(m.loss_tangent)) } layer(o, &format!("{}.Mask", SIDE[s]), &format!("{} Solder Mask", SIDE_WORD[s]), &b) };
        silk(&mut o, 0); paste(&mut o, 0); mask(&mut o, 0);
        for i in 0..n {
            layer(&mut o, &cu_name(i, n), "copper", &line("thickness", num(self.copper[i])));
            if let Some(d) = self.dielectrics.get(i) {
                let mut b = String::new();
                for (k, s) in d.subs.iter().enumerate() {
                    if k > 0 { b += "\t\t\t\taddsublayer\n" }
                    if let Some(c) = &s.color { b += &line("color", q(c)) }
                    b += &line("thickness", format!("{}{}", num(s.thickness), if s.locked { " locked" } else { "" }));
                    b += &line("material", q(&s.material)); b += &line("epsilon_r", num(s.epsilon_r)); b += &line("loss_tangent", num(s.loss_tangent));
                    if let Some(f) = s.spec_frequency { b += &line("spec_frequency", num(f)); b += &line("dielectric_model", s.model.clone().unwrap_or_else(|| "constant".into())) }
                }
                layer(&mut o, &format!("dielectric {}", i + 1), &d.kind, &b);
            }
        }
        mask(&mut o, 1); paste(&mut o, 1); silk(&mut o, 1);
        o += &format!("\t\t\t(copper_finish {})\n\t\t\t(dielectric_constraints {})\n", q(&self.finish), if self.impedance_controlled { "yes" } else { "no" });
        if self.edge_connector != "none" { o += &format!("\t\t\t(edge_connector {})\n", self.edge_connector) }
        if self.edge_plating { o += "\t\t\t(edge_plating yes)\n" }
        o + "\t\t)"
    }

    pub fn splice(&self, text: &str) -> Result<String, String> {
        let n = self.copper.len();
        let layers = block(text, "(layers", 0).ok_or("the board file has no (layers table")?;
        let setup = block(text, "(setup", layers.1).ok_or("the board file has no (setup block")?;
        let stack = block(&text[..setup.1], "(stackup", setup.0);
        let mut edits: Vec<(usize, usize, String)> = vec![];
        match stack { Some((a, b)) => edits.push((a, b, self.to_sexpr())), None => { let at = setup.0 + "(setup".len(); edits.push((at, at, format!("\n\t\t{}", self.to_sexpr()))) } }
        if let Some(g) = block(&text[..layers.0], "(general", 0) { if let Some((a, b)) = block(&text[..g.1], "(thickness", g.0) { edits.push((a, b, format!("(thickness {})", num(self.thickness())))) } }

        let table = sexpr::parse(text[layers.0..layers.1].as_bytes());
        let rows: Vec<(String, String, String, String)> = table.args().iter().map(|l| { let v = match l { Sx::List(v) => v.as_slice(), _ => &[] }; let t = |i: usize| v.get(i).map(|x| x.text().to_string()).unwrap_or_default(); (t(0), t(1), t(2), t(3)) }).collect();
        let old: Vec<&(String, String, String, String)> = rows.iter().filter(|r| r.1.ends_with(".Cu")).collect();
        if old.len() != n {
            let stack_span = stack.unwrap_or((0, 0));
            for k in (n - 1)..old.len().saturating_sub(1) {
                let name = format!("\"In{k}.Cu\""); let used = text.match_indices(&name).filter(|(i, _)| !(layers.0..layers.1).contains(i) && !(stack_span.0..stack_span.1).contains(i)).count();
                if used > 0 { return Err(format!("In{k}.Cu would be removed going from {} to {n} copper layers, but {used} item(s) are still on it: delete or move them first ({{find: {{layer: \"In{k}.Cu\"}}}} lists them). Nothing was changed", old.len())) }
            }
            let kept = |name: &str| old.iter().find(|r| r.1 == name).map(|r| (r.2.clone(), r.3.clone())).unwrap_or(("signal".into(), String::new()));
            let mut t = String::from("(layers\n");
            for i in 0..n { let name = cu_name(i, n); let id = if i == 0 { 0 } else if i + 1 == n { 2 } else { 2 * i + 2 }; let (ty, user) = kept(&name);
                t += &format!("\t\t({id} {} {ty}{})\n", q(&name), if user.is_empty() { String::new() } else { format!(" {}", q(&user)) }) }
            for r in rows.iter().filter(|r| !r.1.ends_with(".Cu")) { t += &format!("\t\t({} {} {}{})\n", r.0, q(&r.1), r.2, if r.3.is_empty() { String::new() } else { format!(" {}", q(&r.3)) }) }
            edits.push((layers.0, layers.1, t + "\t)"));
        }
        edits.sort_by(|a, b| b.0.cmp(&a.0));
        let mut out = text.to_string();
        for (a, b, new) in edits { out.replace_range(a..b, &new) }
        Self::from_file(&out).map_err(|e| format!("the stackup written would not read back ({e}): nothing was changed"))?;
        Ok(out)
    }

    pub fn from_ipc(resp: &Value) -> Result<Self, String> {
        let st = if resp["stackup"].is_object() { &resp["stackup"] } else { resp };
        let all: Vec<&Value> = st["layers"].as_array().ok_or("KiCad's answer has no stackup layers")?.iter().collect();

        let any = all.iter().any(|l| l["enabled"] == true);
        let mm = |v: &Value| super::mm(&v["value_nm"]);
        let s_opt = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
        let mut s = Stackup { copper: vec![], dielectrics: vec![], mask: [None, None], silk: [None, None], paste: [false, false], finish: "None".into(), impedance_controlled: false, edge_connector: "none".into(), edge_plating: false, defined: true };
        for l in all.into_iter().filter(|l| !any || l["enabled"] == true) {
            let side = if l["layer"].as_str().unwrap_or("").starts_with("BL_B_") { 1 } else { 0 };

            let color = match l.get("color_name") {
                Some(name) => s_opt(name),
                None => color_text(&l["color"]),
            };
            match l["type"].as_str().unwrap_or("") {
                "BSLT_COPPER" => s.copper.push(mm(&l["thickness"])),
                "BSLT_SILKSCREEN" => s.silk[side] = Some(Silk { material: s_opt(&l["silkscreen"]["material_name"]).or(s_opt(&l["material_name"])), color }),
                "BSLT_SOLDERPASTE" => s.paste[side] = true,
                "BSLT_SOLDERMASK" => { let m = &l["soldermask"]; s.mask[side] = Some(Mask { thickness: if m["thickness"].is_object() { mm(&m["thickness"]) } else { mm(&l["thickness"]) }, material: s_opt(&m["material_name"]), epsilon_r: m["epsilon_r"].as_f64().unwrap_or(0.0), loss_tangent: m["loss_tangent"].as_f64().unwrap_or(0.0), color }) }
                "BSLT_DIELECTRIC" => { let d = &l["dielectric"];
                    let subs: Vec<Sub> = d["layer"].as_array().into_iter().flatten().enumerate().map(|(i, p)| Sub { thickness: mm(&p["thickness"]), locked: p["thickness_locked"] == true, material: p["material_name"].as_str().unwrap_or("").to_string(), epsilon_r: p["epsilon_r"].as_f64().unwrap_or(0.0), loss_tangent: p["loss_tangent"].as_f64().unwrap_or(0.0),
                        color: if i == 0 { color.clone() } else { s_opt(&p["color_name"]) }, spec_frequency: p["spec_frequency"].as_f64(), model: match p["dielectric_model"].as_str() { Some("DM_DJORDJEVIC_SARKAR") => Some("djordjevic_sarkar".into()), Some("DM_CONSTANT") => Some("constant".into()), _ => None } }).collect();
                    s.dielectrics.push(Dielectric { kind: if d["type"] == "BSDT_PREPREG" { "prepreg" } else { "core" }.into(), subs: if subs.is_empty() { vec![Sub { color, ..Sub::fr4(mm(&l["thickness"])) }] } else { subs } }) }
                _ => {}
            }
        }
        if s.copper.len() < 2 || s.dielectrics.len() + 1 != s.copper.len() { return Err(format!("KiCad's stackup is not one this op reads: {} copper and {} dielectric layers", s.copper.len(), s.dielectrics.len())) }
        s.finish = s_opt(&st["finish"]["type_name"]).unwrap_or_else(|| "None".into());
        s.impedance_controlled = st["impedance"]["is_controlled"] == true;
        s.edge_connector = match st["edge"]["connector"]["type"].as_str() { Some("BECT_PLAIN") => "yes", Some("BECT_BEVELED") => "bevelled", _ => "none" }.into();
        s.edge_plating = st["edge"]["plating"]["has_edge_plating"] == true;
        Ok(s)
    }

    pub fn to_ipc(&self) -> Value {
        let n = self.copper.len(); let nm = |v: f64| json!({"value_nm": super::nm(v)}); let mut ls = vec![];
        let with_color = |mut v: Value, c: &Option<String>| {
            if let Some(name) = c {
                v["color_name"] = json!(name);
                if let Some(rgba) = color_value(name) { v["color"] = rgba }
            }
            v
        };
        let silk = |ls: &mut Vec<Value>, s: usize| if let Some(k) = &self.silk[s] { ls.push(with_color(json!({"layer": format!("BL_{}_SilkS", SIDE[s]), "enabled": true, "type": "BSLT_SILKSCREEN", "silkscreen": {"material_name": k.material.clone().unwrap_or_default()}}), &k.color)) };
        let paste = |ls: &mut Vec<Value>, s: usize| if self.paste[s] { ls.push(json!({"layer": format!("BL_{}_Paste", SIDE[s]), "enabled": true, "type": "BSLT_SOLDERPASTE"})) };
        let mask = |ls: &mut Vec<Value>, s: usize| if let Some(m) = &self.mask[s] { ls.push(with_color(json!({"layer": format!("BL_{}_Mask", SIDE[s]), "enabled": true, "type": "BSLT_SOLDERMASK", "thickness": nm(m.thickness),
            "soldermask": {"epsilon_r": m.epsilon_r, "loss_tangent": m.loss_tangent, "material_name": m.material.clone().unwrap_or_default(), "thickness": nm(m.thickness)}}), &m.color)) };
        silk(&mut ls, 0); paste(&mut ls, 0); mask(&mut ls, 0);
        for i in 0..n {
            ls.push(json!({"layer": super::layer_enum(&cu_name(i, n)), "enabled": true, "type": "BSLT_COPPER", "thickness": nm(self.copper[i]), "material_name": "copper"}));
            if let Some(d) = self.dielectrics.get(i) {
                let subs: Vec<Value> = d.subs.iter().enumerate().map(|(i, s)| { let mut p = json!({"epsilon_r": s.epsilon_r, "loss_tangent": s.loss_tangent, "material_name": s.material, "thickness": nm(s.thickness), "thickness_locked": s.locked});

                    if i > 0 { if let Some(name) = &s.color { p["color_name"] = json!(name) } }
                    if let Some(f) = s.spec_frequency { p["spec_frequency"] = json!(f); p["dielectric_model"] = json!(if s.model.as_deref() == Some("djordjevic_sarkar") { "DM_DJORDJEVIC_SARKAR" } else { "DM_CONSTANT" }) } p }).collect();
                ls.push(with_color(json!({"layer": "BL_UNDEFINED", "enabled": true, "type": "BSLT_DIELECTRIC", "thickness": nm(d.subs.first().map_or(0.0, |s| s.thickness)),
                    "dielectric": {"type": if d.kind == "prepreg" { "BSDT_PREPREG" } else { "BSDT_CORE" }, "layer": subs}}), &d.subs.first().and_then(|s| s.color.clone())));
            }
        }
        mask(&mut ls, 1); paste(&mut ls, 1); silk(&mut ls, 1);
        json!({"copper_layer_count": n, "finish": {"type_name": self.finish}, "impedance": {"is_controlled": self.impedance_controlled},
            "edge": {"connector": {"type": match self.edge_connector.as_str() { "yes" => "BECT_PLAIN", "bevelled" => "BECT_BEVELED", _ => "BECT_NONE" }}, "plating": {"has_edge_plating": self.edge_plating}}, "layers": ls})
    }
}

fn color_text(c: &Value) -> Option<String> {
    if !c.is_object() { return None }
    let p = |k: &str, d: f64| (c[k].as_f64().unwrap_or(d).clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(format!("#{:02X}{:02X}{:02X}{:02X}", p("r", 0.0), p("g", 0.0), p("b", 0.0), p("a", 0.0)))
}

fn color_value(s: &str) -> Option<Value> {
    let h = s.strip_prefix('#')?; if h.len() != 6 && h.len() != 8 || !h.is_ascii() { return None }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| (v as f64 / 255.0 * 1e4).round() / 1e4);
    Some(json!({"r": p(0)?, "g": p(2)?, "b": p(4)?, "a": if h.len() == 8 { p(6)? } else { 1.0 }}))
}

fn block(text: &str, head: &str, from: usize) -> Option<(usize, usize)> {
    let b = text.as_bytes(); let mut at = from;
    loop {
        let i = at + text.get(at..)?.find(head)?;
        let next = b.get(i + head.len()).copied().unwrap_or(b')');
        if !(next.is_ascii_whitespace() || next == b')' || next == b'(') { at = i + head.len(); continue }
        let (mut depth, mut in_str, mut j) = (0i32, false, i);
        while j < b.len() {
            match b[j] { b'\\' if in_str => j += 1, b'"' => in_str = !in_str, b'(' if !in_str => depth += 1, b')' if !in_str => { depth -= 1; if depth == 0 { return Some((i, j + 1)) } } _ => {} }
            j += 1;
        }
        return None;
    }
}

pub struct Preset { pub name: &'static str, pub copper_layers: usize, pub about: &'static str, build: fn() -> Stackup }
fn fab(outer: f64, inner: f64, d: &[(&str, f64, &str, f64)]) -> Stackup {
    let n = d.len() + 1;
    Stackup { copper: (0..n).map(|i| if i == 0 || i + 1 == n { outer } else { inner }).collect(),
        dielectrics: d.iter().map(|(kind, t, mat, er)| Dielectric { kind: (*kind).into(), subs: vec![Sub { thickness: *t, locked: false, material: (*mat).into(), epsilon_r: *er, loss_tangent: 0.02, color: None, spec_frequency: None, model: None }] }).collect(),
        mask: [Some(Mask { thickness: 0.01524, material: Some("LPI solder mask".into()), epsilon_r: 3.8, loss_tangent: 0.0, color: None }), Some(Mask { thickness: 0.01524, material: Some("LPI solder mask".into()), epsilon_r: 3.8, loss_tangent: 0.0, color: None })],
        silk: [Some(Silk::default()), Some(Silk::default())], paste: [true, true], finish: "None".into(), impedance_controlled: false, edge_connector: "none".into(), edge_plating: false, defined: true }
}

pub const PRESETS: &[Preset] = &[
    Preset { name: "JLC04161H-7628", copper_layers: 4, about: "4 layers, 1.6 mm, 1 oz outer / 0.5 oz inner, 7628 prepreg 0.2104 mm (er 4.4) over a 1.065 mm core: the fab's default 4-layer build", build: || fab(0.035, 0.0152, &[("prepreg", 0.2104, "7628", 4.4), ("core", 1.065, "FR4 core", 4.6), ("prepreg", 0.2104, "7628", 4.4)]) },
    Preset { name: "JLC04161H-3313", copper_layers: 4, about: "4 layers, 1.6 mm, 1 oz outer / 0.5 oz inner, 3313 prepreg 0.0994 mm (er 4.1) over a 1.265 mm core: thin outer dielectric for narrow controlled-impedance traces (USB 3, PCIe, HDMI)", build: || fab(0.035, 0.0152, &[("prepreg", 0.0994, "3313", 4.1), ("core", 1.265, "FR4 core", 4.6), ("prepreg", 0.0994, "3313", 4.1)]) },
    Preset { name: "JLC04161H-2116", copper_layers: 4, about: "4 layers, 1.6 mm, 1 oz outer / 0.5 oz inner, 2116 prepreg 0.1164 mm (er 4.16) over a 1.265 mm core", build: || fab(0.035, 0.0152, &[("prepreg", 0.1164, "2116", 4.16), ("core", 1.265, "FR4 core", 4.6), ("prepreg", 0.1164, "2116", 4.16)]) },
    Preset { name: "JLC06161H-3313", copper_layers: 6, about: "6 layers, 1.6 mm, 1 oz outer / 0.5 oz inner, 3313 prepreg 0.0994 mm (er 4.1) outside, two 0.55 mm cores around a 2116 prepreg 0.1088 mm", build: || fab(0.035, 0.0152, &[("prepreg", 0.0994, "3313", 4.1), ("core", 0.55, "FR4 core", 4.6), ("prepreg", 0.1088, "2116", 4.16), ("core", 0.55, "FR4 core", 4.6), ("prepreg", 0.0994, "3313", 4.1)]) },
    Preset { name: "JLC02161H", copper_layers: 2, about: "2 layers, 1.6 mm, 1 oz copper on a 1.5 mm FR4 core (er 4.6)", build: || fab(0.035, 0.035, &[("core", 1.5, "FR4 core", 4.6)]) },
    Preset { name: "generic-4-1.6", copper_layers: 4, about: "4 layers, 1.6 mm, 1 oz everywhere, FR4 er 4.5: a placeholder until the fab's build is known (not for impedance control)", build: || { let mut s = Stackup::default_for(4, 1.6); s.defined = true; s } },
];
pub fn preset(name: &str) -> Result<Stackup, String> {
    let want = name.trim().to_ascii_lowercase();
    PRESETS.iter().find(|p| p.name.to_ascii_lowercase() == want).map(|p| (p.build)())
        .ok_or_else(|| format!("no stackup preset \"{name}\". Presets: {}. For any other build give the values: {{stackup: {{copper_layers: 4, outer_copper: 0.035, inner_copper: 0.0152, dielectrics: [{{type: \"prepreg\", thickness: 0.2104, material: \"7628\", epsilon_r: 4.4}}, ...]}}}}", PRESETS.iter().map(|p| p.name).collect::<Vec<_>>().join(", ")))
}
pub fn presets_json() -> Value {
    json!({"presets": PRESETS.iter().map(|p| { let s = (p.build)(); json!({"name": p.name, "copper_layers": p.copper_layers, "thickness": s.thickness(), "about": p.about}) }).collect::<Vec<_>>(),
        "use": "{stackup: {preset: \"<name>\", finish: \"ENIG\", impedance_controlled: true}}", "note": PRESET_NOTE})
}
const PRESET_NOTE: &str = "Preset values are the fab's published nominal build; fabs revise them. Before ordering controlled impedance, compare with the fab's current stackup table and its impedance calculator.";

fn keys(o: &Map<String, Value>, valid: &[&str], what: &str) -> Result<(), String> {
    match o.keys().find(|k| !valid.contains(&k.as_str())) { None => Ok(()), Some(k) => Err(format!("{what} has no \"{k}\". Its keys: {}", valid.join(", "))) }
}

fn length(v: &Value, what: &str, oz: bool) -> Result<f64, String> {
    let bad = || format!("{what} is a thickness in mm (a number > 0{}), not {v}", if oz { ", or a copper weight like \"1oz\" / \"0.5oz\"" } else { "" });
    let x = match v {
        Value::Number(n) => n.as_f64().ok_or_else(bad)?,
        Value::String(s) => { let t = s.trim().to_ascii_lowercase().replace(' ', ""); let take = |suffix: &str, k: f64| t.strip_suffix(suffix).and_then(|n| n.parse::<f64>().ok()).map(|n| n * k);
            if oz { if let Some(x) = take("oz", 0.035) { x } else { take("um", 0.001).or(take("mil", 0.0254)).or(take("mm", 1.0)).or(t.parse().ok()).ok_or_else(bad)? } }
            else { take("um", 0.001).or(take("mil", 0.0254)).or(take("mm", 1.0)).or(t.parse().ok()).ok_or_else(bad)? } }
        _ => return Err(bad()),
    };
    if !(x > 0.0 && x <= 10.0) { return Err(bad()) }
    let rounded = r(x);
    if rounded == 0.0 { return Err(format!("{what} gives a zero thickness at KiCad's 1 nm resolution")) }
    Ok(rounded)
}
fn ratio(v: &Value, what: &str, min: f64) -> Result<f64, String> { v.as_f64().filter(|x| *x >= min && *x < 1000.0).ok_or(format!("{what} is a number >= {min}, not {v}")) }
fn text(v: &Value, what: &str) -> Result<String, String> { v.as_str().map(str::to_string).ok_or(format!("{what} is text, not {v}")) }
fn flag(v: &Value, what: &str) -> Result<bool, String> { v.as_bool().ok_or(format!("{what} is true or false, not {v}")) }
fn one_of(v: &Value, what: &str, valid: &[&str]) -> Result<String, String> {
    let s = v.as_str().unwrap_or(""); valid.iter().find(|x| x.eq_ignore_ascii_case(s)).map(|x| x.to_string()).ok_or(format!("{what} is one of {}, not {v}", valid.join(", ")))
}
fn patch_sub(s: &mut Sub, o: &Map<String, Value>, what: &str) -> Result<(), String> {
    if let Some(v) = o.get("thickness") { s.thickness = length(v, &format!("{what}.thickness"), false)? }
    if let Some(v) = o.get("material") { s.material = text(v, &format!("{what}.material"))? }
    if let Some(v) = o.get("epsilon_r") { s.epsilon_r = ratio(v, &format!("{what}.epsilon_r"), 1.0)? }
    if let Some(v) = o.get("loss_tangent") { s.loss_tangent = ratio(v, &format!("{what}.loss_tangent"), 0.0)? }
    if let Some(v) = o.get("locked") { s.locked = flag(v, &format!("{what}.locked"))? }
    if let Some(v) = o.get("color") { s.color = Some(text(v, &format!("{what}.color"))?) }
    Ok(())
}
fn patch_dielectric(d: &mut Dielectric, v: &Value, what: &str) -> Result<(), String> {
    let o = v.as_object().ok_or(format!("{what} is an object with {}", DIELECTRIC_KEYS.join(", ")))?;
    keys(o, DIELECTRIC_KEYS, what)?;
    if let Some(v) = o.get("type") { d.kind = one_of(v, &format!("{what}.type"), DIELECTRIC_TYPES)? }
    if let Some(subs) = o.get("sublayers") {
        let a = subs.as_array().filter(|a| !a.is_empty()).ok_or(format!("{what}.sublayers is a list of {{thickness, material, epsilon_r, loss_tangent}}, top to bottom"))?;
        if o.contains_key("thickness") { return Err(format!("{what} has sublayers: give each its own thickness, not one for the whole")) }

        let base = Sub { color: None, ..d.subs.first().cloned().unwrap_or_else(|| Sub::fr4(0.1)) };
        d.subs = a.iter().enumerate().map(|(k, sv)| { let w = format!("{what}.sublayers[{k}]"); let so = sv.as_object().ok_or(format!("{w} is an object"))?; keys(so, &DIELECTRIC_KEYS[1..7], &w)?;
            let mut s = d.subs.get(k).cloned().unwrap_or_else(|| base.clone()); patch_sub(&mut s, so, &w)?; Ok(s) }).collect::<Result<_, String>>()?;
    } else if d.subs.len() == 1 { patch_sub(&mut d.subs[0], o, what)? }
    else if o.keys().any(|k| k != "type") { return Err(format!("{what} is made of {} sublayers: set them with sublayers: [{{thickness, material, epsilon_r, loss_tangent}}, ...]", d.subs.len())) }
    Ok(())
}
fn patch_mask(m: &mut Mask, v: &Value, what: &str) -> Result<(), String> {
    let o = v.as_object().ok_or(format!("{what} is an object with {}", MASK_KEYS.join(", ")))?; keys(o, MASK_KEYS, what)?;
    if let Some(v) = o.get("thickness") { m.thickness = length(v, &format!("{what}.thickness"), false)? }
    if let Some(v) = o.get("material") { m.material = Some(text(v, &format!("{what}.material"))?) }
    if let Some(v) = o.get("epsilon_r") { m.epsilon_r = ratio(v, &format!("{what}.epsilon_r"), 1.0)?; if m.material.is_none() { m.material = Some("Solder mask".into()) } }
    if let Some(v) = o.get("loss_tangent") { m.loss_tangent = ratio(v, &format!("{what}.loss_tangent"), 0.0)? }
    if let Some(v) = o.get("color") { m.color = Some(text(v, &format!("{what}.color"))?) }
    Ok(())
}
fn patch_silk(k: &mut Silk, v: &Value, what: &str) -> Result<(), String> {
    let o = v.as_object().ok_or(format!("{what} is an object with {}", SILK_KEYS.join(", ")))?; keys(o, SILK_KEYS, what)?;
    if let Some(v) = o.get("material") { k.material = Some(text(v, &format!("{what}.material"))?) }
    if let Some(v) = o.get("color") { k.color = Some(text(v, &format!("{what}.color"))?) }
    Ok(())
}

#[derive(Debug, PartialEq)]
pub enum Ask { Get, Presets, Set }
pub fn ask(arg: &Value) -> Result<Ask, String> {
    match arg {
        Value::String(s) if s == "get" => Ok(Ask::Get), Value::String(s) if s == "presets" => Ok(Ask::Presets), Value::Bool(true) => Ok(Ask::Get),
        Value::Object(o) if o.is_empty() => Ok(Ask::Get),
        Value::Object(o) => { keys(o, SET_KEYS, "stackup")?; Ok(Ask::Set) }
        _ => Err(format!("stackup is \"get\" (the board's stackup), \"presets\" (the fab builds known here), or an object that changes it, with any of: {}. Example: {{stackup: {{preset: \"JLC04161H-7628\", finish: \"ENIG\"}}}}", SET_KEYS.join(", "))),
    }
}

pub fn writes(arg: &Value) -> bool { matches!(ask(arg), Ok(Ask::Set)) }

pub fn validate(arg: &Value, board: bool) -> Result<(), String> {
    if !board { return Err("stackup is a board op: send it with the .kicad_pcb's path".into()) }
    if ask(arg)? != Ask::Set { return Ok(()) }
    let o = arg.as_object().unwrap();

    if o.contains_key("layers") && !o.contains_key("preset") && !o.contains_key("copper_layers") { let mut rest = o.clone(); rest.remove("layers"); return apply(&Stackup::default_for(2, 1.6), &Value::Object(rest)).map(|_| ()) }
    if o.contains_key("dielectrics") || o.contains_key("copper") { if !o.contains_key("preset") && !o.contains_key("copper_layers") { return Ok(()) } }
    apply(&Stackup::default_for(2, 1.6), arg).map(|_| ())
}

pub fn apply(cur: &Stackup, arg: &Value) -> Result<Stackup, String> {
    let o = arg.as_object().ok_or("stackup takes an object to change the stackup")?;
    keys(o, SET_KEYS, "stackup")?;
    let mut s = cur.clone(); s.defined = true;
    if let Some(p) = o.get("preset") {
        let p = preset(p.as_str().ok_or("preset is a name; {stackup: \"presets\"} lists them")?)?;

        let color = |i: usize| cur.mask[i].as_ref().and_then(|m| m.color.clone());
        s.copper = p.copper; s.dielectrics = p.dielectrics;
        s.mask = [p.mask[0].clone().map(|m| Mask { color: color(0), ..m }), p.mask[1].clone().map(|m| Mask { color: color(1), ..m })];
    }
    if let Some(v) = o.get("copper_layers") {
        let n = v.as_u64().filter(|n| *n >= 2 && *n <= 32 && n % 2 == 0).ok_or(format!("copper_layers is the number of copper layers: 2, or an even number up to 32, not {v}"))? as usize;
        if n != s.copper.len() {
            if o.contains_key("preset") { return Err(format!("preset {} is a {}-layer build, and copper_layers asks for {n}: leave copper_layers out, or pick a preset of {n} layers ({{stackup: \"presets\"}})", o["preset"], s.copper.len())) }
            let (outer, inner) = (s.copper[0], if s.copper.len() > 2 { s.copper[1] } else { s.copper[0] });
            let total = match o.get("thickness") { Some(t) => length(t, "thickness", false)?, None => cur.thickness() };
            let masks: f64 = s.mask.iter().flatten().map(|m| m.thickness).sum();
            let each = (total - 2.0 * outer - (n - 2) as f64 * inner - masks) / (n - 1) as f64;
            if each < 0.02 { return Err(format!("a {total} mm board has no room for {n} copper layers: give a larger thickness, or the dielectrics themselves")) }
            let like = s.dielectrics.first().and_then(|d| d.subs.first()).cloned().unwrap_or_else(|| Sub::fr4(each));
            s.copper = (0..n).map(|i| if i == 0 || i + 1 == n { outer } else { inner }).collect();
            s.dielectrics = (1..n).map(|i| Dielectric { kind: if n == 2 || i % 2 == 0 { "core" } else { "prepreg" }.into(), subs: vec![Sub { thickness: r(each), locked: false, color: None, ..like.clone() }] }).collect();
        }
    }
    let n = s.copper.len();
    if let Some(v) = o.get("dielectrics") {
        let a = v.as_array().filter(|a| a.len() == n - 1).ok_or(format!("dielectrics lists the {} dielectric(s) between the {n} copper layers, top to bottom, each {{type: core|prepreg, thickness, material, epsilon_r, loss_tangent}}; it has {}. To change the layer count too, send copper_layers with it",
            n - 1, v.as_array().map_or("no list".to_string(), |a| a.len().to_string())))?;
        for (i, dv) in a.iter().enumerate() { patch_dielectric(&mut s.dielectrics[i], dv, &format!("dielectrics[{i}]"))? }
    }
    if let Some(v) = o.get("copper") {
        let a = v.as_array().filter(|a| a.len() == n).ok_or(format!("copper lists the thickness of each of the {n} copper layers, top to bottom (mm, or \"1oz\"); for all outer or all inner layers use outer_copper / inner_copper"))?;
        for (i, cv) in a.iter().enumerate() { s.copper[i] = length(cv, &format!("copper[{i}]"), true)? }
    }
    if let Some(v) = o.get("outer_copper") { let t = length(v, "outer_copper", true)?; s.copper[0] = t; s.copper[n - 1] = t }
    if let Some(v) = o.get("inner_copper") {
        if n == 2 { return Err("inner_copper: a 2-layer board has no inner copper (copper_layers: 4 adds some)".into()) }
        let t = length(v, "inner_copper", true)?; for c in &mut s.copper[1..n - 1] { *c = t }
    }
    if let Some(v) = o.get("mask") { for i in 0..2 { patch_mask(s.mask[i].get_or_insert_with(Mask::default), v, "mask")? } }
    if let Some(v) = o.get("silk") { for i in 0..2 { patch_silk(s.silk[i].get_or_insert_with(Silk::default), v, "silk")? } }
    if let Some(v) = o.get("layers") {
        let m = v.as_object().ok_or("layers is an object of the layers to change by name: {\"dielectric 1\": {thickness: 0.2104, epsilon_r: 4.4}, \"F.Cu\": {thickness: 0.035}}")?;
        for (name, pv) in m {
            let what = format!("layers[\"{name}\"]");
            let unknown = || format!("the stackup has no layer \"{name}\". Its layers, top to bottom: {}", s.names().join(", "));
            if let Some(k) = name.strip_prefix("dielectric ").and_then(|k| k.trim().parse::<usize>().ok()) {
                if k < 1 || k >= n { return Err(unknown()) }
                patch_dielectric(&mut s.dielectrics[k - 1], pv, &what)?
            } else if name.ends_with(".Cu") {
                let i = (0..n).find(|i| cu_name(*i, n) == *name).ok_or_else(unknown)?;
                let po = pv.as_object().ok_or(format!("{what} is {{thickness}}"))?; keys(po, &["thickness"], &what)?;
                if let Some(t) = po.get("thickness") { s.copper[i] = length(t, &format!("{what}.thickness"), true)? }
            } else { match name.as_str() {
                "F.Mask" => patch_mask(s.mask[0].get_or_insert_with(Mask::default), pv, &what)?, "B.Mask" => patch_mask(s.mask[1].get_or_insert_with(Mask::default), pv, &what)?,
                "F.SilkS" => patch_silk(s.silk[0].get_or_insert_with(Silk::default), pv, &what)?, "B.SilkS" => patch_silk(s.silk[1].get_or_insert_with(Silk::default), pv, &what)?,
                _ => return Err(unknown()) } }
        }
    }

    if o.contains_key("preset") || s.copper.len() != cur.copper.len() {
        for (new, old) in s.dielectrics.iter_mut().zip(&cur.dielectrics) {
            for (ply, previous) in new.subs.iter_mut().zip(&old.subs) {
                if ply.color.is_none() { ply.color.clone_from(&previous.color) }
            }
        }
    }
    if let Some(v) = o.get("finish") { s.finish = one_of(v, "finish", FINISHES)? }
    if let Some(v) = o.get("impedance_controlled") { s.impedance_controlled = flag(v, "impedance_controlled")? }
    if let Some(v) = o.get("edge_connector") { s.edge_connector = match v { Value::Bool(b) => if *b { "yes" } else { "none" }.to_string(), _ => one_of(v, "edge_connector", EDGE_CONNECTORS)? } }
    if let Some(v) = o.get("edge_plating") { s.edge_plating = flag(v, "edge_plating")? }
    if let Some(v) = o.get("thickness") {
        let want = length(v, "thickness", false)?; let gap = want - s.thickness();
        let explicit = o.contains_key("dielectrics") || o.contains_key("preset") || o.get("layers").and_then(Value::as_object).is_some_and(|m| m.keys().any(|k| k.starts_with("dielectric ")));
        if explicit { if gap.abs() > 0.1 * want.max(0.1) { return Err(format!("thickness {want} mm is not what these layers add up to ({} mm): leave thickness out (it is the sum of the layers), or change a dielectric", s.thickness())) } }
        else if gap.abs() > 1e-6 {

            let pick = |d: &Dielectric| d.kind == "core";
            let any_core = s.dielectrics.iter().any(|d| pick(d) && d.subs.iter().any(|x| !x.locked));
            let mut free: Vec<&mut Sub> = s.dielectrics.iter_mut().filter(|d| !any_core || pick(d)).flat_map(|d| d.subs.iter_mut()).filter(|x| !x.locked).collect();
            if free.is_empty() { return Err("thickness cannot be reached: every dielectric's thickness is locked".into()) }
            let each = gap / free.len() as f64;
            if free.iter().any(|x| x.thickness + each < 0.02) { return Err(format!("a {want} mm board has no room for this copper and these dielectrics (they need at least {} mm): give a larger thickness or thinner layers", num(r(want - gap - free.iter().map(|x| x.thickness - 0.02).sum::<f64>())))) }
            for x in free.iter_mut() { x.thickness = r(x.thickness + each) }
        }
    }
    s.check_thicknesses()?;
    Ok(s)
}

fn changed(before: &Stackup, after: &Stackup, arg: &Value) -> Value {
    let (a, b) = (before.to_json(), after.to_json());
    let mut diff = vec![];
    for k in ["copper_layers", "thickness", "finish", "impedance_controlled", "edge_connector", "edge_plating"] { if a[k] != b[k] { diff.push(format!("{k}: {} -> {}", a[k], b[k])) } }
    let rows = |v: &Value| -> Vec<(String, Value)> { v["layers"].as_array().into_iter().flatten().map(|l| (l["name"].as_str().unwrap_or("").to_string(), l.clone())).collect() };
    let (ra, rb) = (rows(&a), rows(&b));
    for (name, row) in &rb { match ra.iter().find(|x| x.0 == *name) {
        None => diff.push(format!("{name}: added")),
        Some((_, old)) => for (k, v) in row.as_object().into_iter().flatten() { if old[k] != *v { diff.push(format!("{name}.{k}: {} -> {v}", old[k])) } } } }
    for (name, _) in &ra { if !rb.iter().any(|x| x.0 == *name) { diff.push(format!("{name}: removed")) } }
    let mut out = json!({"stackup": b, "changed": diff});
    let mut next = vec![];
    if arg.get("preset").is_some() { out["note"] = json!(PRESET_NOTE) }
    if before.copper.len() != after.copper.len() || before.dielectrics != after.dielectrics || before.copper != after.copper {
        next.push("Track widths for a target impedance depend on these values: set the net classes' widths and gaps for this stackup ({netclass: ...}), then refill zones.".to_string()) }
    if !next.is_empty() { out["next"] = json!(next.join(" ")) }
    out
}

pub fn unhandled(e: &str) -> bool { e.contains("AS_UNHANDLED") || e.contains("no handler") || e.contains("not yet implemented") || e.contains("not implemented") || e.contains("Read-only for now") }

pub fn live_capable(caps: &[String]) -> bool { caps.iter().any(|c| { let c = c.to_ascii_lowercase(); c.contains("updateboardstackup") || c == "stackup-write" || c == "board.stackup.write" }) }

fn enabled_layers(response: &Value) -> Result<(usize, Vec<String>), String> {
    let n = response["copper_layer_count"].as_u64().filter(|n| (2..=32).contains(n) && n % 2 == 0)
        .ok_or("KiCad returned no valid copper_layer_count")? as usize;
    let layers = response["layers"].as_array().ok_or("KiCad returned no enabled layer list")?;
    let mut other = Vec::new();
    for layer in layers {
        let name = layer.as_str().filter(|l| l.starts_with("BL_")).ok_or("unknown enabled layer in KiCad response")?;
        if !name.ends_with("_Cu") { other.push(name.to_owned()) }
    }
    if layers.len() - other.len() != n || (0..n).any(|i| !layers.contains(&json!(super::layer_enum(&cu_name(i, n))))) {
        return Err(format!("KiCad's enabled copper layers disagree with its count of {n}"));
    }
    Ok((n, other))
}

async fn enable_copper(c: &dyn Call, doc: &Value, n: usize, stack: &Value, write_started: &mut bool) -> Result<bool, String> {
    let get = format!("{B}GetBoardEnabledLayers");
    let (old, mut other) = enabled_layers(&c.call(&get, json!({"board": doc})).await?)?;
    if old == n { return Ok(false) }
    if old > n { return Err(NEEDS_FILE.into()) }
    for (i, row) in stack["layers"].as_array().into_iter().flatten().enumerate() {

        let plies = row["dielectric"]["layer"].as_array().into_iter().flatten();
        for material in row.get("soldermask").into_iter().chain(plies) {
            if material["epsilon_r"].as_f64().unwrap_or_default() < 1.0
                || material["loss_tangent"].as_f64().unwrap_or_default() < 0.0
                || material["spec_frequency"].as_f64().unwrap_or_default() < 0.0 {
                return Err(format!("stackup.layers[{i}] needs epsilon_r >= 1 and nonnegative loss_tangent and spec_frequency before enabling more layers"));
            }
        }
        if matches!(row["type"].as_str(), Some("BSLT_SILKSCREEN" | "BSLT_SOLDERMASK" | "BSLT_SOLDERPASTE")) {
            let layer = row["layer"].as_str().unwrap().to_owned();
            if !other.contains(&layer) { other.push(layer) }
        }
    }
    let msg = json!({"board": doc, "copper_layer_count": n, "layers": other});
    *write_started = true;
    if let Err(e) = c.call(&format!("{B}SetBoardEnabledLayers"), msg).await {
        if unhandled(&e) { *write_started = false; return Err(NEEDS_FILE.into()) }
        return Err(format!("could not confirm enabled layers in KiCad: {e}"))
    }
    let response = c.call(&get, json!({"board": doc})).await
        .map_err(|e| format!("requested {n} copper layers in the open board but could not verify them: {e}"))?;
    let (actual, kept) = enabled_layers(&response)?;
    if actual != n || !other.iter().all(|l| kept.contains(l)) {
        return Err(format!("requested {n} copper layers with the board's technical layers preserved, KiCad reports {actual} copper layers and {kept:?}"));
    }
    Ok(true)
}

pub(super) async fn run(c: &dyn Call, doc: &Value, arg: &Value, write_started: &mut bool) -> Result<Value, String> {
    *write_started = false;
    match ask(arg)? {
        Ask::Presets => Ok(presets_json()),
        Ask::Get => Ok(json!({"stackup": Stackup::from_ipc(&c.call(&format!("{B}GetBoardStackup"), json!({"board": doc})).await?)?.to_json()})),
        Ask::Set => {
            let current = c.call(&format!("{B}GetBoardStackup"), json!({"board": doc})).await?;
            let before = Stackup::from_ipc(&current)?;
            let want = apply(&before, arg)?;
            let n = want.copper.len();
            let stack = want.to_ipc();

            let resize = if arg.get("preset").is_some() || arg.get("copper_layers").is_some() {
                if current["stackup"].get("copper_layer_count").is_none() && current.get("copper_layer_count").is_none() && !live_capable(&c.caps()) {
                    return Err(NEEDS_FILE.into())
                }
                enable_copper(c, doc, n, &stack, write_started).await?
            } else { false };
            if !resize && want == before { return Ok(json!({"stackup": before.to_json(), "changed": [], "note": "the stackup already has these values"})) }
            *write_started = true;
            let resp = match c.call(&format!("{B}UpdateBoardStackup"), json!({"board": doc, "stackup": stack})).await {
                Ok(v) => v,
                Err(e) if resize => return Err(format!("KiCad enabled {n} copper layers in the open board but the physical stackup update was not confirmed: {e}")),
                Err(e) if unhandled(&e) => { *write_started = false; return Err(NEEDS_FILE.into()) }
                Err(e) => return Err(e),
            };

            let after = match Stackup::from_ipc(&resp) {
                Ok(s) if !resize => s,
                _ => Stackup::from_ipc(&c.call(&format!("{B}GetBoardStackup"), json!({"board": doc})).await?)?,
            };
            if after.copper.len() != n { return Err(format!("requested {n} copper layers, but the open board's stackup has {}", after.copper.len())) }
            let mut out = changed(&before, &after, arg);
            if after.to_json() != want.to_json() { out["differs"] = json!("KiCad kept some values differently from what was asked: `stackup` is what the board has now") }
            Ok(out)
        }
    }
}

pub fn run_text(text: &str, args: &[&Value]) -> Result<(Vec<Value>, Option<String>), String> {
    let mut cur: Option<Stackup> = None; let (mut out, mut new) = (vec![], None::<String>);
    for arg in args {
        match ask(arg)? {
            Ask::Presets => out.push(presets_json()),
            Ask::Get => { let s = match &cur { Some(s) => s.clone(), None => Stackup::from_file(text)? }; out.push(json!({"stackup": s.to_json()})); cur = Some(s) }
            Ask::Set => {
                let before = match &cur { Some(s) => s.clone(), None => Stackup::from_file(text)? };
                let after = apply(&before, arg)?;
                if after == before { out.push(json!({"stackup": before.to_json(), "changed": [], "note": "the stackup already has these values"})) }
                else { new = Some(after.splice(new.as_deref().unwrap_or(text))?); out.push(changed(&before, &after, arg)) }
                cur = Some(after);
            }
        }
    }
    Ok((out, new))
}

pub fn run_file(path: &str, args: &[&Value]) -> Result<(Vec<Value>, bool), String> {
    if !path.ends_with(".kicad_pcb") { return Err("stackup is a board op: send it with the .kicad_pcb's path".into()) }
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let (out, new) = run_text(&text, args)?;
    let Some(new) = new else { return Ok((out, false)) };
    let tmp = format!("{path}.stackup.tmp");
    std::fs::write(&tmp, new).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| { let _ = std::fs::remove_file(&tmp); format!("cannot write {path}: {e}") })?;
    Ok((out, true))
}

pub fn doc() -> Value {
    json!({
        "op": VERB, "on": "board", "summary": "Read or set the board's physical stackup (Board Setup > Physical Stackup): copper count and thicknesses, dielectric type/thickness/material/epsilon_r/loss_tangent, solder mask, finish, impedance control. Lengths in mm.",
        "forms": {
            "\"get\"": "the stackup as rows, top to bottom (read only)",
            "\"presets\"": "the fab builds known here (read only, no board needed)",
            "{...}": "a change: any of the keys below, applied in this order: preset, copper_layers, dielectrics, copper, layers, finish and flags, thickness",
        },
        "keys": {
            "preset": {"type": "string", "values": PRESETS.iter().map(|p| p.name).collect::<Vec<_>>(), "does": "a fab's whole build (sets the copper count too); the board's colours, finish and edge settings stay"},
            "copper_layers": {"type": "integer", "values": "2, 4, 6 ... 32", "does": "changes the number of copper layers; refused while a layer that would go still has items"},
            "thickness": {"type": "mm", "does": "the finished board thickness: reached by resizing the cores (ignored as a target when the dielectrics are given, where it must match their sum)"},
            "outer_copper": {"type": "mm | \"1oz\"", "does": "F.Cu and B.Cu"}, "inner_copper": {"type": "mm | \"0.5oz\"", "does": "every inner copper layer"},
            "copper": {"type": "[mm | oz, ...]", "does": "every copper layer, top to bottom"},
            "dielectrics": {"type": "[{type, thickness, material, epsilon_r, loss_tangent, locked?, color?, sublayers?}, ...]", "does": "every dielectric between copper, top to bottom (one fewer than copper layers)", "type_values": DIELECTRIC_TYPES},
            "layers": {"type": "{name: {...}}", "does": "single layers by name (\"dielectric 1\", \"F.Cu\", \"In1.Cu\", \"F.Mask\", \"F.SilkS\" ...) with the keys of their kind"},
            "mask": {"type": "{thickness, material, epsilon_r, loss_tangent, color}", "does": "both solder masks"}, "silk": {"type": "{material, color}", "does": "both silkscreens"},
            "finish": {"type": "string", "values": FINISHES}, "impedance_controlled": {"type": "boolean"}, "edge_connector": {"type": "string", "values": EDGE_CONNECTORS}, "edge_plating": {"type": "boolean"},
        },
        "examples": [
            {"stackup": "get"},
            {"stackup": {"preset": "JLC04161H-7628", "finish": "ENIG", "impedance_controlled": true}},
            {"stackup": {"copper_layers": 4, "thickness": 1.6, "outer_copper": "1oz", "inner_copper": "0.5oz"}},
            {"stackup": {"layers": {"dielectric 1": {"type": "prepreg", "thickness": 0.0994, "material": "3313", "epsilon_r": 4.1}}}},
        ],
        "notes": ["Sent with other ops it is written through KiCad (UpdateBoardStackup) where the runtime has that; sent alone it also works on a KiCad without it, by the saved board file.", PRESET_NOTE],
    })
}
