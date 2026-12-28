select customer_ref as "customer_ref!", method_ref as "method_ref!" from payment_methods
where tenant_id = $1 and user_id = $2 and id = $3 and gateway = $4 and active and verified
    and customer_ref is not null and method_ref is not null
