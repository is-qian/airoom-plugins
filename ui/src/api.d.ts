import type { TerminalStatus } from './types';

export const api: {
  pickHardwareFile?(workspaceId: string, roomId: string | null): Promise<{ name: string; source: string } | null>;
  hardwareQuery<T>(workspaceId: string, roomId: string | null, request: Record<string, unknown>): Promise<T>;
  startTerminal(id: string, cols: number, rows: number, room?: string | null): Promise<TerminalStatus>;
  getTerminalStatus(id: string, room?: string | null): Promise<TerminalStatus>;
  closeTerminal(id: string, room?: string | null): Promise<TerminalStatus>;
  resizeTerminal(id: string, cols: number, rows: number): Promise<void>;
  writeTerminal(id: string, data: string): Promise<void>;
};
