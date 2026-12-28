# LAVORA — AI DEVELOPMENT RULES

## Project identity
Lavora is an open-source laundry management system for small laundry businesses.
The initial product is a web application. Windows Desktop and Android are later
delivery targets.

## Source of truth
Read these documents before making project changes:
- `docs/PRD.md`
- `docs/ARCHITECTURE.md`
- `docs/ROADMAP.md`
- `docs/DEVELOPMENT.md`

If documents conflict, stop and ask the product owner which requirement takes
priority. Do not silently change product scope.

## Development strategy
Follow WEB-FIRST development:
1. Project foundation
2. Backend foundation
3. Authentication
4. Laundry operations
5. Web frontend
6. Web production readiness
7. Windows Desktop using Tauri 2
8. Android using Tauri 2

Do not initialize Tauri or implement native Windows/Android features during
Phases 0–5 unless explicitly authorized.

## Technology baseline
Backend:
- Rust stable
- Axum
- Tokio
- SQLx
- PostgreSQL
- Serde
- Tracing
- Argon2id for password hashing

Frontend:
- React
- TypeScript
- Vite
- Tailwind CSS

Testing:
- Rust unit and integration tests
- Vitest
- React Testing Library
- Playwright for end-to-end tests

Verify current compatibility and official documentation before selecting
dependency versions. Prefer supported stable releases.

## Architecture rules
- Use a modular Cargo workspace.
- Separate domain, application, infrastructure, and API responsibilities.
- Keep business rules in Rust, not React components or HTTP handlers.
- The frontend communicates with the backend through documented HTTP APIs.
- Never connect the browser directly to PostgreSQL.
- Use database migrations for schema changes.
- Use environment-based configuration.
- Keep API contracts stable and documented.
- Avoid duplicated business logic across platforms.
- Keep platform-specific functionality behind adapters when introduced.

## Rust standards
- Use explicit, meaningful error types.
- Avoid unnecessary `unwrap()` and `expect()`.
- Keep modules and functions focused.
- Run `cargo fmt`, `cargo clippy`, and relevant `cargo test` commands.
- Add tests for important domain and financial rules.
- Do not add abstractions without a demonstrated need.

## Frontend standards
- Use TypeScript types; avoid `any` unless justified.
- Separate API communication from presentation components.
- Build reusable components where useful.
- Provide loading, empty, success, and error states.
- Maintain responsive layouts for desktop, tablet, and mobile browsers.
- Avoid unnecessary dependencies.

## Database and security
- Use foreign keys and appropriate indexes.
- Use transactions for financial operations.
- Represent money as integer minor units, never floating point.
- Validate all untrusted input on the backend.
- Enforce authorization on the backend.
- Never store plaintext passwords.
- Never commit secrets, tokens, private keys, or production credentials.
- Provide `.env.example` with placeholders only.
- Design tenant/business ownership explicitly before implementing multi-business data.

## AI task protocol
Before implementation:
1. Inspect the repository and current Git status.
2. Read the relevant documentation.
3. Explain the objective and scope.
4. Identify files/modules likely to change.
5. Define acceptance criteria and risks.
6. Ask for clarification if a significant product decision is ambiguous.

During implementation:
- Work only within the approved scope.
- Prefer small, reviewable changes.
- Do not overwrite or delete existing work without approval.
- Do not silently change architecture or PRD requirements.

After implementation:
1. Run applicable formatting and linting.
2. Run relevant tests.
3. Verify builds where possible.
4. Update documentation and roadmap status.
5. Report commands actually executed and their real results.
6. List known limitations and the next recommended task.

Never claim that a test or build passed unless it was executed successfully.

## Phase control
Current phase: Phase 2 — Authentication.
Current target: Lavora Web.
Do not start a new major phase without explicit user approval.
At the end of Phase 2, stop and provide a completion report.
