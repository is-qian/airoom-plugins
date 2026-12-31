import { useState, type FormEvent } from 'react';
import { ShieldCheck, X } from 'lucide-react';
import type { Dict } from '../i18n';
import {
  buildCreatePayload,
  buildUpdatePayload,
  cleanErrorMessage,
  initialFormState,
  type ProfileFormState,
} from '../logic';
import type { CliKind, ProfileView } from '../types';

interface ProfileModalProps {
  cli: CliKind;
  profile: ProfileView | null;
  revision: number;
  t: Dict;
  onSubmit: (payload: Record<string, unknown>, isEdit: boolean) => Promise<void>;
  onClose: () => void;
}

const inputCls =
  'w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs text-slate-100 outline-none focus:border-blue-400';
const labelCls = 'block text-[11px] text-slate-400 mb-1';

export function ProfileModal({ cli, profile, revision, t, onSubmit, onClose }: ProfileModalProps) {
  const isEdit = Boolean(profile);
  const mode = profile?.mode ?? 'api_relay';
  const [form, setForm] = useState<ProfileFormState>(() => initialFormState(profile));
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');

  const patch = <K extends keyof ProfileFormState>(key: K, value: ProfileFormState[K]) => {
    setForm((prev) => ({ ...prev, [key]: value }));
  };

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (saving) return;
    setError('');
    setSaving(true);
    try {
      const payload = profile
        ? buildUpdatePayload(profile, form, revision)
        : buildCreatePayload(cli, form, revision);
      await onSubmit(payload, isEdit);
      onClose();
    } catch (err) {
      setError(cleanErrorMessage(err));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/75 p-3">
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="w-full max-w-md max-h-[88vh] flex flex-col rounded-xl border border-slate-700 bg-slate-900 text-slate-200 shadow-2xl"
      >
        <header className="flex items-center justify-between px-4 py-3 border-b border-slate-800">
          <h3 className="text-sm font-semibold">
            {isEdit ? `${t.editBtn} · ${profile?.name}` : `${t.newProfile} · ${cli.toUpperCase()}`}
          </h3>
          <button
            type="button"
            onClick={onClose}
            aria-label={t.close}
            className="p-1 rounded-lg text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
          >
            <X size={15} />
          </button>
        </header>

        <div className="p-4 space-y-3 overflow-y-auto text-xs">
          {mode === 'oauth_snapshot' && (
            <div className="flex items-start gap-2 rounded-lg border border-sky-800/70 bg-sky-950/40 px-3 py-2 text-[11px] text-sky-200">
              <ShieldCheck size={14} className="shrink-0 mt-0.5 text-sky-400" />
              <span>{t.oauthReadOnlyHint}</span>
            </div>
          )}

          <div>
            <label className={labelCls}>{t.fieldName} *</label>
            <input
              type="text"
              required
              maxLength={80}
              className={inputCls}
              value={form.name}
              onChange={(e) => patch('name', e.target.value)}
            />
          </div>

          {mode === 'api_relay' && cli === 'claude' && (
            <>
              <div>
                <label className={labelCls}>{t.fieldBaseUrl} *</label>
                <input
                  type="url"
                  required
                  placeholder="https://relay.example.com/anthropic"
                  className={inputCls}
                  value={form.base_url}
                  onChange={(e) => patch('base_url', e.target.value)}
                />
              </div>
              <div>
                <label className={labelCls}>{t.fieldAuthEnvKey}</label>
                <select
                  className={inputCls}
                  value={form.auth_env_key}
                  onChange={(e) =>
                    patch('auth_env_key', e.target.value as ProfileFormState['auth_env_key'])
                  }
                >
                  <option value="ANTHROPIC_AUTH_TOKEN">ANTHROPIC_AUTH_TOKEN</option>
                  <option value="ANTHROPIC_API_KEY">ANTHROPIC_API_KEY</option>
                </select>
              </div>
            </>
          )}

          {mode === 'api_relay' && cli === 'codex' && (
            <>
              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label className={labelCls}>{t.fieldProviderId} *</label>
                  <input
                    type="text"
                    required
                    placeholder="custom_relay"
                    className={inputCls}
                    value={form.provider_id}
                    onChange={(e) => patch('provider_id', e.target.value)}
                  />
                </div>
                <div>
                  <label className={labelCls}>{t.fieldProviderName}</label>
                  <input
                    type="text"
                    placeholder="Custom Relay"
                    className={inputCls}
                    value={form.provider_name}
                    onChange={(e) => patch('provider_name', e.target.value)}
                  />
                </div>
              </div>
              <div>
                <label className={labelCls}>{t.fieldBaseUrl} *</label>
                <input
                  type="url"
                  required
                  placeholder="https://api.relay.example.com/v1"
                  className={inputCls}
                  value={form.base_url}
                  onChange={(e) => patch('base_url', e.target.value)}
                />
              </div>
              <div>
                <label className={labelCls}>{t.fieldWireApi}</label>
                <input
                  type="text"
                  placeholder="responses"
                  className={inputCls}
                  value={form.wire_api}
                  onChange={(e) => patch('wire_api', e.target.value)}
                />
              </div>
            </>
          )}

          {mode === 'api_relay' && (
            <div className="rounded-lg border border-slate-800 bg-slate-950/60 p-3 space-y-2">
              {isEdit && (
                <label className="flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={form.keep_secret}
                    onChange={(e) => patch('keep_secret', e.target.checked)}
                    className="rounded border-slate-600"
                  />
                  <span>{t.fieldKeepSecret}</span>
                </label>
              )}
              {(!isEdit || !form.keep_secret) && (
                <div>
                  <label className={labelCls}>{t.fieldApiKey} *</label>
                  <input
                    type="password"
                    required
                    autoComplete="off"
                    placeholder="sk-..."
                    className={inputCls}
                    value={form.api_key}
                    onChange={(e) => patch('api_key', e.target.value)}
                  />
                </div>
              )}
            </div>
          )}

          <div>
            <label className={labelCls}>{t.fieldModel}</label>
            <input
              type="text"
              placeholder={
                cli === 'claude'
                  ? 'claude-sonnet-4-5'
                  : cli === 'codex'
                    ? 'gpt-5.2-codex'
                    : 'gemini-3-pro'
              }
              className={inputCls}
              value={form.model}
              onChange={(e) => patch('model', e.target.value)}
            />
          </div>

          {mode === 'api_relay' && cli === 'claude' && (
            <div className="grid grid-cols-2 gap-2">
              <div>
                <label className={labelCls}>{t.fieldHaikuModel}</label>
                <input
                  type="text"
                  className={inputCls}
                  value={form.haiku_model}
                  onChange={(e) => patch('haiku_model', e.target.value)}
                />
              </div>
              <div>
                <label className={labelCls}>{t.fieldSonnetModel}</label>
                <input
                  type="text"
                  className={inputCls}
                  value={form.sonnet_model}
                  onChange={(e) => patch('sonnet_model', e.target.value)}
                />
              </div>
              <div>
                <label className={labelCls}>{t.fieldOpusModel}</label>
                <input
                  type="text"
                  className={inputCls}
                  value={form.opus_model}
                  onChange={(e) => patch('opus_model', e.target.value)}
                />
              </div>
              <div>
                <label className={labelCls}>{t.fieldSmallFastModel}</label>
                <input
                  type="text"
                  className={inputCls}
                  value={form.small_fast_model}
                  onChange={(e) => patch('small_fast_model', e.target.value)}
                />
              </div>
            </div>
          )}

          {cli === 'codex' && (
            <div>
              <label className={labelCls}>{t.fieldReasoningEffort}</label>
              <input
                type="text"
                placeholder="low / medium / high"
                className={inputCls}
                value={form.model_reasoning_effort}
                onChange={(e) => patch('model_reasoning_effort', e.target.value)}
              />
            </div>
          )}

          {cli === 'agy' && (
            <div>
              <label className={labelCls}>{t.fieldAgyEffort}</label>
              <select
                className={inputCls}
                value={form.effort}
                onChange={(e) => patch('effort', e.target.value)}
              >
                <option value="">—</option>
                <option value="low">low</option>
                <option value="medium">medium</option>
                <option value="high">high</option>
                <option value="xhigh">xhigh</option>
                <option value="max">max</option>
              </select>
            </div>
          )}

          {mode === 'oauth_snapshot' && (
            <div>
              <label className={labelCls}>{t.fieldAccountLabel}</label>
              <input
                type="text"
                className={inputCls}
                value={form.account_label}
                onChange={(e) => patch('account_label', e.target.value)}
              />
            </div>
          )}

          {mode === 'api_relay' && (
            <div>
              <label className={labelCls}>{t.fieldProbeUrl}</label>
              <input
                type="url"
                placeholder="https://relay.example.com/health"
                className={inputCls}
                value={form.probe_url}
                onChange={(e) => patch('probe_url', e.target.value)}
              />
            </div>
          )}

          <div>
            <label className={labelCls}>{t.fieldNotes}</label>
            <textarea
              rows={2}
              className={inputCls}
              value={form.notes}
              onChange={(e) => patch('notes', e.target.value)}
            />
          </div>

          {error && (
            <p role="alert" className="rounded-lg border border-rose-800 bg-rose-950/50 px-3 py-2 text-rose-200 break-words">
              {error}
            </p>
          )}
        </div>

        <footer className="flex items-center justify-end gap-2 px-4 py-3 border-t border-slate-800">
          <button
            type="button"
            disabled={saving}
            onClick={onClose}
            className="rounded-lg px-3 py-1.5 text-xs text-slate-300 hover:bg-slate-800 cursor-pointer"
          >
            {t.cancel}
          </button>
          <button
            type="submit"
            disabled={saving}
            className="rounded-lg bg-blue-600 hover:bg-blue-500 px-3 py-1.5 text-xs font-medium text-white cursor-pointer disabled:opacity-50"
          >
            {saving ? t.saving : isEdit ? t.save : t.create}
          </button>
        </footer>
      </form>
    </div>
  );
}
