//! Shared state: `Arc` shares ownership, `Mutex` serializes access.
//! Service counterpart: `GenerationCoordinator`'s `Arc<Mutex<HashMap<...>>>`.

use std::sync::{Arc, Mutex};

pub fn run() -> usize {
    let counter = Arc::new(Mutex::new(0usize));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let counter = counter.clone();
            std::thread::spawn(move || {
                *counter.lock().unwrap() += 1;
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    let total = *counter.lock().unwrap();
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_threads_increment_the_shared_counter() {
        assert_eq!(run(), 8);
    }
}
