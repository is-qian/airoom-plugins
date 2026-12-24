use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalStatus {
    pub workspace_id: String,
    pub running: bool,
    pub shell: String,
    pub cwd: String,
    pub recent_output: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerialPortUsage {
    pub workspace_id: String,
    pub monitoring: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerialPortInfo {
    pub port_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<SerialPortUsage>,
    pub port_type: String,
    pub description: Option<String>,
    pub manufacturer: Option<String>,
    pub serial_number: Option<String>,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerialLogEntry {
    pub sequence: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hex: Option<String>,
    pub timestamp: String,
    pub direction: String,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerialDisconnectError {
    pub timed_out: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerialSessionStatus {
    pub session_id: String,
    pub virtual_port: Option<String>,
    pub workspace_id: String,
    pub port_name: String,
    pub baud_rate: u32,
    pub connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disconnect_error: Option<SerialDisconnectError>,
    pub owner_agent_id: Option<String>,
    pub recent_logs: std::collections::VecDeque<SerialLogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuntimeEvent {
    SerialLog {
        session_id: String,
        workspace_id: String,
        port_name: String,
        entry: SerialLogEntry,
    },
    SerialStatusChanged {
        status: SerialSessionStatus,
    },
    TerminalOutput {
        workspace_id: String,
        data: String,
    },
    TerminalStatusChanged {
        status: TerminalStatus,
    },
}
