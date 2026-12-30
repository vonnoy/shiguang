//! 按 key 的异步互斥锁与单飞（singleflight）工具。
//!
//! 两者都解决「同一个 key 的并发请求只应该做一次重活」这类问题：
//!
//! - [`KeyedLock`]：按 key 获取异步互斥锁。同一个 key 串行，不同 key 并行；
//!   guard drop 时自动清理空条目，调用方不需要手写「引用计数 == 1 就删 map」。
//!   典型场景：同一媒体的缩略图生成（等待期间复用先到者的结果）、同一上传会话的分片追加。
//! - [`SingleFlight`]：同一 key 的并发调用真正只执行一次 Future，所有调用方共享结果
//!   （成功得到 `Arc<V>`，失败得到 `Arc<E>`）。执行放在独立 tokio 任务里，
//!   调用方 Future 被取消（例如 HTTP 超时）也不会中断正在进行的工作。
//!
//! 设计约定：
//! - key 需要 `Eq + Hash + Clone`（表内保存一份 key，guard 也保存一份用于清理）；
//! - 锁表内部统一 `unwrap_or_else(|e| e.into_inner())`，锁中毒不影响服务可用性；
//! - 长时间运行的服务里 key 可能无限增长：内部在表过大时顺手清理空闲条目，
//!   单次获取锁的路径仍是 O(1)。

use std::collections::HashMap;
use std::future::Future;
use std::hash::Hash;
use std::sync::{Arc, Mutex};

use tokio::sync::{Mutex as AsyncMutex, Notify, OwnedMutexGuard};

/// 锁表条目数超过该阈值时，顺手清理一次空闲条目（只有 map 持有 Arc 的条目）。
/// 活跃条目（有人在等或持有）不受影响。
const PRUNE_THRESHOLD: usize = 4096;

struct KeyedLockInner<K> {
    map: Mutex<HashMap<K, Arc<AsyncMutex<()>>>>,
}

/// 按 key 的异步互斥锁。
///
/// `KeyedLock` 克隆开销很小（内部共享同一张锁表），可以在多个服务 / 任务间共享。
pub struct KeyedLock<K> {
    inner: Arc<KeyedLockInner<K>>,
}

impl<K> Clone for KeyedLock<K> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<K> Default for KeyedLock<K> {
    fn default() -> Self {
        Self::new()
    }
}

/// 持有某个 key 的锁；drop 时释放锁并在无人等待时清理锁表条目。
pub struct KeyedLockGuard<K: Eq + Hash + Clone> {
    inner: Arc<KeyedLockInner<K>>,
    key: K,
    guard: Option<OwnedMutexGuard<()>>,
}

impl<K> KeyedLock<K> {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(KeyedLockInner {
                map: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// 当前锁表里的条目数（含正在使用与空闲未及清理的条目；主要用于测试与诊断）。
    pub fn len(&self) -> usize {
        self.inner
            .map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<K: Eq + Hash + Clone> KeyedLock<K> {
    /// 获取 `key` 对应的异步互斥锁；同一个 key 的调用会按到达顺序排队。
    ///
    /// 取消安全：等待过程中 Future 被 drop 时不会留下被持有的锁；
    /// 若此时条目无人引用，它会在下一次获取锁触发清理时被回收（或在本条目再次被获取 / 释放时回收）。
    pub async fn lock(&self, key: K) -> KeyedLockGuard<K> {
        let mutex = {
            let mut map = self.inner.map.lock().unwrap_or_else(|e| e.into_inner());
            if map.len() >= PRUNE_THRESHOLD {
                // 只有 map 自己持有的条目 = 没有人在等 / 持有（map 锁内检查，不存在竞态）
                map.retain(|_, m| Arc::strong_count(m) > 1);
            }
            map.entry(key.clone())
                .or_insert_with(|| Arc::new(AsyncMutex::new(())))
                .clone()
        };
        let guard = mutex.lock_owned().await;
        KeyedLockGuard {
            inner: Arc::clone(&self.inner),
            key,
            guard: Some(guard),
        }
    }
}

impl<K: Eq + Hash + Clone> Drop for KeyedLockGuard<K> {
    fn drop(&mut self) {
        // 先释放互斥锁，让等待者能继续；再在锁表锁内检查是否已无人引用
        drop(self.guard.take());
        let mut map = self.inner.map.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = map.get(&self.key)
            && Arc::strong_count(existing) == 1
        {
            map.remove(&self.key);
        }
    }
}

impl<K: Eq + Hash + Clone> std::fmt::Debug for KeyedLockGuard<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyedLockGuard").finish_non_exhaustive()
    }
}

struct Flight<V, E> {
    notify: Notify,
    state: Mutex<Option<Result<Arc<V>, Arc<E>>>>,
}

impl<V, E> Flight<V, E> {
    fn new() -> Self {
        Self {
            notify: Notify::new(),
            state: Mutex::new(None),
        }
    }

    fn finish(&self, result: Result<Arc<V>, Arc<E>>) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
        self.notify.notify_waiters();
    }

    async fn wait(&self) -> Result<Arc<V>, Arc<E>> {
        loop {
            // 先注册等待者，再检查结果：避免「检查完结果、还没 await 时结果写入并通知」丢唤醒
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(result) = state.as_ref() {
                    return result.clone();
                }
            }
            notified.await;
        }
    }
}

struct SingleFlightInner<K, V, E> {
    flights: Mutex<HashMap<K, Arc<Flight<V, E>>>>,
}

/// 单飞：同一个 key 的并发调用只执行一次 Future，其余调用方等待并共享结果。
///
/// 执行被放到独立 tokio 任务里，因此即使发起者 Future 被取消，任务也会继续完成并唤醒其他等待者。
/// 需要 `V` / `E` 可 `Send + Sync + 'static`（结果以 `Arc` 共享，不要求 `Clone`）。
pub struct SingleFlight<K, V, E> {
    inner: Arc<SingleFlightInner<K, V, E>>,
}

impl<K, V, E> Clone for SingleFlight<K, V, E> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<K, V, E> Default for SingleFlight<K, V, E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V, E> SingleFlight<K, V, E> {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(SingleFlightInner {
                flights: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// 当前进行中的 flight 数量（主要用于测试与诊断）。
    pub fn in_flight(&self) -> usize {
        self.inner
            .flights
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }
}

impl<K, V, E> SingleFlight<K, V, E>
where
    K: Eq + Hash + Clone + Send + 'static,
    V: Send + Sync + 'static,
    E: Send + Sync + 'static,
{
    /// 执行或加入一个以 `key` 标识的 flight。
    ///
    /// - 没有进行中的同 key flight：把 `f()` 派发到独立任务执行，自己是执行者；
    /// - 已有进行中的 flight：不调用 `f`，等待并共享同一个结果。
    ///
    /// 注意：`f` 只在成为执行者时调用；其余调用方的 `f` 会被直接丢弃。
    pub async fn run<F, Fut>(&self, key: K, f: F) -> Result<Arc<V>, Arc<E>>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Result<V, E>> + Send + 'static,
    {
        let (flight, is_leader) = {
            let mut map = self.inner.flights.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = map.get(&key) {
                (Arc::clone(existing), false)
            } else {
                let flight = Arc::new(Flight::new());
                map.insert(key.clone(), Arc::clone(&flight));
                (flight, true)
            }
        };

        if is_leader {
            let inner = Arc::clone(&self.inner);
            let flight_for_task = Arc::clone(&flight);
            let key_for_task = key;
            tokio::spawn(async move {
                let result = match f().await {
                    Ok(value) => Ok(Arc::new(value)),
                    Err(err) => Err(Arc::new(err)),
                };
                // 先移除表项再唤醒等待者：新来的调用者会开启下一轮 flight，
                // 已经拿到 Arc<Flight> 的等待者仍能从 state 读到结果。
                {
                    let mut map = inner.flights.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(existing) = map.get(&key_for_task)
                        && Arc::ptr_eq(existing, &flight_for_task)
                    {
                        map.remove(&key_for_task);
                    }
                }
                flight_for_task.finish(result);
            });
        }

        flight.wait().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[tokio::test]
    async fn keyed_lock_serializes_same_key_and_allows_distinct_keys() {
        let locks = KeyedLock::new();
        let counter = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));

        // 同一个 key：两个任务串行执行，重叠度最多为 1
        let mut handles = Vec::new();
        for _ in 0..2 {
            let locks = locks.clone();
            let counter = Arc::clone(&counter);
            let max_seen = Arc::clone(&max_seen);
            handles.push(tokio::spawn(async move {
                let _guard = locks.lock("same").await;
                let current = counter.fetch_add(1, Ordering::SeqCst) + 1;
                max_seen.fetch_max(current, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(30)).await;
                counter.fetch_sub(1, Ordering::SeqCst);
            }));
        }
        for h in handles {
            h.await.unwrap();
        }
        assert_eq!(max_seen.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn keyed_lock_distinct_keys_run_concurrently() {
        let locks = KeyedLock::new();
        let started = Arc::new(Notify::new());
        let mut handles = Vec::new();
        for key in ["a", "b"] {
            let locks = locks.clone();
            let started = Arc::clone(&started);
            handles.push(tokio::spawn(async move {
                let _guard = locks.lock(key).await;
                started.notify_one();
                // 两个 key 若并行，第二个任务也能在超时前拿到锁并 notify
                tokio::time::sleep(Duration::from_millis(80)).await;
            }));
        }
        tokio::time::timeout(Duration::from_secs(1), async {
            started.notified().await;
            started.notified().await;
        })
        .await
        .expect("不同 key 应当并行获取锁");
        for h in handles {
            h.await.unwrap();
        }
    }

    #[tokio::test]
    async fn keyed_lock_cleans_up_entries_after_guards_drop() {
        let locks = KeyedLock::new();
        assert!(locks.is_empty());
        {
            let _g1 = locks.lock(1u32).await;
            let _g2 = locks.lock(2u32).await;
            assert_eq!(locks.len(), 2);
        }
        assert!(locks.is_empty(), "所有 guard 释放后锁表应清空");
    }

    #[tokio::test]
    async fn keyed_lock_keeps_entry_while_waiter_waits() {
        let locks = KeyedLock::new();
        let g1 = locks.lock("k").await;
        let locks2 = locks.clone();
        let waiter = tokio::spawn(async move {
            let _g = locks2.lock("k").await;
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        // 先放锁：等待者持有 Arc，条目不能被清理
        drop(g1);
        assert_eq!(locks.len(), 1);
        waiter.await.unwrap();
        assert!(locks.is_empty());
    }

    #[tokio::test]
    async fn singleflight_runs_once_for_concurrent_same_key() {
        let sf: SingleFlight<&'static str, usize, String> = SingleFlight::new();
        let calls = Arc::new(AtomicUsize::new(0));

        let mut handles = Vec::new();
        for _ in 0..10 {
            let sf = sf.clone();
            let calls = Arc::clone(&calls);
            handles.push(tokio::spawn(async move {
                sf.run("k", move || {
                    let calls = Arc::clone(&calls);
                    async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(40)).await;
                        Ok::<usize, String>(42)
                    }
                })
                .await
            }));
        }
        for h in handles {
            let value = h.await.unwrap().unwrap();
            assert_eq!(*value, 42);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(sf.in_flight(), 0);
    }

    #[tokio::test]
    async fn singleflight_shares_errors_and_allows_next_flight() {
        let sf: SingleFlight<u32, u32, &'static str> = SingleFlight::new();
        let err = sf
            .run(1, || async { Err::<u32, &'static str>("boom") })
            .await
            .unwrap_err();
        assert_eq!(*err, "boom");
        assert_eq!(sf.in_flight(), 0);

        let ok = sf
            .run(1, || async { Ok::<u32, &'static str>(7) })
            .await
            .unwrap();
        assert_eq!(*ok, 7);
    }

    #[tokio::test]
    async fn singleflight_distinct_keys_run_separately() {
        let sf: SingleFlight<u32, u32, ()> = SingleFlight::new();
        let (a, b) = tokio::join!(
            sf.run(1, || async {
                tokio::time::sleep(Duration::from_millis(30)).await;
                Ok::<u32, ()>(10)
            }),
            sf.run(2, || async { Ok::<u32, ()>(20) }),
        );
        assert_eq!(*a.unwrap(), 10);
        assert_eq!(*b.unwrap(), 20);
    }
}
