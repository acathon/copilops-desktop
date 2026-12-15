//! Windows system programs, started by absolute path (never looked up in `PATH`,
//! where another program could take their name).

use std::path::PathBuf;
use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn system32(relative: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join(relative)
}

/// A hidden-window command for an absolute program path.
pub fn hidden(program: PathBuf) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// Windows PowerShell 5.1. `PSModulePath` is dropped because a value inherited
/// from PowerShell 7 makes the built-in modules fail to load.
pub fn powershell() -> Command {
    let mut command = hidden(system32("WindowsPowerShell\\v1.0\\powershell.exe"));
    command.env_remove("PSModulePath");
    command
}

pub fn taskkill() -> Command {
    hidden(system32("taskkill.exe"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn powershell_loads_its_security_module_despite_an_inherited_module_path() {
        let output = powershell()
            .env("PSModulePath", "C:\\does-not-exist")
            .env_remove("PSModulePath")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "(Get-AuthenticodeSignature -LiteralPath \"$env:SystemRoot\\System32\\notepad.exe\").Status",
            ])
            .output()
            .await
            .expect("Windows PowerShell starts");
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "Valid");
    }
}
