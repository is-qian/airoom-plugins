use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

pub const MAX_BACKUPS_PER_CLI: usize = 20;
pub const STORE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliKind {
    Claude,
    Codex,
    Agy,
}

impl CliKind {
    pub const ALL: [CliKind; 3] = [CliKind::Claude, CliKind::Codex, CliKind::Agy];

    pub fn as_str(&self) -> &'static str {
        match self {
            CliKind::Claude => "claude",
            CliKind::Codex => "codex",
            CliKind::Agy => "agy",
        }
    }

    pub fn supports_api_relay(&self) -> bool {
        matches!(self, CliKind::Claude | CliKind::Codex)
    }
}

impl fmt::Display for CliKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    ApiRelay,
    OauthSnapshot,
}

impl AuthMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            AuthMode::ApiRelay => "api_relay",
            AuthMode::OauthSnapshot => "oauth_snapshot",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ClaudeAuthEnvKey {
    #[default]
    AnthropicAuthToken,
    AnthropicApiKey,
}

impl ClaudeAuthEnvKey {
    pub fn env_name(&self) -> &'static str {
        match self {
            ClaudeAuthEnvKey::AnthropicAuthToken => "ANTHROPIC_AUTH_TOKEN",
            ClaudeAuthEnvKey::AnthropicApiKey => "ANTHROPIC_API_KEY",
        }
    }

    pub fn other_env_name(&self) -> &'static str {
        match self {
            ClaudeAuthEnvKey::AnthropicAuthToken => "ANTHROPIC_API_KEY",
            ClaudeAuthEnvKey::AnthropicApiKey => "ANTHROPIC_AUTH_TOKEN",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_env_key: Option<ClaudeAuthEnvKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wire_api: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haiku_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sonnet_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opus_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small_fast_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probe_url: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_fingerprint: Option<String>,
}

/// Stored secrets persisted ONLY inside ~/.airoom/plugin-data/cli-switch/store.json (0600).
/// NEVER serialized into any RPC response, error, or panel event.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StoredSecret {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth_raw: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredProfile {
    pub id: String,
    pub cli: CliKind,
    pub mode: AuthMode,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default)]
    pub config: ProfileConfig,
    #[serde(default)]
    pub secret: StoredSecret,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileView {
    pub id: String,
    pub cli: CliKind,
    pub mode: AuthMode,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    pub config: ProfileConfig,
    pub has_secret: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret_masked: Option<String>,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveBindings {
    #[serde(default)]
    pub claude: Option<String>,
    #[serde(default)]
    pub codex: Option<String>,
    #[serde(default)]
    pub agy: Option<String>,
}

impl ActiveBindings {
    pub fn get(&self, cli: CliKind) -> Option<&str> {
        match cli {
            CliKind::Claude => self.claude.as_deref(),
            CliKind::Codex => self.codex.as_deref(),
            CliKind::Agy => self.agy.as_deref(),
        }
    }

    pub fn set(&mut self, cli: CliKind, id: Option<String>) {
        match cli {
            CliKind::Claude => self.claude = id,
            CliKind::Codex => self.codex = id,
            CliKind::Agy => self.agy = id,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingTransaction {
    pub id: String,
    pub cli: CliKind,
    pub action: String,
    pub backup_id: String,
    pub started_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_profile_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreData {
    pub schema_version: u32,
    pub revision: u64,
    #[serde(default)]
    pub active_profiles: ActiveBindings,
    #[serde(default)]
    pub profiles: Vec<StoredProfile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_transaction: Option<PendingTransaction>,
}

impl Default for StoreData {
    fn default() -> Self {
        Self {
            schema_version: STORE_SCHEMA_VERSION,
            revision: 0,
            active_profiles: ActiveBindings::default(),
            profiles: Vec::new(),
            pending_transaction: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupFileEntry {
    pub relative_name: String,
    pub existed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_base64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupSnapshot {
    pub id: String,
    pub cli: CliKind,
    pub created_at: String,
    pub source: String,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_active_profile_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_profile_id: Option<String>,
    #[serde(default)]
    pub unmanaged_detected: bool,
    pub files: Vec<BackupFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupFileSummary {
    pub relative_name: String,
    pub existed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256_prefix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupView {
    pub id: String,
    pub cli: CliKind,
    pub created_at: String,
    pub source: String,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_active_profile_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_profile_id: Option<String>,
    pub unmanaged_detected: bool,
    pub file_count: usize,
    pub files: Vec<BackupFileSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveCliSummary {
    pub cli: CliKind,
    pub detected_mode: Option<AuthMode>,
    pub config_dir: String,
    pub config_valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credential_fingerprint: Option<String>,
    pub has_credentials: bool,
    pub unmanaged_credentials: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictItem {
    pub id: String,
    pub cli: CliKind,
    pub kind: String,
    pub source: String,
    pub severity: String,
    pub detail_code: String,
    pub summary_en: String,
    pub summary_zh: String,
    pub suggestion_en: String,
    pub suggestion_zh: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeResult {
    pub profile_id: String,
    pub profile_name: String,
    pub url: String,
    pub authenticated: bool,
    pub ok: bool,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<u16>,
    pub latency_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgyServerStatus {
    pub state: String,
    pub active_turns: u32,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgyUsageItem {
    pub label: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent_used: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgyHealthResponse {
    pub logged_in: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login_guidance_en: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login_guidance_zh: Option<String>,
    pub server_status: AgyServerStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage_summary: Option<String>,
    #[serde(default)]
    pub usage_items: Vec<AgyUsageItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage_error: Option<String>,
}

pub type PanelEventEmitter = Arc<dyn Fn(&str, Value) + Send + Sync>;

#[derive(Clone)]
pub struct RuntimeContext {
    pub data_dir: PathBuf,
    pub home_dir: PathBuf,
    pub agy_bin: String,
    pub env_vars: BTreeMap<String, String>,
    pub workspace_dir: Option<PathBuf>,
    pub event_emitter: Option<PanelEventEmitter>,
}

impl RuntimeContext {
    /// Lazily resolves runtime paths from the current OS environment.
    /// NEVER called during startup or `hello` handshake.
    pub fn from_system_env(workspace_dir: Option<PathBuf>) -> Result<Self, AppError> {
        let env_vars: BTreeMap<String, String> = std::env::vars().collect();
        let home_dir = env_vars
            .get("CLI_SWITCH_HOME")
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(dirs::home_dir)
            .ok_or_else(|| AppError::new("io_error", "Cannot determine user home directory"))?;

        let data_dir = env_vars
            .get("CLI_SWITCH_DATA_DIR")
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir.join(".airoom/plugin-data/cli-switch"));

        let agy_bin = env_vars
            .get("CLI_SWITCH_AGY_BIN")
            .filter(|s| !s.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| "agy".to_string());

        let event_emitter: PanelEventEmitter = Arc::new(|name, data| {
            let _ = airoom_plugin_sdk::panel_event(name, data);
        });

        Ok(Self {
            data_dir,
            home_dir,
            agy_bin,
            env_vars,
            workspace_dir,
            event_emitter: Some(event_emitter),
        })
    }

    pub fn claude_dir(&self) -> PathBuf {
        self.home_dir.join(".claude")
    }

    pub fn codex_dir(&self) -> PathBuf {
        self.home_dir.join(".codex")
    }

    pub fn agy_dir(&self) -> PathBuf {
        self.home_dir.join(".gemini/antigravity-cli")
    }

    pub fn emit_panel_event(&self, name: &str, data: Value) {
        if let Some(emitter) = &self.event_emitter {
            emitter(name, data);
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppError {
    pub code: &'static str,
    pub message: String,
}

impl AppError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn invalid(msg: impl Into<String>) -> Self {
        Self::new("invalid_input", msg)
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::new("not_found", msg)
    }

    pub fn revision_conflict(expected: u64, current: u64) -> Self {
        Self::new(
            "revision_conflict",
            format!(
                "Stale revision {expected}; current store revision is {current}. Refresh and retry."
            ),
        )
    }

    pub fn corrupted(path: &std::path::Path, detail: impl Into<String>) -> Self {
        Self::new(
            "config_corrupted",
            format!(
                "Native configuration {} has invalid syntax ({}). Fix the file manually before switching; the original file was left untouched.",
                path.display(),
                detail.into()
            ),
        )
    }

    pub fn to_sdk_error(&self, known_secrets: &[String]) -> airoom_plugin_sdk::error::AiRoomError {
        let safe_msg = crate::security::redact_sensitive(&self.message, known_secrets);
        airoom_plugin_sdk::error::AiRoomError::Other(format!("[{}] {}", self.code, safe_msg))
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}
