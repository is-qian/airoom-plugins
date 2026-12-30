import { Cable } from 'lucide-react';
import type { PanelProps, WorkspaceExtension } from '@airoom/sdk/workspace';
export function workspaceExtension(lang: string): WorkspaceExtension {
  const zh = lang.startsWith('zh');
  return {
    title: zh ? '串口工具' : 'Serial tools',
    description: zh ? '连接主机串口、监听数据，供已授权的员工调试。' : 'Serial monitor, port control and authorized agent tools.',
    Icon: Cable, resident: true, scroll: true,
  };
}

import { useLayoutEffect, useState } from 'react';
import type { SerialSessionStatus, SerialPortInfo } from '@airoom/sdk/types';
import { SerialSync, appendSerialLogs, type SerialEvent } from './serialSession';
import { SerialPanel } from './components/SerialPanel';
export { SerialPanel };

type Ports = {
  workspaces: { id: string; name: string }[];
  defaultPort: string | null;
  defaultBaudRate: number;
  serialPorts: SerialPortInfo[];
  monitorSupported: boolean | null;
};

export function Panel({ active, lang, workspaceId, session }: PanelProps) {
  const [ports, setPorts] = useState<Ports>({
    workspaces: [], defaultPort: null, defaultBaudRate: 115200, serialPorts: [], monitorSupported: null,
  });
  const [scanning, setScanning] = useState(false);
  const [portsFailed, setPortsFailed] = useState(false);
  const [serialSyncFailed, setFailed] = useState(false);
  const [status, setStatus] = useState<SerialSessionStatus | null>(null);
  const [sync] = useState(() => new SerialSync());
  const [scan] = useState(() => ({ sequence: 0 }));
  const refreshPorts = async () => {
    const seq = ++scan.sequence;
    setScanning(true);
    try {
      const result = await session.request<Ports>('ports');
      if (seq === scan.sequence) {
        setPorts(result);
        setPortsFailed(false);
      }
    } catch {
      if (seq === scan.sequence) {
        setPorts(prev => ({ ...prev, serialPorts: [] }));
        setPortsFailed(true);
      }
    } finally {
      if (seq === scan.sequence) setScanning(false);
    }
  };
  const restore = async () => {
    if (!workspaceId) return;
    const read = sync.begin(workspaceId);
    try {
      const next = sync.finish(read, workspaceId, await session.request<SerialSessionStatus | null>('status'));
      if (next === undefined) return;
      setStatus(next);
      setFailed(false);
    } catch {
      if (sync.cancel(read)) setFailed(true);
    }
  };
  useLayoutEffect(() => {
    let frame: number | undefined;
    let events: SerialEvent[] = [];
    const refresh = () => { void refreshPorts(); void restore(); };
    const stop = session.subscribe<SerialSessionStatus>('status', next => {
      void refreshPorts();
      if (!sync.statusChanged(next, workspaceId)) return;
      setFailed(false);
      setStatus(prev => !next.connected && prev && prev.session_id !== next.session_id ? prev : next);
    });
    const off = session.subscribe<SerialEvent>('log', event => {
      sync.record(event);
      events.push(event);
      if (events.length > 300) events.shift();
      frame ??= requestAnimationFrame(() => {
        const batch = events;
        events = [];
        frame = undefined;
        setStatus(prev => appendSerialLogs(prev, batch));
      });
    });
    const reconnect = session.subscribe('reconnect', refresh);
    refresh();
    return () => {
      stop(); off(); reconnect();
      sync.invalidate(workspaceId);
      scan.sequence++;
      if (frame !== undefined) cancelAnimationFrame(frame);
    };
  }, [session, workspaceId]);
  useLayoutEffect(() => { session.setIndicator(!!status?.connected); }, [session, status?.connected]);

  if (!active) return null;
  return <SerialPanel {...ports} {...{ lang, workspaceId, scanning, portsFailed, serialSyncFailed }}
    serialStatus={status} collapsed={false}
    onRefreshPorts={() => { void refreshPorts(); if (serialSyncFailed) void restore(); }}
    onOpenPort={async (port, baud, monitor) => {
      const revision = sync.revision;
      const next = await session.request<SerialSessionStatus>(monitor ? 'monitor' : 'open', port, baud)
        .catch(error => { void refreshPorts(); throw error; });
      if (revision !== sync.revision) return;
      sync.invalidate(workspaceId);
      setStatus(next);
      setFailed(false);
    }}
    onClosePort={async () => {
      if (!status?.connected) return;
      const revision = sync.revision;
      try {
        if (status.virtual_port) await session.request('stop', status.session_id);
        else await session.request('close');
      } catch (error) {
        if (revision !== sync.revision) return;
        await restore();
        throw error;
      }
      if (revision !== sync.revision) return;
      sync.invalidate(workspaceId);
      setStatus(prev => prev?.session_id === status.session_id ? { ...prev, connected: false } : prev);
    }}
    onWriteSerial={(...args) => session.request<void>('write', ...args)}
    onSetControlLines={(...args) => session.request<void>('lines', ...args)} />;
}
