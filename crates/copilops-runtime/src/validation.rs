//! Input validation for command payloads. The runtime is authoritative: every
//! value from the client is checked here before it reaches persistence.

use crate::error::{AppError, AppResult};
use std::path::Path;

pub const MAX_NAME_CHARS: usize = 120;
pub const MAX_DESCRIPTION_CHARS: usize = 2000;
pub const MAX_SETTING_KEY_BYTES: usize = 128;
pub const MAX_SETTING_VALUE_BYTES: usize = 64 * 1024;
pub const GLOBAL_SCOPE: &str = "global";

pub fn project_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err(AppError::validation("name", "must not be empty"));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(AppError::validation(
            "name",
            format!("must be at most {MAX_NAME_CHARS} characters"),
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(AppError::validation(
            "name",
            "must not contain control characters",
        ));
    }
    Ok(name.to_string())
}

pub fn description(raw: Option<&str>) -> AppResult<Option<String>> {
    match raw.map(str::trim) {
        None | Some("") => Ok(None),
        Some(d) if d.chars().count() > MAX_DESCRIPTION_CHARS => Err(AppError::validation(
            "description",
            format!("must be at most {MAX_DESCRIPTION_CHARS} characters"),
        )),
        Some(d) => Ok(Some(d.to_string())),
    }
}

/// Checks that the path is an absolute, existing directory and returns its
/// canonical form (without the `\\?\` prefix `canonicalize` adds on Windows).
pub fn repository_path(raw: &str) -> AppResult<String> {
    const FIELD: &str = "repository_path";
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation(FIELD, "must not be empty"));
    }
    let path = Path::new(trimmed);
    if !path.is_absolute() {
        return Err(AppError::validation(FIELD, "must be an absolute path"));
    }
    let canonical = std::fs::canonicalize(path).map_err(|_| {
        AppError::validation(FIELD, "directory does not exist or is not accessible")
    })?;
    if !canonical.is_dir() {
        return Err(AppError::validation(FIELD, "must be a directory"));
    }
    let text = canonical
        .to_str()
        .ok_or_else(|| AppError::validation(FIELD, "must be valid Unicode"))?;
    Ok(strip_verbatim_prefix(text))
}

fn strip_verbatim_prefix(path: &str) -> String {
    match path.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(unc) => format!(r"\\{unc}"),
            None => rest.to_string(),
        },
        None => path.to_string(),
    }
}

/// Identifiers are UUIDs.
pub fn uuid(field: &str, raw: &str) -> AppResult<()> {
    uuid::Uuid::parse_str(raw)
        .map(|_| ())
        .map_err(|_| AppError::validation(field, "must be a UUID"))
}

pub fn setting_key(raw: &str) -> AppResult<()> {
    let ok = !raw.is_empty()
        && raw.len() <= MAX_SETTING_KEY_BYTES
        && raw.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        });
    if ok {
        Ok(())
    } else {
        Err(AppError::validation(
            "key",
            "must be 1-128 characters of a-z, 0-9, '.', '_' or '-'",
        ))
    }
}

pub fn setting_value(value: &serde_json::Value) -> AppResult<()> {
    let size = serde_json::to_vec(value)
        .map(|b| b.len())
        .unwrap_or(usize::MAX);
    if size > MAX_SETTING_VALUE_BYTES {
        return Err(AppError::validation(
            "value",
            format!("must serialize to at most {MAX_SETTING_VALUE_BYTES} bytes"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_names() {
        assert_eq!(project_name("  Demo  ").unwrap(), "Demo");
        assert!(project_name("   ").is_err());
        assert!(project_name("a\u{0007}b").is_err());
        assert!(project_name(&"x".repeat(MAX_NAME_CHARS + 1)).is_err());
    }

    #[test]
    fn repository_paths() {
        assert!(repository_path("relative\\dir").is_err());
        assert!(repository_path("").is_err());
        let missing =
            std::env::temp_dir().join(format!("copilops-missing-{}", crate::time::new_id()));
        assert!(repository_path(missing.to_str().unwrap()).is_err());
        let ok = repository_path(std::env::temp_dir().to_str().unwrap()).unwrap();
        assert!(
            !ok.starts_with(r"\\?\"),
            "verbatim prefix must be stripped: {ok}"
        );
    }

    #[test]
    fn verbatim_prefixes() {
        assert_eq!(strip_verbatim_prefix(r"\\?\C:\src\demo"), r"C:\src\demo");
        assert_eq!(
            strip_verbatim_prefix(r"\\?\UNC\server\share"),
            r"\\server\share"
        );
        assert_eq!(strip_verbatim_prefix(r"C:\plain"), r"C:\plain");
    }

    #[test]
    fn setting_keys_and_values() {
        assert!(setting_key("ui.sidebar_width").is_ok());
        assert!(setting_key("UI.Width").is_err());
        assert!(setting_key("").is_err());
        assert!(setting_value(&serde_json::json!({"w": 280})).is_ok());
        let big = serde_json::Value::String("x".repeat(MAX_SETTING_VALUE_BYTES + 1));
        assert!(setting_value(&big).is_err());
    }
}
