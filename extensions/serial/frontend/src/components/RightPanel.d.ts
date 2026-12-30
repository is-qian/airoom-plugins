import type { SerialPortInfo, SerialSessionStatus, WorkspaceInfo } from '@airoom/sdk/types';
export interface RightPanelProps {
  lang: string;
  collapsed: boolean;
  workspaceId: string | null;
  workspaces: Pick<WorkspaceInfo, 'id' | 'name'>[];
  defaultPort: string | null;
  defaultBaudRate: number;
  monitorSupported: boolean | null;
  scanning: boolean;
  portsFailed: boolean;
  serialSyncFailed: boolean;
  serialPorts: SerialPortInfo[];
  serialStatus: SerialSessionStatus | null;
  onRefreshPorts: () => void;
  onOpenPort: (portName: string, baudRate: number, monitor: boolean) => Promise<void>;
  onClosePort: () => Promise<void>;
  onWriteSerial: (data: string, hexMode: boolean, appendNewline: boolean) => Promise<void>;
  onSetControlLines: (dtr: boolean | null, rts: boolean | null) => Promise<void>;
}
