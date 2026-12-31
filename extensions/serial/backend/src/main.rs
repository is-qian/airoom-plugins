use airoom_plugin_sdk::error::AiRoomError;
use airoom_plugin_sdk::{events, serve};
use airoom_plugin_serial::SerialManager;
use serde_json::{from_value, json, Value};

#[tokio::main(worker_threads = 2)]
async fn main() -> std::io::Result<()> {
    let manager = SerialManager::new(events());
    let m = &manager;
    serve("serial", |method, p| async move {
        let ws = p["workspace"].as_str().unwrap_or_default();
        let port = p["port"].as_str().unwrap_or_default();
        match method.as_str() {
            "agent-tool" => Ok(json!(agent_tool(m, ws, &p).await?)),
            "list" => Ok(json!(m.list_ports()?)),
            "status" => Ok(json!(m.status_for_workspace(ws))),
            "open" => Ok(json!(
                m.open_port(
                    ws,
                    port,
                    from_value(p["baud"].clone())?,
                    from_value(p["owner"].clone())?
                )
                .await?
            )),
            "monitor" => Ok(json!(
                m.start_monitor(ws, port, from_value(p["baud"].clone())?)
                    .await?
            )),
            "stop" => Ok(json!(
                m.stop_monitor(ws, p["session"].as_str().unwrap_or_default())
                    .await?
            )),
            "close" => Ok(json!(m.close_port(ws).await)),
            "cancel" => Ok(json!(m.cancel_workspace(ws))),
            "write" => Ok(json!(
                m.write_serial(
                    ws,
                    p["data"].as_str().unwrap_or_default(),
                    from_value(p["hex"].clone())?,
                    from_value(p["newline"].clone())?
                )
                .await?
            )),
            "logs" => Ok(json!(
                m.read_recent_logs(ws, from_value(p["limit"].clone())?)?
            )),
            "lines" => Ok(json!(
                m.set_dtr_rts(
                    ws,
                    from_value(p["dtr"].clone())?,
                    from_value(p["rts"].clone())?
                )
                .await?
            )),
            _ => Err(AiRoomError::InvalidInput(method)),
        }
    })
    .await
}

async fn agent_tool(
    manager: &SerialManager,
    workspace_id: &str,
    p: &Value,
) -> airoom_plugin_sdk::error::Result<String> {
    let args = &p["arguments"];
    match p["name"].as_str().unwrap_or_default() {
        "serial_list_ports" => {
            let ports = manager.list_ports()?;
            Ok(serde_json::to_string_pretty(&ports)?)
        }
        "serial_open" => {
            let port_name = args
                .get("port_name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AiRoomError::InvalidInput("Missing 'port_name'".into()))?;
            let baud_rate = args
                .get("baud_rate")
                .and_then(|v| v.as_u64())
                .unwrap_or(115200) as u32;
            let status = manager
                .open_port(
                    workspace_id,
                    port_name,
                    baud_rate,
                    Some(from_value(p["owner"].clone())?),
                )
                .await?;
            Ok(serde_json::to_string_pretty(&status)?)
        }
        "serial_read_logs" => {
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(40) as usize;
            let logs = manager.read_recent_logs(workspace_id, limit).map_err(|err| {
                match err {
                    AiRoomError::Serial(detail) => AiRoomError::Serial(format!(
                        "{detail}. Reading logs does not request approval. Opening a connection requires serial_open. Verify the target, baud rate and permissions first."
                    )),
                    other => other,
                }
            })?;
            Ok(serde_json::to_string_pretty(&logs)?)
        }
        "serial_write" => {
            let data = args
                .get("data")
                .and_then(|v| v.as_str())
                .ok_or_else(|| AiRoomError::InvalidInput("Missing 'data'".into()))?;
            let hex_mode = args
                .get("hex_mode")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let append_newline = args
                .get("append_newline")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let n = manager
                .write_serial(workspace_id, data, hex_mode, append_newline)
                .await?;
            Ok(format!("Sent {n} bytes to serial port"))
        }
        "serial_set_control_lines" => {
            let dtr = args.get("dtr").and_then(|v| v.as_bool());
            let rts = args.get("rts").and_then(|v| v.as_bool());
            manager.set_dtr_rts(workspace_id, dtr, rts).await?;
            Ok("Updated serial control lines".to_string())
        }
        _ => Err(AiRoomError::InvalidInput("Unknown serial tool".into())),
    }
}
