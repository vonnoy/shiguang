//! 浏览者写接口限流：按 IP 的每分钟固定窗口计数（内存实现）。

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::AppError;

#[derive(Default)]
struct Window {
    start: Option<Instant>,
    count: u32,
}

/// 写接口限流器（隐藏 / 评论 / 回应 / 片单）。limit_per_min=0 表示不限。
pub struct WriteRateLimiter {
    limit_per_min: u32,
    windows: Mutex<HashMap<IpAddr, Window>>,
}

impl WriteRateLimiter {
    pub fn new(limit_per_min: u32) -> Self {
        Self {
            limit_per_min,
            windows: Mutex::new(HashMap::new()),
        }
    }

    /// 检查一次写请求；未拿到对端地址（如单元测试 oneshot）时跳过。
    pub fn check(&self, ip: Option<IpAddr>) -> Result<(), AppError> {
        let limit = self.limit_per_min;
        let Some(ip) = ip else { return Ok(()) };
        if limit == 0 {
            return Ok(());
        }
        let now = Instant::now();
        let mut map = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() > 10_000 && !map.contains_key(&ip) {
            map.retain(|_, w| {
                w.start
                    .is_some_and(|s| now.duration_since(s) < Duration::from_secs(60))
            });
            if map.len() > 10_000 {
                map.clear();
            }
        }
        let entry = map.entry(ip).or_default();
        let expired = entry
            .start
            .is_none_or(|s| now.duration_since(s) >= Duration::from_secs(60));
        if expired {
            entry.start = Some(now);
            entry.count = 0;
        }
        entry.count = entry.count.saturating_add(1);
        if entry.count > limit {
            return Err(AppError::TooManyRequests(
                "操作过于频繁，请稍后再试".to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_per_ip_and_skips_unknown() {
        let limiter = WriteRateLimiter::new(2);
        let ip1: IpAddr = "192.168.1.10".parse().unwrap();
        let ip2: IpAddr = "192.168.1.11".parse().unwrap();
        assert!(limiter.check(Some(ip1)).is_ok());
        assert!(limiter.check(Some(ip1)).is_ok());
        assert!(matches!(
            limiter.check(Some(ip1)),
            Err(AppError::TooManyRequests(_))
        ));
        assert!(limiter.check(Some(ip2)).is_ok());
        assert!(limiter.check(None).is_ok());
    }

    #[test]
    fn zero_means_unlimited() {
        let limiter = WriteRateLimiter::new(0);
        let ip: IpAddr = "192.168.1.10".parse().unwrap();
        for _ in 0..100 {
            assert!(limiter.check(Some(ip)).is_ok());
        }
    }
}
