//! The 13 lessons, in roadmap order. File names keep the order visible; the
//! module names stay clean via `#[path]`.

#[path = "12_arc_mutex.rs"]
pub mod arc_mutex;
#[path = "13_async_tokio.rs"]
pub mod async_tokio;
#[path = "05_borrowing.rs"]
pub mod borrowing;
#[path = "02_control_flow.rs"]
pub mod control_flow;
#[path = "07_errors.rs"]
pub mod errors;
#[path = "09_iterators_closures.rs"]
pub mod iterators_closures;
#[path = "06_lifetimes.rs"]
pub mod lifetimes;
#[path = "10_modules_crates.rs"]
pub mod modules_crates;
#[path = "04_ownership.rs"]
pub mod ownership;
#[path = "03_structs_enums.rs"]
pub mod structs_enums;
#[path = "11_threads.rs"]
pub mod threads;
#[path = "08_traits_generics.rs"]
pub mod traits_generics;
#[path = "01_variables.rs"]
pub mod variables;

/// Every lesson name, in order, for the CLI listing.
pub const ALL: &[&str] = &[
    "variables",
    "control_flow",
    "structs_enums",
    "ownership",
    "borrowing",
    "lifetimes",
    "errors",
    "traits_generics",
    "iterators_closures",
    "modules_crates",
    "threads",
    "arc_mutex",
    "async_tokio",
];
