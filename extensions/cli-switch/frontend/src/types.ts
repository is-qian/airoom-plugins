export type CliKind = 'claude' | 'codex' | 'agy';
export type AuthMode = 'api_relay' | 'oauth_snapshot';
export type ClaudeAuthEnvKey = 'ANTHROPIC_AUTH_TOKEN' | 'ANTHROPIC_API_KEY';

export interface ProfileConfig {
  base_url?: string;
  auth_env_key?: ClaudeAuthEnvKey;
  provider_id?: string;
  provider_name?: string;
  wire_api?: string;
  env_key?: string;
  model?: string;
  haiku_model?: string;
  sonnet_model?: string;
  opus_model?: string;
  small_fast_model?: string;
  model_reasoning_effort?: string;
  effort?: string;
  probe_url?: string;
  extra_env?: Record<string, string>;
  account_id?: string;
  account_label?: string;
  credential_fingerprint?: string;
}

export interface ProfileView {
  id: string;
  cli: CliKind;
  mode: AuthMode;
  name: string;
  notes?: string;
  config: ProfileConfig;
  has_secret: boolean;
  secret_masked?: string;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface ActiveBindings {
  claude: string | null;
  codex: string | null;
  agy: string | null;
}

export interface LiveCliSummary {
  cli: CliKind;
  detected_mode: AuthMode | null;
  config_dir: string;
  config_valid: boolean;
  config_error?: string;
  base_url?: string;
  provider_id?: string;
  model?: string;
  effort?: string;
  account_label?: string;
  credential_fingerprint?: string;
  has_credentials: boolean;
  unmanaged_credentials: boolean;
}

export interface ConflictItem {
  id: string;
  cli: CliKind;
  kind: 'env' | 'file' | string;
  source: string;
  severity: 'high' | 'medium' | string;
  detail_code: string;
  summary_en: string;
  summary_zh: string;
  suggestion_en: string;
  suggestion_zh: string;
}

export interface PendingTransaction {
  id: string;
  cli: CliKind;
  action: string;
  backup_id: string;
  started_at: string;
  target_profile_id?: string;
}

export interface StatusResponse {
  revision: number;
  active_profiles: ActiveBindings;
  live_summary: Record<CliKind, LiveCliSummary>;
  conflicts: ConflictItem[];
  pending_transaction?: PendingTransaction | null;
  profile_counts: Record<CliKind, number>;
  backup_counts: Record<CliKind, number>;
}

export interface ListProfilesResponse {
  revision: number;
  active_profiles: ActiveBindings;
  profiles: ProfileView[];
}

export interface BackupFileSummary {
  relative_name: string;
  existed: boolean;
  sha256_prefix?: string;
}

export interface BackupView {
  id: string;
  cli: CliKind;
  created_at: string;
  source: string;
  reason: string;
  previous_active_profile_id?: string;
  target_profile_id?: string;
  unmanaged_detected: boolean;
  file_count: number;
  files: BackupFileSummary[];
}

export interface ListBackupsResponse {
  revision: number;
  backups: BackupView[];
}

export interface ApplyProfileResponse {
  revision: number;
  cli: CliKind;
  profile_id: string;
  backup_id: string;
  synced_back_profile_id?: string | null;
  unmanaged_backed_up: boolean;
  agy_server_action?: string | null;
  conflicts: ConflictItem[];
}

export interface RestoreBackupResponse {
  revision: number;
  cli: CliKind;
  restored_backup_id: string;
  rollback_backup_id: string;
  active_profile_id?: string | null;
  agy_server_action?: string | null;
}

export interface ProbeResult {
  profile_id: string;
  profile_name: string;
  url: string;
  authenticated: boolean;
  ok: boolean;
  status: string;
  http_status?: number;
  latency_ms: number;
  error?: string;
}

export interface ProbeBatchResponse {
  cli: CliKind;
  authenticated: boolean;
  total_duration_ms: number;
  timed_out: boolean;
  results: ProbeResult[];
}

export interface AgyServerStatus {
  state: 'not_running' | 'idle' | 'busy' | 'timeout' | 'unknown' | string;
  active_turns: number;
  summary: string;
}

export interface AgyUsageItem {
  label: string;
  value: string;
  percent_used?: number;
  reset_at?: string;
}

export interface AgyHealthResponse {
  logged_in: boolean;
  account_label?: string;
  login_guidance_en?: string;
  login_guidance_zh?: string;
  server_status: AgyServerStatus;
  usage_summary?: string;
  usage_items: AgyUsageItem[];
  usage_error?: string;
}

export interface PanelUpdatedEvent {
  cli: CliKind;
  action: string;
  revision: number;
}
