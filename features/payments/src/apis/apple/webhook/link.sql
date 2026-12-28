select tenant_id, user_id from payment_refs where gateway = 'apple' and gateway_ref = $1 limit 1
