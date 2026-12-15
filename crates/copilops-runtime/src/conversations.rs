//! Conversations: persistence, turn orchestration and streaming to the UI.
//! The provider produces events; this service decides what is stored and emitted.

use crate::api::EventSink;
use crate::error::{AppError, AppResult};
use crate::persistence::{
    Database, agent_work::CHAT_AGENT_ID, conversations as repo, events, orchestration, projects,
    settings,
};
use crate::provider::{ChatProvider, DEFAULT_MODEL, ToolExecutor, TurnEvent, TurnRequest};
use crate::time::{new_id, now_rfc3339};
use crate::tools::{self, ToolService, TurnEnd, TurnStart};
use crate::validation;
use copilops_protocol::{
    Conversation, ConversationCreateRequest, ConversationGetResult, ConversationListRequest,
    ConversationListResult, EventEnvelope, ExecutionMode, Message, MessageAddedPayload,
    MessageDeltaPayload, MessageRole, MessageStatus, Project, SendMessageRequest,
    SendMessageResult, SessionType, StreamingTurn, Task, TurnFinishedPayload,
    events as event_types,
};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{oneshot, watch};

pub const DEFAULT_TITLE: &str = "New conversation";
/// Per-project setting holding the user's instructions for the agent.
pub const INSTRUCTIONS_KEY: &str = "project.instructions";
pub const MAX_MESSAGE_CHARS: usize = 32_000;
const MAX_TITLE_CHARS: usize = 80;
/// Files attached to one message, and the size limit of each.
pub const MAX_ATTACHMENTS: usize = 5;
pub const MAX_ATTACHMENT_BYTES: u64 = 256 * 1024;
const DEFAULT_LIST_LIMIT: u32 = 200;
const MAX_LIST_LIMIT: u32 = 500;

/// A project file read by the runtime for a message.
#[derive(Debug, PartialEq, Eq)]
struct AttachedFile {
    /// Path relative to the project folder, with forward slashes.
    relative: String,
    text: String,
}

/// Reads the files the user attached. Every file must resolve (after following
/// links) to a regular UTF-8 text file inside the project folder: the runtime,
/// not the renderer or the model, decides what leaves the project.
fn read_attachments(root: &Path, paths: &[String]) -> AppResult<Vec<AttachedFile>> {
    if paths.len() > MAX_ATTACHMENTS {
        return Err(AppError::validation(
            "attachments",
            format!("attach at most {MAX_ATTACHMENTS} files"),
        ));
    }
    let root = std::fs::canonicalize(root).map_err(|_| {
        AppError::conflict(
            "project.repository_unavailable",
            "The project folder can no longer be found",
        )
    })?;
    let mut files: Vec<AttachedFile> = Vec::new();
    for raw in paths {
        let path = Path::new(raw);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| raw.clone());
        if !path.is_absolute() {
            return Err(AppError::validation(
                "attachments",
                "must be absolute paths",
            ));
        }
        let canonical = std::fs::canonicalize(path)
            .map_err(|_| AppError::validation("attachments", format!("{name} was not found")))?;
        let relative = match canonical.strip_prefix(&root) {
            Ok(relative) if !relative.as_os_str().is_empty() => {
                relative.to_string_lossy().replace('\\', "/")
            }
            _ => {
                return Err(AppError::validation(
                    "attachments",
                    format!("{name} is not inside the project folder"),
                ));
            }
        };
        let metadata = std::fs::metadata(&canonical)
            .map_err(|_| AppError::validation("attachments", format!("{name} was not found")))?;
        if !metadata.is_file() {
            return Err(AppError::validation(
                "attachments",
                format!("{name} is not a file"),
            ));
        }
        if metadata.len() > MAX_ATTACHMENT_BYTES {
            return Err(AppError::validation(
                "attachments",
                format!("{name} is larger than {} KB", MAX_ATTACHMENT_BYTES / 1024),
            ));
        }
        let bytes = std::fs::read(&canonical).map_err(|_| {
            AppError::validation("attachments", format!("{name} could not be read"))
        })?;
        let text = String::from_utf8(bytes)
            .ok()
            .filter(|t| !t.contains('\0'))
            .ok_or_else(|| {
                AppError::validation("attachments", format!("{name} is not a text file"))
            })?;
        if !files.iter().any(|f| f.relative == relative) {
            files.push(AttachedFile { relative, text });
        }
    }
    Ok(files)
}

/// The prompt sent to the provider: the user's words, then each attached file in
/// a fence longer than any backtick run inside it.
fn compose_prompt(content: &str, files: &[AttachedFile]) -> String {
    if files.is_empty() {
        return content.to_string();
    }
    let mut prompt = format!("{content}\n\nAttached project files:\n");
    for file in files {
        let longest = file
            .text
            .split(|c| c != '`')
            .map(str::len)
            .max()
            .unwrap_or(0);
        let fence = "`".repeat(longest.max(2) + 1);
        prompt.push_str(&format!(
            "\n{}:\n{fence}\n{}\n{fence}\n",
            file.relative,
            file.text.trim_end()
        ));
    }
    prompt
}

/// After a stop request the provider gets this long to wind down; then the turn
/// is closed without it.
const CANCEL_GRACE: Duration = Duration::from_secs(10);

struct ActiveTurn {
    turn_id: String,
    content: String,
    cancel: watch::Sender<bool>,
}

/// How a turn ended, for the orchestrator.
#[derive(Debug, Clone)]
pub struct TurnOutcome {
    pub status: MessageStatus,
    pub content: String,
    pub error: Option<String>,
    /// The agent reported that it cannot complete its task.
    pub blocked: Option<String>,
}

/// Extra context for a turn that runs a delegated task.
#[derive(Default)]
pub struct TurnOptions {
    pub parent_execution_id: Option<String>,
    pub done: Option<oneshot::Sender<TurnOutcome>>,
}

/// Resolves `CANCEL_GRACE` after a stop request; never without one.
async fn cancel_deadline(mut cancelled: watch::Receiver<bool>) {
    if cancelled.wait_for(|c| *c).await.is_err() {
        std::future::pending::<()>().await;
    }
    tokio::time::sleep(CANCEL_GRACE).await;
}

#[derive(Clone)]
pub struct ConversationService {
    db: Database,
    provider: Arc<dyn ChatProvider>,
    sink: EventSink,
    active: Arc<Mutex<HashMap<String, ActiveTurn>>>,
    /// Empty CopilOps-owned folder used as the working directory of Work
    /// conversations, which have no project.
    work_dir: PathBuf,
    tools: ToolService,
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
    pub fn new(
        db: Database,
        provider: Arc<dyn ChatProvider>,
        sink: EventSink,
        work_dir: PathBuf,
        tools: ToolService,
    ) -> Self {
        Self {
            db,
            provider,
            sink,
            active: Arc::new(Mutex::new(HashMap::new())),
            work_dir,
            tools,
        }
    }

    async fn project(&self, project_id: &str) -> AppResult<Project> {
        validation::uuid("project_id", project_id)?;
        let id = project_id.to_string();
        self.db
            .call(move |conn| projects::get(conn, &id))
            .await?
            .ok_or_else(|| AppError::not_found("project.not_found", "Project not found"))
    }

    async fn user_instructions(&self, project_id: &str) -> Option<String> {
        let id = project_id.to_string();
        self.db
            .call(move |conn| settings::get(conn, &id, INSTRUCTIONS_KEY))
            .await
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_string))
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
        let session_type = match &request.project_id {
            Some(project_id) => {
                self.project_dir(project_id).await?;
                SessionType::Code
            }
            None => SessionType::Work,
        };
        let title = match request.title.as_deref().map(str::trim) {
            Some(t) if !t.is_empty() => title_from(t),
            _ => DEFAULT_TITLE.to_string(),
        };
        let now = now_rfc3339();
        let conversation = Conversation {
            id: new_id(),
            project_id: request.project_id.clone(),
            title,
            session_type,
            model: None,
            agent_id: CHAT_AGENT_ID.to_string(),
            task_id: None,
            created_at: now.clone(),
            updated_at: now,
        };
        self.store_new(conversation).await
    }

    /// The working conversation of an agent for a delegated task.
    pub async fn create_for_task(
        &self,
        task: &Task,
        model: Option<String>,
    ) -> AppResult<(Conversation, EventEnvelope)> {
        self.project_dir(&task.project_id).await?;
        let now = now_rfc3339();
        self.store_new(Conversation {
            id: new_id(),
            project_id: Some(task.project_id.clone()),
            title: title_from(&task.title),
            session_type: SessionType::Code,
            model,
            agent_id: task.agent_id.clone(),
            task_id: Some(task.id.clone()),
            created_at: now.clone(),
            updated_at: now,
        })
        .await
    }

    async fn store_new(
        &self,
        conversation: Conversation,
    ) -> AppResult<(Conversation, EventEnvelope)> {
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

    pub async fn list(
        &self,
        request: ConversationListRequest,
    ) -> AppResult<ConversationListResult> {
        if let Some(project_id) = &request.project_id {
            self.project_dir(project_id).await?;
        }
        let limit = request
            .limit
            .unwrap_or(DEFAULT_LIST_LIMIT)
            .clamp(1, MAX_LIST_LIMIT);
        let conversations = self
            .db
            .call(move |conn| {
                repo::list(
                    conn,
                    request.project_id.as_deref(),
                    request.session_type,
                    limit,
                )
            })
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
                activity: self.tools.activity_of(conversation_id),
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
        self.send_turn(request, TurnOptions::default()).await
    }

    /// Like `send`, with the context of a delegated task.
    pub async fn send_turn(
        &self,
        request: SendMessageRequest,
        options: TurnOptions,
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
        let project_id = conversation.project_id.clone();
        let project = match &project_id {
            Some(id) => Some(self.project(id).await?),
            None => None,
        };
        let working_directory = match &project {
            Some(project) => {
                let dir = PathBuf::from(&project.repository_path);
                if !dir.is_dir() {
                    return Err(AppError::conflict(
                        "project.repository_unavailable",
                        "The project folder can no longer be found",
                    ));
                }
                dir
            }
            None => {
                std::fs::create_dir_all(&self.work_dir)
                    .map_err(|e| AppError::internal("create work directory", e))?;
                self.work_dir.clone()
            }
        };
        let attached = if request.attachments.is_empty() {
            Vec::new()
        } else if project_id.is_none() {
            return Err(AppError::validation(
                "attachments",
                "files can only be attached in a Code conversation",
            ));
        } else {
            let (root, paths) = (working_directory.clone(), request.attachments.clone());
            tokio::task::spawn_blocking(move || read_attachments(&root, &paths))
                .await
                .map_err(|e| AppError::internal("read attachments", e))??
        };
        let execution_mode = request.execution_mode.unwrap_or(ExecutionMode::Ask);
        let model = request
            .model
            .clone()
            .or_else(|| conversation.model.clone())
            .unwrap_or_else(|| DEFAULT_MODEL.to_string());
        validate_model(&model)?;

        let turn_id = new_id();
        let (cancel, cancelled) = watch::channel(false);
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
                    cancel,
                },
            );
        }
        let (tools, instructions): (Option<Arc<dyn ToolExecutor>>, Option<String>) = match &project
        {
            Some(project) => match self
                .begin_code_turn(
                    project,
                    &conversation,
                    &turn_id,
                    &working_directory,
                    &options,
                )
                .await
            {
                Ok((tools, instructions)) => (Some(tools), Some(instructions)),
                Err(e) => {
                    if let Ok(mut active) = self.active.lock() {
                        active.remove(&conversation.id);
                    }
                    return Err(e);
                }
            },
            None => (None, None),
        };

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
            attachments: attached.iter().map(|f| f.relative.clone()).collect(),
            execution_mode: Some(execution_mode),
            activity: Vec::new(),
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
                if project.is_some() {
                    self.tools
                        .end_turn(&conversation.id, MessageStatus::Failed, Some(&e.message))
                        .await;
                }
                return Err(e);
            }
        };
        user_message = stored_message;

        let started = events::ephemeral(
            event_types::CONVERSATION_TURN_STARTED,
            project_id.as_deref(),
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
            execution_mode,
            prompt: compose_prompt(&content, &attached),
            tools,
            instructions,
        };
        let service = self.clone();
        let turn = turn_id.clone();
        tokio::spawn(async move {
            service
                .run_turn(
                    updated,
                    project_id,
                    turn,
                    model,
                    request,
                    cancelled,
                    options.done,
                )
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

    /// Opens the execution record of a Code turn and prepares its tools and
    /// instructions for the conversation's agent.
    async fn begin_code_turn(
        &self,
        project: &Project,
        conversation: &Conversation,
        turn_id: &str,
        root: &Path,
        options: &TurnOptions,
    ) -> AppResult<(Arc<dyn ToolExecutor>, String)> {
        let agent_id = conversation.agent_id.clone();
        let agent = self
            .db
            .call(move |conn| orchestration::agent(conn, &agent_id))
            .await?
            .filter(|a| a.enabled)
            .ok_or_else(|| {
                AppError::conflict("agent.unavailable", "This agent is not available any more")
            })?;
        self.tools
            .begin_turn(TurnStart {
                project_id: &project.id,
                conversation_id: &conversation.id,
                turn_id,
                root,
                provider: self.provider.name(),
                agent: &agent,
                task_id: conversation.task_id.as_deref(),
                parent_execution_id: options.parent_execution_id.as_deref(),
            })
            .await?;
        let allowed = ToolService::allowed_tools(&agent, conversation.task_id.is_some());
        let user = self.user_instructions(&project.id).await;
        let role = (agent.id != CHAT_AGENT_ID).then_some(&agent);
        Ok((
            self.tools.scoped(allowed),
            tools::code_instructions(&project.name, role, user.as_deref()),
        ))
    }

    /// Frees the provider session of a conversation that is finished for now.
    pub async fn release(&self, conversation_id: &str) {
        self.provider.release(conversation_id).await;
    }

    pub async fn cancel(&self, conversation_id: &str) -> AppResult<()> {
        self.conversation(conversation_id).await?;
        let in_progress = self
            .active
            .lock()
            .map_err(|_| AppError::internal("turns", "mutex poisoned"))?
            .get(conversation_id)
            .is_some_and(|turn| {
                turn.cancel.send_replace(true);
                true
            });
        if in_progress {
            self.provider.cancel(conversation_id).await;
            self.tools.cancel_pending(conversation_id).await;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_turn(
        &self,
        conversation: Conversation,
        project_id: Option<String>,
        turn_id: String,
        model: String,
        request: TurnRequest,
        cancelled: watch::Receiver<bool>,
        done: Option<oneshot::Sender<TurnOutcome>>,
    ) {
        let conversation_id = conversation.id.clone();
        let mut gone = Box::pin(cancel_deadline(cancelled.clone()));
        let started = tokio::select! {
            started = self.provider.start_turn(request) => Some(started),
            () = &mut gone => None,
        };
        let (status, content, error) = match started {
            None => (MessageStatus::Cancelled, String::new(), None),
            Some(Err(message)) => (MessageStatus::Failed, String::new(), Some(message)),
            Some(Ok(mut rx)) => {
                // A stop that arrived while the turn was starting had nothing to stop yet.
                if *cancelled.borrow() {
                    self.provider.cancel(&conversation_id).await;
                }
                let mut partial = String::new();
                let mut end = None;
                loop {
                    let event = tokio::select! {
                        event = rx.recv() => match event {
                            Some(event) => event,
                            None => break,
                        },
                        () = &mut gone => {
                            // The provider ignored the stop: drop its session, the
                            // next message resumes from the stored one.
                            self.provider.release(&conversation_id).await;
                            TurnEvent::Cancelled
                        }
                    };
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
                                    project_id.as_deref(),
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

        let TurnEnd { activity, blocked } = if project_id.is_some() {
            self.tools
                .end_turn(&conversation_id, status, error.as_deref())
                .await
        } else {
            TurnEnd::default()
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
            attachments: Vec::new(),
            execution_mode: None,
            activity,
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
        let outcome = TurnOutcome {
            status: assistant.status,
            content: assistant.content,
            error: error.clone(),
            blocked,
        };
        let finished = TurnFinishedPayload {
            conversation_id,
            turn_id,
            status: assistant.status,
            error,
        };
        self.sink
            .emit(&events::ephemeral(
                event_types::CONVERSATION_TURN_FINISHED,
                project_id.as_deref(),
                serde_json::to_value(finished).unwrap_or_default(),
            ))
            .await;
        if let Some(done) = done {
            let _ = done.send(outcome);
        }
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
    fn prompts_fence_attached_files_safely() {
        let files = vec![AttachedFile {
            relative: "src/a.md".into(),
            text: "before\n```rust\nfn x() {}\n```\n".into(),
        }];
        let prompt = compose_prompt("Review this", &files);
        assert!(prompt.starts_with("Review this\n\nAttached project files:\n"));
        assert!(prompt.contains("src/a.md:\n````\nbefore"));
        assert!(prompt.trim_end().ends_with("````"));
        assert_eq!(compose_prompt("Hi", &[]), "Hi");
    }

    #[test]
    fn attachments_must_stay_inside_the_project() {
        let base = std::env::temp_dir().join(format!("copilops-attach-{}", new_id()));
        let project = base.join("project");
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::write(project.join("src").join("main.rs"), "fn main() {}\n").unwrap();
        std::fs::write(project.join("blob.bin"), [0u8, 159, 146, 150]).unwrap();
        std::fs::write(base.join("secret.txt"), "outside").unwrap();
        let path = |p: &Path| p.to_string_lossy().into_owned();

        let files =
            read_attachments(&project, &[path(&project.join("src").join("main.rs"))]).unwrap();
        assert_eq!(files[0].relative, "src/main.rs");
        assert_eq!(files[0].text, "fn main() {}\n");

        let escape = project.join("..").join("secret.txt");
        assert!(read_attachments(&project, &[path(&escape)]).is_err());
        assert!(read_attachments(&project, &[path(&base.join("secret.txt"))]).is_err());
        assert!(read_attachments(&project, &[path(&project.join("blob.bin"))]).is_err());
        assert!(read_attachments(&project, &[path(&project)]).is_err());
        assert!(read_attachments(&project, &["src/main.rs".into()]).is_err());
        let too_many = vec![path(&project.join("src").join("main.rs")); MAX_ATTACHMENTS + 1];
        assert!(read_attachments(&project, &too_many).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn model_ids_are_validated() {
        assert!(validate_model("claude-sonnet-5.5").is_ok());
        assert!(validate_model("auto").is_ok());
        assert!(validate_model("bad model").is_err());
        assert!(validate_model("").is_err());
    }
}
