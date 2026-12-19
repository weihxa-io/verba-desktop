use serde::Serialize;

/// 内部错误类型：贯穿各领域模块，统一在命令边界转为 `CmdError`。
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Message(String),
    #[error("IO 错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("数据库错误：{0}")]
    Db(#[from] rusqlite::Error),
    #[error("网络错误：{0}")]
    Http(#[from] reqwest::Error),
    #[error("凭据存储错误：{0}")]
    Keyring(#[from] keyring::Error),
    #[error("JSON 错误：{0}")]
    Json(#[from] serde_json::Error),
}

impl AppError {
    pub fn msg(s: impl Into<String>) -> Self {
        AppError::Message(s.into())
    }
}

/// 面向 IPC 的错误：序列化为 `{ message }`，前端可直接展示。
#[derive(Debug, Clone, Serialize, specta::Type)]
pub struct CmdError {
    pub message: String,
}

impl CmdError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for CmdError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CmdError {}

impl From<AppError> for CmdError {
    fn from(value: AppError) -> Self {
        CmdError::new(value.to_string())
    }
}

impl From<String> for CmdError {
    fn from(value: String) -> Self {
        CmdError::new(value)
    }
}

impl From<&str> for CmdError {
    fn from(value: &str) -> Self {
        CmdError::new(value)
    }
}

pub type AppResult<T> = Result<T, AppError>;
pub type CmdResult<T> = Result<T, CmdError>;
