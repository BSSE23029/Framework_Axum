insert into items (tenant_id, name, description, price_cents) values ($1, $2, $3, $4)
returning id, name, description, price_cents, active
