# LAVORA — DEVELOPMENT GUIDE

## 1. Prerequisites

Install the tools required by the current phase:
- Rust stable via `rustup` and `cargo` (with `rustfmt` and `clippy` components; MSRV `1.94`).
- Node.js (LTS 22+ recommended) and `npm`.
- Git.
- PostgreSQL 17 (required starting in **Phase 1 — Backend Foundation**), either via Docker Desktop (`docker compose`) or a native PostgreSQL 17 installation.
- `sqlx-cli` (required starting in **Phase 1** for running migrations):
  `cargo install sqlx-cli --no-default-features --features native-tls,postgres`

Additional platform toolchains such as Android Studio and Windows desktop packaging dependencies are not required for the initial web phases (Phases 0–5).

> **Windows note (`x86_64-pc-windows-gnu`):** `.cargo/config.toml` configures Rust's bundled self-contained `rust-lld` linker for the `x86_64-pc-windows-gnu` target so local builds work reliably even when the Windows user profile path contains spaces. SQLx uses `tls-native-tls` (Windows SChannel) to avoid OpenSSL or MinGW C build-script issues.

## 2. Initial setup

1. Copy environment templates (do not commit `.env` files):
   - Root backend/database template: copy `.env.example` to `.env`
   - Web frontend template: copy `apps/web/.env.example` to `apps/web/.env`
2. Install frontend dependencies:
   ```bash
   npm --prefix apps/web install
   ```
3. Verify the Rust workspace skeleton:
   ```bash
   cargo run -p lavora-api
   ```
4. Start the React/Vite development server (`http://127.0.0.1:5173`):
   ```bash
   npm --prefix apps/web run dev
   ```

Expected local services (once Phase 1+ backend and database are active):
- React/Vite development server (`http://127.0.0.1:5173`, proxying `/api` to `http://127.0.0.1:8080`).
- Rust/Axum API server (`http://127.0.0.1:8080`, initialized in Phase 1).
- PostgreSQL 17 database (`127.0.0.1:5432`).

## 3. Environment configuration

Provide `.env.example` and `apps/web/.env.example` with placeholders only.

Root `.env.example` variables:
- `LAVORA_ENV`: runtime environment name (default `development`).
- `RUST_LOG`: tracing filter level (default `info,lavora_api=debug`).
- `API_HOST` / `API_PORT`: backend bind host and TCP port (default `127.0.0.1:8080`).
- `FRONTEND_ORIGIN`: allowed browser origin for CORS and cookie sessions (default `http://localhost:5173`).
- `POSTGRES_USER`, `POSTGRES_PASSWORD`, `POSTGRES_DB`, `POSTGRES_PORT`: local PostgreSQL container/database settings.
- `DATABASE_URL` / `TEST_DATABASE_URL`: PostgreSQL connection URLs for development and test databases (Phase 1+).
- `SESSION_SECRET`: placeholder for server-side session signing/encryption (Phase 2+).

Frontend `apps/web/.env.example` variables (browser-public only; never store secrets in `VITE_*`):
- `VITE_API_BASE_URL`: API base path used by the web client (default `/api/v1`).
- `VITE_DEV_API_PROXY_TARGET`: backend target used by Vite dev proxy for `/api` requests (default `http://127.0.0.1:8080`).

Never commit `.env` or production secrets.

## 4. PostgreSQL development connection approach

Choose one of two supported local PostgreSQL 17 setups before starting Phase 1:

### Option A: Docker Compose (recommended for reproducibility)
```bash
docker compose up -d postgres
docker compose ps
```
The service in `compose.yaml` runs `postgres:17-alpine`, binds strictly to `127.0.0.1:5432`, persists data in the `lavora_pgdata` volume, and reads credentials from `.env`.

### Option B: Native PostgreSQL 17 installation
1. Install PostgreSQL 17 locally and ensure `psql` is on your `PATH`.
2. Create the local development role and databases:
   ```sql
   CREATE ROLE lavora_user WITH LOGIN PASSWORD 'CHANGE_ME_LOCAL_DEV_PASSWORD';
   CREATE DATABASE lavora_dev OWNER lavora_user;
   CREATE DATABASE lavora_test OWNER lavora_user;
   ```
3. Update `DATABASE_URL` and `TEST_DATABASE_URL` in your local `.env` to match.

## 5. Quality commands

Rust workspace commands:
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- `cargo test --workspace`
- `cargo build --workspace`
- `cargo run -p lavora-api`

Frontend commands (from repository root via `--prefix apps/web`, or inside `apps/web`):
- `npm --prefix apps/web run lint`
- `npm --prefix apps/web run typecheck`
- `npm --prefix apps/web test`
- `npm --prefix apps/web run build`

Do not claim a command works until it has been configured and executed.

## 6. Task workflow

For each task:
1. Read `AGENTS.md` and relevant docs.
2. Inspect repository status and existing implementation.
3. Define a small scope and acceptance criteria.
4. Implement the change.
5. Run relevant tests and checks.
6. Review the diff for unrelated changes and secrets.
7. Update docs and roadmap.
8. Report exact commands and outcomes.

## 7. Git conventions

Use descriptive commit messages, for example:
- `chore: initialize phase 0 project foundation`
- `feat: add customer management`
- `fix: correct order total calculation`
- `test: add payment integration tests`
- `docs: update architecture`

Do not commit broken or unverified code. Do not rewrite existing user changes.

## 8. Testing strategy

### Unit tests
- Domain invariants.
- Service pricing.
- Order total calculations.
- Payment and balance calculations.
- Order status transitions.
- Frontend component and helper behavior (Vitest + React Testing Library).

### Integration tests
- Database repositories.
- API endpoints.
- Authentication and authorization.
- Transaction behavior.

### End-to-end tests
- User login.
- Customer creation.
- Service configuration.
- Order creation and status updates.
- Payment recording.
- Report verification.

## 9. Checkpoint report format

At the end of each task, report:
- Objective.
- What changed.
- Files created/modified.
- Commands executed.
- Test/build results.
- Known issues and limitations.
- Roadmap status.
- Recommended next task.

At major phase boundaries, stop and request product-owner approval.
