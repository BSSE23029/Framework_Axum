select gateway, method_ref from payment_methods where tenant_id = $1 and user_id = $2 and id = $3 and active
