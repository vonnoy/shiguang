//! 请求链路耗时追踪（结构化日志，统一 target = `shiguang::timing`）。
//!
//! - `router::request_context` 用 [`scope_request`] 把 `request_id` 与慢步骤阈值放进任务局部上下文；
//! - api handler / service / repository 的 async 函数入口放一个 [`Step`] 守卫，Drop 时输出
//!   `step` / `duration_ms` / `duration_us` / `request_id`；
//! - 非请求上下文（后台任务、测试）自动退化为 `request_id = "-"` 与默认阈值；
//! - 默认日志级别下步骤记 debug（`RUST_LOG=shiguang::timing=debug` 可看完整链路），
//!   超过 `SHIGUANG_SLOW_STEP_MS` 的步骤以 warn 输出 `event = "step.slow"`；
//! - 请求级日志由 `router::request_context` 输出 `event = "http.request.completed"` /
//!   `"http.request.slow"`，与步骤日志共享同一个 `request_id` 便于串起整条链路。
//!
//! 字段约定（便于 JSON 日志（`SHIGUANG_LOG_FORMAT=json`）检索与聚合）：
//! `event`、`request_id`、`step`、`duration_ms`（浮点，精确到微秒）、`duration_us`、
//! `threshold_ms`、`http_method`、`http_route`、`http_target`、`http_status`、`scheme`、`client_ip`。

use std::future::Future;
use std::time::{Duration, Instant};

tokio::task_local! {
    static TIMING_CTX: TimingCtx;
}

#[derive(Clone)]
struct TimingCtx {
    request_id: String,
    slow_step_ms: u64,
}

/// 没有请求上下文时的默认慢步骤阈值（毫秒），与 `SHIGUANG_SLOW_STEP_MS` 默认值一致。
const DEFAULT_SLOW_STEP_MS: u64 = 100;

/// 请求开始处理的时间点：由 `request_context` 中间件写入请求扩展，
/// handler 可据此把「接收请求体（网络传输）」与「业务处理」的耗时拆开统计。
#[derive(Clone, Copy, Debug)]
pub struct RequestStarted(pub Instant);

impl RequestStarted {
    #[inline]
    pub fn now() -> Self {
        Self(Instant::now())
    }

    #[inline]
    pub fn elapsed(&self) -> Duration {
        self.0.elapsed()
    }

    /// 自请求开始以来的毫秒数（浮点，精确到微秒）。
    #[inline]
    pub fn elapsed_ms(&self) -> f64 {
        to_millis(self.0.elapsed())
    }
}

/// 把时长换算为毫秒浮点值（微秒精度，JSON 日志中序列化为数字）。
#[inline]
pub fn to_millis(duration: Duration) -> f64 {
    duration.as_micros() as f64 / 1000.0
}

/// 当前请求的 `request_id`；不在请求上下文（后台任务、测试）时返回 `"-"`。
pub fn current_request_id() -> String {
    current_ctx().0
}

/// 在请求中间件里包住后续 handler / service / repository 调用，让 [`Step`] 能带上同一个 request_id。
pub async fn scope_request<F: Future>(request_id: String, slow_step_ms: u64, fut: F) -> F::Output {
    TIMING_CTX
        .scope(
            TimingCtx {
                request_id,
                slow_step_ms,
            },
            fut,
        )
        .await
}

fn current_ctx() -> (String, u64) {
    TIMING_CTX
        .try_with(|ctx| (ctx.request_id.clone(), ctx.slow_step_ms))
        .unwrap_or_else(|_| ("-".to_string(), DEFAULT_SLOW_STEP_MS))
}

/// 步骤计时守卫：作用域结束时记录步骤耗时。
/// 放在 async 函数入口即可自动覆盖整个函数（含其中的 await）。
pub struct Step {
    name: &'static str,
    start: Instant,
}

impl Step {
    #[inline]
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            start: Instant::now(),
        }
    }
}

impl Drop for Step {
    fn drop(&mut self) {
        let duration = self.start.elapsed();
        let duration_ms = to_millis(duration);
        let duration_us = duration.as_micros() as u64;
        let (request_id, slow_ms) = current_ctx();
        let is_slow = slow_ms > 0 && duration >= Duration::from_millis(slow_ms);
        if is_slow {
            tracing::warn!(
                target: "shiguang::timing",
                event = "step.slow",
                step = self.name,
                duration_ms,
                duration_us,
                threshold_ms = slow_ms,
                request_id = %request_id,
                "step exceeded slow threshold"
            );
        } else {
            tracing::debug!(
                target: "shiguang::timing",
                event = "step.completed",
                step = self.name,
                duration_ms,
                duration_us,
                request_id = %request_id,
                "step completed"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn scope_request_sets_request_id_for_nested_steps() {
        let inside = scope_request("req-test".to_string(), 5, async {
            let _step = Step::new("test::step");
            current_ctx().0
        })
        .await;
        assert_eq!(inside, "req-test");
        // 离开作用域后退回默认上下文
        assert_eq!(current_ctx().0, "-");
        assert_eq!(current_request_id(), "-");
    }

    #[test]
    fn request_started_reports_non_negative_millis() {
        let started = RequestStarted::now();
        assert!(started.elapsed_ms() >= 0.0);
        assert_eq!(to_millis(Duration::from_micros(12_500)), 12.5);
    }
}
