# LAVORA — PRODUCT REQUIREMENTS DOCUMENT

**Version:** 1.1  
**Status:** Development baseline  
**Product type:** Cross-platform laundry management system  
**Initial platform:** Web  
**Future platforms:** Windows Desktop and Android  
**Default locale:** Indonesian  
**Default currency:** IDR

## 1. Product overview

Lavora is an open-source laundry management system for small laundry
businesses. It centralizes customer records, service configuration, orders,
laundry status tracking, payments, and operational reports.

The web application is the first product release and the foundation for future
desktop and mobile clients.

## 2. Problem statement

Small laundry businesses may rely on paper notes, spreadsheets, or informal
messaging to track daily work. This can lead to:
- Customer records being difficult to find.
- Orders being misplaced or hard to track.
- Inconsistent price calculations.
- Unclear payment and outstanding-balance records.
- Limited visibility into daily and monthly performance.

Lavora aims to reduce manual administration through a straightforward,
reliable management application.

## 3. Product goals

1. Simplify daily laundry operations.
2. Reduce manual administrative work.
3. Improve order tracking and transaction accuracy.
4. Centralize customer and payment records.
5. Provide useful operational reports.
6. Support desktop and mobile browsers in the first release.
7. Establish an architecture that can later support Windows and Android clients.
8. Remain maintainable, extensible, and self-hostable.

## 4. Target users and roles

### Owner
- Access business operations.
- Manage staff and roles.
- Configure services and prices.
- View business reports.
- Manage business settings.

### Staff
- Register and search customers.
- Create and update orders according to permissions.
- Update laundry status.
- Record payments according to permissions.

Role permissions must be enforced by the backend, not merely hidden in the UI.

## 5. Functional requirements

### FR-01 Authentication and users
- User login and logout.
- Secure password hashing.
- Session management.
- Role-based authorization.
- Owner-controlled staff management.
- Account activation/deactivation.

### FR-02 Dashboard
- Total orders for a selected period.
- Active orders.
- Completed orders.
- Daily revenue.
- Outstanding payments.
- Recent orders and transactions.

Dashboard figures must be derived from persisted backend data and have
well-defined date-range semantics.

### FR-03 Customer management
- Create, view, update, and archive customers.
- Search by name or phone number.
- Store name, phone number, and optional address/notes.
- View customer order history.
- Avoid destructive deletion when records are referenced by transactions.

### FR-04 Service management
- Create, view, update, and deactivate services.
- Store service name and description.
- Configure price and pricing unit, such as kilogram, item, or package.
- Preserve historical order pricing when service prices change.

### FR-05 Order management
- Create orders with a unique, human-readable order number.
- Associate each order with a customer.
- Add one or more service line items.
- Support weight or quantity based on the service unit.
- Capture notes and estimated completion date.
- Calculate totals on the backend.
- View, search, and filter order history.
- Preserve the price applied at the time the order was created.

### FR-06 Order status
Initial statuses:
1. Received
2. Washing
3. Drying
4. Ironing
5. Ready for Pickup
6. Completed
7. Cancelled

- Record every status change with timestamp and responsible user.
- Define allowed status transitions in the domain layer.
- Prevent unauthorized or invalid transitions.
- Preserve status history.

### FR-07 Payments
- Record cash and bank-transfer payments.
- Support partial payments.
- Show total paid and outstanding balance.
- Maintain payment history.
- Generate a printable receipt.
- Prevent duplicate payment submission.
- Use database transactions and an idempotency strategy where appropriate.

### FR-08 Reports
- Daily, weekly, and monthly revenue.
- Order counts by status.
- Service performance.
- Outstanding balances.
- CSV export.
- Define whether reports use order date, payment date, or completion date.

### FR-09 Settings
- Business profile and contact information.
- Currency configuration, initially IDR.
- Time zone configuration, initially configurable for Indonesian businesses.
- Receipt settings.
- Basic user and role settings.

## 6. Core business rules

- Every order belongs to a business and a customer.
- Every order contains at least one service line item.
- Every order has a unique order number within its defined business scope.
- Backend logic is authoritative for all financial calculations.
- Frontend calculations are previews only.
- Store money as integer minor units (for IDR, integer rupiah values).
- Never use floating-point types for monetary calculations.
- An order line stores a snapshot of the service name, unit, and unit price at
  the time of ordering.
- Total = sum of line subtotals + additional charges - discounts.
- Outstanding balance = order total - successful payments.
- Define and enforce an overpayment policy before enabling excess payments.
- Completed and cancelled orders require an authorized correction process for
  exceptional edits.
- Important changes must be auditable.
- Use transactions for operations that update related financial records.

## 7. Data entities

Initial conceptual entities:
- Business
- User
- Role / permission representation
- Customer
- Service
- Order
- OrderItem
- Payment
- OrderStatusHistory
- AuditLog

The schema and relationships must be documented before feature implementation.
The initial design should avoid accidental cross-business data access.

## 8. Non-functional requirements

### Security
- Secure password hashing (Argon2id is the preferred baseline).
- Server-side authorization.
- Input validation.
- Parameterized database queries through SQLx.
- Secure session handling.
- CSRF protection when cookie-based browser authentication is used.
- Secrets only in environment/configuration management, never in frontend code.

### Reliability
- Database migrations.
- Automated tests.
- Structured logging.
- Backup and restore procedures.
- Predictable error responses.
- Audit history for critical operations.

### Performance
- Paginated transaction history.
- Indexed search/filter fields where justified.
- Avoid N+1 query patterns.
- Keep API response payloads appropriately sized.

### Usability
- Indonesian as the initial interface language.
- Responsive desktop, tablet, and mobile browser layouts.
- Clear loading, empty, success, and error states.
- Accessible forms and readable typography.

### Portability
- Modern browser support for the web release.
- Future Windows and Android clients must use the established API and shared
  business rules.

## 9. Web-first platform strategy

### Release 1 — Web MVP
- Browser-based application.
- Responsive interface.
- Centralized Rust API and PostgreSQL database.
- Core laundry operations.
- Desktop and mobile browser support.

### Release 2 — Web production readiness
- Security and performance review.
- Backup and restore testing.
- Deployment and monitoring.
- User acceptance testing.
- Optional PWA support if it adds value.

### Release 3 — Windows Desktop
- Introduce Tauri 2 only after web acceptance.
- Reuse React frontend.
- Reuse documented backend API.
- Add desktop-specific capabilities only when required.

### Release 4 — Android
- Introduce Tauri 2 Android target after web acceptance.
- Reuse React frontend and API.
- Add mobile-specific adjustments and permissions as needed.

## 10. MVP scope

The web MVP includes:
- Authentication and basic user roles.
- Dashboard.
- Customer management.
- Service management.
- Order creation and tracking.
- Order status history.
- Payment recording.
- Basic reports.
- Responsive browser interface.

## 11. Out of scope for the initial MVP

- Payment gateway integration.
- AI analytics.
- Inventory management.
- Automatic WhatsApp notifications.
- Multi-branch synchronization.
- Advanced accounting.
- Subscription billing.
- Native Windows and Android applications.
- Offline-first synchronization.

These may be considered after the web MVP has been validated.

## 12. Acceptance criteria

The web MVP is accepted when:
- Authorized users can log in and log out.
- Role permissions are enforced server-side.
- Customers and services can be managed.
- Orders can be created, searched, and tracked.
- Invalid status transitions are rejected.
- Payments and outstanding balances are calculated correctly.
- Reports reconcile with persisted records under documented date semantics.
- Critical domain rules have automated tests.
- The frontend works on desktop and mobile browsers.
- The web client uses the documented API.
- Build, test, and deployment instructions are documented.

## 13. Product principles

- Simple workflows for small laundry businesses.
- Correctness before feature quantity.
- Backend-authoritative business rules.
- Web first, platform expansion later.
- No major scope changes without product-owner approval.
