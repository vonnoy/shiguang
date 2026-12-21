//! 统一错误 `AppError`：映射为 HTTP 状态码 + 五位业务码 + `{ code, message, data: null }`。

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use thiserror::Error;

use crate::api::response::ApiResponse;

pub const CODE_BAD_REQUEST: i32 = 40001;
pub const CODE_UNAUTHORIZED: i32 = 40101;
pub const CODE_FORBIDDEN: i32 = 40301;
pub const CODE_NOT_FOUND: i32 = 40401;
pub const CODE_CONFLICT: i32 = 40901;
pub const CODE_RANGE_NOT_SATISFIABLE: i32 = 41601;
pub const CODE_TOO_MANY_REQUESTS: i32 = 42901;
pub const CODE_UNPROCESSABLE: i32 = 42201;
pub const CODE_INSUFFICIENT_STORAGE: i32 = 50701;
pub const CODE_INTERNAL: i32 = 50000;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("资源不存在")]
    NotFound,
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    Forbidden(String),
    /// 状态冲突（例如分片偏移已前进）：客户端重新初始化对齐续传即可恢复
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    TooManyRequests(String),
    /// 请求本身合法但无法处理（例如显示代理生成失败且在冷却期）
    #[error("{0}")]
    Unprocessable(String),
    #[error("{0}")]
    InsufficientStorage(String),
    /// 携带文件总长度，用于返回 `Content-Range: bytes */<len>`
    #[error("range not satisfiable")]
    RangeNotSatisfiable(u64),
    #[error("服务器内部错误")]
    Internal(#[from] anyhow::Error),
}

impl AppError {
    pub fn status(&self) -> StatusCode {
        match self {
            AppError::NotFound => StatusCode::NOT_FOUND,
            AppError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AppError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            AppError::Forbidden(_) => StatusCode::FORBIDDEN,
            AppError::Conflict(_) => StatusCode::CONFLICT,
            AppError::TooManyRequests(_) => StatusCode::TOO_MANY_REQUESTS,
            AppError::Unprocessable(_) => StatusCode::UNPROCESSABLE_ENTITY,
            AppError::InsufficientStorage(_) => StatusCode::INSUFFICIENT_STORAGE,
            AppError::RangeNotSatisfiable(_) => StatusCode::RANGE_NOT_SATISFIABLE,
            AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn code(&self) -> i32 {
        match self {
            AppError::NotFound => CODE_NOT_FOUND,
            AppError::BadRequest(_) => CODE_BAD_REQUEST,
            AppError::Unauthorized(_) => CODE_UNAUTHORIZED,
            AppError::Forbidden(_) => CODE_FORBIDDEN,
            AppError::Conflict(_) => CODE_CONFLICT,
            AppError::TooManyRequests(_) => CODE_TOO_MANY_REQUESTS,
            AppError::Unprocessable(_) => CODE_UNPROCESSABLE,
            AppError::InsufficientStorage(_) => CODE_INSUFFICIENT_STORAGE,
            AppError::RangeNotSatisfiable(_) => CODE_RANGE_NOT_SATISFIABLE,
            AppError::Internal(_) => CODE_INTERNAL,
        }
    }

    /// 对外展示的错误信息（内部错误不暴露细节）
    pub fn message(&self) -> String {
        self.to_string()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        AppError::Internal(err.into())
    }
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        AppError::Internal(err.into())
    }
}

impl From<axum::http::Error> for AppError {
    fn from(err: axum::http::Error) -> Self {
        AppError::Internal(err.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let AppError::Internal(err) = &self {
            // 内部错误只写日志，不把细节暴露给前端
            tracing::error!("internal error: {err:#}");
        }
        let status = self.status();
        let code = self.code();
        let message = self.message();
        let range_len = match self {
            AppError::RangeNotSatisfiable(len) => Some(len),
            _ => None,
        };
        let mut resp = ApiResponse::error(status, code, message).into_response();
        if let Some(len) = range_len
            && let Ok(value) = header::HeaderValue::from_str(&format!("bytes */{len}"))
        {
            resp.headers_mut().insert(header::CONTENT_RANGE, value);
        }
        resp
    }
}
