import { TerminalSquare } from 'lucide-react';
import type { PanelProps, WorkspaceExtension } from '@airoom/sdk/workspace';
export function workspaceExtension(lang: string): WorkspaceExtension {
  const zh = lang.startsWith('zh');
  return {
    title: zh ? '终端' : 'Terminal',
    description: zh ? '在项目或工作树中运行交互式 Shell，使用当前系统用户权限。' : 'Interactive project and worktree shell.',
    Icon: TerminalSquare, resident: true,
  };
}

import { useLayoutEffect, useState } from 'react';
import type { TerminalStatus } from '@airoom/sdk/types';
import { ProjectTerminal } from './components/ProjectTerminal';
export { ProjectTerminal };

export function Panel({ active, lang, workspaceId, workspacePath, roomId, session }: PanelProps) {
  const [status, setStatus] = useState<TerminalStatus | null>(null);
  const [output, setOutput] = useState('');
  useLayoutEffect(() => {
    const stop = session.subscribe<TerminalStatus>('status', setStatus);
    const off = session.subscribe<string>('output', chunk => setOutput(prev => (prev + chunk).slice(-65536)));
    return () => { stop(); off(); };
  }, [session]);
  useLayoutEffect(() => { session.setIndicator(!!status?.running); }, [session, status?.running]);
  if (!active || !workspaceId) return null;
  return <ProjectTerminal {...{ session, lang, workspaceId, workspacePath, roomId, active, status, output }}
    onStatusUpdate={next => {
      setStatus(next);
      if (next.recent_output) setOutput(prev => prev || next.recent_output.slice(-65536));
    }}
    onClearOutput={() => setOutput('')} />;
}
