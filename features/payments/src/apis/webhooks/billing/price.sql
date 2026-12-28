select price_cents, currency from payment_plans where tenant_id = $1 and id = $2
