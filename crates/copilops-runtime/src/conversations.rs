//! Conversations: persistence, turn orchestration and streaming to the UI.
//! The provider produces events; this service decides what is stored and emitted.

use crate::api::EventSink;
use crate::error::{AppError, AppResult};
use crate::persistence::{Database, conversations as repo, events, projects};
use crate::provider::{ChatProvider, DEFAULT_MODEL, TurnEvent, TurnRequest};
use crate::time::{new_id, now_rfc3339};
use crate::validation;
use copilops_protocol::{
    Conversation, ConversationCreateRequest, ConversationGetResult, ConversationListResult,
    EventEnvelope, Message, MessageAddedPayload, MessageDeltaPayload, MessageRole, MessageStatus,
    SendMessageRequest, SendMessageResult, StreamingTurn, TurnFinishedPayload,
    events as event_types,
};
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub const DEFAULT_TITLE: &str = "New conversation";
pub const MAX_MESSAGE_CHARS: usize = 32_000;
const MAX_TITLE_CHARS: usize = 80;

struct ActiveTurn {
    turn_id: String,
    content: String,
}

#[derive(Clone)]
pub struct ConversationService {
    db: Database,
    provider: Arc<dyn ChatProvider>,
    sink: EventSink,
    active: Arc<Mutex<HashMap<String, ActiveTurn>>>,
}

fn title_from(content: &str) -> String {
    let line = content
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or(DEFAULT_TITLE)
        .trim();
    if line.chars().count() <= MAX_TITLE_CHARS {
        line.to_string()
    } else {
        format!(
            "{}…",
            line.chars().take(MAX_TITLE_CHARS - 1).collect::<String>()
        )
    }
}

fn validate_model(model: &str) -> AppResult<()> {
    let ok = !model.is_empty()
        && model.len() <= 100
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'));
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("model", "is not a valid model id"))
    }
}

impl ConversationService {
    pub fn new(db: Database, provider: Arc<dyn ChatProvider>, sink: EventSink) -> Self {
        Self {
            db,
            provider,
            sink,
            active: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    async fn project_dir(&self, project_id: &str) -> AppResult<PathBuf> {
        validation::uuid("project_id", project_id)?;
        let id = project_id.to_string();
        let project = self
            .db
            .call(move |conn| projects::get(conn, &id))
            .await?
            .ok_or_else(|| AppError::not_found("project.not_found", "Project not found"))?;
        Ok(PathBuf::from(project.repository_path))
    }

    async fn conversation(&self, conversation_id: &str) -> AppResult<Conversation> {
        validation::uuid("conversation_id", conversation_id)?;
        let id = conversation_id.to_string();
        self.db
            .call(move |conn| repo::get(conn, &id))
            .await?
            .ok_or_else(|| AppError::not_found("conversation.not_found", "Conversation not found"))
    }

    pub async fn create(
        &self,
        request: ConversationCreateRequest,
    ) -> AppResult<(Conversation, EventEnvelope)> {
        self.project_dir(&request.project_id).await?;
        let title = match request.title.as_deref().map(str::trim) {
            Some(t) if !t.is_empty() => title_from(t),
            _ => DEFAULT_TITLE.to_string(),
        };
        let now = now_rfc3339();
        let conversation = Conversation {
            id: new_id(),
            project_id: Some(request.project_id.clone()),
            title,
            session_type: "code".into(),
            model: None,
            created_at: now.clone(),
            updated_at: now,
        };
        let provider = self.provider.name();
        let stored = conversation.clone();
        let event = self
            .db
            .call(move |conn| {
                let tx = conn.transaction()?;
                repo::insert(&tx, &stored, provider)?;
                let event = events::append(
                    &tx,
                    event_types::CONVERSATION_CREATED,
                    stored.project_id.as_deref(),
                    json!({ "conversation": &stored }),
                )?;
                tx.commit()?;
                Ok(event)
            })
            .await?;
        Ok((conversation, event))
    }

    pub async fn list(&self, project_id: &str) -> AppResult<ConversationListResult> {
        self.project_dir(project_id).await?;
        let id = project_id.to_string();
        let conversations = self
            .db
            .call(move |conn| repo::list_for_project(conn, &id))
            .await?;
        Ok(ConversationListResult { conversations })
    }

    pub async fn get(&self, conversation_id: &str) -> AppResult<ConversationGetResult> {
        let conversation = self.conversation(conversation_id).await?;
        let id = conversation.id.clone();
        let messages = self.db.call(move |conn| repo::messages(conn, &id)).await?;
        let streaming = self
            .active
            .lock()
            .map_err(|_| AppError::internal("turns", "mutex poisoned"))?
            .get(conversation_id)
            .map(|t| StreamingTurn {
                turn_id: t.turn_id.clone(),
                content: t.content.clone(),
            });
        Ok(ConversationGetResult {
            conversation,
            messages,
            streaming,
        })
    }

    pub async fn send(
        &self,
        request: SendMessageRequest,
    ) -> AppResult<(SendMessageResult, Vec<EventEnvelope>)> {
        let content = request.content.trim().to_string();
        if content.is_empty() {
            return Err(AppError::validation("content", "must not be empty"));
        }
        if content.chars().count() > MAX_MESSAGE_CHARS {
            return Err(AppError::validation(
                "content",
                format!("must be at most {MAX_MESSAGE_CHARS} characters"),
            ));
        }
        let conversation = self.conversation(&request.conversation_id).await?;
        let project_id = conversation.project_id.clone().ok_or_else(|| {
            AppError::validation("conversation_id", "conversation has no project")
        })?;
        let working_directory = self.project_dir(&project_id).await?;
        if !working_directory.is_dir() {
            return Err(AppError::conflict(
                "project.repository_unavailable",
                "The project folder can no longer be found",
            ));
        }
        let model = request
            .model
            .clone()
            .or_else(|| conversation.model.clone())
            .unwrap_or_else(|| DEFAULT_MODEL.to_string());
        validate_model(&model)?;

        let turn_id = new_id();
        {
            let mut active = self
                .active
                .lock()
                .map_err(|_| AppError::internal("turns", "mutex poisoned"))?;
            if active.contains_key(&conversation.id) {
                return Err(AppError::conflict(
                    "conversation.turn_in_progress",
                    "Wait for the current reply to finish or stop it first",
                ));
            }
            active.insert(
                conversation.id.clone(),
                ActiveTurn {
                    turn_id: turn_id.clone(),
                    content: String::new(),
                },
            );
        }

        let now = now_rfc3339();
        let title = if conversation.title == DEFAULT_TITLE {
            title_from(&content)
        } else {
            conversation.title.clone()
        };
        let mut user_message = Message {
            id: new_id(),
            conversation_id: conversation.id.clone(),
            sequence: 0,
            role: MessageRole::User,
            content: content.clone(),
            status: MessageStatus::Complete,
            error: None,
            model: Some(model.clone()),
            created_at: now.clone(),
        };
        let mut updated = conversation.clone();
        updated.title = title;
        updated.model = Some(model.clone());
        updated.updated_at = now.clone();
        let persisted = {
            let (mut message, updated) = (user_message.clone(), updated.clone());
            self.db
                .call(move |conn| {
                    let tx = conn.transaction()?;
                    repo::append_message(&tx, &mut message)?;
                    repo::touch(
                        &tx,
                        &updated.id,
                        &updated.title,
                        updated.model.as_deref().unwrap_or(DEFAULT_MODEL),
                        &updated.updated_at,
                    )?;
                    let event = events::append(
                        &tx,
                        event_types::CONVERSATION_MESSAGE_ADDED,
                        updated.project_id.as_deref(),
                        serde_json::to_value(MessageAddedPayload {
                            conversation: updated.clone(),
                            message: message.clone(),
                        })?,
                    )?;
                    tx.commit()?;
                    Ok((message, event))
                })
                .await
        };
        let (stored_message, added_event) = match persisted {
            Ok(value) => value,
            Err(e) => {
                if let Ok(mut active) = self.active.lock() {
                    active.remove(&conversation.id);
                }
                return Err(e);
            }
        };
        user_message = stored_message;

        let started = events::ephemeral(
            event_types::CONVERSATION_TURN_STARTED,
            Some(&project_id),
            json!({ "conversation_id": conversation.id, "turn_id": turn_id, "model": model }),
        );
        let provider_session_id = {
            let id = conversation.id.clone();
            self.db
                .call(move |conn| repo::provider_session_id(conn, &id))
                .await
                .unwrap_or(None)
        };
        let request = TurnRequest {
            conversation_id: conversation.id.clone(),
            provider_session_id,
            working_directory,
            model: model.clone(),
            prompt: content,
        };
        let service = self.clone();
        let turn = turn_id.clone();
        tokio::spawn(async move {
            service
                .run_turn(updated, project_id, turn, model, request)
                .await
        });
        Ok((
            SendMessageResult {
                user_message,
                turn_id,
            },
            vec![added_event, started],
        ))
    }

    pub async fn cancel(&self, conversation_id: &str) -> AppResult<()> {
        self.conversation(conversation_id).await?;
        let in_progress = self
            .active
            .lock()
            .map_err(|_| AppError::internal("turns", "mutex poisoned"))?
            .contains_key(conversation_id);
        if in_progress {
            self.provider.cancel(conversation_id).await;
        }
        Ok(())
    }

    async fn run_turn(
        &self,
        conversation: Conversation,
        project_id: String,
        turn_id: String,
        model: String,
        request: TurnRequest,
    ) {
        let conversation_id = conversation.id.clone();
        let (status, content, error) = match self.provider.start_turn(request).await {
            Err(message) => (MessageStatus::Failed, String::new(), Some(message)),
            Ok(mut rx) => {
                let mut partial = String::new();
                let mut end = None;
                while let Some(event) = rx.recv().await {
                    match event {
                        TurnEvent::SessionBound(session_id) => {
                            let id = conversation_id.clone();
                            if let Err(e) = self
                                .db
                                .call(move |conn| {
                                    repo::set_provider_session_id(conn, &id, &session_id)
                                })
                                .await
                            {
                                tracing::warn!(error = %e, "could not store provider session id");
                            }
                        }
                        TurnEvent::Delta(delta) => {
                            partial.push_str(&delta);
                            if let Ok(mut active) = self.active.lock()
                                && let Some(turn) = active.get_mut(&conversation_id)
                            {
                                turn.content.push_str(&delta);
                            }
                            let payload = MessageDeltaPayload {
                                conversation_id: conversation_id.clone(),
                                turn_id: turn_id.clone(),
                                delta,
                            };
                            self.sink
                                .emit(&events::ephemeral(
                                    event_types::CONVERSATION_MESSAGE_DELTA,
                                    Some(&project_id),
                                    serde_json::to_value(payload).unwrap_or_default(),
                                ))
                                .await;
                        }
                        TurnEvent::Completed(text) => {
                            end = Some((
                                MessageStatus::Complete,
                                if text.is_empty() {
                                    partial.clone()
                                } else {
                                    text
                                },
                                None,
                            ));
                            break;
                        }
                        TurnEvent::Failed(message) => {
                            end = Some((MessageStatus::Failed, partial.clone(), Some(message)));
                            break;
                        }
                        TurnEvent::Cancelled => {
                            end = Some((MessageStatus::Cancelled, partial.clone(), None));
                            break;
                        }
                    }
                }
                end.unwrap_or((
                    MessageStatus::Failed,
                    partial,
                    Some("The provider stopped unexpectedly.".into()),
                ))
            }
        };

        let now = now_rfc3339();
        let mut assistant = Message {
            id: new_id(),
            conversation_id: conversation_id.clone(),
            sequence: 0,
            role: MessageRole::Assistant,
            content,
            status,
            error: error.clone(),
            model: Some(model),
            created_at: now.clone(),
        };
        let mut updated = conversation;
        updated.updated_at = now;
        let stored = {
            let (mut message, updated) = (assistant.clone(), updated.clone());
            self.db
                .call(move |conn| {
                    let tx = conn.transaction()?;
                    repo::append_message(&tx, &mut message)?;
                    repo::touch(
                        &tx,
                        &updated.id,
                        &updated.title,
                        updated.model.as_deref().unwrap_or(DEFAULT_MODEL),
                        &updated.updated_at,
                    )?;
                    let event = events::append(
                        &tx,
                        event_types::CONVERSATION_MESSAGE_ADDED,
                        updated.project_id.as_deref(),
                        serde_json::to_value(MessageAddedPayload {
                            conversation: updated.clone(),
                            message: message.clone(),
                        })?,
                    )?;
                    tx.commit()?;
                    Ok((message, event))
                })
                .await
        };
        if let Ok(mut active) = self.active.lock() {
            active.remove(&conversation_id);
        }
        match stored {
            Ok((message, event)) => {
                assistant = message;
                self.sink.emit(&event).await;
            }
            Err(e) => tracing::error!(error = %e, "could not store the assistant message"),
        }
        let finished = TurnFinishedPayload {
            conversation_id,
            turn_id,
            status: assistant.status,
            error,
        };
        self.sink
            .emit(&events::ephemeral(
                event_types::CONVERSATION_TURN_FINISHED,
                Some(&project_id),
                serde_json::to_value(finished).unwrap_or_default(),
            ))
            .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_use_the_first_non_empty_line() {
        assert_eq!(title_from("\n  Fix the parser\nmore"), "Fix the parser");
        let long = "x".repeat(200);
        assert_eq!(title_from(&long).chars().count(), MAX_TITLE_CHARS);
    }

    #[test]
    fn model_ids_are_validated() {
        assert!(validate_model("claude-sonnet-5.5").is_ok());
        assert!(validate_model("auto").is_ok());
        assert!(validate_model("bad model").is_err());
        assert!(validate_model("").is_err());
    }
}
