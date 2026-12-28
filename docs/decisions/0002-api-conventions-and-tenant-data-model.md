# ADR 0002: API Conventions, Tenant Isolation, and Exact Integer Financial Model

**Status:** Accepted  
**Date:** 2026-12-28  
**Phase:** Phase 1 — Backend Foundation

## Context

Before implementing authentication (Phase 2) and core laundry workflows (Phase 3), Lavora must establish:
1. A single consistent HTTP JSON response and error convention under `/api/v1/`.
2. Explicit multi-business (`business_id`) tenant isolation at both application and PostgreSQL levels.
3. Exact integer-only financial and quantity arithmetic with zero floating-point drift.
4. A cross-platform SQLx PostgreSQL configuration compatible with Windows (`x86_64-pc-windows-gnu`), macOS, and Linux CI.

## Decision

1. **Consistent JSON Envelopes (`docs/API.md`)**:
   - Success responses return `{ "data": ... }` (with optional `"meta"` for paginated lists).
   - Error responses (including 404 route fallbacks) return `{ "error": { "code", "message", "details?" } }` with deterministic HTTP status codes and server-side error sanitization.

2. **Database-Enforced Multi-Business Tenant Boundary**:
   - All tenant-owned entities (`users`, `customers`, `services`, `orders`, `order_items`, `order_status_history`, `payments`, `audit_logs`) include a non-null `business_id` column.
   - Parent tenant tables declare `UNIQUE (business_id, id)` and child tables declare composite foreign keys `FOREIGN KEY (business_id, <ref_id>) REFERENCES <parent> (business_id, id)` with `ON DELETE RESTRICT` on financial/customer/service references.
   - Application repository ports (`crates/application`) require `BusinessId` explicitly on every tenant-owned lookup and mutation.

3. **Zero Floating-Point Monetary and Quantity Model**:
   - Store all money as `BIGINT` (`i64`) integer minor units (`*_minor`, rupiah for `IDR`), enforced with non-negative `CHECK` constraints and `Money` domain invariants.
   - Store order line quantities as `BIGINT` (`i64`) integer milli-units (`quantity_milli`, scale `1000`): `1000` = `1.000 kg` (1,000 grams) or `1` whole `item`/`package`, with `CHECK (pricing_unit_snapshot = 'kilogram' OR quantity_milli % 1000 = 0)`.
   - Compute line subtotals using `i128` integer half-up arithmetic: `((unit_price_minor * quantity_milli) + 500) / 1000`.
   - Enforce an MVP no-overpayment policy in the domain layer (`validate_new_payment`) and database-level payment idempotency via `UNIQUE (business_id, idempotency_key)`.

4. **SQLx 0.9 with `tls-native-tls` and `rust-version = "1.94"`**:
   - Use `sqlx` `0.9` with `default-features = false` and `["runtime-tokio", "tls-native-tls", "postgres", "macros", "migrate", "uuid", "chrono", "json"]`.
   - On Windows, `tls-native-tls` uses OS-native SChannel (`schannel` crate) without requiring OpenSSL or invoking external MinGW `gcc` C build scripts; on Linux CI it uses system OpenSSL (`libssl-dev`).

## Alternatives Considered

- **Bare JSON resources without envelopes**: Slightly shorter payloads, but makes pagination metadata and uniform error handling inconsistent across web and future Tauri clients.
- **Application-only tenant filtering without composite FKs**: Leaves a single missing `WHERE business_id = $1` bug able to link records across businesses.
- **`f64` or `NUMERIC`/`rust_decimal` for weights and prices**: `f64` violates PRD financial accuracy rules; integer milli-units + integer rupiah `BIGINT` avoids decimal dependency overhead while remaining exact and fast in PostgreSQL.

## Consequences and Trade-offs

- **Positive**: Cross-business relational corruption is impossible at the PostgreSQL schema level; all monetary and gram calculations are deterministic and overflow-checked.
- **Positive**: Clean `Arc<dyn DatabaseHealthPort>` and repository ports keep `lavora-domain` and `lavora-application` completely decoupled from Axum and SQLx.
- **Trade-off**: `sqlx 0.9.1` sets the workspace MSRV to Rust `1.94`.
- **Trade-off**: Composite foreign keys add `business_id` columns to child tables (`order_items`, `payments`, `order_status_history`), slightly increasing row width in exchange for ironclad tenant integrity and faster tenant-scoped indexing.
