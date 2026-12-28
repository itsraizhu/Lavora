-- Lavora Phase 1 initial foundational PostgreSQL schema.
-- Principles:
-- - All monetary values use BIGINT integer minor units (rupiah for IDR), never floating point.
-- - Quantities use BIGINT milli-units (1000 = 1.000 kg / 1 whole item or package).
-- - All timestamps are stored as TIMESTAMPTZ (UTC internally).
-- - Tenant isolation is enforced by composite (business_id, id) foreign keys across tables.

CREATE TABLE businesses (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL CHECK (btrim(name) <> ''),
    phone TEXT,
    address TEXT,
    currency_code TEXT NOT NULL DEFAULT 'IDR' CHECK (currency_code = 'IDR'),
    timezone TEXT NOT NULL DEFAULT 'Asia/Jakarta' CHECK (btrim(timezone) <> ''),
    receipt_footer TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE users (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL REFERENCES businesses (id) ON DELETE RESTRICT,
    full_name TEXT NOT NULL CHECK (btrim(full_name) <> ''),
    email TEXT NOT NULL CHECK (btrim(email) <> '' AND email = lower(btrim(email))),
    password_hash TEXT NOT NULL CHECK (btrim(password_hash) <> ''),
    role TEXT NOT NULL CHECK (role IN ('owner', 'staff')),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (email),
    UNIQUE (business_id, id)
);

CREATE INDEX idx_users_business_role ON users (business_id, role);

CREATE TABLE customers (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL REFERENCES businesses (id) ON DELETE RESTRICT,
    name TEXT NOT NULL CHECK (btrim(name) <> ''),
    phone TEXT NOT NULL CHECK (btrim(phone) <> ''),
    address TEXT,
    notes TEXT,
    archived_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (business_id, id)
);

CREATE INDEX idx_customers_business_name ON customers (business_id, name);
CREATE INDEX idx_customers_business_phone ON customers (business_id, phone);

CREATE TABLE services (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL REFERENCES businesses (id) ON DELETE RESTRICT,
    name TEXT NOT NULL CHECK (btrim(name) <> ''),
    description TEXT,
    pricing_unit TEXT NOT NULL CHECK (pricing_unit IN ('kilogram', 'item', 'package')),
    unit_price_minor BIGINT NOT NULL CHECK (unit_price_minor >= 0),
    currency_code TEXT NOT NULL DEFAULT 'IDR' CHECK (currency_code = 'IDR'),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (business_id, id)
);

CREATE INDEX idx_services_business_active ON services (business_id, is_active);

CREATE TABLE orders (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL REFERENCES businesses (id) ON DELETE RESTRICT,
    customer_id UUID NOT NULL,
    order_number TEXT NOT NULL CHECK (btrim(order_number) <> ''),
    status TEXT NOT NULL CHECK (
        status IN (
            'received',
            'washing',
            'drying',
            'ironing',
            'ready_for_pickup',
            'completed',
            'cancelled'
        )
    ),
    currency_code TEXT NOT NULL DEFAULT 'IDR' CHECK (currency_code = 'IDR'),
    items_subtotal_minor BIGINT NOT NULL CHECK (items_subtotal_minor >= 0),
    additional_charges_minor BIGINT NOT NULL DEFAULT 0 CHECK (additional_charges_minor >= 0),
    discount_minor BIGINT NOT NULL DEFAULT 0 CHECK (discount_minor >= 0),
    total_amount_minor BIGINT NOT NULL CHECK (
        total_amount_minor >= 0
        AND total_amount_minor = items_subtotal_minor + additional_charges_minor - discount_minor
    ),
    notes TEXT,
    estimated_completion_at TIMESTAMPTZ,
    completed_at TIMESTAMPTZ,
    cancelled_at TIMESTAMPTZ,
    created_by UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (business_id, id),
    UNIQUE (business_id, order_number),
    FOREIGN KEY (business_id, customer_id) REFERENCES customers (business_id, id) ON DELETE RESTRICT,
    FOREIGN KEY (business_id, created_by) REFERENCES users (business_id, id) ON DELETE RESTRICT
);

CREATE INDEX idx_orders_business_status_created
    ON orders (business_id, status, created_at DESC);
CREATE INDEX idx_orders_business_customer
    ON orders (business_id, customer_id, created_at DESC);

CREATE TABLE order_items (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL,
    order_id UUID NOT NULL,
    service_id UUID NOT NULL,
    service_name_snapshot TEXT NOT NULL CHECK (btrim(service_name_snapshot) <> ''),
    pricing_unit_snapshot TEXT NOT NULL CHECK (pricing_unit_snapshot IN ('kilogram', 'item', 'package')),
    unit_price_snapshot_minor BIGINT NOT NULL CHECK (unit_price_snapshot_minor >= 0),
    currency_code TEXT NOT NULL DEFAULT 'IDR' CHECK (currency_code = 'IDR'),
    quantity_milli BIGINT NOT NULL CHECK (
        quantity_milli > 0
        AND (pricing_unit_snapshot = 'kilogram' OR quantity_milli % 1000 = 0)
    ),
    subtotal_minor BIGINT NOT NULL CHECK (subtotal_minor >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    FOREIGN KEY (business_id, order_id) REFERENCES orders (business_id, id) ON DELETE CASCADE,
    FOREIGN KEY (business_id, service_id) REFERENCES services (business_id, id) ON DELETE RESTRICT
);

CREATE INDEX idx_order_items_business_order ON order_items (business_id, order_id);

CREATE TABLE order_status_history (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL,
    order_id UUID NOT NULL,
    from_status TEXT CHECK (
        from_status IS NULL
        OR from_status IN (
            'received',
            'washing',
            'drying',
            'ironing',
            'ready_for_pickup',
            'completed',
            'cancelled'
        )
    ),
    to_status TEXT NOT NULL CHECK (
        to_status IN (
            'received',
            'washing',
            'drying',
            'ironing',
            'ready_for_pickup',
            'completed',
            'cancelled'
        )
    ),
    changed_by UUID NOT NULL,
    note TEXT,
    changed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    FOREIGN KEY (business_id, order_id) REFERENCES orders (business_id, id) ON DELETE CASCADE,
    FOREIGN KEY (business_id, changed_by) REFERENCES users (business_id, id) ON DELETE RESTRICT
);

CREATE INDEX idx_order_status_history_order_changed
    ON order_status_history (business_id, order_id, changed_at ASC);

CREATE TABLE payments (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL,
    order_id UUID NOT NULL,
    amount_minor BIGINT NOT NULL CHECK (amount_minor > 0),
    currency_code TEXT NOT NULL DEFAULT 'IDR' CHECK (currency_code = 'IDR'),
    payment_method TEXT NOT NULL CHECK (payment_method IN ('cash', 'bank_transfer')),
    status TEXT NOT NULL DEFAULT 'succeeded' CHECK (status IN ('succeeded', 'voided')),
    idempotency_key TEXT NOT NULL CHECK (btrim(idempotency_key) <> ''),
    reference_note TEXT,
    recorded_by UUID NOT NULL,
    paid_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (business_id, idempotency_key),
    FOREIGN KEY (business_id, order_id) REFERENCES orders (business_id, id) ON DELETE RESTRICT,
    FOREIGN KEY (business_id, recorded_by) REFERENCES users (business_id, id) ON DELETE RESTRICT
);

CREATE INDEX idx_payments_business_order ON payments (business_id, order_id, paid_at ASC);
CREATE INDEX idx_payments_business_paid_at ON payments (business_id, paid_at DESC);

CREATE TABLE audit_logs (
    id UUID PRIMARY KEY,
    business_id UUID NOT NULL REFERENCES businesses (id) ON DELETE RESTRICT,
    actor_user_id UUID,
    entity_type TEXT NOT NULL CHECK (btrim(entity_type) <> ''),
    entity_id TEXT NOT NULL CHECK (btrim(entity_id) <> ''),
    action TEXT NOT NULL CHECK (btrim(action) <> ''),
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    FOREIGN KEY (business_id, actor_user_id) REFERENCES users (business_id, id) ON DELETE RESTRICT
);

CREATE INDEX idx_audit_logs_business_created
    ON audit_logs (business_id, created_at DESC);
