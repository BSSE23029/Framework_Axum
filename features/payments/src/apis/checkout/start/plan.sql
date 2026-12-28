select id, name, price_cents, currency from payment_plans where tenant_id = $1 and id = $2 and active
