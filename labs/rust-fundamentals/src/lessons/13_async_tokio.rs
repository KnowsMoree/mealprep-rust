//! Async and Tokio: tasks are cooperatively scheduled, so sleeps overlap.
//! Service counterpart: `GenerationCoordinator::bounded_map` in the mealprep service.

use std::time::{Duration, Instant};

pub async fn run() -> Duration {
    let start = Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..8 {
        set.spawn(async {
            tokio::time::sleep(Duration::from_millis(20)).await;
        });
    }
    while set.join_next().await.is_some() {}
    start.elapsed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sleeps_overlap_instead_of_running_one_by_one() {
        let elapsed = run().await;
        // Eight sequential 20ms sleeps would take >= 160ms.
        assert!(
            elapsed < Duration::from_millis(100),
            "expected concurrent sleeps, took {elapsed:?}"
        );
    }
}
