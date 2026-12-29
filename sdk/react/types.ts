export interface AgentTemplate {
  id: string;
  name: string;
  role: string;
  avatar: string;
  color: string;
  system_prompt: string;
  skill_ids: string[];
  provider_id: string;
  model: string;
  extra_cli_args: string;
  can_use_fs: boolean;
  can_use_shell: boolean;
  can_use_serial: boolean;
  require_approval_for_write: boolean;
}
export interface WorkspaceInfo {
  id: string;
  name: string;
  path: string;
  created_at: string;
  last_opened_at: string;
  color?: string | null;
  default_serial_port: string | null;
  default_baud_rate: number;
}
export interface SerialPortInfo {
  port_name: string;
  usage?: { workspace_id: string; monitoring: boolean };
  port_type: string;
  description: string | null;
  manufacturer: string | null;
  serial_number: string | null;
  vid: number | null;
  pid: number | null;
}
export interface SerialLogEntry {
  sequence: number;
  hex?: string;
  timestamp: string;
  direction: 'rx' | 'tx' | 'sys' | string;
  data: string;
}
export interface SerialSessionStatus {
  session_id: string;
  virtual_port: string | null;
  workspace_id: string;
  port_name: string;
  baud_rate: number;
  connected: boolean;
  disconnect_error?: { timed_out: boolean; message: string };
  owner_agent_id: string | null;
  recent_logs: SerialLogEntry[];
}
export interface TerminalStatus {
  workspace_id: string;
  running: boolean;
  shell: string;
  cwd: string;
  recent_output: string;
}
export interface Message {
  id: string;
  sender_kind: string;
  sender_name: string;
  content: string;
}
