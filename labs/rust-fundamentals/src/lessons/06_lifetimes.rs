//! Lifetimes: a returned reference must be tied to its inputs.
//! Service counterpart: `MealPrepRepository` futures borrow `&self` and `&MealPrep`.

pub fn longest<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.len() >= b.len() { a } else { b }
}

pub fn run() -> &'static str {
    longest("short", "longer")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longest_returns_a_borrow_of_an_input() {
        assert_eq!(run(), "longer");
        let owned = String::from("a much longer owned string");
        assert_eq!(longest("tiny", &owned), owned);
    }
}
