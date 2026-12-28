# LAVORA — HTTP API CONVENTIONS & ENDPOINTS

**Version:** 1.1 (Phase 2 Baseline)  
**Base Path:** `/api/v1`  
**Content-Type:** `application/json; charset=utf-8`

## 1. Response Envelope Convention

All Lavora HTTP API endpoints follow a single consistent JSON envelope convention.

### Success Response
```json
{
  "data": {}
}
```

Paginated list endpoints (introduced in Phase 3+) will include an optional top-level `meta` object alongside `data`:
```json
{
  "data": [],
  "meta": {
    "page": 1,
    "per_page": 20,
    "total": 0
  }
}
```

### Error Response
All errors, including unmatched routes (`404`), return structured JSON:
```json
{
  "error": {
    "code": "ROUTE_NOT_FOUND",
    "message": "The requested API route does not exist."
  }
}
```

Internal server errors (`500`) and database outages (`503`) log diagnostics server-side via `tracing` and never expose raw SQL errors, stack traces, password hashes, or credentials to clients.

## 2. HTTP Status & Error Code Mapping

| HTTP Status | Error Code | Meaning |
| :--- | :--- | :--- |
| `400 Bad Request` | `VALIDATION_ERROR` | Malformed input or boundary validation failure |
| `401 Unauthorized` | `UNAUTHORIZED` | Missing, expired, or invalid authentication session or credentials |
| `403 Forbidden` | `FORBIDDEN` | Authenticated actor lacks required role permission |
| `403 Forbidden` | `CSRF_VALIDATION_FAILED` | Missing or invalid `X-CSRF-Token` on cookie-authenticated mutation |
| `403 Forbidden` | `ACCOUNT_DEACTIVATED` | User account has been deactivated by business owner |
| `404 Not Found` | `NOT_FOUND` / `ROUTE_NOT_FOUND` | Resource or endpoint does not exist (also used for cross-business isolation) |
| `409 Conflict` | `CONFLICT` | Uniqueness or state conflict (e.g., duplicate email, bootstrap already completed) |
| `422 Unprocessable Entity` | `DOMAIN_RULE_VIOLATION` | Business invariant violation (e.g., self-deactivation, invalid status transition, overpayment) |
| `503 Service Unavailable` | `DATABASE_UNAVAILABLE` | Required backing dependency (PostgreSQL) is unreachable |
| `500 Internal Server Error` | `INTERNAL_ERROR` | Unexpected server failure |

## 3. Authentication & CSRF Protocol

See [ADR 0003](decisions/0003-browser-authentication-and-csrf-strategy.md) for architectural rationale.

- **Browser Sessions (Primary Web Flow)**:
  - `POST /api/v1/auth/bootstrap` and `POST /api/v1/auth/login` issue an `HttpOnly` cookie:
    `lavora_session=<token>; Path=/; HttpOnly; SameSite=Lax; Max-Age=<ttl>[; Secure]`
  - Responses for `bootstrap`, `login`, and `GET /api/v1/auth/me` include `data.csrf_token`.
  - Every cookie-authenticated mutating request (`POST`, `PUT`, `PATCH`, `DELETE`, including `POST /api/v1/auth/logout`) **must** send header `X-CSRF-Token: <csrf_token>`.
- **Native Client Compatibility (Future Tauri 2)**:
  - Protected endpoints also accept `Authorization: Bearer <token>` backed by the same `user_sessions` table. Bearer-authenticated requests do not use ambient cookies and do not require `X-CSRF-Token`.
- **Security Headers**:
  - Responses include `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin`, and `Cache-Control: no-store`.
- **CORS**:
  - Allows only `FRONTEND_ORIGIN` with `Access-Control-Allow-Credentials: true` and headers `Content-Type`, `Accept`, `Authorization`, `X-CSRF-Token`.

## 4. Data Representation Rules

- **Identifiers**: UUIDv7 strings generated server-side.
- **Money**: Integer minor units (`*_minor`, rupiah for `IDR`). Floating-point numbers are never used.
- **Quantities**: Integer milli-units (`*_milli`), where `1000` = `1.000 kg` or `1` whole `item`/`package`.
- **Timestamps**: ISO-8601 UTC (`TIMESTAMPTZ`).
- **Tenant Isolation**: `business_id` is always derived from the authenticated server-side session, never trusted from client request bodies.

## 5. Implemented Endpoints

### System
- **`GET /api/v1/health`** *(Public)*  
  Returns `200 OK` with database connectivity and applied SQLx migration count, or `503 DATABASE_UNAVAILABLE`.

### Authentication (`/api/v1/auth`)
- **`GET /api/v1/auth/bootstrap-status`** *(Public)*  
  Returns `{ "data": { "initialized": boolean } }` indicating whether the initial business and owner account exist.
- **`POST /api/v1/auth/bootstrap`** *(Public, one-time only)*  
  Creates the initial `Business` and `Owner` account atomically, starts a session (`Set-Cookie`), and returns `201 Created` with `{ "data": { "user", "business", "csrf_token", "expires_at" } }`. Returns `409 CONFLICT` once initialized.
  - Body: `{ "business_name", "timezone"?, "owner_full_name", "owner_email", "owner_password" }`
- **`POST /api/v1/auth/login`** *(Public)*  
  Authenticates by email + password (Argon2id), sets `lavora_session` cookie, and returns `200 OK` with `{ "data": { "user", "business", "csrf_token", "expires_at" } }`.
  - Body: `{ "email", "password" }`
- **`GET /api/v1/auth/me`** *(Authenticated: Owner or Staff)*  
  Returns `200 OK` with current `{ "data": { "user", "business", "csrf_token", "expires_at" } }`.
- **`POST /api/v1/auth/logout`** *(Authenticated + `X-CSRF-Token` for cookies)*  
  Revokes current session in PostgreSQL, clears `lavora_session` cookie (`Max-Age=0`), and returns `{ "data": { "logged_out": true } }`.

### User Management (`/api/v1/users`) — `Owner` Role Only
- **`GET /api/v1/users`** *(Authenticated, `Owner` only)*  
  Lists all users belonging to the owner's business (`password_hash` is never returned).
- **`POST /api/v1/users`** *(Authenticated, `Owner` only + `X-CSRF-Token`)*  
  Creates a new `staff` or `owner` user inside the owner's business (`201 Created`).
  - Body: `{ "full_name", "email", "password", "role": "owner" | "staff" }`
- **`PATCH /api/v1/users/{id}`** *(Authenticated, `Owner` only + `X-CSRF-Token`)*  
  Updates `full_name`, `role`, and/or `is_active` for a user within the owner's business (`200 OK`). Setting `is_active: false` or changing `role` atomically revokes all active sessions for that user. Owners cannot deactivate or demote themselves (`422 DOMAIN_RULE_VIOLATION`).

## 6. Reserved Resource Groups (Upcoming Phases)

- `/api/v1/customers` — Phase 3
- `/api/v1/services` — Phase 3
- `/api/v1/orders` — Phase 3
- `/api/v1/payments` — Phase 3
- `/api/v1/reports` — Phase 3
