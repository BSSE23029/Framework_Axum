update items set name = $3, description = $4, price_cents = $5, active = $6
where tenant_id = $1 and id = $2
returning id, name, description, price_cents, active
