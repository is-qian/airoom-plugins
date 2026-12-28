use super::*;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    #[serde(default)]
    fixed: BTreeSet<String>,
}

#[derive(Clone)]
struct Pad<'a> {
    r: &'a str,
    id: String,
    layer: &'a str,
    net: &'a str,
    at: Point,
}

pub(in crate::hardware) fn plan(d: &Design, options: Value) -> Result<Value> {
    let text = &d.files[d.board.as_ref().ok_or_else(|| invalid("PCB required"))?];
    suggest(&Node::parse(text)?, serde_json::from_value(options)?)
}

fn suggest(pcb: &Node, options: Options) -> Result<Value> {
    let names: BTreeMap<_, _> = pcb
        .all("net")
        .filter(|n| !n.val(2).is_empty())
        .map(|n| (n.val(1), n.val(2)))
        .collect();
    let mut refs = BTreeSet::new();
    let mut fixed = options.fixed;
    let mut sources = BTreeMap::<String, Vec<(&str, Pad)>>::new();
    let mut candidates = vec![];
    let mut power = BTreeSet::new();
    let mut pad_count = 0;
    for fp in pcb.all("footprint") {
        let r = fp.prop("Reference");
        if r.is_empty() || r.ends_with('?') || !refs.insert(r) {
            return Err(invalid("Placement requires unique annotated footprints"));
        }
        let flags = production::FootprintFlags::read(fp);
        if flags.dnp
            || flags.board_only
            || fp.field("locked") == "yes"
            || fp.values.contains(&"locked")
        {
            fixed.insert(r.to_string());
        }
        if flags.dnp || flags.board_only {
            continue;
        }
        let mut pads = vec![];
        let mut seen = BTreeSet::new();
        for p in fp
            .all("pad")
            .filter(|p| !p.val(1).is_empty() && !p.field("net").is_empty())
        {
            pad_count += 1;
            if pad_count > 20000 {
                return Err(invalid("Placement pad budget exceeded"));
            }
            if !seen.insert(p.val(1)) {
                continue;
            }
            let n = names.get(p.field("net")).copied().unwrap_or(p.field("net"));
            if n.starts_with("unconnected-") || n.starts_with("Net-(unconnected") {
                continue;
            }
            let pad = Pad {
                r,
                id: format!("{r}.{}", p.val(1)),
                layer: fp.field("layer"),
                net: n,
                at: pad_copper(fp, p)?.a,
            };
            let ground = matches!(
                n.rsplit('/').next(),
                Some("GND" | "VSS" | "AGND" | "DGND" | "0")
            );
            if r.starts_with('U') && !ground {
                let f = p.field("pinfunction").split('_').next().unwrap_or("");
                let kind = if matches!(p.field("pintype"), "power_out")
                    || matches!(f, "VIN" | "VOUT" | "VREG" | "SW")
                {
                    power.insert(r);
                    "power"
                } else if matches!(p.field("pintype"), "power_in")
                    || matches!(f, "VDD" | "VDDA" | "VCC" | "VBAT")
                {
                    "decap"
                } else if f.contains("OSC")
                    || matches!(
                        n.rsplit('/').next(),
                        Some(
                            "HSE"
                                | "LSE"
                                | "HSE_IN"
                                | "HSE_OUT"
                                | "LSE_IN"
                                | "LSE_OUT"
                                | "OSC_IN"
                                | "OSC_OUT"
                        )
                    )
                {
                    "clock"
                } else {
                    continue;
                };
                sources
                    .entry(n.to_owned())
                    .or_default()
                    .push((kind, pad.clone()));
            }
            pads.push((ground, pad));
        }
        if fixed.contains(r) {
            continue;
        }
        let cap = r.starts_with('C') && pads.len() == 2 && pads.iter().filter(|p| p.0).count() == 1;
        if cap || r.starts_with(['Y', 'X', 'L']) {
            candidates.extend(
                pads.into_iter()
                    .filter_map(|(ground, p)| (!ground).then_some(p)),
            );
        }
    }
    if fixed.iter().any(|r| !refs.contains(r.as_str())) {
        return Err(invalid("Unknown fixed reference"));
    }
    let mut pairs = vec![];
    for pad in &candidates {
        for (kind, anchor) in sources.get(pad.net).into_iter().flatten() {
            if !match *kind {
                "clock" => pad.r.starts_with(['X', 'Y']),
                "power" => pad.r.starts_with(['C', 'L']),
                _ => pad.r.starts_with('C'),
            } {
                continue;
            }
            if pairs.len() >= 40000 {
                return Err(invalid("Too many priority pad candidates"));
            }
            let mm = (pad.at[0] - anchor.at[0]).hypot(pad.at[1] - anchor.at[1]);
            pairs.push((pad.layer != anchor.layer, mm, pad, anchor, *kind));
        }
    }
    pairs.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then(a.2.id.cmp(&b.2.id))
            .then(a.3.id.cmp(&b.3.id))
    });
    let mut moving = BTreeSet::new();
    let mut used = BTreeSet::new();
    let mut decaps = BTreeMap::new();
    let mut near = vec![];
    let mut rows = vec![];
    for (opposite, mm, p, a, kind) in pairs {
        if moving.contains(p.r) || used.contains(&a.id) {
            continue;
        }
        moving.insert(p.r);
        used.insert(&a.id);
        if kind == "decap" {
            decaps.insert(&p.id, &a.id);
        } else {
            near.push(json!([
                p.id,
                a.id,
                if kind == "clock" { 3 } else { 2 },
                if kind == "clock" { 5 } else { 4 }
            ]));
        }
        rows.push(
            json!({"kind":kind,"pad":p.id,"anchor":a.id,"net":p.net,"mm":mm,"opposite":opposite}),
        );
        if rows.len() > 96 {
            return Err(invalid(
                "Limit placement to 96 priority links by fixing more parts",
            ));
        }
    }
    let frozen = refs.difference(&moving).collect::<Vec<_>>();
    let routed = pcb
        .children
        .iter()
        .any(|n| matches!(n.tag(), "segment" | "via" | "arc" | "zone"));
    let plan=(!routed && !rows.is_empty()).then(||json!({"constraints":{"fixed":frozen},"board":[{"place_board":{"fixed":frozen,"power":power,"near":near,"decaps":decaps},"dry_run":true}]}));
    Ok(json!({"status":"inspection","placementGuide":{"routed":routed,"links":rows,"plan":plan}}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_pairs_and_locked_anchor_guidance() {
        let mut board=String::from("(kicad_pcb (net 1 VDD)(net 2 GND)(footprint U (property Reference U1)(at 0 0)(layer F.Cu)(pad 1 smd rect(at 0 0)(size 1 1)(net 1)(pinfunction VDD_1))(pad 2 smd rect(at 5 0)(size 1 1)(net 1)(pinfunction VDD_2)))");
        for (r, x, extra) in [
            ("C1", 1, ""),
            ("C2", 2, ""),
            ("C3", 5, "(locked yes)"),
            ("C4", 4, "(attr dnp)"),
        ] {
            board.push_str(&format!("(footprint C(property Reference {r})(at {x} 0)(layer F.Cu){extra}(pad 1 smd rect(at 0 0)(size 1 1)(net 1))(pad 2 smd rect(at 1 0)(size 1 1)(net 2)))"));
        }
        let run = |end: &str| {
            suggest(
                &Node::parse(&format!("{board}{end})")).unwrap(),
                Options {
                    fixed: BTreeSet::new(),
                },
            )
            .unwrap()["placementGuide"]
                .clone()
        };
        let g = run("");
        assert_eq!(
            g["plan"]["board"][0]["place_board"]["decaps"],
            json!({"C1.1":"U1.1","C2.1":"U1.2"})
        );
        assert_eq!(g["plan"]["constraints"]["fixed"], json!(["C3", "C4", "U1"]));
        assert!(run("(via)")["plan"].is_null());
    }
}
