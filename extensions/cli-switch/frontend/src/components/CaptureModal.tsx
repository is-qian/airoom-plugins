import { useState, type FormEvent } from 'react';
import { Download, X } from 'lucide-react';
import type { Dict } from '../i18n';
import { cleanErrorMessage, supportsApiRelay } from '../logic';
import type { AuthMode, CliKind } from '../types';

interface CaptureModalProps {
  cli: CliKind;
  t: Dict;
  onCapture: (name: string, opts: { notes?: string; mode?: AuthMode; bind_active: boolean }) => Promise<void>;
  onClose: () => void;
}

const inputCls =
  'w-full rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs text-slate-100 outline-none focus:border-blue-400';

export function CaptureModal({ cli, t, onCapture, onClose }: CaptureModalProps) {
  const [name, setName] = useState('');
  const [notes, setNotes] = useState('');
  const [mode, setMode] = useState<'' | AuthMode>(cli === 'agy' ? 'oauth_snapshot' : '');
  const [bindActive, setBindActive] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (saving) return;
    setError('');
    setSaving(true);
    try {
      await onCapture(name.trim(), {
        notes: notes.trim() || undefined,
        mode: mode || undefined,
        bind_active: bindActive,
      });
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
        className="w-full max-w-sm rounded-xl border border-slate-700 bg-slate-900 text-slate-200 shadow-2xl"
      >
        <header className="flex items-center justify-between px-4 py-3 border-b border-slate-800">
          <div className="flex items-center gap-2">
            <Download size={15} className="text-emerald-400" />
            <h3 className="text-sm font-semibold">{t.captureLive} · {cli.toUpperCase()}</h3>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t.close}
            className="p-1 rounded-lg text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
          >
            <X size={15} />
          </button>
        </header>

        <div className="p-4 space-y-3 text-xs">
          <div>
            <label className="block text-[11px] text-slate-400 mb-1">{t.fieldName} *</label>
            <input
              type="text"
              required
              maxLength={80}
              placeholder={cli === 'agy' ? 'Google Work Account' : 'Current Login'}
              className={inputCls}
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </div>

          {supportsApiRelay(cli) && (
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">{t.fieldCaptureMode}</label>
              <select
                className={inputCls}
                value={mode}
                onChange={(e) => setMode(e.target.value as '' | AuthMode)}
              >
                <option value="">{t.captureModeAuto}</option>
                <option value="api_relay">{t.modeApiRelay}</option>
                <option value="oauth_snapshot">{t.modeOauth}</option>
              </select>
            </div>
          )}

          <div>
            <label className="block text-[11px] text-slate-400 mb-1">{t.fieldNotes}</label>
            <input
              type="text"
              className={inputCls}
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
            />
          </div>

          <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
            <input
              type="checkbox"
              checked={bindActive}
              onChange={(e) => setBindActive(e.target.checked)}
              className="rounded border-slate-600"
            />
            <span>{t.captureBindActive}</span>
          </label>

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
            className="rounded-lg bg-emerald-600 hover:bg-emerald-500 px-3 py-1.5 text-xs font-medium text-white cursor-pointer disabled:opacity-50"
          >
            {saving ? t.capturing : t.capture}
          </button>
        </footer>
      </form>
    </div>
  );
}
