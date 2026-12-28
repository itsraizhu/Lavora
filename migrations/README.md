# Database Migrations

PostgreSQL schema migrations managed with SQLx will live in this directory starting in **Phase 1 — Backend Foundation**.

## Conventions
- Filename format: `YYYYMMDDHHMMSS_<short_snake_case_description>.sql`
- Every schema change must be expressed through a migration file.
- Store monetary amounts as integer minor units (rupiah for IDR), never floating-point types.
- Store timestamps in UTC (`TIMESTAMPTZ`).
- Define explicit foreign keys, tenant/business ownership columns, and justified indexes.
