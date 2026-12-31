import type {
  AuthMode,
  CliKind,
  ConflictItem,
  ProfileConfig,
  ProfileView,
  ProbeResult,
} from './types';

export const CLI_ORDER: CliKind[] = ['claude', 'codex', 'agy'];

export const ACTIVE_CLI_STORAGE_KEY = 'airoom:cli-switch:active-cli';

export function isCliKind(value: unknown): value is CliKind {
  return value === 'claude' || value === 'codex' || value === 'agy';
}

export function readActiveCli(): CliKind {
  try {
    const saved = globalThis.localStorage?.getItem(ACTIVE_CLI_STORAGE_KEY);
    if (isCliKind(saved)) return saved;
  } catch {
    // Ignore storage access errors in restricted environments.
  }
  return 'claude';
}

export function saveActiveCli(cli: CliKind): void {
  try {
    globalThis.localStorage?.setItem(ACTIVE_CLI_STORAGE_KEY, cli);
  } catch {
    // Ignore storage access errors in restricted environments.
  }
}

export function supportsApiRelay(cli: CliKind): boolean {
  return cli === 'claude' || cli === 'codex';
}

export function extractErrorCode(err: unknown): string | null {
  const msg = String(err ?? '');
  const match = msg.match(/\[([a-z0-9_]+)\]/i);
  return match ? match[1] : null;
}

export function cleanErrorMessage(err: unknown): string {
  const msg = err instanceof Error ? err.message : String(err ?? '');
  return msg.replace(/^Error:\s*/i, '').trim();
}

export interface ProfileFormState {
  name: string;
  notes: string;
  base_url: string;
  probe_url: string;
  auth_env_key: 'ANTHROPIC_AUTH_TOKEN' | 'ANTHROPIC_API_KEY';
  provider_id: string;
  provider_name: string;
  wire_api: string;
  model: string;
  haiku_model: string;
  sonnet_model: string;
  opus_model: string;
  small_fast_model: string;
  model_reasoning_effort: string;
  effort: string;
  account_label: string;
  keep_secret: boolean;
  api_key: string;
}

export function initialFormState(profile?: ProfileView | null): ProfileFormState {
  const c = profile?.config ?? {};
  return {
    name: profile?.name ?? '',
    notes: profile?.notes ?? '',
    base_url: c.base_url ?? '',
    probe_url: c.probe_url ?? '',
    auth_env_key: c.auth_env_key ?? 'ANTHROPIC_AUTH_TOKEN',
    provider_id: c.provider_id ?? '',
    provider_name: c.provider_name ?? '',
    wire_api: c.wire_api ?? 'responses',
    model: c.model ?? '',
    haiku_model: c.haiku_model ?? '',
    sonnet_model: c.sonnet_model ?? '',
    opus_model: c.opus_model ?? '',
    small_fast_model: c.small_fast_model ?? '',
    model_reasoning_effort: c.model_reasoning_effort ?? '',
    effort: c.effort ?? '',
    account_label: c.account_label ?? '',
    keep_secret: Boolean(profile),
    api_key: '',
  };
}

function optTrim(val: string): string | undefined {
  const t = val.trim();
  return t ? t : undefined;
}

export function buildProfileConfig(
  cli: CliKind,
  mode: AuthMode,
  form: ProfileFormState,
): ProfileConfig {
  if (mode === 'oauth_snapshot') {
    return {
      model: optTrim(form.model),
      effort: cli === 'agy' ? optTrim(form.effort) : undefined,
      model_reasoning_effort: cli === 'codex' ? optTrim(form.model_reasoning_effort) : undefined,
      account_label: optTrim(form.account_label),
    };
  }

  if (cli === 'claude') {
    return {
      base_url: optTrim(form.base_url),
      probe_url: optTrim(form.probe_url),
      auth_env_key: form.auth_env_key,
      model: optTrim(form.model),
      haiku_model: optTrim(form.haiku_model),
      sonnet_model: optTrim(form.sonnet_model),
      opus_model: optTrim(form.opus_model),
      small_fast_model: optTrim(form.small_fast_model),
    };
  }

  return {
    provider_id: optTrim(form.provider_id),
    provider_name: optTrim(form.provider_name),
    base_url: optTrim(form.base_url),
    probe_url: optTrim(form.probe_url),
    wire_api: optTrim(form.wire_api),
    model: optTrim(form.model),
    model_reasoning_effort: optTrim(form.model_reasoning_effort),
  };
}

export function buildCreatePayload(
  cli: CliKind,
  form: ProfileFormState,
  revision: number,
): Record<string, unknown> {
  return {
    action: 'create_profile',
    revision,
    cli,
    mode: 'api_relay',
    name: form.name.trim(),
    notes: optTrim(form.notes),
    config: buildProfileConfig(cli, 'api_relay', form),
    api_key: form.api_key.trim(),
  };
}

export function buildUpdatePayload(
  profile: ProfileView,
  form: ProfileFormState,
  revision: number,
): Record<string, unknown> {
  const payload: Record<string, unknown> = {
    action: 'update_profile',
    revision,
    id: profile.id,
    name: form.name.trim(),
    notes: form.notes.trim(),
    config: buildProfileConfig(profile.cli, profile.mode, form),
    keep_secret: profile.mode === 'oauth_snapshot' ? true : form.keep_secret,
  };
  if (profile.mode === 'api_relay' && !form.keep_secret) {
    payload.api_key = form.api_key.trim();
  }
  return payload;
}

export function filterConflicts(conflicts: ConflictItem[], cli: CliKind): ConflictItem[] {
  return conflicts.filter((c) => c.cli === cli);
}

export function formatProbeBadge(result: ProbeResult): string {
  if (result.ok) {
    return `${result.http_status ?? 200} · ${result.latency_ms}ms`;
  }
  if (result.http_status) {
    return `HTTP ${result.http_status} · ${result.latency_ms}ms`;
  }
  return `${result.status} · ${result.latency_ms}ms`;
}
