//! CopilOps Desktop runtime: the authority for orchestration, policy, execution
//! and persistence. It speaks the protocol in `copilops-protocol` over stdio and
//! does not depend on Electron.

pub mod api;
pub mod error;
pub mod persistence;
pub mod time;
pub mod validation;

use error::{AppError, AppResult};
use persistence::Database;
use std::path::Path;

/// Database file name inside the data directory.
pub const DATABASE_FILE: &str = "copilops.db";

/// Opens (and migrates) the database in `data_dir`, then serves the protocol on
/// stdin/stdout until the client disconnects or requests shutdown.
pub async fn run_stdio(data_dir: &Path) -> AppResult<()> {
    std::fs::create_dir_all(data_dir)
        .map_err(|e| AppError::internal("create data directory", e))?;
    let db = Database::open(&data_dir.join(DATABASE_FILE))?;
    tracing::info!(data_dir = %data_dir.display(), "runtime ready");
    let stdin = tokio::io::BufReader::new(tokio::io::stdin());
    api::serve(db, stdin, tokio::io::stdout()).await
}
