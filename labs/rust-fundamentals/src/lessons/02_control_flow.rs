//! Control flow: `if` is an expression and `match` must be exhaustive.
//! Service counterpart: status transitions in `services/mealprep/src/service.rs`.

pub fn run() -> &'static str {
    let n = 7;
    match n {
        0 => "zero",
        n if n % 2 == 0 => "even",
        _ => "odd",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_selects_the_guarded_arm() {
        assert_eq!(run(), "odd");
    }
}
