import assert from 'node:assert/strict';
import test from 'node:test';
import { getT, resolveLang } from '../src/i18n.ts';
import {
  ACTIVE_CLI_STORAGE_KEY,
  buildCreatePayload,
  buildUpdatePayload,
  extractErrorCode,
  filterConflicts,
  formatProbeBadge,
  initialFormState,
  readActiveCli,
  saveActiveCli,
  supportsApiRelay,
} from '../src/logic.ts';

test('i18n resolves zh and en languages cleanly', () => {
  assert.equal(resolveLang('zh-CN'), 'zh');
  assert.equal(resolveLang('zh'), 'zh');
  assert.equal(resolveLang('en-US'), 'en');
  assert.equal(resolveLang(undefined), 'en');
  assert.equal(getT('zh-CN').title, 'CLI 切换器');
  assert.equal(getT('en').title, 'CLI Switch');
});

test('supportsApiRelay disables third-party relay for agy', () => {
  assert.equal(supportsApiRelay('claude'), true);
  assert.equal(supportsApiRelay('codex'), true);
  assert.equal(supportsApiRelay('agy'), false);
});

test('update payload preserves keep_secret=true and omits api_key when editing non-secret fields', () => {
  const existing = {
    id: 'p-1',
    cli: 'claude',
    mode: 'api_relay',
    name: 'Relay A',
    config: { base_url: 'https://a.test', auth_env_key: 'ANTHROPIC_AUTH_TOKEN', model: 'claude-sonnet-4-5' },
    has_secret: true,
    secret_masked: 'sk-••••1234',
    is_active: false,
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  };

  const form = initialFormState(existing);
  assert.equal(form.keep_secret, true);
  form.name = 'Relay A Updated';
  const payload = buildUpdatePayload(existing, form, 7);
  assert.equal(payload.action, 'update_profile');
  assert.equal(payload.revision, 7);
  assert.equal(payload.keep_secret, true);
  assert.equal('api_key' in payload, false);
});

test('oauth update payload always forces keep_secret=true and omits api_key (Q8)', () => {
  const existing = {
    id: 'p-oauth',
    cli: 'agy',
    mode: 'oauth_snapshot',
    name: 'Work Google',
    config: { model: 'gemini-3-pro', effort: 'high', account_label: 'work@test' },
    has_secret: true,
    secret_masked: 'oauth#12345678',
    is_active: true,
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  };
  const form = initialFormState(existing);
  form.keep_secret = false;
  form.api_key = 'should-never-be-sent';
  const payload = buildUpdatePayload(existing, form, 3);
  assert.equal(payload.keep_secret, true);
  assert.equal('api_key' in payload, false);
});

test('create payload builds Codex relay config with revision', () => {
  const form = initialFormState(null);
  form.name = 'Codex Relay';
  form.provider_id = 'relay_1';
  form.base_url = 'https://codex.test/v1';
  form.api_key = 'sk-test-123456';
  const payload = buildCreatePayload('codex', form, 2);
  assert.equal(payload.action, 'create_profile');
  assert.equal(payload.cli, 'codex');
  assert.equal(payload.revision, 2);
  assert.equal(payload.config.provider_id, 'relay_1');
});

test('extractErrorCode, filterConflicts, and formatProbeBadge handle structured states', () => {
  assert.equal(extractErrorCode(new Error('[revision_conflict] Stale revision')), 'revision_conflict');
  assert.equal(extractErrorCode('[server_busy] active turns'), 'server_busy');
  assert.equal(extractErrorCode('plain error'), null);

  const conflicts = [
    { id: '1', cli: 'claude', kind: 'env', source: 'ANTHROPIC_BASE_URL', severity: 'high', detail_code: 'x', summary_en: '', summary_zh: '', suggestion_en: '', suggestion_zh: '' },
    { id: '2', cli: 'codex', kind: 'env', source: 'CODEX_HOME', severity: 'high', detail_code: 'x', summary_en: '', summary_zh: '', suggestion_en: '', suggestion_zh: '' },
  ];
  assert.equal(filterConflicts(conflicts, 'codex').length, 1);

  assert.equal(
    formatProbeBadge({ profile_id: '1', profile_name: 'a', url: 'http://x', authenticated: false, ok: true, status: 'ok', http_status: 200, latency_ms: 42 }),
    '200 · 42ms',
  );
  assert.equal(
    formatProbeBadge({ profile_id: '1', profile_name: 'a', url: 'http://x', authenticated: false, ok: false, status: 'timeout', latency_ms: 4001 }),
    'timeout · 4001ms',
  );
});

test('readActiveCli and saveActiveCli persist tab selection and ignore invalid or unavailable storage', () => {
  const original = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  const restore = () => {
    if (original) Object.defineProperty(globalThis, 'localStorage', original);
    else delete globalThis.localStorage;
  };

  try {
    const store = new Map();
    Object.defineProperty(globalThis, 'localStorage', {
      configurable: true,
      value: {
        getItem: (k) => (store.has(k) ? store.get(k) : null),
        setItem: (k, v) => store.set(k, String(v)),
      },
    });

    assert.equal(readActiveCli(), 'claude');

    saveActiveCli('agy');
    assert.equal(store.get(ACTIVE_CLI_STORAGE_KEY), 'agy');
    assert.equal(readActiveCli(), 'agy');

    saveActiveCli('codex');
    assert.equal(readActiveCli(), 'codex');

    store.set(ACTIVE_CLI_STORAGE_KEY, 'unknown-cli');
    assert.equal(readActiveCli(), 'claude');

    Object.defineProperty(globalThis, 'localStorage', {
      configurable: true,
      value: {
        getItem: () => {
          throw new Error('blocked');
        },
        setItem: () => {
          throw new Error('blocked');
        },
      },
    });
    assert.doesNotThrow(() => saveActiveCli('agy'));
    assert.equal(readActiveCli(), 'claude');
  } finally {
    restore();
  }
});
