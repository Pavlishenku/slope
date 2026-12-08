use crate::results::Diagnostic;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid model: {}", .0.iter().map(|d| d.message.as_str()).collect::<Vec<_>>().join("; "))]
    Invalid(Vec<Diagnostic>),

    #[error("invalid request: {0}")]
    Request(String),

    #[error("cancelled")]
    Cancelled,
}
