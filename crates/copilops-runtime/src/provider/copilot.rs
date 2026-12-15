//! GitHub Copilot provider (ADR-013) built on the official `copilot-sdk` crate.
//!
//! CopilOps owns the Copilot CLI process: it resolves the CLI by explicit path,
//! verifies its Authenticode signature, and launches `copilot --server --stdio`
//! with a CopilOps-owned `COPILOT_HOME` (no personal MCP servers, hooks or
//! settings leak in) and without ambient GitHub tokens. The SDK talks to it over
//! those pipes (`Client::from_streams`). The CLI exits when its stdin closes, so
//! it cannot outlive the runtime.
//!
//! Until the harness and sandbox exist (Phase 5) sessions are chat-only: an empty
//! tool allowlist, deny-all permission handling and a deny-all `PreToolUse` hook.

use super::{ChatProvider, DEFAULT_MODEL, ToolCall, ToolExecutor, TurnEvent, TurnRequest};
use async_trait::async_trait;
use copilops_protocol::ExecutionMode;
use copilops_protocol::{CopilotStatus, ModelInfo};
use copilot_sdk::hooks::{HookEvent, HookOutput, PreToolUseOutput, SessionHooks};
use copilot_sdk::session::Session;
use copilot_sdk::tool::ToolHandler;
use copilot_sdk::{
    AgentMode, Client, ClientMode, CreateSessionOptions, MessageOptions, ResumeSessionOptions,
    SessionId,
};
use copilot_sdk::{SystemMessageConfig, Tool, ToolInvocation, ToolResult, ToolResultExpanded};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, mpsc};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);
const TURN_IDLE_TIMEOUT: Duration = Duration::from_secs(600);
/// Ambient credentials the CLI must not pick up: CopilOps uses its own sign-in.
const STRIPPED_ENV: &[&str] = &[
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "COPILOT_GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "COPILOT_ALLOW_ALL",
];

/// Default install location of the standalone Copilot CLI on Windows.
pub fn default_cli_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| {
        PathBuf::from(dir)
            .join("GitHubCopilotCLI")
            .join("copilot.exe")
    })
}

struct Live {
    client: Client,
    child: Child,
}

struct SessionEntry {
    session: Arc<Session>,
    model: String,
    tools_in_flight: Arc<AtomicUsize>,
}

pub struct CopilotProvider {
    cli_path: Option<PathBuf>,
    home: PathBuf,
    verified: Mutex<Option<Result<String, String>>>,
    live: Mutex<Option<Live>>,
    sessions: Mutex<HashMap<String, SessionEntry>>,
    cached_status: Mutex<Option<CopilotStatus>>,
}

/// Lets through only the CopilOps tools of this session (whose handlers send
/// every call to the runtime's tool authority) and denies everything else,
/// including all of the CLI's built-in tools.
struct ToolGate {
    allowed: Vec<String>,
}

#[async_trait]
impl SessionHooks for ToolGate {
    async fn on_hook(&self, event: HookEvent) -> HookOutput {
        match event {
            HookEvent::PreToolUse { input, .. } => {
                if self.allowed.contains(&input.tool_name) {
                    return HookOutput::PreToolUse(PreToolUseOutput {
                        permission_decision: Some("allow".to_string()),
                        ..Default::default()
                    });
                }
                tracing::warn!(tool = %input.tool_name, "denied tool outside the CopilOps tool set");
                HookOutput::PreToolUse(PreToolUseOutput {
                    permission_decision: Some("deny".to_string()),
                    permission_decision_reason: Some(
                        "This tool is not available in CopilOps Desktop.".to_string(),
                    ),
                    ..Default::default()
                })
            }
            _ => HookOutput::None,
        }
    }
}

/// Forwards an SDK tool call to the runtime's tool authority.
struct ToolBridge {
    executor: Arc<dyn ToolExecutor>,
    conversation_id: String,
    in_flight: Arc<AtomicUsize>,
}

/// Counts a tool call for as long as it runs, even if it is dropped midway.
struct InFlight(Arc<AtomicUsize>);

impl InFlight {
    fn start(counter: &Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(Arc::clone(counter))
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl ToolHandler for ToolBridge {
    async fn call(&self, invocation: ToolInvocation) -> Result<ToolResult, copilot_sdk::Error> {
        let _running = InFlight::start(&self.in_flight);
        let output = self
            .executor
            .execute(ToolCall {
                conversation_id: self.conversation_id.clone(),
                call_id: invocation.tool_call_id.clone(),
                name: invocation.tool_name.clone(),
                arguments: invocation.arguments.clone(),
            })
            .await;
        Ok(if output.ok {
            ToolResult::Text(output.text)
        } else {
            ToolResult::Expanded(ToolResultExpanded::new(output.text, "failure"))
        })
    }
}

/// The SDK tool definitions and allowlist for a turn (empty for Work).
fn session_tools(request: &TurnRequest, in_flight: &Arc<AtomicUsize>) -> (Vec<Tool>, Vec<String>) {
    let Some(executor) = &request.tools else {
        return (Vec::new(), Vec::new());
    };
    let tools: Vec<Tool> = executor
        .specs()
        .into_iter()
        .map(|spec| {
            Tool::new(spec.name)
                .with_description(spec.description)
                .with_parameters(spec.parameters)
                // The CLI must not ask for permission: the runtime authorizes the call.
                .with_skip_permission(true)
                .with_handler(Arc::new(ToolBridge {
                    executor: Arc::clone(executor),
                    conversation_id: request.conversation_id.clone(),
                    in_flight: Arc::clone(in_flight),
                }))
        })
        .collect();
    let names = tools.iter().map(|t| t.name.clone()).collect();
    (tools, names)
}

fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    for key in STRIPPED_ENV {
        cmd.env_remove(key);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn unavailable(
    message: impl Into<String>,
    version: Option<String>,
    cli_available: bool,
) -> CopilotStatus {
    CopilotStatus {
        cli_available,
        cli_version: version,
        signed_in: false,
        login: None,
        models: Vec::new(),
        default_model: DEFAULT_MODEL.to_string(),
        message: Some(message.into()),
    }
}

/// Checks that the binary is Authenticode-signed by GitHub and returns its version.
async fn verify_cli(path: &Path) -> Result<String, String> {
    if !path.is_file() {
        return Err(format!(
            "GitHub Copilot CLI was not found at {}. Install it (https://docs.github.com/copilot/how-tos/copilot-cli) and refresh.",
            path.display()
        ));
    }
    let output = crate::system::powershell()
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$s = Get-AuthenticodeSignature -LiteralPath $env:COPILOPS_VERIFY_PATH; \"$($s.Status)|$($s.SignerCertificate.Subject)\"",
        ])
        .env("COPILOPS_VERIFY_PATH", path)
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| format!("Could not verify the Copilot CLI signature: {e}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let (status, subject) = text.trim().split_once('|').unwrap_or(("", ""));
    if status != "Valid" || !subject.contains("GitHub, Inc.") {
        return Err(format!(
            "The Copilot CLI at {} is not signed by GitHub (signature: {status}). It will not be used.",
            path.display()
        ));
    }
    let version = command(path)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| format!("Could not run the Copilot CLI: {e}"))?;
    let first_line = String::from_utf8_lossy(&version.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    Ok(first_line
        .trim_start_matches("GitHub Copilot CLI")
        .trim()
        .trim_end_matches('.')
        .to_string())
}

impl CopilotProvider {
    pub fn new(cli_path: Option<PathBuf>, home: PathBuf) -> Self {
        Self {
            cli_path,
            home,
            verified: Mutex::new(None),
            live: Mutex::new(None),
            sessions: Mutex::new(HashMap::new()),
            cached_status: Mutex::new(None),
        }
    }

    async fn verified_cli(&self) -> Result<(PathBuf, String), String> {
        let path = self
            .cli_path
            .clone()
            .ok_or("No location is known for the GitHub Copilot CLI.")?;
        let mut verified = self.verified.lock().await;
        if verified.is_none() {
            *verified = Some(verify_cli(&path).await);
        }
        match verified.as_ref() {
            Some(Ok(version)) => Ok((path, version.clone())),
            Some(Err(message)) => Err(message.clone()),
            None => Err("Copilot CLI verification did not run".into()),
        }
    }

    /// Returns a running client, (re)starting the CLI server when needed.
    async fn client(&self) -> Result<Client, String> {
        let mut live = self.live.lock().await;
        if let Some(current) = live.as_mut() {
            if matches!(current.child.try_wait(), Ok(None)) {
                return Ok(current.client.clone());
            }
            tracing::warn!("Copilot CLI server exited; restarting");
            self.sessions.lock().await.clear();
            *live = None;
        }
        let (path, _) = self.verified_cli().await?;
        std::fs::create_dir_all(&self.home)
            .map_err(|e| format!("Cannot create the Copilot home directory: {e}"))?;
        let mut child = command(&path)
            .args([
                "--server",
                "--stdio",
                "--no-auto-update",
                "--log-level",
                "error",
            ])
            .env("COPILOT_HOME", &self.home)
            .current_dir(&self.home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("Could not start the Copilot CLI: {e}"))?;
        let stdin = child.stdin.take().ok_or("Copilot CLI stdin unavailable")?;
        let stdout = child
            .stdout
            .take()
            .ok_or("Copilot CLI stdout unavailable")?;
        let client =
            Client::from_streams(ClientMode::CodingAgent, stdout, stdin, self.home.clone())
                .map_err(|e| format!("Copilot SDK connection failed: {e}"))?;
        client
            .verify_protocol_version()
            .await
            .map_err(|e| format!("Copilot CLI protocol check failed: {e}"))?;
        tracing::info!(pid = child.id(), "Copilot CLI server started");
        *live = Some(Live {
            client: client.clone(),
            child,
        });
        Ok(client)
    }

    async fn compute_status(&self) -> CopilotStatus {
        let version = match self.verified_cli().await {
            Ok((_, version)) => version,
            Err(message) => return unavailable(message, None, false),
        };
        let client = match self.client().await {
            Ok(client) => client,
            Err(message) => return unavailable(message, Some(version), true),
        };
        let auth = match client.get_auth_status().await {
            Ok(auth) => auth,
            Err(e) => {
                return unavailable(
                    format!("Could not read the Copilot sign-in state: {e}"),
                    Some(version),
                    true,
                );
            }
        };
        if !auth.is_authenticated {
            return unavailable(
                "Sign in to GitHub Copilot to start conversations. CopilOps keeps its own Copilot sign-in, separate from your terminal.",
                Some(version),
                true,
            );
        }
        let models = match client.list_models().await {
            Ok(models) => models
                .into_iter()
                .map(|m| ModelInfo {
                    name: m.name.clone(),
                    id: m.id,
                })
                .collect(),
            Err(e) => {
                return unavailable(
                    format!("Could not list Copilot models: {e}"),
                    Some(version),
                    true,
                );
            }
        };
        CopilotStatus {
            cli_available: true,
            cli_version: Some(version),
            signed_in: true,
            login: auth.login,
            models,
            default_model: DEFAULT_MODEL.to_string(),
            message: None,
        }
    }

    fn session_options(
        request: &TurnRequest,
        in_flight: &Arc<AtomicUsize>,
    ) -> CreateSessionOptions {
        let (tools, names) = session_tools(request, in_flight);
        let mut options = CreateSessionOptions::default()
            .with_model(request.model.clone())
            .with_working_directory(request.working_directory.clone())
            .with_permissions(|group| group.deny_all_permissions())
            .with_tools(|group| {
                group
                    .with_definitions(tools)
                    .with_available_tools(names.clone())
            })
            .with_hooks(|group| group.with_handlers(Arc::new(ToolGate { allowed: names })))
            .with_events(|group| group.with_streaming(true));
        if let Some(text) = &request.instructions {
            options = options.with_system_message(
                SystemMessageConfig::new()
                    .with_mode("append")
                    .with_content(text.clone()),
            );
        }
        options
    }

    /// Reuses the live session, resumes a stored one, or creates a new one.
    async fn session_for(
        &self,
        client: &Client,
        request: &TurnRequest,
    ) -> Result<(Arc<Session>, bool, Arc<AtomicUsize>), String> {
        let mut sessions = self.sessions.lock().await;
        if let Some(entry) = sessions.get_mut(&request.conversation_id) {
            if entry.model != request.model {
                entry
                    .session
                    .set_model(&request.model, None)
                    .await
                    .map_err(|e| format!("Could not switch model: {e}"))?;
                entry.model = request.model.clone();
            }
            return Ok((
                Arc::clone(&entry.session),
                false,
                Arc::clone(&entry.tools_in_flight),
            ));
        }
        let in_flight = &Arc::new(AtomicUsize::new(0));
        let mut created = false;
        let session = match &request.provider_session_id {
            Some(id) => {
                let (tools, names) = session_tools(request, in_flight);
                let mut resume = ResumeSessionOptions::new(SessionId::new(id.clone()))
                    .with_model(request.model.clone())
                    .with_working_directory(request.working_directory.clone())
                    .with_permissions(|group| group.deny_all_permissions())
                    .with_tools(|group| {
                        group
                            .with_definitions(tools)
                            .with_available_tools(names.clone())
                    })
                    .with_hooks(|group| group.with_handlers(Arc::new(ToolGate { allowed: names })))
                    .with_events(|group| group.with_streaming(true));
                if let Some(text) = &request.instructions {
                    resume = resume.with_system_message(
                        SystemMessageConfig::new()
                            .with_mode("append")
                            .with_content(text.clone()),
                    );
                }
                match client.resume_session(resume).await {
                    Ok(session) => session,
                    Err(e) => {
                        tracing::warn!(error = %e, "could not resume Copilot session; starting a new one");
                        created = true;
                        client
                            .create_session(Self::session_options(request, in_flight))
                            .await
                            .map_err(|e| e.to_string())?
                    }
                }
            }
            None => {
                created = true;
                client
                    .create_session(Self::session_options(request, in_flight))
                    .await
                    .map_err(|e| e.to_string())?
            }
        };
        let session = Arc::new(session);
        sessions.insert(
            request.conversation_id.clone(),
            SessionEntry {
                session: Arc::clone(&session),
                model: request.model.clone(),
                tools_in_flight: Arc::clone(in_flight),
            },
        );
        Ok((session, created, Arc::clone(in_flight)))
    }
}

#[async_trait]
impl ChatProvider for CopilotProvider {
    fn name(&self) -> &'static str {
        "copilot"
    }

    async fn status(&self, refresh: bool) -> CopilotStatus {
        if !refresh && let Some(status) = self.cached_status.lock().await.clone() {
            return status;
        }
        let status = self.compute_status().await;
        *self.cached_status.lock().await = Some(status.clone());
        status
    }

    async fn sign_in(&self) -> CopilotStatus {
        let path = match self.verified_cli().await {
            Ok((path, _)) => path,
            Err(message) => return unavailable(message, None, false),
        };
        if let Err(e) = std::fs::create_dir_all(&self.home) {
            return unavailable(
                format!("Cannot create the Copilot home directory: {e}"),
                None,
                true,
            );
        }
        // Official browser sign-in; the token goes to the Windows credential store.
        let child = command(&path)
            .arg("login")
            .env("COPILOT_HOME", &self.home)
            .current_dir(&self.home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn();
        let outcome = match child {
            Ok(mut child) => match tokio::time::timeout(SIGN_IN_TIMEOUT, child.wait()).await {
                Ok(Ok(status)) if status.success() => None,
                Ok(Ok(status)) => Some(format!(
                    "Copilot sign-in did not complete (exit status {status})."
                )),
                Ok(Err(e)) => Some(format!("Copilot sign-in failed: {e}")),
                Err(_) => Some("Copilot sign-in timed out after 5 minutes.".to_string()),
            },
            Err(e) => Some(format!("Could not start Copilot sign-in: {e}")),
        };
        // Restart the server so it picks up the new credentials.
        self.sessions.lock().await.clear();
        *self.live.lock().await = None;
        let mut status = self.status(true).await;
        if let (Some(message), false) = (outcome, status.signed_in) {
            status.message = Some(message);
        }
        status
    }

    async fn start_turn(&self, request: TurnRequest) -> Result<mpsc::Receiver<TurnEvent>, String> {
        let client = self.client().await?;
        let (session, created, tools_in_flight) = self.session_for(&client, &request).await?;
        let mut events = session.subscribe();
        let agent_mode = match request.execution_mode {
            ExecutionMode::Ask => AgentMode::Interactive,
            ExecutionMode::Plan => AgentMode::Plan,
        };
        session
            .send(MessageOptions::new(request.prompt.as_str()).with_agent_mode(agent_mode))
            .await
            .map_err(|e| format!("Could not send the message to Copilot: {e}"))?;
        let (tx, rx) = mpsc::channel(256);
        if created {
            let _ = tx
                .send(TurnEvent::SessionBound(session.id().to_string()))
                .await;
        }
        tokio::spawn(async move {
            let mut streamed = String::new();
            let mut final_message: Option<String> = None;
            let mut error: Option<String> = None;
            let ending = loop {
                let event = match tokio::time::timeout(TURN_IDLE_TIMEOUT, events.recv()).await {
                    // Silence is expected while a tool runs: it may be waiting for the
                    // user's review or for other agents.
                    Err(_) if tools_in_flight.load(Ordering::SeqCst) > 0 => continue,
                    Err(_) => break TurnEvent::Failed("Copilot did not respond in time.".into()),
                    Ok(Err(_)) => {
                        break TurnEvent::Failed("The Copilot session closed unexpectedly.".into());
                    }
                    Ok(Ok(event)) => event,
                };
                match event.event_type.as_str() {
                    "assistant.message_delta" => {
                        if let Some(delta) = event.data.get("deltaContent").and_then(|v| v.as_str())
                            && !delta.is_empty()
                        {
                            streamed.push_str(delta);
                            if tx.send(TurnEvent::Delta(delta.to_string())).await.is_err() {
                                return;
                            }
                        }
                    }
                    "assistant.message" => {
                        if let Some(content) = event.data.get("content").and_then(|v| v.as_str()) {
                            final_message = Some(content.to_string());
                        }
                    }
                    "session.error" => {
                        error = Some(
                            event
                                .data
                                .get("message")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Copilot reported an error.")
                                .to_string(),
                        );
                    }
                    "assistant.idle" | "session.idle" => {
                        let aborted = event
                            .data
                            .get("aborted")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        break match (aborted, error.take()) {
                            (true, _) => TurnEvent::Cancelled,
                            (false, Some(message)) => TurnEvent::Failed(message),
                            (false, None) => TurnEvent::Completed(
                                final_message.take().unwrap_or(streamed.clone()),
                            ),
                        };
                    }
                    _ => {}
                }
            };
            let _ = tx.send(ending).await;
        });
        Ok(rx)
    }

    async fn cancel(&self, conversation_id: &str) {
        let session = self
            .sessions
            .lock()
            .await
            .get(conversation_id)
            .map(|e| Arc::clone(&e.session));
        if let Some(session) = session
            && let Err(e) = session.abort().await
        {
            tracing::warn!(error = %e, "Copilot abort failed");
        }
    }

    async fn release(&self, conversation_id: &str) {
        let entry = self.sessions.lock().await.remove(conversation_id);
        if let Some(entry) = entry {
            let _ = tokio::time::timeout(Duration::from_secs(5), entry.session.disconnect()).await;
        }
    }

    async fn shutdown(&self) {
        self.sessions.lock().await.clear();
        if let Some(mut live) = self.live.lock().await.take() {
            drop(live.client);
            let _ = live.child.kill().await;
        }
    }
}
