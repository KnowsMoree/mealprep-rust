//! Iterators and closures: lazy chains that only run when consumed.
//! Service counterpart: menu scoring in `services/mealprep/src/generation.rs`.

pub fn run() -> Vec<i32> {
    (1..=10).filter(|n| n % 2 == 0).map(|n| n * n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_filters_and_maps_lazily() {
        assert_eq!(run(), vec![4, 16, 36, 64, 100]);
    }
}
