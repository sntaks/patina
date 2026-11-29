#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("network error: {0}")]
    Network(String),
    #[error("TMDB returned status {status}")]
    Tmdb { status: u16 },
    #[error("no TMDB token configured")]
    NoToken,
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("storage error: {0}")]
    Storage(String),
}
