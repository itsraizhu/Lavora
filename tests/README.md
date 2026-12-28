# Workspace Tests

This directory is reserved for cross-cutting integration and end-to-end test suites introduced in later phases:

- **Rust unit tests**: colocated inside each crate under `crates/*/src/`.
- **Rust integration & database tests (Phase 1+)**: `crates/*/tests/` and workspace-level scenarios under `tests/`.
- **Frontend unit & component tests**: colocated in `apps/web/src/**/*.test.{ts,tsx}` (Vitest + React Testing Library).
- **End-to-end browser tests (Phase 4–5)**: Playwright suites under `tests/e2e/` once web workflows exist.
