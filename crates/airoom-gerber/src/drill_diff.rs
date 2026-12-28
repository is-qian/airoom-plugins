use crate::upstream::excellon::{self, Hole};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path};

type Point = (i64, i64);

#[derive(Eq, PartialEq, Ord, PartialOrd)]
struct Cut {
    function: String,
    diameter: i64,
    start: Point,
    end: Option<Point>,
}

fn nm(v: f64) -> Option<i64> {
    let scaled = v * 1e6;
    (v.abs() <= 1e6 && (scaled - scaled.round()).abs() < 0.001).then(|| scaled.round() as i64)
}

fn decimal(s: &str) -> bool {
    let Some((mm, fraction)) = s.trim_start_matches(['-', '+']).split_once('.') else {
        return false;
    };
    !mm.is_empty()
        && fraction.len() <= 6
        && mm
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
}

fn point(s: &str) -> bool {
    s.strip_prefix('X')
        .and_then(|s| s.split_once('Y'))
        .is_some_and(|(x, y)| decimal(x) && decimal(y))
}

type Entries = Vec<(Cut, usize)>;

// The copper parser tolerates unknown commands. Only compare explicit absolute KiCad cuts.
fn cuts(text: &str) -> Option<(&str, Entries)> {
    let mut function = None;
    let mut header = true;
    let mut units = false;
    let mut route = 0;
    let mut count = 0;
    let mut ended = false;
    let mut tools = std::collections::BTreeSet::new();
    let mut lines = text.lines().map(str::trim).filter(|s| !s.is_empty());
    if lines.next()? != "M48" {
        return None;
    }
    for s in lines {
        if ended {
            return None;
        }
        if let Some(comment) = s.strip_prefix(';') {
            let c = comment.trim().trim_start_matches("#@!").trim();
            if let Some(f) = c.strip_prefix("TF.FileFunction,") {
                if !header
                    || function.is_some()
                    || f.len() > 96
                    || !matches!(f.split(',').next()?, "Plated" | "NonPlated")
                {
                    return None;
                }
                function = Some(f);
            }
            continue;
        }
        if header {
            match s {
                "FMAT,2" => (),
                "METRIC" if !units => units = true,
                "%" if units => header = false,
                _ => {
                    let (id, d) = s.strip_prefix('T')?.split_once('C')?;
                    if !units
                        || !tools.insert(id.parse::<u32>().ok()?)
                        || !decimal(d)
                        || d.starts_with(['-', '+'])
                    {
                        return None;
                    }
                }
            }
            continue;
        }
        match (route, s) {
            (0, "G90" | "G05") => (),
            (0, "M30") => ended = true,
            (0, _)
                if s.strip_prefix('T')
                    .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())) => {
            }
            (0, _) if s.strip_prefix("G00").is_some_and(point) => route = 1,
            (1, "M15") => route = 2,
            (2 | 3, _) if s.strip_prefix("G01").is_some_and(point) => {
                route = 3;
                count += 1;
            }
            (3, "M16") => route = 0,
            (0, _)
                if point(s)
                    || s.split_once("G85")
                        .is_some_and(|(a, b)| point(a) && point(b)) =>
            {
                count += 1
            }
            _ => return None,
        }
    }
    let function = function?;
    if !ended || count > 100_000 {
        return None;
    }
    let parsed = excellon::parse(text);
    if !parsed.errors.is_empty() || parsed.holes.len() != count {
        return None;
    }
    let xy = |(x, y)| Some((nm(x)?, nm(y)?));
    let entries = parsed
        .holes
        .into_iter()
        .map(|(hole, line)| {
            let (start, end, d) = match hole {
                Hole::Drill { c, d } => (xy(c)?, None, d),
                Hole::Slot { a, b, d } => {
                    let (a, b) = (xy(a)?, xy(b)?);
                    if a == b {
                        return None;
                    }
                    (a.min(b), Some(a.max(b)), d)
                }
            };
            let diameter = nm(d)?;
            if diameter <= 0 {
                return None;
            }
            Some((
                Cut {
                    function: function.to_owned(),
                    diameter,
                    start,
                    end,
                },
                line,
            ))
        })
        .collect::<Option<Entries>>()?;
    Some((function, entries))
}

type Set = BTreeMap<Cut, Vec<(String, usize)>>;

fn read(dir: &Path) -> Result<(Set, Vec<String>), String> {
    let mut holes = Set::new();
    let mut functions = Vec::new();
    let mut total = 0;
    for entry in fs::read_dir(dir).map_err(|_| "drill directory")? {
        let path = entry.map_err(|_| "drill file")?.path();
        if path.extension().is_none_or(|e| e != "drl") {
            continue;
        }
        let name = path.file_name().ok_or("drill filename")?.to_string_lossy();
        let text = fs::read_to_string(&path).map_err(|_| name.to_string())?;
        let (function, entries) = cuts(&text).ok_or_else(|| name.to_string())?;
        total += entries.len();
        if total > 100_000 {
            return Err("drill comparison limit".into());
        }
        functions.push(function.to_owned());
        for (cut, line) in entries {
            holes.entry(cut).or_default().push((name.to_string(), line));
        }
    }
    functions.sort();
    if functions.is_empty() {
        return Err("no drill files".to_owned());
    }
    Ok((holes, functions))
}

fn compare(expected: &Set, actual: &Set, rows: &mut Vec<Value>, label: &str) -> usize {
    let mut count = 0;
    let mm = |v: i64| v as f64 / 1e6;
    for (cut, locations) in expected {
        let matched = actual.get(cut).map_or(0, Vec::len);
        for (file, line) in locations.iter().skip(matched) {
            count += 1;
            if rows.len() >= 200 {
                continue;
            }
            let (x, y) = cut.start;
            let end = cut
                .end
                .map_or(String::new(), |(x, y)| format!(" → ({}, {})", mm(x), mm(y)));
            rows.push(json!([
                label,
                file,
                format!("L{line}"),
                cut.function,
                format!("Ø{} mm", mm(cut.diameter)),
                format!("({}, {}){end} mm", mm(x), mm(y))
            ]));
        }
    }
    count
}

fn audit(fresh: &Path, saved: &Path, rows: &mut Vec<Value>) -> Result<Value, String> {
    let (a, fa) = read(fresh)?;
    let (b, fb) = read(saved)?;
    let missing = compare(&a, &b, rows, "drill missing");
    let extra = compare(&b, &a, rows, "drill extra");
    let omitted = missing + extra - rows.len();
    if omitted > 0 {
        rows.push(json!(["drill omitted", omitted.to_string()]));
    }
    if fa != fb {
        rows.push(json!([
            "drill file functions",
            fa.join(" / "),
            fb.join(" / ")
        ]));
    }
    let total = a.values().map(Vec::len).sum::<usize>();
    let slots = a
        .iter()
        .filter(|(k, _)| k.end.is_some())
        .map(|(_, v)| v.len())
        .sum::<usize>();
    Ok(
        json!({"status":if rows.is_empty() {"matched"}else{"different"},"expected":total,"actual":total-missing+extra,"slots":slots,"missing":missing,"extra":extra,"omitted":omitted}),
    )
}

pub(super) fn attach(report: &mut Value) {
    let mut rows = vec![];
    let summary = audit(Path::new("fresh"), Path::new("fab"), &mut rows).unwrap_or_else(|name| {
        rows.push(json!(["drill unverified", name]));
        json!({"status":"incomplete"})
    });
    if summary["status"] != "matched" && report["status"] == "matched" {
        report["status"] = json!("incomplete")
    }
    report["drills"] = summary;
    report["rows"].as_array_mut().unwrap().extend(rows);
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE:&str="M48\n; #@! TF.FileFunction,Plated,1,4,PTH\nMETRIC\nT1C0.600\n%\nG90\nG05\nT1\nX1.0Y-2.0\nX1.0Y-2.0\nX3.0Y1.0G85X4.0Y1.0\nM30";
    fn set(text: &str) -> Set {
        let mut set = Set::new();
        for (cut, line) in cuts(text).unwrap().1 {
            set.entry(cut).or_default().push(("test".into(), line))
        }
        set
    }
    #[test]
    fn equal_totals_do_not_hide_drill_changes() {
        let a = set(SAMPLE);
        for (old, new, n) in [
            ("X1.0", "X1.001", 1),
            ("0.600", "0.500", 3),
            ("Plated", "NonPlated", 3),
            ("1,4", "1,2", 3),
            ("X4.0", "X4.1", 1),
        ] {
            let b = set(&SAMPLE.replacen(old, new, 1));
            assert_eq!(compare(&a, &b, &mut vec![], "missing"), n);
            assert_eq!(compare(&b, &a, &mut vec![], "extra"), n);
        }
    }
    #[test]
    fn reversed_routed_slot_and_tool_renumbering() {
        let b = SAMPLE
            .replace("X3.0Y1.0G85X4.0Y1.0", "G00X4.0Y1.0\nM15\nG01X3.0Y1.0\nM16")
            .replace("T1", "T02");
        assert_eq!(compare(&set(SAMPLE), &set(&b), &mut vec![], "missing"), 0);
        assert_eq!(compare(&set(&b), &set(SAMPLE), &mut vec![], "extra"), 0);
    }
    #[test]
    fn incomplete_or_ambiguous_drills_are_unverified() {
        for (old, new) in [
            ("G90", "G91"),
            ("METRIC", "INCH"),
            ("X1.0", "X1.0Z1"),
            ("M30", ""),
            ("G05", "M30"),
            ("T1C", "T2C"),
            ("TF.FileFunction", "other"),
        ] {
            assert!(cuts(&SAMPLE.replace(old, new)).is_none());
        }
    }
}
