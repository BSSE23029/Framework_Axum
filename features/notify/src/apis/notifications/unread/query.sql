select count(*) as "count!" from notifications where tenant_id = $1 and user_id = $2 and read_at is null
