//! Threads: `std::thread` gives real parallelism; `join` collects the results.
//! Service counterpart: the lab's own `arc_mutex` lesson, and Tokio workers in the service.

pub fn run() -> Vec<usize> {
    let handles: Vec<_> = (0..4)
        .map(|i| std::thread::spawn(move || i * 2))
        .collect();
    let mut results: Vec<usize> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    results.sort_unstable();
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads_run_and_join() {
        assert_eq!(run(), vec![0, 2, 4, 6]);
    }
}
