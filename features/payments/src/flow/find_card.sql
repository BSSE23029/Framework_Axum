select id from payment_methods
where tenant_id = $1 and user_id = $2 and gateway = $3 and method_ref = $4 and active
