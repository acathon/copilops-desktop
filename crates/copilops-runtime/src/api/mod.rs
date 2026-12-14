//! JSON-RPC server over a byte stream (the runtime's stdin/stdout in production).
//!
//! Requests are handled in arrival order. Responses and event notifications go
//! through one writer task, so lines never interleave. A response is always
//! written before the events its command produced.

pub mod transport;

use crate::error::{AppError, AppResult};
use crate::persistence::{self, Database, events, projects, settings};
use crate::time::{new_id, now_rfc3339};
use crate::validation;
use copilops_protocol::{
    Ack, EVENT_METHOD, ErrorCode, EventEnvelope, EventsResyncRequest, EventsResyncResult,
    HandshakeRequest, HandshakeResult, JSONRPC_VERSION, MAX_MESSAGE_BYTES, PROTOCOL_VERSION,
    Project, ProjectCreateRequest, ProjectCreateResult, ProjectGetRequest, ProjectGetResult,
    ProjectListResult, ProjectStatus, RpcFailure, RpcRequest, RpcSuccess,
    SUPPORTED_PROTOCOL_VERSIONS, SettingsGetRequest, SettingsGetResult, SettingsSetRequest,
    StatusResult, commands, events as event_types,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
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

pub struct Server {
    db: Database,
    started: Instant,
    session: Mutex<Session>,
    idempotency: Mutex<HashMap<String, Value>>,
}

/// Serves requests read from `reader`, writing responses and events to `writer`,
/// until EOF or `app.shutdown`.
pub async fn serve<R, W>(db: Database, mut reader: R, writer: W) -> AppResult<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let server = Server {
        db,
        started: Instant::now(),
        session: Mutex::new(Session::default()),
        idempotency: Mutex::new(HashMap::new()),
    };
    let (tx, rx) = mpsc::channel::<String>(1024);
    let writer_task = tokio::spawn(write_lines(writer, rx));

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
            Frame::Line(bytes) => server.handle(&bytes).await,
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
    drop(tx);
    writer_task
        .await
        .map_err(|e| AppError::internal("writer task", e))?
        .map_err(|e| AppError::internal("write stdout", e))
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
    matches!(method, commands::PROJECT_CREATE | commands::SETTINGS_SET)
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
            commands::SETTINGS_GET => self.settings_get(parse(payload)?).await,
            commands::SETTINGS_SET => self.settings_set(parse(payload)?).await,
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
        Outcome::of(ProjectGetResult {
            project,
            repository_available,
        })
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
