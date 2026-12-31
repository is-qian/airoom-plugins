use airoom_plugin_cli_switch::api::{collect_secrets_for_error, dispatch_query};
use airoom_plugin_cli_switch::model::{
    CliKind, PendingTransaction, RuntimeContext,
};
use airoom_plugin_cli_switch::store::{load_store, save_store};
use airoom_plugin_cli_switch::transaction::verify_unchanged;
use airoom_plugin_cli_switch::{adapters, backup};
use base64::Engine;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use uuid::Uuid;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

struct TestHarness {
    root: PathBuf,
    home: PathBuf,
    data_dir: PathBuf,
    events: Arc<Mutex<Vec<(String, Value)>>>,
}

impl TestHarness {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("cli-switch-test-{name}-{}", Uuid::new_v4()));
        let home = root.join("home");
        let data_dir = root.join("plugin-data");
        fs::create_dir_all(&home).unwrap();
        Self {
            root,
            home,
            data_dir,
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn ctx(&self) -> RuntimeContext {
        self.ctx_with(BTreeMap::new(), "agy".to_string(), None)
    }

    fn ctx_with(
        &self,
        env_vars: BTreeMap<String, String>,
        agy_bin: String,
        workspace_dir: Option<PathBuf>,
    ) -> RuntimeContext {
        let events = Arc::clone(&self.events);
        RuntimeContext {
            data_dir: self.data_dir.clone(),
            home_dir: self.home.clone(),
            agy_bin,
            env_vars,
            workspace_dir,
            event_emitter: Some(Arc::new(move |name, data| {
                events.lock().unwrap().push((name.to_string(), data));
            })),
        }
    }

    fn write_file(&self, rel_under_home: &str, content: &str) -> PathBuf {
        let path = self.home.join(rel_under_home);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, content).unwrap();
        path
    }

    fn create_mock_agy(&self, script_body: &str) -> PathBuf {
        let path = self.root.join(format!("mock-agy-{}.sh", Uuid::new_v4()));
        fs::write(&path, format!("#!/bin/sh\n{script_body}\n")).unwrap();
        #[cfg(unix)]
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn take_events(&self) -> Vec<(String, Value)> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }
}

impl Drop for TestHarness {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn make_jwt(claims: Value) -> String {
    let header = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(r#"{"alg":"RS256","typ":"JWT"}"#);
    let payload =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims.to_string().as_bytes());
    format!("{header}.{payload}.mock_signature_part_1234567890")
}

#[cfg(unix)]
fn file_mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn ac02_hello_handshake_zero_io_and_clean_eof_exit() {
    let h = TestHarness::new("ac02-hello");
    let bin = env!("CARGO_BIN_EXE_airoom-plugin-cli-switch");

    let mut child = Command::new(bin)
        .env("CLI_SWITCH_HOME", &h.home)
        .env("CLI_SWITCH_DATA_DIR", &h.data_dir)
        .env("CLI_SWITCH_AGY_BIN", "/nonexistent/agy-should-not-run")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn plugin binary");

    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":42,"method":"hello","params":null}}"#
        )
        .unwrap();
        stdin.flush().unwrap();
    } // stdin dropped -> EOF

    let start = Instant::now();
    let output = child.wait_with_output().expect("wait for plugin exit");
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "plugin should exit promptly on EOF"
    );
    assert!(output.status.success(), "plugin should exit 0 on EOF");

    let reply: Value =
        serde_json::from_str(String::from_utf8_lossy(&output.stdout).trim()).unwrap();
    assert_eq!(reply["id"], 42);
    assert_eq!(reply["result"], json!({"api": 1, "id": "cli-switch"}));

    // Zero disk writes: neither data_dir nor ~/.claude/.codex/.gemini created!
    assert!(!h.data_dir.exists(), "hello must not create data_dir");
    assert!(!h.home.join(".claude").exists());
    assert!(!h.home.join(".codex").exists());
    assert!(!h.home.join(".gemini").exists());
}

#[tokio::test]
async fn ac03_claude_lossless_relay_apply_and_oauth_isolation() {
    let h = TestHarness::new("ac03-claude");
    let settings_path = h.write_file(
        ".claude/settings.json",
        r#"{
  "hooks": {"PreToolUse": [{"matcher": "Bash", "command": "echo hi"}]},
  "plugins": ["custom-lint"],
  "statusLine": {"type": "command", "command": "status.sh"},
  "env": {
    "CUSTOM_KEEP": "preserve-me",
    "ANTHROPIC_API_KEY": "old-key-should-be-cleared"
  }
}"#,
    );
    let creds_path = h.write_file(
        ".claude/.credentials.json",
        r#"{"claudeAiOauth":{"accessToken":"secret-oauth-access-token-12345","refreshToken":"secret-oauth-refresh-12345","email":"alice@example.com","accountUuid":"acc-alice"}}"#,
    );
    let ctx = h.ctx();

    let created = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "claude",
            "mode": "api_relay",
            "name": "Relay Alpha",
            "config": {
                "base_url": "https://relay.example.test/anthropic",
                "auth_env_key": "ANTHROPIC_AUTH_TOKEN",
                "model": "claude-sonnet-4-5",
                "haiku_model": "claude-haiku-4-5",
                "sonnet_model": "claude-sonnet-4-5",
                "opus_model": "claude-opus-4-1"
            },
            "api_key": "sk-ant-relay-alpha-secret-999999"
        }),
    )
    .await
    .unwrap();
    let prof_id = created["profile"]["id"].as_str().unwrap().to_string();
    let rev = created["revision"].as_u64().unwrap();

    let applied = dispatch_query(
        &ctx,
        json!({
            "action": "apply_profile",
            "revision": rev,
            "id": prof_id
        }),
    )
    .await
    .unwrap();
    assert_eq!(applied["unmanaged_backed_up"], true);

    // Verify lossless merge & 0600 permissions.
    #[cfg(unix)]
    assert_eq!(file_mode(&settings_path), 0o600);

    let updated: Value = serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
    assert_eq!(updated["hooks"]["PreToolUse"][0]["matcher"], "Bash");
    assert_eq!(updated["plugins"][0], "custom-lint");
    assert_eq!(updated["statusLine"]["command"], "status.sh");
    assert_eq!(updated["env"]["CUSTOM_KEEP"], "preserve-me");
    assert_eq!(
        updated["env"]["ANTHROPIC_BASE_URL"],
        "https://relay.example.test/anthropic"
    );
    assert_eq!(
        updated["env"]["ANTHROPIC_AUTH_TOKEN"],
        "sk-ant-relay-alpha-secret-999999"
    );
    assert!(
        updated["env"].get("ANTHROPIC_API_KEY").is_none(),
        "conflicting auth key must be removed"
    );
    assert_eq!(updated["model"], "claude-sonnet-4-5");
    assert_eq!(updated["env"]["ANTHROPIC_DEFAULT_HAIKU_MODEL"], "claude-haiku-4-5");
    // Q2: Official OAuth credentials removed when switching to third-party relay.
    assert!(
        !creds_path.exists(),
        "official .credentials.json must be removed when applying third-party relay"
    );
}

#[tokio::test]
async fn ac04_codex_comment_preserving_toml_and_auth_json_update() {
    let h = TestHarness::new("ac04-codex");
    let config_path = h.write_file(
        ".codex/config.toml",
        r#"# Top-level Codex user config comment
model = "o3"

# Project trust settings
[projects."/work/demo"]
trust_level = "trusted"

# Custom hooks section
[hooks]
after_turn = "notify-send done"

# TUI preferences
[tui]
theme = "dark"
"#,
    );
    let auth_path = h.write_file(
        ".codex/auth.json",
        r#"{"tokens":{"access_token":"eyJhbGciOiJub25lIn0.e30.sig","refresh_token":"rt_codex_old_9999","account_id":"acct_codex_1"},"last_refresh":"2026-01-01T00:00:00Z"}"#,
    );
    let ctx = h.ctx();

    let created = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "codex",
            "mode": "api_relay",
            "name": "Custom Codex Relay",
            "config": {
                "provider_id": "relay_east",
                "provider_name": "Relay East",
                "base_url": "https://codex-relay.example.test/v1",
                "wire_api": "responses",
                "model": "gpt-5.2-codex",
                "model_reasoning_effort": "high"
            },
            "api_key": "sk-codex-relay-secret-888888"
        }),
    )
    .await
    .unwrap();
    let prof_id = created["profile"]["id"].as_str().unwrap();

    dispatch_query(&ctx, json!({"action": "apply_profile", "id": prof_id}))
        .await
        .unwrap();

    #[cfg(unix)]
    {
        assert_eq!(file_mode(&config_path), 0o600);
        assert_eq!(file_mode(&auth_path), 0o600);
    }

    let toml_text = fs::read_to_string(&config_path).unwrap();
    // Comments and unrelated sections preserved!
    assert!(toml_text.contains("# Top-level Codex user config comment"));
    assert!(toml_text.contains("# Project trust settings"));
    assert!(toml_text.contains("# Custom hooks section"));
    assert!(toml_text.contains("# TUI preferences"));
    assert!(toml_text.contains("[projects.\"/work/demo\"]"));
    assert!(toml_text.contains("after_turn = \"notify-send done\""));
    assert!(toml_text.contains("theme = \"dark\""));

    let parsed: toml_edit::DocumentMut = toml_text.parse().unwrap();
    assert_eq!(parsed["model_provider"].as_str(), Some("relay_east"));
    assert_eq!(parsed["model"].as_str(), Some("gpt-5.2-codex"));
    assert_eq!(parsed["model_reasoning_effort"].as_str(), Some("high"));
    assert_eq!(
        parsed["model_providers"]["relay_east"]["base_url"].as_str(),
        Some("https://codex-relay.example.test/v1")
    );
    assert_eq!(
        parsed["model_providers"]["relay_east"]["wire_api"].as_str(),
        Some("responses")
    );

    let auth: Value = serde_json::from_str(&fs::read_to_string(&auth_path).unwrap()).unwrap();
    assert_eq!(auth["OPENAI_API_KEY"], "sk-codex-relay-secret-888888");
    // Q2: Official OAuth tokens removed from auth.json.
    assert!(auth.get("tokens").is_none());
    assert!(auth.get("last_refresh").is_none());
}

#[tokio::test]
async fn ac05_capture_live_three_clis_with_redaction() {
    let h = TestHarness::new("ac05-capture");
    let claude_key = "sk-ant-live-secret-abcdef123456";
    let codex_rt = "rt_codex_live_refresh_token_secret_987654";
    let agy_rt = "1//0gAgyLiveRefreshSecretToken987654321";

    h.write_file(
        ".claude/settings.json",
        &format!(
            r#"{{"model":"claude-sonnet-4-5","env":{{"ANTHROPIC_BASE_URL":"https://relay.claude.test","ANTHROPIC_AUTH_TOKEN":"{claude_key}"}}}}"#
        ),
    );
    let codex_jwt = make_jwt(json!({
        "email": "dev@openai.test",
        "https://api.openai.com/auth": {"chatgpt_account_id": "chatgpt-acc-42"}
    }));
    h.write_file(
        ".codex/auth.json",
        &json!({
            "tokens": {
                "id_token": codex_jwt,
                "access_token": "eyJ_codex_access_secret_token",
                "refresh_token": codex_rt,
                "account_id": "chatgpt-acc-42"
            }
        })
        .to_string(),
    );
    h.write_file(
        ".gemini/antigravity-cli/antigravity-oauth-token",
        &json!({
            "email": "alice@google.test",
            "sub": "google-sub-1001",
            "access_token": "ya29.a0AgyAccessSecretToken1234567890",
            "refresh_token": agy_rt
        })
        .to_string(),
    );
    h.write_file(
        ".gemini/antigravity-cli/settings.json",
        r#"{"model":"gemini-3-pro","effort":"high","theme":"dark"}"#,
    );

    let ctx = h.ctx();
    let c1 = dispatch_query(
        &ctx,
        json!({"action": "capture_live", "cli": "claude", "name": "Live Claude"}),
    )
    .await
    .unwrap();
    let c2 = dispatch_query(
        &ctx,
        json!({"action": "capture_live", "cli": "codex", "name": "Live Codex"}),
    )
    .await
    .unwrap();
    let c3 = dispatch_query(
        &ctx,
        json!({"action": "capture_live", "cli": "agy", "name": "Live Agy"}),
    )
    .await
    .unwrap();

    assert_eq!(c1["profile"]["mode"], "api_relay");
    assert_eq!(c1["profile"]["has_secret"], true);
    assert_eq!(c2["profile"]["mode"], "oauth_snapshot");
    assert_eq!(c2["profile"]["config"]["account_id"], "chatgpt-acc-42");
    assert_eq!(c3["profile"]["mode"], "oauth_snapshot");
    assert_eq!(c3["profile"]["config"]["model"], "gemini-3-pro");
    assert_eq!(c3["profile"]["config"]["effort"], "high");

    // Ensure no plaintext secrets appear in capture responses.
    let combined = format!("{c1}{c2}{c3}");
    assert!(!combined.contains(claude_key));
    assert!(!combined.contains(codex_rt));
    assert!(!combined.contains(agy_rt));
    assert!(!combined.contains("ya29.a0AgyAccessSecretToken1234567890"));
}

#[tokio::test]
async fn ac06_oauth_refresh_token_rotation_sync_back_and_q1_identity_guard() {
    let h = TestHarness::new("ac06-sync-back");
    let creds_path = h.write_file(
        ".claude/.credentials.json",
        r#"{"claudeAiOauth":{"accessToken":"at_a_v1_secret","refreshToken":"rt_a_v1_secret","email":"a@example.test","accountUuid":"acc-A"}}"#,
    );
    let ctx = h.ctx();

    // Capture A and bind as active.
    let cap_a = dispatch_query(
        &ctx,
        json!({"action": "capture_live", "cli": "claude", "name": "Account A", "bind_active": true}),
    )
    .await
    .unwrap();
    let id_a = cap_a["profile"]["id"].as_str().unwrap().to_string();

    // Capture B from disk.
    fs::write(
        &creds_path,
        r#"{"claudeAiOauth":{"accessToken":"at_b_v1_secret","refreshToken":"rt_b_v1_secret","email":"b@example.test","accountUuid":"acc-B"}}"#,
    )
    .unwrap();
    let cap_b = dispatch_query(
        &ctx,
        json!({"action": "capture_live", "cli": "claude", "name": "Account B"}),
    )
    .await
    .unwrap();
    let id_b = cap_b["profile"]["id"].as_str().unwrap().to_string();

    // Restore A onto disk and simulate refresh token rotation (v1 -> v2) for the SAME accountUuid = acc-A.
    let rotated_a = r#"{"claudeAiOauth":{"accessToken":"at_a_v2_rotated","refreshToken":"rt_a_v2_rotated","email":"a@example.test","accountUuid":"acc-A"}}"#;
    fs::write(&creds_path, rotated_a).unwrap();

    // Switch A -> B: must Sync-Back rotated_a into profile A!
    let switch_to_b = dispatch_query(&ctx, json!({"action": "apply_profile", "id": id_b}))
        .await
        .unwrap();
    assert_eq!(switch_to_b["synced_back_profile_id"], id_a);
    assert_eq!(switch_to_b["unmanaged_backed_up"], false);

    // Switch B -> A: disk must receive rotated_a (v2), NOT v1!
    dispatch_query(&ctx, json!({"action": "apply_profile", "id": id_a}))
        .await
        .unwrap();
    let disk_after = fs::read_to_string(&creds_path).unwrap();
    assert_eq!(disk_after, rotated_a);

    // Q1 negative check: user manually logs into a DIFFERENT account C (acc-C) while A is bound.
    let manual_c = r#"{"claudeAiOauth":{"accessToken":"at_c_manual","refreshToken":"rt_c_manual","email":"c@example.test","accountUuid":"acc-C"}}"#;
    fs::write(&creds_path, manual_c).unwrap();

    // Switch to B: must NOT overwrite profile A with C; must mark unmanaged_backed_up = true!
    let switch_diff = dispatch_query(&ctx, json!({"action": "apply_profile", "id": id_b}))
        .await
        .unwrap();
    assert!(switch_diff["synced_back_profile_id"].is_null());
    assert_eq!(switch_diff["unmanaged_backed_up"], true);

    // Switching back to A still restores A's rotated_a, proving A was NOT corrupted by C!
    dispatch_query(&ctx, json!({"action": "apply_profile", "id": id_a}))
        .await
        .unwrap();
    assert_eq!(fs::read_to_string(&creds_path).unwrap(), rotated_a);
}

#[tokio::test]
async fn ac07_unmanaged_manual_login_backup_and_one_click_restore() {
    let h = TestHarness::new("ac07-unmanaged");
    let manual_creds = r#"{"claudeAiOauth":{"accessToken":"at_manual_only_999","refreshToken":"rt_manual_only_999","email":"manual@example.test","accountUuid":"acc-manual"}}"#;
    let creds_path = h.write_file(".claude/.credentials.json", manual_creds);
    let ctx = h.ctx();

    let created = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "claude",
            "mode": "api_relay",
            "name": "Relay B",
            "config": {"base_url": "https://relay-b.example.test"},
            "api_key": "sk-ant-relay-b-secret-123456"
        }),
    )
    .await
    .unwrap();
    let prof_id = created["profile"]["id"].as_str().unwrap();

    let applied = dispatch_query(&ctx, json!({"action": "apply_profile", "id": prof_id}))
        .await
        .unwrap();
    assert_eq!(applied["unmanaged_backed_up"], true);
    let backup_id = applied["backup_id"].as_str().unwrap().to_string();
    assert!(!creds_path.exists());

    // One-click restore must bring back exact original unmanaged credentials and remove newly created settings.json (which didn't exist originally!).
    dispatch_query(
        &ctx,
        json!({"action": "restore_backup", "backup_id": backup_id}),
    )
    .await
    .unwrap();

    assert_eq!(fs::read_to_string(&creds_path).unwrap(), manual_creds);
    assert!(
        !h.home.join(".claude/settings.json").exists(),
        "file that did not originally exist must be removed on restore"
    );
}

#[tokio::test]
async fn ac08_agy_server_status_policies_and_restart_failure_rollback() {
    let h = TestHarness::new("ac08-agy");
    let token_a = r#"{"email":"agy-a@example.test","sub":"sub-a","refresh_token":"1//agy_a_secret_token"}"#;
    let token_b = r#"{"email":"agy-b@example.test","sub":"sub-b","refresh_token":"1//agy_b_secret_token"}"#;
    let token_path = h.write_file(".gemini/antigravity-cli/antigravity-oauth-token", token_a);
    let settings_path = h.write_file(
        ".gemini/antigravity-cli/settings.json",
        r#"{"model":"gemini-3-flash","effort":"medium","customKeep":true}"#,
    );

    // Helper to capture A & B profiles
    let base_ctx = h.ctx();
    let p_a = dispatch_query(
        &base_ctx,
        json!({"action": "capture_live", "cli": "agy", "name": "Agy A", "bind_active": true}),
    )
    .await
    .unwrap();
    let id_a = p_a["profile"]["id"].as_str().unwrap().to_string();

    fs::write(&token_path, token_b).unwrap();
    fs::write(
        &settings_path,
        r#"{"model":"gemini-3-pro","effort":"high","customKeep":true}"#,
    )
    .unwrap();
    let p_b = dispatch_query(
        &base_ctx,
        json!({"action": "capture_live", "cli": "agy", "name": "Agy B"}),
    )
    .await
    .unwrap();
    let id_b = p_b["profile"]["id"].as_str().unwrap().to_string();

    // Reset disk to A
    fs::write(&token_path, token_a).unwrap();
    fs::write(
        &settings_path,
        r#"{"model":"gemini-3-flash","effort":"medium","customKeep":true}"#,
    )
    .unwrap();

    // 1. Busy server -> MUST refuse with server_busy & summary, NOT touch disk!
    let mock_busy = h.create_mock_agy(
        r#"
if [ "$1" = "server" ] && [ "$2" = "status" ]; then
  echo "Server running (pid 4242)"
  echo "Active turns: 2 (conv-101, conv-202)"
  exit 0
fi
echo "unexpected call $@" >&2
exit 99
"#,
    );
    let ctx_busy = h.ctx_with(BTreeMap::new(), mock_busy.display().to_string(), None);
    let err = dispatch_query(&ctx_busy, json!({"action": "apply_profile", "id": id_b}))
        .await
        .unwrap_err();
    assert_eq!(err.code, "server_busy");
    assert!(err.message.contains("2 active turn"));
    assert!(err.message.contains("conv-101"));
    assert_eq!(fs::read_to_string(&token_path).unwrap(), token_a);

    // 2. Unknown server status -> Q4 refuse!
    let mock_unknown = h.create_mock_agy(r#"echo "garbled output"; exit 2"#);
    let ctx_unknown = h.ctx_with(BTreeMap::new(), mock_unknown.display().to_string(), None);
    let err_u = dispatch_query(&ctx_unknown, json!({"action": "apply_profile", "id": id_b}))
        .await
        .unwrap_err();
    assert_eq!(err_u.code, "server_status_unknown");
    assert_eq!(fs::read_to_string(&token_path).unwrap(), token_a);

    // 3. Not running -> direct atomic switch, no restart!
    let restart_marker = h.root.join("restart.called");
    let mock_stopped = h.create_mock_agy(&format!(
        r#"
if [ "$1" = "server" ] && [ "$2" = "status" ]; then
  echo "Shared server is not running"
  exit 1
fi
if [ "$1" = "server" ] && [ "$2" = "restart" ]; then
  touch "{}"
  exit 0
fi
"#,
        restart_marker.display()
    ));
    let ctx_stopped = h.ctx_with(BTreeMap::new(), mock_stopped.display().to_string(), None);
    let res_stopped = dispatch_query(&ctx_stopped, json!({"action": "apply_profile", "id": id_b}))
        .await
        .unwrap();
    assert_eq!(res_stopped["agy_server_action"], "not_running_direct_switch");
    assert!(!restart_marker.exists());
    assert_eq!(fs::read_to_string(&token_path).unwrap(), token_b);
    let agy_settings: Value =
        serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
    assert_eq!(agy_settings["model"], "gemini-3-pro");
    assert_eq!(agy_settings["effort"], "high");
    assert_eq!(agy_settings["customKeep"], true);

    // 4. Idle server -> switch back to A AND restart succeeds!
    let mock_idle = h.create_mock_agy(&format!(
        r#"
if [ "$1" = "server" ] && [ "$2" = "status" ]; then
  echo "Server running (pid 5555)"
  echo "Active turns: 0"
  exit 0
fi
if [ "$1" = "server" ] && [ "$2" = "restart" ]; then
  touch "{}"
  echo "Restarted cleanly"
  exit 0
fi
"#,
        restart_marker.display()
    ));
    let ctx_idle = h.ctx_with(BTreeMap::new(), mock_idle.display().to_string(), None);
    let res_idle = dispatch_query(&ctx_idle, json!({"action": "apply_profile", "id": id_a}))
        .await
        .unwrap();
    assert!(restart_marker.exists(), "idle agy server must be restarted");
    assert!(res_idle["agy_server_action"]
        .as_str()
        .unwrap()
        .starts_with("restarted:"));
    assert_eq!(fs::read_to_string(&token_path).unwrap(), token_a);

    // 5. Idle server where restart FAILS -> Q4 must rollback files to A and report error!
    let mock_restart_fail = h.create_mock_agy(
        r#"
if [ "$1" = "server" ] && [ "$2" = "status" ]; then
  echo "Server running (pid 5555)"
  echo "0 active turns"
  exit 0
fi
if [ "$1" = "server" ] && [ "$2" = "restart" ]; then
  echo "failed to bind socket" >&2
  exit 1
fi
"#,
    );
    let ctx_rfail = h.ctx_with(
        BTreeMap::new(),
        mock_restart_fail.display().to_string(),
        None,
    );
    let err_rf = dispatch_query(&ctx_rfail, json!({"action": "apply_profile", "id": id_b}))
        .await
        .unwrap_err();
    assert_eq!(err_rf.code, "agy_restart_failed");
    assert!(err_rf.message.contains("restored"));
    assert_eq!(
        fs::read_to_string(&token_path).unwrap(),
        token_a,
        "token must be rolled back after restart failure"
    );
}

#[tokio::test]
async fn ac09_corrupted_json_and_toml_preserved_byte_for_byte() {
    let h = TestHarness::new("ac09-corrupted");
    let bad_json = "{ \"hooks\": [1, 2, ";
    let bad_toml = "model = \"gpt-5\"\n[model_providers.bad\nbase_url = 123\n";
    let claude_path = h.write_file(".claude/settings.json", bad_json);
    let codex_path = h.write_file(".codex/config.toml", bad_toml);
    let ctx = h.ctx();

    let p_claude = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "claude",
            "mode": "api_relay",
            "name": "C1",
            "config": {"base_url": "https://c1.example.test"},
            "api_key": "sk-ant-c1-secret-123456"
        }),
    )
    .await
    .unwrap();
    let p_codex = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "codex",
            "mode": "api_relay",
            "name": "X1",
            "config": {"provider_id": "x1", "base_url": "https://x1.example.test"},
            "api_key": "sk-codex-x1-secret-123456"
        }),
    )
    .await
    .unwrap();

    let err_c = dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "id": p_claude["profile"]["id"]}),
    )
    .await
    .unwrap_err();
    assert_eq!(err_c.code, "config_corrupted");
    assert_eq!(fs::read(&claude_path).unwrap(), bad_json.as_bytes());

    let err_x = dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "id": p_codex["profile"]["id"]}),
    )
    .await
    .unwrap_err();
    assert_eq!(err_x.code, "config_corrupted");
    assert_eq!(fs::read(&codex_path).unwrap(), bad_toml.as_bytes());

    // No half-written temp files left behind.
    for dir in [h.home.join(".claude"), h.home.join(".codex")] {
        for entry in fs::read_dir(dir).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().to_string();
            assert!(!name.contains(".tmp."), "temp file left behind: {name}");
        }
    }
}

#[tokio::test]
async fn ac10_backup_rolling_retention_per_cli_and_rollback_of_restore() {
    let h = TestHarness::new("ac10-backups");
    let claude_settings = h.write_file(".claude/settings.json", r#"{"hooks":{"a":1}}"#);
    h.write_file(".codex/config.toml", "model = \"o3\"\n");
    let ctx = h.ctx();

    let c1 = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "claude",
            "mode": "api_relay",
            "name": "C1",
            "config": {"base_url": "https://c1.example.test"},
            "api_key": "sk-ant-c1-secret-111111"
        }),
    )
    .await
    .unwrap();
    let c2 = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "claude",
            "mode": "api_relay",
            "name": "C2",
            "config": {"base_url": "https://c2.example.test"},
            "api_key": "sk-ant-c2-secret-222222"
        }),
    )
    .await
    .unwrap();
    let x1 = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "codex",
            "mode": "api_relay",
            "name": "X1",
            "config": {"provider_id": "x1", "base_url": "https://x1.example.test"},
            "api_key": "sk-codex-x1-secret-111111"
        }),
    )
    .await
    .unwrap();

    // Create 1 Codex backup.
    dispatch_query(&ctx, json!({"action": "apply_profile", "id": x1["profile"]["id"]}))
        .await
        .unwrap();

    // Create 22 Claude backups (exceeds limit of 20).
    let id1 = c1["profile"]["id"].as_str().unwrap();
    let id2 = c2["profile"]["id"].as_str().unwrap();
    let mut last_backup_id = String::new();
    for i in 0..22 {
        let target = if i % 2 == 0 { id1 } else { id2 };
        let res = dispatch_query(&ctx, json!({"action": "apply_profile", "id": target}))
            .await
            .unwrap();
        last_backup_id = res["backup_id"].as_str().unwrap().to_string();
    }

    // Q6: Claude capped at 20, Codex independently preserved!
    let claude_backups = dispatch_query(&ctx, json!({"action": "list_backups", "cli": "claude"}))
        .await
        .unwrap();
    let codex_backups = dispatch_query(&ctx, json!({"action": "list_backups", "cli": "codex"}))
        .await
        .unwrap();
    assert_eq!(claude_backups["backups"].as_array().unwrap().len(), 20);
    assert_eq!(codex_backups["backups"].as_array().unwrap().len(), 1);

    // Current Claude settings is C2 (since i=21 applied id2). Restore last_backup_id (which was C1).
    let before_restore = fs::read_to_string(&claude_settings).unwrap();
    assert!(before_restore.contains("https://c2.example.test"));

    let restored = dispatch_query(
        &ctx,
        json!({"action": "restore_backup", "backup_id": last_backup_id}),
    )
    .await
    .unwrap();
    let rollback_of_restore_id = restored["rollback_backup_id"].as_str().unwrap().to_string();
    let after_restore = fs::read_to_string(&claude_settings).unwrap();
    assert!(after_restore.contains("https://c1.example.test"));

    // Now roll back the restore itself using rollback_of_restore_id -> returns to C2!
    dispatch_query(
        &ctx,
        json!({"action": "restore_backup", "backup_id": rollback_of_restore_id}),
    )
    .await
    .unwrap();
    let after_second_rollback = fs::read_to_string(&claude_settings).unwrap();
    assert!(after_second_rollback.contains("https://c2.example.test"));
}

#[tokio::test]
async fn ac11_conflict_detection_env_and_local_files_no_secret_leak() {
    let h = TestHarness::new("ac11-conflicts");
    h.write_file(".claude/settings.local.json", r#"{"model":"override"}"#);
    h.write_file(".codex/env", "OPENAI_API_KEY=sk-should-not-leak\n");

    let mut env_vars = BTreeMap::new();
    env_vars.insert(
        "ANTHROPIC_BASE_URL".to_string(),
        "https://override.test".to_string(),
    );
    env_vars.insert(
        "OPENAI_API_KEY".to_string(),
        "sk-env-super-secret-value-99999".to_string(),
    );
    env_vars.insert(
        "CODEX_HOME".to_string(),
        h.root.join("custom-codex-home").display().to_string(),
    );
    env_vars.insert("CLAUDE_CODE_USE_BEDROCK".to_string(), "1".to_string());

    let ctx = h.ctx_with(env_vars, "agy".to_string(), None);
    let status = dispatch_query(&ctx, json!({"action": "status"}))
        .await
        .unwrap();
    let conflicts = status["conflicts"].as_array().unwrap();
    let sources: Vec<&str> = conflicts
        .iter()
        .map(|c| c["source"].as_str().unwrap())
        .collect();

    assert!(sources.contains(&"ANTHROPIC_BASE_URL"));
    assert!(sources.contains(&"OPENAI_API_KEY"));
    assert!(sources.contains(&"CODEX_HOME"));
    assert!(sources.contains(&"CLAUDE_CODE_USE_BEDROCK"));
    assert!(sources.iter().any(|s| s.ends_with("settings.local.json")));
    assert!(sources.iter().any(|s| s.ends_with(".codex/env")));

    // Secret env var value must NEVER appear in status output!
    assert!(!status.to_string().contains("sk-env-super-secret-value-99999"));
}

#[tokio::test]
async fn ac12_concurrent_http_probe_200_401_500_timeout_under_15s() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let seen_auth_header = Arc::new(Mutex::new(Vec::<Option<String>>::new()));
    let seen_clone = Arc::clone(&seen_auth_header);

    let server = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let seen = Arc::clone(&seen_clone);
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                let auth = req
                    .lines()
                    .find(|l| l.to_ascii_lowercase().starts_with("authorization:"))
                    .map(|l| l.to_string());
                seen.lock().unwrap().push(auth);

                let response = match path {
                    "/ok" => "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
                    "/401" => "HTTP/1.1 401 Unauthorized\r\nContent-Length: 4\r\n\r\nauth",
                    "/500" => "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 3\r\n\r\nerr",
                    "/slow" => {
                        tokio::time::sleep(Duration::from_secs(6)).await;
                        "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nlate"
                    }
                    _ => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n",
                };
                let _ = sock.write_all(response.as_bytes()).await;
            });
        }
    });

    let h = TestHarness::new("ac12-probe");
    let ctx = h.ctx();
    let endpoints = [
        ("OK Endpoint", format!("http://{addr}/ok")),
        ("Auth Fail", format!("http://{addr}/401")),
        ("Server Fail", format!("http://{addr}/500")),
        ("Slow Timeout", format!("http://{addr}/slow")),
    ];
    for (name, url) in &endpoints {
        dispatch_query(
            &ctx,
            json!({
                "action": "create_profile",
                "cli": "claude",
                "mode": "api_relay",
                "name": name,
                "config": {"base_url": url},
                "api_key": "sk-ant-probe-secret-777777"
            }),
        )
        .await
        .unwrap();
    }

    // Default unauthenticated probe (Q7): should complete concurrently in ~4s (< 15s) and send NO Authorization header.
    let start = Instant::now();
    let res = dispatch_query(
        &ctx,
        json!({"action": "probe_endpoints", "cli": "claude"}),
    )
    .await
    .unwrap();
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_secs(15),
        "probe took too long: {elapsed:?}"
    );
    assert_eq!(res["authenticated"], false);

    let results = res["results"].as_array().unwrap();
    assert_eq!(results.len(), 4);
    assert_eq!(results[0]["ok"], true);
    assert_eq!(results[0]["http_status"], 200);
    assert_eq!(results[1]["ok"], false);
    assert_eq!(results[1]["http_status"], 401);
    assert_eq!(results[1]["status"], "auth_error");
    assert_eq!(results[2]["ok"], false);
    assert_eq!(results[2]["http_status"], 500);
    assert_eq!(results[2]["status"], "http_error");
    assert_eq!(results[3]["ok"], false);
    assert_eq!(results[3]["status"], "timeout");

    // Q7 verification: unauthenticated probe sent zero Authorization headers.
    assert!(seen_auth_header.lock().unwrap().iter().all(|h| h.is_none()));
    assert!(!res.to_string().contains("sk-ant-probe-secret-777777"));

    server.abort();
}

#[tokio::test]
async fn ac13_agy_health_logged_in_and_logged_out_guidance() {
    let h = TestHarness::new("ac13-agy-health");

    // 1. Logged in + valid quota JSON (also contains a fake secret token to verify redaction!).
    let mock_ok = h.create_mock_agy(
        r#"
if [ "$1" = "login" ] && [ "$2" = "--status" ]; then
  echo "Signed in as engineer@example.test (token: ya29.secret_should_be_redacted_123456)"
  exit 0
fi
if [ "$1" = "usage" ] && [ "$2" = "--json" ]; then
  echo '{"plan":"Pro","quotas":[{"model":"gemini-3-pro","remaining_percent":82,"reset_at":"2026-12-31T23:00:00Z"}],"access_token":"ya29.must_not_leak_99999"}'
  exit 0
fi
if [ "$1" = "server" ] && [ "$2" = "status" ]; then
  echo "Server running (pid 111)"
  echo "Active turns: 0"
  exit 0
fi
"#,
    );
    let ctx_ok = h.ctx_with(BTreeMap::new(), mock_ok.display().to_string(), None);
    let health = dispatch_query(&ctx_ok, json!({"action": "agy_health"}))
        .await
        .unwrap();
    assert_eq!(health["logged_in"], true);
    assert_eq!(health["account_label"], "engineer@example.test");
    assert_eq!(health["server_status"]["state"], "idle");
    assert!(!health["usage_items"].as_array().unwrap().is_empty());
    assert!(!health.to_string().contains("ya29.secret_should_be_redacted_123456"));
    assert!(!health.to_string().contains("ya29.must_not_leak_99999"));

    // 2. Logged out -> clear terminal login guidance, no crash!
    let mock_out = h.create_mock_agy(
        r#"
if [ "$1" = "login" ] && [ "$2" = "--status" ]; then
  echo "Not signed in" >&2
  exit 1
fi
if [ "$1" = "server" ] && [ "$2" = "status" ]; then
  echo "Shared server is not running"
  exit 1
fi
"#,
    );
    let ctx_out = h.ctx_with(BTreeMap::new(), mock_out.display().to_string(), None);
    let health_out = dispatch_query(&ctx_out, json!({"action": "agy_health"}))
        .await
        .unwrap();
    assert_eq!(health_out["logged_in"], false);
    assert!(health_out["login_guidance_en"]
        .as_str()
        .unwrap()
        .contains("agy login"));
    assert!(health_out["login_guidance_zh"]
        .as_str()
        .unwrap()
        .contains("agy login"));
}

#[tokio::test]
async fn ac14_keep_secret_revision_conflict_q5_active_delete_and_q8_oauth_edit() {
    let h = TestHarness::new("ac14-edit-lock");
    let ctx = h.ctx();
    let orig_key = "sk-ant-original-keep-me-12345678";

    let created = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "claude",
            "mode": "api_relay",
            "name": "Initial",
            "config": {"base_url": "https://old.example.test", "model": "claude-sonnet-4-5"},
            "api_key": orig_key
        }),
    )
    .await
    .unwrap();
    let id = created["profile"]["id"].as_str().unwrap().to_string();
    let rev1 = created["revision"].as_u64().unwrap();

    // Edit non-secret field with keep_secret: true -> original key MUST remain intact.
    let updated = dispatch_query(
        &ctx,
        json!({
            "action": "update_profile",
            "revision": rev1,
            "id": id,
            "name": "Renamed Relay",
            "config": {"base_url": "https://new.example.test", "model": "claude-opus-4-1"},
            "keep_secret": true
        }),
    )
    .await
    .unwrap();
    let rev2 = updated["revision"].as_u64().unwrap();
    assert_eq!(rev2, rev1 + 1);
    assert_eq!(updated["profile"]["name"], "Renamed Relay");

    // Verify stored secret is still orig_key by applying and checking written settings.json.
    let applied = dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "revision": rev2, "id": id}),
    )
    .await
    .unwrap();
    let rev3 = applied["revision"].as_u64().unwrap();
    let settings: Value = serde_json::from_str(
        &fs::read_to_string(h.home.join(".claude/settings.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(settings["env"]["ANTHROPIC_AUTH_TOKEN"], orig_key);
    assert_eq!(settings["env"]["ANTHROPIC_BASE_URL"], "https://new.example.test");

    // Submit stale revision (rev1) -> MUST return revision_conflict and reject silent overwrite!
    let err_stale = dispatch_query(
        &ctx,
        json!({
            "action": "update_profile",
            "revision": rev1,
            "id": id,
            "name": "Should Not Apply",
            "keep_secret": true
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(err_stale.code, "revision_conflict");

    // Q5: Deleting currently active profile MUST be refused until unbound or switched!
    let err_del = dispatch_query(
        &ctx,
        json!({"action": "delete_profile", "revision": rev3, "id": id}),
    )
    .await
    .unwrap_err();
    assert_eq!(err_del.code, "profile_active");

    // Unbind then delete succeeds.
    let unbound = dispatch_query(
        &ctx,
        json!({"action": "unbind_profile", "revision": rev3, "cli": "claude"}),
    )
    .await
    .unwrap();
    dispatch_query(
        &ctx,
        json!({"action": "delete_profile", "revision": unbound["revision"], "id": id}),
    )
    .await
    .unwrap();

    // Q8: Manual creation of oauth_snapshot or agy api_relay is forbidden.
    let err_oauth = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "claude",
            "mode": "oauth_snapshot",
            "name": "Manual OAuth",
            "oauth_raw": "{\"access_token\":\"x\"}"
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(err_oauth.code, "invalid_input");

    let err_agy_relay = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "agy",
            "mode": "api_relay",
            "name": "Fake Agy Relay",
            "config": {"base_url": "https://fake.test"},
            "api_key": "sk-fake-123456"
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(err_agy_relay.code, "invalid_input");
}

#[tokio::test]
async fn ac15_security_no_plaintext_secrets_and_strict_file_permissions() {
    let h = TestHarness::new("ac15-security");
    let api_secret = "sk-ant-ultra-secret-api-key-9876543210";
    let oauth_access = "ya29.ultra_secret_oauth_access_token_9876543210";
    let oauth_refresh = "1//0gUltraSecretRefreshToken9876543210";

    h.write_file(
        ".gemini/antigravity-cli/antigravity-oauth-token",
        &json!({
            "email": "sec@example.test",
            "sub": "sec-sub-1",
            "access_token": oauth_access,
            "refresh_token": oauth_refresh
        })
        .to_string(),
    );

    let ctx = h.ctx();
    let created = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "claude",
            "mode": "api_relay",
            "name": "Sec Claude",
            "config": {"base_url": "https://sec.example.test"},
            "api_key": api_secret
        }),
    )
    .await
    .unwrap();
    let captured = dispatch_query(
        &ctx,
        json!({"action": "capture_live", "cli": "agy", "name": "Sec Agy"}),
    )
    .await
    .unwrap();
    let applied = dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "id": created["profile"]["id"]}),
    )
    .await
    .unwrap();
    let status = dispatch_query(&ctx, json!({"action": "status"}))
        .await
        .unwrap();
    let list_p = dispatch_query(&ctx, json!({"action": "list_profiles"}))
        .await
        .unwrap();
    let list_b = dispatch_query(&ctx, json!({"action": "list_backups"}))
        .await
        .unwrap();

    // Check error redaction even if a message contains a secret.
    let fake_err = airoom_plugin_cli_switch::model::AppError::new(
        "io_error",
        format!("boom leaked {api_secret} and {oauth_refresh}"),
    );
    let known = collect_secrets_for_error(&ctx);
    let sdk_err = fake_err.to_sdk_error(&known).to_string();

    let events_json = serde_json::to_string(&h.take_events()).unwrap();
    let all_outputs = format!(
        "{created}\n{captured}\n{applied}\n{status}\n{list_p}\n{list_b}\n{sdk_err}\n{events_json}"
    );
    for secret in [api_secret, oauth_access, oauth_refresh] {
        assert!(
            !all_outputs.contains(secret),
            "Secret leaked in output/event/error!"
        );
    }

    // Verify 0700 directory permissions and 0600 data/backup file permissions.
    #[cfg(unix)]
    {
        assert_eq!(file_mode(&h.data_dir), 0o700);
        assert_eq!(file_mode(&h.data_dir.join("store.json")), 0o600);
        assert_eq!(file_mode(&h.data_dir.join("backups")), 0o700);
        assert_eq!(file_mode(&h.data_dir.join("backups/claude")), 0o700);
        for entry in fs::read_dir(h.data_dir.join("backups/claude")).unwrap() {
            let p = entry.unwrap().path();
            assert_eq!(file_mode(&p), 0o600);
        }
    }
}

#[tokio::test]
async fn fault_multifile_write_failure_rolls_back_first_file_and_pending_journal_detected() {
    let h = TestHarness::new("fault-rollback");
    let orig_toml = "# keep comment\nmodel = \"o3\"\n";
    let config_path = h.write_file(".codex/config.toml", orig_toml);
    let ctx = h.ctx();

    let created = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "codex",
            "mode": "api_relay",
            "name": "Fault Codex",
            "config": {"provider_id": "f1", "base_url": "https://fault.example.test"},
            "api_key": "sk-fault-secret-123456"
        }),
    )
    .await
    .unwrap();

    // Make the 2nd target file (`auth.json`) a directory AFTER validation? No, wait:
    // Actually if `auth.json` doesn't exist before validate_live, let's test transaction directly
    // AND verify rollback of the 1st file (`config.toml`) when the 2nd file (`auth.json` path is a directory) fails rename!
    let specs = adapters::managed_files(&ctx, CliKind::Codex);
    let before = backup::snapshot_files(&specs).unwrap();
    let bad_dir = h.home.join(".codex/auth.json");
    fs::create_dir_all(&bad_dir).unwrap();

    let ops = vec![
        airoom_plugin_cli_switch::transaction::FileOperation::Write {
            path: config_path.clone(),
            bytes: b"model = \"mutated\"\n".to_vec(),
        },
        airoom_plugin_cli_switch::transaction::FileOperation::Write {
            path: bad_dir.clone(),
            bytes: b"{}".to_vec(),
        },
    ];
    let err = airoom_plugin_cli_switch::transaction::apply_operations_with_rollback(
        &specs, &before, &ops,
    )
    .unwrap_err();
    assert_eq!(err.code, "transaction_rolled_back");
    assert_eq!(
        fs::read_to_string(&config_path).unwrap(),
        orig_toml,
        "first file must be rolled back to exact pre-transaction bytes"
    );
    fs::remove_dir(&bad_dir).unwrap();

    // Concurrent external modification check: mutate file after snapshot -> verify_unchanged rejects!
    let before2 = backup::snapshot_files(&specs).unwrap();
    fs::write(&config_path, "# modified externally\nmodel = \"o4\"\n").unwrap();
    let err_ext = verify_unchanged(&specs, &before2).unwrap_err();
    assert_eq!(err_ext.code, "concurrent_external_change");

    // Crash recovery journal visibility: simulate unfinished transaction left in store.json.
    let mut store = load_store(&ctx).unwrap();
    store.pending_transaction = Some(PendingTransaction {
        id: "tx-crashed".to_string(),
        cli: CliKind::Codex,
        action: "apply_profile".to_string(),
        backup_id: "b-1".to_string(),
        started_at: "2026-12-31T00:00:00Z".to_string(),
        target_profile_id: Some(created["profile"]["id"].as_str().unwrap().to_string()),
    });
    save_store(&ctx, &store).unwrap();

    let status = dispatch_query(&ctx, json!({"action": "status"}))
        .await
        .unwrap();
    assert_eq!(status["pending_transaction"]["id"], "tx-crashed");
}

#[tokio::test]
async fn regression_d01_corrupted_configs_never_leak_unprefixed_secrets() {
    let h = TestHarness::new("reg-d01-redact");
    let unprefixed_toml_secret_1 = "synth_unprefixed_bearer_9f8e7d6c5b4a3210";
    let unprefixed_toml_secret_2 = "synth_unprefixed_apikey_1a2b3c4d5e6f7890";
    let unprefixed_json_secret = "synth_unprefixed_json_token_aabbccddeeff0011";

    // Corrupted Codex config.toml with unclosed quotes on experimental_bearer_token and api_key.
    let bad_codex_toml = format!(
        r#"model_provider = "broken_relay"
[model_providers.broken_relay]
name = "Broken Relay"
base_url = "https://broken.example.test/v1"
experimental_bearer_token = "{unprefixed_toml_secret_1}
api_key = "{unprefixed_toml_secret_2}
"#
    );
    let codex_path = h.write_file(".codex/config.toml", &bad_codex_toml);

    // Corrupted Claude settings.json with unclosed secret string.
    let bad_claude_json = format!(
        "{{\n  \"env\": {{\n    \"ANTHROPIC_AUTH_TOKEN\": \"{unprefixed_json_secret}\n  }}\n}}"
    );
    let claude_path = h.write_file(".claude/settings.json", &bad_claude_json);

    let ctx = h.ctx();
    let p_codex = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "codex",
            "mode": "api_relay",
            "name": "Clean Codex",
            "config": {"provider_id": "clean", "base_url": "https://clean.example.test/v1"},
            "api_key": "sk-clean-codex-secret-123456"
        }),
    )
    .await
    .unwrap();
    let p_claude = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "claude",
            "mode": "api_relay",
            "name": "Clean Claude",
            "config": {"base_url": "https://clean.example.test"},
            "api_key": "sk-ant-clean-claude-secret-123456"
        }),
    )
    .await
    .unwrap();

    // 1. apply_profile must fail with safe diagnostic (file + line/col + advice), ZERO secret echo, and keep file byte-identical.
    let err_codex = dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "id": p_codex["profile"]["id"]}),
    )
    .await
    .unwrap_err();
    assert_eq!(err_codex.code, "config_corrupted");
    assert!(err_codex.message.contains("config.toml"));
    assert!(err_codex.message.contains("line "));
    assert!(err_codex.message.contains("column "));
    assert!(!err_codex.message.contains(unprefixed_toml_secret_1));
    assert!(!err_codex.message.contains(unprefixed_toml_secret_2));
    assert_eq!(fs::read(&codex_path).unwrap(), bad_codex_toml.as_bytes());

    let err_claude = dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "id": p_claude["profile"]["id"]}),
    )
    .await
    .unwrap_err();
    assert_eq!(err_claude.code, "config_corrupted");
    assert!(err_claude.message.contains("settings.json"));
    assert!(err_claude.message.contains("line "));
    assert!(!err_claude.message.contains(unprefixed_json_secret));
    assert_eq!(fs::read(&claude_path).unwrap(), bad_claude_json.as_bytes());

    // 2. status.live_summary.{codex,claude}.config_error must also NEVER contain any plaintext secret.
    let status = dispatch_query(&ctx, json!({"action": "status"}))
        .await
        .unwrap();
    assert_eq!(status["live_summary"]["codex"]["config_valid"], false);
    assert_eq!(status["live_summary"]["claude"]["config_valid"], false);
    let status_str = status.to_string();
    assert!(!status_str.contains(unprefixed_toml_secret_1));
    assert!(!status_str.contains(unprefixed_toml_secret_2));
    assert!(!status_str.contains(unprefixed_json_secret));
}

#[tokio::test]
async fn regression_d02_agy_ambiguous_running_status_refuses_switch_and_no_restart() {
    let h = TestHarness::new("reg-d02-agy-ambiguous");
    let token_a = r#"{"email":"agy-a@example.test","sub":"sub-a","refresh_token":"1//agy_a_secret"}"#;
    let token_b = r#"{"email":"agy-b@example.test","sub":"sub-b","refresh_token":"1//agy_b_secret"}"#;
    let token_path = h.write_file(".gemini/antigravity-cli/antigravity-oauth-token", token_a);

    let base_ctx = h.ctx();
    let _p_a = dispatch_query(
        &base_ctx,
        json!({"action": "capture_live", "cli": "agy", "name": "Agy A", "bind_active": true}),
    )
    .await
    .unwrap();
    fs::write(&token_path, token_b).unwrap();
    let p_b = dispatch_query(
        &base_ctx,
        json!({"action": "capture_live", "cli": "agy", "name": "Agy B"}),
    )
    .await
    .unwrap();
    let id_b = p_b["profile"]["id"].as_str().unwrap().to_string();
    fs::write(&token_path, token_a).unwrap();

    let restart_marker = h.root.join("ambiguous-restart.called");
    let ambiguous_outputs = [
        "Server running",
        "Server running (pid 4242)",
        "Server running (pid 4242)\nIdle timeout: 300s",
        "Server running (pid 4242)\nIdle since: unknown",
        "Server running (pid 4242)\nIdle: unknown",
        "Server running (pid 4242)\nIdle: false",
        "Server running (pid 4242)\nIdle shutdown: 300s",
        "Server running (pid 4242, idle timeout: 300s)",
        "Server running (pid 4242, idle-timeout 300s)",
        "Server running (pid 4242)\nActive turns: unknown",
        "Server running (pid 4242)\nStatus: idle\nActive turns: unknown",
        "Listening on 127.0.0.1:9191",
        r#"{"running":true}"#,
        r#"{"running":true,"pid":4242}"#,
        r#"{"running":true,"pid":4242,"idle_timeout":300}"#,
        r#"{"running":true,"pid":4242,"idle_since":"unknown"}"#,
        r#"{"running":true,"idle":"unknown"}"#,
        r#"{"running":true,"active_turns":"unknown"}"#,
        r#"{"status":"running"}"#,
    ];

    let rev_before = load_store(&base_ctx).unwrap().revision;
    for output in ambiguous_outputs {
        let mock = h.create_mock_agy(&format!(
            r#"
if [ "$1" = "server" ] && [ "$2" = "status" ]; then
  cat <<'__AGY_EOF__'
{}
__AGY_EOF__
  exit 0
fi
if [ "$1" = "server" ] && [ "$2" = "restart" ]; then
  touch "{}"
  exit 0
fi
"#,
            output,
            restart_marker.display()
        ));
        let ctx = h.ctx_with(BTreeMap::new(), mock.display().to_string(), None);
        let err = dispatch_query(&ctx, json!({"action": "apply_profile", "id": id_b}))
            .await
            .unwrap_err();
        assert_eq!(
            err.code, "server_status_unknown",
            "expected server_status_unknown for ambiguous output: {output:?}"
        );
        assert!(
            !restart_marker.exists(),
            "must NOT restart agy for ambiguous output: {output:?}"
        );
        assert_eq!(
            fs::read_to_string(&token_path).unwrap(),
            token_a,
            "config must remain untouched for ambiguous output: {output:?}"
        );
        assert_eq!(
            load_store(&base_ctx).unwrap().revision,
            rev_before,
            "revision must remain unchanged for ambiguous output: {output:?}"
        );
    }

    // Explicit idle outputs (JSON active_turns=0, explicit Status: idle, parenthesized idle, no active turns)
    // MUST still be allowed and trigger restart.
    let explicit_idle_outputs = [
        r#"{"running":true,"pid":4242,"active_turns":0}"#,
        "Server running (pid 4242)\nStatus: idle",
        "Server running (pid 4242, idle)",
        "Server running (pid 4242)\nNo active turns",
        "Server running (pid 4242)\nActive turns: none",
    ];
    let id_a = _p_a["profile"]["id"].as_str().unwrap().to_string();
    for (idx, output) in explicit_idle_outputs.iter().enumerate() {
        let _ = fs::remove_file(&restart_marker);
        let target_id = if idx % 2 == 0 { &id_b } else { &id_a };
        let expected_token = if idx % 2 == 0 { token_b } else { token_a };
        let mock_idle = h.create_mock_agy(&format!(
            r#"
if [ "$1" = "server" ] && [ "$2" = "status" ]; then
  cat <<'__AGY_EOF__'
{}
__AGY_EOF__
  exit 0
fi
if [ "$1" = "server" ] && [ "$2" = "restart" ]; then
  touch "{}"
  exit 0
fi
"#,
            output,
            restart_marker.display()
        ));
        let ctx_idle = h.ctx_with(BTreeMap::new(), mock_idle.display().to_string(), None);
        dispatch_query(&ctx_idle, json!({"action": "apply_profile", "id": target_id}))
            .await
            .unwrap();
        assert!(
            restart_marker.exists(),
            "explicit idle output should trigger restart: {output:?}"
        );
        assert_eq!(fs::read_to_string(&token_path).unwrap(), expected_token);
    }
}

#[tokio::test]
async fn regression_d03_codex_updating_existing_provider_preserves_inline_and_block_comments() {
    let h = TestHarness::new("reg-d03-codex-comments");
    let initial_toml = r#"# Top-level Codex user config comment
model_provider = "relay_east" # inline model_provider comment
model = "o3" # inline model comment
model_reasoning_effort = "medium" # inline effort comment

# Custom provider table comment
[model_providers.relay_east] # inline section header comment
# Name field block comment
name = "Old Relay East" # inline name comment
base_url = "https://old-relay.example.test/v1" # inline base_url comment
wire_api = "chat" # inline wire_api comment
env_key = "OLD_ENV_KEY" # inline env_key comment
http_headers = { "X-Team" = "core" } # inline extra field comment

# Project trust settings
[projects."/work/demo"]
trust_level = "trusted" # inline project comment

[hooks]
after_turn = "echo ok" # inline hook comment

[tui]
theme = "dark" # inline tui comment
"#;
    let config_path = h.write_file(".codex/config.toml", initial_toml);
    let ctx = h.ctx();

    let created = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "codex",
            "mode": "api_relay",
            "name": "Updated Relay East",
            "config": {
                "provider_id": "relay_east",
                "provider_name": "New Relay East",
                "base_url": "https://new-relay.example.test/v1",
                "wire_api": "responses",
                "env_key": "NEW_ENV_KEY",
                "model": "gpt-5.2-codex",
                "model_reasoning_effort": "high"
            },
            "api_key": "sk-codex-updated-secret-123456"
        }),
    )
    .await
    .unwrap();
    let prof_id = created["profile"]["id"].as_str().unwrap().to_string();

    dispatch_query(&ctx, json!({"action": "apply_profile", "id": prof_id}))
        .await
        .unwrap();

    let updated_toml = fs::read_to_string(&config_path).unwrap();
    let expected_comments = [
        "# Top-level Codex user config comment",
        "# inline model_provider comment",
        "# inline model comment",
        "# inline effort comment",
        "# Custom provider table comment",
        "# inline section header comment",
        "# Name field block comment",
        "# inline name comment",
        "# inline base_url comment",
        "# inline wire_api comment",
        "# inline env_key comment",
        "# inline extra field comment",
        "# Project trust settings",
        "# inline project comment",
        "# inline hook comment",
        "# inline tui comment",
    ];
    for comment in expected_comments {
        assert!(
            updated_toml.contains(comment),
            "Lost comment `{comment}` in updated TOML:\n{updated_toml}"
        );
    }

    let doc: toml_edit::DocumentMut = updated_toml.parse().unwrap();
    assert_eq!(doc["model_provider"].as_str(), Some("relay_east"));
    assert_eq!(doc["model"].as_str(), Some("gpt-5.2-codex"));
    assert_eq!(doc["model_reasoning_effort"].as_str(), Some("high"));
    assert_eq!(
        doc["model_providers"]["relay_east"]["name"].as_str(),
        Some("New Relay East")
    );
    assert_eq!(
        doc["model_providers"]["relay_east"]["base_url"].as_str(),
        Some("https://new-relay.example.test/v1")
    );
    assert_eq!(
        doc["model_providers"]["relay_east"]["wire_api"].as_str(),
        Some("responses")
    );
    assert_eq!(
        doc["model_providers"]["relay_east"]["env_key"].as_str(),
        Some("NEW_ENV_KEY")
    );
    assert!(updated_toml.contains(r#"http_headers = { "X-Team" = "core" }"#));

    // Also verify switching to OAuth preserves top-level comment even when removing `model_provider`.
    let codex_jwt = make_jwt(json!({
        "email": "oauth@openai.test",
        "https://api.openai.com/auth": {"chatgpt_account_id": "acct-keep-comment"}
    }));
    h.write_file(
        ".codex/auth.json",
        &json!({
            "tokens": {
                "id_token": codex_jwt,
                "access_token": "eyJ_access_123456",
                "refresh_token": "rt_codex_keep_comment",
                "account_id": "acct-keep-comment"
            }
        })
        .to_string(),
    );
    let cap_oauth = dispatch_query(
        &ctx,
        json!({"action": "capture_live", "cli": "codex", "name": "Codex OAuth", "mode": "oauth_snapshot"}),
    )
    .await
    .unwrap();
    dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "id": cap_oauth["profile"]["id"]}),
    )
    .await
    .unwrap();
    let oauth_toml = fs::read_to_string(&config_path).unwrap();
    let _: toml_edit::DocumentMut = oauth_toml.parse().expect("valid TOML after OAuth switch");
    assert!(
        oauth_toml.contains("# Top-level Codex user config comment"),
        "Top-level comment lost after removing model_provider:\n{oauth_toml}"
    );
    assert!(
        oauth_toml.contains("# inline model_provider comment"),
        "Inline model_provider comment lost after OAuth switch:\n{oauth_toml}"
    );
    assert!(oauth_toml.contains("# inline model comment"));
    assert!(oauth_toml.contains("# inline effort comment"));

    // Also verify omitting `env_key` preserves both leading and inline comments on `env_key`.
    let created_no_env = dispatch_query(
        &ctx,
        json!({
            "action": "create_profile",
            "cli": "codex",
            "mode": "api_relay",
            "name": "Relay East Without EnvKey",
            "config": {
                "provider_id": "relay_east",
                "provider_name": "No EnvKey Relay East",
                "base_url": "https://no-env.example.test/v1",
                "wire_api": "responses"
            },
            "api_key": "sk-codex-no-env-secret-123456"
        }),
    )
    .await
    .unwrap();
    dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "id": created_no_env["profile"]["id"]}),
    )
    .await
    .unwrap();
    let no_env_toml = fs::read_to_string(&config_path).unwrap();
    let doc_no_env: toml_edit::DocumentMut =
        no_env_toml.parse().expect("valid TOML after removing env_key");
    assert!(doc_no_env["model_providers"]["relay_east"].get("env_key").is_none());
    assert!(
        no_env_toml.contains("# inline env_key comment"),
        "Inline env_key comment lost when env_key omitted:\n{no_env_toml}"
    );
    assert!(no_env_toml.contains("# inline extra field comment"));
}

#[tokio::test]
async fn regression_d03_codex_removed_keys_preserve_comments_before_tables_and_at_eof() {
    let codex_jwt = make_jwt(json!({
        "email": "oauth-edge@openai.test",
        "https://api.openai.com/auth": {"chatgpt_account_id": "acct-d03-edge"}
    }));
    let oauth_auth_json = json!({
        "tokens": {
            "id_token": codex_jwt,
            "access_token": "eyJ_d03_access_123456",
            "refresh_token": "rt_d03_refresh_123456",
            "account_id": "acct-d03-edge"
        }
    })
    .to_string();

    // Case 1: `model_provider` is the ONLY root key, immediately followed by an implicit-parent table
    // `[model_providers.relay_east]` (no other root values).
    {
        let h = TestHarness::new("reg-d03-successor-implicit-table");
        let toml_in = r#"# Root leading comment before table
model_provider = "relay_east" # Root inline comment before table

# Provider section comment
[model_providers.relay_east]
name = "Relay East"
base_url = "https://relay.example.test/v1"
# env_key leading before next table
env_key = "EAST_KEY" # env_key inline before next table

# Project trust settings
[projects."/work/demo"]
trust_level = "trusted"
"#;
        let config_path = h.write_file(".codex/config.toml", toml_in);
        h.write_file(".codex/auth.json", &oauth_auth_json);
        let ctx = h.ctx();

        let oauth_p = dispatch_query(
            &ctx,
            json!({"action": "capture_live", "cli": "codex", "name": "OAuth Edge 1", "mode": "oauth_snapshot"}),
        )
        .await
        .unwrap();
        dispatch_query(
            &ctx,
            json!({"action": "apply_profile", "id": oauth_p["profile"]["id"]}),
        )
        .await
        .unwrap();

        let after_oauth = fs::read_to_string(&config_path).unwrap();
        let doc: toml_edit::DocumentMut =
            after_oauth.parse().expect("valid TOML when successor is implicit parent table");
        assert!(doc.get("model_provider").is_none());
        for c in [
            "# Root leading comment before table",
            "# Root inline comment before table",
            "# Provider section comment",
            "# env_key leading before next table",
            "# env_key inline before next table",
            "# Project trust settings",
        ] {
            assert!(
                after_oauth.contains(c),
                "Lost comment `{c}` when successor is table:\n{after_oauth}"
            );
        }

        // Now apply relay profile omitting `env_key` (which is the LAST key of `[model_providers.relay_east]`,
        // followed by `[projects."/work/demo"]`).
        let relay_no_env = dispatch_query(
            &ctx,
            json!({
                "action": "create_profile",
                "cli": "codex",
                "mode": "api_relay",
                "name": "Relay No Env",
                "config": {
                    "provider_id": "relay_east",
                    "provider_name": "Relay East 2",
                    "base_url": "https://relay2.example.test/v1"
                },
                "api_key": "sk-d03-case1-secret-123456"
            }),
        )
        .await
        .unwrap();
        dispatch_query(
            &ctx,
            json!({"action": "apply_profile", "id": relay_no_env["profile"]["id"]}),
        )
        .await
        .unwrap();

        let after_no_env = fs::read_to_string(&config_path).unwrap();
        let doc2: toml_edit::DocumentMut =
            after_no_env.parse().expect("valid TOML after removing last key before next table");
        assert!(doc2["model_providers"]["relay_east"].get("env_key").is_none());
        for c in [
            "# Root leading comment before table",
            "# Root inline comment before table",
            "# Provider section comment",
            "# env_key leading before next table",
            "# env_key inline before next table",
            "# Project trust settings",
        ] {
            assert!(
                after_no_env.contains(c),
                "Lost comment `{c}` after removing env_key before next table:\n{after_no_env}"
            );
        }
    }

    // Case 2: `model_provider` is followed directly by `[[hooks]]` (ArrayOfTables).
    {
        let h = TestHarness::new("reg-d03-successor-aot");
        let toml_in = r#"# Root comment before array-of-tables
model_provider = "relay_aot" # Inline comment before array-of-tables

# Hook array header comment
[[hooks]]
event = "after_turn"
"#;
        let config_path = h.write_file(".codex/config.toml", toml_in);
        h.write_file(".codex/auth.json", &oauth_auth_json);
        let ctx = h.ctx();

        let oauth_p = dispatch_query(
            &ctx,
            json!({"action": "capture_live", "cli": "codex", "name": "OAuth AoT", "mode": "oauth_snapshot"}),
        )
        .await
        .unwrap();
        dispatch_query(
            &ctx,
            json!({"action": "apply_profile", "id": oauth_p["profile"]["id"]}),
        )
        .await
        .unwrap();

        let after = fs::read_to_string(&config_path).unwrap();
        let doc: toml_edit::DocumentMut =
            after.parse().expect("valid TOML when successor is array-of-tables");
        assert!(doc.get("model_provider").is_none());
        for c in [
            "# Root comment before array-of-tables",
            "# Inline comment before array-of-tables",
            "# Hook array header comment",
        ] {
            assert!(
                after.contains(c),
                "Lost comment `{c}` when successor is array-of-tables:\n{after}"
            );
        }
    }

    // Case 3: `model_provider` is the ONLY entry at EOF (no other keys, no tables).
    {
        let h = TestHarness::new("reg-d03-root-eof");
        let toml_in = "# Only key leading comment\nmodel_provider = \"relay_only\" # Only key inline comment\n# Existing EOF comment\n";
        let config_path = h.write_file(".codex/config.toml", toml_in);
        h.write_file(".codex/auth.json", &oauth_auth_json);
        let ctx = h.ctx();

        let oauth_p = dispatch_query(
            &ctx,
            json!({"action": "capture_live", "cli": "codex", "name": "OAuth EOF", "mode": "oauth_snapshot"}),
        )
        .await
        .unwrap();
        dispatch_query(
            &ctx,
            json!({"action": "apply_profile", "id": oauth_p["profile"]["id"]}),
        )
        .await
        .unwrap();

        let after = fs::read_to_string(&config_path).unwrap();
        let doc: toml_edit::DocumentMut = after.parse().expect("valid TOML when only key removed at EOF");
        assert!(doc.get("model_provider").is_none());
        for c in [
            "# Only key leading comment",
            "# Only key inline comment",
            "# Existing EOF comment",
        ] {
            assert!(
                after.contains(c),
                "Lost comment `{c}` when removing only root key at EOF:\n{after}"
            );
        }
    }

    // Case 4: `env_key` is the LAST key of `[model_providers.relay_eof]` at the VERY END of file
    // (preceded by `[projects."/work/demo"]`).
    {
        let h = TestHarness::new("reg-d03-subtable-eof");
        let toml_in = r#"# Earlier table comment
[projects."/work/demo"]
trust_level = "trusted"

# Last provider table at EOF
[model_providers.relay_eof]
name = "Relay EOF"
base_url = "https://eof.example.test/v1"
# env_key leading at EOF
env_key = "EOF_KEY" # env_key inline at EOF
# Trailing file footer
"#;
        let config_path = h.write_file(".codex/config.toml", toml_in);
        let ctx = h.ctx();

        let relay_eof = dispatch_query(
            &ctx,
            json!({
                "action": "create_profile",
                "cli": "codex",
                "mode": "api_relay",
                "name": "Relay EOF No Env",
                "config": {
                    "provider_id": "relay_eof",
                    "provider_name": "Relay EOF Updated",
                    "base_url": "https://eof-new.example.test/v1"
                },
                "api_key": "sk-d03-eof-secret-123456"
            }),
        )
        .await
        .unwrap();
        dispatch_query(
            &ctx,
            json!({"action": "apply_profile", "id": relay_eof["profile"]["id"]}),
        )
        .await
        .unwrap();

        let after = fs::read_to_string(&config_path).unwrap();
        let doc: toml_edit::DocumentMut =
            after.parse().expect("valid TOML after removing env_key at EOF");
        assert!(doc["model_providers"]["relay_eof"].get("env_key").is_none());
        for c in [
            "# Earlier table comment",
            "# Last provider table at EOF",
            "# env_key leading at EOF",
            "# env_key inline at EOF",
            "# Trailing file footer",
        ] {
            assert!(
                after.contains(c),
                "Lost comment `{c}` when removing env_key at EOF:\n{after}"
            );
        }
    }
}

#[tokio::test]
async fn regression_d04_probe_strictly_respects_4s_per_endpoint_timeout_ceiling() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let resp = match path {
                    "/fast" => "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
                    "/slow1" | "/slow2" => {
                        tokio::time::sleep(Duration::from_secs(7)).await;
                        "HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nlate"
                    }
                    _ => "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 3\r\n\r\nerr",
                };
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });

    let h = TestHarness::new("reg-d04-probe-4s");
    let ctx = h.ctx();
    for (name, path) in [
        ("Fast", "/fast"),
        ("Err", "/err"),
        ("Slow 1", "/slow1"),
        ("Slow 2", "/slow2"),
    ] {
        dispatch_query(
            &ctx,
            json!({
                "action": "create_profile",
                "cli": "claude",
                "mode": "api_relay",
                "name": name,
                "config": {"base_url": format!("http://{addr}{path}")},
                "api_key": "sk-ant-probe-4s-secret-999999"
            }),
        )
        .await
        .unwrap();
    }

    let start = Instant::now();
    let res = dispatch_query(&ctx, json!({"action": "probe_endpoints", "cli": "claude"}))
        .await
        .unwrap();
    let elapsed_ms = start.elapsed().as_millis() as u64;

    assert!(
        elapsed_ms <= 4000,
        "Concurrent batch with 2 slow endpoints exceeded 4000ms: {elapsed_ms}ms"
    );
    assert!(res["total_duration_ms"].as_u64().unwrap() <= 4000);
    let results = res["results"].as_array().unwrap();
    assert_eq!(results.len(), 4);
    for item in results {
        let lat = item["latency_ms"].as_u64().unwrap();
        assert!(
            lat <= 4000,
            "Endpoint {} exceeded 4000ms per-endpoint timeout: {lat}ms",
            item["profile_name"]
        );
    }
    assert_eq!(results[2]["status"], "timeout");
    assert_eq!(results[3]["status"], "timeout");

    server.abort();
}

#[tokio::test]
async fn regression_d05_agy_path_resolution_inactive_status_and_native_usage_groups() {
    let h = TestHarness::new("reg-d05-agy-compat");

    // 1. Place mock `agy` inside $HOME/.local/bin/agy while PATH excludes $HOME/.local/bin.
    let local_bin_dir = h.home.join(".local/bin");
    fs::create_dir_all(&local_bin_dir).unwrap();
    let agy_path = local_bin_dir.join("agy");
    fs::write(
        &agy_path,
        r#"#!/usr/bin/env sh
if [ "$1" = "login" ] && [ "$2" = "--status" ]; then
  echo "Signed in as dev@example.test (Google OAuth)."
  exit 0
fi
if [ "$1" = "server" ] && [ "$2" = "status" ]; then
  echo "Status: inactive"
  exit 0
fi
if [ "$1" = "usage" ] && [ "$2" = "--json" ]; then
  cat <<'EOF'
{"conversation_id":"","status":"SUCCESS","duration_seconds":0,"num_turns":0,"command":{"name":"usage","data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.97,"reset_time":"2027-01-07T02:25:37Z"},{"id":"gemini-5h","name":"Five Hour Limit Remaining","window":"5h","remaining_fraction":0.93,"reset_time":"2026-12-31T07:25:37Z"}]},{"name":"Claude and GPT models","buckets":[{"id":"3p-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":1,"reset_time":"2027-01-04T08:12:33Z"},{"id":"3p-5h","name":"Five Hour Limit Remaining","window":"5h","remaining_fraction":1}]}]}}}
EOF
  exit 0
fi
exit 1
"#,
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&agy_path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    // Minimal system PATH that intentionally omits ~/.local/bin.
    let mut env_vars = BTreeMap::new();
    env_vars.insert("PATH".to_string(), "/usr/bin:/bin".to_string());
    let ctx = h.ctx_with(env_vars, "agy".to_string(), None);

    let health = dispatch_query(&ctx, json!({"action": "agy_health"}))
        .await
        .unwrap();
    assert_eq!(health["logged_in"], true);
    assert_eq!(health["account_label"], "dev@example.test");
    assert_eq!(health["server_status"]["state"], "not_running");

    let items = health["usage_items"].as_array().unwrap();
    assert_eq!(items.len(), 4);
    assert_eq!(items[0]["label"], "Gemini Models · Weekly");
    assert_eq!(items[0]["value"], "97% remaining");
    assert_eq!(items[1]["label"], "Gemini Models · 5h");
    assert_eq!(items[1]["value"], "93% remaining");
    assert_eq!(items[2]["label"], "Claude and GPT models · Weekly");
    assert_eq!(items[2]["value"], "100% remaining");
    assert_eq!(items[3]["label"], "Claude and GPT models · 5h");
    assert_eq!(items[3]["value"], "100% remaining");

    // Switching agy with `Status: inactive` should succeed directly without restarting.
    let token_a = r#"{"email":"a@example.test","sub":"sub-a","refresh_token":"1//a"}"#;
    let token_b = r#"{"email":"b@example.test","sub":"sub-b","refresh_token":"1//b"}"#;
    let token_path = h.write_file(".gemini/antigravity-cli/antigravity-oauth-token", token_a);
    let _pa = dispatch_query(
        &ctx,
        json!({"action": "capture_live", "cli": "agy", "name": "A", "bind_active": true}),
    )
    .await
    .unwrap();
    fs::write(&token_path, token_b).unwrap();
    let pb = dispatch_query(&ctx, json!({"action": "capture_live", "cli": "agy", "name": "B"}))
        .await
        .unwrap();
    fs::write(&token_path, token_a).unwrap();

    let applied = dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "id": pb["profile"]["id"]}),
    )
    .await
    .unwrap();
    assert_eq!(applied["agy_server_action"], "not_running_direct_switch");
    assert_eq!(fs::read_to_string(&token_path).unwrap(), token_b);

    // 2. When `agy` executable cannot be found anywhere, guidance must distinguish not-found from logged-out.
    let h_missing = TestHarness::new("reg-d05-agy-missing");
    let mut empty_path_env = BTreeMap::new();
    empty_path_env.insert("PATH".to_string(), "/nonexistent-dir-for-cli-switch-test".to_string());
    let ctx_missing = h_missing.ctx_with(empty_path_env, "agy".to_string(), None);
    let health_missing = dispatch_query(&ctx_missing, json!({"action": "agy_health"}))
        .await
        .unwrap();
    assert_eq!(health_missing["logged_in"], false);
    assert!(
        health_missing["login_guidance_zh"]
            .as_str()
            .unwrap()
            .contains("未在 PATH"),
        "Expected missing binary guidance in Chinese, got: {:?}",
        health_missing["login_guidance_zh"]
    );
    assert!(
        health_missing["login_guidance_en"]
            .as_str()
            .unwrap()
            .contains("Could not find 'agy'"),
        "Expected missing binary guidance in English, got: {:?}",
        health_missing["login_guidance_en"]
    );
}

#[tokio::test]
async fn regression_d06_precise_conflict_filtering_and_empty_claude_credentials() {
    let h = TestHarness::new("reg-d06-false-positives");

    // 1. Commented-only ~/.codex/env and non-conflicting ~/.claude/settings.local.json must NOT trigger conflicts.
    h.write_file(
        ".codex/env",
        "# export OPENAI_API_KEY=sk-old-commented\n# export OPENAI_BASE_URL=https://old.test\nOTHER_VAR=1\n",
    );
    h.write_file(
        ".claude/settings.local.json",
        r#"{"permissions":{"allow":["Bash(ls:*)"]},"outputStyle":"concise"}"#,
    );

    // 2. Logged-out empty shell ~/.claude/.credentials.json must NOT report unmanaged_credentials.
    h.write_file(
        ".claude/settings.json",
        r#"{"env":{"ANTHROPIC_BASE_URL":"https://relay.example.test","ANTHROPIC_AUTH_TOKEN":"sk-ant-live-123456"}}"#,
    );
    h.write_file(
        ".claude/.credentials.json",
        r#"{"claudeAiOauth":{"accessToken":"","refreshToken":"","expiresAt":0}}"#,
    );

    let ctx = h.ctx();
    let status = dispatch_query(&ctx, json!({"action": "status"}))
        .await
        .unwrap();
    let conflicts = status["conflicts"].as_array().unwrap();
    assert!(
        conflicts.is_empty(),
        "Expected zero conflicts for commented .codex/env and permissions-only settings.local.json, got: {conflicts:?}"
    );
    assert_eq!(status["live_summary"]["claude"]["unmanaged_credentials"], false);
    assert_eq!(status["live_summary"]["claude"]["detected_mode"], "api_relay");

    // 3. Adding an active OPENAI_BASE_URL in ~/.codex/env and ANTHROPIC_BASE_URL in settings.local.json MUST trigger conflicts.
    h.write_file(
        ".codex/env",
        "# commented\nexport OPENAI_BASE_URL=https://override.example.test\n",
    );
    h.write_file(
        ".claude/settings.local.json",
        r#"{"env":{"ANTHROPIC_BASE_URL":"https://override.example.test"},"permissions":{"allow":[]}}"#,
    );

    let status2 = dispatch_query(&ctx, json!({"action": "status"}))
        .await
        .unwrap();
    let sources: Vec<&str> = status2["conflicts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["source"].as_str().unwrap())
        .collect();
    assert!(sources.iter().any(|s| s.ends_with(".codex/env")));
    assert!(sources.iter().any(|s| s.ends_with("settings.local.json")));
}

#[tokio::test]
async fn regression_d07_agy_id_token_email_identity_and_legacy_fallback() {
    let h = TestHarness::new("reg-d07-agy-id-token-email");

    let token_a_initial = r#"{"token":{"access_token":"ya29.a0-old-access-token-111111","token_type":"Bearer","refresh_token":"1//0g-refresh-a-999999","expiry":"2026-12-31T06:00:00Z","expires_in":3599},"auth_method":"oauth","id_token_email":"user-a@example.com","writer_id":"writer-a"}"#;
    let token_a_rotated = r#"{"token":{"access_token":"ya29.a0-new-access-token-222222","token_type":"Bearer","refresh_token":"1//0g-refresh-a-999999","expiry":"2026-12-31T07:00:00Z","expires_in":3599},"auth_method":"oauth","id_token_email":"user-a@example.com","writer_id":"writer-a"}"#;
    let token_b = r#"{"token":{"access_token":"ya29.a0-user-b-access-333333","token_type":"Bearer","refresh_token":"1//0g-refresh-b-888888","expiry":"2026-12-31T08:00:00Z","expires_in":3599},"auth_method":"oauth","id_token_email":"user-b@example.com","writer_id":"writer-b"}"#;
    let token_c_unmanaged = r#"{"token":{"access_token":"ya29.a0-user-c-access-444444","token_type":"Bearer","refresh_token":"1//0g-refresh-c-777777","expiry":"2026-12-31T09:00:00Z","expires_in":3599},"auth_method":"oauth","id_token_email":"user-c@example.com","writer_id":"writer-c"}"#;

    let agy_script = h.home.join("fake-agy-d07.sh");
    fs::write(
        &agy_script,
        r#"#!/usr/bin/env sh
if [ "$1" = "server" ] && [ "$2" = "status" ]; then
  echo "Status: inactive"
  exit 0
fi
exit 0
"#,
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&agy_script, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let ctx = h.ctx_with(BTreeMap::new(), agy_script.to_string_lossy().to_string(), None);

    // 1. Capture profile A and B from real agy token structure.
    let token_path = h.write_file(".gemini/antigravity-cli/antigravity-oauth-token", token_b);
    let cap_b = dispatch_query(
        &ctx,
        json!({"action": "capture_live", "cli": "agy", "name": "agy-b", "bind_active": false}),
    )
    .await
    .unwrap();
    let id_b = cap_b["profile"]["id"].as_str().unwrap().to_string();
    assert_eq!(cap_b["profile"]["config"]["account_id"], "user-b@example.com");
    assert_eq!(cap_b["profile"]["config"]["account_label"], "user-b@example.com");

    fs::write(&token_path, token_a_initial).unwrap();
    let cap_a = dispatch_query(
        &ctx,
        json!({"action": "capture_live", "cli": "agy", "name": "agy-a", "bind_active": true}),
    )
    .await
    .unwrap();
    let id_a = cap_a["profile"]["id"].as_str().unwrap().to_string();
    assert_eq!(cap_a["profile"]["config"]["account_id"], "user-a@example.com");
    assert_eq!(cap_a["profile"]["config"]["account_label"], "user-a@example.com");

    // 2. Simulate a legacy stored profile A saved before `id_token_email` was parsed (account_id/label = null).
    let store_path = ctx.data_dir.join("store.json");
    let mut store_json: Value =
        serde_json::from_str(&fs::read_to_string(&store_path).unwrap()).unwrap();
    for p in store_json["profiles"].as_array_mut().unwrap() {
        if p["id"].as_str() == Some(id_a.as_str()) {
            p["config"]["account_id"] = Value::Null;
            p["config"]["account_label"] = Value::Null;
        }
    }
    fs::write(&store_path, serde_json::to_string_pretty(&store_json).unwrap()).unwrap();

    // 3. Simulate agy refreshing short-lived access_token & expiry on disk for the same account.
    fs::write(&token_path, token_a_rotated).unwrap();

    // status must NOT flag unmanaged_credentials, and list_profiles must surface resolved account_label.
    let status = dispatch_query(&ctx, json!({"action": "status"}))
        .await
        .unwrap();
    assert_eq!(status["live_summary"]["agy"]["unmanaged_credentials"], false);
    assert_eq!(
        status["live_summary"]["agy"]["account_label"],
        "user-a@example.com"
    );
    let status_serialized = serde_json::to_string(&status).unwrap();
    assert!(!status_serialized.contains("ya29.a0-new-access-token-222222"));
    assert!(!status_serialized.contains("1//0g-refresh-a-999999"));

    let listed = dispatch_query(&ctx, json!({"action": "list_profiles", "cli": "agy"}))
        .await
        .unwrap();
    let prof_a_view = listed["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"].as_str() == Some(id_a.as_str()))
        .unwrap();
    assert_eq!(prof_a_view["config"]["account_id"], "user-a@example.com");
    assert_eq!(prof_a_view["config"]["account_label"], "user-a@example.com");

    // Verify metadata keys (id_token_email / token_type) are NOT collected as secrets, while real tokens are.
    let loaded_store = airoom_plugin_cli_switch::store::load_store(&ctx).unwrap();
    let known_secrets = airoom_plugin_cli_switch::security::collect_known_secrets(&loaded_store);
    assert!(!known_secrets.iter().any(|s| s == "user-a@example.com"));
    assert!(!known_secrets.iter().any(|s| s == "Bearer"));
    assert!(known_secrets.iter().any(|s| s == "ya29.a0-old-access-token-111111"));
    assert!(known_secrets.iter().any(|s| s == "1//0g-refresh-a-999999"));

    // 4. Switching A -> B must Sync-Back rotated token into legacy profile A (and backfill account_id),
    //    and switching B -> A must restore the rotated token.
    let rev = status["revision"].as_u64().unwrap();
    let switched_b = dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "id": id_b, "revision": rev}),
    )
    .await
    .unwrap();
    assert_eq!(switched_b["synced_back_profile_id"], id_a);
    assert_eq!(switched_b["unmanaged_backed_up"], false);
    assert_eq!(fs::read_to_string(&token_path).unwrap(), token_b);

    // Sync-Back must also backfill account_id on the legacy profile in store.json.
    let updated_store = airoom_plugin_cli_switch::store::load_store(&ctx).unwrap();
    let updated_a = updated_store
        .profiles
        .iter()
        .find(|p| p.id == id_a)
        .unwrap();
    assert_eq!(
        updated_a.config.account_id.as_deref(),
        Some("user-a@example.com")
    );

    let rev2 = switched_b["revision"].as_u64().unwrap();
    let switched_a = dispatch_query(
        &ctx,
        json!({"action": "apply_profile", "id": id_a, "revision": rev2}),
    )
    .await
    .unwrap();
    assert_eq!(switched_a["unmanaged_backed_up"], false);
    assert_eq!(fs::read_to_string(&token_path).unwrap(), token_a_rotated);

    // 5. Replacing disk token with a DIFFERENT account must still be flagged as unmanaged_credentials.
    fs::write(&token_path, token_c_unmanaged).unwrap();
    let status_diff = dispatch_query(&ctx, json!({"action": "status"}))
        .await
        .unwrap();
    assert_eq!(
        status_diff["live_summary"]["agy"]["unmanaged_credentials"],
        true
    );
    assert_eq!(
        status_diff["live_summary"]["agy"]["account_label"],
        "user-c@example.com"
    );
}
