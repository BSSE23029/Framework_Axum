select price_cents, currency, recurring, stripe_price_id, grants from payment_plans
where tenant_id = $1 and id = $2 and active
