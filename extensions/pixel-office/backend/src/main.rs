use airoom_plugin_sdk::{error::AiRoomError, serve};
use serde_json::json;

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<()> {
    serve("pixel-office", |method, params| async move {
        match (method.as_str(), params["action"].as_str()) {
            ("query", Some("status")) => Ok(json!({"mode":"panel"})),
            _ => Err(AiRoomError::InvalidInput(
                "Unsupported office request".into(),
            )),
        }
    })
    .await
}
