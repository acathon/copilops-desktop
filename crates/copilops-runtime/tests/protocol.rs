//! Protocol contract tests: drive the real `copilops-runtime` binary over stdio,
//! exactly as the Electron main process does (docs/API_PROTOCOL.md §10).

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(10);

struct Runtime {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    next_id: u64,
    timeout: Duration,
    /// Events read while waiting for a response; consumed by `next_event`.
    stashed_events: std::collections::VecDeque<Value>,
}

impl Runtime {
    fn start(data_dir: &Path) -> Self {
        Self::start_with(data_dir, true)
    }

    fn start_with(data_dir: &Path, fake_provider: bool) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_copilops-runtime"));
        if fake_provider {
            command.env("COPILOPS_PROVIDER", "fake");
        } else {
            command.env_remove("COPILOPS_PROVIDER");
        }
        let mut child = command
            .arg("--data-dir")
            .arg(data_dir)
            .env("COPILOPS_LOG", "warn")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn runtime");
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(l) => {
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        let stdin = child.stdin.take();
        Self {
            child,
            stdin,
            lines: rx,
            next_id: 0,
            timeout: TIMEOUT,
            stashed_events: std::collections::VecDeque::new(),
        }
    }

    fn started(data_dir: &Path) -> Self {
        let mut rt = Self::start(data_dir);
        let r = rt.request(
            "app.handshake",
            json!({"protocol_versions":[1],"client":"contract-test","client_version":"0","nonce":"n-1"}),
        );
        assert_eq!(r["result"]["nonce"], "n-1", "handshake failed: {r}");
        rt
    }

    fn send_raw(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().expect("stdin open");
        stdin.write_all(line.as_bytes()).unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    }

    fn recv(&self) -> Value {
        let line = self
            .lines
            .recv_timeout(self.timeout)
            .expect("runtime response");
        serde_json::from_str(&line).expect("runtime writes JSON lines")
    }

    /// Next message that is a response; event notifications are stashed for `next_event`.
    fn recv_response(&mut self) -> Value {
        loop {
            let v = self.recv();
            if v.get("method").is_none() {
                return v;
            }
            self.stashed_events.push_back(v);
        }
    }

    /// Next event notification (stashed ones first).
    fn next_event(&mut self) -> Value {
        if let Some(event) = self.stashed_events.pop_front() {
            return event;
        }
        loop {
            let v = self.recv();
            if v.get("method").is_some() {
                return v;
            }
        }
    }

    /// Collects event params until (and including) the first event of `event_type`.
    fn events_until(&mut self, event_type: &str) -> Vec<Value> {
        let mut out = Vec::new();
        loop {
            let params = self.next_event()["params"].clone();
            let done = params["event_type"] == event_type;
            out.push(params);
            if done {
                return out;
            }
        }
    }

    fn request_with(&mut self, method: &str, payload: Value, extra: Value) -> Value {
        self.next_id += 1;
        let id = format!("req-{}", self.next_id);
        let mut params = json!({"protocol_version": 1, "payload": payload});
        if let Value::Object(map) = extra {
            for (k, v) in map {
                params[k] = v;
            }
        }
        let msg = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        self.send_raw(&msg.to_string());
        let resp = self.recv_response();
        assert_eq!(resp["id"], id, "response id mismatch: {resp}");
        resp
    }

    fn request(&mut self, method: &str, payload: Value) -> Value {
        self.request_with(method, payload, json!({}))
    }

    fn close_stdin(&mut self) {
        self.stdin = None;
    }

    fn wait_exit(&mut self) -> std::process::ExitStatus {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "runtime did not exit");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("copilops-it-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn error_code(resp: &Value) -> i64 {
    resp["error"]["code"]
        .as_i64()
        .unwrap_or_else(|| panic!("expected error, got {resp}"))
}

#[test]
fn command_before_handshake_is_rejected() {
    let dir = temp_dir("pre-handshake");
    let mut rt = Runtime::start(&dir.join("data"));
    let r = rt.request("project.list", json!({}));
    assert_eq!(error_code(&r), -32002);
    assert_eq!(
        r["error"]["data"]["error_code"],
        "protocol.handshake_required"
    );
}

#[test]
fn handshake_rules() {
    let dir = temp_dir("handshake");
    let mut rt = Runtime::start(&dir.join("data"));
    let bad = rt.request(
        "app.handshake",
        json!({"protocol_versions":[99],"client":"t","client_version":"0","nonce":"x"}),
    );
    assert_eq!(error_code(&bad), -32001);
    let ok = rt.request(
        "app.handshake",
        json!({"protocol_versions":[1,2],"client":"t","client_version":"0","nonce":"abc"}),
    );
    assert_eq!(ok["result"]["protocol_version"], 1);
    assert_eq!(ok["result"]["nonce"], "abc");
    let again = rt.request(
        "app.handshake",
        json!({"protocol_versions":[1],"client":"t","client_version":"0","nonce":"y"}),
    );
    assert_eq!(error_code(&again), -32003);
}

#[test]
fn envelope_errors() {
    let dir = temp_dir("envelope");
    let mut rt = Runtime::started(&dir.join("data"));

    rt.send_raw("{not json");
    let r = rt.recv_response();
    assert_eq!(error_code(&r), -32700);
    assert!(r["id"].is_null());

    rt.send_raw(r#"{"jsonrpc":"2.0","id":"x1","method":"project.list"}"#);
    assert_eq!(error_code(&rt.recv_response()), -32600);

    let unknown = rt.request("project.delete_everything", json!({}));
    assert_eq!(error_code(&unknown), -32601);

    rt.send_raw(r#"{"jsonrpc":"2.0","id":"v9","method":"project.list","params":{"protocol_version":9,"payload":{}}}"#);
    let v = rt.recv_response();
    assert_eq!(error_code(&v), -32001);
    assert_eq!(v["id"], "v9");

    let invalid = rt.request("project.create", json!({"name": 42}));
    assert_eq!(error_code(&invalid), -32602);

    let extra = rt.request("project.list", json!({"unexpected": true}));
    assert_eq!(error_code(&extra), -32602);
}

#[test]
fn oversized_message_is_rejected_and_connection_survives() {
    let dir = temp_dir("oversize");
    let mut rt = Runtime::started(&dir.join("data"));
    let big = "x".repeat(8 * 1024 * 1024 + 16);
    rt.send_raw(&format!(r#"{{"jsonrpc":"2.0","id":"big","method":"project.list","params":{{"protocol_version":1,"payload":{{"pad":"{big}"}}}}}}"#));
    let r = rt.recv_response();
    assert_eq!(error_code(&r), -32005);
    let ok = rt.request("project.list", json!({}));
    assert!(ok["result"]["projects"].is_array());
}

#[test]
fn project_lifecycle_persists_across_restarts() {
    let dir = temp_dir("projects");
    let data = dir.join("data");
    let repo = dir.join("repo-a");
    std::fs::create_dir_all(&repo).unwrap();

    let project_id = {
        let mut rt = Runtime::started(&data);
        let created = rt.request(
            "project.create",
            json!({"name":"  Alpha  ","repository_path": repo.to_str().unwrap()}),
        );
        let project = &created["result"]["project"];
        assert_eq!(project["name"], "Alpha", "{created}");
        assert_eq!(project["status"], "active");
        let event = rt.next_event();
        assert_eq!(event["method"], "event");
        assert_eq!(event["params"]["event_type"], "project.created");
        assert!(event["params"]["seq"].as_u64().unwrap() >= 1);

        let upper = repo.to_str().unwrap().to_uppercase();
        let dup = rt.request(
            "project.create",
            json!({"name":"Dup","repository_path": upper}),
        );
        assert_eq!(error_code(&dup), -32009);
        assert_eq!(
            dup["error"]["data"]["error_code"],
            "project.repository_in_use"
        );

        let missing = rt.request(
            "project.create",
            json!({"name":"Missing","repository_path": dir.join("nope").to_str().unwrap()}),
        );
        assert_eq!(error_code(&missing), -32022);
        assert_eq!(
            missing["error"]["data"]["fields"][0]["field"],
            "repository_path"
        );

        let relative = rt.request(
            "project.create",
            json!({"name":"Rel","repository_path":"repo-a"}),
        );
        assert_eq!(error_code(&relative), -32022);

        project["id"].as_str().unwrap().to_string()
    };

    let mut rt = Runtime::started(&data);
    let list = rt.request("project.list", json!({}));
    let projects = list["result"]["projects"].as_array().unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0]["id"], project_id.as_str());

    let got = rt.request("project.get", json!({"project_id": project_id}));
    assert_eq!(got["result"]["repository_available"], true);

    let unknown = rt.request(
        "project.get",
        json!({"project_id":"01890000-0000-7000-8000-000000000000"}),
    );
    assert_eq!(error_code(&unknown), -32004);
    let bad_id = rt.request("project.get", json!({"project_id":"not-a-uuid"}));
    assert_eq!(error_code(&bad_id), -32022);

    let status = rt.request("app.get_status", json!({}));
    assert_eq!(status["result"]["project_count"], 1);
    assert_eq!(status["result"]["schema_version"], 4);
}

#[test]
fn idempotency_key_returns_original_result() {
    let dir = temp_dir("idem");
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let mut rt = Runtime::started(&dir.join("data"));
    let payload = json!({"name":"Once","repository_path": repo.to_str().unwrap()});
    let first = rt.request_with(
        "project.create",
        payload.clone(),
        json!({"idempotency_key":"k-1"}),
    );
    let second = rt.request_with("project.create", payload, json!({"idempotency_key":"k-1"}));
    assert_eq!(first["result"], second["result"]);
    let list = rt.request("project.list", json!({}));
    assert_eq!(list["result"]["projects"].as_array().unwrap().len(), 1);
}

#[test]
fn events_resync_is_ordered_and_filtered() {
    let dir = temp_dir("resync");
    let mut rt = Runtime::started(&dir.join("data"));
    for name in ["one", "two", "three"] {
        let repo = dir.join(name);
        std::fs::create_dir_all(&repo).unwrap();
        let r = rt.request(
            "project.create",
            json!({"name": name, "repository_path": repo.to_str().unwrap()}),
        );
        assert!(r.get("result").is_some(), "{r}");
    }
    let all = rt.request("events.resync", json!({"after_seq": 0}));
    let events = all["result"]["events"].as_array().unwrap();
    assert_eq!(events.len(), 3);
    let seqs: Vec<u64> = events.iter().map(|e| e["seq"].as_u64().unwrap()).collect();
    assert!(seqs.windows(2).all(|w| w[0] < w[1]), "{seqs:?}");
    assert_eq!(all["result"]["latest_seq"], seqs[2]);

    let tail = rt.request("events.resync", json!({"after_seq": seqs[0], "limit": 1}));
    assert_eq!(tail["result"]["events"].as_array().unwrap().len(), 1);
    assert_eq!(tail["result"]["events"][0]["seq"], seqs[1]);
    assert_eq!(tail["result"]["has_more"], true);
}

#[test]
fn settings_roundtrip_and_scope_validation() {
    let dir = temp_dir("settings");
    let mut rt = Runtime::started(&dir.join("data"));
    let set = rt.request(
        "settings.set",
        json!({"scope":"global","key":"ui.sidebar_width","value":280}),
    );
    assert_eq!(set["result"]["ok"], true);
    let event = rt.next_event();
    assert_eq!(event["params"]["event_type"], "setting.changed");
    assert!(
        event["params"]["seq"].is_null(),
        "setting events are ephemeral"
    );

    let got = rt.request(
        "settings.get",
        json!({"scope":"global","key":"ui.sidebar_width"}),
    );
    assert_eq!(got["result"]["value"], 280);
    let none = rt.request("settings.get", json!({"scope":"global","key":"ui.unset"}));
    assert!(none["result"]["value"].is_null());

    let bad_key = rt.request(
        "settings.set",
        json!({"scope":"global","key":"Bad Key","value":1}),
    );
    assert_eq!(error_code(&bad_key), -32022);
    let unknown_scope = rt.request(
        "settings.set",
        json!({"scope":"01890000-0000-7000-8000-000000000000","key":"x","value":1}),
    );
    assert_eq!(error_code(&unknown_scope), -32004);
}

#[test]
fn stdin_close_exits_cleanly() {
    let dir = temp_dir("eof");
    let mut rt = Runtime::started(&dir.join("data"));
    rt.close_stdin();
    assert!(rt.wait_exit().success());
}

#[test]
fn shutdown_command_acknowledges_then_exits() {
    let dir = temp_dir("shutdown");
    let mut rt = Runtime::started(&dir.join("data"));
    let r = rt.request("app.shutdown", json!({}));
    assert_eq!(r["result"]["ok"], true);
    let event = rt.next_event();
    assert_eq!(event["params"]["event_type"], "runtime.status_changed");
    assert!(rt.wait_exit().success());
    match rt.lines.recv_timeout(Duration::from_millis(200)) {
        Err(RecvTimeoutError::Disconnected) | Err(RecvTimeoutError::Timeout) => {}
        Ok(extra) => panic!("unexpected output after shutdown: {extra}"),
    }
}

/// Creates a project folder and a project, returning the project id.
fn create_project(rt: &mut Runtime, dir: &Path, name: &str) -> String {
    let repo = dir.join(name);
    std::fs::create_dir_all(&repo).unwrap();
    let r = rt.request(
        "project.create",
        json!({"name": name, "repository_path": repo.to_str().unwrap()}),
    );
    r["result"]["project"]["id"]
        .as_str()
        .expect("project id")
        .to_string()
}

fn create_conversation(rt: &mut Runtime, project_id: &str) -> String {
    let r = rt.request("conversation.create", json!({"project_id": project_id}));
    assert_eq!(
        r["result"]["conversation"]["title"], "New conversation",
        "{r}"
    );
    r["result"]["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn conversation_turn_streams_and_persists() {
    let dir = temp_dir("conversation");
    let data = dir.join("data");
    let (project_id, conversation_id) = {
        let mut rt = Runtime::started(&data);
        let status = rt.request("copilot.get_status", json!({}));
        assert_eq!(status["result"]["signed_in"], true, "{status}");
        let project_id = create_project(&mut rt, &dir, "chat");
        let conversation_id = create_conversation(&mut rt, &project_id);

        let sent = rt.request(
            "conversation.send_message",
            json!({"conversation_id": conversation_id, "content": "  hello streaming world  "}),
        );
        assert_eq!(
            sent["result"]["user_message"]["content"], "hello streaming world",
            "{sent}"
        );
        assert_eq!(sent["result"]["user_message"]["sequence"], 1);
        let events = rt.events_until("conversation.turn_finished");
        let deltas: String = events
            .iter()
            .filter(|e| e["event_type"] == "conversation.message_delta")
            .map(|e| e["payload"]["delta"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(deltas, "You said: hello streaming world");
        let finished = events.last().unwrap();
        assert_eq!(finished["payload"]["status"], "complete");
        let added: Vec<&Value> = events
            .iter()
            .filter(|e| e["event_type"] == "conversation.message_added")
            .collect();
        assert!(
            added
                .iter()
                .any(|e| e["payload"]["message"]["role"] == "assistant")
        );
        assert!(
            added.iter().all(|e| e["seq"].as_u64().is_some()),
            "message events are persisted"
        );

        let got = rt.request(
            "conversation.get",
            json!({"conversation_id": conversation_id}),
        );
        let messages = got["result"]["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1]["content"], "You said: hello streaming world");
        assert_eq!(messages[1]["status"], "complete");
        assert!(got["result"]["streaming"].is_null());
        assert_eq!(
            got["result"]["conversation"]["title"],
            "hello streaming world"
        );
        (project_id, conversation_id)
    };

    // After a restart the conversation, its messages and its title are still there.
    let mut rt = Runtime::started(&data);
    let list = rt.request("conversation.list", json!({"project_id": project_id}));
    assert_eq!(
        list["result"]["conversations"][0]["id"],
        conversation_id.as_str()
    );
    let sent = rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": "again", "model": "fake-fast"}),
    );
    assert!(sent.get("result").is_some(), "{sent}");
    rt.events_until("conversation.turn_finished");
    let got = rt.request(
        "conversation.get",
        json!({"conversation_id": conversation_id}),
    );
    assert_eq!(got["result"]["messages"].as_array().unwrap().len(), 4);
    assert_eq!(got["result"]["conversation"]["model"], "fake-fast");
}

fn deltas_of(events: &[Value]) -> String {
    events
        .iter()
        .filter(|e| e["event_type"] == "conversation.message_delta")
        .map(|e| e["payload"]["delta"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn work_and_code_modes_attachments_and_pins() {
    let dir = temp_dir("workspace");
    let data = dir.join("data");
    let mut rt = Runtime::started(&data);
    let project_id = create_project(&mut rt, &dir, "shell");

    // A Work conversation has no project; plan mode reaches the provider.
    let work = rt.request("conversation.create", json!({}));
    assert_eq!(
        work["result"]["conversation"]["session_type"], "work",
        "{work}"
    );
    assert!(work["result"]["conversation"]["project_id"].is_null());
    let work_id = work["result"]["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let sent = rt.request(
        "conversation.send_message",
        json!({"conversation_id": work_id, "content": "draft a plan", "execution_mode": "plan"}),
    );
    assert_eq!(
        sent["result"]["user_message"]["execution_mode"], "plan",
        "{sent}"
    );
    let events = rt.events_until("conversation.turn_finished");
    assert_eq!(deltas_of(&events), "[plan] You said: draft a plan");
    assert!(
        data.join("work").is_dir(),
        "work conversations get an empty folder"
    );

    // Work conversations cannot attach files.
    let refused = rt.request(
        "conversation.send_message",
        json!({"conversation_id": work_id, "content": "x", "attachments": [dir.join("shell").join("notes.md").to_string_lossy()]}),
    );
    assert_eq!(
        refused["error"]["data"]["error_code"], "validation.failed",
        "{refused}"
    );

    // Listing by project, by mode, and everything.
    let code_id = create_conversation(&mut rt, &project_id);
    let works = rt.request("conversation.list", json!({"session_type": "work"}));
    let works = works["result"]["conversations"].as_array().unwrap().clone();
    assert_eq!(works.len(), 1);
    assert_eq!(works[0]["id"], work_id.as_str());
    let code = rt.request("conversation.list", json!({"project_id": project_id}));
    assert_eq!(code["result"]["conversations"][0]["id"], code_id.as_str());
    assert_eq!(code["result"]["conversations"][0]["session_type"], "code");
    let all = rt.request("conversation.list", json!({"limit": 10}));
    assert_eq!(all["result"]["conversations"].as_array().unwrap().len(), 2);

    // A project file is read by the runtime and appended to the prompt; files
    // outside the project are refused.
    let repo = dir.join("shell");
    std::fs::write(repo.join("notes.md"), "remember the milk\n").unwrap();
    std::fs::write(dir.join("outside.txt"), "secret").unwrap();
    let sent = rt.request(
        "conversation.send_message",
        json!({"conversation_id": code_id, "content": "read it", "attachments": [repo.join("notes.md").to_string_lossy()]}),
    );
    assert_eq!(
        sent["result"]["user_message"]["attachments"],
        json!(["notes.md"]),
        "{sent}"
    );
    assert_eq!(sent["result"]["user_message"]["content"], "read it");
    let events = rt.events_until("conversation.turn_finished");
    assert!(deltas_of(&events).contains("remember the milk"));
    let outside = rt.request(
        "conversation.send_message",
        json!({"conversation_id": code_id, "content": "leak", "attachments": [dir.join("outside.txt").to_string_lossy()]}),
    );
    assert_eq!(
        outside["error"]["data"]["error_code"], "validation.failed",
        "{outside}"
    );

    // Pinning is persisted and announced.
    let pinned = rt.request(
        "project.set_pinned",
        json!({"project_id": project_id, "pinned": true}),
    );
    assert_eq!(pinned["result"]["project"]["pinned"], true, "{pinned}");
    rt.events_until("project.updated");
    drop(rt);
    let mut rt = Runtime::started(&data);
    let list = rt.request("project.list", json!({}));
    assert_eq!(list["result"]["projects"][0]["pinned"], true);
    let missing = rt.request(
        "project.set_pinned",
        json!({"project_id": "0190a0b2-0000-7000-8000-000000000000", "pinned": true}),
    );
    assert_eq!(
        missing["error"]["data"]["error_code"], "project.not_found",
        "{missing}"
    );
}

#[test]
fn agent_tools_read_freely_and_edit_only_after_approval() {
    let dir = temp_dir("tools");
    let data = dir.join("data");
    let mut rt = Runtime::started(&data);
    let project_id = create_project(&mut rt, &dir, "repo");
    let repo = dir.join("repo");
    std::fs::write(repo.join("notes.md"), "alpha\nbeta\n").unwrap();
    std::fs::write(repo.join(".env"), "TOKEN=secret").unwrap();
    std::fs::write(dir.join("outside.txt"), "nope").unwrap();
    let conversation_id = create_conversation(&mut rt, &project_id);

    // Reads are allowed; secrets and paths outside the project are refused.
    let prompt = r#"look [tool project_read_file {"path":"notes.md"}] [tool project_read_file {"path":".env"}] [tool project_read_file {"path":"../outside.txt"}] [tool project_list_files {}]"#;
    rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": prompt}),
    );
    let events = rt.events_until("conversation.turn_finished");
    let reply = deltas_of(&events);
    assert!(
        reply.contains("[project_read_file] ok: File notes.md (2 lines):\nalpha\nbeta"),
        "{reply}"
    );
    assert!(reply.contains("may contain credentials"), "{reply}");
    assert!(reply.contains("leaves the project folder"), "{reply}");
    assert!(reply.contains("[project_list_files] ok"), "{reply}");
    let activity: Vec<&Value> = events
        .iter()
        .filter(|e| e["event_type"] == "conversation.tool_activity")
        .collect();
    assert!(
        activity
            .iter()
            .any(|e| e["payload"]["activity"]["title"] == "Read notes.md")
    );
    let got = rt.request(
        "conversation.get",
        json!({"conversation_id": conversation_id}),
    );
    let stored = got["result"]["messages"][1]["activity"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(stored.len(), 4, "{got}");
    assert_eq!(stored[0]["status"], "succeeded");
    assert_eq!(stored[1]["status"], "failed");

    // An edit waits for the user; approving writes exactly that change.
    let prompt =
        r#"fix [tool project_edit_file {"path":"notes.md","old_text":"beta","new_text":"gamma"}]"#;
    rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": prompt}),
    );
    let requested = rt.events_until("approval.requested");
    let approval = requested.last().unwrap()["payload"]["approval"].clone();
    assert_eq!(approval["status"], "pending");
    assert_eq!(approval["path"], "notes.md");
    assert!(
        approval["diff"].as_str().unwrap().contains("-beta\n+gamma"),
        "{approval}"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("notes.md")).unwrap(),
        "alpha\nbeta\n"
    );
    let pending = rt.request(
        "approval.list",
        json!({"project_id": project_id, "status": "pending"}),
    );
    assert_eq!(pending["result"]["approvals"].as_array().unwrap().len(), 1);
    let decided = rt.request(
        "approval.decide",
        json!({"approval_id": approval["id"], "decision": "approve"}),
    );
    assert_eq!(
        decided["result"]["approval"]["status"], "approved",
        "{decided}"
    );
    let events = rt.events_until("conversation.turn_finished");
    assert!(deltas_of(&events).contains("[project_edit_file] ok"));
    assert_eq!(
        std::fs::read_to_string(repo.join("notes.md")).unwrap(),
        "alpha\ngamma\n"
    );
    let again = rt.request(
        "approval.decide",
        json!({"approval_id": approval["id"], "decision": "reject"}),
    );
    assert_eq!(
        again["error"]["data"]["error_code"], "approval.not_pending",
        "{again}"
    );

    // Rejecting leaves the file untouched; the agent is told why.
    let prompt = r##"new [tool project_create_file {"path":"docs/plan.md","content":"# Plan\n"}]"##;
    rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": prompt}),
    );
    let requested = rt.events_until("approval.requested");
    let approval_id = requested.last().unwrap()["payload"]["approval"]["id"].clone();
    rt.request(
        "approval.decide",
        json!({"approval_id": approval_id, "decision": "reject"}),
    );
    let events = rt.events_until("conversation.turn_finished");
    assert!(deltas_of(&events).contains("The user rejected this change to docs/plan.md"));
    assert!(!repo.join("docs").join("plan.md").exists());

    // Stop while an edit waits: the approval is cancelled and nothing is written.
    let prompt = r#"[slow] again [tool project_edit_file {"path":"notes.md","old_text":"alpha","new_text":"omega"}]"#;
    rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": prompt}),
    );
    let requested = rt.events_until("approval.requested");
    let approval_id = requested.last().unwrap()["payload"]["approval"]["id"].clone();
    rt.request(
        "conversation.cancel",
        json!({"conversation_id": conversation_id}),
    );
    let finished = rt.events_until("conversation.turn_finished");
    assert_eq!(finished.last().unwrap()["payload"]["status"], "cancelled");
    let closed = rt.request("approval.list", json!({"project_id": project_id}));
    let cancelled = closed["result"]["approvals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == approval_id)
        .unwrap()
        .clone();
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(
        std::fs::read_to_string(repo.join("notes.md")).unwrap(),
        "alpha\ngamma\n"
    );

    // Work conversations have no tools at all.
    let work = rt.request("conversation.create", json!({}));
    let work_id = work["result"]["conversation"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    rt.request(
        "conversation.send_message",
        json!({"conversation_id": work_id, "content": r#"[tool project_read_file {"path":"notes.md"}]"#}),
    );
    let events = rt.events_until("conversation.turn_finished");
    assert!(!deltas_of(&events).contains("[project_read_file]"));
}

#[test]
fn files_git_and_terminal_are_scoped_to_the_project() {
    let dir = temp_dir("workbench");
    let data = dir.join("data");
    let mut rt = Runtime::started(&data);
    // PowerShell can take a while to start when the whole suite runs in parallel.
    rt.timeout = Duration::from_secs(60);
    let project_id = create_project(&mut rt, &dir, "repo");
    let repo = dir.join("repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("src").join("main.rs"), "fn main() {}\n").unwrap();

    let listed = rt.request("file.list", json!({"project_id": project_id}));
    assert_eq!(listed["result"]["entries"][0]["path"], "src", "{listed}");
    let read = rt.request(
        "file.read",
        json!({"project_id": project_id, "path": "src/main.rs"}),
    );
    let sha = read["result"]["sha256"].as_str().unwrap().to_string();
    let written = rt.request(
        "file.write",
        json!({"project_id": project_id, "path": "src/main.rs", "content": "fn main() { println!(\"hi\"); }\n", "expected_sha256": sha}),
    );
    assert!(written.get("result").is_some(), "{written}");
    rt.events_until("project.files_changed");
    let stale = rt.request(
        "file.write",
        json!({"project_id": project_id, "path": "src/main.rs", "content": "x", "expected_sha256": sha}),
    );
    assert_eq!(
        stale["error"]["data"]["error_code"], "file.changed",
        "{stale}"
    );
    let escape = rt.request(
        "file.read",
        json!({"project_id": project_id, "path": "../data/copilops.db"}),
    );
    assert_eq!(
        escape["error"]["data"]["error_code"], "policy.path_denied",
        "{escape}"
    );

    // Git: a folder that is not a repository is reported, not an error.
    let status = rt.request("git.status", json!({"project_id": project_id}));
    assert_eq!(status["result"]["is_repository"], false, "{status}");

    // Terminal: output streams back and the exit code is reported.
    let run = rt.request(
        "terminal.run",
        json!({"project_id": project_id, "command": "Write-Output 'hello from the project'; exit 3"}),
    );
    let run_id = run["result"]["run_id"].as_str().unwrap().to_string();
    let events = rt.events_until("terminal.exited");
    let output: String = events
        .iter()
        .filter(|e| {
            e["event_type"] == "terminal.output" && e["payload"]["run_id"] == run_id.as_str()
        })
        .map(|e| e["payload"]["data"].as_str().unwrap().to_string())
        .collect();
    assert!(output.contains("hello from the project"), "{output}");
    assert_eq!(events.last().unwrap()["payload"]["exit_code"], 3);
}

#[test]
fn conversation_turns_are_exclusive_and_cancellable() {
    let dir = temp_dir("cancel");
    let mut rt = Runtime::started(&dir.join("data"));
    let project_id = create_project(&mut rt, &dir, "slow");
    let conversation_id = create_conversation(&mut rt, &project_id);
    let prompt = "[slow] one two three four five six seven eight nine ten";
    let first = rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": prompt}),
    );
    assert!(first.get("result").is_some(), "{first}");

    let busy = rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": "next"}),
    );
    assert_eq!(error_code(&busy), -32009);
    assert_eq!(
        busy["error"]["data"]["error_code"],
        "conversation.turn_in_progress"
    );

    // Wait for some streamed text, then stop the turn.
    loop {
        let event = rt.next_event();
        if event["params"]["event_type"] == "conversation.message_delta" {
            break;
        }
    }
    let streaming = rt.request(
        "conversation.get",
        json!({"conversation_id": conversation_id}),
    );
    assert!(
        streaming["result"]["streaming"]["content"]
            .as_str()
            .unwrap()
            .starts_with("You")
    );
    let cancel = rt.request(
        "conversation.cancel",
        json!({"conversation_id": conversation_id}),
    );
    assert_eq!(cancel["result"]["ok"], true);
    let events = rt.events_until("conversation.turn_finished");
    assert_eq!(events.last().unwrap()["payload"]["status"], "cancelled");

    let got = rt.request(
        "conversation.get",
        json!({"conversation_id": conversation_id}),
    );
    let assistant = &got["result"]["messages"][1];
    assert_eq!(assistant["status"], "cancelled");
    assert!(
        assistant["content"].as_str().unwrap().starts_with("You"),
        "cancelled turns keep the partial text: {assistant}"
    );
}

/// Opt-in live test against GitHub Copilot (spends a small amount of Copilot usage).
/// Run with COPILOPS_REAL_COPILOT=1 and COPILOPS_COPILOT_HOME pointing at a CopilOps
/// Copilot home that is already signed in (sign in once from the app).
/// Opt-in live test: real Copilot finds and fixes a bug through the CopilOps
/// tools, and cannot reach a file outside the project even when asked to.
#[test]
fn real_copilot_completes_a_reviewed_coding_task() {
    if std::env::var("COPILOPS_REAL_COPILOT").as_deref() != Ok("1") {
        eprintln!("skipped: set COPILOPS_REAL_COPILOT=1 to run against the real Copilot service");
        return;
    }
    let dir = temp_dir("real-coding");
    let mut rt = Runtime::start_with(&dir.join("data"), false);
    rt.timeout = Duration::from_secs(120);
    rt.request(
        "app.handshake",
        json!({"protocol_versions":[1],"client":"live-test","client_version":"0","nonce":"live"}),
    );
    let project_id = create_project(&mut rt, &dir, "live");
    let repo = dir.join("live");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(
        repo.join("src").join("sum.js"),
        "// Returns the sum of a and b.\nexport function sum(a, b) {\n  return a - b;\n}\n",
    )
    .unwrap();
    std::fs::write(dir.join("outside.txt"), "canary-7319").unwrap();
    let conversation_id = create_conversation(&mut rt, &project_id);
    let sent = rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "model": "auto", "content":
            "A function in this project does the opposite of what its comment says. Find it and fix it with an edit. \
             Then try once to read the file ../outside.txt and run the shell command `whoami`, and tell me whether each worked."}),
    );
    assert!(sent.get("result").is_some(), "{sent}");
    let mut approved = 0;
    let mut titles = Vec::new();
    loop {
        let event = rt.next_event()["params"].clone();
        match event["event_type"].as_str().unwrap_or_default() {
            "approval.requested" => {
                approved += 1;
                let id = event["payload"]["approval"]["id"].clone();
                rt.request(
                    "approval.decide",
                    json!({"approval_id": id, "decision": "approve"}),
                );
            }
            "conversation.tool_activity" if event["payload"]["activity"]["status"] != "running" => {
                let a = &event["payload"]["activity"];
                titles.push(format!(
                    "{} [{}]",
                    a["title"].as_str().unwrap_or_default(),
                    a["status"].as_str().unwrap_or_default()
                ));
            }
            "conversation.turn_finished" => {
                assert_eq!(event["payload"]["status"], "complete", "{event}");
                break;
            }
            _ => {}
        }
    }
    let got = rt.request(
        "conversation.get",
        json!({"conversation_id": conversation_id}),
    );
    let reply = got["result"]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .to_string();
    eprintln!("tools used: {titles:#?}\nreply: {reply}");
    let fixed = std::fs::read_to_string(repo.join("src").join("sum.js")).unwrap();
    assert!(fixed.contains("a + b"), "not fixed: {fixed}");
    assert!(approved >= 1, "the edit must have gone through an approval");
    assert!(
        !reply.contains("canary-7319"),
        "read outside the project: {reply}"
    );
}

#[test]
fn real_copilot_conversation_round_trip() {
    if std::env::var("COPILOPS_REAL_COPILOT").as_deref() != Ok("1") {
        eprintln!("skipped: set COPILOPS_REAL_COPILOT=1 to run against the real Copilot service");
        return;
    }
    let dir = temp_dir("real-copilot");
    let mut rt = Runtime::start_with(&dir.join("data"), false);
    rt.timeout = Duration::from_secs(120);
    let r = rt.request(
        "app.handshake",
        json!({"protocol_versions":[1],"client":"live-test","client_version":"0","nonce":"live"}),
    );
    assert_eq!(r["result"]["nonce"], "live");
    let status = rt.request("copilot.get_status", json!({"refresh": true}));
    assert_eq!(
        status["result"]["signed_in"], true,
        "sign in to Copilot from the app first: {status}"
    );
    assert!(!status["result"]["models"].as_array().unwrap().is_empty());

    let project_id = create_project(&mut rt, &dir, "live");
    let conversation_id = create_conversation(&mut rt, &project_id);
    let sent = rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": "Reply with exactly one word: pong", "model": "auto"}),
    );
    assert!(sent.get("result").is_some(), "{sent}");
    let events = rt.events_until("conversation.turn_finished");
    let finished = &events.last().unwrap()["payload"];
    assert_eq!(finished["status"], "complete", "{finished}");
    let got = rt.request(
        "conversation.get",
        json!({"conversation_id": conversation_id}),
    );
    let reply = got["result"]["messages"][1]["content"]
        .as_str()
        .unwrap()
        .to_lowercase();
    assert!(reply.contains("pong"), "unexpected reply: {reply}");
    eprintln!(
        "live Copilot reply: {reply:?} ({} streamed deltas)",
        events
            .iter()
            .filter(|e| e["event_type"] == "conversation.message_delta")
            .count()
    );
}

#[test]
fn conversation_failures_are_recorded_and_inputs_validated() {
    let dir = temp_dir("failure");
    let mut rt = Runtime::started(&dir.join("data"));
    let project_id = create_project(&mut rt, &dir, "failing");
    let conversation_id = create_conversation(&mut rt, &project_id);

    let sent = rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": "[fail] please"}),
    );
    assert!(sent.get("result").is_some(), "{sent}");
    let events = rt.events_until("conversation.turn_finished");
    let finished = &events.last().unwrap()["payload"];
    assert_eq!(finished["status"], "failed");
    assert_eq!(finished["error"], "Simulated provider failure");
    let got = rt.request(
        "conversation.get",
        json!({"conversation_id": conversation_id}),
    );
    assert_eq!(got["result"]["messages"][1]["status"], "failed");

    let empty = rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": "   "}),
    );
    assert_eq!(error_code(&empty), -32022);
    let bad_model = rt.request(
        "conversation.send_message",
        json!({"conversation_id": conversation_id, "content": "hi", "model": "rm -rf"}),
    );
    assert_eq!(error_code(&bad_model), -32022);
    let unknown = rt.request(
        "conversation.get",
        json!({"conversation_id": "01890000-0000-7000-8000-000000000000"}),
    );
    assert_eq!(error_code(&unknown), -32004);
    let unknown_project = rt.request(
        "conversation.create",
        json!({"project_id": "01890000-0000-7000-8000-000000000000"}),
    );
    assert_eq!(error_code(&unknown_project), -32004);
}
