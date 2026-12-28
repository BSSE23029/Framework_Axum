insert into payment_methods (tenant_id, user_id, gateway, label, verified, customer_ref, method_ref)
values ($1, $2, $3, $4, true, $5, $6)
returning id
