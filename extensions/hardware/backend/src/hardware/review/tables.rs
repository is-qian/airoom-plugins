use super::*;

struct Row(&'static str, &'static str, bool);

fn volts(field: &str) -> Option<f64> {
    let digits = field.strip_suffix("(1)").unwrap_or(field);
    let v: f64 = digits.parse().ok()?;
    (v.is_finite() && v >= 0.).then_some(v)
}

fn parse(
    lines: &[String],
    Row(symbol, prefix, typical): &Row,
    sheet: &limits::Datasheet,
) -> Option<Value> {
    let mut matches = lines.iter().filter_map(|line| line.strip_prefix(prefix));
    let raw = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let mut cells = raw.split_whitespace();
    let min = volts(cells.next()?)?;
    let typ = if *typical {
        Some(volts(cells.next()?)?)
    } else {
        None
    };
    let max = volts(cells.next()?)?;
    if cells.next() != Some("V")
        || cells.next().is_some()
        || min > max
        || typ.is_some_and(|n| !(min..=max).contains(&n))
    {
        return None;
    }
    let expected = sheet.inputs.iter().find(|s| s.name == *symbol)?;
    Some(
        json!({"symbol":symbol, "minV":min,"typV":typ,"maxV":max,"line":format!("{prefix}{raw}"),
        "matches":min == expected.min_v && max == expected.max_v}),
    )
}

pub(in crate::hardware) fn read_limits(mpn: &str, digest: Option<&str>, text: &str) -> Value {
    let Some(sheet) = limits::lookup(mpn) else {
        return Value::Null;
    };
    if digest.is_none() || sheet.sha256 != digest {
        return Value::Null;
    }
    let (heading, fields): (&str, &[Row]) = match mpn {
        "STM32G431RBT6" => (
            "Table 17. General operating conditions",
            &[
                Row("VDD", "VDD Standard operating voltage - ", false),
                Row("VBAT", "VBAT Backup operating voltage - ", false),
            ],
        ),
        "AP2112K-3.3TRG1" => (
            "Recommended Operating Conditions",
            &[Row("VIN", "VIN Supply Voltage ", false)],
        ),
        "SN65HVD230DR" | "SN65HVD231DR" | "SN65HVD232DR" => (
            "8.3 Recommended Operating Conditions",
            &[Row("VCC", "Supply voltage, VCC ", false)],
        ),
        "ASE-8.000MHZ-L-C-T" => (
            "Key Electrical Specifications",
            &[Row("VDD", "Supply Voltage (Vdd) ", true)],
        ),
        _ => return Value::Null,
    };
    let page = text
        .split('\x0c')
        .nth(sheet.page as usize - 1)
        .unwrap_or_default();
    let lines: Vec<_> = page
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let mut headings = lines
        .iter()
        .enumerate()
        .filter(|(_, s)| s.as_str() == heading);
    let rows = match (headings.next(), headings.next()) {
        (Some((i, _)), None) => fields
            .iter()
            .filter_map(|f| parse(&lines[i + 1..], f, sheet))
            .collect::<Vec<_>>(),
        _ => vec![],
    };
    let status = if rows.iter().any(|r| r["matches"] == false) {
        "different"
    } else if rows.len() != fields.len() {
        "incomplete"
    } else {
        "matched"
    };
    json!({"source":sheet.source,"page":sheet.page,"heading":heading,"status":status,"expected":fields.len(),"rows":rows})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn table(mpn: &str, page: &str) -> Value {
        let sheet = limits::lookup(mpn).unwrap();
        read_limits(
            mpn,
            sheet.sha256,
            &format!("{}{page}", "\x0c".repeat(sheet.page as usize - 1)),
        )
    }
    #[test]
    fn recommended_only_from_pinned_page() {
        let mpn = "AP2112K-3.3TRG1";
        let page="Absolute Maximum Ratings\nVIN Supply Voltage 0 6.5 V\nRecommended Operating Conditions\nVIN Supply Voltage   2.5 6.0 V";
        let r = table(mpn, page);
        assert_eq!(r["status"], "matched");
        assert_eq!(r["rows"][0]["maxV"], 6.);
        assert_eq!(
            table(mpn, &page.replace("6.0", "5.9"))["status"],
            "different"
        );
        for bad in [
            page.replace("6.0 V", "6.0 mV"),
            page.replace("Recommended", "Other"),
            format!("{page}\nVIN Supply Voltage 2.5 6 V"),
            format!("\x0c{page}"),
        ] {
            assert_eq!(table(mpn, &bad)["status"], "incomplete");
        }
        assert!(read_limits(mpn, Some("new revision"), page).is_null());
        assert!(read_limits("MAX3485ESA+", None, page).is_null());
    }
    #[test]
    fn separate_typical_and_footnotes() {
        let ase = "Key Electrical Specifications\nSupply Voltage (Vdd) +3.135 3.3 +3.465 V";
        let a = table("ASE-8.000MHZ-L-C-T", ase);
        assert_eq!(a["rows"][0]["typV"], 3.3);
        assert_eq!(a["status"], "matched");
        let m=table("STM32G431RBT6","Table 17. General operating conditions\nVDD Standard operating voltage - 1.71(1) 3.6 V");
        assert_eq!(m["status"], "incomplete");
        assert_eq!(m["rows"][0]["minV"], 1.71);
        for id in ["SN65HVD230DR", "SN65HVD231DR", "SN65HVD232DR"] {
            assert_eq!(
                table(
                    id,
                    "8.3 Recommended Operating Conditions\nSupply voltage, VCC 3 3.6 V"
                )["status"],
                "matched"
            );
        }
        assert!(limits::lookup("SN65HVD231").is_none());
    }
}
