update notifications set read_at = coalesce(read_at, now()) where tenant_id = $1 and user_id = $2 and id = $3 returning id, title, body, data, read_at, created_at
