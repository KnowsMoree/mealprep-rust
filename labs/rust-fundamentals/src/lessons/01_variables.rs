//! Variables: bindings are immutable by default, `mut` opts in, shadowing rebinds.
//! Service counterpart: `crates/config` reads each setting once into `AppConfig`.

pub fn run() -> (i32, i32) {
    let base = 5;
    let mut counter = base;
    counter += 1;
    let base = base + 10; // shadowing creates a new binding
    (base, counter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadowing_and_mutation_are_explicit() {
        let (shadowed, mutated) = run();
        assert_eq!(shadowed, 15);
        assert_eq!(mutated, 6);
    }
}
