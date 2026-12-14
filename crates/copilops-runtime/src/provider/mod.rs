//! Agent provider boundary (docs/COPILOT_INTEGRATION.md §3). The rest of the
//! runtime depends on these types only, never on provider SDK types.

pub mod copilot;
pub mod fake;

use async_trait::async_trait;
use copilops_protocol::{CopilotStatus, ExecutionMode};
use std::path::PathBuf;
use tokio::sync::mpsc;

/// Model used when neither the request nor the conversation names one.
pub const DEFAULT_MODEL: &str = "auto";

/// One assistant turn to run for a conversation.
#[derive(Debug, Clone)]
pub struct TurnRequest {
    pub conversation_id: String,
    /// Provider session to continue, if the conversation already has one.
    pub provider_session_id: Option<String>,
    pub working_directory: PathBuf,
    pub model: String,
    pub execution_mode: ExecutionMode,
    /// The user's message with any attached project files appended.
    pub prompt: String,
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
    async fn shutdown(&self);
}
