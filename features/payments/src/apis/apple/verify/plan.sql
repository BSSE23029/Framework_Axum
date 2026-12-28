select id, name, price_cents, currency from payment_plans where tenant_id = $1 and apple_product_id = $2 and active
