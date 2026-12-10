# Documentation index

| Document | What it answers |
|---|---|
| [`context.md`](context.md) | The original meal-prep use-case notes (unchanged) |
| [`brainstorming.md`](brainstorming.md) | Questions and decisions from the design conversation, with Mermaid diagrams |
| [`superpowers/specs/2026-12-09-mealprep-learning-workspace-design.md`](superpowers/specs/2026-12-09-mealprep-learning-workspace-design.md) | The approved design and its constraints |
| [`system-design.md`](system-design.md) | Architecture, resources, data model, concurrency, failure modes, configuration, deployment, decision log |
| [`api.md`](api.md) | Human-readable HTTP API guide: conventions, error codes, state machine, curl examples for every route |
| [`openapi.yaml`](openapi.yaml) | The machine-readable OpenAPI 3.1 contract (13 paths, 19 schemas) |
| [`rust-concepts.md`](rust-concepts.md) | Every Rust rule/feature used in the project, mapped to exact file paths and symbols |
| [`commands.md`](commands.md) | Prerequisites, migrations, build/run/test/lint commands and troubleshooting |
| [`code-walkthrough.md`](code-walkthrough.md) | Roadmap-topic tour of the code and the recommended reading order |
| [`../labs/rust-fundamentals/README.md`](../labs/rust-fundamentals/README.md) | Video topic → lesson → service counterpart |

## Quick links by question

- **"Where is `mut` used?"** → [`rust-concepts.md` §1](rust-concepts.md#1-variables-mutability-shadowing)
- **"Where is ownership moved?"** → [`rust-concepts.md` §2](rust-concepts.md#2-ownership)
- **"Where is borrowing / `&mut`?"** → [`rust-concepts.md` §3](rust-concepts.md#3-borrowing)
- **"Where are the traits and generics?"** → [`rust-concepts.md` §7](rust-concepts.md#7-traits-generics-trait-bounds)
- **"Where is the concurrency?"** → [`rust-concepts.md` §10](rust-concepts.md#10-async-concurrency-send-synchronization)
- **"What endpoints exist?"** → [`api.md`](api.md) or [`openapi.yaml`](openapi.yaml)
- **"How do we add another service?"** → [`system-design.md`](system-design.md#adding-the-next-service)
