//! 请求链路耗时追踪。
//!
//! - `router::request_context` 中间件用 [`scope_request`] 把 `request_id` 和慢步骤阈值放进任务局部上下文；
//! - api handler / service / repository 的 async 函数入口放一个 [`Step`] 守卫，Drop 时记录
//!   `step / elapsed_ms / request_id`（target = `shiguang::timing`）；
//! - 非请求上下文（后台任务、测试）自动退化为 `request_id = "-"` 与默认阈值；
//! - 默认情况下步骤记 debug（`RUST_LOG=shiguang::timing=debug` 可看全部链路），
//!   超过 `SHIGUANG_SLOW_STEP_MS` 的步骤以 warn 记录「慢步骤」，默认 info 日志级别即可发现。

use std::future::Future;
use std::time::Instant;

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

/// 步骤计时守卫：作用域结束时记录 `step` 与 `elapsed_ms`。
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
        let elapsed_ms = self.start.elapsed().as_millis() as u64;
        let (request_id, slow_ms) = current_ctx();
        if slow_ms > 0 && elapsed_ms >= slow_ms {
            tracing::warn!(
                target: "shiguang::timing",
                step = self.name,
                elapsed_ms,
                request_id = %request_id,
                "慢步骤"
            );
        } else {
            tracing::debug!(
                target: "shiguang::timing",
                step = self.name,
                elapsed_ms,
                request_id = %request_id,
                "步骤耗时"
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
    }
}
