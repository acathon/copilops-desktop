//! Project file access with the runtime's path policy (docs/HARNESS_SECURITY.md).
//!
//! Every path is relative to one project folder and is resolved by the runtime:
//! absolute paths, `..`, alternate data streams, Windows device names and the
//! `.git` folder are refused, and the final target (after following links) must
//! stay inside the canonical project folder. Files that commonly hold secrets
//! are refused to agents. A working directory is not a sandbox: these checks
//! guard the runtime's own reads and writes, not processes.

pub mod git;

use crate::error::{AppError, AppResult};
use copilops_protocol::{ErrorCode, FileEntry, FileKind};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

/// Largest file read for an agent or the editor.
pub const MAX_READ_BYTES: u64 = 512 * 1024;
/// Largest file written through CopilOps.
pub const MAX_WRITE_BYTES: usize = 1024 * 1024;
/// Lines returned by one agent read when no range is given.
pub const DEFAULT_READ_LINES: usize = 2000;
const MAX_SEARCH_FILE_BYTES: u64 = 1024 * 1024;
const MAX_LINE_CHARS: usize = 240;

const RESERVED_NAMES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];
const SECRET_DIRS: &[&str] = &[".ssh", ".aws", ".azure", ".gnupg", ".docker"];
const SECRET_NAMES: &[&str] = &[
    ".env",
    ".git-credentials",
    ".netrc",
    "_netrc",
    ".npmrc",
    ".pypirc",
    ".htpasswd",
    "credentials",
    "credentials.json",
    "secrets.json",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
];
const SECRET_EXTENSIONS: &[&str] = &["pem", "key", "pfx", "p12", "jks", "keystore", "kdbx"];
const ENV_TEMPLATES: &[&str] = &[".env.example", ".env.sample", ".env.template"];

/// Who is asking: the user (editor, file browser) or an agent tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor {
    User,
    Agent,
}

pub fn denied(message: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::Validation, message).with_code("policy.path_denied")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Splits a project-relative path into checked segments. `""` and `"."` mean
/// the project folder itself.
pub fn segments(relative: &str) -> AppResult<Vec<String>> {
    let normalized = relative.trim().replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(denied(format!(
            "'{relative}' must be a path relative to the project folder"
        )));
    }
    let mut parts = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(denied(format!("'{relative}' leaves the project folder")));
        }
        if part
            .chars()
            .any(|c| c.is_control() || "<>\"|?*".contains(c))
        {
            return Err(denied(format!("'{relative}' contains invalid characters")));
        }
        let lower = part.to_ascii_lowercase();
        let stem = lower.split('.').next().unwrap_or_default();
        if RESERVED_NAMES.contains(&stem) {
            return Err(denied(format!(
                "'{part}' is a reserved Windows device name"
            )));
        }
        if lower == ".git" {
            return Err(denied("The .git folder is managed by Git, not by agents"));
        }
        if part.ends_with('.') || part.ends_with(' ') {
            return Err(denied(format!("'{part}' ends with a dot or space")));
        }
        parts.push(part.to_string());
    }
    Ok(parts)
}

/// Whether a project-relative path probably holds credentials.
pub fn is_secret_path(relative: &str) -> bool {
    let lower = relative.replace('\\', "/").to_ascii_lowercase();
    let mut parts = lower.split('/').filter(|p| !p.is_empty()).peekable();
    while let Some(part) = parts.next() {
        let last = parts.peek().is_none();
        if !last && SECRET_DIRS.contains(&part) {
            return true;
        }
        if last {
            if ENV_TEMPLATES.contains(&part) {
                return false;
            }
            if SECRET_NAMES.contains(&part) || part.starts_with(".env.") {
                return true;
            }
            if let Some((_, ext)) = part.rsplit_once('.')
                && SECRET_EXTENSIONS.contains(&ext)
            {
                return true;
            }
        }
    }
    false
}

fn to_relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| {
            p.components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default()
}

fn is_text(bytes: &[u8]) -> bool {
    !bytes[..bytes.len().min(8192)].contains(&0) && std::str::from_utf8(bytes).is_ok()
}

/// One search hit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub path: String,
    pub line: usize,
    pub text: String,
}

/// The project folder, canonicalized once; all access goes through it.
#[derive(Debug, Clone)]
pub struct ProjectFs {
    root: PathBuf,
}

impl ProjectFs {
    pub fn open(root: &Path) -> AppResult<Self> {
        let root = std::fs::canonicalize(root).map_err(|_| {
            AppError::conflict(
                "project.repository_unavailable",
                "The project folder can no longer be found",
            )
        })?;
        if !root.is_dir() {
            return Err(AppError::conflict(
                "project.repository_unavailable",
                "The project folder can no longer be found",
            ));
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn check_actor(&self, relative: &str, actor: Actor) -> AppResult<()> {
        if actor == Actor::Agent && is_secret_path(relative) {
            return Err(denied(format!(
                "'{relative}' may contain credentials; agents cannot access it"
            )));
        }
        Ok(())
    }

    /// Resolves an existing file or folder; returns its canonical path and its
    /// normalized relative path.
    pub fn resolve_existing(&self, relative: &str, actor: Actor) -> AppResult<(PathBuf, String)> {
        let parts = segments(relative)?;
        let joined = parts.iter().fold(self.root.clone(), |p, s| p.join(s));
        let canonical = std::fs::canonicalize(&joined).map_err(|_| {
            AppError::not_found("file.not_found", format!("'{relative}' was not found"))
        })?;
        if !canonical.starts_with(&self.root) {
            return Err(denied(format!(
                "'{relative}' resolves outside the project folder"
            )));
        }
        let normalized = to_relative(&self.root, &canonical);
        if normalized
            .split('/')
            .any(|p| p.eq_ignore_ascii_case(".git"))
        {
            return Err(denied("The .git folder is managed by Git, not by agents"));
        }
        self.check_actor(&normalized, actor)?;
        Ok((canonical, normalized))
    }

    /// Resolves a file that may not exist yet. Its nearest existing ancestor must
    /// be inside the project; missing folders are created on write.
    pub fn resolve_new(&self, relative: &str, actor: Actor) -> AppResult<(PathBuf, String)> {
        let parts = segments(relative)?;
        if parts.is_empty() {
            return Err(denied("A file name is required"));
        }
        let mut existing = self.root.clone();
        let mut index = 0;
        while index < parts.len() {
            let next = existing.join(&parts[index]);
            match std::fs::symlink_metadata(&next) {
                Ok(_) => {
                    existing = std::fs::canonicalize(&next)
                        .map_err(|_| denied(format!("'{relative}' cannot be resolved")))?;
                    if !existing.starts_with(&self.root) {
                        return Err(denied(format!(
                            "'{relative}' resolves outside the project folder"
                        )));
                    }
                    index += 1;
                }
                Err(_) => break,
            }
        }
        let target = parts[index..].iter().fold(existing, |p, s| p.join(s));
        let normalized = to_relative(&self.root, &target);
        if normalized.is_empty() || target.is_dir() {
            return Err(denied(format!("'{relative}' is a folder")));
        }
        self.check_actor(&normalized, actor)?;
        Ok((target, normalized))
    }

    /// Lists a folder to `depth` levels, honouring .gitignore and hiding `.git`.
    pub fn list(
        &self,
        relative: &str,
        depth: usize,
        limit: usize,
    ) -> AppResult<(String, Vec<FileEntry>, bool)> {
        let (dir, normalized) = self.resolve_existing(relative, Actor::User)?;
        if !dir.is_dir() {
            return Err(AppError::validation("path", "is not a folder"));
        }
        let walker = ignore::WalkBuilder::new(&dir)
            .hidden(false)
            .git_ignore(true)
            .git_global(false)
            .require_git(false)
            .follow_links(false)
            .max_depth(Some(depth.max(1)))
            .sort_by_file_path(|a, b| a.cmp(b))
            .filter_entry(|e| e.file_name() != ".git")
            .build();
        let mut entries = Vec::new();
        let mut truncated = false;
        for entry in walker.flatten() {
            if entry.depth() == 0 {
                continue;
            }
            if entries.len() >= limit {
                truncated = true;
                break;
            }
            let path = to_relative(&self.root, entry.path());
            let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
            entries.push(FileEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                size: if is_dir {
                    None
                } else {
                    entry.metadata().ok().map(|m| m.len())
                },
                kind: if is_dir {
                    FileKind::Directory
                } else {
                    FileKind::File
                },
                path,
            });
        }
        // Folders first, then files, each alphabetically (case-insensitive).
        entries.sort_by(|a, b| {
            (a.kind != FileKind::Directory, a.path.to_lowercase())
                .cmp(&(b.kind != FileKind::Directory, b.path.to_lowercase()))
        });
        Ok((normalized, entries, truncated))
    }

    /// Reads a whole UTF-8 text file; returns (relative path, content, sha256).
    pub fn read_text(&self, relative: &str, actor: Actor) -> AppResult<(String, String, String)> {
        let (path, normalized) = self.resolve_existing(relative, actor)?;
        let metadata = std::fs::metadata(&path).map_err(|_| {
            AppError::not_found("file.not_found", format!("'{relative}' was not found"))
        })?;
        if !metadata.is_file() {
            return Err(AppError::validation(
                "path",
                format!("'{normalized}' is not a file"),
            ));
        }
        if metadata.len() > MAX_READ_BYTES {
            return Err(AppError::validation(
                "path",
                format!("'{normalized}' is larger than {} KB", MAX_READ_BYTES / 1024),
            ));
        }
        let bytes = std::fs::read(&path).map_err(|e| AppError::internal("read file", e))?;
        if !is_text(&bytes) {
            return Err(AppError::validation(
                "path",
                format!("'{normalized}' is not a text file"),
            ));
        }
        let sha = sha256_hex(&bytes);
        let content = String::from_utf8(bytes).unwrap_or_default();
        Ok((normalized, content, sha))
    }

    /// Writes a UTF-8 text file atomically. With `expected_sha256` the write fails
    /// if the file changed since it was read (`None` inside means "must not exist").
    pub fn write_text(
        &self,
        relative: &str,
        content: &str,
        expected_sha256: Option<Option<&str>>,
        actor: Actor,
    ) -> AppResult<(String, String)> {
        if content.len() > MAX_WRITE_BYTES {
            return Err(AppError::validation(
                "content",
                format!("must be at most {} KB", MAX_WRITE_BYTES / 1024),
            ));
        }
        let (target, normalized) = match self.resolve_existing(relative, actor) {
            Ok((path, normalized)) => {
                if !path.is_file() {
                    return Err(AppError::validation(
                        "path",
                        format!("'{normalized}' is not a file"),
                    ));
                }
                (path, normalized)
            }
            Err(e) if e.error_code == "file.not_found" => self.resolve_new(relative, actor)?,
            Err(e) => return Err(e),
        };
        if let Some(expected) = expected_sha256 {
            let current = std::fs::read(&target).ok().map(|b| sha256_hex(&b));
            if current.as_deref() != expected {
                return Err(AppError::conflict(
                    "file.changed",
                    format!("'{normalized}' changed since it was read"),
                ));
            }
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::internal("create folder", e))?;
            let parent = std::fs::canonicalize(parent)
                .map_err(|e| AppError::internal("resolve folder", e))?;
            if !parent.starts_with(&self.root) {
                return Err(denied(format!(
                    "'{relative}' resolves outside the project folder"
                )));
            }
        }
        let temp = target.with_file_name(format!(
            ".{}.copilops-{}",
            target
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            std::process::id()
        ));
        std::fs::write(&temp, content.as_bytes())
            .map_err(|e| AppError::internal("write file", e))?;
        if let Err(e) = std::fs::rename(&temp, &target) {
            let _ = std::fs::remove_file(&temp);
            return Err(AppError::internal("replace file", e));
        }
        Ok((normalized, sha256_hex(content.as_bytes())))
    }

    /// Case-insensitive search over text files (honours .gitignore). The query is
    /// a regular expression (linear-time engine, bounded size); text that is not
    /// a valid expression is searched literally.
    pub fn search(
        &self,
        query: &str,
        relative: &str,
        limit: usize,
        actor: Actor,
    ) -> AppResult<(Vec<SearchMatch>, bool)> {
        if query.trim().is_empty() {
            return Err(AppError::validation("query", "must not be empty"));
        }
        let build = |pattern: &str| {
            regex::RegexBuilder::new(pattern)
                .case_insensitive(true)
                .size_limit(1 << 20)
                .build()
        };
        let pattern = build(query)
            .or_else(|_| build(&regex::escape(query)))
            .map_err(|_| AppError::validation("query", "is too long or too complex"))?;
        let (dir, _) = self.resolve_existing(relative, actor)?;
        let walker = ignore::WalkBuilder::new(&dir)
            .hidden(false)
            .git_ignore(true)
            .git_global(false)
            .require_git(false)
            .follow_links(false)
            .filter_entry(|e| e.file_name() != ".git")
            .build();
        let mut matches = Vec::new();
        for entry in walker.flatten() {
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let path = to_relative(&self.root, entry.path());
            if actor == Actor::Agent && is_secret_path(&path) {
                continue;
            }
            if entry
                .metadata()
                .map(|m| m.len() > MAX_SEARCH_FILE_BYTES)
                .unwrap_or(true)
            {
                continue;
            }
            let Ok(bytes) = std::fs::read(entry.path()) else {
                continue;
            };
            if !is_text(&bytes) {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            for (index, line) in text.lines().enumerate() {
                if pattern.is_match(line) {
                    if matches.len() >= limit {
                        return Ok((matches, true));
                    }
                    let trimmed = line.trim();
                    matches.push(SearchMatch {
                        path: path.clone(),
                        line: index + 1,
                        text: if trimmed.chars().count() > MAX_LINE_CHARS {
                            format!(
                                "{}…",
                                trimmed.chars().take(MAX_LINE_CHARS).collect::<String>()
                            )
                        } else {
                            trimmed.to_string()
                        },
                    });
                }
            }
        }
        Ok((matches, false))
    }

    /// Repository instruction files the agent reads, relative to the project.
    pub fn instruction_files(&self) -> Vec<String> {
        [
            "AGENTS.md",
            ".github/copilot-instructions.md",
            "CLAUDE.md",
            "GEMINI.md",
        ]
        .into_iter()
        .filter(|p| self.root.join(p).is_file())
        .map(str::to_string)
        .collect()
    }
}

/// A unified diff between two texts, labelled with the file path.
pub fn unified_diff(path: &str, old: &str, new: &str) -> String {
    similar::TextDiff::from_lines(old, new)
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{path}"), &format!("b/{path}"))
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::new_id;

    fn sandbox() -> (PathBuf, ProjectFs) {
        let base = std::env::temp_dir().join(format!("copilops-fs-{}", new_id()));
        let project = base.join("project");
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::write(project.join("src").join("lib.rs"), "pub fn add() {}\n").unwrap();
        std::fs::write(project.join(".env"), "TOKEN=1").unwrap();
        std::fs::write(project.join(".gitignore"), "target/\n").unwrap();
        std::fs::create_dir_all(project.join("target")).unwrap();
        std::fs::write(project.join("target").join("out.txt"), "built").unwrap();
        std::fs::write(base.join("outside.txt"), "secret").unwrap();
        let fs = ProjectFs::open(&project).unwrap();
        (base, fs)
    }

    #[test]
    fn segments_refuse_escapes_and_device_names() {
        assert_eq!(segments("src\\lib.rs").unwrap(), vec!["src", "lib.rs"]);
        assert!(segments("").unwrap().is_empty());
        for bad in [
            "../x",
            "a/../../b",
            "C:\\x",
            "/etc",
            "a:b",
            "con.txt",
            ".git/config",
            "x.",
            "a|b",
        ] {
            assert!(segments(bad).is_err(), "{bad} should be refused");
        }
    }

    #[test]
    fn secret_paths_are_recognized() {
        for secret in [
            ".env",
            "app/.env.local",
            "certs/server.pem",
            ".ssh/config",
            "deploy/id_rsa",
            ".npmrc",
        ] {
            assert!(is_secret_path(secret), "{secret}");
        }
        for plain in [".env.example", "src/env.rs", "id_rsa.pub", "README.md"] {
            assert!(!is_secret_path(plain), "{plain}");
        }
    }

    #[test]
    fn reads_and_writes_stay_inside_the_project() {
        let (base, fs) = sandbox();
        let (path, content, sha) = fs.read_text("src/lib.rs", Actor::Agent).unwrap();
        assert_eq!(
            (path.as_str(), content.as_str()),
            ("src/lib.rs", "pub fn add() {}\n")
        );
        assert!(fs.read_text("../outside.txt", Actor::User).is_err());
        assert!(fs.read_text(".env", Actor::Agent).is_err());
        assert!(fs.read_text(".env", Actor::User).is_ok());

        let (_, new_sha) = fs
            .write_text(
                "src/lib.rs",
                "pub fn add() -> u8 { 1 }\n",
                Some(Some(&sha)),
                Actor::Agent,
            )
            .unwrap();
        assert_ne!(new_sha, sha);
        let stale = fs.write_text("src/lib.rs", "x", Some(Some(&sha)), Actor::Agent);
        assert_eq!(stale.unwrap_err().error_code, "file.changed");
        fs.write_text("docs/new/guide.md", "# Guide\n", Some(None), Actor::Agent)
            .unwrap();
        assert!(
            fs.root()
                .join("docs")
                .join("new")
                .join("guide.md")
                .is_file()
        );
        assert!(
            fs.write_text("docs/new/guide.md", "again", Some(None), Actor::Agent)
                .is_err()
        );
        assert!(
            fs.write_text(".git/hooks/pre-commit", "x", None, Actor::Agent)
                .is_err()
        );

        let (_, entries, _) = fs.list("", 1, 100).unwrap();
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert!(names.contains(&"src") && names.contains(&"docs"));
        assert!(
            !names.contains(&"target"),
            "gitignored folders are hidden: {names:?}"
        );

        let (hits, _) = fs.search("ADD", "", 10, Actor::Agent).unwrap();
        assert_eq!(hits[0].path, "src/lib.rs");
        let (hits, _) = fs.search("nothing|fn a\\w+", "", 10, Actor::Agent).unwrap();
        assert_eq!(hits.len(), 1, "regular expressions work");
        let (hits, _) = fs.search("add(", "", 10, Actor::Agent).unwrap();
        assert_eq!(hits.len(), 1, "invalid expressions are searched literally");
        let (hits, _) = fs.search("TOKEN", "", 10, Actor::Agent).unwrap();
        assert!(hits.is_empty(), "secret files are not searched for agents");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn diffs_are_unified() {
        let diff = unified_diff("a.txt", "one\ntwo\n", "one\n2\n");
        assert!(diff.contains("--- a/a.txt") && diff.contains("+++ b/a.txt"));
        assert!(diff.contains("-two") && diff.contains("+2"));
    }
}
