select id, user_id, endpoint, allowed, created_at from user_activity where tenant_id = $1
