use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn session(display: bool, dir: &std::path::Path, actions: &[&str]) -> Vec<Value> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_airoom-plugin-desktop-pet"));
    command.env("XDG_CONFIG_HOME", dir);
    if !display {
        command.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for (id, action) in actions.iter().enumerate() {
        let request = json!({"jsonrpc":"2.0","id":id,"method": if id==0 {"hello"}else{"query"},"params":{"action":action,"mood":"idle","coat": if *action == "pick" { 2 } else { 0 }}});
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
    assert_eq!(rows.len(), actions.len());
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["id"], i);
    }
    assert_eq!(rows[0]["result"], json!({"id":"desktop-pet","api":1}));
    assert_eq!(rows[1]["result"]["visible"], false);
    rows
}

#[test]
fn headless_handshake_and_failed_show_recover() {
    let dir = std::env::temp_dir().join(format!("pet-headless-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let rows = session(
        false,
        &dir,
        &["hello", "status", "show", "show", "status", "hide"],
    );
    std::fs::remove_dir_all(dir).unwrap();
    assert!(rows[2]["error"]["message"].is_string());
    assert_eq!(rows[4]["result"]["visible"], false);
}

#[test]
#[ignore = "requires an isolated graphical display"]
fn show_hide_and_eof() {
    let dir = std::env::temp_dir().join(format!("pet-display-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let rows = session(
        true,
        &dir,
        &[
            "hello", "status", "show", "show", "status", "hide", "status", "show", "pick",
        ],
    );
    let unavailable = session(false, &dir, &["hello", "status", "restore"]);
    assert!(unavailable[2]["error"]["message"].is_string());
    let restored = session(
        true,
        &dir,
        &[
            "hello", "status", "restore", "sync", "hide", "restore", "sync",
        ],
    );
    let hidden = session(true, &dir, &["hello", "status", "restore"]);
    std::fs::remove_dir_all(dir).unwrap();
    for row in &restored[2..4] {
        assert_eq!(row["result"]["visible"], true);
        assert_eq!(row["result"]["coat"], 2);
    }
    for row in &restored[5..] {
        assert_eq!(row["result"]["visible"], false);
    }
    assert_eq!(hidden[2]["result"]["visible"], false);
    for (i, visible) in [true, true, true, false, false, true].iter().enumerate() {
        assert_eq!(rows[i + 2]["result"]["visible"], *visible);
    }
}
