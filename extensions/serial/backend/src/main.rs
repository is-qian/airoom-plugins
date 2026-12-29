use airoom_plugin_sdk::error::AiRoomError;
use airoom_plugin_sdk::{events, serve};
use airoom_plugin_serial::SerialManager;
use serde_json::{from_value, json};

#[tokio::main(worker_threads = 2)]
async fn main() -> std::io::Result<()> {
    let manager = SerialManager::new(events());
    let m = &manager;
    serve("serial", |method, p| async move {
        let ws = p["workspace"].as_str().unwrap_or_default();
        let port = p["port"].as_str().unwrap_or_default();
        match method.as_str() {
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
