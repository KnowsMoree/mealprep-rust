//! Coalesces duplicate concurrent generation for one prep and bounds how many
//! scoring tasks run at once.

use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use tokio::sync::{Mutex, Semaphore, watch};
use tokio::task::JoinSet;
use uuid::Uuid;

/// Type-erased slot so one map serves every result type.
type Shared = Arc<dyn Any + Send + Sync>;

pub struct GenerationCoordinator {
    in_flight: Mutex<HashMap<Uuid, Shared>>,
    permits: Arc<Semaphore>,
}

impl GenerationCoordinator {
    pub fn new(max_concurrency: usize) -> Self {
        Self {
            in_flight: Mutex::new(HashMap::new()),
            permits: Arc::new(Semaphore::new(max_concurrency.max(1))),
        }
    }

    /// Run `f` once per `id`: concurrent callers wait for the first caller's
    /// result instead of running their own future.
    pub async fn run_once<F, T>(&self, id: Uuid, f: F) -> T
    where
        F: Future<Output = T> + Send,
        T: Clone + Send + Sync + 'static,
    {
        let (tx, rx) = watch::channel::<Option<Arc<T>>>(None);
        {
            let mut in_flight = self.in_flight.lock().await;
            if let Some(existing) = in_flight.get(&id)
                && let Some(mut waiter) = existing
                    .downcast_ref::<watch::Receiver<Option<Arc<T>>>>()
                    .cloned()
            {
                drop(in_flight);
                loop {
                    if let Some(value) = waiter.borrow().clone() {
                        return (*value).clone();
                    }
                    if waiter.changed().await.is_err() {
                        // The leader vanished without a result; take over.
                        let mut in_flight = self.in_flight.lock().await;
                        in_flight.insert(id, Arc::new(rx));
                        drop(in_flight);
                        let value = f.await;
                        let _ = tx.send(Some(Arc::new(value.clone())));
                        self.in_flight.lock().await.remove(&id);
                        return value;
                    }
                }
            }
            in_flight.insert(id, Arc::new(rx));
        }

        let value = f.await;
        let _ = tx.send(Some(Arc::new(value.clone())));
        self.in_flight.lock().await.remove(&id);
        value
    }

    /// Map `items` with at most `generation_max_concurrency` futures running at
    /// once. Results come back in completion order.
    pub async fn bounded_map<T, U, F, Fut>(&self, items: Vec<T>, f: F) -> Vec<U>
    where
        T: Send + 'static,
        U: Send + 'static,
        F: Fn(T) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = U> + Send,
    {
        let f = Arc::new(f);
        let mut set = JoinSet::new();
        for item in items {
            let permit = self
                .permits
                .clone()
                .acquire_owned()
                .await
                .expect("semaphore is never closed");
            let f = f.clone();
            set.spawn(async move {
                let _permit = permit;
                f(item).await
            });
        }
        let mut results = Vec::new();
        while let Some(result) = set.join_next().await {
            results.push(result.expect("scoring task panicked"));
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn coordinator_runs_future_once_for_same_id() {
        let coordinator = GenerationCoordinator::new(2);
        let counter = Arc::new(AtomicUsize::new(0));
        let id = Uuid::new_v4();

        let first = counter.clone();
        let f1 = async move {
            first.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(10)).await;
            42u32
        };
        let second = counter.clone();
        let f2 = async move {
            second.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(10)).await;
            42u32
        };

        let (a, b) = tokio::join!(coordinator.run_once(id, f1), coordinator.run_once(id, f2));
        assert_eq!(counter.load(Ordering::SeqCst), 1);
        assert_eq!((a, b), (42, 42));
    }

    #[tokio::test]
    async fn generation_respects_concurrency_limit() {
        let coordinator = GenerationCoordinator::new(2);
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));

        let results = coordinator
            .bounded_map((0..7).collect(), {
                let active = active.clone();
                let peak = peak.clone();
                move |i: usize| {
                    let active = active.clone();
                    let peak = peak.clone();
                    async move {
                        let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                        peak.fetch_max(now, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(10)).await;
                        active.fetch_sub(1, Ordering::SeqCst);
                        i
                    }
                }
            })
            .await;

        assert_eq!(results.len(), 7);
        assert!(peak.load(Ordering::SeqCst) <= 2);
    }
}
