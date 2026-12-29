use super::*;

pub(super) fn compare(
    mpn: &str,
    footprint: &str,
    pins: &BTreeMap<&str, &str>,
    pads: &BTreeSet<&str>,
    wrong_fp: bool,
) -> Result<Value> {
    let source = documents::find(mpn, "pinout");
    let data = source.and_then(|s| s.cached());
    let xml = data
        .as_deref()
        .map(std::str::from_utf8)
        .transpose()
        .map_err(|_| invalid("Invalid pin data"))?;
    let mut result = check(xml, footprint, pins, pads, wrong_fp)?;
    result["source"] = source.map(|s| s.describe()).unwrap_or(Value::Null);
    result["mpn"] = json!(mpn);
    Ok(result)
}

fn check(
    xml: Option<&str>,
    footprint: &str,
    pins: &BTreeMap<&str, &str>,
    pads: &BTreeSet<&str>,
    wrong_fp: bool,
) -> Result<Value> {
    let doc = xml
        .map(roxmltree::Document::parse)
        .transpose()
        .map_err(|_| invalid("Invalid ST pin data"))?;
    let mut official = BTreeMap::new();
    if let Some(doc) = &doc {
        let root = doc.root_element();
        if root.attribute("RefName") != Some("STM32G431R(6-8-B)Tx")
            || root.attribute("Package") != Some("LQFP64")
        {
            return Err(invalid("Unexpected MCU variant or package"));
        }
        for pin in root.children().filter(|n| n.has_tag_name("Pin")) {
            let number = pin.attribute("Position").ok_or_else(sexpr::bad)?;
            let name = pin.attribute("Name").ok_or_else(sexpr::bad)?;
            let functions = pin
                .children()
                .filter(|n| n.has_tag_name("Signal"))
                .filter_map(|n| n.attribute("Name"))
                .collect::<Vec<_>>();
            if official
                .insert(number, (name, functions.join(", ")))
                .is_some()
            {
                return Err(invalid("Duplicate pin position"));
            }
        }
        if official.len() != 64 {
            return Err(invalid("Incomplete ST pin table"));
        }
    }
    let mut numbers = pins
        .keys()
        .chain(pads.iter())
        .chain(official.keys())
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    numbers.sort_by_key(|n| n.parse::<u32>().unwrap_or(u32::MAX));
    let mut matched = 0;
    let mut rows = vec![];
    for n in numbers {
        let symbol = pins.get(n).copied().unwrap_or("");
        let (vendor, signals) = official
            .get(n)
            .map(|(name, s)| (*name, s.as_str()))
            .unwrap_or_default();
        let status =
            if wrong_fp || (doc.is_some() && footprint != "Package_QFP:LQFP-64_10x10mm_P0.5mm") {
                "package_conflict"
            } else if !pads.contains(n) {
                "missing_pad"
            } else if !pins.contains_key(n) {
                "missing_pin"
            } else if doc.is_none() {
                "no_vendor_data"
            } else if vendor.is_empty()
                || (vendor != symbol
                    && !vendor
                        .strip_prefix(symbol)
                        .is_some_and(|suffix| suffix.starts_with('-') && symbol.starts_with('P')))
            {
                "pin_conflict"
            } else {
                matched += 1;
                "matched"
            };
        rows.push(json!([
            n,
            symbol,
            if pads.contains(n) { n } else { "" },
            vendor,
            status,
            signals
        ]));
    }
    Ok(
        json!({"columns":["Pin","Symbol","Pad","ST","Result","Functions"],"rows":rows,"vendorMatched":matched,
        "scope":"Pin positions and names only. Peripheral assignments and electrical limits are not checked."}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_require_vendor_symbol_and_pad_in_the_same_package() {
        let mut xml = String::from(r#"<Mcu RefName="STM32G431R(6-8-B)Tx" Package="LQFP64">"#);
        for i in 1..=64 {
            xml.push_str(&format!(r#"<Pin Position="{i}" Name="PA0-TEST"/>"#));
        }
        xml.push_str("</Mcu>");
        let fp = "Package_QFP:LQFP-64_10x10mm_P0.5mm";
        let pins = BTreeMap::from([("1", "PA0"), ("2", "PB0"), ("3", "PA0")]);
        let pads = BTreeSet::from(["1", "2", "4"]);
        let report = check(Some(&xml), fp, &pins, &pads, false).unwrap();
        assert_eq!(report["vendorMatched"], 1);
        for (i, name) in ["matched", "pin_conflict", "missing_pad", "missing_pin"]
            .into_iter()
            .enumerate()
        {
            assert_eq!(report["rows"][i][4], name);
        }
        assert_eq!(
            check(None, fp, &pins, &pads, false).unwrap()["vendorMatched"],
            0
        );
        assert_eq!(
            check(Some(&xml), "QFN", &pins, &pads, false).unwrap()["vendorMatched"],
            0
        );
        assert!(check(Some(&xml.replace("LQFP64", "BGA")), fp, &pins, &pads, false).is_err());
    }
}
