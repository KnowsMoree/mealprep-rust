//! Borrowing: shared (`&T`) and exclusive (`&mut T`) references never overlap.
//! Service counterpart: repository methods take `&self` and borrowed inputs.

pub fn run() -> (usize, String) {
    let mut text = String::from("borrow");
    let len = text.len(); // shared borrow
    text.push_str(" me"); // exclusive borrow, after the shared one ends
    (len, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borrow_does_not_move_but_mutation_is_exclusive() {
        let (len_before, text) = run();
        assert_eq!(len_before, 6);
        assert_eq!(text, "borrow me");
    }
}
