# ADR 0001: Web-First Modular Monorepo Foundation

**Status:** Accepted  
**Date:** 2026-12-28  
**Phase:** Phase 0 — Project Foundation

## Context

Lavora is an open-source laundry management system targeting small laundry businesses, starting with a web application and later expanding to Windows Desktop and Android clients using Tauri 2. Phase 0 must establish a clean, executable foundation that enforces architectural boundaries from the start without introducing business features or premature native packaging dependencies.

## Decision

1. **Web-first monorepo layout**:
   - Place the React + TypeScript + Vite + Tailwind CSS v4 frontend in `apps/web/` as a self-contained npm package (`apps/web/package.json` + `apps/web/package-lock.json`).
   - Place the Rust backend workspace at the repository root (`Cargo.toml`) with five modular crates: `lavora-shared`, `lavora-domain`, `lavora-application`, `lavora-infrastructure`, and `lavora-api`.
   - Reserve `migrations/` for SQLx PostgreSQL migrations (Phase 1+) and `tests/` for cross-layer integration and end-to-end tests.
   - Defer Tauri 2, Windows Desktop, and Android targets strictly until after web acceptance (Phases 6–7).

2. **Strict inward Rust dependency direction and lint baseline**:
   - `lavora-domain` has zero HTTP, database, or framework dependencies.
   - `lavora-application` depends only on `lavora-domain` and `lavora-shared`.
   - `lavora-infrastructure` depends on `lavora-domain`, `lavora-application`, and `lavora-shared`.
   - `lavora-api` wires the layers together as the HTTP boundary.
   - Workspace lints forbid `unsafe_code` and deny `clippy::unwrap_used` and `clippy::expect_used` across all crates.

3. **Frontend tooling**:
   - Standardize on `npm` for local and CI builds to match the documented baseline (`docs/DEVELOPMENT.md`).
   - Use Tailwind CSS v4 via the official `@tailwindcss/vite` plugin (`@import "tailwindcss";`) and proxy `/api` to the backend target in `vite.config.ts` so browser development runs same-origin against `/api/v1/...`.
   - Configure Vitest + React Testing Library (`jsdom`) and ESLint 9 flat config for automated verification from Phase 0.

4. **Windows-GNU compatibility guidance for Phase 1–2**:
   - Configure `.cargo/config.toml` with `[target.x86_64-pc-windows-gnu]` using Rust's bundled self-contained `rust-lld` linker (`-C link-self-contained=yes`) so Windows GNU builds do not break on user profile paths containing spaces, without affecting Linux, macOS, or Windows MSVC targets.
   - On Windows developer machines using `stable-x86_64-pc-windows-gnu` (MinGW64 without MSVC `link.exe`), future backend crates must prefer pure-Rust TLS and crypto backends (SQLx with `runtime-tokio` + `tls-rustls-ring-webpki`, and pure-Rust `argon2`) rather than OpenSSL or MSVC-only C build scripts.

5. **Dual PostgreSQL 17 local development approach**:
   - Provide `compose.yaml` (`postgres:17-alpine`, bound to `127.0.0.1:5432`) for containerized development, alongside documented native PostgreSQL 17 setup instructions in `docs/DEVELOPMENT.md`.

## Alternatives Considered

- **Single Rust crate (`src/`)**: Simpler initially, but allows accidental coupling between domain rules, Axum extractors, and SQLx queries.
- **Root npm workspaces (`package.json` at repo root)**: Adds unnecessary JS workspace hoisting complexity at the Cargo root when only `apps/web` exists.
- **Tailwind CSS v3 with PostCSS**: Legacy pipeline requiring extra `postcss.config.js` and `tailwind.config.js` boilerplate compared to the official Tailwind CSS v4 Vite plugin.
- **Initializing Tauri 2 in Phase 0**: Explicitly prohibited by `AGENTS.md` and `docs/ROADMAP.md` under the Web-First strategy.

## Consequences and Trade-offs

- **Positive**: Architectural boundaries are enforced by Cargo from day one; frontend and backend skeletons build, lint, and test independently in CI and locally.
- **Positive**: Same-origin `/api` proxying in Vite prepares cleanly for `HttpOnly` cookie sessions in Phase 2.
- **Trade-off**: Developers need either Docker Desktop or native PostgreSQL 17 installed before beginning Phase 1 database migrations and integration tests.
- **Trade-off**: Keeping `LICENSE` omitted until confirmed by the product owner prevents accidental licensing assumptions, and must be finalized before public release.
