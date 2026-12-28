insert into gateway_customers (tenant_id, user_id, gateway, customer_ref) values ($1, $2, 'stripe', $3)
on conflict do nothing
