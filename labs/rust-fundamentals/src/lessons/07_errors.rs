//! Error handling: `Result` forces the caller to deal with failure.
//! Service counterpart: `common_errors::AppError` and the domain `RepositoryError`.

#[derive(Debug, PartialEq, Eq)]
pub enum LessonError {
    NotANumber,
}

pub fn parse(input: &str) -> Result<i32, LessonError> {
    input.parse().map_err(|_| LessonError::NotANumber)
}

pub fn run() -> (i32, bool) {
    (parse("42").unwrap(), parse("nope").is_err())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_carries_success_or_a_typed_error() {
        assert_eq!(run(), (42, true));
        assert_eq!(parse("nope"), Err(LessonError::NotANumber));
    }
}
