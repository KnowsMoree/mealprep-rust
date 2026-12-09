//! Shared kernel: meal-prep entities, value objects and the ports the service
//! depends on. Future services reuse this crate instead of copying types.

// Native async traits are the deliberate choice here (no async_trait crate);
// the service is generic over the ports, never dyn-dispatched.
#![allow(async_fn_in_trait)]

mod entities;
mod ids;
mod ports;

pub use entities::*;
pub use ids::*;
pub use ports::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idr_validation_and_rounding() {
        assert!(Idr::try_from(-1).is_err());
        assert_eq!(
            Idr::try_from(1_234).unwrap().round_to_thousand().as_i64(),
            1_000
        );
        assert_eq!(
            Idr::try_from(1_500).unwrap().round_to_thousand().as_i64(),
            2_000
        );
        assert_eq!((Idr::try_from(1_000).unwrap() * 3).as_i64(), 3_000);
    }

    #[test]
    fn status_strings_match_sql_values() {
        assert_eq!(MealPrepStatus::Draft.as_str(), "draft");
        assert_eq!(MealPrepStatus::MenuGenerated.as_str(), "menu_generated");
        assert_eq!(MealPrepStatus::Submitted.as_str(), "submitted");
        assert_eq!(DayStatus::Chosen.as_str(), "chosen");
        assert_eq!(Unit::Gram.as_str(), "gram");
        let f = MealPrepFilter::default();
        assert_eq!((f.limit, f.offset), (50, 0));
    }
}
