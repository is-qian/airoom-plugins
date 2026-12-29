

use serde_json::{json, Value};

pub const SCH_VERSION: u32 = 20260306;
pub const PCB_VERSION: u32 = 20260206;

const PAPERS: &[(&str, &str)] = &[("A5", "PS_A5"), ("A4", "PS_A4"), ("A3", "PS_A3"), ("A2", "PS_A2"), ("A1", "PS_A1"), ("A0", "PS_A0"), ("A", "PS_ANSI_A"), ("B", "PS_ANSI_B"), ("C", "PS_ANSI_C"),
    ("D", "PS_ANSI_D"), ("E", "PS_ANSI_E"), ("GERBER", "PS_GERBER"), ("USLetter", "PS_US_LETTER"), ("USLegal", "PS_US_LEGAL"), ("USLedger", "PS_US_LEDGER")];
pub const PAPER_NAMES: &str = "A5, A4, A3, A2, A1, A0, A, B, C, D, E, USLetter, USLegal, USLedger, or [width, height] in mm";

#[derive(Clone, Debug, PartialEq)]
pub enum Paper { Named(&'static str, &'static str, bool), User(f64, f64) }
pub fn paper(o: &Value) -> Result<Option<Paper>, String> {
    let portrait = o["portrait"].as_bool().unwrap_or(false);
    match &o["paper"] {
        Value::Null => if portrait { Ok(Some(Paper::Named("A4", "PS_A4", true))) } else { Ok(None) },
        Value::Array(a) => match (a.first().and_then(Value::as_f64), a.get(1).and_then(Value::as_f64)) {
            (Some(w), Some(h)) if a.len() == 2 && (25.0..=3000.0).contains(&w) && (25.0..=3000.0).contains(&h) => Ok(Some(Paper::User(w, h))),
            _ => Err(format!("paper as a size is [width, height] in mm, each 25 to 3000 ({PAPER_NAMES})")) },
        Value::String(s) => { let t = s.trim().to_ascii_lowercase().replace([' ', '_', '-'], "");
            let t = match t.as_str() { "letter" => "usletter", "legal" => "uslegal", "ledger" | "tabloid" => "usledger", x => x };
            PAPERS.iter().find(|(n, _)| n.to_ascii_lowercase() == t).map(|(n, e)| Some(Paper::Named(n, e, portrait))).ok_or(format!("no paper `{s}`: {PAPER_NAMES}")) }
        _ => Err(format!("paper is a name or a size: {PAPER_NAMES}")),
    }
}
impl Paper {

    pub fn sexpr(&self) -> String { match self { Paper::Named(n, _, p) => format!("\"{n}\"{}", if *p { " portrait" } else { "" }), Paper::User(w, h) => format!("\"User\" {} {}", num(*w), num(*h)) } }

    pub fn settings(&self) -> Value { match self {
        Paper::Named(_, e, p) => json!({"page_size": e, "orientation": if *p { "PO_PORTRAIT" } else { "PO_LANDSCAPE" }}),
        Paper::User(w, h) => json!({"page_size": "PS_USER", "user_page_size": {"x_nm": ((w * 1e6).round() as i64).to_string(), "y_nm": ((h * 1e6).round() as i64).to_string()}, "orientation": "PO_LANDSCAPE"}) } }
}

pub fn title(o: &Value) -> Result<Option<[String; 13]>, String> {
    let mut t: [String; 13] = Default::default(); let mut any = false;
    for (i, k) in ["title", "date", "rev", "company"].iter().enumerate() { match &o[*k] { Value::Null => {}, Value::String(s) => { t[i] = s.clone(); any = true }, _ => return Err(format!("{k} is text")) } }
    match &o["comments"] { Value::Null => {}
        Value::Array(a) if a.len() <= 9 && a.iter().all(Value::is_string) => for (i, c) in a.iter().enumerate() { t[4 + i] = c.as_str().unwrap_or("").into(); any = true },
        Value::String(s) => { t[4] = s.clone(); any = true }
        _ => return Err("comments is a list of up to nine texts".into()) }
    Ok(any.then_some(t))
}

pub fn title_info(t: &[String; 13]) -> Value {
    let mut m = json!({"title": t[0], "date": t[1], "revision": t[2], "company": t[3]});
    for i in 0..9 { if !t[4 + i].is_empty() { m[format!("comment{}", i + 1)] = json!(t[4 + i]) } }
    m
}
fn title_sexpr(t: &[String; 13]) -> String {
    let mut s = String::from("\t(title_block\n");
    for (i, k) in ["title", "date", "rev", "company"].iter().enumerate() { if !t[i].is_empty() { s += &format!("\t\t({k} {})\n", q(&t[i])) } }
    for i in 0..9 { if !t[4 + i].is_empty() { s += &format!("\t\t(comment {} {})\n", i + 1, q(&t[4 + i])) } }
    s + "\t)\n"
}

pub fn q(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "")) }
fn num(v: f64) -> String { let s = format!("{:.4}", v); s.trim_end_matches('0').trim_end_matches('.').to_string() }

pub fn uuid() -> String { uuid::Uuid::new_v4().to_string() }
pub fn sch_text(id: &str, paper: Option<&Paper>, title: Option<&[String; 13]>) -> String {
    format!("(kicad_sch\n\t(version {SCH_VERSION})\n\t(generator \"eeschema\")\n\t(generator_version \"10.0\")\n\t(uuid {})\n\t(paper {})\n{}\t(lib_symbols)\n\t(sheet_instances\n\t\t(path \"/\"\n\t\t\t(page \"1\")\n\t\t)\n\t)\n\t(embedded_fonts no)\n)\n",
        q(id), paper.map_or("\"A4\"".to_string(), Paper::sexpr), title.map(title_sexpr).unwrap_or_default())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Board { pub copper: u32, pub thickness: f64, pub outline: Option<(f64, f64, f64, f64)> }
pub fn board(o: &Value) -> Result<Board, String> {
    let copper = match &o["layers"] { Value::Null => 2, v => v.as_u64().filter(|n| *n >= 2 && *n <= 32 && n % 2 == 0).ok_or("layers is the number of copper layers: 2, or an even number up to 32")? as u32 };
    let thickness = match &o["thickness"] { Value::Null => 1.6, v => v.as_f64().filter(|t| *t >= 0.1 && *t <= 10.0 && *t > copper as f64 * 0.035 + 0.02 + 0.02 * (copper - 1) as f64).ok_or("thickness is the board's in mm (0.1 to 10, and room for its copper)")? };
    let pt = |v: &Value, what: &str| -> Result<(f64, f64), String> { match (v[0].as_f64(), v[1].as_f64()) { (Some(x), Some(y)) if v.as_array().is_some_and(|a| a.len() == 2) => Ok((x, y)), _ => Err(format!("{what} in mm")) } };
    let outline = match &o["size"] { Value::Null => None, v => { let (w, h) = pt(v, "size is the board's [width, height]")?; if !(w > 0.0 && h > 0.0 && w <= 2000.0 && h <= 2000.0) { return Err("size is the board's [width, height] in mm, each up to 2000".into()) }
        let (x, y) = if o["at"].is_null() { (100.0, 100.0) } else { pt(&o["at"], "at is the outline's top left corner [x, y]")? }; Some((x, y, x + w, y + h)) } };
    Ok(Board { copper, thickness, outline })
}

pub fn pcb_text(b: &Board, paper: Option<&Paper>, title: Option<&[String; 13]>, outline_id: &str) -> String {
    let inner = b.copper - 2;
    let mut layers = String::from("\t\t(0 \"F.Cu\" signal)\n");
    for i in 1..=inner { layers += &format!("\t\t({} \"In{i}.Cu\" signal)\n", 2 * i + 2) }
    layers += "\t\t(2 \"B.Cu\" signal)\n";
    for (n, name, user) in [(9, "F.Adhes", "F.Adhesive"), (11, "B.Adhes", "B.Adhesive"), (13, "F.Paste", ""), (15, "B.Paste", ""), (5, "F.SilkS", "F.Silkscreen"), (7, "B.SilkS", "B.Silkscreen"), (1, "F.Mask", ""), (3, "B.Mask", ""),
        (17, "Dwgs.User", "User.Drawings"), (19, "Cmts.User", "User.Comments"), (21, "Eco1.User", "User.Eco1"), (23, "Eco2.User", "User.Eco2"), (25, "Edge.Cuts", ""), (27, "Margin", ""), (31, "F.CrtYd", "F.Courtyard"), (29, "B.CrtYd", "B.Courtyard"), (35, "F.Fab", ""), (33, "B.Fab", "")] {
        layers += &if user.is_empty() { format!("\t\t({n} \"{name}\" user)\n") } else { format!("\t\t({n} \"{name}\" user \"{user}\")\n") } }

    let gaps = b.copper - 1; let each = (b.thickness - b.copper as f64 * 0.035 - 0.02) / gaps as f64;
    let cu = |name: &str| format!("\t\t\t(layer \"{name}\"\n\t\t\t\t(type \"copper\")\n\t\t\t\t(thickness 0.035)\n\t\t\t)\n");
    let mut stack = String::from("\t\t\t(layer \"F.SilkS\"\n\t\t\t\t(type \"Top Silk Screen\")\n\t\t\t)\n\t\t\t(layer \"F.Paste\"\n\t\t\t\t(type \"Top Solder Paste\")\n\t\t\t)\n\t\t\t(layer \"F.Mask\"\n\t\t\t\t(type \"Top Solder Mask\")\n\t\t\t\t(thickness 0.01)\n\t\t\t)\n");
    stack += &cu("F.Cu");
    for i in 1..=gaps {
        let kind = if gaps == 1 || i % 2 == 0 { "core" } else { "prepreg" };
        stack += &format!("\t\t\t(layer \"dielectric {i}\"\n\t\t\t\t(type \"{kind}\")\n\t\t\t\t(thickness {})\n\t\t\t\t(material \"FR4\")\n\t\t\t\t(epsilon_r 4.5)\n\t\t\t\t(loss_tangent 0.02)\n\t\t\t)\n", num(each));
        stack += &cu(&if i == gaps { "B.Cu".to_string() } else { format!("In{i}.Cu") });
    }
    stack += "\t\t\t(layer \"B.Mask\"\n\t\t\t\t(type \"Bottom Solder Mask\")\n\t\t\t\t(thickness 0.01)\n\t\t\t)\n\t\t\t(layer \"B.Paste\"\n\t\t\t\t(type \"Bottom Solder Paste\")\n\t\t\t)\n\t\t\t(layer \"B.SilkS\"\n\t\t\t\t(type \"Bottom Silk Screen\")\n\t\t\t)\n\t\t\t(copper_finish \"None\")\n\t\t\t(dielectric_constraints no)\n";
    let edge = b.outline.map(|(x0, y0, x1, y1)| format!("\t(gr_rect\n\t\t(start {} {})\n\t\t(end {} {})\n\t\t(stroke\n\t\t\t(width 0.05)\n\t\t\t(type default)\n\t\t)\n\t\t(fill no)\n\t\t(layer \"Edge.Cuts\")\n\t\t(uuid {})\n\t)\n", num(x0), num(y0), num(x1), num(y1), q(outline_id))).unwrap_or_default();
    format!("(kicad_pcb\n\t(version {PCB_VERSION})\n\t(generator \"pcbnew\")\n\t(generator_version \"10.0\")\n\t(general\n\t\t(thickness {})\n\t\t(legacy_teardrops no)\n\t)\n\t(paper {})\n{}\t(layers\n{layers}\t)\n\t(setup\n\t\t(stackup\n{stack}\t\t)\n\t\t(pad_to_mask_clearance 0)\n\t\t(allow_soldermask_bridges_in_footprints no)\n\t)\n\t(net 0 \"\")\n{edge}\t(embedded_fonts no)\n)\n",
        num(b.thickness), paper.map_or("\"A4\"".to_string(), Paper::sexpr), title.map(title_sexpr).unwrap_or_default())
}

pub fn pro_text(stem: &str, root: Option<&str>) -> String {
    let mut p = json!({
        "board": {"design_settings": {"rules": {"min_clearance": 0.15, "min_copper_edge_clearance": 0.3, "min_hole_clearance": 0.25, "min_hole_to_hole": 0.25,
            "min_through_hole_diameter": 0.3, "min_track_width": 0.15, "min_via_annular_width": 0.1, "min_via_diameter": 0.5}}},
        "meta": {"filename": format!("{stem}.kicad_pro"), "version": 3},
        "net_settings": {"classes": [{"name": "Default", "clearance": 0.2, "track_width": 0.2, "via_diameter": 0.6, "via_drill": 0.3, "diff_pair_width": 0.2, "diff_pair_gap": 0.25}], "meta": {"version": 4}},
    });
    if let Some(id) = root { p["sheets"] = json!([[id, "Root"]]) }
    serde_json::to_string_pretty(&p).unwrap_or_default() + "\n"
}

pub fn sheet_way(root: &str) -> String {
    format!("a hierarchical sub-sheet is made by adding its sheet symbol to the schematic above it, and KiCad then writes its file: kicad_edit {{path: \"{root}\", ops: [{{add: [{{sheet: {{name: \"Power\", file: \"power.kicad_sch\", at: [50, 50], size: [40, 25], pins: [{{name: \"VIN\", side: \"left\", type: \"input\"}}]}}}}]}}, {{add: [...], sheet: \"Power\"}}]}}")
}

pub fn plan(path: &str, opts: &Value, exists: bool, pros: &[String]) -> Result<Vec<(String, String)>, String> {
    let p = std::path::Path::new(path);
    let (Some(dir), Some(stem), ext) = (p.parent().map(|d| d.to_string_lossy().into_owned()), p.file_stem().map(|s| s.to_string_lossy().into_owned()), p.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default()) else { return Err("create needs the absolute path of the new .kicad_sch or .kicad_pcb".into()) };
    let board = match ext.as_str() { "kicad_pcb" => true, "kicad_sch" => false,
        "kicad_pro" => return Err("create makes a schematic (.kicad_sch) or a board (.kicad_pcb), and the project file (.kicad_pro) with the first of them: name one of those".into()),
        _ => return Err("create makes a schematic (.kicad_sch) or a board (.kicad_pcb): path must end in one of those".into()) };
    if stem.is_empty() || stem.starts_with('.') { return Err("the new file needs a name before its extension".into()) }
    let name = format!("{stem}.{ext}");
    if exists { return Err(format!("{name} already exists, and create never overwrites or empties a file: nothing was changed. To edit it, send the call without create; for a new design choose a name that is free")) }

    if !opts.is_boolean() && !opts.is_object() { return Err("create is true, or the new file's settings: {paper, portrait, title, date, rev, company, comments} and for a board {layers, thickness, size, at}".into()) }
    let known: &[&str] = if board { &["paper", "portrait", "title", "date", "rev", "company", "comments", "layers", "thickness", "size", "at"] } else { &["paper", "portrait", "title", "date", "rev", "company", "comments"] };
    if let Some(bad) = opts.as_object().into_iter().flatten().map(|(k, _)| k.as_str()).find(|k| !known.contains(k)) { return Err(format!("create has no `{bad}` for a {}: {}", if board { "board" } else { "schematic" }, known.join(", "))) }

    let mine = pros.iter().any(|s| *s == stem);
    if !mine { if let Some(other) = pros.first() {
        return Err(if board { format!("this folder holds the project {other}.kicad_pro, whose board is {other}.kicad_pcb: create that one, or put a new project in a folder of its own. Nothing was created") }
            else { format!("this folder holds the project {other}.kicad_pro, whose root schematic is {other}.kicad_sch, so {name} would be a sheet of it: {}. A new project goes in a folder of its own. Nothing was created", sheet_way(&format!("{dir}/{other}.kicad_sch"))) }) } }
    let (pp, tt) = (paper(opts)?, title(opts)?);
    let mut files = vec![]; let root = uuid();
    if !mine { files.push((format!("{dir}/{stem}.kicad_pro"), pro_text(&stem, (!board).then_some(root.as_str())))) }
    files.push((path.to_string(), if board { pcb_text(&self::board(opts)?, pp.as_ref(), tt.as_ref(), &uuid()) } else { sch_text(&root, pp.as_ref(), tt.as_ref()) }));
    Ok(files)
}
