use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn session(display: bool) -> Vec<Value> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_airoom-plugin-desktop-pet"));
    if !display {
        command.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for (id, action) in [
        "hello", "status", "show", "show", "status", "hide", "status", "show",
    ]
    .iter()
    .enumerate()
    {
        let request = json!({"jsonrpc":"2.0","id":id,"method": if id==0 {"hello"}else{"query"},"params":{"action":action}});
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let rows: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 8);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["id"], i);
    }
    assert_eq!(rows[0]["result"], json!({"id":"desktop-pet","api":1}));
    assert_eq!(rows[1]["result"]["visible"], false);
    rows
}

#[test]
fn headless_handshake_and_failed_show_recover() {
    let rows = session(false);
    assert!(rows[2]["error"]["message"].is_string());
    assert_eq!(rows[4]["result"]["visible"], false);
}

#[test]
#[ignore = "requires an isolated graphical display"]
fn show_hide_and_eof() {
    let rows = session(true);
    for (i, visible) in [true, true, true, false, false, true].iter().enumerate() {
        assert_eq!(rows[i + 2]["result"]["visible"], *visible);
    }
}
