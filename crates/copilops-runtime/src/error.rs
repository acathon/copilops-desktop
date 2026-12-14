//! Runtime error type mapped onto the protocol's structured errors.

use copilops_protocol::{ErrorCode, ErrorData, FieldError, RpcError};

/// An error returned to the client as a structured JSON-RPC error.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct AppError {
    pub kind: ErrorCode,
    pub error_code: String,
    pub message: String,
    pub fields: Vec<FieldError>,
    pub diagnostic_ref: Option<String>,
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn new(kind: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            kind,
            error_code: kind.default_code().to_string(),
            message: message.into(),
            fields: Vec::new(),
            diagnostic_ref: None,
        }
    }

    /// Replaces the default dotted error code with a domain-specific one.
    pub fn with_code(mut self, code: &str) -> Self {
        self.error_code = code.to_string();
        self
    }

    pub fn with_field(mut self, field: &str, message: impl Into<String>) -> Self {
        self.fields.push(FieldError {
            field: field.to_string(),
            message: message.into(),
        });
        self
    }

    /// Payload validation failure for one field.
    pub fn validation(field: &str, message: impl Into<String>) -> Self {
        let message = message.into();
        Self::new(ErrorCode::Validation, format!("Invalid {field}: {message}"))
            .with_field(field, message)
    }

    pub fn not_found(code: &str, message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message).with_code(code)
    }

    pub fn conflict(code: &str, message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Conflict, message).with_code(code)
    }

    /// Internal failure: details go to the log only; the client receives an
    /// opaque diagnostic reference it can quote.
    pub fn internal(context: &str, err: impl std::fmt::Display) -> Self {
        let reference = format!("d-{}", uuid::Uuid::now_v7().simple());
        tracing::error!(diagnostic_ref = %reference, context, error = %err, "internal error");
        let mut e = Self::new(ErrorCode::Internal, "Internal runtime error");
        e.diagnostic_ref = Some(reference);
        e
    }

    pub fn to_rpc(&self) -> RpcError {
        RpcError {
            code: self.kind.rpc_code(),
            message: self.message.clone(),
            data: ErrorData {
                error_code: self.error_code.clone(),
                retryable: self.kind.retryable(),
                diagnostic_ref: self.diagnostic_ref.clone(),
                fields: self.fields.clone(),
            },
        }
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        Self::internal("sqlite", e)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        Self::internal("json", e)
    }
}
