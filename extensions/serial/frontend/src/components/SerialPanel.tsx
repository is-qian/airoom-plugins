import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Radio, Eraser, Plug, PlugZap, RefreshCw, Send } from 'lucide-react';
import { getT } from '@airoom/sdk/i18n';
import type { SerialSessionStatus } from '@airoom/sdk/types';
import { serialHex, serialTerminalEntries } from '../serialTerminal';
import type { RightPanelProps } from './RightPanel';

const serialClock = new Intl.DateTimeFormat(undefined, {
  hourCycle: 'h23',
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
});

function serialTime(timestamp: string) {
  const date = new Date(timestamp);
  return `${serialClock.format(date)}.${String(date.getMilliseconds()).padStart(3, '0')}`;
}

function SerialDirection({ direction }: { direction: string }) {
  const color = direction === 'tx' ? 'text-blue-400' : direction === 'rx' ? 'text-emerald-400' : 'text-amber-400';
  return <span className={`mr-1.5 font-semibold whitespace-nowrap ${color}`}>[{direction.toUpperCase()}]</span>;
}

const serialViews = { direct: ['log', 'hex'], monitor: ['terminal', 'log', 'hex'] } as const;
type SerialView = typeof serialViews.monitor[number];

export const SerialPanel: React.FC<RightPanelProps> = ({
  lang, collapsed, workspaceId, workspaces, defaultPort, defaultBaudRate,
  monitorSupported, scanning, portsFailed, serialSyncFailed, serialPorts, serialStatus,
  onRefreshPorts, onOpenPort, onClosePort, onWriteSerial, onSetControlLines,
}) => {
  const t = getT(lang);
  const [preferredPort, setPreferredPort] = useState(defaultPort ?? '');
  const [baudRate, setBaudRate] = useState(defaultBaudRate || 115200);
  const [txInput, setTxInput] = useState('');
  const [hexMode, setHexMode] = useState(false);
  const requestSeq = useRef(0);
  const [busy, setBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const logRef = useRef<HTMLDivElement>(null);
  const virtualPortRef = useRef<HTMLElement>(null);
  const [pausedLogs, setPausedLogs] = useState<SerialSessionStatus['recent_logs'] | null>(null);

  const [copied, setCopied] = useState(false);
  const [views, setViews] = useState<Record<keyof typeof serialViews, SerialView>>({ direct: 'log', monitor: 'terminal' });
  const sessionMode = serialStatus?.virtual_port ? 'monitor' : 'direct';
  const view = views[sessionMode];
  const connected = !!serialStatus?.connected;
  const disconnectError = !connected && serialStatus?.disconnect_error;
  const monitoring = connected && !!serialStatus?.virtual_port;
  const direct = connected && !monitoring;
  const [cleared, setCleared] = useState(() => new Map<string, { session: string; sequence: number }>());
  const cutoff = serialStatus && cleared.get(serialStatus.workspace_id);
  const clearedThrough = cutoff && cutoff.session === serialStatus?.session_id ? cutoff.sequence : 0;
  const logs = useMemo(() => {
    const entries = pausedLogs ?? serialStatus?.recent_logs ?? [];
    return clearedThrough ? entries.filter(entry => entry.sequence > clearedThrough) : entries;
  }, [pausedLogs, serialStatus?.recent_logs, clearedThrough]);
  const visibleLogs = useMemo(
    () => view === 'terminal' && !collapsed ? serialTerminalEntries(logs) : logs,
    [view, collapsed, logs],
  );
  const omitted = (logs[logs.length - 1]?.sequence ?? clearedThrough) - clearedThrough - logs.length;
  const clearLogs = () => {
    if (!serialStatus) return;
    const { workspace_id, session_id, recent_logs } = serialStatus;
    // Include live events received while the user was reading older rows.
    const sequence = recent_logs[recent_logs.length - 1]?.sequence;
    if (sequence == null) return;
    setCleared(prev => new Map(prev).set(workspace_id, { session: session_id, sequence }));
    setPausedLogs(null);
  };
  const occupied = useMemo(() => {
    const notices = new Map<string, string>();
    for (const { port_name, usage } of serialPorts) {
      if (!usage || usage.workspace_id === workspaceId) continue;
      const owner = workspaces.find((w) => w.id === usage.workspace_id);
      notices.set(port_name, t.serialPortInUse(owner?.name || usage.workspace_id, usage.monitoring));
    }
    return notices;
  }, [serialPorts, workspaces, workspaceId, t]);
  const selectedPort = !connected && occupied.has(preferredPort) ? '' : preferredPort;
  const available = serialPorts.some((port) => port.port_name === selectedPort);
  const canStart = !!workspaceId && available && !scanning && !serialSyncFailed;
  const portIssue = portsFailed ? t.serialScanFailed
    : connected ? null
    : !serialPorts.length ? t.serialNoPorts
    : selectedPort && !available ? t.serialMissingPort : null;
  const canRetry = portIssue || monitorSupported === null || serialSyncFailed;

  useLayoutEffect(() => {
    // Invalidate callbacks even when the user switches away and back to the same workspace.
    requestSeq.current++;
    setBusy(false);
  }, [workspaceId]);

  useLayoutEffect(() => {
    setPreferredPort(defaultPort ?? '');
    setBaudRate(defaultBaudRate || 115200);
    setErrorMsg(null);
    setTxInput('');
  }, [workspaceId, defaultPort, defaultBaudRate]);

  useLayoutEffect(() => {
    if (connected && serialStatus) {
      setPreferredPort(serialStatus.port_name);
      setBaudRate(serialStatus.baud_rate);
    } else if (!scanning) {
      const firstFree = serialPorts.find((port) => !occupied.has(port.port_name));
      if (firstFree) setPreferredPort((prev) => prev || firstFree.port_name);
    }
    setCopied(false);
  }, [workspaceId, defaultPort, defaultBaudRate, serialPorts, occupied, scanning, connected, serialStatus?.session_id]);

  useLayoutEffect(() => {
    setPausedLogs(null);
  }, [workspaceId, serialStatus?.session_id, collapsed]);

  useLayoutEffect(() => {
    const el = logRef.current;
    if (!el || pausedLogs) return;
    const follow = () => { el.scrollTop = el.scrollHeight; };
    const observer = new ResizeObserver(follow);
    observer.observe(el);
    return () => observer.disconnect();
  }, [pausedLogs, collapsed]);

  useLayoutEffect(() => {
    const el = logRef.current;
    if (el && !pausedLogs) el.scrollTop = el.scrollHeight;
  }, [serialStatus?.recent_logs, pausedLogs, view, collapsed]);

  const copyVirtualPort = async () => {
    if (!serialStatus?.virtual_port) return;
    const request = requestSeq.current;
    const address = virtualPortRef.current;
    setErrorMsg(null);
    try {
      await navigator.clipboard.writeText(serialStatus.virtual_port);
    } catch {
      // Remote HTTP pages may only support copying selected text.
      if (request !== requestSeq.current || !address || address !== virtualPortRef.current) return;
      const selection = window.getSelection();
      selection?.selectAllChildren(address);
      if (!selection || !document.execCommand?.('copy')) {
        setErrorMsg(t.virtualPortCopyFailed);
        return;
      }
      selection.removeAllRanges();
    }
    if (request !== requestSeq.current || address !== virtualPortRef.current) return;
    setCopied(true);
    window.setTimeout(() => {
      if (request === requestSeq.current) setCopied(false);
    }, 2000);
  };

  const handleToggleConnect = async (monitor = false) => {
    if (!workspaceId || busy) return;
    const request = ++requestSeq.current;
    setErrorMsg(null);
    setCopied(false);
    setBusy(true);
    try {
      if (serialStatus?.connected) {
        await onClosePort();
      } else if (canStart && (!monitor || monitorSupported)) {
        await onOpenPort(selectedPort, baudRate, monitor);
      }
    } catch (err) {
      if (request === requestSeq.current) {
        setErrorMsg(`${connected ? t.serialStopFailed : t.serialStartFailed} ${String(err)}`);
      }
    } finally {
      if (request === requestSeq.current) setBusy(false);
    }
  };

  const handleSend = async () => {
    if (!txInput.trim() || !direct) return;
    const request = requestSeq.current;
    setErrorMsg(null);
    try {
      await onWriteSerial(txInput, hexMode, !hexMode);
      if (request === requestSeq.current) setTxInput((prev) => prev === txInput ? '' : prev);
    } catch (err) {
      if (request === requestSeq.current) setErrorMsg(String(err));
    }
  };

  const handleReset = async () => {
    const request = requestSeq.current;
    setErrorMsg(null);
    try {
      await onSetControlLines(false, true);
    } catch (err) {
      if (request === requestSeq.current) setErrorMsg(String(err));
    }
  };

  return (
        <>
          <div className="p-3 border-b border-slate-800/80 space-y-2.5 overflow-y-auto shrink-0 max-h-[65%] [&_button:focus-visible]:ring-2 [&_button:focus-visible]:ring-sky-400">
        <div className="grid grid-cols-[minmax(0,1fr)_6rem_auto] gap-1.5">
          <select
            aria-label={t.serialDevice}
            value={selectedPort}
            onChange={(e) => setPreferredPort(e.target.value)}
            disabled={busy || connected || scanning}
            className="bg-slate-900 border border-slate-800 rounded-lg px-2 py-1 text-xs text-slate-200 focus-visible:ring-2 focus-visible:ring-sky-400 truncate"
          >
            <option value="">{t.selectPort}</option>
            {selectedPort && !available && <option disabled value={selectedPort}>{selectedPort}</option>}
            {serialPorts.map((p) => (
              <option key={p.port_name} value={p.port_name} disabled={occupied.has(p.port_name)}>
                {p.port_name} {occupied.get(p.port_name) ?? (p.description ? `(${p.description})` : '')}
              </option>
            ))}
          </select>
          <select
            aria-label={t.serialBaudRate}
            value={baudRate}
            onChange={(e) => setBaudRate(Number(e.target.value))}
            disabled={busy || connected}
            className="bg-slate-900 border border-slate-800 rounded-lg px-1.5 py-1 text-xs text-slate-200 focus-visible:ring-2 focus-visible:ring-sky-400"
          >
            {[9600, 19200, 38400, 57600, 115200, 230400, 460800, 921600, 1000000, 1500000].map((b) => (
              <option key={b} value={b}>
                {b}
              </option>
            ))}
          </select>
          <button
            type="button"
            onClick={onRefreshPorts}
            aria-label={t.rescanPorts}
            disabled={scanning}
            title={t.rescanPorts}
            className="p-1.5 rounded hover:bg-slate-800 text-slate-400 hover:text-white cursor-pointer disabled:opacity-40"
          >
            <RefreshCw className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="flex items-center gap-1.5">
          {!monitoring && (
            <button
              type="button"
              disabled={busy || (!direct && !canStart)}
              onClick={() => void handleToggleConnect()}
              className={`flex-1 min-w-0 inline-flex items-center justify-center gap-1.5 py-1.5 rounded-lg text-xs font-medium cursor-pointer disabled:opacity-40 transition-colors ${
                direct
                  ? 'bg-rose-600/20 border border-rose-500/40 text-rose-300 hover:bg-rose-600/30'
                  : 'bg-emerald-600 hover:bg-emerald-500 text-white'
              }`}
            >
              {direct ? <PlugZap className="w-3.5 h-3.5 shrink-0" /> : <Plug className="w-3.5 h-3.5" />}
              <span className="truncate">{direct ? t.disconnectPort(selectedPort) : t.connectPort}</span>
            </button>
          )}
          {!direct && (
            <button
              type="button"
              disabled={busy || (!monitoring && (!canStart || !monitorSupported))}
              onClick={() => void handleToggleConnect(true)}
              title={monitoring || monitorSupported ? t.monitorHint : undefined}
              className={`flex-1 inline-flex items-center justify-center gap-1.5 py-1.5 rounded-lg text-xs font-medium cursor-pointer border disabled:opacity-40 transition-colors ${
                monitoring
                  ? 'bg-rose-600/20 border-rose-500/40 text-rose-300 hover:bg-rose-600/30'
                  : 'bg-sky-500/10 border-sky-500/40 text-sky-300 hover:bg-sky-500/20'
              }`}
            >
              <Radio className="w-3.5 h-3.5 shrink-0" />
              <span>{monitoring ? t.stopListening : t.listenPort}</span>
            </button>
          )}
          {direct && (
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleReset()}
              title={t.rstTitle}
              className="px-2 py-1.5 rounded-lg bg-slate-900 hover:bg-slate-800 border border-slate-700 text-[11px] text-slate-300 cursor-pointer"
            >
              RST
            </button>
          )}
        </div>
        {!connected && monitorSupported && available && (
          <p className="text-[11px] text-slate-400">{t.monitorHint}</p>
        )}
        {monitoring && (
          <div className="rounded-lg bg-sky-950/40 border border-sky-700/40 px-2 py-1.5 text-[11px]">
            <div className="flex items-center gap-2 text-sky-200">
              <span>{t.virtualPort}</span>
              <code ref={virtualPortRef} className="flex-1 select-all break-all">{serialStatus?.virtual_port}</code>
              <button type="button" onClick={() => void copyVirtualPort()} className="text-sky-300 hover:text-white cursor-pointer">
                {copied ? t.copied : t.copy}
              </button>
            </div>
            <p className="mt-1 text-slate-400">{t.monitorDirections}</p>
          </div>
        )}

        <div role="status" className="text-[11px] text-amber-300 empty:hidden">
          {serialSyncFailed && <p>{t.serialSyncFailed}</p>}
          {scanning ? <p>{t.serialScanning}</p> : (
            <>
              {portIssue && <p>{portIssue}</p>}
              {!connected && Array.from(occupied, ([port, notice]) => (
                <p key={port} className="break-all">{port} · {notice}</p>
              ))}
              {monitorSupported === null && <p>{t.serialCapabilityFailed}</p>}
              {monitorSupported === false && <p>{t.monitorUnsupported}</p>}
            </>
          )}
        </div>
        {canRetry && !scanning && (
          <button type="button" onClick={onRefreshPorts} className="text-xs text-sky-300 underline cursor-pointer">
            {t.serialRetry}
          </button>
        )}
        {errorMsg && (
          <div role="alert" className="text-[11px] text-rose-400 bg-rose-950/50 border border-rose-500/30 rounded-lg px-2 py-1 break-all">
            {errorMsg}
          </div>
        )}
          </div>

          {/* Live Serial Terminal Logs */}
          <div className="flex-1 flex flex-col border-b border-slate-800/80">
        <div className="px-2 py-1.5 bg-slate-900/60 border-b border-slate-800/60 flex flex-wrap items-center gap-1 justify-between text-[11px] text-slate-300">
          <div className="flex gap-0.5" role="group" aria-label={t.serialMonitor}>
            {serialViews[sessionMode].map(mode => (
              <button key={mode} type="button" aria-pressed={view === mode}
                title={mode === 'terminal' ? t.serialTerminalHint : undefined}
                onClick={() => setViews(prev => ({ ...prev, [sessionMode]: mode }))}
                className="px-1.5 py-0.5 rounded hover:bg-slate-800 aria-pressed:bg-sky-900 aria-pressed:text-sky-100 cursor-pointer">
                {mode === 'terminal' ? t.terminalTab : mode === 'log' ? t.serialLog : 'HEX'}
              </button>
            ))}
          </div>
          <button type="button" disabled={!logs.length} title={t.serialClearHint} onClick={clearLogs}
            className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded cursor-pointer enabled:hover:bg-slate-800 enabled:hover:text-white disabled:opacity-40 disabled:cursor-default">
            <Eraser className="w-3 h-3" />{t.serialClear}
          </button>
          <span className="ml-auto">{monitoring ? t.listening : direct ? t.serialReady : t.serialDisconnected}</span>
        </div>

        {disconnectError && (
          <div role="alert" className="max-h-20 overflow-y-auto px-3 py-1.5 text-xs text-rose-200 bg-rose-950/60 break-words">
            {disconnectError.timed_out ? t.serialWriteTimeout : t.serialConnectionLost(disconnectError.message)}
          </div>
        )}
        {pausedLogs && (
          <button type="button" onClick={() => setPausedLogs(null)}
            className="text-xs bg-sky-950 text-sky-200 py-1 hover:bg-sky-900 cursor-pointer focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-sky-400">
            {t.serialLatest}
          </button>
        )}
        {omitted > 0 && <div className="px-2.5 pt-1 bg-slate-950 text-[11px] text-amber-400">{t.omittedLogs(omitted)}</div>}
        <div
          ref={logRef}
          role="region"
          aria-label={t.serialMonitor}
          tabIndex={0}
          onScroll={({ currentTarget: el }) => {
            const atBottom = el.scrollHeight - el.clientHeight - el.scrollTop <= 4;
            // Freeze the visible history even when the live buffer rolls over.
            setPausedLogs(atBottom ? null : logs);
          }}
          className="flex-auto h-24 min-h-24 overflow-y-auto p-2.5 bg-slate-950 font-mono text-[11px] space-y-1 focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-sky-400"
        >
          {visibleLogs.length === 0 ? (
            <div className="text-slate-400 text-center py-4">
              {view === 'terminal' ? t.serialTerminalHint : connected ? t.serialWaiting : t.serialEmptyHint}
            </div>
          ) : (
            visibleLogs.map((entry) => (
              <div key={entry.sequence} className="leading-snug break-all">
                <span className="text-slate-400 mr-1.5">
                  {entry.timestamp && serialTime(entry.timestamp)}
                </span>
                <SerialDirection direction={entry.direction} />
                <span className="text-slate-200 whitespace-pre-wrap">{view === 'hex' ? serialHex(entry) : entry.data}</span>
              </div>
            ))
          )}
        </div>

        {!serialStatus?.virtual_port && (
          <div className="p-2 bg-slate-900/50 border-t border-slate-800/60 flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => setHexMode((v) => !v)}
              className={`px-1.5 py-1 rounded text-[10px] font-mono border cursor-pointer ${
                hexMode
                  ? 'bg-amber-500/20 border-amber-500/40 text-amber-300'
                  : 'bg-slate-900 border-slate-700 text-slate-400'
              }`}
            >
              {hexMode ? 'HEX' : 'TXT'}
            </button>
            <input
              type="text"
              value={txInput}
              onChange={(e) => setTxInput(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') void handleSend();
              }}
              disabled={!serialStatus?.connected}
              placeholder={hexMode ? 'AA BB 01...' : t.serialSendPlaceholder}
              className="flex-1 min-w-0 bg-slate-950 border border-slate-800 rounded px-2 py-1 text-xs text-slate-200 placeholder-slate-600 outline-none"
            />
            <button
              type="button"
              disabled={!serialStatus?.connected || !txInput.trim()}
              aria-label={t.serialSend}
              onClick={() => void handleSend()}
              className="p-1.5 rounded bg-blue-600 hover:bg-blue-500 disabled:opacity-40 text-white cursor-pointer"
            >
              <Send className="w-3 h-3" />
            </button>
          </div>
        )}
          </div>
        </>
  );
};
