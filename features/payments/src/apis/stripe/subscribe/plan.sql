select stripe_price_id as "price!" from payment_plans
where tenant_id = $1 and id = $2 and active and recurring is not null and stripe_price_id is not null
