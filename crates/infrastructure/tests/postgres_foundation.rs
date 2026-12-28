use std::env;
use std::time::Duration;

use lavora_application::DatabaseHealthPort;
use lavora_infrastructure::{
    DatabasePoolConfig, PostgresHealthAdapter, connect_postgres_pool, run_migrations,
};
use uuid::Uuid;

fn test_database_url() -> Result<String, Box<dyn std::error::Error>> {
    let _ = dotenvy::from_filename("../../.env");
    let _ = dotenvy::dotenv();

    env::var("TEST_DATABASE_URL")
        .or_else(|_| env::var("DATABASE_URL"))
        .map_err(|_| "TEST_DATABASE_URL or DATABASE_URL must be set for database tests".into())
}

#[tokio::test]
async fn postgres_migrations_and_health_probe_succeed() -> Result<(), Box<dyn std::error::Error>> {
    let pool = connect_postgres_pool(&DatabasePoolConfig {
        database_url: test_database_url()?,
        max_connections: 5,
        acquire_timeout: Duration::from_secs(5),
    })
    .await?;

    run_migrations(&pool).await?;

    let adapter = PostgresHealthAdapter::new(pool.clone());
    let readiness = adapter.check_readiness().await?;
    assert!(readiness.connected);
    assert!(readiness.applied_migrations >= 1);

    pool.close().await;
    Ok(())
}

#[tokio::test]
async fn schema_enforces_tenant_isolation_and_payment_idempotency()
-> Result<(), Box<dyn std::error::Error>> {
    let pool = connect_postgres_pool(&DatabasePoolConfig {
        database_url: test_database_url()?,
        max_connections: 5,
        acquire_timeout: Duration::from_secs(5),
    })
    .await?;
    run_migrations(&pool).await?;

    let mut tx = pool.begin().await?;

    let biz_a = Uuid::now_v7();
    let biz_b = Uuid::now_v7();
    let user_a = Uuid::now_v7();
    let customer_a = Uuid::now_v7();
    let customer_b = Uuid::now_v7();
    let service_a = Uuid::now_v7();
    let order_a = Uuid::now_v7();
    let order_item_a = Uuid::now_v7();
    let payment_a = Uuid::now_v7();

    sqlx::query("INSERT INTO businesses (id, name) VALUES ($1, 'Laundry A'), ($2, 'Laundry B')")
        .bind(biz_a)
        .bind(biz_b)
        .execute(&mut *tx)
        .await?;

    let unique_email = format!("owner-{}@example.test", Uuid::now_v7());
    sqlx::query(
        "INSERT INTO users (id, business_id, full_name, email, password_hash, role)
         VALUES ($1, $2, 'Owner A', $3, 'placeholder-hash', 'owner')",
    )
    .bind(user_a)
    .bind(biz_a)
    .bind(unique_email)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO customers (id, business_id, name, phone)
         VALUES ($1, $2, 'Budi', '08120000001'), ($3, $4, 'Siti', '08120000002')",
    )
    .bind(customer_a)
    .bind(biz_a)
    .bind(customer_b)
    .bind(biz_b)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO services (id, business_id, name, pricing_unit, unit_price_minor)
         VALUES ($1, $2, 'Cuci Setrika', 'kilogram', 8000)",
    )
    .bind(service_a)
    .bind(biz_a)
    .execute(&mut *tx)
    .await?;

    // Cross-business FK check: order in biz_a referencing customer_b from biz_b must fail.
    sqlx::query("SAVEPOINT cross_tenant_check")
        .execute(&mut *tx)
        .await?;
    let cross_tenant_result = sqlx::query(
        "INSERT INTO orders (
            id, business_id, customer_id, order_number, status,
            items_subtotal_minor, additional_charges_minor, discount_minor, total_amount_minor, created_by
         ) VALUES ($1, $2, $3, 'ORD-CROSS-1', 'received', 16000, 0, 0, 16000, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(biz_a)
    .bind(customer_b)
    .bind(user_a)
    .execute(&mut *tx)
    .await;
    assert!(
        cross_tenant_result.is_err(),
        "PostgreSQL composite FK must reject cross-business customer reference"
    );
    sqlx::query("ROLLBACK TO SAVEPOINT cross_tenant_check")
        .execute(&mut *tx)
        .await?;

    // Valid tenant-scoped order, order item snapshot, and payment.
    sqlx::query(
        "INSERT INTO orders (
            id, business_id, customer_id, order_number, status,
            items_subtotal_minor, additional_charges_minor, discount_minor, total_amount_minor, created_by
         ) VALUES ($1, $2, $3, 'ORD-20261228-0001', 'received', 20000, 0, 0, 20000, $4)",
    )
    .bind(order_a)
    .bind(biz_a)
    .bind(customer_a)
    .bind(user_a)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO order_items (
            id, business_id, order_id, service_id,
            service_name_snapshot, pricing_unit_snapshot, unit_price_snapshot_minor,
            quantity_milli, subtotal_minor
         ) VALUES ($1, $2, $3, $4, 'Cuci Setrika', 'kilogram', 8000, 2500, 20000)",
    )
    .bind(order_item_a)
    .bind(biz_a)
    .bind(order_a)
    .bind(service_a)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO payments (
            id, business_id, order_id, amount_minor, payment_method, idempotency_key, recorded_by
         ) VALUES ($1, $2, $3, 10000, 'cash', 'idem-key-001', $4)",
    )
    .bind(payment_a)
    .bind(biz_a)
    .bind(order_a)
    .bind(user_a)
    .execute(&mut *tx)
    .await?;

    // Duplicate idempotency key within the same business must fail.
    sqlx::query("SAVEPOINT duplicate_idem_check")
        .execute(&mut *tx)
        .await?;
    let dup_payment_result = sqlx::query(
        "INSERT INTO payments (
            id, business_id, order_id, amount_minor, payment_method, idempotency_key, recorded_by
         ) VALUES ($1, $2, $3, 10000, 'cash', 'idem-key-001', $4)",
    )
    .bind(Uuid::now_v7())
    .bind(biz_a)
    .bind(order_a)
    .bind(user_a)
    .execute(&mut *tx)
    .await;
    assert!(
        dup_payment_result.is_err(),
        "PostgreSQL unique constraint must reject duplicate payment idempotency key"
    );
    sqlx::query("ROLLBACK TO SAVEPOINT duplicate_idem_check")
        .execute(&mut *tx)
        .await?;

    // Roll back transaction so `lavora_test` stays clean.
    tx.rollback().await?;
    pool.close().await;
    Ok(())
}
