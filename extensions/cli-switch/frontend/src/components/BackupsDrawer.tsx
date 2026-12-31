import { useState } from 'react';
import { History, RotateCcw, ShieldAlert, X } from 'lucide-react';
import type { Dict, UiLang } from '../i18n';
import type { BackupView, CliKind } from '../types';

interface BackupsDrawerProps {
  cli: CliKind;
  lang: UiLang;
  backups: BackupView[];
  t: Dict;
  restoringId: string | null;
  onRestore: (backupId: string) => Promise<void>;
  onClose: () => void;
}

export function BackupsDrawer({
  cli,
  lang,
  backups,
  t,
  restoringId,
  onRestore,
  onClose,
}: BackupsDrawerProps) {
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const fmt = new Intl.DateTimeFormat(lang === 'zh' ? 'zh-CN' : 'en-US', {
    dateStyle: 'short',
    timeStyle: 'medium',
  });

  return (
    <div className="fixed inset-0 z-50 flex justify-end bg-slate-950/70">
      <aside className="w-full max-w-md h-full flex flex-col border-l border-slate-800 bg-slate-900 text-slate-200 shadow-2xl">
        <header className="flex items-center justify-between px-4 py-3 border-b border-slate-800">
          <div className="flex items-center gap-2">
            <History size={16} className="text-amber-300" />
            <h3 className="text-sm font-semibold">
              {t.backupsTitle} · {cli.toUpperCase()}
            </h3>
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

        <div className="px-4 py-2 border-b border-slate-800 bg-slate-950/50 text-[11px] text-slate-400">
          {t.backupsNote}
        </div>

        <div className="flex-1 overflow-y-auto p-3 space-y-2 text-xs">
          {!backups.length ? (
            <p className="py-10 px-3 text-center text-slate-400 leading-6">{t.backupsEmpty}</p>
          ) : (
            backups.map((b) => {
              const isConfirming = confirmId === b.id;
              const isRestoring = restoringId === b.id;
              let formattedTime = b.created_at;
              try {
                formattedTime = fmt.format(new Date(b.created_at));
              } catch {
                // fallback to ISO string
              }
              return (
                <article
                  key={b.id}
                  className="rounded-xl border border-slate-800 bg-slate-950/60 p-3 space-y-2"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="font-medium text-slate-100 break-words">{b.reason}</div>
                      <div className="mt-0.5 text-[11px] text-slate-500">
                        {formattedTime} · {b.source}
                      </div>
                    </div>
                    {b.unmanaged_detected && (
                      <span className="inline-flex items-center gap-1 shrink-0 rounded-full bg-amber-950/80 border border-amber-700/60 px-2 py-0.5 text-[10px] text-amber-200">
                        <ShieldAlert size={11} />
                        {t.unmanagedBadge}
                      </span>
                    )}
                  </div>

                  <div className="flex flex-wrap gap-1.5">
                    {b.files.map((f) => (
                      <span
                        key={f.relative_name}
                        className="rounded bg-slate-900 border border-slate-800 px-1.5 py-0.5 text-[10px] text-slate-400 font-mono"
                      >
                        {f.relative_name} ({f.existed ? f.sha256_prefix ?? 'ok' : 'absent'})
                      </span>
                    ))}
                  </div>

                  {isConfirming ? (
                    <div className="flex flex-wrap items-center justify-end gap-2 pt-1 border-t border-slate-800">
                      <span className="w-full text-[11px] text-amber-300">{t.restoreConfirm}</span>
                      <button
                        type="button"
                        disabled={isRestoring}
                        onClick={() => setConfirmId(null)}
                        className="rounded-lg px-2.5 py-1 text-xs text-slate-300 hover:bg-slate-800 cursor-pointer"
                      >
                        {t.cancel}
                      </button>
                      <button
                        type="button"
                        disabled={isRestoring}
                        onClick={() => {
                          void onRestore(b.id).finally(() => setConfirmId(null));
                        }}
                        className="inline-flex items-center gap-1 rounded-lg bg-amber-600 hover:bg-amber-500 px-2.5 py-1 text-xs font-medium text-white cursor-pointer disabled:opacity-50"
                      >
                        <RotateCcw size={12} />
                        {isRestoring ? t.restoring : t.restoreBtn}
                      </button>
                    </div>
                  ) : (
                    <div className="flex justify-end">
                      <button
                        type="button"
                        disabled={Boolean(restoringId)}
                        onClick={() => setConfirmId(b.id)}
                        className="inline-flex items-center gap-1 rounded-lg border border-slate-700 hover:border-amber-500 hover:text-amber-200 px-2.5 py-1 text-[11px] text-slate-300 cursor-pointer disabled:opacity-50"
                      >
                        <RotateCcw size={12} />
                        {t.restoreBtn}
                      </button>
                    </div>
                  )}
                </article>
              );
            })
          )}
        </div>
      </aside>
    </div>
  );
}
