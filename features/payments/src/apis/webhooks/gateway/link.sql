select tenant_id, user_id from payment_refs where reference = $1 and gateway = $2
