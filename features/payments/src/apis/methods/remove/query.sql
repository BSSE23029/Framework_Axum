update payment_methods set active = false, is_default = false
where tenant_id = $1 and user_id = $2 and id = $3 and active
returning id, gateway, label, verified, is_default, created_at
