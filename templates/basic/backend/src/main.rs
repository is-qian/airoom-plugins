use airoom_plugin_sdk::{error::AiRoomError, serve};
use serde_json::json;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    serve("hello", |method, params| async move {
        match method.as_str() {
            "query" => Ok(json!({"message": format!("Hello, {}", params["name"].as_str().unwrap_or("airoom"))})),
            _ => Err(AiRoomError::InvalidInput(method)),
        }
    }).await
}
