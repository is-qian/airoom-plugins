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

pub fn events() -> broadcast::Sender<RuntimeEvent> {
    let (tx, mut rx) = broadcast::channel(1024);
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    if send(json!({"jsonrpc":"2.0","method":"event","params":event})).is_err() {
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
