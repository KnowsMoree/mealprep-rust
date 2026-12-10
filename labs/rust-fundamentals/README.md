# Rust Fundamentals Lab

Runnable lessons for the roadmap in *How to Learn Rust in 2026 (Step by Step Roadmap)*.
Each lesson exposes `run()` and a test that asserts its output, so the lab is
checked by `cargo test -p rust-fundamentals`.

```bash
cargo run -p rust-fundamentals              # list lessons
cargo run -p rust-fundamentals -- ownership # run one
cargo test -p rust-fundamentals             # prove all 13
```

| Video topic | Lesson module | Service counterpart |
|---|---|---|
| Variables & mutability | `variables` | `crates/config/src/lib.rs` |
| Control flow & `match` | `control_flow` | `services/mealprep/src/service.rs` |
| Structs, enums, methods | `structs_enums` | `crates/domain/src/entities.rs` |
| Ownership | `ownership` | `services/mealprep/src/service.rs` |
| Borrowing | `borrowing` | `crates/domain/src/ports.rs` |
| Lifetimes | `lifetimes` | `crates/domain/src/ports.rs` |
| Error handling | `errors` | `crates/errors/src/lib.rs` |
| Traits & generics | `traits_generics` | `services/mealprep/src/service.rs` |
| Iterators & closures | `iterators_closures` | `services/mealprep/src/generation.rs` |
| Modules & crates | `modules_crates` | workspace `Cargo.toml` |
| Threads | `threads` | `labs/rust-fundamentals/src/lessons/12_arc_mutex.rs` |
| `Arc` & `Mutex` | `arc_mutex` | `services/mealprep/src/generation/coordinator.rs` |
| Async & Tokio | `async_tokio` | `services/mealprep/src/generation/coordinator.rs` |
