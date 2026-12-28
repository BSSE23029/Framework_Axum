select id, title, body, data, read_at, created_at from notifications where tenant_id = $1 and user_id = $2 order by created_at desc limit 100
