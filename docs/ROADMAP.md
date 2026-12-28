# LAVORA — DEVELOPMENT ROADMAP

**Current phase:** Phase 2 — Authentication (Completed — awaiting product-owner approval for Phase 3)  
**Current product target:** Web

## Phase 0 — Project Foundation
- [x] Inspect repository and Git status.
- [x] Confirm final monorepo structure.
- [x] Initialize Rust workspace.
- [x] Initialize React + TypeScript + Vite frontend.
- [x] Configure Tailwind CSS.
- [x] Establish environment configuration.
- [x] Add safe `.env.example`.
- [x] Configure PostgreSQL development connection approach.
- [x] Add initial documentation.
- [x] Configure basic GitHub Actions.
- [x] Verify frontend and backend skeleton builds.

Acceptance: a clean, executable web-first project foundation. No business
features and no Tauri integration.

## Phase 1 — Backend Foundation
- [x] Define domain entities and value objects.
- [x] Define application use-case boundaries.
- [x] Define repository interfaces.
- [x] Configure SQLx and PostgreSQL.
- [x] Create initial migrations.
- [x] Initialize Axum server.
- [x] Implement configuration and structured errors.
- [x] Add health endpoint.
- [x] Document initial API conventions.
- [x] Add domain and database tests.

Acceptance: backend runs, connects to PostgreSQL, and passes relevant tests.

## Phase 2 — Authentication
- [x] User and role model.
- [x] Password hashing.
- [x] Login and logout.
- [x] Secure browser session handling.
- [x] Authorization middleware/policies.
- [x] Owner/staff permissions.
- [x] Authentication tests and security review.

Acceptance: authentication and server-side authorization work.

## Phase 3 — Core Laundry Operations
- [ ] Customer management.
- [ ] Service management.
- [ ] Order creation and search.
- [ ] Order item price snapshots.
- [ ] Status transition rules and history.
- [ ] Payment recording.
- [ ] Outstanding balance calculations.
- [ ] Audit events for critical actions.
- [ ] Integration tests for business workflows.

Acceptance: core laundry workflows operate correctly through the API.

## Phase 4 — Web Frontend
- [ ] App shell and navigation.
- [ ] Login and session UI.
- [ ] Dashboard.
- [ ] Customer pages.
- [ ] Service pages.
- [ ] Order pages.
- [ ] Payment pages.
- [ ] Reports.
- [ ] API integration.
- [ ] Responsive desktop/tablet/mobile layouts.
- [ ] Frontend component and end-to-end tests.

Acceptance: users can complete MVP workflows through the web interface.

## Phase 5 — Web Production Readiness
- [ ] Security review.
- [ ] End-to-end test coverage.
- [ ] Performance review.
- [ ] Backup and restore procedure.
- [ ] Deployment configuration.
- [ ] Logging and operational visibility.
- [ ] User acceptance testing.
- [ ] Production documentation.

Acceptance: web MVP is ready for real-world usage and has a tested operational
procedure.

## Phase 6 — Windows Desktop
- [ ] Obtain explicit product-owner approval.
- [ ] Introduce Tauri 2.
- [ ] Reuse React frontend.
- [ ] Configure Windows build and installer.
- [ ] Verify authentication/API behavior.
- [ ] Test desktop-specific capabilities.

Acceptance: Windows client works with the established backend.

## Phase 7 — Android
- [ ] Obtain explicit product-owner approval.
- [ ] Configure Tauri 2 Android target.
- [ ] Reuse React frontend.
- [ ] Apply mobile-specific UX adjustments.
- [ ] Verify authentication/API behavior.
- [ ] Test Android build and permissions.
- [ ] Produce APK/AAB as appropriate.

Acceptance: Android client works with the established backend.

## Phase 8 — Future ecosystem improvements
Potential items, subject to product approval:
- Offline support and conflict-aware synchronization.
- Notifications.
- Multi-branch workflows.
- Advanced reporting.
- External integrations.

## Phase control

Do not begin a new major phase until:
1. Current phase acceptance criteria are met.
2. Actual test/build results are reported.
3. Documentation and roadmap are updated.
4. The product owner explicitly approves continuation.
