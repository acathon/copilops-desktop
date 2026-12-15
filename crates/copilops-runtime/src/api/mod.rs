//! JSON-RPC server over a byte stream (the runtime's stdin/stdout in production).
//!
//! Requests are handled in arrival order. Responses and event notifications go
//! through one writer task, so lines never interleave. A response is always
//! written before the events its command produced.

pub mod transport;

use crate::conversations::ConversationService;
use crate::error::{AppError, AppResult};
use crate::orchestrator::Orchestrator;
use crate::persistence::{self, Database, agent_work, events, orchestration, projects, settings};
use crate::provider::ChatProvider;
use crate::terminal::TerminalService;
use crate::time::{new_id, now_rfc3339};
use crate::tools::ToolService;
use crate::validation;
use crate::workspace::{self, Actor, ProjectFs};
use copilops_protocol::{
    Ack, EVENT_METHOD, ErrorCode, EventEnvelope, EventsResyncRequest, EventsResyncResult,
    HandshakeRequest, HandshakeResult, JSONRPC_VERSION, MAX_MESSAGE_BYTES, PROTOCOL_VERSION,
    Project, ProjectCreateRequest, ProjectCreateResult, ProjectGetRequest, ProjectGetResult,
    ProjectListResult, ProjectResult, ProjectSetPinnedRequest, ProjectStatus, RpcFailure,
    RpcRequest, RpcSuccess, SUPPORTED_PROTOCOL_VERSIONS, SettingsGetRequest, SettingsGetResult,
    SettingsSetRequest, StatusResult, commands, events as event_types,
};
use copilops_protocol::{
    AgentListResult, ApprovalDecideRequest, ApprovalListRequest, ApprovalListResult,
    ApprovalResult, ConversationCancelRequest, ConversationGetRequest, ConversationListRequest,
    ConversationResult, CopilotGetStatusRequest, ExecutionListRequest, ExecutionListResult,
    FileListRequest, FileListResult, FileReadRequest, FileReadResult, FileWriteRequest,
    FileWriteResult, FilesChangedPayload, GitDiffRequest, GitStatusRequest, TaskListRequest,
    TaskListResult, TaskRequest, TaskResult, TerminalCancelRequest, TerminalRunRequest,
    TerminalRunResult,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;
use tokio::io::{AsyncBufRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;
use tracing::Instrument;
use transport::{Frame, read_frame};

const DEFAULT_RESYNC_LIMIT: u32 = 500;
const MAX_RESYNC_LIMIT: u32 = 1000;
const MAX_IDEMPOTENCY_ENTRIES: usize = 1000;

/// Result of one command: the response value plus events to emit after it.
struct Outcome {
    result: Value,
    events: Vec<EventEnvelope>,
}

impl Outcome {
    fn of<T: Serialize>(value: T) -> AppResult<Self> {
        Ok(Self {
            result: serde_json::to_value(value)?,
            events: Vec::new(),
        })
    }
}

#[derive(Default)]
struct Session {
    handshake_done: bool,
    shutting_down: bool,
}

/// Sends event notifications to the client from background work (streaming turns).
#[derive(Clone)]
pub struct EventSink(mpsc::Sender<String>);

impl EventSink {
    pub async fn emit(&self, event: &EventEnvelope) {
        let _ = self.0.send(event_line(event)).await;
    }
}

pub struct Server {
    db: Database,
    started: Instant,
    session: Mutex<Session>,
    idempotency: Mutex<HashMap<String, Value>>,
    provider: Arc<dyn ChatProvider>,
    conversations: ConversationService,
    tools: ToolService,
    orchestrator: Orchestrator,
    terminal: TerminalService,
    sink: EventSink,
}

/// Lifecycle commands and everything before the handshake run inline, in order;
/// other requests run concurrently so a slow provider call does not block the rest.
fn runs_inline(server: &Server, bytes: &[u8]) -> bool {
    let handshake_done = server
        .session
        .lock()
        .map(|s| s.handshake_done)
        .unwrap_or(false);
    if !handshake_done {
        return true;
    }
    let method = serde_json::from_slice::<Value>(bytes)
        .ok()
        .and_then(|v| v.get("method").and_then(Value::as_str).map(str::to_string));
    matches!(
        method.as_deref(),
        None | Some(commands::APP_HANDSHAKE) | Some(commands::APP_SHUTDOWN)
    )
}

/// Serves requests read from `reader`, writing responses and events to `writer`,
/// until EOF or `app.shutdown`.
pub async fn serve<R, W>(
    db: Database,
    provider: Arc<dyn ChatProvider>,
    work_dir: PathBuf,
    mut reader: R,
    writer: W,
) -> AppResult<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (tx, rx) = mpsc::channel::<String>(1024);
    let writer_task = tokio::spawn(write_lines(writer, rx));
    let sink = EventSink(tx.clone());
    // Nothing from a previous run is still waiting: close it, never replay it.
    let (expired, failed) = db.with_conn(|conn| {
        let (expired, failed) = agent_work::recover_interrupted(conn)?;
        Ok((expired, failed + orchestration::recover_tasks(conn)?))
    })?;
    if expired + failed > 0 {
        tracing::info!(
            expired,
            failed,
            "closed approvals and executions interrupted by the last shutdown"
        );
    }
    let tools = ToolService::new(db.clone(), sink.clone());
    let conversations = ConversationService::new(
        db.clone(),
        Arc::clone(&provider),
        sink.clone(),
        work_dir,
        tools.clone(),
    );
    let orchestrator = Orchestrator::start(db.clone(), sink.clone(), conversations.clone());
    tools.set_task_authority(orchestrator.authority());
    let server = Arc::new(Server {
        conversations,
        orchestrator,
        terminal: TerminalService::new(db.clone(), sink.clone()),
        tools,
        db,
        started: Instant::now(),
        session: Mutex::new(Session::default()),
        idempotency: Mutex::new(HashMap::new()),
        provider,
        sink,
    });

    loop {
        let frame = read_frame(&mut reader, MAX_MESSAGE_BYTES)
            .await
            .map_err(|e| AppError::internal("read stdin", e))?;
        let lines = match frame {
            Frame::Eof => {
                tracing::info!("input closed; shutting down");
                break;
            }
            Frame::TooLarge => vec![failure_line(
                None,
                &AppError::new(
                    ErrorCode::MessageTooLarge,
                    format!("Message exceeds {MAX_MESSAGE_BYTES} bytes"),
                ),
            )],
            Frame::Line(bytes) if bytes.iter().all(u8::is_ascii_whitespace) => continue,
            Frame::Line(bytes) if runs_inline(&server, &bytes) => server.handle(&bytes).await,
            Frame::Line(bytes) => {
                let (server, tx) = (Arc::clone(&server), tx.clone());
                tokio::spawn(async move {
                    for line in server.handle(&bytes).await {
                        if tx.send(line).await.is_err() {
                            return;
                        }
                    }
                });
                continue;
            }
        };
        for line in lines {
            if tx.send(line).await.is_err() {
                return Err(AppError::internal("write stdout", "writer task stopped"));
            }
        }
        if server.is_shutting_down() {
            tracing::info!("shutdown requested");
            break;
        }
    }
    server.orchestrator.stop();
    server.terminal.cancel_all().await;
    server.provider.shutdown().await;
    drop(tx);
    drop(server);
    // Background turns may still hold the sink; do not wait for them forever.
    match tokio::time::timeout(std::time::Duration::from_secs(2), writer_task).await {
        Ok(joined) => joined
            .map_err(|e| AppError::internal("writer task", e))?
            .map_err(|e| AppError::internal("write stdout", e)),
        Err(_) => Ok(()),
    }
}

async fn write_lines<W>(mut writer: W, mut rx: mpsc::Receiver<String>) -> std::io::Result<()>
where
    W: AsyncWrite + Unpin,
{
    while let Some(mut line) = rx.recv().await {
        line.push('\n');
        writer.write_all(line.as_bytes()).await?;
        writer.flush().await?;
    }
    writer.flush().await
}

fn success_line(id: String, result: Value) -> String {
    serialize_line(&RpcSuccess {
        jsonrpc: JSONRPC_VERSION.to_string(),
        id,
        result,
    })
}

fn failure_line(id: Option<String>, err: &AppError) -> String {
    serialize_line(&RpcFailure {
        jsonrpc: JSONRPC_VERSION.to_string(),
        id,
        error: err.to_rpc(),
    })
}

fn event_line(event: &EventEnvelope) -> String {
    serialize_line(&json!({ "jsonrpc": JSONRPC_VERSION, "method": EVENT_METHOD, "params": event }))
}

fn serialize_line<T: Serialize>(value: &T) -> String {
    // Our own types always serialize; fall back to a fixed error line just in case.
    serde_json::to_string(value).unwrap_or_else(|_| {
        r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"Internal runtime error","data":{"error_code":"runtime.internal","retryable":true}}}"#.to_string()
    })
}

/// Deserializes a command payload; `null` counts as an empty object.
fn parse<T: DeserializeOwned>(payload: Value) -> AppResult<T> {
    let payload = if payload.is_null() {
        json!({})
    } else {
        payload
    };
    serde_json::from_value(payload)
        .map_err(|e| AppError::new(ErrorCode::InvalidParams, format!("Invalid payload: {e}")))
}

fn expect_empty(payload: &Value) -> AppResult<()> {
    match payload {
        Value::Null => Ok(()),
        Value::Object(map) if map.is_empty() => Ok(()),
        _ => Err(AppError::new(
            ErrorCode::InvalidParams,
            "This command takes no payload",
        )),
    }
}

fn is_mutating(method: &str) -> bool {
    matches!(
        method,
        commands::PROJECT_CREATE
            | commands::PROJECT_SET_PINNED
            | commands::APPROVAL_DECIDE
            | commands::FILE_WRITE
            | commands::TERMINAL_RUN
            | commands::TASK_CREATE
            | commands::TASK_START
            | commands::TASK_CANCEL
            | commands::SETTINGS_SET
            | commands::CONVERSATION_CREATE
            | commands::CONVERSATION_SEND_MESSAGE
    )
}

impl Server {
    fn is_shutting_down(&self) -> bool {
        self.session.lock().map(|s| s.shutting_down).unwrap_or(true)
    }

    /// Handles one framed message and returns the lines to write.
    async fn handle(&self, bytes: &[u8]) -> Vec<String> {
        let value: Value = match serde_json::from_slice(bytes) {
            Ok(v) => v,
            Err(e) => {
                return vec![failure_line(
                    None,
                    &AppError::new(ErrorCode::ParseError, format!("Invalid JSON: {e}")),
                )];
            }
        };
        let id = value.get("id").and_then(Value::as_str).map(str::to_string);
        let request: RpcRequest = match serde_json::from_value(value) {
            Ok(r) => r,
            Err(e) => {
                return vec![failure_line(
                    id,
                    &AppError::new(
                        ErrorCode::InvalidRequest,
                        format!("Invalid request envelope: {e}"),
                    ),
                )];
            }
        };
        if request.jsonrpc != JSONRPC_VERSION {
            return vec![failure_line(
                Some(request.id),
                &AppError::new(ErrorCode::InvalidRequest, "jsonrpc must be \"2.0\""),
            )];
        }
        let span = tracing::info_span!("request", id = %request.id, command = %request.method);
        match self.dispatch(&request).instrument(span).await {
            Ok(outcome) => {
                let mut lines = vec![success_line(request.id, outcome.result)];
                lines.extend(outcome.events.iter().map(event_line));
                lines
            }
            Err(err) => {
                tracing::debug!(error_code = %err.error_code, "request failed");
                vec![failure_line(Some(request.id), &err)]
            }
        }
    }

    async fn dispatch(&self, req: &RpcRequest) -> AppResult<Outcome> {
        let method = req.method.as_str();
        if !commands::ALL.contains(&method) {
            return Err(AppError::new(
                ErrorCode::MethodNotFound,
                format!("Unknown command '{method}'"),
            ));
        }
        if !SUPPORTED_PROTOCOL_VERSIONS.contains(&req.params.protocol_version) {
            return Err(AppError::new(
                ErrorCode::UnsupportedVersion,
                format!(
                    "Protocol version {} is not supported (supported: {SUPPORTED_PROTOCOL_VERSIONS:?})",
                    req.params.protocol_version
                ),
            ));
        }
        {
            let session = self
                .session
                .lock()
                .map_err(|_| AppError::internal("session", "mutex poisoned"))?;
            if session.shutting_down {
                return Err(AppError::new(
                    ErrorCode::ShuttingDown,
                    "Runtime is shutting down",
                ));
            }
            if !session.handshake_done && method != commands::APP_HANDSHAKE {
                return Err(AppError::new(
                    ErrorCode::HandshakeRequired,
                    "app.handshake must be the first command",
                ));
            }
        }

        let idem_key = match (&req.params.idempotency_key, is_mutating(method)) {
            (Some(key), true) => Some(format!("{method}:{key}")),
            _ => None,
        };
        if let Some(key) = &idem_key {
            let cached = self
                .idempotency
                .lock()
                .map_err(|_| AppError::internal("idempotency", "mutex poisoned"))?
                .get(key)
                .cloned();
            if let Some(result) = cached {
                return Ok(Outcome {
                    result,
                    events: Vec::new(),
                });
            }
        }

        let payload = req.params.payload.clone();
        let outcome = match method {
            commands::APP_HANDSHAKE => self.handshake(parse(payload)?),
            commands::APP_GET_STATUS => {
                expect_empty(&payload)?;
                self.status().await
            }
            commands::APP_SHUTDOWN => {
                expect_empty(&payload)?;
                self.shutdown()
            }
            commands::EVENTS_RESYNC => self.resync(parse(payload)?).await,
            commands::PROJECT_LIST => {
                expect_empty(&payload)?;
                self.project_list().await
            }
            commands::PROJECT_CREATE => self.project_create(parse(payload)?).await,
            commands::PROJECT_GET => self.project_get(parse(payload)?).await,
            commands::PROJECT_SET_PINNED => self.project_set_pinned(parse(payload)?).await,
            commands::SETTINGS_GET => self.settings_get(parse(payload)?).await,
            commands::SETTINGS_SET => self.settings_set(parse(payload)?).await,
            commands::COPILOT_GET_STATUS => {
                let request: CopilotGetStatusRequest = parse(payload)?;
                Outcome::of(self.provider.status(request.refresh).await)
            }
            commands::COPILOT_SIGN_IN => {
                expect_empty(&payload)?;
                self.start_sign_in();
                Outcome::of(Ack { ok: true })
            }
            commands::CONVERSATION_CREATE => {
                let (conversation, event) = self.conversations.create(parse(payload)?).await?;
                let mut outcome = Outcome::of(ConversationResult { conversation })?;
                outcome.events.push(event);
                Ok(outcome)
            }
            commands::CONVERSATION_LIST => {
                let request: ConversationListRequest = parse(payload)?;
                Outcome::of(self.conversations.list(request).await?)
            }
            commands::CONVERSATION_GET => {
                let request: ConversationGetRequest = parse(payload)?;
                Outcome::of(self.conversations.get(&request.conversation_id).await?)
            }
            commands::CONVERSATION_SEND_MESSAGE => {
                let (result, events) = self.conversations.send(parse(payload)?).await?;
                let mut outcome = Outcome::of(result)?;
                outcome.events = events;
                Ok(outcome)
            }
            commands::CONVERSATION_CANCEL => {
                let request: ConversationCancelRequest = parse(payload)?;
                // Stopping an agent stops everything it delegated.
                self.orchestrator
                    .cancel_delegated(&request.conversation_id)
                    .await?;
                self.conversations.cancel(&request.conversation_id).await?;
                Outcome::of(Ack { ok: true })
            }
            commands::AGENT_LIST => {
                expect_empty(&payload)?;
                let agents = self.orchestrator.agents().await?;
                Outcome::of(AgentListResult { agents })
            }
            commands::EXECUTION_LIST => {
                let request: ExecutionListRequest = parse(payload)?;
                let executions = self
                    .orchestrator
                    .executions(request.project_id, request.limit)
                    .await?;
                Outcome::of(ExecutionListResult { executions })
            }
            commands::TASK_LIST => {
                let request: TaskListRequest = parse(payload)?;
                let tasks = self.orchestrator.tasks(request.project_id).await?;
                Outcome::of(TaskListResult { tasks })
            }
            commands::TASK_CREATE => {
                let task = self.orchestrator.create(parse(payload)?).await?;
                Outcome::of(TaskResult { task })
            }
            commands::TASK_START => {
                let request: TaskRequest = parse(payload)?;
                let task = self.orchestrator.queue(&request.task_id).await?;
                Outcome::of(TaskResult { task })
            }
            commands::TASK_CANCEL => {
                let request: TaskRequest = parse(payload)?;
                let task = self.orchestrator.cancel(&request.task_id).await?;
                Outcome::of(TaskResult { task })
            }
            commands::APPROVAL_LIST => {
                let request: ApprovalListRequest = parse(payload)?;
                let approvals = self.tools.list(request.project_id, request.status).await?;
                Outcome::of(ApprovalListResult { approvals })
            }
            commands::APPROVAL_DECIDE => {
                let request: ApprovalDecideRequest = parse(payload)?;
                let (approval, event) = self
                    .tools
                    .decide(&request.approval_id, request.decision)
                    .await?;
                let mut outcome = Outcome::of(ApprovalResult { approval })?;
                outcome.events.push(event);
                Ok(outcome)
            }
            commands::GIT_STATUS => {
                let request: GitStatusRequest = parse(payload)?;
                let fs = self.project_fs(&request.project_id).await?;
                Outcome::of(workspace::git::status(&fs).await)
            }
            commands::GIT_DIFF => {
                let request: GitDiffRequest = parse(payload)?;
                let fs = self.project_fs(&request.project_id).await?;
                Outcome::of(
                    workspace::git::diff(&fs, request.path.as_deref(), request.staged).await?,
                )
            }
            commands::FILE_LIST => self.file_list(parse(payload)?).await,
            commands::FILE_READ => self.file_read(parse(payload)?).await,
            commands::FILE_WRITE => self.file_write(parse(payload)?).await,
            commands::TERMINAL_RUN => {
                let request: TerminalRunRequest = parse(payload)?;
                let fs = self.project_fs(&request.project_id).await?;
                let run_id = self
                    .terminal
                    .run(&request.project_id, fs.root(), &request.command)
                    .await?;
                Outcome::of(TerminalRunResult { run_id })
            }
            commands::TERMINAL_CANCEL => {
                let request: TerminalCancelRequest = parse(payload)?;
                validation::uuid("run_id", &request.run_id)?;
                self.terminal.cancel(&request.run_id).await?;
                Outcome::of(Ack { ok: true })
            }
            _ => Err(AppError::new(
                ErrorCode::MethodNotFound,
                format!("Unknown command '{method}'"),
            )),
        }?;

        if let Some(key) = idem_key {
            let mut cache = self
                .idempotency
                .lock()
                .map_err(|_| AppError::internal("idempotency", "mutex poisoned"))?;
            if cache.len() >= MAX_IDEMPOTENCY_ENTRIES {
                cache.clear();
            }
            cache.insert(key, outcome.result.clone());
        }
        Ok(outcome)
    }

    /// Runs the provider's sign-in in the background; the result arrives as `copilot.status_changed`.
    fn start_sign_in(&self) {
        let (provider, sink) = (Arc::clone(&self.provider), self.sink.clone());
        tokio::spawn(async move {
            let status = provider.sign_in().await;
            sink.emit(&events::ephemeral(
                event_types::COPILOT_STATUS_CHANGED,
                None,
                serde_json::to_value(status).unwrap_or_default(),
            ))
            .await;
        });
    }

    fn handshake(&self, req: HandshakeRequest) -> AppResult<Outcome> {
        if req.nonce.is_empty() || req.nonce.len() > 128 {
            return Err(AppError::validation("nonce", "must be 1-128 bytes"));
        }
        let version = SUPPORTED_PROTOCOL_VERSIONS
            .iter()
            .copied()
            .filter(|v| req.protocol_versions.contains(v))
            .max()
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::UnsupportedVersion,
                    format!("No common protocol version (runtime supports {SUPPORTED_PROTOCOL_VERSIONS:?})"),
                )
            })?;
        let mut session = self
            .session
            .lock()
            .map_err(|_| AppError::internal("session", "mutex poisoned"))?;
        if session.handshake_done {
            return Err(AppError::new(
                ErrorCode::HandshakeAlreadyDone,
                "Handshake already completed",
            ));
        }
        session.handshake_done = true;
        tracing::info!(client = %req.client, client_version = %req.client_version, protocol_version = version, "handshake complete");
        Outcome::of(HandshakeResult {
            protocol_version: version,
            runtime_version: env!("CARGO_PKG_VERSION").to_string(),
            capabilities: vec!["projects".into(), "settings".into(), "events.resync".into()],
            nonce: req.nonce,
        })
    }

    async fn status(&self) -> AppResult<Outcome> {
        let uptime_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let (schema_version, project_count, latest_event_seq) = self
            .db
            .call(|conn| {
                Ok((
                    persistence::schema_version(conn)?,
                    projects::count_active(conn)?,
                    events::latest_seq(conn)?,
                ))
            })
            .await?;
        Outcome::of(StatusResult {
            runtime_version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_version: PROTOCOL_VERSION,
            uptime_ms,
            schema_version,
            project_count,
            latest_event_seq,
        })
    }

    fn shutdown(&self) -> AppResult<Outcome> {
        self.session
            .lock()
            .map_err(|_| AppError::internal("session", "mutex poisoned"))?
            .shutting_down = true;
        let mut outcome = Outcome::of(Ack { ok: true })?;
        outcome.events.push(events::ephemeral(
            event_types::RUNTIME_STATUS_CHANGED,
            None,
            json!({ "state": "stopping" }),
        ));
        Ok(outcome)
    }

    async fn resync(&self, req: EventsResyncRequest) -> AppResult<Outcome> {
        let limit = req
            .limit
            .unwrap_or(DEFAULT_RESYNC_LIMIT)
            .clamp(1, MAX_RESYNC_LIMIT);
        let (items, has_more, latest_seq) = self
            .db
            .call(move |conn| {
                let (items, has_more) = events::since(conn, req.after_seq, limit)?;
                Ok((items, has_more, events::latest_seq(conn)?))
            })
            .await?;
        Outcome::of(EventsResyncResult {
            events: items,
            latest_seq,
            has_more,
        })
    }

    async fn project_list(&self) -> AppResult<Outcome> {
        let projects = self.db.call(|conn| projects::list(conn)).await?;
        Outcome::of(ProjectListResult { projects })
    }

    async fn project_create(&self, req: ProjectCreateRequest) -> AppResult<Outcome> {
        let name = validation::project_name(&req.name)?;
        let description = validation::description(req.description.as_deref())?;
        let repository_path = validation::repository_path(&req.repository_path)?;
        let now = now_rfc3339();
        let project = Project {
            id: new_id(),
            name,
            description,
            repository_path,
            default_branch: None,
            status: ProjectStatus::Active,
            pinned: false,
            created_at: now.clone(),
            updated_at: now,
        };
        let (project, event) = self
            .db
            .call(move |conn| {
                let tx = conn.transaction()?;
                if let Some(existing) = projects::find_by_path(&tx, &project.repository_path)? {
                    return Err(AppError::conflict(
                        "project.repository_in_use",
                        format!("Project '{}' already uses this repository", existing.name),
                    )
                    .with_field("repository_path", "already registered"));
                }
                projects::insert(&tx, &project)?;
                let event = events::append(
                    &tx,
                    event_types::PROJECT_CREATED,
                    Some(&project.id),
                    json!({ "project": &project }),
                )?;
                tx.commit()?;
                Ok((project, event))
            })
            .await?;
        tracing::info!(project_id = %project.id, "project created");
        let mut outcome = Outcome::of(ProjectCreateResult { project })?;
        outcome.events.push(event);
        Ok(outcome)
    }

    async fn project_get(&self, req: ProjectGetRequest) -> AppResult<Outcome> {
        validation::uuid("project_id", &req.project_id)?;
        let id = req.project_id.clone();
        let project = self
            .db
            .call(move |conn| projects::get(conn, &id))
            .await?
            .ok_or_else(|| AppError::not_found("project.not_found", "Project not found"))?;
        let repository_available = std::path::Path::new(&project.repository_path).is_dir();
        let instruction_files = ProjectFs::open(Path::new(&project.repository_path))
            .map(|fs| fs.instruction_files())
            .unwrap_or_default();
        Outcome::of(ProjectGetResult {
            project,
            repository_available,
            instruction_files,
        })
    }

    /// The project's folder with the runtime's path policy.
    async fn project_fs(&self, project_id: &str) -> AppResult<ProjectFs> {
        validation::uuid("project_id", project_id)?;
        let id = project_id.to_string();
        let project = self
            .db
            .call(move |conn| projects::get(conn, &id))
            .await?
            .ok_or_else(|| AppError::not_found("project.not_found", "Project not found"))?;
        ProjectFs::open(Path::new(&project.repository_path))
    }

    async fn file_list(&self, req: FileListRequest) -> AppResult<Outcome> {
        let fs = self.project_fs(&req.project_id).await?;
        let path = req.path.unwrap_or_default();
        let (path, entries, truncated) =
            tokio::task::spawn_blocking(move || fs.list(&path, 1, 2000))
                .await
                .map_err(|e| AppError::internal("list files", e))??;
        Outcome::of(FileListResult {
            path,
            entries,
            truncated,
        })
    }

    async fn file_read(&self, req: FileReadRequest) -> AppResult<Outcome> {
        let fs = self.project_fs(&req.project_id).await?;
        let (path, content, sha256) =
            tokio::task::spawn_blocking(move || fs.read_text(&req.path, Actor::User))
                .await
                .map_err(|e| AppError::internal("read file", e))??;
        Outcome::of(FileReadResult {
            path,
            content,
            sha256,
        })
    }

    /// The user's own edit (from the editor): scoped to the project, audited.
    async fn file_write(&self, req: FileWriteRequest) -> AppResult<Outcome> {
        let fs = self.project_fs(&req.project_id).await?;
        let project_id = req.project_id.clone();
        let (path, sha256) = tokio::task::spawn_blocking(move || {
            fs.write_text(
                &req.path,
                &req.content,
                req.expected_sha256.as_deref().map(Some),
                Actor::User,
            )
        })
        .await
        .map_err(|e| AppError::internal("write file", e))??;
        {
            let (project, path, sha) = (project_id.clone(), path.clone(), sha256.clone());
            self.db
                .call(move |conn| {
                    agent_work::audit(
                        conn,
                        Some(&project),
                        None,
                        "file.written",
                        "user",
                        Some("local-user"),
                        &json!({ "path": path, "sha256": sha }),
                    )
                })
                .await?;
        }
        let changed = events::ephemeral(
            event_types::PROJECT_FILES_CHANGED,
            Some(&project_id),
            serde_json::to_value(FilesChangedPayload {
                project_id: project_id.clone(),
                paths: vec![path.clone()],
            })?,
        );
        let mut outcome = Outcome::of(FileWriteResult { path, sha256 })?;
        outcome.events.push(changed);
        Ok(outcome)
    }

    async fn project_set_pinned(&self, req: ProjectSetPinnedRequest) -> AppResult<Outcome> {
        validation::uuid("project_id", &req.project_id)?;
        let now = now_rfc3339();
        let (project, event) = self
            .db
            .call(move |conn| {
                let tx = conn.transaction()?;
                if projects::get(&tx, &req.project_id)?.is_none() {
                    return Err(AppError::not_found(
                        "project.not_found",
                        "Project not found",
                    ));
                }
                projects::set_pinned(&tx, &req.project_id, req.pinned, &now)?;
                let project = projects::get(&tx, &req.project_id)?
                    .ok_or_else(|| AppError::not_found("project.not_found", "Project not found"))?;
                let event = events::append(
                    &tx,
                    event_types::PROJECT_UPDATED,
                    Some(&project.id),
                    json!({ "project": &project }),
                )?;
                tx.commit()?;
                Ok((project, event))
            })
            .await?;
        let mut outcome = Outcome::of(ProjectResult { project })?;
        outcome.events.push(event);
        Ok(outcome)
    }

    /// Validates a settings scope: `global` or an existing project id.
    async fn check_scope(&self, scope: &str) -> AppResult<Option<String>> {
        if scope == validation::GLOBAL_SCOPE {
            return Ok(None);
        }
        validation::uuid("scope", scope)?;
        let id = scope.to_string();
        let exists = self
            .db
            .call(move |conn| Ok(projects::get(conn, &id)?.is_some()))
            .await?;
        if exists {
            Ok(Some(scope.to_string()))
        } else {
            Err(AppError::not_found(
                "project.not_found",
                "Settings scope refers to an unknown project",
            ))
        }
    }

    async fn settings_get(&self, req: SettingsGetRequest) -> AppResult<Outcome> {
        validation::setting_key(&req.key)?;
        self.check_scope(&req.scope).await?;
        let value = self
            .db
            .call(move |conn| settings::get(conn, &req.scope, &req.key))
            .await?;
        Outcome::of(SettingsGetResult { value })
    }

    async fn settings_set(&self, req: SettingsSetRequest) -> AppResult<Outcome> {
        validation::setting_key(&req.key)?;
        validation::setting_value(&req.value)?;
        let project_id = self.check_scope(&req.scope).await?;
        let (scope, key) = (req.scope.clone(), req.key.clone());
        self.db
            .call(move |conn| settings::set(conn, &req.scope, &req.key, &req.value, &now_rfc3339()))
            .await?;
        let mut outcome = Outcome::of(Ack { ok: true })?;
        outcome.events.push(events::ephemeral(
            event_types::SETTING_CHANGED,
            project_id.as_deref(),
            json!({ "scope": scope, "key": key }),
        ));
        Ok(outcome)
    }
}
