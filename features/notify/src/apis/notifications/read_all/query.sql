with u as (update notifications set read_at = now() where tenant_id = $1 and user_id = $2 and read_at is null returning 1) select count(*) as "count!" from u
