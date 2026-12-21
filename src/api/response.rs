//! 统一响应结构：所有返回 JSON 的接口都使用 `{ code, message, data }`。
//!
//! - 成功：`code = 0`，`message = "ok"`，`data` 为业务数据（无返回值时为 `null`）
//! - 失败：HTTP 状态码保留（400 / 401 / 404 / 416 / 500 等），
//!   `code` 为 5 位业务码（前 3 位与 HTTP 状态码一致，见 `AppError`），`data = null`
//! - 二进制流接口（thumb / file / view / live）与前端静态资源不走这里，直接返回字节

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use crate::error::AppError;

/// 成功业务码
pub const CODE_OK: i32 = 0;

#[derive(Debug, Serialize)]
pub struct ApiResponse<T> {
    pub code: i32,
    pub message: String,
    pub data: T,
    #[serde(skip)]
    status: StatusCode,
}

impl<T> ApiResponse<T> {
    /// 200 OK
    pub fn ok(data: T) -> Self {
        Self {
            code: CODE_OK,
            message: "ok".to_string(),
            data,
            status: StatusCode::OK,
        }
    }

    /// 201 Created
    pub fn created(data: T) -> Self {
        Self::with_status(StatusCode::CREATED, data)
    }

    /// 202 Accepted
    pub fn accepted(data: T) -> Self {
        Self::with_status(StatusCode::ACCEPTED, data)
    }

    /// 自定义成功状态码（仍属于成功响应，code = 0）
    pub fn with_status(status: StatusCode, data: T) -> Self {
        Self {
            status,
            ..Self::ok(data)
        }
    }
}

impl ApiResponse<()> {
    /// 失败响应（一般通过 `AppError` 构造，不直接在 handler 里调用）
    pub fn error(status: StatusCode, code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: (),
            status,
        }
    }
}

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        let status = self.status;
        (status, Json(self)).into_response()
    }
}

/// handler 的统一返回类型：`Ok(ApiResponse::ok(...))` 或 `Err(AppError)`
pub type ApiResult<T> = Result<ApiResponse<T>, AppError>;
