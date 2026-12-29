use airoom_plugin_sdk::error::AiRoomError;
use airoom_plugin_hardware::hardware;
use serde_json::{from_value, json};
use std::path::PathBuf;

#[tokio::main(worker_threads = 2)]
async fn main() -> std::io::Result<()> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--tool")) {
        println!("{}", hardware::tool());
        return Ok(());
    }
    airoom_plugin_sdk::serve("hardware", |method, p| async move {
        let root: PathBuf = from_value(p["root"].clone())?;
        match method.as_str() {
            "agent" => Ok(json!(hardware::agent_query(&root, &p["request"]).await?)),
            "query" => {
                hardware::scoped_query(
                    &root,
                    from_value(p["request"].clone())?,
                    false,
                    p["room"].as_str(),
                )
                .await
            }
            _ => Err(AiRoomError::InvalidInput(method)),
        }
    })
    .await
}
