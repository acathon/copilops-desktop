//! Deterministic provider for tests and offline development (debug builds only).
//! It echoes the prompt word by word. Prompts containing `[fail]` fail, and
//! prompts containing `[slow]` stream slowly so cancellation can be exercised.

use super::{ChatProvider, DEFAULT_MODEL, ToolCall, TurnEvent, TurnRequest};
use async_trait::async_trait;
use copilops_protocol::ExecutionMode;
use copilops_protocol::{CopilotStatus, ModelInfo};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// `[tool NAME {json}]` directives in a prompt: the fake agent calls these
/// tools through the runtime, so tests exercise the real tool path.
pub fn tool_directives(prompt: &str) -> Vec<(String, Value)> {
    let mut found = Vec::new();
    // Reports of earlier tasks quote their directives: those ran already.
    let mut rest = prompt
        .split(crate::orchestrator::EARLIER_RESULTS)
        .next()
        .unwrap_or_default();
    while let Some(start) = rest.find("[tool ") {
        let after = &rest[start + 6..];
        let Some(space) = after.find(' ') else { break };
        let name = after[..space].to_string();
        let json = &after[space + 1..];
        let mut stream = serde_json::Deserializer::from_str(json).into_iter::<Value>();
        match stream.next() {
            Some(Ok(value)) => {
                let used = stream.byte_offset();
                found.push((name, value));
                rest = &json[used..];
            }
            _ => rest = json,
        }
    }
    found
}

#[derive(Default)]
pub struct FakeProvider {
    cancelled: Arc<Mutex<HashSet<String>>>,
}

impl FakeProvider {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ChatProvider for FakeProvider {
    fn name(&self) -> &'static str {
        "fake"
    }

    async fn status(&self, _refresh: bool) -> CopilotStatus {
        CopilotStatus {
            cli_available: true,
            cli_version: Some("fake".into()),
            signed_in: true,
            login: Some("fake-user".into()),
            models: vec![
                ModelInfo {
                    id: DEFAULT_MODEL.into(),
                    name: "Auto".into(),
                },
                ModelInfo {
                    id: "fake-fast".into(),
                    name: "Fake fast".into(),
                },
            ],
            default_model: DEFAULT_MODEL.into(),
            message: None,
        }
    }

    async fn sign_in(&self) -> CopilotStatus {
        self.status(true).await
    }

    async fn start_turn(&self, request: TurnRequest) -> Result<mpsc::Receiver<TurnEvent>, String> {
        let (tx, rx) = mpsc::channel(64);
        let cancelled = Arc::clone(&self.cancelled);
        if let Ok(mut set) = cancelled.lock() {
            set.remove(&request.conversation_id);
        }
        tokio::spawn(async move {
            if request.provider_session_id.is_none() {
                let _ = tx
                    .send(TurnEvent::SessionBound(format!(
                        "fake-{}",
                        request.conversation_id
                    )))
                    .await;
            }
            if request.prompt.contains("[fail]") {
                let _ = tx
                    .send(TurnEvent::Failed("Simulated provider failure".into()))
                    .await;
                return;
            }
            let delay = if request.prompt.contains("[slow]") {
                300
            } else if request.prompt.contains("[steady]") {
                40
            } else {
                5
            };
            let mode = match request.execution_mode {
                ExecutionMode::Plan => "[plan] ",
                ExecutionMode::Ask => "",
            };
            let mut reply = format!("{mode}You said: {}", request.prompt.trim());
            if let Some(executor) = &request.tools {
                for (name, arguments) in tool_directives(&request.prompt) {
                    let output = executor
                        .execute(ToolCall {
                            conversation_id: request.conversation_id.clone(),
                            call_id: format!("fake-{name}"),
                            name: name.clone(),
                            arguments,
                        })
                        .await;
                    let text: String = output.text.chars().take(400).collect();
                    reply.push_str(&format!(
                        "\n\n[{name}] {}: {text}",
                        if output.ok { "ok" } else { "failed" }
                    ));
                }
            }
            let mut sent = String::new();
            for word in reply.split_inclusive(' ') {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                let is_cancelled = cancelled
                    .lock()
                    .map(|s| s.contains(&request.conversation_id))
                    .unwrap_or(false);
                if is_cancelled {
                    let _ = tx.send(TurnEvent::Cancelled).await;
                    return;
                }
                sent.push_str(word);
                if tx.send(TurnEvent::Delta(word.to_string())).await.is_err() {
                    return;
                }
            }
            let _ = tx.send(TurnEvent::Completed(sent)).await;
        });
        Ok(rx)
    }

    async fn cancel(&self, conversation_id: &str) {
        if let Ok(mut set) = self.cancelled.lock() {
            set.insert(conversation_id.to_string());
        }
    }

    async fn shutdown(&self) {}
}
