#[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
compile_error!("airoom extensions require Apple Silicon on macOS.");

pub mod error;
pub mod models;
use crate::{error::Result, models::RuntimeEvent};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use tokio::sync::broadcast;

fn send(message: Value) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{message}")?;
    out.flush()
}

pub fn panel_event(name: &str, data: Value) -> io::Result<()> {
    let msg = json!({"jsonrpc":"2.0","method":"panel_event","params":{"name":name,"data":data}});
    if name.len() > 48
        || !name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        || matches!(
            name,
            "project" | "changes" | "extensions" | "constructor" | "prototype"
        )
        || msg.to_string().len() >= 65536
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid panel event",
        ));
    }
    send(msg)
}

pub fn workspace_event(workspace: &str, name: &str, data: Value) -> io::Result<()> {
    let msg = json!({"jsonrpc":"2.0","method":"workspace_event","params":{
        "workspace":workspace,"name":name,"data":data
    }});
    if workspace.is_empty()
        || name.len() > 48
        || !name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        || matches!(
            name,
            "activity"
                | "reconnect"
                | "project"
                | "changes"
                | "extensions"
                | "constructor"
                | "prototype"
        )
        || msg.to_string().len() >= 8 * 1024 * 1024
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid workspace event",
        ));
    }
    send(msg)
}

fn send_event(event: RuntimeEvent, scoped: bool) -> io::Result<()> {
    if !scoped {
        return send(json!({"jsonrpc":"2.0","method":"event","params":event}));
    }
    match &event {
        RuntimeEvent::TerminalOutput { workspace_id, data } => {
            workspace_event(workspace_id, "output", json!(data))
        }
        RuntimeEvent::TerminalStatusChanged { status } => {
            workspace_event(&status.workspace_id, "status", json!(status))
        }
        RuntimeEvent::SerialLog { workspace_id, .. } => {
            workspace_event(workspace_id, "log", json!(event))
        }
        RuntimeEvent::SerialStatusChanged { status } => {
            workspace_event(&status.workspace_id, "status", json!(status))
        }
    }
}

pub fn events() -> broadcast::Sender<RuntimeEvent> {
    let scoped = std::env::var("AIROOM_WORKSPACE_EVENTS").as_deref() == Ok("1");
    let (tx, mut rx) = broadcast::channel(1024);
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    if send_event(event, scoped).is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });
    tx
}

pub async fn serve<F, R>(plugin: &str, dispatch: F) -> io::Result<()>
where
    F: Fn(String, Value) -> R,
    R: std::future::Future<Output = Result<Value>>,
{
    for line in io::stdin().lock().lines() {
        let msg: Value = serde_json::from_str(&line?)?;
        let method = msg["method"].as_str().unwrap_or_default();
        let result = if method == "hello" {
            Ok(json!({"api":1,"id":plugin}))
        } else {
            dispatch(method.into(), msg["params"].clone()).await
        };
        let mut reply = json!({"jsonrpc":"2.0","id":msg["id"]});
        match result {
            Ok(value) => reply["result"] = value,
            Err(err) => reply["error"] = json!({"code":-32000,"message":err.to_string()}),
        }
        send(reply)?;
    }
    Ok(())
}
