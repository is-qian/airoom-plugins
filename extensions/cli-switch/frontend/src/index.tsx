import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeftRight,
  CheckCircle2,
  Copy,
  Download,
  Gauge,
  History,
  KeyRound,
  Languages,
  Pencil,
  Plus,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  Unlink,
} from 'lucide-react';
import type { PanelProps, WorkspaceExtension } from '@airoom/sdk/workspace';
import { createClient } from './api';
import { AgyHealthCard } from './components/AgyHealthCard';
import { BackupsDrawer } from './components/BackupsDrawer';
import { CaptureModal } from './components/CaptureModal';
import { ProfileModal } from './components/ProfileModal';
import { getT, resolveLang, type UiLang } from './i18n';
import {
  CLI_ORDER,
  cleanErrorMessage,
  extractErrorCode,
  filterConflicts,
  formatProbeBadge,
  readActiveCli,
  saveActiveCli,
  supportsApiRelay,
} from './logic';
import type {
  AgyHealthResponse,
  AuthMode,
  BackupView,
  CliKind,
  PanelUpdatedEvent,
  ProbeResult,
  ProfileView,
  StatusResponse,
} from './types';

export function workspaceExtension(lang: string): WorkspaceExtension {
  const t = getT(lang);
  return {
    title: t.title,
    description: t.description,
    Icon: ArrowLeftRight,
    fullHeight: true,
  };
}

const iconBtn =
  'p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer disabled:opacity-40 disabled:cursor-default';

export function Panel({ lang, query, session, workspacePath, refresh }: PanelProps) {
  const [uiLang, setUiLang] = useState<UiLang>(() => resolveLang(lang));
  const [activeCli, setActiveCli] = useState<CliKind>(() => readActiveCli());
  const [status, setStatus] = useState<StatusResponse | null>(null);
  const [profiles, setProfiles] = useState<ProfileView[]>([]);
  const [backups, setBackups] = useState<BackupView[]>([]);
  const [revision, setRevision] = useState<number>(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');

  const [switchingId, setSwitchingId] = useState<string | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [restoringId, setRestoringId] = useState<string | null>(null);

  const [editorState, setEditorState] = useState<{ open: boolean; profile: ProfileView | null }>({
    open: false,
    profile: null,
  });
  const [captureOpen, setCaptureOpen] = useState(false);
  const [backupsOpen, setBackupsOpen] = useState(false);

  const [authProbe, setAuthProbe] = useState(false);
  const [probing, setProbing] = useState(false);
  const [probeMap, setProbeMap] = useState<Record<string, ProbeResult>>({});

  const [agyHealth, setAgyHealth] = useState<AgyHealthResponse | null>(null);
  const [agyChecking, setAgyChecking] = useState(false);

  const mountedRef = useRef(true);
  const t = getT(uiLang);

  useEffect(() => {
    setUiLang(resolveLang(lang));
  }, [lang]);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const client = useMemo(
    () =>
      createClient(
        (params) =>
          session?.request ? session.request('query', params) : query(params),
        workspacePath || undefined,
      ),
    [query, session, workspacePath],
  );

  const reloadAll = useCallback(async () => {
    setLoading(true);
    try {
      const [st, profs, bks] = await Promise.all([
        client.status(),
        client.listProfiles(),
        client.listBackups(),
      ]);
      if (!mountedRef.current) return;
      setStatus(st);
      setProfiles(profs.profiles);
      setBackups(bks.backups);
      setRevision(st.revision);
      setError('');
    } catch (err) {
      if (mountedRef.current) {
        setError(cleanErrorMessage(err));
      }
    } finally {
      if (mountedRef.current) {
        setLoading(false);
      }
    }
  }, [client]);

  useEffect(() => {
    void reloadAll();
  }, [reloadAll, refresh]);

  // Subscribe to backend `panel_event("updated", ...)` and host `reconnect` events (AC16).
  useEffect(() => {
    if (!session?.subscribe) return;
    const unsubUpdated = session.subscribe<PanelUpdatedEvent>('plugin:updated', () => {
      void reloadAll();
    });
    const unsubReconnect = session.subscribe('reconnect', () => {
      void reloadAll();
    });
    return () => {
      unsubUpdated();
      unsubReconnect();
    };
  }, [session, reloadAll]);

  const handleActionError = useCallback(
    async (err: unknown) => {
      const code = extractErrorCode(err);
      if (code === 'revision_conflict') {
        setError(t.revisionConflictHint);
        await reloadAll();
        return;
      }
      setError(cleanErrorMessage(err));
    },
    [reloadAll, t.revisionConflictHint],
  );

  const cliProfiles = useMemo(
    () => profiles.filter((p) => p.cli === activeCli),
    [profiles, activeCli],
  );
  const cliBackups = useMemo(
    () => backups.filter((b) => b.cli === activeCli),
    [backups, activeCli],
  );
  const cliConflicts = useMemo(
    () => filterConflicts(status?.conflicts ?? [], activeCli),
    [status, activeCli],
  );
  const live = status?.live_summary?.[activeCli] ?? null;
  const activeProfile = cliProfiles.find((p) => p.is_active) ?? null;

  async function handleSaveProfile(payload: Record<string, unknown>, isEdit: boolean) {
    setNotice('');
    try {
      if (isEdit) {
        await client.updateProfile(payload);
      } else {
        await client.createProfile(payload);
      }
      await reloadAll();
    } catch (err) {
      if (extractErrorCode(err) === 'revision_conflict') {
        await reloadAll();
      }
      throw err;
    }
  }

  async function handleCapture(
    name: string,
    opts: { notes?: string; mode?: AuthMode; bind_active: boolean },
  ) {
    setNotice('');
    try {
      await client.captureLive(activeCli, name, revision, opts);
      await reloadAll();
    } catch (err) {
      if (extractErrorCode(err) === 'revision_conflict') {
        await reloadAll();
      }
      throw err;
    }
  }

  async function handleSwitch(profile: ProfileView) {
    if (switchingId) return;
    setError('');
    setNotice('');
    setSwitchingId(profile.id);
    try {
      const res = await client.applyProfile(profile.id, revision);
      const notes = [t.switchSuccess(profile.name)];
      if (res.synced_back_profile_id) notes.push(t.syncBackNotice);
      if (res.unmanaged_backed_up) notes.push(t.unmanagedNotice);
      setNotice(notes.join(' '));
      await reloadAll();
    } catch (err) {
      await handleActionError(err);
    } finally {
      if (mountedRef.current) setSwitchingId(null);
    }
  }

  async function handleDuplicate(profile: ProfileView) {
    setError('');
    setNotice('');
    try {
      await client.duplicateProfile(profile.id, revision);
      await reloadAll();
    } catch (err) {
      await handleActionError(err);
    }
  }

  async function handleDelete(profile: ProfileView) {
    if (deletingId) return;
    setError('');
    setNotice('');
    setDeletingId(profile.id);
    try {
      await client.deleteProfile(profile.id, revision);
      setConfirmDeleteId(null);
      await reloadAll();
    } catch (err) {
      await handleActionError(err);
    } finally {
      if (mountedRef.current) setDeletingId(null);
    }
  }

  async function handleUnbind() {
    setError('');
    setNotice('');
    try {
      await client.unbindProfile(activeCli, revision);
      await reloadAll();
    } catch (err) {
      await handleActionError(err);
    }
  }

  async function handleRestore(backupId: string) {
    setError('');
    setNotice('');
    setRestoringId(backupId);
    try {
      await client.restoreBackup(backupId, revision);
      setNotice(t.restoreSuccess);
      await reloadAll();
    } catch (err) {
      await handleActionError(err);
    } finally {
      if (mountedRef.current) setRestoringId(null);
    }
  }

  async function handleProbe(profileIds: string[] = []) {
    if (probing || !supportsApiRelay(activeCli)) return;
    setError('');
    setProbing(true);
    try {
      const res = await client.probeEndpoints(activeCli, profileIds, authProbe);
      if (!mountedRef.current) return;
      setProbeMap((prev) => {
        const next = { ...prev };
        for (const item of res.results) {
          next[item.profile_id] = item;
        }
        return next;
      });
    } catch (err) {
      if (mountedRef.current) setError(cleanErrorMessage(err));
    } finally {
      if (mountedRef.current) setProbing(false);
    }
  }

  const handleCheckAgyHealth = useCallback(async () => {
    setAgyChecking(true);
    setError('');
    try {
      const res = await client.agyHealth();
      if (mountedRef.current) setAgyHealth(res);
    } catch (err) {
      if (mountedRef.current) setError(cleanErrorMessage(err));
    } finally {
      if (mountedRef.current) setAgyChecking(false);
    }
  }, [client]);

  const agyAutoCheckedRef = useRef(false);

  useEffect(() => {
    if (activeCli === 'agy' && !agyAutoCheckedRef.current) {
      agyAutoCheckedRef.current = true;
      void handleCheckAgyHealth();
    }
  }, [activeCli, handleCheckAgyHealth]);

  function cliLabel(cli: CliKind): string {
    if (cli === 'claude') return t.cliClaude;
    if (cli === 'codex') return t.cliCodex;
    return t.cliAgy;
  }

  return (
    <section className="flex flex-col min-h-0 flex-1 text-xs text-slate-200 bg-slate-950/30">
      {/* Header */}
      <header className="p-3 border-b border-slate-800 space-y-2.5">
        <div className="flex items-center gap-1.5">
          <ArrowLeftRight size={16} className="text-sky-400 shrink-0" />
          <h2 className="font-semibold text-sm mr-auto truncate">{t.title}</h2>
          <button
            type="button"
            className={iconBtn}
            title={t.langToggle}
            onClick={() => setUiLang((cur) => (cur === 'zh' ? 'en' : 'zh'))}
          >
            <span className="inline-flex items-center gap-1 text-[11px] font-medium">
              <Languages size={13} />
              {t.langToggle}
            </span>
          </button>
          <button
            type="button"
            className={iconBtn}
            title={t.backups}
            onClick={() => setBackupsOpen(true)}
          >
            <span className="inline-flex items-center gap-1 text-[11px]">
              <History size={14} />
              <span>{cliBackups.length}</span>
            </span>
          </button>
          <button
            type="button"
            className={iconBtn}
            title={t.refresh}
            disabled={loading}
            onClick={() => void reloadAll()}
          >
            <RefreshCw size={14} className={loading ? 'animate-spin' : ''} />
          </button>
        </div>

        {/* Three CLI Tabs */}
        <div className="grid grid-cols-3 gap-1.5">
          {CLI_ORDER.map((cli) => {
            const selected = activeCli === cli;
            const cCount = filterConflicts(status?.conflicts ?? [], cli).length;
            const hasActive = Boolean(status?.active_profiles?.[cli]);
            return (
              <button
                key={cli}
                type="button"
                aria-pressed={selected}
                onClick={() => {
                  setActiveCli(cli);
                  saveActiveCli(cli);
                  setConfirmDeleteId(null);
                  setNotice('');
                }}
                className={
                  selected
                    ? 'flex items-center justify-center gap-1.5 rounded-lg bg-blue-600/90 px-2 py-1.5 text-xs font-medium text-white cursor-pointer'
                    : 'flex items-center justify-center gap-1.5 rounded-lg border border-slate-800 bg-slate-900/70 px-2 py-1.5 text-xs text-slate-300 hover:border-slate-600 cursor-pointer'
                }
              >
                <span className="truncate">{cliLabel(cli)}</span>
                {hasActive && (
                  <span className="h-1.5 w-1.5 rounded-full bg-emerald-400 shrink-0" />
                )}
                {cCount > 0 && (
                  <span className="rounded-full bg-amber-500/20 border border-amber-500/50 px-1 text-[10px] text-amber-200">
                    {cCount}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        {/* Action Toolbar */}
        <div className="flex flex-wrap items-center gap-1.5">
          {supportsApiRelay(activeCli) && (
            <button
              type="button"
              onClick={() => setEditorState({ open: true, profile: null })}
              className="inline-flex items-center gap-1 rounded-lg bg-blue-600 hover:bg-blue-500 px-2.5 py-1.5 text-xs font-medium text-white cursor-pointer"
            >
              <Plus size={13} />
              {t.newProfile}
            </button>
          )}
          <button
            type="button"
            onClick={() => setCaptureOpen(true)}
            className="inline-flex items-center gap-1 rounded-lg border border-emerald-700/70 bg-emerald-950/50 hover:bg-emerald-900/60 px-2.5 py-1.5 text-xs text-emerald-200 cursor-pointer"
          >
            <Download size={13} />
            {t.captureLive}
          </button>
          {supportsApiRelay(activeCli) && (
            <button
              type="button"
              disabled={probing}
              onClick={() => void handleProbe([])}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-700 hover:border-sky-500 px-2.5 py-1.5 text-xs text-slate-200 cursor-pointer disabled:opacity-50"
            >
              <Gauge size={13} />
              {probing ? t.probing : t.probeAll}
            </button>
          )}
        </div>

        {supportsApiRelay(activeCli) && (
          <label
            title={t.authProbeHint}
            className="inline-flex items-center gap-1.5 text-[11px] text-slate-400 cursor-pointer select-none"
          >
            <input
              type="checkbox"
              checked={authProbe}
              onChange={(e) => setAuthProbe(e.target.checked)}
              className="rounded border-slate-600"
            />
            <span>{t.authProbeLabel}</span>
          </label>
        )}
      </header>

      {/* Main Scrollable Body */}
      <div className="min-h-0 flex-1 overflow-y-auto p-3 space-y-3">
        {error && (
          <div
            role="alert"
            className="flex items-start gap-2 rounded-xl border border-rose-800 bg-rose-950/60 px-3 py-2 text-rose-200 break-words"
          >
            <AlertTriangle size={14} className="shrink-0 mt-0.5 text-rose-400" />
            <span>{error}</span>
          </div>
        )}

        {notice && (
          <div className="flex items-start gap-2 rounded-xl border border-emerald-800 bg-emerald-950/50 px-3 py-2 text-emerald-200">
            <CheckCircle2 size={14} className="shrink-0 mt-0.5 text-emerald-400" />
            <span>{notice}</span>
          </div>
        )}

        {status?.pending_transaction && status.pending_transaction.cli === activeCli && (
          <div
            role="alert"
            className="flex items-start gap-2 rounded-xl border border-amber-700 bg-amber-950/50 px-3 py-2 text-amber-200"
          >
            <ShieldAlert size={14} className="shrink-0 mt-0.5" />
            <span>{t.pendingTxWarn}</span>
          </div>
        )}

        {/* Current Live Status Card */}
        <section className="rounded-xl border border-slate-800 bg-slate-900/70 p-3 space-y-2">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] font-medium uppercase tracking-wide text-slate-400">
              {t.currentStatus}
            </span>
            {live && (
              <span
                className={
                  live.config_valid
                    ? 'inline-flex items-center gap-1 text-[11px] text-emerald-300'
                    : 'inline-flex items-center gap-1 text-[11px] text-rose-300'
                }
              >
                {live.config_valid ? <ShieldCheck size={12} /> : <AlertTriangle size={12} />}
                {live.config_valid ? t.configValid : t.configInvalid}
              </span>
            )}
          </div>

          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0">
              <div className="font-semibold text-sm text-slate-100 truncate">
                {activeProfile ? activeProfile.name : t.noActiveProfile}
              </div>
              <div className="text-[11px] text-slate-400 truncate mt-0.5">
                {live?.base_url || live?.account_label || live?.config_dir || '—'}
                {live?.model ? ` · ${live.model}` : ''}
                {live?.effort ? ` (${live.effort})` : ''}
              </div>
            </div>
            {activeProfile && (
              <button
                type="button"
                onClick={() => void handleUnbind()}
                className="inline-flex items-center gap-1 shrink-0 rounded-lg border border-slate-700 hover:border-slate-500 px-2 py-1 text-[11px] text-slate-300 cursor-pointer"
              >
                <Unlink size={12} />
                {t.unbind}
              </button>
            )}
          </div>

          {live?.unmanaged_credentials && (
            <div className="flex items-center gap-1.5 rounded-lg border border-amber-800/60 bg-amber-950/40 px-2.5 py-1.5 text-[11px] text-amber-200">
              <ShieldAlert size={13} className="shrink-0" />
              <span>{t.unmanagedBadge}</span>
            </div>
          )}

          {live && !live.config_valid && live.config_error && (
            <p className="rounded-lg border border-rose-800/60 bg-rose-950/40 px-2.5 py-1.5 text-[11px] text-rose-200 break-words">
              {live.config_error}
            </p>
          )}
        </section>

        {/* Conflict Warnings */}
        {cliConflicts.length > 0 && (
          <section className="rounded-xl border border-amber-700/70 bg-amber-950/30 p-3 space-y-2">
            <div className="flex items-center justify-between text-amber-200 font-medium">
              <span className="inline-flex items-center gap-1.5">
                <AlertTriangle size={14} />
                {t.conflictsTitle}
              </span>
              <span className="text-[11px]">{t.conflictsCount(cliConflicts.length)}</span>
            </div>
            <ul className="space-y-1.5">
              {cliConflicts.map((c) => (
                <li
                  key={c.id}
                  className="rounded-lg border border-amber-800/50 bg-slate-950/50 px-2.5 py-2 space-y-0.5"
                >
                  <div className="flex items-center justify-between gap-2">
                    <code className="text-[11px] font-mono text-amber-200 break-all">
                      {c.source}
                    </code>
                    <span className="text-[10px] uppercase text-amber-400 shrink-0">
                      {c.severity}
                    </span>
                  </div>
                  <p className="text-[11px] text-slate-300">
                    {uiLang === 'zh' ? c.summary_zh : c.summary_en}
                  </p>
                  <p className="text-[10px] text-slate-400">
                    {uiLang === 'zh' ? c.suggestion_zh : c.suggestion_en}
                  </p>
                </li>
              ))}
            </ul>
          </section>
        )}

        {/* agy Health & Quota Card */}
        {activeCli === 'agy' && (
          <AgyHealthCard
            health={agyHealth}
            loading={agyChecking}
            lang={uiLang}
            t={t}
            onCheck={() => void handleCheckAgyHealth()}
          />
        )}

        {/* Profiles List */}
        <section className="space-y-2">
          {loading && !status ? (
            <p className="py-8 text-center text-slate-400">{t.loading}</p>
          ) : !cliProfiles.length ? (
            <p className="py-8 px-4 text-center text-slate-400 leading-6">
              {activeCli === 'agy' ? t.noProfilesAgy : t.noProfiles}
            </p>
          ) : (
            cliProfiles.map((profile) => {
              const probe = probeMap[profile.id];
              const isSwitching = switchingId === profile.id;
              const isConfirmDel = confirmDeleteId === profile.id;
              return (
                <article
                  key={profile.id}
                  className={
                    profile.is_active
                      ? 'rounded-xl border border-emerald-600/70 bg-slate-900/90 p-3 space-y-2'
                      : 'rounded-xl border border-slate-800 bg-slate-900/70 hover:border-slate-700 p-3 space-y-2'
                  }
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="font-semibold text-sm text-slate-100 truncate">
                          {profile.name}
                        </span>
                        <span className="rounded-full bg-slate-800 px-2 py-0.5 text-[10px] text-slate-300">
                          {profile.mode === 'api_relay' ? t.modeApiRelay : t.modeOauth}
                        </span>
                        {profile.is_active && (
                          <span className="rounded-full bg-emerald-950 border border-emerald-600/60 px-2 py-0.5 text-[10px] text-emerald-300">
                            {t.activeBadge}
                          </span>
                        )}
                      </div>
                      <div className="mt-1 space-y-0.5 text-[11px] text-slate-400">
                        {profile.config.base_url && (
                          <div className="truncate font-mono">{profile.config.base_url}</div>
                        )}
                        {profile.config.provider_id && (
                          <div>provider: {profile.config.provider_id}</div>
                        )}
                        {profile.config.account_label && (
                          <div className="truncate">{profile.config.account_label}</div>
                        )}
                        <div className="flex flex-wrap items-center gap-2 text-[10px] text-slate-500">
                          {profile.secret_masked && (
                            <span className="inline-flex items-center gap-1 font-mono">
                              <KeyRound size={10} />
                              {profile.secret_masked}
                            </span>
                          )}
                          {profile.config.model && <span>model: {profile.config.model}</span>}
                          {profile.config.effort && <span>effort: {profile.config.effort}</span>}
                          {profile.config.model_reasoning_effort && (
                            <span>reasoning: {profile.config.model_reasoning_effort}</span>
                          )}
                        </div>
                        {profile.notes && (
                          <div className="text-[11px] text-slate-400 break-words">
                            {profile.notes}
                          </div>
                        )}
                      </div>
                    </div>

                    <button
                      type="button"
                      disabled={Boolean(switchingId)}
                      onClick={() => void handleSwitch(profile)}
                      className={
                        profile.is_active
                          ? 'shrink-0 rounded-lg border border-emerald-700 bg-emerald-950/60 hover:bg-emerald-900/70 px-2.5 py-1.5 text-xs text-emerald-200 cursor-pointer disabled:opacity-50'
                          : 'shrink-0 rounded-lg bg-blue-600 hover:bg-blue-500 px-2.5 py-1.5 text-xs font-medium text-white cursor-pointer disabled:opacity-50'
                      }
                    >
                      {isSwitching ? t.switching : t.switchBtn}
                    </button>
                  </div>

                  {probe && (
                    <div
                      className={
                        probe.ok
                          ? 'inline-flex items-center gap-1.5 rounded-lg bg-emerald-950/60 border border-emerald-800/60 px-2 py-1 text-[11px] text-emerald-200'
                          : 'inline-flex items-center gap-1.5 rounded-lg bg-rose-950/60 border border-rose-800/60 px-2 py-1 text-[11px] text-rose-200'
                      }
                    >
                      <Gauge size={12} />
                      <span>{formatProbeBadge(probe)}</span>
                      {probe.error && <span className="truncate max-w-xs">· {probe.error}</span>}
                    </div>
                  )}

                  {isConfirmDel ? (
                    <div className="flex items-center justify-end gap-2 pt-1 border-t border-slate-800">
                      <span className="mr-auto text-rose-300">{t.deleteConfirm}</span>
                      <button
                        type="button"
                        disabled={Boolean(deletingId)}
                        onClick={() => setConfirmDeleteId(null)}
                        className="rounded-lg px-2 py-1 text-slate-300 hover:bg-slate-800 cursor-pointer"
                      >
                        {t.cancel}
                      </button>
                      <button
                        type="button"
                        disabled={Boolean(deletingId)}
                        onClick={() => void handleDelete(profile)}
                        className="rounded-lg bg-rose-700 hover:bg-rose-600 px-2.5 py-1 text-white cursor-pointer disabled:opacity-50"
                      >
                        {t.deleteBtn}
                      </button>
                    </div>
                  ) : (
                    <div className="flex items-center justify-end gap-1 pt-1 border-t border-slate-800/80">
                      {profile.mode === 'api_relay' && (
                        <button
                          type="button"
                          disabled={probing}
                          title={t.probeBtn}
                          onClick={() => void handleProbe([profile.id])}
                          className={iconBtn}
                        >
                          <Gauge size={13} />
                        </button>
                      )}
                      <button
                        type="button"
                        title={t.editBtn}
                        onClick={() => setEditorState({ open: true, profile })}
                        className={iconBtn}
                      >
                        <Pencil size={13} />
                      </button>
                      <button
                        type="button"
                        title={t.duplicateBtn}
                        onClick={() => void handleDuplicate(profile)}
                        className={iconBtn}
                      >
                        <Copy size={13} />
                      </button>
                      <button
                        type="button"
                        disabled={profile.is_active}
                        title={profile.is_active ? t.deleteActiveBlocked : t.deleteBtn}
                        onClick={() => setConfirmDeleteId(profile.id)}
                        className={iconBtn}
                      >
                        <Trash2 size={13} />
                      </button>
                    </div>
                  )}
                </article>
              );
            })
          )}
        </section>

        <footer className="pt-2 pb-4 text-[10px] text-slate-500 leading-4">
          {t.securityFoot}
        </footer>
      </div>

      {/* Modals & Drawers */}
      {editorState.open && (
        <ProfileModal
          cli={activeCli}
          profile={editorState.profile}
          revision={revision}
          t={t}
          onSubmit={handleSaveProfile}
          onClose={() => setEditorState({ open: false, profile: null })}
        />
      )}

      {captureOpen && (
        <CaptureModal
          cli={activeCli}
          t={t}
          onCapture={handleCapture}
          onClose={() => setCaptureOpen(false)}
        />
      )}

      {backupsOpen && (
        <BackupsDrawer
          cli={activeCli}
          lang={uiLang}
          backups={cliBackups}
          t={t}
          restoringId={restoringId}
          onRestore={handleRestore}
          onClose={() => setBackupsOpen(false)}
        />
      )}
    </section>
  );
}
