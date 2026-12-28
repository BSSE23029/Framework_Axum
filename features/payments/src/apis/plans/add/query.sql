insert into payment_plans
    (tenant_id, name, price_cents, currency, duration_days, credits, grants, apple_product_id, recurring, services)
values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
returning id, name, price_cents, currency, duration_days, credits, grants
