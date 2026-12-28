delete from items where tenant_id = $1 and id = $2
returning id, name, description, price_cents, active
