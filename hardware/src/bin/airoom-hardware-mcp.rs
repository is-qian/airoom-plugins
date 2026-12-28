use airoom_plugin_hardware::hardware;
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Read, Write},
    path::PathBuf,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next().ok_or(io::ErrorKind::InvalidInput)?;
    #[cfg(unix)]
    if first == "--bmad" {
        return relay(PathBuf::from(
            args.next().ok_or(io::ErrorKind::InvalidInput)?,
        ));
    }
    let root = PathBuf::from(first).canonicalize()?;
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

// Only the host knows which task, member and revision are still authorized.
#[cfg(unix)]
fn relay(socket: PathBuf) -> io::Result<()> {
    let mut host = io::BufReader::new(std::os::unix::net::UnixStream::connect(socket)?);
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    loop {
        let mut line = String::new();
        if input.by_ref().take(131073).read_line(&mut line)? == 0 || !line.ends_with('\n') {
            return Ok(());
        }
        if !serde_json::from_str::<Value>(&line)
            .is_ok_and(|r| r.get("id").is_some() && r["method"].is_string())
        {
            continue;
        }
        host.get_mut().write_all(line.as_bytes())?;
        line.clear();
        host.by_ref().take(1048577).read_line(&mut line)?;
        if !line.ends_with('\n') {
            return Ok(());
        }
        output.write_all(line.as_bytes())?;
        output.flush()?;
    }
}
