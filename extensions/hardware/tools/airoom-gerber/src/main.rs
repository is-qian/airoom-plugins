// Backplane 69730fe, native/host/src/kicad/gerber. See upstream/LICENSE.
#[allow(dead_code)]
#[rustfmt::skip]
mod upstream {
    pub mod excellon;
    pub mod rs274x;
    pub mod iso_verify;
}
mod drill_diff;
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs};
use upstream::iso_verify as iso;

fn netlist(xml: &str) -> Option<iso::Netlist> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    let node = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("nets"))?;
    let mut nets = iso::Netlist::default();
    let mut names = BTreeSet::new();
    for net in node.children().filter(|n| n.has_tag_name("net")) {
        let name = net.attribute("name")?;
        if name.is_empty() || !names.insert(name) {
            return None;
        }
        let prev = nets.pin_net.len();
        for pin in net.children().filter(|n| n.has_tag_name("node")) {
            let r = pin.attribute("ref")?;
            let p = pin.attribute("pin")?;
            if r.is_empty()
                || p.is_empty()
                || nets.pin_net.contains_key(&(r.to_owned(), p.to_owned()))
            {
                return None;
            }
            nets.add(name, r, p);
        }
        if nets.pin_net.len() == prev {
            return None;
        }
    }
    (!nets.pin_net.is_empty()).then_some(nets)
}

fn check() -> Result<Value, &'static str> {
    let xml = fs::read_to_string("nets.xml").map_err(|_| "Missing netlist")?;
    let nets = netlist(&xml).ok_or("Empty or ambiguous netlist")?;
    let board = iso::board_from_dir(std::path::Path::new("fab"));
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or("Missing layer count")?;
    if n < 2
        || board.layers.len() != n
        || board
            .layers
            .iter()
            .enumerate()
            .any(|(i, l)| l.index as usize != i + 1)
    {
        return Err("Missing or duplicate copper layers");
    }
    if !iso::has_x2_pads(&board) {
        return Err("Missing X2 pad attributes");
    }
    let plated = board.holes.iter().filter(|h| h.plated).count();
    let npth = board.holes.len() - plated;
    let x = iso::extract(&board);
    if x.atoms.len() > 12000 {
        return Err("Too many conductors for full audit");
    }
    let report = iso::verify_with(&board, &x, &nets, Some(true));
    let mut rows = vec![];
    for s in &report.shorts {
        rows.push(json!(["short", s.net_a, s.net_b, s.a, s.b]))
    }
    for o in &report.opens {
        rows.push(json!(["open", o.net, o.a, o.b]))
    }
    for (label, values) in [
        ("missing", &report.missing),
        ("unlisted", &report.unlisted),
        ("unresolved", &report.undecided),
        ("tie", &report.ties),
        ("parser", &report.notes),
    ] {
        for value in values {
            rows.push(json!([label, value]))
        }
    }
    let status = match report.verdict {
        iso::Verdict::Failed => "failed",
        iso::Verdict::Certified
            if rows.is_empty()
                && report.audited == Some(true)
                && report.pads == nets.pin_net.len() =>
        {
            "matched"
        }
        _ => "incomplete",
    };
    Ok(
        json!({"status":status,"rows":rows,"pads":report.pads,"nets":nets.nets.len(),"layers":n,"plated":plated,"npth":npth,
        "shorts":report.shorts.len(),"opens":report.opens.len(),"audited":report.audited}),
    )
}

fn main() {
    #[cfg(unix)]
    for (resource, limit) in [
        #[cfg(target_os = "macos")]
        (libc::RLIMIT_CPU, 90),
        #[cfg(target_os = "linux")]
        (libc::RLIMIT_AS, 1024 * 1024 * 1024),
        (libc::RLIMIT_CORE, 0),
    ] {
        let limits = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        if unsafe { libc::setrlimit(resource, &limits) } != 0 {
            std::process::exit(2)
        }
    }
    let mut report =
        check().unwrap_or_else(|msg| json!({"status":"incomplete","rows":[["input",msg]]}));
    if std::path::Path::new("fresh").is_dir() {
        drill_diff::attach(&mut report);
    }
    fs::write("copper.json", report.to_string()).unwrap();
}

#[test]
fn reject_ambiguous_nets() {
    assert!(netlist("<export><nets/></export>").is_none());
    let a = r#"<node ref="J1" pin="3"/>"#;
    assert!(netlist(&format!(
        r#"<export><nets><net name="R">{a}{a}</net></nets></export>"#
    ))
    .is_none());
    assert!(netlist(&format!(
        r#"<export><nets><net name="R">{a}</net></nets></export>"#
    ))
    .is_some());
}
