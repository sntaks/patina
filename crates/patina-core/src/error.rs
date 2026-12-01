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
    #[error("unexpected response from TMDB: {0}")]
    Upstream(String),
    #[error("storage error: {0}")]
    Storage(String),
    #[error("keyring is locked")]
    KeyringLocked,
}

impl AppError {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            AppError::Network(_) => "network",
            AppError::Tmdb { .. } => "tmdb",
            AppError::NoToken => "no_token",
            AppError::InvalidRequest(_) => "invalid_request",
            AppError::Upstream(_) => "upstream",
            AppError::Storage(_) => "storage",
            AppError::KeyringLocked => "keyring_locked",
        }
    }
}

impl serde::Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("AppError", 2)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}
