//! Agent provider boundary (docs/COPILOT_INTEGRATION.md §3). The rest of the
//! runtime depends on these types only, never on provider SDK types.

pub mod copilot;
pub mod fake;

use async_trait::async_trait;
use copilops_protocol::{CopilotStatus, ExecutionMode};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Model used when neither the request nor the conversation names one.
pub const DEFAULT_MODEL: &str = "auto";

/// A tool the runtime offers to the agent (executed by the runtime, never by the provider).
#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON Schema of the arguments.
    pub parameters: Value,
}

/// A tool call requested by the agent.
#[derive(Debug, Clone)]
pub struct ToolCall {
    pub conversation_id: String,
    pub call_id: String,
    pub name: String,
    pub arguments: Value,
}

/// What the agent sees as the tool's result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub ok: bool,
    pub text: String,
}

/// The runtime's tool authority: providers forward every tool call here.
#[async_trait]
pub trait ToolExecutor: Send + Sync {
    fn specs(&self) -> Vec<ToolSpec>;
    async fn execute(&self, call: ToolCall) -> ToolOutput;
}

/// One assistant turn to run for a conversation.
#[derive(Clone)]
pub struct TurnRequest {
    pub conversation_id: String,
    /// Provider session to continue, if the conversation already has one.
    pub provider_session_id: Option<String>,
    pub working_directory: PathBuf,
    pub model: String,
    pub execution_mode: ExecutionMode,
    /// The user's message with any attached project files appended.
    pub prompt: String,
    /// Tools for Code conversations; `None` means no tools at all.
    pub tools: Option<Arc<dyn ToolExecutor>>,
    /// Extra system instructions (project context, user instructions).
    pub instructions: Option<String>,
}

impl std::fmt::Debug for TurnRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TurnRequest")
            .field("conversation_id", &self.conversation_id)
            .field("model", &self.model)
            .field("execution_mode", &self.execution_mode)
            .field("tools", &self.tools.is_some())
            .finish_non_exhaustive()
    }
}

/// Normalized provider events for a turn. Exactly one of `Completed`, `Failed`
/// or `Cancelled` ends the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnEvent {
    /// The provider session backing the conversation (store it for continuation).
    SessionBound(String),
    Delta(String),
    Completed(String),
    Failed(String),
    Cancelled,
}

#[async_trait]
pub trait ChatProvider: Send + Sync {
    /// Stable provider name stored with conversations.
    fn name(&self) -> &'static str;
    async fn status(&self, refresh: bool) -> CopilotStatus;
    /// Runs the provider's official sign-in flow; returns the refreshed status.
    async fn sign_in(&self) -> CopilotStatus;
    async fn start_turn(&self, request: TurnRequest) -> Result<mpsc::Receiver<TurnEvent>, String>;
    async fn cancel(&self, conversation_id: &str);
    /// Frees resources of a conversation that is finished for now (it can be
    /// continued later from its provider session id).
    async fn release(&self, _conversation_id: &str) {}
    async fn shutdown(&self);
}
