//! Ownership: assigning moves; the old binding is no longer usable.
//! Service counterpart: `MealPrepService` owns `Arc<R>`/`Arc<C>` instead of copying them.

pub fn run() -> bool {
    let original = String::from("hello");
    let moved = original; // move: `original` is unusable from here on
    // original.len(); // <- would not compile
    moved == "hello"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ownership_move_is_explicit() {
        assert!(run());
    }
}
