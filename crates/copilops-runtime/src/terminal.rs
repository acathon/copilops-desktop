//! Terminal: commands the user types run through the runtime in the project
//! folder (PowerShell, non-interactive), with output streamed as events.
//!
//! These are the user's own commands, run with the user's rights, exactly as in
//! their own terminal. Agents cannot use this service: agent command execution
//! waits for the sandbox (docs/SANDBOX_DESIGN.md §6).

use crate::api::EventSink;
use crate::error::{AppError, AppResult};
use crate::persistence::{Database, agent_work, events};
use crate::time::new_id;
use copilops_protocol::{
    TerminalExitedPayload, TerminalOutputPayload, TerminalStream, events as event_types,
};
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

pub const MAX_COMMAND_CHARS: usize = 8000;
pub const MAX_CONCURRENT_RUNS: usize = 4;
const CHUNK_BYTES: usize = 8 * 1024;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct Run {
    pid: Option<u32>,
    cancelled: bool,
}

#[derive(Clone)]
pub struct TerminalService {
    db: Database,
    sink: EventSink,
    runs: Arc<Mutex<HashMap<String, Run>>>,
}

async fn pump(
    mut reader: impl AsyncRead + Unpin,
    sink: EventSink,
    run_id: String,
    project_id: String,
    stream: TerminalStream,
) {
    let mut buffer = vec![0u8; CHUNK_BYTES];
    let mut pending: Vec<u8> = Vec::new();
    loop {
        let read = match reader.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        pending.extend_from_slice(&buffer[..read]);
        // Emit only complete UTF-8 sequences; keep a split character for the next read.
        let valid = match std::str::from_utf8(&pending) {
            Ok(_) => pending.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => pending.len(),
        };
        let data = String::from_utf8_lossy(&pending[..valid]).into_owned();
        pending.drain(..valid);
        if data.is_empty() {
            continue;
        }
        let payload = TerminalOutputPayload {
            run_id: run_id.clone(),
            project_id: project_id.clone(),
            stream,
            data,
        };
        sink.emit(&events::ephemeral(
            event_types::TERMINAL_OUTPUT,
            Some(&project_id),
            serde_json::to_value(payload).unwrap_or_default(),
        ))
        .await;
    }
    if !pending.is_empty() {
        let payload = TerminalOutputPayload {
            run_id,
            project_id: project_id.clone(),
            stream,
            data: String::from_utf8_lossy(&pending).into_owned(),
        };
        sink.emit(&events::ephemeral(
            event_types::TERMINAL_OUTPUT,
            Some(&project_id),
            serde_json::to_value(payload).unwrap_or_default(),
        ))
        .await;
    }
}

impl TerminalService {
    pub fn new(db: Database, sink: EventSink) -> Self {
        Self {
            db,
            sink,
            runs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Run>> {
        self.runs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts `command` in `root`; output and exit arrive as events.
    pub async fn run(&self, project_id: &str, root: &Path, command: &str) -> AppResult<String> {
        let command = command.trim();
        if command.is_empty() {
            return Err(AppError::validation("command", "must not be empty"));
        }
        if command.chars().count() > MAX_COMMAND_CHARS {
            return Err(AppError::validation(
                "command",
                format!("must be at most {MAX_COMMAND_CHARS} characters"),
            ));
        }
        let run_id = new_id();
        {
            let mut runs = self.lock();
            if runs.len() >= MAX_CONCURRENT_RUNS {
                return Err(AppError::conflict(
                    "terminal.busy",
                    format!("At most {MAX_CONCURRENT_RUNS} commands can run at the same time"),
                ));
            }
            runs.insert(
                run_id.clone(),
                Run {
                    pid: None,
                    cancelled: false,
                },
            );
        }
        let script = format!(
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $OutputEncoding = [Text.Encoding]::UTF8; {command}"
        );
        let mut process = Command::new("powershell.exe");
        process
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &script,
            ])
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        process.creation_flags(CREATE_NO_WINDOW);
        let mut child = match process.spawn() {
            Ok(child) => child,
            Err(e) => {
                self.lock().remove(&run_id);
                return Err(AppError::conflict(
                    "terminal.unavailable",
                    format!("PowerShell could not start: {e}"),
                ));
            }
        };
        if let Some(run) = self.lock().get_mut(&run_id) {
            run.pid = child.id();
        }
        {
            let (project, text) = (project_id.to_string(), command.to_string());
            if let Err(e) = self
                .db
                .call(move |conn| {
                    agent_work::audit(
                        conn,
                        Some(&project),
                        None,
                        "terminal.run",
                        "user",
                        Some("local-user"),
                        &json!({ "command": text }),
                    )
                })
                .await
            {
                tracing::warn!(error = %e, "could not audit terminal run");
            }
        }
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let service = self.clone();
        let (id, project) = (run_id.clone(), project_id.to_string());
        tokio::spawn(async move {
            let out = stdout.map(|r| {
                tokio::spawn(pump(
                    r,
                    service.sink.clone(),
                    id.clone(),
                    project.clone(),
                    TerminalStream::Stdout,
                ))
            });
            let err = stderr.map(|r| {
                tokio::spawn(pump(
                    r,
                    service.sink.clone(),
                    id.clone(),
                    project.clone(),
                    TerminalStream::Stderr,
                ))
            });
            let status = child.wait().await.ok();
            if let Some(task) = out {
                let _ = task.await;
            }
            if let Some(task) = err {
                let _ = task.await;
            }
            let cancelled = service.lock().remove(&id).is_some_and(|r| r.cancelled);
            let payload = TerminalExitedPayload {
                run_id: id,
                project_id: project.clone(),
                exit_code: status.and_then(|s| s.code()),
                cancelled,
            };
            service
                .sink
                .emit(&events::ephemeral(
                    event_types::TERMINAL_EXITED,
                    Some(&project),
                    serde_json::to_value(payload).unwrap_or_default(),
                ))
                .await;
        });
        Ok(run_id)
    }

    /// Stops a running command and every process it started.
    pub async fn cancel(&self, run_id: &str) -> AppResult<()> {
        let pid = {
            let mut runs = self.lock();
            let run = runs.get_mut(run_id).ok_or_else(|| {
                AppError::not_found("terminal.not_found", "This command is not running")
            })?;
            run.cancelled = true;
            run.pid
        };
        if let Some(pid) = pid {
            let mut kill = Command::new("taskkill");
            kill.args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            #[cfg(windows)]
            kill.creation_flags(CREATE_NO_WINDOW);
            let _ = kill.status().await;
        }
        Ok(())
    }

    /// Stops every running command (runtime shutdown).
    pub async fn cancel_all(&self) {
        let ids: Vec<String> = self.lock().keys().cloned().collect();
        for id in ids {
            let _ = self.cancel(&id).await;
        }
    }
}
