use airoom_plugin_cli_switch::api::{collect_secrets_for_error, dispatch_query};
use airoom_plugin_cli_switch::model::RuntimeContext;
use airoom_plugin_sdk::{error::AiRoomError, serve};
use std::path::PathBuf;

/// Process API 1 entrypoint.
/// IMPORTANT: Zero disk reads/writes, zero directory creation, and zero child processes occur
/// before or during `hello` handshake. `RuntimeContext::from_system_env` is only invoked when
/// handling a `query` RPC request.
#[tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<()> {
    serve("cli-switch", |method, params| async move {
        if method != "query" {
            return Err(AiRoomError::InvalidInput(format!(
                "Unsupported method '{method}'"
            )));
        }

        let workspace_dir = params
            .get("workspace_path")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let ctx = RuntimeContext::from_system_env(workspace_dir)
            .map_err(|e| e.to_sdk_error(&[]))?;

        dispatch_query(&ctx, params).await.map_err(|err| {
            let secrets = collect_secrets_for_error(&ctx);
            err.to_sdk_error(&secrets)
        })
    })
    .await
}
