pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid {what} length: expected {expected} bytes, got {actual}")]
    InvalidLength {
        what: &'static str,
        expected: usize,
        actual: usize,
    },
    #[error("truncated {what}: needed {needed} bytes, have {available}")]
    Truncated {
        what: &'static str,
        needed: usize,
        available: usize,
    },
    #[error("invalid {field}: {detail}")]
    InvalidValue { field: &'static str, detail: String },
    #[error("unsupported KMS protocol version {0}")]
    UnsupportedVersion(u16),
    #[error("invalid encryption padding")]
    InvalidPadding,
    #[error("message failed authentication")]
    Authentication,
    #[error("product database: {0}")]
    ProductDatabase(String),
    #[error("invalid time: {0}")]
    Time(String),
}
