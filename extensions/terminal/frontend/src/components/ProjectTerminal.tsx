import React, { useEffect, useRef, useState } from 'react';
import {
  Eraser,
  Play,
  RotateCcw,
  Square,
  TerminalSquare,
} from 'lucide-react';
import type { PluginSession } from '@airoom/sdk/workspace';
import { getDemoScene } from '@airoom/sdk/demoData';
import { readSpacing, saveSpacing, type Spacing } from '../terminalSpacing';
import { useTerminal } from '../useTerminal';
import { getT, type Lang } from '@airoom/sdk/i18n';
import type { TerminalStatus } from '@airoom/sdk/types';

interface ProjectTerminalProps {
  session: PluginSession;
  lang: Lang;
  workspaceId: string;
  workspacePath: string;
  roomId?: string | null;
  active: boolean;
  status: TerminalStatus | null;
  output: string;
  onStatusUpdate: (st: TerminalStatus) => void;
  onClearOutput: () => void;
}

export const ProjectTerminal: React.FC<ProjectTerminalProps> = ({
  session, lang,
  workspaceId,
  workspacePath,
  roomId = null,
  active,
  status,
  output,
  onStatusUpdate,
  onClearOutput,
}) => {
  const t = getT(lang);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [spacing, setSpacing] = useState(readSpacing);
  const zh = lang.startsWith('zh');
  const running = active && !!workspaceId && !!status?.running && !getDemoScene();
  const { screenRef, terminalRef } = useTerminal(session, workspaceId, running && !busy, output, spacing, setErrorMsg);
  const autoStartedRef = useRef<Set<string>>(new Set());

  const start = () => {
    const { cols, rows } = terminalRef.current!;
    return session.request<TerminalStatus>('start', cols, rows);
  };

  useEffect(() => {
    if (!active || !workspaceId || getDemoScene()) return;
    let cancelled = false;
    const boot = async () => {
      try {
        const st = await session.request<TerminalStatus>('status');
        if (cancelled) return;
        onStatusUpdate(st);
        if (!st.running && !autoStartedRef.current.has(workspaceId)) {
          autoStartedRef.current.add(workspaceId);
          const started = await start();
          if (!cancelled) onStatusUpdate(started);
        }
      } catch (err) {
        if (!cancelled) setErrorMsg(String(err));
      }
    };
    void boot();
    return () => {
      cancelled = true;
    };
  }, [active, workspaceId, roomId]);

  const handleStart = async (restart = false) => {
    if (!workspaceId || busy || getDemoScene()) return;
    const terminal = terminalRef.current!;
    setBusy(true);
    setErrorMsg(null);
    try {
      if (restart) {
        const stopped = await session.request<TerminalStatus>('close');
        if (terminal !== terminalRef.current) return;
        onStatusUpdate(stopped);
      }
      terminal.reset();
      onClearOutput();
      const st = await start();
      if (terminal !== terminalRef.current) return;
      onStatusUpdate(st);
      terminal.focus();
    } catch (err) {
      if (terminal === terminalRef.current) setErrorMsg(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleStop = async () => {
    if (!workspaceId || busy || getDemoScene()) return;
    setBusy(true);
    setErrorMsg(null);
    try {
      const st = await session.request<TerminalStatus>('close');
      onStatusUpdate(st);
    } catch (err) {
      setErrorMsg(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex-1 min-h-0 min-w-0 flex flex-col border-b border-slate-800/80">
      {/* Header */}
      <div className="@container px-3 py-2 bg-slate-900/60 border-b border-slate-800/60 flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 min-w-0 text-[11px] text-slate-300">
          <TerminalSquare className="w-3.5 h-3.5 text-sky-400 shrink-0" />
          <span
            className="truncate font-mono"
            title={status?.cwd || workspacePath}
          >
            {status?.cwd || workspacePath}
          </span>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          <span
            className={`hidden @[280px]:inline text-[10px] px-1.5 py-0.5 rounded border ${
              status?.running
                ? 'text-emerald-300 border-emerald-500/30 bg-emerald-500/10'
                : 'text-slate-400 border-slate-700 bg-slate-900'
            }`}
          >
            {status?.running ? t.terminalRunning : t.terminalStopped}
          </span>
          <select
            aria-label={zh ? '终端字距' : 'Terminal letter spacing'}
            title={zh ? '终端字距' : 'Terminal letter spacing'}
            value={spacing}
            onChange={(event) => {
              const value = event.target.value as Spacing;
              setSpacing(value);
              saveSpacing(value);
              terminalRef.current?.focus();
            }}
            className="rounded border border-slate-700 pl-1 py-0.5 text-[11px] text-slate-300 cursor-pointer"
          >
            <option value="compact">{zh ? '紧凑' : 'Compact'}</option>
            <option value="normal">{zh ? '标准' : 'Normal'}</option>
            <option value="wide">{zh ? '宽松' : 'Wide'}</option>
          </select>
          {running && (
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                terminalRef.current?.input('\x03');
                terminalRef.current?.focus();
              }}
              title="Ctrl+C"
              className="p-1 rounded font-mono text-[11px] text-amber-300 hover:bg-slate-800 cursor-pointer"
            >
              ^C
            </button>
          )}
          {!status?.running ? (
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleStart()}
              title={t.terminalStart}
              className="p-1 rounded hover:bg-slate-800 text-emerald-400 hover:text-emerald-300 cursor-pointer"
            >
              <Play className="w-3.5 h-3.5" />
            </button>
          ) : (
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleStop()}
              title="Stop"
              className="p-1 rounded hover:bg-slate-800 text-rose-400 hover:text-rose-300 cursor-pointer"
            >
              <Square className="w-3 h-3" />
            </button>
          )}
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleStart(true)}
            title={t.terminalRestart}
            className="p-1 rounded hover:bg-slate-800 text-slate-400 hover:text-white cursor-pointer"
          >
            <RotateCcw className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => {
              onClearOutput();
              terminalRef.current?.focus();
            }}
            title={t.terminalClear}
            className="p-1 rounded hover:bg-slate-800 text-slate-400 hover:text-white cursor-pointer"
          >
            <Eraser className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {status?.running && status.cwd !== workspacePath && (
        <div className="px-3 py-1.5 bg-violet-950/50 border-b border-violet-500/30 flex items-center justify-between gap-2 text-[11px] text-violet-200">
          <span className="truncate font-mono" title={workspacePath}>
            {workspacePath}
          </span>
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleStart(true)}
            className="px-2 py-0.5 rounded bg-violet-600/40 hover:bg-violet-600/60 text-white text-[10px] shrink-0 cursor-pointer"
          >
            {t.worktreeSwitchTerminalDirBtn}
          </button>
        </div>
      )}

      {errorMsg && (
        <div className="m-2 text-[11px] text-rose-300 bg-rose-950/60 border border-rose-500/40 rounded-lg px-2 py-1 break-all">
          {errorMsg}
        </div>
      )}

      <div
        className="flex-1 min-h-0 overflow-hidden bg-[#020617] p-2 focus-within:ring-1 focus-within:ring-inset focus-within:ring-sky-500/50"
        onMouseDown={(event) => {
          if (event.target === event.currentTarget) terminalRef.current?.focus();
        }}
      >
        <div ref={screenRef} className="h-full w-full" />
      </div>
    </div>
  );
};
