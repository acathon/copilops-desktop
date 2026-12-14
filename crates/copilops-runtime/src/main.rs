//! `copilops-runtime` executable. Logs go to stderr; stdout carries only protocol messages.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "Usage: copilops-runtime [--data-dir <path>] [--version]

Serves the CopilOps protocol (JSON-RPC 2.0, NDJSON) on stdin/stdout.
  --data-dir <path>  Directory for the database (default: %APPDATA%\\CopilOps Desktop)
  --version          Print the version and exit
Logging: set COPILOPS_LOG (e.g. info, debug); logs are written to stderr.";

struct Args {
    data_dir: Option<PathBuf>,
    version: bool,
}

fn parse_args(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut args = Args {
        data_dir: None,
        version: false,
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--data-dir" => {
                let value = it.next().ok_or("--data-dir needs a value")?;
                args.data_dir = Some(PathBuf::from(value));
            }
            "--version" | "-V" => args.version = true,
            "--help" | "-h" => return Err(USAGE.to_string()),
            other => return Err(format!("Unknown argument '{other}'\n\n{USAGE}")),
        }
    }
    Ok(args)
}

fn default_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join("CopilOps Desktop"))
}

fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_env("COPILOPS_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_target(false)
        .init();
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    if args.version {
        println!("copilops-runtime {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    init_logging();
    let Some(data_dir) = args.data_dir.or_else(default_data_dir) else {
        eprintln!("No --data-dir given and %APPDATA% is not set");
        return ExitCode::from(2);
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("Failed to start async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = runtime.block_on(copilops_runtime::run_stdio(&data_dir));
    // The stdin reader may be parked in a blocking read; do not wait on it forever.
    runtime.shutdown_timeout(Duration::from_millis(500));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, error_code = %e.error_code, "runtime stopped with an error");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(v: &[&str]) -> Result<Args, String> {
        parse_args(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_arguments() {
        let a = parse(&["--data-dir", "C:\\data"]).unwrap();
        assert_eq!(a.data_dir, Some(PathBuf::from("C:\\data")));
        assert!(parse(&["--version"]).unwrap().version);
        assert!(parse(&["--data-dir"]).is_err());
        assert!(parse(&["--bogus"]).is_err());
    }
}
