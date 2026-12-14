//! CopilOps Desktop protocol: the single source of truth for the contract between
//! the Electron shell and the Rust runtime (see `docs/API_PROTOCOL.md`).
//!
//! Wire format: JSON-RPC 2.0, one JSON object per line (NDJSON) on the runtime's
//! stdin/stdout. TypeScript types are generated from these definitions.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Current protocol version. Bumped only on breaking changes.
pub const PROTOCOL_VERSION: u32 = 1;
/// Versions this build of the runtime can speak.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[u32] = &[1];
/// Upper bound for one framed message (runtime side).
pub const MAX_MESSAGE_BYTES: usize = 8 * 1024 * 1024;
/// JSON-RPC version string.
pub const JSONRPC_VERSION: &str = "2.0";
/// JSON-RPC method used for runtime → client event notifications.
pub const EVENT_METHOD: &str = "event";

/// Command names. `ALL` is the allowlist the Electron main process enforces.
pub mod commands {
    pub const APP_HANDSHAKE: &str = "app.handshake";
    pub const APP_GET_STATUS: &str = "app.get_status";
    pub const APP_SHUTDOWN: &str = "app.shutdown";
    pub const EVENTS_RESYNC: &str = "events.resync";
    pub const PROJECT_LIST: &str = "project.list";
    pub const PROJECT_CREATE: &str = "project.create";
    pub const PROJECT_GET: &str = "project.get";
    pub const SETTINGS_GET: &str = "settings.get";
    pub const SETTINGS_SET: &str = "settings.set";

    /// Every command the runtime accepts.
    pub const ALL: &[&str] = &[
        APP_HANDSHAKE,
        APP_GET_STATUS,
        APP_SHUTDOWN,
        EVENTS_RESYNC,
        PROJECT_LIST,
        PROJECT_CREATE,
        PROJECT_GET,
        SETTINGS_GET,
        SETTINGS_SET,
    ];

    /// Commands the renderer may send. Lifecycle commands are reserved for the
    /// Electron main process (it performs the handshake and shutdown itself).
    pub const RENDERER_ALLOWED: &[&str] = &[
        APP_GET_STATUS,
        EVENTS_RESYNC,
        PROJECT_LIST,
        PROJECT_CREATE,
        PROJECT_GET,
        SETTINGS_GET,
        SETTINGS_SET,
    ];
}

/// Event type names.
pub mod events {
    pub const RUNTIME_STATUS_CHANGED: &str = "runtime.status_changed";
    pub const PROJECT_CREATED: &str = "project.created";
    pub const SETTING_CHANGED: &str = "setting.changed";

    pub const ALL: &[&str] = &[RUNTIME_STATUS_CHANGED, PROJECT_CREATED, SETTING_CHANGED];
}

// ---------------------------------------------------------------------------
// Envelope
// ---------------------------------------------------------------------------

/// `params` of every request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequestParams {
    pub protocol_version: u32,
    #[serde(default)]
    pub payload: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
}

/// A JSON-RPC request carrying a CopilOps command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub id: String,
    pub method: String,
    pub params: RequestParams,
}

/// Successful JSON-RPC response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RpcSuccess {
    pub jsonrpc: String,
    pub id: String,
    pub result: Value,
}

/// Failed JSON-RPC response. `id` is null when the request id could not be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RpcFailure {
    pub jsonrpc: String,
    pub id: Option<String>,
    pub error: RpcError,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    pub data: ErrorData,
}

/// Structured error details (see `docs/API_PROTOCOL.md` §9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorData {
    /// Stable dotted error code, e.g. `project.not_found`.
    pub error_code: String,
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

/// Event notification `params` (runtime → client).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EventEnvelope {
    pub protocol_version: u32,
    pub event_id: String,
    /// Sequence number of persisted events; `None` for ephemeral events.
    pub seq: Option<u64>,
    pub event_type: String,
    pub occurred_at: String,
    pub project_id: Option<String>,
    pub conversation_id: Option<String>,
    pub execution_id: Option<String>,
    pub payload: Value,
}

/// Error categories with their JSON-RPC codes and stable string codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    ParseError,
    InvalidRequest,
    MethodNotFound,
    InvalidParams,
    Internal,
    UnsupportedVersion,
    HandshakeRequired,
    HandshakeAlreadyDone,
    MessageTooLarge,
    NotFound,
    Conflict,
    Validation,
    ShuttingDown,
}

impl ErrorCode {
    /// JSON-RPC numeric code.
    pub fn rpc_code(self) -> i32 {
        match self {
            Self::ParseError => -32700,
            Self::InvalidRequest => -32600,
            Self::MethodNotFound => -32601,
            Self::InvalidParams => -32602,
            Self::Internal => -32603,
            Self::UnsupportedVersion => -32001,
            Self::HandshakeRequired => -32002,
            Self::HandshakeAlreadyDone => -32003,
            Self::MessageTooLarge => -32005,
            Self::NotFound => -32004,
            Self::Conflict => -32009,
            Self::Validation => -32022,
            Self::ShuttingDown => -32050,
        }
    }

    /// Stable dotted code carried in `ErrorData::error_code` when no
    /// domain-specific code is given.
    pub fn default_code(self) -> &'static str {
        match self {
            Self::ParseError => "protocol.parse_error",
            Self::InvalidRequest => "protocol.invalid_request",
            Self::MethodNotFound => "protocol.unknown_command",
            Self::InvalidParams => "protocol.invalid_params",
            Self::Internal => "runtime.internal",
            Self::UnsupportedVersion => "protocol.unsupported_version",
            Self::HandshakeRequired => "protocol.handshake_required",
            Self::HandshakeAlreadyDone => "protocol.handshake_already_done",
            Self::MessageTooLarge => "protocol.message_too_large",
            Self::NotFound => "resource.not_found",
            Self::Conflict => "resource.conflict",
            Self::Validation => "validation.failed",
            Self::ShuttingDown => "runtime.shutting_down",
        }
    }

    pub fn retryable(self) -> bool {
        matches!(self, Self::Internal | Self::ShuttingDown)
    }
}

// ---------------------------------------------------------------------------
// Command payloads
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HandshakeRequest {
    pub protocol_versions: Vec<u32>,
    pub client: String,
    pub client_version: String,
    /// Random per-launch value echoed back by the runtime.
    pub nonce: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HandshakeResult {
    pub protocol_version: u32,
    pub runtime_version: String,
    pub capabilities: Vec<String>,
    pub nonce: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StatusResult {
    pub runtime_version: String,
    pub protocol_version: u32,
    pub uptime_ms: u64,
    pub schema_version: u32,
    pub project_count: u64,
    pub latest_event_seq: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Ack {
    pub ok: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Active,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub repository_path: String,
    pub default_branch: Option<String>,
    pub status: ProjectStatus,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectCreateRequest {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// Absolute path to an existing directory.
    pub repository_path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectCreateResult {
    pub project: Project,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectGetRequest {
    pub project_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectGetResult {
    pub project: Project,
    /// Whether the repository directory still exists.
    pub repository_available: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectListResult {
    pub projects: Vec<Project>,
}

/// `scope` is `"global"` or a project id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsGetRequest {
    pub scope: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsGetResult {
    pub value: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsSetRequest {
    pub scope: String,
    pub key: String,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventsResyncRequest {
    pub after_seq: u64,
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EventsResyncResult {
    pub events: Vec<EventEnvelope>,
    pub latest_seq: u64,
    pub has_more: bool,
}

/// Bundle of every protocol type, used only to export one JSON Schema document
/// from which TypeScript types are generated.
#[derive(JsonSchema)]
#[allow(dead_code)]
pub struct ProtocolTypes {
    rpc_request: RpcRequest,
    rpc_success: RpcSuccess,
    rpc_failure: RpcFailure,
    event_envelope: EventEnvelope,
    handshake_request: HandshakeRequest,
    handshake_result: HandshakeResult,
    status_result: StatusResult,
    ack: Ack,
    project: Project,
    project_create_request: ProjectCreateRequest,
    project_create_result: ProjectCreateResult,
    project_get_request: ProjectGetRequest,
    project_get_result: ProjectGetResult,
    project_list_result: ProjectListResult,
    settings_get_request: SettingsGetRequest,
    settings_get_result: SettingsGetResult,
    settings_set_request: SettingsSetRequest,
    events_resync_request: EventsResyncRequest,
    events_resync_result: EventsResyncResult,
}

/// Machine-readable description of the protocol for code generation.
pub fn export_document() -> Value {
    serde_json::json!({
        "protocol_version": PROTOCOL_VERSION,
        "max_message_bytes": MAX_MESSAGE_BYTES,
        "commands": commands::ALL,
        "renderer_commands": commands::RENDERER_ALLOWED,
        "event_types": events::ALL,
        "schema": schemars::schema_for!(ProtocolTypes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_commands_are_a_subset_of_all() {
        for c in commands::RENDERER_ALLOWED {
            assert!(commands::ALL.contains(c), "{c} missing from ALL");
        }
        assert!(!commands::RENDERER_ALLOWED.contains(&commands::APP_HANDSHAKE));
        assert!(!commands::RENDERER_ALLOWED.contains(&commands::APP_SHUTDOWN));
    }

    #[test]
    fn request_rejects_unknown_fields() {
        let raw = r#"{"jsonrpc":"2.0","id":"1","method":"project.list","params":{"protocol_version":1,"payload":{}},"extra":1}"#;
        assert!(serde_json::from_str::<RpcRequest>(raw).is_err());
    }

    #[test]
    fn export_document_lists_every_command() {
        let doc = export_document();
        assert_eq!(
            doc["commands"].as_array().unwrap().len(),
            commands::ALL.len()
        );
        assert!(doc["schema"].is_object());
    }
}
