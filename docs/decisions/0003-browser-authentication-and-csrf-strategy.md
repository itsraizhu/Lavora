# ADR 0003: Browser Authentication, Session Storage, and CSRF Protection Strategy

**Status:** Accepted  
**Date:** 2026-12-28  
**Phase:** Phase 2 — Authentication

## Context

Lavora's initial release is a browser-based web application (`apps/web`) communicating with the Rust Axum API (`crates/api`), with planned future expansion to Windows Desktop and Android via Tauri 2 (Phases 6–7). Authentication must protect small laundry businesses against credential theft, session hijacking, CSRF, email enumeration, and stale sessions after staff deactivation, while keeping future native clients supported without duplicating auth logic.

## Decision

1. **Argon2id Password Hashing**:
   - Hash all user passwords with pure-Rust `argon2` using `Algorithm::Argon2id`, `Version::V0x13`, OWASP default parameters (`m=19456` KiB, `t=2`, `p=1`), and 16-byte cryptographically random salts (`getrandom`), stored in standard PHC string format.
   - Execute password hashing and verification on `tokio::task::spawn_blocking` so CPU-bound KDF work never blocks Tokio async workers.
   - Perform a dummy Argon2id verification on login when an email is not found to mitigate timing-based account enumeration.

2. **Server-Side Opaque Sessions in PostgreSQL (`user_sessions`)**:
   - Generate 256-bit (32-byte) random session tokens (`getrandom`), hex-encoded (64 chars).
   - Store **only** the `SHA-256` hex digest (`token_hash`) in `user_sessions` (never the raw session token).
   - Enforce tenant consistency via composite foreign key `FOREIGN KEY (business_id, user_id) REFERENCES users (business_id, id) ON DELETE CASCADE`.
   - Support immediate revocation on logout and atomic revocation of all active sessions for a user whenever an `Owner` deactivates the account or changes its role.
   - Default session TTL is `24` hours (`SESSION_TTL_HOURS`, configurable `1..=720`).

3. **Browser Cookie Transport & CSRF Protection (Synchronizer Token Pattern)**:
   - Issue session cookies as `lavora_session=<raw_token>; Path=/; HttpOnly; SameSite=Lax; Max-Age=<ttl_secs>` plus `; Secure` whenever `COOKIE_SECURE=true` (defaults to `true` outside `development`/`test`, `false` for local HTTP development).
   - Derive a deterministic per-session CSRF token via `HMAC-SHA256(SESSION_SECRET, "{session_id}:{token_hash}")` (`SESSION_SECRET` required `>= 32` bytes).
   - Return `csrf_token` in the JSON response of `POST /api/v1/auth/bootstrap`, `POST /api/v1/auth/login`, and `GET /api/v1/auth/me` so browser reloads cleanly restore CSRF state without storing secrets in `localStorage` or rotating out sibling tabs.
   - Require `X-CSRF-Token` header verified in constant time on every cookie-authenticated mutating request (`POST`, `PUT`, `PATCH`, `DELETE`, including `POST /api/v1/auth/logout`).

4. **Future Native Client Compatibility (Tauri 2)**:
   - Protected routes also accept `Authorization: Bearer <raw_session_token>` backed by the exact same `user_sessions` table and revocation rules.
   - Requests authenticated exclusively via `Authorization: Bearer` are not subject to ambient browser cookies and therefore do not require `X-CSRF-Token`.

5. **Controlled One-Time Initial Owner Bootstrap**:
   - Provide `GET /api/v1/auth/bootstrap-status` and `POST /api/v1/auth/bootstrap` to initialize the first `Business` and `Owner` account on an empty database.
   - Guard `POST /api/v1/auth/bootstrap` inside a PostgreSQL transaction using `pg_advisory_xact_lock` and reject any subsequent call permanently with `409 Conflict`.
   - Subsequent staff/co-owner accounts are created solely by an authenticated `Owner` via `POST /api/v1/users`.

## Alternatives Considered

- **Stateless JWTs in `localStorage`**: Vulnerable to XSS token theft and cannot immediately revoke active sessions when an owner deactivates a staff member.
- **Stateless JWTs in `HttpOnly` cookies**: Still requires a server-side denylist to guarantee immediate revocation on logout or staff deactivation, negating stateless simplicity.
- **Double-submit cookie CSRF without server-side HMAC binding**: Weaker against subdomain cookie-tossing than an `HMAC-SHA256` token bound to `SESSION_SECRET` and the server-side session record.

## Consequences and Trade-offs

- **Positive**: Immediate revocation on logout and deactivation; zero raw tokens in PostgreSQL; browser tab refresh works smoothly via `GET /api/v1/auth/me`; future Tauri clients reuse the same session table via `Authorization: Bearer`.
- **Trade-off**: Every authenticated request performs one indexed primary/unique JOIN lookup in PostgreSQL (`user_sessions` + `users` + `businesses`), which is sub-millisecond for small laundry business workloads.
