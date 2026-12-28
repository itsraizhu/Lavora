# Lavora

Lavora is an open-source laundry management system designed to help small
laundry businesses manage customers, services, orders, payments, and reports.

## Product strategy

**Web first, expand later.**

1. Build and validate the web application.
2. Prepare the web product for production.
3. Reuse the frontend and API for Windows Desktop through Tauri 2.
4. Reuse the frontend and API for Android through Tauri 2.

The initial development phases (Phases 0–5) do not include Tauri, Windows, or Android builds.

## Repository structure

```text
lavora/
  apps/web/                # React + TypeScript + Vite + Tailwind CSS v4 frontend
  crates/
    shared/                # Shared foundational constants and small utilities
    domain/                # Core domain rules (no HTTP/DB framework dependencies)
    application/           # Application use cases and repository ports
    infrastructure/        # PostgreSQL / SQLx repositories and adapters
    api/                   # HTTP API server entrypoint and boundary
  migrations/              # SQLx PostgreSQL migrations (starting in Phase 1)
  tests/                   # Cross-layer integration and E2E test suites
  docs/                    # PRD, architecture, roadmap, development guide, ADRs
  .github/workflows/       # Continuous integration checks
```

## Quick verification (Phase 0)

Backend workspace:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo run -p lavora-api
```

Web frontend:

```bash
npm --prefix apps/web install
npm --prefix apps/web run lint
npm --prefix apps/web run typecheck
npm --prefix apps/web test
npm --prefix apps/web run build
```

See [Development Guide](docs/DEVELOPMENT.md) for environment configuration and PostgreSQL 17 setup instructions.

## Project documentation

- [Product Requirements Document](docs/PRD.md)
- [System Architecture](docs/ARCHITECTURE.md)
- [HTTP API Conventions](docs/API.md)
- [Development Roadmap](docs/ROADMAP.md)
- [Development Guide](docs/DEVELOPMENT.md)
- [Architecture Decision Records](docs/decisions/)

## Current status

**Phase 2 — Authentication** (completed; awaiting product-owner approval to proceed to Phase 3 — Core Laundry Operations).

## License

License decision is pending. Do not assume a license until the project owner
confirms it.
