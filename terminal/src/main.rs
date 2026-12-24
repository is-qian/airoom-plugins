use airoom_plugin_sdk::error::AiRoomError;
use airoom_plugin_sdk::{events, serve};
use airoom_plugin_terminal::TerminalManager;
use serde_json::{from_value, json};
use std::path::Path;

#[tokio::main(worker_threads = 2)]
async fn main() -> std::io::Result<()> {
    let manager = TerminalManager::new(events());
    let m = &manager;
    serve("terminal", |method, p| async move {
        let id = from_value::<String>(p["workspace"].clone())?;
        let ws = id.as_str();
        let dir = Path::new(p["cwd"].as_str().unwrap_or("."));
        match method.as_str() {
            "status" => Ok(json!(m.status_for_workspace(ws, dir))),
            "start" => Ok(json!(m.start_session(
                ws,
                dir,
                from_value(p["cols"].clone())?,
                from_value(p["rows"].clone())?
            )?)),
            "write" => Ok(json!(
                m.write_input(ws, &from_value::<String>(p["data"].clone())?)?
            )),
            "resize" => Ok(json!(m.resize_session(
                ws,
                from_value(p["cols"].clone())?,
                from_value(p["rows"].clone())?
            )?)),
            "close" => Ok(json!(m.close_session(ws, dir))),
            _ => Err(AiRoomError::InvalidInput(method)),
        }
    })
    .await
}
