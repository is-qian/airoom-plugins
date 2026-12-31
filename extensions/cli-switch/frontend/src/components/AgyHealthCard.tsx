import { Activity, AlertTriangle, CheckCircle2, RefreshCw, Terminal } from 'lucide-react';
import type { Dict, UiLang } from '../i18n';
import type { AgyHealthResponse } from '../types';

interface AgyHealthCardProps {
  health: AgyHealthResponse | null;
  loading: boolean;
  lang: UiLang;
  t: Dict;
  onCheck: () => void;
}

export function AgyHealthCard({ health, loading, lang, t, onCheck }: AgyHealthCardProps) {
  function serverLabel(state: string, activeTurns: number): string {
    if (state === 'not_running') return t.agyServerNotRunning;
    if (state === 'idle') return t.agyServerIdle;
    if (state === 'busy') return t.agyServerBusy(activeTurns);
    if (state === 'timeout') return t.agyServerTimeout;
    return t.agyServerUnknown;
  }

  return (
    <section className="rounded-xl border border-slate-800 bg-slate-900/70 p-3 space-y-2.5 text-xs">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 font-medium text-slate-100">
          <Activity size={14} className="text-sky-400" />
          <span>{t.agyHealthTitle}</span>
        </div>
        <button
          type="button"
          disabled={loading}
          onClick={onCheck}
          className="inline-flex items-center gap-1 rounded-lg border border-slate-700 hover:border-sky-500 px-2.5 py-1 text-[11px] text-slate-200 cursor-pointer disabled:opacity-50"
        >
          <RefreshCw size={12} className={loading ? 'animate-spin' : ''} />
          {loading ? t.agyChecking : t.agyCheckBtn}
        </button>
      </div>

      {health && (
        <div className="space-y-2">
          <div className="flex flex-wrap items-center gap-2">
            {health.logged_in ? (
              <span className="inline-flex items-center gap-1 rounded-full bg-emerald-950/80 border border-emerald-700/60 px-2 py-0.5 text-[11px] text-emerald-200">
                <CheckCircle2 size={12} />
                {t.agyLoggedIn}
                {health.account_label ? ` · ${health.account_label}` : ''}
              </span>
            ) : (
              <span className="inline-flex items-center gap-1 rounded-full bg-amber-950/80 border border-amber-700/60 px-2 py-0.5 text-[11px] text-amber-200">
                <AlertTriangle size={12} />
                {t.agyLoggedOut}
              </span>
            )}

            <span
              className={
                health.server_status.state === 'busy'
                  ? 'rounded-full bg-rose-950/80 border border-rose-700/60 px-2 py-0.5 text-[11px] text-rose-200'
                  : 'rounded-full bg-slate-800 border border-slate-700 px-2 py-0.5 text-[11px] text-slate-300'
              }
            >
              {t.agyServerStatus}:{' '}
              {serverLabel(health.server_status.state, health.server_status.active_turns)}
            </span>
          </div>

          {!health.logged_in && (
            <div className="flex items-start gap-2 rounded-lg border border-amber-800/60 bg-amber-950/40 px-3 py-2 text-[11px] text-amber-200">
              <Terminal size={14} className="shrink-0 mt-0.5" />
              <span>{lang === 'zh' ? health.login_guidance_zh : health.login_guidance_en}</span>
            </div>
          )}

          {health.usage_error && (
            <p className="rounded-lg border border-rose-800/60 bg-rose-950/40 px-2.5 py-1.5 text-[11px] text-rose-200 break-words">
              {health.usage_error}
            </p>
          )}

          {health.logged_in && health.usage_items.length > 0 && (
            <div className="space-y-1.5 pt-1 border-t border-slate-800">
              <div className="text-[11px] font-medium text-slate-400">
                {t.agyQuotaTitle}
                {health.usage_summary ? ` · ${health.usage_summary}` : ''}
              </div>
              <div className="space-y-1.5">
                {health.usage_items.map((item, idx) => (
                  <div key={`${item.label}-${idx}`} className="space-y-1">
                    <div className="flex items-center justify-between text-[11px]">
                      <span className="text-slate-300 truncate">{item.label}</span>
                      <span className="text-slate-400 font-mono">{item.value}</span>
                    </div>
                    {typeof item.percent_used === 'number' && (
                      <div className="h-1.5 w-full rounded-full bg-slate-800 overflow-hidden">
                        <div
                          className="h-full rounded-full bg-sky-500"
                          style={{ width: `${Math.min(100, Math.max(0, item.percent_used))}%` }}
                        />
                      </div>
                    )}
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
