select id, name, description, price_cents, active from items where tenant_id = $1 and id = $2
