select id from payment_plans where tenant_id = $1 and stripe_price_id = $2 order by id limit 1
