# Dashlet project guidance

- The application is in `dashlet/` and uses Svelte with a Tauri/Rust backend, targeting Windows first.
- Before a milestone merge, run `npm test`, `npm run check`, `npm run build`, and `cargo test --manifest-path src-tauri/Cargo.toml --lib` from `dashlet/`, plus the milestone's native/runtime checks. Frontend tests use Node's built-in TypeScript support (Node 22.18+).
- Record verification results, measurements, and material limitations honestly in `PLAN.md`.
