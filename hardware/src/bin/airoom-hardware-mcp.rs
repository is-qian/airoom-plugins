use airoom_plugin_hardware::hardware;
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Read, Write},
    path::PathBuf,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let root = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or(io::ErrorKind::InvalidInput)?,
    )
    .canonicalize()?;
    let dir = std::env::current_exe()?.parent().unwrap().to_owned();
    let generation = std::fs::read(dir.join("generation"))?;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let mut line = String::new();
        if input.by_ref().take(131073).read_line(&mut line)? == 0 {
            break;
        }
        if line.len() > 131072 {
            break;
        }
        if dir.join("disabled").exists() || std::fs::read(dir.join("generation"))? != generation {
            break;
        }
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = request.get("id") else {
            continue;
        };
        let args = &request["params"];
        let mut response = json!({"jsonrpc":"2.0","id":id});
        let result = match request["method"].as_str() {
            Some("initialize") => Some(
                json!({"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"airoom-hardware","version":env!("CARGO_PKG_VERSION")}}),
            ),
            Some("ping") => Some(json!({})),
            Some("tools/list") => Some(json!({"tools":[hardware::spec()]})),
            Some("tools/call") if args["name"] == "hardware_query" => {
                let reply = hardware::agent_query(&root, &args["arguments"]).await;
                Some(
                    json!({"isError":reply.is_err(),"content":[{"type":"text","text":reply.unwrap_or_else(|e|e.to_string())}]}),
                )
            }
            _ => None,
        };
        if let Some(result) = result {
            response["result"] = result
        } else {
            response["error"] = json!({"code":-32601,"message":"Unsupported method or tool"})
        }
        writeln!(output, "{response}")?;
        output.flush()?;
    }
    Ok(())
}
