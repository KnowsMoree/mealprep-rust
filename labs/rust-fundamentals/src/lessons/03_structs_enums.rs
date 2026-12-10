//! Structs and enums: data plus methods, and enums that carry payloads.
//! Service counterpart: `crates/domain/src/entities.rs` (`MealPrep`, `Unit`, ...).

pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn origin() -> Self {
        Self { x: 0.0, y: 0.0 }
    }
}

pub enum Shape {
    Circle(f64),
    Square(f64),
}

impl Shape {
    pub fn area(&self) -> f64 {
        match self {
            Shape::Circle(radius) => std::f64::consts::PI * radius * radius,
            Shape::Square(side) => side * side,
        }
    }
}

pub fn run() -> f64 {
    let _origin = Point::origin();
    Shape::Circle(2.0).area()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_payload_drives_the_method() {
        assert!((run() - 12.566).abs() < 0.01);
        assert_eq!(Shape::Square(3.0).area(), 9.0);
    }
}
