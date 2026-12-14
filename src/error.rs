use thiserror::Error;

#[derive(Debug, Error)]
pub enum DocError {
  #[error(transparent)]
  Io(#[from] std::io::Error),
  #[error("{0}")]
  Message(String),
}

impl DocError {
  pub fn msg(s: impl Into<String>) -> Self {
    DocError::Message(s.into())
  }
}

pub type Result<T> = std::result::Result<T, DocError>;

impl From<md_curation::error::MdError> for DocError {
  fn from(e: md_curation::error::MdError) -> Self {
    DocError::Message(e.to_string())
  }
}

impl From<serde_json::Error> for DocError {
  fn from(e: serde_json::Error) -> Self {
    DocError::Message(e.to_string())
  }
}
