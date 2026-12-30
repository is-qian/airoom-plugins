import { CircuitBoard } from 'lucide-react';
import type { PanelProps, WorkspaceExtension } from '@airoom/sdk/workspace';
export function workspaceExtension(lang: string): WorkspaceExtension {
  const zh = lang.startsWith('zh');
  return {
    title: zh ? '硬件设计' : 'Hardware design',
    description: zh ? '编辑 KiCad 工程、检查制造文件、设计外壳。需另备 KiCad 和 CAD 运行时。' : 'KiCad editing, simulation, enclosures and fabrication checks.',
    Icon: CircuitBoard, fullHeight: true, roomScoped: true,
    promptContribution: (role, prompt) => {
      const text = deliveryPrompt(role, prompt);
      if (text === prompt) return;
      const label = role === 'hw-mechanical'
        ? zh ? '更新电路与外壳交稿格式' : 'Update circuit and enclosure proposal formats'
        : zh ? '更新为原生 KiCad 交稿提示词' : 'Update native KiCad delivery instructions';
      return { label, text };
    },
    messageDecorations: message => hardwareTargets(message).map(target => ({
      label: zh ? '在硬件面板打开' : 'Open in Hardware',
      detail: target.file || (zh ? '员工提案' : 'Chat proposals'), target,
    })),
  };
}

import { HardwarePanel } from './components/HardwarePanel';
import { hardwareTargets, deliveryPrompt, type HardwareTarget } from './hardware';

export function Panel({ workspaceId, roomId, lang, onInsert, messages, completed, target, session, localDesktop }: PanelProps) {
  if (!workspaceId) return null;
  return <HardwarePanel {...{ workspaceId, roomId, lang, onInsert, messages, completed, session, localDesktop }}
    target={target as HardwareTarget | undefined} canInsert={!!roomId} />;
}
export { HardwarePanel };
export { hardwareTargets, deliveryPrompt } from './hardware';
