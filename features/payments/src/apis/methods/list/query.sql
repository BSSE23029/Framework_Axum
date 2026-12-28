select id, gateway, label, verified, is_default, created_at from payment_methods
where tenant_id = $1 and user_id = $2 and active order by id
