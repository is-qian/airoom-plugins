use super::*;
use sexpr::Node;
use std::collections::{BTreeMap, BTreeSet};
pub(super) mod lcsc;
pub(super) mod project_lib;

fn known(value: &str) -> &str {
    match value.trim() {
        "~" | "-" | "?" | "" => "",
        v if matches!(
            v.to_ascii_lowercase().as_str(),
            "n/a" | "tbd" | "unknown" | "none"
        ) || v.contains("${") =>
        {
            ""
        }
        v => v,
    }
}
