//! Read-only Git inspection through the Git CLI, hardened against repository
//! configuration that would run programs: the file-system monitor hook is
//! disabled and diffs never use external diff drivers or text conversion.

use super::{ProjectFs, segments, unified_diff};
use crate::error::{AppError, AppResult};
use copilops_protocol::{GitDiffResult, GitFileChange, GitFileStatus, GitStatusResult};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

const GIT_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_CHANGES: usize = 2000;
/// Largest diff returned at once.
pub const MAX_DIFF_BYTES: usize = 512 * 1024;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct GitOutput {
    status: Option<i32>,
    stdout: Vec<u8>,
    stderr: String,
}

async fn git(fs: &ProjectFs, args: &[&str]) -> Result<GitOutput, String> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(fs.root())
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.quotepath=false",
            "-c",
            "color.ui=false",
        ])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let child = command.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "Git was not found on this computer.".to_string()
        } else {
            format!("Git could not start: {e}")
        }
    })?;
    let output = tokio::time::timeout(GIT_TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| "Git did not answer in time.".to_string())?
        .map_err(|e| format!("Git failed: {e}"))?;
    Ok(GitOutput {
        status: output.status.code(),
        stdout: output.stdout,
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}

fn status_of(code: u8) -> Option<GitFileStatus> {
    match code {
        b'M' => Some(GitFileStatus::Modified),
        b'A' => Some(GitFileStatus::Added),
        b'D' => Some(GitFileStatus::Deleted),
        b'R' => Some(GitFileStatus::Renamed),
        b'C' => Some(GitFileStatus::Copied),
        b'T' => Some(GitFileStatus::TypeChanged),
        _ => None,
    }
}

/// Parses `git status --porcelain=v2 --branch -z`.
fn parse_status(raw: &[u8]) -> GitStatusResult {
    let mut result = GitStatusResult {
        available: true,
        is_repository: true,
        branch: None,
        upstream: None,
        ahead: 0,
        behind: 0,
        changes: Vec::new(),
        truncated: false,
        message: None,
    };
    let text = String::from_utf8_lossy(raw);
    let mut records = text.split('\0').filter(|r| !r.is_empty());
    while let Some(record) = records.next() {
        if let Some(header) = record.strip_prefix("# ") {
            if let Some(head) = header.strip_prefix("branch.head ") {
                result.branch = (head != "(detached)").then(|| head.to_string());
            } else if let Some(up) = header.strip_prefix("branch.upstream ") {
                result.upstream = Some(up.to_string());
            } else if let Some(ab) = header.strip_prefix("branch.ab ") {
                for part in ab.split_whitespace() {
                    if let Some(n) = part.strip_prefix('+') {
                        result.ahead = n.parse().unwrap_or(0);
                    } else if let Some(n) = part.strip_prefix('-') {
                        result.behind = n.parse().unwrap_or(0);
                    }
                }
            }
            continue;
        }
        if result.changes.len() >= MAX_CHANGES {
            result.truncated = true;
            break;
        }
        let kind = record.as_bytes()[0];
        match kind {
            b'1' | b'2' | b'u' => {
                let fields: Vec<&str> = record
                    .splitn(
                        match kind {
                            b'1' => 9,
                            b'2' => 10,
                            _ => 11,
                        },
                        ' ',
                    )
                    .collect();
                let xy = fields.get(1).copied().unwrap_or("..").as_bytes();
                let path = fields.last().copied().unwrap_or_default().to_string();
                let original_path = if kind == b'2' {
                    records.next().map(str::to_string)
                } else {
                    None
                };
                if kind == b'u' {
                    result.changes.push(GitFileChange {
                        path,
                        original_path,
                        status: GitFileStatus::Conflicted,
                        staged: false,
                    });
                    continue;
                }
                let (index, worktree) = (
                    xy.first().copied().unwrap_or(b'.'),
                    xy.get(1).copied().unwrap_or(b'.'),
                );
                if let Some(status) = status_of(index) {
                    result.changes.push(GitFileChange {
                        path: path.clone(),
                        original_path: original_path.clone(),
                        status,
                        staged: true,
                    });
                }
                if let Some(status) = status_of(worktree) {
                    result.changes.push(GitFileChange {
                        path,
                        original_path,
                        status,
                        staged: false,
                    });
                }
            }
            b'?' => result.changes.push(GitFileChange {
                path: record[2..].to_string(),
                original_path: None,
                status: GitFileStatus::Untracked,
                staged: false,
            }),
            _ => {}
        }
    }
    result
}

fn unavailable(
    available: bool,
    is_repository: bool,
    message: impl Into<String>,
) -> GitStatusResult {
    GitStatusResult {
        available,
        is_repository,
        branch: None,
        upstream: None,
        ahead: 0,
        behind: 0,
        changes: Vec::new(),
        truncated: false,
        message: Some(message.into()),
    }
}

pub async fn status(fs: &ProjectFs) -> GitStatusResult {
    match git(
        fs,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "-z",
            "--untracked-files=all",
        ],
    )
    .await
    {
        Err(message) => unavailable(!message.starts_with("Git was not found"), false, message),
        Ok(out) if out.status == Some(0) => parse_status(&out.stdout),
        Ok(out) if out.stderr.contains("not a git repository") => {
            unavailable(true, false, "This folder is not a Git repository.")
        }
        Ok(out) => unavailable(true, false, out.stderr),
    }
}

fn truncate(mut diff: String) -> GitDiffResult {
    let truncated = diff.len() > MAX_DIFF_BYTES;
    if truncated {
        let mut cut = MAX_DIFF_BYTES;
        while !diff.is_char_boundary(cut) {
            cut -= 1;
        }
        diff.truncate(cut);
    }
    GitDiffResult { diff, truncated }
}

/// The diff of the working tree (or the index when `staged`), optionally for one
/// path. Untracked files are shown as additions.
pub async fn diff(fs: &ProjectFs, path: Option<&str>, staged: bool) -> AppResult<GitDiffResult> {
    let relative = match path {
        Some(p) => Some(segments(p)?.join("/")),
        None => None,
    };
    let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--no-color"];
    if staged {
        args.push("--cached");
    }
    if let Some(p) = relative.as_deref() {
        args.push("--");
        args.push(p);
    }
    let out = git(fs, &args)
        .await
        .map_err(|m| AppError::conflict("git.unavailable", m))?;
    if out.status != Some(0) {
        return Err(AppError::conflict("git.failed", out.stderr));
    }
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    if text.is_empty()
        && !staged
        && let Some(p) = relative.as_deref()
    {
        // An untracked file has no diff in Git; show it as a new file.
        let tracked = git(fs, &["ls-files", "--error-unmatch", "--", p])
            .await
            .map(|o| o.status == Some(0))
            .unwrap_or(true);
        if !tracked && let Ok((_, content, _)) = fs.read_text(p, super::Actor::User) {
            text = unified_diff(p, "", &content);
        }
    }
    Ok(truncate(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_v2_is_parsed() {
        let raw = b"# branch.oid abc\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
1 .M N... 100644 100644 100644 aaa bbb src/lib.rs\0\
1 A. N... 000000 100644 100644 000 ccc new file.txt\0\
2 R. N... 100644 100644 100644 ddd eee R100 docs/b.md\0docs/a.md\0\
u UU N... 100644 100644 100644 100644 f g h conflict.rs\0\
? notes/todo.md\0";
        let status = parse_status(raw);
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!(status.upstream.as_deref(), Some("origin/main"));
        assert_eq!((status.ahead, status.behind), (2, 1));
        let summary: Vec<(String, GitFileStatus, bool)> = status
            .changes
            .iter()
            .map(|c| (c.path.clone(), c.status, c.staged))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("src/lib.rs".into(), GitFileStatus::Modified, false),
                ("new file.txt".into(), GitFileStatus::Added, true),
                ("docs/b.md".into(), GitFileStatus::Renamed, true),
                ("conflict.rs".into(), GitFileStatus::Conflicted, false),
                ("notes/todo.md".into(), GitFileStatus::Untracked, false),
            ]
        );
        assert_eq!(
            status.changes[2].original_path.as_deref(),
            Some("docs/a.md")
        );
    }
}
