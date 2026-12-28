# LAVORA — SYSTEM ARCHITECTURE

## 1. Overview

Lavora uses a web-first modular monorepo. The initial browser application
communicates with a Rust HTTP API. The API owns business rules and accesses
PostgreSQL through the infrastructure layer.

Future Windows and Android clients may reuse the React frontend through Tauri 2
and continue using the same API.

## 2. Technology baseline

### Frontend
- React
- TypeScript
- Vite
- Tailwind CSS

### Backend
- Rust stable
- Axum
- Tokio
- SQLx
- Serde
- Tracing

### Database
- PostgreSQL

### Future platform packaging
- Tauri 2, only after web milestones are accepted.

Dependency versions must be selected after checking current official
documentation and compatibility.

## 3. Logical system flow

Browser
  |
  | HTTPS / REST / JSON
  v
Rust Axum API
  |
  v
Application use cases
  |
  v
Domain rules and entities
  |
  v
Infrastructure / SQLx repositories
  |
  v
PostgreSQL

The domain layer must not depend on Axum, SQLx, or frontend frameworks.

## 4. Proposed repository layout

lavora/
  apps/
    web/
  crates/
    domain/
    application/
    infrastructure/
    api/
    shared/
  migrations/
  docs/
    decisions/
  tests/
  .github/
    workflows/
  AGENTS.md
  Cargo.toml
  README.md
  LICENSE

The coding agent may refine this layout during Phase 0, but must document
meaningful deviations before implementation.

## 5. Rust crate responsibilities

### domain
- Entities and value objects.
- Business invariants.
- Domain errors.
- Status transition rules.
- Financial calculation rules.
- No HTTP or database implementation details.

### application
- Use cases and application services.
- Orchestration of domain operations.
- Repository interfaces/ports.
- Authorization-relevant application policies where appropriate.

### infrastructure
- SQLx/PostgreSQL implementations.
- Repository implementations.
- Persistence configuration.
- External service adapters when introduced.

### api
- Axum server and routing.
- HTTP request/response DTOs.
- Middleware.
- Authentication/session integration.
- Request validation boundaries.
- Mapping application errors to HTTP responses.

### shared
- Only genuinely shared types and utilities.
- Avoid turning this crate into an unstructured dumping ground.

## 6. Frontend organization

Suggested `apps/web/src` structure:

- `app/` — app setup, routing, providers.
- `components/` — reusable UI components.
- `features/` — feature-oriented modules.
- `layouts/` — application layouts.
- `services/` — API client and HTTP services.
- `hooks/` — reusable React hooks.
- `types/` — shared frontend types.
- `lib/` — small utilities and configuration.

Keep API calls outside presentation components where practical.
Represent loading, empty, success, and error states explicitly.

## 7. API conventions

Base path: `/api/v1/`

Initial resource groups:
- `/auth`
- `/users`
- `/customers`
- `/services`
- `/orders`
- `/payments`
- `/reports`

Use consistent JSON envelopes or consistent resource responses. Choose and
document one convention during Phase 1.

Use appropriate HTTP methods and status codes. Validate request data at the
API boundary and enforce permissions in backend application flows.

Document endpoints and authentication requirements.

## 8. Authentication architecture

Design for browser authentication first while preserving future native-client
compatibility.

For browser sessions, prefer secure HttpOnly cookies with appropriate Secure,
SameSite, expiration, and CSRF protections. The exact session strategy must be
documented in an ADR before implementation.

Do not store secrets in frontend bundles. Enforce authorization on every
protected backend operation.

## 9. Database principles

- PostgreSQL is the production database.
- SQLx is used for database access.
- Every schema change requires a migration.
- Use foreign keys and justified indexes.
- Use transactions for multi-record financial operations.
- Use integer monetary representations.
- Store timestamps consistently (UTC internally).
- Define business/tenant ownership and query scoping explicitly.
- Preserve historical order-item pricing snapshots.

## 10. Cross-platform expansion

Tauri 2 is a future packaging/integration layer, not a replacement for the
backend API.

When desktop and Android work is approved:
- Reuse the React frontend where practical.
- Continue using the same documented API.
- Isolate native capabilities behind adapters.
- Avoid duplicating domain/business rules in the client.
- Verify platform-specific authentication and storage behavior.

Do not add Tauri dependencies during the initial web phases.

## 11. Architecture Decision Records

Store significant decisions in `docs/decisions/`.

Each ADR should include:
- Title and status.
- Context.
- Decision.
- Alternatives considered.
- Consequences and trade-offs.

## 12. Core principle

One business core. One documented API. Reusable frontend. Multiple delivery
platforms.
