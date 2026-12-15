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
    pub const PROJECT_SET_PINNED: &str = "project.set_pinned";
    pub const SETTINGS_GET: &str = "settings.get";
    pub const SETTINGS_SET: &str = "settings.set";
    pub const COPILOT_GET_STATUS: &str = "copilot.get_status";
    pub const COPILOT_SIGN_IN: &str = "copilot.sign_in";
    pub const CONVERSATION_CREATE: &str = "conversation.create";
    pub const CONVERSATION_LIST: &str = "conversation.list";
    pub const CONVERSATION_GET: &str = "conversation.get";
    pub const CONVERSATION_SEND_MESSAGE: &str = "conversation.send_message";
    pub const CONVERSATION_CANCEL: &str = "conversation.cancel";
    pub const APPROVAL_LIST: &str = "approval.list";
    pub const APPROVAL_DECIDE: &str = "approval.decide";
    pub const GIT_STATUS: &str = "git.status";
    pub const GIT_DIFF: &str = "git.diff";
    pub const FILE_LIST: &str = "file.list";
    pub const FILE_READ: &str = "file.read";
    pub const FILE_WRITE: &str = "file.write";
    pub const TERMINAL_RUN: &str = "terminal.run";
    pub const TERMINAL_CANCEL: &str = "terminal.cancel";
    pub const AGENT_LIST: &str = "agent.list";
    pub const EXECUTION_LIST: &str = "execution.list";
    pub const TASK_LIST: &str = "task.list";
    pub const TASK_CREATE: &str = "task.create";
    pub const TASK_START: &str = "task.start";
    pub const TASK_CANCEL: &str = "task.cancel";

    /// Every command the runtime accepts.
    pub const ALL: &[&str] = &[
        APP_HANDSHAKE,
        APP_GET_STATUS,
        APP_SHUTDOWN,
        EVENTS_RESYNC,
        PROJECT_LIST,
        PROJECT_CREATE,
        PROJECT_GET,
        PROJECT_SET_PINNED,
        SETTINGS_GET,
        SETTINGS_SET,
        COPILOT_GET_STATUS,
        COPILOT_SIGN_IN,
        CONVERSATION_CREATE,
        CONVERSATION_LIST,
        CONVERSATION_GET,
        CONVERSATION_SEND_MESSAGE,
        CONVERSATION_CANCEL,
        APPROVAL_LIST,
        APPROVAL_DECIDE,
        GIT_STATUS,
        GIT_DIFF,
        FILE_LIST,
        FILE_READ,
        FILE_WRITE,
        TERMINAL_RUN,
        TERMINAL_CANCEL,
        AGENT_LIST,
        EXECUTION_LIST,
        TASK_LIST,
        TASK_CREATE,
        TASK_START,
        TASK_CANCEL,
    ];

    /// Commands the renderer may send. Lifecycle commands are reserved for the
    /// Electron main process (it performs the handshake and shutdown itself).
    pub const RENDERER_ALLOWED: &[&str] = &[
        APP_GET_STATUS,
        EVENTS_RESYNC,
        PROJECT_LIST,
        PROJECT_CREATE,
        PROJECT_GET,
        PROJECT_SET_PINNED,
        SETTINGS_GET,
        SETTINGS_SET,
        COPILOT_GET_STATUS,
        COPILOT_SIGN_IN,
        CONVERSATION_CREATE,
        CONVERSATION_LIST,
        CONVERSATION_GET,
        CONVERSATION_SEND_MESSAGE,
        CONVERSATION_CANCEL,
        APPROVAL_LIST,
        APPROVAL_DECIDE,
        GIT_STATUS,
        GIT_DIFF,
        FILE_LIST,
        FILE_READ,
        FILE_WRITE,
        TERMINAL_RUN,
        TERMINAL_CANCEL,
        AGENT_LIST,
        EXECUTION_LIST,
        TASK_LIST,
        TASK_CREATE,
        TASK_START,
        TASK_CANCEL,
    ];
}

/// Event type names.
pub mod events {
    pub const RUNTIME_STATUS_CHANGED: &str = "runtime.status_changed";
    pub const PROJECT_CREATED: &str = "project.created";
    /// Persisted: project metadata changed (for example pinned or unpinned).
    pub const PROJECT_UPDATED: &str = "project.updated";
    pub const SETTING_CHANGED: &str = "setting.changed";
    /// Persisted: a conversation was created.
    pub const CONVERSATION_CREATED: &str = "conversation.created";
    /// Persisted: a user or assistant message was stored (also carries title/model updates).
    pub const CONVERSATION_MESSAGE_ADDED: &str = "conversation.message_added";
    /// Ephemeral: an assistant turn started.
    pub const CONVERSATION_TURN_STARTED: &str = "conversation.turn_started";
    /// Ephemeral: streamed assistant text.
    pub const CONVERSATION_MESSAGE_DELTA: &str = "conversation.message_delta";
    /// Ephemeral: the assistant turn ended (completed, cancelled or failed).
    pub const CONVERSATION_TURN_FINISHED: &str = "conversation.turn_finished";
    /// Ephemeral: Copilot availability or sign-in state changed.
    pub const COPILOT_STATUS_CHANGED: &str = "copilot.status_changed";
    /// Ephemeral: an agent tool call started, changed state or finished.
    pub const CONVERSATION_TOOL_ACTIVITY: &str = "conversation.tool_activity";
    /// Persisted: an agent operation is waiting for the user's decision.
    pub const APPROVAL_REQUESTED: &str = "approval.requested";
    /// Persisted: an approval was approved, rejected, expired or cancelled.
    pub const APPROVAL_DECIDED: &str = "approval.decided";
    /// Ephemeral: files in a project were changed through CopilOps.
    pub const PROJECT_FILES_CHANGED: &str = "project.files_changed";
    /// Ephemeral: output of a terminal command.
    pub const TERMINAL_OUTPUT: &str = "terminal.output";
    /// Ephemeral: a terminal command ended.
    pub const TERMINAL_EXITED: &str = "terminal.exited";
    /// Persisted: a task was created or changed.
    pub const TASK_UPDATED: &str = "task.updated";
    /// Ephemeral: an agent execution started, changed state or ended.
    pub const EXECUTION_UPDATED: &str = "execution.updated";

    pub const ALL: &[&str] = &[
        RUNTIME_STATUS_CHANGED,
        PROJECT_CREATED,
        PROJECT_UPDATED,
        SETTING_CHANGED,
        CONVERSATION_CREATED,
        CONVERSATION_MESSAGE_ADDED,
        CONVERSATION_TURN_STARTED,
        CONVERSATION_MESSAGE_DELTA,
        CONVERSATION_TURN_FINISHED,
        COPILOT_STATUS_CHANGED,
        CONVERSATION_TOOL_ACTIVITY,
        APPROVAL_REQUESTED,
        APPROVAL_DECIDED,
        PROJECT_FILES_CHANGED,
        TERMINAL_OUTPUT,
        TERMINAL_EXITED,
        TASK_UPDATED,
        EXECUTION_UPDATED,
    ];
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
    /// Pinned to the top of the sidebar.
    pub pinned: bool,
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
    /// Repository instruction files that the agent reads (e.g. `AGENTS.md`).
    pub instruction_files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectListResult {
    pub projects: Vec<Project>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectSetPinnedRequest {
    pub project_id: String,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectResult {
    pub project: Project,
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

// ---------------------------------------------------------------------------
// Copilot provider
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
}

/// Availability of the Copilot provider as seen by the runtime.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CopilotStatus {
    /// The Copilot CLI was found and its signature verified.
    pub cli_available: bool,
    pub cli_version: Option<String>,
    pub signed_in: bool,
    /// GitHub login of the signed-in account (shown to the user only).
    pub login: Option<String>,
    pub models: Vec<ModelInfo>,
    pub default_model: String,
    /// Human-readable explanation when unavailable or signed out.
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CopilotGetStatusRequest {
    /// Bypass the cached status (re-reads sign-in state and models).
    #[serde(default)]
    pub refresh: bool,
}

// ---------------------------------------------------------------------------
// Conversations
// ---------------------------------------------------------------------------

/// The two working modes. A Work conversation has no project and no repository
/// context; a Code conversation belongs to exactly one project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SessionType {
    Work,
    Code,
}

/// How the agent should handle a message. Tools stay denied in every mode until
/// the harness authorizes them (Phase 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    /// Answer the request directly.
    Ask,
    /// Produce a plan before any change is made.
    Plan,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Conversation {
    pub id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub session_type: SessionType,
    pub model: Option<String>,
    /// The agent that answers in this conversation.
    pub agent_id: String,
    /// Set when this is an agent's working conversation for a delegated task.
    pub task_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MessageRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    Complete,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    pub sequence: u64,
    pub role: MessageRole,
    pub content: String,
    pub status: MessageStatus,
    pub error: Option<String>,
    pub model: Option<String>,
    /// Project files attached to a user message, relative to the project folder.
    pub attachments: Vec<String>,
    pub execution_mode: Option<ExecutionMode>,
    /// Tool calls the agent made while writing an assistant message.
    pub activity: Vec<ToolActivity>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConversationCreateRequest {
    /// The project of a Code conversation; omit it for a Work conversation.
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ConversationResult {
    pub conversation: Conversation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConversationListRequest {
    /// Only this project's conversations.
    #[serde(default)]
    pub project_id: Option<String>,
    /// Only conversations of this mode.
    #[serde(default)]
    pub session_type: Option<SessionType>,
    /// At most this many, most recently updated first (default 200).
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ConversationListResult {
    pub conversations: Vec<Conversation>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConversationGetRequest {
    pub conversation_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ConversationGetResult {
    pub conversation: Conversation,
    pub messages: Vec<Message>,
    /// Present while an assistant turn is streaming: the text received so far.
    pub streaming: Option<StreamingTurn>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StreamingTurn {
    pub turn_id: String,
    pub content: String,
    pub activity: Vec<ToolActivity>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SendMessageRequest {
    pub conversation_id: String,
    pub content: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub execution_mode: Option<ExecutionMode>,
    /// Files to attach: absolute paths inside the conversation's project folder.
    #[serde(default)]
    pub attachments: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SendMessageResult {
    pub user_message: Message,
    pub turn_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConversationCancelRequest {
    pub conversation_id: String,
}

/// `conversation.message_delta` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MessageDeltaPayload {
    pub conversation_id: String,
    pub turn_id: String,
    pub delta: String,
}

/// `conversation.turn_finished` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TurnFinishedPayload {
    pub conversation_id: String,
    pub turn_id: String,
    pub status: MessageStatus,
    pub error: Option<String>,
}

/// `conversation.message_added` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MessageAddedPayload {
    pub conversation: Conversation,
    pub message: Message,
}

// ---------------------------------------------------------------------------
// Agent tools and approvals
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActivityStatus {
    Running,
    AwaitingApproval,
    Succeeded,
    Failed,
    Denied,
}

/// One agent tool call as shown in the conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ToolActivity {
    /// The tool invocation id.
    pub id: String,
    pub tool: String,
    /// Short human description, e.g. "Read src/main.rs".
    pub title: String,
    pub status: ActivityStatus,
    /// Result summary or the reason a call failed or was denied.
    pub detail: Option<String>,
    pub approval_id: Option<String>,
    /// Unified diff of a proposed or applied file change.
    pub diff: Option<String>,
    /// Markdown shown for review when there is no diff (e.g. a task plan).
    pub details: Option<String>,
}

/// `conversation.tool_activity` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ToolActivityPayload {
    pub conversation_id: String,
    pub turn_id: String,
    pub activity: ToolActivity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Rejected,
    Expired,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

/// An agent operation that needs the user's decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Approval {
    pub id: String,
    pub project_id: String,
    pub conversation_id: Option<String>,
    pub execution_id: String,
    pub tool: String,
    pub title: String,
    pub path: Option<String>,
    pub diff: Option<String>,
    pub details: Option<String>,
    /// Display name of the agent that asks.
    pub agent_name: String,
    pub risk_level: RiskLevel,
    pub status: ApprovalStatus,
    pub created_at: String,
    pub expires_at: String,
    pub decided_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApprovalListRequest {
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub status: Option<ApprovalStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ApprovalListResult {
    pub approvals: Vec<Approval>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Approve,
    Reject,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApprovalDecideRequest {
    pub approval_id: String,
    pub decision: ApprovalDecision,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ApprovalResult {
    pub approval: Approval,
}

// ---------------------------------------------------------------------------
// Git, files and terminal (user-initiated, scoped to one project)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GitFileStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
    Untracked,
    Conflicted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GitFileChange {
    /// Path relative to the repository root, with forward slashes.
    pub path: String,
    pub original_path: Option<String>,
    pub status: GitFileStatus,
    /// The change is staged in the index.
    pub staged: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GitStatusRequest {
    pub project_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GitStatusResult {
    /// Git was found on this machine.
    pub available: bool,
    pub is_repository: bool,
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub changes: Vec<GitFileChange>,
    /// More changes exist than were returned.
    pub truncated: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GitDiffRequest {
    pub project_id: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub staged: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GitDiffResult {
    pub diff: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    File,
    Directory,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FileEntry {
    pub name: String,
    /// Path relative to the project folder, with forward slashes.
    pub path: String,
    pub kind: FileKind,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileListRequest {
    pub project_id: String,
    /// Folder relative to the project; omit for the project folder.
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FileListResult {
    pub path: String,
    pub entries: Vec<FileEntry>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileReadRequest {
    pub project_id: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FileReadResult {
    pub path: String,
    pub content: String,
    /// SHA-256 of the content; pass it back to `file.write` to detect concurrent changes.
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileWriteRequest {
    pub project_id: String,
    pub path: String,
    pub content: String,
    #[serde(default)]
    pub expected_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FileWriteResult {
    pub path: String,
    pub sha256: String,
}

/// `project.files_changed` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FilesChangedPayload {
    pub project_id: String,
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TerminalRunRequest {
    pub project_id: String,
    pub command: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TerminalRunResult {
    pub run_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TerminalCancelRequest {
    pub run_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TerminalStream {
    Stdout,
    Stderr,
}

/// `terminal.output` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TerminalOutputPayload {
    pub run_id: String,
    pub project_id: String,
    pub stream: TerminalStream,
    pub data: String,
}

/// `terminal.exited` payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TerminalExitedPayload {
    pub run_id: String,
    pub project_id: String,
    pub exit_code: Option<i32>,
    pub cancelled: bool,
}

// ---------------------------------------------------------------------------
// Agents, tasks and executions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentDefinition {
    pub id: String,
    pub version: u32,
    pub name: String,
    pub description: String,
    pub instructions: String,
    pub model: Option<String>,
    /// Tools the runtime allows this agent (enforced, not advisory).
    pub tools: Vec<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentListResult {
    pub agents: Vec<AgentDefinition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Backlog,
    Ready,
    InProgress,
    Review,
    Testing,
    Approval,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub status: TaskStatus,
    pub priority: i32,
    pub agent_id: String,
    pub agent_name: String,
    pub acceptance_criteria: Vec<String>,
    /// Ids of the tasks that must be done first.
    pub depends_on: Vec<String>,
    /// Starts on its own once every prerequisite is done.
    pub auto_start: bool,
    /// The conversation whose agent delegated this task.
    pub parent_conversation_id: Option<String>,
    /// The agent's working conversation (latest attempt).
    pub conversation_id: Option<String>,
    pub attempts: u32,
    /// The agent's final report.
    pub result: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskListRequest {
    #[serde(default)]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskListResult {
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskCreateRequest {
    pub project_id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub agent_id: String,
    #[serde(default)]
    pub acceptance_criteria: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// Queue it now (it still waits for its prerequisites).
    #[serde(default)]
    pub start: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskRequest {
    pub task_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TaskResult {
    pub task: Task,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStatus {
    Created,
    Queued,
    Starting,
    Running,
    WaitingForApproval,
    Paused,
    Validating,
    Succeeded,
    Failed,
    Cancelled,
    TimedOut,
}

/// One agent run (a turn of a Code conversation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Execution {
    pub id: String,
    pub project_id: String,
    pub conversation_id: Option<String>,
    pub title: String,
    pub task_id: Option<String>,
    pub parent_execution_id: Option<String>,
    pub agent_id: String,
    pub agent_name: String,
    pub provider: String,
    pub status: ExecutionStatus,
    pub tool_calls: u32,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExecutionListRequest {
    #[serde(default)]
    pub project_id: Option<String>,
    /// Most recent first; default 50, at most 200.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ExecutionListResult {
    pub executions: Vec<Execution>,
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
    project_set_pinned_request: ProjectSetPinnedRequest,
    project_result: ProjectResult,
    settings_get_request: SettingsGetRequest,
    settings_get_result: SettingsGetResult,
    settings_set_request: SettingsSetRequest,
    events_resync_request: EventsResyncRequest,
    events_resync_result: EventsResyncResult,
    copilot_status: CopilotStatus,
    copilot_get_status_request: CopilotGetStatusRequest,
    conversation: Conversation,
    message: Message,
    conversation_create_request: ConversationCreateRequest,
    conversation_result: ConversationResult,
    conversation_list_request: ConversationListRequest,
    conversation_list_result: ConversationListResult,
    conversation_get_request: ConversationGetRequest,
    conversation_get_result: ConversationGetResult,
    send_message_request: SendMessageRequest,
    send_message_result: SendMessageResult,
    conversation_cancel_request: ConversationCancelRequest,
    message_delta_payload: MessageDeltaPayload,
    turn_finished_payload: TurnFinishedPayload,
    message_added_payload: MessageAddedPayload,
    tool_activity_payload: ToolActivityPayload,
    approval_list_request: ApprovalListRequest,
    approval_list_result: ApprovalListResult,
    approval_decide_request: ApprovalDecideRequest,
    approval_result: ApprovalResult,
    git_status_request: GitStatusRequest,
    git_status_result: GitStatusResult,
    git_diff_request: GitDiffRequest,
    git_diff_result: GitDiffResult,
    file_list_request: FileListRequest,
    file_list_result: FileListResult,
    file_read_request: FileReadRequest,
    file_read_result: FileReadResult,
    file_write_request: FileWriteRequest,
    file_write_result: FileWriteResult,
    files_changed_payload: FilesChangedPayload,
    terminal_run_request: TerminalRunRequest,
    terminal_run_result: TerminalRunResult,
    terminal_cancel_request: TerminalCancelRequest,
    terminal_output_payload: TerminalOutputPayload,
    terminal_exited_payload: TerminalExitedPayload,
    agent_list_result: AgentListResult,
    task_list_request: TaskListRequest,
    task_list_result: TaskListResult,
    task_create_request: TaskCreateRequest,
    task_request: TaskRequest,
    task_result: TaskResult,
    execution_list_request: ExecutionListRequest,
    execution_list_result: ExecutionListResult,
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
