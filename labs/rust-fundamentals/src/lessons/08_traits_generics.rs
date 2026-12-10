//! Traits and generics: behavior as a bound, not a concrete type.
//! Service counterpart: `MealPrepService<R, C>` where `R: MealPrepRepository`.

pub trait Speak {
    fn speak(&self) -> String;
}

pub struct Dog;
pub struct Cat;

impl Speak for Dog {
    fn speak(&self) -> String {
        "woof".into()
    }
}

impl Speak for Cat {
    fn speak(&self) -> String {
        "meow".into()
    }
}

pub fn announce<T: Speak>(animal: &T) -> String {
    animal.speak()
}

pub fn run() -> Vec<String> {
    vec![announce(&Dog), announce(&Cat)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_function_dispatches_on_the_trait() {
        assert_eq!(run(), vec!["woof".to_owned(), "meow".to_owned()]);
    }
}
