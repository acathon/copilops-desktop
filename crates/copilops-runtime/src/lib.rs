//! CopilOps Desktop runtime: the authority for orchestration, policy, execution
//! and persistence. It speaks the protocol in `copilops-protocol` over stdio and
//! does not depend on Electron.

pub mod api;
pub mod conversations;
pub mod error;
pub mod orchestrator;
pub mod persistence;
pub mod provider;
pub mod system;
pub mod terminal;
pub mod time;
pub mod tools;
pub mod validation;
pub mod workspace;

use error::{AppError, AppResult};
use persistence::Database;
use provider::ChatProvider;
use provider::copilot::{CopilotProvider, default_cli_path};
use provider::fake::FakeProvider;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Database file name inside the data directory.
pub const DATABASE_FILE: &str = "copilops.db";
/// Empty folder inside the data directory used as the working directory of Work
/// conversations (they have no project).
pub const WORK_DIRECTORY: &str = "work";

/// Opens (and migrates) the database in `data_dir`, then serves the protocol on
/// stdin/stdout until the client disconnects or requests shutdown.
pub async fn run_stdio(data_dir: &Path) -> AppResult<()> {
    std::fs::create_dir_all(data_dir)
        .map_err(|e| AppError::internal("create data directory", e))?;
    let db = Database::open(&data_dir.join(DATABASE_FILE))?;
    let provider = select_provider(data_dir);
    tracing::info!(data_dir = %data_dir.display(), provider = provider.name(), "runtime ready");
    let stdin = tokio::io::BufReader::new(tokio::io::stdin());
    let work_dir = data_dir.join(WORK_DIRECTORY);
    api::serve(db, provider, work_dir, stdin, tokio::io::stdout()).await
}

/// The real Copilot provider, or the deterministic fake when `COPILOPS_PROVIDER=fake`
/// (honoured in debug builds only, so a release build always talks to Copilot).
fn select_provider(data_dir: &Path) -> Arc<dyn ChatProvider> {
    if cfg!(debug_assertions) && std::env::var("COPILOPS_PROVIDER").as_deref() == Ok("fake") {
        return Arc::new(FakeProvider::new());
    }
    let cli = std::env::var_os("COPILOPS_COPILOT_CLI")
        .map(PathBuf::from)
        .or_else(default_cli_path);
    // Debug builds may share a signed-in CopilOps Copilot home with tests.
    let home = cfg!(debug_assertions)
        .then(|| std::env::var_os("COPILOPS_COPILOT_HOME").map(PathBuf::from))
        .flatten()
        .unwrap_or_else(|| data_dir.join("copilot-home"));
    Arc::new(CopilotProvider::new(cli, home))
}
