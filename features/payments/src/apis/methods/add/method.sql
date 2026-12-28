insert into payment_methods (tenant_id, user_id, gateway, label) values ($1, $2, $3, $4) returning id
