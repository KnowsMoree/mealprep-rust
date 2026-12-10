//! Modules and crates: code lives in modules, packages compose into a workspace.
//! Service counterpart: this whole Cargo workspace (`crates/`, `services/`, `labs/`).

pub mod geometry {
    pub fn area(width: i32, height: i32) -> i32 {
        width * height
    }
}

pub fn run() -> i32 {
    geometry::area(3, 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sibling_module_is_reachable_by_path() {
        assert_eq!(run(), 12);
    }
}
