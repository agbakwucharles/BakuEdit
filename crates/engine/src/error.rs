use serde::{Serialize, Serializer, ser::SerializeStruct};

/// Everything that can go wrong, in words a user can act on.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{0} was not found")]
    NotFound(String),
    #[error("Cancelled")]
    Cancelled,
    #[error("FFmpeg: {0}")]
    Ffmpeg(String),
    #[error("Graphics: {0}")]
    Gpu(String),
    #[error("Audio: {0}")]
    Audio(String),
    #[error("Network: {0}")]
    Network(String),
    #[error("{0}")]
    Unavailable(String),
    #[error("File: {0}")]
    Io(#[from] std::io::Error),
    #[error("Data: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("Archive: {0}")]
    Zip(#[from] zip::result::ZipError),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn kind(&self) -> &'static str {
        match self {
            Error::Invalid(_) => "invalid",
            Error::NotFound(_) => "notFound",
            Error::Cancelled => "cancelled",
            Error::Ffmpeg(_) => "ffmpeg",
            Error::Gpu(_) => "gpu",
            Error::Audio(_) => "audio",
            Error::Network(_) => "network",
            Error::Unavailable(_) => "unavailable",
            Error::Io(_) => "io",
            Error::Json(_) => "json",
            Error::Db(_) => "db",
            Error::Zip(_) => "zip",
        }
    }
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut t = s.serialize_struct("Error", 2)?;
        t.serialize_field("kind", self.kind())?;
        t.serialize_field("message", &self.to_string())?;
        t.end()
    }
}

pub fn invalid<T>(m: impl Into<String>) -> Result<T> {
    Err(Error::Invalid(m.into()))
}
